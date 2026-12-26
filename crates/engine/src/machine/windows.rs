//! How Windows says what runs. It has no list of open files, but it doesn't let go of an open file either: moving one
//! fails, and the file stays.
use super::{Machine, Noted, Places};
use crate::homes::Folders;
use crate::sys;
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_Pictures, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::GUID;

/// Windows keeps caches in the home folder.
pub(super) fn user_cache(_: &Path) -> Option<PathBuf> {
    None
}

/// People may move these folders, and OneDrive does it for them.
pub(super) fn name_folders(folders: &mut Folders) {
    let named = |folder: &GUID| {
        // SAFETY: the text is Windows' own and has to be given back once it was copied.
        let path = unsafe {
            let text = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None).ok()?;
            let path = text.to_string().ok();
            CoTaskMemFree(Some(text.0.cast_const().cast()));
            path?
        };
        sys::real(Path::new(&path)).ok()
    };
    for (place, folder) in
        [(&mut folders.downloads, &FOLDERID_Downloads), (&mut folders.desktop, &FOLDERID_Desktop), (&mut folders.pictures, &FOLDERID_Pictures)]
    {
        if let Some(path) = named(folder) {
            *place = path;
        }
    }
}

pub(super) fn look(machine: &mut Machine, _: &Places) {
    for (process, name) in sys::processes() {
        machine.processes.insert(process);
        let name = name.to_lowercase();
        machine.names.insert(name.strip_suffix(".exe").map_or_else(|| name.clone(), str::to_owned));
        // Those of Windows itself don't say where they are.
        if let Some(path) = sys::program_of(process) {
            machine.read.insert(path.clone());
            machine.open.insert(path);
        }
    }
    machine.blind = machine.open.is_empty();
}

/// Windows notes neither.
pub(super) fn noted(batch: &[PathBuf]) -> Vec<Noted> {
    vec![Noted::default(); batch.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_says_where_the_folders_are() {
        let home = crate::sys::real(&std::env::home_dir().unwrap()).unwrap();
        let places = Places::of(home);
        // Somebody may have moved them.
        assert!(places.is_real() && places.folders.downloads.is_absolute() && places.folders.desktop.is_absolute(), "{:?}", places.folders);
    }

    #[test]
    fn a_running_program_is_seen() {
        let mut machine = Machine::default();
        look(&mut machine, &Places::of(std::env::temp_dir()));
        let own = std::env::current_exe().unwrap();
        assert!(machine.uses(&own) && machine.holds(&own) && machine.processes.contains(&std::process::id()));
        assert!(machine.runs(own.file_stem().unwrap().to_str().unwrap()));
    }
}
