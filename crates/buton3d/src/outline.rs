//! İnce çizgiyle çizilen düz simgeler: ayarlar penceresinin sekmeleri için.

use crate::canvas::{cover, rounded_box, segment, smooth, Canvas};
use crate::theme::Rgb;
use crate::Image;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Outline {
    Gear,
    Screen,
    Bell,
    Window,
    Hand,
    Mail,
    Never,
}

/// Çizginin yarı kalınlığı, 24 birimlik karede.
const HALF: f32 = 0.75;

/// 24 birimlik karede en yakın çizginin ortasına uzaklık.
fn line(icon: Outline, x: f32, y: f32) -> f32 {
    match icon {
        Outline::Gear => {
            let r = x.hypot(y);
            // Sekiz diş; geçişleri yumuşak, tepeleri düz.
            let tooth = smooth(-0.35, 0.45, (y.atan2(x) * 8.0 + std::f32::consts::FRAC_PI_2).sin());
            let rim = (r - 8.5 - 2.1 * tooth).abs() * 0.86;
            rim.min((r - 3.9).abs())
        }
        Outline::Screen => {
            let glass = rounded_box(x, y + 2.2, 10.6, 7.4, 2.6);
            // Camı eğik tarayan ışık.
            let beam = segment(x, y, [1.4, -9.4], [7.0, 3.8]).min(segment(x, y, [5.0, -9.4], [9.4, 1.0]));
            let beam = if glass < 0.0 { beam } else { f32::MAX };
            let foot = segment(x, y, [-5.0, 10.4], [5.0, 10.4]).min(segment(x, y, [-2.4, 5.4], [-3.4, 10.0])).min(segment(x, y, [2.4, 5.4], [3.4, 10.0]));
            glass.abs().min(beam).min(foot)
        }
        Outline::Bell => {
            let side = x.abs();
            let dome = if y < -3.4 { (x.hypot(y + 3.4) - 6.0).abs() } else { f32::MAX };
            let wall = segment(side, y, [6.0, -3.4], [6.6, 2.2]).min(segment(side, y, [6.6, 2.2], [9.2, 6.4])).min(segment(side, y, [0.0, 6.4], [9.2, 6.4]));
            let clapper = if y > 6.4 { (x.hypot(y - 6.4) - 3.2).abs() } else { f32::MAX };
            dome.min(wall).min(clapper).min(segment(x, y, [0.0, -10.6], [0.0, -9.6]))
        }
        Outline::Window => {
            let frame = rounded_box(x, y, 10.6, 9.0, 2.0).abs();
            frame.min(segment(x, y, [-2.6, -9.0], [-2.6, 9.0])).min(segment(x, y, [-2.6, 2.4], [10.6, 2.4]))
        }
        Outline::Hand => {
            // Parmaklar yan yana değdiği için aralarında tek çizgi kalır.
            let finger = |at: f32, top: f32| segment(x, y, [at, top], [at, 3.0]) - 1.8;
            let fingers = finger(-6.0, -4.6).min(finger(-2.4, -7.6)).min(finger(1.2, -8.8)).min(finger(4.8, -6.8));
            let palm = rounded_box(x + 0.6, y - 4.8, 7.2, 5.8, 5.4);
            let thumb = segment(x, y, [3.4, 7.4], [8.8, 1.2]) - 1.7;
            fingers.min(palm).min(thumb).abs()
        }
        Outline::Mail => {
            let flap = segment(x.abs(), y, [0.0, 1.8], [7.6, -4.6]);
            rounded_box(x, y, 10.6, 8.2, 2.2).abs().min(flap)
        }
        Outline::Never => {
            let k = 10.6 * std::f32::consts::FRAC_1_SQRT_2;
            (x.hypot(y) - 10.6).abs().min(segment(x, y, [-k, -k], [k, k]))
        }
    }
}

pub fn outline(icon: Outline, size: f32, scale: f32, tint: Rgb) -> Image {
    let mut c = Canvas::new(size, size, scale);
    let (s, unit) = (c.scale, size / 24.0);
    c.paint(|x, y| (tint, cover((line(icon, x / unit, y / unit) - HALF) * unit, s)));
    c.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_outline_stays_inside_its_square() {
        for icon in [Outline::Gear, Outline::Screen, Outline::Bell, Outline::Window, Outline::Hand, Outline::Mail, Outline::Never] {
            let i = outline(icon, 26.0, 2.0, [1.0; 3]);
            let at = |x: usize, y: usize| i.rgba[(y * i.width + x) * 4 + 3];
            let edge = (0..i.width).any(|n| at(n, 0) > 0 || at(n, i.height - 1) > 0 || at(0, n) > 0 || at(i.width - 1, n) > 0);
            assert!(!edge && i.rgba.iter().skip(3).step_by(4).any(|a| *a == 255), "{icon:?}");
        }
    }
}
