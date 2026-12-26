//! Reads pictures without the help of the system: the formats that cameras, phones, browsers and programs write most.
use super::Picture;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader};
use std::path::Path;

/// How many points each of these has, 0 where nobody can tell. Only the head of a file is read for it.
pub(super) fn points(paths: &[&Path]) -> Vec<u64> {
    let size = |path: &Path| ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_dimensions().ok();
    paths.iter().map(|p| size(p).map_or(0, |(width, height)| u64::from(width) * u64::from(height))).collect()
}

/// Makes small versions no longer than `side`, and shows each to `see`. Nothing is written, so the folder isn't needed.
pub(super) fn shrink(paths: &[&Path], side: usize, _: &Path, mut see: impl FnMut(&Path, Picture)) {
    for path in paths {
        if let Some(picture) = small(path, side as u32) {
            see(path, picture);
        }
    }
}

fn small(path: &Path, side: u32) -> Option<Picture> {
    let mut decoder = ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let turned = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let full = DynamicImage::from_decoder(decoder).ok()?;
    let mut small = if full.width().max(full.height()) > side { full.thumbnail(side, side) } else { full };
    small.apply_orientation(turned);
    let small = small.into_rgba8();
    // What shows through is white, as on a page.
    let over = |c: u8, alpha: u8| (255 - (255 - u32::from(c)) * u32::from(alpha) / 255) as u8;
    let rgb = small.pixels().flat_map(|p| [over(p.0[0], p.0[3]), over(p.0[1], p.0[3]), over(p.0[2], p.0[3])]).collect();
    Some(Picture { width: small.width() as usize, height: small.height() as usize, rgb })
}

/// Small versions aren't written, so no two can get in each other's way.
pub(super) fn small_name(path: &Path) -> Option<String> {
    Some(path.to_str()?.to_owned())
}
