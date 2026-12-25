//! Module 7, Cloud: large files in the cloud drives of this Mac, and copies of them that also take room here. macOS
//! shows every drive as a folder and answers the same questions about all of them, so nobody has to sign in anywhere
//! and no file is opened. Scanning never changes a file.
use crate::apps::Parts;
use crate::cleanup::{Item, Report};
use crate::machine::{Machine, Places};
use crate::progress::Progress;
use crate::protection::About;
use crate::remove::FileId;
use crate::walk::{Kind, Usage, Walker, list_dir, with_cloud};
use cleancraft_core::clutter::is_closed;
use cleancraft_core::drives::{LARGE, OLD, SMALLEST, is_pin, is_trash, service};
use cleancraft_core::{Category, Safety};
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::{
    NSNumber, NSString, NSURL, NSURLIsUbiquitousItemKey, NSURLResourceKey, NSURLUbiquitousItemHasUnresolvedConflictsKey, NSURLUbiquitousItemIsSharedKey,
    NSURLUbiquitousItemIsUploadedKey, NSURLUbiquitousItemIsUploadingKey,
};
use rayon::prelude::*;
use std::ffi::CString;
use std::io::ErrorKind;
use std::os::macos::fs::MetadataExt;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Where macOS keeps iCloud Drive and what apps store in iCloud.
const ICLOUD: &str = "Library/Mobile Documents";
const ICLOUD_DRIVE: &str = "com~apple~CloudDocs";
/// How long a scan asks a cloud for folders nobody opened yet. macOS remembers the answers, so the next scan goes on
/// where this one ended.
const PATIENCE: Duration = Duration::from_secs(45);
/// Folders asked for at the same time.
const QUESTIONS: usize = 8;

/// A cloud drive that is set up on this Mac.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    /// Of the service.
    pub name: String,
    /// Empty when its folder doesn't say.
    pub account: String,
    pub folder: PathBuf,
    /// Its own Trash, from which its files can be put back. Without one nothing is removed from it.
    trash: bool,
}

/// What a scan saw of a drive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cloud {
    pub files: u64,
    /// The length of all of them, and what they take of this Mac's disk.
    pub bytes: u64,
    pub here: u64,
    /// Folders this Mac knows only the names of.
    pub unseen: usize,
}

/// What macOS says about a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct State {
    pub in_cloud: bool,
    /// The cloud has it as it is here.
    pub safe: bool,
    pub shared: bool,
}

/// The names of the notes macOS and apps attached to a file.
fn marks(path: &Path) -> Vec<String> {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else { return Vec::new() };
    // SAFETY: `path` is a NUL-terminated string; without room for an answer only its length is told.
    let len = unsafe { libc::listxattr(path.as_ptr(), std::ptr::null_mut(), 0, libc::XATTR_NOFOLLOW) };
    let mut names = vec![0_u8; usize::try_from(len).unwrap_or(0)];
    // SAFETY: `names` has as many writable bytes as the call is told.
    let len = unsafe { libc::listxattr(path.as_ptr(), names.as_mut_ptr().cast(), names.len(), libc::XATTR_NOFOLLOW) };
    names.truncate(usize::try_from(len).unwrap_or(0));
    names.split(|b| *b == 0).filter(|n| !n.is_empty()).map(|n| String::from_utf8_lossy(n).into_owned()).collect()
}

/// When a person last opened it, as macOS notes it on the file itself, in Unix seconds.
fn opened(path: &Path) -> Option<i64> {
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut time = [0_u8; 16];
    // SAFETY: both strings end in NUL and `time` has as many writable bytes as the call is told.
    let len = unsafe { libc::getxattr(path.as_ptr(), c"com.apple.lastuseddate#PS".as_ptr(), time.as_mut_ptr().cast(), time.len(), 0, libc::XATTR_NOFOLLOW) };
    let seconds = time.first_chunk().map(|s| i64::from_le_bytes(*s));
    seconds.filter(|_| len == 16)
}

/// Whether only its name and size are on this Mac.
pub(crate) fn is_online_only(path: &Path) -> bool {
    /// `SF_DATALESS`.
    const DATALESS: u32 = 0x4000_0000;
    path.symlink_metadata().is_ok_and(|m| m.st_flags() & DATALESS != 0)
}

/// Whether somebody wants to always keep it here, or a folder it lies in, up to `root`.
pub(crate) fn is_pinned(path: &Path, root: &Path) -> bool {
    path.ancestors().take_while(|p| p.starts_with(root)).any(|p| marks(p).iter().any(|m| is_pin(m)))
}

pub(crate) fn state(path: &Path) -> State {
    let Some(path) = path.to_str() else { return State::default() };
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        let says = |key: &NSURLResourceKey| {
            let mut value = None;
            // SAFETY: macOS puts an object or nothing there; that it is a number is checked below.
            let answered = unsafe { url.getResourceValue_forKey_error(&mut value, key) }.is_ok();
            let number = value.filter(|_| answered).and_then(|v| Retained::downcast::<NSNumber>(v).ok());
            number.is_some_and(|n| n.boolValue())
        };
        // SAFETY: the names of these questions are constants of Foundation.
        let (in_cloud, uploaded, uploading, torn, shared) = unsafe {
            (
                says(NSURLIsUbiquitousItemKey),
                says(NSURLUbiquitousItemIsUploadedKey),
                says(NSURLUbiquitousItemIsUploadingKey),
                says(NSURLUbiquitousItemHasUnresolvedConflictsKey),
                says(NSURLUbiquitousItemIsSharedKey),
            )
        };
        State { in_cloud, safe: in_cloud && uploaded && !uploading && !torn, shared }
    })
}

/// The folders in a folder, by name.
fn folders(path: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let _ = list_dir(path, |e| {
        if let (Kind::Dir, Some(name)) = (e.kind, e.name.to_str()) {
            found.push(name.to_owned());
        }
    });
    found.sort();
    found
}

pub(crate) fn drives(home: &Path) -> Vec<Drive> {
    let has_trash = |folder: PathBuf| marks(&folder.join(".Trash")).iter().any(|m| is_trash(m));
    let icloud = home.join(ICLOUD).join(ICLOUD_DRIVE);
    let icloud = icloud.is_dir().then(|| Drive { name: "iCloud Drive".into(), account: String::new(), folder: icloud, trash: has_trash(home.join(ICLOUD)) });
    let storage = home.join("Library/CloudStorage");
    let others = folders(&storage).into_iter().filter(|f| !f.starts_with('.')).map(|f| {
        let (name, account) = service(&f);
        let folder = storage.join(&f);
        Drive { name: name.to_owned(), account: account.to_owned(), trash: has_trash(folder.clone()), folder }
    });
    icloud.into_iter().chain(others).collect()
}

/// The cloud drives of this Mac, iCloud first.
pub fn find(places: &Places) -> Vec<Drive> {
    drives(&places.home)
}

impl Drive {
    /// Where its files are. What apps store in iCloud is in a folder for each of them, but only the part that Finder
    /// shows is a person's own. The Desktop and Documents can be in iCloud too.
    fn places(&self, home: &Path) -> Vec<PathBuf> {
        let mobile = home.join(ICLOUD);
        if !self.folder.starts_with(&mobile) {
            return vec![self.folder.clone()];
        }
        let apps = folders(&mobile).into_iter().filter(|f| f != ICLOUD_DRIVE && !f.starts_with('.')).map(|f| mobile.join(f).join("Documents"));
        let own = ["Desktop", "Documents"].map(|f| home.join(f)).into_iter().filter(|f| state(f).in_cloud);
        let real = |f: &PathBuf| f.symlink_metadata().is_ok_and(|m| m.is_dir());
        std::iter::once(self.folder.clone()).chain(apps.chain(own).filter(real)).collect()
    }
}

/// A file worth a look.
#[derive(Debug, PartialEq, Eq)]
struct File {
    path: PathBuf,
    /// Which of the drive's places it is in.
    root: PathBuf,
    len: u64,
    /// What it takes of this Mac's disk.
    room: u64,
    online_only: bool,
    changed: i64,
}

#[derive(Default)]
struct Seen {
    files: Vec<File>,
    /// Folders this Mac knows only the names of, and the place each is in.
    unseen: Vec<Folder>,
    blocked: Vec<PathBuf>,
    cloud: Cloud,
}

type Folder = (PathBuf, PathBuf);

impl Seen {
    fn merge(mut self, mut other: Self) -> Self {
        self.files.append(&mut other.files);
        self.unseen.append(&mut other.unseen);
        self.blocked.append(&mut other.blocked);
        let (a, b) = (self.cloud, other.cloud);
        self.cloud = Cloud { files: a.files + b.files, bytes: a.bytes + b.bytes, here: a.here + b.here, unseen: 0 };
        self
    }
}

/// What lies directly in a folder, and the folders in it that this Mac knows.
fn look((folder, root): &Folder) -> (Seen, Vec<Folder>) {
    let (mut seen, mut next) = (Seen::default(), Vec::new());
    let listed = list_dir(folder, |e| {
        let Some(name) = e.name.to_str().filter(|n| !n.starts_with('.')) else { return };
        match e.kind {
            Kind::Dir if e.is_mount || is_closed(name) => {}
            Kind::Dir if e.online_only => seen.unseen.push((folder.join(name), root.clone())),
            Kind::Dir => next.push((folder.join(name), root.clone())),
            Kind::File => {
                seen.cloud.files += 1;
                seen.cloud.bytes += e.len;
                seen.cloud.here += e.allocated;
                let (locked, shared) = (e.held && !e.online_only, e.shares_room());
                if !locked && (e.len >= LARGE || (e.allocated >= SMALLEST && !shared)) {
                    let file =
                        File { path: folder.join(name), root: root.clone(), len: e.len, room: e.allocated, online_only: e.online_only, changed: e.modified };
                    seen.files.push(file);
                }
            }
            Kind::Symlink | Kind::Other => {}
        }
    });
    match listed {
        Err(e) if e.kind() == ErrorKind::PermissionDenied => seen.blocked.push(folder.clone()),
        // The cloud didn't answer.
        Err(_) => seen.unseen.push((folder.clone(), root.clone())),
        Ok(_) => {}
    }
    (seen, next)
}

/// Everything this Mac knows of a folder without asking the cloud.
fn gather(folder: &Folder, progress: &Progress) -> Seen {
    if progress.is_stopped() {
        return Seen::default();
    }
    let (seen, next) = look(folder);
    next.par_iter().map(|f| gather(f, progress)).reduce(Seen::default, Seen::merge).merge(seen)
}

/// The questions to a cloud, and its answers so far.
#[derive(Default)]
struct Talk {
    waiting: Vec<Folder>,
    asked: Vec<Folder>,
    seen: Seen,
    over: bool,
}

type Shared = Arc<(Mutex<Talk>, Condvar)>;

fn lock(talk: &Shared) -> MutexGuard<'_, Talk> {
    talk.0.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Asks for one folder after the other until there are none left or nobody waits for the answers any more.
fn question(talk: &Shared) {
    let mut now = lock(talk);
    while !now.over && !(now.waiting.is_empty() && now.asked.is_empty()) {
        let Some(folder) = now.waiting.pop() else {
            now = talk.1.wait(now).unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        now.asked.push(folder.clone());
        drop(now);
        // Only the names and sizes come; files stay where they are.
        let (mut seen, next) = with_cloud(|| look(&folder));
        now = lock(talk);
        now.asked.retain(|f| *f != folder);
        // A folder that gave no answer isn't asked for again.
        let (silent, unseen): (Vec<_>, Vec<_>) = std::mem::take(&mut seen.unseen).into_iter().partition(|f| *f == folder);
        seen.unseen = silent;
        now.waiting.extend(next.into_iter().chain(unseen));
        now.seen = std::mem::take(&mut now.seen).merge(seen);
        talk.1.notify_all();
    }
}

/// What is in folders nobody opened on this Mac yet. macOS gets their lists from the cloud, as when Finder opens them.
/// A cloud that takes too long keeps nobody waiting: what it hasn't told by then stays unseen.
fn ask(folders: Vec<Folder>, patience: Duration, progress: &Progress) -> Seen {
    let end = Instant::now() + patience;
    let talk: Shared = Arc::default();
    lock(&talk).waiting = folders;
    for _ in 0..QUESTIONS {
        let talk = Arc::clone(&talk);
        std::thread::spawn(move || question(&talk));
    }
    let mut now = lock(&talk);
    while !(now.waiting.is_empty() && now.asked.is_empty()) && Instant::now() < end && !progress.is_stopped() {
        now = talk.1.wait_timeout(now, Duration::from_millis(100)).unwrap_or_else(PoisonError::into_inner).0;
    }
    now.over = true;
    talk.1.notify_all();
    let mut seen = std::mem::take(&mut now.seen);
    let rest = (std::mem::take(&mut now.waiting), std::mem::take(&mut now.asked));
    seen.unseen.extend(rest.0.into_iter().chain(rest.1));
    seen
}

/// Where a file belongs. A copy may only go from this Mac when the cloud surely has the file and nobody asked to keep it
/// here; it is only selected when nobody used it for a while. A file is listed once.
fn sort(file: &File, state: State, pinned: bool, unused: bool) -> Option<(Category, u64, Safety)> {
    if !state.in_cloud {
        None
    } else if file.online_only || pinned {
        (file.len >= LARGE).then_some((Category::CloudFiles, file.len, Safety::Review))
    } else {
        let safety = if unused && !state.shared { Safety::Safe } else { Safety::Review };
        (state.safe && file.room >= SMALLEST).then_some((Category::LocalCopies, file.room, safety))
    }
}

fn item(file: File, drive: &Drive, machine: &Machine, now: i64) -> Option<Item> {
    let meta = file.path.symlink_metadata().ok()?;
    let used = opened(&file.path).unwrap_or(0).max(file.changed);
    // Without a date from macOS the last reading counts, which may have been the download.
    let used = if file.online_only { used } else { used.max(meta.st_atime()) };
    let state = state(&file.path);
    let (category, bytes, safety) = sort(&file, state, is_pinned(&file.path, &file.root), now - used > OLD)?;
    Some(Item {
        label: file.path.file_name()?.to_string_lossy().into_owned(),
        category,
        safety,
        in_use: machine.uses(&file.path),
        usage: Usage { bytes, files: 1, newest: file.changed, ..Usage::default() },
        id: FileId::of(&file.path).ok()?,
        kept: None,
        last_used: Some(used),
        picture: None,
        parts: Some(Box::new(Parts {
            guarded: category == Category::CloudFiles && !drive.trash,
            about: Some(About::Cloud { drive: drive.name.clone(), shared: state.shared }),
            ..Parts::default()
        })),
        root: file.root,
        path: file.path,
    })
}

/// Goes through one drive. `asks` allows questions to the cloud about folders nobody opened on this Mac yet.
pub fn scan(places: &Places, drive: &Drive, machine: &Machine, walker: &Walker, now: i64, asks: bool) -> (Report, Cloud) {
    let progress = &walker.progress;
    // Looking here, asking the cloud, and sorting.
    progress.expect(3);
    let roots: Vec<Folder> = drive.places(&places.home).into_iter().map(|p| (p.clone(), p)).collect();
    let mut seen = roots.par_iter().map(|r| gather(r, progress)).reduce(Seen::default, Seen::merge);
    progress.step();
    if asks && !seen.unseen.is_empty() {
        let unseen = std::mem::take(&mut seen.unseen);
        seen = seen.merge(ask(unseen, PATIENCE, progress));
    }
    progress.step();
    walker.add_files(seen.cloud.files);
    let mut items: Vec<Item> = seen.files.into_par_iter().filter_map(|f| item(f, drive, machine, now)).collect();
    items.sort_by(|a, b| b.usage.bytes.cmp(&a.usage.bytes).then_with(|| a.path.cmp(&b.path)));
    seen.blocked.sort();
    progress.step();
    (Report { items, blocked: seen.blocked, ..Report::default() }, Cloud { unseen: seen.unseen.len(), ..seen.cloud })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn home() -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().canonicalize().unwrap();
        (t, home)
    }

    fn put(home: &Path, file: &str, bytes: usize) -> PathBuf {
        let path = home.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, vec![1; bytes]).unwrap();
        path
    }

    fn mark(path: &Path, name: &str) {
        assert!(std::process::Command::new("/usr/bin/xattr").args(["-w", name, "1"]).arg(path).status().unwrap().success());
    }

    #[test]
    fn finds_the_drives_of_a_home() {
        let (_t, home) = home();
        assert!(drives(&home).is_empty());
        for folder in ["Library/Mobile Documents/com~apple~CloudDocs", "Library/CloudStorage/GoogleDrive-me@example.com/.Trash", "Library/CloudStorage/Dropbox"]
        {
            fs::create_dir_all(home.join(folder)).unwrap();
        }
        mark(&home.join("Library/CloudStorage/GoogleDrive-me@example.com/.Trash"), "com.apple.fileprovider.trash");
        let told: Vec<_> = drives(&home).into_iter().map(|d| (d.name, d.account, d.trash)).collect();
        let want = [("iCloud Drive", "", false), ("Dropbox", "", false), ("Google Drive", "me@example.com", true)];
        assert_eq!(told, want.map(|(name, account, trash)| (name.to_owned(), account.to_owned(), trash)));
    }

    /// In iCloud only what Finder shows is a person's own.
    #[test]
    fn looks_where_people_put_files() {
        let (_t, home) = home();
        let mobile = "Library/Mobile Documents";
        for file in ["com~apple~CloudDocs/a", "com~apple~Pages/Documents/b", "com~maker~game/state", ".Trash/c"] {
            put(&home, &format!("{mobile}/{file}"), 10);
        }
        let drive = drives(&home).remove(0);
        assert_eq!(drive.places(&home), ["com~apple~CloudDocs", "com~apple~Pages/Documents"].map(|f| home.join(mobile).join(f)));
    }

    #[test]
    fn files_that_only_lie_in_the_folder_are_not_offered() {
        let (_t, home) = home();
        put(&home, "Library/CloudStorage/Dropbox/film.mov", 3_000_000);
        put(&home, "Library/CloudStorage/Dropbox/Work/plan.pdf", 9_000);
        put(&home, "Library/CloudStorage/Dropbox/.hidden/film.mov", 3_000_000);
        let drive = drives(&home).remove(0);
        let places = Places::of(home);
        let (report, cloud) = scan(&places, &drive, &Machine::default(), &Walker::default(), 0, true);
        assert_eq!((cloud.files, cloud.bytes, cloud.unseen), (2, 3_009_000, 0));
        // Nobody uploaded it: macOS doesn't know it as a file of a cloud.
        assert!(report.items.is_empty() && report.blocked.is_empty());
    }

    #[test]
    fn a_copy_goes_only_when_the_cloud_has_the_file() {
        let file = |online_only, len, room| File { path: "/d/a".into(), root: "/d".into(), len, room, online_only, changed: 0 };
        let safe = State { in_cloud: true, safe: true, shared: false };
        let (large, small) = (LARGE, SMALLEST);
        let cloud = |bytes| Some((Category::CloudFiles, bytes, Safety::Review));
        let copy = |bytes, safety| Some((Category::LocalCopies, bytes, safety));
        // Only in the cloud: large ones, and never selected.
        assert_eq!(sort(&file(true, large, 0), safe, false, true), cloud(large));
        assert_eq!(sort(&file(true, large - 1, 0), safe, false, true), None);
        // Also here.
        assert_eq!(sort(&file(false, small, small), safe, false, true), copy(small, Safety::Safe));
        assert_eq!(sort(&file(false, small, small), safe, false, false), copy(small, Safety::Review));
        assert_eq!(sort(&file(false, small, small), State { shared: true, ..safe }, false, true), copy(small, Safety::Review));
        assert_eq!(sort(&file(false, large, large), State { safe: false, ..safe }, false, true), None);
        // Somebody wants to keep it here.
        assert_eq!(sort(&file(false, small, small), safe, true, true), None);
        assert_eq!(sort(&file(false, large, large), safe, true, true), cloud(large));
        assert_eq!(sort(&file(false, large, large), State::default(), false, true), None);
    }

    #[test]
    fn a_kept_folder_keeps_its_files() {
        let (_t, home) = home();
        let path = put(&home, "drive/kept/deep/a", 10);
        let root = home.join("drive");
        assert!(!is_pinned(&path, &root));
        mark(&home.join("drive/kept"), "com.apple.fileprovider.pinned#PX");
        assert!(is_pinned(&path, &root) && !is_pinned(&path, &home.join("drive/kept/deep")));
    }

    #[test]
    fn reads_when_a_file_was_opened() {
        let (_t, home) = home();
        let path = put(&home, "a", 10);
        assert_eq!(opened(&path), None);
        let date = "00 CA 9A 3B 00 00 00 00 00 00 00 00 00 00 00 00";
        assert!(std::process::Command::new("/usr/bin/xattr").args(["-wx", "com.apple.lastuseddate#PS", date]).arg(&path).status().unwrap().success());
        assert_eq!(opened(&path), Some(1_000_000_000));
    }

    /// The same way through the folders, but with questions.
    #[test]
    fn asking_finds_everything_and_ends() {
        let (_t, home) = home();
        for n in 0..40 {
            put(&home, &format!("drive/{}/{n}/a", n % 5), 10);
        }
        put(&home, "drive/film.mov", 2_000_000);
        let root = home.join("drive");
        let gone = home.join("drive/gone");
        let seen = ask(vec![(root.clone(), root.clone()), (gone.clone(), root.clone())], Duration::from_secs(20), &Progress::default());
        assert_eq!((seen.cloud.files, seen.files.len()), (41, 1));
        assert_eq!(seen.unseen, [(gone, root.clone())]);
        // Without patience a folder is either told of at once or stays unseen.
        put(&home, "lone/a", 10);
        let lone = home.join("lone");
        let seen = ask(vec![(lone.clone(), lone)], Duration::ZERO, &Progress::default());
        assert_eq!(seen.unseen.len() as u64 + seen.cloud.files, 1);
    }
}
