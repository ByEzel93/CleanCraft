//! How Linux says what is open: every process has a folder in `/proc` with links to its files.
use super::{Machine, Noted, Places, opened};
use crate::sys;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Linux keeps caches in the home folder.
pub(super) fn user_cache(_: &Path) -> Option<PathBuf> {
    None
}

/// Whether a file is only read, from the marks it was opened with.
fn only_reads(about: &str) -> bool {
    let marks = about.lines().find_map(|l| l.strip_prefix("flags:")).and_then(|f| u32::from_str_radix(f.trim(), 8).ok());
    marks.is_some_and(|m| m & 3 == 0)
}

/// The files a process has in its memory, and whether each is only read: `7f…-7f… r-xp 00000000 08:01 131 /usr/bin/x`.
fn mapped(text: &str) -> impl Iterator<Item = (PathBuf, bool)> {
    let read = |line: &str| {
        let path = line.get(line.find('/')?..)?;
        let marks = line.split(' ').nth(1)?;
        Some((PathBuf::from(path), !(marks.contains('w') && marks.contains('s'))))
    };
    text.lines().filter_map(read)
}

fn files_of(process: &Path) -> Vec<(PathBuf, bool)> {
    let mut found: Vec<(PathBuf, bool)> = mapped(&fs::read_to_string(process.join("maps")).unwrap_or_default()).collect();
    found.extend(process.join("exe").read_link().ok().map(|p| (p, true)));
    found.extend(process.join("cwd").read_link().ok().map(|p| (p, false)));
    for file in opened(&process.join("fd")) {
        let Ok(path) = file.read_link() else { continue };
        let about = file.file_name().and_then(|n| fs::read_to_string(process.join("fdinfo").join(n)).ok()).unwrap_or_default();
        found.push((path, only_reads(&about)));
    }
    // Sockets and pipes have no place.
    found.retain(|(path, _)| path.is_absolute());
    found
}

/// They lie where everybody expects them, or where the home folder says.
pub(super) fn name_folders(_: &mut crate::homes::Folders) {}

/// Only the programs of this person: Linux keeps those of others to itself.
pub(super) fn look(machine: &mut Machine, _: &Places) {
    let mut written = HashSet::new();
    for process in opened(Path::new("/proc")) {
        let Some(number) = process.file_name().and_then(|n| n.to_str()).and_then(|n| n.parse::<u32>().ok()) else { continue };
        if !process.symlink_metadata().is_ok_and(|m| sys::is_ours(&m)) {
            continue;
        }
        machine.processes.insert(number);
        let name = fs::read_to_string(process.join("comm")).unwrap_or_default().trim().to_lowercase();
        // Some say what they are doing right after their name: `npm install`.
        machine.names.extend(name.split_once(' ').map(|(first, _)| first.to_owned()));
        machine.names.insert(name);
        machine.names.extend(sys::program_of(number).and_then(|p| Some(p.file_name()?.to_str()?.to_lowercase())));
        for (path, only_read) in files_of(&process) {
            if only_read {
                machine.read.insert(path.clone())
            } else {
                written.insert(path.clone())
            };
            machine.open.insert(path);
        }
    }
    machine.read.retain(|path| !written.contains(path));
    machine.blind = machine.open.is_empty();
}

/// Linux notes neither.
pub(super) fn noted(batch: &[PathBuf]) -> Vec<Noted> {
    vec![Noted::default(); batch.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_open_file_is_seen() {
        let dir = tempfile::tempdir().unwrap();
        let [read, written, free] = ["read here", "written", "free"].map(|n| dir.path().join(n));
        for file in [&read, &written, &free] {
            fs::write(file, "text").unwrap();
        }
        let _reads = fs::File::open(&read).unwrap();
        let _writes = fs::OpenOptions::new().append(true).open(&written).unwrap();
        let mut machine = Machine::default();
        look(&mut machine, &Places::of(dir.path().into()));
        assert_eq!([&read, &written, &free].map(|p| (machine.uses(p), machine.holds(p))), [(true, false), (true, true), (false, false)]);
        assert!(machine.processes.contains(&std::process::id()) && !machine.blind);
        assert_eq!(
            mapped("7f00-7f01 rw-s 00000000 08:01 131    /home/me/a b.db\n7f00-7f01 r-xp 0 08:01 1  [stack]\n").collect::<Vec<_>>(),
            [("/home/me/a b.db".into(), false)]
        );
    }
}
