//! The session and its commands. Front ends read the session and change it only through
//! [`Session::dispatch`], so a window and a script can do the same things.
use crate::album::is_in_photos;
use crate::apps::Take;
use crate::apps::{self, Online};
use crate::autostart;
use crate::cleanup::{Item, Kept, Outcome, Report, clean_and_run, scan, scan_in_turn};
use crate::clutter;
use crate::crowd::{OpenApp, show_info};
use crate::drives::{self, Cloud, Drive};
use crate::growth::{self, Growth, growth};
use crate::history::{self, Cleaned, Freed, Watch};
use crate::ignored::{Ignored, Shelf};
use crate::inside;
use crate::install;
use crate::machine::{Machine, Places};
use crate::map::{self, Map};
use crate::prefs::{Care, Prefs};
use crate::programs;
use crate::progress::Mark;
use crate::protection::{self, About, Protection};
use crate::remove::RemoveError;
use crate::renewal::{self, Renewal, Site};
use crate::startup::{self, Startup, Tuned, Work};
use crate::sys;
use crate::tabs::{self, Tabs};
use crate::threats::Look;
use crate::tweaks::{self, Tweak, Tweaks};
use crate::undo::{Restored, Thrown, Undo, restore};
use crate::walk::{Usage, Walker};
use cleancraft_core::host::Host;
use cleancraft_core::protection::Weak;
use cleancraft_core::startup::Task;
use cleancraft_core::{Category, Safety};
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

/// The parts of the app that scan. Each has its own results and its own selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// Smart Care: junk, and a quick look at what each other part takes care of.
    Care,
    /// What can be cleaned by rule.
    Cleanup,
    /// A person's own files.
    Clutter,
    /// Everything, by size. Its report holds only what was picked last.
    Map,
    /// Installed apps, what removed ones left, and updates.
    Apps,
    /// Maintenance tasks and what starts by itself. It finds no files to clean, so its report stays empty.
    Startup,
    /// Malware, what browsers and macOS remember, what apps may do, and which protections are off.
    Protection,
    /// One cloud drive.
    Cloud,
    /// The open tabs of browsers. Like the startup part it finds no files.
    Tabs,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Scan(Part),
    Stop,
    /// Where My Clutter looks, the home folder or a folder in it, the Disk Map, any folder, or the cloud part, the folder
    /// of a drive. Counts from the next scan.
    LookIn(Part, PathBuf),
    /// How thoroughly the protection part looks for malware. Counts from its next scan and is remembered.
    LookFor(Look),
    /// Changes the settings. What is looked for changes with the next scan.
    Prefer(Prefs),
    /// Never lists this again.
    Ignore(Shelf, PathBuf),
    /// Lists it again from the next scan on.
    Unignore(Shelf, PathBuf),
    UnignoreAll,
    /// Looks again which cloud drives there are.
    FindDrives,
    Toggle(Part, PathBuf),
    /// Selects exactly these items; ones that weren't found or can't be removed are left out.
    Select(Part, Vec<PathBuf>),
    SetCategory(Part, Category, bool),
    SelectRecommended(Part),
    SelectNone(Part),
    /// Moves the selected items to the Trash, one category after the other, extra copies last. Of the files that a cloud
    /// has too, only the copy on this Mac goes.
    /// The text is what macOS says if it has to ask for the password.
    /// The tasks run along with it, so that macOS asks for the password once for everything. How they went is said by
    /// the next [`Command::Tune`] that asks for them.
    Clean(Part, String, Vec<Task>),
    /// Whatever is cleaned from here on counts as one cleanup, until this is said again.
    Begin,
    /// Puts back what the cleanup of this time moved to the Trash, as far as it still lies there; see
    /// [`Session::undoable`]. The text is what macOS says if it has to ask for the password.
    PutBack(u64, String),
    /// Does these things from the last scan of the startup or the protection part. The text is what macOS says if it has to ask for the password.
    Tune(Vec<Work>, String),
    /// Opens these apps so that they update themselves; for ones from the App Store, its page of updates.
    Update(Vec<PathBuf>),
    /// Shows an item in Finder.
    Reveal(PathBuf),
    /// Opens an item in its own app.
    Launch(PathBuf),
    /// Opens the Trash in Finder.
    OpenTrash,
    /// Opens the Full Disk Access page of System Settings.
    OpenDiskAccess,
    /// Lets this extra copy or shot stay, and offers the one that would have stayed.
    KeepInstead(PathBuf),
    /// Puts what lies in this found folder in its place, as soon as it is measured; see [`Session::take_opened`].
    LookInto(Part, PathBuf),
    /// Puts the folder back in the place of its parts, unless some of them are gone.
    Fold(Part, PathBuf),
    /// Selects all but one of each set of copies or shots, and nothing else of this category.
    Favour(Category, Favour),
    /// Asks the apps with these process numbers to quit, as ⌘Q does.
    Quit(Vec<i32>),
    /// Opens Finder's window with the details of an item.
    Info(PathBuf),
    /// What of this app somebody wants gone.
    Take(PathBuf, Take),
    /// Whether CleanCraft waits in the menu bar from the login on.
    StartAtLogin(bool),
    /// Changes a setting of macOS. The text is what macOS says if it has to ask for the password.
    Tweak(Tweak, String),
    /// Opens the page of System Settings where people allow one app to remove others.
    OpenAppManagement,
    OpenPhotosAccess,
    /// Opens the page of System Settings that lists what starts by itself.
    OpenLoginItems,
    /// Opens the page of System Settings where this protection is switched on.
    OpenProtection(Weak),
    /// Asks GitHub whether there is a newer CleanCraft; see [`Session::renewal`].
    LookForRenewal,
    /// Puts the newer CleanCraft that was found in the place of this one. The old one goes to the Trash.
    Renew,
    /// Opens a page about CleanCraft in the browser.
    Visit(Site),
}

/// Which ones of a set of copies go. One always stays: the one that is the least of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Favour {
    Oldest,
    Newest,
    Smallest,
    Largest,
    /// Files that the Photos app has too. Sets without a picture in there are left alone.
    OutsidePhotos,
}

impl Favour {
    pub const ALL: [Self; 5] = [Self::Oldest, Self::Newest, Self::Smallest, Self::Largest, Self::OutsidePhotos];

    /// The one with the highest number stays. `known` is what the scan saw of a picture in Photos.
    fn worth(self, path: &Path, known: Option<Usage>) -> Option<i64> {
        let (size, time) = match known {
            Some(usage) => (usage.bytes, usage.newest),
            None => path.symlink_metadata().ok().map(|m| (m.len(), sys::changed(&m)))?,
        };
        let size = i64::try_from(size).unwrap_or(i64::MAX);
        Some(match self {
            Self::Oldest => time,
            Self::Newest => -time,
            Self::Smallest => size,
            Self::Largest => -size,
            Self::OutsidePhotos => i64::from(is_in_photos(path)),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Scanning,
    Ready,
    Cleaning,
}

#[derive(Debug, Default)]
pub struct LastClean {
    /// What is no longer where it was.
    pub moved: Vec<PathBuf>,
    pub bytes: u64,
    /// How much of `bytes` was deleted for good instead of going to the Trash.
    pub erased: u64,
    /// What stayed, and why.
    pub failed: Vec<(PathBuf, String)>,
    /// macOS kept an app where it is, which a person can allow in System Settings.
    pub apps_guarded: bool,
}

/// What one part found, and what is selected of it.
#[derive(Default)]
struct Results {
    report: Report,
    selected: HashSet<PathBuf>,
    /// The folders whose parts are in the report instead of them.
    opened: BTreeMap<PathBuf, Item>,
}

impl Results {
    fn select(&mut self, wanted: impl Fn(&Item) -> bool) {
        self.selected = self.report.items.iter().filter(|i| i.removable() && wanted(i)).map(|i| i.path.clone()).collect();
    }

    fn chosen(&self) -> impl Iterator<Item = &Item> {
        self.report.items.iter().filter(|i| self.selected.contains(&i.path))
    }

    /// Lets an extra one stay in place of the one that did. Both keep their places in the list.
    fn keep_instead(&mut self, path: &Path) {
        let items = &mut self.report.items;
        let Some(item) = items.iter().find(|i| i.path == path).cloned() else { return };
        let Some(before) = item.kept.clone().filter(|k| k.free) else { return };
        let usage = match (before.usage, before.path.symlink_metadata()) {
            (Some(usage), _) => usage,
            (None, Ok(meta)) if meta.is_file() => Usage { bytes: sys::room(&meta), files: 1, newest: sys::changed(&meta), ..Usage::default() },
            // Two equal folders are equally large.
            (None, Ok(_)) => item.usage,
            (None, Err(_)) => return,
        };
        let known = item.is_in_photos().then_some(item.usage);
        let stays = Kept { path: item.path.clone(), id: item.id, picture: item.picture.clone(), free: true, usage: known };
        for other in items.iter_mut().filter(|i| i.kept.as_ref().is_some_and(|k| k.path == before.path)) {
            other.kept = Some(stays.clone());
            if other.path == path {
                let label = before.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let safety = Safety::Review;
                *other = Item {
                    path: before.path.clone(),
                    label,
                    id: before.id,
                    picture: before.picture.clone(),
                    usage,
                    safety,
                    last_used: None,
                    parts: None,
                    ..other.clone()
                };
            }
        }
        if self.selected.remove(path) {
            self.selected.insert(before.path);
        }
    }

    /// Selects all but one of each set in this category. Where the one that stays can't go, the set is left alone.
    fn favour(&mut self, category: Category, favour: Favour) {
        type Known = (PathBuf, Option<Usage>);
        let mut sets: BTreeMap<PathBuf, (Option<Usage>, Vec<Known>)> = BTreeMap::new();
        for item in self.report.items.iter().filter(|i| i.category == category) {
            self.selected.remove(&item.path);
            if let Some(kept) = item.kept.as_ref().filter(|k| k.free) {
                let (_, extras) = sets.entry(kept.path.clone()).or_insert_with(|| (kept.usage, Vec::new()));
                extras.push((item.path.clone(), item.is_in_photos().then_some(item.usage)));
            }
        }
        for (kept, (known, extras)) in sets {
            let Some(mut most) = favour.worth(&kept, known) else { continue };
            let mut stays = &kept;
            for (path, known) in &extras {
                // Among equals the one stays that was chosen by the scan.
                if let Some(worth) = favour.worth(path, *known).filter(|w| *w > most) {
                    (most, stays) = (worth, path);
                }
            }
            if *stays != kept {
                self.keep_instead(stays);
            }
            let outside = |i: &Item| favour != Favour::OutsidePhotos || is_in_photos(stays) && !i.is_in_photos();
            let goes = |i: &&Item| i.removable() && outside(i) && i.kept.as_ref().is_some_and(|k| k.path == *stays);
            self.selected.extend(self.report.items.iter().filter(goes).map(|i| i.path.clone()));
        }
    }

    /// Puts the parts of a folder in its place.
    fn split(&mut self, path: &Path, parts: &[Item]) -> bool {
        let items = &mut self.report.items;
        let Some(at) = items.iter().position(|i| i.path == path).filter(|_| !parts.is_empty()) else { return false };
        let whole: Vec<Item> = items.splice(at..=at, parts.iter().cloned()).collect();
        self.opened.extend(whole.into_iter().map(|i| (i.path.clone(), i)));
        self.selected.remove(path);
        true
    }

    /// Whether all parts of an opened folder are still there.
    fn can_fold(&self, path: &Path) -> bool {
        self.opened.contains_key(path)
    }

    fn fold(&mut self, path: &Path) {
        let Some(whole) = self.opened.remove(path) else { return };
        let inside = |p: &Path| p != path && p.starts_with(path);
        let items = &mut self.report.items;
        let at = items.iter().position(|i| inside(&i.path)).unwrap_or(items.len());
        items.insert(at, whole);
        items.retain(|i| !inside(&i.path));
        self.opened.retain(|p, _| !inside(p));
        self.selected.retain(|p| !inside(p));
    }

    /// Takes out what is no longer there.
    fn forget(&mut self, gone: &HashSet<&PathBuf>) {
        self.report.items.retain(|i| !gone.contains(&i.path));
        self.report.updates.retain(|u| !gone.contains(&u.path));
        self.selected.retain(|p| !gone.contains(p));
        self.opened.retain(|folder, _| !gone.iter().any(|p| p.starts_with(folder)));
    }
}

/// A folder of a part's results, and what lies in it.
type Opened = (Part, PathBuf, Vec<Item>);

enum Event {
    /// What Smart Care found so far.
    Partly(Report),
    Scanned(Part, Report),
    Started(Startup),
    Tabbed(Tabs),
    Tuned(Tuned),
    Guarded(Report, Protection),
    Clouded(Report, Cloud),
    Mapped(Map, Option<Growth>),
    Cleaned(Outcome),
    Restored(Restored),
}

type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Session {
    home: PathBuf,
    /// Called from the worker when there is something new to draw.
    wake: Wake,
    phase: Phase,
    care: Results,
    cleanup: Results,
    clutter: Results,
    picks: Results,
    apps: Results,
    map: Option<Map>,
    growth: Option<Growth>,
    startup: Startup,
    startup_report: Results,
    tabs: Tabs,
    tabs_report: Results,
    guard: Results,
    protection: Protection,
    prefs: Prefs,
    ignored: Ignored,
    watch: Watch,
    drives: Vec<Drive>,
    /// The folder of the drive the cloud part looks at.
    drive: Option<PathBuf>,
    clouds: Results,
    cloud: Cloud,
    freed: Vec<Freed>,
    tuned: Option<Tuned>,
    /// Tasks that ran along with the last cleanup.
    ran: Tuned,
    /// Where My Clutter looks.
    folder: PathBuf,
    /// Where the Disk Map starts.
    top: PathBuf,
    last_clean: Option<LastClean>,
    /// Apps that were asked to quit since the last scan. Updated ones open again.
    closed: HashSet<PathBuf>,
    /// The time that cleanups get which belong together.
    begun: Option<u64>,
    undo: Undo,
    restored: Option<Restored>,
    error: Option<String>,
    walker: Arc<Walker>,
    events: Option<Receiver<Event>>,
    /// Folders that are being looked into.
    opening: Vec<Receiver<Opened>>,
    history: Vec<Cleaned>,
    renewal: Renewal,
    /// Goes on beside all other work.
    renewing: Option<Receiver<Renewal>>,
}

impl Session {
    pub fn new(home: PathBuf, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            history: history::load(&home),
            watch: history::load_watch(&home),
            freed: history::load_freed(&home),
            drives: Vec::new(),
            drive: None,
            clouds: Results::default(),
            cloud: Cloud::default(),
            folder: home.clone(),
            top: home.clone(),
            wake: Arc::new(wake),
            opening: Vec::new(),
            phase: Phase::Idle,
            care: Results::default(),
            cleanup: Results::default(),
            clutter: Results::default(),
            picks: Results::default(),
            apps: Results::default(),
            map: None,
            growth: None,
            startup: Startup::default(),
            tabs: Tabs::default(),
            tabs_report: Results::default(),
            startup_report: Results::default(),
            guard: Results::default(),
            protection: Protection::default(),
            prefs: Prefs::load(&home),
            ignored: Ignored::load(&home),
            tuned: None,
            ran: Tuned::default(),
            last_clean: None,
            closed: HashSet::new(),
            begun: None,
            undo: Undo::load(&home),
            restored: None,
            error: None,
            walker: Arc::default(),
            events: None,
            renewal: Renewal::default(),
            renewing: None,
            home,
        }
    }

    pub fn home(&self) -> &std::path::Path {
        &self.home
    }

    /// Where the person's downloads arrive. On Linux the folder has a name in their language.
    pub fn downloads(&self) -> PathBuf {
        Places::of(self.home.clone()).folders.downloads
    }

    pub fn pictures(&self) -> PathBuf {
        Places::of(self.home.clone()).folders.pictures
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }
    fn results(&self, part: Part) -> &Results {
        match part {
            Part::Care => &self.care,
            Part::Cleanup => &self.cleanup,
            Part::Clutter => &self.clutter,
            Part::Map => &self.picks,
            Part::Apps => &self.apps,
            Part::Startup => &self.startup_report,
            Part::Tabs => &self.tabs_report,
            Part::Protection => &self.guard,
            Part::Cloud => &self.clouds,
        }
    }
    fn results_mut(&mut self, part: Part) -> &mut Results {
        match part {
            Part::Care => &mut self.care,
            Part::Cleanup => &mut self.cleanup,
            Part::Clutter => &mut self.clutter,
            Part::Map => &mut self.picks,
            Part::Apps => &mut self.apps,
            Part::Startup => &mut self.startup_report,
            Part::Tabs => &mut self.tabs_report,
            Part::Protection => &mut self.guard,
            Part::Cloud => &mut self.clouds,
        }
    }
    pub fn report(&self, part: Part) -> &Report {
        &self.results(part).report
    }
    /// The Disk Map as of its last scan, without what CleanCraft moved since.
    pub fn map(&self) -> Option<&Map> {
        self.map.as_ref()
    }
    /// What takes up more room on the Disk Map than some time ago. `None` when there is nothing to compare with.
    pub fn growth(&self) -> Option<&Growth> {
        self.growth.as_ref()
    }
    /// What the last scan of the startup part found, without what was stopped since.
    pub fn startup(&self) -> &Startup {
        &self.startup
    }
    /// The tabs of the last scan, without those that were closed since.
    pub fn tabs(&self) -> &Tabs {
        &self.tabs
    }
    /// What the last scan of the protection part found besides files, without what was taken back or emptied since.
    pub fn protection(&self) -> &Protection {
        &self.protection
    }
    /// What the protection part's searches for malware did so far.
    pub fn watch(&self) -> &Watch {
        &self.watch
    }
    /// How thoroughly the next one looks.
    pub fn look(&self) -> Look {
        self.prefs.look
    }
    /// Whether macOS lets this app look into every folder. The Trash is one that needs it.
    pub fn has_disk_access(&self) -> bool {
        std::fs::read_dir(crate::remove::trash(&self.home)).map_or_else(|e| e.kind() != std::io::ErrorKind::PermissionDenied, |_| true)
    }
    pub fn prefs(&self) -> &Prefs {
        &self.prefs
    }
    /// What a person hid from the lists.
    pub fn ignored(&self) -> &Ignored {
        &self.ignored
    }
    /// The cloud drives of this Mac, as [`Command::FindDrives`] last found them.
    pub fn drives(&self) -> &[Drive] {
        &self.drives
    }
    /// The one the cloud part looks at.
    pub fn drive(&self) -> Option<&Drive> {
        self.drives.iter().find(|d| Some(&d.folder) == self.drive.as_ref())
    }
    /// What its last scan saw in all.
    pub fn cloud(&self) -> &Cloud {
        &self.cloud
    }
    /// The room that cleanups made in clouds, oldest first.
    pub fn freed(&self) -> &[Freed] {
        &self.freed
    }
    /// How the last [`Command::Tune`] ended.
    pub fn tuned(&self) -> Option<&Tuned> {
        self.tuned.as_ref()
    }
    pub fn last_clean(&self) -> Option<&LastClean> {
        self.last_clean.as_ref()
    }
    /// The last cleanup that can still be undone: its time, how many things of it lie in the Trash, and their size.
    pub fn undoable(&self) -> Option<(u64, usize, u64)> {
        self.undo.last()
    }
    /// How the last [`Command::PutBack`] went.
    pub fn restored(&self) -> Option<&Restored> {
        self.restored.as_ref()
    }
    /// When the cleanups that belong together began.
    pub fn begun(&self) -> Option<u64> {
        self.begun
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn files_done(&self) -> u64 {
        self.walker.files_done()
    }
    /// Items the running work is done with, and how many there are in all. Smart Care's scan counts each card for itself.
    pub fn steps(&self) -> (usize, usize) {
        self.walker.progress.steps()
    }
    /// The card of Smart Care that is being scanned, by its place in [`Care::ALL`]. The report already has what was
    /// found for the ones before it, if this is read before [`Session::poll`].
    pub fn turn(&self) -> usize {
        self.walker.progress.turn()
    }
    /// The name of what the running scan looks at.
    pub fn sight(&self) -> String {
        self.walker.progress.sight()
    }
    /// What the running cleanup is at.
    pub fn working_on(&self) -> Option<Mark> {
        self.walker.progress.current()
    }
    /// What the running cleanup, or else the last one, is done with and whether it worked, without the first `known`.
    pub fn ended(&self, known: usize) -> Vec<(Mark, bool)> {
        self.walker.progress.ended(known)
    }
    /// What this and earlier cleanups moved to the Trash, oldest first.
    pub fn history(&self) -> &[Cleaned] {
        &self.history
    }
    pub fn selected(&self, part: Part) -> impl Iterator<Item = &Item> {
        self.results(part).chosen()
    }

    /// The open apps that keep some of these items of a part from going completely.
    pub fn in_the_way(&self, part: Part, paths: &HashSet<PathBuf>) -> Vec<OpenApp> {
        // Another home folder isn't in use by the apps of this Mac.
        if !Places::of(self.home.clone()).is_real() {
            return Vec::new();
        }
        let items: Vec<&Item> = self.report(part).items.iter().filter(|i| paths.contains(&i.path)).collect();
        let update = |app: &OpenApp| self.report(part).updates.iter().any(|u| u.can_install() && u.path == app.path && paths.contains(&u.path));
        OpenApp::running().into_iter().filter(|(docked, app)| update(app) || app.blocks(*docked, &items, &self.home)).map(|(_, app)| app).collect()
    }

    pub fn dispatch(&mut self, command: Command) {
        let busy = matches!(self.phase, Phase::Scanning | Phase::Cleaning);
        match command {
            Command::Stop => self.walker.progress.stop(),
            Command::Reveal(path) => self.note(sys::reveal(&path)),
            Command::Launch(path) => self.open(&[path.as_os_str()]),
            Command::OpenTrash => {
                let trash = crate::remove::trash(&self.home);
                self.open(&[trash.as_os_str()]);
            }
            Command::OpenDiskAccess => self.open(&[OsStr::new("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")]),
            Command::OpenAppManagement => self.open(&[OsStr::new("x-apple.systempreferences:com.apple.preference.security?Privacy_AppBundles")]),
            Command::OpenPhotosAccess => self.open(&[OsStr::new("x-apple.systempreferences:com.apple.preference.security?Privacy_Photos")]),
            Command::OpenLoginItems => self.open(&[OsStr::new(sys::LOGIN_SETTINGS)]),
            Command::OpenProtection(weak) => self.open(&[OsStr::new(match weak {
                Weak::Updates => "x-apple.systempreferences:com.apple.Software-Update-Settings.extension",
                Weak::FileVault => "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?FileVault",
                Weak::Firewall => "x-apple.systempreferences:com.apple.Network-Settings.extension?Firewall",
                Weak::Gatekeeper | Weak::SystemIntegrity => "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Security",
            })]),
            Command::Update(paths) => self.update(&paths),
            Command::KeepInstead(path) if !busy => self.clutter.keep_instead(&path),
            Command::Favour(category, favour) if !busy => self.clutter.favour(category, favour),
            Command::KeepInstead(_) | Command::Favour(..) => {}
            Command::LookInto(part, path) if !busy => self.look_into(part, &path),
            Command::Fold(part, path) if !busy => self.results_mut(part).fold(&path),
            Command::LookInto(..) | Command::Fold(..) => {}
            Command::Quit(apps) => {
                let open = OpenApp::running();
                for app in apps {
                    self.closed.extend(open.iter().filter(|(_, a)| a.process == app).map(|(_, a)| a.path.clone()));
                    OpenApp::quit(app);
                }
            }
            Command::Info(path) => show_info(&path),
            Command::Take(app, take) => {
                let parts = self.apps.report.items.iter_mut().find(|i| i.path == app).and_then(|i| i.parts.as_mut());
                if let Some(parts) = parts.filter(|_| !busy) {
                    parts.take = take;
                }
            }
            Command::StartAtLogin(on) => self.start_at_login(on),
            Command::Tweak(tweak, question) => self.tweak(tweak, question),
            Command::Prefer(prefs) => self.prefer(prefs),
            Command::Ignore(shelf, path) => {
                if self.ignored.add(shelf, path) {
                    self.keep_ignored();
                }
            }
            Command::Unignore(shelf, path) => {
                self.ignored.remove(shelf, &path);
                self.keep_ignored();
            }
            Command::UnignoreAll => {
                self.ignored.clear();
                self.keep_ignored();
            }
            Command::LookForRenewal => self.start_renewal(None),
            Command::Renew => {
                if let Renewal::Ready(version) | Renewal::Failed(version, _) = &self.renewal {
                    self.start_renewal(Some(version.clone()));
                }
            }
            Command::Visit(site) => self.open(&[OsStr::new(site.address())]),
            _ if busy => {}
            Command::Scan(part) => self.start_scan(part),
            Command::LookFor(look) => self.prefer(Prefs { look, ..self.prefs.clone() }),
            Command::FindDrives => {
                self.drives = drives::drives(&self.home);
                if self.drive().is_none() {
                    self.drive = self.drives.first().map(|d| d.folder.clone());
                }
            }
            Command::LookIn(Part::Cloud, folder) => {
                if self.drives.iter().any(|d| d.folder == folder) {
                    self.drive = Some(folder);
                }
            }
            Command::LookIn(Part::Map, folder) => {
                // A disk's name in /Volumes can be a link to it.
                if let Ok(folder) = crate::sys::real(&folder) {
                    self.top = folder;
                }
            }
            Command::LookIn(_, folder) => {
                if folder.starts_with(&self.home) {
                    self.folder = folder;
                }
            }
            Command::Toggle(part, path) => {
                let results = self.results_mut(part);
                if !results.selected.remove(&path) && results.report.items.iter().any(|i| i.path == path && i.removable()) {
                    results.selected.insert(path);
                }
            }
            Command::Select(Part::Map, paths) => {
                let items = self.map.iter().flat_map(|m| paths.iter().filter_map(|p| m.item(p))).collect();
                self.picks.report = Report { items, ..Report::default() };
                self.picks.select(|_| true);
            }
            Command::Select(part, paths) => {
                let wanted: HashSet<PathBuf> = paths.into_iter().collect();
                self.results_mut(part).select(|i| wanted.contains(&i.path));
            }
            Command::SetCategory(part, category, on) => {
                let results = self.results_mut(part);
                let before = std::mem::take(&mut results.selected);
                results.select(|i| if i.category == category { on } else { before.contains(&i.path) });
            }
            Command::SelectRecommended(part) => self.results_mut(part).select(Item::selected_by_default),
            Command::SelectNone(part) => self.results_mut(part).selected.clear(),
            Command::Clean(part, question, tasks) => self.start_clean(part, question, tasks),
            Command::Begin => self.begun = Some(history::now()),
            Command::PutBack(time, question) => self.start_putting_back(time, question),
            Command::Tune(works, question) => self.start_tuning(works, question),
        }
    }

    /// What is known about a newer CleanCraft.
    pub fn renewal(&self) -> &Renewal {
        &self.renewal
    }

    /// Looks for a newer CleanCraft, or puts this version in place. One thing at a time, and nothing once one is in place.
    fn start_renewal(&mut self, version: Option<String>) {
        if self.renewing.is_some() || matches!(self.renewal, Renewal::Done(_)) {
            return;
        }
        let (send, receive) = channel();
        let wake = Arc::clone(&self.wake);
        self.renewing = Some(receive);
        self.renewal = version.clone().map_or(Renewal::Looking, Renewal::Loading);
        std::thread::spawn(move || {
            let _ = send.send(version.map_or_else(renewal::look, |v| renewal::renew(&v, &crate::Progress::default())));
            wake();
        });
    }

    /// Takes in news about a newer CleanCraft. Returns true when there were some.
    pub fn poll_renewal(&mut self) -> bool {
        use std::sync::mpsc::TryRecvError;
        let Some(renewing) = &self.renewing else { return false };
        self.renewal = match renewing.try_recv() {
            Ok(renewal) => renewal,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Renewal::Silent,
        };
        self.renewing = None;
        true
    }

    /// Takes in finished work. Returns true when something changed.
    pub fn poll(&mut self) -> bool {
        use std::sync::mpsc::TryRecvError;
        let Some(events) = self.events.take() else { return false };
        let mut news = false;
        let end = loop {
            match events.try_recv() {
                Ok(Event::Partly(mut report)) => {
                    self.ignored.hide(&mut report);
                    self.care.report = report;
                    news = true;
                }
                end => break end,
            }
        };
        match end {
            Ok(event) => self.finish(event),
            Err(TryRecvError::Empty) => {
                self.events = Some(events);
                return news;
            }
            Err(TryRecvError::Disconnected) => {
                self.error = Some("The work stopped unexpectedly. Scan again to see the current state.".into());
                self.care = Results::default();
                self.cleanup = Results::default();
                self.clutter = Results::default();
                self.picks = Results::default();
                self.apps = Results::default();
                self.startup = Startup::default();
                self.guard = Results::default();
                self.protection = Protection::default();
                self.clouds = Results::default();
                self.map = None;
                self.phase = Phase::Idle;
            }
        }
        true
    }

    fn look_into(&mut self, part: Part, path: &Path) {
        let Some(whole) = self.report(part).items.iter().find(|i| i.path == path && i.can_open()).cloned() else { return };
        let (send, receive) = channel();
        let (places, wake) = (Places::of(self.home.clone()), Arc::clone(&self.wake));
        self.opening.push(receive);
        std::thread::spawn(move || {
            let parts = inside::look(&whole, &Machine::now(&places), &Walker::default());
            let _ = send.send((part, whole.path, parts));
            wake();
        });
    }

    /// A folder that [`Command::LookInto`] was sent for, once its parts have taken its place in the report, with what
    /// lies in it. Nothing changes and nothing is told while other work runs.
    pub fn take_opened(&mut self) -> Option<(Part, PathBuf, Vec<Item>)> {
        use std::sync::mpsc::TryRecvError;
        if matches!(self.phase, Phase::Scanning | Phase::Cleaning) {
            return None;
        }
        let mut found = None;
        self.opening.retain(|r| match r.try_recv() {
            _ if found.is_some() => true,
            Ok(opened) => {
                found = Some(opened);
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => false,
        });
        let (part, path, parts) = found?;
        // An empty list says that there was nothing to show.
        let parts = if self.results_mut(part).split(&path, &parts) { parts } else { Vec::new() };
        Some((part, path, parts))
    }

    /// Whether [`Command::Fold`] would put this folder back.
    pub fn can_fold(&self, part: Part, path: &Path) -> bool {
        self.results(part).can_fold(path)
    }

    fn open(&mut self, args: &[&OsStr]) {
        self.note(sys::open(args));
    }

    fn note(&mut self, result: std::io::Result<()>) {
        if let Err(e) = result {
            self.error = Some(e.to_string());
        }
    }

    /// `None` when macOS couldn't start this CleanCraft, because it isn't an app in the folder for apps.
    pub fn starts_at_login(&self) -> Option<bool> {
        autostart::program().map(|_| autostart::is_on(&self.home))
    }

    /// How the settings of macOS stand that CleanCraft can change.
    pub fn tweaks(&self) -> Tweaks {
        Tweaks::now(&Places::of(self.home.clone()))
    }

    /// Beside the window, which goes on while macOS asks for the password. Who looks at [`Self::tweaks`] sees the end.
    fn tweak(&mut self, tweak: Tweak, question: String) {
        let (places, wake) = (Places::of(self.home.clone()), Arc::clone(&self.wake));
        std::thread::spawn(move || {
            tweaks::apply(tweak, &places, &question);
            wake();
        });
    }

    fn start_at_login(&mut self, on: bool) {
        let done = match autostart::program() {
            Some(program) if on => autostart::turn_on(&self.home, &program).is_ok(),
            _ => autostart::turn_off(&self.home).is_ok(),
        };
        if !done {
            self.error = Some("This couldn't be changed.".into());
        }
    }

    fn prefer(&mut self, prefs: Prefs) {
        self.prefs = prefs;
        if self.prefs.save(&self.home).is_err() {
            self.error = Some("Your settings couldn't be saved.".into());
        }
    }

    fn keep_ignored(&mut self) {
        if self.ignored.save(&self.home).is_err() {
            self.error = Some("Your settings couldn't be saved.".into());
        }
    }

    /// Opens only what the last scan found an update for.
    fn update(&mut self, paths: &[PathBuf]) {
        let wanted: Vec<_> = self.apps.report.updates.iter().filter(|u| paths.contains(&u.path)).cloned().collect();
        if wanted.iter().any(|u| u.store) {
            self.open(&[OsStr::new("macappstore://showUpdatesPage")]);
        }
        wanted.iter().filter(|u| !u.store).for_each(|u| self.open(&[u.path.as_os_str()]));
    }

    fn finish(&mut self, event: Event) {
        match event {
            Event::Scanned(..) | Event::Mapped(..) | Event::Started(_) | Event::Tabbed(_) | Event::Guarded(..) | Event::Clouded(..)
                if self.walker.progress.is_stopped() =>
            {
                self.phase = Phase::Idle;
            }
            // These come before the end.
            Event::Partly(_) => {}
            Event::Clouded(mut report, cloud) => {
                self.ignored.hide(&mut report);
                self.clouds.report = report;
                self.clouds.select(Item::selected_by_default);
                self.cloud = cloud;
                self.phase = Phase::Ready;
            }
            Event::Tabbed(tabs) => {
                self.tabs = tabs;
                self.phase = Phase::Ready;
            }
            Event::Mapped(map, growth) => {
                (self.map, self.growth) = (Some(map), growth);
                self.phase = Phase::Ready;
            }
            Event::Scanned(part, mut report) => {
                self.ignored.hide(&mut report);
                let results = self.results_mut(part);
                results.report = report;
                results.select(Item::selected_by_default);
                self.phase = Phase::Ready;
            }
            Event::Started(mut startup) => {
                self.ignored.hide_startup(&mut startup);
                self.startup = startup;
                self.phase = Phase::Ready;
            }
            Event::Guarded(mut report, protection) => {
                self.ignored.hide(&mut report);
                if let Some(files) = protection.checked {
                    // Only the numbers on My Activity suffer when it can't be written down.
                    let _ = self.watch.add_search(&self.home, history::now(), files);
                }
                self.guard.report = report;
                self.guard.select(Item::selected_by_default);
                self.protection = protection;
                self.phase = Phase::Ready;
            }
            Event::Tuned(tuned) => {
                let stopped = |path: &PathBuf| tuned.done.iter().any(|w| matches!(w, Work::StopAgent(p) | Work::StopService(p) if p == path));
                for report in [&mut self.apps.report, &mut self.care.report] {
                    report.updates.retain(|u| !tuned.done.contains(&Work::Update(u.path.clone())));
                }
                self.apps.report.programs.retain(|p| !tuned.done.contains(&Work::Uninstall(p.key.clone())));
                self.tabs.tabs.retain(|t| !tuned.done.contains(&Work::CloseTab(t.key.clone())));
                self.startup.logins.retain(|l| !tuned.done.contains(&Work::StopLogin(l.clone())));
                self.startup.agents.retain(|a| !stopped(&a.path));
                self.startup.services.retain(|s| !s.paths.first().is_some_and(stopped));
                self.startup.images.retain(|i| !tuned.done.contains(&Work::Eject(i.volume.clone())));
                self.startup.servers.retain(|s| !tuned.done.contains(&Work::EndServer(s.process)));
                self.startup.busy.retain(|b| !tuned.done.contains(&Work::Quit(b.app.process)));
                self.protection.grants.retain(|g| !tuned.done.iter().any(|w| matches!(w, Work::Revoke(client, _) if *client == g.client)));
                self.protection.scraps.retain(|s| !tuned.done.contains(&Work::Erase(s.browser.id, s.trace)));
                self.protection.networks.retain(|n| !tuned.done.contains(&Work::ForgetNetwork(n.clone())));
                for (list, entries) in &mut self.protection.recents {
                    entries.retain(|e| !tuned.done.contains(&Work::Forget(*list, e.key.clone())));
                }
                self.protection.recents.retain(|(_, entries)| !entries.is_empty());
                self.tuned = Some(tuned);
                self.phase = Phase::Ready;
            }
            Event::Cleaned(mut outcome) => {
                self.ran = std::mem::take(&mut outcome.ran);
                // More than one part may have found the same file.
                let gone: HashSet<_> = outcome.moved.iter().flat_map(|i| std::iter::once(&i.path).chain(i.with().iter().map(|p| &p.path))).collect();
                self.care.forget(&gone);
                self.cleanup.forget(&gone);
                self.clutter.forget(&gone);
                self.picks.forget(&gone);
                self.apps.forget(&gone);
                self.guard.forget(&gone);
                self.clouds.forget(&gone);
                if let Some(map) = &mut self.map {
                    gone.iter().for_each(|path| map.forget(path));
                }
                self.remember(&outcome.moved, std::mem::take(&mut outcome.thrown));
                self.last_clean = Some(LastClean {
                    moved: gone.into_iter().cloned().collect(),
                    bytes: outcome.moved.iter().map(|i| i.usage.bytes).sum(),
                    erased: outcome.moved.iter().filter(|i| i.goes_for_good()).map(|i| i.usage.bytes).sum(),
                    failed: outcome.failed.iter().map(|(i, e)| (i.path.clone(), e.to_string())).collect(),
                    apps_guarded: outcome.failed.iter().any(|(i, e)| i.category.is_app() && *e == RemoveError::NotAllowed),
                });
                self.phase = Phase::Ready;
            }
            Event::Restored(restored) => {
                let kept = history::correct(&self.home, &restored).and_then(|()| self.undo.settle(&self.home, &restored));
                if kept.is_err() {
                    self.error = Some("This cleanup couldn't be added to your activity.".into());
                }
                self.history = history::load(&self.home);
                self.restored = Some(restored);
                self.phase = Phase::Ready;
            }
        }
    }

    fn remember(&mut self, moved: &[Item], thrown: Vec<Thrown>) {
        let time = self.begun.unwrap_or_else(history::now);
        if self.undo.add(&self.home, time, thrown).is_err() {
            self.error = Some("This cleanup couldn't be added to your activity.".into());
        }
        let entries = history::entries(moved, time);
        if !entries.is_empty() && history::add(&self.home, &entries).is_err() {
            self.error = Some("This cleanup couldn't be added to your activity.".into());
        }
        self.history.extend(entries);
        let freed = freed(moved, time);
        if !freed.is_empty() && history::add_freed(&self.home, &freed).is_err() {
            self.error = Some("This cleanup couldn't be added to your activity.".into());
        }
        self.freed.extend(freed);
        let _ = self.watch.add_threats(&self.home, time, moved.iter().filter_map(threat).collect());
    }

    fn run(&mut self, work: impl FnOnce() -> Event + Send + 'static) {
        self.run_telling(|_| work());
    }

    /// `work` can say something before it ends.
    fn run_telling(&mut self, work: impl FnOnce(&dyn Fn(Event)) -> Event + Send + 'static) {
        let (send, receive) = channel();
        let wake = Arc::clone(&self.wake);
        self.events = Some(receive);
        std::thread::spawn(move || {
            let tell = |event| {
                // A closed channel only means the window is gone.
                let _ = send.send(event);
                wake();
            };
            tell(work(&tell));
        });
    }

    fn start_scan(&mut self, part: Part) {
        self.walker = Arc::default();
        *self.results_mut(part) = Results::default();
        self.last_clean = None;
        self.error = None;
        self.phase = Phase::Scanning;
        let (home, folder, walker) = (self.home.clone(), self.folder.clone(), Arc::clone(&self.walker));
        if part == Part::Startup {
            self.startup = Startup::default();
            return self.run(move || {
                let places = Places::of(home);
                Event::Started(startup::scan(&places, &Machine::now(&places), &walker.progress, history::now() as i64))
            });
        }
        if part == Part::Tabs {
            self.tabs = Tabs::default();
            return self.run(move || {
                let places = Places::of(home);
                Event::Tabbed(tabs::scan(&places, &Machine::now(&places), &walker.progress, history::now() as i64))
            });
        }
        if part == Part::Protection {
            self.protection = Protection::default();
            let look = self.prefs.look;
            return self.run(move || {
                let places = Places::of(home);
                let (report, protection) = protection::scan(&places, &Machine::now(&places), &walker, look);
                Event::Guarded(report, protection)
            });
        }
        if part == Part::Cloud {
            self.cloud = Cloud::default();
            let drive = self.drive().cloned();
            return self.run(move || {
                let places = Places::of(home);
                let look = |d: &Drive| drives::scan(&places, d, &Machine::now(&places), &walker, history::now() as i64, true);
                let (report, cloud) = drive.as_ref().map(look).unwrap_or_default();
                Event::Clouded(report, cloud)
            });
        }
        if part == Part::Map {
            self.map = None;
            let top = self.top.clone();
            return self.run(move || {
                let map = map::scan(&Places::of(home.clone()), &top, &walker);
                let now = history::now();
                let grown = growth(&home, &map, now);
                // What couldn't be written down is only missing the next time.
                let _ = if walker.progress.is_stopped() { Ok(()) } else { growth::note(&home, &map, now) };
                Event::Mapped(map, grown)
            });
        }
        let prefs = self.prefs.clone();
        self.run_telling(move |tell| {
            let places = Places::of(home);
            let machine = Machine::now(&places);
            let now = history::now() as i64;
            let report = match part {
                Part::Care => {
                    let asks = places.is_real() && !prefs.leave.contains(&Care::Applications);
                    std::thread::scope(|s| {
                        // The network is slow in other ways than the disk, so it doesn't take a turn from it.
                        let updates = s.spawn(|| if asks { apps::newer(&places, &walker.progress.aside()) } else { Vec::new() });
                        scan_in_turn(&places, &machine, &walker, &prefs, || updates.join().unwrap_or_default(), |r| tell(Event::Partly(r.clone())))
                    })
                }
                Part::Cleanup => scan(&places, &machine, &walker, &prefs.only(Care::Cleanup)),
                Part::Apps if places.host == Host::Mac => apps::scan(&places, &machine, &walker, now, Online::Updates),
                Part::Apps => programs::scan(&places, &machine, &walker),
                Part::Clutter | Part::Map | Part::Startup | Part::Protection | Part::Cloud | Part::Tabs => clutter::scan(&places, &folder, &machine, &walker),
            };
            Event::Scanned(part, report)
        });
    }

    fn start_tuning(&mut self, works: Vec<Work>, question: String) {
        if works.is_empty() {
            return;
        }
        self.walker = Arc::default();
        self.tuned = None;
        self.error = None;
        self.phase = Phase::Cleaning;
        let mut ran = std::mem::take(&mut self.ran);
        ran.done.retain(|w| works.contains(w));
        ran.failed.retain(|(w, _)| works.contains(w));
        let works: Vec<Work> = works.into_iter().filter(|w| !ran.done.contains(w) && !ran.failed.iter().any(|(f, _)| f == w)).collect();
        let (home, found, walker) = (self.home.clone(), self.startup.clone(), Arc::clone(&self.walker));
        // The same app may be in both lists.
        let mut updates = self.apps.report.updates.clone();
        let known: HashSet<PathBuf> = updates.iter().map(|u| u.path.clone()).collect();
        updates.extend(self.care.report.updates.iter().filter(|u| !known.contains(&u.path)).cloned());
        let closed = std::mem::take(&mut self.closed);
        let (newer, works): (Vec<Work>, Vec<Work>) = works.into_iter().partition(|w| matches!(w, Work::Update(_)));
        self.run(move || {
            let places = Places::of(home);
            let machine = Machine::now(&places);
            let mut out = install::all(newer, &updates, &closed, &walker.progress);
            let tuned = startup::tune(works, &found, &places, &machine, &question, &walker.progress, history::now() as i64);
            for part in [ran, tuned] {
                out.done.extend(part.done);
                out.failed.extend(part.failed);
            }
            Event::Tuned(out)
        });
    }

    fn start_putting_back(&mut self, time: u64, question: String) {
        let things = self.undo.of(time);
        if things.is_empty() {
            return;
        }
        self.walker = Arc::default();
        self.restored = None;
        self.error = None;
        self.phase = Phase::Cleaning;
        let walker = Arc::clone(&self.walker);
        self.run(move || Event::Restored(restore(time, things, &question, &walker.progress)));
    }

    fn start_clean(&mut self, part: Part, question: String, tasks: Vec<Task>) {
        let items: Vec<Item> = self.selected(part).cloned().collect();
        if items.is_empty() {
            return;
        }
        self.results_mut(part).selected.clear();
        self.ran = Tuned::default();
        self.walker = Arc::default();
        self.last_clean = None;
        self.error = None;
        self.phase = Phase::Cleaning;
        let (home, walker) = (self.home.clone(), Arc::clone(&self.walker));
        self.run(move || {
            let places = Places::of(home);
            // Elsewhere they are for [`startup::tune`] to refuse.
            let tasks = if places.is_real() { tasks } else { Vec::new() };
            let outcome = clean_and_run(items, &tasks, &Machine::now(&places), &question, &walker.progress);
            startup::note(&places.home, &outcome.ran, history::now() as i64);
            Event::Cleaned(outcome)
        });
    }
}

/// The name of a threat.
fn threat(item: &Item) -> Option<String> {
    match item.parts.as_ref()?.about.as_ref()? {
        // Of a changed app the name only says who signed it.
        About::Threat { altered: true, .. } => Some(item.label.clone()),
        About::Threat { name, .. } => Some(name.clone()),
        About::Trace { .. } | About::Cloud { .. } | About::Shot(_) | About::Brought(_) | About::WorkingCopy { .. } => None,
    }
}

/// How much room a cleanup made in each cloud.
fn freed(moved: &[Item], time: u64) -> Vec<Freed> {
    let mut sums: BTreeMap<&str, u64> = BTreeMap::new();
    for item in moved.iter().filter(|i| i.category == Category::CloudFiles) {
        if let Some(About::Cloud { drive, .. }) = item.parts.as_ref().and_then(|p| p.about.as_ref()) {
            *sums.entry(drive).or_default() += item.usage.bytes;
        }
    }
    sums.into_iter().map(|(drive, bytes)| Freed { time, drive: drive.to_owned(), bytes }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// The other copy stays, and the one that would have stayed can go.
    #[test]
    fn another_copy_can_stay() {
        let t = tempfile::tempdir().unwrap();
        let home = crate::sys::real(t.path()).unwrap();
        for file in ["Documents/bill.pdf", "Pictures/bill 2.pdf", "Pictures/bill 3.pdf"] {
            let path = home.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![7; 200_000]).unwrap();
        }
        let mut s = Session::new(home.clone(), || {});
        s.clutter.report = clutter::scan(&Places::of(home.clone()), &home, &Machine::default(), &Walker::default());
        let (path, before) = (home.join("Pictures/bill 3.pdf"), home.join("Documents/bill.pdf"));
        let sums = |s: &Session| s.clutter.report.items.iter().map(|i| i.usage.bytes).collect::<Vec<_>>();
        let sizes = sums(&s);
        s.dispatch(Command::Toggle(Part::Clutter, path.clone()));
        s.dispatch(Command::KeepInstead(path.clone()));
        let items = &s.clutter.report.items;
        assert!(items.len() == 2 && items.iter().all(|i| i.kept.as_ref().unwrap().path == path && i.path != path));
        assert_eq!((items.iter().find(|i| i.path == before).unwrap().label.as_str(), sums(&s)), ("bill.pdf", sizes));
        assert_eq!(s.selected(Part::Clutter).map(|i| i.path.clone()).collect::<Vec<_>>(), [before]);
    }

    #[test]
    fn one_of_each_stays_whichever_go() {
        let t = tempfile::tempdir().unwrap();
        let home = crate::sys::real(t.path()).unwrap();
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        for (days, file) in ["bill.pdf", "bill 2.pdf", "bill 3.pdf"].iter().enumerate() {
            let path = home.join("Documents").join(file);
            std::fs::write(&path, vec![7; 200_000]).unwrap();
            let time = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(86_400 * (1 + (days as u64 + 1) % 3));
            std::fs::File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
        }
        let mut s = Session::new(home.clone(), || {});
        s.clutter.report = clutter::scan(&Places::of(home.clone()), &home, &Machine::default(), &Walker::default());
        let mut goes = |favour| {
            s.dispatch(Command::Favour(Category::Duplicates, favour));
            let mut names: Vec<_> = s.selected(Part::Clutter).map(|i| i.path.file_name().unwrap().to_str().unwrap().to_owned()).collect();
            names.sort();
            names
        };
        // From old to new: 3, 1, 2.
        assert_eq!(goes(Favour::Oldest), ["bill 3.pdf", "bill.pdf"]);
        assert_eq!(goes(Favour::Newest), ["bill 2.pdf", "bill.pdf"]);
        // All are equally large, so nothing changes places.
        assert_eq!(goes(Favour::Largest), ["bill 2.pdf", "bill.pdf"]);
    }

    /// Pictures in the Photos app have no file, so what the scan saw of them counts.
    #[cfg(target_os = "macos")]
    #[test]
    fn pictures_in_photos_trade_places_with_files() {
        let t = tempfile::tempdir().unwrap();
        let home = crate::sys::real(t.path()).unwrap();
        let mut s = Session::new(home.clone(), || {});
        let held = |id: &str| crate::album::Asset::place(id, "IMG.HEIC");
        let look = |bytes| Usage { bytes, files: 1, newest: 50, ..Usage::default() };
        let mut item = |path: PathBuf, kept: PathBuf| {
            for file in [&path, &kept].into_iter().filter(|p| !is_in_photos(p)) {
                std::fs::write(file, vec![1; 9000]).unwrap();
            }
            let id = |p: &Path| crate::album::identity(p).unwrap_or(crate::remove::FileId { dev: 0, ino: 1 });
            let usage = is_in_photos(&kept).then(|| look(70_000));
            let kept = Kept { id: id(&kept), path: kept, picture: None, free: true, usage };
            s.clutter.report.items.push(Item {
                label: path.file_name().unwrap().to_str().unwrap().to_owned(),
                root: path.parent().unwrap().to_owned(),
                id: id(&path),
                category: Category::SimilarPhotos,
                safety: Safety::Review,
                in_use: false,
                usage: look(if is_in_photos(&path) { 60_000 } else { 9000 }),
                kept: Some(kept),
                last_used: None,
                picture: None,
                parts: None,
                path,
            });
        };
        item(home.join("export.jpg"), held("a"));
        item(home.join("one.jpg"), home.join("two.jpg"));
        item(held("b"), home.join("large.jpg"));
        let mut goes = |favour| {
            s.dispatch(Command::Favour(Category::SimilarPhotos, favour));
            let mut all: Vec<_> = s.selected(Part::Clutter).map(|i| (i.path.clone(), i.usage.bytes > 50_000)).collect();
            all.sort();
            all
        };
        // Only files go, and the set that Photos knows nothing about is left alone.
        assert_eq!(goes(Favour::OutsidePhotos), [(home.join("export.jpg"), false), (home.join("large.jpg"), false)]);
        assert_eq!(goes(Favour::Largest), [(held("a"), true), (held("b"), true), (home.join("one.jpg"), false)]);
        // Nobody but the app can ask Photos, so here they count as gone, and the files stay where they are.
        let chosen: Vec<Item> = s.selected(Part::Clutter).filter(|i| i.is_in_photos()).cloned().collect();
        let out = clean_and_run(chosen, &[], &Machine::default(), "", &crate::Progress::default());
        assert!(out.moved.is_empty() && out.failed.len() == 2 && out.failed.iter().all(|f| f.1 == crate::remove::RemoveError::Gone));
        assert!(home.join("export.jpg").exists());
    }

    #[test]
    fn scan_then_select_through_commands() {
        let t = tempfile::tempdir().unwrap();
        let home = crate::sys::real(t.path()).unwrap();
        for file in ["Library/Caches/com.example.a/x", ".Trash/old", "Downloads/setup.dmg"] {
            let path = home.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, [1; 5000]).unwrap();
        }
        let mut s = Session::new(home.clone(), || {});
        let work = |s: &mut Session, part| {
            s.dispatch(Command::Scan(part));
            let deadline = Instant::now() + Duration::from_secs(10);
            while s.phase() == Phase::Scanning {
                assert!(Instant::now() < deadline, "scan did not finish");
                s.poll();
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(s.phase(), Phase::Ready);
        };
        work(&mut s, Part::Cleanup);
        assert_eq!(s.steps(), (5, 5));
        let picked = |s: &Session| s.selected(Part::Cleanup).map(|i| i.path.clone()).collect::<Vec<_>>();
        assert_eq!(picked(&s), [home.join(".Trash/old"), home.join("Library/Caches/com.example.a")]);

        s.dispatch(Command::SelectNone(Part::Cleanup));
        s.dispatch(Command::Toggle(Part::Cleanup, home.join("Documents")));
        assert!(picked(&s).is_empty(), "only what was found can be selected");
        s.dispatch(Command::Toggle(Part::Cleanup, home.join(".Trash/old")));
        assert_eq!(picked(&s), [home.join(".Trash/old")]);
        s.dispatch(Command::SetCategory(Part::Cleanup, Category::Trash, false));
        s.dispatch(Command::SetCategory(Part::Cleanup, Category::DiskImages, true));
        assert_eq!(picked(&s), [home.join("Downloads/setup.dmg")]);

        s.dispatch(Command::Select(Part::Cleanup, vec![home.join("Library/Caches/com.example.a"), home.join("Documents")]));
        assert_eq!(picked(&s), [home.join("Library/Caches/com.example.a")]);

        // Smart Care has its own results: what is chosen on one page stays as it is on the other.
        assert!(s.report(Part::Care).items.is_empty() && s.report(Part::Cleanup).chores.is_empty());
        work(&mut s, Part::Care);
        assert_eq!((s.selected(Part::Care).count(), s.report(Part::Care).items.len()), (2, 3));
        assert!(!s.report(Part::Care).chores.is_empty());
        s.dispatch(Command::SelectNone(Part::Care));
        assert_eq!(picked(&s).len(), 1);

        // The other part has its own results, and looks only inside the home folder.
        s.dispatch(Command::LookIn(Part::Clutter, "/usr".into()));
        assert_eq!(s.folder, home);
        s.dispatch(Command::LookIn(Part::Clutter, home.join("Downloads")));
        work(&mut s, Part::Clutter);
        assert_eq!(s.report(Part::Clutter).items.len(), 1);
        assert_eq!(picked(&s).len(), 1);

        // On the map only what may go can be picked.
        work(&mut s, Part::Map);
        s.dispatch(Command::Select(Part::Map, [".Trash/old", "Downloads", "Downloads/setup.dmg", "missing"].map(|f| home.join(f)).into()));
        assert_eq!(s.selected(Part::Map).map(|i| &i.path).collect::<Vec<_>>(), [&home.join("Downloads/setup.dmg")]);
        assert_eq!(picked(&s).len(), 1);
    }
}
