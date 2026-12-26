//! Looks after the Mac while CleanCraft waits in the menu bar: once a minute, and only at what changed. New files in
//! the places where malware arrives are compared with the rules of macOS, and nothing else is opened.
use crate::apps::has_app;
use crate::busy::restless;
use crate::history;
use crate::machine::{Places, opened};
use crate::net::{self, Drive};
use crate::prefs::Prefs;
use crate::progress::Progress;
use crate::remove::trash;
use crate::sys::{memory_is_short, touched};
use crate::threats::{self, Rules};
use crate::vitals::{disk, disk_is_well, eaters_now, is_plugged, largest};
use crate::walk::Walker;
use cleancraft_core::Category;
use cleancraft_core::alerts::{LOW_BATTERY, Topic, is_due, is_greedy, is_nearly_full};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const PAUSE: Duration = Duration::from_secs(60);
/// Sizes are measured once an hour.
const HOUR: u64 = 60;
/// Asking every program how much memory it holds takes a moment, so that is done every ten minutes.
const TEN: u64 = 10;
/// When the last quick look for threats was, among what was said.
const PATROL: &str = "patrol";
/// How far back changes count, in seconds. Longer than a pause, so that a slow download is seen when it is whole.
const RECENT: u64 = 10 * 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Alert {
    /// Days since the last cleanup.
    Reminder(u64),
    Wipe,
    /// Free bytes.
    LowDisk(u64),
    FailingDisk,
    FullTrash(u64),
    ShortMemory,
    /// An app that is in the Trash while its files are still here.
    AppInTrash(String),
    /// A connected device, and its charge in percent.
    DeviceBattery(String, u8),
    NewDrive(String),
    /// A connected disk, and its free bytes.
    FullDrive(String, u64),
    /// An app and the bytes of memory it takes.
    GreedyApp(String, u64),
    /// An app that isn't in front, and its percent of one core.
    BusyApp(String, u32),
    /// The name of a threat and the new file it was found in.
    Threat(String, PathBuf),
}

impl Alert {
    /// `None` for what can't be switched off here.
    fn topic(&self) -> Option<Topic> {
        match self {
            Self::Reminder(_) => Some(Topic::Reminder),
            Self::Wipe => Some(Topic::Wipe),
            Self::LowDisk(_) => Some(Topic::LowDisk),
            Self::FailingDisk => Some(Topic::FailingDisk),
            Self::FullTrash(_) => Some(Topic::FullTrash),
            Self::ShortMemory => Some(Topic::ShortMemory),
            Self::AppInTrash(_) => Some(Topic::AppInTrash),
            Self::DeviceBattery(..) => Some(Topic::DeviceBattery),
            Self::NewDrive(_) => Some(Topic::NewDrive),
            Self::FullDrive(..) => Some(Topic::FullDrive),
            Self::GreedyApp(..) => Some(Topic::GreedyApp),
            Self::BusyApp(..) => Some(Topic::BusyApp),
            Self::Threat(..) => None,
        }
    }

    /// What it is remembered by, so that one device doesn't keep quiet about another.
    fn key(&self) -> Option<String> {
        let topic = self.topic()?.key();
        Some(match self {
            Self::DeviceBattery(name, _) | Self::FullDrive(name, _) | Self::GreedyApp(name, _) | Self::BusyApp(name, _) => {
                format!("{topic} {}", name.replace(['\t', '\n', '\r'], " "))
            }
            _ => topic.to_owned(),
        })
    }
}

struct Sentry {
    places: Places,
    /// When each thing was last said, in Unix seconds, by the topic's key. `start` is the first day.
    said: HashMap<String, u64>,
    /// Files that were compared and found harmless, or already reported.
    checked: HashSet<(PathBuf, i64, i64)>,
    /// The app that worked too hard at the last look.
    restless: Option<String>,
    /// What was in the Trash at the last look, and which disks were connected.
    trash: Option<HashSet<PathBuf>>,
    drives: Option<Vec<String>>,
    short: bool,
    beat: u64,
}

fn state(home: &Path) -> PathBuf {
    crate::sys::own_folder(home).join("alerts.tsv")
}

impl Sentry {
    fn new(places: Places, now: u64) -> Self {
        let text = std::fs::read_to_string(state(&places.home)).unwrap_or_default();
        let mut said: HashMap<String, u64> =
            text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(k, t)| Some((k.to_owned(), t.parse().ok()?))).collect();
        said.entry("start".to_owned()).or_insert(now);
        let sentry = Self { places, said, checked: HashSet::new(), trash: None, drives: None, restless: None, short: false, beat: 0 };
        sentry.keep();
        sentry
    }

    fn keep(&self) {
        let mut lines: Vec<String> = self.said.iter().map(|(k, t)| format!("{k}\t{t}\n")).collect();
        lines.sort();
        // Not being able to write only means that something may be said once more.
        let _ = history::replace(&state(&self.places.home), &lines.concat());
    }

    fn look(&mut self, prefs: &Prefs, rules: impl Fn() -> Option<Rules>, now: u64) -> Vec<Alert> {
        let mut alerts = Vec::new();
        let wanted = |topic| !prefs.quiet.contains(&topic);
        if self.beat.is_multiple_of(HOUR) {
            self.measure(prefs, now, &mut alerts);
        }
        if self.places.is_real() {
            if self.beat % TEN == 1 && (wanted(Topic::GreedyApp) || wanted(Topic::BusyApp)) {
                let all = eaters_now();
                if let Some((app, _)) = largest(&all).filter(|(app, all)| is_greedy(app.memory, *all)) {
                    alerts.push(Alert::GreedyApp(app.name.clone(), app.memory));
                }
                self.watch_the_restless(restless(&all), &mut alerts);
            }
            self.watch_the_drives(net::drives(), &mut alerts);
        }
        self.beat += 1;
        // One short moment is nothing to talk about.
        let short = self.places.is_real() && memory_is_short();
        if short && std::mem::replace(&mut self.short, short) {
            alerts.push(Alert::ShortMemory);
        }
        self.short = short;
        self.watch_the_trash(now, &mut alerts);
        let last = |a: &Alert| a.key().and_then(|k| self.said.get(&k).copied());
        alerts.retain(|a| a.topic().is_some_and(|t| wanted(t) && t.may_speak(last(a), now)));
        if !alerts.is_empty() {
            self.said.extend(alerts.iter().filter_map(Alert::key).map(|k| (k, now)));
            self.keep();
        }
        if prefs.live {
            self.check_new_files(&rules, now, &mut alerts);
        }
        if prefs.patrol {
            self.patrol(&rules, now, &mut alerts);
        }
        alerts
    }

    fn measure(&self, prefs: &Prefs, now: u64, alerts: &mut Vec<Alert>) {
        let home = &self.places.home;
        if let Some(days) = prefs.remind.days() {
            let last = history::load(home).iter().map(|c| c.time).max().or_else(|| self.said.get("start").copied()).unwrap_or(now);
            if is_due(last, days, now) {
                alerts.push(Alert::Reminder(now.saturating_sub(last) / (24 * 60 * 60)));
            }
        }
        let last = [Topic::Wipe.key(), "start"].iter().find_map(|k| self.said.get(*k).copied()).unwrap_or(now);
        if prefs.wipe.days().is_some_and(|days| is_due(last, days, now)) {
            alerts.push(Alert::Wipe);
        }
        if let Some((free, _)) = disk(home).filter(|(free, _)| *free < prefs.low_disk) {
            alerts.push(Alert::LowDisk(free));
        }
        if self.places.is_real() && disk_is_well() == Some(false) {
            alerts.push(Alert::FailingDisk);
        }
        let trash = Walker::default().measure(&trash(home)).bytes;
        if trash >= prefs.full_trash {
            alerts.push(Alert::FullTrash(trash));
        }
        if self.places.is_real() && !prefs.quiet.contains(&Topic::DeviceBattery) {
            let low = net::devices().into_iter().filter_map(|d| Some((d.name, d.battery.filter(|b| *b <= LOW_BATTERY)?)));
            alerts.extend(low.map(|(name, charge)| Alert::DeviceBattery(name, charge)));
        }
    }

    /// Hard work for a while is what a computer is for. An app that still does it ten minutes later is another matter.
    fn watch_the_restless(&mut self, now: Option<(String, u32)>, alerts: &mut Vec<Alert>) {
        let before = std::mem::replace(&mut self.restless, now.as_ref().map(|n| n.0.clone()));
        alerts.extend(now.filter(|(name, _)| before.as_ref() == Some(name)).map(|(name, load)| Alert::BusyApp(name, load)));
    }

    fn watch_the_drives(&mut self, now: Vec<Drive>, alerts: &mut Vec<Alert>) {
        let before = self.drives.replace(now.iter().map(|d| d.name.clone()).collect());
        for drive in now {
            // What was connected when CleanCraft started is nothing new.
            if before.as_ref().is_some_and(|b| !b.contains(&drive.name)) {
                alerts.push(Alert::NewDrive(drive.name.clone()));
            }
            // Time Machine fills its disk on purpose.
            let place = Path::new("/Volumes").join(&drive.name);
            let backups = ["backup_manifest.plist", "Backups.backupdb"].iter().any(|f| place.join(f).exists());
            if is_nearly_full(drive.free, drive.whole) && !backups {
                alerts.push(Alert::FullDrive(drive.name, drive.free));
            }
        }
    }

    /// Once a day a quick look at what runs or starts by itself, while a cable feeds the Mac.
    fn patrol(&mut self, rules: impl Fn() -> Option<Rules>, now: u64, alerts: &mut Vec<Alert>) {
        let last = [PATROL, "start"].iter().find_map(|k| self.said.get(*k).copied()).unwrap_or(now);
        if !is_due(last, 1, now) || (self.places.is_real() && !is_plugged()) {
            return;
        }
        self.said.insert(PATROL.to_owned(), now);
        self.keep();
        let Some(rules) = rules() else { return };
        // The check of new files may just have said it.
        let known: HashSet<PathBuf> = alerts.iter().filter_map(|a| if let Alert::Threat(_, file) = a { Some(file.clone()) } else { None }).collect();
        let hits = threats::patrol(&self.places, &rules).into_iter().filter(|(file, _)| !known.contains(file));
        alerts.extend(hits.map(|(file, name)| Alert::Threat(name, file)));
    }

    /// Apps that came into the Trash since the last look, but not by CleanCraft, which takes their files along.
    fn watch_the_trash(&mut self, now: u64, alerts: &mut Vec<Alert>) {
        let home = &self.places.home;
        let apps: HashSet<PathBuf> = opened(&trash(home)).filter(|p| p.extension().is_some_and(|x| x == "app")).collect();
        let Some(before) = self.trash.replace(apps.clone()) else { return };
        let ours = |c: &history::Cleaned| c.time + RECENT >= now && matches!(c.category, Category::Apps | Category::UnusedApps);
        if apps.is_subset(&before) || history::load(home).iter().any(ours) {
            return;
        }
        for app in apps.difference(&before) {
            let id = plist::Value::from_file(app.join("Contents/Info.plist"))
                .ok()
                .and_then(|p| p.as_dictionary()?.get("CFBundleIdentifier")?.as_string().map(str::to_owned));
            // An app that is still there was only brought up to date.
            let Some(id) = id.filter(|id| !id.contains('/') && !has_app(id, &self.places)) else { continue };
            let library = home.join("Library");
            let places = [format!("Containers/{id}"), format!("Application Support/{id}"), format!("Caches/{id}"), format!("Preferences/{id}.plist")];
            if places.iter().any(|p| library.join(p).exists()) {
                alerts.push(Alert::AppInTrash(app.file_stem().unwrap_or_default().to_string_lossy().into_owned()));
            }
        }
    }

    /// Compares what arrived lately with the rules, which are only read when there is something.
    fn check_new_files(&mut self, rules: impl Fn() -> Option<Rules>, now: u64, alerts: &mut Vec<Alert>) {
        let since = now.saturating_sub(RECENT) as i64;
        let progress = Progress::default();
        let mut new = Vec::new();
        for folder in threats::arrivals(&self.places) {
            // A folder changes when something comes into it.
            if !folder.symlink_metadata().is_ok_and(|m| m.is_dir() && touched(&m).0 >= since) {
                continue;
            }
            for path in opened(&folder) {
                let unfinished = path.extension().is_some_and(|x| ["crdownload", "download", "part", "partial"].iter().any(|e| x.eq_ignore_ascii_case(e)));
                let Some((time, part)) = path.symlink_metadata().ok().map(|m| touched(&m)).filter(|t| t.0 >= since && !unfinished) else { continue };
                if self.checked.insert((path.clone(), time, part)) {
                    new.push(path);
                }
            }
        }
        self.checked.retain(|(_, time, _)| *time >= since);
        let files = threats::inside(&new, &self.places, &progress);
        if files.is_empty() {
            return;
        }
        let Some(rules) = rules() else { return };
        let hits = threats::compare(&files, &rules, &self.places.home, &progress, || {});
        alerts.extend(hits.into_iter().map(|(file, name)| Alert::Threat(name, file)));
    }
}

/// Watches until the receiver is gone. `wake` is called when there is something to say.
pub fn watch(home: PathBuf, wake: impl Fn() + Send + 'static) -> Receiver<Alert> {
    let (send, receive) = channel();
    std::thread::spawn(move || {
        let mut sentry = Sentry::new(Places::of(home), history::now());
        loop {
            // The settings may have changed, and the file is tiny.
            for alert in sentry.look(&Prefs::load(&sentry.places.home), Rules::of_macos, history::now()) {
                if send.send(alert).is_err() {
                    return;
                }
                wake();
            }
            std::thread::sleep(PAUSE);
        }
    });
    receive
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Remind;
    use std::fs;

    const DAY: u64 = 24 * 60 * 60;

    fn put(path: PathBuf, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn sentry(home: &tempfile::TempDir, now: u64) -> Sentry {
        Sentry::new(Places::of(crate::sys::real(home.path()).unwrap()), now)
    }

    /// Only what doesn't depend on the disk of the Mac the test runs on.
    fn calm(alerts: Vec<Alert>) -> Vec<Alert> {
        alerts.into_iter().filter(|a| !matches!(a, Alert::LowDisk(_))).collect()
    }

    #[test]
    fn a_reminder_comes_once_a_week() {
        let home = tempfile::tempdir().unwrap();
        let prefs = Prefs { live: false, patrol: false, ..Prefs::default() };
        let start = 1_000_000;
        assert_eq!(calm(sentry(&home, start).look(&prefs, || None, start)), []);
        // The first day is remembered over a new start.
        let later = start + 7 * DAY;
        assert_eq!(calm(sentry(&home, later).look(&prefs, || None, later)), [Alert::Reminder(7)]);
        assert_eq!(calm(sentry(&home, later + DAY).look(&prefs, || None, later + DAY)), []);
        let never = Prefs { remind: Remind::Never, ..prefs };
        assert_eq!(calm(sentry(&home, later + 30 * DAY).look(&never, || None, later + 30 * DAY)), []);
        let wipe = Prefs { wipe: Remind::Fortnightly, ..never };
        for (day, said) in [(30, vec![Alert::Wipe]), (40, vec![]), (44, vec![Alert::Wipe])] {
            assert_eq!(calm(sentry(&home, later + day * DAY).look(&wipe, || None, later + day * DAY)), said, "{day}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_app_thrown_away_by_hand_leaves_files() {
        let home = tempfile::tempdir().unwrap();
        let root = crate::sys::real(home.path()).unwrap();
        let app = |folder: &str, name: &str| {
            let info = format!("<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>com.maker.{name}</string></dict></plist>");
            put(root.join(folder).join(format!("{name}.app/Contents/Info.plist")), &info);
        };
        let now = history::now();
        let prefs = Prefs { live: false, ..Prefs::default() };
        app(".Trash", "old");
        for name in ["old", "sketch", "updated"] {
            put(root.join(format!("Library/Caches/com.maker.{name}/data")), "x");
        }
        let mut sentry = sentry(&home, now);
        assert_eq!(calm(sentry.look(&prefs, || None, now)), []);
        app(".Trash", "sketch");
        app(".Trash", "clean");
        app(".Trash", "updated");
        app("Applications", "updated");
        assert_eq!(calm(sentry.look(&prefs, || None, now)), [Alert::AppInTrash("sketch".into())]);
        assert_eq!(calm(sentry.look(&prefs, || None, now)), []);
    }

    #[test]
    fn an_app_is_restless_when_it_doesnt_stop() {
        let home = tempfile::tempdir().unwrap();
        let mut sentry = sentry(&home, 1000);
        let mut look = |app: Option<&str>| {
            let mut alerts = Vec::new();
            sentry.watch_the_restless(app.map(|a| (a.to_owned(), 180)), &mut alerts);
            alerts
        };
        assert_eq!(look(Some("Editor")), []);
        assert_eq!(look(Some("Player")), [], "another one");
        assert_eq!(look(Some("Player")), [Alert::BusyApp("Player".into(), 180)]);
        assert_eq!((look(None), look(Some("Player"))), (vec![], vec![]), "it rested");
    }

    #[test]
    fn drives_are_announced_when_they_come() {
        let home = tempfile::tempdir().unwrap();
        let mut sentry = sentry(&home, 1000);
        let drive = |name: &str, free| Drive { name: name.into(), free, whole: 1000 };
        let mut look = |drives| {
            let mut alerts = Vec::new();
            sentry.watch_the_drives(drives, &mut alerts);
            alerts
        };
        assert_eq!(look(vec![drive("Backup", 500)]), []);
        let both = vec![drive("Backup", 500), drive("Stick", 10)];
        assert_eq!(look(both.clone()), [Alert::NewDrive("Stick".into()), Alert::FullDrive("Stick".into(), 10)]);
        assert_eq!(look(both), [Alert::FullDrive("Stick".into(), 10)]);
        // Each disk is remembered by its name.
        assert_ne!(Alert::FullDrive("Stick".into(), 10).key(), Alert::FullDrive("Backup".into(), 10).key());
        assert_eq!(Alert::Wipe.key().as_deref(), Some("wipe"));
    }

    #[test]
    fn a_quick_look_for_threats_comes_once_a_day() {
        let home = tempfile::tempdir().unwrap();
        let root = crate::sys::real(home.path()).unwrap();
        let prefs = Prefs { live: false, remind: Remind::Never, ..Prefs::default() };
        let rules = || Rules::from_text(threats::tests::MADE_UP);
        let mut sentry = sentry(&home, 1000);
        put(root.join("Library/Scripts/helper.sh"), threats::tests::BAD);
        assert_eq!(calm(sentry.look(&prefs, || panic!("not due yet"), 1000)), []);
        let found = [Alert::Threat("TEST.HARMLESS".into(), root.join("Library/Scripts/helper.sh"))];
        assert_eq!(calm(sentry.look(&prefs, rules, 1000 + DAY)), found);
        assert_eq!(calm(sentry.look(&prefs, || panic!("done for today"), 1000 + DAY + 60)), []);
        let off = Prefs { patrol: false, ..prefs };
        assert_eq!(calm(sentry.look(&off, || panic!("switched off"), 1000 + 9 * DAY)), []);
    }

    #[test]
    fn new_files_are_compared_once() {
        let home = tempfile::tempdir().unwrap();
        let root = crate::sys::real(home.path()).unwrap();
        let prefs = Prefs { remind: Remind::Never, ..Prefs::default() };
        let rules = || Rules::from_text(threats::tests::MADE_UP);
        let now = history::now();
        let mut sentry = sentry(&home, now);
        put(root.join("Downloads/letter.txt"), "nothing that runs");
        assert_eq!(calm(sentry.look(&prefs, || panic!("nothing to compare"), now)), []);
        let bad = threats::tests::BAD;
        put(root.join("Downloads/tool.sh"), bad);
        put(root.join("Downloads/half.sh.crdownload"), bad);
        put(root.join("Downloads/Folder/deep/inner.sh"), bad);
        let mut found = calm(sentry.look(&prefs, rules, now));
        found.sort_by_key(|a| format!("{a:?}"));
        let files: Vec<_> =
            found.iter().map(|a| if let Alert::Threat(_, file) = a { file.strip_prefix(&root).unwrap().to_owned() } else { panic!("{a:?}") }).collect();
        assert_eq!(files, [PathBuf::from("Downloads/Folder/deep/inner.sh"), PathBuf::from("Downloads/tool.sh")]);
        assert_eq!(calm(sentry.look(&prefs, || panic!("already compared"), now)), []);
    }
}
