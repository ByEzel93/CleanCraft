//! CleanCraft desktop app.
//!
//! `--screenshot <file.png>` scans, saves the window as a PNG and exits.
// No black window beside the one of the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod fit;
/// What the window does with the system it runs on.
#[cfg_attr(target_os = "macos", path = "mac/mod.rs")]
#[cfg_attr(not(target_os = "macos"), path = "plain.rs")]
mod own;
mod preferences;

use clap::Parser;
use cleancraft_engine::{Alert, Prefs, open_after, real_path, watch};
use cleancraft_ui_egui::menu::Choice;
use cleancraft_ui_egui::{Shell, font, i18n};
use own::{bar, folder, keys, look, menu, notify, overhang, shade};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

#[derive(Parser)]
#[command(name = "cleancraft", version, about = "CleanCraft: see and clear what takes up space on your computer")]
struct Args {
    /// Scan, save a picture of the window to this PNG, then exit.
    #[arg(long)]
    screenshot: Option<PathBuf>,
    /// Take the picture before scanning.
    #[arg(long, requires = "screenshot")]
    start_page: bool,
    /// Take the picture of a card's list: of the first card, the second and so on, or of the one with the biggest files.
    #[arg(long, value_name = "CARD", num_args = 0..=1, default_missing_value = "0", requires = "screenshot", conflicts_with = "start_page")]
    list_page: Option<usize>,
    /// With --screenshot: the page while it scans, and Smart Care at the card with this number.
    #[arg(long, value_name = "CARD", requires = "screenshot", conflicts_with_all = ["start_page", "list_page"])]
    scan_page: Option<usize>,
    /// With --screenshot: where the mouse is, in points from the left and from the top.
    #[arg(long, value_names = ["X", "Y"], num_args = 2, requires = "screenshot")]
    pointer: Vec<f32>,
    /// Open on this page, by its place in the sidebar (1 is Smart Care).
    #[arg(long)]
    part: Option<usize>,
    /// Open the settings, at the tab with this number.
    #[arg(long, value_name = "TAB", num_args = 0..=1, default_missing_value = "1", conflicts_with_all = ["start_page", "list_page", "scan_page", "background"])]
    settings: Option<usize>,
    /// Open the window that says what CleanCraft is.
    #[arg(long, conflicts_with_all = ["start_page", "list_page", "scan_page", "background", "settings"])]
    about: bool,
    /// Start without a window, in the menu bar.
    #[arg(long, conflicts_with = "screenshot")]
    background: bool,
    /// Interface language for this run (`en`, `tr`).
    #[arg(long)]
    lang: Option<String>,
    /// Look in this folder instead of your home folder.
    #[arg(long)]
    home: Option<PathBuf>,
}

type Shot = Arc<Mutex<Option<Arc<egui::ColorImage>>>>;

struct App {
    shell: Shell,
    home: PathBuf,
    bar: Option<bar::Bar>,
    menu: Option<menu::MenuBar>,
    /// Somebody chose to quit in the menu, so closing the window ends CleanCraft.
    quitting: bool,
    /// Started without a window, which has to be hidden first.
    unseen: bool,
    /// What the Mac wants to be told, while there is a menu in the menu bar.
    alerts: Option<Receiver<Alert>>,
    notices: Option<notify::Notices>,
    /// The notifications that somebody may still answer.
    told: HashMap<usize, Option<Alert>>,
    overhang: overhang::Overhang,
    keys: keys::Keys,
    fit: fit::Fit,
    shade: shade::Shade,
    screenshot: Option<PathBuf>,
    start_page: bool,
    list_page: Option<usize>,
    scan_page: Option<usize>,
    /// Where the mouse is in the picture, and whether the page knows.
    pointer: Option<egui::Pos2>,
    pointed: bool,
    /// When the page to be pictured first showed, in egui's seconds.
    since: Option<f64>,
    asked: bool,
    shot: Shot,
}

impl App {
    /// Does what was chosen in a menu, and shows the window for it.
    fn follow(&mut self, choice: Choice) {
        self.shell.choose(choice);
        if !matches!(choice, Choice::Trash | Choice::Visit(_)) {
            menu::show();
        }
    }

    /// Keeps the menus beside the Apple logo in the language of the page, and does what was chosen there.
    fn tend_bar(&mut self) {
        let Some(bar) = &mut self.bar else { return };
        // A cloth on the keys must not quit CleanCraft or open anything.
        bar.show(if self.shell.is_wiping() { Vec::new() } else { cleancraft_ui_egui::menu::bar() });
        if let Some(choice) = bar.take() {
            self.follow(choice);
        }
    }

    /// Keeps the menu in the menu bar as the settings want it, and does what was chosen there.
    fn tend_menu(&mut self, ctx: &egui::Context) {
        if self.quitting {
            return;
        }
        menu::tend_dock(self.shell.wants_dock() || !self.shell.wants_menu());
        if self.shell.wants_menu() != self.menu.is_some() {
            self.menu = if self.menu.is_some() { None } else { menu::MenuBar::new(self.home.clone(), ctx.clone()) };
            let waker = ctx.clone();
            // The watch ends with its receiver.
            self.alerts = self.menu.is_some().then(|| watch(self.home.clone(), move || waker.request_repaint()));
            self.notices = self.menu.is_some().then(|| notify::Notices::new(ctx.clone())).flatten();
        }
        let Some(bar) = &self.menu else { return };
        bar.offer(self.shell.newer());
        if let Some(speed) = bar.take_speed() {
            self.shell.say_speed(speed);
        }
        match bar.take() {
            Some(Choice::Quit) => {
                self.quitting = true;
                return ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Some(choice) => self.follow(choice),
            None => {}
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            menu::hide();
            // The Dock is looked after once macOS has hidden the app.
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// Says what the Mac wants to be told, and does something about it when somebody answers.
    fn pass_on_news(&mut self, ctx: &egui::Context) {
        let alerts: Vec<Alert> = self.alerts.iter().flat_map(Receiver::try_iter).collect();
        let away = ctx.input(|i| i.viewport().focused == Some(false) || i.viewport().visible() == Some(false));
        let ended = self.shell.take_news().filter(|_| away);
        if let Some(notices) = &mut self.notices {
            for alert in alerts {
                self.told.insert(notices.show(&Shell::words(&alert)), Some(alert));
            }
            if let Some(words) = ended {
                self.told.insert(notices.show(&words), None);
            }
            if let Some(alert) = notices.take_answer().and_then(|n| self.told.remove(&n)) {
                if let Some(alert) = alert {
                    self.shell.follow(&alert);
                }
                menu::show();
            }
        } else {
            alerts.iter().for_each(|a| self.shell.tell(a));
        }
    }

    /// Ends CleanCraft when a newer one lies in its place, which then opens.
    fn make_room(&mut self, ctx: &egui::Context) {
        if let Some(app) = self.shell.successor().filter(|_| !self.quitting) {
            if let Err(e) = open_after(app) {
                eprintln!("Couldn't open {}: {e}", app.display());
            }
            self.quitting = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn take_picture(&mut self, ctx: &egui::Context) {
        let Some(path) = &self.screenshot else { return };
        ctx.request_repaint();
        if let Some(picture) = self.shot.lock().ok().and_then(|mut s| s.take()) {
            let [w, h] = picture.resolution();
            let bytes = picture.pixels().iter().flat_map(|p| p.to_array()).collect();
            match image::RgbaImage::from_raw(w as u32, h as u32, bytes).map(|i| i.save(path)) {
                Some(Ok(())) => {}
                Some(Err(e)) => eprintln!("Couldn't save {}: {e}", path.display()),
                None => eprintln!("The picture had an unexpected size."),
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if !self.start_page && !self.shell.has_results() {
            return;
        }
        let now = ctx.input(|i| i.time);
        if let Some(card) = self.list_page.filter(|_| self.since.is_none()) {
            self.shell.show_list(card);
        }
        if let Some(card) = self.scan_page.filter(|_| self.since.is_none()) {
            self.shell.show_scan(card);
        }
        // Long enough for the page to settle, however fast frames are drawn.
        if now - *self.since.get_or_insert(now) > 2.0 && !self.asked {
            self.asked = true;
            let (slot, waker) = (Arc::clone(&self.shot), ctx.clone());
            ctx.request_screenshot(move |picture| {
                if let Ok(mut s) = slot.lock() {
                    *s = Some(picture);
                }
                waker.request_repaint();
            });
        }
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        // Only once the page has settled, so that it rests there.
        if let (Some(at), Some(_)) = (self.pointer, self.since) {
            input.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerGone));
            if !std::mem::replace(&mut self.pointed, true) {
                input.events.push(egui::Event::PointerMoved(at));
            }
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    /// Runs while the window is hidden, too.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.fit.keep(ctx);
        if self.screenshot.is_none() {
            self.shell.follow_work();
            self.make_room(ctx);
            if std::mem::take(&mut self.unseen) {
                // The window waits behind the hidden app, so that a click on the Dock shows it.
                menu::hide();
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
            self.tend_bar();
            self.tend_menu(ctx);
            self.pass_on_news(ctx);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.screenshot.is_some() && (self.shell.settings_open() || self.shell.about_open()) {
            // The picture shows the small window in place of the page.
            let size = if self.shell.about_open() { self.shell.about_window().1 } else { self.shell.settings_window().1 };
            if ui.max_rect().size() != size {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            }
            if self.shell.about_open() {
                self.shell.about_ui(ui)
            } else {
                self.shell.settings_ui(ui)
            }
            return self.take_picture(&ctx);
        }
        if self.screenshot.is_none() || overhang::BAND <= 0.0 {
            self.shell.place = overhang::place(frame);
        }
        self.shell.ui(ui);
        self.keys.lock(self.shell.is_wiping());
        if self.screenshot.is_none() {
            self.shade.draw(self.shell.is_wiping());
        }
        if self.shell.asks_for_folder()
            && let Some(folder) = folder::choose(self.shell.folder_question(), false)
        {
            self.shell.choose_folder(folder);
        }
        if let Some(words) = self.shell.asks_what_to_leave_out() {
            self.shell.leave_out(folder::choose(words, true));
        }
        if let Some(file) = self.shell.take_preview() {
            look::preview(&file);
        }
        if self.shell.take_chime() && self.screenshot.is_none() {
            look::chime();
        }
        if self.screenshot.is_none() {
            let face = self.shell.round_button().and_then(|b| b.face().cloned());
            if self.overhang.show(&ctx, frame, face.as_ref(), &font("medium", 17.0))
                && let Some(button) = self.shell.round_button()
            {
                button.press();
                ctx.request_repaint();
            }
            preferences::show(&ctx, &mut self.shell);
        }
        self.take_picture(&ctx);
    }
}

/// An empty icon leaves the one of the bundle in the Dock. Without it eframe puts its own there.
#[cfg(target_os = "macos")]
fn icon() -> egui::IconData {
    egui::IconData::default()
}

#[cfg(not(target_os = "macos"))]
fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../../../crates/ui-egui/assets/icon.png")).unwrap_or_default()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let own_home = args.home.is_none();
    let home = real_path(&args.home.or_else(std::env::home_dir).ok_or("no home folder")?)?;
    i18n::set_language(args.lang.as_deref().or_else(|| Prefs::load(&home).language.code()));
    // A picture shows one window, so on a Mac the round button hangs into a clear band under the page there.
    let small = args.about || args.settings.is_some();
    let size = match (&args.screenshot, small) {
        (Some(_), true) => [400.0; 2],
        (Some(_), false) => [1200.0, 720.0 + overhang::BAND],
        (None, _) => [1200.0, 720.0],
    };
    let viewport = egui::ViewportBuilder::default()
        .with_title("CleanCraft")
        .with_icon(icon())
        // Linux finds the icon and the name for the task bar by it.
        .with_app_id("io.github.byezel93.cleancraft")
        // The backdrop runs under the window buttons; there is no separate title bar.
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false)
        // On a Mac the page rounds the corners itself.
        .with_transparent(cfg!(target_os = "macos"))
        .with_inner_size(size)
        .with_min_inner_size(size)
        .with_visible(!args.background)
        .with_active(own_home && args.screenshot.is_none() && !args.background);
    // Trying it out or taking a picture must not pull the person out of what they are doing.
    let quiet = !own_home || args.screenshot.is_some() || args.background;
    let options = eframe::NativeOptions { viewport, event_loop_builder: quiet.then(look::stay_behind).flatten(), ..Default::default() };
    eframe::run_native(
        "CleanCraft",
        options,
        Box::new(move |cc| {
            let mut shell = Shell::new(&cc.egui_ctx, home.clone());
            shell.set_calm(look::wants_calm());
            if own_home {
                shell.map_the_disk();
            }
            if let Some(part) = args.part.filter(|n| !shell.show_part(*n)) {
                return Err(format!("there is no page {part}").into());
            }
            if let Some(accent) = look::accent() {
                shell.set_accent(accent);
            }
            if let Some(tab) = args.settings.filter(|n| !shell.show_settings_tab(*n)) {
                return Err(format!("the settings have no tab {tab}").into());
            }
            if args.about {
                shell.choose(Choice::About);
            }
            // The small windows and a page without a scan are pictured as they are.
            let start_page = args.start_page || small || (args.screenshot.is_some() && !shell.scan());
            Ok(Box::new(App {
                shell,
                home,
                bar: bar::Bar::new(cc.egui_ctx.clone()),
                menu: None,
                quitting: false,
                unseen: args.background,
                alerts: None,
                notices: None,
                told: HashMap::new(),
                overhang: overhang::Overhang::default(),
                keys: keys::Keys::default(),
                fit: fit::Fit::new(size.into()),
                shade: shade::Shade::default(),
                screenshot: args.screenshot,
                start_page,
                list_page: args.list_page,
                scan_page: args.scan_page,
                pointer: args.pointer.first_chunk().map(|at: &[f32; 2]| (*at).into()),
                pointed: false,
                since: None,
                asked: false,
                shot: Shot::default(),
            }))
        }),
    )?;
    Ok(())
}
