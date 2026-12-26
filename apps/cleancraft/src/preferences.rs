//! The small windows: the settings, as high as their open tab, and the one that says what CleanCraft is. Both are
//! ordinary windows of macOS. Their title bar is clear, so that what they show reaches to the top.
use cleancraft_ui_egui::Shell;
use egui::{Context, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
use objc2_app_kit::{NSColor, NSColorSpace};

/// Shows a window for as long as this is called with every frame. Returns whether somebody closes it.
fn window(ctx: &Context, name: &str, title: &str, size: Vec2, mut draw: impl FnMut(&mut Ui)) -> bool {
    let look = ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(size)
        .with_resizable(false)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false);
    ctx.show_viewport_immediate(ViewportId::from_hash_of(name), look, |ui, _| {
        draw(ui);
        ui.input(|i| i.viewport().close_requested())
    })
}

fn to_front(ctx: &Context, name: &str) {
    ctx.send_viewport_cmd_to(ViewportId::from_hash_of(name), ViewportCommand::Focus);
}

/// Shows the windows that are open. Call it after the page.
pub fn show(ctx: &Context, shell: &mut Shell) {
    if shell.settings_open() {
        let (title, size) = shell.settings_window();
        if window(ctx, "settings", &title, size, |ui| shell.settings_ui(ui)) {
            shell.close_settings();
        }
        if shell.take_settings_call() {
            to_front(ctx, "settings");
        }
    }
    if shell.about_open() {
        let (title, size) = shell.about_window();
        if window(ctx, "about", title, size, |ui| shell.about_ui(ui)) {
            shell.close_about();
        }
        if shell.take_about_call() {
            to_front(ctx, "about");
        }
    }
}

/// The colour that is set for picked things in macOS.
pub fn accent() -> Option<[f32; 3]> {
    let color = NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    Some([color.redComponent(), color.greenComponent(), color.blueComponent()].map(|c| c as f32))
}
