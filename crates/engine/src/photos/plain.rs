//! Reads pictures without the help of the system: the formats that cameras, phones, browsers and programs write most.
use super::Picture;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, Rgb, RgbImage, RgbaImage};
use std::path::Path;

/// How many points wide and high each of these is, 0 where nobody can tell. Only the head of a file is read for it.
pub(super) fn sizes(paths: &[&Path]) -> Vec<[u64; 2]> {
    let size = |path: &Path| ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_dimensions().ok();
    paths.iter().map(|p| size(p).map_or([0; 2], |(width, height)| [u64::from(width), u64::from(height)])).collect()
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
    // A small file can claim to hold a huge picture, and running out of memory ends the program.
    let mut limits = Limits::default();
    limits.reserve(decoder.total_bytes()).ok()?;
    decoder.set_limits(limits).ok()?;
    let full = DynamicImage::from_decoder(decoder).ok()?;
    // Before it shrinks, or the colours that nobody sees would leak into those beside them.
    let full = if full.color().has_alpha() { on_white(&full.into_rgba8()) } else { full };
    let mut small = if full.width().max(full.height()) > side { full.thumbnail(side, side) } else { full };
    small.apply_orientation(turned);
    let small = small.into_rgb8();
    Some(Picture { width: small.width() as usize, height: small.height() as usize, rgb: small.into_raw() })
}

/// What shows through is white, as on a page.
fn on_white(picture: &RgbaImage) -> DynamicImage {
    let over = |c: u8, alpha: u8| (255 - (255 - u32::from(c)) * u32::from(alpha) / 255) as u8;
    RgbImage::from_fn(picture.width(), picture.height(), |x, y| {
        let [r, g, b, alpha] = picture.get_pixel(x, y).0;
        Rgb([r, g, b].map(|c| over(c, alpha)))
    })
    .into()
}

/// Small versions aren't written, so no two can get in each other's way.
pub(super) fn small_name(path: &Path) -> Option<String> {
    Some(path.to_str()?.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn hidden_colours_stay_hidden() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        // Every second column is red that nobody sees.
        RgbaImage::from_fn(64, 64, |x, _| if x % 2 == 0 { Rgba([255, 0, 0, 0]) } else { Rgba([0, 0, 0, 255]) }).save(&path).unwrap();
        let picture = small(&path, 16).unwrap();
        assert_eq!((picture.width, picture.height, picture.rgb.len()), (16, 16, 16 * 16 * 3));
        assert!(picture.rgb.as_chunks::<3>().0.iter().all(|[r, g, b]| r == g && g == b), "only shades of grey");
    }

    #[test]
    fn a_small_file_cannot_ask_for_all_memory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.bmp");
        RgbImage::new(8, 8).save(&path).unwrap();
        assert!(small(&path, 16).is_some());
        // The size stands in the head of the file: 20,000 points each way.
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[18..22].copy_from_slice(&20_000_u32.to_le_bytes());
        bytes[22..26].copy_from_slice(&20_000_u32.to_le_bytes());
        std::fs::write(&path, bytes).unwrap();
        assert!(small(&path, 16).is_none() && sizes(&[&path]) == [[20_000, 20_000]]);
    }
}
