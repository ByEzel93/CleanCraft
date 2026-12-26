//! What the system lets apps do.
use cleancraft_core::protection::Right;
pub(crate) use own::{is_personal, revoke, scan};
use std::path::PathBuf;

#[cfg_attr(target_os = "macos", path = "rights/mac.rs")]
#[cfg_attr(not(target_os = "macos"), path = "rights/none.rs")]
mod own;

/// What one app may do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub name: String,
    /// Its bundle id, or the path of a program without one.
    pub client: String,
    pub app: Option<PathBuf>,
    pub rights: Vec<Right>,
    /// Whether it can be taken back from here. The others are in System Settings.
    pub free: bool,
}
