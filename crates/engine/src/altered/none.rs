//! Only macOS says who signed an app.
use crate::machine::Places;
use crate::progress::Progress;
use std::path::PathBuf;

pub(crate) fn find(_: &Places, _: &Progress) -> Vec<(PathBuf, String)> {
    Vec::new()
}
