//! The window with the settings: an ordinary window of macOS that is as high as its open tab. Its title bar is clear,
//! so that the tabs reach to the top.
use cleancraft_ui_egui::Shell;
use egui::{Context, ViewportBuilder, ViewportCommand, ViewportId};
use objc2_app_kit::{NSColor, NSColorSpace};

/// Shows the window while the settings are open. Call it after the page.
pub fn show(ctx: &Context, shell: &mut Shell) {
    if !shell.settings_open() {
        return;
    }
    let id = ViewportId::from_hash_of("settings");
    let (title, size) = shell.settings_window();
    let look = ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(size)
        .with_resizable(false)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false);
    ctx.show_viewport_immediate(id, look, |ui, _| {
        shell.settings_ui(ui);
        if ui.input(|i| i.viewport().close_requested()) {
            shell.close_settings();
        }
    });
    if shell.take_settings_call() {
        ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
    }
}

/// The colour that is set for picked things in macOS.
pub fn accent() -> Option<[f32; 3]> {
    let color = NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    Some([color.redComponent(), color.greenComponent(), color.blueComponent()].map(|c| c as f32))
}
