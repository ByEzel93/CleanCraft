//! Araçlar sayfası ve tanıtım kaydırıcısı.

use super::kit::{faint, mixed, panel, Kind, Pen, Style, WHITE};
use super::slot::Slot;
use super::{PAGE, SIDEBAR};
use crate::widgets::{fade, info};
use crate::{Icon, Theme};
use egui::{vec2, Align2, CursorIcon, Rect, ScrollArea, Sense, Ui, UiBuilder};

pub struct Tool {
    pub theme: Theme,
    pub icon: Icon,
    pub name: String,
    pub note: String,
    pub button: String,
    pub new: bool,
    /// Araç daha yapılmadı: düğmesi "Yakında" yazar ve basılmaz.
    pub soon: bool,
    /// Sık kullanılanlardan: sayfanın başında durur.
    pub starred: bool,
}

/// Araçlar sayfasında basılan şey; sayı aracın sırasıdır.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Use(usize),
    Star(usize),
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

    /// Sayfadaki kümeler: başlık ve araçların sırası.
    fn shelves(&self, st: &Style) -> Vec<(String, Vec<usize>)> {
        let q = self.query.trim().to_lowercase();
        let all = 0..self.tools.len();
        if !q.is_empty() {
            let has = |s: &str| s.to_lowercase().contains(&q);
            let found: Vec<usize> = all.filter(|i| has(&self.tools[*i].name) || has(&self.tools[*i].note)).collect();
            return vec![(st.words.tools_found.replace("{}", &found.len().to_string()), found)];
        }
        let (stars, rest): (Vec<usize>, Vec<usize>) = all.partition(|i| self.tools[*i].starred);
        if stars.is_empty() {
            return vec![(String::new(), rest)];
        }
        [(st.words.favourites, stars), (st.words.other_tools, rest)].into_iter().filter(|s| !s.1.is_empty()).map(|(t, s)| (t.to_owned(), s)).collect()
    }

    /// Yıldız: basılınca `true`.
    fn star(p: &mut Pen, x: f32, y: f32, nth: usize, on: bool, st: &Style) -> bool {
        let r = p.rect(x - 15.0, y - 15.0, 30.0, 30.0);
        let resp = p.ui.interact(r, p.ui.id().with(("yildiz", nth)), Sense::click());
        let label = if on { st.words.unstar } else { st.words.star };
        info(&resp, true, label);
        let look = fade(p.ui, &resp);
        let was = p.ui.opacity();
        p.ui.multiply_opacity(if on { 1.0 } else { 0.28 + 0.5 * look.hover });
        p.icon(x, y, 19.0, Icon::Star, None);
        p.ui.set_opacity(was);
        resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(label).clicked()
    }

    pub fn show(&mut self, ui: &mut Ui, area: Rect, st: &Style) -> Option<Pick> {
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
        let shelves = self.shelves(st);
        if shelves.iter().all(|s| s.1.is_empty()) {
            Pen::new(ui, o, st, theme).text((SIDEBAR + PAGE[0]) / 2.0, 360.0, Align2::CENTER_CENTER, st.words.no_tools, st.r(16.0), faint(170));
            return None;
        }
        let list = Rect::from_min_max(o + vec2(292.0, 180.0), egui::pos2(o.x + 1180.0, area.bottom()));
        ui.scope_builder(UiBuilder::new().max_rect(list).id_salt("araclar"), |ui| {
            ScrollArea::vertical().id_salt("araclar").auto_shrink(false).show(ui, |ui| {
                let title = |t: &str| if t.is_empty() { 0.0 } else { 38.0 };
                let height: f32 = shelves.iter().map(|(t, s)| title(t) + s.len().div_ceil(3) as f32 * 257.0).sum();
                let (rect, _) = ui.allocate_exact_size(vec2(880.0, 14.0 + height), Sense::hover());
                let base = rect.min + vec2(16.0, 14.0);
                let mut top = 0.0;
                for (name, found) in &shelves {
                    if !name.is_empty() {
                        Pen::new(ui, base, st, theme).text(2.0, top + 11.0, Align2::LEFT_CENTER, name, st.b(16.0), faint(210));
                    }
                    top += title(name);
                    for (k, i) in found.iter().enumerate() {
                        let (x, y) = ((k % 3) as f32 * 289.0, top + (k / 3) as f32 * 257.0);
                        hit = self.card(&mut Pen::new(ui, base, st, theme), *i, [x, y], st).or(hit);
                    }
                    top += found.len().div_ceil(3) as f32 * 257.0;
                }
            });
        });
        hit
    }

    fn card(&self, p: &mut Pen, nth: usize, [x, y]: [f32; 2], st: &Style) -> Option<Pick> {
        let t = &self.tools[nth];
        let r = p.rect(x, y, 273.0, 241.0);
        if !p.ui.is_rect_visible(r) {
            return None;
        }
        let resp = p.ui.interact(r, p.ui.id().with(("arac", nth)), Sense::hover());
        let look = fade(p.ui, &resp);
        let lift = (look.hover * 12.0) as u8;
        p.panel(r, 16.0, 20 + lift, 26 + lift, 44);
        p.badge(x + 40.0, y + 39.0, 38.0, &t.theme, t.icon);
        p.line(x + 22.0, y + 89.0, 232.0, &t.name, st.b(16.0), WHITE);
        p.wrapped(x + 22.0, y + 105.0, 230.0, 3, 20.0, &t.note, st.r(14.0), faint(178));
        let label = if t.soon { st.words.soon } else { &t.button };
        let bw = p.button_width(label, None);
        let used = p.button(("ac", nth), x + 253.0 - bw, y + 190.0, label, None, if t.soon { Kind::Glass } else { Kind::White }, !t.soon);
        if t.new {
            p.tag(x - 7.0, y - 6.0, st.words.new);
        }
        let starred = Self::star(p, x + 243.0, y + 32.0, nth, t.starred, st);
        if used {
            Some(Pick::Use(nth))
        } else {
            starred.then_some(Pick::Star(nth))
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favourites_come_first_and_a_search_counts() {
        let st = Style::default();
        let tool = |name: &str, starred| Tool {
            theme: Theme::BLUE,
            icon: Icon::Star,
            name: name.into(),
            note: String::new(),
            button: String::new(),
            new: false,
            soon: false,
            starred,
        };
        let mut page = Tools::new(Theme::BLUE, "", "", vec![tool("Bir", false), tool("İki", false), tool("Üç", false)]);
        assert_eq!(page.shelves(&st), [(String::new(), vec![0, 1, 2])]);
        page.tools[1].starred = true;
        let order: Vec<_> = page.shelves(&st).into_iter().map(|s| s.1).collect();
        assert_eq!(order, [vec![1], vec![0, 2]]);
        page.query = " bir".into();
        assert_eq!(page.shelves(&st), [("1 araç bulundu".to_owned(), vec![0])]);
    }
}
