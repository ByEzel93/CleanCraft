//! What macOS says about folders and disks. Folders are read with `getattrlistbulk(2)`, which returns names and metadata
//! for many entries per syscall instead of one `lstat` per file.
use super::Disk;
pub use super::unix::real;
pub(crate) use super::unix::{ahead, end, identity, is_marked_to_run, keep_apart, may_change, room, taste, touched, user, without_window};
use crate::walk::{Entry, Kind};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    NSNumber, NSProcessInfo, NSProcessInfoThermalState, NSString, NSURL, NSURLVolumeAvailableCapacityForImportantUsageKey, NSURLVolumeAvailableCapacityKey,
};
use std::cell::RefCell;
use std::ffi::{CStr, CString, OsStr};
use std::fs::Metadata;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::macos::fs::MetadataExt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::Once;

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

/// The page of its settings with what starts at login.
pub(crate) const LOGIN_SETTINGS: &str = "x-apple.systempreferences:com.apple.LoginItems-Settings.extension";

/// Whether the system says which files are open. lsof lists them.
pub(crate) const TELLS_WHAT_IS_OPEN: bool = true;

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
    e.dev = c.u32_if(common & CMN_DEVID != 0)? as i32 as u64;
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
pub(crate) fn disk_of(path: &Path) -> Option<Disk> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: `statfs` is plain integers and characters, for which zero is valid.
    let mut disk: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is a NUL-terminated string and `disk` a writable `statfs`; both outlive the call.
    let answered = unsafe { libc::statfs(path.as_ptr(), &raw mut disk) } == 0;
    let bytes = |blocks: u64| blocks * u64::from(disk.f_bsize);
    answered.then(|| Disk { whole: bytes(disk.f_blocks), free: bytes(disk.f_bavail), local: disk.f_flags & libc::MNT_LOCAL as u32 != 0 })
}

/// Where the disk with the home folder starts.
pub fn main_disk(home: &Path) -> PathBuf {
    home.ancestors().last().unwrap_or(home).to_path_buf()
}

/// The name of the startup disk. macOS keeps a link to it among the other disks.
pub fn main_disk_name() -> Option<String> {
    let mut all = std::fs::read_dir("/Volumes").ok()?.flatten();
    let own = all.find(|e| std::fs::read_link(e.path()).is_ok_and(|to| to == Path::new("/")))?;
    Some(own.file_name().to_string_lossy().into_owned())
}

/// The disk under `/Volumes` that a path is on.
pub(crate) fn other_disk(path: &Path) -> Option<PathBuf> {
    let name = path.strip_prefix("/Volumes").ok()?.components().next()?;
    Some(Path::new("/Volumes").join(name))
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

/// `27.0`; empty when macOS doesn't say.
pub(crate) fn version() -> String {
    let about = plist::Value::from_file("/System/Library/CoreServices/SystemVersion.plist").ok().and_then(plist::Value::into_dictionary);
    about.and_then(|a| a.get("ProductVersion")?.as_string().map(str::to_owned)).unwrap_or_default()
}

/// What macOS wrote down at a file under this name.
pub(crate) fn note(path: &Path, name: &CStr) -> Option<Vec<u8>> {
    let path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
    let mut note = vec![0u8; 512];
    // SAFETY: both names are NUL-terminated and the length given is that of the buffer.
    let len = unsafe { libc::getxattr(path.as_ptr(), name.as_ptr(), note.as_mut_ptr().cast(), note.len(), 0, libc::XATTR_NOFOLLOW) };
    note.truncate(usize::try_from(len).ok()?);
    Some(note)
}

/// What macOS counts as free for something important, but not as free.
pub(crate) fn purgeable(disk: &Path) -> u64 {
    let room = |key| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(disk.to_str()?));
        let mut value = None;
        // SAFETY: both keys stand for numbers, and the value is only used as one after a look at its class.
        unsafe { url.getResourceValue_forKey_error(&mut value, key) }.ok()?;
        value?.downcast::<NSNumber>().ok().map(|n| n.unsignedLongLongValue())
    };
    // SAFETY: constants of macOS.
    let keys = unsafe { [NSURLVolumeAvailableCapacityForImportantUsageKey, NSURLVolumeAvailableCapacityKey] };
    let [all, free] = keys.map(|key| room(key).unwrap_or(0));
    all.saturating_sub(free)
}

/// Whether macOS itself says that memory is short.
pub(crate) fn memory_is_short() -> bool {
    let (mut level, mut size) = (0_i32, size_of::<i32>());
    // SAFETY: the name is a constant with a zero at its end, `level` has room for the `size` bytes that are written.
    let answered =
        unsafe { libc::sysctlbyname(c"kern.memorystatus_vm_pressure_level".as_ptr(), (&raw mut level).cast(), &raw mut size, std::ptr::null_mut(), 0) };
    // 1 is normal, 2 a warning, 4 critical.
    answered == 0 && level > 1
}

/// So hot that macOS holds the processor back.
pub(crate) fn is_hot() -> bool {
    matches!(NSProcessInfo::processInfo().thermalState(), NSProcessInfoThermalState::Serious | NSProcessInfoThermalState::Critical)
}

/// Low Power Mode is on.
pub(crate) fn is_saving() -> bool {
    NSProcessInfo::processInfo().isLowPowerModeEnabled()
}

/// Somebody locked it in Finder.
pub(crate) fn is_locked(meta: &Metadata) -> bool {
    meta.st_flags() & libc::UF_IMMUTABLE != 0
}

/// The file a process runs. What it calls itself may be anything.
pub(crate) fn program_of(process: u32) -> Option<PathBuf> {
    let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer is as large as said, and macOS writes no more than that.
    let length = unsafe { libc::proc_pidpath(process.cast_signed(), path.as_mut_ptr().cast(), path.len() as u32) };
    path.truncate(usize::try_from(length).ok().filter(|n| *n > 0)?);
    Some(PathBuf::from(std::ffi::OsString::from_vec(path)))
}

/// Where the app with this bundle id is, as macOS knows it.
pub(crate) fn app_with_id(id: &str) -> Option<PathBuf> {
    let url = NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(id))?;
    Some(PathBuf::from(url.path()?.to_string()))
}

/// Has macOS open something, as `open` does.
pub(crate) fn open(args: &[&OsStr]) -> io::Result<()> {
    std::process::Command::new("/usr/bin/open").args(args).status().map(drop)
}

/// Shows a file in Finder.
pub(crate) fn reveal(path: &Path) -> io::Result<()> {
    open(&[OsStr::new("-R"), path.as_os_str()])
}
