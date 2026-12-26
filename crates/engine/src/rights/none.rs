//! Nobody is asked about rights here yet.
use super::Grant;
use crate::machine::Places;
use cleancraft_core::protection::Right;

pub(crate) fn is_personal(_: &Places) -> bool {
    true
}

pub(crate) fn scan(_: &Places) -> Vec<Grant> {
    Vec::new()
}

pub(crate) fn revoke(_: &str, _: &[Right], _: &Places) -> bool {
    false
}
