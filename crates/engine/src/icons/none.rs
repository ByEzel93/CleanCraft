//! Nobody is asked for icons here yet, so the pages draw their own.
use std::path::{Path, PathBuf};

pub(super) const PLAIN_FOLDER: &str = "/";

pub(super) fn app_of(_: &str) -> Option<PathBuf> {
    None
}

pub(super) fn picture(_: &Path) -> Option<Vec<u8>> {
    None
}
