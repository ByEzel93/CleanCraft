//! Sizes, fonts and the words on the shared controls. Page colours are the design's own sets, `buton3d::Theme`.
use crate::i18n::tr;
use buton3d::pages::{Style, Words};
use egui::{FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

pub const WINDOW_RADIUS: f32 = 26.0;
/// In a picture of the window the round button hangs into a clear band this high; see `Place::Edge`.
pub const OVERHANG: f32 = 40.0;
/// Room for the window buttons, which sit on the backdrop.
pub const TITLE_ROOM: f32 = 46.0;

/// Weight, then optical size, which sets how open the letters stand.
const FACES: [(&str, f32, f32); 4] = [("light", 300.0, 17.0), ("regular", 400.0, 18.0), ("medium", 510.0, 24.0), ("semibold", 590.0, 24.0)];

pub fn font(name: &str, size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(name.into()))
}

/// The Mac's own typeface, read from the system so it is never shipped. `None` off a Mac.
fn system_font() -> Option<&'static [u8]> {
    static FONT: std::sync::OnceLock<Option<&'static [u8]>> = std::sync::OnceLock::new();
    *FONT.get_or_init(|| std::fs::read("/System/Library/Fonts/SFNS.ttf").ok().map(|bytes| &*Box::leak(bytes.into_boxed_slice())))
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fallbacks = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    fonts.font_data.insert("roboto".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Roboto-Regular.ttf"))));
    fonts.font_data.insert("roboto-bold".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Roboto-Bold.ttf"))));
    for (name, weight, optical) in FACES {
        let spare = if weight > 500.0 { "roboto-bold" } else { "roboto" };
        let mut chain = vec![spare.to_owned()];
        if let Some(bytes) = system_font() {
            let coords = egui::epaint::text::VariationCoords::new([(*b"wght", weight), (*b"opsz", optical)]);
            let tweak = egui::FontTweak { coords, ..Default::default() };
            fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes).tweak(tweak)));
            chain.insert(0, name.to_owned());
        }
        chain.extend(fallbacks.iter().cloned());
        if name == "regular" {
            fonts.families.insert(FontFamily::Proportional, chain.clone());
        }
        fonts.families.insert(FontFamily::Name(name.into()), chain);
    }
    ctx.set_fonts(fonts);
    // The design has one look; menus and tips follow it whatever the system uses.
    ctx.set_theme(egui::Theme::Dark);
}

pub fn style() -> Style {
    let family = |name: &str| FontFamily::Name(name.into());
    Style { light: family("light"), regular: family("regular"), medium: family("medium"), semibold: family("semibold"), corner: WINDOW_RADIUS, words: words() }
}

fn words() -> Words {
    Words {
        scan: tr("Scan"),
        stop: tr("Stop"),
        run: tr("Run"),
        start_over: tr("Start Over"),
        back: tr("Back"),
        review: tr("Review"),
        review_remove: tr("Review and Remove"),
        done: tr("Done"),
        review_rest: tr("Review the Rest"),
        show_log: tr("Show Log"),
        hide_log: tr("Hide Log"),
        put_back: tr("Put Back"),
        search: tr("Search…"),
        smart: tr("Smartly"),
        all: tr("All"),
        none: tr("None"),
        by_size: tr("Size"),
        by_name: tr("Name"),
        selected: tr("Selected"),
        nothing: tr("Nothing matches your search"),
        waiting: tr("waiting…"),
        scanning: tr("scanning…"),
        running: tr("working…"),
        skipped: tr("skipped"),
        finished: tr("finished"),
        partly: tr("finished, {} failed"),
        failed: tr("failed"),
        other_items: tr("Other items"),
        system_item: tr("This has to stay: macOS or an app needs it, or it is locked."),
        open_it: tr("This folder stays. Open it to pick what is inside."),
        used: tr("used"),
        new: tr("New"),
        cancel: tr("Cancel"),
        keep_going: tr("Keep Going"),
        stop_scan: [tr("Stop before the scan is finished?"), tr("The results so far won't be kept.")],
        stop_clean: [tr("Stop the running work?"), tr("Some items will stay where they are.")],
        reset: [tr("Clear the results and start over?"), tr("The current scan results aren't saved.")],
        no_tools: tr("No tool matches your search. Try another word."),
        tools_found: tr("{} tools found"),
        favourites: tr("Favourites"),
        other_tools: tr("Other Tools"),
        star: tr("Add to favourites"),
        unstar: tr("Remove from favourites"),
        soon: tr("Soon"),
        reveal: tr("Show in Finder"),
        open: tr("Open"),
        look: tr("Quick Look"),
        ignore: tr("Ignore"),
        pick: tr("Select"),
        unpick: tr("Deselect"),
        by_date: tr("Date"),
        everything: tr("Everything"),
        sort_by: tr("Sort by:"),
        select_by: tr("Select:"),
        show_by: tr("Show:"),
        own_choice: tr("By Hand"),
        unpicked: tr("found, none selected"),
        picked: tr("{} selected"),
        none_picked: tr("Nothing selected"),
        items: tr("items"),
        forward: tr("Forward"),
        in_order: [tr("There is nothing to clean or fix here."), tr("Everything is in order.")],
        info: tr("Get Info"),
        inside: tr("Look inside"),
        apps_open: tr("These apps are open. Quit them to clean and update them too. Updated ones open again:"),
        quit: tr("Quit"),
        quit_all: tr("Quit All"),
        quitting: tr("quitting…"),
        stays_open: tr("Still open"),
    }
}
