//! Büyük 3D görseller: kalın cam bir gövde ve üstünde kabarık bir simge.

use crate::canvas::{cover, polygon, rounded_box, segment, smooth, Canvas, Image};
use crate::icon;
use crate::theme::{dim, mix, Rgb, Theme, WHITE};
use crate::Icon;

/// Cam gövdenin dış hattı.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    Screen,
    Round,
    Octagon,
    Banner,
    Hexagon,
    Pillow,
    Squircle,
    Clover,
}

pub(crate) fn blend(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

impl Shape {
    /// Yaklaşık uzaklık; gövde -100..100 birimlik karede durur.
    pub(crate) fn distance(self, x: f32, y: f32) -> f32 {
        match self {
            Shape::Screen => {
                // Geriye yatmış ekran: üstü dar.
                let w = 1.0 + 0.10 * (y / 70.0);
                rounded_box(x / w, y, 92.0, 66.0, 20.0)
            }
            Shape::Round => (x / 0.985).hypot(y / 0.90) * 0.94 - 91.0,
            Shape::Octagon => {
                polygon(x, y, &[[-32.0, -78.0], [32.0, -78.0], [76.0, -40.0], [82.0, 14.0], [36.0, 70.0], [-36.0, 70.0], [-82.0, 14.0], [-76.0, -40.0]]) - 14.0
            }
            Shape::Banner => {
                let top = polygon(x, y, &[[0.0, -78.0], [70.0, -46.0], [82.0, 68.0], [0.0, 34.0], [-82.0, 68.0], [-70.0, -46.0]]);
                top - 13.0
            }
            Shape::Hexagon => polygon(x, y, &[[0.0, -72.0], [70.0, -42.0], [77.0, 28.0], [0.0, 68.0], [-77.0, 28.0], [-70.0, -42.0]]) - 17.0,
            Shape::Pillow => {
                let k = 1.0 + 0.05 * (y / 70.0);
                let q = |cx: f32, cy: f32| (x / k - cx).hypot(y - cy) - 36.0;
                let a = blend(q(-52.0, -48.0), q(52.0, -48.0), 74.0);
                let b = blend(q(-54.0, 44.0), q(54.0, 44.0), 74.0);
                blend(blend(a, b, 60.0), x.hypot(y) - 52.0, 34.0)
            }
            Shape::Squircle => {
                let k = 1.0 + 0.04 * (y / 70.0);
                rounded_box(x / k, y, 90.0, 80.0, 54.0)
            }
            Shape::Clover => {
                let q = |cx: f32, cy: f32| (x - cx).hypot(y - cy) - 38.0;
                let a = blend(q(0.0, -48.0), q(0.0, 44.0), 40.0);
                let b = blend(q(-55.0, 0.0), q(55.0, 0.0), 40.0);
                blend(a, b, 46.0)
            }
        }
    }
}

impl Theme {
    /// Bu takımın gövde biçimi.
    pub fn shape(&self) -> Shape {
        match self.icon {
            Icon::Star => Shape::Screen,
            Icon::Drop => Shape::Round,
            Icon::Shield => Shape::Octagon,
            Icon::Bolt => Shape::Banner,
            Icon::Plus => Shape::Hexagon,
            Icon::Folder => Shape::Pillow,
            Icon::Cloud | Icon::Mail => Shape::Clover,
            _ => Shape::Squircle,
        }
    }

    /// Büyük görselin üstündeki simge.
    pub fn symbol(&self) -> Icon {
        match self.icon {
            Icon::Plus => Icon::Apps,
            Icon::Lens => Icon::Ring,
            Icon::Nut => Icon::Layers,
            other => other,
        }
    }
}

/// Rengi canlandırır: griden uzaklaştırıp parlaklığını ölçekler.
pub(crate) fn vibrant(c: Rgb, k: f32) -> Rgb {
    let l = c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
    // Zaten canlı olan renge dokunmaz, yalnızca gri kalanı açar.
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let boost = 1.0 + 1.25 * lo / hi.max(1e-3);
    c.map(|v| ((l + (v - l) * boost) * k).clamp(0.0, 1.0))
}

/// Uzaklıkları bir kez hesaplayıp ara değerle okur; büyük resimde çok hızlıdır.
struct Field {
    n: usize,
    half: f32,
    v: Vec<f32>,
}

impl Field {
    fn new(half: f32, n: usize, f: impl Fn(f32, f32) -> f32) -> Self {
        let at = |i: usize| (i as f32 / (n - 1) as f32 * 2.0 - 1.0) * half;
        let mut v = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                v.push(f(at(i), at(j)));
            }
        }
        Self { n, half, v }
    }

    fn at(&self, x: f32, y: f32) -> f32 {
        let k = (self.n - 1) as f32;
        let u = ((x / self.half + 1.0) * 0.5 * k).clamp(0.0, k - 1e-3);
        let w = ((y / self.half + 1.0) * 0.5 * k).clamp(0.0, k - 1e-3);
        let (i, j) = (u as usize, w as usize);
        let (fx, fy) = (u - i as f32, w - j as f32);
        let g = |i: usize, j: usize| self.v[j * self.n + i];
        let a = g(i, j) + (g(i + 1, j) - g(i, j)) * fx;
        let b = g(i, j + 1) + (g(i + 1, j + 1) - g(i, j + 1)) * fx;
        a + (b - a) * fy
    }
}

/// Sayfa ortasındaki büyük görsel. Resim `size` × `size` puntodur; gövde bunun
/// yaklaşık %83'ünü kaplar, kalanı kalınlık ve gölge payıdır.
pub fn hero(theme: &Theme, size: f32, scale: f32) -> Image {
    hero_with(theme, theme.shape(), theme.symbol(), size, scale)
}

/// Biçimi ve simgeyi ayrı ayrı seçerek.
pub fn hero_with(theme: &Theme, shape: Shape, symbol: Icon, size: f32, scale: f32) -> Image {
    let mut c = Canvas::new(size, size, scale);
    let u = size / 240.0;
    let s = c.scale * u;
    let body = Field::new(130.0, 200, |x, y| shape.distance(x, y));
    let k = if shape == Shape::Screen { 3.9 } else { 4.9 };
    let up = if shape == Shape::Banner { 8.0 } else { 6.0 };
    let sign = Field::new(17.0, 260, |x, y| icon::sdf(symbol, x, y));
    let sign_at = |x: f32, y: f32| {
        let (a, b) = (x / k, (y + up) / k);
        if a.abs() > 16.5 || b.abs() > 16.5 {
            40.0
        } else {
            sign.at(a, b) * k
        }
    };
    const DEPTH: f32 = 15.0;

    let light = mix(theme.accent, WHITE, 0.35);
    let vivid = mix(vibrant(theme.tint, 1.35), theme.accent, 0.22);
    let deep = vibrant(theme.tint, 0.62);
    let haze = mix(mix(theme.accent, [0.6, 0.6, 0.62], 0.6), WHITE, 0.08);

    // Yerdeki gölge.
    c.paint(|x, y| {
        let d = body.at(x / u, (y / u - DEPTH - 6.0) * 1.0);
        ([0.02, 0.0, 0.06], 0.34 * (1.0 - smooth(-10.0, 14.0, d)))
    });

    // Ekranın ayağı.
    if shape == Shape::Screen {
        c.paint(|x, y| {
            let (x, y) = (x / u, y / u);
            let neck = polygon(x, y, &[[-22.0, 60.0], [22.0, 60.0], [27.0, 98.0], [-27.0, 98.0]]);
            let foot = rounded_box(x, y - 100.0, 44.0, 5.0, 5.0);
            let t = smooth(60.0, 104.0, y);
            (mix(dim(theme.pair[1], 0.8), mix(theme.pair[1], WHITE, 0.72), t), cover(neck.min(foot), s))
        });
    }

    // Kalınlık: dış hat aşağı kaydırılarak süpürülür.
    c.paint(|x, y| {
        let (x, y) = (x / u, y / u);
        let mut d = f32::MAX;
        for i in 1..=6 {
            d = d.min(body.at(x, y - DEPTH * i as f32 / 6.0));
        }
        let shine = 0.5 + 0.5 * (x * 0.045 + 0.9).sin();
        let low = smooth(-20.0, 90.0, y);
        let col = mix(dim(mix(theme.pair[1], deep, 0.6), 0.45), mix(haze, vivid, 0.4), 0.25 + 0.35 * shine * low);
        (col, 0.94 * cover(d, s))
    });

    // Üst yüz.
    c.paint(|x, y| {
        let (x, y) = (x / u, y / u);
        let d = body.at(x, y);
        let a = cover(d, s);
        if a <= 0.0 {
            return (WHITE, 0.0);
        }
        let t = smooth(-62.0, 34.0, y + 8.0 * (x * 0.012).cos());
        let mut col = if t < 0.45 { mix(light, vivid, t / 0.45) } else { mix(vivid, deep, (t - 0.45) / 0.55) };
        col = mix(col, dim(deep, 0.8), 0.4 * smooth(30.0, 90.0, y));
        // Üst kenardaki iç duvar.
        let floor = body.at(x * 1.05, y - 13.0);
        col = mix(col, haze, 0.62 * smooth(-7.0, 3.0, floor) * smooth(18.0, -30.0, y));
        // Sağdaki buğulu yansıma ve soldaki ince parıltı.
        let glare = (-((x - 62.0) / 24.0).powi(2) - ((y - 6.0 + x * 0.25) / 40.0).powi(2)).exp();
        col = mix(col, mix(haze, WHITE, 0.3), 0.5 * glare);
        let left = (-((x + 80.0) / 9.0).powi(2) - ((y - 4.0) / 34.0).powi(2)).exp();
        col = mix(col, light, 0.45 * left);
        // Simgenin camdaki gölgesi.
        let drop = sign_at(x, y - 9.0);
        col = mix(col, dim(deep, 0.42), 0.55 * (1.0 - smooth(-6.0, 13.0, drop)));
        // Kenar çizgisi.
        let rim = cover((d + 1.1).abs() - 0.8, s);
        let rim_light = 0.45 + 0.45 * smooth(20.0, -80.0, y) + 0.25 * smooth(50.0, 90.0, x.abs());
        col = mix(col, mix(theme.accent, WHITE, 0.3), rim * rim_light);
        let inner = cover((d + 3.6).abs() - 0.9, s);
        col = mix(col, dim(deep, 0.5), 0.4 * inner * smooth(-20.0, 60.0, y));
        (col, 0.97 * a)
    });

    // Kabarık simge.
    c.paint(|x, y| {
        let (x, y) = (x / u, y / u);
        let d = sign_at(x, y);
        let a = cover(d, s);
        if a <= 0.0 {
            return (WHITE, 0.0);
        }
        // Kenara yakın yerde yüzey aşağı kıvrılır; ışık yukarıdan gelir.
        let e = 1.2;
        let gx = sign_at(x + e, y) - sign_at(x - e, y);
        let gy = sign_at(x, y + e) - sign_at(x, y - e);
        let len = gx.hypot(gy).max(1e-3);
        let bend = (1.0 - smooth(0.0, 11.0, -d)).powf(1.5);
        let lit = bend * (-gy / len * 0.85 - gx / len * 0.3);
        let t = smooth(-44.0, 34.0, y);
        let base: Rgb = mix([0.95, 0.94, 0.97], mix(theme.accent, WHITE, 0.25), 0.12 + 0.62 * t);
        let col = if lit > 0.0 { mix(base, WHITE, 0.75 * lit) } else { mix(base, mix(theme.pair[1], theme.tint, 0.4), -0.55 * lit) };
        (col, a)
    });
    c.finish()
}

/// Bölüm biçiminde küçük kutucuk + simge. Resmin kenarı `size + 8` punto.
pub fn badge(theme: &Theme, icon: Icon, size: f32, scale: f32) -> Image {
    let mut c = Canvas::new(size + 8.0, size + 8.0, scale);
    let shape = if theme.shape() == Shape::Screen { Shape::Squircle } else { theme.shape() };
    let k = size / 190.0;
    let s = c.scale * k;
    let vivid = vibrant(theme.tint, 1.3);
    let top = mix(vivid, mix(theme.accent, WHITE, 0.1), 0.42);
    let bottom = mix(vivid, theme.pair[0], 0.25);
    c.paint(|x, y| {
        let d = shape.distance(x / k, (y - size * 0.05) / k);
        ([0.03, 0.0, 0.08], 0.3 * (1.0 - smooth(-8.0, 16.0, d)))
    });
    c.paint(|x, y| {
        let d = shape.distance(x / k, y / k);
        let rim = cover((d + 5.0).abs() - 4.0, s) * smooth(10.0, -90.0, y / k);
        (mix(mix(top, bottom, y / size + 0.5), WHITE, 0.32 * rim), cover(d, s))
    });
    let i = size * 0.62;
    let ink = mix(theme.accent, WHITE, 0.78);
    icon::draw(&mut c, icon, 0.0, size * 0.075, i, dim(theme.pair[1], 0.4), dim(theme.pair[1], 0.4), false, 0.3);
    icon::draw(&mut c, icon, 0.0, size * 0.045, i, ink, mix(theme.accent, WHITE, 0.45), false, 1.0);
    c.finish()
}

/// Renkli nesne: simgenin kendisi kabarık durur, ince çizgili olanlar bir kutunun içine çizilir. `emblem` sağ altta,
/// daha açık renktedir. Beyaz sayfada da koyu kartta da okunur. Resmin kenarı `size + 6` punto.
pub fn object(theme: &Theme, icon: Icon, emblem: Option<Icon>, size: f32, scale: f32) -> Image {
    let mut c = Canvas::new(size + 6.0, size + 6.0, scale);
    let vivid = vibrant(theme.tint, 1.25);
    let light = mix(theme.accent, WHITE, 0.72);
    let (side, shift) = if emblem.is_some() { (size * 0.89, -size * 0.055) } else { (size, 0.0) };
    solid(&mut c, icon, [shift, shift], side, [mix(vivid, theme.accent, 0.4), dim(vivid, 0.62)], light);
    if let Some(small) = emblem {
        let skin = [mix(theme.accent, WHITE, 0.55), mix(theme.accent, theme.glow[2], 0.55)];
        solid(&mut c, small, [size * 0.22, size * 0.22], size * 0.56, skin, dim(vivid, 0.55));
    }
    c.finish()
}

/// Nesnenin gövdesi: simgenin kendisi, bir daire ya da bir kutu.
fn solid(c: &mut Canvas, icon: Icon, [cx, cy]: [f32; 2], size: f32, [top, bottom]: [Rgb; 2], ink: Rgb) {
    let own = !matches!(
        icon,
        Icon::Person
            | Icon::Code
            | Icon::Wrench
            | Icon::Power
            | Icon::Spark
            | Icon::Bug
            | Icon::Up
            | Icon::Down
            | Icon::Check
            | Icon::Search
            | Icon::Ring
            | Icon::Restart
            | Icon::Rocket
            | Icon::Lock
            | Icon::Bolt
            | Icon::Plus
    );
    let body = |x: f32, y: f32| match icon {
        Icon::Person => x.hypot(y) - 9.4,
        // Küçükken de okunsun diye dişleri tombuldur.
        Icon::Gear => (0..8).fold(x.hypot(y) - 7.0, |d, i| {
            let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            d.min(segment(x, y, [5.0 * c, 5.0 * s], [7.9 * c, 7.9 * s]) - 1.75)
        }),
        _ if own => icon::body(icon, x, y - 1.6),
        _ => rounded_box(x, y, 9.2, 9.2, 4.4),
    };
    let mark = |x: f32, y: f32| match icon {
        // Omuzlar dairenin altından taşar.
        Icon::Person => (icon::body(icon, x / 1.05, (y - 1.4) / 1.05) * 1.05).max(x.hypot(y) - 9.4),
        Icon::Gear => (x.hypot(y) - 3.3).abs() - 0.95,
        Icon::Clock => {
            let hands = segment(x, y, [0.0, 0.8], [-3.0, -2.2]).min(segment(x, y, [0.0, 0.8], [4.4, -3.6])) - 0.75;
            hands.min(icon::extra(icon, x, y - 1.6))
        }
        _ if own => icon::cut(icon, x, y - 1.6).min(icon::extra(icon, x, y - 1.6)),
        _ => icon::sdf(icon, x / 0.6, y / 0.6) * 0.6,
    };
    let k = size / 19.6;
    let s = c.scale * k;
    c.paint(|px, py| {
        let d = body((px - cx) / k, (py - cy) / k - 0.9);
        ([0.02, 0.03, 0.05], 0.3 * (1.0 - smooth(-1.4, 1.3, d)))
    });
    c.paint(|px, py| {
        let (x, y) = ((px - cx) / k, (py - cy) / k);
        let d = body(x, y);
        let a = cover(d, s);
        if a <= 0.0 {
            return (top, 0.0);
        }
        let t = smooth(-9.0, 9.0, y + 0.25 * x);
        let mut col = mix(top, bottom, t);
        // Işık üst kenarda parlar; saatin çerçevesi baştan sona açıktır.
        let rim = if icon == Icon::Clock { 0.55 * cover((d + 0.6).abs() - 0.6, s) } else { 0.42 * cover((d + 0.3).abs() - 0.3, s) };
        col = mix(col, WHITE, rim * (1.0 - 0.7 * t));
        let m = cover(mark(x, y).max(d + 0.25), s);
        (mix(col, mix(ink, col, 0.12 * t), m), a)
    });
}

/// Disk haritasındaki saydam küre.
pub fn bubble(color: Rgb, size: f32, scale: f32, selected: bool) -> Image {
    let mut c = Canvas::new(size, size, scale);
    let s = c.scale;
    let r = size / 2.0 - 1.0;
    // Koyu cam; daireden biraz köşelidir, ışığı alttan alır, kenarında ince bir parıltı vardır.
    const POWER: f32 = 2.25;
    c.paint(|x, y| {
        let (nx, ny) = (x / r, y / r);
        let k = (nx.abs().powf(POWER) + ny.abs().powf(POWER)).powf(1.0 / POWER);
        let d = (k - 1.0) * r;
        let (edge, down) = (((k - 0.72) / 0.28).clamp(0.0, 1.0), ((ny + 0.3) / 1.3).clamp(0.0, 1.0));
        let mut col = mix(dim(color, 0.58), mix(color, WHITE, 0.23), down * down);
        col = mix(col, WHITE, 0.12 * edge * edge);
        let line = if selected { cover((d + 1.6).abs() - 1.4, s) } else { cover((d + 0.7).abs() - 0.6, s) };
        col = mix(col, if selected { WHITE } else { mix(dim(color, 1.45), WHITE, 0.22) }, line);
        (col, cover(d, s) * line.max(0.96))
    });
    c.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_has_a_hero() {
        for t in Theme::ALL {
            let i = hero(&t, 120.0, 1.0);
            assert_eq!((i.width, i.height, i.rgba[3]), (120, 120, 0));
            // Ortada dolu, köşede boş.
            assert!(i.rgba[(60 * 120 + 60) * 4 + 3] > 200, "{}", t.name);
        }
    }

    #[test]
    fn small_pieces_have_the_right_size() {
        assert_eq!(badge(&Theme::TEAL, Icon::Copy, 28.0, 2.0).width, 72);
        assert_eq!(bubble([0.5; 3], 64.0, 1.0, true).width, 64);
    }
}
