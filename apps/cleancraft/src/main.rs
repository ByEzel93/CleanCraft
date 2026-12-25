//! CleanCraft desktop app.
//!
//! `--screenshot <file.png>` scans, saves the window as a PNG and exits.
mod folder;
mod overhang;

use clap::Parser;
use cleancraft_engine::Phase;
use cleancraft_ui_egui::{OVERHANG, Shell, font, i18n};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Parser)]
#[command(name = "cleancraft", version, about = "CleanCraft: see and clear what takes up space on your Mac")]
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
    /// Open on this page, by its place in the sidebar (1 is Smart Care).
    #[arg(long)]
    part: Option<usize>,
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
    overhang: overhang::Overhang,
    screenshot: Option<PathBuf>,
    start_page: bool,
    list_page: Option<usize>,
    /// When the page to be pictured first showed, in egui's seconds.
    since: Option<f64>,
    asked: bool,
    shot: Shot,
}

impl App {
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
        if !self.start_page && self.shell.phase() != Phase::Ready {
            return;
        }
        let now = ctx.input(|i| i.time);
        if let Some(card) = self.list_page.filter(|_| self.since.is_none()) {
            self.shell.show_list(card);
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
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.screenshot.is_none() {
            self.shell.place = overhang::place(frame);
        }
        self.shell.ui(ui);
        if self.shell.asks_for_folder()
            && let Some(folder) = folder::choose(self.shell.folder_question())
        {
            self.shell.choose_folder(folder);
        }
        if self.screenshot.is_none() {
            let face = self.shell.round_button().and_then(|b| b.face().cloned());
            if self.overhang.show(&ctx, frame, face.as_ref(), &font("medium", 17.0))
                && let Some(button) = self.shell.round_button()
            {
                button.press();
                ctx.request_repaint();
            }
        }
        self.take_picture(&ctx);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    i18n::set_language(args.lang.as_deref());
    let own_home = args.home.is_none();
    let home = args.home.or_else(std::env::home_dir).ok_or("no home folder")?.canonicalize()?;
    // A picture shows one window, so there the round button hangs into a clear band under the page.
    let size = [1200.0, if args.screenshot.is_some() { 720.0 + OVERHANG } else { 720.0 }];
    let viewport = egui::ViewportBuilder::default()
        .with_title("CleanCraft")
        // The backdrop runs under the window buttons; there is no separate title bar.
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false)
        // The page rounds the corners itself.
        .with_transparent(true)
        .with_inner_size(size)
        .with_min_inner_size(size)
        .with_active(args.screenshot.is_none());
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if args.screenshot.is_some() {
        // Taking a picture must not pull the person out of what they are doing.
        options.event_loop_builder = Some(Box::new(|builder| {
            use egui_winit::winit::platform::macos::EventLoopBuilderExtMacOS;
            builder.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native(
        "CleanCraft",
        options,
        Box::new(move |cc| {
            let mut shell = Shell::new(&cc.egui_ctx, home);
            if own_home {
                shell.map_the_disk();
            }
            if let Some(part) = args.part.filter(|n| !shell.show_part(*n)) {
                return Err(format!("there is no page {part}").into());
            }
            // A page without a scan is pictured as it is.
            let start_page = args.start_page || (args.screenshot.is_some() && !shell.scan());
            Ok(Box::new(App {
                shell,
                overhang: overhang::Overhang::default(),
                screenshot: args.screenshot,
                start_page,
                list_page: args.list_page,
                since: None,
                asked: false,
                shot: Shot::default(),
            }))
        }),
    )?;
    Ok(())
}
