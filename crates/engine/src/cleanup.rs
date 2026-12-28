//! Module 1, Cleanup: finds removable files. Scanning never changes anything on disk.
use crate::album;
use crate::apps::{self, Parts, Piece, Take};
use crate::browsers;
use crate::icons;
use crate::judge;
use crate::machine::{Machine, Places, ask_as_administrator};
use crate::photos::Picture;
use crate::prefs::{Care, Prefs};
use crate::programs::Program;
use crate::progress::{Mark, Progress};
use crate::protection::{Malware, malware};
use crate::remove::{
    Barrier, FileId, Handover, RemoveError, barrier, bins, delete_from_photos, delete_from_trash, delete_simulator_system, leave_in_cloud, move_loose_to_trash,
    move_to_trash, trash,
};
use crate::startup::{self, Chore, Tuned, Work};
use crate::sys;
use crate::thin;
use crate::threats::{self, Look};
use crate::twins::{self, Twin};
use crate::undo::Thrown;
use crate::updates::Update;
use crate::walk::{Entry, Kind, Usage, Walker, list_dir};
use crate::worktrees;
use cleancraft_core::apps::Holds;
use cleancraft_core::startup::Task;
use cleancraft_core::{Base, CHROMIUM_CACHES, Category, Pick, Rule, Safety, is_apple, is_kept_cache, is_setup, rules};
use rayon::prelude::*;
use std::collections::{BTreeSet, HashSet};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The one that stays when an extra one goes.
#[derive(Clone, Debug)]
pub struct Kept {
    pub path: PathBuf,
    pub id: FileId,
    pub picture: Option<Arc<Picture>>,
    /// Whether it could go as well, if the extra one stayed.
    pub free: bool,
    /// Of a picture in the Photos app, which has no file to look at.
    pub usage: Option<Usage>,
}

impl Kept {
    /// Whether `item` still has its other one: an equal one for a copy, the same file as before for a picture.
    fn still_stands_for(&self, item: &Item, progress: &Progress) -> bool {
        match item.category {
            Category::SimilarPhotos => album::identity(&self.path) == Some(self.id),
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
    /// An open app or browser writes its files again, and an open project needs what was built in it. What goes for
    /// good has to be out of use too.
    pub fn removable(&self) -> bool {
        match self.category {
            _ if self.goes_for_good() => !self.in_use,
            Category::BrowserData | Category::LocalCopies | Category::AppExtras | Category::OldVersions | Category::Projects | Category::Worktrees => {
                !self.in_use
            }
            // It is stopped first.
            Category::Threats => true,
            Category::CloudFiles => !self.is_guarded(),
            c => !(c.is_app() && self.in_use),
        }
    }
    /// Whether it is deleted instead of going to the Trash: it already lies there, or it can't be moved.
    pub fn goes_for_good(&self) -> bool {
        self.category == Category::Trash || self.is_simulator_system()
    }
    /// A system that Xcode's simulators run. macOS keeps them where only Xcode's own tool can remove them.
    pub fn is_simulator_system(&self) -> bool {
        self.category == Category::Xcode && (self.path.starts_with("/System") || self.path.starts_with("/Library/Developer/CoreSimulator"))
    }
    fn is_guarded(&self) -> bool {
        self.parts.as_ref().is_some_and(|p| p.guarded)
    }
    /// Whether macOS asks for a password before it goes.
    pub fn needs_password(&self) -> bool {
        self.take() != Take::OnlyFiles && self.is_guarded() && self.category != Category::CloudFiles
    }
    pub fn take(&self) -> Take {
        self.parts.as_ref().map(|p| p.take).unwrap_or_default()
    }
    /// The bytes that go, which are fewer when a part stays.
    pub fn weight(&self) -> u64 {
        let Some(parts) = self.parts.as_ref().filter(|p| p.take != Take::Everything) else { return self.usage.bytes };
        let all: u64 = parts.with.iter().map(|p| p.bytes).sum();
        let own = if parts.take == Take::OnlyFiles { 0 } else { self.usage.bytes.saturating_sub(all) };
        own + parts.with.iter().filter(|p| parts.takes(p)).map(|p| p.bytes).sum::<u64>()
    }
    /// An app that somebody changed after its maker had signed it. That is a risk, but no known malware.
    pub fn is_altered(&self) -> bool {
        self.parts.as_ref().is_some_and(|p| matches!(p.about, Some(crate::About::Threat { altered: true, .. })))
    }
    /// A picture in the Photos app, which only that app can delete.
    pub fn is_in_photos(&self) -> bool {
        album::is_in_photos(&self.path)
    }
    /// The note of Homebrew about an app that is gone.
    pub fn is_cask(&self) -> bool {
        self.category == Category::AppLeftovers && crate::casks::is_room(&self.root)
    }
    /// What goes with it when somebody gives the password.
    pub fn shared(&self) -> &[Piece] {
        self.parts.as_ref().map_or(&[], |p| &p.shared)
    }
    /// What goes to the Trash with it.
    pub fn with(&self) -> &[Piece] {
        self.parts.as_ref().map_or(&[], |p| &p.with)
    }
    /// What AI tools leave is never picked for a person, on no page: they should see first what they lose.
    pub fn selected_by_default(&self) -> bool {
        !matches!(self.category, Category::AiTools | Category::AiModels)
            && self.safety == Safety::Safe
            && (!self.in_use || self.category == Category::Threats || self.goes_while_open())
    }
    /// Caches and logs go while their app runs, where the system tells what it has open. That stays, and so does the
    /// folder itself.
    fn goes_while_open(&self) -> bool {
        sys::TELLS_WHAT_IS_OPEN && matches!(self.category, Category::AppCaches | Category::Logs) && !self.is_guarded()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Largest first.
    pub items: Vec<Item>,
    /// Folders macOS would not let us list; Full Disk Access usually fixes this.
    pub blocked: Vec<PathBuf>,
    /// Newer versions of installed apps, by name.
    pub updates: Vec<Update>,
    /// Installed programs that go with the tool that brought them. On a Mac apps are items.
    pub programs: Vec<Program>,
    /// Nobody answered the question about updates.
    pub offline: bool,
    /// Maintenance tasks, for Smart Care.
    pub chores: Vec<Chore>,
    /// This Mac has no malware rules that can be read, so nobody looked for any.
    pub unchecked: bool,
    /// Whether the pictures in the Photos app were looked at.
    pub photos: album::Access,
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
    found.retain(|(path, _)| crate::sys::real(path).map_or_else(|e| e.kind() == ErrorKind::PermissionDenied, |real| real == *path));
    found
}

fn wanted(pick: Pick, e: &Entry<'_>) -> bool {
    let named = |names: &[&str]| e.name.to_str().is_some_and(|n| names.contains(&n));
    let has_ext = |exts: &[&str]| Path::new(e.name).extension().and_then(|x| x.to_str()).is_some_and(|x| exts.iter().any(|w| x.eq_ignore_ascii_case(w)));
    let solid = matches!(e.kind, Kind::File | Kind::Dir);
    let fits = match pick {
        Pick::Children | Pick::Attachments | Pick::OldVersions(_) | Pick::Untouched => solid,
        Pick::Setups => e.kind == Kind::File && e.name.to_str().is_some_and(is_setup),
        Pick::Binned => solid && e.name.to_str().is_some_and(|n| n.starts_with("$R")),
        Pick::Except(names) => solid && !named(names),
        Pick::Named(names) => solid && named(names),
        Pick::Chromium => solid && named(CHROMIUM_CACHES),
        Pick::Files(exts) => e.kind == Kind::File && has_ext(exts),
        // `keybagd.log.0`, `wifi.log.3.bz2`: nobody writes to a numbered one any more.
        Pick::ClosedLogs => {
            e.kind == Kind::File && e.name.to_str().and_then(|n| n.split_once(".log.")).is_some_and(|(_, end)| end.starts_with(|c: char| c.is_ascii_digit()))
        }
        Pick::DeadAgents | Pick::BrokenPreferences => e.kind == Kind::File && has_ext(&["plist"]),
        Pick::SpareFilms => e.kind == Kind::File && has_ext(&["mov"]),
        // Safari's is a folder.
        Pick::Unfinished => solid && has_ext(&["crdownload", "part", "partial", "opdownload", "aria2", "download"]),
        Pick::OldBackups | Pick::DeadSimulators | Pick::OldKegs | Pick::WrittenOff | Pick::OldEngines | Pick::Superseded | Pick::NpxTools => {
            e.kind == Kind::Dir
        }
        Pick::OutrunApps => e.kind == Kind::Dir && e.name.to_str().is_some_and(judge::is_app_version),
    };
    fits && !e.is_mount && !named(&[".DS_Store", ".localized", "desktop.ini"])
}

/// What to call a candidate, or `None` when it isn't junk.
fn judge(root: &Root, path: &Path, home: &Path, machine: &Machine) -> Option<String> {
    let name = path.file_name()?.to_string_lossy();
    let junk = match root.rule.pick {
        Pick::DeadAgents => judge::is_dead_agent(path),
        Pick::BrokenPreferences => judge::is_broken_preference(path),
        Pick::OldVersions(link) => judge::is_old_version(path, &home.join(link)),
        Pick::OldKegs => judge::is_old_keg(path),
        Pick::WrittenOff => judge::is_written_off(path),
        Pick::OldEngines => judge::is_old_engine(path),
        Pick::Superseded => judge::is_superseded(path),
        Pick::OutrunApps => judge::is_outrun(path),
        Pick::Untouched => judge::is_left_alone(path, crate::history::now()),
        Pick::Binned => return Some(judge::name_in_bin(path).unwrap_or_else(|| name.into_owned())),
        Pick::Unfinished => judge::is_given_up(path, crate::history::now()),
        Pick::OldBackups => return judge::old_backup(path),
        Pick::SpareFilms => {
            return judge::spare_film(path).filter(|_| !machine.uses(path)).map(|film| format!("{} · {film}", root.rule.app.unwrap_or_default()));
        }
        Pick::NpxTools => return Some(format!("npx · {}", judge::npx_tool(path).unwrap_or_else(|| name.into_owned()))),
        Pick::DeadSimulators => {
            let dead = machine.dead_simulators.contains(name.as_ref());
            return dead.then(|| judge::simulator_name(path).unwrap_or_else(|| name.into_owned()));
        }
        Pick::Attachments => return Some(judge::attachment_name(path).unwrap_or_else(|| name.into_owned())),
        Pick::Children | Pick::Except(_) | Pick::ClosedLogs | Pick::Files(_) | Pick::Named(_) | Pick::Chromium | Pick::Setups => true,
    };
    // Caches and logs are often named after the id of their app.
    let is_boxed = path.strip_prefix(home).is_ok_and(|p| p.starts_with(".var/app"));
    let known = |id: &str| match root.rule.category {
        Category::AppCaches | Category::Logs => icons::known_name(id).or_else(|| judge::boxed_name(id).filter(|_| is_boxed)),
        _ => None,
    };
    junk.then(|| match &root.app {
        Some(app) if *app != name => format!("{} · {name}", known(app).as_deref().unwrap_or(app)),
        _ => known(&name).unwrap_or_else(|| name.into_owned()),
    })
}

pub(crate) fn usage(path: &Path, meta: &std::fs::Metadata, walker: &Walker) -> Usage {
    if meta.is_dir() { walker.measure(path) } else { Usage { bytes: sys::room(meta), files: 1, newest: sys::changed(meta), ..Usage::default() } }
}

/// A folder may go to the Trash with a part that the system opens for nobody, like some caches of Shortcuts. Nobody could
/// empty it from there, so it stays where it is. What belongs to everyone goes with the password instead.
fn would_get_stuck(category: Category, everyones: bool, barrier: Barrier) -> bool {
    category != Category::Trash && !everyones && barrier == Barrier::Closed
}

/// Measures one candidate. `None` when there is nothing in it to clean.
fn look(root: &Root, path: PathBuf, home: &Path, machine: &Machine, walker: &Walker) -> Option<Item> {
    let rule = root.rule;
    let label = judge(root, &path, home, machine)?;
    walker.progress.look_at(&label);
    let meta = path.symlink_metadata().ok()?;
    let id = FileId::of(&path).ok()?;
    let usage = usage(&path, &meta, walker);
    if usage.files == 0 && usage.denied == 0 {
        return None;
    }
    let name = path.file_name()?.to_string_lossy();
    let everyones = matches!(rule.base, Base::Shared | Base::SystemLog | Base::Users | Base::Apps);
    // The pictures of all icons, and what macOS notes about itself, are its own business.
    let own = name == "com.apple.iconservices.store" || (is_apple(&name) && rule.category != Category::SystemCaches);
    if everyones && (usage.bytes == 0 || own) {
        return None;
    }
    // Some of Apple's own caches hold sync state, so a person decides about those.
    let apple = rule.category == Category::AppCaches && (is_kept_cache(&name) || root.app.as_deref().is_some_and(is_kept_cache));
    let safety = match rule.pick {
        _ if apple => Safety::Review,
        Pick::Attachments if judge::is_untouched(&path) => Safety::Safe,
        _ => rule.safety,
    };
    // What can't go isn't offered, and what needs the password says so.
    let barrier = if rule.category == Category::Trash || usage.denied > 0 { barrier(&path, id.dev) } else { Barrier::None };
    if would_get_stuck(rule.category, everyones, barrier) {
        return None;
    }
    let closed = rule.category == Category::Trash && (barrier == Barrier::Closed || usage.held > 0);
    let safety = if closed { Safety::Review } else { safety };
    let guarded = (rule.category == Category::Trash && barrier == Barrier::Password) || (everyones && !apps::can_move(&path));
    let in_use = root.busy || machine.runs(&name) || machine.uses(&path);
    let mut item = Item {
        in_use,
        label,
        safety,
        category: rule.category,
        root: root.path.clone(),
        usage,
        id,
        kept: None,
        last_used: None,
        picture: None,
        parts: guarded.then(|| Box::new(Parts { guarded, ..Parts::default() })),
        path,
    };
    if item.in_use && item.goes_while_open() {
        // Only what can go is promised.
        match item.usage.bytes.saturating_sub(machine.held_bytes(&item.path)) {
            0 => item.safety = Safety::Review,
            loose => item.usage.bytes = loose,
        }
    }
    Some(item)
}

/// The extra copies in Downloads. A folder may be one somebody works in, so a person decides about those.
fn extras(places: &Places, machine: &Machine, walker: &Walker, blocked: &mut Vec<PathBuf>) -> Vec<Item> {
    let root = places.folders.downloads.clone();
    if crate::sys::real(&root).is_ok_and(|real| real != root) {
        return Vec::new();
    }
    let found = twins::find(&root, machine, &walker.progress).unwrap_or_else(|e| {
        if e.kind() == ErrorKind::PermissionDenied {
            blocked.push(root.clone());
        }
        Vec::new()
    });
    let item = |Twin { path, kept, kept_free, is_dir }: Twin| {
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
            kept: Some(Kept { id: FileId::of(&kept).ok()?, path: kept, picture: None, free: kept_free, usage: None }),
            last_used: None,
            picture: None,
            parts: None,
            path,
        })
    };
    found.into_iter().filter_map(item).collect()
}

/// What a rule wants of `folder` and no other rule has. Of something in which another rule has a place of its own, only
/// the rest is taken, part by part.
fn choose(pick: Pick, folder: &Path, claimed: &mut BTreeSet<PathBuf>, paths: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut shared = Vec::new();
    list_dir(folder, |e| {
        let child = folder.join(e.name);
        if !wanted(pick, &e) || claimed.contains(&child) {
            return;
        }
        // Paths sort part by part, so what is inside a folder comes right after it.
        if claimed.range(child.clone()..).next().is_some_and(|p| p.starts_with(&child)) {
            shared.push(child);
        } else {
            claimed.insert(child.clone());
            paths.push(child);
        }
    })?;
    // A rule for certain names doesn't mean the same names further down. One that can't be listed stays as it is.
    if matches!(pick, Pick::Children | Pick::Except(_) | Pick::Untouched) {
        shared.iter().for_each(|part| drop(choose(pick, part, claimed, paths)));
    }
    Ok(())
}

/// Every candidate of the rules for these categories, not measured yet. The other rules keep their places to themselves.
fn gather(places: &Places, machine: &Machine, of: impl Fn(Category) -> bool, blocked: &mut Vec<PathBuf>) -> Vec<(Root, Vec<PathBuf>)> {
    let mut claimed: BTreeSet<PathBuf> = BTreeSet::new();
    let mut found: Vec<(Root, Vec<PathBuf>)> = Vec::new();

    for rule in rules(places.host) {
        // Nobody has to know about a folder that isn't looked at.
        let mut unasked = Vec::new();
        let blocked = if of(rule.category) { &mut *blocked } else { &mut unasked };
        let bases = match rule.base {
            Base::Home => vec![places.home.clone()],
            Base::Apps => places.app_folders(),
            Base::Shared if places.is_real() => vec![PathBuf::from("/Library")],
            Base::SystemLog if places.is_real() => vec![PathBuf::from("/private/var/log")],
            Base::Users if places.is_real() => vec![PathBuf::from("/Users")],
            Base::Homebrew if places.is_real() => {
                ["/opt/homebrew", "/usr/local"].map(PathBuf::from).into_iter().find(|p| p.join("Cellar").is_dir()).into_iter().collect()
            }
            Base::Shared | Base::SystemLog | Base::Users | Base::Homebrew => Vec::new(),
            Base::UserCache => places.user_cache.iter().cloned().collect(),
            Base::Downloads => vec![places.folders.downloads.clone()],
            Base::Desktop => vec![places.folders.desktop.clone()],
            Base::Bins if places.is_real() => bins(&places.home),
            Base::Bins => Vec::new(),
        };
        for (base, (path, app)) in bases.iter().flat_map(|base| roots(rule, base, blocked).into_iter().map(move |root| (base, root))).collect::<Vec<_>>() {
            // The last `*` stood for the engine; its app is what somebody knows.
            let app = if rule.base == Base::Apps {
                path.strip_prefix(base).ok().and_then(|p| Path::new(p.iter().next()?).file_stem()?.to_str().map(str::to_owned))
            } else {
                app
            };
            // Any folder could be one of these, so only those that are keep others away.
            if matches!(rule.pick, Pick::Chromium) && !judge::is_chromium(&path) {
                continue;
            }
            claimed.insert(path.clone());
            if !of(rule.category) {
                continue;
            }
            let mut paths = Vec::new();
            let listed = choose(rule.pick, &path, &mut claimed, &mut paths);
            // Full Disk Access wouldn't open a folder that belongs to the system.
            if matches!(listed, Err(e) if e.kind() == ErrorKind::PermissionDenied && rule.base != Base::Users) {
                blocked.push(path.clone());
            }
            if !paths.is_empty() {
                let app = rule.app.map(str::to_owned).or(app);
                let busy = rule.owners().any(|a| machine.runs(a)) || app.as_deref().is_some_and(|a| machine.runs(a)) || machine.holds_profile(&path);
                let busy = busy || (rule.is_one && machine.uses(&path));
                found.push((Root { rule, path, app, busy }, paths));
            }
        }
        if rule.category == Category::Trash && of(rule.category) && places.is_real() {
            found.extend(other_trashes(rule));
        }
    }
    found
}

/// A person's own Trash on each connected disk, with what lies in it.
fn other_trashes(rule: &'static Rule) -> Vec<(Root, Vec<PathBuf>)> {
    let look = |disk: PathBuf| {
        let path = disk.join(".Trashes").join(sys::user().to_string());
        // Not somebody else's place by way of a link.
        crate::sys::real(&path).ok().filter(|real| *real == path)?;
        let mut paths = Vec::new();
        list_dir(&path, |e| {
            if wanted(rule.pick, &e) {
                paths.push(path.join(e.name));
            }
        })
        .ok()?;
        let app = disk.file_name().map(|n| n.to_string_lossy().into_owned());
        (!paths.is_empty()).then_some((Root { rule, path, app, busy: false }, paths))
    };
    sys::other_disks().into_iter().filter_map(look).collect()
}

/// Installers waiting in Downloads and on the Desktop, for the Applications page.
pub(crate) fn installers(places: &Places, machine: &Machine, walker: &Walker, blocked: &mut Vec<PathBuf>) -> Vec<Item> {
    let found = gather(places, machine, |c| c == Category::DiskImages, blocked);
    let items = found.iter().flat_map(|(root, paths)| paths.iter().filter_map(|p| look(root, p.clone(), &places.home, machine, walker)));
    items.collect()
}

fn simulator_systems(machine: &Machine) -> impl Iterator<Item = Item> {
    let in_use = machine.runs("com.apple.iphonesimulator");
    machine.runtimes.iter().filter_map(move |r| {
        Some(Item {
            root: r.path.parent()?.to_path_buf(),
            label: r.name.clone(),
            category: Category::Xcode,
            safety: Safety::Review,
            in_use,
            usage: Usage { bytes: r.bytes, files: 1, ..Usage::default() },
            id: FileId::of(&r.path).ok()?,
            path: r.path.clone(),
            kept: None,
            last_used: None,
            picture: None,
            parts: None,
        })
    })
}

/// Smart Care's scan. What `prefs` leaves out isn't looked for at all.
pub fn scan(places: &Places, machine: &Machine, walker: &Walker, prefs: &Prefs) -> Report {
    scan_in_turn(places, machine, walker, prefs, Vec::new, |_| {})
}

/// The same, one part after the other, each with the whole Mac at its hands. That takes no longer than all at once, and
/// a person sees what is going on. `newer` gives the updates once they are known; `tell` gets the report as it is
/// after each part.
pub(crate) fn scan_in_turn(
    places: &Places,
    machine: &Machine,
    walker: &Walker,
    prefs: &Prefs,
    newer: impl FnOnce() -> Vec<Update>,
    mut tell: impl FnMut(&Report),
) -> Report {
    let mut report = Report::default();
    let mut newer = Some(newer);
    let progress = &walker.progress;
    for (turn, care) in Care::ALL.into_iter().enumerate().filter(|(_, care)| !prefs.leave.contains(care)) {
        if progress.is_stopped() {
            break;
        }
        progress.begin(turn, 1);
        match care {
            Care::Cleanup => report.items = junk(places, machine, walker, prefs, &mut report.blocked),
            Care::Protection => {
                let Malware { items: threats, blocked, checked } = malware(places, machine, walker, Look::default());
                // Something harmful is nothing else besides.
                report.items.retain(|i| !threats.iter().any(|t| i.path.starts_with(&t.path)));
                report.items.extend(threats);
                report.blocked.extend(blocked);
                report.unchecked = checked.is_none();
            }
            Care::Performance => report.chores = startup::chores(places, machine, crate::history::now() as i64),
            Care::Applications => {
                progress.expect_more(1);
                let left = apps::leftovers(places, machine, walker, crate::history::now() as i64);
                progress.step();
                let known: Vec<PathBuf> = report.items.iter().map(|i| i.path.clone()).collect();
                let threats: Vec<PathBuf> = report.items.iter().filter(|i| i.category == Category::Threats).map(|i| i.path.clone()).collect();
                let new = |i: &Item| !known.contains(&i.path) && !threats.iter().any(|t| i.path.starts_with(t));
                report.items.extend(left.into_iter().filter(new));
                report.updates = newer.take().map(|newer| newer()).unwrap_or_default();
            }
            Care::Clutter => {
                let mut copies = extras(places, machine, walker, &mut report.blocked);
                copies.retain(|c| !report.items.iter().any(|i| i.category == Category::Threats && c.path.starts_with(&i.path)));
                // An extra copy of an installer is listed as the copy it is.
                report.items.retain(|i| !copies.iter().any(|c| c.path == i.path));
                report.items.extend(copies);
            }
        }
        progress.step();
        report.blocked.sort();
        report.blocked.dedup();
        report.items.sort_by(|a, b| b.usage.bytes.cmp(&a.usage.bytes).then(a.path.cmp(&b.path)));
        tell(&report);
    }
    report
}

/// What the Cleanup page is about.
fn junk(places: &Places, machine: &Machine, walker: &Walker, prefs: &Prefs, blocked: &mut Vec<PathBuf>) -> Vec<Item> {
    let wanted = |c| !prefs.skip.contains(&c);
    let mut found = gather(places, machine, wanted, blocked);
    let found: Vec<(&Root, PathBuf)> = found.iter_mut().flat_map(|(root, paths)| std::mem::take(paths).into_iter().map(|p| (&*root, p))).collect();
    // What apps carry for others is one more step; the last one is taken by whoever asked.
    walker.progress.expect(found.len() + 2);
    let (mut items, extras) = rayon::join(
        || {
            let measured = found.into_par_iter().filter_map(|(root, path)| {
                let item = look(root, path, &places.home, machine, walker);
                walker.progress.step();
                item
            });
            measured.collect::<Vec<Item>>()
        },
        || {
            let extras = if wanted(Category::AppExtras) { thin::scan(places, machine, walker) } else { Vec::new() };
            walker.progress.step();
            extras
        },
    );
    items.extend(extras);
    items.extend(simulator_systems(machine).filter(|_| wanted(Category::Xcode)));
    items
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub moved: Vec<Item>,
    pub failed: Vec<(Item, RemoveError)>,
    /// The tasks that ran with the same password.
    pub ran: Tuned,
    /// Where each thing lies in the Trash, as far as it may go back from there.
    pub thrown: Vec<Thrown>,
}

/// Moves the given items to the Trash; ones already there are deleted for good. What an app started
/// to use after the scan is skipped. For an extra one it is checked once more that the other one is still there.
/// When it is asked to stop, the items it hasn't reached stay where they are and are in neither list.
/// What needs an administrator's password comes at the end, all at once; `question` is what macOS says when it asks.
/// `machine` must be fresh.
pub fn clean(items: Vec<Item>, machine: &Machine, question: &str, progress: &Progress) -> Outcome {
    clean_and_run(items, &[], machine, question, progress)
}

/// The same. Tasks that need the password run where the files do that need it, so nobody types it twice.
pub(crate) fn clean_and_run(mut items: Vec<Item>, tasks: &[Task], machine: &Machine, question: &str, progress: &Progress) -> Outcome {
    let mut out = Outcome::default();
    progress.expect(items.len());
    // Copies come last: by then it is settled whether the other one stayed.
    items.sort_by_key(|i| i.category);
    // Items that need the password themselves, and files for everyone of an item that is already gone.
    let (mut guarded, mut shared): (Vec<Item>, Vec<(Item, Piece)>) = Default::default();
    let (pictures, files): (Vec<Item>, Vec<Item>) = items.into_iter().filter(Item::removable).partition(Item::is_in_photos);
    for item in files {
        if progress.is_stopped() {
            break;
        }
        let mark = Mark::Item(item.path.clone());
        progress.work_on(mark.clone());
        let waits = guarded.len();
        let extra = |p: &Piece| item.category == Category::AppLeftovers && machine.uses(&p.path);
        let loose = item.goes_while_open() && item.path.is_dir() && (item.in_use || machine.uses(&item.path));
        let opened = match item.category {
            // Nobody has to close a threat: it is stopped.
            Category::Threats => false,
            _ if loose => false,
            _ if item.goes_while_open() => !item.in_use && machine.holds(&item.path),
            // Somebody went to work on it.
            Category::Projects => machine.uses(&item.root),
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
        } else if item.category == Category::Worktrees && !worktrees::is_spare(&item) {
            out.failed.push((item, RemoveError::Changed));
        } else {
            if item.category == Category::Threats {
                threats::stop(&item);
            }
            match item.category {
                Category::AppExtras => match thin::slim(&item, progress) {
                    Ok(bytes) => out.moved.push(Item { usage: Usage { bytes, ..item.usage }, ..item }),
                    Err(e) => out.failed.push((item, e)),
                },
                // An app that belongs to the administrator is still theirs in the Trash.
                Category::Trash if item.needs_password() => guarded.push(item),
                _ if item.goes_for_good() => match delete(&item, machine, progress) {
                    Ok(()) => out.moved.push(item),
                    Err(e) => out.failed.push((item, e)),
                },
                _ if item.needs_password() => guarded.push(item),
                _ if loose => match move_loose_to_trash(&item.path, &item.root, item.id, |p| machine.holds(p)) {
                    Ok(()) => out.moved.push(item),
                    Err(e) => out.failed.push((item, e)),
                },
                _ => {
                    let own = item.path.clone();
                    // Without the app or its data, what is there for everyone stays too.
                    let pieces: Vec<Piece> = if item.take() == Take::Everything { item.shared().to_vec() } else { Vec::new() };
                    let rest = Item { parts: None, ..item.clone() };
                    take(item, None, &mut out);
                    if out.moved.last().is_some_and(|i| i.path == own) {
                        shared.extend(pieces.into_iter().map(|p| (rest.clone(), p)));
                    }
                }
            }
        }
        if guarded.len() == waits {
            let well = matches!((&mark, out.moved.last()), (Mark::Item(path), Some(last)) if last.path == *path);
            progress.end(mark, well);
        }
        progress.step();
    }
    if !progress.is_stopped() {
        with_password(guarded, shared, tasks, question, progress, &mut out);
        from_photos(pictures, progress, &mut out);
    }
    out
}

/// Photos deletes all of them at once, because macOS asks the person each time.
fn from_photos(pictures: Vec<Item>, progress: &Progress, out: &mut Outcome) {
    let mut ready = Vec::new();
    pictures.first().into_iter().for_each(|first| progress.work_on(Mark::Item(first.path.clone())));
    let marks: Vec<Mark> = pictures.iter().map(|i| Mark::Item(i.path.clone())).collect();
    for item in pictures {
        let why = match album::identity(&item.path) {
            None => Some(RemoveError::Gone),
            Some(id) if id != item.id => Some(RemoveError::Changed),
            Some(_) => item.kept.as_ref().is_some_and(|kept| !kept.still_stands_for(&item, progress)).then_some(RemoveError::LastCopy),
        };
        match why {
            Some(why) => out.failed.push((item, why)),
            None => ready.push(item),
        }
    }
    let end = if ready.is_empty() { Ok(()) } else { delete_from_photos(&ready.iter().map(|i| i.path.as_path()).collect::<Vec<_>>()) };
    for item in ready {
        match &end {
            // Photos may have kept one of them.
            Ok(()) if album::identity(&item.path).is_none() => out.moved.push(item),
            Ok(()) => out.failed.push((item, RemoveError::StillHere)),
            Err(why) => out.failed.push((item, why.clone())),
        }
        progress.step();
    }
    say_ended(marks, progress, out);
}

/// Says of each whether it went.
fn say_ended(marks: Vec<Mark>, progress: &Progress, out: &Outcome) {
    let moved: HashSet<&Path> = out.moved.iter().map(|i| i.path.as_path()).collect();
    for mark in marks {
        let well = match &mark {
            Mark::Item(path) => moved.contains(path.as_path()),
            Mark::Work(work) => out.ran.done.contains(work),
        };
        progress.end(mark, well);
    }
}

fn delete(item: &Item, machine: &Machine, progress: &Progress) -> Result<(), RemoveError> {
    if item.category == Category::Trash {
        return delete_from_trash(&item.path, &item.root, item.id);
    }
    let system = machine.runtimes.iter().find(|r| r.path == item.path).ok_or(RemoveError::Gone)?;
    delete_simulator_system(&system.id, &item.path, &item.root, item.id, progress)
}

fn with_password(guarded: Vec<Item>, shared: Vec<(Item, Piece)>, tasks: &[Task], question: &str, progress: &Progress, out: &mut Outcome) {
    let own = guarded.iter().map(|i| (i.path.as_path(), i.root.as_path(), i.id));
    let pieces = guarded.iter().flat_map(Item::shared).chain(shared.iter().map(|s| &s.1)).map(|p| (p.path.as_path(), p.root.as_path(), p.id));
    let things: Vec<_> = own.chain(pieces).collect();
    let Some(home) = std::env::home_dir().filter(|_| !things.is_empty() || !tasks.is_empty()) else { return };
    let plan = Handover::new(&things, &trash(&home));
    let script = startup::script(tasks) + &plan.script;
    // The tasks run first.
    let marks: Vec<Mark> = tasks.iter().map(|t| Mark::Work(Work::Run(*t))).chain(guarded.iter().map(|i| Mark::Item(i.path.clone()))).collect();
    marks.first().cloned().into_iter().for_each(|first| progress.work_on(first));
    let answer = if script.is_empty() { None } else { ask_as_administrator(&script, question, progress) };
    out.ran = startup::endings(tasks, answer.as_ref());
    let mut ends = plan.end(answer.as_ref()).into_iter();
    let firsts: Vec<_> = ends.by_ref().take(guarded.len()).collect();
    let mut later: Vec<(Item, Piece)> = Vec::new();
    for (item, end) in guarded.into_iter().zip(firsts) {
        let rest = Item { parts: None, ..item.clone() };
        later.extend(item.shared().iter().map(|p| (rest.clone(), p.clone())));
        take(item, Some(end), out);
    }
    say_ended(marks, progress, out);
    for ((item, piece), end) in later.into_iter().chain(shared).zip(ends) {
        match end {
            Ok(to) => {
                out.thrown.extend(Thrown::new(&piece, to, item.category));
                if let Some(whole) = out.moved.iter_mut().find(|i| i.path == item.path) {
                    whole.usage.bytes += piece.bytes;
                    whole.parts.get_or_insert_default().with.push(piece);
                }
            }
            Err(RemoveError::Gone) => {}
            Err(e) => {
                out.failed.push((Item { path: piece.path, root: piece.root, id: piece.id, usage: Usage { bytes: piece.bytes, ..Usage::default() }, ..item }, e))
            }
        }
    }
}

/// Moves one item with everything that goes with it. An app whose own folder stays keeps its files; of
/// what a removed app left, each part goes for itself. `first` is how the item itself ended, if that was already tried.
fn take(mut item: Item, mut first_end: Option<Result<PathBuf, RemoveError>>, out: &mut Outcome) {
    let mut parts = item.parts.take().map(|p| *p).unwrap_or_default();
    let own = item.usage.bytes.saturating_sub(parts.with.iter().map(|p| p.bytes).sum());
    let with: Vec<Piece> = std::mem::take(&mut parts.with).into_iter().filter(|p| parts.takes(p)).collect();
    let Parts { about, take, .. } = parts;
    let first = Piece { path: item.path.clone(), root: item.root.clone(), id: item.id, bytes: own, holds: Holds::Data };
    let first = (take != Take::OnlyFiles).then_some(first);
    let mut moved: Vec<Piece> = Vec::new();
    for piece in first.into_iter().chain(with) {
        let whole = piece.path == item.path;
        let gone = match item.category {
            _ if whole && first_end.is_some() => first_end.take().transpose(),
            Category::LocalCopies => leave_in_cloud(&piece.path, &piece.root, piece.id).map(|()| None),
            _ => move_to_trash(&piece.path, &piece.root, piece.id),
        };
        match gone {
            Ok(landed) => {
                out.thrown.extend(landed.and_then(|to| Thrown::new(&piece, to, item.category)));
                moved.push(piece);
            }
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
        // The app that stays stands for its files.
        let path = if take == Take::OnlyFiles { item.path.clone() } else { first.path };
        let parts = Parts { with: moved.collect(), about, take, ..Parts::default() };
        let parts = (!parts.with.is_empty() || parts.about.is_some()).then(|| Box::new(parts));
        out.moved.push(Item { path, usage: Usage { bytes, ..item.usage }, parts, ..item });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::link as symlink;
    use std::fs;

    struct Home {
        places: Places,
        _dir: tempfile::TempDir,
    }

    impl Home {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            Self { places: Places::like_a_mac(crate::sys::real(dir.path()).unwrap()), _dir: dir }
        }
        /// Of the system that keeps these folders there.
        fn with(folders: &[&str]) -> Self {
            let dir = tempfile::tempdir().unwrap();
            folders.iter().for_each(|folder| fs::create_dir_all(dir.path().join(folder)).unwrap());
            Self { places: Places::of(crate::sys::real(dir.path()).unwrap()), _dir: dir }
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
            scan(&self.places, machine, &Walker::default(), &Prefs::default())
        }
        /// Every item: its path, what it is called, and whether it comes selected.
        fn found(&self, machine: &Machine) -> Vec<(String, String, bool)> {
            let report = self.scan(machine);
            assert!(report.blocked.is_empty());
            let name = |i: &Item| crate::sys::below(&self.places.home, &i.path);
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
    fn what_could_never_leave_the_trash_stays_where_it_is() {
        use Barrier::{Closed, None as Nothing, Password};
        assert!(would_get_stuck(Category::AppCaches, false, Closed));
        assert!(!would_get_stuck(Category::AppCaches, false, Nothing) && !would_get_stuck(Category::AppCaches, false, Password));
        // It lies there already, and the page says why; what belongs to everyone goes with the password.
        assert!(!would_get_stuck(Category::Trash, false, Closed) && !would_get_stuck(Category::SystemCaches, true, Closed));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn simulator_systems_go_only_when_somebody_picks_them() {
        let runtime = |path: &str| crate::machine::Runtime { id: "A".into(), name: "iOS 27.2".into(), path: path.into(), bytes: 5 };
        let mut machine = Machine { runtimes: vec![runtime("/System/Library"), runtime("/System/gone")], ..Machine::default() };
        let items: Vec<Item> = simulator_systems(&machine).collect();
        assert!(matches!(&items[..], [one] if one.label == "iOS 27.2" && one.usage.bytes == 5 && one.goes_for_good()));
        assert!(items.iter().all(|i| i.removable() && !i.selected_by_default()));
        // Gone since the scan, so `simctl` is never asked.
        machine.runtimes.clear();
        let out = clean(items, &machine, "", &Progress::default());
        assert!(out.moved.is_empty() && out.failed[0].1 == RemoveError::Gone);
        machine.runtimes = vec![runtime("/System/Library")];
        machine.add_app(Some("com.apple.iphonesimulator"), None);
        assert!(simulator_systems(&machine).all(|i| !i.removable()), "a simulator is open");
    }

    /// In a home folder of its own, so this never goes near the real Trash.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_trash_is_emptied_for_good() {
        let h = Home::new();
        h.junk(&[".Trash/old/a", ".Trash/open/b", ".Trash/new"]);
        let mut machine = Machine::default();
        machine.open.insert(h.at(".Trash/open/b"));
        h.expect(&machine, &[(".Trash/new", "new", true), (".Trash/old", "old", true), (".Trash/open", "open", false)]);
        let items = h.scan(&machine).items;
        assert!(items.iter().all(|i| i.goes_for_good() && i.removable() != i.path.ends_with("open")));
        // Opened after the scan.
        machine.open.insert(h.at(".Trash/new"));
        let out = clean(items, &machine, "", &Progress::default());
        assert!(matches!(&out.moved[..], [one] if one.label == "old") && matches!(&out.failed[..], [(one, RemoveError::InUse)] if one.label == "new"));
        assert!(!h.at(".Trash/old").exists() && h.at(".Trash/open/b").exists() && h.at(".Trash/new").exists());
    }

    #[test]
    fn smart_care_looks_at_one_part_after_the_other() {
        let h = Home::new();
        h.junk(&["Library/Caches/com.example.a/x"]);
        for file in ["Downloads/bill.pdf", "Downloads/bill (1).pdf"] {
            h.put(file, &[7; 200_000]);
        }
        let look = |prefs: &Prefs| {
            let (walker, mut told) = (Walker::default(), Vec::new());
            let tell = |r: &Report| told.push((walker.progress.turn(), walker.progress.steps(), r.items.len(), r.chores.len()));
            let report = scan_in_turn(&h.places, &Machine::default(), &walker, prefs, Vec::new, tell);
            assert_eq!(report.items.len(), scan(&h.places, &Machine::default(), &Walker::default(), prefs).items.len());
            told
        };
        let told = look(&Prefs::default());
        assert_eq!(told.iter().map(|t| t.0).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
        assert!(told.iter().all(|(_, (done, all), ..)| done == all), "{told:?}");
        assert_eq!(told.iter().map(|t| t.2).collect::<Vec<_>>(), [1, 1, 1, 1, 2]);
        assert!(told[1].3 == 0 && told[2].3 > 0);
        let rest = look(&Prefs { leave: [Care::Protection, Care::Applications].into(), ..Prefs::default() });
        assert_eq!(rest.iter().map(|t| t.0).collect::<Vec<_>>(), [0, 2, 4]);
    }

    #[test]
    fn a_stopped_cleanup_leaves_the_rest_alone() {
        let h = Home::new();
        h.junk(&["Library/Caches/com.example.a/x"]);
        let progress = Progress::default();
        progress.stop();
        let out = clean(h.scan(&Machine::default()).items, &Machine::default(), "", &progress);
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
        let out = clean(items, &Machine::default(), "", &Progress::default());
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
        let out = clean(items, &now, "", &Progress::default());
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
                ("Library/Caches/com.apple.thing", "com.apple.thing", true),
                ("Library/Caches/com.example.editor", "com.example.editor", true),
                ("Library/Caches/com.example.open", "com.example.open", true),
                ("Library/Caches/com.example.open.helper", "com.example.open.helper", true),
                ("Library/Caches/held", "held", false),
                ("Library/Caches/ms-playwright/chromium-1", "Playwright · chromium-1", false),
                #[cfg(not(windows))] // Its programs lie on a disk with a letter.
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
                ("Library/Application Support/Locked/Cache", "Locked · Cache", true),
                ("Library/Application Support/Open/Code Cache", "Open · Code Cache", true),
                ("Library/Application Support/Stale/Cache", "Stale · Cache", true),
                ("Library/Containers/com.apple.box/Data/Library/Caches/images", "com.apple.box · images", true),
                ("Library/Containers/com.example.box/Data/Library/Caches/images", "com.example.box · images", true),
                ("Library/Containers/com.example.box/Data/Library/Logs/box.log", "com.example.box · box.log", true),
            ],
        );
    }

    /// A home folder of Windows, with much that people would miss.
    #[test]
    fn on_windows_only_what_comes_back_is_offered() {
        let (local, roaming) = ("AppData/Local", "AppData/Roaming");
        let chrome = format!("{local}/Google/Chrome/User Data");
        let editor = format!("{local}/JetBrains/WebStorm2026.2");
        let h = Home::with(&[local]);
        h.junk(&[
            &format!("{local}/npm-cache/_cacache/content/x"),
            &format!("{chrome}/Default/Cache/Cache_Data/x"),
            &format!("{chrome}/Default/Login Data"),
            &format!("{chrome}/Default/Local Storage/x"),
            &format!("{chrome}/Local State"),
            &format!("{local}/Mozilla/Firefox/Profiles/a.default/cache2/x"),
            &format!("{roaming}/Mozilla/Firefox/Profiles/a.default/logins.json"),
            &format!("{local}/Microsoft/Windows/INetCache/IE/x"),
            &format!("{local}/Microsoft/Windows/INetCache/Content.Outlook/AB12/bill.pdf"),
            &format!("{editor}/index/x"),
            &format!("{editor}/LocalHistory/x"),
            &format!("{editor}/caches/content.dat"),
            &format!("{local}/Discord/Update.exe"),
            &format!("{local}/Discord/app-1.0.9/x"),
            &format!("{local}/Discord/app-1.0.10/x"),
            &format!("{roaming}/discord/Cache/Cache_Data/x"),
            &format!("{roaming}/discord/Local Storage/x"),
            &format!("{roaming}/Open/Code Cache/js/x"),
            &format!("{roaming}/Open/lockfile"),
            &format!("{roaming}/mIRC/logs/friends.log"),
            &format!("{local}/Spotify/Data/song"),
            &format!("{local}/CapCut/User Data/Cache/effect/x"),
            &format!("{local}/Temp/just made/x"),
            &format!("{local}/NVIDIA/DXCache/x"),
            &format!("{local}/pypoetry/Cache/virtualenvs/shop/python.exe"),
            ".ollama/models/blobs/x",
            "Downloads/node-setup.exe",
            "Downloads/putty.exe",
            "Documents/thesis.docx",
            "Desktop/desktop.ini",
        ]);
        assert_eq!(h.places.host, cleancraft_core::host::Host::Windows);
        let mut want = [
            (".ollama/models/blobs".to_owned(), "Ollama · blobs", false),
            (format!("{chrome}/Default/Cache"), "Google Chrome · Cache", true),
            (format!("{editor}/index"), "WebStorm2026.2 · index", true),
            (format!("{local}/Discord/app-1.0.9"), "Discord · app-1.0.9", false),
            (format!("{local}/Microsoft/Windows/INetCache/Content.Outlook/AB12/bill.pdf"), "Outlook · bill.pdf", false),
            (format!("{local}/Microsoft/Windows/INetCache/IE"), "Windows · IE", true),
            (format!("{local}/Mozilla/Firefox/Profiles/a.default/cache2"), "Firefox · cache2", true),
            (format!("{local}/NVIDIA/DXCache"), "NVIDIA · DXCache", false),
            (format!("{local}/npm-cache/_cacache/content"), "npm · content", true),
            (format!("{local}/pypoetry/Cache/virtualenvs"), "Poetry · virtualenvs", false),
            (format!("{roaming}/Open/Code Cache"), "Open · Code Cache", true),
            (format!("{roaming}/discord/Cache"), "discord · Cache", true),
            ("Downloads/node-setup.exe".to_owned(), "node-setup.exe", false),
        ];
        want.sort();
        let want: Vec<_> = want.iter().map(|(path, label, goes)| (path.as_str(), *label, *goes)).collect();
        h.expect(&Machine::default(), &want);
        // Where nobody tells what is open, a running app keeps all of its caches.
        let open: Vec<_> = h.scan(&Machine::default()).items.into_iter().filter(|i| i.in_use).map(|i| i.label).collect();
        assert_eq!(open, ["Open · Code Cache"]);
    }

    /// A home folder of Linux, with much that people would miss.
    #[test]
    fn on_linux_only_what_comes_back_is_offered() {
        let h = Home::with(&[".config", ".local/share"]);
        h.junk(&[
            ".config/user-dirs.dirs",
            ".cache/pip/http/x",
            ".cache/google-chrome/Default/Cache/Cache_Data/x",
            ".config/google-chrome/Default/Login Data",
            ".cache/mozilla/firefox/a.default/cache2/x",
            ".cache/thumbnails/large/x",
            ".cache/JetBrains/WebStorm2026.2/index/x",
            ".cache/JetBrains/WebStorm2026.2/LocalHistory/x",
            ".var/app/com.jetbrains.WebStorm/cache/JetBrains/WebStorm2026.2/index/x",
            ".var/app/com.jetbrains.WebStorm/cache/JetBrains/WebStorm2026.2/LocalHistory/x",
            "snap/webstorm/common/.cache/JetBrains/WebStorm2026.2/caches/x",
            ".cache/huggingface/token",
            ".cache/huggingface/hub/model/x",
            ".cache/spotify/Storage/song",
            ".cache/rclone/vfs/not sent yet",
            ".cache/rclone/bisync/x",
            ".cache/zsh/history",
            ".cache/kioexec/krun/letter.odt",
            ".cache/some-app/x",
            ".config/Slack/Cache/Cache_Data/x",
            ".config/Slack/Local Storage/x",
            ".config/painter/settings",
            ".kube/cache/http/x",
            ".kube/cache/oidc-login/token",
            ".var/app/org.gimp.GIMP/cache/swap/x",
            ".var/app/org.gimp.GIMP/data/x",
            ".var/app/com.discordapp.Discord/config/discord/Code Cache/js/x",
            ".local/share/Steam/steamapps/common/game/x",
            ".local/share/Steam/steamapps/shadercache/440/x",
            ".local/share/Trash/files/old.iso",
            ".local/share/Trash/info/old.iso.trashinfo",
            "Downloads/tool.deb",
            "Downloads/app.AppImage",
        ]);
        assert_eq!(h.places.host, cleancraft_core::host::Host::Linux);
        let want = [
            (".cache/JetBrains/WebStorm2026.2/index", "WebStorm2026.2 · index", true),
            (".cache/google-chrome/Default/Cache", "Google Chrome · Cache", true),
            (".cache/huggingface/hub/model", "Hugging Face · model", false),
            (".cache/mozilla/firefox/a.default/cache2", "Firefox · cache2", true),
            (".cache/pip/http", "pip · http", true),
            (".cache/rclone/bisync", "rclone · bisync", false),
            (".cache/some-app", "some-app", false),
            (".cache/thumbnails", "thumbnails", true),
            (".config/Slack/Cache", "Slack · Cache", true),
            (".kube/cache/http", "Kubernetes · http", true),
            (".local/share/Steam/steamapps/shadercache/440", "Steam · 440", false),
            (".local/share/Trash/files/old.iso", "old.iso", true),
            (".var/app/com.discordapp.Discord/config/discord/Code Cache", "discord · Code Cache", true),
            (".var/app/com.jetbrains.WebStorm/cache/JetBrains/WebStorm2026.2/index", "WebStorm2026.2 · index", true),
            (".var/app/org.gimp.GIMP/cache/swap", "GIMP · swap", false),
            ("Downloads/tool.deb", "tool.deb", false),
        ];
        h.expect(&Machine::default(), &want);
    }

    /// The editors keep earlier versions of a person's code among their caches.
    #[test]
    fn local_history_stays() {
        let h = Home::new();
        let (storm, studio) = ("Library/Caches/JetBrains/WebStorm2026.2", "Library/Caches/Google/AndroidStudio2026.1");
        let mut files = vec!["Library/Caches/Google/Chrome/x".to_owned(), "Library/Caches/JetBrains/WebStorm2026.1/index/x".into()];
        for editor in [storm, studio] {
            files.extend(["LocalHistory/changes.storageData", "caches/content.dat", "index/x", "plugins-sandbox/x"].map(|f| format!("{editor}/{f}")));
        }
        h.junk(&files.iter().map(String::as_str).collect::<Vec<_>>());
        let open = Machine { open: [h.at(storm).join("index/x")].into(), ..Machine::default() };
        let want = |storm_goes: bool| {
            [
                ("Library/Caches/Google/AndroidStudio2026.1/index", "AndroidStudio2026.1 · index", true),
                ("Library/Caches/Google/AndroidStudio2026.1/plugins-sandbox", "AndroidStudio2026.1 · plugins-sandbox", false),
                ("Library/Caches/Google/Chrome", "Chrome", true),
                ("Library/Caches/JetBrains/WebStorm2026.1/index", "WebStorm2026.1 · index", true),
                ("Library/Caches/JetBrains/WebStorm2026.2/index", "WebStorm2026.2 · index", storm_goes),
                ("Library/Caches/JetBrains/WebStorm2026.2/plugins-sandbox", "WebStorm2026.2 · plugins-sandbox", false),
            ]
        };
        h.expect(&Machine::default(), &want(true));
        h.expect(&open, &want(false));
        let used = |machine: &Machine| h.scan(machine).items.iter().filter(|i| i.in_use).count();
        assert_eq!((used(&Machine::default()), used(&open)), (0, 2), "an open editor needs all of its caches");
        // Turned off in the settings, the history isn't somebody else's cache either.
        let prefs = Prefs { skip: [Category::DevTools].into(), ..Prefs::default() };
        let left = scan(&h.places, &Machine::default(), &Walker::default(), &prefs);
        assert_eq!(left.items.iter().map(|i| i.path.clone()).collect::<Vec<_>>(), [h.at("Library/Caches/Google/Chrome")]);
    }

    #[test]
    fn caches_that_hold_more_than_copies_wait_for_a_person() {
        let h = Home::new();
        let poetry = ["artifacts/x", "cache/x", "virtualenvs/shop-py3.14/bin/python"].map(|f| format!("Library/Caches/pypoetry/{f}"));
        let rclone = ["webgui/x", "vfs/drive/not sent yet", "vfsMeta/drive/x"].map(|f| format!("Library/Caches/rclone/{f}"));
        h.junk(&poetry.iter().chain(&rclone).map(String::as_str).collect::<Vec<_>>());
        h.expect(
            &Machine::default(),
            &[
                ("Library/Caches/pypoetry/artifacts", "Poetry · artifacts", true),
                ("Library/Caches/pypoetry/cache", "Poetry · cache", true),
                ("Library/Caches/pypoetry/virtualenvs", "Poetry · virtualenvs", false),
                ("Library/Caches/rclone/webgui", "rclone · webgui", false),
            ],
        );
    }

    #[test]
    fn the_folder_for_crash_reports_stays() {
        let h = Home::new();
        h.junk(&[
            "Library/Logs/DiagnosticReports/Some App-2026-12-26-131137.ips",
            "Library/Logs/DiagnosticReports/Retired/old.ips",
            "Library/Logs/Some App/a.log",
        ]);
        h.expect(
            &Machine::default(),
            &[
                ("Library/Logs/DiagnosticReports/Some App-2026-12-26-131137.ips", "Some App-2026-12-26-131137.ips", true),
                ("Library/Logs/Some App", "Some App", true),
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
        // None of it comes selected: people should see first what they lose.
        let snapshot = (".claude/shell-snapshots/a.sh", "Claude Code · a.sh", false);
        let codex = (".codex/cache/codex_apps_tools", "Codex · codex_apps_tools", false);
        // Without the link nobody knows which version is needed.
        h.expect(&Machine::default(), &[snapshot, codex]);

        fs::create_dir_all(h.at(".local/bin")).unwrap();
        symlink(h.at(&format!("{versions}/2")), h.at(".local/bin/claude")).unwrap();
        let first = format!("{versions}/1");
        h.expect(&Machine::default(), &[snapshot, codex, (&first, "Claude Code · 1", false)]);
        let busy = |machine: &Machine| h.scan(machine).items.iter().filter(|i| i.in_use).map(|i| i.label.clone()).collect::<HashSet<_>>();
        assert!(busy(&Machine::default()).is_empty());

        // An older version can still be running in another window.
        let machine = Machine { open: [h.at(&first)].into(), names: ["claude".to_owned()].into(), ..Machine::default() };
        assert_eq!(busy(&machine), ["Claude Code · a.sh", "Claude Code · 1"].map(str::to_owned).into());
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

    #[cfg(target_os = "macos")]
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
