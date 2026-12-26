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
    /// Those of them that are only read. Who reads a file keeps it, even when it is moved or deleted.
    pub(crate) read: HashSet<PathBuf>,
    /// The folder names of simulators whose system is gone.
    pub(crate) dead_simulators: HashSet<String>,
    pub(crate) runtimes: Vec<Runtime>,
    /// The open files could not be listed, so everything has to count as in use.
    pub(crate) blind: bool,
}

/// Spotlight's helpers, and `lsd`, which notes what each app opens. They look into every new file or app for a moment,
/// which says nothing about whether somebody needs it.
const INDEXERS: [&str; 6] = ["mds", "mds_stores", "mdworker", "mdworker_shared", "mdbulkimport", "lsd"];

impl Machine {
    pub fn now(places: &Places) -> Self {
        let uid = places.home.metadata().map(|m| m.uid().to_string()).unwrap_or_default();
        let mut machine = Self::default();
        let (files, images, simulators, runtimes) = std::thread::scope(|s| {
            // -b and -w keep lsof from waiting for a disk that doesn't answer.
            let images = s.spawn(|| ask("/usr/bin/hdiutil", &["info"]));
            let simulators = s.spawn(|| if places.has_simulators() { simulators() } else { None });
            let runtimes = s.spawn(|| if places.has_simulators() { runtimes() } else { Vec::new() });
            let files = ask("/usr/sbin/lsof", &["-n", "-P", "-w", "-b", "+c", "0", "-u", &uid, "-F", "pcfan"]);
            (files, images.join().ok().flatten(), simulators.join().ok().flatten(), runtimes.join().unwrap_or_default())
        });
        machine.read_files(&files.unwrap_or_default().1);
        machine.blind = machine.open.is_empty();
        let images = images.unwrap_or_default().1;
        machine.open.extend(images.lines().filter_map(|l| l.strip_prefix("image-path")?.split_once(": ")).map(|(_, path)| PathBuf::from(path)));
        machine.runtimes = runtimes;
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

    /// Reads lsof's lines: `p` a process, `c` its program, and for each thing it has open `f` how it is open, `a` for
    /// reading or writing, and `n` its name.
    fn read_files(&mut self, text: &str) {
        let mut written = HashSet::new();
        let (mut reads, mut indexes, mut passes) = (false, false, false);
        for line in text.lines() {
            match line.split_at_checked(1) {
                // Read into memory, like a program or a picture.
                Some(("f", how)) => (reads, passes) = (how == "txt", false),
                Some(("a", access)) => {
                    passes = indexes && !reads && access == "r";
                    reads = reads || access == "r";
                }
                Some(("p", id)) => self.processes.extend(id.parse::<u32>().ok()),
                Some(("c", name)) => {
                    indexes = INDEXERS.contains(&name);
                    self.names.insert(name.to_lowercase());
                }
                Some(("n", _)) if passes => {}
                Some(("n", path)) if path.starts_with('/') => {
                    let path = PathBuf::from(path);
                    if reads {
                        self.read.insert(path.clone())
                    } else {
                        written.insert(path.clone())
                    };
                    self.open.insert(path);
                }
                _ => {}
            }
        }
        self.read.retain(|path| !written.contains(path));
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

    /// What of this file or folder has to stay for the program that has it open: what it may write to, and programs.
    fn held_in(&self, path: &Path) -> impl Iterator<Item = &PathBuf> {
        self.open_in(path).filter(|p| !self.read.contains(*p) || is_program(p))
    }

    /// Whether a cache can't go because somebody works with this file or with something in this folder.
    pub(crate) fn holds(&self, path: &Path) -> bool {
        self.blind || self.held_in(path).next().is_some()
    }

    /// The room taken by what has to stay of this file or folder.
    pub(crate) fn held_bytes(&self, path: &Path) -> u64 {
        if self.blind {
            return u64::MAX;
        }
        self.held_in(path).filter_map(|p| p.symlink_metadata().ok()).filter(|m| m.is_file()).map(|m| m.blocks() * 512).sum()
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

/// Whether macOS could run this file, or a program could load it.
fn is_program(path: &Path) -> bool {
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    let mut head = [0; 4];
    let read = std::fs::File::open(path).and_then(|mut file| {
        let mode = file.metadata()?.permissions().mode();
        file.read_exact(&mut head).map(|()| mode)
    });
    let starts = [[0xca, 0xfe, 0xba, 0xbe], [0xcf, 0xfa, 0xed, 0xfe], [0xce, 0xfa, 0xed, 0xfe]];
    // What can't be looked at counts as one.
    read.map_or(true, |mode| mode & 0o111 != 0 || starts.contains(&head))
}

/// `xcrun` offers to install Apple's tools when there are none; `xcode-select -p` only says so.
fn simulators() -> Option<String> {
    ask("/usr/bin/xcode-select", &["-p"]).filter(|a| a.0)?;
    ask("/usr/bin/xcrun", &["simctl", "list", "devices"]).filter(|a| a.0).map(|a| a.1)
}

/// A system that Xcode's simulators run, as `simctl` describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Runtime {
    /// What `simctl` knows it by.
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
}

/// Those that `simctl` can remove.
fn runtimes() -> Vec<Runtime> {
    let listed = || {
        ask("/usr/bin/xcode-select", &["-p"]).filter(|a| a.0)?;
        ask("/usr/bin/xcrun", &["simctl", "runtime", "list", "-j"]).filter(|a| a.0).map(|a| a.1)
    };
    listed().map(|text| read_runtimes(&text)).unwrap_or_default()
}

fn read_runtimes(text: &str) -> Vec<Runtime> {
    let all: serde_json::Map<String, serde_json::Value> = serde_json::from_str(text).unwrap_or_default();
    let read = |r: &serde_json::Value| {
        let text = |key: &str| r.get(key)?.as_str();
        // `com.apple.CoreSimulator.SimRuntime.iOS-27-2`
        let system = text("runtimeIdentifier")?.rsplit('.').next()?.split('-').next()?;
        r.get("deletable")?.as_bool()?.then_some(())?;
        Some(Runtime {
            id: text("identifier")?.to_owned(),
            name: format!("{system} {}", text("version")?),
            path: PathBuf::from(text("path")?),
            bytes: r.get("sizeBytes")?.as_u64()?,
        })
    };
    all.values().filter_map(read).collect()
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

/// macOS asks for the password itself; CleanCraft never sees it.
const AS_ADMINISTRATOR: &str =
    "on run argv\ndo shell script (item 1 of argv) with prompt (item 2 of argv) with administrator privileges without altering line endings\nend run";

/// Runs a script with the rights of an administrator. `question` is what macOS says when it asks.
pub(crate) fn ask_as_administrator(script: &str, question: &str, progress: &Progress) -> Option<(bool, String)> {
    ask_long("/usr/bin/osascript", &["-e", AS_ADMINISTRATOR, script, question], Duration::from_secs(30 * 60), progress)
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
    fn simulator_systems_are_read() {
        let entry = |key: &str, deletable: bool| {
            format!(
                r#""{key}": {{"identifier": "{key}", "deletable": {deletable}, "runtimeIdentifier": "com.apple.CoreSimulator.SimRuntime.iOS-27-2", "version": "27.2", "path": "/System/x", "sizeBytes": 8315434484}}"#
            )
        };
        // Xcode brings some along that can't be removed.
        let text = format!(r#"{{{}, {}, "C": {{"state": "Unusable"}}}}"#, entry("A", true), entry("B", false));
        assert_eq!(read_runtimes(&text), [Runtime { id: "A".into(), name: "iOS 27.2".into(), path: "/System/x".into(), bytes: 8_315_434_484 }]);
        assert!(read_runtimes("no Xcode").is_empty());
    }

    #[test]
    fn knows_what_is_open() {
        let mut m = Machine::default();
        m.read_files("p42\ncGoogle Chrome\nftxt\nn/a/b/c d\nn/a/bc\nnlocalhost:80\n");
        // Spotlight looks into a new file, has a part of an app in memory, and writes its own list.
        m.read_files("p7\ncmdworker_shared\nftxt\na \nn/x/part\nf3\nar\nn/x/new\nf4\nau\nn/x/list\np8\nccat\nf3\nar\nn/x/seen\n");
        assert_eq!(["/x/part", "/x/new", "/x/list", "/x/seen"].map(|p| m.uses(Path::new(p))), [true, false, true, true]);
        // macOS takes note of an app that was just installed. Once the app itself runs, that counts.
        m.read_files("p9\nclsd\nf5\nar\nn/x/New.app/Contents/Info.plist\n");
        assert!(!m.uses(Path::new("/x/New.app")));
        m.read_files("p10\ncNew\nftxt\na \nn/x/New.app/Contents/MacOS/New\n");
        assert!(m.uses(Path::new("/x/New.app")));
        for (path, open) in [("/a", true), ("/a/b", true), ("/a/b/c d", true), ("/a/b/c", false), ("/a/bb", false), ("/b", false)] {
            assert_eq!(m.uses(Path::new(path)), open, "{path}");
        }
        assert!(m.runs("google chrome") && m.processes.contains(&42));
        assert!(Machine { blind: true, ..Machine::default() }.uses(Path::new("/b")));
    }

    #[test]
    fn a_file_that_is_only_read_can_go() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let [index, base, tool, note] = ["index", "base", "tool", "note"].map(|name| home.path().join(name));
        for file in [&index, &base, &tool, &note] {
            std::fs::write(file, [7; 9000]).unwrap();
        }
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut m = Machine::default();
        let [i, b, t, n] = [&index, &base, &tool, &note].map(|p| p.display());
        m.read_files(&format!("p1\nca\nftxt\na \nn{i}\nftxt\nn{t}\nftxt\nn{b}\nf5\nar\nn{n}\np2\ncb\nf7\nau\nn{b}\n"));
        assert_eq!([&index, &base, &tool, &note].map(|p| (m.uses(p), m.holds(p))), [(true, false), (true, true), (true, true), (true, false)]);
        let size = |p: &Path| p.metadata().unwrap().blocks() * 512;
        assert_eq!(m.held_bytes(home.path()), size(&base) + size(&tool));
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
