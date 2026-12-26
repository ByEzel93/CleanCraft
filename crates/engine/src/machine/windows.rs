//! How Windows says what runs. It has no list of open files, but it doesn't let go of an open file either: moving one
//! fails, and the file stays.
use super::{Machine, Noted, Places};
use crate::sys;
use std::path::{Path, PathBuf};

/// Windows keeps caches in the home folder.
pub(super) fn user_cache(_: &Path) -> Option<PathBuf> {
    None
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
    fn a_running_program_is_seen() {
        let mut machine = Machine::default();
        look(&mut machine, &Places::of(std::env::temp_dir()));
        let own = std::env::current_exe().unwrap();
        assert!(machine.uses(&own) && machine.holds(&own) && machine.processes.contains(&std::process::id()));
        assert!(machine.runs(own.file_stem().unwrap().to_str().unwrap()));
    }
}
