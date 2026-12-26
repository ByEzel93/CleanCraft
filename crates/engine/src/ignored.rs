//! What a person never wants to see in a list again. One line each: the list it was hidden from and its path, parted
//! by a tab, in `ignored.tsv` in CleanCraft's own folder.
use crate::cleanup::Report;
use crate::startup::Startup;
use cleancraft_core::{Category, Safety};
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Where something was hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shelf {
    Files(Category),
    /// Chosen by hand in the settings.
    Other,
    /// An app whose updates nobody wants to hear about.
    Updates,
    /// Something that starts by itself.
    Startup,
}

impl Shelf {
    fn key(self) -> &'static str {
        match self {
            Self::Files(category) => category.key(),
            Self::Other => "other",
            Self::Updates => "updates",
            Self::Startup => "startup",
        }
    }

    fn of(key: &str) -> Option<Self> {
        match key {
            "other" => Some(Self::Other),
            "updates" => Some(Self::Updates),
            "startup" => Some(Self::Startup),
            _ => Category::ALL.into_iter().find(|c| c.key() == key).map(Self::Files),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ignored(BTreeSet<(Shelf, PathBuf)>);

fn file(home: &Path) -> PathBuf {
    crate::sys::own_folder(home).join("ignored.tsv")
}

impl Ignored {
    pub fn load(home: &Path) -> Self {
        let parse = |line: &str| line.split_once('\t').and_then(|(key, path)| Some((Shelf::of(key)?, PathBuf::from(path))));
        Self(fs::read_to_string(file(home)).unwrap_or_default().lines().filter_map(parse).collect())
    }

    pub fn save(&self, home: &Path) -> io::Result<()> {
        let text: String = self.0.iter().map(|(shelf, path)| format!("{}\t{}\n", shelf.key(), path.display())).collect();
        crate::history::replace(&file(home), &text)
    }

    /// False for a path that a line of text can't hold.
    pub fn add(&mut self, shelf: Shelf, path: PathBuf) -> bool {
        path.to_str().is_some_and(|p| !p.contains(['\n', '\r'])) && self.0.insert((shelf, path))
    }

    pub fn remove(&mut self, shelf: Shelf, path: &Path) {
        self.0.remove(&(shelf, path.to_path_buf()));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn iter(&self) -> impl Iterator<Item = (Shelf, &Path)> {
        self.0.iter().map(|(shelf, path)| (*shelf, path.as_path()))
    }

    fn holds(&self, shelf: Shelf, path: &Path) -> bool {
        self.0.contains(&(shelf, path.to_path_buf()))
    }

    /// Takes out what was hidden. A file stays hidden from every list, whichever would show it, and so does what is in a
    /// hidden folder. A threat is only hidden if it, or a folder it lies in, was hidden as one.
    pub fn hide(&self, report: &mut Report) {
        if self.0.is_empty() {
            return;
        }
        let threats = Shelf::Files(Category::Threats);
        let files: Vec<&Path> = self.iter().filter(|(s, _)| *s == Shelf::Other || (matches!(s, Shelf::Files(_)) && *s != threats)).map(|(_, p)| p).collect();
        let known: Vec<&Path> = self.iter().filter(|(s, _)| *s == threats).map(|(_, p)| p).collect();
        report.items.retain(|i| match i.category {
            Category::Threats => !known.iter().any(|f| i.path.starts_with(f)),
            _ => !files.iter().any(|f| i.path.starts_with(f)),
        });
        for item in &mut report.items {
            // It would take the hidden one with it.
            if item.category != Category::Threats && files.iter().any(|f| f.starts_with(&item.path)) {
                item.safety = Safety::Review;
            }
        }
        report.updates.retain(|u| !self.holds(Shelf::Updates, &u.path));
    }

    pub fn hide_startup(&self, found: &mut Startup) {
        found.logins.retain(|l| !self.holds(Shelf::Startup, &l.path));
        found.agents.retain(|a| !self.holds(Shelf::Startup, &a.path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::scan;
    use crate::machine::{Machine, Places};
    use crate::prefs::Prefs;
    use crate::walk::Walker;

    #[test]
    fn hidden_things_stay_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let home = crate::sys::real(dir.path()).unwrap();
        for name in ["Logs/a", "Logs/b", "Logs/c/inner", "Caches/com.example.a/x"] {
            let path = home.join("Library").join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, [1; 9000]).unwrap();
        }
        let mut ignored = Ignored::load(&home);
        assert_eq!(ignored, Ignored::default());
        let logs = Shelf::Files(Category::Logs);
        assert!(ignored.add(logs, home.join("Library/Logs/a")));
        assert!(ignored.add(Shelf::Files(Category::LargeFiles), home.join("Library/Logs/c/inner")));
        assert!(!ignored.add(logs, home.join("two\nlines")));
        assert!(ignored.add(Shelf::Updates, home.join("Library/Logs/b")));
        assert!(ignored.add(Shelf::Other, home.join("Library/Caches")));
        ignored.save(&home).unwrap();
        assert_eq!(Ignored::load(&home), ignored);

        let places = Places { home: home.clone(), user_cache: None, real: false };
        let mut report = scan(&places, &Machine::default(), &Walker::default(), &Prefs::default());
        assert!(report.items.iter().any(|i| i.category == Category::AppCaches));
        ignored.hide(&mut report);
        assert!(!report.items.iter().any(|i| i.category == Category::AppCaches));
        let logs: Vec<_> = report.items.iter().filter(|i| i.category == Category::Logs).map(|i| (i.label.as_str(), i.safety)).collect();
        assert_eq!(logs, [("b", Safety::Safe), ("c", Safety::Review)]);
        ignored.clear();
        ignored.save(&home).unwrap();
        assert_eq!(Ignored::load(&home).iter().count(), 0);
    }
}
