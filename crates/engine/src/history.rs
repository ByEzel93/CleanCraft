//! What earlier cleanups moved to the Trash. One line per kind of file and cleanup:
//! Unix seconds, the category's key and bytes, parted by tabs.
use crate::cleanup::{Item, Outcome};
use crate::undo::{Restored, Undo};
use cleancraft_core::Category;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cleaned {
    /// Unix seconds; the same for everything one cleanup moved.
    pub time: u64,
    pub category: Category,
    pub bytes: u64,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn file(home: &Path) -> PathBuf {
    home.join("Library/Application Support/CleanCraft/history.tsv")
}

fn parse(line: &str) -> Option<Cleaned> {
    let mut parts = line.split('\t');
    let time = parts.next()?.parse().ok()?;
    let key = parts.next()?;
    let category = Category::ALL.into_iter().find(|c| c.key() == key)?;
    Some(Cleaned { time, category, bytes: parts.next()?.parse().ok()? })
}

/// Room that a cleanup made in a cloud drive, which isn't room on this Mac.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Freed {
    /// Unix seconds.
    pub time: u64,
    /// The name of the service.
    pub drive: String,
    pub bytes: u64,
}

/// One line for each cleanup and drive: Unix seconds, the service and bytes.
fn cloud_file(home: &Path) -> PathBuf {
    home.join("Library/Application Support/CleanCraft/cloud.tsv")
}

pub fn load_freed(home: &Path) -> Vec<Freed> {
    let parse = |line: &str| {
        let mut parts = line.split('\t');
        Some(Freed { time: parts.next()?.parse().ok()?, drive: parts.next()?.to_owned(), bytes: parts.next()?.parse().ok()? })
    };
    fs::read_to_string(cloud_file(home)).map(|text| text.lines().filter_map(parse).collect()).unwrap_or_default()
}

pub fn add_freed(home: &Path, freed: &[Freed]) -> io::Result<()> {
    let text: String = freed.iter().map(|f| format!("{}\t{}\t{}\n", f.time, f.drive, f.bytes)).collect();
    append(&cloud_file(home), &text)
}

/// What the searches for malware did so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Watch {
    /// Files looked at, over all searches.
    pub checked: u64,
    /// Threats that were removed and when, in Unix seconds, oldest first.
    pub threats: Vec<(u64, String)>,
}

/// One line for each search and each removed threat: Unix seconds, what happened, and how many files or which threat.
fn watch_file(home: &Path) -> PathBuf {
    home.join("Library/Application Support/CleanCraft/protection.tsv")
}

pub fn load_watch(home: &Path) -> Watch {
    let mut watch = Watch::default();
    for line in fs::read_to_string(watch_file(home)).unwrap_or_default().lines() {
        let mut parts = line.splitn(3, '\t');
        match (parts.next().and_then(|t| t.parse().ok()), parts.next(), parts.next()) {
            (Some(_), Some("checked"), Some(files)) => watch.checked += files.parse().unwrap_or(0),
            (Some(time), Some("removed"), Some(name)) => watch.threats.push((time, name.to_owned())),
            _ => {}
        }
    }
    watch
}

impl Watch {
    pub fn add_search(&mut self, home: &Path, time: u64, files: usize) -> io::Result<()> {
        self.checked += files as u64;
        append(&watch_file(home), &format!("{time}\tchecked\t{files}\n"))
    }

    pub fn add_threats(&mut self, home: &Path, time: u64, names: Vec<String>) -> io::Result<()> {
        let text: String = names.iter().map(|n| format!("{time}\tremoved\t{n}\n")).collect();
        self.threats.extend(names.into_iter().map(|n| (time, n)));
        if text.is_empty() { Ok(()) } else { append(&watch_file(home), &text) }
    }
}

/// Writes a whole file so that it is never seen half done.
pub(crate) fn replace(path: &Path, text: &str) -> io::Result<()> {
    let new = path.with_extension("new");
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(&new, text)?;
    fs::rename(new, path)
}

fn append(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::OpenOptions::new().create(true).append(true).open(path)?.write_all(text.as_bytes())
}

/// Lines that can't be read are skipped.
pub fn load(home: &Path) -> Vec<Cleaned> {
    fs::read_to_string(file(home)).map(|text| text.lines().filter_map(parse).collect()).unwrap_or_default()
}

/// What a cleanup adds. What was only in a cloud took no room here. What lay in the Trash was counted when it was moved
/// there.
pub(crate) fn entries(moved: &[Item], time: u64) -> Vec<Cleaned> {
    let sum = |c: Category| moved.iter().filter(|i| i.category == c).map(|i| i.usage.bytes).sum();
    let here = Category::ALL.into_iter().filter(|c| !matches!(c, Category::CloudFiles | Category::Trash));
    here.map(|c| Cleaned { time, category: c, bytes: sum(c) }).filter(|e| e.bytes > 0).collect()
}

/// Adds a cleanup that was done without a window.
pub fn remember(home: &Path, cleanup: Outcome) -> io::Result<()> {
    let time = now();
    add(home, &entries(&cleanup.moved, time))?;
    Undo::load(home).add(home, time, cleanup.thrown)
}

/// Takes out what went back to where it was. Lines of a newer CleanCraft stay as they are.
pub(crate) fn correct(home: &Path, restored: &Restored) -> io::Result<()> {
    let mut sums: Vec<(Category, u64)> = Vec::new();
    for thing in &restored.back {
        match sums.iter_mut().find(|(c, _)| *c == thing.category) {
            Some((_, sum)) => *sum += thing.bytes,
            None => sums.push((thing.category, thing.bytes)),
        }
    }
    let mut text = String::new();
    for line in fs::read_to_string(file(home)).unwrap_or_default().lines() {
        let entry = parse(line).filter(|e| e.time == restored.time);
        match entry.and_then(|e| Some((e, sums.iter_mut().find(|(c, _)| *c == e.category)?))) {
            None => text.extend([line, "\n"]),
            Some((entry, (_, sum))) => {
                let bytes = entry.bytes.saturating_sub(std::mem::take(sum));
                if bytes > 0 {
                    text += &format!("{}\t{}\t{bytes}\n", entry.time, entry.category.key());
                }
            }
        }
    }
    replace(&file(home), &text)
}

pub fn add(home: &Path, entries: &[Cleaned]) -> io::Result<()> {
    let text: String = entries.iter().map(|e| format!("{}\t{}\t{}\n", e.time, e.category.key(), e.bytes)).collect();
    append(&file(home), &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_searches_and_threats() {
        let home = tempfile::tempdir().unwrap();
        let mut watch = load_watch(home.path());
        assert_eq!(watch, Watch::default());
        watch.add_search(home.path(), 10, 300).unwrap();
        watch.add_threats(home.path(), 20, vec!["MACOS.A".into(), "B".into()]).unwrap();
        watch.add_threats(home.path(), 25, Vec::new()).unwrap();
        watch.add_search(home.path(), 30, 200).unwrap();
        assert_eq!(watch, Watch { checked: 500, threats: vec![(20, "MACOS.A".into()), (20, "B".into())] });
        assert_eq!(load_watch(home.path()), watch);
    }

    #[test]
    fn remembers_room_made_in_clouds() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(load_freed(home.path()), []);
        let freed = |drive: &str, bytes| Freed { time: 10, drive: drive.into(), bytes };
        let all = [freed("Google Drive", 5), freed("Dropbox", 7)];
        add_freed(home.path(), &all).unwrap();
        assert_eq!(load_freed(home.path()), all);
    }

    #[test]
    fn remembers_every_cleanup() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(load(home.path()), []);
        let entry = |time, category, bytes| Cleaned { time, category, bytes };
        let (a, b) = (entry(10, Category::Logs, 5), entry(20, Category::Xcode, 7));
        add(home.path(), &[a]).unwrap();
        add(home.path(), &[b]).unwrap();
        fs::OpenOptions::new().append(true).open(file(home.path())).unwrap().write_all(b"broken line\n30\tno-such-kind\t1\n").unwrap();
        assert_eq!(load(home.path()), [a, b]);
    }

    #[test]
    fn every_category_has_its_own_key() {
        let keys: std::collections::HashSet<_> = Category::ALL.into_iter().map(Category::key).collect();
        assert_eq!(keys.len(), Category::ALL.len());
    }
}
