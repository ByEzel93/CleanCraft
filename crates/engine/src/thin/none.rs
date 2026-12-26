//! Only Macs have programs for two kinds of processors in one.
use crate::cleanup::Item;
use crate::machine::{Machine, Places};
use crate::progress::Progress;
use crate::remove::RemoveError;
use crate::walk::Walker;

pub(crate) fn scan(_: &Places, _: &Machine, _: &Walker) -> Vec<Item> {
    Vec::new()
}

pub(crate) fn slim(_: &Item, _: &Progress) -> Result<u64, RemoveError> {
    Err(RemoveError::OutsideRoot)
}
