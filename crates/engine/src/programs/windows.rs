//! The programs on Windows' list, the one in Settings. Each brings its own uninstaller, which asks its own questions.
use super::Program;
use crate::cleanup::Item;
use crate::machine::{Machine, Places};
use crate::progress::Progress;
use crate::startup::WorkError;
use crate::sys;
use crate::walk::Walker;
use cleancraft_core::logins::filled_in;
use cleancraft_core::programs::Entry;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE};

const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
/// The same for programs made for 32 bits.
const OLD_LIST: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
/// Each list with a word for it that stands in front of a program's key.
const LISTS: [List; 3] = [("own", CURRENT_USER, LIST), ("all", LOCAL_MACHINE, LIST), ("old", LOCAL_MACHINE, OLD_LIST)];
type List = (&'static str, &'static Key, &'static str);

fn read(top: &Key, list: &str, name: &str) -> Option<Entry> {
    let key = top.open(format!(r"{list}\{name}")).ok()?;
    let text = |what: &str| key.get_string(what).unwrap_or_default().trim_matches('\0').trim().to_owned();
    let number = |what: &str| key.get_u32(what).unwrap_or_default();
    let known = |name: &str| std::env::var(name).ok();
    Some(Entry {
        key: name.to_owned(),
        name: text("DisplayName"),
        version: text("DisplayVersion"),
        maker: text("Publisher"),
        remover: filled_in(&text("UninstallString"), known),
        folder: filled_in(text("InstallLocation").trim_matches('"'), known),
        size: u64::from(number("EstimatedSize")),
        is_msi: number("WindowsInstaller") == 1,
        is_hidden: number("SystemComponent") == 1,
        parent: text("ParentKeyName"),
        kind: text("ReleaseType"),
    })
}

/// The entry behind a program's key, if it is still on the list.
fn entry(key: &str) -> Option<Entry> {
    let (word, name) = key.split_once('\\')?;
    let (_, top, list) = LISTS.into_iter().find(|(w, ..)| *w == word)?;
    read(top, list, name).filter(Entry::is_program)
}

/// Folders that hold what many programs brought. Some say that they lie in one of them, without naming their own.
fn shared_folders() -> Vec<PathBuf> {
    let named = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "CommonProgramFiles", "CommonProgramFiles(x86)", "ProgramData", "SystemRoot"];
    let own = ["LOCALAPPDATA", "APPDATA", "USERPROFILE"];
    let mut all: Vec<PathBuf> = named.iter().chain(&own).filter_map(std::env::var_os).map(PathBuf::from).collect();
    all.extend(std::env::var_os("SystemRoot").map(|top| Path::new(&top).join("System32")));
    all.extend(std::env::var_os("LOCALAPPDATA").map(|top| Path::new(&top).join("Programs")));
    all.iter().filter_map(|folder| sys::real(folder).ok()).collect()
}

/// The folder that belongs to this program alone. One that holds a shared one says nothing about it either.
fn own_folder(said: &str, shared: &[PathBuf]) -> Option<PathBuf> {
    let folder = sys::real(Path::new(said)).ok().filter(|f| f.is_dir() && f.components().count() > 2)?;
    (!shared.iter().any(|s| s.starts_with(&folder))).then_some(folder)
}

pub(super) fn installed(places: &Places, machine: &Machine, walker: &Walker) -> Vec<Program> {
    if places.is_real() { on_lists(&LISTS, machine, walker) } else { Vec::new() }
}

fn on_lists(lists: &[List], machine: &Machine, walker: &Walker) -> Vec<Program> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    let shared = shared_folders();
    let mut sizes: HashMap<PathBuf, u64> = HashMap::new();
    for (word, top, list) in lists {
        let names: Vec<String> = top.open(list).and_then(|key| key.keys().map(Iterator::collect)).unwrap_or_default();
        for entry in names.iter().filter_map(|name| read(top, list, name)).filter(Entry::is_program) {
            // Some write themselves on more than one list.
            if !seen.insert((entry.name.clone(), entry.version.clone(), entry.remover.clone())) {
                continue;
            }
            walker.progress.look_at(entry.title());
            let folder = own_folder(&entry.folder, &shared).unwrap_or_default();
            let is_known = !folder.as_os_str().is_empty();
            let bytes = match entry.size {
                // Parts of one program often name the same folder.
                0 if is_known => *sizes.entry(folder.clone()).or_insert_with(|| walker.measure(&folder).bytes),
                size => size * 1024,
            };
            found.push(Program {
                name: entry.title().to_owned(),
                version: entry.version.clone(),
                maker: Some(entry.maker.clone()).filter(|m| !m.is_empty()),
                key: format!(r"{word}\{}", entry.key),
                bytes,
                is_open: is_known && machine.open_in(&folder).next().is_some(),
                for_all: *word != "own",
                folder,
            });
        }
    }
    found
}

/// What programs leave on Windows has no name that says whose it is, so nobody is told to throw it away.
pub(super) fn leftovers(_: &Places, _: &Machine, _: &Walker) -> Vec<Item> {
    Vec::new()
}

pub(super) fn is_there(key: &str, _: &Places) -> bool {
    entry(key).is_some()
}

/// Many uninstallers start a copy of themselves and end at once, so what they started counts too.
pub(super) fn remove(key: &str, _: &Places, progress: &Progress) -> Result<(), WorkError> {
    const PULSE: Duration = Duration::from_millis(300);
    /// Some open a page in the browser at the end, which may stay open for days.
    const AFTERWARDS: Duration = Duration::from_secs(10);
    let remover = entry(key).and_then(|e| e.remover()).ok_or(WorkError::Unfinished)?;
    let before: HashSet<u32> = sys::parents().into_iter().map(|(process, _)| process).collect();
    let first = match sys::launch(&remover.program, &remover.words) {
        Ok(process) => process,
        // Somebody said no when Windows asked for an administrator.
        Err(e) if e.raw_os_error() == Some(1223) => return Err(WorkError::NoPassword),
        Err(_) => return Err(WorkError::Unfinished),
    };
    let mut family = HashSet::from([first]);
    let mut gone: Option<Instant> = None;
    while !progress.is_stopped() {
        let all = sys::parents();
        while let Some((child, _)) = all.iter().find(|(p, parent)| family.contains(parent) && !family.contains(p) && !before.contains(p)) {
            family.insert(*child);
        }
        if entry(key).is_none() {
            gone.get_or_insert_with(Instant::now);
        }
        if gone.is_some_and(|since| since.elapsed() > AFTERWARDS) || !all.iter().any(|(process, _)| family.contains(process)) {
            break;
        }
        std::thread::sleep(PULSE);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_of_many_programs_belongs_to_none() {
        let shared = shared_folders();
        assert!(shared.len() > 5, "{shared:?}");
        for place in [r"C:\", r"C:\Program Files", r"C:\Program Files\", r"C:\Windows", r"C:\Windows\System32", r"C:\Users", "", r"C:\not there"] {
            assert_eq!(own_folder(place, &shared), None, "{place}");
        }
        assert!(own_folder(r"C:\Program Files\Common Files\System", &shared).is_some());
    }

    /// Writes into the real list, so it only runs on GitHub's machines, which are thrown away afterwards.
    #[test]
    fn a_program_goes_with_its_own_uninstaller() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            return;
        }
        let name = r"CleanCraft test";
        let list = format!(r"{LIST}\{name}");
        let key = CURRENT_USER.create(&list).unwrap();
        key.set_string("DisplayName", "Test program 1.0").unwrap();
        key.set_string("DisplayVersion", "1.0").unwrap();
        key.set_u32("EstimatedSize", 2000).unwrap();
        // Like a real one it hands the work to another process and ends before that has finished.
        let cmd = r"C:\Windows\System32\cmd.exe";
        let work = format!(r#"ping -n 3 127.0.0.1 >nul & reg delete "HKCU\{list}" /f"#);
        let script = std::env::temp_dir().join("cleancraft-test-uninstall.cmd");
        std::fs::write(&script, format!("@echo off\r\n{work}\r\n")).unwrap();
        key.set_string("UninstallString", format!(r#""{cmd}" /c start "" /b cmd /c "{}""#, script.display())).unwrap();

        let home = sys::real(&std::env::home_dir().unwrap()).unwrap();
        let places = Places::of(home);
        // The others hold Visual Studio, whose 33 GB take a minute to measure.
        let list = on_lists(&LISTS[..1], &Machine::default(), &Walker::default());
        let own = list.iter().find(|p| p.key == format!(r"own\{name}")).unwrap();
        assert_eq!((own.name.as_str(), own.version.as_str(), own.bytes, own.for_all), ("Test program", "1.0", 2_048_000, false));
        // An uninstaller that never ends must not keep the tests from ending.
        let progress = std::sync::Arc::new(Progress::default());
        let watch = std::sync::Arc::clone(&progress);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(60));
            watch.stop();
        });
        assert_eq!(super::super::uninstall(&own.key, &places, &progress), Ok(()));
        assert!(!is_there(&own.key, &places));
        std::fs::remove_file(script).unwrap();
    }
}
