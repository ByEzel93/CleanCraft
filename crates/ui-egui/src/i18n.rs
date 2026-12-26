//! Interface text goes through [`tr`] with English as the key. Turkish is in
//! `assets/i18n/tr.tsv`, one `English<TAB>Türkçe` pair a line. A missing translation shows in English.
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static TURKISH: AtomicBool = AtomicBool::new(false);

/// Picks the language by code (`tr`, `en-GB`), or the system's when there is none.
pub fn set_language(code: Option<&str>) {
    let code = code.map(str::to_owned).or_else(sys_locale::get_locale).unwrap_or_default();
    let turkish = code.to_ascii_lowercase().starts_with("tr");
    TURKISH.store(turkish, Relaxed);
    buton3d::pages::decimal_comma(turkish);
}

fn catalog() -> &'static HashMap<&'static str, &'static str> {
    static CATALOG: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    CATALOG.get_or_init(|| include_str!("../assets/i18n/tr.tsv").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).collect())
}

pub fn tr(key: &str) -> &str {
    if TURKISH.load(Relaxed) { catalog().get(key).copied().unwrap_or(key) } else { key }
}

/// Translates `key` and puts `values` in place of its `{}` marks, in order.
pub fn fill(key: &str, values: &[&str]) -> String {
    values.iter().fold(tr(key).to_owned(), |text, v| text.replacen("{}", v, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_has_a_translation() {
        let sources = [
            include_str!("about.rs"),
            include_str!("alerts.rs"),
            include_str!("care.rs"),
            include_str!("lib.rs"),
            include_str!("menu.rs"),
            include_str!("pages.rs"),
            include_str!("results.rs"),
            include_str!("settings.rs"),
            include_str!("theme.rs"),
        ];
        let mut keys: Vec<&str> = cleancraft_core::Category::ALL.into_iter().map(|c| c.title()).collect();
        keys.extend(cleancraft_core::protection::Right::ALL.iter().map(|r| r.title()));
        for source in sources {
            for call in ["tr(\"", "fill(\""] {
                keys.extend(source.split(call).skip(1).filter_map(|rest| rest.split('"').next()));
            }
        }
        let missing: Vec<_> = keys.iter().filter(|k| !catalog().contains_key(*k)).collect();
        assert!(keys.len() > 150 && missing.is_empty(), "{} texts, no Turkish for {missing:#?}", keys.len());
        let used: std::collections::HashSet<_> = keys.into_iter().collect();
        // Reasons and errors come from the engine.
        let engine =
            concat!(include_str!("../../engine/src/remove.rs"), include_str!("../../engine/src/commands.rs"), include_str!("../../engine/src/startup.rs"));
        let idle: Vec<_> = catalog().keys().filter(|k| !used.contains(*k) && !engine.contains(*k)).collect();
        assert!(idle.is_empty(), "no longer used: {idle:#?}");
    }
}
