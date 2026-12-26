//! Lets CleanCraft wait in the menu bar from the moment the person logs in: a small file for macOS, which the
//! Performance page lists like any other.
use crate::history;
use crate::remove::{FileId, RemoveError, move_to_trash};
use std::io;
use std::path::{Path, PathBuf};

pub const BUNDLE_ID: &str = "io.github.byezel93.cleancraft";

fn file(home: &Path) -> PathBuf {
    home.join("Library/LaunchAgents").join(format!("{BUNDLE_ID}.plist"))
}

/// The program to start, if it is one that stays where it is: part of an app, and not one that is only being built
/// or runs from a disk image.
pub(crate) fn program() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?.canonicalize().ok()?;
    let app = program.ancestors().find(|p| p.extension().is_some_and(|x| x == "app"))?;
    let folder = app.parent()?;
    let own = std::env::home_dir().is_some_and(|h| folder == h.join("Applications"));
    (own || folder == Path::new("/Applications")).then_some(program)
}

pub(crate) fn is_on(home: &Path) -> bool {
    file(home).is_file()
}

/// Takes effect at the next login.
pub(crate) fn turn_on(home: &Path, program: &Path) -> io::Result<()> {
    let text = program.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    let list = plist::Dictionary::from_iter([
        ("Label", plist::Value::from(BUNDLE_ID)),
        ("ProgramArguments", vec![text.into(), "--background".into()].into()),
        ("RunAtLoad", true.into()),
        ("ProcessType", "Interactive".into()),
        ("LimitLoadToSessionType", "Aqua".into()),
        ("AssociatedBundleIdentifiers", vec![plist::Value::from(BUNDLE_ID)].into()),
    ]);
    let mut bytes = Vec::new();
    plist::Value::from(list).to_writer_xml(&mut bytes).map_err(io::Error::other)?;
    history::replace(&file(home), &String::from_utf8_lossy(&bytes))
}

/// CleanCraft itself goes on running.
pub(crate) fn turn_off(home: &Path) -> Result<(), RemoveError> {
    let file = file(home);
    let Ok(id) = FileId::of(&file) else { return Ok(()) };
    move_to_trash(&file, file.parent().unwrap_or(home), id).map(drop)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn the_file_starts_cleancraft_in_the_background() {
        let home = tempfile::tempdir().unwrap();
        assert!(!is_on(home.path()) && program().is_none(), "a test is no app");
        turn_on(home.path(), Path::new("/Applications/CleanCraft.app/Contents/MacOS/cleancraft")).unwrap();
        assert!(is_on(home.path()));
        let list = plist::Value::from_file(file(home.path())).unwrap();
        let words: Vec<_> = list.as_dictionary().unwrap()["ProgramArguments"].as_array().unwrap().iter().filter_map(|w| w.as_string()).collect();
        assert_eq!(words, ["/Applications/CleanCraft.app/Contents/MacOS/cleancraft", "--background"]);
        assert!(std::process::Command::new("/usr/bin/plutil").arg("-lint").arg(file(home.path())).output().unwrap().status.success());
    }
}
