//! Etkinlik sayfası: kazanılan zaman, temizlenen alan, koruma ve bulut.

use super::data::size_text;
use super::kit::{faint, Kind, Pen, Style, WHITE};
use super::PAGE;
use crate::widgets::color;
use crate::{Icon, Rgb, Theme};
use egui::epaint::Mesh;
use egui::{pos2, vec2, Align2, Color32, Rect, Shape, Stroke, Ui};

/// Çubuk grafikte bir dilim.
pub struct Slice {
    pub name: String,
    pub bytes: u64,
    pub color: Rgb,
}

pub struct Activity {
    pub theme: Theme,
    pub title: String,
    pub since: String,
    /// Kazanılan toplam dakika ve bu ayki artış.
    pub minutes: u32,
    pub month_minutes: u32,
    /// Eğrinin noktaları (0'dan büyük, herhangi bir ölçekte).
    pub history: Vec<f32>,
    /// Eğrinin altına yazılan ay adları.
    pub months: Vec<String>,
    pub storage: Vec<Slice>,
    pub month_bytes: u64,
    pub scanned: u64,
    pub threats: Vec<(String, String)>,
    pub clouds: Vec<Slice>,
    /// Kart başlıkları: zaman, alan, koruma, bulut.
    pub names: [String; 4],
    /// "bu ay", "tarandı", "son tehditler"
    pub words: [String; 3],
    /// Saat ve dakikanın kısa adı.
    pub units: [String; 2],
    /// Daha yapılmamış kartlar; rakam yerine "yakında" yazar.
    pub soon: [bool; 4],
    /// Son temizliği geri alan düğmenin yazısı ve altındaki açıklama; geri alınacak bir şey yoksa `None`.
    pub back: Option<[String; 2]>,
    opened: Option<f64>,
}

impl Activity {
    pub fn new(theme: Theme, title: impl Into<String>, since: impl Into<String>) -> Self {
        Self {
            theme,
            title: title.into(),
            since: since.into(),
            minutes: 0,
            month_minutes: 0,
            history: Vec::new(),
            months: Vec::new(),
            storage: Vec::new(),
            month_bytes: 0,
            scanned: 0,
            threats: Vec::new(),
            clouds: Vec::new(),
            names: ["Kazanılan Zaman", "Temizlenen Alan", "Zararlı Taraması", "Bulutta Açılan Yer"].map(Into::into),
            words: ["bu ay", "öğe tarandı", "Son bulunanlar"].map(Into::into),
            units: ["sa", "dk"].map(Into::into),
            soon: [false; 4],
            back: None,
            opened: None,
        }
    }

    /// Sayfa yeniden açılınca çubuklar baştan dolsun diye çağır.
    pub fn replay(&mut self) {
        self.opened = None;
    }

    /// Kartlardaki "Ayrıntı" düğmesi: 0 zaman, 1 alan, 2 koruma, 3 bulut. 4: son temizlik geri alınsın.
    pub fn show(&mut self, ui: &mut Ui, area: Rect, st: &Style) -> Option<usize> {
        let now = ui.input(|i| i.time);
        let t = ((now - *self.opened.get_or_insert(now)) / 1.2).clamp(0.0, 1.0) as f32;
        let grow = 1.0 - (1.0 - t).powi(3);
        if t < 1.0 {
            ui.ctx().request_repaint();
        }
        let extra = ((area.size() - vec2(PAGE[0], PAGE[1])) / 2.0).max(egui::Vec2::ZERO);
        let mut p = Pen::new(ui, area.min + extra, st, self.theme);
        p.text(301.0, 78.0, Align2::LEFT_CENTER, &self.title, st.l(42.0), WHITE);
        p.text(302.0, 116.0, Align2::LEFT_CENTER, &self.since, st.r(16.0), faint(170));
        let boxes = [(302.0, 148.0, 506.0, 262.0), (824.0, 148.0, 336.0, 262.0), (302.0, 426.0, 336.0, 262.0), (654.0, 426.0, 506.0, 262.0)];
        let icons = [Icon::Clock, Icon::Disk, Icon::Shield, Icon::Cloud];
        let themes = [Theme::VIOLET, Theme::GREEN, Theme::MAGENTA, Theme::SKY];
        let mut hit = None;
        if let Some([label, note]) = &self.back {
            let w = p.button_width(label, Some(Icon::Restart));
            if p.button("son-temizlik", 1160.0 - w, 62.0, label, Some(Icon::Restart), Kind::Glass, true) {
                hit = Some(4);
            }
            p.text(1160.0, 116.0, Align2::RIGHT_CENTER, note, st.r(14.0), faint(150));
        }
        for (i, (x, y, w, h)) in boxes.into_iter().enumerate() {
            let r = p.rect(x, y, w, h);
            p.panel(r, 16.0, 30, 20, 50);
            p.badge(x + 34.0, y + 34.0, 30.0, &themes[i], icons[i]);
            p.line(x + 60.0, y + 34.0, w - 170.0, &self.names[i], st.m(15.0), faint(215));
            if self.soon[i] {
                p.text(x + 20.0, y + 84.0, Align2::LEFT_CENTER, st.words.soon, st.l(24.0), faint(150));
                continue;
            }
            let bw = p.button_width(st.words.review, None);
            if p.button(("etkinlik", i), x + w - 18.0 - bw, y + 19.0, st.words.review, None, Kind::Glass, true) {
                hit = Some(i);
            }
        }

        if !self.soon[0] {
            self.time_card(&p, boxes[0], grow);
        }
        if !self.soon[1] {
            self.space_card(&p, boxes[1], grow);
        }
        if !self.soon[2] {
            self.threat_card(&p, boxes[2], grow);
        }
        if !self.soon[3] {
            self.cloud_card(&p, boxes[3], grow);
        }
        hit
    }

    fn time_card(&self, p: &Pen, (x, y, w, _): (f32, f32, f32, f32), grow: f32) {
        let st = p.st;
        p.text(x + 20.0, y + 84.0, Align2::LEFT_CENTER, &time_text((self.minutes as f32 * grow) as u32, &self.units), st.l(36.0), WHITE);
        let tw = p.width(&time_text(self.minutes, &self.units), st.l(36.0)).max(p.width("88 sa 88 dk", st.l(36.0)));
        chip(p, x + 32.0 + tw, y + 74.0, &format!("+{} {}", time_text(self.month_minutes, &self.units), self.words[0]));
        self.curve(p, p.rect(x + 20.0, y + 122.0, w - 40.0, 100.0), grow);
        let n = self.months.len();
        for (i, m) in self.months.iter().enumerate() {
            let mx = x + 34.0 + (w - 68.0) * i as f32 / (n.max(2) - 1) as f32;
            p.text(mx, y + 243.0, Align2::CENTER_CENTER, m, st.r(12.0), faint(140));
        }
    }

    fn space_card(&self, p: &Pen, (x, y, w, _): (f32, f32, f32, f32), grow: f32) {
        let st = p.st;
        let sum: u64 = self.storage.iter().map(|s| s.bytes).sum();
        p.text(x + 20.0, y + 84.0, Align2::LEFT_CENTER, &size_text((sum as f64 * grow as f64) as u64), st.l(36.0), WHITE);
        let month = format!("+{}", size_text(self.month_bytes));
        let cw = p.width(&month, st.m(13.0)) + 16.0;
        chip(p, x + w - 20.0 - cw, y + 74.0, &month);
        bar(p, p.rect(x + 20.0, y + 122.0, w - 40.0, 16.0), &self.storage, grow);
        legend(p, x + 20.0, y + 166.0, w - 40.0, &self.storage);
    }

    fn threat_card(&self, p: &Pen, (x, y, w, _): (f32, f32, f32, f32), grow: f32) {
        let st = p.st;
        p.text(x + 20.0, y + 84.0, Align2::LEFT_CENTER, &thousands((self.scanned as f64 * grow as f64) as u64), st.l(36.0), WHITE);
        p.text(x + 20.0, y + 114.0, Align2::LEFT_CENTER, &self.words[1], st.r(14.0), faint(170));
        p.text(x + 20.0, y + 148.0, Align2::LEFT_CENTER, &self.words[2], st.m(13.0), faint(140));
        for (i, (name, when)) in self.threats.iter().take(3).enumerate() {
            let yy = y + 176.0 + i as f32 * 28.0;
            p.icon(x + 29.0, yy, 18.0, Icon::Bug, Some(Theme::MAGENTA.accent));
            p.line(x + 46.0, yy, w - 150.0, name, st.r(14.0), WHITE);
            p.text(x + w - 20.0, yy, Align2::RIGHT_CENTER, when, st.r(13.0), faint(150));
        }
    }

    fn cloud_card(&self, p: &Pen, (x, y, w, _): (f32, f32, f32, f32), grow: f32) {
        let st = p.st;
        let sum: u64 = self.clouds.iter().map(|s| s.bytes).sum();
        p.text(x + 20.0, y + 84.0, Align2::LEFT_CENTER, &size_text((sum as f64 * grow as f64) as u64), st.l(36.0), WHITE);
        bar(p, p.rect(x + 20.0, y + 122.0, w - 40.0, 16.0), &self.clouds, grow);
        legend(p, x + 20.0, y + 166.0, w - 40.0, &self.clouds);
    }

    fn curve(&self, p: &Pen, r: Rect, grow: f32) {
        let n = self.history.len();
        if n < 2 {
            return;
        }
        let top = self.history.iter().copied().fold(1e-6, f32::max);
        let at = |i: usize| self.history[i.min(n - 1)] / top;
        let steps = 120;
        let mut line = Vec::with_capacity(steps + 1);
        let mut fill = Mesh::default();
        let tint = color(self.theme.accent);
        for s in 0..=steps {
            let u = s as f32 / steps as f32 * (n - 1) as f32;
            let i = u as usize;
            let k = u - i as f32;
            let k = k * k * (3.0 - 2.0 * k);
            let v = (at(i) + (at(i + 1) - at(i)) * k) * grow;
            let q = pos2(r.left() + r.width() * s as f32 / steps as f32, r.bottom() - v * r.height() * 0.92);
            line.push(q);
            fill.colored_vertex(q, tint.gamma_multiply(0.38));
            fill.colored_vertex(pos2(q.x, r.bottom()), Color32::TRANSPARENT);
            if s > 0 {
                let b = s as u32 * 2;
                fill.add_triangle(b - 2, b - 1, b);
                fill.add_triangle(b - 1, b, b + 1);
            }
        }
        let g = p.ui.painter();
        for i in 0..3 {
            let y = r.top() + r.height() * i as f32 / 2.0;
            g.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0_f32, faint(16)));
        }
        g.add(Shape::mesh(fill));
        let end = line[line.len() - 1];
        g.add(Shape::line(line, Stroke::new(2.5_f32, tint)));
        g.circle_filled(end, 5.0, WHITE);
        g.circle_filled(end, 3.0, tint);
    }
}

fn chip(p: &Pen, x: f32, y: f32, s: &str) {
    let w = p.width(s, p.st.m(13.0)) + 16.0;
    let r = p.rect(x, y, w, 22.0);
    p.panel(r, 8.0, 40, 34, 0);
    p.ui.painter().text(r.center(), Align2::CENTER_CENTER, s, p.st.m(13.0), Color32::from_rgb(168, 240, 186));
}

fn bar(p: &Pen, r: Rect, parts: &[Slice], grow: f32) {
    let g = p.ui.painter();
    g.rect_filled(r, 5.0, faint(24));
    let sum = parts.iter().map(|s| s.bytes).sum::<u64>().max(1) as f32;
    let mut x = r.left();
    for s in parts {
        let w = r.width() * s.bytes as f32 / sum * grow;
        if w > 3.0 {
            g.rect_filled(Rect::from_min_size(pos2(x, r.top()), vec2(w - 2.0, r.height())), 3.0, color(s.color));
        }
        x += w;
    }
}

fn legend(p: &Pen, x: f32, y: f32, w: f32, parts: &[Slice]) {
    for (i, s) in parts.iter().take(3).enumerate() {
        let yy = y + i as f32 * 29.0;
        p.ui.painter().circle_filled(p.o + vec2(x + 6.0, yy), 5.0, color(s.color));
        p.line(x + 22.0, yy, w - 110.0, &s.name, p.st.r(14.0), WHITE);
        p.text(x + w, yy, Align2::RIGHT_CENTER, &size_text(s.bytes), p.st.m(14.0), faint(200));
    }
}

fn time_text(m: u32, [hours, minutes]: &[String; 2]) -> String {
    match (m / 60, m % 60) {
        (0, m) => format!("{m} {minutes}"),
        (h, 0) => format!("{h} {hours}"),
        (h, m) => format!("{h} {hours} {m} {minutes}"),
    }
}

/// Sayfanın diline göre "1.234" ya da "1,234" yazar.
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(if super::data::comma() { '.' } else { ',' });
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_well() {
        let units = ["sa", "dk"].map(String::from);
        assert_eq!(time_text(45, &units), "45 dk");
        assert_eq!(time_text(120, &units), "2 sa");
        assert_eq!(time_text(135, &units), "2 sa 15 dk");
        assert_eq!(thousands(1_284_310), "1.284.310");
        assert_eq!(thousands(12), "12");
    }
}
