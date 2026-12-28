//! What macOS and Linux have in common.
use crate::remove::FileId;
use std::ffi::CString;
use std::fs::{File, Metadata};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What tells a file from every other, whatever its name is.
pub(crate) fn identity(path: &Path) -> io::Result<FileId> {
    let meta = path.symlink_metadata()?;
    Ok(FileId { dev: meta.dev(), ino: meta.ino() })
}

/// What a file takes on its disk.
pub(crate) fn room(meta: &Metadata) -> u64 {
    meta.blocks() * 512
}

/// How many seconds the clock on the wall is ahead of the world's at that moment.
pub(crate) fn ahead(time: i64) -> i64 {
    let mut parts = std::mem::MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: both live through the call. `tm` is plain data, so it is whole even if nothing was written to it.
    let parts = unsafe {
        libc::localtime_r(&time, parts.as_mut_ptr());
        parts.assume_init()
    };
    parts.tm_gmtoff
}

/// The number of the person this program runs for.
pub(crate) fn user() -> u32 {
    // SAFETY: takes nothing and always succeeds.
    unsafe { libc::getuid() }
}

pub(crate) fn is_marked_to_run(meta: &Metadata) -> bool {
    meta.mode() & 0o111 != 0
}

/// When it was changed in any way, in Unix seconds and what is left in nanoseconds. Nobody can set that back.
pub(crate) fn touched(meta: &Metadata) -> (i64, i64) {
    (meta.ctime(), meta.ctime_nsec())
}

/// Whether this person may change a file, or what is in a folder.
pub(crate) fn may_change(path: &Path) -> bool {
    let Ok(text) = CString::new(path.as_os_str().as_bytes()) else { return false };
    // SAFETY: `text` is a NUL-terminated string that outlives the call.
    unsafe { libc::access(text.as_ptr(), libc::W_OK) == 0 }
}

/// Reads from the middle of a file.
pub(crate) fn taste(file: &File, piece: &mut [u8], at: u64) -> io::Result<usize> {
    file.read_at(piece, at)
}

/// Where a path really leads, without links.
pub fn real(path: &Path) -> io::Result<PathBuf> {
    path.canonicalize()
}

/// Asks a process to end, or ends it.
pub(crate) fn end(process: u32, by_force: bool) -> bool {
    let signal = if by_force { libc::SIGKILL } else { libc::SIGTERM };
    // 0 and less would mean many at once.
    // SAFETY: plain integers.
    i32::try_from(process).is_ok_and(|p| p > 0 && unsafe { libc::kill(p, signal) } == 0)
}

/// Tools have no window here.
pub(crate) fn without_window(_: &mut Command) {}

/// Starts a tool away from the terminal, where it could ask for a password, and has the system end it when it works for
/// longer than this.
pub(crate) fn keep_apart(tool: &mut Command, seconds: u64) {
    let alone = move || {
        let limit = libc::rlimit { rlim_cur: seconds, rlim_max: seconds };
        // SAFETY: both calls are allowed between fork and exec and touch only the new process.
        unsafe {
            libc::setsid();
            libc::setrlimit(libc::RLIMIT_CPU, &raw const limit);
        }
        Ok(())
    };
    // SAFETY: `alone` neither allocates nor takes a lock.
    unsafe { tool.pre_exec(alone) };
}
