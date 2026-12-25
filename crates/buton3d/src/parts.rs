//! Küçük butonlar: simge kutucuğu, cam menü satırı, parlak hap, cam kare.

use crate::canvas::{cover, rounded_box, smooth, Canvas, Image};
use crate::icon;
use crate::theme::{dim, mix, Rgb, Theme, WHITE};
use crate::Icon;

/// Küçük butonların o anki hali.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// 0..1, fare üstünde.
    pub hover: f32,
    /// 0..1, basılı.
    pub press: f32,
}

impl Look {
    fn apply(&self, c: Rgb) -> Rgb {
        let c = mix(c, WHITE, 0.1 * self.hover.clamp(0.0, 1.0));
        dim(c, 1.0 - 0.18 * self.press.clamp(0.0, 1.0))
    }
}

/// Renkli kare kutucuk + simge. Resmin kenarı `size + 8` punto (gölge payı).
pub fn tile(theme: &Theme, icon: Icon, size: f32, scale: f32, look: Look) -> Image {
    let k = size / 28.0;
    let mut c = Canvas::new(size + 8.0, size + 8.0, scale);
    let (half, r, s) = (size / 2.0, 8.0 * k, c.scale);
    let top = look.apply(mix(theme.pair[0], WHITE, 0.38));
    let bottom = look.apply(dim(mix(theme.pair[1], theme.tint, 0.4), 0.9));
    c.paint(|x, y| {
        let d = rounded_box(x, y - 1.0, half, half, r);
        ([0.03, 0.0, 0.08], 0.35 * (1.0 - smooth(-1.0, 2.6, d)))
    });
    c.paint(|x, y| {
        let d = rounded_box(x, y, half, half, r);
        let mut col = mix(top, bottom, (y + half) / size);
        // Üst kenarda ince ışık.
        col = mix(col, WHITE, 0.28 * cover(d.abs() - 0.5, s) * (1.0 - smooth(-half, -half * 0.4, y)));
        (col, cover(d, s))
    });
    let light = mix(theme.accent, WHITE, 0.72);
    let deep = mix(theme.accent, WHITE, 0.25);
    let i = size * 0.72;
    icon::draw(&mut c, icon, 0.0, 1.6 * k, i, dim(theme.pair[1], 0.45), dim(theme.pair[1], 0.45), false, 0.35);
    icon::draw(&mut c, icon, 0.0, 0.9 * k, i, light, deep, false, 1.0);
    c.finish()
}

/// Menü satırının cam zemini. `selected` 0..1.
pub fn sidebar(w: f32, h: f32, scale: f32, selected: f32, look: Look) -> Image {
    let mut c = Canvas::new(w, h, scale);
    let s = c.scale;
    let on = selected.clamp(0.0, 1.0);
    let over = look.hover.clamp(0.0, 1.0) * (1.0 - on);
    let k = 1.0 - 0.35 * look.press.clamp(0.0, 1.0);
    let glass = [0.86, 0.72, 1.0];
    c.paint(|x, y| {
        let d = rounded_box(x, y, w / 2.0 - 0.5, h / 2.0 - 0.5, 16.0);
        let u = x / w + 0.5;
        let fill = if u < 0.5 { mix1(0.14, 0.035, u * 2.0) } else { mix1(0.035, 0.08, u * 2.0 - 1.0) };
        let line = mix1(0.30, 0.15, u);
        let a = cover(d, s) * fill;
        let b = cover((d + 0.5).abs() - 0.5, s) * line;
        (glass, k * ((a + b) * on + cover(d, s) * 0.06 * over))
    });
    c.finish()
}

fn mix1(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Parlak hap buton (sarı "yükselt" butonu gibi).
pub fn pill(w: f32, h: f32, scale: f32, color: Rgb, look: Look) -> Image {
    let mut c = Canvas::new(w, h, scale);
    let s = c.scale;
    let col = look.apply(color);
    c.paint(|x, y| {
        let d = rounded_box(x, y, w / 2.0, h / 2.0, h * 0.4);
        let edge = cover((d + 0.5).abs() - 0.5, s);
        let up = 1.0 - smooth(-h / 2.0, -h * 0.1, y);
        (mix(col, WHITE, edge * (0.12 + 0.4 * up)), cover(d, s))
    });
    c.finish()
}

/// Saydam cam kare + simge (zil butonu gibi).
pub fn glass(icon: Icon, size: f32, scale: f32, look: Look) -> Image {
    let mut c = Canvas::new(size, size, scale);
    let s = c.scale;
    let fill = 0.17 + 0.08 * look.hover.clamp(0.0, 1.0) - 0.07 * look.press.clamp(0.0, 1.0);
    c.paint(|x, y| {
        let d = rounded_box(x, y, size / 2.0, size / 2.0, size * 0.31);
        let line = cover((d + 0.5).abs() - 0.5, s) * mix1(0.28, 0.04, y / size + 0.5);
        (WHITE, cover(d, s) * fill + line)
    });
    icon::draw(&mut c, icon, 0.0, size * 0.04, size * 0.72, [0.93, 0.92, 0.96], [0.72, 0.69, 0.80], false, 1.0);
    c.finish()
}

/// Yalnızca kalınlığı olan simge, saydam zeminde. `tint` verilirse o renkte parlar.
pub fn icon_only(icon: Icon, size: f32, scale: f32, tint: Option<Rgb>) -> Image {
    let mut c = Canvas::new(size, size, scale);
    let (top, bottom) = match tint {
        Some(t) => (mix(t, WHITE, 0.25), dim(t, 0.72)),
        None => ([0.93, 0.92, 0.95], [0.53, 0.50, 0.65]),
    };
    // İnce çizgili simgelerde alt dudak çift çizgi gibi durur.
    let thin = matches!(
        icon,
        Icon::Search | Icon::Back | Icon::Close | Icon::Check | Icon::Up | Icon::Down | Icon::More | Icon::Ring | Icon::Power | Icon::Code | Icon::Restart
    );
    let y = if thin { size * 0.066 } else { 0.0 };
    icon::draw(&mut c, icon, 0.0, y, size, top, if thin { mix(top, bottom, 0.4) } else { bottom }, !thin, 1.0);
    c.finish()
}

/// Yuvarlak köşeli beyaz kalıp; köşeleri kesilip her boyda panele gerilir.
/// `line` açıksa yalnızca 1 puntoluk kenar çizgisi.
pub fn mask(radius: f32, scale: f32, line: bool) -> Image {
    let side = radius * 2.0 + 4.0;
    let mut c = Canvas::new(side, side, scale);
    let s = c.scale;
    c.paint(|x, y| {
        let d = rounded_box(x, y, side / 2.0, side / 2.0, radius);
        (WHITE, if line { cover((d + 0.5).abs() - 0.5, s) } else { cover(d, s) })
    });
    c.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_clear_corners() {
        let look = Look::default();
        let t = tile(&Theme::GREEN, Icon::Shield, 28.0, 2.0, look);
        assert_eq!((t.width, t.height, t.rgba[3]), (72, 72, 0));
        let p = pill(158.0, 40.0, 2.0, [1.0, 0.82, 0.17], look);
        assert_eq!((p.width, p.height, p.rgba[3]), (316, 80, 0));
        assert_eq!(glass(Icon::Bell, 32.0, 1.0, look).width, 32);
        assert!(sidebar(220.0, 50.0, 1.0, 1.0, look).rgba.iter().any(|v| *v > 0));
        assert!(icon_only(Icon::Star, 24.0, 2.0, None).rgba.iter().any(|v| *v > 200));
    }
}
