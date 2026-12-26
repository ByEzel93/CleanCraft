//! These settings are ones of macOS.
use super::{Tweak, Tweaks};
use crate::machine::Places;

pub(super) fn now() -> Tweaks {
    Tweaks::default()
}

pub(crate) fn apply(_: Tweak, _: &Places, _: &str) -> bool {
    false
}
