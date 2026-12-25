//! Module 1, Cleanup: finds removable files. Scanning never changes anything on disk.
use crate::apps::{self, Parts, Piece};
use crate::browsers;
use crate::judge;
use crate::machine::{Machine, Places};
use crate::photos::Picture;
use crate::progress::Progress;
use crate::protection::{Malware, malware};
use crate::remove::{FileId, RemoveError, leave_in_cloud, move_to_trash};
use crate::startup::{self, Chore};
use crate::threats::{self, Look};
use crate::twins::{self, Twin};
use crate::updates::Update;
use crate::walk::{Entry, Kind, Usage, Walker, list_dir};
use cleancraft_core::{Base, CHROMIUM_CACHES, Category, Pick, RULES, Rule, Safety, is_apple};
use rayon::prelude::*;
use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The one that stays when an extra one goes.
#[derive(Clone, Debug)]
pub struct Kept {
    pub path: PathBuf,
    pub id: FileId,
    pub picture: Option<Arc<Picture>>,
}

impl Kept {
    /// Whether `item` still has its other one: an equal one for a copy, the same file as before for a picture.
    fn still_stands_for(&self, item: &Item, progress: &Progress) -> bool {
        match item.category {
            Category::SimilarPhotos => FileId::of(&self.path).is_ok_and(|id| id == self.id),
            _ => twins::same(&item.path, &self.path, progress),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    pub path: PathBuf,
    /// The rule folder this item must stay inside when it is removed.
    pub root: PathBuf,
    /// What a person knows it by; the file name when there is nothing better.
    pub label: String,
    pub category: Category,
    pub safety: Safety,
    /// Its app is running right now, or something has it open.
    pub in_use: bool,
    pub usage: Usage,
    pub id: FileId,
    /// For an extra copy or a similar picture: the one that stays.
    pub kept: Option<Kept>,
    /// For a person's own files: the last sign that somebody used it, in Unix seconds.
    pub last_used: Option<i64>,
    pub picture: Option<Arc<Picture>>,
    /// For an app and for what a removed one left: everything that goes with it. `usage` counts it too.
    pub parts: Option<Box<Parts>>,
}

impl Item {
    /// Trash is only reported: emptying it is permanent, so that stays with Finder. An open app or browser writes
    /// its files again, and some things can only be removed by an administrator.
    pub fn removable(&self) -> bool {
        let guarded = || self.parts.as_ref().is_some_and(|p| p.guarded);
        match self.category {
            Category::Trash => false,
            Category::BrowserData | Category::LocalCopies => !self.in_use,
            // It is stopped first.
            Category::Threats | Category::CloudFiles => !guarded(),
            c => !(c.is_app() && (self.in_use || guarded())),
        }
    }
    /// What goes to the Trash with it.
    pub fn with(&self) -> &[Piece] {
        self.parts.as_ref().map_or(&[], |p| &p.with)
    }
    pub fn selected_by_default(&self) -> bool {
        self.safety == Safety::Safe && (!self.in_use || self.category == Category::Threats)
    }
}

#[derive(Debug, Default)]
pub struct Report {
    /// Largest first.
    pub items: Vec<Item>,
    /// Folders macOS would not let us list; Full Disk Access usually fixes this.
    pub blocked: Vec<PathBuf>,
    /// Newer versions of installed apps, by name.
    pub updates: Vec<Update>,
    /// Nobody answered the question about updates.
    pub offline: bool,
    /// Maintenance tasks, for Smart Care.
    pub chores: Vec<Chore>,
    /// This Mac has no malware rules that can be read, so nobody looked for any.
    pub unchecked: bool,
}

impl Report {
    pub fn total(&self, category: Category) -> u64 {
        self.items.iter().filter(|i| i.category == category).map(|i| i.usage.bytes).sum()
    }
}

/// One folder a rule covers.
struct Root {
    rule: &'static Rule,
    path: PathBuf,
    /// Whose files these are: the rule's name for it, or what its `*` stood for.
    app: Option<String>,
    /// The app that works in here is running.
    busy: bool,
}

/// Fills in a rule's `*`. Folders that can't be listed go to `blocked`, those reached through a symlink nowhere.
fn roots(rule: &'static Rule, base: &Path, blocked: &mut Vec<PathBuf>) -> Vec<(PathBuf, Option<String>)> {
    let mut found = vec![(base.to_path_buf(), None)];
    for part in rule.folder.split('/').filter(|p| !p.is_empty()) {
        let Some((start, end)) = part.split_once('*') else {
            found.iter_mut().for_each(|(path, _)| path.push(part));
            continue;
        };
        let mut next = Vec::new();
        for (folder, _) in found {
            let listed = list_dir(&folder, |e| {
                let name = e.name.to_string_lossy();
                let fits = name.len() >= start.len() + end.len() && name.starts_with(start) && name.ends_with(end);
                if e.kind == Kind::Dir && !e.is_mount && fits {
                    next.push((folder.join(e.name), Some(name.into_owned())));
                }
            });
            if matches!(listed, Err(e) if e.kind() == ErrorKind::PermissionDenied) {
                blocked.push(folder);
            }
        }
        found = next;
    }
    // A place that can't be resolved for lack of permission is kept, so that listing it reports it.
    found.retain(|(path, _)| path.canonicalize().map_or_else(|e| e.kind() == ErrorKind::PermissionDenied, |real| real == *path));
    found
}

fn wanted(pick: Pick, e: &Entry<'_>) -> bool {
    let named = |names: &[&str]| e.name.to_str().is_some_and(|n| names.contains(&n));
    let has_ext = |exts: &[&str]| Path::new(e.name).extension().and_then(|x| x.to_str()).is_some_and(|x| exts.iter().any(|w| x.eq_ignore_ascii_case(w)));
    let solid = matches!(e.kind, Kind::File | Kind::Dir);
    let fits = match pick {
        Pick::Children | Pick::Attachments | Pick::OldVersions(_) => solid,
        Pick::Named(names) => solid && named(names),
        Pick::Chromium => solid && named(CHROMIUM_CACHES),
        Pick::Files(exts) => e.kind == Kind::File && has_ext(exts),
        Pick::DeadAgents | Pick::BrokenPreferences => e.kind == Kind::File && has_ext(&["plist"]),
        Pick::OldBackups | Pick::DeadSimulators => e.kind == Kind::Dir,
    };
    fits && !e.is_mount && !named(&[".DS_Store", ".localized"])
}

/// What to call a candidate, or `None` when it isn't junk.
fn judge(root: &Root, path: &Path, home: &Path, machine: &Machine) -> Option<String> {
    let name = path.file_name()?.to_string_lossy();
    let junk = match root.rule.pick {
        Pick::DeadAgents => judge::is_dead_agent(path),
        Pick::BrokenPreferences => judge::is_broken_preference(path),
        Pick::OldVersions(link) => judge::is_old_version(path, &home.join(link)),
        Pick::OldBackups => return judge::old_backup(path),
        Pick::DeadSimulators => {
            let dead = machine.dead_simulators.contains(name.as_ref());
            return dead.then(|| judge::simulator_name(path).unwrap_or_else(|| name.into_owned()));
        }
        Pick::Attachments => return Some(judge::attachment_name(path).unwrap_or_else(|| name.into_owned())),
        Pick::Children | Pick::Files(_) | Pick::Named(_) | Pick::Chromium => true,
    };
    junk.then(|| match &root.app {
        Some(app) if *app != name => format!("{app} · {name}"),
        _ => name.into_owned(),
    })
}

pub(crate) fn usage(path: &Path, meta: &std::fs::Metadata, walker: &Walker) -> Usage {
    use std::os::unix::fs::MetadataExt;
    if meta.is_dir() { walker.measure(path) } else { Usage { bytes: meta.blocks() * 512, files: 1, newest: meta.mtime(), ..Usage::default() } }
}

/// Measures one candidate. `None` when there is nothing in it to clean.
fn look(root: &Root, path: PathBuf, home: &Path, machine: &Machine, walker: &Walker) -> Option<Item> {
    let rule = root.rule;
    let label = judge(root, &path, home, machine)?;
    let meta = path.symlink_metadata().ok()?;
    let id = FileId::of(&path).ok()?;
    let usage = usage(&path, &meta, walker);
    if usage.files == 0 && usage.denied == 0 {
        return None;
    }
    let name = path.file_name()?.to_string_lossy();
    // Apple's own caches can hold sync state, so a person decides about those.
    let apple = rule.category == Category::AppCaches && (is_apple(&name) || root.app.as_deref().is_some_and(is_apple));
    let safety = match rule.pick {
        _ if apple => Safety::Review,
        Pick::Attachments if judge::is_untouched(&path) => Safety::Safe,
        _ => rule.safety,
    };
    let in_use = root.busy || machine.runs(&name) || machine.uses(&path);
    Some(Item {
        in_use,
        label,
        safety,
        category: rule.category,
        path,
        root: root.path.clone(),
        usage,
        id,
        kept: None,
        last_used: None,
        picture: None,
        parts: None,
    })
}

/// The extra copies in Downloads. A folder may be one somebody works in, so a person decides about those.
fn extras(places: &Places, machine: &Machine, walker: &Walker, blocked: &mut Vec<PathBuf>) -> Vec<Item> {
    let root = places.home.join("Downloads");
    if root.canonicalize().is_ok_and(|real| real != root) {
        return Vec::new();
    }
    let found = twins::find(&root, machine, &walker.progress).unwrap_or_else(|e| {
        if e.kind() == ErrorKind::PermissionDenied {
            blocked.push(root.clone());
        }
        Vec::new()
    });
    let item = |Twin { path, kept, is_dir }: Twin| {
        let usage = usage(&path, &path.symlink_metadata().ok()?, walker);
        if usage.bytes < twins::SMALLEST {
            return None;
        }
        Some(Item {
            root: root.clone(),
            label: path.file_name()?.to_string_lossy().into_owned(),
            category: Category::Duplicates,
            safety: if is_dir { Safety::Review } else { Safety::Safe },
            in_use: machine.uses(&path),
            usage,
            id: FileId::of(&path).ok()?,
            kept: Some(Kept { id: FileId::of(&kept).ok()?, path: kept, picture: None }),
            last_used: None,
            picture: None,
            parts: None,
            path,
        })
    };
    found.into_iter().filter_map(item).collect()
}

/// Every candidate of the rules for these categories, not measured yet.
fn gather(places: &Places, machine: &Machine, of: impl Fn(Category) -> bool, blocked: &mut Vec<PathBuf>) -> Vec<(Root, Vec<PathBuf>)> {
    let mut claimed: HashSet<PathBuf> = HashSet::new();
    let mut found: Vec<(Root, Vec<PathBuf>)> = Vec::new();

    for rule in RULES.iter().filter(|r| of(r.category)) {
        let base = match rule.base {
            Base::Home => &places.home,
            Base::UserCache => match &places.user_cache {
                Some(cache) => cache,
                None => continue,
            },
        };
        for (path, app) in roots(rule, base, blocked) {
            claimed.insert(path.clone());
            if matches!(rule.pick, Pick::Chromium) && !judge::is_chromium(&path) {
                continue;
            }
            let mut paths = Vec::new();
            let listed = list_dir(&path, |e| {
                let child = path.join(e.name);
                if wanted(rule.pick, &e) && claimed.insert(child.clone()) {
                    paths.push(child);
                }
            });
            if matches!(listed, Err(e) if e.kind() == ErrorKind::PermissionDenied) {
                blocked.push(path.clone());
            }
            if !paths.is_empty() {
                let app = rule.app.map(str::to_owned).or(app);
                let busy = rule.owner.into_iter().chain(app.as_deref()).any(|a| machine.runs(a)) || machine.holds_profile(&path);
                found.push((Root { rule, path, app, busy }, paths));
            }
        }
    }
    found
}

/// Installers waiting in Downloads and on the Desktop, for the Applications page.
pub(crate) fn installers(places: &Places, machine: &Machine, walker: &Walker, blocked: &mut Vec<PathBuf>) -> Vec<Item> {
    let found = gather(places, machine, |c| c == Category::DiskImages, blocked);
    let items = found.iter().flat_map(|(root, paths)| paths.iter().filter_map(|p| look(root, p.clone(), &places.home, machine, walker)));
    items.collect()
}

pub fn scan(places: &Places, machine: &Machine, walker: &Walker) -> Report {
    let mut report = Report::default();
    let mut found = gather(places, machine, |_| true, &mut report.blocked);
    let found: Vec<(&Root, PathBuf)> = found.iter_mut().flat_map(|(root, paths)| std::mem::take(paths).into_iter().map(|p| (&*root, p))).collect();
    // Looking for copies is one more step, and so are what removed apps left and malware.
    walker.progress.expect(found.len() + 3);
    let mut blocked = Vec::new();
    let left = || {
        let left = apps::leftovers(places, machine, walker, crate::history::now() as i64);
        walker.progress.step();
        left
    };
    let known = || {
        let known = malware(places, machine, walker, Look::default(), false);
        walker.progress.step();
        known
    };
    let look = || {
        rayon::join(
            || {
                let measured = found.into_par_iter().filter_map(|(root, path)| {
                    let item = look(root, path, &places.home, machine, walker);
                    walker.progress.step();
                    item
                });
                rayon::join(|| measured.collect::<Vec<Item>>(), left)
            },
            || {
                let copies = extras(places, machine, walker, &mut blocked);
                walker.progress.step();
                copies
            },
        )
    };
    let (((mut items, left), copies), Malware { items: threats, blocked: shut, checked }) = rayon::join(look, known);
    // An extra copy of an installer is listed as the copy it is.
    let twice: HashSet<&PathBuf> = copies.iter().map(|i| &i.path).collect();
    items.retain(|i| !twice.contains(&i.path));
    items.extend(copies);
    let twice: HashSet<PathBuf> = items.iter().map(|i| i.path.clone()).collect();
    items.extend(left.into_iter().filter(|i| !twice.contains(&i.path)));
    // Something harmful is nothing else besides.
    items.retain(|i| !threats.iter().any(|t| i.path.starts_with(&t.path)));
    items.extend(threats);
    report.chores = startup::chores(places, machine, crate::history::now() as i64);
    report.items = items;
    report.blocked.extend(blocked);
    report.blocked.extend(shut);
    report.unchecked = checked.is_none();
    report.blocked.sort();
    report.blocked.dedup();
    report.items.sort_by(|a, b| b.usage.bytes.cmp(&a.usage.bytes).then(a.path.cmp(&b.path)));
    report
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub moved: Vec<Item>,
    pub failed: Vec<(Item, RemoveError)>,
}

/// Moves the given items to the Trash; ones already there are skipped, and so is what an app started
/// to use after the scan. For an extra one it is checked once more that the other one is still there.
/// When it is asked to stop, the items it hasn't reached stay where they are and are in neither list.
/// `machine` must be fresh.
pub fn clean(mut items: Vec<Item>, machine: &Machine, progress: &Progress) -> Outcome {
    let mut out = Outcome::default();
    progress.expect(items.len());
    // Copies come last: by then it is settled whether the other one stayed.
    items.sort_by_key(|i| i.category);
    for item in items.into_iter().filter(Item::removable) {
        if progress.is_stopped() {
            break;
        }
        let extra = |p: &Piece| item.category == Category::AppLeftovers && machine.uses(&p.path);
        let opened = match item.category {
            // Nobody has to close a threat: it is stopped.
            Category::Threats => false,
            _ => !item.in_use && (machine.uses(&item.path) || item.with().iter().any(extra) || browsers::reopened(&item, machine)),
        };
        let alone = item.kept.as_ref().is_some_and(|kept| !kept.still_stands_for(&item, progress));
        if progress.is_stopped() {
            break;
        }
        if opened {
            out.failed.push((item, RemoveError::InUse));
        } else if alone {
            out.failed.push((item, RemoveError::LastCopy));
        } else {
            if item.category == Category::Threats {
                threats::stop(&item);
            }
            take(item, &mut out);
        }
        progress.step();
    }
    out
}

/// Moves one item with everything that goes with it. An app whose own folder stays keeps its files; of
/// what a removed app left, each part goes for itself.
fn take(mut item: Item, out: &mut Outcome) {
    let Parts { with, about, .. } = item.parts.take().map(|p| *p).unwrap_or_default();
    let own = item.usage.bytes.saturating_sub(with.iter().map(|p| p.bytes).sum());
    let first = Piece { path: item.path.clone(), root: item.root.clone(), id: item.id, bytes: own };
    let mut moved: Vec<Piece> = Vec::new();
    for piece in std::iter::once(first).chain(with) {
        let whole = piece.path == item.path;
        let gone = match item.category {
            Category::LocalCopies => leave_in_cloud(&piece.path, &piece.root, piece.id),
            _ => move_to_trash(&piece.path, &piece.root, piece.id).map(drop),
        };
        match gone {
            Ok(()) => moved.push(piece),
            // A cleanup may have taken it first.
            Err(RemoveError::Gone) if !whole => {}
            Err(e) => {
                let stays = Item { path: piece.path, root: piece.root, id: piece.id, usage: Usage { bytes: piece.bytes, ..item.usage }, ..item.clone() };
                out.failed.push((stays, e));
                if whole && item.category.is_app() {
                    return;
                }
            }
        }
    }
    let bytes = moved.iter().map(|p| p.bytes).sum();
    let mut moved = moved.into_iter();
    if let Some(first) = moved.next() {
        let parts = Parts { with: moved.collect(), about, ..Parts::default() };
        let parts = (!parts.with.is_empty() || parts.about.is_some()).then(|| Box::new(parts));
        out.moved.push(Item { path: first.path, usage: Usage { bytes, ..item.usage }, parts, ..item });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    struct Home {
        places: Places,
        _dir: tempfile::TempDir,
    }

    impl Home {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            Self { places: Places { home: dir.path().canonicalize().unwrap(), user_cache: None }, _dir: dir }
        }
        fn at(&self, file: &str) -> PathBuf {
            self.places.home.join(file)
        }
        fn put(&self, file: &str, body: &[u8]) {
            let p = self.at(file);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, body).unwrap();
        }
        fn junk(&self, files: &[&str]) {
            files.iter().for_each(|f| self.put(f, &[1; 9000]));
        }
        fn scan(&self, machine: &Machine) -> Report {
            scan(&self.places, machine, &Walker::default())
        }
        /// Every item: its path, what it is called, and whether it comes selected.
        fn found(&self, machine: &Machine) -> Vec<(String, String, bool)> {
            let report = self.scan(machine);
            assert!(report.blocked.is_empty());
            let name = |i: &Item| i.path.strip_prefix(&self.places.home).unwrap().to_str().unwrap().to_owned();
            // What removed apps left has its own tests.
            let items = report.items.iter().filter(|i| i.category != Category::AppLeftovers);
            let mut got: Vec<_> = items.map(|i| (name(i), i.label.clone(), i.selected_by_default())).collect();
            got.sort();
            got
        }
        fn expect(&self, machine: &Machine, want: &[(&str, &str, bool)]) {
            let want: Vec<_> = want.iter().map(|(p, l, s)| ((*p).to_owned(), (*l).to_owned(), *s)).collect();
            assert_eq!(self.found(machine), want);
        }
    }

    fn dict(entries: &str) -> String {
        format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict>{entries}</dict></plist>")
    }

    #[test]
    fn a_stopped_cleanup_leaves_the_rest_alone() {
        let h = Home::new();
        h.junk(&["Library/Caches/com.example.a/x"]);
        let progress = Progress::default();
        progress.stop();
        let out = clean(h.scan(&Machine::default()).items, &Machine::default(), &progress);
        assert!(out.moved.is_empty() && out.failed.is_empty());
        assert_eq!(progress.steps(), (0, 1));
        assert!(h.at("Library/Caches/com.example.a/x").exists());
    }

    /// The kept copy goes away in different ways, so nothing here reaches the real Trash.
    #[test]
    fn the_last_copy_stays() {
        let h = Home::new();
        let big = |byte| vec![byte; 200_000];
        for (file, byte) in [("setup.dmg", 1), ("setup (1).dmg", 1), ("a.pdf", 2), ("a copy.pdf", 2)] {
            h.put(&format!("Downloads/{file}"), &big(byte));
        }
        h.put("Downloads/old/x", &big(3));
        h.put("Downloads/old 2/x", &big(3));
        h.expect(
            &Machine::default(),
            &[
                ("Downloads/a copy.pdf", "a copy.pdf", true),
                ("Downloads/old 2", "old 2", false),
                ("Downloads/setup (1).dmg", "setup (1).dmg", true),
                ("Downloads/setup.dmg", "setup.dmg", false),
            ],
        );
        let items: Vec<_> = h.scan(&Machine::default()).items.into_iter().filter(|i| i.kept.is_some()).collect();
        assert_eq!(items.len(), 3);
        fs::remove_file(h.at("Downloads/setup.dmg")).unwrap();
        h.put("Downloads/a.pdf", &big(9));
        h.put("Downloads/old/new", b"x");
        let out = clean(items, &Machine::default(), &Progress::default());
        assert!(out.moved.is_empty());
        assert!(out.failed.len() == 3 && out.failed.iter().all(|f| f.1 == RemoveError::LastCopy));
        assert!(h.at("Downloads/setup (1).dmg").exists() && h.at("Downloads/a copy.pdf").exists() && h.at("Downloads/old 2/x").exists());
    }

    #[test]
    fn what_was_opened_after_the_scan_stays() {
        let h = Home::new();
        h.junk(&["Library/Caches/com.example.a/x"]);
        let items = h.scan(&Machine::default()).items;
        let now = Machine { open: [h.at("Library/Caches/com.example.a/x")].into(), ..Machine::default() };
        let out = clean(items, &now, &Progress::default());
        assert!(out.moved.is_empty());
        assert_eq!(out.failed.iter().map(|f| &f.1).collect::<Vec<_>>(), [&RemoveError::InUse]);
        assert!(h.at("Library/Caches/com.example.a/x").exists());
    }

    #[test]
    fn classifies_without_double_counting() {
        let h = Home::new();
        h.junk(&[
            "Library/Caches/Homebrew/downloads/x",
            "Library/Caches/com.example.editor/x",
            "Library/Caches/com.example.open/x",
            "Library/Caches/com.example.open.helper/x",
            "Library/Caches/com.apple.thing/x",
            "Library/Caches/CloudKit/x",
            "Library/Caches/held/deep/x",
            "Library/Caches/ms-playwright/chromium-1/x",
            "Downloads/Setup.DMG",
            "Desktop/tool.pkg",
            "Downloads/thesis.pdf",
            "Documents/keep.txt",
        ]);
        let agent = |program: &str| dict(&format!("<key>ProgramArguments</key><array><string>{program}</string></array>"));
        h.put("Library/LaunchAgents/alive.plist", agent("/bin/ls").as_bytes());
        h.put("Library/LaunchAgents/dead.plist", agent("/nope/gone").as_bytes());
        h.put("Library/LaunchAgents/usb.plist", agent("/Volumes/Usb/tool").as_bytes());

        let mut machine = Machine { open: [h.at("Library/Caches/held/deep/x")].into(), ..Machine::default() };
        machine.add_app(Some("com.example.open"), None);
        h.expect(
            &machine,
            &[
                ("Desktop/tool.pkg", "tool.pkg", false),
                ("Downloads/Setup.DMG", "Setup.DMG", false),
                ("Library/Caches/CloudKit", "CloudKit", false),
                ("Library/Caches/Homebrew/downloads", "Homebrew · downloads", true),
                ("Library/Caches/com.apple.thing", "com.apple.thing", false),
                ("Library/Caches/com.example.editor", "com.example.editor", true),
                ("Library/Caches/com.example.open", "com.example.open", false),
                ("Library/Caches/com.example.open.helper", "com.example.open.helper", false),
                ("Library/Caches/held", "held", false),
                ("Library/Caches/ms-playwright/chromium-1", "Playwright · chromium-1", false),
                ("Library/LaunchAgents/dead.plist", "dead.plist", false),
            ],
        );
    }

    #[test]
    fn app_folders_give_only_their_caches() {
        let h = Home::new();
        let support = "Library/Application Support";
        h.junk(&[
            &format!("{support}/Chat/Cache/Cache_Data/x"),
            &format!("{support}/Chat/GPUCache/x"),
            &format!("{support}/Chat/Local Storage/messages"),
            &format!("{support}/Open/Code Cache/js/x"),
            &format!("{support}/Locked/Cache/Cache_Data/x"),
            &format!("{support}/Stale/Cache/Cache_Data/x"),
            ".gemini/antigravity-browser-profile/Default/Cache/x",
            ".gemini/antigravity-browser-profile/Default/History",
            // Its own idea of a cache, not Chromium's.
            &format!("{support}/Studio/Cache/project"),
            "Library/Containers/com.example.box/Data/Library/Caches/images/x",
            "Library/Containers/com.example.box/Data/Library/Logs/box.log",
            "Library/Containers/com.example.box/Data/Documents/novel",
            "Library/Containers/com.apple.box/Data/Library/Caches/images/x",
            "elsewhere/x",
        ]);
        symlink("Mac.local-7", h.at("Library/Application Support/Locked/SingletonLock")).unwrap();
        symlink("Mac.local-8", h.at("Library/Application Support/Stale/SingletonLock")).unwrap();
        symlink("Mac.local-7", h.at(".gemini/antigravity-browser-profile/SingletonLock")).unwrap();
        fs::create_dir_all(h.at("Library/Containers/com.example.link/Data/Library")).unwrap();
        symlink(h.at("elsewhere"), h.at("Library/Containers/com.example.link/Data/Library/Caches")).unwrap();

        let mut machine = Machine { processes: [7].into(), ..Machine::default() };
        machine.add_app(Some("com.example.browser"), Some("Open"));
        h.expect(
            &machine,
            &[
                (".gemini/antigravity-browser-profile/Default/Cache", "Antigravity · Cache", false),
                ("Library/Application Support/Chat/Cache", "Chat · Cache", true),
                ("Library/Application Support/Chat/GPUCache", "Chat · GPUCache", true),
                ("Library/Application Support/Locked/Cache", "Locked · Cache", false),
                ("Library/Application Support/Open/Code Cache", "Open · Code Cache", false),
                ("Library/Application Support/Stale/Cache", "Stale · Cache", true),
                ("Library/Containers/com.apple.box/Data/Library/Caches/images", "com.apple.box · images", false),
                ("Library/Containers/com.example.box/Data/Library/Caches/images", "com.example.box · images", true),
                ("Library/Containers/com.example.box/Data/Library/Logs/box.log", "com.example.box · box.log", true),
            ],
        );
    }

    #[test]
    fn ai_tools_keep_their_chats_and_the_version_in_use() {
        let h = Home::new();
        let versions = ".local/share/claude/versions";
        for v in ["1", "2", "3"] {
            h.junk(&[&format!("{versions}/{v}")]);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.junk(&[
            ".claude/projects/chat.jsonl",
            ".claude/shell-snapshots/a.sh",
            ".gemini/tmp/id/chats/x",
            ".codex/cache/codex_apps_tools/x",
            ".codex/sessions/x",
        ]);
        let snapshot = (".claude/shell-snapshots/a.sh", "Claude Code · a.sh");
        let codex = (".codex/cache/codex_apps_tools", "Codex · codex_apps_tools", true);
        // Without the link nobody knows which version is needed.
        h.expect(&Machine::default(), &[(snapshot.0, snapshot.1, true), codex]);

        fs::create_dir_all(h.at(".local/bin")).unwrap();
        symlink(h.at(&format!("{versions}/2")), h.at(".local/bin/claude")).unwrap();
        let first = format!("{versions}/1");
        h.expect(&Machine::default(), &[(snapshot.0, snapshot.1, true), codex, (&first, "Claude Code · 1", true)]);

        // An older version can still be running in another window.
        let machine = Machine { open: [h.at(&first)].into(), names: ["claude".to_owned()].into(), ..Machine::default() };
        h.expect(&machine, &[(snapshot.0, snapshot.1, false), codex, (&first, "Claude Code · 1", false)]);
    }

    #[test]
    fn only_backups_with_a_newer_one_are_old() {
        let h = Home::new();
        let backup = |folder: &str, device: &str, date: &str, state: &str| {
            let root = format!("Library/Application Support/MobileSync/Backup/{folder}");
            let info = format!("<key>Device Name</key><string>Phone {device}</string><key>Target Identifier</key><string>{device}</string>");
            h.put(&format!("{root}/Info.plist"), dict(&info).as_bytes());
            let status = format!("<key>Date</key><date>{date}T10:00:00Z</date><key>SnapshotState</key><string>{state}</string>");
            h.put(&format!("{root}/Status.plist"), dict(&status).as_bytes());
        };
        backup("a-old", "a", "2025-01-02", "finished");
        backup("a", "a", "2026-01-02", "finished");
        backup("b", "b", "2024-01-02", "finished");
        // The newer one never finished, so the older one is the only good one.
        backup("c-old", "c", "2025-01-02", "finished");
        backup("c", "c", "2026-01-02", "uploading");
        h.junk(&["Library/Application Support/MobileSync/Backup/OtherApp.Versions/x"]);
        h.expect(&Machine::default(), &[("Library/Application Support/MobileSync/Backup/a-old", "Phone a, 2025-01-02", false)]);
    }

    #[test]
    fn damaged_settings_and_changed_attachments_are_told_apart() {
        let h = Home::new();
        h.put("Library/Preferences/com.example.fine.plist", dict("<key>a</key><true/>").as_bytes());
        h.put("Library/Preferences/com.example.broken.plist", b"bplist00 not really");
        h.put("Library/Preferences/com.example.empty.plist", b"");
        h.put("Library/Preferences/notes.txt", b"not a list");
        let mail = "Library/Containers/com.apple.mail/Data/Library/Mail Downloads";
        h.junk(&[&format!("{mail}/ID-1/bill.pdf"), &format!("{mail}/ID-2/form.pdf")]);
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(600);
        fs::File::options().write(true).open(h.at(&format!("{mail}/ID-2/form.pdf"))).unwrap().set_modified(later).unwrap();
        h.expect(
            &Machine::default(),
            &[
                (&format!("{mail}/ID-1"), "bill.pdf", true),
                (&format!("{mail}/ID-2"), "form.pdf", false),
                ("Library/Preferences/com.example.broken.plist", "com.example.broken.plist", false),
            ],
        );
    }

    #[test]
    fn only_simulators_without_a_system_are_offered() {
        let h = Home::new();
        let device = |id: &str| {
            let info = "<key>name</key><string>iPhone 17</string><key>runtime</key><string>com.apple.CoreSimulator.SimRuntime.iOS-27-0</string>";
            h.put(&format!("Library/Developer/CoreSimulator/Devices/{id}/device.plist"), dict(info).as_bytes());
        };
        device("AAAA");
        device("BBBB");
        h.expect(&Machine::default(), &[]);
        let machine = Machine { dead_simulators: ["AAAA".to_owned()].into(), ..Machine::default() };
        h.expect(&machine, &[("Library/Developer/CoreSimulator/Devices/AAAA", "iPhone 17, iOS 27.0", false)]);
    }
}
