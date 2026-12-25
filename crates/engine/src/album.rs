//! The pictures in the Photos app, asked from macOS. Nobody looks into the library's own folder: only Photos knows what
//! in there belongs together, and only it may change something. Nothing is loaded from iCloud.
use crate::icons;
use crate::photos::Picture;
use crate::progress::Progress;
use crate::remove::FileId;
use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::{ClassType, msg_send, sel};
use objc2_app_kit::NSImage;
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSSize, NSString, ns_string};
use objc2_photos::{
    PHAccessLevel, PHAsset, PHAssetMediaSubtype, PHAssetMediaType, PHAssetResource, PHAssetResourceType, PHAuthorizationStatus, PHFetchOptions, PHFetchResult,
    PHImageContentMode, PHImageManager, PHImageRequestOptions, PHImageRequestOptionsDeliveryMode, PHImageRequestOptionsResizeMode, PHPhotoLibrary,
};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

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

/// Asks nobody.
pub(crate) fn access() -> Access {
    // macOS ends a program that asks without saying why.
    if NSBundle::mainBundle().objectForInfoDictionaryKey(ns_string!("NSPhotoLibraryUsageDescription")).is_none() {
        return Access::Never;
    }
    // SAFETY: takes and gives plain numbers.
    match unsafe { PHPhotoLibrary::authorizationStatusForAccessLevel(PHAccessLevel::ReadWrite) } {
        PHAuthorizationStatus::NotDetermined => Access::Unasked,
        PHAuthorizationStatus::Authorized | PHAuthorizationStatus::Limited => Access::Given,
        _ => Access::Refused,
    }
}

/// Has macOS ask the person, once in the life of the app, and waits for the answer.
fn ask(progress: &Progress) -> Access {
    let (send, receive) = channel();
    let answer = RcBlock::new(move |_: PHAuthorizationStatus| {
        // Nobody listens any more when the scan was stopped.
        let _ = send.send(());
    });
    // SAFETY: the app says why it asks, see `access`. macOS keeps the block until it has called it.
    unsafe { PHPhotoLibrary::requestAuthorizationForAccessLevel_handler(PHAccessLevel::ReadWrite, &answer) };
    // Whoever doesn't answer still gets the rest of the scan.
    for _ in 0..600 {
        match receive.recv_timeout(Duration::from_millis(200)) {
            Err(RecvTimeoutError::Timeout) if !progress.is_stopped() => {}
            _ => break,
        }
    }
    access()
}

struct Held(Retained<PHAsset>);

// SAFETY: what Photos hands out never changes, and Apple lets every thread use it.
unsafe impl Send for Held {}
// SAFETY: the same.
unsafe impl Sync for Held {}

/// The library that macOS counts as the person's own.
#[derive(Default)]
pub(crate) struct Library(Vec<Held>);

impl Library {
    /// Its pictures, without hidden ones and the extra shots of a burst. The first time macOS asks the person.
    pub fn open(progress: &Progress) -> (Self, Access) {
        let access = match access() {
            Access::Unasked => ask(progress),
            known => known,
        };
        (if access == Access::Given { Self::read() } else { Self::default() }, access)
    }

    fn read() -> Self {
        autoreleasepool(|_| {
            // SAFETY: plain settings of a new object, and a question that only reads.
            let found = unsafe {
                let options = PHFetchOptions::new();
                options.setIncludeHiddenAssets(false);
                options.setIncludeAllBurstAssets(false);
                PHAsset::fetchAssetsWithMediaType_options(PHAssetMediaType::Image, Some(&options))
            };
            Self(all(&found).into_iter().map(Held).collect())
        })
    }
}

fn all(found: &PHFetchResult<PHAsset>) -> Vec<Retained<PHAsset>> {
    // SAFETY: every number is below the count, and a result never changes.
    unsafe { (0..found.count()).map(|nth| found.objectAtIndex(nth)).collect() }
}

/// Pictures by the names Photos gave them. Those that are gone or in "Recently Deleted" are left out.
pub(crate) fn by_id(ids: &[&str]) -> Option<Retained<PHFetchResult<PHAsset>>> {
    let names: Vec<Retained<NSString>> = ids.iter().map(|id| NSString::from_str(id)).collect();
    // Without the right to look, even asking would open macOS's question.
    // SAFETY: a list of texts, and a question that only reads.
    (access() == Access::Given).then(|| unsafe { PHAsset::fetchAssetsWithLocalIdentifiers_options(&NSArray::from_retained_slice(&names), None) })
}

fn stamp(asset: &PHAsset) -> FileId {
    // SAFETY: only reads.
    let changed = unsafe { asset.modificationDate() }.map_or(0.0, |d| d.timeIntervalSince1970());
    // No disk has the number 0. Thousandths of a second tell two changes in a row apart.
    FileId { dev: 0, ino: (changed * 1000.0) as i64 as u64 }
}

/// What tells whether a file or a picture in Photos is still the one that was seen.
pub(crate) fn identity(path: &Path) -> Option<FileId> {
    let Some(id) = id_of(path) else { return FileId::of(path).ok() };
    autoreleasepool(|_| all(&*by_id(&[id])?).first().map(|a| stamp(a)))
}

fn has_size() -> bool {
    PHAssetResource::class().instance_method(sel!(fileSize)).is_some_and(|m| m.return_type().to_bytes() == b"Q" && m.arguments_count() == 2)
}

/// The name of its file and what it takes with everything that belongs to it, like the film of a live photo.
fn files(asset: &PHAsset) -> (String, u64) {
    // SAFETY: only reads.
    let parts = unsafe { PHAssetResource::assetResourcesForAsset(asset) };
    let bytes = |part: &PHAssetResource| -> u64 {
        // Apple has the number but doesn't list it, so a macOS without it must do no harm.
        if !has_size() {
            return 0;
        }
        // SAFETY: `has_size` saw that this is there and gives this kind of number.
        unsafe { msg_send![part, fileSize] }
    };
    // SAFETY: only reads.
    let main = parts.iter().find(|p| unsafe { p.r#type() } == PHAssetResourceType::Photo).or_else(|| parts.firstObject());
    // SAFETY: only reads.
    let name = main.map(|p| unsafe { p.originalFilename() }.to_string()).unwrap_or_default();
    (name, parts.iter().map(|p| bytes(&p)).sum())
}

impl Album for Library {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn asset(&self, nth: usize) -> Option<Asset> {
        let asset = &self.0.get(nth)?.0;
        autoreleasepool(|_| {
            let (name, bytes) = files(asset);
            // SAFETY: only reads.
            unsafe {
                Some(Asset {
                    path: Asset::place(&asset.localIdentifier().to_string(), &name),
                    id: stamp(asset),
                    pixels: (asset.pixelWidth() * asset.pixelHeight()) as u64,
                    bytes,
                    made: asset.creationDate().map_or(0.0, |d| d.timeIntervalSince1970()) as i64,
                    loved: asset.isFavorite(),
                    screenshot: asset.mediaSubtypes().contains(PHAssetMediaSubtype::PhotoScreenshot),
                })
            }
        })
    }

    fn picture(&self, nth: usize, longest: usize) -> Option<Picture> {
        let asset = &self.0.get(nth)?.0;
        autoreleasepool(|_| {
            let found: Rc<RefCell<Option<Retained<NSImage>>>> = Rc::default();
            let keep = Rc::clone(&found);
            let done = RcBlock::new(move |image: *mut NSImage, _: *mut NSDictionary| {
                // SAFETY: macOS gives an image that lives during the call, or null.
                *keep.borrow_mut() = unsafe { Retained::retain(image) };
            });
            let side = longest as f64;
            // SAFETY: plain settings of a new object. The request is synchronous, so the block is called on this thread
            // before it returns.
            let whole = unsafe {
                let options = PHImageRequestOptions::new();
                options.setSynchronous(true);
                options.setNetworkAccessAllowed(false);
                options.setDeliveryMode(PHImageRequestOptionsDeliveryMode::HighQualityFormat);
                options.setResizeMode(PHImageRequestOptionsResizeMode::Exact);
                let manager = PHImageManager::defaultManager();
                manager.requestImageForAsset_targetSize_contentMode_options_resultHandler(
                    asset,
                    NSSize::new(side, side),
                    PHImageContentMode::AspectFit,
                    Some(&options),
                    &done,
                );
                asset.pixelWidth().max(asset.pixelHeight())
            };
            let image = found.borrow_mut().take()?;
            let has = icons::points(&image);
            // What is only in iCloud comes as a small version, which would look blurry next to a whole one.
            if has * 10 < longest.min(whole) * 9 {
                return None;
            }
            let (width, height, rgb) = icons::drawn(&image, longest)?;
            Some(Picture { width, height, rgb })
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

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
        assert_eq!(access(), Access::Never);
        let (library, access) = Library::open(&Progress::default());
        assert!(library.len() == 0 && access == Access::Never);
        assert_eq!(identity(&Asset::place("a", "b.heic")), None);
        assert!(identity(Path::new("/Applications")).is_some());
        assert!(has_size(), "this macOS doesn't say how large pictures are");
    }
}
