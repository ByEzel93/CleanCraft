//! Disk haritası: solda liste, sağda boyutuna göre büyüyen küreler.

use super::data::{size_text, Grown, Node};
use super::kit::{faint, mixed, popover, stamp, Kind, Pen, Row, WHITE};
use crate::widgets::info;
use crate::{Icon, Rgb};
use egui::{pos2, vec2, Align2, Rect, ScrollArea, Sense, UiBuilder};
use std::collections::HashSet;

const SHOWN: usize = 12;
const OPEN_SECONDS: f64 = 0.49;

/// Yol satırının sığacağı genişlik; sağında doluluk çubuğu var.
const WAY: f32 = 620.0;

/// Haritada istenen iş.
pub(crate) enum Act {
    Review,
    Reveal(usize),
}

#[derive(Default)]
pub(crate) struct MapView {
    /// Açık olan klasöre giden numaralar.
    path: Vec<usize>,
    /// Klasörün açıldığı an; küreler oradan büyür.
    since: Option<f64>,
    marks: Option<Marks>,
    pub grown: Option<Grown>,
    /// Büyüyenlerin listesi açık.
    pub listing: bool,
}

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
    note: String,
}

impl Line {
    fn icon(&self) -> Icon {
        match (self.system && !self.opens, self.folder) {
            (true, _) if self.note.is_empty() => Icon::Lock,
            (false, true) => Icon::Folder,
            _ => Icon::Copy,
        }
    }
    fn tip(&self, w: &super::kit::Words) -> String {
        let more = match (self.system, self.opens) {
            _ if !self.note.is_empty() => &self.note,
            (true, true) => w.open_it,
            (true, false) => w.system_item,
            _ => "",
        };
        let first = format!("{}  ·  {}", self.name, size_text(self.bytes));
        if more.is_empty() {
            first
        } else {
            format!("{first}\n{more}")
        }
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
        self.path = path;
        self.since = Some(now);
    }

    pub fn show(&mut self, p: &mut Pen, root: &mut Node) -> Option<Act> {
        let w = p.st.words.clone();
        let now = p.ui.input(|i| i.time);
        while root.at(&self.path).is_none() {
            self.path.pop();
        }
        // Yol satırı. Sığmazsa baştaki klasörler "…" olur; o da bir üsttekini açar.
        let mut x = 284.0;
        let mut jump = None;
        let deep = self.path.len();
        let font = |p: &Pen, depth: usize| if depth == deep { p.st.m(18.0) } else { p.st.r(18.0) };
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
        for (depth, name, width) in names.into_iter().rev() {
            let last = depth == deep;
            let font = font(p, depth);
            let r = p.rect(x, 74.0, width, 26.0);
            if !last {
                let resp = p.ui.interact(r, p.ui.id().with(("yol", depth)), Sense::click());
                info(&resp, true, &name);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    jump = Some(self.path[..depth].to_vec());
                }
            }
            p.line(x, 87.0, width + 1.0, &name, font, faint(if last { 255 } else { 160 }));
            x += width;
            if !last {
                p.text(x + 12.0, 86.0, Align2::CENTER_CENTER, "›", p.st.r(18.0), faint(130));
                x += 24.0;
            }
        }
        let total = root.size().max(1);
        let here = root.at(&self.path)?;
        let size = here.size().max(1);
        // Doluluk çubuğu.
        let bar = p.rect(938.0, 92.0, 230.0, 6.0);
        p.text(1168.0, 78.0, Align2::RIGHT_CENTER, &format!("{} {}", size_text(size), w.used), p.st.r(13.0), faint(180));
        p.ui.painter().rect_filled(bar, 3.0, faint(40));
        let part = Rect::from_min_size(bar.min, vec2((bar.width() * (size as f32 / total as f32)).max(6.0), 6.0));
        p.ui.painter().rect_filled(part, 3.0, crate::widgets::color(p.theme.accent));

        let marks = self.marks.get_or_insert_with(|| Marks::of(root));
        // İşaretli bir klasörün içindeki her şey işaretli görünür.
        let whole = root.covered(&self.path);
        let mut rows: Vec<Line> = here
            .children
            .iter()
            .map(|c| Line {
                tag: c.tag,
                name: c.name.clone(),
                bytes: c.size(),
                folder: !c.children.is_empty(),
                mark: if whole || c.picked {
                    1.0
                } else if marks.above.contains(&c.tag) {
                    0.5
                } else {
                    0.0
                },
                system: c.system,
                opens: c.opens(),
                note: c.note.clone(),
            })
            .collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.bytes));
        let mut toggle = None;
        let mut enter = None;
        let mut reveal = None;

        // Sol liste.
        let r = p.rect(278.0, 116.0, 306.0, 512.0);
        p.panel(r, 20.0, 26, 14, 50);
        let (o, st, theme) = (p.o, p.st, p.theme);
        let list = p.rect(284.0, 124.0, 294.0, 496.0);
        p.ui.scope_builder(UiBuilder::new().max_rect(list).id_salt("harita-liste"), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().id_salt(("harita", &self.path)).auto_shrink(false).show_rows(ui, 46.0, rows.len(), |ui, range| {
                for row in &rows[range] {
                    let (rect, resp) = ui.allocate_exact_size(vec2(286.0, 46.0), Sense::click());
                    info(&resp, true, &row.name);
                    let mut p = Pen::new(ui, o, st, theme);
                    let (x, y) = (rect.left() - o.x, rect.top() - o.y);
                    if resp.hovered() {
                        p.panel(rect, 12.0, 26, 18, 0);
                    }
                    if p.check(("dugum", row.tag), x + 20.0, y + 23.0, row.mark, &row.name, !row.system) {
                        toggle = Some(row.tag);
                    } else if resp.clicked() {
                        if row.folder {
                            enter = Some(row.tag);
                        } else if !row.system {
                            toggle = Some(row.tag);
                        }
                    }
                    p.icon(x + 48.0, y + 23.0, 22.0, row.icon(), row.folder.then_some(theme.accent));
                    p.line(x + 66.0, y + 23.0, 132.0, &row.name, st.r(14.0), WHITE);
                    p.text(x + if row.folder { 264.0 } else { 276.0 }, y + 23.0, Align2::RIGHT_CENTER, &size_text(row.bytes), st.m(13.0), faint(210));
                    if row.folder {
                        p.text(x + 275.0, y + 22.0, Align2::CENTER_CENTER, "›", st.r(17.0), faint(140));
                    }
                    if row.note.is_empty() {
                        resp.context_menu(|ui| {
                            if ui.button(st.words.reveal).clicked() {
                                reveal = Some(row.tag);
                                ui.close();
                            }
                        });
                    }
                    resp.on_hover_text(row.tip(&st.words));
                }
            });
        });

        // Küreler.
        let area = p.rect(604.0, 116.0, 572.0, 512.0);
        let shown = rows.len().min(SHOWN);
        let mut parts: Vec<(Option<&Line>, &str, u64)> = rows[..shown].iter().map(|r| (Some(r), r.name.as_str(), r.bytes)).collect();
        let rest: u64 = rows[shown..].iter().map(|r| r.bytes).sum();
        if rest > 0 {
            parts.push((None, w.other_items, rest));
            parts.sort_by_key(|q| std::cmp::Reverse(q.2));
        }
        // Alan boyutla orantılı; en küçükler de tıklanabilir kalsın.
        let top = parts.first().map_or(1.0, |q| q.2.max(1) as f32);
        let radii: Vec<f32> = parts.iter().map(|q| (q.2 as f32 / top).sqrt().max(0.17)).collect();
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
        if bounds.is_positive() {
            let k = (area.width() / bounds.width()).min(area.height() / bounds.height()).min(area.height() / 2.4) * (0.72 + 0.28 * grow);
            for ((c, r), (row, name, bytes)) in spots.iter().zip(&radii).zip(&parts) {
                let m = area.center() + (pos2(c[0], c[1]) - bounds.center()) * k;
                let r = (r * k - 3.0).max(4.0);
                let i = row.map(|q| q.tag);
                let picked = row.is_some_and(|q| q.mark == 1.0);
                let resp = p.ui.interact(Rect::from_center_size(m, vec2(r * 2.0, r * 2.0)), p.ui.id().with(("kure", i)), Sense::click());
                info(&resp, i.is_some(), name);
                let over = resp.hovered() && p.ui.input(|i| i.pointer.hover_pos()).is_some_and(|q| q.distance(m) <= r);
                let col: Rgb = match row {
                    Some(q) if q.folder && (!q.system || q.opens) => theme.pair[0].map(|v| v * 1.35),
                    Some(q) if !q.system => theme.accent.map(|v| v * 0.86),
                    _ => [0.42, 0.40, 0.52],
                };
                let show = r * p.ui.ctx().animate_value_with_time(resp.id.with("b"), if over && i.is_some() { 1.035 } else { 1.0 }, 0.15);
                let rect = Rect::from_center_size(m, vec2(show * 2.0, show * 2.0));
                // Birkaç boy yeter; ara boylar gerilir.
                let px = [48.0, 96.0, 192.0, 384.0].into_iter().find(|s| *s >= show * 2.0).unwrap_or(384.0);
                let scale = p.ui.ctx().pixels_per_point();
                stamp(p.ui, format!("kure{col:?}{px}{picked}{scale}"), rect, || crate::bubble(col, px, scale, picked));
                if r > 26.0 {
                    let fs = (r * 0.2).clamp(11.0, 19.0);
                    let g = p.st.m(fs);
                    let width = (r * 1.62).min(p.width(name, g.clone()));
                    let (mx, my) = (m.x - p.o.x, m.y - p.o.y);
                    p.line(mx - width / 2.0, my - fs * 0.55, width + 1.0, name, g, WHITE);
                    p.text(mx, my + fs * 0.75, Align2::CENTER_CENTER, &size_text(*bytes), p.st.r(fs * 0.86), faint(205));
                }
                if over {
                    let (enters, toggles) = row.map_or((false, false), |q| (q.folder, !q.folder && !q.system));
                    if resp.clicked() {
                        if enters {
                            enter = i;
                        } else if toggles {
                            toggle = i;
                        }
                    }
                    if enters || toggles {
                        p.ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    resp.on_hover_text(row.map_or_else(|| format!("{name}  ·  {}", size_text(*bytes)), |q| q.tip(&w)));
                }
            }
        }

        let mut open = false;
        let bar = p.rect(278.0, 640.0, 898.0, 56.0);
        crate::pages::kit::panel(p.ui, bar, 18.0, mixed(&theme, 0.7, 0.4), mixed(&theme, 0.4, 0.5), 60);
        let text = if marks.count == 0 { format!("{}: 0", w.selected) } else { format!("{}: {}  ·  {}", w.selected, size_text(marks.bytes), marks.count) };
        p.text(300.0, 668.0, Align2::LEFT_CENTER, &text, p.st.m(15.0), WHITE);
        let bw = p.button_width(w.review_remove, None);
        if p.button("harita-incele", 1158.0 - bw, 653.0, w.review_remove, None, Kind::Accent, marks.count > 0) {
            open = true;
        }

        if let Some(grown) = self.grown.as_ref().filter(|g| !g.rows.is_empty()) {
            let left = 1158.0 - bw - 12.0 - p.button_width(&grown.button, Some(Icon::Chart));
            if p.button("harita-buyuyen", left, 653.0, &grown.button, Some(Icon::Chart), Kind::Glass, true) {
                self.listing = true;
            } else if self.listing {
                let line = |r: &super::GrownRow| if r.folder { Icon::Folder } else { Icon::Paper };
                let lines: Vec<Row> = grown.rows.iter().map(|r| Row { theme, icon: line(r), title: &r.name, note: &r.note }).collect();
                // Liste düğmenin üstünde biter.
                let top = p.rect(1176.0, 628.0 - 58.0 - lines.len() as f32 * 66.0, 0.0, 0.0).min;
                let window = p.ui.max_rect();
                if let Some(hit) = popover(p.ui, window, top, p.st, &theme, &grown.title, &lines) {
                    self.listing = false;
                    // Bulunduğu klasör açılır; kendisi orada seçilebilir.
                    jump = hit.and_then(|i| grown.rows.get(i)).and_then(|r| r.way.split_last()).map(|(_, above)| above.to_vec()).or(jump);
                }
            }
        }

        if let Some(i) = toggle {
            let mut path = self.path.clone();
            path.push(i);
            root.toggle(&path);
            self.marks = None;
        }
        if let Some(i) = enter {
            let mut path = self.path.clone();
            path.push(i);
            self.go(path, now);
        }
        if let Some(path) = jump {
            self.go(path, now);
        }
        if let Some(tag) = reveal {
            return Some(Act::Reveal(tag));
        }
        open.then_some(Act::Review)
    }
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
