//! What Windows says about folders and disks. Folders are read with `GetFileInformationByHandleEx`, which returns names,
//! sizes and numbers of many files at once.
use super::Disk;
use crate::remove::FileId;
use crate::walk::{Entry, Kind};
use std::cell::RefCell;
use std::ffi::{CStr, OsStr, OsString};
use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::{FileExt, MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
    STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink};
use windows::core::{GUID, Interface, PCWSTR};
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_BOTH_DIR_INFO, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileIdBothDirectoryInfo, GetDiskFreeSpaceExW, GetDriveTypeW, GetFileInformationByHandle,
    GetFileInformationByHandleEx, GetLogicalDrives, GetVolumeInformationW,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, GetProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTimeEx};
use windows_sys::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const BUF_LEN: usize = 128 * 1024;

/// How many seconds the clock on the wall is ahead of the world's at that moment, summer time included.
pub(crate) fn ahead(time: i64) -> i64 {
    // Windows counts in steps of 100 nanoseconds, from 1601 on.
    const SECOND: i64 = 10_000_000;
    const EPOCH: i64 = 11_644_473_600;
    let Some(steps) = time.checked_add(EPOCH).and_then(|t| t.checked_mul(SECOND)).filter(|t| *t >= 0) else { return 0 };
    let world = FILETIME { dwLowDateTime: steps as u32, dwHighDateTime: (steps >> 32) as u32 };
    let (mut parts, mut local, mut wall) = (SYSTEMTIME::default(), SYSTEMTIME::default(), world);
    // SAFETY: all of them live through the calls, and no time zone means the one of this PC.
    let done = unsafe {
        FileTimeToSystemTime(&world, &mut parts) != 0
            && SystemTimeToTzSpecificLocalTimeEx(std::ptr::null(), &parts, &mut local) != 0
            && SystemTimeToFileTime(&local, &mut wall) != 0
    };
    let wall = i64::from(wall.dwHighDateTime) << 32 | i64::from(wall.dwLowDateTime);
    if done { (wall - steps) / SECOND } else { 0 }
}

/// The page of its settings with what starts at login.
pub(crate) const LOGIN_SETTINGS: &str = "ms-settings:startupapps";

/// Whether the system says which files are open. Here only the app knows that has a file open, so what belongs to an open
/// app stays. The tests bring lists of their own.
pub(crate) const TELLS_WHAT_IS_OPEN: bool = cfg!(test);

/// Only its name and size are here; the rest is in the cloud.
const ONLINE: u32 = FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN;
/// The bit of a tag that says that the thing only leads to another one: links and mounted disks.
const LEADS_AWAY: u32 = 0x2000_0000;
/// Smaller files aren't asked for their other names: that means opening each one.
const WORTH_ASKING: u64 = 1024 * 1024;

thread_local! {
    // u64 elements keep the buffer 8-byte aligned.
    static BUF: RefCell<Vec<u64>> = RefCell::new(vec![0; BUF_LEN / 8]);
}

/// A path as Windows reads it, with a zero at its end. Its shell doesn't take `/` between folders.
pub(crate) fn wide(path: &Path) -> Vec<u16> {
    path.components().collect::<PathBuf>().as_os_str().encode_wide().chain([0]).collect()
}

/// Opens the thing itself, never what it leads to, and keeps nobody else from using it.
fn open_as(path: &Path, access: u32) -> io::Result<File> {
    let mut how = OpenOptions::new();
    how.access_mode(access).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE);
    how.custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).open(path)
}

fn about(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut about = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open during the call, and `about` is writable and outlives it.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut about) } == 0 { Err(io::Error::last_os_error()) } else { Ok(about) }
}

fn both(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

/// What tells a file from every other, whatever its name is.
pub(crate) fn identity(path: &Path) -> io::Result<FileId> {
    let about = about(&open_as(path, FILE_READ_ATTRIBUTES)?)?;
    Ok(FileId { dev: about.dwVolumeSerialNumber.into(), ino: both(about.nFileIndexHigh, about.nFileIndexLow) })
}

/// Windows counts tenths of a millionth of a second from the year 1601.
fn unix(time: i64) -> i64 {
    time / 10_000_000 - 11_644_473_600
}

/// Calls `visit` for each direct child. Never follows a link at `path`. `visit` must not call `list_dir` itself.
/// Returns how many entries were unreadable.
pub fn list_dir(path: &Path, mut visit: impl FnMut(Entry<'_>)) -> io::Result<u64> {
    let folder = open_as(path, FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES)?;
    let own = about(&folder)?;
    if own.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 || path.symlink_metadata()?.file_type().is_symlink() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    let dev = own.dwVolumeSerialNumber.into();
    BUF.with_borrow_mut(|buf| {
        loop {
            // SAFETY: the handle is open, and `buf` is BUF_LEN writable, 8-byte aligned bytes.
            let more = unsafe { GetFileInformationByHandleEx(folder.as_raw_handle(), FileIdBothDirectoryInfo, buf.as_mut_ptr().cast(), BUF_LEN as u32) };
            if more == 0 {
                const NO_MORE_FILES: i32 = 18;
                let end = io::Error::last_os_error();
                return if end.raw_os_error() == Some(NO_MORE_FILES) { Ok(0) } else { Err(end) };
            }
            // SAFETY: `buf` holds BUF_LEN initialised bytes and is not written while `bytes` lives.
            let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), BUF_LEN) };
            let mut at = 0;
            loop {
                let Some(record) = bytes.get(at..).filter(|r| r.len() >= size_of::<FILE_ID_BOTH_DIR_INFO>()) else {
                    return Err(io::ErrorKind::InvalidData.into());
                };
                // SAFETY: there are enough bytes for one, and it is plain numbers, for which every value is valid.
                let one = unsafe { record.as_ptr().cast::<FILE_ID_BOTH_DIR_INFO>().read_unaligned() };
                let start = std::mem::offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
                let name = record.get(start..start + one.FileNameLength as usize).unwrap_or_default();
                let name: Vec<u16> = name.as_chunks::<2>().0.iter().map(|c| u16::from_ne_bytes(*c)).collect();
                let name = OsString::from_wide(&name);
                if name != "." && name != ".." {
                    visit(entry(path, &name, &one, dev));
                }
                if one.NextEntryOffset == 0 {
                    break;
                }
                at += one.NextEntryOffset as usize;
            }
        }
    })
}

fn entry<'a>(folder: &Path, name: &'a OsString, one: &FILE_ID_BOTH_DIR_INFO, dev: u64) -> Entry<'a> {
    let has = |mark: u32| one.FileAttributes & mark != 0;
    // Of these Windows writes the tag where the size of other notes would be.
    let kind = if has(FILE_ATTRIBUTE_REPARSE_POINT) && one.EaSize & LEADS_AWAY != 0 {
        Kind::Symlink
    } else if has(FILE_ATTRIBUTE_DIRECTORY) {
        Kind::Dir
    } else {
        Kind::File
    };
    let allocated = if kind == Kind::File { u64::try_from(one.AllocationSize).unwrap_or_default() } else { 0 };
    let online_only = has(ONLINE);
    let links = || open_as(&folder.join(name), FILE_READ_ATTRIBUTES).and_then(|f| about(&f)).map_or(1, |a| a.nNumberOfLinks);
    Entry {
        name,
        kind,
        dev,
        ino: one.FileId.cast_unsigned(),
        modified: unix(one.LastWriteTime),
        links: if allocated >= WORTH_ASKING && !online_only { links() } else { 1 },
        allocated,
        len: if kind == Kind::Dir { 0 } else { u64::try_from(one.EndOfFile).unwrap_or_default() },
        is_mount: false,
        clone: 0,
        held: online_only,
        online_only,
        runs: true,
    }
}

/// What a file takes on its disk, or nearly so: Windows gives room in pieces of four kilobytes.
pub(crate) fn room(meta: &Metadata) -> u64 {
    if meta.file_attributes() & ONLINE != 0 { 0 } else { meta.file_size().next_multiple_of(4096) }
}

/// Reads from the middle of a file.
pub(crate) fn taste(file: &File, piece: &mut [u8], at: u64) -> io::Result<usize> {
    file.seek_read(piece, at)
}

/// Where a path really leads, without links, written as people write it. What Windows answers begins with `\\?\`, which
/// neither its own shell nor many programs take.
pub fn real(path: &Path) -> io::Result<PathBuf> {
    let real = path.canonicalize()?;
    let plain = real.to_str().and_then(|p| p.strip_prefix(r"\\?\")).filter(|p| p.as_bytes().get(1) == Some(&b':')).map(PathBuf::from);
    Ok(plain.unwrap_or(real))
}

/// The top of the disk a path is on, like `C:\`.
fn top(path: &Path) -> Option<PathBuf> {
    path.ancestors().last().filter(|top| top.has_root()).map(Path::to_path_buf)
}

pub(crate) fn disk_of(path: &Path) -> Option<Disk> {
    const REMOTE: u32 = 4;
    let top = wide(&top(path)?);
    let (mut free, mut whole) = (0, 0);
    // SAFETY: `top` ends in zero, both numbers are writable, and Windows allows null for the one nobody asks for.
    let answered = unsafe { GetDiskFreeSpaceExW(top.as_ptr(), &raw mut free, &raw mut whole, std::ptr::null_mut()) } != 0;
    // SAFETY: `top` ends in zero and outlives the call.
    answered.then(|| Disk { whole, free, local: unsafe { GetDriveTypeW(top.as_ptr()) } != REMOTE })
}

/// Where the disk with the home folder starts.
pub fn main_disk(home: &Path) -> PathBuf {
    home.ancestors().last().unwrap_or(home).to_path_buf()
}

/// Disks go by their letter here.
pub fn main_disk_name() -> Option<String> {
    None
}

/// The connected disk that a path is on.
pub(crate) fn other_disk(path: &Path) -> Option<PathBuf> {
    other_disks().into_iter().find(|disk| path.starts_with(disk))
}

/// Where Windows keeps one of its folders for the person.
pub(crate) fn known_folder(folder: &GUID) -> Option<PathBuf> {
    // SAFETY: the text is Windows' own and has to be given back once it was copied.
    let path = unsafe {
        let text = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None).ok()?;
        let path = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast_const().cast()));
        path?
    };
    real(Path::new(&path)).ok()
}

/// The connected disks that can be written to, without the one Windows runs from.
pub(crate) fn other_disks() -> Vec<PathBuf> {
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    const READ_ONLY: u32 = 0x0008_0000;
    let own = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).to_uppercase();
    // SAFETY: takes nothing.
    let letters = unsafe { GetLogicalDrives() };
    let fits = |place: &PathBuf| {
        let top = wide(place);
        let mut marks = 0;
        let none = std::ptr::null_mut();
        // SAFETY: `top` ends in zero, `marks` is writable, and Windows allows null for what nobody asks for.
        unsafe {
            matches!(GetDriveTypeW(top.as_ptr()), REMOVABLE | FIXED)
                && GetVolumeInformationW(top.as_ptr(), none, 0, std::ptr::null_mut(), std::ptr::null_mut(), &raw mut marks, none, 0) != 0
                && marks & READ_ONLY == 0
        }
    };
    let names = (0..26).filter(|n| letters & (1 << n) != 0).map(|n| format!("{}:", char::from(b'A' + n as u8)));
    names.filter(|name| *name != own).map(|name| PathBuf::from(format!("{name}\\"))).filter(fits).collect()
}

/// Windows knows people by longer names than numbers.
pub(crate) fn user() -> u32 {
    0
}

/// Windows goes by the ending of a name.
pub(crate) fn is_marked_to_run(_: &Metadata) -> bool {
    false
}

/// When it was changed or came here, in Unix seconds and what is left in nanoseconds.
pub(crate) fn touched(meta: &Metadata) -> (i64, i64) {
    let time = i64::try_from(meta.last_write_time().max(meta.creation_time())).unwrap_or(i64::MAX);
    (unix(time), time % 10_000_000 * 100)
}

/// Whether this person may change a file, or what is in a folder: asked by opening it for that.
pub(crate) fn may_change(path: &Path) -> bool {
    const DELETE: u32 = 0x0001_0000;
    /// Add a file to a folder, or write to a file.
    const WRITE: u32 = 0x2;
    open_as(path, if path.is_dir() { WRITE } else { DELETE }).is_ok()
}

fn open_process(process: u32, rights: u32) -> Option<OwnedHandle> {
    // SAFETY: plain values. What Windows hands over is ours to close, which `OwnedHandle` does; null means no.
    unsafe {
        let handle = OpenProcess(rights, 0, process);
        (!handle.is_null()).then(|| OwnedHandle::from_raw_handle(handle))
    }
}

/// The file a process runs.
pub(crate) fn program_of(process: u32) -> Option<PathBuf> {
    let handle = open_process(process, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut name = vec![0_u16; 32_768];
    let mut len = u32::try_from(name.len()).ok()?;
    // SAFETY: the handle is open, and `name` has room for `len` letters.
    let answered = unsafe { QueryFullProcessImageNameW(handle.as_raw_handle(), 0, name.as_mut_ptr(), &raw mut len) } != 0;
    answered.then(|| PathBuf::from(OsString::from_wide(name.get(..len as usize).unwrap_or_default())))
}

/// Shows every process to `see`.
fn each_process(mut see: impl FnMut(&PROCESSENTRY32W)) {
    // SAFETY: the list is ours to close, which `OwnedHandle` does. `one` says how large it is, as Windows asks, and
    // outlives the calls that write to it.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            return;
        }
        let list = OwnedHandle::from_raw_handle(list);
        let mut one = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list.as_raw_handle(), &raw mut one);
        while more != 0 {
            see(&one);
            more = Process32NextW(list.as_raw_handle(), &raw mut one);
        }
    }
}

/// Every process with its name, like `chrome.exe`.
pub(crate) fn processes() -> Vec<(u32, String)> {
    let mut found = Vec::new();
    each_process(|one| {
        let name: Vec<u16> = one.szExeFile.iter().copied().take_while(|c| *c != 0).collect();
        found.push((one.th32ProcessID, String::from_utf16_lossy(&name)));
    });
    found
}

/// Every process with the one that started it.
pub(crate) fn parents() -> Vec<(u32, u32)> {
    let mut found = Vec::new();
    each_process(|one| found.push((one.th32ProcessID, one.th32ParentProcessID)));
    found
}

/// This thread's stay in the world of the shell.
pub(crate) struct Stay(bool);

impl Stay {
    pub(crate) fn begin() -> Self {
        // SAFETY: takes plain marks. A thread that is already there another way can still use the shell.
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok())
    }
}

impl Drop for Stay {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: ends what `begin` began on this thread, after everything made since is gone.
            unsafe { CoUninitialize() };
        }
    }
}

/// The file that a shortcut opens, also when it is gone. `None` when it opens something else, like an app from the Store.
pub(crate) fn target_of(shortcut: &Path) -> Option<PathBuf> {
    let _stay = Stay::begin();
    let name = wide(shortcut);
    let mut target = vec![0; 32 * 1024];
    // SAFETY: the calls are the ones Microsoft documents. `name` ends in zero, `target` is writable, and null is allowed for
    // what nobody asks for. Nothing looks for a file that has moved.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(PCWSTR(name.as_ptr()), STGM_READ).ok()?;
        link.GetPath(&mut target, std::ptr::null_mut(), 0).ok()?;
    }
    let length = target.iter().position(|unit| *unit == 0)?;
    let target = PathBuf::from(OsString::from_wide(target.get(..length)?));
    // Shortcuts of an installer only name its picture there.
    let pictures = std::env::var_os("SystemRoot").map(|top| Path::new(&top).join("Installer"));
    (target.is_absolute() && !pictures.is_some_and(|p| target.starts_with(p))).then_some(target)
}

/// Starts a program as a double click does, and gives its process. Windows asks for an administrator if it needs one.
pub(crate) fn launch(program: &str, words: &str) -> io::Result<u32> {
    // The words are no path: their `/` has to stay.
    let (program, words): (_, Vec<u16>) = (wide(Path::new(program)), words.encode_utf16().chain([0]).collect());
    let mut how = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: program.as_ptr(),
        lpParameters: words.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // SAFETY: both texts end in zero and outlive the call, and `how` says how large it is. The process is ours to close.
    unsafe {
        if ShellExecuteExW(&raw mut how) == 0 {
            return Err(io::Error::last_os_error());
        }
        if how.hProcess.is_null() {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(GetProcessId(OwnedHandle::from_raw_handle(how.hProcess).as_raw_handle()))
    }
}

/// Windows can only end a process by force; programs with a window are asked to close it, see `crowd`.
pub(crate) fn end(process: u32, by_force: bool) -> bool {
    // SAFETY: the handle is open and was given the right to end this process.
    by_force && open_process(process, PROCESS_TERMINATE).is_some_and(|p| unsafe { TerminateProcess(p.as_raw_handle(), 1) } != 0)
}

/// Keeps a tool from opening a black window of its own.
pub(crate) fn without_window(tool: &mut Command) {
    tool.creation_flags(CREATE_NO_WINDOW);
}

pub(crate) fn keep_apart(tool: &mut Command, _: u64) {
    without_window(tool);
}

/// Not asked so far.
pub(crate) fn version() -> String {
    String::new()
}

/// Windows is in trouble when a twentieth of the memory is left.
pub(crate) fn memory_is_short() -> bool {
    let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: `memory` says how large it is, as Windows asks, and outlives the call.
    unsafe { GlobalMemoryStatusEx(&raw mut memory) != 0 && memory.dwMemoryLoad >= 95 }
}

/// Not asked so far.
pub(crate) fn is_hot() -> bool {
    false
}

/// Not asked so far.
pub(crate) fn is_saving() -> bool {
    false
}

/// Marked as "read-only". On folders the mark means something else.
pub(crate) fn is_locked(meta: &Metadata) -> bool {
    meta.is_file() && meta.permissions().readonly()
}

pub(crate) fn purgeable(_: &Path) -> u64 {
    0
}

/// What the system wrote down at a file under this name. Only macOS does.
pub(crate) fn note(_: &Path, _: &CStr) -> Option<Vec<u8>> {
    None
}

/// Only apps of macOS have such names.
pub(crate) fn app_with_id(_: &str) -> Option<PathBuf> {
    None
}

fn run(program: &OsStr, args: Option<&str>) -> io::Result<()> {
    const WORKED: usize = 32;
    let text = |t: &OsStr| t.encode_wide().chain([0]).collect::<Vec<u16>>();
    let (program, args) = (text(program), args.map(|a| text(a.as_ref())));
    let args = args.as_ref().map_or(null(), |a| a.as_ptr());
    // SAFETY: every text ends in zero and outlives the call; null stands for "none" and "the usual".
    let answer = unsafe { ShellExecuteW(std::ptr::null_mut(), null(), program.as_ptr(), args, null(), SW_SHOWNORMAL) };
    if answer as usize > WORKED { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Opens a file, a folder or an address with the program for it.
pub(crate) fn open(args: &[&OsStr]) -> io::Result<()> {
    args.iter().try_for_each(|what| run(what, None))
}

/// Shows a file in Explorer. Names can't have quotes here.
pub(crate) fn reveal(path: &Path) -> io::Result<()> {
    run("explorer.exe".as_ref(), Some(&format!("/select,\"{}\"", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Which zone the PC is in isn't known here, only what every zone keeps to.
    #[test]
    fn the_clock_on_the_wall_is_near_the_worlds() {
        for time in [-86_400 * 400, 0, 1_768_000_000, 1_784_000_000] {
            let ahead = ahead(time);
            assert!(ahead % 60 == 0 && ahead.abs() <= 15 * 3600, "{time} {ahead}");
        }
        assert_eq!([i64::MIN, i64::MAX, -20_000_000_000].map(ahead), [0; 3]);
    }

    #[test]
    fn files_are_told_apart_and_measured() {
        let t = tempfile::tempdir().unwrap();
        let home = real(t.path()).unwrap();
        assert!(!home.to_str().unwrap().starts_with(r"\\"), "{}", home.display());
        std::fs::write(home.join("çöp.txt"), vec![1; 70_000]).unwrap();
        std::fs::create_dir(home.join("folder")).unwrap();
        let mut found = Vec::new();
        list_dir(&home, |e| found.push((e.name.to_owned(), e.kind, e.len, e.dev, e.ino, e.modified, e.allocated))).unwrap();
        found.sort_by_key(|f| f.2);
        let [folder, file] = &found[..] else { panic!("{found:?}") };
        assert!(folder.1 == Kind::Dir && file.1 == Kind::File && file.0 == "çöp.txt" && file.2 == 70_000 && file.6 >= 70_000);
        let (id, meta) = (identity(&home.join("çöp.txt")).unwrap(), home.join("çöp.txt").metadata().unwrap());
        assert_eq!((id.dev, id.ino, crate::sys::changed(&meta)), (file.3, file.4, file.5));
        assert_eq!(list_dir(&home.join("çöp.txt"), |_| {}).unwrap_err().kind(), io::ErrorKind::NotADirectory);
        assert!(may_change(&home) && may_change(&home.join("çöp.txt")));
        let disk = disk_of(&home).unwrap();
        assert!(disk.local && disk.free < disk.whole);
        assert_eq!(program_of(std::process::id()).as_deref().and_then(Path::file_name), std::env::current_exe().unwrap().file_name());
    }
}
