//! Draws the app icon from the design's own art: `cargo run --example app_icon -- assets/app-icon/cleancraft-1024.png`.
use buton3d::{Image, Theme, hero};
use image::{Rgba, RgbaImage, imageops};

/// macOS's icon grid: a plate of 824 points on 1024.
const SIZE: f32 = 1024.0;
const PLATE: f32 = 824.0;
const CORNER: f32 = 185.0;

fn picture(image: &Image) -> Option<RgbaImage> {
    RgbaImage::from_raw(image.width as u32, image.height as u32, image.rgba.clone())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).ok_or("where should the picture go?")?;
    let theme = Theme::VIOLET;
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i: usize| a.get(i).unwrap_or(&0.0) * (1.0 - t) + b.get(i).unwrap_or(&0.0) * t);
    let mut icon = RgbaImage::from_fn(SIZE as u32, SIZE as u32, |x, y| {
        let (x, y) = (x as f32 + 0.5 - SIZE / 2.0, y as f32 + 0.5 - SIZE / 2.0);
        let edge = PLATE / 2.0 - CORNER;
        let (dx, dy) = ((x.abs() - edge).max(0.0), (y.abs() - edge).max(0.0));
        let distance = dx.hypot(dy) - CORNER;
        let light = 1.0 - ((x + 140.0).hypot(y + 260.0) / 760.0).min(1.0);
        let color = mix(theme.pair[1], theme.pair[0], light * light);
        let [r, g, b] = color.map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
        Rgba([r, g, b, ((0.5 - distance).clamp(0.0, 1.0) * 255.0) as u8])
    });
    let art = picture(&hero(&theme, 760.0, 1.0)).ok_or("the art has an unexpected size")?;
    let at = |side: u32| (SIZE as i64 - i64::from(side)) / 2;
    imageops::overlay(&mut icon, &art, at(art.width()), at(art.height()) - 8);
    icon.save(&out)?;
    Ok(())
}
