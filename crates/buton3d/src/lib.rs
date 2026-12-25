//! 3D görünümlü butonlar.
//!
//! * Çekirdek hiçbir pakete bağlı değildir: her buton düz bir RGBA resim
//!   ([`Image`]) olarak çizilir; istediğin arayüzde kullanabilirsin.
//! * `egui` özelliği açılırsa [`widgets`] içindeki hazır, animasyonlu
//!   butonlar ve [`pages`] içindeki hazır sayfalar gelir.
//!
//! ```
//! use buton3d::{round_button, Round, Theme};
//! let img = round_button(&Theme::VIOLET, &Round::default());
//! assert_eq!(img.rgba.len(), img.width * img.height * 4);
//! ```

mod art;
mod backdrop;
mod canvas;
mod icon;
mod outline;
#[cfg(feature = "egui")]
pub mod pages;
mod parts;
mod round;
mod theme;
#[cfg(feature = "egui")]
pub mod widgets;

pub use art::{badge, bubble, hero, hero_with, object, Shape};
pub use backdrop::{backdrop, backdrop_colors, halo_color, halo_strength, TURN_SECONDS};
pub use canvas::Image;
pub use icon::Icon;
pub use outline::{outline, Outline};
pub use parts::{glass, icon_only, mask, pill, sidebar, tile, Look};
pub use round::{ease, glow, round_button, round_with_glow, Round, CANVAS_RATIO, HOVER_SCALE, MOVE_SECONDS, PRESS_SCALE};
pub use theme::{hex, to_hex, Rgb, Theme};
