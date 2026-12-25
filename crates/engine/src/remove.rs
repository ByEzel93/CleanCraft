//! The only place in CleanCraft that removes anything. Files go to the Trash. The one exception is the copy of a cloud
//! file on this Mac: it goes when the cloud surely has the file, and macOS fetches it again as soon as somebody opens it.
use crate::drives;
use objc2_foundation::{NSFileManager, NSString, NSURL};
use std::fmt;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

/// Identity captured during a scan and checked again right before removal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileId {
    pub dev: u64,
    pub ino: u64,
}

impl FileId {
    pub fn of(path: &Path) -> std::io::Result<Self> {
        let m = std::fs::symlink_metadata(path)?;
        Ok(Self { dev: m.dev(), ino: m.ino() })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RemoveError {
    /// The path is not inside the folder its rule is allowed to touch.
    OutsideRoot,
    /// A parent folder is a symlink, so the real target is somewhere else.
    Redirected,
    /// The item was replaced since the scan.
    Changed,
    Gone,
    /// Something opened it after the scan.
    InUse,
    /// It was one of two equal or similar ones, and the other is gone or was changed.
    LastCopy,
    /// The cloud doesn't have it as it is here, or a person wants to keep it on this Mac.
    NotInCloud,
    /// macOS was asked to let the copy go, but it is still here.
    StillHere,
    /// macOS or the owner of the item forbids it.
    NotAllowed,
    System(String),
}

impl fmt::Display for RemoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutsideRoot => f.write_str("outside the folder its rule covers"),
            Self::Redirected => f.write_str("a parent folder points somewhere else"),
            Self::Changed => f.write_str("changed since the scan"),
            Self::Gone => f.write_str("no longer there"),
            Self::InUse => f.write_str("opened since the scan"),
            Self::LastCopy => f.write_str("the other one is gone or was changed"),
            Self::NotInCloud => f.write_str("not safely in the cloud"),
            Self::StillHere => f.write_str("macOS kept it on this Mac"),
            Self::NotAllowed => f.write_str("macOS didn't allow it"),
            Self::System(e) => f.write_str(e),
        }
    }
}

/// `NSFileWriteNoPermissionError`.
const NO_PERMISSION: isize = 513;

fn check(path: &Path, root: &Path, expected: FileId) -> Result<(), RemoveError> {
    let plain = |p: &Path| p.is_absolute() && !p.components().any(|c| matches!(c, Component::ParentDir));
    if !plain(path) || !plain(root) || path == root || !path.starts_with(root) {
        return Err(RemoveError::OutsideRoot);
    }
    let parent = path.parent().ok_or(RemoveError::OutsideRoot)?;
    if parent.canonicalize().map_err(|_| RemoveError::Gone)? != parent {
        return Err(RemoveError::Redirected);
    }
    match FileId::of(path) {
        Ok(id) if id == expected => Ok(()),
        Ok(_) => Err(RemoveError::Changed),
        Err(_) => Err(RemoveError::Gone),
    }
}

/// Moves `path`, which must be strictly inside `root`, to the Trash.
/// Returns where it ended up so the action can be undone.
pub fn move_to_trash(path: &Path, root: &Path, expected: FileId) -> Result<Option<PathBuf>, RemoveError> {
    check(path, root, expected)?;
    let text = path.to_str().ok_or_else(|| RemoveError::System("file name is not valid text".into()))?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    let mut landed = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut landed))
        .map_err(|e| if e.code() == NO_PERMISSION { RemoveError::NotAllowed } else { RemoveError::System(e.localizedDescription().to_string()) })?;
    Ok(landed.and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string())))
}

/// Lets go of this Mac's copy of a cloud file. The file stays in the cloud and in its folder.
pub fn leave_in_cloud(path: &Path, root: &Path, expected: FileId) -> Result<(), RemoveError> {
    check(path, root, expected)?;
    if !drives::state(path).safe || drives::is_pinned(path, root) {
        return Err(RemoveError::NotInCloud);
    }
    let text = path.to_str().ok_or_else(|| RemoveError::System("file name is not valid text".into()))?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    NSFileManager::defaultManager().evictUbiquitousItemAtURL_error(&url).map_err(|e| RemoveError::System(e.localizedDescription().to_string()))?;
    // The app of the cloud may take a moment.
    for _ in 0..50 {
        if drives::is_online_only(path) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err(RemoveError::StillHere)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    #[test]
    fn refuses_unsafe_targets() {
        let t = tempfile::tempdir().unwrap();
        let base = t.path().canonicalize().unwrap();
        let root = base.join("root");
        let other = base.join("other");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("keep"), b"x").unwrap();
        fs::write(root.join("junk"), b"x").unwrap();
        symlink(&other, root.join("hop")).unwrap();

        let id = |p: &Path| FileId::of(p).unwrap();
        let junk = root.join("junk");
        let keep = other.join("keep");
        assert_eq!(check(&junk, &root, id(&junk)), Ok(()));
        assert_eq!(check(&root, &root, id(&root)), Err(RemoveError::OutsideRoot));
        assert_eq!(check(&keep, &root, id(&keep)), Err(RemoveError::OutsideRoot));
        let dotted = root.join("../other/keep");
        assert_eq!(check(&dotted, &root, id(&keep)), Err(RemoveError::OutsideRoot));
        let hop = root.join("hop/keep");
        assert_eq!(check(&hop, &root, id(&keep)), Err(RemoveError::Redirected));
        assert_eq!(check(&junk, &root, id(&keep)), Err(RemoveError::Changed));
    }

    #[test]
    fn a_copy_stays_when_no_cloud_has_the_file() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().canonicalize().unwrap();
        let file = root.join("only here");
        fs::write(&file, b"x").unwrap();
        assert_eq!(leave_in_cloud(&file, &root, FileId::of(&file).unwrap()), Err(RemoveError::NotInCloud));
        assert_eq!(fs::read(&file).unwrap(), b"x");
    }
}
