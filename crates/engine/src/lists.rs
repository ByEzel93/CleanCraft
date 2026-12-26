//! Lists that a system keeps for a person: the apps to open at login, the recent items, and the history of downloads.
#[cfg(windows)]
pub(crate) use own::everyones;
#[cfg(target_os = "linux")]
pub(crate) use own::language;
#[cfg(target_os = "macos")]
pub(crate) use own::{entries, forget};
pub(crate) use own::{logins, remove_login};

#[cfg_attr(target_os = "macos", path = "lists/mac.rs")]
#[cfg_attr(target_os = "linux", path = "lists/linux.rs")]
#[cfg_attr(windows, path = "lists/windows.rs")]
mod own;

/// The recent items aren't read here yet.
#[cfg(not(target_os = "macos"))]
pub(crate) fn entries(_: cleancraft_core::protection::Recent, _: &std::path::Path) -> Option<Vec<Entry>> {
    None
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn forget(
    _: cleancraft_core::protection::Recent,
    _: &std::collections::HashSet<&str>,
    _: &std::path::Path,
) -> Option<std::collections::HashSet<String>> {
    None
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
