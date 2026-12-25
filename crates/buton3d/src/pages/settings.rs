//! Ayarlar penceresi: üstte sekmeler, altında seçilen sekmenin ayarları. Kendi penceresinde durur, boyu sekmeye göre
//! değişir; [`Settings::size`] ne kadar yer istediğini söyler.

use super::kit::{faint, stamp, Pen, Style, WHITE};
use crate::widgets::{color, focus_ring, info};
use crate::{hex, Icon, Outline, Rgb, Theme};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{pos2, vec2, Align2, Color32, Context, FontId, Id, Rect, Response, ScrollArea, Sense, Shape, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, WidgetType};

/// Açılır listenin seçenekleri.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub options: Vec<String>,
    pub picked: usize,
}

/// Bir ayar satırı. `key`, değişince [`Change`] ile geri verilen sayıdır.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// Onay kutusu. `tip` doluysa yanındaki "i" onu gösterir; `menu` varsa arkasında bir liste açılır.
    Check {
        key: usize,
        name: String,
        tip: String,
        on: bool,
        menu: Option<(usize, Menu)>,
    },
    /// Yalnızca açılır liste.
    Pick {
        key: usize,
        name: String,
        menu: Menu,
    },
    /// "Hız: En yavaş".
    Fact {
        name: String,
        text: String,
    },
    /// Bir şeyin açık olup olmadığı ve düğmesi.
    State {
        key: usize,
        good: bool,
        text: String,
        button: String,
    },
    Note(String),
}

impl Line {
    pub fn check(key: usize, name: impl Into<String>, on: bool) -> Self {
        Self::Check { key, name: name.into(), tip: String::new(), on, menu: None }
    }

    /// "i" düğmesinin gösterdiği açıklama.
    pub fn tip(mut self, text: impl Into<String>) -> Self {
        if let Self::Check { tip, .. } = &mut self {
            *tip = text.into();
        }
        self
    }

    pub fn with(mut self, key: usize, options: Vec<String>, picked: usize) -> Self {
        if let Self::Check { menu, .. } = &mut self {
            *menu = Some((key, Menu { options, picked }));
        }
        self
    }
}

/// Başlığı olan satırlar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub title: String,
    pub note: String,
    pub lines: Vec<Line>,
}

/// Sol bölme: resim, altında başlık ve yazı ya da anahtar.
#[derive(Clone, Debug, PartialEq)]
pub struct Side {
    pub theme: Theme,
    /// Boşsa küçük bir menü resmi durur.
    pub icon: Option<Icon>,
    pub title: String,
    pub text: String,
    pub switch: Option<(usize, bool)>,
}

/// Ağaçtaki satır. Altındakiler varsa kutusu onların durumunu gösterir.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub key: usize,
    pub theme: Theme,
    pub icon: Icon,
    pub name: String,
    pub on: bool,
    pub inner: Vec<Node>,
}

impl Node {
    /// 0 kapalı, 1 açık, 0.5 karışık.
    fn state(&self) -> f32 {
        if self.inner.is_empty() {
            return f32::from(u8::from(self.on));
        }
        match self.inner.iter().filter(|n| n.on).count() {
            0 => 0.0,
            n if n == self.inner.len() => 1.0,
            _ => 0.5,
        }
    }
}

/// Soldaki listenin satırı ve sağda onun ağacı.
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub name: String,
    pub head: String,
    pub nodes: Vec<Node>,
}

/// Yoksayılan bir öğe.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub key: usize,
    pub icon: Icon,
    pub name: String,
    pub note: String,
}

/// Soldaki listenin satırı ve sağda onun öğeleri.
#[derive(Clone, Debug, PartialEq)]
pub struct Pile {
    pub theme: Theme,
    pub icon: Icon,
    pub name: String,
    pub things: Vec<Thing>,
    /// Elle eklenebiliyorsa "+" düğmesinin sayısı.
    pub add: Option<usize>,
    /// Yalnızca bu listeyi boşaltır.
    pub clear: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// Adları soldaki sütunda duran bölümler.
    Plain(Vec<Part>),
    /// Solda resimli bölme, sağda bölümler.
    Beside(Side, Vec<Part>),
    Tree {
        note: String,
        head: String,
        sets: Vec<Set>,
    },
    Piles {
        note: String,
        piles: Vec<Pile>,
        /// Hepsini boşaltır.
        clear: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub icon: Outline,
    pub name: String,
    pub body: Body,
}

/// Yoksayma listesinin yazıları.
#[derive(Clone, Copy, Debug, Default)]
pub struct Words {
    pub empty: &'static str,
    pub later: &'static str,
    pub add: &'static str,
    pub remove: &'static str,
    pub clear: [&'static str; 2],
    /// Boşaltmadan önceki soru: seçilen liste ve hepsi için başlık, sonra ortak açıklama.
    pub ask: [&'static str; 3],
    pub cancel: &'static str,
    pub confirm: &'static str,
}

/// Değişen ayarın sayısı ve yeni hali.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    On(usize, bool),
    Picked(usize, usize),
    Pressed(usize),
}

pub struct Settings {
    pub tabs: Vec<Tab>,
    pub at: usize,
    pub words: Words,
    /// Seçili olanın rengi; macOS'un vurgu rengi verilebilir.
    pub accent: Rgb,
    /// Ağaçta ve yoksayma listesinde soldan seçilen satır.
    set: usize,
    pile: usize,
    /// Seçilen öğenin sayısı.
    thing: Option<usize>,
    /// Boşaltma sorusu: basılınca verilecek sayı ve hepsi mi.
    asking: Option<(usize, bool)>,
}

impl Settings {
    pub fn new(words: Words) -> Self {
        Self { tabs: Vec::new(), at: 0, words, accent: hex(0x3478F6), set: 0, pile: 0, thing: None, asking: None }
    }

    /// Seçili sekmenin istediği pencere boyutu.
    pub fn size(&self, ctx: &Context, st: &Style) -> Vec2 {
        let body = match self.tabs.get(self.at).map(|t| &t.body) {
            Some(Body::Plain(parts)) => stack(parts, |p| plain_height(ctx, st, p)) + 2.0 * EDGE,
            Some(Body::Beside(_, parts)) => (stack(parts, |p| part_height(ctx, st, p, RIGHT)) + 2.0 * EDGE).max(300.0),
            Some(Body::Tree { .. }) => 24.0 + 34.0 + LIST + 24.0,
            Some(Body::Piles { .. }) => 24.0 + 34.0 + PILES + 48.0,
            None => 200.0,
        };
        vec2(WIDTH, (BAR + body).round())
    }

    /// Pencereyi çizer. Pencerenin düğmeleri sol üstte kendiliğinden durur.
    pub fn show(&mut self, ui: &mut Ui, st: &Style) -> Option<Change> {
        let area = ui.max_rect();
        let mut p = Pen::new(ui, area.min, st, Theme::BLUE);
        p.ground(area, GROUND);
        p.ui.painter().rect_filled(p.rect(0.0, 0.0, area.width(), BAR), 0.0, HEAD);
        p.ui.painter().rect_filled(p.rect(0.0, BAR - 1.0, area.width(), 1.0), 0.0, EDGE_LINE);
        self.at = self.at.min(self.tabs.len().saturating_sub(1));
        self.toolbar(&mut p);
        let (at, accent, words) = (self.at, color(self.accent), self.words);
        let tab = self.tabs.get_mut(at)?;
        let mut hand = Hand { p, accent, tab: at, hit: None };
        match &mut tab.body {
            Body::Plain(parts) => hand.plain(parts),
            Body::Beside(side, parts) => hand.beside(side, parts, area.height()),
            Body::Tree { note, head, sets } => hand.tree(note, head, sets, &mut self.set),
            Body::Piles { note, piles, clear } => {
                let asked = hand.piles(note, piles, words, [&mut self.pile], &mut self.thing);
                if let Some(all) = asked {
                    let one = piles.get(self.pile).map_or(*clear, |p| p.clear);
                    self.asking = Some((if all { *clear } else { one }, all));
                }
            }
        }
        let mut hit = hand.hit;
        if let Some((key, all)) = self.asking {
            match question(&mut hand.p, area, accent, words, all) {
                Some(true) => (hit, self.asking, self.thing) = (Some(Change::Pressed(key)), None, None),
                Some(false) => self.asking = None,
                None => {}
            }
        }
        hit
    }

    fn toolbar(&mut self, p: &mut Pen) {
        let width = p.ui.max_rect().width();
        if let Some(tab) = self.tabs.get(self.at) {
            p.text(width / 2.0, 15.5, Align2::CENTER_CENTER, &tab.name, p.st.b(13.0), TITLE);
        }
        let font = p.st.r(12.0);
        let cells: Vec<f32> = self.tabs.iter().map(|t| (p.width(&t.name, font.clone()) + 12.0).max(52.0)).collect();
        let gap = 2.5;
        let mut x = (width - cells.iter().sum::<f32>() - gap * cells.len().saturating_sub(1) as f32) / 2.0;
        for (i, (tab, w)) in self.tabs.iter().zip(cells).enumerate() {
            let r = p.rect(x, 32.0, w, 48.0);
            let resp = p.ui.interact(r, p.ui.id().with(("ayar-sekmesi", i)), Sense::click());
            resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, i == self.at, &tab.name));
            let picked = i == self.at;
            if picked || resp.hovered() {
                p.ui.painter().rect_filled(r, 8.0, if picked { PLATE } else { faint(12) });
            }
            let ink = if picked { self.accent } else { hex(0x9C9B9B) };
            let s = p.ui.ctx().pixels_per_point();
            let place = Rect::from_center_size(p.o + vec2(x + w / 2.0, 48.0), Vec2::splat(27.0));
            stamp(p.ui, format!("sekme{:?}{ink:?}{s}", tab.icon), place, || crate::outline(tab.icon, 27.0, s, ink));
            p.text(x + w / 2.0, 68.0, Align2::CENTER_CENTER, &tab.name, font.clone(), color(ink));
            focus_ring(p.ui, &resp, r, 8.0);
            if resp.clicked() {
                (self.at, self.thing, self.asking) = (i, None, None);
            }
            x += w + gap;
        }
    }
}

const WIDTH: f32 = 720.0;
/// Sekmelerin durduğu üst bölümün boyu.
const BAR: f32 = 88.0;
const EDGE: f32 = 32.0;
const SIDE: f32 = 192.0;
/// Sol bölmenin yanında satırlara kalan genişlik.
const RIGHT: f32 = WIDTH - SIDE - 2.0 * EDGE;
/// Bölüm adlarının sütunu ve satırlara kalan genişlik.
const NAMES: f32 = 140.0;
const LINES: f32 = WIDTH - 24.0 - NAMES - 24.0 - EDGE;
const ROW: f32 = 20.0;
const GAP: f32 = 20.0;
/// Bölümler arasındaki çizginin iki yanındaki boşluk.
const AROUND: f32 = 24.0;
const LIST: f32 = 396.0;
/// Yoksayma listesinde bütün türler kaydırmadan görünür.
const PILES: f32 = 422.0;
const LEFT_LIST: f32 = 220.0;

const fn gray(v: u8) -> Color32 {
    Color32::from_gray(v)
}
const HEAD: Color32 = Color32::from_rgb(0x2B, 0x2A, 0x2A);
const GROUND: Color32 = gray(0x23);
const PANE: Color32 = gray(0x1E);
const PLATE: Color32 = gray(0x48);
const EDGE_LINE: Color32 = gray(0x35);
const DIVIDER: Color32 = gray(0x50);
const TITLE: Color32 = gray(0xB4);
const INK: Color32 = gray(0xE4);
const GREY: Color32 = gray(0x9C);

fn job(text: &str, font: FontId, w: f32, pitch: f32, ink: Color32) -> LayoutJob {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat { font_id: font, color: ink, line_height: Some(pitch), ..Default::default() });
    job.wrap = TextWrapping { max_width: w, ..Default::default() };
    job
}

/// Yazının bu genişlikte tuttuğu boy.
fn tall(ctx: &Context, text: &str, font: FontId, w: f32, pitch: f32) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    ctx.fonts_mut(|f| f.layout_job(job(text, font, w, pitch, WHITE))).size().y
}

const NOTE_PITCH: f32 = 17.0;
const NAME_PITCH: f32 = 18.0;
/// Hız, derinlik gibi satırlarda adın sütunu.
const FACT: f32 = 66.0;

fn line_height(ctx: &Context, st: &Style, line: &Line, w: f32) -> f32 {
    match line {
        Line::Check { menu: Some(_), .. } | Line::Pick { .. } => 24.0,
        Line::Check { name, tip, .. } => tall(ctx, name, st.r(14.0), w - if tip.is_empty() { 28.0 } else { 56.0 }, NAME_PITCH).max(ROW),
        Line::Fact { text, .. } => tall(ctx, text, st.r(12.0), w - FACT, NOTE_PITCH),
        Line::State { text, .. } => tall(ctx, text, st.m(14.0), w - 24.0, NAME_PITCH).max(ROW),
        Line::Note(text) => tall(ctx, text, st.r(12.0), w, NOTE_PITCH),
    }
}

/// İki satırın arası; "Hız, derinlik" satırları sık durur.
fn gap(above: &Line, below: &Line) -> f32 {
    match (above, below) {
        (Line::Fact { .. }, Line::Fact { .. }) => 10.0,
        (_, Line::Note(_)) => 8.0,
        _ => GAP,
    }
}

fn lines_height(ctx: &Context, st: &Style, lines: &[Line], w: f32) -> f32 {
    let rows: f32 = lines.iter().map(|l| line_height(ctx, st, l, w)).sum();
    rows + lines.windows(2).filter_map(|two| Some(gap(two.first()?, two.last()?))).sum::<f32>()
}

/// Başlığı ve açıklaması satırların üstünde duran bölüm.
fn part_height(ctx: &Context, st: &Style, part: &Part, w: f32) -> f32 {
    let head = if part.title.is_empty() { 0.0 } else { 22.0 + tall(ctx, &part.note, st.r(12.0), w, NOTE_PITCH) };
    let lines = lines_height(ctx, st, &part.lines, w);
    head + if head > 0.0 && lines > 0.0 { GAP } else { 0.0 } + lines
}

/// Adı soldaki sütunda duran bölüm.
fn plain_height(ctx: &Context, st: &Style, part: &Part) -> f32 {
    lines_height(ctx, st, &part.lines, LINES).max(tall(ctx, &part.title, st.b(15.0), NAMES, 20.0))
}

fn stack(parts: &[Part], height: impl Fn(&Part) -> f32) -> f32 {
    parts.iter().map(height).sum::<f32>() + (2.0 * AROUND + 1.0) * parts.len().saturating_sub(1) as f32
}

/// Bir sekmeyi çizen el; basılanı `hit` içinde tutar.
struct Hand<'a> {
    p: Pen<'a>,
    accent: Color32,
    tab: usize,
    hit: Option<Change>,
}

impl Hand<'_> {
    fn write(&self, x: f32, y: f32, w: f32, text: &str, font: FontId, pitch: f32, ink: Color32) -> f32 {
        let g = self.p.ui.painter().layout_job(job(text, font, w, pitch, ink));
        let h = if text.is_empty() { 0.0 } else { g.size().y };
        self.p.ui.painter().galley(self.p.o + vec2(x, y), g, ink);
        h
    }

    fn divider(&self, x: f32, y: f32, w: f32) {
        self.p.ui.painter().rect_filled(self.p.rect(x, y, w, 1.0), 0.0, DIVIDER);
    }

    fn plain(&mut self, parts: &mut [Part]) {
        let (ctx, st) = (self.p.ui.ctx().clone(), self.p.st);
        let mut y = BAR + EDGE;
        for (i, part) in parts.iter_mut().enumerate() {
            if i > 0 {
                self.divider(24.0, y + AROUND, WIDTH - 24.0 - EDGE);
                y += 2.0 * AROUND + 1.0;
            }
            self.write(24.0, y, NAMES, &part.title, st.b(15.0), 20.0, INK);
            self.lines(24.0 + NAMES + 24.0, y, LINES, &mut part.lines);
            y += plain_height(&ctx, st, part);
        }
    }

    fn beside(&mut self, side: &Side, parts: &mut [Part], height: f32) {
        let (ctx, st) = (self.p.ui.ctx().clone(), self.p.st);
        self.p.ui.painter().rect_filled(self.p.rect(0.0, BAR, SIDE, height - BAR), 0.0, PANE);
        self.p.ui.painter().rect_filled(self.p.rect(SIDE - 0.5, BAR, 1.0, height - BAR), 0.0, gray(0x46));
        self.side(side);
        let (x, mut y) = (SIDE + EDGE, BAR + EDGE);
        for (i, part) in parts.iter_mut().enumerate() {
            if i > 0 {
                self.divider(x, y + AROUND, RIGHT);
                y += 2.0 * AROUND + 1.0;
            }
            let mut below = y;
            if !part.title.is_empty() {
                self.write(x, y, RIGHT, &part.title, st.b(15.0), 20.0, INK);
                below += 22.0 + self.write(x, y + 22.0, RIGHT, &part.note, st.r(12.0), NOTE_PITCH, GREY);
                below += if part.lines.is_empty() { 0.0 } else { GAP };
            }
            self.lines(x, below, RIGHT, &mut part.lines);
            y += part_height(&ctx, st, part, RIGHT);
        }
    }

    fn side(&mut self, side: &Side) {
        let (middle, st) = (SIDE / 2.0, self.p.st);
        match side.icon {
            Some(icon) => self.p.object(middle, BAR + 112.0, 112.0, &side.theme, icon, None),
            None => self.little_menu(middle, BAR + 112.0),
        }
        let mut y = BAR + 184.0;
        if let Some((key, on)) = side.switch {
            let w = self.p.width(&side.title, st.r(14.0));
            let left = middle - (w + 12.0 + 38.0) / 2.0;
            self.p.text(left, y + 11.0, Align2::LEFT_CENTER, &side.title, st.r(14.0), INK);
            if self.switch(key, left + w + 12.0, y, on, &side.title) {
                self.hit = Some(Change::On(key, !on));
            }
            y += 34.0;
        } else if !side.title.is_empty() {
            self.p.text(middle, y + 7.0, Align2::CENTER_CENTER, &side.title, st.b(11.0), INK);
            y += 16.0;
        }
        let g = self.p.ui.painter().layout_job(LayoutJob { halign: egui::Align::Center, ..job(&side.text, st.r(12.0), SIDE - 32.0, NOTE_PITCH, GREY) });
        self.p.ui.painter().galley(self.p.o + vec2(middle, y), g, GREY);
    }

    /// Menü çubuğundan açılmış küçük bir menü.
    fn little_menu(&self, x: f32, y: f32) {
        let (bar, sheet) = (self.p.rect(x - 56.0, y - 50.0, 112.0, 16.0), self.p.rect(x - 34.0, y - 29.0, 84.0, 82.0));
        let ink = |k: f32, a: f32| super::kit::mixed(&Theme::VIOLET, k, a);
        super::kit::panel(self.p.ui, bar, 5.0, ink(1.35, 1.0), ink(1.05, 1.0), 90);
        super::kit::panel(self.p.ui, sheet, 9.0, ink(1.15, 1.0), ink(0.6, 1.0), 110);
        let paint = self.p.ui.painter();
        let at = |dx: f32, dy: f32| self.p.o + vec2(x + dx, y + dy);
        paint.rect_filled(Rect::from_center_size(at(-14.0, -42.0), vec2(20.0, 16.0)), 4.0, faint(70));
        for (dx, a) in [(-46.0, 150), (-14.0, 255), (14.0, 120), (28.0, 120), (42.0, 120)] {
            paint.circle_filled(at(dx, -42.0), 3.0, faint(a));
        }
        for (row, w) in [38.0, 48.0, 30.0, 42.0].into_iter().enumerate() {
            let dy = -15.0 + row as f32 * 18.0;
            paint.circle_filled(at(-22.0, dy), 4.0, faint(if row == 1 { 255 } else { 190 }));
            paint.rect_filled(Rect::from_min_size(at(-12.0, dy - 2.0), vec2(w, 4.0)), 2.0, faint(if row == 1 { 230 } else { 130 }));
        }
    }

    fn switch(&mut self, key: usize, x: f32, y: f32, on: bool, name: &str) -> bool {
        let r = self.p.rect(x, y, 38.0, 22.0);
        let resp = self.p.ui.interact(r, Id::new(("ayar-anahtari", key)), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(WidgetType::CheckBox, true, on, name));
        let t = self.p.ui.ctx().animate_bool_with_time(resp.id, on, 0.15);
        self.p.ui.painter().rect_filled(r, 11.0, super::kit::between(gray(0x4A), self.accent, t));
        self.p.ui.painter().circle_filled(pos2(r.left() + 11.0 + 16.0 * t, r.center().y), 9.0, WHITE);
        focus_ring(self.p.ui, &resp, r, 11.0);
        resp.clicked()
    }

    fn lines(&mut self, x: f32, mut y: f32, w: f32, lines: &mut [Line]) {
        let (ctx, st) = (self.p.ui.ctx().clone(), self.p.st);
        // Adı olan listeler alt alta aynı hizada durur.
        let named = lines.iter().filter_map(|l| if let Line::Pick { name, .. } = l { Some(self.p.width(name, st.r(14.0))) } else { None }).fold(0.0, f32::max);
        for i in 0..lines.len() {
            let room = match lines.get(i..) {
                Some([line, next, ..]) => gap(line, next),
                _ => 0.0,
            };
            let Some(line) = lines.get_mut(i) else { break };
            let h = line_height(&ctx, st, line, w);
            self.line(x, y, [w, h, named], line);
            y += h + room;
        }
    }

    fn line(&mut self, x: f32, y: f32, [w, h, named]: [f32; 3], line: &mut Line) {
        let st = self.p.st;
        match line {
            Line::Check { key, name, tip, on, menu } => {
                let mid = y + if menu.is_some() { h } else { ROW } / 2.0;
                let room = w - if tip.is_empty() { 28.0 } else { 56.0 };
                let wide = self.p.width(name, st.r(14.0)).min(room);
                let r = self.p.rect(x, y, 28.0 + wide, h);
                let resp = self.p.ui.interact(r, Id::new(("ayar-kutusu", self.tab, *key)), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(WidgetType::CheckBox, true, *on, name.as_str()));
                self.tick(x + 8.0, mid, f32::from(u8::from(*on)), &resp);
                self.write(x + 28.0, mid - NAME_PITCH / 2.0, room, name, st.r(14.0), NAME_PITCH, INK);
                if resp.clicked() {
                    self.hit = Some(Change::On(*key, !*on));
                }
                let mut next = x + 28.0 + wide + 12.0;
                if let Some((key, menu)) = menu {
                    next += self.menu(*key, next, y, menu, *on) + 12.0;
                }
                if !tip.is_empty() {
                    self.tip(*key, next, mid, tip);
                }
            }
            Line::Pick { key, name, menu } => {
                self.p.text(x, y + 12.0, Align2::LEFT_CENTER, name, st.r(14.0), INK);
                self.menu(*key, x + named + 22.0, y, menu, true);
            }
            Line::Fact { name, text } => {
                self.write(x, y, FACT, name, st.m(12.0), NOTE_PITCH, INK);
                self.write(x + FACT, y, w - FACT, text, st.r(12.0), NOTE_PITCH, GREY);
            }
            Line::State { key, good, text, button } => {
                let (paint, middle) = (self.p.ui.painter(), self.p.o + vec2(x + 8.0, y + ROW / 2.0));
                paint.circle_filled(middle, 8.0, color(if *good { hex(0x5BC36B) } else { hex(0xF2A93B) }));
                if *good {
                    self.p.icon(x + 8.0, y + ROW / 2.0, 12.0, Icon::Check, Some([1.0; 3]));
                } else {
                    // Ünlem: bir çubuk ve altında bir nokta.
                    paint.rect_filled(Rect::from_center_size(middle - vec2(0.0, 1.5), vec2(2.0, 6.0)), 1.0, Color32::WHITE);
                    paint.circle_filled(middle + vec2(0.0, 3.8), 1.2, Color32::WHITE);
                }
                self.write(x + 24.0, y + 1.0, w - 24.0, text, st.m(14.0), NAME_PITCH, INK);
                if !button.is_empty() {
                    let left = x + 24.0 + self.p.width(text, st.m(14.0)).min(w - 24.0) + 14.0;
                    if self.link(*key, left, y + ROW / 2.0, button) {
                        self.hit = Some(Change::Pressed(*key));
                    }
                }
            }
            Line::Note(text) => {
                self.write(x, y, w, text, st.r(12.0), NOTE_PITCH, GREY);
            }
        }
    }

    /// Onay kutusu; `state` 0 boş, 1 dolu, 0.5 karışık.
    fn tick(&self, x: f32, y: f32, state: f32, resp: &Response) {
        let r = Rect::from_center_size(self.p.o + vec2(x, y), Vec2::splat(16.0));
        let paint = self.p.ui.painter();
        if state > 0.0 {
            paint.rect_filled(r, 4.5, self.accent);
            let m = r.center();
            let mark =
                if state < 0.99 { vec![m - vec2(4.0, 0.0), m + vec2(4.0, 0.0)] } else { vec![m + vec2(-3.6, 0.4), m + vec2(-1.0, 3.2), m + vec2(3.8, -3.6)] };
            paint.add(Shape::line(mark, Stroke::new(1.8_f32, WHITE)));
        } else {
            paint.rect_filled(r, 4.5, faint(if resp.hovered() { 24 } else { 10 }));
            paint.rect_stroke(r.shrink(0.6), 4.0, Stroke::new(1.2_f32, self.accent), egui::StrokeKind::Middle);
        }
        focus_ring(self.p.ui, resp, r, 4.5);
    }

    /// Yazı gibi duran düğme.
    fn link(&mut self, key: usize, x: f32, y: f32, label: &str) -> bool {
        let font = self.p.st.m(13.0);
        let r = self.p.rect(x - 4.0, y - 10.0, self.p.width(label, font.clone()) + 8.0, 20.0);
        let resp = self.p.ui.interact(r, Id::new(("ayar-baglantisi", key)), Sense::click());
        info(&resp, true, label);
        let ink = if resp.hovered() { WHITE } else { self.accent };
        self.p.text(x, y, Align2::LEFT_CENTER, label, font, ink);
        focus_ring(self.p.ui, &resp, r, 4.0);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    /// "i" düğmesi; basınca açıklama açılır.
    fn tip(&mut self, key: usize, x: f32, y: f32, text: &str) {
        let r = self.p.rect(x, y - 8.0, 16.0, 16.0);
        let resp = self.p.ui.interact(r, Id::new(("ayar-bilgisi", self.tab, key)), Sense::click());
        info(&resp, true, text);
        self.p.ui.painter().rect_filled(r, 3.5, if resp.hovered() { gray(0x60) } else { gray(0x4A) });
        self.p.text(x + 8.0, y - 0.5, Align2::CENTER_CENTER, "i", self.p.st.b(12.0), INK);
        let font = self.p.st.r(12.0);
        egui::Popup::from_toggle_button_response(&resp).frame(sheet(12)).gap(6.0).align(egui::RectAlign::BOTTOM).show(|ui| {
            ui.set_max_width(260.0);
            ui.label(job(text, font, 260.0, NOTE_PITCH, INK));
        });
        focus_ring(self.p.ui, &resp, r, 3.5);
    }

    /// Açılır liste; genişliğini döndürür.
    fn menu(&mut self, key: usize, x: f32, y: f32, menu: &Menu, on: bool) -> f32 {
        let font = self.p.st.r(14.0);
        let widest = menu.options.iter().map(|o| self.p.width(o, font.clone())).fold(0.0, f32::max);
        let w = widest + 44.0;
        let r = self.p.rect(x, y, w, 24.0);
        let resp = self.p.ui.interact(r, Id::new(("ayar-listesi", self.tab, key)), if on { Sense::click() } else { Sense::hover() });
        let shown = menu.options.get(menu.picked).map_or("", String::as_str);
        info(&resp, on, shown);
        let dimmed = |c: Color32| if on { c } else { c.gamma_multiply(0.45) };
        self.p.ui.painter().rect_filled(r, 6.0, dimmed(gray(if resp.hovered() { 0x46 } else { 0x3A })));
        self.p.text(x + 11.0, y + 12.0, Align2::LEFT_CENTER, shown, font.clone(), dimmed(INK));
        let (m, s) = (r.right_center() - vec2(13.5, 0.0), Stroke::new(1.5_f32, dimmed(INK)));
        for k in [-1.0, 1.0] {
            let points = vec![m + vec2(-3.4, 2.4 * k), m + vec2(0.0, 5.6 * k), m + vec2(3.4, 2.4 * k)];
            self.p.ui.painter().add(Shape::line(points, s));
        }
        focus_ring(self.p.ui, &resp, r, 6.0);
        let accent = self.accent;
        let chosen = egui::Popup::menu(&resp).frame(sheet(5)).gap(4.0).show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut chosen = None;
            for (i, option) in menu.options.iter().enumerate() {
                if choice(ui, widest + 44.0, option, i == menu.picked, &font, accent) {
                    chosen = Some(i);
                }
            }
            chosen
        });
        if let Some(i) = chosen.and_then(|c| c.inner).filter(|i| *i != menu.picked) {
            self.hit = Some(Change::Picked(key, i));
        }
        w
    }

    /// Kenarı ince çizgili liste kutusu ve başlığı.
    fn frame(&self, x: f32, y: f32, w: f32, h: f32, head: &str) {
        let r = self.p.rect(x, y, w, h);
        self.p.ui.painter().rect_filled(r, 0.0, PANE);
        self.p.ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0_f32, faint(31)), egui::StrokeKind::Inside);
        if !head.is_empty() {
            self.p.line(x + 16.0, y + 18.0, w - 32.0, head, self.p.st.b(14.0), INK);
            self.p.ui.painter().rect_filled(self.p.rect(x + 1.0, y + 36.0, w - 2.0, 1.0), 0.0, faint(31));
        }
    }

    /// Soldaki listenin satırı.
    fn entry(&mut self, r: Rect, salt: (&str, usize), name: &str, picked: bool, mark: Option<(&Theme, Icon)>) -> bool {
        let resp = self.p.ui.interact(r, Id::new(salt), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, picked, name));
        if picked || resp.hovered() {
            self.p.ui.painter().rect_filled(r, 6.0, if picked { self.accent } else { faint(14) });
        }
        let (x, y) = (r.left() - self.p.o.x, r.center().y - self.p.o.y);
        let mut left = x + 10.0;
        if let Some((theme, icon)) = mark {
            self.p.badge(left + 9.0, y, 20.0, theme, icon);
            left += 28.0;
        }
        self.p.line(left, y, r.right() - self.p.o.x - left - 6.0, name, self.p.st.r(14.0), if picked { WHITE } else { INK });
        focus_ring(self.p.ui, &resp, r, 6.0);
        resp.clicked()
    }

    fn tree(&mut self, note: &str, head: &str, sets: &[Set], at: &mut usize) {
        let st = self.p.st;
        let y = BAR + 24.0;
        self.write(24.0, y, WIDTH - 48.0, note, st.r(14.0), NAME_PITCH, INK);
        let (top, right) = (y + 34.0, 24.0 + LEFT_LIST + 8.0);
        self.frame(24.0, top, LEFT_LIST, LIST, head);
        for (i, set) in sets.iter().enumerate() {
            let r = self.p.rect(30.0, top + 43.0 + i as f32 * 34.0, LEFT_LIST - 12.0, 32.0);
            if self.entry(r, ("ayar-kumesi", i), &set.name, i == *at, None) {
                *at = i;
            }
        }
        let Some(set) = sets.get(*at) else { return };
        let w = WIDTH - 24.0 - right;
        self.frame(right, top, w, LIST, &set.head);
        let list = self.p.rect(right + 1.0, top + 38.0, w - 2.0, LIST - 39.0);
        self.scroll(list, ("ayar-agaci", *at), |hand, x, y| {
            let mut below = y + 6.0;
            // Hiç dal yoksa okların yeri boş kalmaz.
            let indent = if set.nodes.iter().any(|n| !n.inner.is_empty()) { 8.0 } else { -13.0 };
            for node in &set.nodes {
                below += hand.node(x + indent, below, w - 16.0 - indent, node);
            }
            below + 6.0 - y
        });
    }

    /// Kaydırılan liste. `draw` kendi köşesini alır, tuttuğu boyu döndürür.
    fn scroll(&mut self, r: Rect, salt: (&str, usize), draw: impl FnOnce(&mut Hand, f32, f32) -> f32) {
        let (o, st, theme, accent, tab) = (self.p.o, self.p.st, self.p.theme, self.accent, self.tab);
        let hit = &mut self.hit;
        self.p.ui.scope_builder(UiBuilder::new().max_rect(r).id_salt(salt), |ui| {
            ScrollArea::vertical().id_salt(salt).auto_shrink(false).show(ui, |ui| {
                let corner = ui.cursor().min - o;
                let mut hand = Hand { p: Pen::new(ui, o, st, theme), accent, tab, hit: None };
                let h = draw(&mut hand, corner.x, corner.y);
                *hit = hand.hit.or(*hit);
                ui.allocate_space(vec2(1.0, h));
            });
        });
    }

    /// Ağacın satırı ve açıksa altındakiler; tuttuğu boyu döndürür.
    fn node(&mut self, x: f32, y: f32, w: f32, node: &Node) -> f32 {
        const HIGH: f32 = 36.0;
        let open = Id::new(("ayar-dali", node.key));
        let mut shown = self.p.ui.ctx().data(|d| d.get_temp::<bool>(open)).unwrap_or(false);
        let mid = y + HIGH / 2.0;
        if !node.inner.is_empty() {
            let resp = self.p.ui.interact(self.p.rect(x, y, 22.0, HIGH), open, Sense::click());
            info(&resp, true, &node.name);
            let m = self.p.o + vec2(x + 11.0, mid);
            let arrow = if shown { [vec2(-4.0, -2.0), vec2(0.0, 2.4), vec2(4.0, -2.0)] } else { [vec2(-2.0, -4.0), vec2(2.4, 0.0), vec2(-2.0, 4.0)] };
            self.p.ui.painter().add(Shape::line(arrow.map(|v| m + v).to_vec(), Stroke::new(1.6_f32, if resp.hovered() { WHITE } else { GREY })));
            focus_ring(self.p.ui, &resp, self.p.rect(x, y + 7.0, 22.0, 22.0), 4.0);
            if resp.clicked() {
                shown = !shown;
                self.p.ui.ctx().data_mut(|d| d.insert_temp(open, shown));
            }
        }
        self.leaf(x + 28.0, y, w - 28.0, HIGH, node, 26.0);
        if !shown {
            return HIGH;
        }
        for (i, inner) in node.inner.iter().enumerate() {
            self.leaf(x + 60.0, y + HIGH + i as f32 * 30.0, w - 60.0, 30.0, inner, 20.0);
        }
        HIGH + node.inner.len() as f32 * 30.0
    }

    fn leaf(&mut self, x: f32, y: f32, w: f32, h: f32, node: &Node, icon: f32) {
        let resp = self.p.ui.interact(self.p.rect(x, y, w, h), Id::new(("ayar-yapragi", node.key)), Sense::click());
        let state = node.state();
        resp.widget_info(|| WidgetInfo::selected(WidgetType::CheckBox, true, state > 0.0, &node.name));
        self.tick(x + 8.0, y + h / 2.0, state, &resp);
        self.p.badge(x + 28.0 + icon / 2.0, y + h / 2.0, icon, &node.theme, node.icon);
        let left = x + 38.0 + icon;
        self.p.line(left, y + h / 2.0, x + w - left, &node.name, self.p.st.r(14.0), INK);
        if resp.clicked() {
            self.hit = Some(Change::On(node.key, state < 0.99));
        }
    }

    /// Yoksayma listesi. Boşaltmak istenirse hepsinin mi olduğunu döndürür.
    fn piles(&mut self, note: &str, piles: &[Pile], words: Words, [at]: [&mut usize; 1], thing: &mut Option<usize>) -> Option<bool> {
        let st = self.p.st;
        let y = BAR + 24.0;
        self.write(24.0, y, WIDTH - 48.0, note, st.r(14.0), NAME_PITCH, INK);
        let (top, right, w) = (y + 34.0, 24.0 + LEFT_LIST, WIDTH - 48.0 - LEFT_LIST);
        self.frame(24.0, top, LEFT_LIST + 1.0, PILES, "");
        self.frame(right, top, w, PILES, "");
        let left = self.p.rect(25.0, top + 1.0, LEFT_LIST - 1.0, PILES - 2.0);
        let mut picked = *at;
        self.scroll(left, ("ayar-yiginlari", 0), |hand, x, y| {
            for (i, pile) in piles.iter().enumerate() {
                let r = hand.p.rect(x + 5.0, y + 6.0 + i as f32 * 34.0, LEFT_LIST - 11.0, 32.0);
                if hand.entry(r, ("ayar-yigini", i), &pile.name, i == picked, Some((&pile.theme, pile.icon))) {
                    picked = i;
                }
                if !pile.things.is_empty() {
                    let ink = if i == picked { WHITE } else { GREY };
                    hand.p.text(x + LEFT_LIST - 16.0, y + 22.0 + i as f32 * 34.0, Align2::RIGHT_CENTER, &pile.things.len().to_string(), st.r(12.0), ink);
                }
            }
            12.0 + piles.len() as f32 * 34.0
        });
        if picked != *at {
            (*at, *thing) = (picked, None);
        }
        let pile = piles.get(*at)?;
        let foot = 37.0;
        if pile.things.is_empty() {
            let g = self.p.ui.painter().layout_job(LayoutJob { halign: egui::Align::Center, ..job(words.empty, st.r(14.0), 300.0, 20.0, GREY) });
            let middle = vec2(right + w / 2.0, top + (PILES - foot - g.size().y) / 2.0);
            self.p.ui.painter().galley(self.p.o + middle, g, GREY);
        }
        let list = self.p.rect(right + 1.0, top + 1.0, w - 2.0, PILES - foot - 2.0);
        self.scroll(list, ("ayar-ogeleri", *at), |hand, x, y| {
            for (i, it) in pile.things.iter().enumerate() {
                hand.thing(x + 5.0, y + 6.0 + i as f32 * 48.0, w - 12.0, it, thing);
            }
            12.0 + pile.things.len() as f32 * 48.0
        });
        let bar = top + PILES - foot;
        self.p.ui.painter().rect_filled(self.p.rect(right, bar, w, 1.0), 0.0, faint(31));
        if self.small("ekle", right + 12.0, bar + 8.5, Sign::Plus, words.add, pile.add.is_some()).clicked() {
            self.hit = pile.add.map(Change::Pressed).or(self.hit);
        }
        self.p.ui.painter().rect_filled(self.p.rect(right + 35.5, bar + 12.0, 1.0, 13.0), 0.0, faint(40));
        if self.small("cikar", right + 40.0, bar + 8.5, Sign::Minus, words.remove, thing.is_some()).clicked() {
            self.hit = thing.take().map(Change::Pressed).or(self.hit);
        }
        let full = piles.iter().any(|p| !p.things.is_empty());
        let more = self.small("bosalt", right + w - 44.0, bar + 8.5, Sign::More, words.clear[1], full);
        let accent = self.accent;
        let asked = egui::Popup::menu(&more).frame(sheet(5)).gap(4.0).align(egui::RectAlign::TOP_END).show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let font = st.r(14.0);
            let one = !pile.things.is_empty() && choice(ui, 230.0, words.clear[0], false, &font, accent);
            let all = choice(ui, 230.0, words.clear[1], false, &font, accent);
            (one || all).then_some(all)
        });
        self.p.icon(24.0 + 8.0, top + PILES + 24.0, 16.0, Icon::Info, Some([0.61; 3]));
        self.p.line(24.0 + 22.0, top + PILES + 24.0, WIDTH - 80.0, words.later, st.r(12.0), GREY);
        asked.and_then(|a| a.inner)
    }

    fn thing(&mut self, x: f32, y: f32, w: f32, it: &Thing, picked: &mut Option<usize>) {
        let r = self.p.rect(x, y, w, 46.0);
        let resp = self.p.ui.interact(r, Id::new(("ayar-ogesi", it.key)), Sense::click());
        let on = *picked == Some(it.key);
        resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, on, &it.name));
        if on || resp.hovered() {
            self.p.ui.painter().rect_filled(r, 6.0, if on { self.accent } else { faint(14) });
        }
        self.p.icon(x + 24.0, y + 23.0, 26.0, it.icon, None);
        self.p.line(x + 48.0, y + 14.5, w - 56.0, &it.name, self.p.st.r(14.0), if on { WHITE } else { INK });
        let note = self.p.ending(&it.note, self.p.st.r(12.0), w - 56.0);
        self.p.line(x + 48.0, y + 32.0, w - 56.0, &note, self.p.st.r(12.0), if on { faint(215) } else { GREY });
        focus_ring(self.p.ui, &resp, r, 6.0);
        if resp.clicked() {
            *picked = Some(it.key);
        }
    }

    fn small(&mut self, salt: &str, x: f32, y: f32, sign: Sign, name: &str, on: bool) -> Response {
        let w = if sign == Sign::More { 34.0 } else { 20.0 };
        let r = self.p.rect(x, y, w, 20.0);
        let resp = self.p.ui.interact(r, Id::new(("ayar-kucuk", salt)), if on { Sense::click() } else { Sense::hover() });
        info(&resp, on, name);
        if on && resp.hovered() {
            self.p.ui.painter().rect_filled(r, 5.0, faint(26));
        }
        let (m, s) = (r.center(), Stroke::new(1.5_f32, if on { INK } else { gray(0x5A) }));
        let paint = self.p.ui.painter();
        match sign {
            Sign::More => {
                for k in [-1.0, 0.0, 1.0] {
                    paint.circle_filled(m + vec2(k * 5.0 - 5.0, 0.0), 1.5, s.color);
                }
                paint.add(Shape::line(vec![m + vec2(6.0, -1.5), m + vec2(9.0, 1.7), m + vec2(12.0, -1.5)], s));
            }
            Sign::Plus | Sign::Minus => {
                paint.line_segment([m - vec2(5.0, 0.0), m + vec2(5.0, 0.0)], s);
                if sign == Sign::Plus {
                    paint.line_segment([m - vec2(0.0, 5.0), m + vec2(0.0, 5.0)], s);
                }
            }
        }
        focus_ring(self.p.ui, &resp, r, 5.0);
        resp.on_hover_text(name)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Sign {
    Plus,
    Minus,
    More,
}

/// Açılan listelerin ve açıklamaların zemini.
fn sheet(margin: i8) -> egui::Frame {
    egui::Frame::new().fill(gray(0x30)).stroke(Stroke::new(1.0_f32, gray(0x4C))).corner_radius(8.0).inner_margin(margin).shadow(egui::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(110),
    })
}

/// Açılan listenin satırı.
fn choice(ui: &mut Ui, w: f32, text: &str, picked: bool, font: &FontId, accent: Color32) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 24.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, picked, text));
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(r, 5.0, accent);
    }
    if picked {
        let m = r.left_center() + vec2(12.0, 0.0);
        ui.painter().add(Shape::line(vec![m + vec2(-3.6, 0.4), m + vec2(-1.0, 3.2), m + vec2(3.8, -3.6)], Stroke::new(1.6_f32, WHITE)));
    }
    ui.painter().text(r.left_center() + vec2(24.0, 0.0), Align2::LEFT_CENTER, text, font.clone(), INK);
    if resp.clicked() {
        ui.close();
    }
    resp.clicked()
}

/// Listeyi boşaltmadan önceki soru.
fn question(p: &mut Pen, area: Rect, accent: Color32, words: Words, all: bool) -> Option<bool> {
    let away = p.veil(area, "ayar-sorusu");
    let (w, h) = (380.0, 168.0);
    let (x, y) = ((area.width() - w) / 2.0, (area.height() - h) / 2.0);
    let r = p.rect(x, y, w, h);
    p.ui.painter().add(sheet(0).paint(r));
    p.wrapped(x + 20.0, y + 18.0, w - 40.0, 3, 20.0, words.ask[usize::from(all)], p.st.b(15.0), INK);
    p.wrapped(x + 20.0, y + 66.0, w - 40.0, 2, NOTE_PITCH, words.ask[2], p.st.r(12.0), GREY);
    let button = |name: &str, right: f32, fill: Color32| {
        let bw = (p.width(name, p.st.m(13.0)) + 28.0).max(76.0);
        let r = p.rect(right - bw, y + h - 44.0, bw, 28.0);
        let resp = p.ui.interact(r, p.ui.id().with(("ayar-cevabi", name)), Sense::click());
        info(&resp, true, name);
        p.ui.painter().rect_filled(r, 7.0, if resp.hovered() { fill.gamma_multiply(0.85) } else { fill });
        p.ui.painter().text(r.center(), Align2::CENTER_CENTER, name, p.st.m(13.0), WHITE);
        focus_ring(p.ui, &resp, r, 7.0);
        (resp.clicked(), bw)
    };
    let (yes, wide) = button(words.confirm, x + w - 20.0, accent);
    let (no, _) = button(words.cancel, x + w - 30.0 - wide, gray(0x4C));
    let key = |k| p.ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
    if yes || key(egui::Key::Enter) {
        Some(true)
    } else if no || away || key(egui::Key::Escape) {
        Some(false)
    } else {
        None
    }
}
