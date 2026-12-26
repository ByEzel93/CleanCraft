//! Finds pictures that show the same thing: shots taken one after the other, and smaller or edited
//! versions of one. macOS's own `sips` makes a small upright version of each picture, so every format
//! the Mac can open is read, and the comparing is done here on those small ones.
use crate::album::{Album, Asset};
use crate::machine::{Machine, ask};
use crate::progress::Progress;
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The longer side of a small picture.
const SMALL: usize = 96;
/// Pictures given to one `sips`. Starting it costs as much as a few pictures.
const BATCH: usize = 16;

/// A small upright version of a picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    /// Red, green and blue of each point, from the top left.
    pub rgb: Vec<u8>,
}

impl Picture {
    /// Reads the plain bitmaps `sips` writes: 24 or 32 bits a point, blue first, rows filled up to four bytes.
    fn from_bmp(file: &[u8], longest: usize) -> Option<Self> {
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
        Some(Self { width, height: rows, rgb })
    }

    /// The part of the picture between these shares of its width and height.
    fn part(&self, [left, top]: [f32; 2], share: f32) -> Self {
        let (width, height) = ((self.width as f32 * share) as usize, (self.height as f32 * share) as usize);
        let (x, y) = ((self.width as f32 * left).round() as usize, (self.height as f32 * top).round() as usize);
        let rows = self.rgb.chunks(self.width * 3).skip(y).take(height);
        Self { width, height, rgb: rows.flat_map(|row| row.iter().skip(x * 3).take(width * 3)).copied().collect() }
    }

    /// The mean colour of each field when the picture is parted into `across` by `down` of them.
    fn fields(&self, across: usize, down: usize) -> Vec<[f32; 3]> {
        let mut sums = vec![([0.0_f32; 3], 0.0_f32); across * down];
        for (i, point) in self.rgb.as_chunks::<3>().0.iter().enumerate() {
            let (x, y) = (i % self.width, i / self.width);
            let field = (y * down / self.height) * across + x * across / self.width;
            if let Some((sum, count)) = sums.get_mut(field) {
                sum.iter_mut().zip(point).for_each(|(s, c)| *s += f32::from(*c));
                *count += 1.0;
            }
        }
        sums.into_iter().map(|(sum, count)| sum.map(|s| s / count.max(1.0))).collect()
    }
}

fn grey([r, g, b]: [f32; 3]) -> f32 {
    0.299 * r + 0.587 * g + 0.114 * b
}

/// Light and dark in 24 by 24 fields, made comparable: mean 0, length 1. `None` for a picture with next
/// to nothing on it: everything plain looks alike.
fn light(picture: &Picture) -> Option<Vec<f32>> {
    const FINE: usize = 24;
    let fields: Vec<f32> = picture.fields(FINE, FINE).into_iter().map(grey).collect();
    let mean = fields.iter().sum::<f32>() / fields.len() as f32;
    let length = fields.iter().map(|l| (l - mean).powi(2)).sum::<f32>().sqrt();
    // The fields differ by at least 5 of 255 on average.
    (length >= 5.0 * FINE as f32).then(|| fields.into_iter().map(|l| (l - mean) / length).collect())
}

/// 1 for the same light and dark, 0 for nothing in common.
fn match_of(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// What two pictures are compared by.
struct Look {
    /// Where it gets brighter from left to right, and from top to bottom.
    steps: [u64; 2],
    light: Vec<f32>,
    /// The colours of 4 by 4 fields.
    colors: Vec<[f32; 3]>,
    /// Width divided by height.
    shape: f32,
}

impl Look {
    /// `None` for a picture that is plain or no wider than a line.
    fn of(picture: &Picture) -> Option<Self> {
        if picture.width.min(picture.height) < 30 {
            return None;
        }
        let bits = |fields: Vec<f32>, across: usize, next: usize| {
            let brighter = |i: &usize| matches!((fields.get(*i), fields.get(i + next)), (Some(a), Some(b)) if b > a);
            let cells = (0..fields.len()).filter(|i| if next == 1 { i % across + 1 < across } else { i + next < fields.len() });
            cells.fold(0_u64, |bits, i| bits << 1 | u64::from(brighter(&i)))
        };
        let greys = |across, down| picture.fields(across, down).into_iter().map(grey).collect();
        Some(Self {
            steps: [bits(greys(9, 8), 9, 1), bits(greys(8, 9), 8, 8)],
            light: light(picture)?,
            colors: picture.fields(4, 4),
            shape: picture.width as f32 / picture.height as f32,
        })
    }
}

/// The best match of the middle of `a` with a part of `b` up to a twentieth of the picture away. The hand
/// moves that much between two shots.
fn moved_match(a: &Picture, b: &Picture) -> f32 {
    const SHARE: f32 = 0.9;
    let Some(middle) = light(&a.part([0.05, 0.05], SHARE)) else { return 0.0 };
    let places = (0..49).map(|i| [(i % 7) as f32 / 60.0, (i / 7) as f32 / 60.0]);
    places.filter_map(|at| light(&b.part(at, SHARE))).map(|other| match_of(&middle, &other)).fold(0.0, f32::max)
}

struct Shot<'a> {
    path: PathBuf,
    /// Of one in the Photos app it is made again when it is needed: a library can hold a hundred thousand.
    picture: OnceLock<Option<Arc<Picture>>>,
    look: Look,
    pixels: u64,
    len: u64,
    /// It is in the Photos app, there with this number.
    held: Option<(&'a dyn Album, usize)>,
    loved: bool,
    screenshot: bool,
}

impl<'a> Shot<'a> {
    fn held(album: &'a dyn Album, nth: usize) -> Option<(Self, Asset)> {
        let look = Look::of(&album.picture(nth, SMALL)?)?;
        let asset = album.asset(nth)?;
        let shot = Self {
            path: asset.path.clone(),
            picture: OnceLock::new(),
            look,
            pixels: asset.pixels,
            len: asset.bytes,
            held: Some((album, nth)),
            loved: asset.loved,
            screenshot: asset.screenshot,
        };
        Some((shot, asset))
    }

    fn picture(&self) -> Option<&Arc<Picture>> {
        self.picture.get_or_init(|| self.held.and_then(|(album, nth)| album.picture(nth, SMALL)).map(Arc::new)).as_ref()
    }

    /// The limits were set with real pictures: different pages and screenshots of one layout reach a match
    /// of 0.92, pictures of the same thing start at 0.95. The checks go from quick to slow.
    fn is_like(&self, other: &Self) -> bool {
        let (a, b) = (&self.look, &other.look);
        let steps: u32 = a.steps.iter().zip(&b.steps).map(|(a, b)| (a ^ b).count_ones()).sum();
        if steps > 30 || (a.shape / b.shape - 1.0).abs() > 0.05 {
            return false;
        }
        let off = |(a, b): (&[f32; 3], &[f32; 3])| a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<f32>();
        let color = a.colors.iter().zip(&b.colors).map(off).sum::<f32>() / (3 * a.colors.len()) as f32;
        let straight = match_of(&a.light, &b.light);
        let moved = || straight > 0.6 && self.may_have_moved() && other.may_have_moved() && self.match_moved(other) > 0.94;
        color < 14.0 && (straight > 0.94 && steps <= 24 || moved())
    }

    fn match_moved(&self, other: &Self) -> f32 {
        self.picture().zip(other.picture()).map_or(0.0, |(a, b)| moved_match(a, b))
    }

    /// Screenshots and drawings don't shake. Two of them that only match when moved have different things on them.
    fn may_have_moved(&self) -> bool {
        !self.screenshot && !self.path.extension().is_some_and(|e| ["png", "gif"].iter().any(|still| e.eq_ignore_ascii_case(still)))
    }
}

/// What is wrong with a shot, compared with the others of the same thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flaw {
    Blurry,
    Noisy,
}

/// How clear a picture is. Only means something next to another picture of the same thing.
#[derive(Clone, Copy, Debug)]
struct Detail {
    /// How hard the hardest edges are.
    edges: f32,
    /// How much the plainest places flicker.
    noise: f32,
}

impl Detail {
    /// The longer side of the version that is looked at: enough to see a shaken hand.
    const SIDE: usize = 1280;

    fn of(picture: &Picture) -> Option<Self> {
        const BLOCK: usize = 16;
        let light: Vec<f32> = picture.rgb.as_chunks::<3>().0.iter().map(|c| grey(c.map(f32::from))).collect();
        let (across, down) = (picture.width / BLOCK, picture.height / BLOCK);
        let mut blocks = vec![0.0_f32; across * down];
        let rows: Vec<&[f32]> = light.chunks_exact(picture.width).collect();
        for (y, rows) in rows.windows(3).enumerate() {
            let [above, row, below] = rows else { continue };
            for (x, ((around, above), below)) in row.windows(3).zip(above.iter().skip(1)).zip(below.iter().skip(1)).enumerate() {
                let [left, here, right] = around else { continue };
                if let Some(block) = blocks.get_mut((y / BLOCK) * across + x / BLOCK).filter(|_| x / BLOCK < across) {
                    *block += (4.0 * here - left - right - above - below).abs();
                }
            }
        }
        blocks.sort_by(f32::total_cmp);
        let at = |share: f32| blocks.get((blocks.len() as f32 * share) as usize).map(|sum| sum / (BLOCK * BLOCK) as f32);
        let noise = at(0.2)?;
        Some(Self { edges: at(0.97)? - noise, noise })
    }

    fn flaw(self, best: Self) -> Option<Flaw> {
        if self.edges < best.edges * 0.5 { Some(Flaw::Blurry) } else { (self.noise > 3.0 && self.noise > best.noise * 2.0).then_some(Flaw::Noisy) }
    }
}

/// Looks closely at these pictures.
fn details(shots: &[&Shot], temp: &Path, progress: &Progress) -> HashMap<PathBuf, Detail> {
    let (held, files): (Vec<&Shot>, Vec<&Shot>) = shots.iter().partition(|s| s.held.is_some());
    let mut all = details_of_files(files.into_iter().map(|s| (s.path.clone(), s.len)).collect(), temp, progress);
    let look = |shot: &&Shot| {
        let (album, nth) = shot.held.filter(|_| !progress.is_stopped())?;
        Some((shot.path.clone(), Detail::of(&album.picture(nth, Detail::SIDE)?)?))
    };
    all.extend(held.par_iter().filter_map(look).collect::<Vec<_>>());
    all
}

fn details_of_files(paths: Vec<(PathBuf, u64)>, temp: &Path, progress: &Progress) -> HashMap<PathBuf, Detail> {
    let side = Detail::SIDE.to_string();
    let look = |(nth, batch): (usize, &Vec<(PathBuf, u64)>)| {
        let folder = temp.join(format!("large {nth}"));
        let ready = !progress.is_stopped() && fs::create_dir(&folder).is_ok();
        let paths: Option<Vec<&str>> = batch.iter().map(|(p, _)| p.to_str()).collect();
        if let (true, Some(paths), Some(out)) = (ready, paths, folder.to_str()) {
            let _ = ask("/usr/bin/sips", &[&["-s", "format", "bmp", "-Z", &side], paths.as_slice(), &["--out", out]].concat());
        }
        let read = |path: &PathBuf| {
            let file = folder.join(small_name(path)?);
            let detail = Detail::of(&Picture::from_bmp(&fs::read(&file).ok()?, Detail::SIDE)?);
            // They are a few megabytes each.
            let _ = fs::remove_file(file);
            Some((path.clone(), detail?))
        };
        batch.iter().filter_map(|(path, _)| read(path)).collect::<Vec<_>>()
    };
    batches(paths).par_iter().enumerate().flat_map_iter(look).collect()
}

/// The name `sips` gives the small version of a picture.
fn small_name(path: &Path) -> Option<String> {
    Some(format!("{}.bmp", path.file_stem()?.to_str()?))
}

/// Parts the pictures into batches without two of one name in any, because `sips` would write one over the other.
fn batches(paths: Vec<(PathBuf, u64)>) -> Vec<Vec<(PathBuf, u64)>> {
    #[derive(Default)]
    struct Open {
        names: HashSet<String>,
        batch: Vec<(PathBuf, u64)>,
    }
    let mut done = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    for (path, len) in paths {
        let Some(name) = small_name(&path).map(|n| n.to_lowercase()) else { continue };
        let at = open.iter().position(|o| !o.names.contains(&name)).unwrap_or_else(|| {
            open.push(Open::default());
            open.len() - 1
        });
        let Some(Open { names, batch }) = open.get_mut(at) else { continue };
        names.insert(name);
        batch.push((path, len));
        if batch.len() == BATCH {
            done.push(open.swap_remove(at).batch);
        }
    }
    done.extend(open.into_iter().map(|o| o.batch));
    done
}

/// Reads `sips -g pixelWidth -g pixelHeight`: a line with the path, then one for each number.
fn pixels(text: &str) -> Vec<u64> {
    let mut found: Vec<u64> = Vec::new();
    for line in text.lines() {
        match line.strip_prefix("  pixelWidth: ").or_else(|| line.strip_prefix("  pixelHeight: ")) {
            Some(number) => {
                if let Some(last) = found.last_mut() {
                    *last *= number.trim().parse().unwrap_or(0);
                }
            }
            None => found.push(1),
        }
    }
    found
}

/// Makes the small versions in `folder`, a new one that nothing else uses.
fn shrink<'a>(batch: &[(PathBuf, u64)], folder: &Path) -> Vec<Shot<'a>> {
    let (Some(out), Some(paths)) = (folder.to_str(), batch.iter().map(|(p, _)| p.to_str()).collect::<Option<Vec<_>>>()) else { return Vec::new() };
    if fs::create_dir(folder).is_err() {
        return Vec::new();
    }
    let sizes = ask("/usr/bin/sips", &[&["-g", "pixelWidth", "-g", "pixelHeight"], paths.as_slice()].concat());
    let sizes = sizes.map(|(_, text)| pixels(&text)).filter(|s| s.len() == batch.len()).unwrap_or_else(|| vec![0; batch.len()]);
    let small = SMALL.to_string();
    // It answers with an error when one picture can't be read; the others are there all the same.
    if ask("/usr/bin/sips", &[&["-s", "format", "bmp", "-Z", &small], paths.as_slice(), &["--out", out]].concat()).is_none() {
        return Vec::new();
    }
    let shot = |((path, len), pixels): (&(PathBuf, u64), u64)| {
        let picture = Picture::from_bmp(&fs::read(folder.join(small_name(path)?)).ok()?, SMALL)?;
        let look = Look::of(&picture)?;
        let picture = OnceLock::from(Some(Arc::new(picture)));
        Some(Shot { path: path.clone(), look, picture, pixels, len: *len, held: None, loved: false, screenshot: false })
    };
    batch.iter().zip(sizes).filter_map(shot).collect()
}

/// A picture that looks like another one, which stays.
pub struct Alike {
    pub path: PathBuf,
    pub picture: Arc<Picture>,
    pub kept: PathBuf,
    pub kept_picture: Arc<Picture>,
    pub flaw: Option<Flaw>,
}

/// How many steps [`find`] will take for this many files and pictures in Photos.
pub fn steps(files: usize, held: usize) -> usize {
    files.div_ceil(BATCH) + held.div_ceil(BATCH)
}

/// Finds the pictures that look like a better one, and tells about those in Photos among them. Best is the one in use,
/// then one with a heart, then the one with the most points, one in Photos before a file, an iPhone's own format before a
/// converted one, then the longest file: of equal shots the sharper one takes more bytes. Each is compared with the one that stays, so a row of small changes
/// can't lead from one picture to a different one. Of shots with the same number of points a clearly sharper one
/// takes the place of the best. One with a heart is never among those that could go.
pub fn find(paths: Vec<(PathBuf, u64)>, album: &dyn Album, machine: &Machine, progress: &Progress) -> (Vec<Alike>, HashMap<PathBuf, Asset>) {
    let expected = steps(paths.len(), 0);
    // The folder goes away with its last use; it holds nothing but the small versions.
    let Ok(temp) = tempfile::Builder::new().prefix("CleanCraft").tempdir() else { return Default::default() };
    let batches = batches(paths);
    let look = |(nth, batch): (usize, &Vec<(PathBuf, u64)>)| {
        let shots = if progress.is_stopped() { Vec::new() } else { shrink(batch, &temp.path().join(nth.to_string())) };
        if nth < expected {
            progress.step();
        }
        shots
    };
    let mut shots: Vec<Shot> = batches.par_iter().enumerate().flat_map_iter(look).collect();
    let held = |from: usize| {
        let batch = (from..album.len().min(from + BATCH)).take_while(|_| !progress.is_stopped());
        let shots: Vec<(Shot, Asset)> = batch.filter_map(|nth| Shot::held(album, nth)).collect();
        progress.step();
        shots
    };
    let (held, assets): (Vec<Shot>, Vec<Asset>) = (0..album.len()).into_par_iter().step_by(BATCH).flat_map_iter(held).unzip();
    shots.extend(held);
    let apple = |s: &Shot| s.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("heic"));
    shots.sort_by_cached_key(|s| (!machine.uses(&s.path), !s.loved, Reverse(s.pixels), s.held.is_none(), !apple(s), Reverse(s.len), s.path.clone()));

    let mut sets: Vec<Vec<&Shot>> = Vec::new();
    let mut taken = vec![false; shots.len()];
    for (nth, best) in shots.iter().enumerate() {
        if progress.is_stopped() {
            break;
        }
        if taken.get(nth).is_some_and(|t| *t) {
            continue;
        }
        let mut set = vec![best];
        for (shot, taken) in shots.iter().zip(&mut taken).skip(nth + 1).filter(|(s, taken)| !**taken && s.is_like(best)) {
            *taken = true;
            set.push(shot);
        }
        if set.len() > 1 {
            sets.push(set);
        }
    }
    let details = details(&sets.iter().flatten().copied().collect::<Vec<_>>(), temp.path(), progress);
    let alike = sets.into_iter().flat_map(|set| tell(set, &details, machine)).collect();
    (alike, assets.into_iter().map(|a| (a.path.clone(), a)).collect())
}

/// Settles which one of a set stays, the first one if none is clearly better, and what is wrong with the others.
fn tell(mut set: Vec<&Shot>, details: &HashMap<PathBuf, Detail>, machine: &Machine) -> Vec<Alike> {
    let detail = |s: &Shot| details.get(&s.path).copied();
    let near = |a: &Shot, b: &Shot| a.pixels * 10 >= b.pixels * 9;
    let sharper = |(nth, shot): &(usize, &&Shot)| {
        let Some((best, (own, first))) = set.first().and_then(|best| Some((best, detail(shot).zip(detail(best))?))) else { return false };
        *nth > 0 && near(shot, best) && own.edges > first.edges * 1.25 && set.iter().all(|s| s.path == shot.path || s.is_like(shot))
    };
    let edges = |shot: &Shot| detail(shot).map_or(0.0, |d| d.edges);
    let better = set.iter().enumerate().filter(sharper).max_by(|a, b| edges(a.1).total_cmp(&edges(b.1))).map(|(nth, _)| nth);
    if let Some(nth) = better.filter(|_| !set.first().is_some_and(|best| best.loved || machine.uses(&best.path))) {
        let best = set.remove(nth);
        set.insert(0, best);
    }
    let mut set = set.into_iter();
    let Some(best) = set.next() else { return Vec::new() };
    let alike = |shot: &Shot| {
        let (picture, kept_picture) = (Arc::clone(shot.picture()?), Arc::clone(best.picture()?));
        // A smaller picture always has less in it; that is no flaw.
        let flaw = detail(shot).zip(detail(best)).filter(|_| near(shot, best)).and_then(|(own, best)| own.flaw(best));
        Some(Alike { path: shot.path.clone(), picture, kept: best.path.clone(), kept_picture, flaw })
    };
    set.filter(|s| !s.loved).filter_map(alike).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::album::tests::Made;
    #[cfg(target_os = "macos")]
    use crate::remove::FileId;
    use std::hash::{DefaultHasher, Hash, Hasher};

    /// A made-up view: a few soft lights on a slope. `seed` picks the view, `shift` moves the camera
    /// by thousandths of the width, `tint` colours it.
    fn view(seed: u32, shift: f32, tint: [f32; 3], width: usize, height: usize) -> Vec<u8> {
        // Any two seeds must give views that have nothing in common.
        let n = |i: u32, k: u32| {
            let mut hash = DefaultHasher::new();
            (seed, i, k).hash(&mut hash);
            (hash.finish() % 10_007) as f32 / 10_007.0
        };
        let spots: Vec<[f32; 4]> = (0..7).map(|i| [n(i, 1), n(i, 2), 0.05 + n(i, 3) * 0.15, n(i, 4) * 2.0 - 1.0]).collect();
        let mut file = b"BM\0\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0".to_vec();
        file.extend((width as i32).to_le_bytes());
        file.extend((height as i32).to_le_bytes());
        file.extend([1, 0, 24, 0]);
        file.extend([0; 24]);
        for y in 0..height {
            let mut row = Vec::new();
            for x in 0..width {
                let (x, y) = (x as f32 / width as f32 + shift / 1000.0, y as f32 / height as f32);
                let glow: f32 = spots.iter().map(|[a, b, r, k]| k * (-((x - a).powi(2) + (y - b).powi(2)) / (r * r)).exp()).sum();
                let light = (110.0 + 40.0 * y + 90.0 * glow).clamp(0.0, 255.0);
                row.extend(tint.map(|t| (light * t).min(255.0) as u8));
            }
            row.resize(row.len().next_multiple_of(4), 0);
            file.extend(row);
        }
        file
    }

    const GREY: [f32; 3] = [1.0; 3];

    fn pairs(files: &[(&str, Vec<u8>)]) -> Vec<(String, String)> {
        let dir = tempfile::tempdir().unwrap();
        let list = files.iter().map(|(name, body)| {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, body).unwrap();
            (path, body.len() as u64)
        });
        let progress = Progress::default();
        let (found, _) = find(list.collect(), &Made(Vec::new()), &Machine::default(), &progress);
        assert_eq!(progress.steps().0, steps(files.len(), 0));
        let name = |p: &Path| p.strip_prefix(dir.path()).unwrap().to_str().unwrap().to_owned();
        let mut got: Vec<_> = found.iter().map(|a| (name(&a.path), name(&a.kept))).collect();
        got.sort();
        got
    }

    /// Files and pictures in Photos are compared with each other. The heart and the library decide what stays.
    #[cfg(target_os = "macos")]
    #[test]
    fn pictures_in_photos_are_compared_too() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("export.bmp");
        fs::write(&file, view(1, 0.0, GREY, 600, 400)).unwrap();
        let held = |id: &str, name: &str, body: Vec<u8>, [width, height]: [u64; 2]| {
            let place = Asset::place(id, name);
            let asset = Asset {
                path: place,
                id: FileId { dev: 0, ino: 7 },
                pixels: width * height,
                bytes: 1000,
                made: 5,
                loved: name.starts_with("loved"),
                screenshot: name.starts_with("screen"),
            };
            (asset, Picture::from_bmp(&body, 600).unwrap())
        };
        let album = Made(vec![
            held("1", "same.heic", view(1, 0.0, GREY, 96, 64), [600, 400]),
            held("2", "large.heic", view(2, 0.0, GREY, 96, 64), [3000, 2000]),
            held("3", "loved small.heic", view(2, 0.0, GREY, 96, 64), [600, 400]),
            held("4", "loved twice.heic", view(2, 0.0, GREY, 96, 64), [300, 200]),
            // They only match when one is moved, and a screenshot doesn't move.
            held("5", "a.heic", view(4, 0.0, GREY, 96, 64), [600, 400]),
            held("6", "b.heic", view(4, 90.0, GREY, 96, 64), [600, 400]),
            held("7", "screen a.heic", view(5, 0.0, GREY, 96, 64), [600, 400]),
            held("8", "screen b.heic", view(5, 90.0, GREY, 96, 64), [600, 400]),
        ]);
        let progress = Progress::default();
        let (found, assets) = find(vec![(file.clone(), 9)], &album, &Machine::default(), &progress);
        assert_eq!((progress.steps().0, assets.len()), (steps(1, 8), 8));
        let name = |p: &Path| p.file_name().unwrap().to_str().unwrap().to_owned();
        let mut got: Vec<_> = found.iter().map(|a| [name(&a.path), name(&a.kept)]).collect();
        got.sort();
        assert_eq!(got, [["b.heic", "a.heic"], ["export.bmp", "same.heic"], ["large.heic", "loved small.heic"]].map(|p| p.map(str::to_owned)));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_best_of_similar_pictures_stays() {
        let files = [
            ("a/shot.bmp", view(1, 0.0, GREY, 600, 400)),
            ("a/next.bmp", view(1, 8.0, GREY, 900, 600)),
            // These two match only when one is moved over the other.
            ("d/shot.bmp", view(4, 0.0, GREY, 600, 400)),
            ("d/next.bmp", view(4, 90.0, GREY, 600, 400)),
            // The same name in another folder must not hide one of the two.
            ("b/shot.bmp", view(2, 0.0, GREY, 600, 400)),
            ("b/small.bmp", view(2, 0.0, [0.95, 1.0, 1.0], 300, 200)),
            ("c/shot.bmp", view(3, 0.0, GREY, 600, 400)),
            ("c/broken.jpg", b"no picture".to_vec()),
        ];
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(pairs(&files), [pair("a/shot.bmp", "a/next.bmp"), pair("b/small.bmp", "b/shot.bmp"), pair("d/shot.bmp", "d/next.bmp")]);
    }

    /// The same view with something to focus on, once sharp, once from a shaking hand and once in the dark.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_sharp_one_stays() {
        let (width, height) = (900, 600);
        let sharp = |x: usize, y: usize| if (200..700).contains(&x) && (150..450).contains(&y) && (x / 9 + y / 9).is_multiple_of(2) { 60_i32 } else { 0 };
        let shot = |change: &dyn Fn(usize, usize) -> i32| {
            let mut file = view(5, 0.0, GREY, width, height);
            for (i, c) in file.iter_mut().skip(54).enumerate() {
                let (x, y) = (i % (width * 3) / 3, i / (width * 3));
                *c = (i32::from(*c) + change(x, y)).clamp(0, 255) as u8;
            }
            file
        };
        let shaken = shot(&|x, y| (0..9).map(|k| sharp(x + k, y)).sum::<i32>() / 9);
        let dark = shot(&|x, y| sharp(x, y) + ((x * 7919 + y * 104_729) % 41) as i32 - 20);
        let dir = tempfile::tempdir().unwrap();
        let list = [("1 shaken.bmp", shaken), ("2 dark.bmp", dark), ("3 sharp.bmp", shot(&sharp))].map(|(name, body)| {
            fs::write(dir.path().join(name), &body).unwrap();
            (dir.path().join(name), body.len() as u64)
        });
        let mut found: Vec<_> = find(list.into(), &Made(Vec::new()), &Machine::default(), &Progress::default())
            .0
            .into_iter()
            .map(|a| (a.path.file_name().unwrap().to_owned(), a.kept.file_name().unwrap().to_owned(), a.flaw))
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let row = |name: &str, flaw| (name.into(), "3 sharp.bmp".into(), Some(flaw));
        assert_eq!(found, [row("1 shaken.bmp", Flaw::Blurry), row("2 dark.bmp", Flaw::Noisy)]);
    }

    #[test]
    fn plain_recoloured_and_cropped_pictures_are_not_similar() {
        let mut plain = view(1, 0.0, GREY, 600, 400);
        plain[54..].fill(250);
        let files = [
            ("shirt red.bmp", view(4, 0.0, [0.6, 0.7, 1.0], 600, 400)),
            ("shirt blue.bmp", view(4, 0.0, [1.0, 0.7, 0.6], 600, 400)),
            ("shirt wide.bmp", view(4, 0.0, [0.6, 0.7, 1.0], 600, 300)),
            ("shirt far.bmp", view(4, 300.0, [0.6, 0.7, 1.0], 600, 400)),
            ("screen 1.png", view(4, 0.0, GREY, 600, 400)),
            ("screen 2.png", view(4, 90.0, GREY, 600, 400)),
            ("page 1.bmp", plain.clone()),
            ("page 2.bmp", plain),
        ];
        assert_eq!(pairs(&files), []);
    }

    #[test]
    fn different_views_are_told_apart() {
        let names: Vec<String> = (0..150).map(|i| format!("{i}.bmp")).collect();
        let files: Vec<_> = names.iter().zip(10..).map(|(name, seed)| (name.as_str(), view(seed, 0.0, GREY, 300, 200))).collect();
        assert_eq!(pairs(&files), []);
    }

    #[test]
    fn small_versions_of_one_name_are_kept_apart() {
        let paths = (0..40).map(|i| (PathBuf::from(format!("/{i}/{}.jpg", if i < 5 { "A" } else { "b" })), 1)).collect();
        let parted = batches(paths);
        assert_eq!(parted.iter().map(Vec::len).sum::<usize>(), 40);
        for batch in parted {
            let names: HashSet<_> = batch.iter().map(|(p, _)| small_name(p).unwrap().to_lowercase()).collect();
            assert_eq!(names.len(), batch.len());
        }
        assert_eq!(pixels("/a b.jpg\n  pixelWidth: 30\n  pixelHeight: 20\n/c.jpg\n  pixelWidth: <nil>\n  pixelHeight: <nil>\n"), [600, 0]);
    }
}
