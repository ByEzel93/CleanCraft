//! Lists that macOS keeps for a person: the apps to open at login, as System Settings shows them under "Open at
//! Login", the recent items of the Apple menu, and the history of downloads.
use crate::machine::ask;
use cleancraft_core::protection::Recent;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSArray, NSString, NSURL};
use std::collections::HashSet;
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
    fn LSSharedFileListItemCopyDisplayName(item: *const AnyObject) -> *mut NSString;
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

/// One thing in a list of recent items.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// Tells it from the others of its list.
    pub key: String,
    /// A file, an app, a server or where a download came from.
    pub name: String,
    /// Where it is, or the whole address of a download. May be empty.
    pub place: String,
    /// The app that fetched a download.
    pub by: String,
    /// When a download came, in Unix seconds.
    pub time: Option<i64>,
}

/// macOS gives the entries of its own lists no lasting number, so the name and the place have to do.
fn entry(item: &AnyObject) -> Entry {
    // SAFETY: `item` came from macOS and is held. The text is handed over, and is the same object in both worlds.
    let name = unsafe { Retained::from_raw(LSSharedFileListItemCopyDisplayName(&raw const *item)) }.map(|n| n.to_string()).unwrap_or_default();
    let place = place(item).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    Entry { key: format!("{name}\n{place}"), name, place, ..Entry::default() }
}

/// Where macOS notes every download. No app shows this list, and it stays when the file is long gone.
const DOWNLOADS: &str = "Library/Preferences/com.apple.LaunchServices.QuarantineEventsV2";
/// From 1970, where Unix begins to count, to 2001, where macOS does.
const TO_2001: i64 = 978_307_200;

fn downloads(home: &Path, options: &[&str], sql: &str) -> Option<String> {
    let list = home.join(DOWNLOADS);
    // The tool would make a new file.
    let list = list.to_str().filter(|_| list.is_file())?;
    ask("/usr/bin/sqlite3", &[options, &[list, sql]].concat()).filter(|a| a.0).map(|a| a.1)
}

/// A line of the notes about downloads: its number, the app, the address of the file, the page it was on, and the time.
fn download(line: &str) -> Option<Entry> {
    let mut parts = line.split('\u{1f}');
    let [key, by, file, page, time] = [(); 5].map(|()| parts.next().unwrap_or_default().trim());
    let place = if file.is_empty() { page } else { file };
    let host = place.split_once("://").map_or(place, |p| p.1).split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default();
    let name = [host, by].into_iter().find(|n| !n.is_empty()).unwrap_or(key);
    let time = time.parse().ok().map(|t: i64| t + TO_2001);
    (!key.is_empty()).then(|| Entry { key: key.to_owned(), name: name.to_owned(), place: place.to_owned(), by: by.to_owned(), time })
}

/// What a list holds, as macOS orders it, and downloads from new to old. `None` when nobody can say. macOS can take a
/// few seconds.
pub(crate) fn entries(kind: Recent, home: &Path) -> Option<Vec<Entry>> {
    const ALL: &str = "SELECT LSQuarantineEventIdentifier, LSQuarantineAgentName, LSQuarantineDataURLString, LSQuarantineOriginURLString, \
                       CAST(LSQuarantineTimeStamp AS INTEGER) FROM LSQuarantineEvent ORDER BY LSQuarantineTimeStamp DESC";
    let mut all: Vec<Entry> = match recent(kind) {
        Some(list) => read(list)?.1.iter().map(|i| entry(&i)).collect(),
        None => downloads(home, &["-readonly", "-ascii"], ALL)?.split('\u{1e}').filter_map(download).collect(),
    };
    let mut seen = HashSet::new();
    all.retain(|e| seen.insert(e.key.clone()));
    Some(all)
}

/// Takes entries off a list, and says which are there afterwards.
pub(crate) fn forget(kind: Recent, keys: &HashSet<&str>, home: &Path) -> Option<HashSet<String>> {
    /// Commands may not be endlessly long.
    const AT_ONCE: usize = 2000;
    let whole = entries(kind, home)?.iter().all(|e| keys.contains(e.key.as_str()));
    match recent(kind).map(read) {
        // SAFETY: the list came from macOS just now and is still held.
        Some(Some((list, _))) if whole => drop(unsafe { LSSharedFileListRemoveAllItems(&raw const *list) }),
        Some(Some((list, items))) => {
            for item in items.iter().filter(|i| keys.contains(entry(i).key.as_str())) {
                // SAFETY: both came from macOS just now and are still held.
                unsafe { LSSharedFileListItemRemove(&raw const *list, &raw const *item) };
            }
        }
        Some(None) => {}
        // Rewriting the file is what makes them unreadable.
        None if whole => drop(downloads(home, &["-bail"], "PRAGMA busy_timeout=2000; DELETE FROM LSQuarantineEvent; VACUUM;")),
        None => {
            let quoted: Vec<String> = keys.iter().map(|k| format!("'{}'", k.replace('\'', "''"))).collect();
            for some in quoted.chunks(AT_ONCE) {
                let sql = format!("PRAGMA busy_timeout=2000; DELETE FROM LSQuarantineEvent WHERE LSQuarantineEventIdentifier IN ({});", some.join(","));
                downloads(home, &["-bail"], &sql);
            }
            downloads(home, &["-bail"], "PRAGMA busy_timeout=2000; VACUUM;");
        }
    }
    Some(entries(kind, home)?.into_iter().map(|e| e.key).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloads_are_forgotten_one_by_one_or_all_together() {
        let home = tempfile::tempdir().unwrap();
        let all = || entries(Recent::Downloads, home.path());
        let forget = |keys: &[&str]| forget(Recent::Downloads, &keys.iter().copied().collect(), home.path());
        assert_eq!((all(), forget(&["1"])), (None, None));
        let file = home.path().join(DOWNLOADS);
        assert!(!file.exists(), "no list is made");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let make = "CREATE TABLE LSQuarantineEvent(LSQuarantineEventIdentifier TEXT PRIMARY KEY NOT NULL, LSQuarantineTimeStamp REAL, LSQuarantineAgentName TEXT, \
                    LSQuarantineDataURLString TEXT, LSQuarantineOriginURLString TEXT); INSERT INTO LSQuarantineEvent VALUES \
                    ('A-1', 5.5, 'Safari', 'https://me@files.example.com:80/secret.zip?key=1', 'https://example.com'), \
                    ('it''s', 9, 'Chat', NULL, NULL), ('C', NULL, NULL, NULL, 'https://page.example.com/x');";
        assert!(ask("/usr/bin/sqlite3", &[file.to_str().unwrap(), make]).unwrap().0);
        let found = all().unwrap();
        let rows: Vec<_> = found.iter().map(|e| (e.key.as_str(), e.name.as_str(), e.by.as_str(), e.time)).collect();
        assert_eq!(
            rows,
            [("it's", "Chat", "Chat", Some(978_307_209)), ("A-1", "files.example.com:80", "Safari", Some(978_307_205)), ("C", "page.example.com", "", None)]
        );
        let left = forget(&["A-1", "it's", "gone long ago"]).unwrap();
        assert_eq!(left, HashSet::from(["C".to_owned()]));
        let unreadable = |word: &[u8]| !std::fs::read(&file).unwrap().windows(word.len()).any(|w| w == word);
        assert!(unreadable(b"secret") && !unreadable(b"page.example"));
        assert_eq!(forget(&["C"]), Some(HashSet::new()));
        assert!(unreadable(b"page.example") && all() == Some(Vec::new()));
        std::fs::write(&file, "not a list").unwrap();
        assert_eq!(forget(&["C"]), None);
    }

    /// Only looks: the list belongs to whoever runs the tests.
    #[test]
    fn the_list_can_be_read() {
        assert!(logins().iter().all(|p| p.is_absolute()));
        // The keys have to be the same the next time.
        let keys = || entries(Recent::Apps, Path::new("/")).map(|all| all.into_iter().map(|e| e.key).collect::<HashSet<_>>());
        assert!(keys() == keys());
    }
}
