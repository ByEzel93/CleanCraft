//! The open apps, as macOS knows them.
use super::OpenApp;
use crate::install::{info, text};
use objc2_app_kit::{NSApplicationActivationPolicy, NSPasteboard, NSPasteboardTypeString, NSPerformService, NSRunningApplication, NSWorkspace};
use objc2_foundation::NSString;
use std::path::Path;

pub(super) fn running() -> Vec<(bool, OpenApp)> {
    let own = std::process::id();
    let apps = NSWorkspace::sharedWorkspace().runningApplications();
    let app = |app: &NSRunningApplication| {
        let id = app.bundleIdentifier()?.to_string().to_lowercase();
        let docked = app.activationPolicy() == NSApplicationActivationPolicy::Regular;
        let process = app.processIdentifier();
        if id == "com.apple.finder" || u32::try_from(process).ok()? == own {
            return None;
        }
        Some((docked, OpenApp { process, id, name: app.localizedName()?.to_string(), path: app.bundleURL()?.to_file_path()? }))
    };
    apps.iter().filter_map(|a| app(&a)).collect()
}

pub(super) fn quit(process: i32) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(process).is_some_and(|app| app.terminate())
}

pub(super) fn is_open(process: i32) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(process).is_some_and(|app| !app.isTerminated())
}

/// The process of the app somebody works with right now.
pub(crate) fn front() -> Option<i32> {
    NSWorkspace::sharedWorkspace().frontmostApplication().map(|app| app.processIdentifier())
}

/// Whether the app at this place is open, now. What it keeps running in the background doesn't count: that goes on with
/// the version it was started from.
pub(crate) fn is_open_at(app: &Path) -> bool {
    let Some(id) = info(app).and_then(|i| text(&i, "CFBundleIdentifier")) else { return false };
    // Unlike the list of all apps, this answer is never an old one.
    let all = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(&id));
    all.iter().any(|a| !a.isTerminated() && a.bundleURL().and_then(|u| u.to_file_path()).as_deref() == Some(app))
}

/// Opens Finder's window with the details of a file. Finder offers this to every app as a service, so macOS doesn't
/// have to ask whether CleanCraft may control Finder.
pub(crate) fn show_info(path: &Path) {
    let board = NSPasteboard::pasteboardWithUniqueName();
    board.clearContents();
    // SAFETY: the name of the kind is a constant of AppKit.
    let kind = unsafe { NSPasteboardTypeString };
    if board.setString_forType(&NSString::from_str(&path.to_string_lossy()), kind) {
        NSPerformService(&NSString::from_str("Finder/Show Info"), Some(&board));
    }
}
