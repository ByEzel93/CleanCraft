//! There is no Photos app here.
use super::{Access, Album, Asset};
use crate::photos::{Glance, Picture};
use crate::progress::Progress;
use crate::remove::FileId;

/// Never holds anything.
#[derive(Default)]
pub(crate) struct Library;

impl Library {
    pub fn open(_: &Progress) -> (Self, Access) {
        (Self, Access::Never)
    }
}

impl Album for Library {
    fn len(&self) -> usize {
        0
    }

    fn asset(&self, _: usize) -> Option<Asset> {
        None
    }

    fn picture(&self, _: usize, _: usize) -> Option<Picture> {
        None
    }
}

pub(super) fn glance(_: &str, _: usize) -> Option<Glance> {
    None
}

pub(super) fn stamp_of(_: &str) -> Option<FileId> {
    None
}
