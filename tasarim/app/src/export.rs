//! Butonları, büyük görselleri ve sayfa zeminlerini PNG olarak kaydeder.

use buton3d::{backdrop, hero, icon_only, pill, round_button, round_with_glow, tile, Image, Look, Round, Theme};
use std::path::{Path, PathBuf};

fn save(path: &Path, i: &Image) -> Result<(), String> {
    image::save_buffer(path, &i.rgba, i.width as u32, i.height as u32, image::ColorType::Rgba8).map_err(|e| e.to_string())
}

/// Bütün takımları `dir` içine yazar, kaç resim kaydedildiğini döndürür.
pub fn all(dir: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut n = 0;
    let base = Round { scale: 4.0, ..Default::default() };
    for (k, t) in Theme::ALL.iter().enumerate() {
        let shots = [
            ("isikli", round_with_glow(t, &base, 0.0)),
            ("normal", round_button(t, &base)),
            ("ustunde", round_button(t, &Round { hover: 1.0, ..base })),
            ("basili", round_button(t, &Round { press: 1.0, ..base })),
            ("calisiyor", round_button(t, &Round { progress: Some(0.65), ..base })),
            ("kapali", round_button(t, &Round { disabled: true, ..base })),
            ("kutucuk", tile(t, t.icon, 28.0, 8.0, Look::default())),
            ("simge", icon_only(t.icon, 24.0, 8.0, None)),
            ("gorsel", hero(t, 378.0, 2.0)),
            ("zemin", backdrop(t, 1200, 720, 0.0)),
        ];
        for (name, img) in &shots {
            save(&dir.join(format!("{}-{name}.png", k + 1)), img)?;
            n += 1;
        }
    }
    save(&dir.join("sari-buton.png"), &pill(158.0, 40.0, 4.0, buton3d::hex(0xFFD12B), Look::default()))?;
    Ok(n + 1)
}

pub fn to_downloads() -> Result<(usize, PathBuf), String> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).ok_or("ev klasörü bulunamadı")?;
    let dir = PathBuf::from(home).join("Downloads").join("3d-butonlar");
    all(&dir).map(|n| (n, dir))
}
