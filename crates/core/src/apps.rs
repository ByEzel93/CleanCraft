//! Which files in a home folder belong to which app, and which were left by one that is gone.
//!
//! CleanMyMac was looked at for where apps keep files (MECHANICS.md). It also matches files by the words of
//! an app's name; here a file belongs to an app only by its bundle id, its group, or its whole name.
use crate::is_apple;
use crate::map::is_system_support;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// An app nobody opened for this many seconds is unused: six months.
pub const UNUSED: i64 = 183 * 24 * 60 * 60;

/// The last time somebody used an app, in Unix seconds. Spotlight's note goes missing when a Mac is set up
/// from another one or indexed again; then what the app itself wrote last tells. An app that was never opened
/// counts from the day it was added.
pub fn last_used(opened: Option<i64>, added: Option<i64>, written: Option<i64>) -> Option<i64> {
    opened.max(written).or(added)
}

/// What is lost with a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Holds {
    /// The app makes it again.
    Cache,
    Settings,
    /// May hold what a person made or received.
    #[default]
    Data,
}

/// A folder in the home folder where every app has its own entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shelf {
    pub folder: &'static str,
    pub holds: Holds,
    /// Apps also use their plain name here, not only their id.
    pub named: bool,
}

const fn shelf(folder: &'static str, holds: Holds, named: bool) -> Shelf {
    Shelf { folder, holds, named }
}

pub const SHELVES: &[Shelf] = &[
    shelf("Library/Application Support", Holds::Data, true),
    shelf("Library/Containers", Holds::Data, false),
    shelf("Library/Group Containers", Holds::Data, false),
    shelf("Library/WebKit", Holds::Data, false),
    shelf("Library/Application Scripts", Holds::Settings, false),
    shelf("Library/Cookies", Holds::Settings, false),
    shelf("Library/Preferences", Holds::Settings, false),
    shelf("Library/Preferences/ByHost", Holds::Settings, false),
    shelf("Library/Caches", Holds::Cache, true),
    shelf("Library/HTTPStorages", Holds::Cache, false),
    shelf("Library/Logs", Holds::Cache, true),
    shelf("Library/Saved Application State", Holds::Cache, false),
];

/// Only entries on these shelves say that there was an app. Libraries that apps are built with leave files
/// under their own ids in the other folders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    /// macOS makes one for an app or an extension and for nothing else.
    Sure,
    /// Updaters and installers write settings too, under the name of the same maker.
    Likely,
}

impl Shelf {
    pub fn anchor(&self) -> Option<Anchor> {
        match self.folder {
            "Library/Containers" => Some(Anchor::Sure),
            "Library/Preferences" => Some(Anchor::Likely),
            _ => None,
        }
    }
}

/// Folders of the whole Mac with the same kinds of entries. Only an administrator can clear them.
pub const SHARED: &[&str] = &[
    "/Library/Application Support",
    "/Library/Caches",
    "/Library/LaunchAgents",
    "/Library/LaunchDaemons",
    "/Library/Logs",
    "/Library/Preferences",
    "/Library/PrivilegedHelperTools",
];

/// Folders of apps that go by the name of their maker, in `Application Support`, `Caches` and `Logs`.
/// A `#` at the end stands for a version, as in `WebStorm2026.1`.
const MAKER_FOLDERS: &[(&str, &str)] = &[
    ("com.brave.browser", "BraveSoftware/Brave-Browser"),
    ("com.docker.docker", "Docker Desktop"),
    ("com.google.android.studio", "Google/AndroidStudio#"),
    ("com.google.chrome", "Google/Chrome"),
    ("com.google.chrome.beta", "Google/Chrome Beta"),
    ("com.google.chrome.canary", "Google/Chrome Canary"),
    ("com.jetbrains.clion", "JetBrains/CLion#"),
    ("com.jetbrains.datagrip", "JetBrains/DataGrip#"),
    ("com.jetbrains.goland", "JetBrains/GoLand#"),
    ("com.jetbrains.intellij", "JetBrains/IntelliJIdea#"),
    ("com.jetbrains.phpstorm", "JetBrains/PhpStorm#"),
    ("com.jetbrains.pycharm", "JetBrains/PyCharm#"),
    ("com.jetbrains.rider", "JetBrains/Rider#"),
    ("com.jetbrains.rubymine", "JetBrains/RubyMine#"),
    ("com.jetbrains.webstorm", "JetBrains/WebStorm#"),
    ("org.torproject.torbrowser", "TorBrowser-Data"),
];

/// The folder in a [`Shelf`] with names, "" for the shelf itself, and the entry in it that an app with this id has.
pub fn maker_folder(id: &str) -> Option<(&'static str, &'static str)> {
    let (_, path) = MAKER_FOLDERS.iter().find(|(owner, _)| owner.eq_ignore_ascii_case(id))?;
    Some(path.split_once('/').unwrap_or(("", path)))
}

/// Whether an entry is the one that [`maker_folder`] describes.
pub fn is_maker_entry(entry: &str, name: &str) -> bool {
    match entry.strip_suffix('#') {
        Some(start) => name.strip_prefix(start).is_some_and(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.')),
        None => entry == name,
    }
}

/// Ids of tools and system parts that no app bundle stands for, and of libraries that apps are built with.
const NOT_APPS: &[&str] = &[
    "com.bugsnag",
    "com.crashlytics",
    "com.firebase",
    "com.google.firebase",
    "com.launchdarkly",
    "com.mixpanel",
    "com.oracle.java",
    "com.segment",
    "edu.mit.kerberos",
    "io.sentry",
    "org.cups",
    "org.python",
    "org.sparkle-project",
    "org.swift",
];

/// Where many people publish: the maker comes only after these.
const HOSTS: &[&str] = &["app.netlify", "com.electron", "com.github", "com.gitlab", "com.tauri", "dev.tauri", "io.github", "io.gitlab"];

fn is_uuid(text: &str) -> bool {
    text.len() == 36 && text.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// The bundle id in an entry's name, in lower case: `com.maker.app` in `com.maker.app.savedState`.
pub fn id_in(name: &str) -> String {
    let mut id = name;
    for end in [".plist", ".savedState", ".binarycookies"] {
        id = id.strip_suffix(end).unwrap_or(id);
    }
    // Settings for this Mac alone end in its number.
    if let Some((rest, _)) = id.rsplit_once('.').filter(|(_, last)| is_uuid(last)) {
        id = rest;
    }
    id.to_lowercase()
}

/// Whether this reads like an app's bundle id: at least `com.maker.app`. Expects lower case.
pub fn is_app_id(id: &str) -> bool {
    let clean = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let first = id.split('.').next().unwrap_or_default();
    let domain = (2..=12).contains(&first.len()) && first.chars().all(|c| c.is_ascii_lowercase()) && !matches!(first, "group" | "systemgroup" | "homebrew");
    domain && id.matches('.').count() >= 2 && id.split('.').all(clean) && !is_apple(id) && !NOT_APPS.iter().any(|n| below(id, n))
}

/// `id` itself or something under it: `com.maker.app.helper` is below `com.maker.app`.
fn below(id: &str, top: &str) -> bool {
    id.strip_prefix(top).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// `com.maker` of `com.maker.app`.
pub fn maker(id: &str) -> &str {
    let parts = if HOSTS.iter().any(|h| below(id, h)) { 3 } else { 2 };
    id.match_indices('.').nth(parts - 1).and_then(|(end, _)| id.get(..end)).unwrap_or(id)
}

/// `id`, then without its last part, and so on, as long as it could be an app's.
fn shorter(id: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(id), |id| id.rsplit_once('.').map(|(rest, _)| rest))
        .enumerate()
        .take_while(|(n, id)| *n == 0 || id.matches('.').count() >= 2)
        .map(|(_, id)| id)
}

/// What one installed app may call its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Claims {
    /// Its bundle id, then those of the helpers and extensions inside it.
    pub ids: Vec<String>,
    pub names: Vec<String>,
    /// The groups it shares files in, as its signature lists them.
    pub groups: Vec<String>,
}

/// Tells whose an entry is. What more than one app claims is nobody's: it has to stay for the other.
#[derive(Debug, Default)]
pub struct Owners {
    ids: HashMap<String, Option<usize>>,
    names: HashMap<String, Option<usize>>,
    groups: HashMap<String, Option<usize>>,
}

impl Owners {
    pub fn new<'a>(apps: impl Iterator<Item = &'a Claims>) -> Self {
        let mut all = Self::default();
        let apps: Vec<&Claims> = apps.collect();
        let main = |app: &Claims| app.ids.first().map(|id| id.to_lowercase());
        let mut seen: HashMap<String, usize> = HashMap::new();
        apps.iter().filter_map(|a| main(a)).for_each(|id| *seen.entry(id).or_default() += 1);
        for (n, app) in apps.into_iter().enumerate() {
            // Two apps with one id can't be told apart, so nothing of theirs is only one's.
            let twin = main(app).and_then(|id| seen.get(&id)).is_some_and(|count| *count > 1);
            let claim = |map: &mut HashMap<String, Option<usize>>, key: &str, app: usize| {
                let owner = map.entry(key.to_lowercase()).or_insert(Some(app));
                if twin || *owner != Some(app) {
                    *owner = None;
                }
            };
            app.ids.iter().for_each(|id| claim(&mut all.ids, id, n));
            app.names.iter().filter(|name| name.len() > 2 && !is_system_support(name)).for_each(|name| claim(&mut all.names, name, n));
            app.groups.iter().for_each(|group| claim(&mut all.groups, group, n));
        }
        all
    }

    /// The place of the app that this entry of a shelf belongs to, in the order the apps were given.
    pub fn of(&self, name: &str, named: bool) -> Option<usize> {
        let id = id_in(name);
        if is_apple(&id) {
            return None;
        }
        if let Some(owner) = self.groups.get(&id) {
            return *owner;
        }
        // The closest one decides, so that nothing of `com.maker.app.beta` goes with `com.maker.app`.
        if let Some(owner) = shorter(&id).find_map(|id| self.ids.get(id)) {
            return *owner;
        }
        self.names.get(&name.to_lowercase()).copied().flatten().filter(|_| named)
    }
}

/// Everything that is known to be on this Mac, to tell what is left of the rest.
#[derive(Debug, Default)]
pub struct Known {
    ids: BTreeSet<String>,
    makers: HashSet<String>,
}

impl Known {
    pub fn add(&mut self, id: &str) {
        let id = id.to_lowercase();
        self.makers.insert(maker(&id).to_owned());
        self.ids.insert(id);
    }

    /// Whether it, something it is a part of, or a part of it is installed.
    pub fn has(&self, id: &str) -> bool {
        let part = format!("{id}.");
        std::iter::successors(Some(id), |id| id.rsplit_once('.').map(|(rest, _)| rest)).any(|id| self.ids.contains(id))
            || self.ids.range(part.clone()..).next().is_some_and(|next| next.starts_with(&part))
    }

    /// The installed one that comes closest to this id: itself, or what it is a part of.
    pub fn closest(&self, id: &str) -> Option<&str> {
        shorter(id).find_map(|id| self.ids.get(id)).map(String::as_str)
    }

    /// Whether another app of the same maker is installed: makers share files between their apps.
    pub fn has_maker(&self, id: &str) -> bool {
        self.makers.contains(maker(id))
    }
}

/// Puts the ids of removed apps together, so that `com.maker.app.helper` is listed with `com.maker.app`.
pub fn families(ids: BTreeSet<String>) -> BTreeMap<String, Vec<String>> {
    let mut all: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for id in &ids {
        let top = shorter(id).filter(|top| ids.contains(*top)).last().unwrap_or(id);
        all.entry(top.to_owned()).or_default().push(id.clone());
    }
    all
}

/// The app a group's folder is named after: `com.maker.app` in `group.com.maker.app` and `TEAM123456.com.maker.app`.
pub fn app_of_group(name: &str) -> Option<String> {
    let (first, rest) = name.split_once('.')?;
    let team = first.len() == 10 && first.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    (team || first == "group").then(|| rest.strip_prefix("group.").unwrap_or(rest).to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_read_from_names() {
        for (name, id) in [
            ("com.maker.App.plist", "com.maker.app"),
            ("com.maker.App.savedState", "com.maker.app"),
            ("com.maker.App.0A1B2C3D-0000-1111-2222-333344445555.plist", "com.maker.app"),
            ("com.maker.app.binarycookies", "com.maker.app"),
        ] {
            assert_eq!(id_in(name), id);
        }
        assert!(["com.maker.app", "io.github.someone.tool", "org.whispersystems.signal-desktop"].iter().all(|id| is_app_id(id)));
        for id in
            ["figma", "com.maker", "com.apple.dock", "group.com.maker.app", "org.cups.printingprefs", "com.maker..app", "2buahx.com.maker", "com.maker.my app"]
        {
            assert!(!is_app_id(id), "{id}");
        }
        assert_eq!(app_of_group("group.com.maker.App").as_deref(), Some("com.maker.app"));
        assert_eq!(app_of_group("ABCDE12345.group.com.maker.app").as_deref(), Some("com.maker.app"));
        assert_eq!(app_of_group("com.maker.app"), None);
    }

    #[test]
    fn files_go_with_their_own_app_only() {
        let app = |ids: &[&str], names: &[&str], groups: &[&str]| {
            let own = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect();
            Claims { ids: own(ids), names: own(names), groups: own(groups) }
        };
        let apps = [
            app(&["com.maker.app", "com.maker.app.share", "org.updater.Tool"], &["App", "Shared Name"], &["TEAM123456.shared", "group.com.maker.app"]),
            app(&["com.maker.app.beta", "org.updater.Tool"], &["App Beta", "Shared Name"], &["TEAM123456.shared"]),
            app(&["com.twin.app"], &["Twin"], &[]),
            app(&["com.other.dock"], &["Dock"], &[]),
            app(&["com.twin.app"], &["Twin 2"], &[]),
        ];
        let owners = Owners::new(apps.iter());
        for (name, owner) in [
            ("com.maker.App.plist", Some(0)),
            ("com.maker.app.helper", Some(0)),
            ("com.maker.app.beta", Some(1)),
            ("com.maker.app.beta.helper", Some(1)),
            ("com.maker.application", None),
            ("com.maker.other", None),
            ("group.com.maker.app", Some(0)),
            ("App", Some(0)),
            ("app beta", Some(1)),
            // More than one app uses these.
            ("TEAM123456.shared", None),
            ("org.updater.Tool", None),
            ("Shared Name", None),
            ("com.twin.app", None),
            ("Twin", None),
            // macOS's own.
            ("Dock", None),
            ("com.apple.app", None),
        ] {
            assert_eq!(owners.of(name, true), owner, "{name}");
        }
        assert_eq!(owners.of("App", false), None);
    }

    #[test]
    fn any_trace_of_use_counts() {
        assert_eq!(last_used(Some(5), Some(9), Some(3)), Some(5));
        assert_eq!(last_used(Some(5), Some(9), Some(7)), Some(7));
        assert_eq!(last_used(None, Some(9), Some(3)), Some(3));
        assert_eq!(last_used(None, Some(9), None), Some(9));
        assert_eq!(last_used(None, None, None), None);
    }

    #[test]
    fn some_folders_go_by_their_maker() {
        assert_eq!(maker_folder("com.jetbrains.WebStorm"), Some(("JetBrains", "WebStorm#")));
        assert_eq!(maker_folder("com.docker.docker"), Some(("", "Docker Desktop")));
        assert_eq!(maker_folder("com.maker.app"), None);
        for (entry, name, fits) in [
            ("WebStorm#", "WebStorm2026.1", true),
            ("WebStorm#", "WebStorm", false),
            ("WebStorm#", "WebStorm2026.1-backup", false),
            ("Chrome", "Chrome", true),
            ("Chrome", "Chrome for Testing", false),
        ] {
            assert_eq!(is_maker_entry(entry, name), fits, "{name}");
        }
    }

    #[test]
    fn leftovers_have_no_relative_here() {
        let mut known = Known::default();
        ["com.google.Chrome", "com.maker.suite.writer", "io.github.someone.tool"].iter().for_each(|id| known.add(id));
        for (id, has, maker) in [
            ("com.google.chrome", true, true),
            ("com.google.chrome.helper", true, true),
            ("com.google.drive", false, true),
            ("com.maker.suite", true, true),
            ("com.maker.sui", false, true),
            ("io.github.other.tool", false, false),
            ("com.gone.app", false, false),
        ] {
            assert_eq!((known.has(id), known.has_maker(id)), (has, maker), "{id}");
        }
        assert_eq!(known.closest("com.google.chrome.helper"), Some("com.google.chrome"));
        assert_eq!(known.closest("com.google.drive"), None);
        let ids = ["com.gone.app", "com.gone.app.helper", "com.gone.apps"].map(str::to_owned);
        let families = families(ids.into());
        assert_eq!(families.keys().collect::<Vec<_>>(), ["com.gone.app", "com.gone.apps"]);
        assert_eq!(families["com.gone.app"].len(), 2);
    }
}
