//! Hazır sayfalar: giriş, tarama, sonuç, inceleme, temizlik, bitiş, disk
//! haritası, araçlar ve etkinlik.
//!
//! Sayfalar yalnızca görünümü ve tıklamaları yönetir; asıl işi (dosya aramak,
//! silmek) senin kodun yapar. En kısa kullanım:
//!
//! ```no_run
//! # fn scan_my_disk() -> Vec<buton3d::pages::Group> { vec![] }
//! # fn f(ui: &mut egui::Ui, flow: &mut buton3d::pages::Flow) {
//! use buton3d::pages::{Event, Style};
//! let area = ui.max_rect();
//! match flow.show(ui, area, &Style::default()) {
//!     Some(Event::ScanStarted) => { /* taramayı ayrı iş parçacığında başlat */ }
//!     Some(Event::CleanStarted) => { /* flow.targets() içindekileri temizle */ }
//!     _ => {}
//! }
//! flow.progress = 0.4;              // iş ilerledikçe
//! flow.scan_done(scan_my_disk());   // tarama bitince
//! # }
//! ```

// Eski egui sürümleriyle de derlensin diye eski adlar kullanılıyor.
#![allow(deprecated)]

pub mod about;
mod activity;
mod ask;
mod cards;
mod data;
mod flow;
mod gallery;
mod kit;
mod manager;
mod map;
mod rows;
pub mod settings;
mod sheet;
mod slot;
mod tools;

pub use about::About;
pub use activity::{thousands, Activity, Slice};
pub use ask::{dialog, Answer, Opener, Quitting};
pub use data::{decimal_comma, size_text, Control, Details, Family, Group, Grown, GrownRow, Headline, Item, Node, Room, Section, Shelf};
pub use flow::{Event, Flow, Stage};
pub use gallery::Large;
pub use kit::{backdrop, backdrop_rounded, popover, sidebar, Entry, Row, Sign, Style, Words};
pub use settings::Settings;
pub use slot::{Face, Place, Slot, EDGE, ROUND};
pub use tools::{Carousel, Pick, Slide, Tool, Tools};

/// Sayfaların çizildiği temel ölçü (genişlik, yükseklik).
pub const PAGE: [f32; 2] = [1200.0, 720.0];
/// Sol menünün genişliği.
pub const SIDEBAR: f32 = 251.0;
/// Yalnızca simgeleri kalan sol menünün genişliği.
pub const SLIM: f32 = 80.0;
