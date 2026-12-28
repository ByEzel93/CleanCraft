//! The icons of macOS.
use crate::sys;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSBitmapImageRep, NSCompositingOperation, NSDeviceRGBColorSpace, NSGraphicsContext, NSImage, NSWorkspace};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::path::{Path, PathBuf};

/// A folder without a picture of its own.
pub(super) const PLAIN_FOLDER: &str = "/private/var";

/// The app that a name like `com.google.Chrome.helper` belongs to.
pub(super) fn app_of(name: &str) -> Option<PathBuf> {
    let mut id = name;
    while id.matches('.').count() >= 2 {
        if let Some(path) = sys::app_with_id(id) {
            return Some(path);
        }
        id = id.rsplit_once('.')?.0;
    }
    None
}

/// Whether Finder shows this folder with a picture of its own. Asking macOS for each folder would take too long.
pub(super) fn is_special(path: &Path) -> bool {
    const TOP: [&str; 5] = ["/", "/Applications", "/Library", "/System", "/Users"];
    const HOME: [&str; 10] = ["Applications", "Desktop", "Documents", "Downloads", "Library", "Movies", "Music", "Pictures", "Public", "Sites"];
    let above = path.parent();
    let in_home = || above.and_then(Path::parent) == Some(Path::new("/Users")) && path.file_name().and_then(|n| n.to_str()).is_some_and(|n| HOME.contains(&n));
    let is_place = above.is_some_and(|a| a == Path::new("/Users") || a == Path::new("/Volumes"));
    TOP.iter().any(|top| path == Path::new(top)) || is_place || in_home() || path.join("Icon\r").symlink_metadata().is_ok()
}

/// Whether Finder shows this folder as a file, like the library of Photos.
pub(super) fn is_package(path: &Path) -> bool {
    // Without an ending it is a plain folder, which saves the question.
    let text = path.extension().and(path.to_str());
    text.is_some_and(|text| NSWorkspace::sharedWorkspace().isFilePackageAtPath(&NSString::from_str(text)))
}

/// The icon that Finder shows for this.
pub(super) fn picture(path: &Path, side: usize) -> Option<Vec<u8>> {
    let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path.to_str()?));
    autoreleasepool(|_| canvas(&image, side, side))
}

/// How many points the longer side of an image has.
pub(crate) fn points(image: &NSImage) -> usize {
    let own = image.representations().iter().map(|r| r.pixelsWide().max(r.pixelsHigh())).max().unwrap_or(0);
    let size = image.size();
    // Some don't say.
    usize::try_from(own).ok().filter(|p| *p > 0).unwrap_or(size.width.max(size.height) as usize)
}

/// An image with a longer side of this many points, on white: width, height, and red, green and blue of each point.
pub(crate) fn drawn(image: &NSImage, longest: usize) -> Option<(usize, usize, Vec<u8>)> {
    let size = image.size();
    let share = longest as f64 / size.width.max(size.height);
    if !share.is_finite() {
        return None;
    }
    let [width, height] = [size.width, size.height].map(|s| ((s * share).round() as usize).max(1));
    let points = canvas(image, width, height)?;
    // The colours were made darker by what shows through, so only the white behind is missing.
    let on_white = |p: &[u8; 4]| [p[0], p[1], p[2]].map(|c| c.saturating_add(255 - p[3]));
    Some((width, height, points.as_chunks::<4>().0.iter().flat_map(on_white).collect()))
}

/// The image over all of a new picture of this size: red, green, blue and what covers, for each point.
fn canvas(image: &NSImage, width: usize, height: usize) -> Option<Vec<u8>> {
    let [wide, high] = [width, height].map(|s| isize::try_from(s).ok());
    let (wide, high) = (wide?, high?);
    // SAFETY: without planes of ours the bitmap makes its own, and the numbers describe 8-bit RGBA without gaps.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            objc2::AnyThread::alloc(),
            std::ptr::null_mut(),
            wide,
            high,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            wide * 4,
            32,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
    let whole = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width as f64, height as f64));
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    image.drawInRect_fromRect_operation_fraction(whole, NSRect::ZERO, NSCompositingOperation::Copy, 1.0);
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    let data = bitmap.bitmapData();
    if data.is_null() {
        return None;
    }
    // SAFETY: the bitmap holds `height` rows of `width * 4` bytes, and it lives until the copy is made.
    Some(unsafe { std::slice::from_raw_parts(data, width * height * 4) }.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_becomes_points_on_white() {
        // Two points beside each other: red, and black that nobody sees.
        let mut file = b"BM\0\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0".to_vec();
        file.extend([2, 0, 0, 0, 1, 0, 0, 0, 1, 0, 24, 0]);
        file.extend([0; 24]);
        file.extend([0, 0, 255, 255, 255, 255, 0, 0]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("two.bmp");
        std::fs::write(&path, file).unwrap();
        let image = NSImage::initWithContentsOfFile(objc2::AnyThread::alloc(), &NSString::from_str(path.to_str().unwrap())).unwrap();
        assert_eq!(points(&image), 2);
        let (width, height, rgb) = drawn(&image, 40).unwrap();
        assert_eq!((width, height, rgb.len()), (40, 20, 2400));
        let at = |x: usize| rgb[x * 3..x * 3 + 3].to_vec();
        assert!(at(2)[0] > 200 && at(2)[1] < 60 && at(37).iter().all(|c| *c > 240), "{:?} {:?}", at(2), at(37));
    }
}
