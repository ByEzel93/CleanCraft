//! Beyaz yönetici sayfasının parçaları: renkler, düğmeler, onay kutusu, açılan listeler, arama.

use super::kit::{outline, panel, Pen, WHITE};
use crate::art::vibrant;
use crate::theme::{dim, mix, Rgb, WHITE as PAPER};
use crate::widgets::{color, fade, info};
use crate::{Icon, Theme};
use egui::{vec2, Align2, Color32, Rect, Sense, Shape, Stroke, UiBuilder, Vec2};

/// Sayfanın köşe yarıçapı.
pub(super) const RADIUS: f32 = 18.0;
pub(super) const INK: Color32 = Color32::from_rgb(10, 9, 14);
/// Açıklamalar ve boyutlar.
pub(super) const GREY: Color32 = Color32::from_rgb(105, 104, 110);
/// Sütunların arasındaki çizgi.
pub(super) const RULE: Color32 = Color32::from_rgb(217, 217, 219);

/// Sayfanın takımından çıkan renkler.
#[derive(Clone, Copy)]
pub(super) struct Tones {
    pub ink: Rgb,
    /// Yazılar.
    text: Color32,
    /// Ana düğme, yukarıdan aşağı.
    button: [Color32; 2],
    /// Sol sütunda açık olan bölme, soldan sağa.
    pub shelf: [Color32; 2],
    /// Orta sütunda açık olan tür.
    pub family: Color32,
    pub hover: Color32,
    /// Alt şerit.
    pub foot: Color32,
    /// Satırdaki küçük düğme.
    tile: [Color32; 2],
}

impl Tones {
    pub fn of(theme: &Theme) -> Self {
        let ink = theme.ink();
        let deep = dim(theme.pair[1], 0.55);
        let wash = |c: Rgb, k: f32| color(mix(PAPER, c, k));
        let vivid = vibrant(ink, 1.08);
        Self {
            ink,
            text: INK,
            button: [color(vivid), color(dim(vivid, 0.8))],
            shelf: [wash(theme.pair[1], 0.26), wash(theme.pair[0], 0.2)],
            family: wash(deep, 0.14),
            hover: wash(deep, 0.05),
            foot: wash(deep, 0.04),
            tile: [wash(ink, 0.07), wash(ink, 0.18)],
        }
    }
}

impl Tones {
    /// Beyaz sayfanın dışında, koyu camın üstünde.
    pub fn glass() -> Self {
        let clear = |a: u8| Color32::from_white_alpha(a);
        Self {
            ink: [0.86, 0.84, 0.93],
            text: WHITE,
            button: [clear(60), clear(40)],
            shelf: [clear(50), clear(40)],
            family: clear(34),
            hover: clear(18),
            foot: clear(10),
            tile: [clear(34), clear(64)],
        }
    }
}

/// Odaklanan düğmenin çevresindeki halka; beyaz sayfada beyaz halka görünmez.
fn ring(p: &Pen, resp: &egui::Response, r: Rect, radius: f32, tones: &Tones) {
    if resp.has_focus() {
        p.ui.painter().rect_stroke(r.expand(2.5), radius + 2.5, Stroke::new(2.0_f32, color(tones.ink).gamma_multiply(0.55)), egui::StrokeKind::Middle);
    }
}

/// Aşağı bakan küçük ok.
fn chevron(p: &Pen, x: f32, y: f32, ink: Color32) {
    let m = p.o + vec2(x, y);
    let v = vec![m + vec2(-4.6, -2.3), m + vec2(0.0, 2.4), m + vec2(4.6, -2.3)];
    p.ui.painter().add(Shape::line(v, Stroke::new(1.6_f32, ink)));
}

/// Sayfadan çıkaran "Geri".
pub(super) fn back(p: &mut Pen, x: f32, y: f32, tones: &Tones) -> bool {
    let label = p.st.words.back;
    let w = p.width(label, p.st.m(15.0));
    let r = p.rect(x - 10.0, y - 16.0, w + 42.0, 32.0);
    let resp = p.ui.interact(r, p.ui.id().with("geri"), Sense::click());
    info(&resp, true, label);
    if resp.hovered() {
        p.ui.painter().rect_filled(r, 8.0, tones.hover);
    }
    let m = p.o + vec2(x + 5.0, y);
    let v = vec![m + vec2(3.4, -6.4), m + vec2(-3.2, 0.0), m + vec2(3.4, 6.4)];
    p.ui.painter().add(Shape::line(v, Stroke::new(2.0_f32, color(tones.ink))));
    p.text(x + 21.0, y, Align2::LEFT_CENTER, label, p.st.m(15.0), INK);
    ring(p, &resp, r, 8.0, tones);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// "Sırala: Boyut ⌄". `right` verilirse `x` sağ kenardır. Basıldı mı ve kapladığı genişlik.
#[allow(clippy::too_many_arguments)]
pub(super) fn choice(p: &mut Pen, salt: &str, x: f32, y: f32, right: bool, head: &str, value: &str, tones: &Tones) -> (bool, f32) {
    let f = p.st.m(15.0);
    let (hw, vw) = (p.width(head, f.clone()), p.width(value, f.clone()));
    let w = hw + 7.0 + vw + 18.0;
    let x = if right { x - w } else { x };
    let r = p.rect(x - 8.0, y - 15.0, w + 14.0, 30.0);
    let resp = p.ui.interact(r, p.ui.id().with(("secim", salt)), Sense::click());
    info(&resp, true, value);
    if resp.hovered() {
        p.ui.painter().rect_filled(r, 8.0, tones.hover);
    }
    let ink = color(tones.ink);
    p.text(x, y, Align2::LEFT_CENTER, head, f.clone(), tones.text);
    p.text(x + hw + 7.0, y, Align2::LEFT_CENTER, value, f, ink);
    chevron(p, x + w - 6.0, y + 0.5, ink);
    ring(p, &resp, r, 8.0, tones);
    (resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked(), w)
}

/// Küçük kutuda bir sayı, dolu renkli ya da `pale` renginde. Genişliğini döndürür.
pub(super) fn pill(p: &Pen, right: f32, y: f32, text: &str, pale: Option<Color32>, tones: &Tones) -> f32 {
    let w = (p.width(text, p.st.b(12.0)) + 12.0).max(20.0);
    let r = p.rect(right - w, y - 10.0, w, 20.0);
    let (c, ink) = pale.map_or((color(tones.ink), WHITE), |c| (c, GREY));
    panel(p.ui, r, 6.0, c, c, 0);
    p.ui.painter().text(r.center(), Align2::CENTER_CENTER, text, p.st.b(12.0), ink);
    w
}

/// Satırın onay kutusu.
#[allow(clippy::too_many_arguments)]
pub(super) fn check(p: &mut Pen, salt: impl std::hash::Hash + std::fmt::Debug, x: f32, y: f32, picked: bool, label: &str, on: bool, tones: &Tones) -> bool {
    let r = Rect::from_center_size(p.o + vec2(x, y), Vec2::splat(17.0));
    let resp = p.ui.interact(r.expand(7.0), p.ui.id().with(("kutu", salt)), if on { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| {
        let mut i = egui::WidgetInfo::labeled(egui::WidgetType::Button, on, label);
        i.selected = Some(picked);
        i
    });
    let fill = p.ui.ctx().animate_bool_with_time(resp.id.with("d"), picked, 0.12);
    let ink = if on { color(tones.ink) } else { RULE };
    if fill < 1.0 {
        outline(p.ui, r, 4.5, ink);
        outline(p.ui, r.shrink(0.5), 4.0, ink.gamma_multiply(0.5));
    }
    if fill > 0.0 {
        let c = ink.gamma_multiply(fill);
        panel(p.ui, r, 4.5, c, c, 0);
        let m = r.center();
        let v = vec![m + vec2(-4.0, 0.2), m + vec2(-1.2, 3.0), m + vec2(4.2, -3.2)];
        p.ui.painter().add(Shape::line(v, Stroke::new(2.0_f32, WHITE.gamma_multiply(fill))));
    }
    ring(p, &resp, r, 4.5, tones);
    on && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Klasör satırının sağındaki ok: kapalıyken sağa, açıkken aşağı bakar.
#[allow(clippy::too_many_arguments)]
pub(super) fn arrow(p: &mut Pen, salt: impl std::hash::Hash + std::fmt::Debug, x: f32, y: f32, open: bool, tip: &str, live: bool, tones: &Tones) -> bool {
    let r = Rect::from_center_size(p.o + vec2(x, y), Vec2::splat(24.0));
    let resp = p.ui.interact(r.expand(3.0), p.ui.id().with(("ok", salt)), if live { Sense::click() } else { Sense::hover() });
    info(&resp, live, tip);
    if resp.hovered() {
        p.ui.painter().rect_filled(r, 6.0, tones.family);
    }
    let turn = p.ui.ctx().animate_bool_with_time(resp.id.with("d"), open, 0.15) * std::f32::consts::FRAC_PI_2;
    let (m, spin) = (r.center(), egui::emath::Rot2::from_angle(turn));
    let v = [vec2(-2.8, -5.8), vec2(3.2, 0.0), vec2(-2.8, 5.8)].map(|d| m + spin * d);
    p.ui.painter().add(Shape::line(v.to_vec(), Stroke::new(2.0_f32, color(tones.ink))));
    ring(p, &resp, r, 6.0, tones);
    let resp = resp.on_hover_text(tip);
    live && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Satırın sağındaki soluk renkli küçük düğme. `live` değilse yalnızca açıklamasını gösterir ve gridir.
#[allow(clippy::too_many_arguments)]
pub(super) fn tile(p: &mut Pen, salt: impl std::hash::Hash + std::fmt::Debug, x: f32, y: f32, icon: Icon, tip: &str, live: bool, tones: &Tones) -> bool {
    let resp = bare_tile(p, salt, x, y, icon, tip, live, tones).on_hover_text(tip);
    live && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Aynısı, ama açıklaması üstünde bekleyince çıkmaz.
#[allow(clippy::too_many_arguments)]
pub(super) fn bare_tile(
    p: &mut Pen,
    salt: impl std::hash::Hash + std::fmt::Debug,
    x: f32,
    y: f32,
    icon: Icon,
    tip: &str,
    live: bool,
    tones: &Tones,
) -> egui::Response {
    let still = icon == Icon::Info;
    let r = Rect::from_center_size(p.o + vec2(x, y), Vec2::splat(if still { 18.0 } else { 24.0 }));
    let resp = p.ui.interact(r.expand(5.0), p.ui.id().with(("dugmecik", salt)), if live { Sense::click() } else { Sense::hover() });
    info(&resp, true, tip);
    let c = if still && !resp.hovered() { tones.family } else { tones.tile[usize::from(resp.hovered())] };
    panel(p.ui, r, if still { 4.5 } else { 6.0 }, c, c, 0);
    if still {
        p.text(x, y, Align2::CENTER_CENTER, "i", p.st.b(12.5), tones.text);
    } else {
        p.icon(x, y + 0.5, 15.0, icon, Some(tones.ink));
    }
    ring(p, &resp, r, 6.0, tones);
    resp
}

/// Sağ alttaki büyük düğme; `right` sağ kenarı, `y` ortasıdır.
pub(super) fn main_button(p: &mut Pen, salt: &str, right: f32, y: f32, label: &str, on: bool, tones: &Tones) -> bool {
    let w = (p.width(label, p.st.b(15.0)) + 34.0).max(68.0);
    let r = p.rect(right - w, y - 20.0, w, 40.0);
    let resp = p.ui.interact(r, p.ui.id().with(("dugme", salt)), if on { Sense::click() } else { Sense::hover() });
    info(&resp, on, label);
    let look = fade(p.ui, &resp);
    let r2 = Rect::from_center_size(r.center(), r.size() * (1.0 - 0.04 * look.press));
    let [top, bottom] = if on { tones.button } else { tones.button.map(|c| c.gamma_multiply(0.35)) };
    panel(p.ui, r2, 11.0, top, bottom, if on { 70 } else { 0 });
    if look.hover > 0.0 {
        p.panel(r2, 11.0, (30.0 * look.hover) as u8, (18.0 * look.hover) as u8, 0);
    }
    let ink = if on { WHITE } else { WHITE.gamma_multiply(0.6) };
    p.ui.painter().text(r2.center(), Align2::CENTER_CENTER, label, p.st.b(15.0), ink);
    ring(p, &resp, r, 11.0, tones);
    on && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Üst şeritteki arama: kapalıyken büyüteç, basınca sola açılan kutu. `right` büyütecin ya da kutunun sağ kenarıdır.
/// Kutu boşken başka yere basılırsa ya da Esc'ye basılırsa kapanır.
pub(super) fn search(p: &mut Pen, right: f32, y: f32, query: &mut String, open: &mut bool, tones: &Tones) {
    let id = p.ui.id().with("ara");
    if !*open {
        let r = p.rect(right - 32.0, y - 16.0, 32.0, 32.0);
        let resp = p.ui.interact(r, p.ui.id().with("buyutec"), Sense::click());
        info(&resp, true, p.st.words.search);
        if resp.hovered() {
            p.ui.painter().rect_filled(r, 8.0, tones.hover);
        }
        p.icon(right - 16.0, y + 1.0, 20.0, Icon::Search, Some(tones.ink));
        ring(p, &resp, r, 8.0, tones);
        if resp.on_hover_text(p.st.words.search).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *open = true;
            p.ui.memory_mut(|m| m.request_focus(id));
        }
        return;
    }
    let (w, h) = (230.0, 32.0);
    let r = p.rect(right - w, y - h / 2.0, w, h);
    p.ui.painter().rect_filled(r, 9.0, tones.family);
    p.icon(right - w + 18.0, y + 1.0, 16.0, Icon::Search, Some(tones.ink));
    if query.is_empty() {
        p.text(right - w + 34.0, y, Align2::LEFT_CENTER, p.st.words.search, p.st.r(14.5), GREY.gamma_multiply(0.8));
    }
    let font = p.st.r(14.5);
    let inner = p.rect(right - w + 30.0, y - 11.0, w - 40.0, 22.0);
    let ink = color(tones.ink);
    let resp = p.ui.scope_builder(UiBuilder::new().max_rect(inner).id_salt("ara"), |ui| {
        let v = ui.visuals_mut();
        v.extreme_bg_color = Color32::TRANSPARENT;
        v.selection.stroke = Stroke::NONE;
        v.selection.bg_fill = ink.gamma_multiply(0.25);
        v.text_cursor.stroke.color = ink;
        for s in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            s.bg_stroke = Stroke::NONE;
            s.bg_fill = Color32::TRANSPARENT;
        }
        ui.add(egui::TextEdit::singleline(query).id(id).font(font).text_color(INK).desired_width(w - 48.0))
    });
    if resp.inner.lost_focus() && query.is_empty() {
        *open = false;
    }
}

/// `(x, y)` köşesinden aşağı açılan seçim listesi. Satır: üstündeki başlık, yazı, seçili mi. Dışına ya da Esc'ye basılırsa
/// `Some(None)`.
#[allow(clippy::too_many_arguments)]
pub(super) fn menu(p: &mut Pen, area: Rect, salt: &str, x: f32, y: f32, w: f32, rows: &[(&str, &str, bool)], tones: &Tones) -> Option<Option<usize>> {
    let away = p.ui.interact(area, p.ui.id().with((salt, "dis")), Sense::click_and_drag()).clicked();
    let head = |s: &str| if s.is_empty() { 0.0 } else { 26.0 };
    let full = rows.iter().map(|r| 30.0 + head(r.0)).sum::<f32>() + 12.0;
    let r = p.rect(x, y, w, full.min(area.bottom() - p.o.y - 20.0 - y));
    // Yumuşak gölge: her katı biraz daha geniş ve soluk.
    for i in 0..7 {
        let k = i as f32 * 2.0;
        p.ui.painter().rect_filled(r.expand(k).translate(vec2(0.0, 4.0)), 10.0 + k, Color32::from_black_alpha(7));
    }
    p.ui.painter().rect(r, 10.0, WHITE, Stroke::new(1.0_f32, Color32::from_black_alpha(26)), egui::StrokeKind::Outside);
    p.ui.interact(r, p.ui.id().with((salt, "ic")), Sense::click_and_drag());
    let mut hit = None;
    let (o, st, theme, ink) = (p.o, p.st, p.theme, color(tones.ink));
    p.ui.scope_builder(UiBuilder::new().max_rect(r.shrink(6.0)).id_salt((salt, "liste")), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().id_salt(salt).auto_shrink(false).show(ui, |ui| {
            for (i, (title, name, on)) in rows.iter().enumerate() {
                if !title.is_empty() {
                    let (rect, _) = ui.allocate_exact_size(vec2(w - 12.0, 26.0), Sense::hover());
                    let p = Pen::new(ui, o, st, theme);
                    p.line(rect.left() - o.x + 12.0, rect.center().y - o.y + 2.0, w - 36.0, title, st.m(12.0), GREY);
                }
                let (rect, resp) = ui.allocate_exact_size(vec2(w - 12.0, 30.0), Sense::click());
                info(&resp, true, name);
                let p = Pen::new(ui, o, st, theme);
                let text = if resp.hovered() { WHITE } else { INK };
                if resp.hovered() {
                    p.ui.painter().rect_filled(rect, 6.0, ink);
                }
                let (left, mid) = (rect.left() - o.x, rect.center().y - o.y);
                if *on {
                    let m = p.o + vec2(left + 14.0, mid);
                    let v = vec![m + vec2(-4.0, 0.2), m + vec2(-1.2, 3.0), m + vec2(4.2, -3.6)];
                    p.ui.painter().add(Shape::line(v, Stroke::new(1.8_f32, text)));
                }
                p.line(left + 26.0, mid, w - 50.0, name, st.r(14.5), text);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    hit = Some(Some(i));
                }
            }
        });
    });
    let esc = p.ui.input(|i| i.key_pressed(egui::Key::Escape));
    hit.or((away || esc).then_some(None))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Yazı rengi beyaz zeminde, beyaz yazı da düğmenin üstünde okunur.
    #[test]
    fn every_theme_reads_on_white() {
        let light = |c: Rgb| {
            let line = |v: f32| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.2126 * line(c[0]) + 0.7152 * line(c[1]) + 0.0722 * line(c[2])
        };
        for theme in Theme::ALL {
            let contrast = 1.05 / (light(theme.ink()) + 0.05);
            assert!(contrast > 4.0, "{}: {contrast}", theme.name);
        }
    }
}
