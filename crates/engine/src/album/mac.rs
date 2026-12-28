//! The pictures in the Photos app, asked from macOS.
use super::{Access, Album, Asset};
use crate::icons;
use crate::photos::{Glance, Picture};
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
use std::rc::Rc;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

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

/// What tells whether a picture is still the one that was seen.
/// The picture with this name, with a longer side of this many points.
pub(super) fn glance(id: &str, longest: usize) -> Option<Glance> {
    autoreleasepool(|_| {
        let asset = all(&*by_id(&[id])?).into_iter().next()?;
        // SAFETY: only reads.
        let size = unsafe { [asset.pixelWidth() as u64, asset.pixelHeight() as u64] };
        let library = Library(vec![Held(asset)]);
        let Asset { bytes, made, .. } = library.asset(0)?;
        Some(Glance { picture: library.picture(0, longest), size, bytes, time: Some(made) })
    })
}

pub(super) fn stamp_of(id: &str) -> Option<FileId> {
    autoreleasepool(|_| all(&*by_id(&[id])?).first().map(|a| stamp(a)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn macos_says_how_large_pictures_are() {
        assert!(super::has_size());
    }
}
