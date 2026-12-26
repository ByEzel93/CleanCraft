//! Undoing a cleanup: what it moved to the Trash goes back to where it was, as long as it still lies there. The lists of
//! the last cleanups are kept, so this works after a restart too.
use crate::apps::Piece;
use crate::history;
use crate::machine::ask_as_administrator;
use crate::progress::Progress;
use crate::remove::{RemoveError, did_move, put_back, way_back};
use cleancraft_core::Category;
use plist::{Dictionary, Value};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// So many cleanups are remembered.
const MOST: usize = 20;

/// One thing in the Trash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thrown {
    pub from: PathBuf,
    pub to: PathBuf,
    /// What the disk knows it by.
    number: u64,
    pub category: Category,
    pub bytes: u64,
}

impl Thrown {
    /// `None` for what must not come back: malware, and files of a cloud, which has a Trash of its own. What was deleted
    /// from the Trash can't.
    pub(crate) fn new(piece: &Piece, to: PathBuf, category: Category) -> Option<Self> {
        let stays = matches!(category, Category::Threats | Category::CloudFiles | Category::LocalCopies | Category::Trash);
        (!stays).then(|| Self { from: piece.path.clone(), to, number: piece.id.ino, category, bytes: piece.bytes })
    }

    /// Whether it still lies in the Trash.
    fn is_there(&self) -> bool {
        self.to.symlink_metadata().is_ok()
    }

    fn write(&self) -> Option<Value> {
        let mut out = Dictionary::new();
        out.insert("from".into(), self.from.to_str()?.into());
        out.insert("to".into(), self.to.to_str()?.into());
        out.insert("number".into(), self.number.into());
        out.insert("category".into(), self.category.key().into());
        out.insert("bytes".into(), self.bytes.into());
        Some(out.into())
    }

    fn read(value: &Value) -> Option<Self> {
        let all = value.as_dictionary()?;
        let text = |key: &str| all.get(key)?.as_string();
        let number = |key: &str| all.get(key)?.as_unsigned_integer();
        let category = text("category").and_then(|key| Category::ALL.into_iter().find(|c| c.key() == key))?;
        Some(Self { from: text("from")?.into(), to: text("to")?.into(), number: number("number")?, category, bytes: number("bytes")? })
    }
}

/// The cleanups that can be undone, by the time they have in the history.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Undo(BTreeMap<u64, Vec<Thrown>>);

fn file(home: &Path) -> PathBuf {
    crate::sys::own_folder(home).join("undo.plist")
}

impl Undo {
    pub(crate) fn load(home: &Path) -> Self {
        let read = |(time, things): (&String, &Value)| Some((time.parse().ok()?, things.as_array()?.iter().filter_map(Thrown::read).collect()));
        let all = Value::from_file(file(home)).ok().and_then(Value::into_dictionary).unwrap_or_default();
        Self(all.iter().filter_map(read).collect())
    }

    fn save(&self, home: &Path) -> io::Result<()> {
        let all: Dictionary = self.0.iter().map(|(time, things)| (time.to_string(), Value::Array(things.iter().filter_map(Thrown::write).collect()))).collect();
        let mut text = Vec::new();
        Value::Dictionary(all).to_writer_xml(&mut text).map_err(io::Error::other)?;
        history::replace(&file(home), &String::from_utf8_lossy(&text))
    }

    /// Adds one cleanup and lets go of old ones and of those whose things are all gone.
    pub(crate) fn add(&mut self, home: &Path, time: u64, thrown: Vec<Thrown>) -> io::Result<()> {
        if thrown.is_empty() {
            return Ok(());
        }
        self.0.entry(time).or_default().extend(thrown);
        self.0.retain(|_, things| things.iter().any(Thrown::is_there));
        while self.0.len() > MOST {
            self.0.pop_first();
        }
        self.save(home)
    }

    /// The last cleanup of which something still lies in the Trash: its time, how many things, and their size.
    pub(crate) fn last(&self) -> Option<(u64, usize, u64)> {
        let there = |things: &[Thrown]| things.iter().filter(|t| t.is_there()).fold((0, 0), |(n, bytes), t| (n + 1, bytes + t.bytes));
        self.0.iter().rev().map(|(time, things)| (*time, there(things))).find(|(_, (n, _))| *n > 0).map(|(time, (n, bytes))| (time, n, bytes))
    }

    pub(crate) fn of(&self, time: u64) -> Vec<Thrown> {
        self.0.get(&time).cloned().unwrap_or_default()
    }

    /// Forgets what went back and what is gone. What couldn't go back can be tried again.
    pub(crate) fn settle(&mut self, home: &Path, restored: &Restored) -> io::Result<()> {
        if let Some(things) = self.0.get_mut(&restored.time) {
            things.retain(|t| restored.failed.iter().any(|(f, why)| f == t && *why != RemoveError::Gone));
        }
        self.0.retain(|_, things| !things.is_empty());
        self.save(home)
    }
}

/// How undoing a cleanup went.
#[derive(Debug, Default)]
pub struct Restored {
    /// The cleanup it was about.
    pub time: u64,
    pub back: Vec<Thrown>,
    pub failed: Vec<(Thrown, RemoveError)>,
}

impl Restored {
    pub fn bytes(&self) -> u64 {
        self.back.iter().map(|t| t.bytes).sum()
    }
}

/// Puts things back, the last one first: a folder has to be there again before what was in it. What only an administrator
/// can move comes at the end; `question` is what macOS says when it asks for the password.
pub(crate) fn restore(time: u64, things: Vec<Thrown>, question: &str, progress: &Progress) -> Restored {
    let mut out = Restored { time, ..Restored::default() };
    progress.expect(things.len());
    for thing in things.into_iter().rev() {
        if progress.is_stopped() {
            break;
        }
        progress.look_at(&thing.from.to_string_lossy());
        match put_back(&thing.to, &thing.from, thing.number) {
            Ok(()) => out.back.push(thing),
            Err(why) => out.failed.push((thing, why)),
        }
        progress.step();
    }
    let (guarded, others): (Vec<_>, Vec<_>) = std::mem::take(&mut out.failed).into_iter().partition(|(_, why)| *why == RemoveError::NotAllowed);
    out.failed = others;
    let script = way_back(&guarded.iter().map(|(t, _)| (t.to.as_path(), t.from.as_path(), t.number)).collect::<Vec<_>>());
    let answer = if script.is_empty() || progress.is_stopped() { None } else { ask_as_administrator(&script, question, progress) };
    let declined = answer.as_ref().is_some_and(|(well, text)| !well && text.contains("(-128)"));
    for (n, (thing, why)) in guarded.into_iter().enumerate() {
        match &answer {
            Some((_, text)) if did_move(text, n) => out.back.push(thing),
            _ => out.failed.push((thing, if declined { RemoveError::NoPassword } else { why })),
        }
    }
    out
}

/// For use without a window: the last cleanup that can be undone, as [`Undo::last`] tells it.
pub fn undoable(home: &Path) -> Option<(u64, usize, u64)> {
    Undo::load(home).last()
}

/// Undoes the cleanup of this time and corrects the history.
pub fn undo(home: &Path, time: u64, question: &str, progress: &Progress) -> io::Result<Restored> {
    let mut all = Undo::load(home);
    let restored = restore(time, all.of(time), question, progress);
    history::correct(home, &restored)?;
    all.settle(home, &restored)?;
    Ok(restored)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::history::Cleaned;
    use crate::remove::FileId;
    use cleancraft_core::apps::Holds;
    use std::fs;

    #[test]
    fn a_cleanup_can_be_undone_as_long_as_it_lies_in_the_trash() {
        let t = tempfile::tempdir().unwrap();
        let home = crate::sys::real(t.path()).unwrap();
        let trash = home.join(".Trash");
        fs::create_dir_all(&trash).unwrap();
        let throw = |name: &str, category| {
            let (path, to) = (home.join(name), trash.join(name));
            fs::write(&path, name).unwrap();
            let piece = Piece { path: path.clone(), root: home.clone(), id: FileId::of(&path).unwrap(), bytes: 10, holds: Holds::Data };
            fs::rename(&path, &to).unwrap();
            Thrown::new(&piece, to, category)
        };
        assert_eq!(throw("virus", Category::Threats), None);
        let first = vec![throw("old", Category::Logs).unwrap()];
        let second: Vec<Thrown> = ["a", "tab\tname", "c", "d"].iter().filter_map(|n| throw(n, Category::AppCaches)).collect();
        let mut undo = Undo::load(&home);
        undo.add(&home, 5, first).unwrap();
        undo.add(&home, 9, second).unwrap();
        assert_eq!(undo, Undo::load(&home), "it is there after a restart too");
        assert_eq!(undo.last(), Some((9, 4, 40)));

        // One was emptied out of the Trash, another one made anew.
        fs::remove_file(trash.join("c")).unwrap();
        fs::write(home.join("d"), "new").unwrap();
        let done = restore(9, undo.of(9), "", &Progress::default());
        assert_eq!(done.bytes(), 20);
        assert_eq!(fs::read(home.join("tab\tname")).unwrap(), b"tab\tname");
        let why = |name: &str| done.failed.iter().find(|(t, _)| t.from.ends_with(name)).map(|f| f.1.clone());
        assert_eq!((why("c"), why("d")), (Some(RemoveError::Gone), Some(RemoveError::Taken)));

        let entry = |time, category, bytes| Cleaned { time, category, bytes };
        history::add(&home, &[entry(5, Category::Logs, 10), entry(9, Category::AppCaches, 40)]).unwrap();
        history::correct(&home, &done).unwrap();
        assert_eq!(history::load(&home), [entry(5, Category::Logs, 10), entry(9, Category::AppCaches, 20)]);

        undo.settle(&home, &done).unwrap();
        assert_eq!(undo.last(), Some((9, 1, 10)), "what was in the way can be tried again");
        fs::remove_file(home.join("d")).unwrap();
        let again = restore(9, undo.of(9), "", &Progress::default());
        undo.settle(&home, &again).unwrap();
        assert_eq!(undo.last(), Some((5, 1, 10)), "then comes the one before");
    }
}
