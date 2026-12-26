//! Looking into one found folder: what lies in it takes its place in the results, so a person can take a part of it.
use crate::cleanup::{Item, usage};
use crate::machine::Machine;
use crate::remove::FileId;
use crate::walk::{Kind, Walker, list_dir};
use cleancraft_core::Category;
use rayon::prelude::{IntoParallelIterator, ParallelIterator};
use std::cmp::Reverse;

impl Item {
    /// Whether it is a folder of which a part can go without breaking the rest.
    pub fn can_open(&self) -> bool {
        let loose = matches!(self.category, Category::AppCaches | Category::Logs | Category::DevTools | Category::AiTools | Category::OldDownloads);
        loose && self.usage.files > 1 && self.kept.is_none() && self.parts.is_none()
    }
}

/// What lies directly in it, largest first. Each part keeps the rules of the whole. Links stay where they are, and so
/// does what holds nothing.
pub(crate) fn look(whole: &Item, machine: &Machine, walker: &Walker) -> Vec<Item> {
    let mut paths = Vec::new();
    let _ = list_dir(&whole.path, |e| {
        if matches!(e.kind, Kind::File | Kind::Dir) && !e.is_mount {
            paths.push(whole.path.join(e.name));
        }
    });
    let part = |path: std::path::PathBuf| {
        let meta = path.symlink_metadata().ok()?;
        let usage = usage(&path, &meta, walker);
        (usage.files > 0).then_some(())?;
        Some(Item {
            label: path.file_name()?.to_string_lossy().into_owned(),
            in_use: machine.uses(&path),
            usage,
            id: FileId::of(&path).ok()?,
            last_used: whole.last_used.map(|_| usage.newest),
            // The picture is that of the whole.
            picture: None,
            path,
            ..whole.clone()
        })
    };
    let mut parts: Vec<Item> = paths.into_par_iter().filter_map(part).collect();
    parts.sort_by(|a, b| (Reverse(a.usage.bytes), &a.path).cmp(&(Reverse(b.usage.bytes), &b.path)));
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::link as symlink;
    use crate::{Places, Prefs, scan};
    use std::fs;

    #[test]
    fn a_folder_is_split_into_what_lies_in_it() {
        let t = tempfile::tempdir().unwrap();
        let home = crate::sys::real(t.path()).unwrap();
        let cache = home.join("Library/Caches/com.example.a");
        fs::create_dir_all(cache.join("big/deep")).unwrap();
        fs::create_dir_all(cache.join("empty")).unwrap();
        fs::create_dir_all(home.join("Documents")).unwrap();
        fs::write(cache.join("big/deep/x"), [1; 90_000]).unwrap();
        fs::write(cache.join("small"), [1; 5_000]).unwrap();
        symlink(home.join("Documents"), cache.join("link")).unwrap();
        let report = scan(&Places::of(home.clone()), &Machine::default(), &Walker::default(), &Prefs::default());
        let whole = &report.items[0];
        assert!(whole.can_open() && whole.path == cache);
        let parts = look(whole, &Machine::default(), &Walker::default());
        let names: Vec<_> = parts.iter().map(|p| (p.label.as_str(), p.selected_by_default())).collect();
        assert_eq!(names, [("big", true), ("small", true)]);
        assert_eq!(parts.iter().map(|p| p.usage.bytes).sum::<u64>(), whole.usage.bytes);
        assert!(parts.iter().all(|p| p.root == whole.root) && !parts[1].can_open());
    }
}
