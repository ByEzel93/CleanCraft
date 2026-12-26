//! Lists that a system keeps for a person: the apps to open at login, the recent items, and the history of downloads.
pub(crate) use own::{entries, forget, logins, remove_login};

#[cfg_attr(target_os = "macos", path = "lists/mac.rs")]
#[cfg_attr(not(target_os = "macos"), path = "lists/none.rs")]
mod own;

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
