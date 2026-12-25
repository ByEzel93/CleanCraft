//! L2: the egui shell. Pages come from the design crate, `buton3d`; this layer feeds them what the
//! session found and turns what the person does into commands. It never changes the session directly.
pub mod i18n;
mod pages;
mod results;
mod theme;

use crate::i18n::{fill, tr};
use crate::pages::{Goal, Page};
pub use crate::theme::{OVERHANG, font};
use buton3d::pages::{Activity, Carousel, Control, Event, Flow, Place, Row, Slot, Stage, Style, Tools, size_text};
use buton3d::widgets::GlassButton;
use buton3d::{Icon, Theme};
use cleancraft_core::Category;
use cleancraft_engine::{Command, Look, Part, Phase, Picture, Session, Work};
use egui::load::SizedTexture;
use egui::{Align2, Color32, Rect, Sense, TextureHandle, Ui, UiBuilder, ViewportCommand, pos2, vec2};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

/// Work a page asked for.
enum Job {
    Scan(Part),
    Work(Page, Step),
}

/// A page's work is done in the order of its cards, so files and other things may take turns.
enum Step {
    /// Move these to the Trash.
    Clean(Vec<PathBuf>),
    Tune(Vec<Work>),
}

#[derive(Clone, Copy)]
enum Running {
    Scan(Part),
    /// A step of a page's work, and how many rows it covers.
    Clean(Page, usize),
    Tune(Page, usize),
}

impl Running {
    /// The page whose work it is.
    fn page(self) -> Option<Page> {
        match self {
            Self::Scan(_) => None,
            Self::Clean(page, _) | Self::Tune(page, _) => Some(page),
        }
    }
}

/// What the finished steps of a page's work did.
#[derive(Default)]
struct Tally {
    rows: usize,
    /// Tags of rows that are done, and why others aren't.
    gone: HashSet<usize>,
    why: HashMap<usize, String>,
    /// What went to the Trash, and how many files didn't.
    bytes: u64,
    stayed: usize,
    /// Tasks that didn't finish.
    undone: usize,
}

/// What a suggestion under the bell does.
#[derive(Clone, Copy)]
enum Tip {
    DiskAccess,
    OpenTrash,
    /// Let this app remove others.
    AppManagement,
    Cleanup,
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

pub struct Shell {
    ctx: egui::Context,
    session: Session,
    style: Style,
    /// Where the round button goes. At the `Edge` it hangs into a clear band, `OVERHANG` high, under the page.
    pub place: Place,
    page: Page,
    flows: Vec<(Page, Flow)>,
    tools: Tools,
    goals: Vec<Goal>,
    browser: Carousel,
    activity: Activity,
    /// The paths of each part's last scan; a row's tag is its place here. The Disk Map knows its own.
    paths: HashMap<Part, Vec<PathBuf>>,
    /// What the rows of the Performance page do, by tag.
    works: Vec<Work>,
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
    /// Starts one by one, as soon as the session is free.
    waiting: VecDeque<Job>,
    running: Option<Running>,
    tally: Tally,
    tips: bool,
    /// The black screen is on; holds whether the window was full screen before.
    wipe: Option<bool>,
    /// A short message, and when it goes away once it has been drawn.
    note: Option<(String, Option<f64>)>,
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
                flow.section.groups = results::summary(session.report(Part::Cleanup), session.home(), 0);
            }
        }
        let mut browser = pages::browser();
        browser.button.band = OVERHANG;
        let (tools, goals) = pages::tools();
        let tops = vec![PathBuf::from("/"), session.home().to_path_buf()];
        let mut shell = Self {
            ctx: ctx.clone(),
            session,
            style: theme::style(),
            place: Place::Edge,
            page: Page::default(),
            flows,
            tools,
            goals,
            browser,
            activity: pages::activity(),
            paths: HashMap::new(),
            works: Vec::new(),
            guards: Vec::new(),
            tops,
            top: 0,
            asking: false,
            leaving: Vec::new(),
            pictures: Pictures::default(),
            waiting: VecDeque::new(),
            running: None,
            tally: Tally::default(),
            tips: false,
            wipe: None,
            note: None,
        };
        shell.count_activity();
        shell.start_map_at(1);
        shell.find_drives();
        shell
    }

    /// Lets the Disk Map start with the whole disk instead of the home folder.
    pub fn map_the_disk(&mut self) {
        self.start_map_at(0);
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
            let icon = if folder.parent() == Some("/Volumes".as_ref()) { Icon::Disk } else { Icon::Folder };
            if let Some(Control::Picker { options, .. }) = self.flow(Page::DiskMap).and_then(|f| f.section.control.as_mut()) {
                options.insert(nth, (icon, name));
            }
            self.tops.push(folder);
        }
        self.start_map_at(nth);
    }

    pub fn phase(&self) -> Phase {
        self.session.phase()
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
        // More than one page can show the same scan.
        for (_, flow) in self.flows.iter_mut().filter(|(p, _)| p.part() == Some(part)) {
            flow.start_scan();
        }
    }

    /// Opens a card's list on the open page, by its place from 1; 0 is the one with the biggest files.
    pub fn show_list(&mut self, nth: usize) {
        let page = self.page;
        if let Some(flow) = self.flow(page) {
            let biggest = flow.section.groups.iter().enumerate().max_by_key(|(_, g)| g.bytes()).map_or(0, |(i, _)| i);
            flow.stage = Stage::Review(nth.checked_sub(1).unwrap_or(biggest));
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

    /// What a row does if it isn't a file to move to the Trash.
    fn work(&self, page: Page, tag: usize) -> Option<Work> {
        match page {
            Page::SmartCare => results::task(tag),
            Page::Performance => self.works.get(tag).cloned(),
            Page::Protection => self.guards.get(tag.checked_sub(results::TASKS)?).map(|g| g.0.clone()),
            _ => None,
        }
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
        self.note = Some((text.into(), None));
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.follow_work();
        let window = ui.max_rect();
        if self.wipe.is_some() {
            self.wipe_screen(ui, window);
            return;
        }
        let place = self.place;
        let body = if place == Place::Edge { window.with_max_y(window.bottom() - OVERHANG) } else { window };
        self.style.corner = if place == Place::Inside { 0.0 } else { theme::WINDOW_RADIUS };
        if let Some(button) = self.round_button() {
            button.place = place;
        }
        buton3d::pages::backdrop_rounded(ui, body, &self.page.theme(), self.style.corner);
        drag_strip(ui, body);
        self.sidebar(ui, body);
        self.show_page(ui, body);
        self.bell(ui, window, body);
        self.show_note(ui, body);
    }

    /// The open page's round button, if it has one. While it is `Detached` the app draws it, from its `face`.
    pub fn round_button(&mut self) -> Option<&mut Slot> {
        let page = self.page;
        if self.wipe.is_some() {
            return None;
        }
        if page == Page::Browser { Some(&mut self.browser.button) } else { self.flow(page).map(|f| &mut f.button) }
    }

    fn sidebar(&mut self, ui: &mut Ui, body: Rect) {
        let rows = Page::SIDEBAR.map(|p| (p.theme(), p.label(), p == Page::Tools));
        let shown = if matches!(self.page, Page::Mail | Page::Browser) { Page::Tools } else { self.page };
        let picked = Page::SIDEBAR.iter().position(|p| *p == shown).unwrap_or(0);
        if let Some(page) = buton3d::pages::sidebar(ui, body, &self.style, &rows, picked, 2).and_then(|i| Page::SIDEBAR.get(i)) {
            self.open(*page);
        }
    }

    fn show_page(&mut self, ui: &mut Ui, body: Rect) {
        match self.page {
            Page::Tools => {
                let goal = self.tools.show(ui, body, &self.style).and_then(|i| self.goals.get(i).copied());
                if let Some(goal) = goal {
                    self.reach(ui, goal);
                }
            }
            Page::Activity => {
                if let Some(card) = self.activity.show(ui, body, &self.style) {
                    self.open(match card {
                        0 => Page::SmartCare,
                        2 => Page::Protection,
                        3 => Page::Cloud,
                        _ => Page::Cleanup,
                    });
                }
            }
            Page::Browser => {
                if self.browser.show(ui, body, &self.style).is_some() {
                    self.open(Page::Tools);
                }
            }
            page => {
                let Some((_, flow)) = self.flows.iter_mut().find(|(p, _)| *p == page) else { return };
                let event = flow.show(ui, body, &self.style);
                if page == Page::Mail && back(ui, body) {
                    self.open(Page::Tools);
                }
                if let Some(event) = event {
                    self.react(page, event);
                }
            }
        }
    }

    fn reach(&mut self, ui: &Ui, goal: Goal) {
        match goal {
            Goal::Open(page) => self.open(page),
            Goal::Scan(page) => {
                self.open(page);
                if self.flow(page).is_some_and(|f| !matches!(f.stage, Stage::Scanning | Stage::Cleaning)) {
                    self.scan();
                }
            }
            Goal::Wipe => {
                self.wipe = Some(ui.input(|i| i.viewport().fullscreen.unwrap_or(false)));
                ui.ctx().send_viewport_cmd(ViewportCommand::Fullscreen(true));
            }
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
            Event::Reveal(tag) => {
                if let Some(path) = self.path(page, tag) {
                    self.dispatch(Command::Reveal(path));
                }
            }
            Event::ControlChanged => {
                if let Some(Control::Options { rows, .. }) = self.flow(page).and_then(|f| f.section.control.as_ref()) {
                    let on = |nth: usize| rows.get(nth).is_some_and(|r| r.2);
                    let look = Look { deep: on(0), mail: on(1), disks: on(2) };
                    return self.dispatch(Command::LookFor(look));
                }
                let picked = self.flow(page).and_then(|f| f.section.control.as_ref()).map(|c| match c {
                    Control::Picker { picked, .. } | Control::Accounts { picked, .. } => *picked,
                    Control::Options { .. } => 0,
                });
                match (page, picked) {
                    (Page::Clutter, Some(picked)) => self.dispatch(Command::LookIn(Part::Clutter, pages::clutter_folder(self.session.home(), picked))),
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
            Event::Restarted => {}
        }
        self.start_waiting();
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
                    Some(Step::Clean(paths)) => paths.push(path),
                    _ => steps.push(Step::Clean(vec![path])),
                }
            }
        }
        if steps.is_empty() {
            // Nothing to do, but the page waits for an end.
            steps.push(Step::Clean(Vec::new()));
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

    fn follow_work(&mut self) {
        if self.session.poll() {
            match self.running.take() {
                Some(Running::Scan(part)) => self.finish_scan(part),
                Some(Running::Clean(page, rows)) => self.finish_clean(page, rows),
                Some(Running::Tune(page, rows)) => self.finish_tune(page, rows),
                None => {}
            }
            if let Some(error) = self.session.error() {
                self.say(tr(error).to_owned());
            }
        }
        self.start_waiting();
        self.show_progress();
    }

    fn start_waiting(&mut self) {
        if self.running.is_some() {
            return;
        }
        match self.waiting.pop_front() {
            Some(Job::Scan(part)) => {
                self.dispatch(Command::Scan(part));
                self.running = Some(Running::Scan(part));
            }
            Some(Job::Work(page, step)) => {
                let running = match step {
                    Step::Clean(paths) => {
                        let rows = paths.len();
                        if let Some(part) = page.part() {
                            self.dispatch(Command::Select(part, paths));
                            self.dispatch(Command::Clean(part));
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
        match self.running {
            Some(Running::Scan(part)) => {
                for (_, flow) in self.flows.iter_mut().filter(|(p, f)| p.part() == Some(part) && f.stage == Stage::Scanning) {
                    flow.progress = (done as f32 / total.max(1) as f32).min(1.0);
                }
            }
            Some(Running::Clean(page, _) | Running::Tune(page, _)) => {
                let done = self.tally.rows + done;
                if let Some(flow) = self.flow(page).filter(|f| f.stage == Stage::Cleaning) {
                    let mut counts: Vec<(usize, usize)> = Vec::new();
                    for (group, _) in flow.targets() {
                        match counts.last_mut() {
                            Some((g, n)) if *g == group => *n += 1,
                            _ => counts.push((group, 1)),
                        }
                    }
                    flow.progress = paced(counts.into_iter().map(|c| c.1), done);
                }
            }
            None => {}
        }
    }

    /// Back to the start on every page that still shows this part's scan.
    fn leave_scan(&mut self, part: Part) {
        for (_, flow) in self.flows.iter_mut().filter(|(p, f)| p.part() == Some(part) && f.stage == Stage::Scanning) {
            flow.restart();
        }
    }

    fn finish_scan(&mut self, part: Part) {
        if self.session.phase() != Phase::Ready {
            // Stopped. A new scan may already be waiting; then the pages keep showing one.
            if !self.waiting.iter().any(|j| matches!(j, Job::Scan(p) if *p == part)) {
                self.leave_scan(part);
            }
            return;
        }
        if part == Part::Startup {
            return self.show_startup();
        }
        if part == Part::Protection {
            return self.show_protection();
        }
        if part == Part::Cloud {
            return self.show_cloud();
        }
        if part == Part::Map {
            let Some(map) = self.session.map() else { return };
            let (blocked, root) = (map.blocked.len(), results::map(map, self.session.home()));
            if let Some(flow) = self.flow(Page::DiskMap) {
                flow.map_done(root);
            }
            return self.say_blocked(blocked);
        }
        let (report, home, now) = (self.session.report(part), self.session.home(), cleancraft_engine::now() as i64);
        self.paths.insert(part, results::paths(report));
        if part == Part::Clutter {
            self.pictures = Pictures::default();
        }
        for (page, flow) in self.flows.iter_mut().filter(|(p, _)| p.part() == Some(part)) {
            flow.scan_done(match page {
                Page::SmartCare => results::summary(report, home, now),
                Page::Applications => results::apps(report, home, now),
                Page::Clutter => results::clutter(report, home, now, |p| self.pictures.show(&self.ctx, p)),
                _ => results::groups(report, home),
            });
        }
        let (blocked, offline) = (report.blocked.len(), report.offline);
        self.say_blocked(blocked);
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
        self.say_blocked(blocked);
        if !checked {
            self.say(empty_note);
        }
    }

    fn show_cloud(&mut self) {
        let (report, seen) = (self.session.report(Part::Cloud), *self.session.cloud());
        let (cards, title) = (results::cloud(report, self.session.home(), cleancraft_engine::now() as i64), results::cloud_title(report));
        let (blocked, found) = (report.blocked.len(), !report.items.is_empty());
        let [empty_title, empty_note] = pages::nothing_in_cloud(self.session.drives().len(), &seen);
        self.paths.insert(Part::Cloud, results::paths(report));
        if let Some(flow) = self.flow(Page::Cloud) {
            flow.section.found = title;
            flow.section.empty_title = empty_title.to_owned();
            flow.section.empty_note = empty_note.to_owned();
            flow.scan_done(cards);
        }
        self.say_blocked(blocked);
        if found && seen.unseen > 0 {
            self.say(fill("The cloud didn't list {} folders yet. Scan again to go on.", &[&seen.unseen.to_string()]));
        }
    }

    fn say_blocked(&mut self, blocked: usize) {
        if blocked > 0 {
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
        let Some(flow) = self.flow(page) else { return };
        if matches!(page, Page::SmartCare | Page::Protection) {
            flow.section.done_note = pages::done_note(tally.bytes > 0).to_owned();
        }
        if page == Page::Cloud {
            let [removed, left] = [0, 1].map(|n| flow.section.groups.get(n).is_some_and(|g| g.items.iter().any(|i| tally.gone.contains(&i.tag))));
            flow.section.done_note = pages::cloud_note(removed, left).to_owned();
        }
        let why = tally.why.iter().map(|(tag, why)| (*tag, why.as_str())).collect();
        let finished = flow.stage == Stage::Cleaning && ready;
        let whole = settle(flow, &tally.gone, &why, finished);
        if tally.stayed > 0 {
            self.say(fill("{} items stayed where they were", &[&tally.stayed.to_string()]));
        } else if tally.undone > 0 {
            self.say(fill("{} tasks weren't done", &[&tally.undone.to_string()]));
        } else if !whole && tally.bytes > 0 && page != Page::Cloud {
            self.say(fill("{} moved to the Trash", &[&size_text(tally.bytes)]));
        }
    }

    fn count_activity(&mut self) {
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
        let report = self.session.report(Part::Cleanup);
        let map = self.session.map().into_iter().flat_map(|m| &m.blocked);
        let blocked: HashSet<_> = [Part::Cleanup, Part::Clutter, Part::Apps, Part::Protection, Part::Cloud]
            .iter()
            .flat_map(|p| &self.session.report(*p).blocked)
            .chain(map)
            .collect();
        let mut tips = Vec::new();
        if !blocked.is_empty() {
            let note = fill("{} folders couldn't be opened.", &[&blocked.len().to_string()]);
            tips.push((Theme::ORANGE, Icon::Lock, tr("Give Full Disk Access").to_owned(), note, Tip::DiskAccess));
        }
        if self.session.last_clean().is_some_and(|l| l.apps_guarded) {
            let note = tr("Turn on CleanCraft under App Management.").to_owned();
            tips.push((Theme::BLUE, Icon::Lock, tr("Allow removing apps").to_owned(), note, Tip::AppManagement));
        }
        let trash = report.total(Category::Trash);
        if trash > 0 {
            let note = fill("{} is waiting in the Trash.", &[&size_text(trash)]);
            tips.push((Theme::GREEN, Icon::Crate, tr("Empty the Trash").to_owned(), note, Tip::OpenTrash));
        }
        if self.session.phase() == Phase::Idle {
            tips.push((Theme::GREEN, Icon::Search, tr("Scan your Mac").to_owned(), tr("See which files you don't need.").to_owned(), Tip::Cleanup));
        }
        if tips.is_empty() {
            tips.push((Theme::GREEN, Icon::Check, tr("Nothing to suggest").to_owned(), tr("New suggestions appear here.").to_owned(), Tip::Nothing));
        }
        tips
    }

    fn bell(&mut self, ui: &mut Ui, window: Rect, body: Rect) {
        let place = Rect::from_min_size(body.right_top() + vec2(-48.0, 12.0), vec2(32.0, 32.0));
        if at(ui, "bell", place, GlassButton::new(Icon::Bell, tr("Suggestions"))) {
            self.tips = !self.tips;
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
            Some(Tip::Cleanup) => self.open(Page::Cleanup),
            Some(Tip::Nothing) | None => {}
        }
    }

    fn show_note(&mut self, ui: &Ui, body: Rect) {
        let now = ui.input(|i| i.time);
        let Some((text, until)) = &mut self.note else { return };
        let until = *until.get_or_insert(now + 6.0);
        if now < until {
            ui.painter().text(body.right_bottom() - vec2(28.0, 11.0), Align2::RIGHT_CENTER, text, theme::font("medium", 13.0), Color32::WHITE);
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
        let hint = tr("Click or press Esc to leave");
        paint.text(middle + vec2(0.0, 40.0), Align2::CENTER_CENTER, hint, theme::font("regular", 15.0), Color32::from_white_alpha(80));
        let clicked = ui.interact(window, egui::Id::unique("wipe"), Sense::click()).clicked();
        if clicked || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            let was_full = self.wipe.take().unwrap_or(false);
            ui.ctx().send_viewport_cmd(ViewportCommand::Fullscreen(was_full));
        }
    }
}

/// Progress for a page that gives each of its groups an equal share of the ring, though they hold
/// different numbers of items: a group is ticked off exactly when its last item is done.
fn paced(counts: impl ExactSizeIterator<Item = usize>, done: usize) -> f32 {
    let groups = counts.len().max(1) as f32;
    let mut left = done;
    for (nth, count) in counts.enumerate() {
        if left < count {
            return (nth as f32 + left as f32 / count as f32) / groups;
        }
        left -= count;
    }
    1.0
}

/// Brings a page up to date after a cleanup. True when it now shows that the cleanup is finished.
fn settle(flow: &mut Flow, gone: &HashSet<usize>, why: &HashMap<usize, &str>, finished: bool) -> bool {
    // What was asked for but stayed must not count as cleaned.
    let stayed: HashSet<usize> = if finished { flow.targets().iter().map(|(_, i)| i.tag).filter(|t| !gone.contains(t)).collect() } else { HashSet::new() };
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
