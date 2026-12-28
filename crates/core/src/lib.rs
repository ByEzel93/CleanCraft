//! L0: what CleanCraft looks for and how it is described. No I/O.
pub mod alerts;
pub mod apps;
pub mod clutter;
pub mod drives;
pub mod host;
pub mod logins;
pub mod map;
pub mod notes;
pub mod origin;
pub mod programs;
pub mod projects;
pub mod protection;
pub mod recycled;
mod rules;
pub mod servers;
pub mod startup;
pub mod tabs;
pub mod thin;
pub mod versions;

pub use rules::{Base, CHROMIUM_CACHES, Category, Pick, Rule, Safety, is_apple, is_kept_cache, is_looked_for, is_setup, rules};

/// A size the way Finder writes it: decimal units, one digit after the point.
pub fn human_size(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = "B";
    for next in ["KB", "MB", "GB", "TB"] {
        if value < 1000.0 {
            break;
        }
        value /= 1000.0;
        unit = next;
    }
    if unit == "B" { format!("{bytes} B") } else { format!("{value:.1} {unit}") }
}
