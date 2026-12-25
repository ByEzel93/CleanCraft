//! Renk takımları.

use crate::Icon;

/// sRGB renk, her kanal 0..1.
pub type Rgb = [f32; 3];

/// `hex(0x9E00CE)` gibi.
pub const fn hex(v: u32) -> Rgb {
    [((v >> 16) & 0xff) as f32 / 255.0, ((v >> 8) & 0xff) as f32 / 255.0, (v & 0xff) as f32 / 255.0]
}

/// `#9E00CE` yazımı.
pub fn to_hex(c: Rgb) -> String {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", b(c[0]), b(c[1]), b(c[2]))
}

pub(crate) fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub(crate) fn dim(a: Rgb, k: f32) -> Rgb {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub(crate) const WHITE: Rgb = [1.0; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    pub icon: Icon,
    /// Yuvarlak butonun gövde rengi.
    pub tint: Rgb,
    /// İnce kenar halkası ve ilerleme yayı.
    pub ring: Rgb,
    /// Parlak vurgu rengi.
    pub accent: Rgb,
    /// Küçük kutucuklar ve arka plan için iki koyu ton.
    pub pair: [Rgb; 2],
    /// Butonun arkasında gezinen ışığın renkleri.
    pub glow: [Rgb; 4],
}

macro_rules! set {
    ($id:ident, $n:literal, $i:ident, $t:literal, $r:literal, $a:literal, [$p0:literal, $p1:literal], [$g0:literal, $g1:literal, $g2:literal, $g3:literal]) => {
        pub const $id: Theme = Theme {
            name: $n,
            icon: Icon::$i,
            tint: hex($t),
            ring: hex($r),
            accent: hex($a),
            pair: [hex($p0), hex($p1)],
            glow: [hex($g0), hex($g1), hex($g2), hex($g3)],
        };
    };
}

impl Theme {
    set!(VIOLET, "Akıllı Bakım", Star, 0x9E00CE, 0xEBD1F6, 0xD797FE, [0xAE1AEC, 0x6E4BEF], [0x5264EB, 0x9457BF, 0xF66074, 0xE3976D]);
    set!(GREEN, "Temizlik", Drop, 0x397333, 0xD6E7D2, 0xC1FF8B, [0x16B57F, 0x3F5F7D], [0x55A469, 0x6FA62A, 0x94962C, 0x78B22D]);
    set!(MAGENTA, "Koruma", Shield, 0xAC097B, 0xEDC6E7, 0xFF55C6, [0xD50ED2, 0x803ED9], [0xAB55B4, 0xDE3B9B, 0xF63FA0, 0xE44F74]);
    set!(ORANGE, "Performans", Bolt, 0xBF5D09, 0xF1D9B4, 0xFFC455, [0xDA8D32, 0x846D8D], [0xE36354, 0xE67B36, 0xF8843A, 0xBA8A2E]);
    set!(BLUE, "Uygulamalar", Plus, 0x0078CE, 0xC8E7F9, 0x55B8FF, [0x296BE4, 0x5231E3], [0x4765EB, 0x1F79EC, 0x2182FF, 0x6062CF]);
    set!(TEAL, "Dağınıklık", Folder, 0x178486, 0xCBECED, 0x97FEF2, [0x1A91C9, 0x3D5FC8], [0x43A29D, 0x35A3D5, 0x3CACED, 0x5880E0]);
    set!(INDIGO, "Disk Haritası", Lens, 0x4300CA, 0xB7B9FA, 0xC5A4FF, [0x4E1BA7, 0x352082], [0x665AEA, 0x6830EB, 0x742FFE, 0x7D2CEC]);
    set!(SKY, "Bulut", Cloud, 0x0078CE, 0xC8E7F9, 0x8692FF, [0x296BE4, 0x5231E3], [0x6E8D93, 0x74978B, 0x849D96, 0x89849A]);
    set!(PLUM, "Araçlar", Nut, 0x3D345D, 0xF0D0F8, 0xD797FE, [0x661BA7, 0x492082], [0x423B89, 0x413377, 0x4A3584, 0x562F8E]);

    pub const ALL: [Theme; 9] = [Self::VIOLET, Self::GREEN, Self::MAGENTA, Self::ORANGE, Self::BLUE, Self::TEAL, Self::INDIGO, Self::SKY, Self::PLUM];

    /// Beyaz sayfada yazı ve düğme rengi.
    pub fn ink(&self) -> Rgb {
        if self.tint == Self::VIOLET.tint {
            hex(0xBC3FAD)
        } else {
            self.tint
        }
    }

    /// Kendi rengin: tek bir gövde renginden bütün takımı türetir.
    pub fn from_tint(name: &'static str, icon: Icon, tint: Rgb) -> Theme {
        let light = mix(tint, WHITE, 0.45);
        Theme {
            name,
            icon,
            tint,
            ring: mix(tint, WHITE, 0.8),
            accent: light,
            pair: [mix(tint, WHITE, 0.12), dim(tint, 0.75)],
            glow: [mix(tint, WHITE, 0.25), tint, light, mix(tint, WHITE, 0.15)],
        }
    }
}
