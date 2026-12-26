//! What Windows starts at login: a list in the registry and a folder in the Start menu, each for the person and for
//! everyone. Task Manager leaves both as they are and only marks what somebody switched off; so does this.
use crate::startup::Login;
use crate::sys::{self, known_folder};
use cleancraft_core::logins::{filled_in, is_approved, login_name, program, refusal};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup};
use windows::core::GUID;
use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE, Type};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// The same for old programs.
const RUN_OLD: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const MARKS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

fn goes(top: &Key, marks: &str, name: &str) -> bool {
    let mark = top.open(format!(r"{MARKS}\{marks}")).and_then(|key| key.get_value(name)).ok();
    is_approved(mark.as_deref())
}

/// `marks` is the list in which Windows notes what is switched off.
fn listed(top: &Key, list: &str, marks: &str) -> Vec<Login> {
    let Ok(key) = top.open(list) else { return Vec::new() };
    let Ok(values) = key.values() else { return Vec::new() };
    let read = |(name, value): (String, windows_registry::Value)| {
        let command = filled_in(&String::try_from(value).ok()?, |name| std::env::var(name).ok());
        let path = PathBuf::from(program(&command));
        // What is gone starts nothing. A mere name is looked for by Windows.
        let is_there = !path.as_os_str().is_empty() && (!path.is_absolute() || path.exists());
        let login = || Login { name: login_name(&name, program(&command)), path: path.clone(), entry: format!(r"{marks}\{name}") };
        (is_there && goes(top, marks, &name)).then(login)
    };
    values.filter_map(read).collect()
}

fn in_folder(top: &Key, folder: &GUID) -> Vec<Login> {
    const LIST: &str = "StartupFolder";
    let Some(folder) = known_folder(folder) else { return Vec::new() };
    let read = |path: PathBuf| {
        let file = path.file_name()?.to_str()?.to_owned();
        if file.eq_ignore_ascii_case("desktop.ini") || !path.is_file() || !goes(top, LIST, &file) {
            return None;
        }
        let is_shortcut = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"));
        let target = if is_shortcut { sys::target_of(&path) } else { None };
        // What is gone starts nothing.
        let is_there = target.as_ref().is_none_or(|t| t.exists());
        let name = path.file_stem()?.to_str()?.to_owned();
        is_there.then(|| Login { name, entry: format!(r"{LIST}\{file}"), path: target.unwrap_or(path) })
    };
    crate::machine::opened(&folder).filter_map(read).collect()
}

pub(crate) fn logins() -> Vec<Login> {
    [listed(CURRENT_USER, RUN, "Run"), in_folder(CURRENT_USER, &FOLDERID_Startup)].concat()
}

/// What starts for everyone. Only an administrator can switch that off.
pub(crate) fn everyones() -> Vec<Login> {
    let all = [listed(LOCAL_MACHINE, RUN, "Run"), listed(LOCAL_MACHINE, RUN_OLD, "Run32"), in_folder(LOCAL_MACHINE, &FOLDERID_CommonStartup)].concat();
    let own = std::env::var_os("SystemRoot").map(PathBuf::from).and_then(|p| sys::real(&p).ok());
    // Parts of Windows itself, like the sign of its virus guard.
    let is_windows = |path: &Path| own.as_ref().is_some_and(|own| sys::real(path).is_ok_and(|p| p.starts_with(own)));
    all.into_iter().filter(|l| !is_windows(&l.path)).collect()
}

/// The program stays, and Task Manager can switch it on again.
pub(crate) fn remove_login(login: &Login) -> bool {
    /// From 1601, where Windows starts to count, to 1970, in tenths of a microsecond.
    const BEFORE: u64 = 116_444_736_000_000_000;
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let time = BEFORE + since.as_secs() * 10_000_000 + u64::from(since.subsec_nanos()) / 100;
    let Some((marks, name)) = login.entry.split_once('\\') else { return false };
    let key = CURRENT_USER.create(format!(r"{MARKS}\{marks}"));
    key.and_then(|key| key.set_bytes(name, Type::Bytes, &refusal(time))).is_ok() && !logins().iter().any(|l| l.entry == login.entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes into the real list, so it only runs on GitHub's machines, which are thrown away afterwards.
    #[test]
    fn what_starts_at_login_can_be_switched_off() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            return;
        }
        const NAME: &str = "CleanCraft test";
        let program = std::env::current_exe().unwrap();
        let run = CURRENT_USER.create(RUN).unwrap();
        run.set_string(NAME, format!("\"{}\" --quiet", program.display())).unwrap();
        run.set_string("CleanCraft gone", r"C:\no\such\program.exe").unwrap();
        let file = known_folder(&FOLDERID_Startup).unwrap().join("CleanCraft test.cmd");
        std::fs::write(&file, "rem nothing").unwrap();
        // One shortcut to a program that is there, and one to a program that is gone.
        let links = ["CleanCraft test link.lnk", "CleanCraft test old.lnk"].map(|name| file.with_file_name(name));
        for (link, target) in [(&links[0], program.to_str().unwrap()), (&links[1], r"C:\no\such\program.exe")] {
            let make = format!("$l = (New-Object -ComObject WScript.Shell).CreateShortcut('{}'); $l.TargetPath = '{target}'; $l.Save()", link.display());
            assert!(std::process::Command::new("powershell").args(["-NoProfile", "-Command", &make]).status().unwrap().success());
        }
        assert_eq!(sys::target_of(&links[1]), Some(PathBuf::from(r"C:\no\such\program.exe")));
        assert_eq!(sys::target_of(&file), None);

        let ours = || logins().into_iter().filter(|l| l.name.starts_with("CleanCraft")).collect::<Vec<_>>();
        let found = ours();
        let paths: Vec<_> = found.iter().map(|l| (l.name.as_str(), l.path.as_path())).collect();
        assert_eq!(paths, [(NAME, program.as_path()), ("CleanCraft test link", program.as_path()), (NAME, file.as_path())]);
        assert!(found.iter().all(remove_login) && ours().is_empty());
        assert!(run.get_string(NAME).is_ok() && file.exists(), "only a mark is made");
        // A program that wants to start again has to be allowed by the person.
        run.set_string(NAME, format!("\"{}\"", program.display())).unwrap();
        assert!(ours().is_empty());
        everyones();

        run.remove_value(NAME).unwrap();
        run.remove_value("CleanCraft gone").unwrap();
        links.iter().chain([&file]).for_each(|file| std::fs::remove_file(file).unwrap());
        for (marks, name) in [("Run", NAME), ("StartupFolder", "CleanCraft test.cmd"), ("StartupFolder", "CleanCraft test link.lnk")] {
            CURRENT_USER.create(format!(r"{MARKS}\{marks}")).unwrap().remove_value(name).unwrap();
        }
    }
}
