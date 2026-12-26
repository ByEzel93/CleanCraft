//! Parallel directory walker. How a folder is read and what a disk says is up to each system, see `sys`.

use crate::progress::Progress;
pub use crate::sys::list_dir;
use rayon::prelude::*;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    File,
    Dir,
    Symlink,
    Other,
}

#[derive(Debug)]
pub struct Entry<'a> {
    pub name: &'a OsStr,
    pub kind: Kind,
    pub dev: u64,
    pub ino: u64,
    /// Seconds since the Unix epoch.
    pub modified: i64,
    pub links: u32,
    /// Bytes allocated on disk, not logical length.
    pub allocated: u64,
    /// Logical length; 0 for folders.
    pub len: u64,
    pub is_mount: bool,
    /// The same for files that are clones of each other and share their room on disk; 0 for all others.
    pub clone: u64,
    /// Locked, or only in the cloud.
    pub held: bool,
    /// Only in the cloud. Of such a folder nobody has seen the inside on this Mac.
    pub online_only: bool,
    /// Somebody may run it, or, for a folder, open it.
    pub runs: bool,
}

impl Entry<'_> {
    /// It has a second name or a clone: removing only this one frees nothing.
    pub fn shares_room(&self) -> bool {
        self.links > 1 || self.clone != 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub bytes: u64,
    pub files: u64,
    /// Folders or entries that could not be read, usually for lack of permission.
    pub denied: u64,
    /// Entries that are locked or only in the cloud, and disks mounted in there.
    pub held: u64,
    /// Newest modification time seen, in Unix seconds.
    pub newest: i64,
}

impl Usage {
    pub(crate) fn merge(self, o: Self) -> Self {
        Self {
            bytes: self.bytes + o.bytes,
            files: self.files + o.files,
            denied: self.denied + o.denied,
            held: self.held + o.held,
            newest: self.newest.max(o.newest),
        }
    }
}

/// Measures trees in parallel. One walker counts what several files share once.
#[derive(Default)]
pub struct Walker {
    /// Files with more than one name, and clones, by disk and number.
    seen_links: Mutex<HashSet<(u64, u64)>>,
    seen_clones: Mutex<HashSet<(u64, u64)>>,
    files_done: AtomicU64,
    /// Items measured so far; also carries the request to stop.
    pub progress: Progress,
}

impl Walker {
    pub fn files_done(&self) -> u64 {
        self.files_done.load(Relaxed)
    }

    pub(crate) fn add_files(&self, files: u64) {
        self.files_done.fetch_add(files, Relaxed);
    }

    /// Lets everything be counted again.
    pub(crate) fn forget_links(&self) {
        for seen in [&self.seen_links, &self.seen_clones] {
            seen.lock().unwrap_or_else(PoisonError::into_inner).clear();
        }
    }

    /// Bytes this entry adds, or 0 if another link to it or a clone of it was already counted.
    pub fn count_file(&self, e: &Entry<'_>) -> u64 {
        let new = |seen: &Mutex<HashSet<_>>, id| seen.lock().unwrap_or_else(PoisonError::into_inner).insert((e.dev, id));
        let first = (e.links < 2 || new(&self.seen_links, e.ino)) && (e.clone == 0 || new(&self.seen_clones, e.clone));
        if first { e.allocated } else { 0 }
    }

    /// Total size below `path`. Stays on one volume and never follows symlinks.
    pub fn measure(&self, path: &Path) -> Usage {
        if self.progress.is_stopped() {
            return Usage::default();
        }
        let mut total = Usage::default();
        let mut dirs: Vec<PathBuf> = Vec::new();
        let listed = list_dir(path, |e| {
            total.held += u64::from(e.held || e.is_mount);
            if e.kind == Kind::Dir {
                if !e.is_mount {
                    dirs.push(path.join(e.name));
                }
            } else {
                total.files += 1;
                total.bytes += self.count_file(&e);
                total.newest = total.newest.max(e.modified);
            }
        });
        total.denied += listed.unwrap_or(1);
        self.add_files(total.files);
        dirs.par_iter().map(|d| self.measure(d)).reduce(Usage::default, Usage::merge).merge(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::{self, link as symlink};
    use std::fs;

    #[test]
    fn matches_lstat_and_ignores_links() {
        let t = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("big"), vec![1u8; 500_000]).unwrap();
        fs::create_dir_all(t.path().join("a/b")).unwrap();
        fs::write(t.path().join("a/one"), vec![1u8; 1_100_000]).unwrap();
        fs::write(t.path().join("a/b/çöp"), vec![1u8; 70_000]).unwrap();
        fs::hard_link(t.path().join("a/one"), t.path().join("a/again")).unwrap();
        symlink(outside.path(), t.path().join("escape")).unwrap();

        let blocks = |p: &str| sys::room(&fs::symlink_metadata(t.path().join(p)).unwrap());
        let usage = Walker::default().measure(t.path());
        assert_eq!(usage.bytes, blocks("a/one") + blocks("a/b/çöp") + blocks("escape"));
        assert_eq!(usage.files, 4);
        assert_eq!(usage.denied, 0);
        let mut lengths = Vec::new();
        list_dir(&t.path().join("a"), |e| lengths.push((e.name.to_owned(), e.len))).unwrap();
        lengths.sort();
        assert_eq!(lengths, [("again".into(), 1_100_000), ("b".into(), 0), ("one".into(), 1_100_000)]);
    }

    /// `cp -c` makes clones: files that share their room until one is changed.
    #[cfg(target_os = "macos")]
    #[test]
    fn clones_are_counted_once() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("a"), vec![1u8; 500_000]).unwrap();
        let one = Walker::default().measure(t.path()).bytes;
        for name in ["b", "c"] {
            let done = std::process::Command::new("/bin/cp").arg("-c").args([t.path().join("a"), t.path().join(name)]).status().unwrap();
            assert!(done.success());
        }
        fs::write(t.path().join("own"), vec![1u8; 500_000]).unwrap();
        assert_eq!(Walker::default().measure(t.path()).bytes, 2 * one);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn locked_files_are_noticed() {
        let t = tempfile::tempdir().unwrap();
        for name in ["open", "locked"] {
            fs::write(t.path().join(name), b"x").unwrap();
        }
        let lock = |flag: &str| std::process::Command::new("/usr/bin/chflags").arg(flag).arg(t.path().join("locked")).status().unwrap();
        assert!(lock("uchg").success());
        let mut found = Vec::new();
        list_dir(t.path(), |e| found.push((e.name.to_owned(), e.held))).unwrap();
        let held = Walker::default().measure(t.path()).held;
        assert!(lock("nouchg").success());
        found.sort();
        assert_eq!((found, held), (vec![("locked".into(), true), ("open".into(), false)], 1));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn reading_leaves_no_trace() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("a");
        fs::write(&path, b"x").unwrap();
        list_dir(t.path(), |_| {}).unwrap();
        // macOS notes the first reading after a change.
        let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        fs::File::open(&path).unwrap().set_times(fs::FileTimes::new().set_accessed(long_ago)).unwrap();
        fs::read(&path).unwrap();
        assert_eq!(sys::read(&fs::metadata(&path).unwrap()), 1_000_000);
    }

    #[test]
    fn lists_more_entries_than_one_buffer_holds() {
        let t = tempfile::tempdir().unwrap();
        for i in 0..5_000 {
            fs::write(t.path().join(format!("a-fairly-long-file-name-{i:06}")), b"").unwrap();
        }
        let mut names = HashSet::new();
        list_dir(t.path(), |e| {
            names.insert(e.name.to_owned());
        })
        .unwrap();
        assert_eq!(names.len(), 5_000);
    }

    #[test]
    fn refuses_a_symlinked_root() {
        let t = tempfile::tempdir().unwrap();
        let link = t.path().join("link");
        symlink("/usr", &link).unwrap();
        assert_eq!(Walker::default().measure(&link), Usage { denied: 1, ..Usage::default() });
    }
}
