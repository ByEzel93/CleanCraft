//! Apps on a Mac aren't programs of this kind.
use super::Program;
use crate::cleanup::Item;
use crate::machine::{Machine, Places};
use crate::progress::Progress;
use crate::startup::WorkError;
use crate::walk::Walker;

pub(super) fn installed(_: &Places, _: &Machine, _: &Walker) -> Vec<Program> {
    Vec::new()
}

pub(super) fn leftovers(_: &Places, _: &Machine, _: &Walker) -> Vec<Item> {
    Vec::new()
}

pub(super) fn is_there(_: &str, _: &Places) -> bool {
    false
}

pub(super) fn remove(_: &str, _: &Places, _: &Progress) -> Result<(), WorkError> {
    Err(WorkError::Unfinished)
}
