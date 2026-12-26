//! Finds what tools have built inside projects: packages, programs and caches the same tool makes again.
use crate::cleanup::{Item, usage};
use crate::machine::Machine;
use crate::remove::FileId;
use crate::walk::{Kind, Walker, list_dir};
use cleancraft_core::projects::{builds, is_tracked};
use cleancraft_core::{Category, Safety};
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Less isn't worth building again.
const SMALLEST: u64 = 1_000_000;
/// How deep below the home folder projects are looked for.
const DEEPEST: usize = 7;
/// Folders of the home folder that hold other things. Hidden ones belong to programs.
const OTHERS: &[&str] = &["Library", "Applications", "Movies", "Music", "Pictures", "Public", "AppData", "scoop", "snap"];
/// Folders that look like one file to a person.
const BUNDLES: &[&str] = &["app", "bundle", "framework", "photoslibrary", "xcodeproj", "xcworkspace", "xcarchive"];

/// What a look through projects finds.
#[derive(Default)]
pub(crate) struct Found {
    /// Folders that tools filled.
    pub builds: BTreeSet<PathBuf>,
    /// The tops of git's repositories.
    pub repositories: Vec<PathBuf>,
}

impl Found {
    fn merge(mut self, mut other: Self) -> Self {
        self.builds.append(&mut other.builds);
        self.repositories.append(&mut other.repositories);
        self
    }
}

fn search(folder: &Path, home: &Path, depth: usize, walker: &Walker) -> Found {
    let (mut folders, mut files, mut newer) = (Vec::new(), Vec::new(), Vec::new());
    // What can't be read is somebody else's, or another scan says so.
    let _ = list_dir(folder, |e| {
        let Some(name) = e.name.to_str().map(str::to_owned) else { return };
        match e.kind {
            Kind::Dir if !e.is_mount && !e.online_only => folders.push(name),
            Kind::File => files.push(name),
            _ => {}
        }
    });
    let mut found = Found::default();
    if folders.iter().any(|f| f == ".git") {
        found.repositories.push(folder.to_path_buf());
    }
    for name in folders {
        let path = folder.join(&name);
        // Nothing in the home folder itself: too much is beside it.
        let built = folder != home && builds(&name, |f| files.iter().any(|x| x == f)).any(|b| b.inside.is_none_or(|i| path.join(i).exists()));
        let bundle = path.extension().is_some_and(|x| BUNDLES.iter().any(|b| x.eq_ignore_ascii_case(b)));
        if built {
            found.builds.insert(path);
        } else if !name.starts_with('.') && !bundle && name != "node_modules" && !(folder == home && OTHERS.contains(&&*name)) {
            newer.push(path);
        }
    }
    if depth < DEEPEST && !walker.progress.is_stopped() {
        return newer.par_iter().map(|f| search(f, home, depth + 1, walker)).reduce(Found::default, Found::merge).merge(found);
    }
    found
}

/// The folder in which git keeps its notes about the repository `project` lies in, and the top of that repository.
fn repository(project: &Path, home: &Path) -> Option<(PathBuf, PathBuf)> {
    let top = project.ancestors().take_while(|p| p.starts_with(home)).find(|p| p.join(".git").symlink_metadata().is_ok())?;
    let git = top.join(".git");
    // Of a second working copy, or of a repository inside another one, only a pointer is there.
    let notes = match fs::read_to_string(&git) {
        Ok(text) => top.join(text.strip_prefix("gitdir:")?.trim()),
        Err(_) => git,
    };
    Some((notes, top.to_path_buf()))
}

/// Whether git keeps something in it. Not knowing counts as yes.
fn is_kept(path: &Path, repository: Option<&(PathBuf, PathBuf)>) -> bool {
    let Some((notes, top)) = repository else { return false };
    let Some(folder) = crate::sys::inside(top, path) else { return true };
    match fs::read(notes.join("index")) {
        Ok(index) => is_tracked(&index, &folder).unwrap_or(true),
        Err(e) => e.kind() != ErrorKind::NotFound || !notes.is_dir(),
    }
}

/// When somebody last worked on the project, as its own files and git's notes tell.
fn last_work(project: &Path, notes: Option<&Path>) -> Option<i64> {
    let mut last = None;
    let _ = list_dir(project, |e| {
        if e.kind == Kind::File && e.name != ".DS_Store" {
            last = last.max(Some(e.modified));
        }
    });
    let log = notes.and_then(|n| n.join("logs/HEAD").symlink_metadata().ok());
    last.max(log.map(|m| crate::sys::changed(&m)))
}

/// Measures one of the folders that [`find`] found.
pub(crate) fn item(path: PathBuf, home: &Path, machine: &Machine, walker: &Walker) -> Option<Item> {
    if walker.progress.is_stopped() {
        return None;
    }
    let project = path.parent()?.to_path_buf();
    let repository = repository(&project, home);
    let label = format!("{} · {}", project.file_name()?.to_string_lossy(), path.file_name()?.to_string_lossy());
    walker.progress.look_at(&label);
    let usage = usage(&path, &path.symlink_metadata().ok()?, walker);
    (usage.bytes >= SMALLEST).then_some(())?;
    Some(Item {
        in_use: machine.uses(&project),
        label,
        category: Category::Projects,
        safety: Safety::Review,
        usage,
        id: FileId::of(&path).ok()?,
        kept: None,
        last_used: last_work(&project, repository.as_ref().map(|r| r.0.as_path())),
        picture: None,
        parts: None,
        root: project,
        path,
    })
}

/// Everything in `folder`, which is the home folder or lies in it. What git keeps is not among the builds.
pub(crate) fn find(folder: &Path, home: &Path, walker: &Walker) -> Found {
    let free = |path: &PathBuf| path.parent().is_some_and(|project| !is_kept(path, repository(project, home).as_ref()));
    let found = search(folder, home, 0, walker);
    Found { builds: found.builds.into_par_iter().filter(free).collect(), ..found }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(path: PathBuf, size: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![7; size]).unwrap();
    }

    fn scan(home: &Path) -> Vec<Item> {
        let walker = Walker::default();
        find(home, home, &walker).builds.into_iter().filter_map(|p| item(p, home, &Machine::default(), &walker)).collect()
    }

    #[test]
    fn only_what_a_project_can_make_again_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let home = crate::sys::real(dir.path()).unwrap();
        let big = 1_500_000;
        // A project, one without its file, the home folder itself, a small one and one inside another.
        for file in
            ["work/shop/package.json", "work/shop/web/package.json", "package.json", "tiny/package.json", "Library/x/package.json", "AppData/x/package.json"]
        {
            put(home.join(file), 10);
        }
        for folder in ["work/shop", "work/shop/web", "work/loose", "", "Library/x", "AppData/x", "work/shop/node_modules/inner"] {
            put(home.join(folder).join("node_modules/a/b.js"), big);
        }
        put(home.join("work/shop/node_modules/inner/package.json"), 10);
        put(home.join("tiny/node_modules/a.js"), 10);
        // Without the mark of the tool it is just a folder called `target`.
        put(home.join("work/rust/Cargo.toml"), 10);
        put(home.join("work/rust/target/debug/x"), big);
        put(home.join("work/shop/dist/x.js"), big);
        let names = |items: &[Item]| items.iter().map(|i| i.label.clone()).collect::<BTreeSet<_>>();

        let found = scan(&home);
        assert_eq!(names(&found), BTreeSet::from(["shop · node_modules".to_owned(), "web · node_modules".into()]));
        assert!(found.iter().all(|i| !i.selected_by_default() && i.removable() && i.last_used.is_some() && Some(&*i.root) == i.path.parent()));

        put(home.join("work/rust/target/CACHEDIR.TAG"), 10);
        assert!(names(&scan(&home)).contains("rust · target"));
    }

    #[test]
    fn what_git_keeps_stays() {
        let dir = tempfile::tempdir().unwrap();
        let home = crate::sys::real(dir.path()).unwrap();
        let project = home.join("work/site");
        put(project.join("package.json"), 10);
        put(project.join("node_modules/a.js"), 1_500_000);
        let count = || scan(&home).len();
        assert_eq!(count(), 1);
        // A repository without an index has no files yet.
        fs::create_dir_all(home.join("work/.git")).unwrap();
        assert_eq!(count(), 1);
        put(home.join("work/.git/index"), 100);
        assert_eq!(count(), 0, "an index nobody can read says nothing");
        let git = |args: &[&str]| std::process::Command::new("git").current_dir(home.join("work")).args(args).output().unwrap().status.success();
        fs::remove_dir_all(home.join("work/.git")).unwrap();
        assert!(git(&["init", "-q"]) && git(&["add", "site/package.json"]));
        assert_eq!(count(), 1);
        assert!(git(&["add", "-f", "site/node_modules"]));
        assert_eq!(count(), 0);
        assert!(git(&["update-index", "--index-version", "4"]));
        assert_eq!(count(), 0);
        assert!(git(&["rm", "-rq", "--cached", "site/node_modules"]));
        assert_eq!(count(), 1);
    }
}
