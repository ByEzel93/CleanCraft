//! Browsers aren't asked about their tabs here yet.
use super::{TabKey, Tabs};
use crate::machine::{Machine, Places};
use crate::progress::Progress;
use crate::startup::WorkError;

pub fn scan(_: &Places, _: &Machine, _: &Progress, _: i64) -> Tabs {
    Tabs::default()
}

pub(crate) fn close(keys: &[TabKey], _: &Progress) -> Vec<Result<(), WorkError>> {
    keys.iter().map(|_| Err(WorkError::TabChanged)).collect()
}
