//! What Homebrew notes about the apps it put on this Mac: a folder `Caskroom/name` with links to them. While it is there
//! Homebrew takes the app for installed, and its next upgrade brings a removed app back.
use crate::machine::{Places, opened};
use std::path::{Path, PathBuf};

const ROOM: &str = "Caskroom";

pub(crate) struct Cask {
    pub folder: PathBuf,
    /// The folder of all of them.
    pub room: PathBuf,
    /// Where its links to apps lead.
    pub apps: Vec<PathBuf>,
    /// A command of it can be used without the app.
    serves: bool,
}

impl Cask {
    /// The name of its app, when every app it brought is gone. A disk that isn't connected may have one.
    pub fn orphan(&self) -> Option<String> {
        let gone = |app: &PathBuf| !app.starts_with("/Volumes") && app.symlink_metadata().is_err() && app.parent().is_some_and(Path::is_dir);
        let name = self.apps.first()?.file_stem()?.to_str()?;
        (!self.serves && self.apps.iter().all(gone)).then(|| name.to_owned())
    }
}

/// Whether something in this folder is such a note.
pub(crate) fn is_room(root: &Path) -> bool {
    root.ends_with(ROOM)
}

pub(crate) fn all(places: &Places) -> Vec<Cask> {
    let homes: &[&str] = if places.is_real() { &["/opt/homebrew", "/usr/local"] } else { &[] };
    homes.iter().flat_map(|home| read(Path::new(home))).collect()
}

/// Those that brought apps.
fn read(homebrew: &Path) -> Vec<Cask> {
    let room = homebrew.join(ROOM);
    let links: Vec<PathBuf> = ["bin", "sbin"].iter().flat_map(|f| opened(&homebrew.join(f))).filter_map(|l| l.read_link().ok()).collect();
    let cask = |folder: PathBuf| {
        let app = |path: PathBuf| path.extension().is_some_and(|e| e == "app").then_some(path);
        let inside: Vec<PathBuf> = opened(&folder).filter(|v| v.is_dir() && !v.is_symlink()).flat_map(|v| opened(&v)).filter_map(app).collect();
        // An app that lies here itself is no note.
        let apps: Vec<PathBuf> = inside.iter().map(|p| p.read_link().ok().filter(|to| to.is_absolute())).collect::<Option<_>>()?;
        let serves = links.iter().any(|to| to.starts_with(&folder));
        (!apps.is_empty()).then(|| Cask { folder, room: room.clone(), apps, serves })
    };
    opened(&room).filter(|f| f.is_dir() && !f.is_symlink()).filter_map(cask).collect()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::sys::link as symlink;
    use std::fs;

    #[test]
    fn a_note_without_its_app_is_left_over() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::sys::real(dir.path()).unwrap();
        let app = |name: &str| root.join("Applications").join(name);
        for there in ["Here.app", "One.app"] {
            fs::create_dir_all(app(there)).unwrap();
        }
        let note = |cask: &str, to: PathBuf| {
            let version = root.join("Caskroom").join(cask).join("1.0");
            fs::create_dir_all(&version).unwrap();
            symlink(&to, version.join(to.file_name().unwrap())).unwrap();
        };
        note("here", app("Here.app"));
        note("gone", app("Gone Too.app"));
        note("pair", app("One.app"));
        note("pair", app("Two.app"));
        note("tool", app("Tool.app"));
        note("away", "/Volumes/not connected/Away.app".into());
        note("elsewhere", root.join("no such folder/Else.app"));
        fs::create_dir_all(root.join("Caskroom/whole/1.0/Whole.app")).unwrap();
        fs::create_dir_all(root.join("Caskroom/font/1.0")).unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        symlink(root.join("Caskroom/tool/1.0/tool"), root.join("bin/tool")).unwrap();
        let mut all = read(&root);
        all.sort_by(|a, b| a.folder.cmp(&b.folder));
        let names: Vec<_> = all.iter().map(|c| c.folder.file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!(names, ["away", "elsewhere", "gone", "here", "pair", "tool"]);
        let left: Vec<_> = all.iter().filter_map(Cask::orphan).collect();
        assert_eq!(left, ["Gone Too"]);
        assert!(is_room(&all[0].room) && !is_room(&all[0].folder));
    }
}
