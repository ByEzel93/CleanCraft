//! What takes up more room than it did: the Disk Map remembers the sizes it found and compares them the next time.
//! Two looks are kept for each place a map starts at, the last one and one that is at least a day older.
use crate::history;
use crate::map::{Map, Node, Shape};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Smaller things aren't remembered.
const NOTED: u64 = 10_000_000;
/// And no more than about so many, however large the disk is.
const MOST_NOTED: u64 = 20_000;
/// Less isn't worth a word.
const LEAST: u64 = 100_000_000;
const MOST: usize = 6;
const DAY: u64 = 86_400;
/// Two looks in a row say nothing.
const SOON: u64 = 600;

/// A folder or file that has grown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grown {
    pub path: PathBuf,
    /// By so many bytes.
    pub by: u64,
    /// It wasn't there, or was too small to be remembered.
    pub is_new: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Growth {
    /// When the sizes were remembered that these are compared with, in Unix seconds.
    pub since: u64,
    /// The largest first. Of a folder and what is in it only one is listed: the one that says where the room went.
    pub all: Vec<Grown>,
}

/// The sizes one map found, by the way from its start.
struct Look {
    time: u64,
    sizes: HashMap<String, u64>,
}

/// The files with the last look and the one before. The name is only there to tell them apart: the first line says which
/// place they are about.
fn files(home: &Path, start: &Path) -> [PathBuf; 2] {
    // FNV-1a. The standard library's hash may change with the next version of the compiler.
    let number = start.as_os_str().as_encoded_bytes().iter().fold(0xcbf2_9ce4_8422_2325_u64, |n, b| (n ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
    let folder = home.join("Library/Application Support/CleanCraft/sizes");
    ["last", "before"].map(|which| folder.join(format!("{number:016x}-{which}.tsv")))
}

fn read(file: &Path, start: &Path) -> Option<Look> {
    let text = fs::read_to_string(file).ok()?;
    let mut lines = text.lines();
    let (time, place) = lines.next()?.split_once('\t')?;
    (Path::new(place) == start).then_some(())?;
    let sizes = lines.filter_map(|l| l.split_once('\t')).filter_map(|(bytes, way)| Some((way.to_owned(), bytes.parse().ok()?)));
    Some(Look { time: time.parse().ok()?, sizes: sizes.collect() })
}

fn below(way: &str, name: &str) -> String {
    if way.is_empty() { name.to_owned() } else { format!("{way}/{name}") }
}

fn listed(node: &Node) -> impl Iterator<Item = &Node> {
    node.children.iter().filter(|c| c.shape != Shape::Rest)
}

fn write(node: &Node, way: &str, least: u64, text: &mut String) {
    for child in listed(node).filter(|c| c.bytes >= least) {
        let way = below(way, &child.name);
        // Such a name would break the lines. It counts as new the next time, and so does what is in it.
        if !way.contains(['\n', '\t']) {
            *text += &format!("{}\t{way}\n", child.bytes);
            write(child, &way, least, text);
        }
    }
}

/// What in `node` has grown. What is new isn't taken apart, and neither is a folder in which many small things grew.
fn compare(node: &Node, way: &str, before: &HashMap<String, u64>, out: &mut Vec<(String, u64, bool)>) {
    for child in listed(node) {
        let way = below(way, &child.name);
        let old = before.get(&way).copied();
        let by = child.bytes.saturating_sub(old.unwrap_or_default());
        let first = out.len();
        if old.is_some() {
            compare(child, &way, before, out);
        }
        let explained: u64 = out.iter().skip(first).map(|g| g.1).sum();
        if by >= LEAST && explained * 10 < by * 7 {
            out.truncate(first);
            out.push((way, by, old.is_none()));
        }
    }
}

/// Which look a map made at `now` is compared with.
fn choose(last: Option<Look>, before: Option<Look>, now: u64) -> Option<Look> {
    let age = |l: &Look| now.saturating_sub(l.time);
    match (last, before) {
        (Some(last), _) if age(&last) >= DAY => Some(last),
        (_, Some(before)) => Some(before),
        (last, None) => last.filter(|l| age(l) >= SOON),
    }
}

/// Compares a map with an earlier look at the same place. Changes nothing.
pub fn growth(home: &Path, map: &Map, now: u64) -> Option<Growth> {
    let [last, before] = files(home, &map.folder).map(|f| read(&f, &map.folder));
    let look = choose(last, before, now)?;
    let mut all = Vec::new();
    compare(&map.root, "", &look.sizes, &mut all);
    all.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    all.truncate(MOST);
    let grown = |(way, by, is_new): (String, u64, bool)| Grown { path: map.folder.join(way), by, is_new };
    Some(Growth { since: look.time, all: all.into_iter().map(grown).collect() })
}

/// Remembers the sizes of a map, unless that was done within the last day.
pub(crate) fn note(home: &Path, map: &Map, now: u64) -> io::Result<()> {
    let [last, before] = files(home, &map.folder);
    if let Some(look) = read(&last, &map.folder) {
        // A clock that was put back must not stop this for good.
        if now >= look.time && now - look.time < DAY {
            return Ok(());
        }
        fs::rename(&last, before)?;
    }
    let mut text = format!("{now}\t{}\n", map.folder.display());
    write(&map.root, "", NOTED.max(map.root.bytes / MOST_NOTED), &mut text);
    history::replace(&last, &text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remove::FileId;

    fn node(name: &str, bytes: u64, children: Vec<Node>) -> Node {
        let shape = match (name, children.is_empty()) {
            ("", _) => Shape::Rest,
            (_, true) => Shape::File,
            _ => Shape::Folder,
        };
        let sum: u64 = children.iter().map(|c| c.bytes).sum();
        Node::for_tests(name, shape, bytes + sum, children, FileId { dev: 0, ino: 0 })
    }

    const MB: u64 = 1_000_000;

    fn map(home: &Path, sizes: [u64; 5]) -> Map {
        let [cache, film, small, scattered, new] = sizes.map(|s| s * MB);
        let mut top = vec![
            node("Library", 0, vec![node("Caches", 0, vec![node("app", cache, vec![]), node("other", 40 * MB, vec![])])]),
            node("Movies", 0, vec![node("film", film, vec![]), node("tab\tname", small, vec![])]),
            // Many small things, which the map adds up.
            node("Work", 0, vec![node("", scattered, vec![]), node("a", 60 * MB, vec![])]),
        ];
        if new > 0 {
            top.push(node("Games", 0, vec![node("one", new, vec![])]));
        }
        Map::for_tests(home, node("home", 0, top))
    }

    #[test]
    fn growth_is_told_where_it_happened() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let start = 1_800_000_000;
        let first = map(home, [200, 900, 5, 10, 0]);
        assert_eq!(growth(home, &first, start), None, "nothing to compare with yet");
        note(home, &first, start).unwrap();
        assert_eq!(growth(home, &first, start + 60), None, "two looks in a row say nothing");
        assert_eq!(growth(home, &first, start + 2 * DAY).unwrap().all, []);

        // One cache grew, a film went, many small things came, and a folder is new.
        let second = map(home, [700, 0, 5, 400, 2000]);
        let found = growth(home, &second, start + 3 * DAY).unwrap();
        let told: Vec<_> = found.all.iter().map(|g| (g.path.strip_prefix(home).unwrap().to_str().unwrap(), g.by / MB, g.is_new)).collect();
        assert_eq!(told, [("Games", 2000, true), ("Library/Caches/app", 500, false), ("Work", 390, false)]);
        assert_eq!(found.since, start);

        // The next look takes over, and within the day it is still compared with the one before.
        note(home, &second, start + 3 * DAY).unwrap();
        note(home, &first, start + 3 * DAY + 900).unwrap();
        assert_eq!(growth(home, &second, start + 3 * DAY + 900).unwrap().since, start);
        assert_eq!(growth(home, &second, start + 5 * DAY).unwrap(), Growth { since: start + 3 * DAY, all: Vec::new() });
        // Another place knows nothing of it.
        let mut other = map(home, [900, 0, 5, 400, 2000]);
        other.folder = home.join("Library");
        assert_eq!(growth(home, &other, start + 5 * DAY), None);
    }
}
