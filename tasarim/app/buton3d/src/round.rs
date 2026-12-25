//! Büyük yuvarlak buton ve arkasındaki renkli ışık.

use crate::canvas::{cover, smooth, Canvas, Image};
use crate::theme::{dim, mix, Rgb, Theme, WHITE};
use std::f32::consts::{PI, TAU};

/// Üstüne gelince büyüme.
pub const HOVER_SCALE: f32 = 1.08;
/// Basılıyken küçülme.
pub const PRESS_SCALE: f32 = 0.92;
/// Büyüme ve küçülmenin süresi (saniye).
pub const MOVE_SECONDS: f32 = 0.4;
/// Işık dahil resmin kenarı / buton çapı (96 puntoluk buton 256 puntoluk alanda).
pub const CANVAS_RATIO: f32 = 256.0 / 96.0;

const RIM: f32 = 2.0 / 48.0;
const ARC_THIN: f32 = 6.0 / 48.0;
const ARC_THICK: f32 = 20.0 / 48.0;

/// Yuvarlak butonun o anki hali.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    /// Çap, punto.
    pub diameter: f32,
    /// Punto başına piksel (Retina ekranda 2).
    pub scale: f32,
    /// 0 = normal, 1 = fare üstünde.
    pub hover: f32,
    /// 0 = normal, 1 = basılı.
    pub press: f32,
    /// 0..1 arası ilerleme; `None` ise halka gösterilmez.
    pub progress: Option<f32>,
    pub disabled: bool,
}

impl Default for Round {
    fn default() -> Self {
        Self { diameter: 96.0, scale: 2.0, hover: 0.0, press: 0.0, progress: None, disabled: false }
    }
}

/// Büyüme/küçülme eğrisi: (0.2, 0) ve (-0.2, 1) denetim noktalı Bezier.
pub fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let t = (lo + hi) / 2.0;
        let u = 1.0 - t;
        if 0.6 * u * u * t - 0.6 * u * t * t + t * t * t < x {
            lo = t;
        } else {
            hi = t;
        }
    }
    let t = (lo + hi) / 2.0;
    3.0 * (1.0 - t) * t * t + t * t * t
}

/// Beyazla "kaplama" karışımı: doygun rengi parlatır, beyazlatmaz.
fn lift(c: Rgb) -> Rgb {
    c.map(|v| (v * 2.0).min(1.0))
}

fn ball(t: &Theme, o: &Round, x: f32, y: f32) -> Rgb {
    let r = x.hypot(y).min(1.0);
    let lit = mix(mix(t.tint, lift(t.tint), 0.65), dim(t.tint, 0.96), (y + 1.0) / 2.0);
    let mut c = mix(lit, dim(t.tint, 0.28), 0.5 * (1.0 - r));
    // Durağan görünümde %20 karartma zaten var; basılıyken yerine %30 geçer.
    let raw = dim(c, 1.0 / 0.8);
    c = mix(c, mix(dim(c, 1.06), WHITE, 0.1), o.hover.clamp(0.0, 1.0));
    mix(c, dim(raw, 0.7), o.press.clamp(0.0, 1.0))
}

/// Butonun kendisi. Resim, gölge payıyla çapın 1,25 katıdır.
pub fn round_button(theme: &Theme, o: &Round) -> Image {
    let side = o.diameter.max(8.0) * 1.25;
    let mut c = Canvas::new(side, side, o.scale);
    draw_button(&mut c, theme, o);
    c.finish()
}

fn draw_button(c: &mut Canvas, theme: &Theme, o: &Round) {
    let rad = o.diameter.max(8.0) / 2.0;
    let s = c.scale * rad; // bundan sonra birim = yarıçap
    c.paint(|px, py| {
        let (x, y) = (px / rad, py / rad);
        let soft = 0.38 * (1.0 - smooth(0.97, 1.13, x.hypot(y - 0.025)));
        ([0.05, 0.0, 0.08], soft)
    });
    c.paint(|px, py| {
        let (x, y) = (px / rad, py / rad);
        (ball(theme, o, x, y), cover(x.hypot(y) - 0.99, s))
    });
    if let Some(p) = o.progress {
        draw_progress(c, theme, p.clamp(0.0, 1.0), rad, s);
    }
    // Halkanın iç kenarındaki ince koyu çizgi derinlik verir.
    c.paint(|px, py| {
        let d = ((px / rad).hypot(py / rad) - (1.0 - RIM - 0.012)).abs() - 0.012;
        ([0.05, 0.0, 0.08], 0.16 * cover(d, s))
    });
    c.paint(|px, py| {
        let d = ((px / rad).hypot(py / rad) - (1.0 - RIM / 2.0)).abs() - RIM / 2.0;
        (theme.ring, cover(d, s))
    });
    if o.disabled {
        c.paint(|px, py| ([0.0; 3], 0.4 * cover((px / rad).hypot(py / rad) - 1.0, s)));
    }
}

fn draw_progress(c: &mut Canvas, theme: &Theme, p: f32, rad: f32, s: f32) {
    if p <= 0.0 {
        return;
    }
    let width = ARC_THIN + (ARC_THICK - ARC_THIN) * p;
    let mid = 1.0 - RIM - width / 2.0;
    let sweep = p * TAU;
    let end = [mid * sweep.sin(), -mid * sweep.cos()];
    c.paint(|px, py| {
        let (x, y) = (px / rad, py / rad);
        let r = x.hypot(y);
        if r > 1.0 {
            return (WHITE, 0.0);
        }
        // Tepeden başlayıp saat yönünde açı.
        let a = x.atan2(-y).rem_euclid(TAU);
        // Yayın taradığı dilimde kenara doğru artan ışık.
        let fan = if a <= sweep { stops(r) * 0.35 } else { 0.0 };
        let mut d = (r - mid).abs() - width / 2.0;
        if a > sweep && p < 1.0 {
            let caps = x.hypot(y + mid).min((x - end[0]).hypot(y - end[1]));
            d = caps - width / 2.0;
        }
        let arc = cover(d, s) * 0.92;
        (mix(WHITE, theme.ring, arc), arc.max(fan))
    });
}

/// Merkezden kenara beyaz ışık: %50'de 0, %67'de 0.3, %84'te 0.58, kenarda 1.
fn stops(r: f32) -> f32 {
    const S: [(f32, f32); 4] = [(0.5, 0.0), (0.67, 0.3), (0.84, 0.58), (1.0, 1.0)];
    for w in S.windows(2) {
        if r <= w[1].0 {
            return w[0].1 + (w[1].1 - w[0].1) * ((r - w[0].0) / (w[1].0 - w[0].0)).max(0.0);
        }
    }
    1.0
}

/// Butonun arkasındaki ışık; kare resim. `time` saniyedir, büyüdükçe ışık gezinir.
/// Yumuşak olduğu için 128 piksel yeter, büyütülerek çizilebilir.
pub fn glow(theme: &Theme, pixels: usize, time: f32) -> Image {
    let side = pixels.clamp(8, 4096) as f32;
    let mut c = Canvas::new(side, side, 1.0);
    draw_glow(&mut c, theme, time);
    c.finish()
}

fn draw_glow(c: &mut Canvas, theme: &Theme, time: f32) {
    let half = c.w as f32 / c.scale / 2.0;
    let t = time * 0.5;
    c.paint(|px, py| {
        let (x, y) = (px / half, py / half);
        let r = x.hypot(y);
        if r >= 1.0 {
            return (WHITE, 0.0);
        }
        let a = y.atan2(x);
        let mut col = [0.0; 3];
        let mut sum = 0.0;
        for (i, g) in theme.glow.iter().enumerate() {
            // Sırayla sol, sol üst, alt, sağ; her biri yavaşça salınır.
            let home = [PI, -2.1, 1.4, 0.1][i] + 0.35 * (t * (0.7 + 0.13 * i as f32) + i as f32 * 1.7).sin();
            let w = (2.2 * ((a - home).cos() - 1.0)).exp() + 0.02;
            for k in 0..3 {
                col[k] += g[k] * w;
            }
            sum += w;
        }
        let wave = 0.76
            + 0.16 * (3.0 * a + t * 1.1 + 4.0 * r).sin()
            + 0.10 * (5.0 * a - t * 0.8 + 1.3).sin();
        let fall = 1.0 - smooth(0.33, 0.92, r);
        (col.map(|v| v / sum), 0.62 * wave * fall)
    });
}

/// Işık + buton tek resimde (PNG çıktısı için ideal).
pub fn round_with_glow(theme: &Theme, o: &Round, time: f32) -> Image {
    let side = o.diameter.max(8.0) * CANVAS_RATIO;
    let mut c = Canvas::new(side, side, o.scale);
    draw_glow(&mut c, theme, time);
    draw_button(&mut c, theme, o);
    c.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_starts_and_ends_and_never_goes_back() {
        assert!(ease(0.0) < 0.01 && ease(1.0) > 0.99);
        let v: Vec<f32> = (0..=50).map(|i| ease(i as f32 / 50.0)).collect();
        assert!(v.windows(2).all(|w| w[1] >= w[0] - 1e-4));
    }

    #[test]
    fn every_state_draws_and_corners_stay_clear() {
        for t in Theme::ALL {
            for p in [None, Some(0.0), Some(0.4), Some(1.0), Some(f32::NAN)] {
                let i = round_button(&t, &Round { progress: p, ..Default::default() });
                assert_eq!((i.width, i.height), (240, 240));
                assert_eq!(i.rgba[3], 0);
                assert_eq!(i.rgba[(120 * 240 + 120) * 4 + 3], 255);
            }
        }
    }

    #[test]
    fn violet_matches_the_measured_original() {
        // Orijinal ekran görüntüsünden, sRGB'ye çevrilmiş ölçümler.
        let i = round_button(&Theme::VIOLET, &Round::default());
        let at = |x: usize, y: usize| {
            let k = (y * 240 + x) * 4;
            [i.rgba[k] as i32, i.rgba[k + 1] as i32, i.rgba[k + 2] as i32]
        };
        let near = |a: [i32; 3], b: [i32; 3]| a.iter().zip(b).all(|(p, q)| (p - q).abs() <= 22);
        assert!(near(at(120, 120 - 86), [226, 0, 233]), "ust {:?}", at(120, 34));
        assert!(near(at(120, 120 + 86), [160, 4, 192]), "alt {:?}", at(120, 206));
        assert!(near(at(120, 120), [112, 0, 147]), "orta {:?}", at(120, 120));
        assert!(near(at(120, 120 - 94), [235, 209, 246]), "halka {:?}", at(120, 26));
    }

    #[test]
    fn glow_has_the_asked_size() {
        for n in [16, 100, 128, 256] {
            assert_eq!(glow(&Theme::BLUE, n, 3.0).width, n);
        }
    }
}
