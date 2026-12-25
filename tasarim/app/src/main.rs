//! Vitrin: `buton3d` paketindeki bütün sayfaları ve butonları canlı gösterir.

mod buttons;
mod export;
mod overhang;
mod samples;
mod theme;

use buton3d::pages::{self, Activity, Carousel, Event, Flow, Place, Row, Slot, Stage, Style, Tools};
use buton3d::widgets::{GlassButton, PillButton};
use buton3d::{Icon, Theme};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Rect, Ui, UiBuilder, Widget};
use samples::Target;
use std::path::PathBuf;
use std::sync::Arc;

const W: f32 = 1200.0;
const H: f32 = 720.0;
const TOOLS: usize = 8;
const ACTIVITY: usize = 9;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
    if let Some(dir) = value("--png").map(PathBuf::from) {
        match export::all(&dir) {
            Ok(n) => println!("{n} resim kaydedildi"),
            Err(e) => {
                eprintln!("Kaydedilemedi: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    let shot = value("--screenshot").map(PathBuf::from);
    let page = value("--page").cloned();
    let quiet = shot.is_some();

    let viewport = egui::ViewportBuilder::default()
        .with_title("3D Sayfa Vitrini")
        .with_inner_size([W, H])
        .with_min_inner_size([W, H])
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false)
        // Taşan düğmenin penceresi ancak ana pencere de böyle açılırsa saydam olur.
        .with_transparent(true)
        .with_active(!quiet);
    #[cfg(target_os = "windows")]
    let viewport = if quiet { viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom) } else { viewport };

    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    if quiet {
        options.event_loop_builder = Some(Box::new(|_b| {
            #[cfg(target_os = "macos")]
            {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                _b.with_activate_ignoring_other_apps(false);
            }
        }));
    }
    eframe::run_native(
        "buton-vitrini",
        options,
        Box::new(move |cc| {
            fonts(&cc.egui_ctx);
            let mut app = App::new(shot);
            if let Some(p) = page {
                if !app.jump(&p) {
                    eprintln!("Böyle bir sayfa yok: {p}");
                    std::process::exit(2);
                }
            }
            Ok(Box::new(app))
        }),
    )
}

/// Mac'te sistem yazı tipini dört kalınlıkta kullanır; yoksa egui'ninki kalır.
fn fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let base = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let system = std::fs::read("/System/Library/Fonts/SFNS.ttf").ok();
    // İkinci sayı kalınlık, üçüncüsü harf aralığını belirleyen "okuma boyu";
    // özgün yazıların genişliğine göre seçildi.
    for (name, weight, size) in [("light", 300.0, 17.0), ("regular", 400.0, 18.0), ("medium", 510.0, 24.0), ("semibold", 590.0, 24.0)] {
        let mut chain = base.clone();
        if let Some(bytes) = &system {
            let mut data = FontData::from_owned(bytes.clone());
            data.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", weight), (b"opsz", size)]);
            defs.font_data.insert(name.into(), Arc::new(data));
            chain.insert(0, name.into());
        }
        if name == "regular" {
            defs.families.insert(FontFamily::Proportional, chain.clone());
        }
        defs.families.insert(FontFamily::Name(name.into()), chain);
    }
    ctx.set_fonts(defs);
}

fn style() -> Style {
    let f = |n: &str| FontFamily::Name(n.into());
    Style { light: f("light"), regular: f("regular"), medium: f("medium"), semibold: f("semibold"), ..Style::default() }
}

pub fn font(name: &str, size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(name.into()))
}

pub fn at(ui: &mut Ui, salt: impl std::hash::Hash + std::fmt::Debug, rect: Rect, w: impl Widget) -> egui::Response {
    ui.scope_builder(UiBuilder::new().max_rect(rect).id_salt(salt), |ui| ui.add(w)).inner
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    /// Sol menüdeki sayfalar.
    Menu,
    Mail,
    Browser,
    Buttons,
}

struct App {
    st: Style,
    view: View,
    picked: usize,
    /// Sekiz bölüm ve e-posta aracı.
    flows: Vec<Flow>,
    /// Her bölümün "diskte" kalan örnek verisi; `None` ise baştan gelir.
    left: Vec<Option<(Vec<pages::Group>, Option<pages::Node>)>>,
    tools: Tools,
    targets: Vec<Target>,
    browser: Carousel,
    activity: Activity,
    buttons: buttons::Buttons,
    tips: bool,
    wipe: bool,
    note: Option<(String, f64)>,
    shot: Option<PathBuf>,
    quiet: bool,
    /// Yuvarlak düğmenin yeri ve taşan düğmenin penceresi.
    place: Place,
    overhang: overhang::Overhang,
    frozen: bool,
    frames: u32,
}

impl App {
    fn new(shot: Option<PathBuf>) -> Self {
        let mut flows: Vec<Flow> = samples::sections().into_iter().map(Flow::new).collect();
        flows[0].section.groups = samples::groups(0);
        let (tools, targets) = samples::tools();
        Self {
            st: style(),
            view: View::Menu,
            picked: 0,
            left: flows.iter().map(|_| None).collect(),
            flows,
            tools,
            targets,
            browser: samples::browser(),
            activity: samples::activity(),
            buttons: buttons::Buttons::default(),
            tips: false,
            wipe: false,
            note: None,
            frozen: false,
            quiet: shot.is_some(),
            place: Place::default(),
            overhang: Default::default(),
            shot,
            frames: 0,
        }
    }

    /// `temizlik/sonuc` gibi bir adla doğrudan o ekranı açar (resim almak için).
    fn jump(&mut self, spec: &str) -> bool {
        let (page, state) = spec.split_once('/').unwrap_or((spec, ""));
        const NAMES: [&str; 10] = ["bakim", "temizlik", "koruma", "performans", "uygulamalar", "daginiklik", "harita", "bulut", "araclar", "etkinlik"];
        match page {
            "butonlar" => self.view = View::Buttons,
            "tarayici" => self.view = View::Browser,
            "eposta" => self.view = View::Mail,
            "oneriler" => self.tips = true,
            "ekran" => self.wipe = true,
            _ => match NAMES.iter().position(|n| *n == page) {
                Some(i) => self.picked = i,
                None => return false,
            },
        }
        let i = if self.view == View::Mail { 8 } else { self.picked };
        if state.is_empty() {
            return true;
        }
        if self.view != View::Mail && i >= TOOLS {
            return false;
        }
        self.frozen = true;
        self.flows[i].start_scan();
        self.flows[i].progress = 0.5;
        if state == "tarama" {
            return true;
        }
        self.finish_scan(i);
        let f = &mut self.flows[i];
        match state {
            "sonuc" => {}
            "inceleme" => f.stage = Stage::Review(0),
            "temizleme" => {
                f.stage = Stage::Cleaning;
                f.progress = 0.5;
            }
            "bitis" => f.clean_done(),
            "bos" => f.scan_done(Vec::new()),
            _ => return false,
        }
        true
    }

    fn finish_scan(&mut self, i: usize) {
        let (groups, map) = self.left[i].take().unwrap_or_else(|| (samples::groups(i), (i == 6).then(samples::disk)));
        match map {
            Some(m) => self.flows[i].map_done(m),
            None => self.flows[i].scan_done(groups),
        }
    }

    /// Gerçek iş yerine geçen sayaç: ilerlemeyi yürütür, bitince sonucu verir.
    fn work(&mut self, ui: &Ui) {
        if self.frozen {
            return;
        }
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        for i in 0..self.flows.len() {
            let f = &mut self.flows[i];
            let seconds = match f.stage {
                Stage::Scanning if f.section.summary => 8.0,
                Stage::Scanning => 5.0,
                Stage::Cleaning => 4.0,
                _ => continue,
            };
            ui.ctx().request_repaint();
            f.progress += dt / seconds;
            if f.progress < 1.0 {
                continue;
            }
            if f.stage == Stage::Scanning {
                self.finish_scan(i);
            } else {
                f.clean_done();
                let empty = match &f.section.map {
                    Some(m) => m.children.is_empty(),
                    None => f.section.groups.iter().all(|g| g.items.is_empty()),
                };
                // Boşalan bölüm bir kez "tertemiz" görünür, sonra örnekler geri gelir.
                self.left[i] = Some((f.section.groups.clone(), f.section.map.clone()));
                if empty && f.section.map.is_none() {
                    self.left[i] = Some((Vec::new(), None));
                }
            }
        }
    }

    fn say(&mut self, ui: &Ui, text: impl Into<String>) {
        self.note = Some((text.into(), ui.input(|i| i.time) + 4.0));
    }

    fn open_target(&mut self, t: Target) {
        match t {
            Target::Browser => self.view = View::Browser,
            Target::Wipe => self.wipe = true,
            Target::Section(8) => self.view = View::Mail,
            Target::Section(i) => {
                self.view = View::Menu;
                self.picked = i;
                if !matches!(self.flows[i].stage, Stage::Scanning | Stage::Cleaning) {
                    self.flows[i].start_scan();
                }
            }
        }
    }

    fn pages(&mut self, ui: &mut Ui, area: Rect) {
        let theme = match self.view {
            View::Mail => samples::MAIL,
            View::Browser => Theme::MAGENTA,
            _ if self.picked < TOOLS => self.flows[self.picked].section.theme,
            _ => Theme::PLUM,
        };
        pages::backdrop(ui, area, &theme);
        let st = self.st.clone();

        let mut rows: Vec<(Theme, &str, bool)> = Theme::ALL.iter().map(|t| (*t, t.name, false)).collect();
        rows[TOOLS] = (Theme { icon: Icon::Layers, ..Theme::PLUM }, "Araçlarım", true);
        rows.push((samples::ACTIVITY, samples::ACTIVITY.name, false));
        let shown = if self.view == View::Menu { self.picked } else { TOOLS };
        if let Some(i) = pages::sidebar(ui, area, &st, &rows, shown, 2) {
            if i == ACTIVITY && self.picked != ACTIVITY {
                self.activity.replay();
            }
            self.view = View::Menu;
            self.picked = i;
        }

        match self.view {
            View::Mail => {
                let event = self.flows[8].show(ui, area, &st);
                self.react(ui, 8, event);
                if self.flows[8].stage == Stage::Intro {
                    self.back(ui, area);
                }
            }
            View::Browser => {
                if let Some(done) = self.browser.show(ui, area, &st) {
                    self.view = View::Menu;
                    self.picked = TOOLS;
                    if done {
                        self.say(ui, "Tarayıcı eklentisinin kurulumu burada başlar.");
                    }
                }
            }
            _ if self.picked < TOOLS => {
                let i = self.picked;
                let event = self.flows[i].show(ui, area, &st);
                self.react(ui, i, event);
            }
            _ if self.picked == TOOLS => {
                if let Some(i) = self.tools.show(ui, area, &st) {
                    self.open_target(self.targets[i]);
                }
            }
            _ => {
                if let Some(i) = self.activity.show(ui, area, &st) {
                    // Zaman ve alan bakım sayfasına, diğerleri kendi bölümüne gider.
                    self.picked = [0, 1, 2, 7][i];
                }
            }
        }

        // Sağ üst.
        let pill = PillButton::new("3D Butonlar").font(font("medium", 14.0));
        let pr = Rect::from_min_size(pos2(area.right() - 122.0, area.top() + 8.0), vec2(114.0, 40.0));
        if at(ui, "butonlar", pr, pill).clicked() {
            self.view = View::Buttons;
            self.tips = false;
        }
        let gr = Rect::from_min_size(pos2(area.right() - 172.0, area.top() + 12.0), vec2(32.0, 32.0));
        if at(ui, "zil", gr, GlassButton::new(Icon::Bell, "Öneriler")).clicked() {
            self.tips = !self.tips;
        }
        if self.tips {
            let rows = [
                Row { theme: Theme::GREEN, icon: Icon::Trash, title: "Çöp kutusunu boşalt", note: "Çöpte 608 MB dosya bekliyor." },
                Row { theme: Theme::MAGENTA, icon: Icon::Bug, title: "Zararlı taraması yap", note: "Son taramanın üstünden bir hafta geçti." },
                Row { theme: Theme::BLUE, icon: Icon::Up, title: "3 güncelleme hazır", note: "Uygulamalarını güncel tut." },
            ];
            if let Some(hit) = pages::popover(ui, area, pos2(area.right() - 60.0, area.top() + 54.0), &st, &theme, "Bugünün önerileri", &rows) {
                self.tips = false;
                if let Some(i) = hit {
                    self.view = View::Menu;
                    self.picked = [1, 2, 4][i];
                }
            }
        }
    }

    fn back(&mut self, ui: &mut Ui, area: Rect) {
        let extra = ((area.size() - vec2(W, H)) / 2.0).max(egui::Vec2::ZERO);
        let r = Rect::from_min_size(area.min + extra + vec2(272.0, 18.0), vec2(34.0, 34.0));
        if at(ui, "geri", r, GlassButton::new(Icon::Back, "Araçlara dön")).clicked() {
            self.view = View::Menu;
            self.picked = TOOLS;
        }
    }

    fn react(&mut self, ui: &Ui, i: usize, event: Option<Event>) {
        match event {
            Some(Event::AddAccount) => self.say(ui, "Hesap ekleme penceresi burada açılır."),
            Some(Event::CleanStopped) => {
                let s = &self.flows[i].section;
                self.left[i] = Some((s.groups.clone(), s.map.clone()));
            }
            _ => {}
        }
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = &self.shot else { return };
        ctx.request_repaint();
        self.frames += 1;
        // Açılış hareketleri bitsin diye en az iki saniye de beklenir.
        if self.frames >= 120 && ctx.input(|i| i.time) > 2.0 {
            let path = path.clone();
            self.shot = None;
            ctx.request_screenshot(move |img| {
                let bytes: Vec<u8> = img.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b(), 255]).collect();
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let done = image::save_buffer(&path, &bytes, img.resolution()[0] as u32, img.resolution()[1] as u32, image::ColorType::Rgba8);
                if let Err(e) = &done {
                    eprintln!("Resim kaydedilemedi: {e}");
                }
                std::process::exit(done.is_err() as i32);
            });
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.screenshot(&ctx);
        // Resim alırken ikinci pencere açılmaz; düğme alt kenarda kesik görünür.
        self.place = if self.quiet { Place::Edge } else { self.overhang.place(frame) };
        self.draw(ui);
        if !self.quiet {
            let face = self.slot().and_then(|s| s.face().cloned());
            if self.overhang.show(&ctx, frame, face.as_ref(), font("medium", 17.0)) {
                self.press();
                ctx.request_repaint();
            }
        }
    }
}

impl App {
    /// Şu an görünen sayfanın yuvarlak düğmesi.
    fn slot(&mut self) -> Option<&mut Slot> {
        match self.view {
            _ if self.wipe => None,
            View::Mail => Some(&mut self.flows[8].button),
            View::Browser => Some(&mut self.browser.button),
            View::Menu if self.picked < TOOLS => Some(&mut self.flows[self.picked].button),
            _ => None,
        }
    }

    /// Taşan düğmeye basıldı.
    fn press(&mut self) {
        if self.tips {
            // Açık listenin dışına basmak yalnızca listeyi kapatır.
            self.tips = false;
        } else if let Some(s) = self.slot() {
            s.press();
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        self.work(ui);
        let place = self.place;
        if let Some(s) = self.slot() {
            s.place = place;
        }
        let area = ui.max_rect();
        if self.wipe {
            // Ekran silme modu: kapkara ekran, tıklama ya da Esc ile çıkılır.
            ui.painter().rect_filled(area, 0.0, Color32::BLACK);
            ui.painter().text(area.center(), Align2::CENTER_CENTER, "Ekranını silebilirsin", font("light", 32.0), Color32::from_white_alpha(120));
            ui.painter().text(area.center() + vec2(0.0, 40.0), Align2::CENTER_CENTER, "Çıkmak için tıkla ya da Esc'ye bas", font("regular", 15.0), Color32::from_white_alpha(80));
            let r = ui.interact(area, ui.scope_id().with("silme"), egui::Sense::click());
            if r.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.wipe = false;
            }
            return;
        }
        if self.view == View::Buttons {
            if self.buttons.show(ui) {
                self.view = View::Menu;
            }
        } else {
            self.pages(ui, area);
        }
        if let Some((text, until)) = &self.note {
            let now = ui.input(|i| i.time);
            if now < *until {
                let at = pos2(area.right() - 24.0, area.bottom() - 24.0);
                ui.painter().text(at, Align2::RIGHT_CENTER, text, font("medium", 13.0), Color32::WHITE);
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(until - now));
            } else {
                self.note = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Penceresiz deneme: kareleri çalıştırır, fareyle tıklar.
    struct Robot {
        ctx: egui::Context,
        app: App,
        time: f64,
    }

    impl Robot {
        fn new() -> Self {
            let ctx = egui::Context::default();
            fonts(&ctx);
            let mut r = Self { ctx, app: App::new(None), time: 0.0 };
            r.wait(0.5);
            r
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(W, H))),
                time: Some(self.time),
                predicted_dt: 0.05,
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(input, |ui| app.draw(ui));
            out.textures_delta.clear();
        }

        fn wait(&mut self, seconds: f64) {
            for _ in 0..(seconds / 0.05).ceil() as usize {
                self.frame(Vec::new());
            }
        }

        fn click(&mut self, x: f32, y: f32) {
            let pos = pos2(x, y);
            let press = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            self.frame(vec![egui::Event::PointerMoved(pos)]);
            self.frame(vec![press(true)]);
            self.frame(vec![press(false)]);
            self.wait(0.6);
        }

        fn key(&mut self, key: egui::Key) {
            self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
            self.wait(0.1);
        }

        fn round(&mut self) {
            self.click(725.5, 654.0);
        }

        fn stage(&self) -> Stage {
            self.app.flows[self.app.picked].stage
        }
    }

    #[test]
    fn a_section_runs_from_start_to_finish() {
        for i in [1, 2, 3, 4, 5, 7] {
            let mut r = Robot::new();
            r.click(100.0, 92.0 + i as f32 * 60.0);
            assert_eq!(r.app.picked, i);
            r.round();
            assert_eq!(r.stage(), Stage::Scanning, "bölüm {i}");
            r.wait(6.0);
            assert_eq!(r.stage(), Stage::Results);
            // "Tümünü incele" düğmesi, sonra listenin ana düğmesi.
            r.click(725.5, 157.0);
            assert_eq!(r.stage(), Stage::Review(0));
            r.click(1145.0, 668.0);
            assert_eq!(r.stage(), Stage::Cleaning, "bölüm {i}");
            r.wait(5.0);
            assert_eq!(r.stage(), Stage::Done);
            r.round();
            assert_eq!(r.stage(), Stage::Intro);
        }
    }

    #[test]
    fn the_summary_page_runs_its_cards() {
        let mut r = Robot::new();
        r.round();
        assert_eq!(r.stage(), Stage::Scanning);
        r.wait(9.0);
        assert_eq!(r.stage(), Stage::Results);
        let all = r.app.flows[0].targets().len();
        // İlk kartın onay kutusu kartı dışarıda bırakır.
        r.click(536.0, 170.0);
        assert!(r.app.flows[0].targets().len() < all);
        r.round();
        assert_eq!(r.stage(), Stage::Cleaning);
        r.wait(5.0);
        assert_eq!(r.stage(), Stage::Done);
    }

    /// Düğme ayrı penceredeyken basış sayfaya aynı biçimde ulaşır.
    #[test]
    fn the_overhanging_button_drives_the_page() {
        let mut r = Robot::new();
        r.app.place = Place::Detached;
        r.click(100.0, 152.0);
        let press = |r: &mut Robot| {
            r.app.press();
            r.wait(0.2);
        };
        let face = r.app.slot().unwrap().face().cloned().unwrap();
        assert_eq!(face.center, pos2(725.5, 704.0));
        assert!(face.enabled);
        press(&mut r);
        assert_eq!(r.stage(), Stage::Scanning);
        press(&mut r);
        // Soru açıkken düğme soluktur ve basış bir şey yapmaz.
        assert!(!r.app.slot().unwrap().face().unwrap().enabled);
        press(&mut r);
        r.key(egui::Key::Escape);
        assert_eq!(r.stage(), Stage::Scanning);
        r.wait(6.0);
        assert_eq!(r.stage(), Stage::Results);
        assert!(r.app.slot().unwrap().face().is_none());
        // Açık öneri listesi önce kapanır.
        r.click(100.0, 212.0);
        r.app.tips = true;
        press(&mut r);
        assert!(!r.app.tips && r.stage() == Stage::Intro);
        // Pencerenin içindeki üst yarıya yapılan tıklama da sayılır.
        r.click(725.5, 690.0);
        assert_eq!(r.stage(), Stage::Scanning);
        // Klasör listesi açıkken basmak listeyi kapatır, taramayı başlatmaz.
        r.click(100.0, 392.0);
        r.click(850.0, 535.0);
        press(&mut r);
        assert_eq!(r.stage(), Stage::Intro);
        press(&mut r);
        assert_eq!(r.stage(), Stage::Scanning);
        r.app.wipe = true;
        assert!(r.app.slot().is_none());
    }

    #[test]
    fn the_button_on_the_edge_is_clickable() {
        let mut r = Robot::new();
        r.app.place = Place::Edge;
        r.click(100.0, 152.0);
        r.click(725.5, 654.0);
        assert_eq!(r.stage(), Stage::Intro);
        r.click(725.5, 704.0);
        assert_eq!(r.stage(), Stage::Scanning);
    }

    #[test]
    fn stopping_asks_first() {
        let mut r = Robot::new();
        r.click(100.0, 152.0);
        r.round();
        r.round();
        // Önce vazgeç, sonra gerçekten durdur.
        r.key(egui::Key::Escape);
        assert_eq!(r.stage(), Stage::Scanning);
        r.round();
        r.click(770.0, 411.0);
        assert_eq!(r.stage(), Stage::Intro);
    }

    #[test]
    fn the_map_opens_folders_and_removes_files() {
        let mut r = Robot::new();
        assert!(r.app.jump("harita/sonuc"));
        r.app.frozen = false;
        r.wait(0.5);
        let before = r.app.flows[6].section.map.as_ref().map(|m| m.size());
        // İlk satır (klasör) açılır, içindeki ilk satır işaretlenir.
        r.click(400.0, 147.0);
        r.click(304.0, 147.0);
        r.click(1100.0, 668.0);
        assert_eq!(r.stage(), Stage::Review(0));
        assert_eq!(r.app.flows[6].targets().len(), 1);
        r.click(1145.0, 668.0);
        r.wait(5.0);
        assert_eq!(r.stage(), Stage::Done);
        assert!(r.app.flows[6].section.map.as_ref().map(|m| m.size()) < before);
    }

    #[test]
    fn side_pages_answer() {
        let mut r = Robot::new();
        r.click(100.0, 614.0);
        assert_eq!(r.app.picked, TOOLS);
        // Tarayıcı aracı: dört adım, sonra geri.
        r.click(515.0, 399.0);
        assert!(r.app.view == View::Browser);
        for _ in 0..4 {
            r.round();
        }
        assert!(r.app.view == View::Menu && r.app.picked == TOOLS);
        r.click(822.0, 399.0);
        assert!(r.app.wipe);
        r.key(egui::Key::Escape);
        assert!(!r.app.wipe);
        r.click(1100.0, 399.0);
        assert!(r.app.view == View::Mail);
        r.click(100.0, 674.0);
        assert_eq!(r.app.picked, ACTIVITY);
        r.click(1044.0, 28.0);
        assert!(r.app.tips);
        r.click(1000.0, 200.0);
        assert!(!r.app.tips && r.app.picked == 2);
        r.click(1135.0, 28.0);
        assert!(r.app.view == View::Buttons);
        r.click(289.0, 35.0);
        assert!(r.app.view == View::Menu);
    }

    #[test]
    fn intro_controls_work() {
        use buton3d::pages::Control;
        let mut r = Robot::new();
        r.click(100.0, 392.0);
        r.click(850.0, 535.0);
        // Açılan listenin son satırı.
        r.click(850.0, 480.0);
        assert!(matches!(&r.app.flows[5].section.control, Some(Control::Picker { picked: 2, .. })));
        r.click(100.0, 212.0);
        r.click(780.0, 506.0);
        r.click(394.0, 286.0);
        let Some(Control::Options { rows, .. }) = &r.app.flows[2].section.control else { panic!() };
        assert!(rows[0].2);
    }

    #[test]
    fn every_page_name_opens() {
        for page in ["bakim", "temizlik", "koruma", "performans", "uygulamalar", "daginiklik", "harita", "bulut", "eposta"] {
            for state in ["", "/tarama", "/sonuc", "/inceleme", "/temizleme", "/bitis"] {
                assert!(App::new(None).jump(&format!("{page}{state}")), "{page}{state}");
            }
        }
        for page in ["araclar", "etkinlik", "butonlar", "tarayici", "oneriler", "ekran"] {
            assert!(App::new(None).jump(page), "{page}");
        }
        assert!(!App::new(None).jump("yok"));
        assert!(!App::new(None).jump("araclar/sonuc"));
    }
}
