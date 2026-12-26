//! Hakkında penceresi: simge, ad ve sürüm, altında güncelleme durumu ve bağlantılar. macOS'un kendi penceresi gibi
//! beyazdır; tek renk simgenin kendisidir. [`About::size`] ne kadar yer istediğini söyler.

use super::kit::{between, mixed, panel, Pen, Style, WHITE};
use super::sheet::{GREY, INK, RULE};
use crate::widgets::{fade, info};
use crate::{Icon, Theme};
use egui::load::SizedTexture;
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{vec2, Align, Align2, Color32, Context, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

/// Pencerede yazanlar.
#[derive(Clone, Debug, Default)]
pub struct About {
    pub icon: Option<SizedTexture>,
    pub name: String,
    pub version: String,
    /// Uygulamanın ne işe yaradığı.
    pub line: String,
    /// Güncelleme durumu ve açıklaması; boş olan yer tutmaz.
    pub state: String,
    pub note: String,
    /// Boşsa düğme yoktur.
    pub button: String,
    /// Düğme renkli olur: kurulacak bir şey var.
    pub calls: bool,
    pub links: Vec<(Icon, String)>,
    /// En alttaki küçük satırlar.
    pub foot: Vec<String>,
}

/// Pencerede basılan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Button,
    Link(usize),
}

const WIDTH: f32 = 400.0;
const EDGE: f32 = 24.0;
const WIDE: f32 = WIDTH - 2.0 * EDGE;
const PICTURE: f32 = 112.0;
/// Üstteki pencere düğmelerinin altında başlar.
const TOP: f32 = 44.0;
const LINE: f32 = 19.0;
const SMALL: f32 = 16.0;
const PAD: f32 = 16.0;
const LINK: f32 = 40.0;
const BETWEEN: f32 = 10.0;
/// Kutuların zemini, fare üstündeyken ve düğmede.
const TILE: Color32 = Color32::from_gray(246);
const LIT: Color32 = Color32::from_gray(237);
const KNOB: Color32 = Color32::from_gray(228);

/// Ortalanmış, satırlara bölünen yazı.
fn job(text: &str, font: FontId, w: f32, pitch: f32, ink: Color32) -> LayoutJob {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat { font_id: font, color: ink, line_height: Some(pitch), ..Default::default() });
    job.wrap = TextWrapping { max_width: w, ..Default::default() };
    job.halign = Align::Center;
    job
}

fn tall(ctx: &Context, text: &str, font: FontId, w: f32, pitch: f32) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    ctx.fonts_mut(|f| f.layout_job(job(text, font, w, pitch, WHITE))).size().y
}

fn write(p: &Pen, y: f32, w: f32, text: &str, font: FontId, pitch: f32, ink: Color32) {
    let g = p.ui.painter().layout_job(job(text, font, w, pitch, ink));
    p.ui.painter().galley(p.o + vec2(WIDTH / 2.0, y), g, ink);
}

impl About {
    fn line_height(&self, ctx: &Context, st: &Style) -> f32 {
        tall(ctx, &self.line, st.r(14.0), WIDE, LINE)
    }

    /// Durum kutusundaki parçaların boyları: durum, açıklama, düğme.
    fn state_heights(&self, ctx: &Context, st: &Style) -> [f32; 3] {
        let w = WIDE - 2.0 * PAD;
        let button = if self.button.is_empty() { 0.0 } else { 30.0 };
        [tall(ctx, &self.state, st.m(14.0), w, LINE), tall(ctx, &self.note, st.r(12.0), w, SMALL), button]
    }

    /// Kutunun boyu; içi boşsa kutu yoktur.
    fn box_height(&self, ctx: &Context, st: &Style) -> f32 {
        let parts: Vec<f32> = self.state_heights(ctx, st).into_iter().filter(|h| *h > 0.0).collect();
        if parts.is_empty() {
            return 0.0;
        }
        parts.iter().sum::<f32>() + BETWEEN * (parts.len() - 1) as f32 + 2.0 * PAD
    }

    fn links_height(&self) -> f32 {
        let rows = self.links.len().div_ceil(2) as f32;
        rows * LINK + (rows - 1.0).max(0.0) * BETWEEN
    }

    /// Pencerenin istediği boyut.
    pub fn size(&self, ctx: &Context, st: &Style) -> Vec2 {
        let state = self.box_height(ctx, st);
        let state = if state > 0.0 { state + BETWEEN } else { 0.0 };
        let head = TOP + PICTURE + 70.0 + self.line_height(ctx, st) + 20.0;
        vec2(WIDTH, (head + state + self.links_height() + 18.0 + SMALL * self.foot.len() as f32 + 20.0).round())
    }

    /// Pencereyi çizer. Pencerenin düğmeleri sol üstte kendiliğinden durur.
    pub fn show(&self, ui: &mut Ui, st: &Style, theme: Theme) -> Option<Press> {
        let area = ui.max_rect();
        let ctx = ui.ctx().clone();
        ui.painter().rect_filled(area, 0.0, WHITE);
        let mut p = Pen::new(ui, area.min, st, theme);
        let mut hit = None;
        if let Some(icon) = self.icon {
            p.image(WIDTH / 2.0, TOP + PICTURE / 2.0, PICTURE, icon);
        }
        let mut y = TOP + PICTURE;
        p.text(WIDTH / 2.0, y + 28.0, Align2::CENTER_CENTER, &self.name, st.b(26.0), INK);
        p.text(WIDTH / 2.0, y + 53.0, Align2::CENTER_CENTER, &self.version, st.r(13.0), GREY);
        y += 70.0;
        write(&p, y, WIDE, &self.line, st.r(14.0), LINE, INK);
        y += self.line_height(&ctx, st) + 20.0;

        let high = self.box_height(&ctx, st);
        if high > 0.0 {
            panel(p.ui, p.rect(EDGE, y, WIDE, high), 12.0, TILE, TILE, 0);
            let [state, note, button] = self.state_heights(&ctx, st);
            let (w, mut at) = (WIDE - 2.0 * PAD, y + PAD);
            if state > 0.0 {
                write(&p, at, w, &self.state, st.m(14.0), LINE, INK);
                at += state + BETWEEN;
            }
            if note > 0.0 {
                write(&p, at, w, &self.note, st.r(12.0), SMALL, GREY);
                at += note + BETWEEN;
            }
            if button > 0.0 && self.knob(&mut p, at) {
                hit = Some(Press::Button);
            }
            y += high + BETWEEN;
        }

        let w = (WIDE - BETWEEN) / 2.0;
        for (i, (icon, name)) in self.links.iter().enumerate() {
            let (x, top) = (EDGE + (i % 2) as f32 * (w + BETWEEN), y + (i / 2) as f32 * (LINK + BETWEEN));
            if link(&mut p, i, [x, top, w], *icon, name) {
                hit = Some(Press::Link(i));
            }
        }
        y += self.links_height() + 18.0;
        for line in &self.foot {
            p.centered(WIDTH / 2.0, y + SMALL / 2.0, WIDE, line, st.r(11.5), GREY);
            y += SMALL;
        }
        hit
    }

    /// Durumun altındaki düğme.
    fn knob(&self, p: &mut Pen, y: f32) -> bool {
        let font = p.st.m(14.0);
        let w = p.width(&self.button, font.clone()) + 32.0;
        let r = p.rect((WIDTH - w) / 2.0, y, w, 30.0);
        let resp = p.ui.interact(r, p.ui.scope_id().with("guncelle"), Sense::click());
        info(&resp, true, &self.button);
        let lit = fade(p.ui, &resp).hover;
        let (fill, ink) = if self.calls { (mixed(&p.theme, 1.0 + 0.15 * lit, 1.0), WHITE) } else { (between(KNOB, RULE, lit), INK) };
        panel(p.ui, r, 8.0, fill, fill, 0);
        p.ui.painter().text(r.center(), Align2::CENTER_CENTER, &self.button, font, ink);
        ring(p.ui, &resp, r, 8.0);
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }
}

/// Klavyeyle gelinen yerin çerçevesi; beyaz zeminde koyudur.
fn ring(ui: &Ui, resp: &Response, r: Rect, radius: f32) {
    if resp.has_focus() {
        ui.painter().rect_stroke(r.expand(2.0), radius + 2.0, Stroke::new(2.0, GREY), StrokeKind::Outside);
    }
}

/// Simgesi ve adı olan, tarayıcıyı açan kutu.
fn link(p: &mut Pen, nth: usize, [x, y, w]: [f32; 3], icon: Icon, name: &str) -> bool {
    let r = p.rect(x, y, w, LINK);
    let resp = p.ui.interact(r, p.ui.scope_id().with(("baglanti", nth)), Sense::click());
    info(&resp, true, name);
    let fill = between(TILE, LIT, fade(p.ui, &resp).hover);
    panel(p.ui, r, 10.0, fill, fill, 0);
    p.icon(x + 22.0, y + LINK / 2.0 + 1.0, 18.0, icon, Some([0.28; 3]));
    p.line(x + 40.0, y + LINK / 2.0, w - 48.0, name, p.st.m(13.5), INK);
    ring(p.ui, &resp, r, 10.0);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
