//! Kalınlığı olan küçük simgeler. Hepsi formülle çizilir, resim dosyası yoktur.

use crate::canvas::{cover, polygon, rounded_box, segment, Canvas};
use crate::theme::{mix, Rgb};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Star,
    Drop,
    Shield,
    Bolt,
    Plus,
    Folder,
    Lens,
    Cloud,
    Nut,
    Play,
    Stop,
    Code,
    Save,
    Bell,
    Trash,
    Spark,
    Mail,
    Bug,
    Lock,
    Wrench,
    Power,
    Rocket,
    Crate,
    Up,
    Down,
    Puzzle,
    Copy,
    Photo,
    Disk,
    Search,
    Brush,
    Browser,
    Clock,
    Chart,
    Layers,
    Apps,
    Ring,
    Chip,
    Check,
    Close,
    Back,
    More,
    Info,
    Paper,
    Globe,
    Gear,
    Person,
    Phone,
    /// Bir kıvrımla ikiye ayrılmış daire.
    Halves,
    Restart,
    Camera,
}

/// Simge 24 birimlik bir karede çizilir; gövde yukarıda, alt kenarda kalınlık payı var.
pub(crate) fn body(icon: Icon, x: f32, y: f32) -> f32 {
    match icon {
        Icon::Star => {
            let mut v = [[0.0f32; 2]; 10];
            for (i, p) in v.iter_mut().enumerate() {
                let r = if i % 2 == 0 { 9.2 } else { 4.6 };
                let a = i as f32 * std::f32::consts::PI / 5.0 - std::f32::consts::FRAC_PI_2;
                *p = [r * a.cos(), r * a.sin() - 1.4];
            }
            polygon(x, y, &v) - 0.9
        }
        Icon::Drop => {
            let ball = x.hypot(y - 0.6) - 6.8;
            ball.min(polygon(x, y, &[[0.0, -10.0], [4.95, -3.7], [-4.95, -3.7]]) - 0.4)
        }
        Icon::Shield => {
            let v = [[0.0, -9.6], [7.4, -7.0], [7.4, -1.2], [4.8, 3.6], [0.0, 6.4], [-4.8, 3.6], [-7.4, -1.2], [-7.4, -7.0]];
            polygon(x, y, &v) - 0.8
        }
        Icon::Bolt => polygon(x, y, &[[3.0, -9.8], [-6.6, -0.4], [-1.0, -0.4], [-3.4, 6.4], [6.6, -3.4], [1.0, -3.4]]) - 0.6,
        Icon::Plus => hexagon(x, y),
        Icon::Nut => hexagon(x, y),
        Icon::Folder => {
            let tab = rounded_box(x + 4.6, y + 6.4, 4.4, 2.6, 1.4);
            tab.min(rounded_box(x, y + 0.4, 9.0, 6.2, 1.6))
        }
        Icon::Lens => rounded_box(x, y + 1.6, 8.4, 8.2, 3.6),
        Icon::Cloud => {
            let a = (x + 4.8).hypot(y - 1.4) - 4.4;
            let b = (x - 1.2).hypot(y + 2.6) - 6.0;
            let c = (x - 6.0).hypot(y - 2.0) - 3.8;
            a.min(b).min(c).min(rounded_box(x - 0.6, y - 3.2, 5.6, 2.6, 0.2))
        }
        Icon::Play => polygon(x, y, &[[-5.0, -8.4], [7.6, -1.4], [-5.0, 5.6]]) - 1.2,
        Icon::Stop => rounded_box(x, y + 1.4, 6.6, 6.6, 1.8),
        Icon::Code => {
            let l = segment(x, y, [-4.0, -6.0], [-8.4, -1.4]).min(segment(x, y, [-8.4, -1.4], [-4.0, 3.2]));
            let r = segment(x, y, [4.0, -6.0], [8.4, -1.4]).min(segment(x, y, [8.4, -1.4], [4.0, 3.2]));
            l.min(r).min(segment(x, y, [1.4, -7.0], [-1.4, 4.2])) - 1.2
        }
        Icon::Save => {
            let stem = segment(x, y, [0.0, -8.4], [0.0, -2.0]) - 1.4;
            let head = polygon(x, y, &[[-4.6, -3.2], [4.6, -3.2], [0.0, 1.4]]) - 0.6;
            stem.min(head).min(rounded_box(x, y - 5.0, 7.4, 1.5, 1.5))
        }
        Icon::Bell => {
            let dome = rounded_box(x, y + 2.6, 5.4, 6.4, 5.2).max(y - 3.0);
            dome.min(polygon(x, y, &[[-5.2, -1.6], [5.2, -1.6], [7.4, 3.0], [-7.4, 3.0]]) - 0.7).min(((x.hypot(y - 5.0)) - 2.6).max(5.0 - y))
        }
        Icon::Trash => {
            let lid = rounded_box(x, y + 7.2, 7.4, 1.3, 1.2).min(rounded_box(x, y + 8.8, 2.6, 1.0, 0.8));
            lid.min(polygon(x, y, &[[-5.4, -3.6], [5.4, -3.6], [4.4, 5.2], [-4.4, 5.2]]) - 1.0)
        }
        Icon::Spark => {
            let star = |cx: f32, cy: f32, r: f32| {
                let k = r * 0.27;
                let v = [[0.0, -r], [k, -k], [r, 0.0], [k, k], [0.0, r], [-k, k], [-r, 0.0], [-k, -k]];
                polygon(x - cx, y - cy, &v) - 0.5
            };
            star(-1.6, -0.6, 7.8).min(star(6.8, -7.2, 3.2))
        }
        Icon::Mail => rounded_box(x, y + 1.6, 9.0, 6.6, 1.8),
        Icon::Bug => {
            let mut d = x.hypot(y + 1.6) - 5.0;
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let end = [8.0 * a.cos(), 8.0 * a.sin() - 1.6];
                d = d.min(segment(x, y, [0.0, -1.6], end) - 0.8).min((x - end[0]).hypot(y - end[1]) - 1.4);
            }
            d
        }
        Icon::Lock => {
            let loop_ = ((x.hypot(y + 5.0)) - 3.9).abs() - 1.1;
            loop_.max(y + 3.0).min(rounded_box(x, y - 1.2, 6.8, 5.2, 1.8))
        }
        Icon::Wrench => {
            let head = ((x - 3.8).hypot(y + 5.4) - 5.0).max(1.7 - segment(x, y, [4.4, -6.0], [10.0, -11.6]));
            head.min(segment(x, y, [1.6, -3.2], [-6.0, 4.4]) - 1.9)
        }
        Icon::Power => {
            let arc = ((x.hypot(y + 0.8)) - 6.8).abs() - 1.2;
            arc.max(3.0 - segment(x, y, [0.0, -5.0], [0.0, -12.0])).min(segment(x, y, [0.0, -8.6], [0.0, -2.0]) - 1.2)
        }
        Icon::Rocket => {
            let hull = polygon(x, y, &[[0.0, -10.4], [3.4, -5.6], [3.4, 1.6], [-3.4, 1.6], [-3.4, -5.6]]) - 0.9;
            let fins = polygon(x, y, &[[-3.8, -1.6], [-7.0, 2.4], [-7.0, 4.6], [7.0, 4.6], [7.0, 2.4], [3.8, -1.6]]) - 0.5;
            hull.min(fins.max(y - 3.6)).min(polygon(x, y, &[[-1.6, 3.0], [1.6, 3.0], [0.0, 6.6]]) - 0.5)
        }
        Icon::Crate => rounded_box(x, y + 6.0, 8.8, 2.0, 1.0).min(rounded_box(x, y - 0.6, 7.6, 5.6, 1.4)),
        Icon::Up => arrow(x, y + 1.6),
        Icon::Down => arrow(x, -(y + 1.6)),
        Icon::Puzzle => {
            let base = rounded_box(x + 1.0, y, 6.4, 5.8, 1.4);
            base.min((x + 1.0).hypot(y + 6.8) - 2.5).min((x - 6.8).hypot(y + 0.2) - 2.5)
        }
        Icon::Copy => {
            let front = rounded_box(x - 2.0, y - 0.6, 5.4, 6.0, 1.6);
            let back = rounded_box(x + 2.4, y + 3.8, 5.4, 6.0, 1.6);
            front.min(back.max(1.1 - front))
        }
        Icon::Photo => rounded_box(x, y + 1.6, 8.8, 7.2, 2.0),
        Icon::Disk => rounded_box(x, y + 1.6, 9.0, 6.4, 2.2),
        Icon::Search => (((x + 1.4).hypot(y + 3.0)) - 5.4).abs().min(segment(x, y, [2.6, 1.0], [6.6, 5.0])) - 1.3,
        Icon::Brush => {
            let grip = segment(x, y, [0.0, 0.4], [0.0, 5.6]) - 1.6;
            grip.min(rounded_box(x, y + 1.6, 7.0, 1.8, 1.0)).min(rounded_box(x, y + 6.8, 6.2, 3.0, 0.6))
        }
        Icon::Browser => rounded_box(x, y + 1.6, 9.0, 7.4, 2.2),
        Icon::Clock | Icon::Halves => x.hypot(y + 1.6) - 8.4,
        Icon::Chart => rounded_box(x, y + 1.6, 8.4, 8.2, 3.2),
        Icon::Layers => {
            let sheet = |dy: f32| polygon(x, y - dy, &[[0.0, -3.6], [7.6, 0.0], [0.0, 3.6], [-7.6, 0.0]]) - 0.7;
            let (a, b, c) = (sheet(-6.0), sheet(-2.2), sheet(1.6));
            a.min(b.max(0.9 - sheet(-4.8))).min(c.max(0.9 - sheet(-1.0)))
        }
        Icon::Apps => {
            let q = |cx: f32, cy: f32| rounded_box(x - cx, y - cy, 3.4, 3.4, 1.3);
            q(-4.4, -6.0).min(q(4.4, -6.0)).min(q(-4.4, 2.8)).min((x - 4.4).hypot(y - 2.8) - 3.5)
        }
        Icon::Ring => {
            let ring = (((x + 1.0) * 0.96).hypot((y + 2.6) * 1.04) - 6.0).abs() - 2.0;
            ring.min(segment(x, y, [6.8, 4.2], [7.8, 5.4]) - 1.7)
        }
        Icon::Chip => {
            let mut d = rounded_box(x, y + 1.6, 6.2, 6.2, 1.4);
            for i in -1..=1 {
                let p = i as f32 * 3.6;
                d = d.min(rounded_box(x - p, y + 1.6, 0.8, 8.6, 0.6)).min(rounded_box(x, y + 1.6 - p, 8.6, 0.8, 0.6));
            }
            d
        }
        Icon::Check => segment(x, y, [-6.4, -1.4], [-1.8, 3.4]).min(segment(x, y, [-1.8, 3.4], [6.8, -6.4])) - 1.5,
        Icon::Close => segment(x, y, [-5.0, -6.6], [5.0, 3.4]).min(segment(x, y, [5.0, -6.6], [-5.0, 3.4])) - 1.4,
        Icon::Back => segment(x, y, [2.8, -8.0], [-3.6, -1.6]).min(segment(x, y, [-3.6, -1.6], [2.8, 4.8])) - 1.4,
        Icon::More => (x.hypot(y + 1.6) - 1.6).min((x.abs() - 6.0).hypot(y + 1.6) - 1.6),
        Icon::Info | Icon::Globe => x.hypot(y + 1.6) - 8.4,
        // Sağ üst köşesi kıvrık kâğıt.
        Icon::Paper => polygon(x, y, &[[-5.6, -9.2], [2.0, -9.2], [5.6, -5.6], [5.6, 6.0], [-5.6, 6.0]]) - 1.2,
        Icon::Gear => {
            let mut d = x.hypot(y + 1.6) - 6.0;
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                d = d.min(segment(x, y, [0.0, -1.6], [7.8 * a.cos(), 7.8 * a.sin() - 1.6]) - 1.5);
            }
            d
        }
        Icon::Person => (x.hypot(y + 5.6) - 3.7).min(rounded_box(x, y - 5.0, 6.8, 5.4, 5.2).max(y - 5.6)),
        Icon::Phone => rounded_box(x, y + 1.6, 5.2, 9.0, 1.8),
        Icon::Camera => rounded_box(x, y + 0.6, 9.0, 6.4, 2.2).min(rounded_box(x, y + 6.4, 4.0, 2.4, 1.4)),
        Icon::Restart => {
            let ring = (x.hypot(y + 1.6) - 6.6).abs() - 0.95;
            let head = segment(x, y, [-8.6, -7.6], [-7.0, -3.2]).min(segment(x, y, [-7.0, -3.2], [-2.6, -4.6])) - 0.95;
            ring.max(2.2 - segment(x, y, [-6.8, 0.4], [-13.0, 0.8])).min(head)
        }
    }
}

/// Yukarı bakan ok, ortası (0, 0).
fn arrow(x: f32, y: f32) -> f32 {
    let head = segment(x, y, [0.0, -6.6], [-5.2, -1.4]).min(segment(x, y, [0.0, -6.6], [5.2, -1.4]));
    head.min(segment(x, y, [0.0, -6.0], [0.0, 6.4])) - 1.5
}

fn hexagon(x: f32, y: f32) -> f32 {
    let v = [[0.0, -9.8], [7.8, -5.6], [7.8, 2.6], [0.0, 6.6], [-7.8, 2.6], [-7.8, -5.6]];
    polygon(x, y, &v) - 0.8
}

/// Gövdeye oyulan ayrıntı.
pub(crate) fn cut(icon: Icon, x: f32, y: f32) -> f32 {
    match icon {
        Icon::Drop => (x - 2.4).hypot(y - 2.0) - 1.5,
        Icon::Shield => segment(x, y, [-3.2, -1.8], [-0.8, 0.8]).min(segment(x, y, [-0.8, 0.8], [3.6, -4.0])) - 0.9,
        Icon::Plus => segment(x, y, [-3.4, -1.6], [3.4, -1.6]).min(segment(x, y, [0.0, -5.0], [0.0, 1.8])) - 0.95,
        Icon::Nut => x.hypot(y + 1.6) - 3.3,
        Icon::Folder => segment(x, y, [3.6, 2.6], [5.8, 2.6]) - 0.7,
        Icon::Lens => {
            let ring = ((x + 0.6).hypot(y + 2.4) - 3.5).abs() - 0.8;
            ring.min(segment(x, y, [2.4, 0.6], [4.0, 2.2]) - 0.8)
        }
        Icon::Mail => segment(x, y, [-6.2, -4.8], [0.0, -0.4]).min(segment(x, y, [0.0, -0.4], [6.2, -4.8])) - 0.75,
        Icon::Bug => (x + 1.6).hypot(y + 2.8) - 1.2,
        Icon::Lock => (x.hypot(y - 0.2) - 1.4).min(segment(x, y, [0.0, 0.4], [0.0, 3.2]) - 0.7),
        Icon::Rocket => x.hypot(y + 4.6) - 1.7,
        Icon::Crate => (segment(x, y, [-7.6, -3.4], [7.6, -3.4]) - 0.55).min(segment(x, y, [-1.8, -0.6], [1.8, -0.6]) - 0.8),
        Icon::Photo => {
            let hill = polygon(x, y, &[[-6.0, 2.6], [-1.6, -3.4], [1.4, 0.4], [3.0, -1.4], [6.2, 2.6]]) - 0.3;
            hill.min((x - 4.0).hypot(y + 5.0) - 1.5)
        }
        Icon::Disk => (segment(x, y, [-6.4, 0.6], [2.4, 0.6]) - 0.7).min((x - 5.4).hypot(y - 0.6) - 1.1),
        Icon::Browser => {
            let bar = segment(x, y, [-9.0, -4.6], [9.0, -4.6]) - 0.6;
            bar.min((x + 6.0).hypot(y + 6.9) - 0.8).min((x + 3.4).hypot(y + 6.9) - 0.8)
        }
        Icon::Clock => segment(x, y, [0.0, -6.6], [0.0, -1.4]).min(segment(x, y, [0.0, -1.4], [3.4, 0.8])) - 0.9,
        Icon::Chart => {
            let v = [[-5.0, 1.2], [-1.6, -3.2], [1.2, -0.8], [5.0, -5.4]];
            (0..3).fold(f32::MAX, |d, i| d.min(segment(x, y, v[i], v[i + 1]))) - 0.95
        }
        Icon::Chip => rounded_box(x, y + 1.6, 2.6, 2.6, 0.6),
        Icon::Paper => (0..3).fold(f32::MAX, |d, i| {
            let (end, y0) = ([1.0, 3.4, 3.4][i], [-5.0, -1.4, 2.2][i]);
            d.min(segment(x, y, [-3.4, y0], [end, y0]) - 0.7)
        }),
        Icon::Globe => {
            let y = y + 1.6;
            let belt = y.abs().min(((x * 2.1).hypot(y) - 8.4).abs() * 0.5);
            belt.min(x.abs()) - 0.6
        }
        Icon::Gear => x.hypot(y + 1.6) - 2.8,
        Icon::Halves => half(x, y),
        Icon::Camera => ((x.hypot(y + 0.8) - 3.4).abs() - 0.8).min((x - 6.4).hypot(y + 3.6) - 0.8),
        Icon::Phone => rounded_box(x, y + 2.0, 3.6, 6.2, 0.4).min(x.hypot(y - 5.6) - 0.8),
        Icon::Info => (x.hypot(y + 5.8) - 1.2).min(segment(x, y, [0.0, -2.4], [0.0, 2.4]) - 1.0),
        _ => f32::MAX,
    }
}

/// Dairenin sağ üstteki yarısı; sınırı bir kıvrımdır.
fn half(x: f32, y: f32) -> f32 {
    let (s, c) = (0.42f32, 0.908f32);
    let y = y + 1.6;
    let (u, v) = (x * c + y * s, y * c - x * s);
    let ball = |at: f32| u.hypot(v - at) - 4.2;
    (-u).min(ball(-4.2)).max(-ball(4.2)).max(x.hypot(y) - 8.4)
}

/// Büyük çizilirken eklenen açık ayrıntı: saatin çizgileri, kâğıdın kıvrık köşesi.
pub(crate) fn extra(icon: Icon, x: f32, y: f32) -> f32 {
    match icon {
        Icon::Clock => (0..12).fold(f32::MAX, |d, i| {
            let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_6).sin_cos();
            d.min(segment(x, y, [6.2 * s, -1.6 - 6.2 * c], [6.7 * s, -1.6 - 6.7 * c]) - 0.32)
        }),
        Icon::Paper => polygon(x, y, &[[1.8, -10.2], [6.6, -5.4], [1.8, -5.4]]) - 0.2,
        _ => f32::MAX,
    }
}

/// Simgenin uzaklık fonksiyonu; gövde merkeze alınmış halde.
pub(crate) fn sdf(icon: Icon, x: f32, y: f32) -> f32 {
    let y = y - 1.6;
    if icon == Icon::Drop {
        // Büyük damla: deliksiz ve ucu gövdeye yumuşakça bağlı.
        let tip = polygon(x, y, &[[0.0, -9.6], [4.4, -3.4], [-4.4, -3.4]]) - 0.6;
        return crate::art::blend(x.hypot(y - 0.6) - 6.7, tip, 3.0);
    }
    body(icon, x, y).max(-cut(icon, x, y))
}

/// Işık üstten vurur: gövde yukarıda açık, aşağıda koyu; altında açık bir dudak.
pub(crate) fn draw(c: &mut Canvas, icon: Icon, cx: f32, cy: f32, size: f32, top: Rgb, bottom: Rgb, lip: bool, alpha: f32) {
    let k = size / 24.0;
    let s = c.scale * k;
    c.paint(|px, py| {
        let (x, y) = ((px - cx) / k, (py - cy) / k);
        if x.abs() > 13.0 || y.abs() > 13.0 {
            return (top, 0.0);
        }
        let d = body(icon, x, y).max(-cut(icon, x, y));
        let t = ((y + 10.0) / 17.0).clamp(0.0, 1.0);
        let a = cover(d, s);
        if !lip {
            return (mix(top, bottom, t), a * alpha);
        }
        let edge = body(icon, x, y - 3.6).max(-body(icon, x, y - 1.5));
        let b = cover(edge, s) * (1.0 - a);
        let total = a + b;
        if total <= 0.0 {
            return (top, 0.0);
        }
        let col = mix(mix(top, bottom, t), mix(top, bottom, 0.45), b / total);
        (col, total * alpha)
    });
}
