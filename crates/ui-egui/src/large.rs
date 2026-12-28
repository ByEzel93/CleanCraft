//! Large versions of the pictures somebody looks at, read in the background one after the other.
use crate::i18n::tr;
use crate::results::day;
use buton3d::pages::{Large, size_text};
use cleancraft_engine::{Glance, glance, is_in_photos};
use egui::load::SizedTexture;
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

/// So many stay on the graphics card, for going back and forth between them.
const KEPT: usize = 12;

struct Seen {
    path: PathBuf,
    picture: Option<TextureHandle>,
    facts: Vec<[String; 2]>,
}

#[derive(Default)]
pub struct Larges {
    seen: Vec<Seen>,
    coming: Option<Receiver<(PathBuf, Option<Glance>)>>,
}

impl Larges {
    /// The large version for the row with this tag. `None` while it is being read; the window is drawn again after that.
    pub fn of(&mut self, ctx: &Context, path: &Path, tag: usize) -> Option<Large> {
        if let Some((path, glance)) = self.coming.as_ref().and_then(|c| c.try_recv().ok()) {
            self.coming = None;
            if self.seen.len() == KEPT {
                self.seen.remove(0);
            }
            self.seen.push(Seen::new(ctx, path, glance));
        }
        if let Some(seen) = self.seen.iter().find(|s| s.path == path) {
            return Some(Large { tag, picture: seen.picture.as_ref().map(SizedTexture::from_handle), facts: seen.facts.clone() });
        }
        if self.coming.is_none() {
            let (send, receive) = channel();
            self.coming = Some(receive);
            let (path, ctx) = (path.to_path_buf(), ctx.clone());
            std::thread::spawn(move || {
                let glance = glance(&path);
                // Nobody listens any more when the window is gone.
                let _ = send.send((path, glance));
                ctx.request_repaint();
            });
        }
        None
    }
}

impl Seen {
    fn new(ctx: &Context, path: PathBuf, glance: Option<Glance>) -> Self {
        let facts = glance.as_ref().map(|g| facts(&path, g)).unwrap_or_default();
        let picture = glance.and_then(|g| g.picture).map(|p| {
            let image = ColorImage::from_rgb([p.width, p.height], &p.rgb);
            ctx.load_texture("large", image, TextureOptions::LINEAR)
        });
        Self { path, picture, facts }
    }
}

fn facts(path: &Path, glance: &Glance) -> Vec<[String; 2]> {
    let mut facts = Vec::new();
    let mut add = |name: &str, value: String| facts.push([name.to_owned(), value]);
    if let Some(time) = glance.time {
        add(if is_in_photos(path) { tr("Taken") } else { tr("Modified") }, day(time));
    }
    add(tr("Size"), size_text(glance.bytes));
    let [wide, high] = glance.size;
    if wide > 0 && high > 0 {
        add(tr("Dimensions"), format!("{wide} × {high}"));
    }
    if let Some(kind) = path.extension() {
        add(tr("File Type"), kind.to_string_lossy().to_uppercase());
    }
    facts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_known_of_a_picture_is_told() {
        let glance = Glance { picture: None, size: [4032, 3024], bytes: 2_500_000, time: Some(0) };
        // The names and the size follow the language, which other tests change.
        let values = |path: &str, glance: &Glance| facts(Path::new(path), glance).into_iter().map(|[_, value]| value).collect::<Vec<_>>();
        let known = values("/home/a.heic", &glance);
        assert_eq!((known.len(), known[2].as_str(), known[3].as_str()), (4, "4032 × 3024", "HEIC"));
        // What nobody can tell is left out: only when it was taken and how large it is remain.
        assert_eq!(values("/Photos/id/IMG", &Glance { size: [0, 0], ..glance }).len(), 2);
    }

    #[test]
    fn a_picture_comes_after_a_while_and_then_stays() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gone.png");
        let (ctx, mut larges) = (Context::default(), Larges::default());
        assert!(larges.of(&ctx, &path, 7).is_none());
        let large = (0..500).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            larges.of(&ctx, &path, 7)
        });
        // It is gone, so nothing is known of it, and nobody asks again.
        let large = large.unwrap();
        assert!(large.tag == 7 && large.picture.is_none() && large.facts.is_empty());
        assert!(larges.of(&ctx, &path, 8).is_some_and(|l| l.tag == 8) && larges.coming.is_none());
    }
}
