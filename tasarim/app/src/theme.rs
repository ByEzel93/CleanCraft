//! Renk çevirisi.

use buton3d::Rgb;
use eframe::egui::Color32;

pub fn color(c: Rgb) -> Color32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(b(c[0]), b(c[1]), b(c[2]))
}
