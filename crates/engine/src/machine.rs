//! What is going on on this Mac right now, so that nothing in use is cleaned by mistake.
use crate::progress::Progress;
use objc2_app_kit::NSWorkspace;
use rayon::prelude::*;
use std::collections::{BTreeSet, HashSet};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Where the rules apply.
#[derive(Clone, Debug)]
pub struct Places {
    /// Canonical.
    pub home: PathBuf,
    /// The cache folder macOS keeps for this person outside the home folder.
    pub user_cache: Option<PathBuf>,
}

impl Places {
    /// For any folder but the person's real home, only that folder.
    pub fn of(home: PathBuf) -> Self {
        let real = std::env::home_dir().and_then(|h| h.canonicalize().ok()).is_some_and(|h| h == home);
        Self { user_cache: real.then(|| user_cache(&home)).flatten(), home }
    }

    /// The person's own home folder on this Mac, not a folder that merely looks like one.
    pub(crate) fn is_real(&self) -> bool {
        self.user_cache.is_some()
    }

    /// Where people keep apps.
    pub(crate) fn app_folders(&self) -> Vec<PathBuf> {
        let shared = self.is_real().then(|| PathBuf::from("/Applications"));
        shared.into_iter().chain([self.home.join("Applications")]).collect()
    }

    /// Xcode's simulators belong to the person, not to a folder that merely looks like a home.
    fn has_simulators(&self) -> bool {
        self.is_real() && self.home.join("Library/Developer/CoreSimulator/Devices").is_dir()
    }
}

/// macOS gives everyone `/var/folders/xx/…/` with a `T` folder, which is `$TMPDIR`, and a `C` folder.
fn user_cache(home: &Path) -> Option<PathBuf> {
    let temp = std::env::temp_dir().canonicalize().ok()?;
    let cache = temp.parent()?.join("C");
    let owner = |p: &Path| p.symlink_metadata().ok().filter(|m| m.is_dir()).map(|m| m.uid());
    let ours = temp.starts_with("/private/var/folders") && temp.ends_with("T") && owner(&cache).is_some() && owner(&cache) == owner(home);
    ours.then_some(cache)
}

#[derive(Debug, Default)]
pub struct Machine {
    /// Bundle ids, names and makers of open apps and the names of running programs, in lower case.
    pub(crate) names: HashSet<String>,
    pub(crate) processes: HashSet<u32>,
    /// Open files, running programs and mounted disk images.
    pub(crate) open: BTreeSet<PathBuf>,
    /// The folder names of simulators whose system is gone.
    pub(crate) dead_simulators: HashSet<String>,
    /// The open files could not be listed, so everything has to count as in use.
    pub(crate) blind: bool,
}

impl Machine {
    pub fn now(places: &Places) -> Self {
        let uid = places.home.metadata().map(|m| m.uid().to_string()).unwrap_or_default();
        let mut machine = Self::default();
        let (files, images, simulators) = std::thread::scope(|s| {
            // -b and -w keep lsof from waiting for a disk that doesn't answer.
            let images = s.spawn(|| ask("/usr/bin/hdiutil", &["info"]));
            let simulators = s.spawn(|| if places.has_simulators() { simulators() } else { None });
            let files = ask("/usr/sbin/lsof", &["-n", "-P", "-w", "-b", "+c", "0", "-u", &uid, "-F", "pcn"]);
            (files, images.join().ok().flatten(), simulators.join().ok().flatten())
        });
        machine.read_files(&files.unwrap_or_default().1);
        machine.blind = machine.open.is_empty();
        let images = images.unwrap_or_default().1;
        machine.open.extend(images.lines().filter_map(|l| l.strip_prefix("image-path")?.split_once(": ")).map(|(_, path)| PathBuf::from(path)));
        machine.dead_simulators = simulators.map(|text| dead_simulators(&text)).unwrap_or_default();
        for app in NSWorkspace::sharedWorkspace().runningApplications().iter() {
            let id = app.bundleIdentifier().map(|id| id.to_string());
            machine.add_app(id.as_deref(), app.localizedName().map(|n| n.to_string()).as_deref());
        }
        machine
    }

    pub(crate) fn add_app(&mut self, id: Option<&str>, name: Option<&str>) {
        if let Some(id) = id {
            // Chrome, com.google.Chrome, keeps its cache in a folder called Google.
            let mut parts = id.split('.');
            if let (Some(_), Some(maker), Some(_)) = (parts.next(), parts.next(), parts.next()) {
                self.names.insert(maker.to_lowercase());
            }
            self.names.insert(id.to_lowercase());
        }
        self.names.extend(name.map(str::to_lowercase));
    }

    /// Reads lsof's lines: `p` a process, `c` its program, `n` something it has open.
    fn read_files(&mut self, text: &str) {
        for line in text.lines() {
            match line.split_at_checked(1) {
                Some(("p", id)) => self.processes.extend(id.parse::<u32>().ok()),
                Some(("c", name)) => {
                    self.names.insert(name.to_lowercase());
                }
                Some(("n", path)) if path.starts_with('/') => {
                    self.open.insert(PathBuf::from(path));
                }
                _ => {}
            }
        }
    }

    /// Whether an app or program with this name or bundle id runs. `com.maker.app.helper` runs with `com.maker.app`.
    pub fn runs(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        let mut id = name.as_str();
        loop {
            if self.names.contains(id) {
                return true;
            }
            match id.rsplit_once('.') {
                Some((shorter, _)) if shorter.matches('.').count() >= 2 => id = shorter,
                _ => return false,
            }
        }
    }

    /// Whether a running program has this file, or something in this folder, open.
    pub fn uses(&self, path: &Path) -> bool {
        self.blind || self.open_in(path).next().is_some()
    }

    /// What is open of this file or in this folder.
    pub(crate) fn open_in(&self, path: &Path) -> impl Iterator<Item = &PathBuf> {
        // Paths sort part by part, so what is inside a folder comes right after it.
        self.open.range(path.to_path_buf()..).take_while(move |open| open.starts_with(path))
    }

    /// `27.0`; empty when macOS doesn't say.
    pub(crate) fn system_version() -> String {
        let about = plist::Value::from_file("/System/Library/CoreServices/SystemVersion.plist").ok().and_then(plist::Value::into_dictionary);
        about.and_then(|a| a.get("ProductVersion")?.as_string().map(str::to_owned)).unwrap_or_default()
    }

    /// A running Chromium app leaves a `SingletonLock` that ends in its process number, in its data
    /// folder or, for a folder like `Default`, right above it.
    pub fn holds_profile(&self, folder: &Path) -> bool {
        let Some(lock) = folder.ancestors().take(2).find_map(|f| f.join("SingletonLock").read_link().ok()) else { return false };
        let process = lock.to_str().and_then(|l| l.rsplit_once('-')).and_then(|(_, id)| id.parse().ok());
        self.blind || process.is_none_or(|id| self.processes.contains(&id))
    }
}

/// `xcrun` offers to install Apple's tools when there are none; `xcode-select -p` only says so.
fn simulators() -> Option<String> {
    ask("/usr/bin/xcode-select", &["-p"]).filter(|a| a.0)?;
    ask("/usr/bin/xcrun", &["simctl", "list", "devices"]).filter(|a| a.0).map(|a| a.1)
}

/// The ids in lines like `iPhone 17 (223EA959-…) (Shutdown) (unavailable, runtime profile not found)`.
fn dead_simulators(text: &str) -> HashSet<String> {
    let is_id = |s: &&str| s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    text.lines().filter(|l| l.contains("(unavailable")).filter_map(|l| l.split(['(', ')']).find(is_id)).map(str::to_owned).collect()
}

/// What is in a folder; nothing when it isn't there or can't be read.
pub(crate) fn opened(folder: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path())
}

/// Runs one of macOS's own tools: whether it was content, and what it wrote. `None` when it takes too long.
pub(crate) fn ask(program: &str, args: &[&str]) -> Option<(bool, String)> {
    listen(program, args, false, QUICK, None)
}

/// The same with what it wrote as errors: some tools put half of their answer there.
pub(crate) fn ask_all(program: &str, args: &[&str]) -> Option<(bool, String)> {
    listen(program, args, true, QUICK, None)
}

/// The same for work that takes longer. It ends early when the person stops it.
pub(crate) fn ask_long(program: &str, args: &[&str], limit: Duration, progress: &Progress) -> Option<(bool, String)> {
    listen(program, args, true, limit, Some(progress))
}

const QUICK: Duration = Duration::from_secs(15);

fn listen(program: &str, args: &[&str], errors: bool, limit: Duration, progress: Option<&Progress>) -> Option<(bool, String)> {
    let (mut pipe, end) = std::io::pipe().ok()?;
    let second = if errors { Stdio::from(end.try_clone().ok()?) } else { Stdio::null() };
    // The command goes at the end of the line: while it lives, its end of the pipe stays open.
    let mut child = Command::new(program).args(args).env("LC_ALL", "en_US.UTF-8").stdin(Stdio::null()).stdout(end).stderr(second).spawn().ok()?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        pipe.read_to_end(&mut bytes).map(|_| bytes)
    });
    let end = Instant::now() + limit;
    let goes_on = || Instant::now() < end && !progress.is_some_and(Progress::is_stopped);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if goes_on() => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                // It may already be gone; either way there is no answer.
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let bytes = reader.join().ok()?.ok()?;
    Some((status.success(), String::from_utf8_lossy(&bytes).into_owned()))
}

/// The last sign that somebody used each of these, in Unix seconds: the latest of when it was made, changed,
/// put where it is, and opened from Finder. When it was read doesn't count: Spotlight, previews and backups
/// read files too, and macOS notes only the first reading after a change.
pub(crate) fn last_used(paths: &[PathBuf]) -> Vec<i64> {
    let dates = |batch: &[PathBuf]| {
        let noted = batch.iter().map(|p| p.to_str()).collect::<Option<Vec<_>>>().and_then(|p| spotlight(&p)).filter(|n| n.len() == batch.len());
        let noted = noted.unwrap_or_else(|| vec![Noted::default(); batch.len()]);
        let seen = |(path, noted): (&PathBuf, Noted)| {
            use std::os::macos::fs::MetadataExt;
            let noted = noted.opened.max(noted.added).unwrap_or(0);
            path.symlink_metadata().map_or(noted, |m| noted.max(m.st_birthtime()).max(m.st_mtime()))
        };
        batch.iter().zip(noted).map(seen).collect::<Vec<_>>()
    };
    paths.par_chunks(100).flat_map_iter(dates).collect()
}

/// What Spotlight noted about a file, in Unix seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Noted {
    pub opened: Option<i64>,
    /// Put where it is.
    pub added: Option<i64>,
}

/// When apps were opened and added.
pub(crate) fn app_dates(apps: &[PathBuf]) -> Vec<Noted> {
    let dates = |batch: &[PathBuf]| {
        let noted = batch.iter().map(|p| p.to_str()).collect::<Option<Vec<_>>>().and_then(|p| spotlight(&p));
        noted.filter(|n| n.len() == batch.len()).unwrap_or_else(|| vec![Noted::default(); batch.len()])
    };
    apps.par_chunks(50).flat_map_iter(dates).collect()
}

fn spotlight(paths: &[&str]) -> Option<Vec<Noted>> {
    let options = ["-name", "kMDItemLastUsedDate", "-name", "kMDItemDateAdded", "-plist", "-"];
    let (_, text) = ask("/usr/bin/mdls", &[options.as_slice(), paths].concat())?;
    let seconds = |v: &plist::Value| SystemTime::from(v.as_date()?).duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs() as i64);
    let date = |v: &plist::Value, key: &str| v.as_dictionary().and_then(|d| d.get(key)).and_then(seconds);
    let read = |v: &plist::Value| Noted { opened: date(v, "kMDItemLastUsedDate"), added: date(v, "kMDItemDateAdded") };
    Some(plist::Value::from_reader_xml(text.as_bytes()).ok()?.as_array()?.iter().map(read).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_is_open() {
        let mut m = Machine::default();
        m.read_files("p42\ncGoogle Chrome\nftxt\nn/a/b/c d\nn/a/bc\nnlocalhost:80\n");
        for (path, open) in [("/a", true), ("/a/b", true), ("/a/b/c d", true), ("/a/b/c", false), ("/a/bb", false), ("/b", false)] {
            assert_eq!(m.uses(Path::new(path)), open, "{path}");
        }
        assert!(m.runs("google chrome") && m.processes.contains(&42));
        assert!(Machine { blind: true, ..Machine::default() }.uses(Path::new("/b")));
    }

    #[test]
    fn helpers_and_makers_belong_to_their_app() {
        let mut m = Machine::default();
        m.add_app(Some("com.google.Chrome"), Some("Google Chrome"));
        for (name, runs) in
            [("com.google.Chrome", true), ("com.google.chrome.helper", true), ("Google", true), ("com.google.antigravity", false), ("com.google", false)]
        {
            assert_eq!(m.runs(name), runs, "{name}");
        }
    }

    #[test]
    fn finds_simulators_without_a_system() {
        let text = "-- iOS 27.0 --\n    iPhone 17 (223EA959-227E-4B52-A5B7-6FD5B4E8D053) (Shutdown) (unavailable, runtime profile not found)\n    \
                    iPad (A16) (EABED401-5F15-46FC-9A0D-E872C2F8CFB7) (Shutdown) (unavailable, gone)\n    iPhone 18 (B3E07443-007B-402C-9C36-76C3B23D63ED) (Booted)\n";
        let want = ["223EA959-227E-4B52-A5B7-6FD5B4E8D053", "EABED401-5F15-46FC-9A0D-E872C2F8CFB7"].map(str::to_owned);
        assert_eq!(dead_simulators(text), HashSet::from(want));
    }

    #[test]
    fn a_made_up_home_reaches_nothing_else() {
        let t = tempfile::tempdir().unwrap();
        assert!(Places::of(t.path().canonicalize().unwrap()).user_cache.is_none());
    }
}
