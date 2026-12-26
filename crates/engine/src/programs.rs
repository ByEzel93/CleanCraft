//! Programs on Windows and Linux that go with the tool that brought them, and what removed ones left. A Mac has no such
//! tools: an app is a thing there that goes to the Trash, see `apps`.
use crate::cleanup::{self, Report};
use crate::machine::{Machine, Places};
use crate::progress::Progress;
use crate::remove::RemoveError;
use crate::startup::WorkError;
use crate::walk::Walker;
use std::path::PathBuf;

/// These folders look the same everywhere, so their rules are tried out on a Mac too.
#[cfg(any(target_os = "linux", all(test, unix)))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod boxed;
#[cfg_attr(target_os = "macos", path = "programs/mac.rs")]
#[cfg_attr(target_os = "linux", path = "programs/linux.rs")]
#[cfg_attr(windows, path = "programs/windows.rs")]
mod own;

/// An installed program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub version: String,
    pub maker: Option<String>,
    /// What its list calls it.
    pub key: String,
    /// Where it lies. Not every program says so.
    pub folder: PathBuf,
    pub bytes: u64,
    pub is_open: bool,
    /// Everybody on this computer has it, so the system may ask for an administrator.
    pub for_all: bool,
}

pub(crate) fn scan(places: &Places, machine: &Machine, walker: &Walker) -> Report {
    let mut report = Report::default();
    // The programs, what was left, and the installers are a step each.
    walker.progress.expect(3);
    report.programs = own::installed(places, machine, walker);
    report.programs.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    walker.progress.step();
    report.items = own::leftovers(places, machine, walker);
    walker.progress.step();
    report.items.extend(cleanup::installers(places, machine, walker, &mut report.blocked));
    walker.progress.step();
    report.items.sort_by(|a, b| b.usage.bytes.cmp(&a.usage.bytes).then_with(|| a.path.cmp(&b.path)));
    report
}

/// Starts what removes this program and waits for its end. Only a look at the list says whether it is gone: people may
/// close an uninstaller halfway.
pub(crate) fn uninstall(key: &str, places: &Places, progress: &Progress) -> Result<(), WorkError> {
    if !places.is_real() {
        return Err(WorkError::OtherHome);
    }
    if !own::is_there(key, places) {
        return Err(WorkError::File(RemoveError::Gone));
    }
    own::remove(key, places, progress)?;
    if own::is_there(key, places) { Err(WorkError::Unfinished) } else { Ok(()) }
}
