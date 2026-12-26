//! Clouds aren't asked about their files here yet.
use super::State;
use std::path::Path;

/// Reading a folder never fetches anything here.
pub(super) fn with_cloud<T>(work: impl FnOnce() -> T) -> T {
    work()
}

pub(super) fn marks(_: &Path) -> Vec<String> {
    Vec::new()
}

pub(super) fn opened(_: &Path) -> Option<i64> {
    None
}

pub(crate) fn state(_: &Path) -> State {
    State::default()
}
