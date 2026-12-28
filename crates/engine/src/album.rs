//! The pictures in the Photos app, asked from macOS. Nobody looks into the library's own folder: only Photos knows what
//! in there belongs together, and only it may change something. Nothing is loaded from iCloud.
use crate::photos::{Glance, Picture};
use crate::remove::FileId;
pub(crate) use own::Library;
#[cfg(target_os = "macos")]
pub(crate) use own::by_id;
use std::path::{Path, PathBuf};

/// Only Macs have the Photos app.
#[cfg_attr(target_os = "macos", path = "album/mac.rs")]
#[cfg_attr(not(target_os = "macos"), path = "album/none.rs")]
mod own;

/// Pictures in Photos have no place of their own. They are told apart by a path that no file can have, because nobody can
/// make a folder at the top of the disk: this one, how Photos calls the picture, and its name.
const ROOM: &str = "/Photos";

/// How Photos calls the picture with this path. `None` for files.
pub(crate) fn id_of(path: &Path) -> Option<&str> {
    path.strip_prefix(ROOM).ok()?.parent()?.to_str().filter(|id| !id.is_empty())
}

/// Whether this is a picture in the Photos app and not a file.
pub fn is_in_photos(path: &Path) -> bool {
    id_of(path).is_some()
}

/// A picture in the Photos app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asset {
    pub path: PathBuf,
    /// When it was changed last, so that nothing goes that is no longer what somebody saw.
    pub id: FileId,
    pub pixels: u64,
    pub bytes: u64,
    /// In Unix seconds.
    pub made: i64,
    /// A person gave it a heart.
    pub loved: bool,
    pub screenshot: bool,
}

impl Asset {
    #[cfg(any(test, target_os = "macos"))]
    pub fn place(id: &str, name: &str) -> PathBuf {
        let name = name.replace('/', ":");
        Path::new(ROOM).join(id).join(if matches!(name.as_str(), "" | "." | "..") { "Photo" } else { &name })
    }
}

/// Where pictures come from that aren't files.
pub(crate) trait Album: Sync {
    fn len(&self) -> usize;
    fn asset(&self, nth: usize) -> Option<Asset>;
    /// Upright, with a longer side of this many points. `None` when only a smaller version is on this Mac.
    fn picture(&self, nth: usize, longest: usize) -> Option<Picture>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Access {
    /// This program can't ask, because it isn't an app.
    #[default]
    Never,
    /// Nobody was asked so far.
    Unasked,
    Refused,
    Given,
}

/// What tells whether a file or a picture in Photos is still the one that was seen.
pub(crate) fn identity(path: &Path) -> Option<FileId> {
    let Some(id) = id_of(path) else { return FileId::of(path).ok() };
    own::stamp_of(id)
}

/// A picture in Photos, with a longer side of this many points.
pub(crate) fn glance(path: &Path, longest: usize) -> Option<Glance> {
    own::glance(id_of(path)?, longest)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::progress::Progress;

    /// Pictures that only the tests have.
    pub(crate) struct Made(pub Vec<(Asset, Picture)>);

    impl Album for Made {
        fn len(&self) -> usize {
            self.0.len()
        }
        fn asset(&self, nth: usize) -> Option<Asset> {
            self.0.get(nth).map(|a| a.0.clone())
        }
        fn picture(&self, nth: usize, longest: usize) -> Option<Picture> {
            let picture = &self.0.get(nth)?.1;
            (picture.width.max(picture.height) >= longest.min(200)).then(|| picture.clone())
        }
    }

    #[test]
    fn pictures_in_photos_have_a_place_no_file_has() {
        let place = Asset::place("1F2E-33/L0/001", "IMG 1/2.HEIC");
        assert_eq!(place, Path::new("/Photos/1F2E-33/L0/001/IMG 1:2.HEIC"));
        assert_eq!(id_of(&place), Some("1F2E-33/L0/001"));
        assert_eq!(id_of(&Asset::place("a", "..")), Some("a"));
        for file in ["/Photos", "/Photos/x", "/Users/me/Photos/a/b.heic", "/PhotosB/a/b"] {
            assert!(!is_in_photos(Path::new(file)), "{file}");
        }
    }

    /// Tests are no app, so macOS is never asked about anybody's pictures.
    #[test]
    fn only_an_app_looks_into_the_library() {
        let (library, access) = Library::open(&Progress::default());
        assert!(library.len() == 0 && access == Access::Never);
        assert_eq!(identity(&Asset::place("a", "b.heic")), None);
        assert!(identity(&std::env::temp_dir()).is_some());
    }
}
