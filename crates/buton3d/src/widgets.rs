//! Hazır egui butonları. Hepsi `ui.add(...)` ile kullanılır ve normal bir
//! `egui::Response` döndürür (`.clicked()`, `.hovered()` ...).

// `WidgetType` yeni egui'de ad değiştirdi; eski sürümlerle de derlensin diye eski ad kullanılıyor.
#![allow(deprecated)]

use crate::{ease, Icon, Image, Look, Rgb, Round, Theme, CANVAS_RATIO, HOVER_SCALE, MOVE_SECONDS, PRESS_SCALE};
use egui::{Align2, Color32, ColorImage, FontId, Id, Pos2, Rect, Response, Sense, TextureHandle, TextureOptions, Ui, Vec2, Widget, WidgetInfo, WidgetType};

pub(crate) fn color(c: Rgb) -> Color32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(b(c[0]), b(c[1]), b(c[2]))
}

/// Her butonun son çizilen resmi; yalnızca görünüm değişince yeniden çizilir.
#[derive(Clone)]
struct Cached {
    key: String,
    texture: TextureHandle,
}

const FULL: Rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

pub(crate) fn draw(ui: &Ui, id: Id, key: String, rect: Rect, make: impl FnOnce() -> Image) {
    let image = texture(ui, id, key, make);
    ui.painter().image(image.id(), rect, FULL, Color32::WHITE);
}

/// `from` ile `to` arasında aşağı doğru sönen resim.
fn faded(image: egui::TextureId, area: Rect, from: f32, to: f32) -> egui::Shape {
    let mut mesh = egui::Mesh::with_texture(image);
    let (from, to) = (from.clamp(area.top(), area.bottom()), to.clamp(area.top(), area.bottom()));
    for (k, (y, c)) in [(area.top(), Color32::WHITE), (from, Color32::WHITE), (to, Color32::TRANSPARENT)].into_iter().enumerate() {
        let v = (y - area.top()) / area.height();
        for (x, u) in [(area.left(), 0.0), (area.right(), 1.0)] {
            mesh.vertices.push(egui::epaint::Vertex { pos: Pos2::new(x, y), uv: Pos2::new(u, v), color: c });
        }
        if k > 0 {
            let n = k as u32 * 2;
            mesh.indices.extend([n - 2, n - 1, n, n - 1, n + 1, n]);
        }
    }
    egui::Shape::mesh(mesh)
}

pub(crate) fn texture(ui: &Ui, id: Id, key: String, make: impl FnOnce() -> Image) -> TextureHandle {
    let old = ui.ctx().data(|d| d.get_temp::<Cached>(id));
    match old {
        Some(c) if c.key == key => c.texture,
        old => {
            let i = make();
            let img = ColorImage::from_rgba_unmultiplied([i.width, i.height], &i.rgba);
            let texture = match old {
                Some(mut c) => {
                    c.texture.set(img, TextureOptions::LINEAR);
                    c.texture
                }
                None => ui.ctx().load_texture("buton3d", img, TextureOptions::LINEAR),
            };
            let keep = Cached { key, texture: texture.clone() };
            ui.ctx().data_mut(|d| d.insert_temp(id, keep));
            texture
        }
    }
}

/// Süs hareketlerinin saati (zeminin dönüşü, düğmenin ışığı). Pencere öndeyken
/// saniyede 30 kare ister; arkadayken durur ki boşta duran uygulama iş yapmasın.
pub(crate) fn drift(ctx: &egui::Context) -> f64 {
    if STILL.load(std::sync::atomic::Ordering::Relaxed) {
        return 0.0;
    }
    let id = Id::new("buton3d-saat");
    let (now, front) = ctx.input(|i| (i.time, i.focused));
    let (mut t, last) = ctx.data(|d| d.get_temp::<(f64, f64)>(id)).unwrap_or((0.0, now));
    if front {
        // Uzun aradan sonra renkler sıçramasın.
        t += (now - last).clamp(0.0, 0.1);
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
    ctx.data_mut(|d| d.insert_temp(id, (t, now)));
    t
}

static STILL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Renkler kaymasın: hareketi azaltmak isteyenler için, pili de korur.
pub fn still(on: bool) {
    STILL.store(on, std::sync::atomic::Ordering::Relaxed);
}

#[derive(Clone, Copy)]
struct Motion {
    from: f32,
    to: f32,
    start: f64,
}

/// Hedef değişince eğriyle yeni değere kayar.
fn move_to(ui: &Ui, id: Id, target: f32) -> f32 {
    glide(ui, id, target, MOVE_SECONDS)
}

/// Aynısı, istenen sürede. Hareketsizlik isteyene hemen varır.
pub(crate) fn glide(ui: &Ui, id: Id, target: f32, seconds: f32) -> f32 {
    let seconds = if STILL.load(std::sync::atomic::Ordering::Relaxed) { 0.001 } else { seconds };
    let now = ui.input(|i| i.time);
    let mut m = ui.ctx().data(|d| d.get_temp::<Motion>(id)).unwrap_or(Motion { from: target, to: target, start: now - 10.0 });
    let value = |m: &Motion| m.from + (m.to - m.from) * ease(((now - m.start) as f32 / seconds).min(1.0));
    if m.to != target {
        m = Motion { from: value(&m), to: target, start: now };
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, m));
    if now - m.start < seconds as f64 {
        ui.ctx().request_repaint();
    }
    value(&m)
}

pub(crate) fn fade(ui: &Ui, r: &Response) -> Look {
    let q = |v: f32| (v * 12.0).round() / 12.0;
    let on = ui.is_enabled();
    Look {
        hover: q(ui.ctx().animate_bool_with_time(r.id.with("h"), on && r.hovered(), 0.12)),
        press: q(ui.ctx().animate_bool_with_time(r.id.with("p"), on && r.is_pointer_button_down_on(), 0.08)),
    }
}

pub(crate) fn info(r: &Response, enabled: bool, label: &str) {
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
}

pub(crate) fn focus_ring(ui: &Ui, r: &Response, rect: Rect, radius: f32) {
    if r.has_focus() {
        let c = Color32::from_white_alpha(150);
        let (a, b) = (rect.expand(3.0), radius + 3.0);
        // Köşeleri elle çizmek egui sürümleri arasında fark etmez.
        let mut points = Vec::with_capacity(48);
        for (i, k) in
            [(a.right_bottom(), [-1.0, -1.0]), (a.left_bottom(), [1.0, -1.0]), (a.left_top(), [1.0, 1.0]), (a.right_top(), [-1.0, 1.0])].into_iter().enumerate()
        {
            let mid = k.0 + Vec2::new(k.1[0] * b, k.1[1] * b);
            for s in 0..=11 {
                let t = (i as f32 + s as f32 / 11.0) * std::f32::consts::FRAC_PI_2;
                points.push(mid + Vec2::new(t.cos(), t.sin()) * b);
            }
        }
        ui.painter().add(egui::Shape::closed_line(points, egui::Stroke::new(1.5_f32, c)));
    }
}

/// Büyük yuvarlak 3D buton.
///
/// ```no_run
/// # fn f(ui: &mut egui::Ui) {
/// use buton3d::{widgets::RoundButton, Theme};
/// if ui.add(RoundButton::new(&Theme::VIOLET, "Tara")).clicked() {
///     println!("başla");
/// }
/// # }
/// ```
#[must_use = "ui.add(...) ile ekle"]
pub struct RoundButton<'a> {
    theme: &'a Theme,
    label: &'a str,
    diameter: f32,
    progress: Option<f32>,
    glow: bool,
    enabled: bool,
    font: Option<FontId>,
    pose: Option<(f32, f32)>,
    spill: Option<(f32, f32)>,
}

impl<'a> RoundButton<'a> {
    pub fn new(theme: &'a Theme, label: &'a str) -> Self {
        Self { theme, label, diameter: 96.0, progress: None, glow: true, enabled: true, font: None, pose: None, spill: None }
    }
    /// Çap (punto). Varsayılan 96.
    pub fn diameter(mut self, d: f32) -> Self {
        self.diameter = d.max(16.0);
        self
    }
    /// 0..1 arası ilerleme halkası.
    pub fn progress(mut self, p: Option<f32>) -> Self {
        self.progress = p;
        self
    }
    /// Arkadaki renkli ışık.
    pub fn glow(mut self, on: bool) -> Self {
        self.glow = on;
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    pub fn font(mut self, f: FontId) -> Self {
        self.font = Some(f);
        self
    }
    /// Işık `from` yüksekliğinden sonra söner ve `to` yüksekliğinde biter.
    pub fn spill(mut self, s: Option<(f32, f32)>) -> Self {
        self.spill = s;
        self
    }
    /// Görünümü sabitler (hover, press); örnek göstermek için.
    pub fn pose(mut self, hover: f32, press: f32) -> Self {
        self.pose = Some((hover, press));
        self
    }
}

impl Widget for RoundButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let on = self.enabled && ui.is_enabled();
        let side = Vec2::splat(self.diameter);
        let (rect, mut r) = ui.allocate_exact_size(side, if on { Sense::click() } else { Sense::hover() });
        info(&r, on, self.label);
        // Kare alanın köşeleri butona dahil değil.
        let inside = |p: Pos2| p.distance(rect.center()) <= self.diameter / 2.0;
        let over = on && r.hovered() && ui.input(|i| i.pointer.hover_pos()).is_some_and(inside);
        let down = on && r.is_pointer_button_down_on() && ui.input(|i| i.pointer.press_origin()).is_some_and(inside);
        if r.clicked() && ui.input(|i| i.pointer.any_click()) && !over {
            // Köşeye yapılan tıklama sayılmaz.
            r = ui.interact(rect, r.id.with("kose"), Sense::hover());
        }
        let (hover, press) = self.pose.unwrap_or((over as u8 as f32, down as u8 as f32));
        let id = r.id;
        let zoom = move_to(
            ui,
            id.with("z"),
            if press > 0.5 {
                PRESS_SCALE
            } else if hover > 0.5 {
                HOVER_SCALE
            } else {
                1.0
            },
        );
        let q = |v: f32| (v * 12.0).round() / 12.0;
        let hover = q(ui.ctx().animate_value_with_time(id.with("h"), hover, 0.15));
        let press = q(ui.ctx().animate_value_with_time(id.with("p"), press, 0.08));

        if ui.is_rect_visible(rect.expand(self.diameter)) {
            if self.glow && self.enabled {
                let t = drift(ui.ctx()) as f32;
                // Işık saniyede 30 kez tazelenir.
                let step = (t * 30.0).floor();
                let area = Rect::from_center_size(rect.center(), side * CANVAS_RATIO);
                let light = texture(ui, id.with("glow"), format!("{:?}{step}", self.theme.tint), || crate::glow(self.theme, 128, step / 30.0));
                match self.spill {
                    Some((from, to)) => ui.painter().add(faded(light.id(), area, from, to)),
                    None => ui.painter().image(light.id(), area, FULL, Color32::WHITE),
                };
            }
            let state = Round {
                diameter: self.diameter,
                scale: ui.ctx().pixels_per_point() * 1.08,
                hover,
                press,
                progress: self.progress.map(|p| (p.clamp(0.0, 1.0) * 720.0).round() / 720.0),
                disabled: !on,
            };
            let area = Rect::from_center_size(rect.center(), side * 1.25 * zoom);
            draw(ui, id.with("ball"), format!("{:?}{:?}{state:?}", self.theme.tint, self.theme.ring), area, || crate::round_button(self.theme, &state));
            let font = self.font.unwrap_or(FontId::proportional(self.diameter * 18.0 / 96.0));
            let text = FontId::new(font.size * zoom, font.family);
            let ink = Color32::from_white_alpha(if on { 255 } else { 150 });
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, self.label, text, ink);
            focus_ring(ui, &r, rect, self.diameter / 2.0);
        }
        if over {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        r
    }
}

/// Renkli kutucuk + yanında yazı.
#[must_use = "ui.add(...) ile ekle"]
pub struct TileButton<'a> {
    theme: &'a Theme,
    icon: Icon,
    label: &'a str,
    size: f32,
    font: FontId,
}

impl<'a> TileButton<'a> {
    pub fn new(theme: &'a Theme, icon: Icon, label: &'a str) -> Self {
        Self { theme, icon, label, size: 28.0, font: FontId::proportional(16.0) }
    }
    pub fn size(mut self, s: f32) -> Self {
        self.size = s.max(12.0);
        self
    }
    pub fn font(mut self, f: FontId) -> Self {
        self.font = f;
        self
    }
}

impl Widget for TileButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let text = ui.painter().layout_no_wrap(self.label.to_owned(), self.font, Color32::WHITE);
        let gap = if self.label.is_empty() { 0.0 } else { 20.0 };
        let (rect, r) = ui.allocate_exact_size(Vec2::new(self.size + gap + text.size().x, self.size.max(text.size().y)), Sense::click());
        info(&r, ui.is_enabled(), self.label);
        let look = fade(ui, &r);
        let mid = Pos2::new(rect.left() + self.size / 2.0, rect.center().y);
        let zoom = 1.0 + 0.05 * look.hover - 0.1 * look.press;
        let scale = ui.ctx().pixels_per_point();
        let key = format!("{:?}{:?}{}{look:?}{scale}", self.theme.pair, self.icon, self.size);
        draw(ui, r.id.with("t"), key, Rect::from_center_size(mid, Vec2::splat((self.size + 8.0) * zoom)), || {
            crate::tile(self.theme, self.icon, self.size, scale, look)
        });
        let at = Pos2::new(rect.left() + self.size + gap, rect.center().y - text.size().y / 2.0);
        ui.painter().galley(at, text, Color32::WHITE);
        focus_ring(ui, &r, rect, 8.0);
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// Kalın simgeli cam menü satırı.
#[must_use = "ui.add(...) ile ekle"]
pub struct SidebarButton<'a> {
    theme: &'a Theme,
    label: &'a str,
    selected: bool,
    size: Vec2,
    font: FontId,
    slim: f32,
}

impl<'a> SidebarButton<'a> {
    pub fn new(theme: &'a Theme, label: &'a str, selected: bool) -> Self {
        Self { theme, label, selected, size: Vec2::new(220.0, 50.0), font: FontId::proportional(14.0), slim: 0.0 }
    }
    pub fn size(mut self, s: Vec2) -> Self {
        self.size = s;
        self
    }
    pub fn font(mut self, f: FontId) -> Self {
        self.font = f;
        self
    }
    /// 1 ise yalnızca simge kalır; adı, üstünde bekleyince çıkar.
    pub fn slim(mut self, slim: f32) -> Self {
        self.slim = slim;
        self
    }
}

impl Widget for SidebarButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, r) = ui.allocate_exact_size(self.size, Sense::click());
        info(&r, ui.is_enabled(), self.label);
        let look = fade(ui, &r);
        let on = (ui.ctx().animate_bool_with_time(r.id.with("s"), self.selected, 0.15) * 12.0).round() / 12.0;
        let scale = ui.ctx().pixels_per_point();
        if on > 0.0 || look.hover > 0.0 {
            draw(ui, r.id.with("bg"), format!("{on}{look:?}{scale}{:?}", self.size), rect, || crate::sidebar(self.size.x, self.size.y, scale, on, look));
        }
        let tint = self.selected.then_some(self.theme.accent);
        let mid = Pos2::new(rect.left() + 32.0 - 6.0 * self.slim, rect.center().y);
        draw(ui, r.id.with("i"), format!("{:?}{tint:?}{scale}", self.theme.icon), Rect::from_center_size(mid, Vec2::splat(25.0)), || {
            crate::icon_only(self.theme.icon, 25.0, scale, tint)
        });
        // Menü daralırken yazı önce söner.
        let ink = Color32::WHITE.gamma_multiply((1.0 - 2.0 * self.slim).max(0.0));
        if ink != Color32::TRANSPARENT {
            ui.painter().text(Pos2::new(rect.left() + 62.0, rect.center().y), Align2::LEFT_CENTER, self.label, self.font, ink);
        }
        focus_ring(ui, &r, rect.shrink(3.0), 13.0);
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        if self.slim < 1.0 {
            r
        } else {
            r.on_hover_text(self.label)
        }
    }
}

/// Parlak hap buton.
#[must_use = "ui.add(...) ile ekle"]
pub struct PillButton<'a> {
    label: &'a str,
    fill: Rgb,
    ink: Color32,
    font: FontId,
}

impl<'a> PillButton<'a> {
    pub fn new(label: &'a str) -> Self {
        Self { label, fill: crate::hex(0xFFD12B), ink: Color32::BLACK, font: FontId::proportional(14.0) }
    }
    /// Zemin ve yazı rengi.
    pub fn colors(mut self, fill: Rgb, ink: Rgb) -> Self {
        self.fill = fill;
        self.ink = color(ink);
        self
    }
    pub fn font(mut self, f: FontId) -> Self {
        self.font = f;
        self
    }
}

impl Widget for PillButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let text = ui.painter().layout_no_wrap(self.label.to_owned(), self.font, self.ink);
        let size = Vec2::new((text.size().x + 32.0).ceil(), 40.0);
        let (rect, r) = ui.allocate_exact_size(size, Sense::click());
        info(&r, ui.is_enabled(), self.label);
        let look = fade(ui, &r);
        let scale = ui.ctx().pixels_per_point();
        let area = Rect::from_center_size(rect.center(), size * (1.0 - 0.04 * look.press));
        draw(ui, r.id.with("b"), format!("{:?}{size:?}{look:?}{scale}", self.fill), area, || crate::pill(size.x, size.y, scale, self.fill, look));
        ui.painter().galley(rect.center() - text.size() / 2.0, text, self.ink);
        focus_ring(ui, &r, rect, 16.0);
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// Saydam cam kare buton.
#[must_use = "ui.add(...) ile ekle"]
pub struct GlassButton<'a> {
    icon: Icon,
    label: &'a str,
    size: f32,
    dot: Option<Rgb>,
}

impl<'a> GlassButton<'a> {
    /// `label` ekranda görünmez; ipucu ve ekran okuyucu içindir.
    pub fn new(icon: Icon, label: &'a str) -> Self {
        Self { icon, label, size: 32.0, dot: None }
    }
    pub fn size(mut self, s: f32) -> Self {
        self.size = s.max(12.0);
        self
    }
    /// Köşede yeni bir şey olduğunu söyleyen nokta.
    pub fn dot(mut self, color: Option<Rgb>) -> Self {
        self.dot = color;
        self
    }
}

impl Widget for GlassButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let (rect, r) = ui.allocate_exact_size(Vec2::splat(self.size), Sense::click());
        info(&r, ui.is_enabled(), self.label);
        let look = fade(ui, &r);
        let scale = ui.ctx().pixels_per_point();
        let area = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.06 * look.press));
        draw(ui, r.id.with("g"), format!("{:?}{}{look:?}{scale}", self.icon, self.size), area, || crate::glass(self.icon, self.size, scale, look));
        if let Some(dot) = self.dot {
            ui.painter().circle_filled(rect.right_top() + Vec2::new(-0.17, 0.17) * self.size, self.size * 0.125, color(dot));
        }
        focus_ring(ui, &r, rect, self.size * 0.31);
        r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(self.label)
    }
}
