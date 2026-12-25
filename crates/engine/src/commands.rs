//! The session and its commands. Front ends read the session and change it only through
//! [`Session::dispatch`], so a window and a script can do the same things.
use crate::apps::{self, Online};
use crate::cleanup::{Item, Outcome, Report, clean, scan};
use crate::clutter;
use crate::drives::{self, Cloud, Drive};
use crate::history::{self, Cleaned, Freed, Watch};
use crate::machine::{Machine, Places};
use crate::map::{self, Map};
use crate::protection::{self, About, Protection};
use crate::remove::RemoveError;
use crate::startup::{self, Startup, Tuned, Work};
use crate::threats::Look;
use crate::walk::Walker;
use cleancraft_core::Category;
use cleancraft_core::protection::Weak;
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

/// The parts of the app that scan. Each has its own results and its own selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Scan(Part),
    Stop,
    /// Where My Clutter looks, the home folder or a folder in it, the Disk Map, any folder, or the cloud part, the folder
    /// of a drive. Counts from the next scan.
    LookIn(Part, PathBuf),
    /// How thoroughly the protection part looks for malware. Counts from its next scan.
    LookFor(Look),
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
    Clean(Part),
    /// Does these things from the last scan of the startup or the protection part. The text is what macOS says if it has to ask for the password.
    Tune(Vec<Work>, String),
    /// Opens these apps so that they update themselves; for ones from the App Store, its page of updates.
    Update(Vec<PathBuf>),
    /// Shows an item in Finder.
    Reveal(PathBuf),
    /// Opens the Trash in Finder.
    OpenTrash,
    /// Opens the Full Disk Access page of System Settings.
    OpenDiskAccess,
    /// Opens the page of System Settings where people allow one app to remove others.
    OpenAppManagement,
    /// Opens the page of System Settings that lists what starts by itself.
    OpenLoginItems,
    /// Opens the page of System Settings where this protection is switched on.
    OpenProtection(Weak),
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
    pub moved: Vec<PathBuf>,
    pub bytes: u64,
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
}

impl Results {
    fn select(&mut self, wanted: impl Fn(&Item) -> bool) {
        self.selected = self.report.items.iter().filter(|i| i.removable() && wanted(i)).map(|i| i.path.clone()).collect();
    }

    fn chosen(&self) -> impl Iterator<Item = &Item> {
        self.report.items.iter().filter(|i| self.selected.contains(&i.path))
    }

    /// Takes out what is no longer there.
    fn forget(&mut self, gone: &HashSet<&PathBuf>) {
        self.report.items.retain(|i| !gone.contains(&i.path));
        self.report.updates.retain(|u| !gone.contains(&u.path));
        self.selected.retain(|p| !gone.contains(p));
    }
}

enum Event {
    Scanned(Part, Report),
    Started(Startup),
    Tuned(Tuned),
    Guarded(Report, Protection),
    Clouded(Report, Cloud),
    Mapped(Map),
    Cleaned(Outcome),
}

type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Session {
    home: PathBuf,
    /// Called from the worker when there is something new to draw.
    wake: Wake,
    phase: Phase,
    cleanup: Results,
    clutter: Results,
    picks: Results,
    apps: Results,
    map: Option<Map>,
    startup: Startup,
    startup_report: Results,
    guard: Results,
    protection: Protection,
    look: Look,
    watch: Watch,
    drives: Vec<Drive>,
    /// The folder of the drive the cloud part looks at.
    drive: Option<PathBuf>,
    clouds: Results,
    cloud: Cloud,
    freed: Vec<Freed>,
    tuned: Option<Tuned>,
    /// Where My Clutter looks.
    folder: PathBuf,
    /// Where the Disk Map starts.
    top: PathBuf,
    last_clean: Option<LastClean>,
    error: Option<String>,
    walker: Arc<Walker>,
    events: Option<Receiver<Event>>,
    history: Vec<Cleaned>,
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
            home,
            wake: Arc::new(wake),
            phase: Phase::Idle,
            cleanup: Results::default(),
            clutter: Results::default(),
            picks: Results::default(),
            apps: Results::default(),
            map: None,
            startup: Startup::default(),
            startup_report: Results::default(),
            guard: Results::default(),
            protection: Protection::default(),
            look: Look { mail: true, ..Look::default() },
            tuned: None,
            last_clean: None,
            error: None,
            walker: Arc::default(),
            events: None,
        }
    }

    pub fn home(&self) -> &std::path::Path {
        &self.home
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    fn results(&self, part: Part) -> &Results {
        match part {
            Part::Cleanup => &self.cleanup,
            Part::Clutter => &self.clutter,
            Part::Map => &self.picks,
            Part::Apps => &self.apps,
            Part::Startup => &self.startup_report,
            Part::Protection => &self.guard,
            Part::Cloud => &self.clouds,
        }
    }
    fn results_mut(&mut self, part: Part) -> &mut Results {
        match part {
            Part::Cleanup => &mut self.cleanup,
            Part::Clutter => &mut self.clutter,
            Part::Map => &mut self.picks,
            Part::Apps => &mut self.apps,
            Part::Startup => &mut self.startup_report,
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
    /// What the last scan of the startup part found, without what was stopped since.
    pub fn startup(&self) -> &Startup {
        &self.startup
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
        self.look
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
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn files_done(&self) -> u64 {
        self.walker.files_done()
    }
    /// Items the running work is done with, and how many there are in all.
    pub fn steps(&self) -> (usize, usize) {
        self.walker.progress.steps()
    }
    /// What this and earlier cleanups moved to the Trash, oldest first.
    pub fn history(&self) -> &[Cleaned] {
        &self.history
    }
    pub fn selected(&self, part: Part) -> impl Iterator<Item = &Item> {
        self.results(part).chosen()
    }

    pub fn dispatch(&mut self, command: Command) {
        let busy = matches!(self.phase, Phase::Scanning | Phase::Cleaning);
        match command {
            Command::Stop => self.walker.progress.stop(),
            Command::Reveal(path) => self.open(&[OsStr::new("-R"), path.as_os_str()]),
            Command::OpenTrash => {
                let trash = self.home.join(".Trash");
                self.open(&[trash.as_os_str()]);
            }
            Command::OpenDiskAccess => self.open(&[OsStr::new("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")]),
            Command::OpenAppManagement => self.open(&[OsStr::new("x-apple.systempreferences:com.apple.preference.security?Privacy_AppBundles")]),
            Command::OpenLoginItems => self.open(&[OsStr::new("x-apple.systempreferences:com.apple.LoginItems-Settings.extension")]),
            Command::OpenProtection(weak) => self.open(&[OsStr::new(match weak {
                Weak::Updates => "x-apple.systempreferences:com.apple.Software-Update-Settings.extension",
                Weak::FileVault => "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?FileVault",
                Weak::Firewall => "x-apple.systempreferences:com.apple.Network-Settings.extension?Firewall",
                Weak::Gatekeeper | Weak::SystemIntegrity => "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Security",
            })]),
            Command::Update(paths) => self.update(&paths),
            _ if busy => {}
            Command::Scan(part) => self.start_scan(part),
            Command::LookFor(look) => self.look = look,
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
                if let Ok(folder) = folder.canonicalize() {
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
            Command::Clean(part) => self.start_clean(part),
            Command::Tune(works, question) => self.start_tuning(works, question),
        }
    }

    /// Takes in finished work. Returns true when something changed.
    pub fn poll(&mut self) -> bool {
        use std::sync::mpsc::TryRecvError;
        let Some(events) = &self.events else { return false };
        match events.try_recv() {
            Ok(event) => self.finish(event),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                self.error = Some("The work stopped unexpectedly. Scan again to see the current state.".into());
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
        self.events = None;
        true
    }

    fn open(&mut self, args: &[&OsStr]) {
        if let Err(e) = std::process::Command::new("/usr/bin/open").args(args).status() {
            self.error = Some(e.to_string());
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
            Event::Scanned(..) | Event::Mapped(_) | Event::Started(_) | Event::Guarded(..) | Event::Clouded(..) if self.walker.progress.is_stopped() => {
                self.phase = Phase::Idle;
            }
            Event::Clouded(report, cloud) => {
                self.clouds.report = report;
                self.clouds.select(Item::selected_by_default);
                self.cloud = cloud;
                self.phase = Phase::Ready;
            }
            Event::Mapped(map) => {
                self.map = Some(map);
                self.phase = Phase::Ready;
            }
            Event::Scanned(part, report) => {
                let results = self.results_mut(part);
                results.report = report;
                results.select(Item::selected_by_default);
                self.phase = Phase::Ready;
            }
            Event::Started(startup) => {
                self.startup = startup;
                self.phase = Phase::Ready;
            }
            Event::Guarded(report, protection) => {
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
                let stopped = |path: &PathBuf| tuned.done.iter().any(|w| matches!(w, Work::StopLogin(p) | Work::StopAgent(p) if p == path));
                self.startup.logins.retain(|l| !stopped(&l.path));
                self.startup.agents.retain(|a| !stopped(&a.path));
                self.protection.grants.retain(|g| !tuned.done.iter().any(|w| matches!(w, Work::Revoke(client, _) if *client == g.client)));
                self.protection.recents.retain(|(list, _)| !tuned.done.contains(&Work::Forget(*list)));
                self.tuned = Some(tuned);
                self.phase = Phase::Ready;
            }
            Event::Cleaned(outcome) => {
                // More than one part may have found the same file.
                let gone: HashSet<_> = outcome.moved.iter().flat_map(|i| std::iter::once(&i.path).chain(i.with().iter().map(|p| &p.path))).collect();
                self.cleanup.forget(&gone);
                self.clutter.forget(&gone);
                self.picks.forget(&gone);
                self.apps.forget(&gone);
                self.guard.forget(&gone);
                self.clouds.forget(&gone);
                if let Some(map) = &mut self.map {
                    gone.iter().for_each(|path| map.forget(path));
                }
                self.remember(&outcome.moved);
                self.last_clean = Some(LastClean {
                    moved: gone.into_iter().cloned().collect(),
                    bytes: outcome.moved.iter().map(|i| i.usage.bytes).sum(),
                    failed: outcome.failed.iter().map(|(i, e)| (i.path.clone(), e.to_string())).collect(),
                    apps_guarded: outcome.failed.iter().any(|(i, e)| i.category.is_app() && *e == RemoveError::NotAllowed),
                });
                self.phase = Phase::Ready;
            }
        }
    }

    fn remember(&mut self, moved: &[Item]) {
        let time = history::now();
        let sum = |c: Category| moved.iter().filter(|i| i.category == c).map(|i| i.usage.bytes).sum();
        // What was only in a cloud took no room here.
        let here = Category::ALL.into_iter().filter(|c| *c != Category::CloudFiles);
        let entries: Vec<_> = here.map(|c| Cleaned { time, category: c, bytes: sum(c) }).filter(|e| e.bytes > 0).collect();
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
        let (send, receive) = channel();
        let wake = Arc::clone(&self.wake);
        self.events = Some(receive);
        std::thread::spawn(move || {
            // A closed channel only means the window is gone.
            let _ = send.send(work());
            wake();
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
        if part == Part::Protection {
            self.protection = Protection::default();
            let look = self.look;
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
            return self.run(move || Event::Mapped(map::scan(&Places::of(home), &top, &walker)));
        }
        self.run(move || {
            let places = Places::of(home);
            let machine = Machine::now(&places);
            let now = history::now() as i64;
            let report = match part {
                Part::Cleanup => scan(&places, &machine, &walker),
                Part::Apps => apps::scan(&places, &machine, &walker, now, Online::Updates),
                Part::Clutter | Part::Map | Part::Startup | Part::Protection | Part::Cloud => clutter::scan(&places, &folder, &machine, &walker, now),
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
        let (home, found, walker) = (self.home.clone(), self.startup.clone(), Arc::clone(&self.walker));
        self.run(move || {
            let places = Places::of(home);
            let machine = Machine::now(&places);
            Event::Tuned(startup::tune(works, &found, &places, &machine, &question, &walker.progress, history::now() as i64))
        });
    }

    fn start_clean(&mut self, part: Part) {
        let items: Vec<Item> = self.selected(part).cloned().collect();
        if items.is_empty() {
            return;
        }
        self.results_mut(part).selected.clear();
        self.walker = Arc::default();
        self.last_clean = None;
        self.error = None;
        self.phase = Phase::Cleaning;
        let (home, walker) = (self.home.clone(), Arc::clone(&self.walker));
        self.run(move || Event::Cleaned(clean(items, &Machine::now(&Places::of(home)), &walker.progress)));
    }
}

/// The name of a threat.
fn threat(item: &Item) -> Option<String> {
    match item.parts.as_ref()?.about.as_ref()? {
        About::Threat { name, .. } => Some(name.clone()),
        About::Trace { .. } | About::Cloud { .. } => None,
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

    #[test]
    fn scan_then_select_through_commands() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().canonicalize().unwrap();
        for file in ["Library/Caches/com.example.a/x", ".Trash/old", "Downloads/setup.dmg"] {
            let path = home.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, [1; 5000]).unwrap();
        }
        let mut s = Session::new(home.clone(), || {});
        let work = |s: &mut Session, part| {
            s.dispatch(Command::Scan(part));
            let deadline = Instant::now() + Duration::from_secs(10);
            while !s.poll() {
                assert!(Instant::now() < deadline, "scan did not finish");
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(s.phase(), Phase::Ready);
        };
        work(&mut s, Part::Cleanup);
        assert_eq!(s.steps(), (6, 6));
        let picked = |s: &Session| s.selected(Part::Cleanup).map(|i| i.path.clone()).collect::<Vec<_>>();
        assert_eq!(picked(&s), [home.join("Library/Caches/com.example.a")]);

        s.dispatch(Command::SelectNone(Part::Cleanup));
        s.dispatch(Command::Toggle(Part::Cleanup, home.join(".Trash/old")));
        s.dispatch(Command::SetCategory(Part::Cleanup, Category::Trash, true));
        s.dispatch(Command::Toggle(Part::Cleanup, home.join("Documents")));
        assert!(picked(&s).is_empty(), "only scanned, removable items can be selected");
        s.dispatch(Command::SetCategory(Part::Cleanup, Category::DiskImages, true));
        assert_eq!(picked(&s), [home.join("Downloads/setup.dmg")]);

        s.dispatch(Command::Select(Part::Cleanup, vec![home.join("Library/Caches/com.example.a"), home.join(".Trash/old"), home.join("Documents")]));
        assert_eq!(picked(&s), [home.join("Library/Caches/com.example.a")]);

        // The other part has its own results, and looks only inside the home folder.
        s.dispatch(Command::LookIn(Part::Clutter, "/usr".into()));
        assert_eq!(s.folder, home);
        s.dispatch(Command::LookIn(Part::Clutter, home.join("Downloads")));
        work(&mut s, Part::Clutter);
        assert_eq!(s.report(Part::Clutter).items.len(), 0);
        assert_eq!(picked(&s).len(), 1);

        // On the map only what may go can be picked.
        work(&mut s, Part::Map);
        s.dispatch(Command::Select(Part::Map, [".Trash/old", "Downloads", "Downloads/setup.dmg", "missing"].map(|f| home.join(f)).into()));
        assert_eq!(s.selected(Part::Map).map(|i| &i.path).collect::<Vec<_>>(), [&home.join("Downloads/setup.dmg")]);
        assert_eq!(picked(&s).len(), 1);
    }
}
