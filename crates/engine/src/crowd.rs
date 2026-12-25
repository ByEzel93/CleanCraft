//! The open apps that hold on to what a person wants to clean, and asking them to quit. They are asked as with ⌘Q, so
//! they can save first or refuse; nothing is ended by force.

use crate::cleanup::Item;
use objc2_app_kit::{NSApplicationActivationPolicy, NSPasteboard, NSPasteboardTypeString, NSPerformService, NSRunningApplication, NSWorkspace};
use objc2_foundation::NSString;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenApp {
    /// The number of its process.
    pub process: i32,
    pub name: String,
    /// `com.maker.app`, in lower case.
    pub id: String,
    pub path: PathBuf,
}

impl OpenApp {
    /// Every app with a window of its own, except Finder, which always runs, and CleanCraft.
    pub(crate) fn all() -> Vec<Self> {
        let own = std::process::id();
        let apps = NSWorkspace::sharedWorkspace().runningApplications();
        let app = |app: &NSRunningApplication| {
            let id = app.bundleIdentifier()?.to_string().to_lowercase();
            let seen = app.activationPolicy() == NSApplicationActivationPolicy::Regular;
            let process = app.processIdentifier();
            if !seen || id == "com.apple.finder" || u32::try_from(process).ok()? == own {
                return None;
            }
            Some(Self { process, id, name: app.localizedName()?.to_string(), path: app.bundleURL()?.to_file_path()? })
        };
        apps.iter().filter_map(|a| app(&a)).collect()
    }

    /// Asks it to quit. False if macOS can't pass that on.
    pub(crate) fn quit(process: i32) -> bool {
        NSRunningApplication::runningApplicationWithProcessIdentifier(process).is_some_and(|app| app.terminate())
    }

    pub fn is_open(&self) -> bool {
        NSRunningApplication::runningApplicationWithProcessIdentifier(self.process).is_some_and(|app| !app.isTerminated())
    }

    /// Whether something in the home folder belongs to this app, going by the names of the folders around it.
    fn owns(&self, path: &Path, home: &Path) -> bool {
        let name = self.name.to_lowercase();
        // Chrome, com.google.Chrome, keeps its cache in a folder called Google.
        let maker = self.id.split('.').nth(1).filter(|m| *m != "apple" && self.id.matches('.').count() >= 2);
        path.strip_prefix(home).unwrap_or(path).components().any(|part| {
            let part = part.as_os_str().to_string_lossy().to_lowercase();
            let inside = |rest: Option<&str>| rest.is_some_and(|r| r.is_empty() || r.starts_with('.'));
            part == name || Some(part.as_str()) == maker || inside(part.strip_prefix(&self.id)) || part.strip_suffix(&self.id).is_some_and(|r| r.ends_with('.'))
        })
    }

    /// Whether this app has to quit before all of these can go.
    pub(crate) fn blocks(&self, items: &[&Item], home: &Path) -> bool {
        items.iter().any(|i| i.path == self.path || (i.in_use && self.owns(&i.path, home)))
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_owns_what_is_in_its_folders() {
        let app = |id: &str, name: &str| OpenApp { process: 0, id: id.into(), name: name.into(), path: "/Applications/x.app".into() };
        let (chrome, safari) = (app("com.google.chrome", "Google Chrome"), app("com.apple.safari", "Safari"));
        let home = Path::new("/Users/chrome");
        for (path, by_chrome, by_safari) in [
            ("Library/Caches/Google", true, false),
            ("Library/Caches/com.google.Chrome.helper", true, false),
            ("Library/Caches/com.google.Chromecast", false, false),
            ("Library/Containers/com.apple.Safari/Data/Library/Caches", false, true),
            ("Library/Group Containers/group.com.apple.Safari/x", false, true),
            ("Library/Caches/Apple", false, false),
            ("Library/Caches/com.apple.SafariTechnologyPreview", false, false),
        ] {
            let path = home.join(path);
            assert_eq!([chrome.owns(&path, home), safari.owns(&path, home)], [by_chrome, by_safari], "{path:?}");
        }
    }
}
