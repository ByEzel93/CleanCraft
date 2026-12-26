//! The open tabs of the browsers that let other apps ask about them. macOS asks the person once for each browser.
//! Nothing about a tab is written down anywhere. Private windows are left out.
use cleancraft_core::tabs::Fate;
pub(crate) use own::close;
pub use own::scan;

#[cfg_attr(target_os = "macos", path = "tabs/mac.rs")]
#[cfg_attr(not(target_os = "macos"), path = "tabs/none.rs")]
mod own;

/// Enough to find a tab again.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TabKey {
    app: String,
    window: String,
    /// Its number, or for Safari, which has none, its place in the window.
    tab: String,
    url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub key: TabKey,
    pub browser: &'static str,
    pub title: String,
    pub in_front: bool,
    /// When the browser last loaded its page, in Unix seconds.
    pub seen: Option<i64>,
    pub fate: Fate,
}

impl Tab {
    pub fn url(&self) -> &str {
        &self.key.url
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tabs {
    pub tabs: Vec<Tab>,
    /// Open browsers that CleanCraft may not ask.
    pub refused: Vec<&'static str>,
    /// The memory an open browser takes, in bytes.
    pub memory: Vec<(&'static str, u64)>,
}
