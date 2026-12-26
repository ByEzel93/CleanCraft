//! Programs from Flatpak, and apps in one file. What the packages of the system brought stays with the system.
use super::Program;
use super::boxed::{self, Store};
use crate::cleanup::Item;
use crate::machine::{Machine, Places, ask_long, opened};
use crate::progress::Progress;
use crate::startup::WorkError;
use crate::walk::Walker;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn stores(places: &Places) -> Vec<Store> {
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|data| places.is_real() && data.is_absolute());
    let own = data.unwrap_or_else(|| places.home.join(".local/share")).join("flatpak");
    let mut all = vec![Store { folder: own, for_all: false, word: Some("--user") }];
    if places.is_real() {
        all.push(Store { folder: "/var/lib/flatpak".into(), for_all: true, word: Some("--system") });
        // Some keep apps on another disk as well.
        let more = opened(Path::new("/etc/flatpak/installations.d")).filter_map(|file| std::fs::read_to_string(file).ok());
        let folders: Vec<PathBuf> =
            more.flat_map(|text| text.lines().filter_map(|l| l.trim().strip_prefix("Path=").map(PathBuf::from)).collect::<Vec<_>>()).collect();
        all.extend(folders.into_iter().map(|folder| Store { folder, for_all: true, word: None }));
    }
    all
}

pub(super) fn installed(places: &Places, machine: &Machine, walker: &Walker) -> Vec<Program> {
    boxed::installed(&stores(places), &crate::lists::language(), machine, walker)
}

pub(super) fn leftovers(places: &Places, machine: &Machine, walker: &Walker) -> Vec<Item> {
    let mut found = boxed::leftovers(&places.home, &stores(places), machine, walker);
    found.extend(boxed::images(&places.home, machine, walker));
    found
}

pub(super) fn is_there(key: &str, places: &Places) -> bool {
    boxed::words(&stores(places), key).is_some()
}

/// Flatpak has the desktop ask for the password if somebody has to give one.
pub(super) fn remove(key: &str, places: &Places, progress: &Progress) -> Result<(), WorkError> {
    let words = boxed::words(&stores(places), key).ok_or(WorkError::Unfinished)?;
    match ask_long("flatpak", &words.each_ref().map(String::as_str), Duration::from_secs(30 * 60), progress) {
        Some((true, _)) => Ok(()),
        Some((false, text)) if text.contains("not allowed") || text.contains("Not authorized") => Err(WorkError::NoPassword),
        _ => Err(WorkError::Unfinished),
    }
}
