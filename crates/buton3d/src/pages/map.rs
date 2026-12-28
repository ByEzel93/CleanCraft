//! Disk haritası: solda liste, sağda boyutuna göre büyüyen küreler.

use super::data::{size_text, Grown, Node, Room};
use super::kit::{balloon, faint, popover, stamp, Balloon, Kind, Pen, Row, WHITE};
use super::sheet::{bare_tile, choice, main_button, menu, Tones};
use super::thousands;
use crate::widgets::info;
use crate::Icon;
use egui::load::SizedTexture;
use egui::{pos2, vec2, Align2, Rect, ScrollArea, Sense, UiBuilder};
use std::collections::{HashMap, HashSet};

const SHOWN: usize = 12;
const OPEN_SECONDS: f64 = 0.49;

/// Soldaki listenin yeri, soldan ve yukarıdan.
const LIST: [f32; 4] = [100.0, 116.0, 381.0, 534.0];
/// Yol çubuğunun ve düğmenin sağ kenarı.
const RIGHT: f32 = 1178.0;
/// Yolun sığacağı genişlik; solunda oklar, sağında büyüyenlerin düğmesi durur.
const WAY: f32 = 560.0;

/// Haritada istenen iş.
pub(crate) enum Act {
    Review,
    Reveal(usize),
}

#[derive(Default)]
pub(crate) struct MapView {
    /// Açık olan klasöre giden numaralar.
    path: Vec<usize>,
    /// Geri ve ileri düğmelerinin götüreceği yerler; sıradaki sondadır.
    before: Vec<Vec<usize>>,
    after: Vec<Vec<usize>>,
    /// Klasörün açıldığı an; küreler oradan büyür.
    since: Option<f64>,
    marks: Option<Marks>,
    pub grown: Option<Grown>,
    /// Büyüyenlerin listesi açık.
    pub listing: bool,
    /// "Seç" listesi açık.
    picking: bool,
    /// Haritanın diskindeki yer.
    pub disk: Option<Room>,
    /// Öğelerin Finder'daki simgeleri, numaralarıyla; her birinin boy boy resmi olabilir.
    pub images: HashMap<usize, Vec<SizedTexture>>,
    /// Son karede görünen, simgesi olmayan öğelerin numaraları.
    pub bare: Vec<usize>,
    /// Son karede simgesi yerine küçük gelenler: numara ve gereken en, nokta olarak.
    pub dull: Vec<(usize, usize)>,
}

/// Büyük kürelerdeki simgelerin boyları, nokta olarak.
const SHARP: [usize; 3] = [96, 176, 320];

/// Liste satırında balonun çıkması için farenin durması gereken süre.
const REST: f32 = 0.45;

/// İşaretlilerin özeti. Ağaç büyük olabilir; her karede yeniden gezilmez.
#[derive(Default)]
struct Marks {
    bytes: u64,
    count: usize,
    /// İçinde işaretli bir şey olan klasörler.
    above: HashSet<usize>,
}

impl Marks {
    fn of(root: &Node) -> Self {
        let mut m = Self::default();
        root.marked(&mut Vec::new(), &mut |way| {
            if let Some((n, above)) = way.split_last() {
                m.bytes += n.size();
                m.count += 1;
                m.above.extend(above.iter().map(|n| n.tag));
            }
        });
        m
    }
}

/// Listenin satırı, kürenin de bilgisi.
struct Line {
    tag: usize,
    name: String,
    bytes: u64,
    folder: bool,
    /// 1 işaretli, 0,5 içinde işaretli var.
    mark: f32,
    system: bool,
    opens: bool,
    /// Bulutta da vardır.
    cloud: bool,
    note: String,
    files: u64,
    changed: String,
}

impl Line {
    fn icon(&self) -> Icon {
        match (self.system && !self.opens, self.folder) {
            _ if !self.note.is_empty() => Icon::Layers,
            (true, _) => Icon::Lock,
            (false, true) => Icon::Folder,
            _ => Icon::Paper,
        }
    }
    fn why(&self, w: &super::kit::Words) -> &str {
        match (self.system, self.opens) {
            _ if !self.note.is_empty() => "",
            (true, true) => w.open_it,
            (true, false) => w.system_item,
            _ => "",
        }
    }
    /// Farenin yanında öğeyi anlatır.
    fn tell(&self, p: &Pen, area: Rect) {
        let w = &p.st.words;
        let mut facts = vec![format!("{}: {}", w.by_size, size_text(self.bytes))];
        // Bir uygulamanın ya da toplamın içine girilmez ama içinde çok dosya vardır.
        if self.files > 1 || self.folder && self.files > 0 {
            facts.push(format!("{} {}", thousands(self.files), w.items));
        }
        let last = if self.note.is_empty() { &self.changed } else { &self.note };
        say(p, area, &Balloon { title: &self.name, why: self.why(w), facts, last });
    }
}

fn say(p: &Pen, area: Rect, text: &Balloon) {
    if let Some(at) = p.ui.input(|i| i.pointer.hover_pos()).filter(|_| !egui::Popup::is_any_open(p.ui.ctx())) {
        balloon(p, at, area, text);
    }
}

/// Daireleri birbirine değdirerek ortaya toplar. Dönen: (x, y), yarıçap sırasıyla aynı.
pub(crate) fn pack(radii: &[f32]) -> Vec<[f32; 2]> {
    let mut done: Vec<([f32; 2], f32)> = Vec::new();
    for &r in radii {
        let free = |c: [f32; 2]| done.iter().all(|(p, q)| (c[0] - p[0]).hypot(c[1] - p[1]) >= r + q - 0.01);
        let mut best = ([0.0f32; 2], f32::MAX);
        let mut offer = |c: [f32; 2]| {
            // Alan yataydan uzun olduğu için yanlara açılmak daha ucuzdur.
            let cost = (c[0] * 0.86).hypot(c[1]) + r * 0.2;
            if cost < best.1 && free(c) {
                best = (c, cost);
            }
        };
        match done.len() {
            0 => offer([0.0, 0.0]),
            1 => {
                let (p, q) = done[0];
                offer([p[0] + (q + r) * 0.92, p[1] + (q + r) * 0.392]);
            }
            n => {
                for i in 0..n {
                    for j in 0..n {
                        if i == j {
                            continue;
                        }
                        let ((a, ra), (b, rb)) = (done[i], done[j]);
                        let (d1, d2) = (ra + r, rb + r);
                        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                        let d = dx.hypot(dy);
                        if d > d1 + d2 || d < 1e-3 {
                            continue;
                        }
                        let k = (d1 * d1 - d2 * d2 + d * d) / (2.0 * d);
                        let h = (d1 * d1 - k * k).max(0.0).sqrt();
                        offer([a[0] + (dx * k - dy * h) / d, a[1] + (dy * k + dx * h) / d]);
                    }
                }
            }
        }
        done.push((best.0, r));
    }
    done.into_iter().map(|d| d.0).collect()
}

impl MapView {
    /// İşaretler dışarıda değişti.
    pub fn forget_marks(&mut self) {
        self.marks = None;
    }

    pub fn place(&self) -> &[usize] {
        &self.path
    }

    fn go(&mut self, path: Vec<usize>, now: f64) {
        if path != self.path {
            self.before.push(std::mem::replace(&mut self.path, path));
            self.after.clear();
            self.since = Some(now);
        }
    }

    /// Gelinen klasöre döner ya da yeniden ileri gider.
    fn step(&mut self, back: bool, now: f64) {
        let (from, to) = if back { (&mut self.before, &mut self.after) } else { (&mut self.after, &mut self.before) };
        if let Some(path) = from.pop() {
            to.push(std::mem::replace(&mut self.path, path));
            self.since = Some(now);
        }
    }

    pub fn show(&mut self, p: &mut Pen, root: &mut Node, area: Rect) -> Option<Act> {
        let now = p.ui.input(|i| i.time);
        self.bare.clear();
        self.dull.clear();
        while root.at(&self.path).is_none() {
            self.path.pop();
        }
        let mut jump = self.way(p, root, now);
        let marks = self.marks.get_or_insert_with(|| Marks::of(root));
        let (bytes, count) = (marks.bytes, marks.count);
        let rows = lines(root, &self.path, &marks.above)?;
        let mut hit = Hit::default();
        self.list(p, root, &rows, &mut hit, area);
        self.spheres(p, &rows, &mut hit, now, area);
        self.usage(p);
        let open = chosen(p, bytes, count);
        if let Some(way) = self.growth(p) {
            jump = Some(way);
        }
        self.pick(p, root, &rows, area);

        let below = |tag: usize| self.path.iter().copied().chain([tag]).collect::<Vec<_>>();
        if let Some(tag) = hit.toggle {
            root.toggle(&below(tag));
            self.marks = None;
        }
        if let Some(path) = hit.enter.map(below).or(jump) {
            self.go(path, now);
        }
        if let Some(tag) = hit.reveal {
            return Some(Act::Reveal(tag));
        }
        open.then_some(Act::Review)
    }

    /// Üstteki yol çubuğu: geri, ileri ve ortada açık klasöre giden yol. Basılan klasörün yolunu döndürür.
    fn way(&mut self, p: &mut Pen, root: &Node, now: f64) -> Option<Vec<usize>> {
        const MID: f32 = 78.0;
        p.panel(p.rect(LIST[0], 54.0, RIGHT - LIST[0], 48.0), 12.0, 26, 20, 34);
        for (back, x) in [(true, 124.0), (false, 152.0)] {
            let on = if back { !self.before.is_empty() } else { !self.after.is_empty() };
            if turn(p, x, MID, back, on) {
                self.step(back, now);
            }
        }
        // Sığmazsa baştaki klasörler "…" olur; o da bir üsttekini açar.
        let deep = self.path.len();
        let font = |p: &Pen, depth: usize| if depth == deep { p.st.b(15.0) } else { p.st.r(15.0) };
        let mut names: Vec<(usize, String, f32)> = Vec::new();
        let mut room = WAY;
        for depth in (0..=deep).rev() {
            let name = root.at(&self.path[..depth]).map(|n| n.name.clone()).unwrap_or_default();
            let width = p.width(&name, font(p, depth));
            if depth < deep && room < width + if depth > 0 { 56.0 } else { 24.0 } {
                names.push((depth, "…".into(), p.width("…", font(p, depth))));
                break;
            }
            names.push((depth, name, width.min(WAY - 48.0)));
            room -= width + 24.0;
        }
        let icon = 26.0;
        let wide = icon + names.iter().map(|n| n.2).sum::<f32>() + 24.0 * (names.len() - 1) as f32;
        let mut x = (LIST[0] + RIGHT - wide) / 2.0;
        let here = root.at(&self.path);
        if let Some(n) = here {
            self.emblem(p, x + 9.0, MID, 20.0, n.tag, if deep == 0 { Icon::Disk } else { Icon::Folder });
        }
        x += icon;
        let mut jump = None;
        for (depth, name, width) in names.into_iter().rev() {
            let last = depth == deep;
            let font = font(p, depth);
            if !last {
                let resp = p.ui.interact(p.rect(x, MID - 13.0, width, 26.0), p.ui.id().with(("yol", depth)), Sense::click());
                info(&resp, true, &name);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    jump = Some(self.path[..depth].to_vec());
                }
            }
            p.line(x, MID, width + 1.0, &name, font, faint(if last { 255 } else { 170 }));
            x += width;
            if !last {
                p.text(x + 12.0, MID - 1.0, Align2::CENTER_CENTER, "›", p.st.r(16.0), faint(130));
                x += 24.0;
            }
        }
        jump
    }

    /// Bir öğenin simgesinin yeni bir boyu.
    pub fn dress(&mut self, tag: usize, image: SizedTexture) {
        let all = self.images.entry(tag).or_default();
        all.retain(|old| old.size.x != image.size.x);
        all.push(image);
        all.sort_by(|a, b| a.size.x.total_cmp(&b.size.x));
    }

    /// Öğenin Finder'daki simgesi; daha gelmediyse çizilmişi. Gelmeyenin ya da küçük gelenin numarası istenir.
    fn emblem(&mut self, p: &Pen, x: f32, y: f32, size: f32, tag: usize, icon: Icon) {
        let need = size * p.ui.ctx().pixels_per_point();
        let all = self.images.get(&tag).map_or(&[][..], Vec::as_slice);
        // Yeten en küçüğü, yoksa en büyüğü.
        match all.iter().find(|i| i.size.x >= need).or(all.last()) {
            Some(image) => {
                let side = SHARP.into_iter().find(|s| *s as f32 >= need).unwrap_or(SHARP[2]);
                if image.size.x < need.min(side as f32) {
                    self.dull.push((tag, side));
                }
                p.image(x, y, size, *image);
            }
            None => {
                self.bare.push(tag);
                p.icon(x, y, size * 0.78, icon, Some(p.theme.accent));
            }
        }
    }

    /// Soldaki liste: açık klasörün adı, seçim ve içindekiler.
    fn list(&mut self, p: &mut Pen, root: &Node, rows: &[Line], hit: &mut Hit, area: Rect) {
        const PITCH: f32 = 44.0;
        let [left, top, wide, high] = LIST;
        p.panel(p.rect(left, top, wide, high), 14.0, 30, 18, 34);
        let Some(here) = root.at(&self.path) else { return };
        self.emblem(p, left + 39.0, top + 39.0, 40.0, here.tag, if self.path.is_empty() { Icon::Disk } else { Icon::Folder });
        p.line(left + 77.0, top + 30.0, wide - 100.0, &here.name, p.st.b(17.0), WHITE);
        let size = size_text(here.size());
        let x = left + 77.0 + p.text(left + 77.0, top + 53.0, Align2::LEFT_CENTER, &size, p.st.m(13.5), faint(190)).width();
        if here.files > 0 {
            p.ui.painter().rect_filled(p.rect(x + 11.0, top + 46.0, 1.0, 14.0), 0.0, faint(110));
            let count = format!("{} {}", thousands(here.files), p.st.words.items);
            p.text(x + 22.0, top + 53.0, Align2::LEFT_CENTER, &count, p.st.m(13.5), faint(190));
        }
        let free = || rows.iter().filter(|r| !r.system);
        let state = match () {
            () if free().next().is_some() && free().all(|r| r.mark == 1.0) => p.st.words.all,
            () if rows.iter().all(|r| r.mark == 0.0) => p.st.words.none,
            () => p.st.words.own_choice,
        };
        if choice(p, "harita-sec", left + 19.0, top + 92.0, false, p.st.words.select_by, state, &Tones::glass()).0 {
            self.picking = true;
        }

        let (o, st, theme, tones) = (p.o, p.st, p.theme, Tones::glass());
        let list = p.rect(left + 8.0, top + 115.0, wide - 14.0, high - 121.0);
        p.ui.scope_builder(UiBuilder::new().max_rect(list).id_salt("harita-liste"), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().id_salt(("harita", &self.path)).auto_shrink(false).show_rows(ui, PITCH, rows.len(), |ui, range| {
                for row in &rows[range] {
                    let (rect, resp) = ui.allocate_exact_size(vec2(wide - 22.0, PITCH), Sense::click());
                    info(&resp, true, &row.name);
                    let mut p = Pen::new(ui, o, st, theme);
                    let (x, mid) = (rect.left() - o.x, rect.center().y - o.y);
                    if resp.contains_pointer() {
                        p.panel(rect.shrink2(vec2(0.0, 2.0)), 9.0, 26, 20, 0);
                    }
                    // Balon, fare satırda durunca ya da "i"nin üstüne gelince çıkar; gezerken adları örtmesin.
                    let still = ui_still(p.ui);
                    let mut tell = resp.contains_pointer() && still;
                    if row.system {
                        // Kaldırılamayanın kutusunun yerinde nedeni durur.
                        let why = if row.note.is_empty() { row.why(&st.words) } else { &row.note };
                        tell |= bare_tile(&mut p, ("neden", row.tag), x + 19.0, mid, Icon::Info, why, false, &tones).hovered();
                    } else if p.check(("dugum", row.tag), x + 19.0, mid, row.mark, &row.name, true) {
                        hit.toggle = Some(row.tag);
                    }
                    if resp.clicked() && hit.toggle.is_none() {
                        if row.folder {
                            hit.enter = Some(row.tag);
                        } else if !row.system {
                            hit.toggle = Some(row.tag);
                        }
                    }
                    if row.note.is_empty() {
                        self.emblem(&p, x + 55.0, mid, 32.0, row.tag, row.icon());
                    } else {
                        p.icon(x + 55.0, mid, 24.0, row.icon(), Some(theme.accent));
                    }
                    let size = size_text(row.bytes);
                    let mut right = x + wide - 30.0 - p.width(&size, st.m(13.5));
                    p.text(x + wide - 30.0, mid, Align2::RIGHT_CENTER, &size, st.m(13.5), faint(215));
                    if row.cloud {
                        right -= 24.0;
                        p.icon(right + 8.0, mid, 15.0, Icon::Cloud, Some(theme.accent));
                    }
                    p.line(x + 85.0, mid, right - x - 97.0, &row.name, st.m(15.0), WHITE);
                    if row.note.is_empty() {
                        resp.context_menu(|ui| {
                            if ui.button(st.words.reveal).clicked() {
                                hit.reveal = Some(row.tag);
                                ui.close();
                            }
                        });
                    }
                    if tell {
                        row.tell(&p, area);
                    }
                }
            });
        });
    }

    /// "Seç" listesi: açık klasördekilerin hepsi ya da hiçbiri.
    fn pick(&mut self, p: &mut Pen, root: &mut Node, rows: &[Line], area: Rect) {
        if !self.picking {
            return;
        }
        let w = &p.st.words;
        let free = || rows.iter().filter(|r| !r.system);
        let all = free().next().is_some() && free().all(|r| r.mark == 1.0);
        let choices = [("", w.all, all), ("", w.none, rows.iter().all(|r| r.mark == 0.0))];
        let hit = menu(p, area, "harita-secim", LIST[0] + 13.0, LIST[1] + 110.0, 190.0, &choices, &Tones::of(&crate::Theme::VIOLET));
        let Some(hit) = hit else { return };
        self.picking = false;
        let turn: Vec<usize> = match hit {
            Some(0) => free().filter(|r| r.mark < 1.0).map(|r| r.tag).collect(),
            // Klasör bütün olarak işaretliyse işareti içindekilere geçer, sonra onlar bırakılır.
            Some(_) => rows.iter().filter(|r| r.mark == 1.0).map(|r| r.tag).collect(),
            None => return,
        };
        for tag in turn {
            root.toggle(&self.path.iter().copied().chain([tag]).collect::<Vec<_>>());
        }
        if hit == Some(1) {
            // Alttaki klasörlerin içinde kalan işaretler.
            let mut left = HashSet::new();
            if let Some(here) = root.at(&self.path) {
                here.marked(&mut Vec::new(), &mut |way| left.extend(way.last().map(|n| n.tag)));
            }
            root.unmark(&left);
        }
        self.marks = None;
    }

    /// Sağdaki küreler.
    fn spheres(&mut self, p: &mut Pen, rows: &[Line], hit: &mut Hit, now: f64, window: Rect) {
        let w = p.st.words.clone();
        let area = p.rect(503.0, 122.0, 676.0, 520.0);
        let shown = rows.len().min(SHOWN);
        let mut parts: Vec<(Option<&Line>, &str, u64)> = rows[..shown].iter().map(|r| (Some(r), r.name.as_str(), r.bytes)).collect();
        let rest: u64 = rows[shown..].iter().map(|r| r.bytes).sum();
        if rest > 0 {
            parts.push((None, w.other_items, rest));
            parts.sort_by_key(|q| std::cmp::Reverse(q.2));
        }
        // Boyutla büyür, ama daha yavaş: tek büyük klasör ötekileri seçilemez kılmasın.
        let top = parts.first().map_or(1.0, |q| q.2.max(1) as f32);
        let radii: Vec<f32> = parts.iter().map(|q| (q.2 as f32 / top).powf(0.3).max(0.19)).collect();
        let spots = pack(&radii);
        let mut bounds = Rect::NOTHING;
        for (c, r) in spots.iter().zip(&radii) {
            bounds = bounds.union(Rect::from_center_size(pos2(c[0], c[1]), vec2(r * 2.0, r * 2.0)));
        }
        let t = self.since.map_or(1.0, |s| ((now - s) / OPEN_SECONDS).clamp(0.0, 1.0)) as f32;
        let grow = 1.0 - (1.0 - t).powi(3);
        if t < 1.0 {
            p.ui.ctx().request_repaint();
        }
        if !bounds.is_positive() {
            return;
        }
        let k = (area.width() / bounds.width()).min(area.height() / bounds.height()).min(area.height() / 2.6) * (0.72 + 0.28 * grow);
        for ((c, r), (row, name, bytes)) in spots.iter().zip(&radii).zip(&parts) {
            let m = area.center() + (pos2(c[0], c[1]) - bounds.center()) * k;
            let r = (r * k - 4.0).max(4.0);
            let i = row.map(|q| q.tag);
            let picked = row.is_some_and(|q| q.mark == 1.0);
            let resp = p.ui.interact(Rect::from_center_size(m, vec2(r * 2.0, r * 2.0)), p.ui.id().with(("kure", i)), Sense::click());
            info(&resp, i.is_some(), name);
            let over = resp.hovered() && p.ui.input(|i| i.pointer.hover_pos()).is_some_and(|q| q.distance(m) <= r);
            let show = r * p.ui.ctx().animate_value_with_time(resp.id.with("b"), if over && i.is_some() { 1.035 } else { 1.0 }, 0.15);
            let rect = Rect::from_center_size(m, vec2(show * 2.0, show * 2.0));
            // Birkaç boy yeter; ara boylar gerilir.
            let px = [48.0, 96.0, 192.0, 384.0].into_iter().find(|s| *s >= show * 2.0).unwrap_or(384.0);
            let (scale, col) = (p.ui.ctx().pixels_per_point(), p.theme.pair[0]);
            stamp(p.ui, format!("kure{col:?}{px}{picked}{scale}"), rect, || crate::bubble(col, px, scale, picked));
            self.inside(p, m, r, *row, name, *bytes);
            if !over {
                continue;
            }
            let (enters, toggles) = row.map_or((false, false), |q| (q.folder, !q.folder && !q.system));
            if resp.clicked() {
                if enters {
                    hit.enter = i;
                } else if toggles {
                    hit.toggle = i;
                }
            }
            if enters || toggles {
                p.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            match row {
                Some(q) => q.tell(p, window),
                None => say(p, window, &Balloon { title: name, facts: vec![format!("{}: {}", w.by_size, size_text(*bytes))], ..Balloon::default() }),
            }
        }
    }

    /// Kürenin içi: simge, sığarsa altında ad ve boyut.
    fn inside(&mut self, p: &Pen, m: egui::Pos2, r: f32, row: Option<&Line>, name: &str, bytes: u64) {
        let (x, y) = (m.x - p.o.x, m.y - p.o.y);
        // Adı yazılabilen küreler ve boyutu da yazılabilenler.
        let (named, sized) = (r > 40.0, r > 64.0);
        let up = if named { 0.2 * r } else { 0.0 };
        let size = if named { 0.78 * r } else { 0.95 * r };
        match row {
            Some(q) if q.note.is_empty() => self.emblem(p, x, y - up, size, q.tag, q.icon()),
            Some(q) => p.icon(x, y - up, size * 0.7, q.icon(), Some(p.theme.accent)),
            None => p.icon(x, y - up, size * 0.7, Icon::Layers, Some(p.theme.accent)),
        }
        if !named {
            return;
        }
        let fs = (r * 0.13).clamp(11.5, 17.0);
        let g = p.st.b(fs);
        let width = (r * 1.5).min(p.width(name, g.clone()));
        let line = if sized { 0.38 * r } else { 0.45 * r };
        p.line(x - width / 2.0, y + line, width + 1.0, name, g.clone(), WHITE);
        if sized {
            p.text(x, y + line + fs * 1.18, Align2::CENTER_CENTER, &size_text(bytes), g, WHITE);
        }
    }

    /// Listenin altında diskin ne kadarının dolu olduğu.
    fn usage(&self, p: &Pen) {
        let Some(disk) = &self.disk else { return };
        let (left, wide) = (LIST[0], LIST[2]);
        let taken = p.text(left + wide - 2.0, 673.0, Align2::RIGHT_CENTER, &disk.text, p.st.m(13.5), faint(200)).width();
        p.line(left + 1.0, 673.0, wide - taken - 14.0, &disk.name, p.st.m(15.0), WHITE);
        p.room(left, 690.0, wide, disk);
    }

    /// Yol çubuğunun sağında geçen bakıştan bu yana büyüyenler. Seçilenin klasörüne giden yolu döndürür.
    fn growth(&mut self, p: &mut Pen) -> Option<Vec<usize>> {
        let grown = self.grown.as_ref().filter(|g| !g.rows.is_empty())?;
        let left = RIGHT - 9.0 - p.button_width(&grown.button, Some(Icon::Chart));
        if p.button("harita-buyuyen", left, 63.0, &grown.button, Some(Icon::Chart), Kind::Glass, true) {
            self.listing = true;
            return None;
        }
        if !self.listing {
            return None;
        }
        let theme = p.theme;
        let line = |r: &super::GrownRow| if r.folder { Icon::Folder } else { Icon::Paper };
        let lines: Vec<Row> = grown.rows.iter().map(|r| Row { theme, icon: line(r), title: &r.name, note: &r.note }).collect();
        let window = p.ui.max_rect();
        let hit = popover(p.ui, window, p.rect(RIGHT, 108.0, 0.0, 0.0).min, p.st, &theme, &grown.title, &lines)?;
        self.listing = false;
        // Bulunduğu klasör açılır; kendisi orada seçilebilir.
        hit.and_then(|i| grown.rows.get(i)).and_then(|r| r.way.split_last()).map(|(_, above)| above.to_vec())
    }
}

/// Basılan satır ya da küre.
#[derive(Default)]
struct Hit {
    toggle: Option<usize>,
    enter: Option<usize>,
    reveal: Option<usize>,
}

/// Açık klasörün içindekiler, büyükten küçüğe.
fn lines(root: &Node, path: &[usize], above: &HashSet<usize>) -> Option<Vec<Line>> {
    // İşaretli bir klasörün içindeki her şey işaretli görünür.
    let whole = root.covered(path);
    let line = |c: &Node| Line {
        tag: c.tag,
        name: c.name.clone(),
        bytes: c.size(),
        folder: !c.children.is_empty(),
        mark: match () {
            () if whole || c.picked => 1.0,
            () if above.contains(&c.tag) => 0.5,
            () => 0.0,
        },
        system: c.system,
        opens: c.opens(),
        cloud: c.warns,
        note: c.note.clone(),
        files: c.files,
        changed: c.changed.clone(),
    };
    let mut rows: Vec<Line> = root.at(path)?.children.iter().map(line).collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.bytes));
    Some(rows)
}

/// Fare bir süredir yerinde mi? Değilse durduğunda yeniden bakılır.
fn ui_still(ui: &egui::Ui) -> bool {
    let rest = ui.input(|i| i.pointer.time_since_last_movement());
    if rest < REST {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f32(REST - rest + 0.02));
    }
    rest >= REST
}

/// Yol çubuğundaki geri ya da ileri düğmesi.
fn turn(p: &mut Pen, x: f32, y: f32, back: bool, on: bool) -> bool {
    let r = Rect::from_center_size(p.o + vec2(x, y), vec2(24.0, 24.0));
    let resp = p.ui.interact(r, p.ui.id().with(("adim", back)), if on { Sense::click() } else { Sense::hover() });
    info(&resp, on, if back { p.st.words.back } else { p.st.words.forward });
    let lift = if on && resp.hovered() { 24 } else { 0 };
    p.panel(r, 7.0, 26 + lift, 20 + lift, 20);
    let d = if back { -1.0 } else { 1.0 };
    let v = [vec2(-2.4, -5.0), vec2(2.6, 0.0), vec2(-2.4, 5.0)].map(|v| r.center() + vec2(v.x * d, v.y));
    p.ui.painter().add(egui::Shape::line(v.to_vec(), egui::Stroke::new(1.7_f32, faint(if on { 235 } else { 90 }))));
    on && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Altta seçilenlerin toplamı ve düğme. Basıldı mı?
fn chosen(p: &mut Pen, bytes: u64, count: usize) -> bool {
    const Y: f32 = 680.0;
    let w = p.st.words.clone();
    let text = if count == 0 { w.none_picked.to_owned() } else { w.picked.replace("{}", &format!("{count} {}", w.items)) };
    let size = if count == 0 { "0 KB".to_owned() } else { size_text(bytes) };
    let (a, b) = (p.width(&text, p.st.m(15.0)), p.width(&size, p.st.m(15.0)));
    let from = 768.0 - (a + b + 22.0) / 2.0;
    p.text(from, Y, Align2::LEFT_CENTER, &text, p.st.m(15.0), WHITE);
    p.ui.painter().rect_filled(p.rect(from + a + 11.0, Y - 8.0, 1.0, 16.0), 0.0, faint(100));
    p.text(from + a + 22.0, Y, Align2::LEFT_CENTER, &size, p.st.m(15.0), faint(200));
    main_button(p, "harita-incele", RIGHT, Y, w.review_remove, count > 0, &Tones::of(&crate::Theme::VIOLET))
}

#[cfg(test)]
mod tests {
    use super::pack;

    #[test]
    fn circles_never_overlap() {
        let r = [1.0, 0.9, 0.72, 0.6, 0.55, 0.4, 0.33, 0.3, 0.22, 0.2, 0.17, 0.17, 0.17];
        let p = pack(&r);
        for i in 0..r.len() {
            for j in 0..i {
                let d = (p[i][0] - p[j][0]).hypot(p[i][1] - p[j][1]);
                assert!(d >= r[i] + r[j] - 0.02, "{i} {j} {d}");
            }
        }
        assert_eq!(pack(&[1.0]).len(), 1);
        assert!(pack(&[]).is_empty());
    }
}
