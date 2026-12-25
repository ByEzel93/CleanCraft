//! Küçük bir çizim yüzeyi: şekiller uzaklık fonksiyonuyla, kenarları yumuşak çizilir.

use crate::theme::Rgb;

/// Bitmiş resim. `rgba` satır satır, piksel başına 4 bayt (düz alfa).
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl Image {
    /// Alfa ile çarpılmış kopya (bazı kütüphaneler bunu ister).
    pub fn premultiplied(&self) -> Vec<u8> {
        let mut out = self.rgba.clone();
        for p in out.chunks_exact_mut(4) {
            let a = p[3] as u32;
            for c in &mut p[..3] {
                *c = ((*c as u32 * a + 127) / 255) as u8;
            }
        }
        out
    }
}

/// Ortası (0, 0) olan, punto ölçüsünde çizilen yüzey.
pub(crate) struct Canvas {
    pub w: usize,
    pub h: usize,
    pub scale: f32,
    /// Alfa ile çarpılmış renkler.
    px: Vec<[f32; 4]>,
}

impl Canvas {
    pub fn new(w_pt: f32, h_pt: f32, scale: f32) -> Self {
        let scale = if scale.is_finite() { scale.clamp(0.25, 16.0) } else { 1.0 };
        let side = |v: f32| ((v * scale).round() as usize).clamp(1, 8192);
        let (w, h) = (side(w_pt), side(h_pt));
        Self { w, h, scale, px: vec![[0.0; 4]; w * h] }
    }

    /// Her piksel için (renk, alfa) sorar ve üstüne boyar.
    pub fn paint(&mut self, f: impl Fn(f32, f32) -> (Rgb, f32)) {
        let (cx, cy) = (self.w as f32 / 2.0, self.h as f32 / 2.0);
        for (i, p) in self.px.iter_mut().enumerate() {
            let x = ((i % self.w) as f32 + 0.5 - cx) / self.scale;
            let y = ((i / self.w) as f32 + 0.5 - cy) / self.scale;
            let (c, a) = f(x, y);
            if a <= 0.0 {
                continue;
            }
            let a = a.min(1.0);
            for k in 0..3 {
                p[k] = c[k].clamp(0.0, 1.0) * a + p[k] * (1.0 - a);
            }
            p[3] = a + p[3] * (1.0 - a);
        }
    }

    pub fn finish(self) -> Image {
        let mut rgba = Vec::with_capacity(self.px.len() * 4);
        for p in &self.px {
            let a = p[3].max(1e-6);
            for c in &p[..3] {
                rgba.push(((c / a).clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            rgba.push((p[3].clamp(0.0, 1.0) * 255.0).round() as u8);
        }
        Image { width: self.w, height: self.h, rgba }
    }
}

/// Uzaklığı kenar yumuşatmalı örtmeye çevirir.
pub(crate) fn cover(d: f32, scale: f32) -> f32 {
    (0.5 - d * scale).clamp(0.0, 1.0)
}

pub(crate) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(crate) fn rounded_box(x: f32, y: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let r = r.min(hw).min(hh);
    let qx = x.abs() - hw + r;
    let qy = y.abs() - hh + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

pub(crate) fn segment(x: f32, y: f32, a: [f32; 2], b: [f32; 2]) -> f32 {
    let (px, py) = (x - a[0], y - a[1]);
    let (bx, by) = (b[0] - a[0], b[1] - a[1]);
    let h = ((px * bx + py * by) / (bx * bx + by * by)).clamp(0.0, 1.0);
    (px - bx * h).hypot(py - by * h)
}

pub(crate) fn polygon(x: f32, y: f32, v: &[[f32; 2]]) -> f32 {
    let mut d = f32::MAX;
    let mut inside = false;
    let mut j = v.len() - 1;
    for i in 0..v.len() {
        d = d.min(segment(x, y, v[j], v[i]));
        if (v[i][1] > y) != (v[j][1] > y)
            && x < (v[j][0] - v[i][0]) * (y - v[i][1]) / (v[j][1] - v[i][1]) + v[i][0]
        {
            inside = !inside;
        }
        j = i;
    }
    if inside {
        -d
    } else {
        d
    }
}
