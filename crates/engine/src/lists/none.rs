//! These lists aren't read here yet.
use super::Entry;
use cleancraft_core::protection::Recent;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub(crate) fn logins() -> Vec<PathBuf> {
    Vec::new()
}

pub(crate) fn remove_login(_: &Path) -> bool {
    false
}

pub(crate) fn entries(_: Recent, _: &Path) -> Option<Vec<Entry>> {
    None
}

pub(crate) fn forget(_: Recent, _: &HashSet<&str>, _: &Path) -> Option<HashSet<String>> {
    None
}
