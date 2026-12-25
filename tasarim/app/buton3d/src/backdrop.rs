//! Sayfa zeminleri: her takım için yumuşak renk geçişi.

use crate::canvas::Image;
use crate::theme::{hex, mix, Rgb, Theme};

type Grid = [[u32; 9]; 6];

const VIOLET: Grid = [
    [0x260242, 0x28034B, 0x320860, 0x450D7C, 0x571293, 0x5F169E, 0x5E169F, 0x581499, 0x4D128E],
    [0x210447, 0x200349, 0x2C0459, 0x410A74, 0x510F87, 0x571192, 0x5B149A, 0x581498, 0x4D118D],
    [0x130047, 0x1B024E, 0x300660, 0x430A73, 0x510E83, 0x58108C, 0x591291, 0x4F1089, 0x3E0D7A],
    [0x0D024A, 0x180252, 0x340766, 0x480B77, 0x590F86, 0x63118F, 0x631293, 0x58118A, 0x450D79],
    [0x11034D, 0x160252, 0x350768, 0x4F0C7D, 0x67118F, 0x72159B, 0x75169F, 0x6F159B, 0x62138F],
    [0x0A0049, 0x130251, 0x2A0863, 0x490D7B, 0x631692, 0x7A219E, 0x7917A2, 0x75169F, 0x671394],
];
const GREEN: Grid = [
    [0x005114, 0x015C19, 0x01601A, 0x085D1A, 0x145516, 0x1D5211, 0x28590D, 0x34660D, 0x38690D],
    [0x08641E, 0x066921, 0x086C25, 0x0F6220, 0x1C601E, 0x2A631A, 0x356810, 0x3E700D, 0x41740D],
    [0x025B19, 0x046321, 0x0A6324, 0x105D20, 0x195C1D, 0x235F19, 0x2C6212, 0x386B0E, 0x43760D],
    [0x034415, 0x034819, 0x085221, 0x0C521E, 0x12531C, 0x1A5418, 0x205411, 0x2A5B0E, 0x33640E],
    [0x093115, 0x023210, 0x04411A, 0x06461A, 0x09481A, 0x0F4315, 0x11410D, 0x16450D, 0x17460C],
    [0x002D0D, 0x002E0E, 0x02300E, 0x023510, 0x063416, 0x1C3B22, 0x01300B, 0x04330A, 0x04330A],
];
const MAGENTA: Grid = [
    [0x700345, 0x76084C, 0x841559, 0x992173, 0xA82985, 0xAE2A8E, 0xAC2A8D, 0xA22580, 0x971F72],
    [0x840464, 0x850A62, 0x8F1766, 0x991E71, 0xA4257F, 0xAB2987, 0xA42682, 0x9B2277, 0x8E1A66],
    [0x92027F, 0x950A7B, 0x941370, 0x91176A, 0x931A6A, 0x921B68, 0x8B1861, 0x821356, 0x770E49],
    [0x980387, 0x990683, 0x920F6F, 0x86105E, 0x801053, 0x7A0E4A, 0x720B41, 0x6A0738, 0x62022D],
    [0x90047C, 0x8E0276, 0x870964, 0x78094B, 0x6E093C, 0x660531, 0x5D0129, 0x5C0026, 0x5C0026],
    [0x7D015E, 0x7C005E, 0x70014D, 0x640238, 0x5D0634, 0x65103A, 0x5A0028, 0x5B0127, 0x5B0126],
];
const ORANGE: Grid = [
    [0x9B3500, 0xAA4100, 0xB74A03, 0xBD4F03, 0xBA4D03, 0xB24602, 0xA23B00, 0x8F2D00, 0x842600],
    [0x973202, 0xA53D03, 0xB54C09, 0xB74D09, 0xB64D0A, 0xAF4707, 0x9C3701, 0x8B2A00, 0x7F2200],
    [0x9E3206, 0xA43C0A, 0xAF460D, 0xAE450A, 0xA84109, 0x9E3B07, 0x8F2F03, 0x832500, 0x7A1E00],
    [0xB13103, 0xB43706, 0xB3400D, 0xAA3D0A, 0x9D3808, 0x8D3006, 0x802502, 0x791F00, 0x761C01],
    [0xB63008, 0xBC3402, 0xBB3C0A, 0xAC390A, 0x953208, 0x7D2505, 0x701C01, 0x6E1A00, 0x6E1A00],
    [0xA62A00, 0xB22E00, 0xB33003, 0xA72E02, 0x8D290D, 0x7C291A, 0x651800, 0x631801, 0x631801],
];
const BLUE: Grid = [
    [0x04337C, 0x04327B, 0x043175, 0x033070, 0x032C69, 0x012963, 0x012660, 0x01225B, 0x012058],
    [0x0C4198, 0x0B4196, 0x0E4291, 0x0B3B82, 0x0A3779, 0x05326E, 0x022761, 0x01225B, 0x011F56],
    [0x124AAD, 0x144EAD, 0x154AA1, 0x143F8F, 0x143885, 0x14317C, 0x122872, 0x0D2267, 0x05205A],
    [0x134BAD, 0x134EAE, 0x174CA4, 0x1C3F96, 0x21388F, 0x25308B, 0x282586, 0x26217F, 0x241F79],
    [0x12419B, 0x0B4198, 0x144497, 0x233C95, 0x2F3599, 0x3A2A98, 0x401F9A, 0x3F1D98, 0x381F91],
    [0x05347F, 0x09337F, 0x193083, 0x2B2C8C, 0x3B2799, 0x4D2A9E, 0x431D9D, 0x3D1F96, 0x31228A],
];
const TEAL: Grid = [
    [0x004744, 0x014643, 0x014743, 0x014A45, 0x024D49, 0x005456, 0x00616A, 0x006A76, 0x006A76],
    [0x024B47, 0x014D49, 0x055851, 0x055A54, 0x065E59, 0x066262, 0x016A74, 0x00717F, 0x00717F],
    [0x014D49, 0x045953, 0x09685F, 0x096B63, 0x0A6D67, 0x0C6F6D, 0x0B7075, 0x04717C, 0x017383],
    [0x055A56, 0x066A62, 0x0C7A70, 0x0B7C72, 0x0D7D75, 0x177D78, 0x1C7979, 0x096F75, 0x006C77],
    [0x096363, 0x02746D, 0x09887E, 0x0B8C81, 0x0B8C82, 0x10837B, 0x0C7570, 0x016665, 0x016062],
    [0x016A64, 0x007973, 0x01867F, 0x038C84, 0x0C8986, 0x2B7F80, 0x00746E, 0x00645F, 0x025755],
];
const INDIGO: Grid = [
    [0x28095A, 0x300869, 0x370876, 0x3A087C, 0x3A087B, 0x360874, 0x2F0966, 0x270959, 0x220A50],
    [0x250A53, 0x2B0961, 0x330870, 0x350875, 0x350976, 0x32096F, 0x2D0B66, 0x2B0B60, 0x270C5B],
    [0x160739, 0x1C0945, 0x26095C, 0x2D0967, 0x300A6D, 0x320A70, 0x340B72, 0x370C78, 0x3B0E80],
    [0x190D3A, 0x1A0B40, 0x200A50, 0x260A5B, 0x2D0B68, 0x340B74, 0x3A0C7E, 0x400C8A, 0x470D97],
    [0x190C38, 0x140A36, 0x1A0A44, 0x200B50, 0x290B61, 0x340D72, 0x3C0D82, 0x430E8F, 0x450E93],
    [0x120B33, 0x120B34, 0x130B35, 0x170A3F, 0x210F50, 0x391768, 0x300C6B, 0x370D79, 0x380D7C],
];
const SKY: Grid = [
    [0x00407C, 0x00437F, 0x014B86, 0x025B97, 0x036DA8, 0x0176B0, 0x0078B4, 0x0074AF, 0x006DA8],
    [0x024F8A, 0x01518D, 0x085793, 0x075E9A, 0x096BA7, 0x0875B0, 0x0274AF, 0x0070AB, 0x0067A2],
    [0x025794, 0x055A98, 0x0A5997, 0x085894, 0x085C97, 0x075E9A, 0x035C97, 0x005893, 0x00528D],
    [0x045895, 0x055896, 0x0B5491, 0x084D88, 0x074B86, 0x054984, 0x02447F, 0x003F7A, 0x003974],
    [0x0A4D8A, 0x034A84, 0x07467F, 0x073F78, 0x063C76, 0x05356F, 0x01306A, 0x002F6A, 0x002E69],
    [0x013D74, 0x00396E, 0x023265, 0x012E60, 0x062E65, 0x19366C, 0x002C64, 0x012D67, 0x002E69],
];
const PLUM: Grid = [
    [0x3D2250, 0x3D2350, 0x3C224F, 0x38214D, 0x341F48, 0x311E45, 0x2E1C42, 0x2C1C42, 0x2C1C41],
    [0x3F2452, 0x3E2352, 0x3C2250, 0x39224E, 0x36214B, 0x332049, 0x311F46, 0x2F1E45, 0x2D1D42],
    [0x3B224F, 0x3C224F, 0x3A224F, 0x3A2451, 0x392451, 0x37234F, 0x35234D, 0x32224A, 0x302048],
    [0x38234C, 0x37224E, 0x382350, 0x3D2858, 0x3D2858, 0x3B2856, 0x392755, 0x372653, 0x362752],
    [0x422B5E, 0x422E62, 0x433065, 0x432F65, 0x412D61, 0x3F2B5D, 0x3E2B5C, 0x3C2B5B, 0x3C2C5A],
    [0x3E2C5D, 0x453269, 0x4A3873, 0x4C3974, 0x453269, 0x412E61, 0x423064, 0x423063, 0x402F60],
];

fn known(t: &Theme) -> Option<(&'static Grid, Option<Rgb>)> {
    let all: [(Theme, &Grid, Option<Rgb>); 9] = [
        (Theme::VIOLET, &VIOLET, Some(hex(0x931F8A))),
        (Theme::GREEN, &GREEN, Some(hex(0x3AAE66))),
        (Theme::MAGENTA, &MAGENTA, Some(hex(0xC33A8C))),
        (Theme::ORANGE, &ORANGE, Some(hex(0xBA713A))),
        (Theme::BLUE, &BLUE, Some(hex(0x2A87CA))),
        (Theme::TEAL, &TEAL, Some(hex(0x34B393))),
        (Theme::INDIGO, &INDIGO, Some(hex(0x3B0A91))),
        (Theme::SKY, &SKY, Some(hex(0x3A86C9))),
        (Theme::PLUM, &PLUM, None),
    ];
    all.into_iter().find(|k| k.0.glow == t.glow).map(|k| (k.1, k.2))
}

fn spline(p: [Rgb; 4], t: f32) -> Rgb {
    let (t2, t3) = (t * t, t * t * t);
    let w = [
        (1.0 - 3.0 * t + 3.0 * t2 - t3) / 6.0,
        (4.0 - 6.0 * t2 + 3.0 * t3) / 6.0,
        (1.0 + 3.0 * t + 3.0 * t2 - 3.0 * t3) / 6.0,
        t3 / 6.0,
    ];
    [0, 1, 2].map(|c| (0..4).map(|i| p[i][c] * w[i]).sum())
}

/// Zemin bir turu bu sürede döner (özgün sayfanın resimlerinden ölçüldü).
pub const TURN_SECONDS: f32 = 20.0;

/// Büyük görselin arkasında duran, dönmeyen ışığın rengi; `None` ise ışık yoktur.
pub fn halo_color(theme: &Theme) -> Option<Rgb> {
    match known(theme) {
        Some((_, light)) => light,
        None => Some(mix(theme.pair[0], theme.accent, 0.2)),
    }
}

/// Işığın `r` punto uzaktaki gücü, 0..1.
pub fn halo_strength(r: f32) -> f32 {
    0.9 * (-(r / 190.0).powi(2)).exp()
}

/// Dönen renkler, tek başına. Küçük çizip (ör. 240 × 144) büyütmek yeterlidir.
///
/// Kendi rengini `Theme::from_tint` ile verdiysen geçiş o renkten türetilir.
pub fn backdrop_colors(theme: &Theme, width: usize, height: usize) -> Image {
    paint(theme, width, height, 0.0, false)
}

/// Tamamlanmış sayfa zemini: renkler ve ortadaki ışık. `seconds` ilerledikçe
/// renkler sayfanın çevresinde döner.
pub fn backdrop(theme: &Theme, width: usize, height: usize, seconds: f32) -> Image {
    paint(theme, width, height, seconds, true)
}

/// Ekrandaki bir noktanın (0..1), dönmüş zeminde denk geldiği yer.
pub(crate) fn turned(x: f32, y: f32, seconds: f32) -> [f32; 2] {
    let (s, c) = (seconds / TURN_SECONDS * std::f32::consts::TAU).sin_cos();
    let (x, y) = (x - 0.5, y - 0.5);
    [0.5 + x * c - y * s, 0.5 + x * s + y * c]
}

fn paint(theme: &Theme, width: usize, height: usize, seconds: f32, light: bool) -> Image {
    let (width, height) = (width.clamp(2, 4096), height.clamp(2, 4096));
    let colors = known(theme).map(|k| k.0);
    let halo = if light { halo_color(theme) } else { None };
    let node = |i: i32, j: i32| -> Rgb {
        let (i, j) = (i.clamp(0, 8) as usize, j.clamp(0, 5) as usize);
        match colors {
            Some(g) => hex(g[j][i]),
            None => {
                let (x, y) = (i as f32 / 8.0, j as f32 / 5.0);
                let side = (0.5 + 0.5 * ((x - 0.5) * 2.2 - (y - 0.5) * 1.6)).clamp(0.0, 1.0);
                mix(theme.tint.map(|v| v * 0.28), theme.tint.map(|v| v * 0.8), side)
            }
        }
    };
    let mut rgba = Vec::with_capacity(width * height * 4);
    for py in 0..height {
        for px in 0..width {
            let (x, y) = (px as f32 / (width - 1) as f32, py as f32 / (height - 1) as f32);
            let [tx, ty] = turned(x, y, seconds);
            let (u, v) = (tx.clamp(0.0, 1.0) * 8.0, ty.clamp(0.0, 1.0) * 5.0);
            let (i, j) = (u.floor() as i32, v.floor() as i32);
            let row = |dj: i32| spline([0, 1, 2, 3].map(|di| node(i + di - 1, j + dj - 1)), u - i as f32);
            let mut c = spline([row(0), row(1), row(2), row(3)], v - j as f32);
            if let Some(h) = halo {
                c = mix(c, h, halo_strength((x * 1200.0 - 490.0).hypot(y * 720.0 - 344.0)));
            }
            rgba.extend(c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
            rgba.push(255);
        }
    }
    Image { width, height, rgba }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_turn_comes_back() {
        let a = backdrop(&Theme::GREEN, 60, 36, 0.0);
        let b = backdrop(&Theme::GREEN, 60, 36, TURN_SECONDS);
        let half = backdrop(&Theme::GREEN, 60, 36, TURN_SECONDS / 2.0);
        assert!(a.rgba.iter().zip(&b.rgba).all(|(x, y)| x.abs_diff(*y) <= 1));
        assert_ne!(a.rgba, half.rgba);
    }
}
