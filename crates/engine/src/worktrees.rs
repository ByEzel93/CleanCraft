//! Working copies that git put beside a repository, as people and AI tools make them for one task and then forget.
//! They are found through the repository, wherever they lie. One is only offered when git has everything in it: nothing
//! is changed or new, its last commit belongs to a branch, and nobody touched it for a week.
use crate::apps::Parts;
use crate::cleanup::{Item, usage};
use crate::machine::{Machine, ask};
use crate::protection::About;
use crate::remove::FileId;
use crate::walk::Walker;
use cleancraft_core::projects::builds;
use cleancraft_core::{Category, Safety};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const WEEK: i64 = 7 * 24 * 60 * 60;

/// Marks of something that isn't finished, in git's notes about a working copy. Repositories inside it have commits of
/// their own.
const UNFINISHED: &[&str] = &["locked", "modules", "rebase-merge", "rebase-apply", "sequencer", "MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "BISECT_LOG"];

/// macOS has a stand-in for git that asks to install the real one, so only a real one is run.
#[cfg(target_os = "macos")]
fn program() -> Option<&'static str> {
    static FOUND: OnceLock<Option<&'static str>> = OnceLock::new();
    const PLACES: [&str; 4] = [
        "/Library/Developer/CommandLineTools/usr/bin/git",
        "/Applications/Xcode.app/Contents/Developer/usr/bin/git",
        "/opt/homebrew/bin/git",
        "/usr/local/bin/git",
    ];
    *FOUND.get_or_init(|| PLACES.into_iter().find(|p| Path::new(p).exists()))
}

/// The git that a terminal would run. A folder that isn't named in full could be anywhere.
#[cfg(not(target_os = "macos"))]
fn program() -> Option<&'static str> {
    static FOUND: OnceLock<Option<String>> = OnceLock::new();
    let find = || {
        let folders = std::env::var_os("PATH")?;
        let places = std::env::split_paths(&folders).filter(|f| f.is_absolute()).map(|f| f.join(if cfg!(windows) { "git.exe" } else { "git" }));
        places.into_iter().find(|p| p.is_file())?.into_os_string().into_string().ok()
    };
    FOUND.get_or_init(find).as_deref()
}

/// Asks git about a working copy. It writes nothing and runs nothing that a repository may have set up.
fn git(top: &Path, args: &[&str]) -> Option<String> {
    let own = ["--no-optional-locks", "-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-C", top.to_str()?];
    ask(program()?, &[&own, args].concat()).filter(|a| a.0).map(|a| a.1)
}

/// The folder in which git keeps its notes about the working copy at `top`. `None` when the two don't belong together.
fn notes(top: &Path) -> Option<PathBuf> {
    let pointer = top.join(".git");
    let notes = crate::sys::real(&top.join(fs::read_to_string(&pointer).ok()?.strip_prefix("gitdir:")?.trim())).ok()?;
    let back = crate::sys::real(&notes.join(fs::read_to_string(notes.join("gitdir")).ok()?.trim())).ok()?;
    let is_second = notes.parent()?.file_name()? == "worktrees";
    (is_second && back == crate::sys::real(&pointer).ok()?).then_some(notes)
}

/// The name of its branch, or the start of the commit it is at, if git keeps that commit without this working copy.
fn branch(top: &Path, notes: &Path) -> Option<String> {
    let head = fs::read_to_string(notes.join("HEAD")).ok()?;
    let head = head.trim();
    let known = |args: &[&str]| git(top, &[&["for-each-ref", "--count=1", "--format=%(refname)"], args].concat()).is_some_and(|a| !a.trim().is_empty());
    if let Some(name) = head.strip_prefix("ref: ") {
        return known(&[name]).then(|| name.strip_prefix("refs/heads/").unwrap_or(name).to_owned());
    }
    known(&["--contains", head, "refs/heads", "refs/remotes", "refs/tags"]).then(|| head.chars().take(8).collect())
}

/// What git was told to overlook and no tool makes again, like `.env`. `None` when something in it is changed or new.
fn overlooked(top: &Path) -> Option<Vec<String>> {
    // Files whose changes git was told not to mention.
    let hushed = |line: &str| line.starts_with(|c: char| c.is_ascii_lowercase()) || line.strip_prefix("S ").is_some_and(|f| top.join(f).exists());
    if git(top, &["ls-files", "-v"])?.lines().any(hushed) {
        return None;
    }
    let answer = git(top, &["status", "--porcelain", "-z", "--untracked-files=normal", "--ignored=traditional", "--ignore-submodules=none"])?;
    let mut names = Vec::new();
    for entry in answer.split('\0').filter(|e| !e.is_empty()) {
        let name = entry.strip_prefix("!! ")?;
        let folder = name.strip_suffix('/').map(|f| f.rsplit('/').next().unwrap_or(f));
        let is_made = folder.is_some_and(|f| builds(f, |_| true).next().is_some());
        if !is_made && !name.ends_with(".DS_Store") {
            names.push(name.to_owned());
        }
    }
    Some(names)
}

/// The working copies of the repository at `top`, as far as they still exist.
pub(crate) fn of(top: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(top.join(".git/worktrees")) else { return Vec::new() };
    let place = |entry: PathBuf| crate::sys::real(entry.join(fs::read_to_string(entry.join("gitdir")).ok()?.trim()).parent()?).ok();
    entries.flatten().filter_map(|e| place(e.path())).collect()
}

/// Whether git has all that is in the working copy at `top`, and what it overlooks.
fn spare(top: &Path) -> Option<(String, Vec<String>)> {
    let notes = notes(top)?;
    if UNFINISHED.iter().any(|mark| notes.join(mark).symlink_metadata().is_ok()) {
        return None;
    }
    Some((branch(top, &notes)?, overlooked(top)?))
}

/// Looked at once more right before it goes.
pub(crate) fn is_spare(item: &Item) -> bool {
    let before = item.parts.as_ref().and_then(|p| p.about.as_ref());
    spare(&item.path).is_some_and(|(_, overlooked)| before == Some(&About::WorkingCopy { overlooked }))
}

/// The working copy at `top`, if it can go. `others` are all repositories and working copies that were found.
pub(crate) fn item(top: PathBuf, others: &[PathBuf], machine: &Machine, walker: &Walker, now: i64) -> Option<Item> {
    if walker.progress.is_stopped() || others.iter().any(|o| *o != top && o.starts_with(&top)) {
        return None;
    }
    let notes = notes(&top)?;
    // Every commit and every change of branch is written there.
    let log = notes.join("logs/HEAD").symlink_metadata().map_or(0, |m| crate::sys::changed(&m));
    let is_old = |last: i64| now - last > WEEK;
    is_old(log).then_some(())?;
    walker.progress.look_at(&top.to_string_lossy());
    let usage = usage(&top, &top.symlink_metadata().ok()?, walker);
    let last = usage.newest.max(log);
    is_old(last).then_some(())?;
    let (branch, overlooked) = spare(&top)?;
    // `…/shop/.git/worktrees/fix`
    let repository = notes.ancestors().nth(3)?.file_name()?.to_string_lossy().into_owned();
    Some(Item {
        root: top.parent()?.to_path_buf(),
        label: format!("{repository} · {branch}"),
        category: Category::Worktrees,
        safety: Safety::Review,
        in_use: machine.uses(&top),
        usage,
        id: FileId::of(&top).ok()?,
        kept: None,
        last_used: Some(last),
        picture: None,
        parts: Some(Box::new(Parts { about: Some(About::WorkingCopy { overlooked }), ..Parts::default() })),
        path: top,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn run(folder: &Path, args: &[&str]) {
        let own = ["-c", "user.name=A", "-c", "user.email=a@example.com", "-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main"];
        let out = Command::new(program().unwrap()).current_dir(folder).args(own).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    #[test]
    fn only_a_working_copy_that_git_has_everything_of_can_go() {
        let t = tempfile::tempdir().unwrap();
        let home = crate::sys::real(t.path()).unwrap();
        let shop = home.join("shop");
        fs::create_dir(&shop).unwrap();
        fs::write(shop.join("a.txt"), "a").unwrap();
        fs::write(shop.join(".gitignore"), ".env\nnode_modules\n").unwrap();
        for args in [&["init", "-q"][..], &["add", "."], &["commit", "-qm", "first"]] {
            run(&shop, args);
        }
        let names = ["done", "changed", "new", "own", "locked", "unborn"];
        for name in names {
            run(&shop, &["worktree", "add", "-q", "-b", name, home.join(".tool").join(name).to_str().unwrap()]);
        }
        run(&shop, &["worktree", "add", "-q", "--detach", home.join("loose").to_str().unwrap()]);
        let at = |name: &str| home.join(".tool").join(name);
        fs::write(at("changed").join("a.txt"), "b").unwrap();
        fs::write(at("new").join("b.txt"), "b").unwrap();
        fs::write(at("own").join(".env"), "KEY=1").unwrap();
        fs::create_dir(at("own").join("node_modules")).unwrap();
        fs::write(at("own").join("node_modules/x.js"), "x").unwrap();
        run(&shop, &["worktree", "lock", at("locked").to_str().unwrap()]);
        run(&at("unborn"), &["checkout", "-q", "--orphan", "empty"]);
        run(&at("unborn"), &["rm", "-rqf", "."]);

        let all = of(&shop);
        assert_eq!(all.len(), 7);
        let later = crate::now() as i64 + WEEK + 60;
        let found = |now: i64| {
            let mut found: Vec<Item> = all.iter().filter_map(|p| item(p.clone(), &all, &Machine::default(), &Walker::default(), now)).collect();
            // Not by the label: the start of a commit can be anything.
            found.sort_by(|a, b| a.path.file_name().cmp(&b.path.file_name()));
            found
        };
        assert_eq!(found(crate::now() as i64).len(), 0, "somebody has just made them");
        let items = found(later);
        let told: Vec<_> = items.iter().map(|i| (i.label.as_str(), i.path.file_name().unwrap().to_str().unwrap())).collect();
        assert_eq!([told[0], told[2]], [("shop · done", "done"), ("shop · own", "own")]);
        assert_eq!((told.len(), told[1].1), (3, "loose"), "its commit is on a branch");
        assert!(items.iter().all(|i| is_spare(i) && !i.selected_by_default()));
        assert_eq!(items[2].parts.as_ref().unwrap().about, Some(About::WorkingCopy { overlooked: vec![".env".into()] }));

        // Commits that nothing else leads to, and work that began after the scan.
        run(&home.join("loose"), &["commit", "-q", "--allow-empty", "-m", "only here"]);
        fs::write(at("done").join("later.txt"), "x").unwrap();
        fs::write(at("own").join(".env.local"), "x").unwrap();
        assert!(items.iter().all(|i| !is_spare(i)));
        // The repository itself is never one, and a copy that holds another repository isn't either.
        assert!(notes(&shop).is_none());
        let inner = at("done").join("inner");
        fs::remove_file(at("done").join("later.txt")).unwrap();
        assert!(item(at("done"), &[at("done"), inner], &Machine::default(), &Walker::default(), later).is_none());
        assert!(item(at("done"), &all, &Machine::default(), &Walker::default(), later).is_some());
    }
}
