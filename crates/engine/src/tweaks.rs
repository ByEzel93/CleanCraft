//! Two settings of macOS that System Settings doesn't show.
use crate::machine::Places;
pub(crate) use own::apply;

#[cfg_attr(target_os = "macos", path = "tweaks/mac.rs")]
#[cfg_attr(not(target_os = "macos"), path = "tweaks/none.rs")]
mod own;

/// `None` for what this Mac doesn't offer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tweaks {
    /// `sudo` in the terminal takes a finger instead of the password.
    pub touch: Option<bool>,
    /// Finder leaves no `.DS_Store` on network disks and USB sticks.
    pub tidy: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tweak {
    Touch(bool),
    Tidy(bool),
}

impl Tweaks {
    pub(crate) fn now(places: &Places) -> Self {
        if places.is_real() { own::now() } else { Self::default() }
    }
}
