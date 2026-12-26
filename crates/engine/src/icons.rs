//! The icons the system shows for files and apps, as small pictures.
use own::app_of;
#[cfg(target_os = "macos")]
pub(crate) use own::{drawn, points};
use std::path::{Path, PathBuf};

#[cfg_attr(target_os = "macos", path = "icons/mac.rs")]
#[cfg_attr(not(target_os = "macos"), path = "icons/none.rs")]
mod own;

/// The width and height of an [`Icon`], in points of the picture.
pub const SIDE: usize = 72;

/// What a file is shown with. Things that look the same share one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// The app a cache or a log belongs to, or an app itself.
    App(PathBuf),
    Folder,
    /// A file with this ending.
    Kind(String),
}

/// `com.google.Chrome.helper` as people know it: `Google Chrome · helper`. `None` when no installed app goes by that name.
pub(crate) fn known_name(id: &str) -> Option<String> {
    let app = app_of(id)?;
    let own = plist::Value::from_file(app.join("Contents/Info.plist")).ok()?.into_dictionary()?;
    let rest = id.get(own.get("CFBundleIdentifier")?.as_string()?.len()..)?.trim_start_matches('.');
    let name = app.file_stem()?.to_str()?;
    Some(if rest.is_empty() { name.to_owned() } else { format!("{name} · {rest}") })
}

impl Face {
    /// For a file, or for something below a folder with an app's name, like `Containers/com.example.app/Data/…`.
    pub fn of(path: &Path) -> Option<Self> {
        let bundle = |p: &&Path| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("app"));
        if let Some(app) = path.ancestors().find(bundle) {
            return Some(Self::App(app.to_path_buf()));
        }
        let library = path.ancestors().any(|p| p.ends_with("Library")) || path.starts_with("/private/var/folders");
        if library {
            let names = path.ancestors().filter_map(|p| p.file_name()?.to_str());
            if let Some(app) = names.take(5).find_map(app_of) {
                return Some(Self::App(app));
            }
        }
        Self::plain(path)
    }

    /// Only what the thing itself is, whoever it belongs to.
    pub fn plain(path: &Path) -> Option<Self> {
        let meta = path.symlink_metadata().ok()?;
        if meta.is_dir() {
            return Some(Self::Folder);
        }
        Some(Self::Kind(path.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default()))
    }

    /// The icon as red, green, blue and see-through values, [`SIDE`] by [`SIDE`], already multiplied.
    /// `path` is the file it is for.
    pub fn draw(&self, path: &Path) -> Option<Vec<u8>> {
        let shown = match self {
            Self::App(app) => app.as_path(),
            // A folder with a picture of its own shouldn't lend it to all others.
            Self::Folder => own::PLAIN_FOLDER.as_ref(),
            Self::Kind(_) => path,
        };
        own::picture(shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_get_a_face_and_a_picture() {
        let dir = tempfile::tempdir().unwrap();
        let home = crate::sys::real(dir.path()).unwrap();
        let file = home.join("Notes.TXT");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(Face::of(&home), Some(Face::Folder));
        assert_eq!(Face::of(&file), Some(Face::Kind("txt".into())));
        assert_eq!(Face::of(&home.join("gone")), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn apps_lend_their_picture_to_their_files() {
        let home = std::env::temp_dir();
        assert_eq!(Face::plain(Path::new("/System/Library/CoreServices/Finder.app/Contents")), Some(Face::Folder));
        assert_eq!(known_name("com.apple.finder.helper").as_deref(), Some("Finder · helper"));
        assert_eq!(known_name("com.example.nothing"), None);
        // Something of Finder, which every Mac has.
        let cache = Path::new("/Users/me/Library/Caches/com.apple.finder.helper/x");
        assert_eq!(Face::of(cache), Some(Face::App("/System/Library/CoreServices/Finder.app".into())));
        for face in [Face::Folder, Face::App("/System/Library/CoreServices/Finder.app".into())] {
            let picture = face.draw(&home).unwrap();
            assert!(picture.len() == SIDE * SIDE * 4 && picture.iter().any(|b| *b > 100), "{face:?}");
        }
    }
}
