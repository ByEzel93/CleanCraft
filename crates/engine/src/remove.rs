//! The only place in CleanCraft that removes anything. Files go to the Trash. These don't:
//! - What already lies in the Trash is deleted for good when a person empties it here.
//! - A system that Xcode's simulators run can't be moved, so Xcode's own tool deletes it.
//! - The copy of a cloud file on this Mac goes when the cloud surely has the file, and macOS fetches it again as soon as
//!   somebody opens it.
//! - An app that is made smaller is swapped for a smaller copy, and goes to the Trash as it was.
//! - A picture in the Photos app goes to that app's album "Recently Deleted", after macOS asked the person.
//! - macOS itself gives up what it calls purgeable when it is asked to.
//!
//! It is also the only place that takes something out of the Trash again: when a person wants a cleanup undone.
use crate::album;
use crate::drives;
use crate::machine::ask_long;
use crate::progress::Progress;
use crate::walk::Walker;
use block2::{Block, RcBlock};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_foundation::{NSFileManager, NSString, NSURL};
use objc2_photos::{PHAssetChangeRequest, PHPhotoLibrary, PHPhotosError};
use std::ffi::{CString, c_int, c_void};
use std::fmt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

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

#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// The app would not have passed macOS's check of its signature, or it doesn't pass it as it is.
    Unsound,
    /// macOS was asked to let the copy go, but it is still here.
    StillHere,
    /// macOS or the owner of the item forbids it.
    NotAllowed,
    /// Nobody gave the password macOS asked for.
    NoPassword,
    /// The person said no when Photos asked.
    Declined,
    /// It can't go back, because something else is there by now.
    Taken,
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
            Self::Unsound => f.write_str("its signature allows no change, so it stays as it was"),
            Self::StillHere => f.write_str("macOS kept it on this Mac"),
            Self::NotAllowed => f.write_str("macOS didn't allow it"),
            Self::NoPassword => f.write_str("needs the password"),
            Self::Declined => f.write_str("you kept it when Photos asked"),
            Self::Taken => f.write_str("a newer one is in its place"),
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

/// Whether a folder is a person's Trash: the one of a home folder, or their own one on another disk.
fn is_trash(folder: &Path) -> bool {
    let is = |path: &Path, name: &str| path.file_name().is_some_and(|n| n == name);
    is(folder, ".Trash") || (is(folder, &crate::startup::user().to_string()) && folder.parent().is_some_and(|p| is(p, ".Trashes")))
}

/// Takes what a cleanup moved to the Trash back to where it was. `number` is the one the disk knows it by; the number of
/// the disk itself changes with a restart. Nothing is ever replaced.
pub(crate) fn put_back(now: &Path, before: &Path, number: u64) -> Result<(), RemoveError> {
    check_way_back(now, before, number)?;
    let parent = before.parent().ok_or(RemoveError::OutsideRoot)?;
    if parent.symlink_metadata().is_err() {
        std::fs::create_dir_all(parent).map_err(told)?;
    }
    if parent.canonicalize().map_err(told)? != parent {
        return Err(RemoveError::Redirected);
    }
    let text = |p: &Path| CString::new(p.as_os_str().as_encoded_bytes()).map_err(|_| RemoveError::System("file name is not valid text".into()));
    let (from, to) = (text(now)?, text(before)?);
    // SAFETY: both are NUL-terminated and outlive the call. The flag makes it fail when something is in the way.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } == 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    Err(if error.kind() == std::io::ErrorKind::AlreadyExists { RemoveError::Taken } else { told(error) })
}

fn check_way_back(now: &Path, before: &Path, number: u64) -> Result<(), RemoveError> {
    let plain = |p: &Path| p.is_absolute() && !p.components().any(|c| matches!(c, Component::ParentDir));
    if !plain(now) || !plain(before) || !now.parent().is_some_and(is_trash) {
        return Err(RemoveError::OutsideRoot);
    }
    match now.symlink_metadata() {
        Ok(meta) if meta.ino() == number => {}
        Ok(_) => return Err(RemoveError::Gone),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return Err(RemoveError::NotAllowed),
        Err(_) => return Err(RemoveError::Gone),
    }
    if before.symlink_metadata().is_ok() { Err(RemoveError::Taken) } else { Ok(()) }
}

/// The same for things that need an administrator's password, as one script. Each `(now, before, number)` that went back
/// is told by its place in the list. Only what belongs to the administrator goes back this way: whatever else could have
/// been laid there by a program that wants to get into a folder it may not write to.
pub(crate) fn way_back(things: &[(&Path, &Path, u64)]) -> String {
    way_back_within(things, 0, may_ask_for)
}

fn way_back_within(things: &[(&Path, &Path, u64)], owner: u32, allowed: impl Fn(&Path) -> bool) -> String {
    let line = |(n, (now, before, number)): (usize, &(&Path, &Path, u64))| {
        let folder = before.parent().filter(|f| allowed(f) && f.canonicalize().is_ok_and(|real| real == *f))?;
        check_way_back(now, before, *number).ok()?;
        let [now, before, folder] = [now, before, &folder].map(|p| p.to_str().map(quoted));
        let (now, before, folder) = (now?, before?, folder?);
        let same =
            format!("[ \"$(/usr/bin/stat -f %i:%u {now} 2>/dev/null)\" = {number}:{owner} ] && [ -d {folder} ] && [ ! -e {before} ] && [ ! -L {before} ]");
        Some(format!("if {same}; then /bin/mv -n {now} {before} >/dev/null 2>&1 && [ ! -e {now} ] && echo \"moved {n}\"; fi\n"))
    };
    let script: String = things.iter().enumerate().filter_map(line).collect();
    if script.is_empty() { script } else { script + "true\n" }
}

/// Which lines of such a script did their work.
pub(crate) fn did_move(answer: &str, n: usize) -> bool {
    answer.lines().any(|l| l == format!("moved {n}"))
}

/// Deletes for good what lies directly in the Trash `root`. A folder that couldn't go completely stays complete.
pub(crate) fn delete_from_trash(path: &Path, root: &Path, expected: FileId) -> Result<(), RemoveError> {
    if !is_trash(root) || path.parent() != Some(root) {
        return Err(RemoveError::OutsideRoot);
    }
    check(path, root, expected)?;
    if !path.symlink_metadata().map_err(told)?.is_dir() {
        return std::fs::remove_file(path).map_err(told);
    }
    let seen = Walker::default().measure(path);
    if seen.denied > 0 || seen.held > 0 {
        return Err(RemoveError::NotAllowed);
    }
    open_folders(path, expected.dev)?;
    // It never follows a link.
    std::fs::remove_dir_all(path).map_err(told)
}

/// Some tools take the right to change their folders from everybody, which also keeps what is in them from going.
fn open_folders(top: &Path, disk: u64) -> Result<(), RemoveError> {
    let mut next = vec![top.to_path_buf()];
    while let Some(folder) = next.pop() {
        let meta = folder.symlink_metadata().map_err(told)?;
        if meta.dev() != disk || meta.uid() != crate::startup::user() {
            return Err(RemoveError::NotAllowed);
        }
        let mode = meta.permissions().mode();
        if mode & 0o700 != 0o700 {
            std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode | 0o700)).map_err(told)?;
        }
        let inside = std::fs::read_dir(&folder).map_err(told)?.flatten();
        next.extend(inside.filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()));
    }
    Ok(())
}

/// Has Xcode's own tool delete a system of the simulators for good. `path` is where macOS keeps it.
pub(crate) fn delete_simulator_system(id: &str, path: &Path, root: &Path, expected: FileId, progress: &Progress) -> Result<(), RemoveError> {
    const LONGEST: Duration = Duration::from_secs(120);
    check(path, root, expected)?;
    let start = Instant::now();
    let (well, said) = ask_long("/usr/bin/xcrun", &["simctl", "runtime", "delete", id], LONGEST, progress).ok_or(RemoveError::StillHere)?;
    if !well {
        return Err(said.lines().rfind(|l| !l.trim().is_empty()).map_or(RemoveError::StillHere, |l| RemoveError::System(l.trim().to_owned())));
    }
    // The tool only gives the order.
    while path.symlink_metadata().is_ok() {
        if start.elapsed() > LONGEST || progress.is_stopped() {
            return Err(RemoveError::StillHere);
        }
        std::thread::sleep(Duration::from_millis(500));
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

/// Moves what nobody has open in the folder `path` to the Trash, as one folder with the same name. The folder itself
/// and what is open stay where they are, so the app that works there goes on.
pub(crate) fn move_loose_to_trash(path: &Path, root: &Path, expected: FileId, is_open: impl Fn(&Path) -> bool) -> Result<(), RemoveError> {
    check(path, root, expected)?;
    let aside = Aside::take(path, &is_open)?;
    let end = FileId::of(&aside.folder).map_err(told).and_then(|id| move_to_trash(&aside.folder, &aside.bench, id));
    if end.is_err() {
        aside.put_back();
    }
    // Only works on an empty folder.
    let _ = std::fs::remove_dir(&aside.bench);
    end.map(drop)
}

/// The loose part of a folder, on its way out. It never leaves the disk it is on.
struct Aside {
    bench: PathBuf,
    folder: PathBuf,
    /// From where to where, in this order.
    moved: Vec<(PathBuf, PathBuf)>,
}

const BENCH: &str = ".CleanCraft-";

impl Aside {
    fn take(path: &Path, is_open: &impl Fn(&Path) -> bool) -> Result<Self, RemoveError> {
        // Kept, because a folder that is thrown away by itself would take the files with it.
        let bench = tempfile::Builder::new().prefix(BENCH).tempdir_in(path).map_err(told)?.keep();
        let folder = bench.join(path.file_name().ok_or(RemoveError::OutsideRoot)?);
        let mut aside = Self { bench, folder: folder.clone(), moved: Vec::new() };
        let made = std::fs::create_dir(&folder).map_err(told);
        if made.is_ok() {
            aside.loosen(path, &folder, is_open);
        }
        if aside.moved.is_empty() {
            aside.put_back();
            let _ = std::fs::remove_dir(&aside.bench);
            return Err(made.err().unwrap_or(RemoveError::InUse));
        }
        Ok(aside)
    }

    fn loosen(&mut self, from: &Path, to: &Path, is_open: &impl Fn(&Path) -> bool) {
        for entry in std::fs::read_dir(from).into_iter().flatten().flatten() {
            let (path, target) = (entry.path(), to.join(entry.file_name()));
            if path == self.bench {
                continue;
            }
            if !is_open(&path) {
                // What can't be moved stays, like what is open.
                if std::fs::rename(&path, &target).is_ok() {
                    self.moved.push((path, target));
                }
            } else if entry.file_type().is_ok_and(|t| t.is_dir()) && std::fs::create_dir(&target).is_ok() {
                self.loosen(&path, &target, is_open);
                let _ = std::fs::remove_dir(&target);
            }
        }
    }

    /// Everything goes back, and only empty folders are cleared away.
    fn put_back(&self) {
        for (from, to) in self.moved.iter().rev() {
            // The app may have made a new one meanwhile.
            if from.symlink_metadata().is_err() {
                let _ = std::fs::rename(to, from);
            }
        }
        let mut folders = vec![self.folder.clone()];
        let mut next = 0;
        while let Some(folder) = folders.get(next).cloned() {
            let inside = std::fs::read_dir(folder).into_iter().flatten().flatten();
            folders.extend(inside.filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()));
            next += 1;
        }
        folders.iter().rev().for_each(|f| drop(std::fs::remove_dir(f)));
    }
}

/// Things that need an administrator's password to go to the Trash, as one script, so that macOS asks once.
pub(crate) struct Handover {
    /// Empty when nothing may go.
    pub(crate) script: String,
    /// Where each one lands in the Trash.
    checked: Vec<Result<PathBuf, RemoveError>>,
}

/// Where a password may help: apps, what apps put into the folder for everyone, and the person's own home folder.
fn may_ask_for(root: &Path) -> bool {
    let home = std::env::home_dir().and_then(|h| h.canonicalize().ok());
    root.starts_with("/Applications")
        || root.starts_with("/Users/Shared")
        || root == Path::new("/private/var/log")
        || root == Path::new("/Users/Deleted Users")
        || (root.starts_with("/Library") && !root.starts_with("/Library/Apple"))
        || home.is_some_and(|h| root.starts_with(h))
}

/// A text as the shell reads it, whatever is in it.
pub(crate) fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// A name in the Trash that is neither there nor in `taken`.
fn free_name(trash: &Path, path: &Path, taken: &mut std::collections::HashSet<PathBuf>) -> Option<PathBuf> {
    let (stem, end) = (path.file_stem()?.to_str()?, path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    let names = (1..10_000).map(|n| trash.join(if n == 1 { format!("{stem}{end}") } else { format!("{stem} {n}{end}") }));
    names.into_iter().find(|to| to.symlink_metadata().is_err() && taken.insert(to.clone()))
}

impl Handover {
    /// For these `(path, root, id)`, in this order.
    pub(crate) fn new(things: &[(&Path, &Path, FileId)], trash: &Path) -> Self {
        Self::within(things, trash, may_ask_for)
    }

    fn within(things: &[(&Path, &Path, FileId)], trash: &Path, allowed: impl Fn(&Path) -> bool) -> Self {
        // Moving to another disk would be copying and deleting.
        let disk = FileId::of(trash).ok().map(|id| id.dev);
        let mut taken = std::collections::HashSet::new();
        let mut script = String::new();
        let mut line = |n: usize, (path, root, id): (&Path, &Path, FileId)| {
            check(path, root, id)?;
            if !allowed(root) || disk != Some(id.dev) {
                return Err(RemoveError::NotAllowed);
            }
            let landing = free_name(trash, path, &mut taken).ok_or(RemoveError::NotAllowed)?;
            let (from, to) = path
                .to_str()
                .zip(landing.to_str())
                .map(|(from, to)| (quoted(from), quoted(to)))
                .ok_or_else(|| RemoveError::System("file name is not valid text".into()))?;
            let stop = match root.file_name().and_then(|n| n.to_str()) {
                Some("LaunchDaemons") => format!("/bin/launchctl bootout system {from} >/dev/null 2>&1; "),
                Some("LaunchAgents") => format!("/bin/launchctl bootout gui/{} {from} >/dev/null 2>&1; ", crate::startup::user()),
                _ => String::new(),
            };
            // Looked at once more, now by the one who moves it.
            let same = format!("[ \"$(/usr/bin/stat -f %d:%i {from} 2>/dev/null)\" = {}:{} ] && [ ! -e {to} ] && [ ! -L {to} ]", id.dev, id.ino);
            script += &format!("if {same}; then {stop}/bin/mv -n {from} {to} >/dev/null 2>&1 && [ ! -e {from} ] && echo \"moved {n}\"; fi\n");
            Ok(landing)
        };
        let checked = things.iter().enumerate().map(|(n, thing)| line(n, *thing)).collect();
        // The last line's answer must not count for the whole script.
        script += if script.is_empty() { "" } else { "true\n" };
        Self { script, checked }
    }

    /// Where each one is now, or why it stayed, from what the script answered.
    pub(crate) fn end(self, answer: Option<&(bool, String)>) -> Vec<Result<PathBuf, RemoveError>> {
        // -128 is "User canceled.".
        let declined = answer.is_some_and(|(well, text)| !well && text.contains("(-128)"));
        let moved = |n: usize| answer.is_some_and(|(_, text)| did_move(text, n));
        let end = |(n, checked): (usize, Result<PathBuf, RemoveError>)| match checked {
            Ok(_) if declined => Err(RemoveError::NoPassword),
            Ok(_) if !moved(n) => Err(RemoveError::NotAllowed),
            other => other,
        };
        self.checked.into_iter().enumerate().map(end).collect()
    }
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
fn recover(root: &Path, more: u64, progress: &Progress) -> u64 {
    const NO_QUESTIONS: c_int = 1;
    const LONGEST: Duration = Duration::from_secs(10 * 60);
    let free = || crate::walk::free_space(root).unwrap_or_default();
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

/// CleanCraft's own copy of an app, on the disk of the app. Only this copy is ever cut down or thrown away.
pub(crate) struct Bench {
    folder: tempfile::TempDir,
    pub(crate) copy: PathBuf,
}

fn told(e: std::io::Error) -> RemoveError {
    if e.kind() == std::io::ErrorKind::PermissionDenied { RemoveError::NotAllowed } else { RemoveError::System(e.to_string()) }
}

impl Bench {
    /// An empty place for a copy of `app`.
    pub(crate) fn new(app: &Path) -> Result<Self, RemoveError> {
        let folder = tempfile::Builder::new().prefix("CleanCraft-").tempdir().map_err(told)?;
        let copy = folder.path().canonicalize().map_err(told)?.join(app.file_name().ok_or(RemoveError::Gone)?);
        Ok(Self { folder, copy })
    }

    /// Takes a folder out of the copy.
    pub(crate) fn drop_folder(&self, path: &Path) -> Result<(), RemoveError> {
        check(path, &self.copy, FileId::of(path).map_err(told)?)?;
        std::fs::remove_dir_all(path).map_err(told)
    }

    /// Throws away what a tool left beside the copy.
    pub(crate) fn tidy(&self) -> Result<(), RemoveError> {
        let folder = self.copy.parent().ok_or(RemoveError::Gone)?;
        let beside = std::fs::read_dir(folder).map_err(told)?.flatten().map(|e| e.path()).filter(|p| *p != self.copy);
        beside.into_iter().try_for_each(|path| {
            check(&path, folder, FileId::of(&path).map_err(told)?)?;
            std::fs::remove_file(path).map_err(told)
        })
    }

    /// Puts the copy where the app is, in one step, so that the app is never missing. The app as it was goes to the
    /// Trash; when that fails everything is as before.
    pub(crate) fn swap(self, app: &Path, root: &Path, expected: FileId) -> Result<(), RemoveError> {
        check(app, root, expected)?;
        trade(&self.copy, app).map_err(told)?;
        // From here on the app itself lies on the bench, so the bench may not be thrown away.
        let bench = self.folder.keep().canonicalize().map_err(told)?;
        if let Err(e) = move_to_trash(&self.copy, &bench, expected) {
            trade(&self.copy, app).map_err(told)?;
            return Err(e);
        }
        // Only works on an empty folder.
        let _ = std::fs::remove_dir(bench);
        Ok(())
    }
}

/// Lets two folders trade places in one step.
fn trade(a: &Path, b: &Path) -> std::io::Result<()> {
    let text = |p: &Path| std::ffi::CString::new(p.as_os_str().as_encoded_bytes());
    let (a, b) = (text(a)?, text(b)?);
    // SAFETY: both are NUL-terminated strings that outlive the call.
    if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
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

    /// Only asks. Nothing in the tests may start the recovery on a real disk.
    #[test]
    fn macos_guesses_what_it_could_give_up() {
        assert!(purgeable() < crate::walk::used_space(Path::new("/")).unwrap());
    }

    /// On a small disk image, where there is nothing to give up. macOS still uses what it was given after it has said
    /// that it is done, so this once ended the whole program.
    #[test]
    fn asking_for_room_ends_well_every_time() {
        let t = tempfile::tempdir().unwrap();
        let base = t.path().canonicalize().unwrap();
        let (image, disk) = (base.join("small.dmg"), base.join("disk"));
        let run = |args: &[&str]| assert!(std::process::Command::new("/usr/bin/hdiutil").args(args).status().unwrap().success());
        crate::images::make(&base, &["-size", "5m", "-fs", "HFS+", "-volname", "Small", image.to_str().unwrap()]);
        run(&["attach", "-quiet", "-nobrowse", "-noautoopen", "-mountpoint", disk.to_str().unwrap(), image.to_str().unwrap()]);
        for _ in 0..20 {
            recover(&disk, 1 << 20, &Progress::default());
        }
        run(&["detach", "-quiet", "-force", disk.to_str().unwrap()]);
    }
    use std::fs;
    use std::os::unix::fs::symlink;

    /// Stops before the Trash, so nothing here reaches the real one.
    #[test]
    fn what_is_open_stays_and_the_rest_can_come_back() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().canonicalize().unwrap().join("Browser");
        for file in ["Default/index", "Default/a", "Default/b", "Other/x"] {
            std::fs::create_dir_all(cache.join(file).parent().unwrap()).unwrap();
            std::fs::write(cache.join(file), file).unwrap();
        }
        let open = cache.join("Default/index");
        let is_open = |p: &Path| open.starts_with(p);
        let there = || ["Default/index", "Default/a", "Default/b", "Other/x"].map(|f| cache.join(f).exists());

        let aside = Aside::take(&cache, &is_open).unwrap();
        assert_eq!(there(), [true, false, false, false]);
        assert_eq!(aside.folder.file_name(), cache.file_name());
        assert!(aside.folder.join("Default/a").exists() && aside.folder.join("Other/x").exists());
        aside.put_back();
        std::fs::remove_dir(&aside.bench).unwrap();
        assert_eq!(there(), [true; 4]);
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 2);

        // Everything is open: nothing moves and nothing is left behind.
        assert_eq!(Aside::take(&cache, &|_: &Path| true).err(), Some(RemoveError::InUse));
        assert_eq!((there(), std::fs::read_dir(&cache).unwrap().count()), ([true; 4], 2));
    }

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

    /// The same script without a password, on a folder of this test and with a Trash of its own.
    #[test]
    fn the_script_moves_only_what_was_found() {
        let t = tempfile::tempdir().unwrap();
        let base = t.path().canonicalize().unwrap();
        let (root, trash) = (base.join("shared"), base.join("trash"));
        fs::create_dir_all(root.join("It's $HOME; `x`.app/Contents")).unwrap();
        fs::create_dir_all(&trash).unwrap();
        for file in ["helper.plist", "swapped", "sub"] {
            fs::write(root.join(file), file).unwrap();
        }
        fs::write(trash.join("helper.plist"), "from before").unwrap();
        let paths = ["It's $HOME; `x`.app", "helper.plist", "swapped", "gone"].map(|n| root.join(n));
        let id = |p: &PathBuf| FileId::of(p).unwrap_or(FileId { dev: 0, ino: 0 });
        let things: Vec<_> = paths.iter().map(|p| (p.as_path(), root.as_path(), id(p))).collect();
        assert!(Handover::new(&things, &trash).script.is_empty(), "a folder like this one never makes macOS ask");

        let plan = || Handover::within(&things, &trash, |_| true);
        let declined = plan().end(Some(&(false, "execution error: User canceled. (-128)".into())));
        assert_eq!(declined[0], Err(RemoveError::NoPassword));
        assert_eq!(declined[3], Err(RemoveError::Gone));

        let plan = plan();
        // Replaced between the check and the password.
        fs::rename(root.join("sub"), root.join("swapped")).unwrap();
        let answer = crate::machine::ask("/bin/sh", &["-c", &plan.script]).unwrap();
        assert!(answer.0);
        let landed = |name: &str| trash.join(name);
        assert_eq!(
            plan.end(Some(&answer)),
            [Ok(landed("It's $HOME; `x`.app")), Ok(landed("helper 2.plist")), Err(RemoveError::NotAllowed), Err(RemoveError::Gone)]
        );
        assert!(trash.join("It's $HOME; `x`.app/Contents").is_dir());
        assert_eq!(fs::read(trash.join("helper.plist")).unwrap(), b"from before");
        assert_eq!(fs::read(trash.join("helper 2.plist")).unwrap(), b"helper.plist");
        assert_eq!(fs::read(root.join("swapped")).unwrap(), b"sub");
    }

    #[test]
    fn what_was_thrown_away_goes_back_and_replaces_nothing() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().canonicalize().unwrap();
        let trash = home.join(".Trash");
        fs::create_dir_all(trash.join("folder/in it")).unwrap();
        for file in ["note", "newer", "It's; `x`"] {
            fs::write(trash.join(file), file).unwrap();
        }
        fs::write(home.join("newer"), "made since").unwrap();
        fs::write(home.join("loose"), "not in the Trash").unwrap();
        let number = |p: &Path| p.symlink_metadata().map_or(0, |m| m.ino());
        let back = |name: &str, to: &str| put_back(&trash.join(name), &home.join(to), number(&trash.join(name)));

        assert_eq!(back("folder", "Documents/work/folder"), Ok(()), "folders on the way are made again");
        assert!(home.join("Documents/work/folder/in it").is_dir());
        assert_eq!(back("newer", "newer"), Err(RemoveError::Taken));
        assert_eq!(fs::read(home.join("newer")).unwrap(), b"made since");
        assert_eq!(back("gone", "gone"), Err(RemoveError::Gone));
        assert_eq!(put_back(&trash.join("note"), &home.join("note"), 1), Err(RemoveError::Gone), "another file has its name");
        assert_eq!(put_back(&home.join("loose"), &home.join("b"), number(&home.join("loose"))), Err(RemoveError::OutsideRoot));
        symlink(home.join("Documents"), home.join("link")).unwrap();
        assert_eq!(back("note", "link/note"), Err(RemoveError::Redirected));
        assert_eq!(back("note", "note"), Ok(()));

        // The same with a password: without one here, and as if this user were the administrator.
        let (now, before) = (trash.join("It's; `x`"), home.join("It's; `x`"));
        let things = [(home.as_path(), home.as_path(), 0), (now.as_path(), before.as_path(), number(&now))];
        assert!(way_back(&things).is_empty() && way_back_within(&things, 0, |_| false).is_empty());
        let run = |owner| crate::machine::ask("/bin/sh", &["-c", &way_back_within(&things, owner, |_| true)]).unwrap().1;
        assert!(!did_move(&run(0), 1) && now.exists(), "it isn't the administrator's");
        assert!(did_move(&run(crate::startup::user()), 1) && before.exists() && !now.exists());
    }

    /// All in a folder of this test: this never goes near the real Trash.
    #[test]
    fn only_what_lies_in_the_trash_is_deleted() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().canonicalize().unwrap();
        let (trash, keep) = (home.join(".Trash"), home.join("Documents/keep"));
        for file in ["Documents/keep", ".Trash/old", ".Trash/mod/pkg@1/a.go", ".Trash/locked/a", ".Trash/locked/b"] {
            fs::create_dir_all(home.join(file).parent().unwrap()).unwrap();
            fs::write(home.join(file), file).unwrap();
        }
        symlink(keep.parent().unwrap(), trash.join("mod/link")).unwrap();
        // Go does this to what it downloads.
        fs::set_permissions(trash.join("mod/pkg@1"), fs::Permissions::from_mode(0o555)).unwrap();
        let lock = |on: &str| assert!(std::process::Command::new("/usr/bin/chflags").arg(on).arg(trash.join("locked/b")).status().unwrap().success());
        lock("uchg");
        let delete = |path: &Path, root: &Path| delete_from_trash(path, root, FileId::of(path).unwrap());

        assert_eq!(delete(&keep, keep.parent().unwrap()), Err(RemoveError::OutsideRoot));
        assert_eq!(delete(&keep, &trash), Err(RemoveError::OutsideRoot));
        assert_eq!(delete(&trash.join("mod/pkg@1"), &trash), Err(RemoveError::OutsideRoot));
        assert_eq!(delete_from_trash(&trash.join("old"), &trash, FileId::of(&keep).unwrap()), Err(RemoveError::Changed));
        assert_eq!(delete(&trash.join("old"), &trash), Ok(()));
        assert_eq!(delete(&trash.join("mod"), &trash), Ok(()));
        assert!(!trash.join("old").exists() && !trash.join("mod").exists() && keep.exists(), "a link's target stays");
        assert_eq!(delete(&trash.join("locked"), &trash), Err(RemoveError::NotAllowed));
        assert!(trash.join("locked/a").exists(), "it stays complete");
        lock("nouchg");
        assert_eq!(delete(&trash.join("locked"), &trash), Ok(()));
        assert_eq!(fs::read_dir(&trash).unwrap().count(), 0);
    }

    #[test]
    fn a_trash_is_known_by_its_place() {
        let own = |user: u32| format!("/Volumes/USB/.Trashes/{user}");
        assert!(is_trash(Path::new("/Users/me/.Trash")) && is_trash(Path::new(&own(crate::startup::user()))));
        for folder in ["/Users/me", "/Users/me/.Trash/old", "/Volumes/USB/.Trashes", "/Volumes/USB/501", &own(crate::startup::user() + 1)] {
            assert!(!is_trash(Path::new(folder)), "{folder}");
        }
    }

    #[test]
    fn a_password_opens_only_some_folders() {
        for folder in ["/Applications", "/Applications/Utilities", "/Library/LaunchDaemons"] {
            assert!(may_ask_for(Path::new(folder)), "{folder}");
        }
        for folder in ["/System/Library", "/Library/Apple/System", "/usr/local", "/private/var/db", "/Users/somebody-else", "/"] {
            assert!(!may_ask_for(Path::new(folder)), "{folder}");
        }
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
