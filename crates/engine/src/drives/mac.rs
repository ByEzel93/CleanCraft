//! What macOS says about files in clouds.
use super::State;
pub(super) use crate::sys::with_cloud;
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::{
    NSNumber, NSString, NSURL, NSURLIsUbiquitousItemKey, NSURLResourceKey, NSURLUbiquitousItemHasUnresolvedConflictsKey, NSURLUbiquitousItemIsSharedKey,
    NSURLUbiquitousItemIsUploadedKey, NSURLUbiquitousItemIsUploadingKey,
};
use std::ffi::CString;
use std::os::macos::fs::MetadataExt;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// The names of the notes macOS and apps attached to a file.
pub(super) fn marks(path: &Path) -> Vec<String> {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else { return Vec::new() };
    // SAFETY: `path` is a NUL-terminated string; without room for an answer only its length is told.
    let len = unsafe { libc::listxattr(path.as_ptr(), std::ptr::null_mut(), 0, libc::XATTR_NOFOLLOW) };
    let mut names = vec![0_u8; usize::try_from(len).unwrap_or(0)];
    // SAFETY: `names` has as many writable bytes as the call is told.
    let len = unsafe { libc::listxattr(path.as_ptr(), names.as_mut_ptr().cast(), names.len(), libc::XATTR_NOFOLLOW) };
    names.truncate(usize::try_from(len).unwrap_or(0));
    names.split(|b| *b == 0).filter(|n| !n.is_empty()).map(|n| String::from_utf8_lossy(n).into_owned()).collect()
}

/// When a person last opened it, as macOS notes it on the file itself, in Unix seconds.
pub(super) fn opened(path: &Path) -> Option<i64> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut time = [0_u8; 16];
    // SAFETY: both strings end in NUL and `time` has as many writable bytes as the call is told.
    let len = unsafe { libc::getxattr(path.as_ptr(), c"com.apple.lastuseddate#PS".as_ptr(), time.as_mut_ptr().cast(), time.len(), 0, libc::XATTR_NOFOLLOW) };
    let seconds = time.first_chunk().map(|s| i64::from_le_bytes(*s));
    seconds.filter(|_| len == 16)
}

/// Whether only its name and size are on this Mac.
pub(crate) fn is_online_only(path: &Path) -> bool {
    /// `SF_DATALESS`.
    const DATALESS: u32 = 0x4000_0000;
    path.symlink_metadata().is_ok_and(|m| m.st_flags() & DATALESS != 0)
}

pub(crate) fn state(path: &Path) -> State {
    let Some(path) = path.to_str() else { return State::default() };
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        let says = |key: &NSURLResourceKey| {
            let mut value = None;
            // SAFETY: macOS puts an object or nothing there; that it is a number is checked below.
            let answered = unsafe { url.getResourceValue_forKey_error(&mut value, key) }.is_ok();
            let number = value.filter(|_| answered).and_then(|v| Retained::downcast::<NSNumber>(v).ok());
            number.is_some_and(|n| n.boolValue())
        };
        // SAFETY: the names of these questions are constants of Foundation.
        let (in_cloud, uploaded, uploading, torn, shared) = unsafe {
            (
                says(NSURLIsUbiquitousItemKey),
                says(NSURLUbiquitousItemIsUploadedKey),
                says(NSURLUbiquitousItemIsUploadingKey),
                says(NSURLUbiquitousItemHasUnresolvedConflictsKey),
                says(NSURLUbiquitousItemIsSharedKey),
            )
        };
        State { in_cloud, safe: in_cloud && uploaded && !uploading && !torn, shared }
    })
}
