//! The icons macOS shows for files and apps, as small pictures.
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSBitmapImageRep, NSCompositingOperation, NSDeviceRGBColorSpace, NSGraphicsContext, NSImage, NSWorkspace};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::path::{Path, PathBuf};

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

/// The app that a name like `com.google.Chrome.helper` belongs to.
fn app_of(name: &str) -> Option<PathBuf> {
    let mut id = name;
    while id.matches('.').count() >= 2 {
        let found = NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(id));
        if let Some(path) = found.and_then(|url| url.path()) {
            return Some(PathBuf::from(path.to_string()));
        }
        id = id.rsplit_once('.')?.0;
    }
    None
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
            Self::Folder => Path::new("/private/var"),
            Self::Kind(_) => path,
        };
        let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(shown.to_str()?));
        autoreleasepool(|_| pixels(&image))
    }
}

fn pixels(image: &NSImage) -> Option<Vec<u8>> {
    canvas(image, SIDE, SIDE)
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

    #[test]
    fn files_get_a_face_and_a_picture() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let file = home.join("Notes.TXT");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(Face::of(&home), Some(Face::Folder));
        assert_eq!(Face::of(&file), Some(Face::Kind("txt".into())));
        assert_eq!(Face::of(&home.join("gone")), None);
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
