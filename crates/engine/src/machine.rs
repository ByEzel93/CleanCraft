//! What is going on on this computer right now, so that nothing in use is cleaned by mistake.
use crate::homes::{self, Folders};
use crate::progress::Progress;
use crate::sys;
use cleancraft_core::host::Host;
use rayon::prelude::*;
use std::collections::{BTreeSet, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg_attr(target_os = "macos", path = "machine/mac.rs")]
#[cfg_attr(target_os = "linux", path = "machine/linux.rs")]
#[cfg_attr(windows, path = "machine/windows.rs")]
mod own;

/// Where the rules apply.
#[derive(Clone, Debug)]
pub struct Places {
    /// Canonical.
    pub home: PathBuf,
    /// The cache folder macOS keeps for this person outside the home folder.
    pub user_cache: Option<PathBuf>,
    /// The person's own home folder on this computer, not a folder that merely looks like one.
    pub(crate) real: bool,
    /// The system whose rules count here.
    pub(crate) host: Host,
    pub(crate) folders: Folders,
}

impl Places {
    /// For any folder but the person's real home, only that folder.
    pub fn of(home: PathBuf) -> Self {
        let real = std::env::home_dir().and_then(|h| sys::real(&h).ok()).is_some_and(|h| h == home);
        let user_cache = real.then(|| own::user_cache(&home)).flatten();
        // Every person on a Mac has one.
        let real = real && (user_cache.is_some() || !cfg!(target_os = "macos"));
        let host = if real { Host::HERE } else { homes::host_of(&home) };
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|config| real && config.is_absolute());
        let mut folders = Folders::of(&home, host, config);
        if real {
            own::name_folders(&mut folders);
        }
        Self { real, user_cache, host, folders, home }
    }

    /// A folder that is no home folder, with the rules for a Mac.
    #[cfg(test)]
    pub(crate) fn like_a_mac(home: PathBuf) -> Self {
        Self { real: false, user_cache: None, host: Host::Mac, folders: Folders::of(&home, Host::Mac, None), home }
    }

    pub(crate) fn is_real(&self) -> bool {
        self.real
    }

    /// Where people keep apps.
    pub(crate) fn app_folders(&self) -> Vec<PathBuf> {
        let shared = self.is_real().then(|| PathBuf::from("/Applications"));
        shared.into_iter().chain([self.home.join("Applications")]).collect()
    }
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
#[cfg(any(target_os = "macos", all(test, unix)))]
const INDEXERS: [&str; 6] = ["mds", "mds_stores", "mdworker", "mdworker_shared", "mdbulkimport", "lsd"];

impl Machine {
    pub fn now(places: &Places) -> Self {
        let mut machine = Self::default();
        own::look(&mut machine, places);
        machine
    }

    #[cfg(any(test, target_os = "macos"))]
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
    #[cfg(any(target_os = "macos", all(test, unix)))]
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
        self.held_in(path).filter_map(|p| p.symlink_metadata().ok()).filter(|m| m.is_file()).map(|m| sys::room(&m)).sum()
    }

    /// A running Chromium app leaves a `SingletonLock` that ends in its process number, in its data
    /// folder or, for a folder like `Default`, right above it.
    pub fn holds_profile(&self, folder: &Path) -> bool {
        // On Windows it is a file that is there for as long as the app runs.
        if cfg!(any(windows, test)) && folder.ancestors().take(2).any(|f| f.join("lockfile").is_file()) {
            return true;
        }
        let Some(lock) = folder.ancestors().take(2).find_map(|f| f.join("SingletonLock").read_link().ok()) else { return false };
        let process = lock.to_str().and_then(|l| l.rsplit_once('-')).and_then(|(_, id)| id.parse().ok());
        self.blind || process.is_none_or(|id| self.processes.contains(&id))
    }
}

/// Whether the system could run this file, or a program could load it.
fn is_program(path: &Path) -> bool {
    let mut head = [0; 4];
    let read = std::fs::File::open(path).and_then(|mut file| {
        let marked = sys::is_marked_to_run(&file.metadata()?);
        file.read_exact(&mut head).map(|()| marked)
    });
    // Of macOS, of Linux and of Windows.
    let starts = [[0xca, 0xfe, 0xba, 0xbe], [0xcf, 0xfa, 0xed, 0xfe], [0xce, 0xfa, 0xed, 0xfe], *b"\x7fELF"];
    // What can't be looked at counts as one.
    read.map_or(true, |marked| marked || starts.contains(&head) || head.starts_with(b"MZ"))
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
    let mut command = Command::new(program);
    sys::without_window(&mut command);
    let child = command.args(args).env("LC_ALL", "en_US.UTF-8").stdin(Stdio::null()).stdout(end).stderr(second).spawn();
    // While the command lives, its end of the pipe stays open, and reading would never end.
    drop(command);
    let mut child = child.ok()?;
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

/// What the system noted about a file, in Unix seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Noted {
    pub opened: Option<i64>,
    /// Put where it is.
    pub added: Option<i64>,
}

/// The last sign that somebody used each of these, in Unix seconds: the latest of when it was made, changed, put where
/// it is, and opened by a person, where the system notes that. When it was read doesn't count: search, previews and
/// backups read files too.
pub(crate) fn last_used(paths: &[PathBuf]) -> Vec<i64> {
    let dates = |batch: &[PathBuf]| {
        let seen = |(path, noted): (&PathBuf, Noted)| {
            let noted = noted.opened.max(noted.added).unwrap_or(0);
            path.symlink_metadata().map_or(noted, |m| noted.max(sys::made(&m).unwrap_or(0)).max(sys::changed(&m)))
        };
        batch.iter().zip(own::noted(batch)).map(seen).collect::<Vec<_>>()
    };
    paths.par_chunks(100).flat_map_iter(dates).collect()
}

/// When apps were opened and added.
pub(crate) fn app_dates(apps: &[PathBuf]) -> Vec<Noted> {
    apps.par_chunks(50).flat_map_iter(own::noted).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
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

    #[cfg(unix)]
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
        let size = |p: &Path| sys::room(&p.metadata().unwrap());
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
    fn a_made_up_home_reaches_nothing_else() {
        let t = tempfile::tempdir().unwrap();
        let places = Places::of(sys::real(t.path()).unwrap());
        assert!(places.user_cache.is_none() && !places.is_real());
    }
}
