//! How macOS throws things away, and what only a Mac has: purgeable space, pictures in Photos, copies of cloud files.
use super::{Barrier, FileId, RemoveError, check, told};
use crate::album;
use crate::drives;
use crate::progress::Progress;
use block2::{Block, RcBlock};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_foundation::{NSFileManager, NSString, NSURL};
use objc2_photos::{PHAssetChangeRequest, PHPhotoLibrary, PHPhotosError};
use std::ffi::{CString, c_int, c_void};
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

/// `NSFileWriteNoPermissionError`.
const NO_PERMISSION: isize = 513;

/// The rules know them by their places.
pub(crate) fn bins(_: &Path) -> Vec<PathBuf> {
    Vec::new()
}

/// Where the Trash of a home folder is.
pub(crate) fn trash(home: &Path) -> PathBuf {
    home.join(".Trash")
}

/// Moves something to the Trash, and says where it is now.
pub(super) fn throw_away(path: &Path) -> Result<Option<PathBuf>, RemoveError> {
    // Whoever runs the tests would find all of it in their own Trash.
    if cfg!(test) { throw_aside(path) } else { into_trash(path) }
}

/// A Trash for the tests, which goes together with the folder a test works in. Anything outside of such a folder stays.
fn throw_aside(path: &Path) -> Result<Option<PathBuf>, RemoveError> {
    let all = crate::sys::real(&std::env::temp_dir()).map_err(told)?;
    let own = path.strip_prefix(&all).ok().and_then(|rest| rest.components().next()).ok_or(RemoveError::OutsideRoot)?;
    let trash = all.join(own).join(".thrown/.Trash");
    std::fs::create_dir_all(&trash).map_err(told)?;
    let name = path.file_name().ok_or(RemoveError::OutsideRoot)?.to_string_lossy();
    for n in 1..1000 {
        let landing = trash.join(if n == 1 { name.to_string() } else { format!("{n} {name}") });
        match move_if_free(path, &landing) {
            Ok(()) => return Ok(Some(landing)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(told(e)),
        }
    }
    Err(RemoveError::Taken)
}

/// Has macOS do it.
fn into_trash(path: &Path) -> Result<Option<PathBuf>, RemoveError> {
    let text = path.to_str().ok_or_else(|| RemoveError::System("file name is not valid text".into()))?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    let mut landed = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut landed))
        .map_err(|e| if e.code() == NO_PERMISSION { RemoveError::NotAllowed } else { RemoveError::System(e.localizedDescription().to_string()) })?;
    Ok(landed.and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string())))
}

/// macOS notes at the folder itself where things came from, so there is nothing to clear away.
pub(super) fn forget_note(_: &Path) {}

fn rename(from: &Path, to: &Path, how: u32) -> io::Result<()> {
    let text = |p: &Path| CString::new(p.as_os_str().as_encoded_bytes());
    let (from, to) = (text(from)?, text(to)?);
    // SAFETY: both are NUL-terminated strings that outlive the call.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), how) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Moves something on its disk, and fails when something else is in the way.
pub(super) fn move_if_free(from: &Path, to: &Path) -> io::Result<()> {
    rename(from, to, libc::RENAME_EXCL)
}

/// Lets two folders trade places in one step.
pub(super) fn trade(a: &Path, b: &Path) -> io::Result<()> {
    rename(a, b, libc::RENAME_SWAP)
}

/// Whether a folder is a person's Trash: the one of a home folder, or their own one on another disk.
pub(super) fn is_trash(folder: &Path) -> bool {
    let is = |path: &Path, name: &str| path.file_name().is_some_and(|n| n == name);
    is(folder, ".Trash") || (is(folder, &crate::sys::user().to_string()) && folder.parent().is_some_and(|p| is(p, ".Trashes")))
}

/// Where a password may help: apps, what apps put into the folder for everyone, and the person's own home folder.
pub(super) fn may_ask_for(root: &Path) -> bool {
    let home = std::env::home_dir().and_then(|h| h.canonicalize().ok());
    root.starts_with("/Applications")
        || root.starts_with("/Users/Shared")
        || root == Path::new("/private/var/log")
        || root == Path::new("/Users/Deleted Users")
        || (root.starts_with("/Library") && !root.starts_with("/Library/Apple"))
        || home.is_some_and(|h| root.starts_with(h))
}

/// Nothing else has to be looked at here.
pub(super) fn may_empty(_: &Path, _: &Path) -> Result<(), RemoveError> {
    Ok(())
}

/// Whether somebody else's folder lets this person take things out of it.
fn is_open_to_all(folder: &Path, meta: &std::fs::Metadata) -> bool {
    meta.permissions().mode() & u32::from(libc::S_ISVTX) == 0 && crate::sys::may_change(folder)
}

/// What keeps `user` from deleting something. A file only needs the folder it lies in.
pub(super) fn barrier(top: &Path, disk: u64, user: u32) -> Barrier {
    // macOS answers this way about folders it keeps from everybody, while a folder of somebody else is just forbidden.
    let is_closed = |e: &io::Error| e.raw_os_error() == Some(libc::EPERM);
    let mut end = Barrier::None;
    let mut next = vec![top.to_path_buf()];
    while let Some(folder) = next.pop() {
        let meta = match folder.symlink_metadata() {
            Ok(meta) if meta.dev() == disk => meta,
            Err(e) if !is_closed(&e) => continue,
            _ => return Barrier::Closed,
        };
        if !meta.is_dir() {
            continue;
        }
        if meta.uid() != user && !is_open_to_all(&folder, &meta) {
            end = Barrier::Password;
        }
        match std::fs::read_dir(&folder) {
            Ok(inside) => next.extend(inside.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path())),
            Err(e) if is_closed(&e) => return Barrier::Closed,
            Err(_) => {}
        }
    }
    end
}

/// Some tools take the right to change their folders from everybody, which also keeps what is in them from going.
pub(super) fn open_folders(top: &Path, disk: u64) -> Result<(), RemoveError> {
    let mut next = vec![top.to_path_buf()];
    while let Some(folder) = next.pop() {
        let meta = folder.symlink_metadata().map_err(told)?;
        let mine = meta.uid() == crate::sys::user();
        if meta.dev() != disk || !(mine || is_open_to_all(&folder, &meta)) {
            return Err(RemoveError::NotAllowed);
        }
        let mode = meta.permissions().mode();
        if mine && mode & 0o700 != 0o700 {
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode | 0o700)).map_err(told)?;
        }
        let inside = std::fs::read_dir(&folder).map_err(told)?.flatten();
        next.extend(inside.filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()));
    }
    Ok(())
}

/// Has the Photos app delete pictures. macOS asks the person first. They lie in its album "Recently Deleted" for 30 days,
/// and with iCloud Photos they disappear from the other devices too.
pub(crate) fn delete_from_photos(pictures: &[&Path]) -> Result<(), RemoveError> {
    let ids: Vec<&str> = pictures.iter().filter_map(|p| album::id_of(p)).collect();
    if ids.is_empty() || ids.len() != pictures.len() {
        return Err(RemoveError::OutsideRoot);
    }
    let found = album::by_id(&ids).ok_or(RemoveError::NotAllowed)?;
    let change = RcBlock::new(move || {
        // SAFETY: macOS calls this once, as part of a change, where this may be asked for.
        unsafe { PHAssetChangeRequest::deleteAssets(ProtocolObject::from_ref(&*found)) }
    });
    // SAFETY: the block lives until the call returns, which is after macOS ran it.
    let end = unsafe { PHPhotoLibrary::sharedPhotoLibrary().performChangesAndWait_error(RcBlock::as_ptr(&change)) };
    end.map_err(|e| match PHPhotosError(e.code()) {
        PHPhotosError::UserCancelled => RemoveError::Declined,
        PHPhotosError::AccessUserDenied => RemoveError::NotAllowed,
        _ => RemoveError::System(e.localizedDescription().to_string()),
    })
}

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn CSDiskSpaceGetRecoveryEstimate(volume: *const NSURL) -> u64;
    fn CSDiskSpaceStartRecovery(
        volume: *const NSURL,
        needed: u64,
        options: c_int,
        operation: *mut *mut AnyObject,
        queue: *const c_void,
        end: &Block<dyn Fn(u8, u64, *mut AnyObject)>,
    );
    fn dispatch_get_global_queue(class: isize, flags: usize) -> *const c_void;
}

/// How much room macOS would give up on the startup disk, as it guesses itself.
pub(crate) fn purgeable() -> u64 {
    let disk = NSURL::fileURLWithPath(&NSString::from_str("/"));
    // SAFETY: `disk` is held during the call, and is the same object in both worlds.
    unsafe { CSDiskSpaceGetRecoveryEstimate(&raw const *disk) }
}

/// Asks macOS to give up what it calls purgeable, and says how much room that made. macOS chooses what goes. It may do
/// nothing it would have to ask a person about, so the snapshots of Time Machine stay.
pub(crate) fn free_purgeable(progress: &Progress) -> u64 {
    recover(Path::new("/"), purgeable(), progress)
}

/// Has macOS make `more` room on the disk at `root`.
pub(super) fn recover(root: &Path, more: u64, progress: &Progress) -> u64 {
    const NO_QUESTIONS: c_int = 1;
    const LONGEST: Duration = Duration::from_secs(10 * 60);
    let free = || crate::sys::disk_of(root).map_or(0, |disk| disk.free);
    let before = free();
    let disk = NSURL::fileURLWithPath(&NSString::from_str(&root.to_string_lossy()));
    let (send, receive) = channel();
    let end = RcBlock::new(move |_: u8, _: u64, _: *mut AnyObject| {
        // Nobody listens any more once it took too long.
        let _ = send.send(());
    });
    // SAFETY: the arguments are the ones Apple documents. The function copies the block, and it keeps its own hold on
    // the disk. It could also name the operation, to cancel it. Apple's header says that the caller has to release that
    // name, but the function has already done so itself, and it uses the name once more after calling the block. Who
    // follows the header ends the program, so it isn't asked for.
    unsafe {
        let queue = dispatch_get_global_queue(0, 0);
        CSDiskSpaceStartRecovery(&raw const *disk, before.saturating_add(more), NO_QUESTIONS, std::ptr::null_mut(), queue, &end);
    }
    let start = Instant::now();
    while receive.recv_timeout(Duration::from_millis(200)) == Err(RecvTimeoutError::Timeout) {
        // What macOS has begun it brings to an end by itself.
        if progress.is_stopped() || start.elapsed() > LONGEST {
            break;
        }
    }
    free().saturating_sub(before)
}

/// Lets go of this Mac's copy of a cloud file. The file stays in the cloud and in its folder.
pub(crate) fn leave_in_cloud(path: &Path, root: &Path, expected: FileId) -> Result<(), RemoveError> {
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

    /// The only test that uses the real Trash. It takes back what it threw there.
    #[test]
    fn macos_says_where_something_landed() {
        let t = tempfile::tempdir().unwrap();
        let file = crate::sys::real(t.path()).unwrap().join("cleancraft test.txt");
        std::fs::write(&file, "text").unwrap();
        let number = FileId::of(&file).unwrap().ino;
        let landed = into_trash(&file).unwrap().unwrap();
        assert!(!file.exists() && landed.parent().is_some_and(is_trash), "{landed:?}");
        crate::remove::put_back(&landed, &file, number).unwrap();
        assert!(file.exists() && !landed.exists());
    }

    /// Only asks. Nothing in the tests may start the recovery on a real disk.
    #[test]
    fn macos_guesses_what_it_could_give_up() {
        assert!(purgeable() < crate::sys::disk_of(Path::new("/")).unwrap().used());
    }

    /// On a small disk image, where there is nothing to give up. macOS still uses what it was given after it has said
    /// that it is done, so this once ended the whole program.
    #[test]
    fn asking_for_room_ends_well_every_time() {
        let t = tempfile::tempdir().unwrap();
        let base = crate::sys::real(t.path()).unwrap();
        let (image, disk) = (base.join("small.dmg"), base.join("disk"));
        let run = |args: &[&str]| assert!(std::process::Command::new("/usr/bin/hdiutil").args(args).status().unwrap().success());
        crate::images::make(&base, &["-size", "5m", "-fs", "HFS+", "-volname", "Small", image.to_str().unwrap()]);
        run(&["attach", "-quiet", "-nobrowse", "-noautoopen", "-mountpoint", disk.to_str().unwrap(), image.to_str().unwrap()]);
        for _ in 0..20 {
            recover(&disk, 1 << 20, &Progress::default());
        }
        run(&["detach", "-quiet", "-force", disk.to_str().unwrap()]);
    }
}
