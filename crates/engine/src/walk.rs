//! Parallel directory walker built on `getattrlistbulk(2)`, which returns names and
//! metadata for many entries per syscall instead of one `lstat` per file.

use crate::progress::Progress;
use rayon::prelude::*;
use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::{CString, OsStr};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, Once, PoisonError};

const CMN_NAME: u32 = 0x0000_0001;
const CMN_DEVID: u32 = 0x0000_0002;
const CMN_OBJTYPE: u32 = 0x0000_0008;
const CMN_MODTIME: u32 = 0x0000_0400;
const CMN_ACCESSMASK: u32 = 0x0002_0000;
const CMN_FLAGS: u32 = 0x0004_0000;
const CMN_FILEID: u32 = 0x0200_0000;
const CMN_ERROR: u32 = 0x2000_0000;
const CMN_RETURNED: u32 = 0x8000_0000;
const DIR_MOUNTSTATUS: u32 = 0x0000_0004;
const FILE_LINKCOUNT: u32 = 0x0000_0001;
const FILE_ALLOCSIZE: u32 = 0x0000_0004;
const FILE_DATALENGTH: u32 = 0x0000_0200;
const EXT_CLONEID: u32 = 0x0000_0100;
const EXT_CLONE_REFCNT: u32 = 0x0000_1000;
const FSOPT_ATTR_CMN_EXTENDED: u64 = 0x20;
const MNT_IS_MOUNTPOINT: u32 = 0x1;
/// Locked by its owner or by macOS, or only in the cloud: UF_IMMUTABLE, UF_APPEND, UF_DATAVAULT,
/// SF_IMMUTABLE, SF_APPEND, SF_RESTRICTED, SF_NOUNLINK and SF_DATALESS.
const HELD: u32 = 0x2 | 0x4 | 0x80 | 0x0002_0000 | 0x0004_0000 | 0x0008_0000 | 0x0010_0000 | DATALESS;
/// Only its name and size are here; the rest is in the cloud: SF_DATALESS.
const DATALESS: u32 = 0x4000_0000;
const BUF_LEN: usize = 128 * 1024;

thread_local! {
    // u64 elements keep the buffer 8-byte aligned.
    static BUF: RefCell<Vec<u64>> = RefCell::new(vec![0; BUF_LEN / 8]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    File,
    Dir,
    Symlink,
    Other,
}

#[derive(Debug)]
pub struct Entry<'a> {
    pub name: &'a OsStr,
    pub kind: Kind,
    pub dev: i32,
    pub ino: u64,
    /// Seconds since the Unix epoch.
    pub modified: i64,
    pub links: u32,
    /// Bytes allocated on disk, not logical length.
    pub allocated: u64,
    /// Logical length; 0 for folders.
    pub len: u64,
    pub is_mount: bool,
    /// The same for files that are clones of each other and share their room on disk; 0 for all others.
    pub clone: u64,
    /// Locked, or only in the cloud.
    pub held: bool,
    /// Only in the cloud. Of such a folder nobody has seen the inside on this Mac.
    pub online_only: bool,
    /// Somebody may run it, or, for a folder, open it.
    pub runs: bool,
}

unsafe extern "C" {
    fn setiopolicy_np(iotype: i32, scope: i32, policy: i32) -> i32;
}

/// Looking must not change anything: the kernel neither downloads files that are only in the cloud nor
/// notes when we read one.
fn leave_no_traces() {
    static ONCE: Once = Once::new();
    // SAFETY: plain integers; IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES and IOPOL_TYPE_VFS_ATIME_UPDATES,
    // IOPOL_SCOPE_PROCESS, ..._OFF.
    ONCE.call_once(|| unsafe {
        setiopolicy_np(3, 0, 1);
        setiopolicy_np(2, 0, 1);
    });
}

/// Lets the kernel ask the cloud for what `work` needs. Only for listing folders, and only in this thread.
pub(crate) fn with_cloud<T>(work: impl FnOnce() -> T) -> T {
    let allow = |policy: i32| {
        // SAFETY: plain integers; IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES and IOPOL_SCOPE_THREAD.
        unsafe { setiopolicy_np(3, 1, policy) }
    };
    leave_no_traces();
    allow(2);
    let done = work();
    allow(0);
    done
}

impl Entry<'_> {
    /// It has a second name or a clone: removing only this one frees nothing.
    pub fn shares_room(&self) -> bool {
        self.links > 1 || self.clone != 0
    }
}

struct Cursor<'a> {
    rec: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let out = self.rec.get(self.at..self.at + N)?.try_into().ok()?;
        self.at += N;
        Some(out)
    }
    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_ne_bytes)
    }
    fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_ne_bytes)
    }
    /// The next value if the kernel gave one, else 0.
    fn u32_if(&mut self, given: bool) -> Option<u32> {
        if given { self.u32() } else { Some(0) }
    }
    fn u64_if(&mut self, given: bool) -> Option<u64> {
        if given { self.u64() } else { Some(0) }
    }
}

/// Decodes one record. `None` means the kernel could not describe the entry.
fn parse(rec: &[u8]) -> Option<Entry<'_>> {
    let mut c = Cursor { rec, at: 4 };
    let common = c.u32()?;
    let _vol = c.u32()?;
    let dir = c.u32()?;
    let file = c.u32()?;
    let extended = c.u32()?;
    if c.u32_if(common & CMN_ERROR != 0)? != 0 {
        return None;
    }
    let mut e = Entry {
        name: OsStr::new(""),
        kind: Kind::Other,
        dev: 0,
        ino: 0,
        modified: 0,
        links: 1,
        allocated: 0,
        len: 0,
        is_mount: false,
        clone: 0,
        held: false,
        online_only: false,
        runs: false,
    };
    if common & CMN_NAME != 0 {
        let base = c.at;
        let offset = c.u32()? as i32;
        let len = c.u32()? as usize; // includes the trailing NUL
        let start = base.checked_add_signed(offset as isize)?;
        e.name = OsStr::from_bytes(rec.get(start..start + len.checked_sub(1)?)?);
    }
    e.dev = c.u32_if(common & CMN_DEVID != 0)? as i32;
    e.kind = match c.u32_if(common & CMN_OBJTYPE != 0)? {
        1 => Kind::File,
        2 => Kind::Dir,
        5 => Kind::Symlink,
        _ => Kind::Other,
    };
    if common & CMN_MODTIME != 0 {
        e.modified = c.u64()? as i64;
        c.u64()?;
    }
    e.runs = c.u32_if(common & CMN_ACCESSMASK != 0)? & 0o111 != 0;
    let flags = c.u32_if(common & CMN_FLAGS != 0)?;
    e.held = flags & HELD != 0;
    e.online_only = flags & DATALESS != 0;
    e.ino = c.u64_if(common & CMN_FILEID != 0)?;
    e.is_mount = c.u32_if(dir & DIR_MOUNTSTATUS != 0)? & MNT_IS_MOUNTPOINT != 0;
    if file & FILE_LINKCOUNT != 0 {
        e.links = c.u32()?;
    }
    e.allocated = c.u64_if(file & FILE_ALLOCSIZE != 0)?;
    e.len = c.u64_if(file & FILE_DATALENGTH != 0)?;
    let id = c.u64_if(extended & EXT_CLONEID != 0)?;
    if c.u32_if(extended & EXT_CLONE_REFCNT != 0)? > 1 {
        e.clone = id;
    }
    (!e.name.is_empty()).then_some(e)
}

/// Calls `visit` for each direct child. Never follows a symlink at `path`.
/// `visit` must not call `list_dir` itself. Returns how many entries were unreadable.
pub fn list_dir(path: &Path, mut visit: impl FnMut(Entry<'_>)) -> io::Result<u64> {
    leave_no_traces();
    let c_path = CString::new(path.as_os_str().as_bytes())?;
    let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    // SAFETY: `c_path` is a NUL-terminated string that outlives the call.
    let raw = unsafe { libc::open(c_path.as_ptr(), flags) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` was just opened, is valid and has no other owner.
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    // SAFETY: `attrlist` is plain integers, for which zero is valid.
    let mut attrs: libc::attrlist = unsafe { std::mem::zeroed() };
    attrs.bitmapcount = 5;
    attrs.commonattr = CMN_RETURNED | CMN_ERROR | CMN_NAME | CMN_DEVID | CMN_OBJTYPE | CMN_MODTIME | CMN_ACCESSMASK | CMN_FLAGS | CMN_FILEID;
    attrs.dirattr = DIR_MOUNTSTATUS;
    attrs.fileattr = FILE_LINKCOUNT | FILE_ALLOCSIZE | FILE_DATALENGTH;
    attrs.forkattr = EXT_CLONEID | EXT_CLONE_REFCNT;

    BUF.with_borrow_mut(|buf| {
        let mut unreadable = 0;
        loop {
            // SAFETY: `attrs` is initialised and `buf` is BUF_LEN writable, 8-byte aligned bytes.
            let n = unsafe { libc::getattrlistbulk(fd.as_raw_fd(), (&raw mut attrs).cast(), buf.as_mut_ptr().cast(), BUF_LEN, FSOPT_ATTR_CMN_EXTENDED) };
            if n < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(err);
            }
            if n == 0 {
                return Ok(unreadable);
            }
            // SAFETY: `buf` holds BUF_LEN initialised bytes and is not written while `bytes` lives.
            let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), BUF_LEN) };
            let mut at = 0;
            for _ in 0..n {
                let mut head = Cursor { rec: bytes, at };
                let len = head.u32().unwrap_or(0) as usize;
                let Some(rec) = bytes.get(at..at + len).filter(|r| r.len() >= 4) else {
                    return Err(io::ErrorKind::InvalidData.into());
                };
                match parse(rec) {
                    Some(entry) => visit(entry),
                    None => unreadable += 1,
                }
                at += len;
            }
        }
    })
}

/// What macOS says about the disk `path` is on.
fn disk_of(path: &Path) -> Option<libc::statfs> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: `statfs` is plain integers and characters, for which zero is valid.
    let mut disk: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is a NUL-terminated string and `disk` a writable `statfs`; both outlive the call.
    let answered = unsafe { libc::statfs(path.as_ptr(), &raw mut disk) } == 0;
    answered.then_some(disk)
}

/// The space in use on the disk `path` is on, with everything that shares its room.
pub fn used_space(path: &Path) -> Option<u64> {
    disk_of(path).map(|disk| disk.f_blocks.saturating_sub(disk.f_bavail) * u64::from(disk.f_bsize))
}

/// The space that is free there right now, without what macOS could give up.
pub(crate) fn free_space(path: &Path) -> Option<u64> {
    disk_of(path).map(|disk| disk.f_bavail * u64::from(disk.f_bsize))
}

/// The connected disks that can be written to and that Finder shows, without the startup disk. It takes what macOS
/// already knows, so a network disk that is gone can't hold it up.
pub(crate) fn other_disks() -> Vec<PathBuf> {
    // SAFETY: without room for an answer it only says how many disks there are.
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    // One may be connected meanwhile.
    let mut disks: Vec<libc::statfs> = Vec::with_capacity(usize::try_from(count).unwrap_or_default() + 4);
    let Ok(room) = libc::c_int::try_from(disks.capacity() * size_of::<libc::statfs>()) else { return Vec::new() };
    // SAFETY: there is `room` for whole entries, and macOS says how many of them it wrote.
    unsafe {
        let written = libc::getfsstat(disks.as_mut_ptr(), room, libc::MNT_NOWAIT);
        disks.set_len(usize::try_from(written).unwrap_or_default().min(disks.capacity()));
    }
    let fits = |flags: u32| flags & libc::MNT_LOCAL as u32 != 0 && flags & (libc::MNT_RDONLY | libc::MNT_DONTBROWSE) as u32 == 0;
    let place = |disk: &libc::statfs| {
        let name: Vec<u8> = disk.f_mntonname.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
        PathBuf::from(std::ffi::OsString::from_vec(name))
    };
    let mut found: Vec<PathBuf> = disks.iter().filter(|d| fits(d.f_flags)).map(place).filter(|p| p.starts_with("/Volumes")).collect();
    found.sort();
    found
}

/// Whether a disk is connected to this Mac, not reached over the network.
pub(crate) fn is_local_disk(path: &Path) -> bool {
    disk_of(path).is_some_and(|disk| disk.f_flags & libc::MNT_LOCAL as u32 != 0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub bytes: u64,
    pub files: u64,
    /// Folders or entries that could not be read, usually for lack of permission.
    pub denied: u64,
    /// Entries that are locked or only in the cloud, and disks mounted in there.
    pub held: u64,
    /// Newest modification time seen, in Unix seconds.
    pub newest: i64,
}

impl Usage {
    pub(crate) fn merge(self, o: Self) -> Self {
        Self {
            bytes: self.bytes + o.bytes,
            files: self.files + o.files,
            denied: self.denied + o.denied,
            held: self.held + o.held,
            newest: self.newest.max(o.newest),
        }
    }
}

/// Measures trees in parallel. One walker counts what several files share once.
#[derive(Default)]
pub struct Walker {
    /// Files with more than one name, and clones, by disk and number.
    seen_links: Mutex<HashSet<(i32, u64)>>,
    seen_clones: Mutex<HashSet<(i32, u64)>>,
    files_done: AtomicU64,
    /// Items measured so far; also carries the request to stop.
    pub progress: Progress,
}

impl Walker {
    pub fn files_done(&self) -> u64 {
        self.files_done.load(Relaxed)
    }

    pub(crate) fn add_files(&self, files: u64) {
        self.files_done.fetch_add(files, Relaxed);
    }

    /// Lets everything be counted again.
    pub(crate) fn forget_links(&self) {
        for seen in [&self.seen_links, &self.seen_clones] {
            seen.lock().unwrap_or_else(PoisonError::into_inner).clear();
        }
    }

    /// Bytes this entry adds, or 0 if another link to it or a clone of it was already counted.
    pub fn count_file(&self, e: &Entry<'_>) -> u64 {
        let new = |seen: &Mutex<HashSet<_>>, id| seen.lock().unwrap_or_else(PoisonError::into_inner).insert((e.dev, id));
        let first = (e.links < 2 || new(&self.seen_links, e.ino)) && (e.clone == 0 || new(&self.seen_clones, e.clone));
        if first { e.allocated } else { 0 }
    }

    /// Total size below `path`. Stays on one volume and never follows symlinks.
    pub fn measure(&self, path: &Path) -> Usage {
        if self.progress.is_stopped() {
            return Usage::default();
        }
        let mut total = Usage::default();
        let mut dirs: Vec<PathBuf> = Vec::new();
        let listed = list_dir(path, |e| {
            total.held += u64::from(e.held || e.is_mount);
            if e.kind == Kind::Dir {
                if !e.is_mount {
                    dirs.push(path.join(e.name));
                }
            } else {
                total.files += 1;
                total.bytes += self.count_file(&e);
                total.newest = total.newest.max(e.modified);
            }
        });
        total.denied += listed.unwrap_or(1);
        self.add_files(total.files);
        dirs.par_iter().map(|d| self.measure(d)).reduce(Usage::default, Usage::merge).merge(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{MetadataExt, symlink};

    #[test]
    fn matches_lstat_and_ignores_links() {
        let t = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("big"), vec![1u8; 500_000]).unwrap();
        fs::create_dir_all(t.path().join("a/b")).unwrap();
        fs::write(t.path().join("a/one"), vec![1u8; 10_000]).unwrap();
        fs::write(t.path().join("a/b/çöp"), vec![1u8; 70_000]).unwrap();
        fs::hard_link(t.path().join("a/one"), t.path().join("a/again")).unwrap();
        symlink(outside.path(), t.path().join("escape")).unwrap();

        let blocks = |p: &str| fs::symlink_metadata(t.path().join(p)).unwrap().blocks() * 512;
        let usage = Walker::default().measure(t.path());
        assert_eq!(usage.bytes, blocks("a/one") + blocks("a/b/çöp") + blocks("escape"));
        assert_eq!(usage.files, 4);
        assert_eq!(usage.denied, 0);
        let mut lengths = Vec::new();
        list_dir(&t.path().join("a"), |e| lengths.push((e.name.to_owned(), e.len))).unwrap();
        lengths.sort();
        assert_eq!(lengths, [("again".into(), 10_000), ("b".into(), 0), ("one".into(), 10_000)]);
    }

    /// `cp -c` makes clones: files that share their room until one is changed.
    #[test]
    fn clones_are_counted_once() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("a"), vec![1u8; 500_000]).unwrap();
        let one = Walker::default().measure(t.path()).bytes;
        for name in ["b", "c"] {
            let done = std::process::Command::new("/bin/cp").arg("-c").args([t.path().join("a"), t.path().join(name)]).status().unwrap();
            assert!(done.success());
        }
        fs::write(t.path().join("own"), vec![1u8; 500_000]).unwrap();
        assert_eq!(Walker::default().measure(t.path()).bytes, 2 * one);
    }

    #[test]
    fn locked_files_are_noticed() {
        let t = tempfile::tempdir().unwrap();
        for name in ["open", "locked"] {
            fs::write(t.path().join(name), b"x").unwrap();
        }
        let lock = |flag: &str| std::process::Command::new("/usr/bin/chflags").arg(flag).arg(t.path().join("locked")).status().unwrap();
        assert!(lock("uchg").success());
        let mut found = Vec::new();
        list_dir(t.path(), |e| found.push((e.name.to_owned(), e.held))).unwrap();
        let held = Walker::default().measure(t.path()).held;
        assert!(lock("nouchg").success());
        found.sort();
        assert_eq!((found, held), (vec![("locked".into(), true), ("open".into(), false)], 1));
    }

    #[test]
    fn reading_leaves_no_trace() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("a");
        fs::write(&path, b"x").unwrap();
        list_dir(t.path(), |_| {}).unwrap();
        // macOS notes the first reading after a change.
        let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        fs::File::open(&path).unwrap().set_times(fs::FileTimes::new().set_accessed(long_ago)).unwrap();
        fs::read(&path).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().atime(), 1_000_000);
    }

    #[test]
    fn lists_more_entries_than_one_buffer_holds() {
        let t = tempfile::tempdir().unwrap();
        for i in 0..5_000 {
            fs::write(t.path().join(format!("a-fairly-long-file-name-{i:06}")), b"").unwrap();
        }
        let mut names = HashSet::new();
        list_dir(t.path(), |e| {
            names.insert(e.name.to_owned());
        })
        .unwrap();
        assert_eq!(names.len(), 5_000);
    }

    #[test]
    fn refuses_a_symlinked_root() {
        let t = tempfile::tempdir().unwrap();
        let link = t.path().join("link");
        symlink("/usr", &link).unwrap();
        assert_eq!(Walker::default().measure(&link), Usage { denied: 1, ..Usage::default() });
    }
}
