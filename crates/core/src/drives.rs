//! What the Cloud page knows about cloud drives, and what of them is worth a line. The 50 MB were compared with
//! CleanMyMac (MECHANICS.md).
use crate::clutter;

/// Files only in the cloud are listed from this size on.
pub const LARGE: u64 = clutter::LARGE;
/// Local copies that take less of the disk aren't worth a line.
pub const SMALLEST: u64 = 1_000_000;
/// A local copy nobody opened for this many seconds may go without asking twice: 30 days.
pub const OLD: i64 = clutter::OLD;

/// The service and the account behind a folder in `~/Library/CloudStorage`, like `GoogleDrive-me@example.com`.
pub fn service(folder: &str) -> (&str, &str) {
    let (name, account) = folder.split_once('-').unwrap_or((folder, ""));
    let name = match name {
        "GoogleDrive" => "Google Drive",
        "ProtonDrive" => "Proton Drive",
        "pCloudDrive" => "pCloud",
        "CreativeCloud" => "Creative Cloud",
        _ => name,
    };
    (name, account)
}

/// The mark on what a person told the cloud's app or Finder to always keep on this Mac. macOS adds letters to it.
pub fn is_pin(mark: &str) -> bool {
    mark.split('#').next() == Some("com.apple.fileprovider.pinned")
}

/// The mark on the folder that is a cloud's own Trash.
pub fn is_trash(mark: &str) -> bool {
    mark.split('#').next() == Some("com.apple.fileprovider.trash")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_name_their_service() {
        assert_eq!(service("GoogleDrive-me@example.com"), ("Google Drive", "me@example.com"));
        assert_eq!(service("OneDrive-SharedLibraries-Firm"), ("OneDrive", "SharedLibraries-Firm"));
        assert_eq!(service("Dropbox"), ("Dropbox", ""));
    }

    #[test]
    fn marks_are_known_with_their_letters() {
        assert!(is_pin("com.apple.fileprovider.pinned") && is_pin("com.apple.fileprovider.pinned#PX"));
        assert!(!is_pin("com.apple.fileprovider.pinnedness") && !is_pin("com.apple.fileprovider.trash"));
        assert!(is_trash("com.apple.fileprovider.trash") && !is_trash("com.apple.fileprovider.unsynced-trash"));
    }
}
