//! Finds what is there more than once. Two things are equal only when every byte is, and a folder only
//! as a whole: equal files deeper inside usually belong to two projects that both need theirs.
use crate::machine::Machine;
use crate::progress::Progress;
use crate::sys;
use crate::walk::{Kind, list_dir};
use cleancraft_core::clutter::is_closed;
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::File;
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Smaller ones aren't worth a question.
pub const SMALLEST: u64 = 100 * 1024;
const CHUNK: u64 = 256 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct Twin {
    pub path: PathBuf,
    /// The equal one that stays.
    pub kept: PathBuf,
    /// Whether that one could go as well, if this one stayed.
    pub kept_free: bool,
    pub is_dir: bool,
}

struct Child {
    name: OsString,
    kind: Kind,
    len: u64,
    /// It is worth nothing as an extra copy: its room on disk isn't its own.
    shared: bool,
    modified: i64,
}

/// What is in a folder, by name. Finder's own notes don't count; an entry that can't be read is an error.
fn children(folder: &Path) -> io::Result<Vec<Child>> {
    let mut found = Vec::new();
    let unreadable = list_dir(folder, |e| {
        if e.name != ".DS_Store" {
            let kind = if e.is_mount { Kind::Other } else { e.kind };
            found.push(Child { name: e.name.to_owned(), kind, len: e.len, shared: e.shares_room(), modified: e.modified });
        }
    })?;
    if unreadable > 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

fn same_file(a: &Path, b: &Path, progress: &Progress) -> io::Result<bool> {
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut x, mut y) = (Vec::new(), Vec::new());
    loop {
        x.clear();
        y.clear();
        a.by_ref().take(CHUNK).read_to_end(&mut x)?;
        b.by_ref().take(CHUNK).read_to_end(&mut y)?;
        if x != y || progress.is_stopped() {
            return Ok(false);
        }
        if x.is_empty() {
            return Ok(true);
        }
    }
}

/// Without `read`, only names, kinds and lengths are compared.
fn same_folder(a: &Path, b: &Path, read: bool, progress: &Progress) -> bool {
    let (Ok(x), Ok(y)) = (children(a), children(b)) else { return false };
    let equal = |(c, d): (&Child, &Child)| {
        if c.name != d.name || c.kind != d.kind || c.len != d.len {
            return false;
        }
        let (a, b) = (a.join(&c.name), b.join(&d.name));
        match c.kind {
            Kind::File => !read || same_file(&a, &b, progress).unwrap_or(false),
            Kind::Dir => same_folder(&a, &b, read, progress),
            // A full path could lead from the folder that stays into the one that goes.
            Kind::Symlink => matches!((a.read_link(), b.read_link()), (Ok(a), Ok(b)) if a == b && a.is_relative()),
            Kind::Other => false,
        }
    };
    x.len() == y.len() && x.par_iter().zip(y.par_iter()).all(equal)
}

/// Whether these are two things with the same content, byte for byte. What can't be read counts as
/// different, and so does everything once the work is asked to stop.
pub fn same(a: &Path, b: &Path, progress: &Progress) -> bool {
    let (Ok(x), Ok(y)) = (a.symlink_metadata(), b.symlink_metadata()) else { return false };
    if matches!((sys::identity(a), sys::identity(b)), (Ok(a), Ok(b)) if a == b) {
        return false;
    }
    match (x.is_dir() && y.is_dir(), x.is_file() && y.is_file()) {
        (true, _) => same_folder(a, b, false, progress) && same_folder(a, b, true, progress),
        (_, true) => same_file(a, b, progress).unwrap_or(false),
        _ => false,
    }
}

/// What equal ones have in common at first sight: the length of a file, or what lies directly in a folder.
#[derive(PartialEq, Eq, Hash)]
enum Outline {
    File(u64),
    Folder(Vec<(OsString, Kind, u64)>),
}
/// Sorts equal ones; the first stays.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Order {
    /// It may go when an equal one stays.
    free: bool,
    unused: bool,
    spare: bool,
    copy_number: u64,
    modified: Reverse<i64>,
    path: PathBuf,
}

/// Something to compare.
struct Thing {
    outline: Outline,
    order: Order,
}

/// A file to compare with others.
pub struct Loose<'a> {
    pub path: &'a Path,
    pub len: u64,
    pub modified: i64,
    /// Another one stays rather than this one.
    pub spare: bool,
    /// It is never extra, but others may be extra because of it.
    pub fixed: bool,
}

/// How late a copy is by its name: 0 for "a.pdf", 1 for "a copy.pdf", 2 for "a (2).pdf", "a 2.pdf" and "a-2.pdf".
fn copy_number(name: &str) -> u64 {
    let stem = Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let stem = stem.strip_suffix(".tar").unwrap_or(stem).trim_end_matches(')');
    let head = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = stem.strip_prefix(head).unwrap_or_default();
    if !digits.is_empty() && head.ends_with([' ', '(', '-', '_']) {
        return digits.parse().unwrap_or(u64::MAX);
    }
    u64::from([" copy", " kopyası"].iter().any(|word| stem.ends_with(word)))
}

/// Three short pieces of a file, so that files of one length are told apart without comparing each with each.
fn taste(path: &Path, len: u64) -> io::Result<u64> {
    const PIECE: u64 = 16 * 1024;
    let file = File::open(path)?;
    let mut hash = DefaultHasher::new();
    let mut piece = vec![0; PIECE as usize];
    for at in [0, (len / 2).saturating_sub(PIECE / 2), len.saturating_sub(PIECE)] {
        let n = sys::taste(&file, &mut piece, at)?;
        hash.write(piece.get(..n).unwrap_or_default());
    }
    Ok(hash.finish())
}

/// Finds the equal ones. The first of them stays, the others are extra: a fixed one stays before one in
/// use, then one that isn't spare, the lowest copy number, the newest, and the first by name.
fn sort_out(things: Vec<Thing>, progress: &Progress) -> Vec<Twin> {
    let mut alike: HashMap<Outline, Vec<Order>> = HashMap::new();
    for Thing { outline, order } in things {
        alike.entry(outline).or_default().push(order);
    }
    let split = |(outline, group): (Outline, Vec<Order>)| -> Vec<(bool, Vec<Order>)> {
        match outline {
            Outline::File(len) if group.len() > 2 => {
                let mut tastes: HashMap<u64, Vec<Order>> = HashMap::new();
                for order in group {
                    if progress.is_stopped() {
                        break;
                    }
                    if let Ok(taste) = taste(&order.path, len) {
                        tastes.entry(taste).or_default().push(order);
                    }
                }
                tastes.into_values().map(|group| (false, group)).collect()
            }
            _ => vec![(matches!(outline, Outline::Folder(_)), group)],
        }
    };
    let compare = |(is_dir, mut group): (bool, Vec<Order>)| {
        group.sort();
        let (mut stay, mut extra): (Vec<(PathBuf, bool)>, Vec<Twin>) = (Vec::new(), Vec::new());
        for Order { path, free, .. } in group {
            // Which of the fixed ones are equal doesn't matter.
            match stay.iter().filter(|_| free).find(|(kept, _)| same(kept, &path, progress)) {
                Some((kept, kept_free)) => extra.push(Twin { path, kept: kept.clone(), kept_free: *kept_free, is_dir }),
                None => stay.push((path, free)),
            }
        }
        extra
    };
    let worth = |group: &[Order]| group.len() > 1 && group.iter().any(|o| o.free);
    alike.into_par_iter().filter(|(_, group)| worth(group)).flat_map_iter(split).filter(|(_, group)| worth(group)).flat_map_iter(compare).collect()
}

/// The things lying directly in `folder` that can be compared.
fn things(folder: &Path, wanted: impl Fn(Kind) -> bool + Sync, machine: &Machine) -> io::Result<Vec<Thing>> {
    let outlined = |c: Child| {
        let path = folder.join(&c.name);
        let name = c.name.to_str().filter(|n| !n.starts_with('.') && wanted(c.kind))?;
        let outline = match c.kind {
            Kind::File if !c.shared && c.len >= SMALLEST => Outline::File(c.len),
            Kind::Dir => Outline::Folder(children(&path).ok()?.into_iter().map(|c| (c.name, c.kind, c.len)).collect()),
            _ => return None,
        };
        let order = Order { free: true, unused: !machine.uses(&path), spare: false, copy_number: copy_number(name), modified: Reverse(c.modified), path };
        Some(Thing { outline, order })
    };
    Ok(children(folder)?.into_par_iter().filter_map(outlined).collect())
}

/// The files below `folder`, but not directly in it, that have one of these lengths. They belong to their folders and
/// always stay, but a loose file may be extra because of them.
fn deeper(folder: &Path, is_top: bool, lengths: &HashSet<u64>, progress: &Progress) -> Vec<Thing> {
    let (mut found, mut folders) = (Vec::new(), Vec::new());
    if progress.is_stopped() {
        return found;
    }
    // What can't be read is left out: then the loose file stays.
    let _ = list_dir(folder, |e| {
        let Some(name) = e.name.to_str().filter(|n| !is_closed(n)) else { return };
        let path = folder.join(name);
        match e.kind {
            Kind::Dir if !e.is_mount => folders.push(path),
            Kind::File if !is_top && lengths.contains(&e.len) && e.allocated > 0 && !e.shares_room() => {
                let order = Order { free: false, unused: true, spare: false, copy_number: copy_number(name), modified: Reverse(e.modified), path };
                found.push(Thing { outline: Outline::File(e.len), order });
            }
            _ => {}
        }
    });
    found.par_extend(folders.par_iter().flat_map_iter(|f| deeper(f, false, lengths, progress)));
    found
}

/// The extra copies among the files and whole folders lying directly in `folder`. The equal one that stays may lie in a
/// folder below.
pub fn find(folder: &Path, machine: &Machine, progress: &Progress) -> io::Result<Vec<Twin>> {
    let mut things = things(folder, |_| true, machine)?;
    let length = |t: &Thing| if let Outline::File(len) = t.outline { Some(len) } else { None };
    let lengths: HashSet<u64> = things.iter().filter_map(length).collect();
    if !lengths.is_empty() {
        things.extend(deeper(folder, true, &lengths, progress));
    }
    Ok(sort_out(things, progress))
}

/// The same for whole folders only.
pub fn folders(folder: &Path, machine: &Machine, progress: &Progress) -> io::Result<Vec<Twin>> {
    Ok(sort_out(things(folder, |kind| kind == Kind::Dir, machine)?, progress))
}

/// The extra copies among these files, wherever they lie.
pub fn files<'a>(list: impl Iterator<Item = Loose<'a>>, machine: &Machine, progress: &Progress) -> Vec<Twin> {
    let thing = |f: Loose<'_>| {
        let order = Order {
            free: !f.fixed,
            unused: !machine.uses(f.path),
            spare: f.spare,
            copy_number: copy_number(f.path.file_name()?.to_str()?),
            modified: Reverse(f.modified),
            path: f.path.to_path_buf(),
        };
        Some(Thing { outline: Outline::File(f.len), order })
    };
    sort_out(list.filter_map(thing).collect(), progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::link as symlink;
    use std::fs;

    struct Folder(PathBuf, #[allow(dead_code)] tempfile::TempDir);

    impl Folder {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            Self(crate::sys::real(dir.path()).unwrap(), dir)
        }
        fn put(&self, name: &str, byte: u8, len: usize) {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![byte; len]).unwrap();
        }
        /// Name of each extra copy and of the one that stays.
        fn extras(&self, machine: &Machine) -> Vec<(String, String)> {
            let name = |p: &Path| crate::sys::below(&self.0, p);
            let mut got: Vec<_> = find(&self.0, machine, &Progress::default()).unwrap().iter().map(|t| (name(&t.path), name(&t.kept))).collect();
            got.sort();
            got
        }
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
    }

    #[test]
    fn keeps_one_of_each() {
        let f = Folder::new();
        for name in ["bill (2).pdf", "bill.pdf", "bill (1).pdf", "other name copy.pdf"] {
            f.put(name, 1, 300_000);
        }
        f.put("changed.pdf", 1, 300_000);
        let mut body = vec![1; 300_000];
        body[299_999] = 2;
        fs::write(f.0.join("changed.pdf"), body).unwrap();
        f.put("small.txt", 1, 9000);
        f.put("small 2.txt", 1, 9000);
        f.put(".hidden", 1, 300_000);
        let all = [("bill (1).pdf", "bill.pdf"), ("bill (2).pdf", "bill.pdf"), ("other name copy.pdf", "bill.pdf")];
        assert_eq!(f.extras(&Machine::default()), pairs(&all));

        // The one an app has open is the one that stays.
        let busy = Machine { open: [f.0.join("bill (2).pdf")].into(), ..Machine::default() };
        assert!(f.extras(&busy).iter().all(|(_, kept)| kept == "bill (2).pdf"));
    }

    #[test]
    fn a_loose_file_is_extra_when_a_folder_has_it_too() {
        let f = Folder::new();
        f.put("setup.dmg", 1, 300_000);
        f.put("photo.png", 2, 300_000);
        f.put("alone.zip", 3, 300_000);
        f.put("Programs/new/setup.dmg", 1, 300_000);
        // Neither a hidden folder nor an app is a place where somebody looks for a file.
        f.put(".old/alone.zip", 3, 300_000);
        f.put("Tool.app/Contents/photo.png", 2, 300_000);
        // Equal files that lie deeper both belong to their folders.
        f.put("site/logo.png", 4, 300_000);
        f.put("shop/img/logo.png", 4, 300_000);
        assert_eq!(f.extras(&Machine::default()), pairs(&[("setup.dmg", "Programs/new/setup.dmg")]));
        let twins = find(&f.0, &Machine::default(), &Progress::default()).unwrap();
        assert!(twins.iter().all(|t| !t.kept_free), "the one in the folder can't be swapped for it");
        // Of two loose ones none has to stay then.
        f.put("setup (1).dmg", 1, 300_000);
        assert_eq!(f.extras(&Machine::default()).len(), 2);
    }

    #[test]
    fn compares_files_of_one_length_wherever_they_lie() {
        let f = Folder::new();
        // Their beginnings, middles and ends are equal; one byte in between isn't.
        for name in ["a/1.bin", "b/2.bin", "c/3.bin", "Downloads/4.bin"] {
            f.put(name, 3, 300_000);
        }
        let mut body = vec![3; 300_000];
        body[40_000] = 4;
        fs::write(f.0.join("b/2.bin"), body).unwrap();
        let paths: Vec<_> = ["Downloads/4.bin", "a/1.bin", "b/2.bin", "c/3.bin"].map(|n| f.0.join(n)).into();
        let extras = |fixed: &[&str]| {
            let is_fixed = |path: &Path| fixed.iter().any(|n| f.0.join(n) == path);
            let list =
                paths.iter().map(|path| Loose { path, len: 300_000, modified: 5, spare: path.starts_with(f.0.join("Downloads")), fixed: is_fixed(path) });
            let name = |p: &Path| crate::sys::below(&f.0, p);
            let mut got: Vec<_> = files(list, &Machine::default(), &Progress::default()).iter().map(|t| (name(&t.path), name(&t.kept))).collect();
            got.sort();
            got
        };
        assert_eq!(extras(&[]), pairs(&[("Downloads/4.bin", "a/1.bin"), ("c/3.bin", "a/1.bin")]));
        // Fixed ones never go, and they are what the others are extra to.
        assert_eq!(extras(&["c/3.bin"]), pairs(&[("Downloads/4.bin", "c/3.bin"), ("a/1.bin", "c/3.bin")]));
        assert_eq!(extras(&["a/1.bin", "c/3.bin"]), pairs(&[("Downloads/4.bin", "a/1.bin")]));
        assert_eq!(extras(&["a/1.bin", "c/3.bin", "Downloads/4.bin"]), []);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_clone_is_not_an_extra_copy() {
        let t = tempfile::tempdir().unwrap();
        let at = |name: &str| t.path().join(name);
        fs::write(at("a.pdf"), vec![7; 200_000]).unwrap();
        assert!(std::process::Command::new("/bin/cp").arg("-c").args([at("a.pdf"), at("a 2.pdf")]).status().unwrap().success());
        assert_eq!(find(t.path(), &Machine::default(), &Progress::default()).unwrap(), []);
    }

    #[test]
    fn a_folder_is_a_copy_only_as_a_whole() {
        let f = Folder::new();
        for root in ["shop", "shop (1)", "shop 3", "shop 4", "shop 5"] {
            f.put(&format!("{root}/a/big.bin"), 7, 300_000);
            f.put(&format!("{root}/a/note.txt"), 7, 10);
            symlink("a/note.txt", f.0.join(root).join("link")).unwrap();
        }
        f.put("shop (1)/.DS_Store", 1, 50);
        f.put("shop 3/a/note.txt", 8, 10);
        fs::rename(f.0.join("shop 4/a/note.txt"), f.0.join("shop 4/a/other.txt")).unwrap();
        fs::remove_file(f.0.join("shop 5/link")).unwrap();
        symlink("a/big.bin", f.0.join("shop 5/link")).unwrap();
        assert_eq!(f.extras(&Machine::default()), pairs(&[("shop (1)", "shop")]));
    }

    #[test]
    fn one_file_with_two_names_is_not_two_files() {
        let f = Folder::new();
        f.put("a.bin", 1, 300_000);
        fs::hard_link(f.0.join("a.bin"), f.0.join("a 2.bin")).unwrap();
        assert_eq!(f.extras(&Machine::default()), []);
        assert!(!same(&f.0.join("a.bin"), &f.0.join("a 2.bin"), &Progress::default()));
        assert!(!same(&f.0.join("a.bin"), &f.0.join("a.bin"), &Progress::default()));
    }

    #[test]
    fn reads_copy_numbers() {
        for (name, number) in [
            ("a.pdf", 0),
            ("a copy.pdf", 1),
            ("a kopyası.pdf", 1),
            ("a (2).pdf", 2),
            ("a 3.pdf", 3),
            ("a-4.zip", 4),
            ("a (5).tar.gz", 5),
            ("mp3.zip", 0),
            ("v2", 0),
        ] {
            assert_eq!(copy_number(name), number, "{name}");
        }
    }
}
