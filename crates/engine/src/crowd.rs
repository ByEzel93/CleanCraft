//! The open apps that hold on to what a person wants to clean, and asking them to quit. They are asked as with ⌘Q, so
//! they can save first or refuse; nothing is ended by force.

use crate::cleanup::Item;
pub(crate) use own::{front, is_open_at, show_info};
use std::path::{Path, PathBuf};

#[cfg_attr(target_os = "macos", path = "crowd/mac.rs")]
#[cfg_attr(target_os = "linux", path = "crowd/linux.rs")]
#[cfg_attr(windows, path = "crowd/windows.rs")]
mod own;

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
    /// Every app in the Dock, except Finder, which always runs, and CleanCraft.
    pub(crate) fn all() -> Vec<Self> {
        Self::running().into_iter().filter(|(docked, _)| *docked).map(|(_, app)| app).collect()
    }

    /// Those that are only in the menu bar or in the background too, and whether each is in the Dock. Programs that an
    /// app has inside itself aren't among them, unless they are apps of their own.
    pub(crate) fn running() -> Vec<(bool, Self)> {
        own::running()
    }

    /// Asks it to quit. False if the system can't pass that on.
    pub(crate) fn quit(process: i32) -> bool {
        own::quit(process)
    }

    pub fn is_open(&self) -> bool {
        own::is_open(self.process)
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

    /// Whether this app has to quit before all of these can go. One that isn't in the Dock only counts when it is to go
    /// itself: nobody knows all that waits in the menu bar.
    pub(crate) fn blocks(&self, docked: bool, items: &[&Item], home: &Path) -> bool {
        items.iter().any(|i| i.path == self.path || (docked && i.in_use && self.owns(&i.path, home)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_is_only_in_the_menu_bar_is_asked_about_itself() {
        let app = OpenApp { process: 0, id: "com.maker.tool".into(), name: "Tool".into(), path: "/Applications/Tool.app".into() };
        let home = Path::new("/Users/me");
        let item = |path: &str| Item {
            path: path.into(),
            root: "/".into(),
            label: String::new(),
            category: cleancraft_core::Category::AppCaches,
            safety: cleancraft_core::Safety::Safe,
            in_use: true,
            usage: crate::Usage::default(),
            id: crate::FileId { dev: 0, ino: 0 },
            kept: None,
            last_used: None,
            picture: None,
            parts: None,
        };
        let (itself, cache) = (item("/Applications/Tool.app"), item("/Users/me/Library/Caches/com.maker.tool"));
        assert_eq!([app.blocks(true, &[&itself], home), app.blocks(false, &[&itself], home)], [true, true]);
        assert_eq!([app.blocks(true, &[&cache], home), app.blocks(false, &[&cache], home)], [true, false]);
    }

    /// Makes a small app that stays open in the background, and quits it again.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "opens an app"]
    fn an_app_without_a_window_is_seen() {
        use std::process::Command;
        use std::time::Duration;
        let t = tempfile::tempdir().unwrap();
        let app = crate::sys::real(t.path()).unwrap().join("Quiet Try.app");
        let run = |program: &str, args: &[&str]| assert!(Command::new(program).args(args).status().unwrap().success(), "{program} {args:?}");
        let path = app.to_str().unwrap();
        run("/usr/bin/osacompile", &["-s", "-o", path, "-e", "on idle", "-e", "return 5", "-e", "end idle"]);
        let info = app.join("Contents/Info.plist");
        run("/usr/libexec/PlistBuddy", &["-c", "Add :LSUIElement bool true", "-c", "Add :CFBundleIdentifier string test.quiet.try", info.to_str().unwrap()]);
        run("/usr/bin/codesign", &["--force", "-s", "-", path]);
        assert!(!is_open_at(&app));
        run("/usr/bin/open", &["-g", path]);
        std::thread::sleep(Duration::from_secs(2));
        let found: Vec<_> = OpenApp::running().into_iter().filter(|(_, a)| a.path == app).collect();
        assert!(matches!(&found[..], [(false, one)] if one.is_open()) && is_open_at(&app), "{found:?}");
        assert!(OpenApp::all().iter().all(|a| a.path != app));
        assert!(OpenApp::quit(found[0].1.process));
        std::thread::sleep(Duration::from_secs(2));
        assert!(!is_open_at(&app));
    }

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
