//! macOS's own `sips` makes the small versions, so every format the Mac can open is read.
use super::Picture;
use crate::machine::ask;
use std::fs;
use std::path::Path;

const SIPS: &str = "/usr/bin/sips";

/// How many points wide and high each of these is, 0 where nobody can tell.
pub(super) fn sizes(paths: &[&Path]) -> Vec<[u64; 2]> {
    let names: Option<Vec<&str>> = paths.iter().map(|p| p.to_str()).collect();
    let told = names.and_then(|names| ask(SIPS, &[&["-g", "pixelWidth", "-g", "pixelHeight"], names.as_slice()].concat()));
    told.map(|(_, text)| pixels(&text)).filter(|s| s.len() == paths.len()).unwrap_or_else(|| vec![[0; 2]; paths.len()])
}

/// Makes small versions no longer than `side` in `folder`, which nothing else uses, and shows each to `see`.
pub(super) fn shrink(paths: &[&Path], side: usize, folder: &Path, mut see: impl FnMut(&Path, Picture)) {
    let (Some(out), Some(names)) = (folder.to_str(), paths.iter().map(|p| p.to_str()).collect::<Option<Vec<_>>>()) else { return };
    if paths.is_empty() || fs::create_dir(folder).is_err() {
        return;
    }
    // It answers with an error when one picture can't be read; the others are there all the same.
    if ask(SIPS, &[&["-s", "format", "bmp", "-Z", &side.to_string()], names.as_slice(), &["--out", out]].concat()).is_none() {
        return;
    }
    for path in paths {
        let Some(file) = small_name(path).map(|name| folder.join(name)) else { continue };
        if let Some(picture) = fs::read(&file).ok().and_then(|bytes| read(&bytes, side)) {
            see(path, picture);
        }
        let _ = fs::remove_file(file);
    }
}

/// The name `sips` gives the small version of a picture.
pub(super) fn small_name(path: &Path) -> Option<String> {
    Some(format!("{}.bmp", path.file_stem()?.to_str()?))
}

/// Reads `sips -g pixelWidth -g pixelHeight`: a line with the path, then one for each number.
fn pixels(text: &str) -> Vec<[u64; 2]> {
    let mut found: Vec<[u64; 2]> = Vec::new();
    for line in text.lines() {
        let told = [line.strip_prefix("  pixelWidth: "), line.strip_prefix("  pixelHeight: ")];
        if told == [None, None] {
            found.push([0; 2]);
        } else if let Some(last) = found.last_mut() {
            let number = |told: Option<&str>, before: u64| told.map_or(before, |n| n.trim().parse().unwrap_or(0));
            *last = [number(told[0], last[0]), number(told[1], last[1])];
        }
    }
    found
}

/// Reads the plain bitmaps `sips` writes: 24 or 32 bits a point, blue first, rows filled up to four bytes.
fn read(file: &[u8], longest: usize) -> Option<Picture> {
    let number = |at: usize| file.get(at..at + 4)?.try_into().ok().map(i32::from_le_bytes);
    let (start, width, height) = (usize::try_from(number(10)?).ok()?, usize::try_from(number(18)?).ok()?, number(22)?);
    let depth = match file.get(28..30)? {
        [24, 0] => 3,
        [32, 0] => 4,
        _ => return None,
    };
    let rows = height.unsigned_abs() as usize;
    if width == 0 || rows == 0 || width > longest || rows > longest || !file.starts_with(b"BM") {
        return None;
    }
    let mut rgb = Vec::with_capacity(width * rows * 3);
    for y in 0..rows {
        // A height below zero means that the first row is the top one.
        let row = if height < 0 { y } else { rows - 1 - y };
        let at = start.checked_add(row * (width * depth).next_multiple_of(4))?;
        for point in file.get(at..at + width * depth)?.chunks_exact(depth) {
            let [blue, green, red, alpha @ ..] = point else { return None };
            // What shows through is white, as on a page.
            let over = |c: u8| alpha.first().map_or(c, |a| (255 - (255 - u32::from(c)) * u32::from(*a) / 255) as u8);
            rgb.extend([over(*red), over(*green), over(*blue)]);
        }
    }
    Some(Picture { width, height: rows, rgb })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_read() {
        assert_eq!(pixels("/a b.jpg\n  pixelWidth: 30\n  pixelHeight: 20\n/c.jpg\n  pixelWidth: <nil>\n  pixelHeight: <nil>\n"), [[30, 20], [0, 0]]);
    }
}
