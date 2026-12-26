//! How Linux desktops throw things away: a folder for the files and one for notes about where each came from, as
//! freedesktop.org describes it. Every file manager reads them.
use super::{Barrier, FileId, RemoveError, told};
use crate::progress::Progress;
use std::ffi::CString;
use std::fmt::Write as _;
use std::fs::DirBuilder;
use std::io::{self, ErrorKind, Write as _};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Where the files in the trash of a home folder are.
pub(crate) fn trash(home: &Path) -> PathBuf {
    let own = std::env::home_dir().is_some_and(|h| h == home);
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|data| own && data.is_absolute());
    data.unwrap_or_else(|| home.join(".local/share")).join("Trash/files")
}

/// The files of a trash, and the disk's top if it isn't the one of the home folder.
struct Bin {
    files: PathBuf,
    top: Option<PathBuf>,
}

fn disk(path: &Path) -> Option<u64> {
    path.ancestors().find_map(|p| p.symlink_metadata().ok()).map(|m| m.dev())
}

/// The person's own trash, also on the other disks. Never by way of a link, which could lead to somebody else's place.
pub(crate) fn bins(home: &Path) -> Vec<PathBuf> {
    let user = crate::sys::user().to_string();
    let others = crate::sys::other_disks().into_iter().flat_map(|disk| [disk.join(".Trash").join(&user), disk.join(format!(".Trash-{user}"))]);
    let all = std::iter::once(trash(home)).chain(others.map(|bin| bin.join("files")));
    all.filter(|bin| crate::sys::real(bin).is_ok_and(|real| real == *bin) && is_own(bin)).collect()
}

/// Whether the trash with these files belongs to this person. Its name alone says nothing on a disk that others use.
fn is_own(files: &Path) -> bool {
    let ours = |folder: &Path| folder.symlink_metadata().is_ok_and(|m| m.is_dir() && crate::sys::is_ours(&m));
    ours(files) && files.parent().is_some_and(ours)
}

/// Whether something may be deleted from the trash `root` for good.
pub(super) fn may_empty(path: &Path, root: &Path) -> Result<(), RemoveError> {
    // What another place shows here belongs there.
    if is_own(root) && !crate::sys::leads_elsewhere(path) { Ok(()) } else { Err(RemoveError::NotAllowed) }
}

/// The trash on the disk that `path` is on: moving to another disk would be copying and deleting.
fn bin_for(path: &Path, home: &Path) -> Option<Bin> {
    let disk_of = path.symlink_metadata().ok()?.dev();
    let files = trash(home);
    if disk(&files) == Some(disk_of) {
        return Some(Bin { files, top: None });
    }
    let top = path.ancestors().skip(1).take_while(|p| disk(p) == Some(disk_of)).last()?.to_path_buf();
    let user = crate::sys::user();
    // A folder for everybody has to be marked so that nobody can take what others threw away.
    let shared = top.join(".Trash");
    let sticky = shared.symlink_metadata().is_ok_and(|m| m.is_dir() && m.permissions().mode() & 0o1000 != 0);
    let own = if sticky { shared.join(user.to_string()) } else { top.join(format!(".Trash-{user}")) };
    Some(Bin { files: own.join("files"), top: Some(top) })
}

/// A path as the notes want it, with everything but plain letters written as `%20`.
fn encoded(path: &Path) -> String {
    let mut text = String::new();
    for byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(byte) {
            text.push(char::from(*byte));
        } else {
            let _ = write!(text, "%{byte:02X}");
        }
    }
    text
}

/// `2026-12-26T15:04:05`, by the clock on the wall.
fn now() -> String {
    let time = libc::time_t::try_from(crate::history::now()).unwrap_or_default();
    // SAFETY: `tm` is plain numbers and a pointer, for which zero is valid.
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both live during the call, and `parts` is writable.
    unsafe { libc::localtime_r(&raw const time, &raw mut parts) };
    let (year, month) = (parts.tm_year + 1900, parts.tm_mon + 1);
    format!("{year:04}-{month:02}-{:02}T{:02}:{:02}:{:02}", parts.tm_mday, parts.tm_hour, parts.tm_min, parts.tm_sec)
}

/// The note that belongs to something in a trash.
fn note_of(path: &Path) -> Option<PathBuf> {
    let mut name = path.file_name()?.to_owned();
    name.push(".trashinfo");
    Some(path.parent()?.parent()?.join("info").join(name))
}

/// On a disk that others use too, somebody may have made this folder before, to read or keep what is thrown into it.
fn keep_private(trash: &Path) -> io::Result<()> {
    let meta = trash.symlink_metadata()?;
    if !crate::sys::is_ours(&meta) {
        return Err(ErrorKind::PermissionDenied.into());
    }
    if meta.permissions().mode() & 0o022 != 0 {
        // Disks of Windows and cameras know no such rights, and then this does nothing.
        let _ = std::fs::set_permissions(trash, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

fn throw_into(path: &Path, bin: &Bin) -> io::Result<PathBuf> {
    let folder = |path: &Path| match DirBuilder::new().recursive(true).mode(0o700).create(path) {
        Ok(()) if path.symlink_metadata()?.is_dir() => Ok(()),
        Ok(()) => Err(io::Error::from(ErrorKind::NotADirectory)),
        Err(e) => Err(e),
    };
    let name = path.file_name().ok_or(ErrorKind::InvalidInput)?;
    let trash = bin.files.parent().ok_or(ErrorKind::InvalidInput)?;
    folder(trash)?;
    keep_private(trash)?;
    folder(&bin.files)?;
    folder(&trash.join("info"))?;
    let from = bin.top.as_ref().and_then(|top| path.strip_prefix(top).ok()).unwrap_or(path);
    let text = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", encoded(from), now());
    for n in 1..10_000 {
        let mut own = name.to_owned();
        if n > 1 {
            own.push(format!(".{n}"));
        }
        let landing = bin.files.join(own);
        let note = note_of(&landing).ok_or(ErrorKind::InvalidInput)?;
        // Who makes the note first has the name.
        let mut file = match std::fs::File::create_new(&note) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        match file.write_all(text.as_bytes()).and_then(|()| move_if_free(path, &landing)) {
            Ok(()) => return Ok(landing),
            Err(e) => {
                std::fs::remove_file(&note)?;
                // Something without a note lies there.
                if e.kind() != ErrorKind::AlreadyExists {
                    return Err(e);
                }
            }
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

pub(super) fn throw_away(path: &Path) -> Result<Option<PathBuf>, RemoveError> {
    // It would go to the trash as well, and whoever empties that also empties the place it leads to.
    if crate::sys::leads_elsewhere(path) {
        return Err(RemoveError::NotAllowed);
    }
    let home = std::env::home_dir().ok_or(RemoveError::NotAllowed)?;
    let bin = bin_for(path, &home).ok_or(RemoveError::Gone)?;
    throw_into(path, &bin).map(Some).map_err(told)
}

/// Clears away the note about something that is no longer in the trash.
pub(super) fn forget_note(path: &Path) {
    if path.symlink_metadata().is_err()
        && let Some(note) = note_of(path)
        // Not by way of a link, which could lead to somebody's other files.
        && note.parent().is_some_and(|info| info.symlink_metadata().is_ok_and(|m| m.is_dir()))
    {
        let _ = std::fs::remove_file(note);
    }
}

fn rename(from: &Path, to: &Path, how: u32) -> io::Result<()> {
    let text = |p: &Path| CString::new(p.as_os_str().as_bytes());
    let (from, to) = (text(from)?, text(to)?);
    // SAFETY: both are NUL-terminated strings that outlive the call.
    let answer = unsafe { libc::renameat2(libc::AT_FDCWD, from.as_ptr(), libc::AT_FDCWD, to.as_ptr(), how) };
    if answer == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Moves something on its disk, and fails when something else is in the way.
pub(super) fn move_if_free(from: &Path, to: &Path) -> io::Result<()> {
    rename(from, to, libc::RENAME_NOREPLACE)
}

/// Lets two folders trade places in one step.
pub(super) fn trade(a: &Path, b: &Path) -> io::Result<()> {
    rename(a, b, libc::RENAME_EXCHANGE)
}

/// Whether a folder holds the files of a person's trash: of their home folder, or their own one on another disk.
pub(super) fn is_trash(folder: &Path) -> bool {
    let name = |path: Option<&Path>| path.and_then(Path::file_name).and_then(|n| n.to_str()).map(str::to_owned).unwrap_or_default();
    let bin = folder.parent();
    let user = crate::sys::user();
    let own = name(bin) == format!(".Trash-{user}") || (name(bin) == user.to_string() && name(bin.and_then(Path::parent)) == ".Trash");
    folder.ends_with("Trash/files") || (folder.ends_with("files") && own)
}

/// Nothing is asked for with a password so far.
pub(super) fn may_ask_for(_: &Path) -> bool {
    false
}

/// Nothing here asks for a password to empty the Trash, so a folder of somebody else can't go from there. Tools that ran
/// as administrator leave some.
pub(super) fn barrier(top: &Path, disk: u64, user: u32) -> Barrier {
    let mut next = vec![top.to_path_buf()];
    while let Some(folder) = next.pop() {
        let Ok(meta) = folder.symlink_metadata() else { continue };
        if !meta.is_dir() {
            continue;
        }
        if meta.dev() != disk || meta.uid() != user {
            return Barrier::Closed;
        }
        let inside = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        next.extend(inside.filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()));
    }
    Barrier::None
}

/// Some tools take the right to change their folders from everybody, which also keeps what is in them from going.
pub(super) fn open_folders(top: &Path, disk: u64) -> Result<(), RemoveError> {
    let mut next = vec![top.to_path_buf()];
    while let Some(folder) = next.pop() {
        let meta = folder.symlink_metadata().map_err(told)?;
        if meta.dev() != disk || meta.uid() != crate::sys::user() {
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

/// Only Macs have the Photos app.
pub(crate) fn delete_from_photos(_: &[&Path]) -> Result<(), RemoveError> {
    Err(RemoveError::OutsideRoot)
}

/// Linux gives up its spare room by itself and counts it as free.
pub(crate) fn purgeable() -> u64 {
    0
}

pub(crate) fn free_purgeable(_: &Progress) -> u64 {
    0
}

/// The clouds of Linux keep whole copies.
pub(crate) fn leave_in_cloud(_: &Path, _: &Path, _: FileId) -> Result<(), RemoveError> {
    Err(RemoveError::NotInCloud)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_of_somebody_else_cant_go() {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("a/b")).unwrap();
        let (disk, user) = (t.path().symlink_metadata().unwrap().dev(), crate::sys::user());
        assert_eq!(barrier(t.path(), disk, user), Barrier::None);
        assert_eq!(barrier(t.path(), disk, user + 1), Barrier::Closed);
        assert_eq!(barrier(t.path(), disk + 1, user), Barrier::Closed);
    }

    #[test]
    fn what_is_thrown_away_can_be_found_again() {
        let t = tempfile::tempdir().unwrap();
        let home = crate::sys::real(t.path()).unwrap();
        let bin = || Bin { files: home.join(".local/share/Trash/files"), top: None };
        assert_eq!(bin_for(&home, &home).map(|b| b.files), Some(bin().files));
        // One that others could write to is closed first, and one of somebody else is never used.
        let trash = home.join(".local/share/Trash");
        std::fs::create_dir_all(&trash).unwrap();
        std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert_eq!(keep_private(Path::new("/usr")).map_err(|e| e.kind()), Err(ErrorKind::PermissionDenied));
        let file = home.join("çöp 1.txt");
        for content in ["first", "second"] {
            std::fs::write(&file, content).unwrap();
            throw_into(&file, &bin()).unwrap();
            assert!(!file.exists());
        }
        assert_eq!(trash.symlink_metadata().unwrap().permissions().mode() & 0o777, 0o700);
        let (first, second) = (bin().files.join("çöp 1.txt"), bin().files.join("çöp 1.txt.2"));
        assert_eq!([&first, &second].map(|f| std::fs::read_to_string(f).unwrap()), ["first", "second"]);
        let note = std::fs::read_to_string(note_of(&second).unwrap()).unwrap();
        let says: Vec<&str> = note.lines().collect();
        assert!(
            says[0] == "[Trash Info]" && says[1] == format!("Path={}/%C3%A7%C3%B6p%201.txt", encoded(&home)) && says[2].len() == "DeletionDate=".len() + 19
        );

        assert!(is_trash(&bin().files) && !is_trash(&home) && is_trash(&PathBuf::from(format!("/media/x/.Trash-{}/files", crate::sys::user()))));
        let number = FileId::of(&second).unwrap().ino;
        crate::remove::put_back(&second, &file, number).unwrap();
        assert!(std::fs::read_to_string(&file).unwrap() == "second" && !note_of(&second).unwrap().exists());
        let number = FileId::of(&first).unwrap();
        assert_eq!(crate::remove::put_back(&first, &file, number.ino), Err(RemoveError::Taken));
        crate::remove::delete_from_trash(&first, &bin().files, number).unwrap();
        assert!(!first.exists() && !note_of(&first).unwrap().exists());

        // A trash that says where its notes are by way of a link: what lies there isn't a note.
        let (papers, info) = (home.join("papers"), trash.join("info"));
        std::fs::create_dir(&papers).unwrap();
        std::fs::write(papers.join("old.trashinfo"), "mine").unwrap();
        std::fs::remove_dir(&info).unwrap();
        std::os::unix::fs::symlink(&papers, &info).unwrap();
        let old = bin().files.join("old");
        std::fs::write(&old, "old").unwrap();
        crate::remove::delete_from_trash(&old, &bin().files, FileId::of(&old).unwrap()).unwrap();
        assert!(!old.exists() && papers.join("old.trashinfo").exists());
        assert!(is_own(&bin().files) && !is_own(Path::new("/usr/share")));
        assert_eq!(may_empty(Path::new("/usr/share/x"), Path::new("/usr/share")), Err(RemoveError::NotAllowed));
    }
}
