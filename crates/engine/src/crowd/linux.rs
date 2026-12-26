//! Linux desktops don't say which programs have a window. What is open is still seen: see `machine`.
use super::OpenApp;
use crate::sys;
use std::path::Path;

pub(super) fn running() -> Vec<(bool, OpenApp)> {
    Vec::new()
}

/// Asks a program to end, as a shutdown does.
pub(super) fn quit(process: i32) -> bool {
    sys::end(process.cast_unsigned(), false)
}

pub(super) fn is_open(process: i32) -> bool {
    sys::program_of(process.cast_unsigned()).is_some()
}

pub(crate) fn front() -> Option<i32> {
    None
}

pub(crate) fn is_open_at(app: &Path) -> bool {
    sys::processes().into_iter().any(|(process, _)| sys::program_of(process).is_some_and(|p| p.starts_with(app)))
}

/// Has the file manager open its window with the details of a file.
pub(crate) fn show_info(path: &Path) {
    sys::ask_file_manager("ShowItemProperties", path);
}
