//! Sayfanın altındaki büyük yuvarlak düğmenin yeri.

use super::kit::{Pen, Style};
use crate::widgets::{info, RoundButton};
use crate::Theme;
use egui::{pos2, vec2, Pos2, Rect, Sense, UiBuilder};

/// Düğmenin çapı (punto).
pub const ROUND: f32 = 96.0;
/// Taşan düğmenin merkezi pencerenin alt kenarından bu kadar yukarıdadır.
pub const EDGE: f32 = 16.0;
/// Pencere içinde kalan düğmenin merkezi alttan bu kadar yukarıdadır.
const INSIDE: f32 = 66.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// Düğmenin tamamı pencerenin içinde.
    #[default]
    Inside,
    /// Alt kenarın üstünde; taşan kısmı pencere keser.
    Edge,
    /// Alt kenarın üstünde; düğmeyi sayfa değil, uygulamanın açtığı ikinci
    /// saydam pencere çizer. Böylece yarısı dışarıda görünür.
    Detached,
}

/// Ayrı pencerede çizilecek düğmenin o karedeki hâli.
#[derive(Clone, Debug)]
pub struct Face {
    pub theme: Theme,
    pub label: String,
    pub progress: Option<f32>,
    pub enabled: bool,
    /// Klavyeyle seçili.
    pub focused: bool,
    /// Merkezin ana penceredeki yeri.
    pub center: Pos2,
}

/// Sayfa ile ayrı pencere arasındaki bağ.
#[derive(Default)]
pub struct Slot {
    pub place: Place,
    /// Sayfanın altında kalan saydam şeridin yüksekliği. `Edge` iken düğmenin
    /// alt yarısı bu şeride taşar, ışığı da şeridin sonunda biter.
    pub band: f32,
    /// Sayfanın üstünde perde var; şeride taşan düğme de soluk ve basılmaz olur.
    pub(super) veiled: bool,
    face: Option<Face>,
    pressed: bool,
    bottom: f32,
}

impl Slot {
    /// `Detached` iken çizilecek düğme; sayfada düğme yoksa `None`.
    pub fn face(&self) -> Option<&Face> {
        self.face.as_ref()
    }

    /// Ayrı penceredeki düğmeye basıldı; sayfa bunu bir sonraki karede işler.
    pub fn press(&mut self) {
        self.pressed = true;
    }

    /// Kare başında çağrılır. `blocked`: sayfanın üstünde bir soru ya da liste
    /// açık. O sırada gelen basış sayılmaz, `true` döner.
    pub(super) fn begin(&mut self, area: Rect, blocked: bool) -> bool {
        self.face = None;
        self.bottom = area.bottom();
        blocked && std::mem::take(&mut self.pressed)
    }

    /// Kare sonunda çağrılır; `dim` ise düğme soluk ve basılamaz görünür.
    pub(super) fn end(&mut self, dim: bool) {
        self.pressed = false;
        if let Some(f) = &mut self.face {
            f.enabled &= !dim;
        }
    }

    pub(super) fn draw(&mut self, p: &mut Pen, x: f32, label: &str, progress: Option<f32>, on: bool, st: &Style) -> bool {
        let y = match self.place {
            Place::Inside => p.o.y + super::PAGE[1] - INSIDE,
            _ => self.bottom - EDGE,
        };
        let c = pos2(p.o.x + x, y);
        let r = Rect::from_center_size(c, vec2(ROUND, ROUND));
        if self.place != Place::Detached {
            let on = on && !(self.veiled && self.band > 0.0 && self.place == Place::Edge);
            let b = RoundButton::new(&p.theme, label).diameter(ROUND).font(st.m(17.0)).progress(progress).enabled(on);
            let b = b.spill((self.band > 0.0 && self.place == Place::Edge).then_some((self.bottom, self.bottom + self.band)));
            return p.ui.scope_builder(UiBuilder::new().max_rect(r).id_salt("yuvarlak"), |ui| ui.add(b)).inner.clicked();
        }
        // Klavye ve ekran okuyucu için düğme ana pencerede de vardır, yalnızca
        // görünmez. Öteki pencereye yetişmeyen tıklamayı da burası yakalar.
        let resp = p.ui.interact(r, p.ui.id().with("yuvarlak-ayri"), if on { Sense::click() } else { Sense::hover() });
        info(&resp, on, label);
        let corner = resp.interact_pointer_pos().is_some_and(|m| m.distance(c) > ROUND / 2.0);
        self.face = Some(Face { theme: p.theme, label: label.to_owned(), progress, enabled: on, focused: resp.has_focus(), center: c });
        on && (std::mem::take(&mut self.pressed) || (resp.clicked() && !corner))
    }
}
