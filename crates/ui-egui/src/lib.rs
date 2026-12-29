//! L2: the egui shell. Pages come from the design crate, `buton3d`; this layer feeds them what the
//! session found and turns what the person does into commands. It never changes the session directly.
mod about;
mod alerts;
mod care;
mod crowd;
pub mod i18n;
mod large;
mod local;
pub mod menu;
mod pages;
mod results;
mod settings;
mod theme;

use crate::crowd::Crowd;
use crate::i18n::{fill, tr};
use crate::pages::{Goal, MAC, Page};
pub use crate::theme::{OVERHANG, font};
use buton3d::pages::settings::Change;
use buton3d::pages::{Activity, Answer, Carousel, Control, Event, Flow, Pick, Place, Row, Settings, Sign, Slot, Stage, Style, Tools, size_text};
use buton3d::widgets::GlassButton;
use buton3d::{Icon, Theme};
use cleancraft_core::Category;
use cleancraft_core::alerts::Topic;
use cleancraft_core::startup::Task;
use cleancraft_engine::{
    Access, Alert, Care, Command, Face, Favour, ICON_SIDE, Mark, Motion, OpenApp, Part, Phase, Picture, Renewal, Session, Shelf, Speed, Work,
};
use egui::load::SizedTexture;
use egui::{Align2, Color32, Rect, Sense, TextureHandle, Ui, UiBuilder, ViewportCommand, pos2, vec2};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Work a page asked for.
enum Job {
    Scan(Part),
    Work(Page, Step),
    /// Undo the cleanup of this time.
    Back(u64),
}

/// A page's work is done in the order of its cards, so files and other things may take turns.
enum Step {
    /// Move these to the Trash, and run these tasks with the same password.
    Clean(Vec<PathBuf>, Vec<Task>),
    Tune(Vec<Work>),
}

#[derive(Clone, Copy)]
enum Running {
    Scan(Part),
    /// A step of a page's work, and how many rows it covers.
    Clean(Page, usize),
    Tune(Page, usize),
    Back,
}

impl Running {
    /// The page whose work it is.
    fn page(self) -> Option<Page> {
        match self {
            Self::Scan(_) | Self::Back => None,
            Self::Clean(page, _) | Self::Tune(page, _) => Some(page),
        }
    }
}

/// How Smart Care's scan is shown: one card after the other. Quick parts stay for a moment, so that a person sees them.
struct Pace {
    turn: usize,
    since: Instant,
}

/// The shortest time a card stays large. Tests don't wait.
const HOLD: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 700 });

impl Pace {
    /// Goes on towards the card the scan is really at. `skips` says which ones are left out.
    fn follow(&mut self, real: usize, hold: Duration, now: Instant, skips: impl Fn(usize) -> bool) {
        while self.turn < real && (skips(self.turn) || now.saturating_duration_since(self.since) >= hold) {
            if !skips(self.turn) {
                self.since = now;
            }
            self.turn += 1;
        }
    }
}

/// How far each card of a page has come with its work. Files and tasks of several cards may take turns.
#[derive(Default)]
struct Cards {
    /// The cards that wait for this.
    of: HashMap<Mark, Vec<usize>>,
    /// How much of each card is over, and how much there is.
    counts: BTreeMap<usize, (usize, usize)>,
    /// How much of a card didn't work.
    missed: BTreeMap<usize, usize>,
    /// How much of what the running step said was heard.
    heard: usize,
    now: Option<usize>,
}

impl Cards {
    fn new(rows: impl Iterator<Item = (usize, Mark)>) -> Self {
        let mut cards = Self::default();
        for (card, mark) in rows {
            cards.of.entry(mark).or_default().push(card);
            cards.counts.entry(card).or_default().1 += 1;
        }
        cards
    }

    fn hear(&mut self, ended: &[(Mark, bool)], current: Option<&Mark>) {
        // What is over can be the last thing that was begun.
        self.now = current.and_then(|m| self.of.get(m)).and_then(|c| c.first()).copied().or(self.now);
        self.heard += ended.len();
        // Said again by a later step, it doesn't count again.
        for (mark, well) in ended {
            for card in self.of.remove(mark).into_iter().flatten() {
                self.counts.entry(card).or_default().0 += 1;
                if !well {
                    *self.missed.entry(card).or_default() += 1;
                }
            }
        }
    }

    /// The part of each card that is over, and the card to look at.
    fn shares(&self) -> (Vec<(usize, f32)>, usize) {
        let shares: Vec<_> = self.counts.iter().map(|(card, (over, all))| (*card, *over as f32 / (*all).max(1) as f32)).collect();
        let open = shares.iter().find(|s| s.1 < 1.0).or(shares.last()).map_or(0, |s| s.0);
        (shares, self.now.unwrap_or(open))
    }
}

/// What the finished steps of a page's work did.
#[derive(Default)]
struct Tally {
    cards: Cards,
    rows: usize,
    /// Tags of rows that are done, and why others aren't.
    gone: HashSet<usize>,
    why: HashMap<usize, String>,
    /// What was cleaned, and how many files stayed.
    bytes: u64,
    /// How much of it was deleted for good.
    erased: u64,
    stayed: usize,
    /// Tasks that didn't finish.
    undone: usize,
}

/// A row that was just hidden, and how the lists looked before.
struct Hidden {
    shelf: Shelf,
    path: PathBuf,
    /// The page, the card and its rows.
    lists: Vec<(Page, usize, Vec<buton3d::pages::Item>)>,
}

/// What a suggestion under the bell does.
#[derive(Clone, Copy)]
enum Tip {
    DiskAccess,
    OpenTrash,
    /// Let this app remove others.
    AppManagement,
    /// Let it look at the pictures in Photos.
    Photos,
    Cleanup,
    /// Put the new version of CleanCraft in place.
    Renew,
    /// Show how that goes.
    Settings,
    Nothing,
}

/// Small pictures on the graphics card, each once. They go when their scan is replaced.
#[derive(Default)]
struct Pictures(HashMap<usize, TextureHandle>);

impl Pictures {
    fn show(&mut self, ctx: &egui::Context, picture: &Arc<Picture>) -> SizedTexture {
        let handle = self.0.entry(Arc::as_ptr(picture) as usize).or_insert_with(|| {
            let image = egui::ColorImage::from_rgb([picture.width, picture.height], &picture.rgb);
            ctx.load_texture("picture", image, egui::TextureOptions::LINEAR)
        });
        SizedTexture::from_handle(handle)
    }
}

/// The icons of files and apps on the graphics card. Things that look the same share one.
#[derive(Default)]
struct Icons {
    faces: HashMap<PathBuf, Option<Face>>,
    /// By how they look and how many points wide they are.
    drawn: HashMap<(Face, usize), Option<TextureHandle>>,
}

impl Icons {
    /// The icon of a file, if it has one, `side` points wide, and whether it took work to get it.
    fn of(&mut self, ctx: &egui::Context, path: &Path, side: usize) -> (Option<SizedTexture>, bool) {
        let mut fresh = false;
        let face = self.faces.entry(path.to_path_buf()).or_insert_with(|| {
            fresh = true;
            Face::of(path)
        });
        let Some(face) = face else { return (None, fresh) };
        let handle = self.drawn.entry((face.clone(), side)).or_insert_with(|| {
            fresh = true;
            let image = egui::ColorImage::from_rgba_premultiplied([side, side], &face.draw(path, side)?);
            Some(ctx.load_texture("icon", image, egui::TextureOptions::LINEAR))
        });
        (handle.as_ref().map(SizedTexture::from_handle), fresh)
    }
}

pub struct Shell {
    ctx: egui::Context,
    session: Session,
    style: Style,
    /// Where the round button goes. At the `Edge` it hangs into a clear band, `OVERHANG` high, under the page.
    pub place: Place,
    page: Page,
    flows: Vec<(Page, Flow)>,
    tools: Tools,
    /// The name and the goal of each tool.
    goals: Vec<(&'static str, Goal)>,
    /// The list to open when the page's scan is finished.
    wanted: Option<(Page, &'static str)>,
    browser: Carousel,
    /// Somebody went through the browser's tour.
    toured: bool,
    activity: Activity,
    /// The paths of each part's last scan; a row's tag is its place here. The Disk Map knows its own.
    paths: HashMap<Part, Vec<PathBuf>>,
    /// What the rows of the Performance page do, by tag.
    works: Vec<Work>,
    /// The rows of the Applications page that are updates to install.
    installs: HashMap<Part, HashSet<usize>>,
    /// The rows of the Applications page that stand for programs, with their keys.
    removals: HashMap<usize, String>,
    /// How many items each part's last scan found, and how many paths it gave out. The tags of its updates come after
    /// two rounds of the items, those of what lies in opened folders after all others.
    counts: HashMap<Part, (usize, usize)>,
    /// The rows of opened folders as they were.
    folded: HashMap<(Part, usize), buton3d::pages::Item>,
    /// The same for the rows of the Protection page that aren't files, and the app to show for each.
    guards: Vec<(Work, PathBuf)>,
    /// The folders the Disk Map can start from, as its picker lists them, and the chosen one.
    tops: Vec<PathBuf>,
    top: usize,
    /// The person wants to choose another folder.
    asking: bool,
    /// What the Disk Map last sent to the Trash, by tag.
    leaving: Vec<(usize, PathBuf)>,
    /// The small pictures in My Clutter's rows.
    pictures: Pictures,
    icons: Icons,
    larges: large::Larges,
    /// Who keeps things open while the question before a cleanup is shown.
    crowd: Option<Crowd>,
    /// Starts one by one, as soon as the session is free.
    waiting: VecDeque<Job>,
    running: Option<Running>,
    /// While Smart Care's scan is shown. Gone when somebody stops it.
    pace: Option<Pace>,
    tally: Tally,
    tips: bool,
    /// The black screen is on; holds whether the window was full screen before.
    wipe: Option<Wipe>,
    /// A short message, and when it goes away once it has been drawn.
    note: Option<(String, Option<f64>)>,
    /// What the message is about, when it can be taken back.
    hidden: Option<Hidden>,
    /// The time of the cleanup about which the question is open whether to undo it.
    returning: Option<u64>,
    about: about::Window,
    /// The settings have a window of their own.
    settings: Settings,
    settings_open: bool,
    /// Somebody asked for that window while it was open, so it comes to the front.
    settings_called: bool,
    /// What the controls of the settings do, and when they were last read, in egui's seconds.
    deeds: Vec<settings::Deed>,
    settings_read: f64,
    /// The list somebody wants to add something to that scans never show.
    leaving_out: Option<Shelf>,
    /// macOS is set to move less.
    calm: bool,
    /// A file to show with Quick Look.
    preview: Option<PathBuf>,
    /// Something is finished that is worth a sound.
    chime: bool,
    /// What to tell somebody who doesn't see the window.
    news: Option<String>,
    /// What a speed test said, until it is passed on.
    speed: Option<String>,
    /// When a newer CleanCraft was last looked for by itself, in seconds since 1970.
    looked: Option<u64>,
    /// The newer version somebody has heard about, and whether that still has to be passed on.
    newer: Option<(String, bool)>,
}

/// Whether somebody closes a small window with the keyboard.
fn wants_to_close(i: &mut egui::InputState) -> bool {
    i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) || i.consume_key(egui::Modifiers::COMMAND, egui::Key::W)
}

impl Shell {
    pub fn new(ctx: &egui::Context, home: PathBuf) -> Self {
        theme::apply(ctx);
        let waker = ctx.clone();
        let session = Session::new(home, move || waker.request_repaint());
        let mut flows: Vec<_> = Page::FLOWS.into_iter().map(|p| (p, Flow::new(pages::section(p, session.look())))).collect();
        for (page, flow) in &mut flows {
            flow.button.band = OVERHANG;
            if *page == Page::SmartCare {
                flow.section.groups = care::summary(session.report(Part::Care), session.home(), 0, session.prefs());
            }
        }
        let mut browser = pages::browser();
        browser.button.band = OVERHANG;
        let (tools, goals) = pages::tools(&session.prefs().stars);
        let home = session.home();
        let tops = vec![cleancraft_engine::main_disk(home), home.to_path_buf()];
        let mut shell = Self {
            ctx: ctx.clone(),
            session,
            style: theme::style(),
            place: Place::Edge,
            page: Page::first(),
            flows,
            tools,
            goals,
            wanted: None,
            browser,
            toured: false,
            activity: pages::activity(),
            paths: HashMap::new(),
            works: Vec::new(),
            installs: HashMap::new(),
            removals: HashMap::new(),
            counts: HashMap::new(),
            folded: HashMap::new(),
            guards: Vec::new(),
            tops,
            top: 0,
            asking: false,
            leaving: Vec::new(),
            pictures: Pictures::default(),
            icons: Icons::default(),
            larges: large::Larges::default(),
            crowd: None,
            waiting: VecDeque::new(),
            running: None,
            pace: None,
            tally: Tally::default(),
            tips: false,
            wipe: None,
            note: None,
            hidden: None,
            returning: None,
            about: about::Window::default(),
            settings: settings::window(),
            settings_open: false,
            settings_called: false,
            deeds: Vec::new(),
            settings_read: 0.0,
            leaving_out: None,
            calm: false,
            preview: None,
            chime: false,
            news: None,
            speed: None,
            looked: None,
            newer: None,
        };
        shell.count_activity();
        shell.start_map_at(1);
        shell.find_drives();
        shell.move_less();
        shell
    }

    /// Tells whether macOS is set to move less.
    pub fn set_calm(&mut self, calm: bool) {
        self.calm = calm;
        self.move_less();
    }

    fn move_less(&self) {
        buton3d::widgets::still(match self.session.prefs().motion {
            Motion::System => self.calm,
            Motion::On => false,
            Motion::Off => true,
        });
    }

    /// The file to show with Quick Look now, if there is one.
    pub fn take_preview(&mut self) -> Option<PathBuf> {
        self.preview.take()
    }

    /// What ended since the last call, for somebody who doesn't see the window: a title and a line.
    pub fn take_news(&mut self) -> Option<[String; 2]> {
        // Somebody waits for this one, so it comes even when others are switched off.
        if let Some(speed) = self.speed.take() {
            return Some([tr("The speed test is finished").to_owned(), speed]);
        }
        if let Some((version, news @ true)) = &mut self.newer {
            *news = false;
            return Some([fill("CleanCraft {} is here", &[version]), tr("Open CleanCraft to install it.").to_owned()]);
        }
        let title = self.news.take()?;
        (!self.session.prefs().quiet.contains(&Topic::Finished)).then(|| [title, tr("Open CleanCraft to see it.").to_owned()])
    }

    /// The words of something the Mac wants to be told, for a notification.
    pub fn words(alert: &Alert) -> [String; 2] {
        alerts::text(alert)
    }

    /// Says it in the window, where there are no notifications.
    pub fn tell(&mut self, alert: &Alert) {
        self.say(alerts::text(alert).join(" · "));
    }

    /// Somebody wants to do something about it.
    pub fn follow(&mut self, alert: &Alert) {
        let page = alerts::page(alert);
        self.open(page);
        let looks = matches!(alert, Alert::Threat(..) | Alert::AppInTrash(_) | Alert::Reminder(_));
        if looks && self.flow(page).is_some_and(|f| !matches!(f.stage, Stage::Scanning | Stage::Cleaning)) {
            self.scan();
        }
    }

    /// Whether to play a sound now.
    pub fn take_chime(&mut self) -> bool {
        std::mem::take(&mut self.chime) && self.session.prefs().sounds
    }

    /// Whether the icon stays in the Dock while there is no window.
    pub fn wants_dock(&self) -> bool {
        self.session.prefs().dock
    }

    /// Whether there should be a menu in the menu bar.
    pub fn wants_menu(&self) -> bool {
        self.session.prefs().menu
    }

    /// Does what was chosen in that menu. Quitting is up to the app.
    pub fn choose(&mut self, choice: menu::Choice) {
        match choice {
            menu::Choice::Open | menu::Choice::Quit | menu::Choice::Speed => {}
            menu::Choice::SmartCare => {
                self.open(Page::SmartCare);
                if self.flow(Page::SmartCare).is_some_and(|f| !matches!(f.stage, Stage::Scanning | Stage::Cleaning)) {
                    self.scan();
                }
            }
            menu::Choice::Trash => self.dispatch(Command::OpenTrash),
            menu::Choice::Memory => self.open(Page::Performance),
            menu::Choice::Settings => self.open_settings(),
            menu::Choice::Renew => self.renew(),
            menu::Choice::About => self.about.call(),
            menu::Choice::Look => {
                // One that was found already waits there to be installed.
                if self.newer().is_none() {
                    self.dispatch(Command::LookForRenewal);
                }
                self.about.call();
            }
            menu::Choice::Part(nth) => {
                self.show_part(nth);
            }
            menu::Choice::Visit(site) => self.dispatch(Command::Visit(site)),
        }
    }

    /// The version of a newer CleanCraft that can be installed.
    pub fn newer(&self) -> Option<&str> {
        if let Renewal::Ready(version) | Renewal::Failed(version, _) = self.session.renewal() { Some(version) } else { None }
    }

    /// Puts the newer CleanCraft in place. The settings show how it goes.
    fn renew(&mut self) {
        self.dispatch(Command::Renew);
        self.show_settings_tab(1);
    }

    /// The new CleanCraft that lies where this one was, once nothing is going on any more: time to end this one and open it.
    pub fn successor(&self) -> Option<&Path> {
        let idle = self.running.is_none() && self.waiting.is_empty() && !matches!(self.session.phase(), Phase::Scanning | Phase::Cleaning);
        match self.session.renewal() {
            Renewal::Done(app) if idle => Some(app),
            _ => None,
        }
    }

    /// Looks for a newer CleanCraft once a day, and says so when there is one.
    fn follow_renewal(&mut self) {
        const DAY: u64 = 86_400;
        let now = cleancraft_engine::now();
        if self.session.prefs().renew {
            if self.looked.is_none_or(|at| now.abs_diff(at) >= DAY) {
                self.looked = Some(now);
                self.dispatch(Command::LookForRenewal);
            }
            self.ctx.request_repaint_after(Duration::from_secs(DAY));
        }
        if !self.session.poll_renewal() {
            return;
        }
        if let Renewal::Ready(version) = self.session.renewal()
            && self.newer.as_ref().is_none_or(|(known, _)| known != version)
        {
            let version = version.clone();
            if self.note.is_none() {
                self.say(fill("CleanCraft {} is here. See the bell.", &[&version]));
            }
            self.newer = Some((version, true));
        }
        if self.settings_open {
            self.read_settings();
        }
    }

    /// Says how fast the connection is, in the window or as a notification.
    pub fn say_speed(&mut self, speed: Option<Speed>) {
        let text = menu::tested(speed);
        self.say(text.clone());
        self.speed = Some(text);
    }

    /// The window that says what CleanCraft is. The app shows it while it is open.
    pub fn about_open(&self) -> bool {
        self.about.open
    }

    /// Whether that window has to come to the front now.
    pub fn take_about_call(&mut self) -> bool {
        std::mem::take(&mut self.about.called)
    }

    pub fn close_about(&mut self) {
        self.about.open = false;
    }

    /// The title of that window and the size it needs.
    pub fn about_window(&mut self) -> (&'static str, egui::Vec2) {
        let words = self.about.words(&self.ctx, self.session.renewal());
        (tr("About CleanCraft"), words.size(&self.ctx, &self.style))
    }

    /// Draws that window.
    pub fn about_ui(&mut self, ui: &mut Ui) {
        self.drag_by_the_top(ui);
        let style = Style { corner: 0.0, ..self.style.clone() };
        let words = self.about.words(&self.ctx, self.session.renewal());
        if let Some(press) = words.show(ui, &style, Page::SmartCare.theme()) {
            self.dispatch(about::command(press, self.session.renewal()));
        }
        if ui.input_mut(wants_to_close) {
            self.close_about();
        }
    }

    /// Lets the upper edge of a window without a title bar move it.
    fn drag_by_the_top(&self, ui: &Ui) {
        let strip = Rect::from_min_size(ui.max_rect().min, vec2(ui.max_rect().width(), 32.0));
        if ui.interact(strip, ui.scope_id().with("strip"), Sense::click_and_drag()).drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
    }

    /// Opens the window with the settings. The app shows it while [`Shell::settings_open`] says so.
    pub fn open_settings(&mut self) {
        self.read_settings();
        (self.settings_open, self.settings_called) = (true, self.settings_open);
    }

    /// Whether the window with the settings has to come to the front now.
    pub fn take_settings_call(&mut self) -> bool {
        std::mem::take(&mut self.settings_called)
    }

    pub fn close_settings(&mut self) {
        self.settings_open = false;
    }

    pub fn settings_open(&self) -> bool {
        self.settings_open
    }

    /// Opens a tab of the settings by its place, from 1.
    pub fn show_settings_tab(&mut self, nth: usize) -> bool {
        self.open_settings();
        self.settings.at = nth.saturating_sub(1);
        (1..=self.settings.tabs.len()).contains(&nth)
    }

    /// The name of the open tab, which is the title of the window, and the size it needs.
    pub fn settings_window(&self) -> (String, egui::Vec2) {
        let name = self.settings.tabs.get(self.settings.at).map_or("", |t| t.name.as_str());
        (name.to_owned(), self.settings.size(&self.ctx, &self.style))
    }

    /// The colour of what is picked in the settings: the one that macOS uses.
    pub fn set_accent(&mut self, accent: buton3d::Rgb) {
        self.settings.accent = accent;
    }

    fn read_settings(&mut self) {
        (self.settings.tabs, self.deeds) = settings::tabs(&self.session, self.session.has_disk_access());
        self.settings_read = self.ctx.input(|i| i.time);
    }

    /// Draws the window with the settings.
    pub fn settings_ui(&mut self, ui: &mut Ui) {
        // Something may have changed elsewhere: a row was hidden, or macOS gave Full Disk Access.
        if ui.input(|i| i.time) - self.settings_read > 1.0 {
            self.read_settings();
        }
        self.drag_by_the_top(ui);
        let style = Style { corner: 0.0, ..self.style.clone() };
        let change = self.settings.show(ui, &style);
        if let Some(change) = change {
            self.change_setting(change);
        }
        if ui.input_mut(wants_to_close) {
            self.close_settings();
        }
    }

    fn change_setting(&mut self, change: Change) {
        let (Change::On(key, _) | Change::Picked(key, _) | Change::Pressed(key)) = change;
        let Some(outcome) = self.deeds.get(key).map(|d| d.answer(change, self.session.prefs())) else { return };
        let (look, language) = (self.session.look(), self.session.prefs().language);
        self.leaving_out = outcome.ask_for;
        for command in outcome.commands {
            self.dispatch(command);
        }
        self.move_less();
        if self.session.look() != look {
            self.show_look();
        }
        if self.session.prefs().language != language {
            return self.speak();
        }
        self.read_settings();
    }

    /// Whether to ask for a file or folder that scans leave alone, and the words for that.
    pub fn asks_what_to_leave_out(&self) -> Option<[&'static str; 2]> {
        self.leaving_out.map(|_| settings::question())
    }

    pub fn leave_out(&mut self, path: Option<PathBuf>) {
        if let Some((shelf, path)) = self.leaving_out.take().zip(path) {
            self.dispatch(Command::Ignore(shelf, path));
            self.read_settings();
        }
    }

    /// Shows how a scan for threats will go in the list of its options.
    fn show_look(&mut self) {
        let look = self.session.look();
        if let Some(Control::Options { rows, .. }) = self.flow(Page::Protection).and_then(|f| f.section.control.as_mut()) {
            rows.iter_mut().zip(pages::look_rows(look)).for_each(|(row, on)| row.2 = on);
        }
    }

    /// Starts the window anew in the chosen language. Results would still be in the old one, so it waits for running work.
    fn speak(&mut self) {
        if self.running.is_some() || !self.waiting.is_empty() {
            return self.say(tr("The language changes when CleanCraft starts again."));
        }
        i18n::set_language(self.session.prefs().language.code());
        let (place, page, calm, top) = (self.place, self.page, self.calm, self.top);
        let (tab, accent, about) = (self.settings.at, self.settings.accent, std::mem::take(&mut self.about));
        *self = Self::new(&self.ctx.clone(), self.session.home().to_path_buf());
        (self.place, self.page, self.about) = (place, page, about);
        self.set_calm(calm);
        if top == 0 {
            self.map_the_disk();
        }
        self.open_settings();
        (self.settings.at, self.settings.accent) = (tab, accent);
    }

    /// Lets the Disk Map start with the whole disk instead of the home folder.
    pub fn map_the_disk(&mut self) {
        if Page::DiskMap.ready() {
            self.start_map_at(0);
        }
    }

    fn start_map_at(&mut self, nth: usize) {
        let Some(folder) = self.tops.get(nth).cloned() else { return };
        self.top = nth;
        if let Some(Control::Picker { picked, .. }) = self.flow(Page::DiskMap).and_then(|f| f.section.control.as_mut()) {
            *picked = nth;
        }
        self.dispatch(Command::LookIn(Part::Map, folder));
    }

    /// Lists the cloud drives of this Mac on the Cloud page. Returns how many there are.
    fn find_drives(&mut self) -> usize {
        self.dispatch(Command::FindDrives);
        let (drives, chosen) = (self.session.drives(), self.session.drive());
        let nth = drives.iter().position(|d| Some(d) == chosen).unwrap_or(0);
        let found = results::drives(drives);
        let count = found.len();
        if let Some(Control::Accounts { rows, picked, .. }) = self.flow(Page::Cloud).and_then(|f| f.section.control.as_mut()) {
            (*rows, *picked) = (found, nth);
        }
        count
    }

    /// Whether the app should ask for a folder now, and then call [`Self::choose_folder`].
    pub fn asks_for_folder(&mut self) -> bool {
        std::mem::take(&mut self.asking)
    }

    /// The words for that: what the choice is for, and the button.
    pub fn folder_question(&self) -> [&'static str; 2] {
        [tr("The Disk Map will show what is in this folder."), tr("Choose")]
    }

    pub fn choose_folder(&mut self, folder: PathBuf) {
        let known = self.tops.iter().position(|t| *t == folder);
        let nth = known.unwrap_or(self.tops.len());
        if known.is_none() {
            let name = folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned();
            let icon = if folder.parent().is_none_or(|p| p == Path::new("/Volumes")) { Icon::Disk } else { Icon::Folder };
            if let Some(Control::Picker { options, .. }) = self.flow(Page::DiskMap).and_then(|f| f.section.control.as_mut()) {
                options.insert(nth, (icon, name));
            }
            self.tops.push(folder);
        }
        self.start_map_at(nth);
    }

    /// Whether a scan ended and the page shows what it found.
    pub fn has_results(&self) -> bool {
        self.session.phase() == Phase::Ready && self.running.is_none()
    }

    /// Opens a page by its place in the sidebar, from 1.
    pub fn show_part(&mut self, nth: usize) -> bool {
        let page = nth.checked_sub(1).and_then(|i| Page::SIDEBAR.get(i));
        if let Some(page) = page {
            self.open(*page);
        }
        page.is_some()
    }

    /// Starts the open page's scan. False when it has none.
    pub fn scan(&mut self) -> bool {
        let part = self.page.part().filter(|_| self.page.ready());
        if let Some(part) = part {
            self.ask_for_scan(part);
            self.start_waiting();
        }
        part.is_some()
    }

    /// The pages show the scan at once, even when it has to wait for other work.
    fn ask_for_scan(&mut self, part: Part) {
        if !self.waiting.iter().any(|j| matches!(j, Job::Scan(p) if *p == part)) {
            self.waiting.push_back(Job::Scan(part));
        }
        if let Some(flow) = self.showing(part) {
            flow.start_scan();
        }
    }

    /// Opens a card's list on the open page, by its place from 1; 0 opens all of them next to each other.
    pub fn show_list(&mut self, nth: usize) {
        let page = self.page;
        if let Some(flow) = self.flow(page) {
            match nth.checked_sub(1) {
                _ if page == Page::DiskMap => flow.show_grown(),
                Some(nth) => flow.stage = Stage::Review(nth),
                None => flow.review_all(),
            }
        }
    }

    /// Shows Smart Care as it looks while it scans a card, by its place from 1. Only for pictures.
    pub fn show_scan(&mut self, nth: usize) {
        let nth = nth.saturating_sub(1);
        if self.page != Page::SmartCare {
            if let Some(flow) = self.flow(self.page) {
                flow.stage = Stage::Scanning;
                flow.progress = 0.3;
                flow.sight = "~/Library/LaunchAgents/com.example.helper.plist".to_owned();
            }
        } else if let Some(flow) = self.flow(Page::SmartCare) {
            flow.stage = Stage::Scanning;
            flow.progress = shares(nth, 0.5);
            flow.at_card(nth, "com.example.app".to_owned());
        }
    }

    /// The path behind a row of a page.
    fn path(&self, page: Page, tag: usize) -> Option<PathBuf> {
        if page == Page::DiskMap {
            return self.session.map()?.path(tag);
        }
        let path = match tag.checked_sub(results::TASKS) {
            Some(nth) if page == Page::Protection => self.guards.get(nth).map(|g| &g.1),
            _ => self.paths.get(&page.part()?)?.get(tag),
        };
        path.filter(|p| !p.as_os_str().is_empty()).cloned()
    }

    /// Changes what of an app goes, and picks it: nobody changes this for an app that stays.
    fn choose_part(&mut self, page: Page, tag: usize, nth: usize) {
        if page == Page::Clutter {
            return self.keep_instead(tag);
        }
        let (Some(path), Some(take)) = (self.path(page, tag), results::TAKES.get(nth)) else { return };
        self.dispatch(Command::Take(path.clone(), *take));
        let Some(app) = self.session.report(Part::Apps).items.iter().find(|i| i.path == path).cloned() else { return };
        let rows = self.flow(page).into_iter().flat_map(|f| &mut f.section.groups).flat_map(|g| &mut g.items);
        for row in rows.filter(|r| r.tag == tag) {
            row.detail = String::new();
            results::dress(row, &app);
            row.picked = true;
        }
    }

    /// The extra one and the one that stays trade places. Both keep their tags, so what is picked stays picked.
    fn keep_instead(&mut self, tag: usize) {
        let Some(path) = self.path(Page::Clutter, tag) else { return };
        self.dispatch(Command::KeepInstead(path));
        self.show_clutter_again();
    }

    /// Shows My Clutter's lists after some things traded places. What is picked stays picked.
    fn show_clutter_again(&mut self) {
        let report = self.session.report(Part::Clutter);
        self.paths.insert(Part::Clutter, results::paths(report));
        let mut cards = results::clutter(report, self.session.home(), cleancraft_engine::now() as i64, |p| self.pictures.show(&self.ctx, p));
        let Some(flow) = self.flow(Page::Clutter) else { return };
        let picked: HashSet<usize> = flow.section.groups.iter().flat_map(|g| &g.items).filter(|i| i.picked).map(|i| i.tag).collect();
        cards.iter_mut().flat_map(|g| &mut g.items).for_each(|row| row.picked = !row.locked && picked.contains(&row.tag));
        flow.change_groups(cards);
    }

    /// Selects all but one of each set of a list in My Clutter.
    fn favour(&mut self, page: Page, group: usize, nth: usize) {
        let (Some(category), Some(favour)) = (results::sided(group).filter(|_| page == Page::Clutter), Favour::ALL.get(nth)) else { return };
        self.dispatch(Command::Favour(category, *favour));
        self.show_clutter_again();
        let chosen: HashSet<&PathBuf> = self.session.selected(Part::Clutter).map(|i| &i.path).collect();
        let paths = self.paths.get(&Part::Clutter);
        let picked = |tag: usize| paths.and_then(|p| p.get(tag)).is_some_and(|p| chosen.contains(p));
        let list = self.flows.iter_mut().find(|(p, _)| *p == page).and_then(|(_, f)| f.section.groups.get_mut(group));
        if let Some(list) = list {
            list.items.iter_mut().for_each(|row| row.picked = !row.locked && picked(row.tag));
            list.side = Some(nth);
        }
    }

    /// Opens a folder in a list, or closes it again.
    fn look_inside(&mut self, page: Page, tag: usize) {
        let (Some(part), Some(path)) = (page.part(), self.path(page, tag)) else { return };
        if !self.folded.contains_key(&(part, tag)) {
            let mut before = None;
            self.dispatch(Command::LookInto(part, path));
            if let Some(row) = self.flow(page).and_then(|f| f.section.groups.iter_mut().flat_map(|g| &mut g.items).find(|i| i.tag == tag)) {
                before = Some(row.clone());
                row.inside = None;
                row.detail = tr("Looking inside…").to_owned();
            }
            self.folded.extend(before.map(|row| ((part, tag), row)));
            return;
        }
        if !self.session.can_fold(part, &path) {
            return self.say(tr("Some of it is gone already. Scan again to see the rest as one."));
        }
        self.dispatch(Command::Fold(part, path));
        let Some(mut row) = self.folded.remove(&(part, tag)) else { return };
        let Some(group) = self.flow(page).and_then(|f| f.section.groups.iter_mut().find(|g| g.items.iter().any(|i| i.tag == tag))) else { return };
        let Some(at) = group.items.iter().position(|i| i.tag == tag) else { return };
        let below = group.below(at);
        row.picked = !row.locked && group.items.get(below.clone()).is_some_and(|rows| rows.iter().all(|r| r.picked || r.locked));
        let gone: HashSet<usize> = group.items.splice(at..below.end, [row]).map(|i| i.tag).collect();
        self.folded.retain(|(p, tag), _| *p != part || !gone.contains(tag));
        self.look_anew(page);
    }

    /// Shows what lies in the folders that were looked into meanwhile.
    fn show_opened(&mut self) {
        while let Some((part, path, parts)) = self.session.take_opened() {
            let home = self.session.home().to_path_buf();
            let Some(page) = self.flows.iter().map(|f| f.0).find(|p| p.part() == Some(part)) else { continue };
            let Some(tag) = self.folded.keys().find(|(p, tag)| *p == part && self.path(page, *tag).as_ref() == Some(&path)).map(|k| k.1) else { continue };
            let paths = self.paths.entry(part).or_default();
            let first = paths.len();
            paths.extend(parts.iter().map(|p| p.path.clone()));
            // Below an app's folder all icons would be that app's.
            self.icons.faces.extend(parts.iter().map(|p| (p.path.clone(), Face::plain(&p.path))));
            let Some(before) = self.folded.get(&(part, tag)).cloned() else { continue };
            let group = self.flow(page).and_then(|f| f.section.groups.iter_mut().find(|g| g.items.iter().any(|i| i.tag == tag)));
            let Some((group, at)) = group.and_then(|g| g.items.iter().position(|i| i.tag == tag).map(|at| (g, at))) else { continue };
            if parts.is_empty() {
                // There is only one thing in it, or nothing any more.
                group.items.splice(at..=at, [buton3d::pages::Item { inside: None, ..before }]);
                self.folded.remove(&(part, tag));
                continue;
            }
            // The number of a set only has to be its own.
            let set = if before.set > 0 { before.set } else { results::TASKS + tag };
            let mut rows = vec![buton3d::pages::Item {
                detail: format!("{} · {}", size_text(before.bytes), fill("{} inside", &[&parts.len().to_string()])),
                bytes: 0,
                inside: Some(true),
                set,
                ..before.clone().locked()
            }];
            rows.extend(parts.iter().enumerate().map(|(n, item)| {
                let mut row = results::row(first + n, item, &home);
                (row.set, row.depth, row.family, row.fits, row.ignorable) = (set, before.depth + 1, before.family, before.fits, false);
                row.picked = before.picked && !row.locked;
                row
            }));
            group.items.splice(at..=at, rows);
            self.look_anew(page);
        }
    }

    /// Lets the page put its lists in order again.
    fn look_anew(&mut self, page: Page) {
        if let Some(flow) = self.flow(page) {
            let groups = std::mem::take(&mut flow.section.groups);
            flow.change_groups(groups);
        }
    }

    /// Finds out which open apps keep some of the chosen things from going completely.
    fn gather_crowd(&mut self, page: Page) {
        let Some(part) = page.part() else { return };
        let tags: Vec<usize> = self.flow(page).map(|f| f.targets().iter().map(|(_, i)| i.tag).collect()).unwrap_or_default();
        let paths = tags.into_iter().filter_map(|tag| self.path(page, tag)).collect();
        self.crowd = Crowd::new(page, self.session.in_the_way(part, &paths), Instant::now());
        self.follow_crowd();
    }

    fn follow_crowd(&mut self) {
        let Some(mut crowd) = self.crowd.take() else { return };
        let now = Instant::now();
        crowd.look(now, OpenApp::is_open);
        let rows = crowd.rows(&self.ctx, &mut self.icons, now);
        let Some(flow) = self.flow(crowd.page).filter(|f| f.asks()) else { return };
        flow.apps = rows;
        self.crowd = Some(crowd);
        self.ctx.request_repaint_after(Crowd::pulse());
    }

    /// What a row does if it isn't a file to move to the Trash.
    fn work(&self, page: Page, tag: usize) -> Option<Work> {
        match page {
            Page::SmartCare => results::task(tag).or_else(|| self.install(page, tag)),
            Page::Performance => self.works.get(tag).cloned(),
            Page::Browser => self.session.tabs().tabs.get(tag).map(|t| Work::CloseTab(t.key.clone())),
            Page::Applications => self.install(page, tag).or_else(|| self.removals.get(&tag).cloned().map(Work::Uninstall)),
            Page::Protection => self.guards.get(tag.checked_sub(results::TASKS)?).map(|g| g.0.clone()),
            _ => None,
        }
    }

    /// The update behind a row, if CleanCraft installs it itself.
    fn install(&self, page: Page, tag: usize) -> Option<Work> {
        self.installs.get(&page.part()?)?.contains(&tag).then(|| self.path(page, tag).map(Work::Update))?
    }

    /// The page that shows this part's scan. Each has its own, so a scan on one page leaves the others as they are.
    fn showing(&mut self, part: Part) -> Option<&mut Flow> {
        self.flows.iter_mut().find(|(p, _)| p.part() == Some(part)).map(|(_, f)| f)
    }

    fn flow(&mut self, page: Page) -> Option<&mut Flow> {
        self.flows.iter_mut().find(|(p, _)| *p == page).map(|(_, f)| f)
    }

    fn open(&mut self, page: Page) {
        if page == Page::Activity && self.page != page {
            self.activity.replay();
        }
        self.page = page;
    }

    fn say(&mut self, text: impl Into<String>) {
        self.hidden = None;
        self.note = Some((text.into(), None));
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.follow_work();
        let window = ui.max_rect();
        if self.wipe.is_some() {
            self.wipe_screen(ui, window);
            return;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma)) {
            self.open_settings();
        }
        let place = self.place;
        let body = if place == Place::Edge { window.with_max_y(window.bottom() - OVERHANG) } else { window };
        self.style.corner = if place == Place::Inside { 0.0 } else { theme::WINDOW_RADIUS };
        if let Some(button) = self.round_button() {
            button.place = place;
        }
        let lit = self.flow(self.page).is_none_or(|flow| flow.is_lit());
        buton3d::pages::backdrop_rounded(ui, body, &self.page.theme(), self.style.corner, lit);
        drag_strip(ui, body);
        self.sidebar(ui, body);
        self.show_page(ui, body);
        // The manager's own buttons are in that corner.
        if !self.is_managing() {
            self.bell(ui, window, body);
        }
        self.show_note(ui, body);
    }

    fn is_managing(&self) -> bool {
        self.flows.iter().any(|(p, f)| *p == self.page && matches!(f.stage, Stage::Review(_)))
    }

    /// The open page's round button, if it has one. While it is `Detached` the app draws it, from its `face`.
    pub fn round_button(&mut self) -> Option<&mut Slot> {
        let page = self.page;
        if self.wipe.is_some() {
            return None;
        }
        if page == Page::Browser && !self.toured { Some(&mut self.browser.button) } else { self.flow(page).map(|f| &mut f.button) }
    }

    /// What the sidebar says about a page: how far its work is, or that what it found still waits.
    fn sign(&self, page: Page) -> Sign {
        let Some((_, flow)) = self.flows.iter().find(|(p, _)| *p == page) else { return Sign::None };
        match flow.stage {
            Stage::Scanning | Stage::Cleaning => Sign::Busy(flow.progress),
            Stage::Results | Stage::Review(_) if page == Page::Protection && results::is_alarming(self.session.report(Part::Protection)) => Sign::Alarm,
            Stage::Results | Stage::Review(_) => Sign::Found,
            Stage::Intro | Stage::Done | Stage::Empty => Sign::None,
        }
    }

    fn sidebar(&mut self, ui: &mut Ui, body: Rect) {
        let rows = Page::SIDEBAR.map(|p| buton3d::pages::Entry { theme: p.theme(), name: p.label(), new: p == Page::Tools, sign: self.sign(p) });
        let shown = if matches!(self.page, Page::Mail | Page::Browser) { Page::Tools } else { self.page };
        let picked = Page::SIDEBAR.iter().position(|p| *p == shown).unwrap_or(usize::MAX);
        // Results need the room: only the icons stay.
        let slim = self.flows.iter().any(|(p, f)| *p == self.page && f.slim());
        let slim = ui.ctx().animate_bool_with_time(egui::Id::unique("slim-sidebar"), slim, 0.2);
        if let Some(page) = buton3d::pages::sidebar(ui, body, &self.style, &rows, picked, 2, slim).and_then(|i| Page::SIDEBAR.get(i)) {
            self.open(*page);
        }
    }

    fn show_page(&mut self, ui: &mut Ui, body: Rect) {
        match self.page {
            Page::Tools => {
                let picked = self.tools.show(ui, body, &self.style);
                match picked {
                    Some(Pick::Use(i)) => {
                        if let Some((_, goal)) = self.goals.get(i).copied() {
                            self.reach(ui, goal);
                        }
                    }
                    Some(Pick::Star(i)) => self.star(i),
                    None => {}
                }
            }
            Page::Activity => {
                match self.activity.show(ui, body, &self.style) {
                    Some(0) => self.open(Page::SmartCare),
                    Some(2) => self.open(Page::Protection),
                    Some(3) => self.open(Page::Cloud),
                    Some(4) => self.returning = self.session.undoable().map(|(time, ..)| time),
                    Some(_) => self.open(Page::Cleanup),
                    None => {}
                }
                self.ask_for_return(ui, body);
            }
            Page::Browser if !self.toured => match self.browser.show(ui, body, &self.style) {
                Some(true) => self.toured = true,
                Some(false) => self.open(Page::Tools),
                None => {}
            },
            page => {
                let Some((_, flow)) = self.flows.iter_mut().find(|(p, _)| *p == page) else { return };
                let event = flow.show(ui, body, &self.style);
                let bare: Vec<_> = flow.bare().iter().map(|tag| (*tag, ICON_SIDE)).chain(flow.dull().iter().copied()).collect();
                let large = flow.large_wanted();
                let at_start = !matches!(flow.stage, Stage::Review(_));
                if matches!(page, Page::Mail | Page::Browser) && at_start && back(ui, body) {
                    self.open(Page::Tools);
                }
                if let Some(event) = event {
                    self.react(page, event);
                }
                self.dress(page, &bare);
                if let Some((tag, path)) = large.and_then(|tag| Some((tag, self.path(page, tag)?))) {
                    let large = self.larges.of(&self.ctx, &path, tag);
                    if let Some((large, flow)) = large.zip(self.flow(page)) {
                        flow.show_large(large);
                    }
                }
            }
        }
    }

    /// Gives rows the icons of their files, a few with each frame. Each comes with how many points wide it has to be.
    fn dress(&mut self, page: Page, bare: &[(usize, usize)]) {
        let mut left = 6;
        for (tag, side) in bare {
            let Some(path) = self.path(page, *tag) else { continue };
            let (picture, fresh) = self.icons.of(&self.ctx, &path, *side);
            if let (Some(picture), Some(flow)) = (picture, self.flow(page)) {
                flow.dress(*tag, picture);
            }
            left -= usize::from(fresh);
            if left == 0 {
                break;
            }
        }
        if !bare.is_empty() && left < 6 {
            self.ctx.request_repaint();
        }
    }

    fn reach(&mut self, ui: &Ui, goal: Goal) {
        match goal {
            Goal::Open(page) => self.open(page),
            Goal::Scan(page, list) => {
                self.open(page);
                let Some(stage) = self.flow(page).map(|f| f.stage) else { return };
                if stage == Stage::Cleaning {
                    return;
                }
                self.wanted = Some((page, list)).filter(|(_, list)| !list.is_empty());
                match stage {
                    Stage::Scanning => {}
                    // What was found a moment ago is still true.
                    Stage::Results | Stage::Review(_) => self.show_wanted(page.part()),
                    _ => {
                        self.scan();
                    }
                }
            }
            Goal::Wipe => {
                self.wipe = Some(Wipe { was_full: ui.input(|i| i.viewport().fullscreen.unwrap_or(false)), held: None });
                ui.ctx().send_viewport_cmd(ViewportCommand::Fullscreen(true));
            }
        }
    }

    /// Puts a tool among the favourites or takes it out.
    fn star(&mut self, nth: usize) {
        let (Some((name, _)), Some(tool)) = (self.goals.get(nth), self.tools.tools.get_mut(nth)) else { return };
        let mut prefs = self.session.prefs().clone();
        tool.starred = prefs.stars.insert((*name).to_owned());
        if !tool.starred {
            prefs.stars.remove(*name);
        }
        self.dispatch(Command::Prefer(prefs));
    }

    /// Opens the list a tool asked for, now that its page has results.
    fn show_wanted(&mut self, part: Option<Part>) {
        let Some((page, list)) = self.wanted.take_if(|(page, _)| page.part() == part) else { return };
        // Somebody who went elsewhere meanwhile isn't pulled back.
        if page != self.page {
            return;
        }
        let Some(flow) = self.flow(page).filter(|f| matches!(f.stage, Stage::Results | Stage::Review(_) | Stage::Empty)) else { return };
        match flow.section.groups.iter().position(|g| results::is_list(g, list) && !g.items.is_empty()) {
            Some(nth) => flow.stage = Stage::Review(nth),
            None => self.say(fill("{}: nothing was found.", &[list])),
        }
    }

    fn react(&mut self, page: Page, event: Event) {
        match event {
            Event::ScanStarted => {
                if let Some(part) = page.part() {
                    self.ask_for_scan(part);
                }
            }
            Event::ScanStopped => {
                let Some(part) = page.part() else { return };
                self.waiting.retain(|j| !matches!(j, Job::Scan(p) if *p == part));
                if matches!(self.running, Some(Running::Scan(p)) if p == part) {
                    self.dispatch(Command::Stop);
                    self.pace = None;
                }
                self.leave_scan(part);
            }
            Event::Open if page == Page::Performance => self.dispatch(Command::OpenLoginItems),
            Event::Open if page == Page::Protection => {
                // The list begins with what matters most.
                if let Some(weak) = self.session.protection().weak.first().copied() {
                    self.dispatch(Command::OpenProtection(weak));
                }
            }
            Event::Open => self.open_updates(page),
            Event::CleanStarted => {
                self.open_updates(page);
                self.ask_for_work(page);
            }
            Event::CleanStopped => {
                let before = self.waiting.len();
                self.waiting.retain(|j| !matches!(j, Job::Work(p, _) if *p == page));
                if self.running.and_then(Running::page) == Some(page) {
                    self.dispatch(Command::Stop);
                } else if self.waiting.len() < before
                    && let Some(flow) = self.flow(page)
                {
                    // It hadn't begun.
                    flow.stage = Stage::Results;
                }
            }
            Event::Hint => self.dispatch(Command::OpenDiskAccess),
            Event::Reveal(tag) => {
                if let Some(path) = self.path(page, tag) {
                    self.dispatch(Command::Reveal(path));
                }
            }
            Event::Launch(tag) => {
                if let Some(path) = self.path(page, tag) {
                    self.dispatch(Command::Launch(path));
                }
            }
            Event::Look(tag) => self.preview = self.path(page, tag),
            Event::Info(tag) => {
                if let Some(path) = self.path(page, tag) {
                    self.dispatch(Command::Info(path));
                }
            }
            Event::Inside(tag) => self.look_inside(page, tag),
            Event::Side(group, nth) => self.favour(page, group, nth),
            Event::Asked => self.gather_crowd(page),
            Event::Quit(nth) => {
                let apps = self.crowd.as_mut().map(|c| c.ask(nth, Instant::now())).unwrap_or_default();
                self.dispatch(Command::Quit(apps));
            }
            Event::Ignore(tag) => self.ignore(page, tag),
            Event::Choose(tag, nth) => self.choose_part(page, tag, nth),
            Event::ControlChanged => {
                let before = self.session.look();
                if let Some(Control::Options { rows, .. }) = self.flow(page).and_then(|f| f.section.control.as_ref()) {
                    let look = pages::look_of(rows, before);
                    self.dispatch(Command::LookFor(look));
                    return self.show_look();
                }
                let picked = self.flow(page).and_then(|f| f.section.control.as_ref()).map(|c| match c {
                    Control::Picker { picked, .. } | Control::Accounts { picked, .. } => *picked,
                    Control::Options { .. } => 0,
                });
                match (page, picked) {
                    (Page::Clutter, Some(picked)) => self.dispatch(Command::LookIn(Part::Clutter, pages::clutter_folder(&self.session, picked))),
                    (Page::DiskMap, Some(picked)) => {
                        // Past the folders comes the line that asks for another one.
                        self.asking = picked >= self.tops.len();
                        self.start_map_at(if self.asking { self.top } else { picked });
                    }
                    (Page::Cloud, Some(picked)) => {
                        if let Some(folder) = self.session.drives().get(picked).map(|d| d.folder.clone()) {
                            self.dispatch(Command::LookIn(Part::Cloud, folder));
                        }
                    }
                    _ => {}
                }
            }
            Event::AddAccount => {
                // macOS lists a cloud as soon as its app is set up.
                let before = self.session.drives().len();
                if self.find_drives() <= before {
                    self.say(tr("Install the app of your cloud and sign in. Its folder then shows up here."));
                }
            }
            Event::PutBack => self.waiting.extend(self.session.begun().map(Job::Back)),
            Event::Restarted => {}
        }
        self.start_waiting();
    }

    /// The list a row is hidden from.
    fn shelf(&self, page: Page, tag: usize) -> Option<Shelf> {
        if page == Page::Performance {
            return matches!(self.works.get(tag)?, Work::StopLogin(_) | Work::StopAgent(_)).then_some(Shelf::Startup);
        }
        let part = page.part()?;
        // The report gets shorter with every cleanup, the tags stay.
        let (count, given) = self.counts.get(&part).copied().unwrap_or_default();
        if tag >= count && !(given..results::TASKS).contains(&tag) {
            return (tag >= 2 * count && tag < results::TASKS).then_some(Shelf::Updates);
        }
        let path = self.path(page, tag)?;
        self.session.report(part).items.iter().find(|i| i.path == path).map(|i| Shelf::Files(i.category))
    }

    fn ignore(&mut self, page: Page, tag: usize) {
        let Some((shelf, path)) = self.shelf(page, tag).zip(self.path(page, tag)) else { return };
        let mut lists = Vec::new();
        let mut gone: Vec<(Page, HashSet<usize>)> = Vec::new();
        for (p, flow) in &self.flows {
            let same = |tag: usize| self.shelf(*p, tag) == Some(shelf) && self.path(*p, tag).as_ref() == Some(&path);
            let mut tags = HashSet::new();
            for (nth, group) in flow.section.groups.iter().enumerate() {
                let found: Vec<usize> = group.items.iter().map(|i| i.tag).filter(|tag| same(*tag)).collect();
                if !found.is_empty() {
                    lists.push((*p, nth, group.items.clone()));
                    tags.extend(found);
                }
            }
            if !tags.is_empty() {
                gone.push((*p, tags));
            }
        }
        self.dispatch(Command::Ignore(shelf, path.clone()));
        for (p, tags) in gone {
            if let Some(flow) = self.flow(p) {
                settle(flow, &tags, &HashMap::new(), false);
            }
        }
        self.say(tr("It won't be listed again."));
        self.hidden = Some(Hidden { shelf, path, lists });
    }

    /// Takes the last [`Self::ignore`] back.
    fn put_back(&mut self) {
        let Some(Hidden { shelf, path, lists }) = self.hidden.take() else { return };
        self.note = None;
        self.dispatch(Command::Unignore(shelf, path));
        for (page, nth, items) in lists {
            let Some(flow) = self.flow(page) else { continue };
            if let Some(group) = flow.section.groups.get_mut(nth) {
                group.items = items;
                if flow.stage == Stage::Intro {
                    flow.stage = Stage::Results;
                }
            }
        }
    }

    /// Turns the chosen rows into steps, in the order of the cards.
    fn ask_for_work(&mut self, page: Page) {
        let tags: Vec<usize> = self.flow(page).map(|f| f.targets().iter().map(|(_, i)| i.tag).collect()).unwrap_or_default();
        let (mut steps, mut leaving): (Vec<Step>, Vec<_>) = Default::default();
        for tag in tags {
            if let Some(work) = self.work(page, tag) {
                match steps.last_mut() {
                    Some(Step::Tune(works)) => works.push(work),
                    _ => steps.push(Step::Tune(vec![work])),
                }
            } else if let Some(path) = self.path(page, tag) {
                leaving.push((tag, path.clone()));
                match steps.last_mut() {
                    Some(Step::Clean(paths, _)) => paths.push(path),
                    _ => steps.push(Step::Clean(vec![path], Vec::new())),
                }
            }
        }
        if steps.is_empty() {
            // Nothing to do, but the page waits for an end.
            steps.push(Step::Clean(Vec::new(), Vec::new()));
        }
        if page == Page::SmartCare {
            steps = with_one_password(steps);
        }
        self.waiting.extend(steps.into_iter().map(|step| Job::Work(page, step)));
        if page == Page::DiskMap {
            self.leaving = leaving;
        }
    }

    /// The chosen updates: the apps or the App Store take it from there.
    fn open_updates(&mut self, page: Page) {
        let tags = self.flow(page).map(Flow::take_openings).unwrap_or_default();
        let paths: Vec<PathBuf> = tags.into_iter().filter_map(|tag| self.path(page, tag)).collect();
        if !paths.is_empty() {
            self.dispatch(Command::Update(paths));
            self.say(tr("Finish the update in the window that opens."));
        }
    }

    fn dispatch(&mut self, command: Command) {
        self.session.dispatch(command);
    }

    // ---- Work ----

    pub fn follow_work(&mut self) {
        // Read before the news: then what was found up to this card is among them.
        let turn = self.session.turn();
        let news = self.session.poll();
        let over = match self.running {
            Some(Running::Scan(Part::Care)) => self.follow_care(turn, news),
            _ => news,
        };
        if over {
            // The next step begins to count anew.
            if let Some(Running::Clean(page, _) | Running::Tune(page, _)) = self.running {
                self.follow_cards(page);
            }
            match self.running.take() {
                Some(Running::Scan(part)) => {
                    self.finish_scan(part);
                    self.show_wanted(Some(part));
                }
                Some(Running::Clean(page, rows)) => self.finish_clean(page, rows),
                Some(Running::Tune(page, rows)) => self.finish_tune(page, rows),
                Some(Running::Back) => self.finish_return(),
                None => {}
            }
            if let Some(error) = self.session.error() {
                self.say(tr(error).to_owned());
            }
        }
        self.start_waiting();
        self.show_progress();
        self.show_opened();
        self.follow_crowd();
        self.follow_renewal();
    }

    /// Shows Smart Care's scan card by card. True once nothing is left to show of it.
    fn follow_care(&mut self, turn: usize, news: bool) -> bool {
        let phase = self.session.phase();
        let Some(pace) = self.pace.as_mut().filter(|_| phase != Phase::Idle) else {
            self.pace = None;
            return phase != Phase::Scanning;
        };
        let real = if phase == Phase::Ready { Care::ALL.len() } else { turn };
        let leave = &self.session.prefs().leave;
        pace.follow(real, HOLD, Instant::now(), |nth| Care::ALL.get(nth).is_some_and(|care| leave.contains(care)));
        let shown = pace.turn;
        if shown >= Care::ALL.len() {
            return true;
        }
        let steps = self.session.steps();
        // A card has room for a name, not for a path.
        let sight = if shown == real { self.session.sight() } else { String::new() };
        let sight = sight.rsplit(['/', std::path::MAIN_SEPARATOR]).next().unwrap_or_default().to_owned();
        let cards = news.then(|| care::summary(self.session.report(Part::Care), self.session.home(), cleancraft_engine::now() as i64, self.session.prefs()));
        if let Some(flow) = self.flow(Page::SmartCare).filter(|f| f.stage == Stage::Scanning) {
            if let Some(cards) = cards {
                flow.change_groups(cards);
            }
            let part = if shown == real { steps.0 as f32 / steps.1.max(1) as f32 } else { 1.0 };
            flow.progress = flow.progress.max(shares(shown, part));
            flow.at_card(shown, sight);
        }
        // A hidden window isn't drawn, but the scan has to end there too.
        self.ctx.request_repaint_after(HOLD);
        false
    }

    fn start_waiting(&mut self) {
        if self.running.is_some() {
            return;
        }
        if !self.waiting.is_empty() {
            // Whatever comes changes the lists.
            self.hidden = None;
        }
        match self.waiting.pop_front() {
            Some(Job::Scan(part)) => {
                self.dispatch(Command::Scan(part));
                self.running = Some(Running::Scan(part));
                self.pace = (part == Part::Care).then(|| Pace { turn: 0, since: Instant::now() });
            }
            Some(Job::Back(time)) => {
                self.dispatch(Command::PutBack(time, tr("CleanCraft wants to put back what it moved to the Trash.").to_owned()));
                self.running = (self.session.phase() == Phase::Cleaning).then_some(Running::Back);
            }
            Some(Job::Work(page, step)) => {
                if self.tally.rows == 0 {
                    self.dispatch(Command::Begin);
                }
                self.tally.cards.heard = 0;
                let running = match step {
                    Step::Clean(paths, tasks) => {
                        let rows = paths.len();
                        if let Some(part) = page.part() {
                            let erases = self.session.report(part).items.iter().any(|i| i.goes_for_good() && paths.contains(&i.path));
                            self.dispatch(Command::Select(part, paths));
                            let question = match (tasks.is_empty(), erases) {
                                (true, false) => tr("CleanCraft wants to move what you chose to the Trash."),
                                (true, true) => tr("CleanCraft wants to clean up what you chose."),
                                (false, _) => tr("CleanCraft wants to clean up and run the maintenance you chose."),
                            };
                            self.dispatch(Command::Clean(part, question.to_owned(), tasks));
                        }
                        Running::Clean(page, rows)
                    }
                    Step::Tune(works) => {
                        let rows = works.len();
                        self.dispatch(Command::Tune(works, tr("CleanCraft wants to run the maintenance you chose.").to_owned()));
                        Running::Tune(page, rows)
                    }
                };
                if self.session.phase() == Phase::Cleaning {
                    self.running = Some(running);
                } else {
                    self.finish_work(page);
                }
            }
            None => {}
        }
    }

    fn show_progress(&mut self) {
        let (done, total) = self.session.steps();
        let sight = self.session.sight();
        let sight = if Path::new(&sight).is_absolute() { results::short(Path::new(&sight), self.session.home()) } else { sight };
        match self.running {
            Some(Running::Scan(Part::Care)) => {}
            Some(Running::Scan(part)) => {
                if let Some(flow) = self.showing(part).filter(|f| f.stage == Stage::Scanning) {
                    flow.progress = (done as f32 / total.max(1) as f32).min(1.0);
                    flow.sight = sight;
                }
            }
            Some(Running::Clean(page, _) | Running::Tune(page, _)) => {
                self.follow_cards(page);
            }
            Some(Running::Back) | None => {}
        }
    }

    /// Shows on each card how far its own work has come, whatever the order.
    fn follow_cards(&mut self, page: Page) {
        if self.tally.cards.counts.is_empty() {
            let rows = self.flow(page).map(|f| f.targets().iter().map(|(card, item)| (*card, item.tag)).collect::<Vec<_>>()).unwrap_or_default();
            let mark = |tag| self.work(page, tag).map(Mark::Work).or_else(|| self.path(page, tag).map(Mark::Item));
            self.tally.cards = Cards::new(rows.into_iter().filter_map(|(card, tag)| Some((card, mark(tag)?))));
        }
        // First what is begun: by the time the rest is read, it may be over.
        let current = self.session.working_on();
        let ended = self.session.ended(self.tally.cards.heard);
        self.tally.cards.hear(&ended, current.as_ref());
        let (shares, now) = self.tally.cards.shares();
        let missed = self.tally.cards.missed.iter().map(|(card, n)| (*card, *n)).collect();
        if let Some(flow) = self.flow(page).filter(|f| f.stage == Stage::Cleaning && !shares.is_empty()) {
            flow.show_work(shares, now);
            flow.missed = missed;
        }
    }

    /// Back to the start if the page still shows this part's scan.
    fn leave_scan(&mut self, part: Part) {
        if let Some(flow) = self.showing(part).filter(|f| f.stage == Stage::Scanning) {
            flow.restart();
        }
    }

    fn finish_scan(&mut self, part: Part) {
        let shown = self.pace.take().is_some() || part != Part::Care;
        if self.session.phase() != Phase::Ready || !shown {
            // Stopped. A new scan may already be waiting; then the page keeps showing one.
            if !self.waiting.iter().any(|j| matches!(j, Job::Scan(p) if *p == part)) {
                self.leave_scan(part);
            }
            return;
        }
        if part == Part::Startup {
            return self.show_startup();
        }
        if part == Part::Tabs {
            return self.show_tabs();
        }
        if part == Part::Protection {
            return self.show_protection();
        }
        if part == Part::Cloud {
            return self.show_cloud();
        }
        if part == Part::Map {
            let Some(map) = self.session.map() else { return };
            let (blocked, root, room) = (map.blocked.len(), results::map(map, self.session.home()), results::room(map));
            let grown = self.session.growth().and_then(|g| results::grown(g, map, self.session.home(), cleancraft_engine::now()));
            if let Some(flow) = self.flow(Page::DiskMap) {
                flow.map_done(root, room, grown);
            }
            return self.say_blocked(part, blocked);
        }
        self.chime = true;
        self.news = Some(tr("The scan is finished").to_owned());
        let (report, home, now) = (self.session.report(part), self.session.home(), cleancraft_engine::now() as i64);
        self.paths.insert(part, results::paths(report));
        self.installs.insert(part, results::installs(report));
        if part == Part::Apps {
            self.removals = results::removals(report);
        }
        self.counts.insert(part, (report.items.len(), results::paths(report).len()));
        self.folded.retain(|(p, _), _| *p != part);
        if part == Part::Clutter {
            self.pictures = Pictures::default();
        }
        let cards = match part {
            Part::Care => care::summary(report, home, now, self.session.prefs()),
            Part::Apps => results::apps(report, home, now),
            Part::Clutter => results::clutter(report, home, now, |p| self.pictures.show(&self.ctx, p)),
            _ => care::groups(report, home),
        };
        let (blocked, offline) = (report.blocked.len(), report.offline);
        let title = match part {
            Part::Apps => Some(results::apps_title(report)),
            Part::Clutter => Some(results::clutter_title(report)),
            _ => None,
        };
        let warns = pages::undoing(report.items.iter().any(cleancraft_engine::Item::is_in_photos));
        if let Some(flow) = self.showing(part) {
            if part == Part::Clutter
                && let Some([_, note]) = &mut flow.section.confirm
            {
                *note = warns.to_owned();
            }
            if let Some(title) = title {
                flow.section.found = title;
            }
            // Updates stand first, but whoever wants to see everything looks for the apps.
            flow.section.first = usize::from(part == Part::Apps && pages::MAC);
            flow.scan_done(cards);
        }
        self.say_blocked(part, blocked);
        if offline {
            self.say(tr("Updates couldn't be checked. Is this Mac online?"));
        }
    }

    fn show_startup(&mut self) {
        let found = self.session.startup();
        let (works, paths) = results::works(found);
        let (cards, title) = (results::startup(found, self.session.home(), cleancraft_engine::now() as i64), results::startup_title(found));
        self.works = works;
        self.paths.insert(Part::Startup, paths);
        if let Some(flow) = self.flow(Page::Performance) {
            flow.section.found = title;
            flow.scan_done(cards);
        }
    }

    fn show_tabs(&mut self) {
        let found = self.session.tabs();
        let (cards, title, note) = (results::tabs(found, cleancraft_engine::now() as i64), results::tabs_title(found), pages::no_tabs(&found.refused));
        if let Some(flow) = self.flow(Page::Browser) {
            flow.section.found = title;
            flow.section.empty_note = note;
            flow.scan_done(cards);
        }
    }

    fn show_protection(&mut self) {
        let (report, found) = (self.session.report(Part::Protection), self.session.protection());
        let (cards, title) = (results::protection(report, found, self.session.home()), results::protection_title(report, found));
        let (blocked, checked) = (report.blocked.len(), found.checked.is_some());
        let [empty_title, empty_note] = pages::nothing_found(checked);
        self.guards = results::guards(found);
        self.paths.insert(Part::Protection, results::paths(report));
        if let Some(flow) = self.flow(Page::Protection) {
            flow.section.found = title;
            flow.section.empty_title = empty_title.to_owned();
            flow.section.empty_note = empty_note.to_owned();
            flow.scan_done(cards);
        }
        self.count_activity();
        self.say_blocked(Part::Protection, blocked);
        if !checked {
            self.say(empty_note);
        }
    }

    fn show_cloud(&mut self) {
        let (report, seen) = (self.session.report(Part::Cloud), *self.session.cloud());
        let (cards, title) = (results::cloud(report, self.session.home()), results::cloud_title(&seen));
        let drive = self.session.drive().map(|d| (results::owner(d), results::stores(d, &seen)));
        let (blocked, found) = (report.blocked.len(), !report.items.is_empty());
        let [empty_title, empty_note] = pages::nothing_in_cloud(self.session.drives().len(), &seen);
        self.paths.insert(Part::Cloud, results::paths(report));
        if let Some(flow) = self.flow(Page::Cloud) {
            flow.section.found = title;
            (flow.section.owner, flow.section.stores) = drive.unwrap_or_default();
            flow.section.empty_title = empty_title.to_owned();
            flow.section.empty_note = empty_note.to_owned();
            flow.scan_done(cards);
        }
        self.say_blocked(Part::Cloud, blocked);
        if found && seen.unseen > 0 {
            self.say(fill("The cloud didn't list {} folders yet. Scan again to go on.", &[&seen.unseen.to_string()]));
        }
    }

    /// Without Full Disk Access a page finds less than there is, so it says so itself, with a way to change it.
    fn say_blocked(&mut self, part: Part, blocked: usize) {
        let shut = MAC && blocked > 0 && !self.session.has_disk_access();
        let text = || [fill("Without Full Disk Access, {} folders stayed unseen.", &[&blocked.to_string()]), tr("Give Access").to_owned()];
        if let Some(flow) = self.showing(part) {
            flow.section.hint = shut.then(text);
        }
        if blocked > 0 && (!shut || part == Part::Map) {
            self.say(fill("{} folders couldn't be opened. See the bell.", &[&blocked.to_string()]));
        }
    }

    /// Passes on what became of the rows: `fate` says for a page's tag whether it is done (`None`) or why not.
    fn spread(&mut self, page: Page, rows: usize, fate: impl Fn(&Self, Page, usize) -> Option<Option<String>>) {
        // More than one page may show the same thing, under different tags.
        let mut fates = Vec::new();
        for (p, flow) in &self.flows {
            let tags: Vec<usize> = match p {
                Page::DiskMap => self.leaving.iter().map(|(tag, _)| *tag).collect(),
                _ => flow.section.groups.iter().flat_map(|g| &g.items).map(|i| i.tag).collect(),
            };
            let (mut gone, mut why) = (HashSet::new(), HashMap::new());
            for tag in tags {
                match fate(self, *p, tag) {
                    Some(None) => drop(gone.insert(tag)),
                    Some(Some(reason)) => drop(why.insert(tag, reason)),
                    None => {}
                }
            }
            fates.push((*p, gone, why));
        }
        for (p, gone, why) in fates {
            if p == page {
                // Only the page that asked says why something stayed, and it waits for the last step.
                self.tally.gone.extend(gone);
                self.tally.why.extend(why);
            } else if let Some(flow) = self.flow(p) {
                settle(flow, &gone, &HashMap::new(), false);
            }
        }
        self.tally.rows += rows;
        if !self.waiting.iter().any(|j| matches!(j, Job::Work(p, _) if *p == page)) {
            self.finish_work(page);
        }
    }

    fn finish_clean(&mut self, page: Page, rows: usize) {
        let last = self.session.last_clean();
        let moved: HashSet<PathBuf> = last.map(|l| l.moved.iter().cloned().collect()).unwrap_or_default();
        let failed: HashMap<PathBuf, String> = last.into_iter().flat_map(|l| &l.failed).map(|(path, why)| (path.clone(), why.to_string())).collect();
        self.tally.bytes += last.map(|l| l.bytes).unwrap_or_default();
        self.tally.erased += last.map(|l| l.erased).unwrap_or_default();
        self.tally.stayed += failed.len();
        self.spread(page, rows, |shell, p, tag| {
            let left = || shell.leaving.iter().find(|(t, _)| *t == tag).map(|(_, path)| path.clone());
            let path = if p == Page::DiskMap { left() } else { shell.path(p, tag) }?;
            if moved.contains(&path) { Some(None) } else { failed.get(&path).cloned().map(Some) }
        });
        let map = self.session.map().filter(|_| !moved.is_empty()).map(|m| results::map(m, self.session.home()));
        if let Some((root, flow)) = map.zip(self.flow(Page::DiskMap)) {
            flow.map_changed(root);
        }
        self.count_activity();
    }

    fn finish_tune(&mut self, page: Page, rows: usize) {
        let Some(tuned) = self.session.tuned() else { return self.finish_work(page) };
        let done: HashSet<Work> = tuned.done.iter().cloned().collect();
        let failed: HashMap<Work, String> = tuned.failed.iter().map(|(work, why)| (work.clone(), why.to_string())).collect();
        self.tally.undone += failed.len();
        self.spread(page, rows, |shell, p, tag| {
            let work = shell.work(p, tag)?;
            if done.contains(&work) { Some(None) } else { failed.get(&work).cloned().map(Some) }
        });
    }

    /// After the last step the page shows how it went.
    fn finish_work(&mut self, page: Page) {
        let tally = std::mem::take(&mut self.tally);
        let ready = self.session.phase() == Phase::Ready;
        let undo = self.can_undo();
        let Some(flow) = self.flow(page) else { return };
        if matches!(page, Page::SmartCare | Page::Protection | Page::Cleanup) {
            flow.section.done_note = pages::outcome(tally.bytes.saturating_sub(tally.erased), tally.erased);
        }
        if page == Page::Cloud {
            let [removed, left] = [0, 1].map(|n| flow.section.groups.get(n).is_some_and(|g| g.items.iter().any(|i| tally.gone.contains(&i.tag))));
            flow.section.done_note = pages::cloud_note(removed, left).to_owned();
        }
        let why = tally.why.iter().map(|(tag, why)| (*tag, why.as_str())).collect();
        let finished = flow.stage == Stage::Cleaning && ready;
        for group in &mut flow.section.groups {
            group.after = waiting(group, &tally.gone);
        }
        let whole = settle(flow, &tally.gone, &why, finished);
        flow.undo = whole && undo;
        self.chime |= whole;
        if whole {
            self.news = Some(tr("The work is done").to_owned());
        }
        if tally.stayed > 0 {
            self.say(fill("{} items stayed where they were", &[&tally.stayed.to_string()]));
        } else if tally.undone > 0 {
            self.say(fill("{} tasks weren't done", &[&tally.undone.to_string()]));
        } else if !whole && tally.erased > 0 {
            self.say(fill("{} cleaned up", &[&size_text(tally.bytes)]));
        } else if !whole && tally.bytes > 0 && page != Page::Cloud {
            self.say(fill("{} moved to the Trash", &[&size_text(tally.bytes)]));
        }
    }

    /// Whether what was cleaned last still lies in the Trash.
    fn can_undo(&self) -> bool {
        let begun = self.session.begun();
        begun.is_some() && self.session.undoable().map(|(time, ..)| time) == begun
    }

    /// The question before an earlier cleanup is undone.
    fn ask_for_return(&mut self, ui: &mut Ui, body: Rect) {
        let Some(time) = self.returning else { return };
        let Some((_, _, bytes)) = self.session.undoable().filter(|(last, ..)| *last == time) else {
            self.returning = None;
            return;
        };
        let title = fill("Put {} back where it was?", &[&size_text(bytes)]);
        let note = tr("It leaves the Trash and takes up its room again. What has been made anew since isn't replaced.");
        match buton3d::pages::dialog(ui, body, &self.style, &Page::Activity.theme(), [&title, note], [tr("Cancel"), tr("Put Back")], &[]) {
            Some(Answer::Yes) => {
                self.returning = None;
                self.waiting.push_back(Job::Back(time));
                self.start_waiting();
            }
            Some(_) => self.returning = None,
            None => {}
        }
    }

    fn finish_return(&mut self) {
        let Some(restored) = self.session.restored() else { return };
        let (bytes, whole) = (size_text(restored.bytes()), !restored.back.is_empty());
        // The reason most of them share.
        let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
        restored.failed.iter().for_each(|(_, why)| *reasons.entry(why.to_string()).or_default() += 1);
        let why = reasons.into_iter().max_by_key(|(_, n)| *n).map(|(why, _)| why);
        let text = match why {
            None => fill("{} is back where it was", &[&bytes]),
            Some(why) if whole => fill("{} is back. {} items couldn't go back: {}", &[&bytes, &restored.failed.len().to_string(), tr(&why)]),
            Some(why) => fill("Nothing could go back: {}", &[tr(&why)]),
        };
        for (_, flow) in &mut self.flows {
            if std::mem::take(&mut flow.undo) && whole && flow.stage == Stage::Done {
                flow.restart();
            }
        }
        self.say(text);
        self.count_activity();
    }

    fn count_activity(&mut self) {
        self.activity.back = self.session.undoable().map(|(time, count, bytes)| {
            let ago = results::ago(cleancraft_engine::now().saturating_sub(time) as i64);
            [fill("Put Back {}", &[&size_text(bytes)]), format!("{} · {}", fill("Last cleanup: {}", &[&ago]), fill("{} items", &[&count.to_string()]))]
        });
        let (storage, month, line) = results::cleaned(self.session.history(), cleancraft_engine::now());
        let watch = self.session.watch();
        (self.activity.scanned, self.activity.threats) = (watch.checked, results::threats(&watch.threats, cleancraft_engine::now()));
        self.activity.words[2] = if watch.threats.is_empty() { tr("Nothing had to be removed so far") } else { tr("Last removed") }.to_owned();
        self.activity.storage = storage;
        self.activity.clouds = results::clouds(self.session.freed());
        let saved = results::time_saved(self.session.history(), self.session.freed(), cleancraft_engine::now());
        (self.activity.minutes, self.activity.month_minutes) = (saved.all, saved.month);
        (self.activity.months, self.activity.history) = saved.months.into_iter().map(|(name, minutes)| (name.to_owned(), minutes)).unzip();
        self.activity.month_bytes = month;
        self.activity.since = line;
    }

    // ---- Around the pages ----

    fn tips(&self) -> Vec<(Theme, Icon, String, String, Tip)> {
        let map = self.session.map().into_iter().flat_map(|m| &m.blocked);
        let blocked: HashSet<_> = [Part::Care, Part::Cleanup, Part::Clutter, Part::Apps, Part::Protection, Part::Cloud]
            .iter()
            .flat_map(|p| &self.session.report(*p).blocked)
            .chain(map)
            .collect();
        let mut tips = Vec::new();
        match self.session.renewal() {
            Renewal::Ready(version) | Renewal::Failed(version, _) => {
                let note = tr("Click to install and reopen.").to_owned();
                tips.push((Theme::BLUE, Icon::Down, fill("CleanCraft {} is here", &[version]), note, Tip::Renew));
            }
            Renewal::Loading(version) => {
                let note = tr("CleanCraft opens again when it is done.").to_owned();
                tips.push((Theme::BLUE, Icon::Down, fill("Installing CleanCraft {}…", &[version]), note, Tip::Settings));
            }
            _ => {}
        }
        if !blocked.is_empty() {
            let note = fill("{} folders couldn't be opened.", &[&blocked.len().to_string()]);
            // Elsewhere no switch opens them: they belong to the system or to somebody else.
            let (title, tip) = if MAC { (tr("Give Full Disk Access"), Tip::DiskAccess) } else { (tr("Some folders stay closed"), Tip::Nothing) };
            tips.push((Theme::ORANGE, Icon::Lock, title.to_owned(), note, tip));
        }
        if self.session.last_clean().is_some_and(|l| l.apps_guarded) {
            let note = tr("Turn on CleanCraft under App Management.").to_owned();
            tips.push((Theme::BLUE, Icon::Lock, tr("Allow removing apps").to_owned(), note, Tip::AppManagement));
        }
        if self.session.report(Part::Clutter).photos == Access::Refused {
            let note = tr("Turn on CleanCraft under Photos to find similar pictures there too.").to_owned();
            tips.push((Theme::BLUE, Icon::Photo, tr("Look into the Photos app").to_owned(), note, Tip::Photos));
        }
        // Whichever scan saw the Trash.
        let trash = [Part::Care, Part::Cleanup].map(|p| self.session.report(p).total(Category::Trash)).into_iter().max().unwrap_or_default();
        if trash > 0 {
            let note = fill("{} is waiting in the Trash.", &[&size_text(trash)]);
            tips.push((Theme::GREEN, Icon::Crate, tr("Empty the Trash").to_owned(), note, Tip::OpenTrash));
        }
        if Page::Cleanup.ready() && ![Part::Care, Part::Cleanup].iter().any(|p| self.paths.contains_key(p)) {
            tips.push((Theme::GREEN, Icon::Search, tr("Scan your Mac").to_owned(), tr("See which files you don't need.").to_owned(), Tip::Cleanup));
        }
        if tips.is_empty() {
            tips.push((Theme::GREEN, Icon::Check, tr("Nothing to suggest").to_owned(), tr("New suggestions appear here.").to_owned(), Tip::Nothing));
        }
        tips
    }

    fn bell(&mut self, ui: &mut Ui, window: Rect, body: Rect) {
        let place = Rect::from_min_size(body.right_top() + vec2(-48.0, 12.0), vec2(32.0, 32.0));
        let dot = self.newer().map(|_| Theme::ORANGE.accent);
        if at(ui, "bell", place, GlassButton::new(Icon::Bell, tr("Suggestions")).dot(dot)) {
            self.tips = !self.tips;
        }
        if at(ui, "settings", place.translate(vec2(-40.0, 0.0)), GlassButton::new(Icon::Nut, tr("Settings"))) {
            self.open_settings();
        }
        if !self.tips {
            return;
        }
        let tips = self.tips();
        let rows: Vec<Row> = tips.iter().map(|(theme, icon, title, note, _)| Row { theme: *theme, icon: *icon, title, note }).collect();
        let corner = body.right_top() + vec2(-16.0, 54.0);
        let Some(hit) = buton3d::pages::popover(ui, window, corner, &self.style, &self.page.theme(), tr("Suggestions"), &rows) else { return };
        self.tips = false;
        match hit.and_then(|i| tips.get(i)).map(|t| t.4) {
            Some(Tip::DiskAccess) => self.dispatch(Command::OpenDiskAccess),
            Some(Tip::OpenTrash) => self.dispatch(Command::OpenTrash),
            Some(Tip::AppManagement) => self.dispatch(Command::OpenAppManagement),
            Some(Tip::Photos) => self.dispatch(Command::OpenPhotosAccess),
            Some(Tip::Cleanup) => self.open(Page::Cleanup),
            Some(Tip::Renew) => self.renew(),
            Some(Tip::Settings) => self.open_settings(),
            Some(Tip::Nothing) | None => {}
        }
    }

    fn show_note(&mut self, ui: &Ui, body: Rect) {
        let now = ui.input(|i| i.time);
        let managing = self.is_managing();
        let Some((text, until)) = &mut self.note else { return };
        let until = *until.get_or_insert(now + 6.0);
        if now < until {
            let mut end = body.right_bottom() - vec2(28.0, 11.0);
            if managing {
                // Beside the sum at the bottom, where the manager has nothing.
                let wide = |s: &str| ui.painter().layout_no_wrap(s.to_owned(), theme::font("medium", 13.0), Color32::WHITE).size().x;
                let back = if self.hidden.is_some() { wide(tr("Put Back")) + 12.0 } else { 0.0 };
                end = body.left_bottom() + vec2(112.0 + wide(text) + back, -43.0);
            }
            // The manager is white.
            let (ink, soft) = if managing { (Color32::from_gray(60), Color32::from_gray(150)) } else { (Color32::WHITE, Color32::from_white_alpha(140)) };
            let mut back = false;
            if self.hidden.is_some() {
                let rect = ui.painter().text(end, Align2::RIGHT_CENTER, tr("Put Back"), theme::font("semibold", 13.0), ink);
                ui.painter().hline(rect.x_range(), rect.bottom(), (1.0, soft));
                let button = ui.interact(rect.expand(5.0), egui::Id::unique("put-back"), Sense::click());
                back = button.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
                end.x = rect.left() - 12.0;
            }
            ui.painter().text(end, Align2::RIGHT_CENTER, text, theme::font("medium", 13.0), ink);
            if back {
                return self.put_back();
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(until - now));
        } else {
            self.note = None;
        }
    }

    /// A black screen for wiping the display. Only a click or Esc does something.
    fn wipe_screen(&mut self, ui: &Ui, window: Rect) {
        let (paint, middle) = (ui.painter(), window.center());
        paint.rect_filled(window, 0.0, Color32::BLACK);
        paint.text(middle, Align2::CENTER_CENTER, tr("You can wipe your screen"), theme::font("light", 32.0), Color32::from_white_alpha(120));
        let hint = tr("Hold Esc for a second to leave, or the mouse button for three");
        paint.text(middle + vec2(0.0, 40.0), Align2::CENTER_CENTER, hint, theme::font("regular", 15.0), Color32::from_white_alpha(80));
        // One touch of the cloth must not end it.
        let (now, esc, mouse) = ui.input(|i| (i.time, i.key_down(egui::Key::Escape), i.pointer.primary_down()));
        let Some(wipe) = &mut self.wipe else { return };
        if !esc && !mouse {
            wipe.held = None;
            return;
        }
        let share = (now - *wipe.held.get_or_insert(now)) / if esc { 1.0 } else { 3.0 };
        let bar = Rect::from_center_size(middle + vec2(0.0, 74.0), vec2(160.0, 4.0));
        paint.rect_filled(bar, 2.0, Color32::from_white_alpha(30));
        paint.rect_filled(bar.with_max_x(bar.left() + bar.width() * share.min(1.0) as f32), 2.0, Color32::from_white_alpha(150));
        ui.ctx().request_repaint();
        if share >= 1.0 {
            ui.ctx().send_viewport_cmd(ViewportCommand::Fullscreen(wipe.was_full));
            self.wipe = None;
            self.say(tr("Your screen is shining!"));
        }
    }

    /// Whether the screen is black for wiping: then no key may do anything outside CleanCraft either.
    pub fn is_wiping(&self) -> bool {
        self.wipe.is_some()
    }
}

/// The black screen while somebody wipes it.
struct Wipe {
    /// The window filled the screen before.
    was_full: bool,
    /// Since when the key that ends it is held, in egui's seconds.
    held: Option<f64>,
}

/// Files first and then everything else, so that macOS asks for the password once: the tasks that need it run with the
/// files that do.
fn with_one_password(steps: Vec<Step>) -> Vec<Step> {
    let (mut paths, mut works) = (Vec::new(), Vec::new());
    for step in steps {
        match step {
            Step::Clean(more, _) => paths.extend(more),
            Step::Tune(more) => works.extend(more),
        }
    }
    let needy = |w: &Work| if let Work::Run(task) = w { Some(*task).filter(|t| t.needs_password()) } else { None };
    let tasks = if paths.is_empty() { Vec::new() } else { works.iter().filter_map(needy).collect() };
    let files = (!paths.is_empty() || works.is_empty()).then_some(Step::Clean(paths, tasks));
    files.into_iter().chain((!works.is_empty()).then_some(Step::Tune(works))).collect()
}

/// How far Smart Care's scan is when its card `turn` is `part` done. Some cards take longer than others.
fn shares(turn: usize, part: f32) -> f32 {
    const TIMES: [f32; Care::ALL.len()] = [5.0, 3.0, 1.0, 2.0, 1.0];
    let past: f32 = TIMES.iter().take(turn).sum();
    let now = TIMES.get(turn).copied().unwrap_or_default();
    (past + now * part.min(1.0)) / TIMES.iter().sum::<f32>()
}

/// How much of what went still takes up room, because it lies in the Trash.
fn waiting(group: &buton3d::pages::Group, gone: &HashSet<usize>) -> String {
    let moved: u64 = group.items.iter().filter(|i| gone.contains(&i.tag) && !i.forever && !i.no_file).map(|i| i.bytes).sum();
    if moved > 0 { fill("{} in the Trash", &[&size_text(moved)]) } else { String::new() }
}

/// Brings a page up to date after a cleanup. True when it now shows that the cleanup is finished.
fn settle(flow: &mut Flow, gone: &HashSet<usize>, why: &HashMap<usize, &str>, finished: bool) -> bool {
    // What was asked for but stayed must not count as cleaned.
    let asked: Vec<(usize, usize)> = if finished { flow.targets().iter().map(|(card, i)| (*card, i.tag)).collect() } else { Vec::new() };
    let stayed: HashSet<usize> = asked.iter().map(|a| a.1).filter(|t| !gone.contains(t)).collect();
    if finished {
        let mut missed = BTreeMap::new();
        asked.iter().filter(|a| stayed.contains(&a.1)).for_each(|a| *missed.entry(a.0).or_insert(0) += 1);
        flow.missed = missed.into_iter().collect();
    }
    // An update has the path of its app, but nothing happened to it.
    for item in flow.section.groups.iter_mut().filter(|g| !g.opens).flat_map(|g| &mut g.items) {
        if let Some(why) = why.get(&item.tag) {
            item.detail = tr(why).to_owned();
            item.smart = false;
            item.picked = false;
        }
        item.picked &= !stayed.contains(&item.tag);
    }
    let whole = finished && !flow.targets().is_empty();
    if whole {
        flow.clean_done();
    }
    for group in &mut flow.section.groups {
        group.items.retain(|i| !gone.contains(&i.tag));
        // What stays for others is only shown as long as there are others.
        let sets: HashSet<usize> = group.items.iter().filter(|i| !i.locked).map(|i| i.set).collect();
        group.items.retain(|i| i.set == 0 || sets.contains(&i.set));
    }
    if whole {
        return true;
    }
    let map = flow.section.map.is_some();
    if flow.stage == Stage::Cleaning {
        // The map has no room for the reasons; the list of what was picked does.
        flow.stage = if map && !why.is_empty() { Stage::Review(0) } else { Stage::Results };
    }
    if !map && matches!(flow.stage, Stage::Results | Stage::Review(_)) && flow.section.groups.iter().all(|g| g.items.is_empty()) {
        flow.restart();
    }
    false
}

fn at(ui: &mut Ui, salt: &str, place: Rect, widget: impl egui::Widget) -> bool {
    ui.scope_builder(UiBuilder::new().max_rect(place).id_salt(salt), |ui| ui.add(widget)).inner.clicked()
}

/// The way back from a tool's page.
fn back(ui: &mut Ui, body: Rect) -> bool {
    let extra = ((body.size() - egui::Vec2::from(buton3d::pages::PAGE)) / 2.0).max(egui::Vec2::ZERO);
    let place = Rect::from_min_size(body.min + extra + vec2(272.0, 18.0), vec2(34.0, 34.0));
    at(ui, "back", place, GlassButton::new(Icon::Back, tr("Back to My Tools")))
}

/// The top edge moves the window, as a title bar would. Controls drawn later stay on top of it.
fn drag_strip(ui: &Ui, window: Rect) {
    let strip = Rect::from_min_max(window.min, pos2(window.right(), window.top() + theme::TITLE_ROOM));
    let r = ui.interact(strip, egui::Id::unique("drag_strip"), Sense::click_and_drag());
    if r.double_clicked() {
        let large = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!large));
    } else if r.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

#[cfg(test)]
mod tests;
