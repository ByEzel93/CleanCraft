//! Lists that macOS keeps for a person: the apps to open at login, as System Settings shows them under "Open at
//! Login", the recent items of the Apple menu, and the history of downloads.
use crate::machine::ask;
use cleancraft_core::protection::Recent;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSArray, NSURL};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

// Apple calls these old, but newer functions only let an app add and remove itself, and there are none for recent items.
#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    #[link_name = "kLSSharedFileListSessionLoginItems"]
    static LOGIN_ITEMS: *const c_void;
    #[link_name = "kLSSharedFileListRecentDocumentItems"]
    static RECENT_DOCUMENTS: *const c_void;
    #[link_name = "kLSSharedFileListRecentApplicationItems"]
    static RECENT_APPS: *const c_void;
    #[link_name = "kLSSharedFileListRecentServerItems"]
    static RECENT_SERVERS: *const c_void;
    fn LSSharedFileListCreate(allocator: *const c_void, list: *const c_void, options: *const c_void) -> *mut AnyObject;
    fn LSSharedFileListCopySnapshot(list: *const AnyObject, seed: *mut u32) -> *mut NSArray<AnyObject>;
    fn LSSharedFileListItemCopyResolvedURL(item: *const AnyObject, flags: u32, error: *mut *mut c_void) -> *mut NSURL;
    fn LSSharedFileListItemRemove(list: *const AnyObject, item: *const AnyObject) -> i32;
    fn LSSharedFileListRemoveAllItems(list: *const AnyObject) -> i32;
}

/// Ask nobody, and mount no disk, to find out where an item is.
const QUIETLY: u32 = 1 | 2;

fn read(name: *const c_void) -> Option<(Retained<AnyObject>, Retained<NSArray<AnyObject>>)> {
    // SAFETY: the arguments are the ones Apple documents. "Create" and "Copy" hand over an object that has to be
    // released, which `Retained` does; it takes null for nothing. Arrays are the same objects in both worlds.
    unsafe {
        let list = Retained::from_raw(LSSharedFileListCreate(null(), name, null()))?;
        let mut seed = 0;
        let items = Retained::from_raw(LSSharedFileListCopySnapshot(&raw const *list, &raw mut seed))?;
        Some((list, items))
    }
}

fn place(item: &AnyObject) -> Option<PathBuf> {
    // SAFETY: `item` came from macOS and is held. The address is handed over, and is the same object in both worlds.
    let url = unsafe { Retained::from_raw(LSSharedFileListItemCopyResolvedURL(&raw const *item, QUIETLY, null_mut())) }?;
    Some(PathBuf::from(url.path()?.to_string()))
}

/// Where the apps are that open at login. Items whose app is gone are left out.
pub(crate) fn logins() -> Vec<PathBuf> {
    // SAFETY: a constant of macOS.
    let Some((_, items)) = read(unsafe { LOGIN_ITEMS }) else { return Vec::new() };
    items.iter().filter_map(|i| place(&i)).filter(|p| p.exists()).collect()
}

/// Takes an app off that list; the app itself stays. Looks again whether it is gone.
pub(crate) fn remove_login(app: &Path) -> bool {
    // SAFETY: a constant of macOS.
    if let Some((list, items)) = read(unsafe { LOGIN_ITEMS }) {
        for item in items.iter().filter(|i| place(i).as_deref() == Some(app)) {
            // SAFETY: both came from macOS just now and are still held.
            unsafe { LSSharedFileListItemRemove(&raw const *list, &raw const *item) };
        }
    }
    !logins().iter().any(|p| p == app)
}

/// `None` for the downloads, which are in a file.
fn recent(kind: Recent) -> Option<*const c_void> {
    // SAFETY: constants of macOS.
    unsafe {
        match kind {
            Recent::Documents => Some(RECENT_DOCUMENTS),
            Recent::Apps => Some(RECENT_APPS),
            Recent::Servers => Some(RECENT_SERVERS),
            Recent::Downloads => None,
        }
    }
}

/// Where macOS notes every download. No app shows this list, and it stays when the file is long gone.
const DOWNLOADS: &str = "Library/Preferences/com.apple.LaunchServices.QuarantineEventsV2";

fn downloads(home: &Path, options: &[&str], sql: &str) -> Option<String> {
    let list = home.join(DOWNLOADS);
    // The tool would make a new file.
    let list = list.to_str().filter(|_| list.is_file())?;
    ask("/usr/bin/sqlite3", &[options, &[list, sql]].concat()).filter(|a| a.0).map(|a| a.1)
}

/// How many entries a list has, `None` when nobody can say. macOS can take a few seconds.
pub(crate) fn count(kind: Recent, home: &Path) -> Option<usize> {
    match recent(kind) {
        Some(list) => read(list).map(|(_, items)| items.len()),
        None => downloads(home, &["-readonly"], "SELECT count(*) FROM LSQuarantineEvent")?.trim().parse().ok(),
    }
}

/// The same as "Clear Menu" at the end of the list. Looks again whether it is empty.
pub(crate) fn clear(kind: Recent, home: &Path) -> bool {
    match recent(kind).map(read) {
        // SAFETY: the list came from macOS just now and is still held.
        Some(Some((list, _))) => drop(unsafe { LSSharedFileListRemoveAllItems(&raw const *list) }),
        Some(None) => {}
        // The question before looks whether it worked.
        None => drop(downloads(home, &["-bail"], "PRAGMA busy_timeout=2000; DELETE FROM LSQuarantineEvent; VACUUM;")),
    }
    count(kind, home) == Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_history_of_downloads_is_emptied() {
        let home = tempfile::tempdir().unwrap();
        let state = || (count(Recent::Downloads, home.path()), home.path().join(DOWNLOADS).exists());
        assert_eq!(state(), (None, false));
        assert!(!clear(Recent::Downloads, home.path()) && !state().1, "no list is made");
        let file = home.path().join(DOWNLOADS);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let make = "CREATE TABLE LSQuarantineEvent(address); INSERT INTO LSQuarantineEvent VALUES ('https://example.com/secret'), (NULL);";
        assert!(ask("/usr/bin/sqlite3", &[file.to_str().unwrap(), make]).unwrap().0);
        assert_eq!(state().0, Some(2));
        assert!(clear(Recent::Downloads, home.path()));
        assert_eq!(state().0, Some(0));
        let left = std::fs::read(&file).unwrap();
        assert!(!left.windows(6).any(|w| w == b"secret"), "nothing can be read back");
        std::fs::write(&file, "not a list").unwrap();
        assert!(!clear(Recent::Downloads, home.path()));
    }

    /// Only looks: the list belongs to whoever runs the tests.
    #[test]
    fn the_list_can_be_read() {
        assert!(logins().iter().all(|p| p.is_absolute()));
    }
}
