//! Looks for known malware: whatever can run is compared with the rules macOS itself uses (XProtect). They come
//! with macOS and are kept up to date by it, so nothing is downloaded. What is in archives and disk images
//! is looked at too.
use crate::apps::{self, Parts, Piece, can_move};
use crate::cleanup::{Item, usage};
use crate::machine::{Machine, Places, ask, opened};
use crate::progress::Progress;
use crate::protection::About;
use crate::remove::FileId;
use crate::startup::{Recipe, all_recipes};
use crate::sys::{self, is_local_disk, user};
use crate::walk::{Kind, Walker, list_dir};
use crate::wrapped::{in_archive, in_image};
use boreal::scanner::{ScanParams, ScanResult};
use boreal::{Compiler, MetadataValue, Scanner};
use cleancraft_core::apps::Holds;
use cleancraft_core::protection::{Depth, LARGEST, LARGEST_ARCHIVE, SMALLEST, Wrapped, can_run, is_program, is_script, is_sealed, threat_name};
use cleancraft_core::{Category, Safety};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::hash::{Hash, Hasher};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// How thoroughly to look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub depth: Depth,
    /// What came with mails.
    pub mail: bool,
    /// Disks that are connected, but none on the network.
    pub disks: bool,
    /// What is packed in archives.
    pub archives: bool,
    /// What is in disk images.
    pub images: bool,
    /// What iCloud and other cloud drives keep on this Mac.
    pub clouds: bool,
}

pub struct Rules {
    scanner: Scanner,
    /// Changes with the rules.
    edition: u64,
}

impl Rules {
    /// The rules of this Mac. The first place is where macOS 15 and newer keep the current ones.
    pub fn of_macos() -> Option<Self> {
        let bundles = ["/private/var/protected/xprotect/XProtect.bundle", "/Library/Apple/System/Library/CoreServices/XProtect.bundle"];
        let read = |bundle: &str| std::fs::read(Path::new(bundle).join("Contents/Resources/XProtect.yara")).ok();
        Self::from_text(&String::from_utf8_lossy(&bundles.into_iter().find_map(read)?))
    }

    pub(crate) fn from_text(text: &str) -> Option<Self> {
        let mut compiler = Compiler::new();
        compiler.add_rules_str(text).ok()?;
        let mut scanner = compiler.finalize();
        // No file may hold up the scan.
        scanner.set_scan_params(ScanParams::default().timeout_duration(Some(Duration::from_secs(20))));
        Some(Self { scanner, edition: digest(&text) })
    }

    /// The name of the threat a file is, or `None` for a harmless one. An error when it couldn't be looked at.
    fn name(&self, file: &Path) -> Result<Option<String>, ()> {
        self.scanner.scan_file(file).map(|found| self.said(&found)).map_err(drop)
    }

    fn name_of(&self, bytes: &[u8]) -> Option<String> {
        self.scanner.scan_mem(bytes).ok().and_then(|found| self.said(&found))
    }

    fn said(&self, found: &ScanResult) -> Option<String> {
        let rule = found.rules.first()?;
        let described = rule.metadatas.iter().find(|m| self.scanner.get_string_symbol(m.name) == "description");
        let text = described.and_then(|m| match m.value {
            MetadataValue::Bytes(b) => std::str::from_utf8(self.scanner.get_bytes_symbol(b)).ok(),
            _ => None,
        });
        Some(threat_name(rule.name, text))
    }
}

fn digest(thing: &impl Hash) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    thing.hash(&mut hasher);
    hasher.finish()
}

/// Which files the rules found harmless, so that the next search only has to look at new and changed ones. It holds
/// no names: a file is told by its number on the disk, its length and when it last changed, which nobody can set back.
struct Known {
    file: PathBuf,
    edition: u64,
    marks: HashSet<u64>,
}

impl Known {
    /// Empty when the rules are others than last time.
    fn load(home: &Path, edition: u64) -> Self {
        let file = crate::sys::own_folder(home).join("harmless.txt");
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let mut lines = text.lines().map(|l| u64::from_str_radix(l, 16).ok());
        let marks = if lines.next().flatten() == Some(edition) { lines.flatten().collect() } else { HashSet::new() };
        Self { file, edition, marks }
    }

    fn mark(file: &Path) -> Option<u64> {
        // What runs may have been started through a link.
        let file = sys::real(file).ok()?;
        let (id, m) = (FileId::of(&file).ok()?, file.metadata().ok()?);
        let (time, part) = sys::touched(&m);
        Some(digest(&(id.dev, id.ino, m.len(), time, part)))
    }

    /// Not being able to write only makes the next search slower.
    fn add(&mut self, new: Vec<u64>) {
        /// More than a home folder has programs.
        const MOST: usize = 1_000_000;
        if new.is_empty() {
            return;
        }
        if self.marks.len() + new.len() > MOST {
            self.marks.clear();
        }
        self.marks.extend(new);
        let text: String = std::iter::once(&self.edition).chain(&self.marks).map(|m| format!("{m:x}\n")).collect();
        let folder = self.file.parent().map_or(Ok(()), std::fs::create_dir_all);
        let _ = folder.and_then(|()| std::fs::write(&self.file, text));
    }
}

/// Whether a file begins like something that runs. Opening a file takes much longer than listing it, so only
/// those are opened that are marked as runnable or whose name leaves it open.
fn runs(file: &Path, marked: bool) -> bool {
    let ending = file.extension().and_then(|e| e.to_str());
    if ending.is_some_and(is_script) {
        return true;
    }
    if !marked && !ending.is_none_or(is_program) {
        return false;
    }
    let mut beginning = [0; 8];
    let read = std::fs::File::open(file).and_then(|mut f| f.read(&mut beginning));
    read.is_ok_and(|n| beginning.get(..n).is_some_and(can_run))
}

/// Whether it holds other files, as its name says.
fn wrapped(file: &Path) -> Option<Wrapped> {
    file.extension().and_then(|e| e.to_str()).and_then(Wrapped::of)
}

struct Search<'a> {
    home: &'a Path,
    look: Look,
    progress: &'a Progress,
    /// Folders of the person that macOS kept shut.
    blocked: Mutex<Vec<PathBuf>>,
}

impl Search<'_> {
    /// Whether a file holds others that are to be looked at.
    fn opens(&self, file: &Path, len: u64) -> bool {
        match wrapped(file) {
            Some(Wrapped::Archive) => self.look.archives && len <= LARGEST_ARCHIVE,
            Some(Wrapped::Image) => self.look.images,
            None => false,
        }
    }

    fn is_cloud(&self, folder: &Path) -> bool {
        folder.strip_prefix(self.home).is_ok_and(|f| f == Path::new("Library/Mobile Documents") || f == Path::new("Library/CloudStorage"))
    }

    /// Everything that can run in a folder and in the folders in it, down to `deeper` below it.
    fn files(&self, folder: &Path, deeper: usize) -> Vec<PathBuf> {
        if self.progress.is_stopped() || folder.to_str().is_some_and(is_sealed) || (!self.look.clouds && self.is_cloud(folder)) {
            return Vec::new();
        }
        let (mut files, mut folders) = (Vec::new(), Vec::new());
        let listed = list_dir(folder, |e| match e.kind {
            Kind::File if e.len >= SMALLEST => files.push((folder.join(e.name), e.runs, e.len)),
            // What is in the Trash is on its way out.
            Kind::Dir if !e.is_mount && e.name != ".Trash" => folders.push(folder.join(e.name)),
            _ => {}
        });
        if listed.is_err_and(|e| e.kind() == ErrorKind::PermissionDenied) && folder.starts_with(self.home) {
            self.blocked.lock().unwrap_or_else(PoisonError::into_inner).push(folder.to_path_buf());
        }
        let mut files: Vec<PathBuf> =
            files.into_iter().filter(|(f, marked, len)| self.opens(f, *len) || (*len <= LARGEST && runs(f, *marked))).map(|f| f.0).collect();
        if deeper > 0 {
            files.par_extend(folders.into_par_iter().flat_map_iter(|f| self.files(&f, deeper - 1)));
        }
        files
    }
}

/// Where programs wait to be opened, or are loaded by others, below the home folder and below `/`.
const LIKELY: &[&str] = &[
    "Library/LaunchAgents",
    "Library/LaunchDaemons",
    "Library/StartupItems",
    "Library/PrivilegedHelperTools",
    "Library/ScriptingAdditions",
    "Library/Scripts",
    "Library/Services",
    "Library/Input Methods",
    "Library/Internet Plug-Ins",
    "Library/PreferencePanes",
    "Library/QuickLook",
    "Library/Screen Savers",
    "Library/Spotlight",
];

/// The folders to go through, and how deep.
fn folders(places: &Places, look: Look) -> Vec<(PathBuf, usize)> {
    let home = &places.home;
    let mut all: Vec<PathBuf> = Vec::new();
    if look.depth == Depth::Deep {
        all.push(home.clone());
        all.extend(places.app_folders());
        if places.is_real() {
            all.extend(["/Library", "/Users/Shared", "/usr/local", "/opt", "/private/tmp"].map(PathBuf::from));
        }
    } else {
        let incoming = look.depth == Depth::Balanced;
        all.extend(["Downloads", "Desktop"].iter().filter(|_| incoming).chain(LIKELY).map(|f| home.join(f)));
        all.extend(apps::app_paths(places).into_iter().map(|(app, _)| app.join("Contents/MacOS")));
        if places.is_real() {
            all.extend(LIKELY.iter().map(|f| Path::new("/").join(f)));
            all.extend(["/Users/Shared", "/private/tmp"].into_iter().filter(|_| incoming).map(PathBuf::from));
        }
    }
    if look.mail {
        all.extend(["Library/Mail", "Library/Mail Downloads", "Library/Containers/com.apple.mail/Data/Library/Mail Downloads"].map(|f| home.join(f)));
    }
    if look.disks && places.is_real() {
        all.extend(opened(Path::new("/Volumes")).filter(|p| !p.is_symlink() && is_local_disk(p)));
    }
    // A link leads somewhere else, and what lies in another one of these would be gone through twice.
    all.retain(|f| crate::sys::real(f).is_ok_and(|real| real == *f));
    all.sort();
    all.dedup_by(|inner, outer| inner.starts_with(outer));
    // What works in the temporary folder puts itself at the top. Below are other people's builds and unpacked files.
    let deeper = |f: &PathBuf| if f == Path::new("/private/tmp") && look.depth != Depth::Deep { 1 } else { usize::MAX };
    all.into_iter().map(|f| (deeper(&f), f)).map(|(deeper, f)| (f, deeper)).collect()
}

/// The programs of running processes.
#[cfg(not(target_os = "macos"))]
fn running() -> Vec<(u32, PathBuf)> {
    sys::processes().into_iter().filter_map(|(process, _)| Some((process, sys::program_of(process)?))).collect()
}

/// The programs of running processes.
#[cfg(target_os = "macos")]
fn running() -> Vec<(u32, PathBuf)> {
    let text = ask("/bin/ps", &["-axo", "pid=,comm="]).unwrap_or_default().1;
    let read = |line: &str| {
        let (process, program) = line.trim().split_once(char::is_whitespace)?;
        Some((process.parse().ok()?, PathBuf::from(program.trim())))
    };
    text.lines().filter_map(read).filter(|(_, p)| p.is_absolute()).collect()
}

/// What starts by itself: for the person, and, on their own Mac, for everyone.
fn recipes(places: &Places) -> [Vec<(PathBuf, Recipe)>; 2] {
    let everyone = if places.is_real() { ["/Library/LaunchAgents", "/Library/LaunchDaemons"].as_slice() } else { &[] };
    [all_recipes(&places.home.join("Library/LaunchAgents")), everyone.iter().flat_map(|f| all_recipes(Path::new(f))).collect()]
}

/// Where files come in from outside, or start by themselves.
pub(crate) fn arrivals(places: &Places) -> Vec<PathBuf> {
    let own = ["Downloads", "Desktop", "Library/LaunchAgents"].map(|f| places.home.join(f));
    let shared = ["/Library/LaunchAgents", "/Library/LaunchDaemons", "/Users/Shared"].map(PathBuf::from);
    own.into_iter().chain(places.app_folders()).chain(shared.into_iter().filter(|_| places.is_real())).collect()
}

/// What can run of these files, and in these folders. Archives count; images stay shut, since nobody asked.
pub(crate) fn inside(paths: &[PathBuf], places: &Places, progress: &Progress) -> Vec<PathBuf> {
    let look = Look { archives: true, ..Look::default() };
    let search = Search { home: &places.home, look, progress, blocked: Mutex::default() };
    let files = |path: &PathBuf| match path.symlink_metadata() {
        Ok(m) if m.is_dir() => search.files(path, usize::MAX),
        Ok(m) if m.is_file() && m.len() >= SMALLEST && search.opens(path, m.len()) => vec![path.clone()],
        // Whether it is marked as runnable is up to the first bytes.
        Ok(m) if m.is_file() && (SMALLEST..=LARGEST).contains(&m.len()) && runs(path, sys::is_marked_to_run(&m)) => vec![path.clone()],
        _ => Vec::new(),
    };
    paths.iter().flat_map(files).collect()
}

/// A quick look by two threads, so that whoever works on the Mac doesn't notice.
pub(crate) fn patrol(places: &Places, rules: &Rules) -> Vec<(PathBuf, String)> {
    let look = || {
        let progress = Progress::default();
        let quick = Look { depth: Depth::Quick, clouds: true, ..Look::default() };
        compare(&gather(places, quick, &progress).0, rules, &places.home, &progress, || {})
    };
    rayon::ThreadPoolBuilder::new().num_threads(2).build().map(|few| few.install(look)).unwrap_or_default()
}

/// Every file to compare, and the folders that stayed shut.
pub(crate) fn gather(places: &Places, look: Look, progress: &Progress) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let search = Search { home: &places.home, look, progress, blocked: Mutex::default() };
    let mut files: BTreeSet<PathBuf> = folders(places, look).into_par_iter().flat_map_iter(|(f, deeper)| search.files(&f, deeper)).collect();
    // Whatever runs now or by itself, wherever it lies.
    let [own, everyones] = recipes(places);
    let named = own.into_iter().chain(everyones).flat_map(|(file, r)| r.words.into_iter().map(PathBuf::from).chain([file]));
    let now = if places.is_real() { running() } else { Vec::new() };
    let fits = |p: &PathBuf| p.metadata().is_ok_and(|m| m.is_file() && (SMALLEST..=LARGEST).contains(&m.len())) && !p.to_str().is_some_and(is_sealed);
    files.extend(named.chain(now.into_iter().map(|r| r.1)).filter(|p| p.is_absolute() && fits(p)));
    (files.into_iter().collect(), search.blocked.into_inner().unwrap_or_else(PoisonError::into_inner))
}

/// Its length and when its content last changed.
fn length(file: &Path) -> Option<(u64, Option<std::time::SystemTime>)> {
    file.metadata().ok().map(|m| (m.len(), m.modified().ok()))
}

/// Compares the files with the rules: the ones that are malware, and what it is called.
pub(crate) fn compare(files: &[PathBuf], rules: &Rules, home: &Path, progress: &Progress, done: impl Fn() + Sync) -> Vec<(PathBuf, String)> {
    let mut known = Known::load(home, rules.edition);
    let name = |file: &PathBuf| match wrapped(file) {
        Some(Wrapped::Archive) => in_archive(file, progress, |bytes| rules.name_of(bytes)),
        Some(Wrapped::Image) => in_image(file, progress, |place| {
            let search = Search { home, look: Look::default(), progress, blocked: Mutex::default() };
            // An image is packed: it is listed and read much faster by one thread in order than by many here and there.
            // The comparing goes on side by side.
            let alone = rayon::ThreadPoolBuilder::new().num_threads(1).build().ok()?;
            let mut inside = alone.install(|| search.files(place, usize::MAX));
            inside.sort_unstable();
            let read = inside.into_iter().take_while(|_| !progress.is_stopped()).filter_map(|f| std::fs::read(f).ok());
            read.par_bridge().find_map_any(|bytes| rules.name_of(&bytes))
        }),
        None => rules.name(file),
    };
    let look = |file: &PathBuf| {
        progress.look_at(&file.to_string_lossy());
        let before = length(file);
        let mark = Known::mark(file).filter(|_| !progress.is_stopped());
        let new = mark.filter(|m| !known.marks.contains(m));
        let name = new.map(|_| name(file));
        done();
        match name? {
            // macOS notes at an image that it was opened, so that has a new mark by now.
            Ok(None) if wrapped(file) == Some(Wrapped::Image) => Some(Seen::Harmless(Known::mark(file).filter(|_| length(file) == before)?)),
            Ok(None) => new.map(Seen::Harmless),
            Ok(Some(name)) => Some(Seen::Threat(file.clone(), name)),
            Err(()) => None,
        }
    };
    let (mut harmless, mut threats) = (Vec::new(), Vec::new());
    let (images, files): (Vec<&PathBuf>, Vec<&PathBuf>) = files.iter().partition(|f| wrapped(f) == Some(Wrapped::Image));
    let mut all: Vec<Seen> = files.into_par_iter().filter_map(look).collect();
    all.extend(a_few_at_once(images, look));
    for seen in all {
        match seen {
            Seen::Harmless(mark) => harmless.push(mark),
            Seen::Threat(file, name) => threats.push((file, name)),
        }
    }
    known.add(harmless);
    threats
}

/// Opening an image is mostly waiting for macOS, so a few are open at the same time. The waiting is done by threads of
/// their own: the ones that compare must not wait for each other.
fn a_few_at_once<T: Send, R: Send>(things: Vec<T>, work: impl Fn(T) -> Option<R> + Sync) -> Vec<R> {
    const AT_ONCE: usize = 3;
    if rayon::current_num_threads() < AT_ONCE {
        return things.into_iter().filter_map(work).collect();
    }
    let queue = Mutex::new(things.into_iter());
    let next = || queue.lock().unwrap_or_else(PoisonError::into_inner).next();
    std::thread::scope(|s| {
        let workers = [(); AT_ONCE].map(|()| s.spawn(|| std::iter::from_fn(next).filter_map(&work).collect::<Vec<_>>()));
        workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
    })
}

enum Seen {
    Harmless(u64),
    Threat(PathBuf, String),
}

/// What has to go so that a file is gone: the whole app it belongs to, or the file itself.
fn whole(file: &Path) -> &Path {
    let is_app = |p: &&Path| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("app"));
    file.ancestors().filter(is_app).last().unwrap_or(file)
}

fn piece(path: &Path, walker: &Walker) -> Option<(Piece, crate::Usage)> {
    let usage = usage(path, &path.symlink_metadata().ok()?, walker);
    let piece = Piece { path: path.to_path_buf(), root: path.parent()?.to_path_buf(), id: FileId::of(path).ok()?, bytes: usage.bytes, holds: Holds::Data };
    Some((piece, usage))
}

/// One item for each threat, with what starts it. `altered` are apps that somebody changed, and who signed them since:
/// nobody knows anything bad of them, so a person has to choose them.
pub(crate) fn items(hits: Vec<(PathBuf, String)>, altered: Vec<(PathBuf, String)>, places: &Places, machine: &Machine, walker: &Walker) -> Vec<Item> {
    let mut threats: BTreeMap<PathBuf, (String, bool)> = BTreeMap::new();
    for (file, name) in hits {
        threats.entry(whole(&file).to_path_buf()).or_insert((name, false));
    }
    for (app, by) in altered {
        threats.entry(app).or_insert((by, true));
    }
    let [own, everyones] = if threats.is_empty() { Default::default() } else { recipes(places) };
    let item = |(path, (name, altered)): (&PathBuf, &(String, bool))| {
        let starts = |(file, recipe): &&(PathBuf, Recipe)| file == path || recipe.words.iter().any(|w| Path::new(w).starts_with(path));
        let agents: Vec<_> = own.iter().filter(starts).collect();
        let (Piece { root, id, .. }, mut sum) = piece(path, walker)?;
        // A file that starts it may be a threat of its own.
        let with: Vec<_> = agents.iter().filter(|(file, _)| !threats.contains_key(file)).filter_map(|(file, _)| piece(file, walker)).collect();
        sum = with.iter().fold(sum, |sum, (_, u)| sum.merge(*u));
        let agents = agents.iter().map(|(_, r)| r.label.clone()).filter(|_| places.is_real()).collect();
        let about = About::Threat { name: name.clone(), agents, altered: *altered };
        Some(Item {
            path: path.clone(),
            root,
            label: path.file_name()?.to_string_lossy().into_owned(),
            category: Category::Threats,
            safety: if *altered { Safety::Review } else { Safety::Safe },
            in_use: machine.uses(path),
            usage: sum,
            id,
            kept: None,
            last_used: None,
            picture: None,
            parts: Some(Box::new(Parts {
                with: with.into_iter().map(|w| w.0).collect(),
                shared: everyones.iter().filter(starts).filter_map(|(file, _)| Some(piece(file, walker)?.0)).collect(),
                guarded: !can_move(path),
                about: Some(about),
                ..Parts::default()
            })),
        })
    };
    threats.iter().filter_map(item).collect()
}

/// Ends a threat before it goes: macOS no longer starts it, and what runs of it is closed.
pub(crate) fn stop(item: &Item) {
    if let Some(About::Threat { agents, .. }) = item.parts.as_ref().and_then(|p| p.about.as_ref()) {
        for label in agents {
            // It may not be loaded.
            let _ = ask("/bin/launchctl", &["bootout", &format!("gui/{}/{label}", user())]);
        }
    }
    for by_force in [false, true] {
        let left: Vec<u32> = running().into_iter().filter(|(id, p)| p.starts_with(&item.path) && *id != std::process::id()).map(|r| r.0).collect();
        if left.is_empty() {
            return;
        }
        // Each was just seen to run a program of the threat.
        for process in left {
            sys::end(process, by_force);
        }
        std::thread::sleep(Duration::from_millis(400));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cleanup::{Outcome, clean};
    use std::fs;

    /// Stands in for the rules of macOS, so that no test needs real malware.
    pub(crate) const MADE_UP: &str = r#"
        rule XProtect_Test_Harmless { meta: description = "TEST.HARMLESS" strings: $a = "made-up threat for a test" condition: $a }"#;

    struct Home(Places, #[allow(dead_code)] tempfile::TempDir);

    impl Home {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            Self(Places::of(crate::sys::real(dir.path()).unwrap()), dir)
        }
        fn put(&self, file: &str, body: &str) -> PathBuf {
            let path = self.0.home.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, body).unwrap();
            path
        }
        fn threats(&self, look: Look) -> Vec<Item> {
            let (rules, walker) = (Rules::from_text(MADE_UP).unwrap(), Walker::default());
            let (files, _) = gather(&self.0, look, &walker.progress);
            items(compare(&files, &rules, &self.0.home, &walker.progress, || {}), Vec::new(), &self.0, &Machine::default(), &walker)
        }
    }

    pub(crate) const BAD: &str = "#!/bin/sh\necho made-up threat for a test\n";

    #[cfg(target_os = "macos")]
    #[test]
    fn finds_threats_that_are_packed() {
        let home = Home::new();
        let run = |program: &str, args: &[&str]| {
            let done = std::process::Command::new(program).args(args).current_dir(home.0.home.join("Downloads")).output().unwrap();
            assert!(done.status.success(), "{args:?}");
        };
        home.put("Downloads/in/fine.sh", "#!/bin/sh\necho hello there\n");
        run("/usr/bin/zip", &["-qr", "fine.zip", "in"]);
        home.put("Downloads/in/bad.sh", BAD);
        run("/usr/bin/zip", &["-qr", "bad.zip", "in"]);
        crate::images::make(&home.0.home.join("Downloads"), &["-fs", "HFS+", "-volname", "Bad", "-srcfolder", "in", "bad.dmg"]);
        fs::remove_dir_all(home.0.home.join("Downloads/in")).unwrap();

        let names = |look: Look| home.threats(look).iter().map(|i| i.label.clone()).collect::<Vec<_>>();
        assert!(names(Look::default()).is_empty());
        assert_eq!(names(Look { archives: true, ..Look::default() }), ["bad.zip"]);
        assert_eq!(names(Look { images: true, ..Look::default() }), ["bad.dmg"]);
        // A quick search doesn't look at downloads, and what was harmless isn't opened again.
        assert!(names(Look { archives: true, images: true, depth: Depth::Quick, ..Look::default() }).is_empty());
        let known = fs::read_to_string(crate::sys::own_folder(&home.0.home).join("harmless.txt")).unwrap();
        assert_eq!(known.lines().count(), 2, "the edition of the rules and one harmless archive");
        // The same for an image, although macOS leaves a note at it.
        crate::images::make(&home.0.home.join("Downloads"), &["-size", "1m", "-fs", "HFS+", "-volname", "Fine", "fine.dmg"]);
        let looks = |images| {
            names(Look { images, ..Look::default() });
            Known::load(&home.0.home, Rules::from_text(MADE_UP).unwrap().edition).marks
        };
        let (first, image) = (looks(true), home.0.home.join("Downloads/fine.dmg"));
        assert!(first.contains(&Known::mark(&image).unwrap()));
        let new = inside(&[home.0.home.join("Downloads/bad.zip"), home.0.home.join("Downloads/bad.dmg")], &home.0, &Progress::default());
        assert_eq!(new, [home.0.home.join("Downloads/bad.zip")], "images aren't opened behind anybody's back");
    }

    #[test]
    fn finds_threats_and_what_starts_them() {
        let home = Home::new();
        home.put("Downloads/fine.sh", "#!/bin/sh\necho hello there\n");
        home.put("Downloads/letter.txt", "A letter about the made-up threat for a test");
        home.put("Downloads/deep/in/there/run", BAD);
        home.put("Applications/Bad.app/Contents/MacOS/Bad", BAD);
        home.put("Applications/Bad.app/Contents/Helpers/Helper.app/Contents/MacOS/Helper", BAD);
        let agent = |name: &str, program: &str| {
            let program = home.0.home.join(program);
            let text = format!(
                "<plist version=\"1.0\"><dict><key>Label</key><string>{name}</string><key>Program</key><string>{}</string></dict></plist>",
                program.display()
            );
            home.put(&format!("Library/LaunchAgents/{name}.plist"), &text)
        };
        // Malware likes to look like a part of macOS.
        let starter = agent("com.apple.made-up", "Applications/Bad.app/Contents/MacOS/Bad");
        agent("org.example.other", "Applications/Other.app/Contents/MacOS/Other");
        home.put("Documents/hidden/tool", BAD);
        home.put("Library/Mail/V10/x/Attachments/1/invoice.command", BAD);
        home.put(".Trash/old.sh", BAD);

        let names = |items: &[Item]| items.iter().map(|i| i.label.clone()).collect::<Vec<_>>();
        let quick = home.threats(Look::default());
        assert_eq!(names(&quick), ["Bad.app", "run"]);
        assert!(quick.iter().all(Item::selected_by_default));
        let parts = quick[0].parts.as_ref().unwrap();
        assert_eq!(parts.with.iter().map(|p| &p.path).collect::<Vec<_>>(), [&starter]);
        // Nothing of a made-up home is known to macOS, so there is nothing to stop.
        assert_eq!(parts.about, Some(About::Threat { name: "TEST.HARMLESS".into(), agents: Vec::new(), altered: false }));
        assert_eq!(names(&home.threats(Look { mail: true, ..Look::default() })), ["Bad.app", "run", "invoice.command"]);
        assert_eq!(names(&home.threats(Look { depth: Depth::Deep, ..Look::default() })), ["Bad.app", "tool", "run", "invoice.command"]);
        home.put("Library/Mobile Documents/com~apple~CloudDocs/cloudy.sh", BAD);
        let deep = |clouds| names(&home.threats(Look { depth: Depth::Deep, clouds, ..Look::default() }));
        assert!(!deep(false).contains(&"cloudy.sh".to_owned()) && deep(true).contains(&"cloudy.sh".to_owned()));
    }

    #[test]
    fn a_program_that_starts_by_itself_is_found_anywhere() {
        let home = Home::new();
        let program = home.put(".cache-x/y/z", BAD);
        let text = format!(
            "<plist version=\"1.0\"><dict><key>Label</key><string>a.b.c</string><key>ProgramArguments</key><array><string>/bin/sh</string><string>{}</string></array></dict></plist>",
            program.display()
        );
        home.put("Library/LaunchAgents/a.b.c.plist", &text);
        assert_eq!(home.threats(Look::default()).iter().map(|i| &i.path).collect::<Vec<_>>(), [&program]);
    }

    #[test]
    fn harmless_files_are_looked_at_once() {
        let home = Home::new();
        let file = home.put("Downloads/tool.sh", "#!/bin/sh\necho one thing or another\n");
        let rules = |text: &str| Rules::from_text(text).unwrap();
        let search = |rules: &Rules| compare(std::slice::from_ref(&file), rules, &home.0.home, &Progress::default(), || {}).len();
        let (first, other) = (rules(MADE_UP), rules("rule Other { strings: $a = \"one thing\" condition: $a }"));
        assert_eq!((search(&first), Known::load(&home.0.home, first.edition).marks.len()), (0, 1));
        // New rules look at everything again, and a threat isn't remembered as harmless.
        assert_eq!((search(&other), search(&other), Known::load(&home.0.home, other.edition).marks.len()), (1, 1, 0));
        assert_eq!(search(&first), 0);
        fs::write(&file, BAD).unwrap();
        assert_eq!(search(&first), 1, "it was changed");
    }

    /// The program of the next test. It does nothing for a while.
    #[test]
    #[ignore = "only runs as a stand-in for a threat"]
    fn stand_in() {
        std::thread::sleep(Duration::from_secs(20));
    }

    #[test]
    fn a_running_threat_is_stopped() {
        let home = Home::new();
        let program = home.0.home.join("Downloads/stand-in");
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
        let mut child = std::process::Command::new(&program)
            .args(["--ignored", "--exact", "threats::tests::stand_in"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let walker = Walker::default();
        let item = items(vec![(program.clone(), "X".into())], Vec::new(), &home.0, &Machine::default(), &walker).remove(0);
        stop(&item);
        assert!(child.try_wait().unwrap().is_some(), "still running");
    }

    /// An app that somebody changed isn't known to be bad, so only a person chooses it.
    #[test]
    fn an_altered_app_is_shown_but_not_chosen() {
        let home = tempfile::tempdir().unwrap();
        let places = Places::of(crate::sys::real(home.path()).unwrap());
        let [paint, bad] = ["Paint.app", "Bad.app"].map(|name| places.home.join("Applications").join(name));
        for app in [&paint, &bad] {
            std::fs::create_dir_all(app.join("Contents")).unwrap();
            std::fs::write(app.join("Contents/run"), "x").unwrap();
        }
        let altered = [&paint, &bad].map(|app| (app.clone(), "Somebody".to_owned())).to_vec();
        // Known malware stays what it is.
        let found = items(vec![(bad.join("Contents/run"), "X".into())], altered, &places, &Machine::default(), &Walker::default());
        let rows: Vec<_> = found.iter().map(|i| (i.label.as_str(), i.selected_by_default(), i.removable())).collect();
        assert_eq!(rows, [("Bad.app", true, true), ("Paint.app", false, true)]);
    }

    #[test]
    fn a_changed_threat_stays() {
        let home = Home::new();
        let bad = home.put("Downloads/bad.sh", BAD);
        let found = home.threats(Look::default());
        fs::rename(&bad, home.0.home.join("Downloads/other")).unwrap();
        fs::write(&bad, "something else").unwrap();
        let Outcome { moved, failed, .. } = clean(found, &Machine::default(), "", &Progress::default());
        assert!(moved.is_empty() && failed.len() == 1 && bad.exists());
    }

    /// They change with every update, so this says early when they can no longer be read.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_rules_of_this_mac_can_be_read() {
        let rules = Rules::of_macos().unwrap();
        assert!(rules.scanner.rules().count() > 100);
        assert_eq!(rules.name(Path::new("/bin/ls")), Ok(None));
    }
}
