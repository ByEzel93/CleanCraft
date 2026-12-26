//! Module 2, the Disk Map: what takes up the space, folder by folder. Looking changes nothing.
use crate::apps::{Parts, can_move};
use crate::cleanup::Item;
use crate::machine::Places;
use crate::remove::FileId;
use crate::walk::{Kind, Usage, Walker, list_dir, used_space};
use cleancraft_core::{Category, Safety, clutter, map};
use objc2_foundation::{NSNumber, NSString, NSURL, NSURLVolumeAvailableCapacityForImportantUsageKey, NSURLVolumeAvailableCapacityKey};
use rayon::prelude::*;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Folder,
    /// A file, or a folder that is one thing to its owner, like an app.
    File,
    /// Everything in the folder that is too small to list.
    Rest,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub shape: Shape,
    pub bytes: u64,
    pub files: u64,
    /// May be moved to the Trash as a whole.
    pub free: bool,
    /// There is something in it that may.
    pub opens: bool,
    /// It is in a cloud too, and gone here means gone there.
    pub cloud: bool,
    /// Its number on this map. Numbers grow from a folder into what is in it, and from entry to entry.
    pub tag: usize,
    /// Largest first.
    pub children: Vec<Self>,
    /// It or something in it is locked, only in the cloud, or could not be looked at.
    held: bool,
    id: FileId,
}

#[derive(Debug)]
pub struct Map {
    /// Where the map starts.
    pub folder: PathBuf,
    pub root: Node,
    /// On the map of the whole disk: what is in use but in none of the folders we can see.
    pub hidden: u64,
    /// How much of that macOS gives up by itself when room runs short.
    pub purgeable: u64,
    /// Folders in the home folder that macOS would not let us list.
    pub blocked: Vec<PathBuf>,
    home: PathBuf,
}

struct Scan<'a> {
    walker: &'a Walker,
    home: &'a Path,
    /// Smaller things are added up.
    small: u64,
    /// Whether finished work counts as steps: the bytes found, or the folders two levels down.
    steps: Steps,
    blocked: Mutex<Vec<PathBuf>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Steps {
    Bytes,
    Folders,
    None,
}

const NOWHERE: FileId = FileId { dev: 0, ino: 0 };

fn node(name: String, shape: Shape, id: FileId) -> Node {
    Node { name, shape, bytes: 0, files: 0, free: false, opens: false, cloud: false, tag: 0, children: Vec::new(), held: false, id }
}

impl Scan<'_> {
    fn read(&self, path: &Path, name: String, id: FileId, depth: usize) -> Node {
        let mut folder = node(name, Shape::Folder, id);
        if self.walker.progress.is_stopped() {
            return folder;
        }
        self.walker.progress.look_at(&path.to_string_lossy());
        let mut rest = node(String::new(), Shape::Rest, NOWHERE);
        let mut folders = Vec::new();
        let listed = list_dir(path, |e| {
            let (name, id) = (e.name.to_string_lossy(), FileId { dev: e.dev as u64, ino: e.ino });
            folder.held |= e.held || e.is_mount;
            if e.kind == Kind::Dir {
                if !e.is_mount {
                    folders.push((name.into_owned(), id, e.held));
                }
                return;
            }
            let bytes = self.walker.count_file(&e);
            if bytes < self.small {
                rest.bytes += bytes;
                rest.files += 1;
            } else {
                folder.children.push(Node { bytes, files: 1, held: e.held, ..node(name.into_owned(), Shape::File, id) });
            }
        });
        folder.held |= !matches!(listed, Ok(0));
        if listed.is_err_and(|e| e.kind() == ErrorKind::PermissionDenied) && path.starts_with(self.home) {
            self.blocked.lock().unwrap_or_else(PoisonError::into_inner).push(path.to_path_buf());
        }
        let loose = rest.files + folder.children.len() as u64;
        self.walker.add_files(loose);
        if self.steps == Steps::Bytes {
            self.walker.progress.advance((rest.bytes + folder.children.iter().map(|c| c.bytes).sum::<u64>()) as usize);
        }
        let inside: Vec<Node> = folders
            .into_par_iter()
            .filter_map(|(name, id, held)| {
                let found = self.folder(path.join(&name), name, id, depth + 1)?;
                Some(Node { held: held || found.held, ..found })
            })
            .collect();
        for child in inside {
            folder.held |= child.held;
            if child.bytes < self.small {
                rest.bytes += child.bytes;
                rest.files += child.files;
            } else {
                folder.children.push(child);
            }
        }
        folder.files = rest.files + folder.children.iter().map(|c| c.files).sum::<u64>();
        // Empty files and second names of files take no room.
        if rest.bytes > 0 {
            folder.children.push(rest);
        }
        folder.bytes = folder.children.iter().map(|c| c.bytes).sum();
        folder.children.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
        folder
    }

    fn folder(&self, path: PathBuf, name: String, id: FileId, depth: usize) -> Option<Node> {
        if path.to_str().is_some_and(map::is_elsewhere) {
            return None;
        }
        let found = if clutter::is_package(&name) {
            let Usage { bytes, files, denied, held, .. } = self.walker.measure(&path);
            if self.steps == Steps::Bytes {
                self.walker.progress.advance(bytes as usize);
            }
            Node { bytes, files, held: denied + held > 0, ..node(name, Shape::File, id) }
        } else {
            self.read(&path, name, id, depth)
        };
        if self.steps == Steps::Folders && depth == 2 {
            self.walker.progress.step();
        }
        Some(found)
    }
}

/// How many folders lie two levels below this one.
fn grandchildren(folder: &Path) -> usize {
    let folders = |path: &Path| {
        let mut found = Vec::new();
        // One that can't be listed has nothing to wait for.
        let _ = list_dir(path, |e| {
            if e.kind == Kind::Dir && !e.is_mount {
                found.push(e.name.to_string_lossy().into_owned());
            }
        });
        found
    };
    folders(folder).iter().filter(|name| !clutter::is_package(name)).map(|name| folders(&folder.join(name)).len()).sum()
}

/// Draws the map of `folder`. Stays on its disk and never follows symlinks.
pub fn scan(places: &Places, folder: &Path, walker: &Walker) -> Map {
    let whole = folder == Path::new("/");
    let used = if whole { used_space(folder).unwrap_or(0) } else { 0 };
    walker.progress.expect(if whole { used as usize } else { grandchildren(folder) });
    let mut scan = Scan { walker, home: &places.home, small: map::SMALL, steps: if whole { Steps::Bytes } else { Steps::Folders }, blocked: Mutex::default() };
    let id = FileId::of(folder).unwrap_or(NOWHERE);
    let mut root = scan.read(folder, String::new(), id, 0);
    if root.bytes < map::SMALL * 500 && !walker.progress.is_stopped() {
        // Little in all, so little things count too.
        walker.forget_links();
        scan = Scan { small: (root.bytes / 500).max(1), steps: Steps::None, blocked: Mutex::default(), ..scan };
        root = scan.read(folder, String::new(), id, 0);
    }
    let mut blocked = scan.blocked.into_inner().unwrap_or_else(PoisonError::into_inner);
    blocked.sort();
    let mut map = Map { folder: folder.to_path_buf(), hidden: used.saturating_sub(root.bytes), purgeable: 0, root, blocked, home: places.home.clone() };
    map.purgeable = if whole { purgeable(folder).min(map.hidden) } else { 0 };
    map.judge();
    map
}

/// What macOS counts as free for something important, but not as free.
fn purgeable(disk: &Path) -> u64 {
    let room = |key| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(disk.to_str()?));
        let mut value = None;
        // SAFETY: both keys stand for numbers, and the value is only used as one after a look at its class.
        unsafe { url.getResourceValue_forKey_error(&mut value, key) }.ok()?;
        value?.downcast::<NSNumber>().ok().map(|n| n.unsignedLongLongValue())
    };
    // SAFETY: constants of macOS.
    let keys = unsafe { [NSURLVolumeAvailableCapacityForImportantUsageKey, NSURLVolumeAvailableCapacityKey] };
    let [all, free] = keys.map(|key| room(key).unwrap_or(0));
    all.saturating_sub(free)
}

/// The disk under `/Volumes` that a path is on.
fn other_disk(path: &Path) -> Option<PathBuf> {
    let name = path.strip_prefix("/Volumes").ok()?.components().next()?;
    Some(Path::new("/Volumes").join(name))
}

impl Map {
    /// Numbers the nodes and says which of them may go.
    fn judge(&mut self) {
        let start = self.folder.clone();
        // On another disk everything is a person's own, unless a macOS lives there.
        let other = other_disk(&start).filter(|disk| disk.is_dir() && !disk.is_symlink() && !disk.join("System/Library").exists());
        let home = self.home.clone();
        let may_go = |path: &Path| {
            let below = |top: &Path| path.strip_prefix(top).ok().map(|p| p.components().filter_map(|c| c.as_os_str().to_str()).collect::<Vec<_>>());
            match (below(&home), &other) {
                (Some(names), _) => map::may_go(&names),
                (None, Some(disk)) => below(disk).is_some_and(|names| names.first().is_some_and(|n| !n.starts_with('.') && *n != "Backups.backupdb")),
                (None, None) => below(Path::new("/")).is_some_and(|names| map::may_go_for_all(&names)),
            }
        };
        let cloud =
            |path: &Path| path.strip_prefix(&home).is_ok_and(|p| map::is_in_cloud(&p.components().filter_map(|c| c.as_os_str().to_str()).collect::<Vec<_>>()));
        judge(&mut self.root, &start, &may_go, &cloud, &mut 0);
        // The folder the map starts in isn't on it.
        self.root.free = false;
    }

    /// The folder a thing must be in to be moved.
    fn limit(&self, path: &Path) -> Option<PathBuf> {
        let shared = || {
            ["/Applications", "/Library/Application Support", "/Library/Caches", "/Library/Logs", "/Users/Shared"]
                .map(PathBuf::from)
                .into_iter()
                .find(|f| path.starts_with(f))
        };
        if path.starts_with(&self.home) { Some(self.home.clone()) } else { other_disk(path).or_else(shared) }
    }

    /// Where the node with this number lies. `Rest` has no place of its own.
    pub fn path(&self, tag: usize) -> Option<PathBuf> {
        let (mut at, mut path) = (&self.root, self.folder.clone());
        while at.tag != tag {
            // Numbers grow, so it is in the last one that doesn't start after it.
            at = at.children.iter().rev().find(|c| c.tag <= tag)?;
            path.push(&at.name);
        }
        (at.shape != Shape::Rest).then_some(path)
    }

    /// The numbers from the first folder on the map down to what is at `path`.
    pub fn way(&self, path: &Path) -> Option<Vec<usize>> {
        let mut at = &self.root;
        let names = path.strip_prefix(&self.folder).ok()?.components();
        let step = |part: Component| {
            at = at.children.iter().find(|c| c.shape != Shape::Rest && part.as_os_str() == c.name.as_str())?;
            Some(at.tag)
        };
        names.map(step).collect()
    }

    fn find(&self, path: &Path) -> Option<&Node> {
        path.strip_prefix(&self.folder).ok()?.components().try_fold(&self.root, |at, part| match part {
            Component::Normal(name) => at.children.iter().find(|c| c.shape != Shape::Rest && name == c.name.as_str()),
            _ => None,
        })
    }

    /// What is at `path`, ready to be moved; `None` for what isn't on the map or has to stay.
    pub fn item(&self, path: &Path) -> Option<Item> {
        let node = self.find(path).filter(|n| n.free)?;
        // On another disk no password helps.
        let guarded = other_disk(path).is_none() && !can_move(path);
        Some(Item {
            root: self.limit(path)?,
            path: path.to_path_buf(),
            label: node.name.clone(),
            category: Category::DiskMap,
            safety: Safety::Review,
            in_use: false,
            usage: Usage { bytes: node.bytes, files: node.files, ..Usage::default() },
            id: node.id,
            kept: None,
            last_used: None,
            picture: None,
            parts: guarded.then(|| Box::new(Parts { guarded, ..Parts::default() })),
        })
    }

    /// Takes something off the map that is no longer there.
    pub fn forget(&mut self, path: &Path) {
        let Ok(below) = path.strip_prefix(&self.folder) else { return };
        let names: Vec<&str> = below.components().filter_map(|c| c.as_os_str().to_str()).collect();
        take(&mut self.root, &names);
    }
}

fn judge(node: &mut Node, path: &Path, may_go: &impl Fn(&Path) -> bool, cloud: &impl Fn(&Path) -> bool, next: &mut usize) {
    node.tag = *next;
    *next += 1;
    for child in &mut node.children {
        judge(child, &path.join(&child.name), may_go, cloud, next);
    }
    let listed = || node.children.iter().filter(|c| c.shape != Shape::Rest);
    // A folder with something in it that has to stay, stays too.
    let free = node.shape != Shape::Rest && !node.held && listed().all(|c| c.free) && may_go(path);
    let opens = listed().any(|c| c.free || c.opens);
    (node.free, node.opens, node.cloud) = (free, opens, cloud(path));
}

/// Removes the node these names lead to and returns what it held.
fn take(at: &mut Node, names: &[&str]) -> Option<(u64, u64)> {
    let (first, rest) = names.split_first()?;
    let place = at.children.iter().position(|c| c.shape != Shape::Rest && c.name == *first)?;
    let gone = if rest.is_empty() {
        let node = at.children.remove(place);
        (node.bytes, node.files)
    } else {
        take(at.children.get_mut(place)?, rest)?
    };
    at.bytes = at.bytes.saturating_sub(gone.0);
    at.files = at.files.saturating_sub(gone.1);
    Some(gone)
}

#[cfg(test)]
impl Node {
    pub(crate) fn for_tests(name: &str, shape: Shape, bytes: u64, children: Vec<Self>, id: FileId) -> Self {
        Self { bytes, children, ..node(name.to_owned(), shape, id) }
    }
}

#[cfg(test)]
impl Map {
    pub(crate) fn for_tests(home: &Path, root: Node) -> Self {
        Self { folder: home.to_path_buf(), root, hidden: 0, purgeable: 0, blocked: Vec::new(), home: home.to_path_buf() }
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
        fn new(files: &[(&str, usize)]) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let home = Self { places: Places { home: dir.path().canonicalize().unwrap(), user_cache: None }, _dir: dir };
            for (file, size) in files {
                fs::create_dir_all(home.at(file).parent().unwrap()).unwrap();
                fs::write(home.at(file), vec![1; *size]).unwrap();
            }
            home
        }
        fn at(&self, file: &str) -> PathBuf {
            self.places.home.join(file)
        }
        fn map(&self) -> Map {
            scan(&self.places, &self.places.home, &Walker::default())
        }
    }

    const FILES: [(&str, usize); 8] = [
        ("Documents/Film/a.mov", 600_000),
        ("Documents/Film/b.mov", 300_000),
        ("Documents/notes.txt", 10),
        ("Pictures/Photos Library.photoslibrary/originals/1", 200_000),
        ("Old/Second.photoslibrary/originals/1", 100_000),
        ("Old/c.mov", 50_000),
        ("Library/Keychains/login.keychain-db", 90_000),
        ("Editor.app/Contents/big", 400_000),
    ];

    #[test]
    fn sizes_add_up_and_agree_with_the_walker() {
        let h = Home::new(&FILES);
        symlink("/usr", h.at("Documents/way out")).unwrap();
        fs::hard_link(h.at("Documents/Film/a.mov"), h.at("again.mov")).unwrap();
        let (map, usage) = (h.map(), Walker::default().measure(&h.places.home));
        assert_eq!((map.root.bytes, map.root.files), (usage.bytes, usage.files));
        fn check(n: &Node) {
            if !n.children.is_empty() {
                assert_eq!(n.bytes, n.children.iter().map(|c| c.bytes).sum::<u64>(), "{}", n.name);
                assert!(n.children.is_sorted_by_key(|c| std::cmp::Reverse(c.bytes)));
            }
            n.children.iter().for_each(check);
        }
        check(&map.root);
        assert_eq!(map.hidden, 0);
        // An app is one thing.
        let app = map.find(&h.at("Editor.app")).unwrap();
        assert_eq!((app.shape, app.children.len()), (Shape::File, 0));
    }

    #[test]
    fn only_what_may_go_becomes_an_item() {
        let h = Home::new(&FILES);
        let map = h.map();
        let free = |file: &str| map.item(&h.at(file)).is_some();
        for file in ["Documents/Film", "Documents/Film/a.mov", "Old/c.mov", "Editor.app"] {
            assert!(free(file), "{file}");
        }
        for file in ["", "Documents", "Pictures/Photos Library.photoslibrary", "Library", "Library/Keychains", "missing"] {
            assert!(!free(file), "{file}");
        }
        assert!(!free("Old"), "a folder with a photo library in it goes only in parts");
        let opens = |file: &str| map.find(&h.at(file)).unwrap().opens;
        assert!(opens("Documents") && opens("Old") && !opens("Library") && !opens("Pictures"));
        assert!(scan(&h.places, Path::new("/usr/share/man"), &Walker::default()).root.children.iter().all(|c| !c.free && !c.opens));
    }

    #[test]
    fn a_locked_file_holds_the_folders_around_it() {
        let h = Home::new(&FILES);
        let lock = |flag: &str| std::process::Command::new("/usr/bin/chflags").arg(flag).arg(h.at("Documents/Film/b.mov")).status().unwrap();
        assert!(lock("uchg").success());
        let map = h.map();
        assert!(lock("nouchg").success());
        let free = ["Documents/Film", "Documents/Film/b.mov", "Documents/Film/a.mov"].map(|f| map.item(&h.at(f)).is_some());
        assert_eq!(free, [false, false, true]);
    }

    #[test]
    fn numbers_lead_to_paths_even_after_something_is_gone() {
        let h = Home::new(&FILES);
        let mut map = h.map();
        let tag = |map: &Map, file: &str| map.find(&h.at(file)).unwrap().tag;
        let (film, song, app) = (tag(&map, "Documents/Film"), tag(&map, "Documents/Film/b.mov"), tag(&map, "Editor.app"));
        assert_eq!(map.path(song), Some(h.at("Documents/Film/b.mov")));
        let before = (map.root.bytes, map.find(&h.at("Documents/Film")).unwrap().bytes);
        let gone = map.find(&h.at("Documents/Film/a.mov")).unwrap().bytes;
        map.forget(&h.at("Documents/Film/a.mov"));
        map.forget(&h.at("Documents/Film/a.mov"));
        assert_eq!((map.root.bytes, map.find(&h.at("Documents/Film")).unwrap().bytes), (before.0 - gone, before.1 - gone));
        for (tag, file) in [(film, "Documents/Film"), (song, "Documents/Film/b.mov"), (app, "Editor.app")] {
            assert_eq!(map.path(tag), Some(h.at(file)));
        }
        assert_eq!(map.path(9999), None);
    }

    #[test]
    fn small_things_are_added_up_and_locked_folders_named() {
        use std::os::unix::fs::PermissionsExt;
        let h = Home::new(&[("Documents/big", 5_000_000), ("Documents/a", 100), ("Documents/b", 100), ("closed/x", 5000)]);
        fs::set_permissions(h.at("closed"), fs::Permissions::from_mode(0o000)).unwrap();
        let map = h.map();
        fs::set_permissions(h.at("closed"), fs::Permissions::from_mode(0o755)).unwrap();
        let documents = map.find(&h.at("Documents")).unwrap();
        let shapes: Vec<_> = documents.children.iter().map(|c| (c.name.as_str(), c.shape, c.files)).collect();
        assert_eq!(shapes, [("big", Shape::File, 1), ("", Shape::Rest, 2)]);
        assert_eq!(map.path(documents.children[1].tag), None);
        assert_eq!(map.blocked, [h.at("closed")]);
    }
}
