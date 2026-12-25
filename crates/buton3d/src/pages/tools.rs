//! Araçlar sayfası ve tanıtım kaydırıcısı.

use super::kit::{faint, mixed, panel, Kind, Pen, Style, WHITE};
use super::slot::Slot;
use super::{PAGE, SIDEBAR};
use crate::widgets::fade;
use crate::{Icon, Theme};
use egui::{vec2, Align2, Rect, ScrollArea, Sense, Ui, UiBuilder};

pub struct Tool {
    pub theme: Theme,
    pub icon: Icon,
    pub name: String,
    pub note: String,
    pub button: String,
    pub new: bool,
    /// Araç daha yapılmadı: düğmesi "Yakında" yazar ve basılmaz.
    pub soon: bool,
}

pub struct Tools {
    pub theme: Theme,
    pub title: String,
    pub subtitle: String,
    pub tools: Vec<Tool>,
    query: String,
}

impl Tools {
    pub fn new(theme: Theme, title: impl Into<String>, subtitle: impl Into<String>, tools: Vec<Tool>) -> Self {
        Self { theme, title: title.into(), subtitle: subtitle.into(), tools, query: String::new() }
    }

    /// Düğmesine basılan aracın sırasını döndürür.
    pub fn show(&mut self, ui: &mut Ui, area: Rect, st: &Style) -> Option<usize> {
        let dx = ((area.width() - PAGE[0]) / 2.0).max(0.0);
        let o = area.min + vec2(dx, 0.0);
        let theme = self.theme;
        let mut hit = None;
        {
            let mut p = Pen::new(ui, o, st, theme);
            p.text(301.0, 78.0, Align2::LEFT_CENTER, &self.title, st.l(42.0), WHITE);
            p.wrapped(302.0, 110.0, 470.0, 2, 24.0, &self.subtitle, st.r(18.0), faint(178));
            p.search(889.0, 83.0, 260.0, &mut self.query);
        }
        let q = self.query.trim().to_lowercase();
        let found: Vec<usize> = (0..self.tools.len())
            .filter(|i| q.is_empty() || self.tools[*i].name.to_lowercase().contains(&q) || self.tools[*i].note.to_lowercase().contains(&q))
            .collect();
        if found.is_empty() {
            Pen::new(ui, o, st, theme).text((SIDEBAR + PAGE[0]) / 2.0, 360.0, Align2::CENTER_CENTER, st.words.no_tools, st.r(16.0), faint(170));
            return None;
        }
        let list = Rect::from_min_max(o + vec2(292.0, 180.0), egui::pos2(o.x + 1180.0, area.bottom()));
        ui.scope_builder(UiBuilder::new().max_rect(list).id_salt("araclar"), |ui| {
            ScrollArea::vertical().id_salt("araclar").auto_shrink(false).show(ui, |ui| {
                let rows = found.len().div_ceil(3);
                let (rect, _) = ui.allocate_exact_size(vec2(880.0, 14.0 + rows as f32 * 257.0), Sense::hover());
                let base = rect.min + vec2(16.0, 14.0);
                for (k, i) in found.iter().enumerate() {
                    let t = &self.tools[*i];
                    let (x, y) = ((k % 3) as f32 * 289.0, (k / 3) as f32 * 257.0);
                    let mut p = Pen::new(ui, base, st, theme);
                    let r = p.rect(x, y, 273.0, 241.0);
                    if !p.ui.is_rect_visible(r) {
                        continue;
                    }
                    let resp = p.ui.interact(r, p.ui.id().with(("arac", *i)), Sense::hover());
                    let look = fade(p.ui, &resp);
                    let lift = (look.hover * 12.0) as u8;
                    p.panel(r, 16.0, 20 + lift, 26 + lift, 44);
                    p.badge(x + 40.0, y + 39.0, 38.0, &t.theme, t.icon);
                    p.line(x + 22.0, y + 89.0, 232.0, &t.name, st.b(16.0), WHITE);
                    p.wrapped(x + 22.0, y + 105.0, 230.0, 3, 20.0, &t.note, st.r(14.0), faint(178));
                    let label = if t.soon { st.words.soon } else { &t.button };
                    let bw = p.button_width(label, None);
                    if p.button(("ac", *i), x + 253.0 - bw, y + 190.0, label, None, if t.soon { Kind::Glass } else { Kind::White }, !t.soon) {
                        hit = Some(*i);
                    }
                    if t.new {
                        p.tag(x - 7.0, y - 6.0, st.words.new);
                    }
                }
            });
        });
        hit
    }
}

pub struct Slide {
    pub icon: Icon,
    pub title: String,
    pub note: String,
}

/// Bir aracı birkaç adımda tanıtan sayfa.
pub struct Carousel {
    pub theme: Theme,
    pub slides: Vec<Slide>,
    pub next: String,
    pub finish: String,
    /// Araç daha yapılmadı: tanıtım gezilir, son adımda basılacak bir şey yoktur.
    pub soon: bool,
    /// Alttaki yuvarlak düğmenin yeri.
    pub button: Slot,
    at: usize,
}

impl Carousel {
    pub fn new(theme: Theme, next: impl Into<String>, finish: impl Into<String>, slides: Vec<Slide>) -> Self {
        Self { theme, slides, next: next.into(), finish: finish.into(), soon: false, button: Slot::default(), at: 0 }
    }

    /// `Some(true)`: son adım tamamlandı, `Some(false)`: geri dönüldü.
    pub fn show(&mut self, ui: &mut Ui, area: Rect, st: &Style) -> Option<bool> {
        let extra = ((area.size() - vec2(PAGE[0], PAGE[1])) / 2.0).max(egui::Vec2::ZERO);
        self.button.begin(area, false);
        let mut p = Pen::new(ui, area.min + extra, st, self.theme);
        let cx = (SIDEBAR + PAGE[0]) / 2.0;
        self.at = self.at.min(self.slides.len().saturating_sub(1));
        let last = self.at + 1 >= self.slides.len();
        let mut end = p.button("geri", 272.0, 20.0, st.words.back, Some(Icon::Back), Kind::Glass, true).then_some(false);
        let Some(s) = self.slides.get(self.at) else { return end.or(Some(false)) };
        let r = p.rect(cx - 210.0, 92.0, 420.0, 300.0);
        panel(p.ui, r, 28.0, mixed(&self.theme, 1.3, 0.45), mixed(&self.theme, 0.6, 0.35), 70);
        let size = 250.0;
        let scale = p.ui.ctx().pixels_per_point();
        let pic = Rect::from_center_size(r.center(), vec2(size, size));
        let (theme, icon) = (self.theme, s.icon);
        super::kit::stamp(p.ui, format!("slayt{:?}{icon:?}{scale}", theme.glow), pic, || crate::hero_with(&theme, crate::Shape::Squircle, icon, size, scale));
        p.text(cx, 438.0, Align2::CENTER_CENTER, &s.title, st.l(30.0), WHITE);
        let g = st.r(16.0);
        for (i, line) in wrap(&p, &s.note, 520.0).into_iter().enumerate() {
            p.text(cx, 478.0 + i as f32 * 22.0, Align2::CENTER_CENTER, &line, g.clone(), faint(178));
        }
        // Adım noktaları.
        let n = self.slides.len();
        for i in 0..n {
            let wide = p.ui.ctx().animate_bool_with_time(p.ui.id().with(("nokta", i)), i == self.at, 0.3);
            let w = 7.0 + 15.0 * wide;
            let x = cx + (i as f32 - (n as f32 - 1.0) / 2.0) * 18.0;
            let r = Rect::from_center_size(
                p.o + vec2(
                    x + if i > self.at {
                        8.0
                    } else if i < self.at {
                        -8.0
                    } else {
                        0.0
                    },
                    556.0,
                ),
                vec2(w, 7.0),
            );
            p.ui.painter().rect_filled(r, 3.5, faint(80 + (175.0 * wide) as u8));
        }
        let label = match (last, self.soon) {
            (true, true) => st.words.soon,
            (true, false) => &self.finish,
            _ => &self.next,
        };
        if self.button.draw(&mut p, PAGE[0] / 2.0, label, None, !(last && self.soon), st) {
            if last {
                self.at = 0;
                end = Some(true);
            } else {
                self.at += 1;
            }
        }
        self.button.end(false);
        end
    }
}

/// Ortalanacak metni satırlara böler.
fn wrap(p: &Pen, s: &str, w: f32) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in s.split_whitespace() {
        let last = out.last().cloned().unwrap_or_default();
        let next = if last.is_empty() { word.to_owned() } else { format!("{last} {word}") };
        if !last.is_empty() && p.width(&next, p.st.r(16.0)) > w {
            out.push(word.to_owned());
        } else if let Some(l) = out.last_mut() {
            *l = next;
        }
    }
    out
}
