use super::*;
#[cfg(target_os = "macos")]
use cleancraft_core::protection::Depth;
use cleancraft_engine::Look;
use egui::{Event as Input, Key, PointerButton, Pos2};
use std::time::Duration;

/// Drives the shell without a window: draws frames, clicks and presses keys.
struct Robot {
    ctx: egui::Context,
    shell: Shell,
    time: f64,
    focused: bool,
    next_frame: Duration,
    /// What the last frame drew.
    drawn: Vec<egui::epaint::ClippedShape>,
    _home: tempfile::TempDir,
}

const FILES: [&str; 4] = ["Library/Caches/com.example.a/x", "Library/Logs/old.log", "Library/Caches/Homebrew/bottle", ".Trash/thrown"];
const MIDDLE: f32 = 600.0;

impl Robot {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        for file in FILES {
            let path = home.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, [1; 9000]).unwrap();
        }
        let ctx = egui::Context::default();
        let shell = Shell::new(&ctx, cleancraft_engine::real_path(home.path()).unwrap());
        let mut robot = Self { ctx, shell, time: 0.0, focused: true, next_frame: Duration::ZERO, drawn: Vec::new(), _home: home };
        robot.wait(0.5);
        robot
    }

    /// While a small window is open it is drawn in place of the page: here is only one window.
    fn frame(&mut self, events: Vec<Input>) {
        self.time += 0.05;
        let size = match (self.shell.about_open(), self.shell.settings_open()) {
            (true, _) => self.shell.about_window().1,
            (_, true) if self.time > 0.1 => self.shell.settings_window().1,
            _ => vec2(1200.0, 760.0),
        };
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(self.time),
            focused: self.focused,
            events,
            ..Default::default()
        };
        let shell = &mut self.shell;
        let mut out = self.ctx.run_ui(input, |ui| match (shell.about_open(), shell.settings_open()) {
            (true, _) => shell.about_ui(ui),
            (_, true) => shell.settings_ui(ui),
            _ => shell.ui(ui),
        });
        out.textures_delta.clear();
        self.next_frame = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        self.drawn = out.shapes;
    }

    fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds / 0.05).ceil() as usize {
            self.frame(Vec::new());
        }
    }

    /// Draws until the session has finished its work.
    fn work(&mut self) {
        for _ in 0..2000 {
            self.frame(Vec::new());
            if self.shell.running.is_none() && self.shell.waiting.is_empty() {
                return self.wait(0.5);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the work did not finish");
    }

    fn click(&mut self, x: f32, y: f32) {
        let pos = pos2(x, y);
        let press = |pressed| Input::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![Input::PointerMoved(pos)]);
        self.frame(vec![press(true)]);
        self.frame(vec![press(false)]);
        self.wait(0.3);
    }

    /// Whether the last frame had this text on its own somewhere.
    fn reads(&self, text: &str) -> bool {
        self.drawn.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == text))
    }

    fn key(&mut self, key: Key) {
        self.frame(vec![Input::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        self.wait(0.1);
    }

    /// The round button, on the half of it that hangs under the page.
    fn round(&mut self) {
        self.click(MIDDLE, 728.0);
    }

    fn stage(&mut self, page: Page) -> Stage {
        self.shell.flow(page).unwrap().stage
    }

    fn on_disk(&self) -> bool {
        FILES.iter().all(|f| self.shell.session.home().join(f).exists())
    }
}

/// The colours of the open page drift while its window is in front. Behind other windows the app must cost nothing.
#[test]
fn pages_stop_drawing_in_the_background() {
    let mut r = Robot::new();
    r.focused = false;
    for page in Page::SIDEBAR.into_iter().chain([Page::Mail, Page::Browser]) {
        r.shell.open(page);
        r.wait(3.0);
        assert!(r.next_frame > Duration::from_secs(60), "{page:?} asks for a frame every {:?}", r.next_frame);
    }
}

#[test]
fn a_scan_fills_only_its_own_page_and_cleaning_asks_first() {
    let mut r = Robot::new();
    r.click(100.0, 152.0);
    assert_eq!(r.shell.page, Page::Cleanup);
    r.round();
    r.work();
    assert_eq!((r.stage(Page::Cleanup), r.stage(Page::SmartCare)), (Stage::Results, Stage::Intro));
    r.shell.open(Page::SmartCare);
    r.round();
    r.work();
    assert_eq!((r.stage(Page::Cleanup), r.stage(Page::SmartCare)), (Stage::Results, Stage::Results));
    // Smart Care's first card says the same about the junk as the page it stands for.
    let sums = |r: &mut Robot, page, cards: usize| {
        let groups = &r.shell.flow(page).unwrap().section.groups;
        groups.iter().take(cards).fold([0; 3], |[n, all, picked], g| [n + g.picked().count() as u64, all + g.bytes(), picked + g.picked_bytes()])
    };
    let junk = sums(&mut r, Page::Cleanup, usize::MAX);
    assert_eq!((junk[0], junk), (4, sums(&mut r, Page::SmartCare, 1)));

    // Review everything, then ask to clean: a question comes up and Esc drops it.
    r.shell.open(Page::Cleanup);
    r.wait(0.5);
    r.click(640.0, 184.0);
    assert_eq!(r.stage(Page::Cleanup), Stage::Review(0));
    r.click(1140.0, 686.0);
    assert_eq!(r.stage(Page::Cleanup), Stage::Review(0));
    r.key(Key::Escape);
    assert_eq!(r.stage(Page::Cleanup), Stage::Review(0));
    assert!(r.shell.running.is_none() && r.on_disk());
}

/// Copies in Downloads are only on Smart Care's card for My Clutter, and the row says which one stays.
#[test]
fn smart_care_shows_extra_copies() {
    let mut r = Robot::new();
    let downloads = r.shell.session.home().join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    for name in ["bill.pdf", "bill (1).pdf"] {
        std::fs::write(downloads.join(name), vec![5; 200_000]).unwrap();
    }
    r.round();
    r.work();
    let rows = |r: &mut Robot, page| -> Vec<_> { r.shell.flow(page).unwrap().section.groups.iter().map(|g| g.items.len()).collect() };
    assert_eq!(rows(&mut r, Page::SmartCare), [4, 0, 2, 0, 1]);
    assert_eq!(r.stage(Page::Cleanup), Stage::Intro);
    let row = r.shell.flow(Page::SmartCare).unwrap().section.groups[4].items[0].clone();
    assert!(row.picked && row.name == "bill (1).pdf" && row.tip.contains("bill.pdf"), "{row:?}");
    // The card's own button opens the list.
    r.click(1124.0, 608.0);
    assert_eq!(r.stage(Page::SmartCare), Stage::Review(4));
}

/// The extra pictures lie under the one that stays, and that one can't be chosen.
#[cfg(target_os = "macos")]
#[test]
fn my_clutter_shows_what_stays_next_to_what_goes() {
    let mut r = Robot::new();
    let home = r.shell.session.home().to_path_buf();
    let downloads = home.join("Downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::create_dir_all(home.join("Documents")).unwrap();
    std::fs::write(home.join("Movies.mov"), vec![1; 60_000_000]).unwrap();
    for name in ["Downloads/bill.pdf", "Downloads/bill (1).pdf", "Documents/bill.pdf"] {
        std::fs::write(home.join(name), vec![5; 200_000]).unwrap();
    }
    std::fs::write(downloads.join("Screenshot 2026-01-02 at 10.00.00.png"), vec![6; 150_000]).unwrap();
    // Two sizes of one view: bands of light that no other file has.
    for (name, size) in [("Downloads/view.bmp", 400_usize), ("Documents/view small.bmp", 300)] {
        let mut file = b"BM\0\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0".to_vec();
        file.extend([(size as i32).to_le_bytes(), (size as i32).to_le_bytes()].concat());
        file.extend([1, 0, 24, 0]);
        file.extend([0; 24]);
        for i in 0..size * size {
            let (x, y) = ((i % size) as f32 / size as f32, (i / size) as f32 / size as f32);
            file.extend([(128.0 + 100.0 * (x * 9.0).sin() * (y * 7.0).cos()) as u8; 3]);
        }
        std::fs::write(home.join(name), file).unwrap();
    }

    r.click(100.0, 392.0);
    assert_eq!(r.shell.page, Page::Clutter);
    r.round();
    r.work();
    assert_eq!((r.stage(Page::Clutter), r.stage(Page::Cleanup)), (Stage::Results, Stage::Intro));
    let rows = |r: &mut Robot, nth: usize| -> Vec<_> {
        let items = &r.shell.flow(Page::Clutter).unwrap().section.groups[nth].items;
        items.iter().map(|i| (i.name.clone(), i.detail.clone(), i.picked, i.locked, i.picture.is_some())).collect()
    };
    // `~` stands for the name of the home folder.
    let me = home.file_name().unwrap().to_string_lossy().into_owned();
    let row = |name: &str, detail: &str, picked, locked, picture| (name.to_owned(), detail.replace('~', &me), picked, locked, picture);
    assert_eq!(rows(&mut r, 0), [row("Movies.mov", "~", false, false, false)]);
    assert_eq!(rows(&mut r, 1), [], "a screenshot isn't listed twice");
    assert_eq!(rows(&mut r, 2), [row("Screenshot 2026-01-02 at 10.00.00.png", "~ › Downloads", false, false, false)]);
    assert_eq!(rows(&mut r, 4), [row("view.bmp", "Stays · ~ › Downloads", false, true, true), row("view small.bmp", "~ › Documents", false, false, true)]);
    let copies = [
        row("bill.pdf", "Stays · ~ › Documents", false, true, false),
        row("bill (1).pdf", "~ › Downloads", true, false, false),
        row("bill.pdf", "~ › Downloads", true, false, false),
    ];
    assert_eq!(rows(&mut r, 5), copies);
    let stays = r.shell.flow(Page::Clutter).unwrap().section.groups[5].items[0].tag;
    assert_eq!(r.shell.path(Page::Clutter, stays), Some(home.join("Documents/bill.pdf")));

    // "The newest" go: the one that is oldest by now stays, wherever it lies.
    let old = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    std::fs::File::options().write(true).open(home.join("Downloads/bill (1).pdf")).unwrap().set_modified(old).unwrap();
    r.shell.react(Page::Clutter, Event::Side(5, 1));
    let copies = [
        row("bill (1).pdf", "Stays · ~ › Downloads", false, true, false),
        row("bill.pdf", "~ › Documents", true, false, false),
        row("bill.pdf", "~ › Downloads", true, false, false),
    ];
    assert_eq!(rows(&mut r, 5), copies);
    assert_eq!(r.shell.flow(Page::Clutter).unwrap().section.groups[5].side, Some(1));

    // The one that stays goes with the last of the others.
    let flow = r.shell.flow(Page::Clutter).unwrap();
    let extra: HashSet<usize> = flow.section.groups[5].items[1..].iter().map(|i| i.tag).collect();
    flow.stage = Stage::Results;
    settle(flow, &extra, &HashMap::new(), false);
    assert_eq!(rows(&mut r, 5), []);
    assert_eq!(rows(&mut r, 4).len(), 2);
}

/// The arrow of a folder puts what lies in it into the list, and takes it back.
#[test]
fn a_folder_opens_in_the_list() {
    let mut r = Robot::new();
    let cache = r.shell.session.home().join("Library/Caches/com.example.big");
    std::fs::create_dir_all(cache.join("deep/er")).unwrap();
    std::fs::write(cache.join("deep/er/x"), vec![1; 90_000]).unwrap();
    std::fs::write(cache.join("deep/y"), vec![1; 9_000]).unwrap();
    std::fs::write(cache.join("z"), vec![1; 5_000]).unwrap();
    r.click(100.0, 152.0);
    r.round();
    r.work();
    let list = |r: &mut Robot| r.shell.flow(Page::Cleanup).unwrap().section.groups[0].items.clone();
    let rows = |r: &mut Robot| list(r).into_iter().filter(|i| i.set > 0).map(|i| (i.name, i.depth, i.picked, i.inside)).collect::<Vec<_>>();
    let sums = |r: &mut Robot| r.shell.flow(Page::Cleanup).unwrap().section.groups.iter().map(|g| (g.bytes(), g.picked_bytes())).collect::<Vec<_>>();
    let (before, all) = (sums(&mut r), list(&mut r).len());
    let press = |r: &mut Robot, name: &str| {
        let tag = list(r).iter().find(|i| i.name == name).unwrap().tag;
        r.shell.react(Page::Cleanup, Event::Inside(tag));
        let end = Instant::now() + Duration::from_secs(20);
        while list(r).iter().any(|i| i.detail.starts_with("Looking")) {
            assert!(Instant::now() < end, "it never opened");
            r.shell.follow_work();
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    press(&mut r, "com.example.big");
    let row = |name: &str, depth, picked, inside| (name.to_owned(), depth, picked, inside);
    let open = [row("com.example.big", 0, false, Some(true)), row("deep", 1, true, Some(false)), row("z", 1, true, None)];
    assert_eq!((rows(&mut r), sums(&mut r)), (open.to_vec(), before.clone()));
    press(&mut r, "deep");
    let deeper = [open[0].clone(), row("deep", 1, false, Some(true)), row("er", 2, true, None), row("y", 2, true, None), open[2].clone()];
    assert_eq!((rows(&mut r), sums(&mut r)), (deeper.to_vec(), before.clone()));
    // Each row still knows its file.
    let tag = list(&mut r).iter().find(|i| i.name == "er").unwrap().tag;
    assert_eq!(r.shell.path(Page::Cleanup, tag), Some(cache.join("deep/er")));
    assert!(r.shell.session.report(Part::Cleanup).items.iter().any(|i| i.path == cache.join("deep/er")));

    // Closing the outer one closes all.
    press(&mut r, "com.example.big");
    assert_eq!((list(&mut r).len(), rows(&mut r), sums(&mut r)), (all, Vec::new(), before));
    assert!(r.shell.session.report(Part::Cleanup).items.iter().all(|i| i.path == cache || !i.path.starts_with(&cache)));
    press(&mut r, "com.example.big");
    press(&mut r, "deep");
    assert_eq!(rows(&mut r), deeper);
}

/// The picker's choice counts from the next scan, and a scan waits for the one before it.
#[test]
fn parts_scan_one_after_the_other() {
    let mut r = Robot::new();
    for folder in ["Downloads", "Movies"] {
        std::fs::create_dir_all(r.shell.session.home().join(folder)).unwrap();
        std::fs::write(r.shell.session.home().join(folder).join("film.mov"), vec![1; 60_000_000 + folder.len()]).unwrap();
    }
    if let Some(Control::Picker { picked, .. }) = &mut r.shell.flow(Page::Clutter).unwrap().section.control {
        *picked = 1;
    }
    r.shell.react(Page::Clutter, Event::ControlChanged);
    r.shell.react(Page::Cleanup, Event::ScanStarted);
    r.shell.react(Page::Clutter, Event::ScanStarted);
    r.shell.react(Page::Clutter, Event::ScanStarted);
    assert_eq!((r.stage(Page::Cleanup), r.stage(Page::Clutter), r.shell.waiting.len()), (Stage::Scanning, Stage::Scanning, 1));
    // Stopping the one that waits leaves the other alone.
    r.shell.react(Page::Clutter, Event::ScanStopped);
    assert_eq!((r.stage(Page::Clutter), r.shell.waiting.len()), (Stage::Intro, 0));
    r.shell.react(Page::Clutter, Event::ScanStarted);
    r.work();
    assert_eq!((r.stage(Page::Cleanup), r.stage(Page::Clutter)), (Stage::Results, Stage::Results));
    let large: Vec<_> = r.shell.session.report(Part::Clutter).items.iter().map(|i| i.path.clone()).collect();
    assert_eq!(large, [r.shell.session.home().join("Downloads/film.mov")]);
}

/// Only the Trash of this test's own home folder is emptied.
#[cfg(target_os = "macos")]
#[test]
fn the_trash_goes_for_good_after_a_clear_question() {
    let mut r = Robot::new();
    let thrown = r.shell.session.home().join(".Trash/thrown");
    r.click(100.0, 152.0);
    r.round();
    r.work();
    let flow = r.shell.flow(Page::Cleanup).unwrap();
    for item in flow.section.groups.iter_mut().flat_map(|g| &mut g.items) {
        item.picked = item.forever;
    }
    assert_eq!(flow.targets().len(), 1);
    flow.stage = Stage::Cleaning;
    assert!(thrown.exists());
    r.shell.react(Page::Cleanup, Event::CleanStarted);
    r.work();
    assert!(!thrown.exists() && r.shell.session.home().join("Library/Logs/old.log").exists());
    let last = r.shell.session.last_clean().unwrap();
    assert!(last.erased > 0 && last.erased == last.bytes);
    // It was counted when it was moved there.
    assert_eq!(r.shell.activity.month_bytes, 0);
    assert_eq!(super::pages::outcome(0, 5), "deleted for good. That much space is free now.");
    assert_eq!(super::pages::outcome(5_000_000, 5), "cleaned up. 5 MB of it waits in the Trash.");
}

/// The files vanish between the scan and the cleanup, so nothing reaches the real Trash.
#[test]
fn a_failed_cleanup_says_why_and_counts_nothing() {
    let mut r = Robot::new();
    r.click(100.0, 152.0);
    r.round();
    r.work();
    for folder in ["Library/Caches", "Library/Logs", ".Trash"] {
        std::fs::remove_dir_all(r.shell.session.home().join(folder)).unwrap();
    }
    let flow = r.shell.flow(Page::Cleanup).unwrap();
    flow.stage = Stage::Cleaning;
    r.shell.react(Page::Cleanup, Event::CleanStarted);
    r.work();
    assert_eq!(r.stage(Page::Cleanup), Stage::Results);
    let flow = r.shell.flow(Page::Cleanup).unwrap();
    assert!(flow.targets().is_empty());
    assert_eq!(flow.section.groups[0].items[0].detail, "no longer there");
    assert_eq!(r.shell.activity.month_bytes, 0);
    assert!(r.shell.note.is_some());
}

/// What was deleted for good doesn't wait anywhere, and a task has no files.
#[test]
fn the_card_says_what_still_waits_in_the_trash() {
    let item = |tag, bytes| {
        let mut i = buton3d::pages::Item::new("x", "", bytes);
        i.tag = tag;
        i
    };
    let (mut thrown, mut task) = (item(1, 7_000_000), item(2, 9_000_000));
    (thrown.forever, task.no_file) = (true, true);
    let group = buton3d::pages::Group::new(Icon::Trash, "A", "", "Clean", vec![item(0, 5_000_000), thrown, task, item(3, 1_000_000)]);
    assert_eq!(super::waiting(&group, &HashSet::from([0, 1, 2])), "5 MB in the Trash");
    assert_eq!(super::waiting(&group, &HashSet::from([1, 2])), "");
}

#[test]
fn a_finished_cleanup_counts_only_what_moved() {
    let item = |tag, bytes| {
        let mut i = buton3d::pages::Item::new("x", "", bytes);
        i.tag = tag;
        i
    };
    let mut flow = Flow::new(pages::section(Page::Cleanup, Look::default()));
    flow.section.groups = vec![buton3d::pages::Group::new(Icon::Trash, "A", "", "Clean", vec![item(0, 10), item(1, 20), item(2, 40).unpicked()])];
    flow.stage = Stage::Cleaning;
    assert!(settle(&mut flow, &HashSet::from([0]), &HashMap::from([(1, "changed since the scan")]), true));
    assert_eq!((flow.stage, flow.missed.clone()), (Stage::Done, vec![(0, 1)]));
    let left: Vec<_> = flow.section.groups[0].items.iter().map(|i| (i.tag, i.picked)).collect();
    assert_eq!(left, [(1, false), (2, false)]);

    // The other page only drops what is gone, and starts over once it is empty.
    flow.stage = Stage::Results;
    assert!(!settle(&mut flow, &HashSet::from([0, 1, 2]), &HashMap::new(), false));
    assert_eq!(flow.stage, Stage::Intro);
}

#[test]
fn a_stopped_scan_can_start_again_at_once() {
    let mut r = Robot::new();
    r.round();
    r.shell.react(Page::SmartCare, Event::ScanStopped);
    r.shell.react(Page::SmartCare, Event::ScanStarted);
    r.work();
    assert_eq!(r.stage(Page::SmartCare), Stage::Results);
}

#[test]
fn unbuilt_pages_offer_nothing_to_press() {
    let mut r = Robot::new();
    for (i, page) in Page::SIDEBAR.into_iter().enumerate().filter(|(_, p)| !p.ready()) {
        r.click(100.0, 92.0 + i as f32 * 60.0);
        assert_eq!(r.shell.page, page);
        r.round();
        r.click(780.0, 506.0);
        r.click(850.0, 535.0);
        assert_eq!(r.stage(page), Stage::Intro, "{page:?}");
        assert_eq!(r.shell.session.phase(), Phase::Idle);
    }
}

#[test]
fn tools_and_side_pages_answer() {
    let mut r = Robot::new();
    r.click(100.0, 614.0);
    assert_eq!(r.shell.page, Page::Tools);
    // The browser's tour leads to its page. No real browser is asked from here.
    r.click(515.0, 399.0);
    assert_eq!(r.shell.page, Page::Browser);
    for _ in 0..4 {
        r.round();
    }
    assert!(r.shell.toured && r.stage(Page::Browser) == Stage::Intro);
    r.round();
    r.work();
    assert!(r.shell.session.tabs().tabs.is_empty());
    assert!(r.shell.flow(Page::Browser).unwrap().section.empty_note.starts_with("Open Safari"));
    r.click(300.0, 35.0);
    assert_eq!(r.shell.page, Page::Tools);
    r.click(822.0, 399.0);
    assert!(r.shell.is_wiping());
    // A touch of the cloth, on a key or on the touchpad, changes nothing.
    r.key(Key::Escape);
    r.frame(vec![Input::Key { key: Key::Escape, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
    r.click(600.0, 400.0);
    assert!(r.shell.is_wiping());
    r.key(Key::Escape);
    r.wait(1.5);
    assert!(!r.shell.is_wiping());
    r.frame(vec![Input::Key { key: Key::Escape, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
    r.click(1090.0, 399.0);
    assert_eq!(r.shell.page, Page::Mail);
    r.click(288.0, 35.0);
    assert_eq!(r.shell.page, Page::Tools);
    // The bell's first suggestion on a fresh start leads to Cleanup.
    r.click(1168.0, 28.0);
    assert!(r.shell.tips);
    r.click(1000.0, 134.0);
    assert_eq!((r.shell.tips, r.shell.page), (false, Page::Cleanup));
}

/// The files of the last card are done before the task of the second one, and the page says so.
#[test]
fn each_card_follows_its_own_work() {
    use cleancraft_core::startup::Task;
    let file = |name: &str| Mark::Item(name.into());
    let task = Mark::Work(Work::Run(Task::FreePurgeable));
    let mut cards = Cards::new([(0, file("a")), (0, file("b")), (2, task.clone()), (4, file("c"))].into_iter());
    assert_eq!(cards.shares(), (vec![(0, 0.0), (2, 0.0), (4, 0.0)], 0));
    cards.hear(&[(file("a"), true)], Some(&file("b")));
    assert_eq!(cards.shares(), (vec![(0, 0.5), (2, 0.0), (4, 0.0)], 0));
    cards.hear(&[(file("b"), false)], Some(&file("c")));
    assert_eq!(cards.shares(), (vec![(0, 1.0), (2, 0.0), (4, 0.0)], 4));
    cards.hear(&[(file("c"), true)], Some(&task));
    assert_eq!((cards.shares(), cards.heard), ((vec![(0, 1.0), (2, 0.0), (4, 1.0)], 2), 3));
    // The step after a cleanup may say again what ran along with it.
    cards.hear(&[(task.clone(), true), (task, false)], None);
    assert_eq!(cards.shares(), (vec![(0, 1.0), (2, 1.0), (4, 1.0)], 2));
    assert_eq!(cards.missed, [(0, 1)].into(), "only what is said first counts");
}

/// From the start page to a cleanup that fails: the files vanish first, so nothing reaches the real Trash.
/// Nothing here has an address for updates, so nothing goes online.
#[test]
fn applications_list_apps_with_their_files() {
    let mut r = Robot::new();
    let home = r.shell.session.home().to_path_buf();
    let put = |file: &str, text: &str| {
        let path = home.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let info = "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>com.maker.paint</string></dict></plist>";
    put("Applications/Paint.app/Contents/Info.plist", info);
    put("Library/Preferences/com.maker.paint.plist", "x");
    put("Library/Containers/org.gone.writer/Data/novel", "x");
    put("Downloads/setup.dmg", "x");
    r.shell.open(Page::Applications);
    r.round();
    r.work();
    assert_eq!(r.stage(Page::Applications), Stage::Results);
    let groups = &r.shell.flow(Page::Applications).unwrap().section.groups;
    assert_eq!(groups.iter().map(|g| g.items.len()).collect::<Vec<_>>(), [0, 1, 1, 0, 1, 0]);
    assert!(groups[5].opens && groups.iter().all(|g| g.picked().count() == 0));
    let (paint, left) = (&groups[1].items[0], &groups[2].items[0]);
    let settings = crate::results::short(&home.join("Library/Preferences/com.maker.paint.plist"), &home);
    assert!(paint.name == "Paint" && paint.tip.contains(&settings), "{}", paint.tip);
    assert_eq!((left.name.as_str(), left.detail.as_str()), ("org.gone.writer", tr("App data")));

    // An app that was replaced since the scan stays, and so do its files.
    std::fs::rename(home.join("Applications/Paint.app"), home.join("Applications/Away")).unwrap();
    put("Applications/Paint.app/Contents/Info.plist", info);
    r.shell.show_list(2);
    r.wait(0.3);
    r.click(378.0, 131.0);
    assert_eq!(r.shell.flow(Page::Applications).unwrap().targets().len(), 1);
    r.click(1130.0, 677.0);
    // The question's button.
    r.click(775.0, 411.0);
    r.work();
    let flow = r.shell.flow(Page::Applications).unwrap();
    assert_eq!(flow.section.groups[1].items[0].detail, tr("changed since the scan"));
    assert!(home.join("Library/Preferences/com.maker.paint.plist").exists() && r.shell.session.history().is_empty());
}

#[test]
fn the_disk_map_opens_folders_and_reviews_before_it_moves() {
    let mut r = Robot::new();
    let home = r.shell.session.home().to_path_buf();
    for (file, size) in [("Documents/film.mov", 900_000), ("Documents/song.m4a", 300_000), ("Projects/app/target/lib", 500_000)] {
        std::fs::create_dir_all(home.join(file).parent().unwrap()).unwrap();
        std::fs::write(home.join(file), vec![1; size]).unwrap();
    }
    r.click(100.0, 452.0);
    assert_eq!(r.shell.page, Page::DiskMap);
    r.round();
    r.work();
    assert_eq!(r.stage(Page::DiskMap), Stage::Results);
    let map = r.shell.flow(Page::DiskMap).unwrap().section.map.as_ref().unwrap();
    assert_eq!(map.name, "Home Folder");
    assert_eq!(map.children[..2].iter().map(|c| (c.name.as_str(), c.system)).collect::<Vec<_>>(), [("Documents", true), ("Projects", false)]);

    let tick = |r: &mut Robot, row: usize| r.click(127.0, 253.0 + 44.0 * row as f32);
    let review = |r: &mut Robot| {
        r.click(1120.0, 680.0);
        assert_eq!(r.stage(Page::DiskMap), Stage::Review(0));
        r.shell.flow(Page::DiskMap).unwrap().targets().iter().map(|(_, i)| (i.name.clone(), i.detail.clone(), i.tag)).collect::<Vec<_>>()
    };
    // Documents itself stays: its box only opens it. What is in it can go, and so can Projects.
    tick(&mut r, 0);
    tick(&mut r, 0);
    r.click(124.0, 78.0);
    tick(&mut r, 1);
    let picked = review(&mut r);
    assert_eq!(picked.iter().map(|p| (p.0.as_str(), p.1.as_str())).collect::<Vec<_>>(), [("film.mov", "Documents"), ("Projects", "Home Folder")]);
    assert_eq!(r.shell.path(Page::DiskMap, picked[0].2), Some(home.join("Documents/film.mov")));

    // What is dropped in the review is dropped on the map.
    r.shell.flow(Page::DiskMap).unwrap().section.groups[0].items[1].picked = false;
    r.key(Key::Escape);
    assert_eq!(r.stage(Page::DiskMap), Stage::Results);
    assert_eq!(review(&mut r).len(), 1);

    std::fs::remove_file(home.join("Documents/film.mov")).unwrap();
    r.shell.flow(Page::DiskMap).unwrap().stage = Stage::Cleaning;
    r.shell.react(Page::DiskMap, Event::CleanStarted);
    r.work();
    assert_eq!(r.stage(Page::DiskMap), Stage::Review(0));
    let item = r.shell.flow(Page::DiskMap).unwrap().section.groups[0].items[0].clone();
    assert_eq!((item.detail.as_str(), item.picked), ("no longer there", false));
    assert!(home.join("Projects/app/target/lib").exists());
}

#[test]
fn the_disk_map_tells_about_what_is_under_the_mouse() {
    let mut r = Robot::new();
    let home = r.shell.session.home().to_path_buf();
    std::fs::create_dir_all(home.join("Documents/films")).unwrap();
    for name in ["a", "b"] {
        std::fs::write(home.join("Documents/films").join(name), vec![1; 900_000]).unwrap();
    }
    r.click(100.0, 452.0);
    r.round();
    r.work();
    let reason = tr("This folder stays. Open it to pick what is inside.");
    let point = |r: &mut Robot, x: f32, y: f32| r.frame(vec![Input::PointerMoved(pos2(x, y))]);
    point(&mut r, 600.0, 740.0);
    assert!(!r.reads(reason));
    // The largest bubble, and at once.
    point(&mut r, 800.0, 400.0);
    r.wait(0.1);
    assert!(r.reads(reason));
    // A row waits until the mouse rests, but not its "i".
    point(&mut r, 300.0, 253.0);
    r.wait(0.1);
    assert!(!r.reads(reason));
    r.wait(0.6);
    assert!(r.reads(reason));
    point(&mut r, 127.0, 253.0);
    r.wait(0.1);
    assert!(r.reads(reason));
    // The icon in the bubble is as sharp as its place.
    #[cfg(target_os = "macos")]
    assert!(r.shell.icons.drawn.keys().any(|(face, side)| *face == Face::Folder && *side > ICON_SIDE));
    assert!(r.shell.flow(Page::DiskMap).unwrap().dull().is_empty() || !cfg!(target_os = "macos"));
}

#[test]
fn the_sidebar_shows_what_still_waits() {
    let mut r = Robot::new();
    assert_eq!(r.shell.sign(Page::Cleanup), Sign::None);
    // A real scan of so little can be over before anybody looks.
    let flow = r.shell.flow(Page::Cleanup).unwrap();
    (flow.stage, flow.progress) = (Stage::Scanning, 0.4);
    assert_eq!(r.shell.sign(Page::Cleanup), Sign::Busy(0.4));
    r.shell.flow(Page::Cleanup).unwrap().stage = Stage::Intro;
    r.shell.open(Page::Cleanup);
    r.round();
    r.work();
    assert_eq!((r.shell.sign(Page::Cleanup), r.shell.sign(Page::Clutter)), (Sign::Found, Sign::None));
    // Looking elsewhere changes nothing; starting over does.
    r.shell.open(Page::SmartCare);
    r.wait(0.2);
    assert_eq!(r.shell.sign(Page::Cleanup), Sign::Found);
    r.shell.flow(Page::Cleanup).unwrap().stage = Stage::Intro;
    assert_eq!(r.shell.sign(Page::Cleanup), Sign::None);
}

/// Something else moved a file: the map drops it and keeps its ticks.
#[test]
fn the_disk_map_keeps_up_with_other_pages() {
    use buton3d::pages::Node;
    let root = |with: bool| {
        let mut files = vec![Node::file("b", 20).tag(2)];
        if with {
            files.push(Node::file("a", 10).tag(1));
        }
        Node::folder("Home", files)
    };
    let mut flow = Flow::new(pages::section(Page::DiskMap, Look::default()));
    let mut before = root(true);
    before.children[0].picked = true;
    flow.map_done(before, None, None);
    // The page has no cards; that must not send it back to the start.
    assert!(!settle(&mut flow, &HashSet::new(), &HashMap::new(), false));
    assert_eq!(flow.stage, Stage::Results);
    flow.map_changed(root(false));
    let map = flow.section.map.as_ref().unwrap();
    assert_eq!((map.size(), map.children[0].picked), (20, true));
}

#[test]
fn the_disk_map_can_start_anywhere() {
    let mut r = Robot::new();
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("film.mov"), vec![1; 400_000]).unwrap();
    let choice = |r: &mut Robot| match &r.shell.flow(Page::DiskMap).unwrap().section.control {
        Some(Control::Picker { options, picked }) => (options.len(), options[*picked].1.clone()),
        _ => panic!("no picker"),
    };
    let pick = |r: &mut Robot, nth: usize| {
        if let Some(Control::Picker { picked, .. }) = &mut r.shell.flow(Page::DiskMap).unwrap().section.control {
            *picked = nth;
        }
        r.shell.react(Page::DiskMap, Event::ControlChanged);
    };
    // The last line asks; until there is an answer the choice stays as it was.
    pick(&mut r, 2);
    assert_eq!(choice(&mut r), (3, "Home Folder".to_owned()));
    assert!(r.shell.asks_for_folder() && !r.shell.asks_for_folder());
    let folder = cleancraft_engine::real_path(other.path()).unwrap();
    r.shell.choose_folder(folder.clone());
    r.shell.choose_folder(folder.clone());
    assert_eq!(choice(&mut r), (4, folder.file_name().unwrap().to_string_lossy().into_owned()));
    r.shell.react(Page::DiskMap, Event::ScanStarted);
    r.work();
    // Outside the home folder things are only shown.
    let map = r.shell.flow(Page::DiskMap).unwrap().section.map.as_ref().unwrap();
    assert_eq!((map.children[0].name.as_str(), map.children[0].system), ("film.mov", true));
}

/// A folder that merely looks like a home: tasks are listed, but nothing of this Mac is shown or changed.
#[test]
fn performance_lists_tasks_and_background_items() {
    let mut r = Robot::new();
    let agents = r.shell.session.home().join("Library/LaunchAgents");
    std::fs::create_dir_all(&agents).unwrap();
    let agent = "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>Label</key><string>com.me.backup</string><key>Program</key><string>/bin/sh</string>\
                 <key>RunAtLoad</key><true/></dict></plist>";
    std::fs::write(agents.join("com.me.backup.plist"), agent).unwrap();
    r.shell.open(Page::Performance);
    r.round();
    r.work();
    assert_eq!(r.stage(Page::Performance), Stage::Results);
    let flow = r.shell.flow(Page::Performance).unwrap();
    assert_eq!(flow.section.found.lines().next(), Some("2 suggested tasks are ready."));
    assert_eq!(flow.section.groups.iter().map(|g| g.items.len()).collect::<Vec<_>>(), [7, 0, 1, 0, 0, 0, 0]);
    assert_eq!(flow.targets().iter().map(|(_, i)| i.name.as_str()).collect::<Vec<_>>(), ["Forget remembered web addresses", "Free up purgeable space"]);
    let row = flow.section.groups[2].items[0].clone();
    assert_eq!((row.name.as_str(), row.detail.as_str(), row.picked), ("com.me.backup", "Starts at login", false));
    assert_eq!(r.shell.path(Page::Performance, row.tag), Some(agents.join("com.me.backup.plist")));
    assert_eq!(r.shell.path(Page::Performance, 0), None, "a task has no file to show");

    // Everything is chosen; the file was replaced since the scan, so it stays and nothing reaches the real Trash.
    std::fs::rename(agents.join("com.me.backup.plist"), agents.join("away")).unwrap();
    std::fs::write(agents.join("com.me.backup.plist"), agent).unwrap();
    let flow = r.shell.flow(Page::Performance).unwrap();
    flow.section.groups.iter_mut().flat_map(|g| &mut g.items).for_each(|i| i.picked = true);
    flow.stage = Stage::Cleaning;
    r.shell.react(Page::Performance, Event::CleanStarted);
    r.work();
    assert_eq!(r.stage(Page::Performance), Stage::Results);
    let rows = &r.shell.flow(Page::Performance).unwrap().section.groups;
    assert_eq!(rows[0].items[0].detail, "only for your own home folder");
    assert_eq!(rows[2].items[0].detail, "changed since the scan");
    assert_eq!(r.shell.note.as_ref().unwrap().0, "8 tasks weren't done");
    assert!(agents.join("com.me.backup.plist").exists() && r.shell.tally.rows == 0);
}

/// Smart Care does its cards in order: files, tasks, files. The files vanish first, so nothing reaches the real Trash.
#[test]
fn smart_care_asks_before_it_runs_tasks() {
    let mut r = Robot::new();
    r.round();
    r.work();
    let flow = r.shell.flow(Page::SmartCare).unwrap();
    let card = &flow.section.groups[2];
    assert_eq!((card.items.len(), card.on, card.soon), (2, true, false));
    // Before it starts, the question says that macOS may ask for the password.
    assert_eq!(flow.targets().len(), 6);
    assert_eq!(flow.targets().iter().filter(|(_, i)| i.forever).count(), 1, "what lies in the Trash");
    assert!(flow.targets().iter().filter(|(_, i)| i.warns).count() == 2 && flow.section.warning.contains("password"));
    flow.stage = Stage::Cleaning;
    for folder in ["Library/Caches", "Library/Logs", ".Trash"] {
        std::fs::remove_dir_all(r.shell.session.home().join(folder)).unwrap();
    }
    r.shell.react(Page::SmartCare, Event::CleanStarted);
    assert_eq!((r.shell.waiting.len(), matches!(r.shell.running, Some(Running::Clean(Page::SmartCare, 4)))), (1, true));
    r.work();
    assert_eq!(r.stage(Page::SmartCare), Stage::Results);
    let groups = &r.shell.flow(Page::SmartCare).unwrap().section.groups;
    assert_eq!((groups[0].items[0].detail.as_str(), groups[2].items[0].detail.as_str()), ("no longer there", "only for your own home folder"));
    assert!(r.shell.flow(Page::SmartCare).unwrap().targets().is_empty());
}

/// Results that miss something say so themselves, with a way to change it.
#[cfg(target_os = "macos")]
#[test]
fn a_page_says_that_it_may_not_look_everywhere() {
    use std::os::unix::fs::PermissionsExt;
    let mut r = Robot::new();
    let trash = r.shell.session.home().join(".Trash");
    let allow = |mode| std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(mode)).unwrap();
    allow(0o000);
    r.round();
    r.work();
    allow(0o755);
    let hint = |r: &mut Robot| r.shell.flow(Page::SmartCare).unwrap().section.hint.clone();
    assert_eq!(hint(&mut r).unwrap(), ["Without Full Disk Access, 1 folders stayed unseen.", "Give Access"]);
    assert!(r.shell.note.is_none());
    r.shell.ask_for_scan(Part::Care);
    r.work();
    assert_eq!(hint(&mut r), None);
}

#[test]
fn a_card_stays_large_for_a_moment() {
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let hold = Duration::from_millis(700);
    let mut pace = super::Pace { turn: 0, since: start };
    let mut follow = |real, ms| {
        pace.follow(real, hold, at(ms), |nth| nth == 1);
        pace.turn
    };
    // The first card waits for the scan, the second is left out, and the quick ones have their moment.
    assert_eq!([(0, 5000), (2, 5100), (5, 5200), (5, 5799), (5, 5800), (5, 5900), (5, 6500)].map(|(real, ms)| follow(real, ms)), [0, 2, 2, 2, 3, 3, 4]);
    assert!(shares(0, 0.0) == 0.0 && shares(1, 0.0) == shares(0, 1.0) && (shares(4, 1.0) - 1.0).abs() < 1e-6);
}

#[test]
fn macos_asks_for_the_password_once() {
    let run = |task| Work::Run(task);
    let file = |name: &str| Step::Clean(vec![name.into()], Vec::new());
    let steps = with_one_password(vec![file("a"), Step::Tune(vec![run(Task::FlushDns), run(Task::FreePurgeable)]), file("b")]);
    let [Step::Clean(paths, tasks), Step::Tune(works)] = &steps[..] else { panic!("files first, then the rest") };
    assert_eq!((paths.len(), &tasks[..], works.len()), (2, &[Task::FlushDns][..], 2));
    // Without files the tasks ask for themselves.
    assert!(matches!(&with_one_password(vec![Step::Tune(vec![run(Task::FlushDns)])])[..], [Step::Tune(works)] if works.len() == 1));
    assert!(matches!(&with_one_password(vec![Step::Clean(Vec::new(), Vec::new())])[..], [Step::Clean(paths, _)] if paths.is_empty()));
}

/// A task that ran on one page is gone from the other one too, and the last step ends the work.
#[test]
fn steps_add_up() {
    let mut r = Robot::new();
    r.round();
    r.work();
    r.shell.open(Page::Performance);
    r.round();
    r.work();
    let flow = r.shell.flow(Page::SmartCare).unwrap();
    flow.stage = Stage::Cleaning;
    flow.section.groups[2].on = true;
    flow.section.groups[0].on = false;
    r.shell.spread(Page::SmartCare, 1, |shell, p, tag| shell.work(p, tag).map(|_| None));
    assert_eq!(r.stage(Page::SmartCare), Stage::Done);
    let flow = r.shell.flow(Page::SmartCare).unwrap();
    assert_eq!((flow.section.done_note.as_str(), flow.section.groups[2].items.len()), ("finished without a problem", 0));
    assert_eq!(r.shell.flow(Page::Performance).unwrap().section.groups[0].items.len(), 0);
}

/// A folder that merely looks like a home: its own files and lists are shown, nothing of this Mac is.
#[cfg(target_os = "macos")]
#[test]
fn protection_leaves_every_choice_to_the_person() {
    let mut r = Robot::new();
    let home = r.shell.session.home().to_path_buf();
    let put = |file: &str, body: &[u8]| {
        let path = home.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, body).unwrap();
        path
    };
    // A browser that nobody has open while the tests run.
    let vivaldi = "Library/Application Support/Vivaldi/Default";
    put(&format!("{vivaldi}/Preferences"), b"{}");
    put(&format!("{vivaldi}/Sessions/Tabs_1"), &[1; 9000]);
    let cookies = put(&format!("{vivaldi}/Cookies"), &[1; 9000]);
    put("Downloads/tool.sh", b"#!/bin/sh\necho hello there\n");
    put(
        "Applications/Caller.app/Contents/Info.plist",
        b"<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>org.example.Caller</string></dict></plist>",
    );
    let list = put("Library/Application Support/com.apple.TCC/TCC.db", b"");
    let make = "CREATE TABLE access(service, client, client_type, auth_value);
                INSERT INTO access VALUES ('kTCCServiceCamera','org.example.Caller',0,2), ('kTCCServicePhotos','org.example.gone',0,2);";
    assert!(std::process::Command::new("/usr/bin/sqlite3").arg(&list).arg(make).status().unwrap().success());

    r.shell.open(Page::Protection);
    // The scan's options reach the session.
    if let Some(Control::Options { rows, .. }) = r.shell.flow(Page::Protection).unwrap().section.control.as_mut() {
        assert_eq!(rows.iter().map(|r| r.2).collect::<Vec<_>>(), [false, false, true, false, true, true]);
        rows[1].2 = true;
    }
    r.shell.react(Page::Protection, Event::ControlChanged);
    assert_eq!(r.shell.session.look(), Look { depth: Depth::Deep, mail: true, disks: false, archives: true, images: true, clouds: true });
    // One of the two excludes the other.
    if let Some(Control::Options { rows, .. }) = r.shell.flow(Page::Protection).unwrap().section.control.as_mut() {
        rows[0].2 = true;
    }
    r.shell.react(Page::Protection, Event::ControlChanged);
    let Some(Control::Options { rows, .. }) = &r.shell.flow(Page::Protection).unwrap().section.control else { panic!() };
    assert_eq!([rows[0].2, rows[1].2], [true, false]);
    let look = Look { depth: Depth::Deep, ..r.shell.session.look() };
    r.shell.dispatch(Command::LookFor(look));

    r.round();
    r.work();
    assert_eq!(r.stage(Page::Protection), Stage::Results);
    assert_eq!(r.shell.activity.scanned, 1);
    let flow = r.shell.flow(Page::Protection).unwrap();
    assert_eq!(flow.section.found, "No threats found. Your privacy, if you like:");
    assert_eq!(flow.section.groups.iter().map(|g| g.items.len()).collect::<Vec<_>>(), [0, 2, 2, 0]);
    assert!(flow.targets().is_empty(), "nothing is chosen for the person");
    let rows: Vec<_> = flow.section.groups[1].items.iter().map(|i| i.name.clone()).collect();
    assert_eq!(rows, ["Vivaldi · Cookies", "Vivaldi · Last open tabs"]);
    let apps: Vec<_> = flow.section.groups[2].items.iter().map(|i| (i.name.clone(), i.detail.clone(), i.locked, i.tag)).collect();
    assert_eq!(apps[0], ("Caller".into(), "Camera".into(), false, results::TASKS));
    assert_eq!(apps[1], ("org.example.gone".into(), "Photos".into(), true, results::TASKS + 1));
    assert_eq!(r.shell.path(Page::Protection, results::TASKS), Some(home.join("Applications/Caller.app")));
    assert_eq!(r.shell.path(Page::Protection, results::TASKS + 1), None);

    // The cookies are replaced after the scan, so they stay and nothing reaches the real Trash.
    std::fs::rename(&cookies, home.join("away")).unwrap();
    std::fs::write(&cookies, [2; 9000]).unwrap();
    let flow = r.shell.flow(Page::Protection).unwrap();
    flow.section.groups[1].items[0].picked = true;
    flow.section.groups[2].items[0].picked = true;
    flow.stage = Stage::Cleaning;
    r.shell.react(Page::Protection, Event::CleanStarted);
    r.work();
    let groups = &r.shell.flow(Page::Protection).unwrap().section.groups;
    assert_eq!(groups[1].items[0].detail, "changed since the scan");
    assert_eq!(groups[2].items[0].detail, "only for your own home folder");
    assert!(cookies.exists());
}

#[test]
fn threats_and_open_doors_come_forward() {
    use cleancraft_core::protection::{Recent, Weak};
    use cleancraft_engine::Entry;
    use cleancraft_engine::{About, FileId, Item, Parts, Protection, Report};
    let threat = |name: &str, guarded| Item {
        path: format!("/home/{name}").into(),
        root: "/home".into(),
        label: name.into(),
        category: Category::Threats,
        safety: cleancraft_core::Safety::Safe,
        // It runs, and still it is chosen: it is stopped before it goes.
        in_use: true,
        usage: cleancraft_engine::Usage { bytes: 5000, ..Default::default() },
        id: FileId { dev: 0, ino: 0 },
        kept: None,
        last_used: None,
        picture: None,
        parts: Some(Box::new(Parts {
            guarded,
            about: Some(About::Threat { name: "MACOS.TEST".into(), agents: Vec::new(), altered: false }),
            ..Parts::default()
        })),
    };
    let report = Report { items: vec![threat("Bad.app", false), threat("Worse.app", true)], ..Report::default() };
    let found = Protection {
        checked: Some(1200),
        recents: vec![(Recent::Documents, vec![Entry::default(); 10])],
        weak: vec![Weak::FileVault, Weak::Firewall],
        ..Protection::default()
    };
    let cards = results::protection(&report, &found, std::path::Path::new("/home"));
    assert_eq!(results::protection_title(&report, &found).lines().next(), Some("2 threats found."));
    let rows: Vec<_> = cards[0].items.iter().map(|i| (i.detail.as_str(), i.picked, i.locked)).collect();
    assert_eq!(rows, [("MACOS.TEST", true, false), ("MACOS.TEST · Asks for your password", true, false)]);
    assert_eq!(cards[0].bytes(), 0, "a threat is counted, not weighed");
    // Recent items can't be put back, so nobody chooses them but the person.
    assert!(cards[3].items.len() == 10 && !cards[3].items[0].picked);
    assert!(cards[4].opens && cards[4].items.iter().all(|i| i.locked));
    assert_eq!(cards[4].items.len(), 2);
    let nothing = Protection { checked: None, ..Protection::default() };
    assert_eq!(results::protection(&Report::default(), &nothing, std::path::Path::new("/home")).len(), 4);
    // Apps that somebody changed are no malware: their card has a name of its own, and shows them by their icons.
    assert!(cards[0].name == "Malware" && !cards[0].faces);
    let mut changed = threat("Changed.app", false);
    changed.parts = Some(Box::new(Parts { about: Some(About::Threat { name: "Somebody".into(), agents: Vec::new(), altered: true }), ..Parts::default() }));
    // Beside malware they aren't counted as such.
    let both = Report { items: vec![threat("Bad.app", false), changed.clone()], ..Report::default() };
    let two = results::protection(&both, &found, std::path::Path::new("/home"));
    let names: Vec<_> = two.iter().take(3).map(|g| (g.name.as_str(), g.items.len())).collect();
    assert_eq!(names, [("Malware", 1), ("Altered Apps", 1), ("Browser Data", 0)]);
    assert_eq!(results::protection_title(&both, &found).lines().next(), Some("One threat found."));
    let report = Report { items: vec![changed], ..Report::default() };
    assert_eq!(results::protection_title(&report, &found), "No known threats, but one altered app");
    // Without rules nobody knows whether there are threats.
    assert_eq!(results::protection_title(&report, &nothing), "Here is what your Mac remembers and allows:");
    let card = results::protection(&report, &found, std::path::Path::new("/home")).swap_remove(0);
    assert!(card.name == "Altered Apps" && card.faces);
    // The tool that looks for malware still leads there.
    assert!(results::is_list(&card, "Malware") && results::is_list(&cards[0], "Malware") && !results::is_list(&cards[1], "Malware"));
}

#[test]
fn the_cloud_page_lists_the_drives_of_this_mac() {
    let mut r = Robot::new();
    let storage = r.shell.session.home().join("Library/CloudStorage");
    let accounts = |r: &mut Robot| match &r.shell.flow(Page::Cloud).unwrap().section.control {
        Some(Control::Accounts { rows, picked, .. }) => (rows.iter().map(|r| r.1.clone()).collect::<Vec<_>>(), *picked),
        other => panic!("{other:?}"),
    };
    r.shell.open(Page::Cloud);
    assert!(accounts(&mut r).0.is_empty());
    // Without a cloud there is nothing to look at, and the page says what to do.
    r.round();
    r.work();
    assert_eq!(r.shell.flow(Page::Cloud).unwrap().section.empty_title, "No cloud on this Mac");
    r.shell.react(Page::Cloud, Event::AddAccount);
    assert!(r.shell.note.take().is_some());

    std::fs::create_dir_all(storage.join("GoogleDrive-me@example.com/Work")).unwrap();
    std::fs::create_dir_all(storage.join("Dropbox")).unwrap();
    r.shell.react(Page::Cloud, Event::AddAccount);
    assert_eq!(accounts(&mut r), (vec!["Dropbox".into(), "Google Drive".into()], 0));
    assert!(r.shell.note.is_none());

    if let Some(Control::Accounts { picked, .. }) = r.shell.flow(Page::Cloud).unwrap().section.control.as_mut() {
        *picked = 1;
    }
    r.shell.react(Page::Cloud, Event::ControlChanged);
    assert_eq!(r.shell.session.drive().unwrap().account, "me@example.com");
    let drive = r.shell.session.drive().unwrap();
    // What the drive holds, and how much of this Mac's disk that takes.
    let disk = Some([600_000_000, 1_000_000_000]);
    let seen = cleancraft_engine::Cloud { bytes: 500_000_000, here: 100_000_000, disk, ..Default::default() };
    assert_eq!((results::cloud_title(&seen).as_str(), results::owner(drive).as_str()), ("500 MB of Cloud\nFiles Found", "Google Drive · me@example.com"));
    let stores = results::stores(drive, &seen);
    assert_eq!(stores.iter().map(|(_, r)| r.text.as_str()).collect::<Vec<_>>(), ["500 MB used", "100 MB used"]);
    assert!((stores[1].1.used - 0.6).abs() < 0.001 && (stores[1].1.spare - 0.5).abs() < 0.001);
    r.shell.flow(Page::Cloud).unwrap().restart();
    r.round();
    r.work();
    assert_eq!(r.shell.flow(Page::Cloud).unwrap().section.empty_title, "This cloud looks empty");
}

#[test]
fn cloud_files_and_copies_are_told_apart() {
    use cleancraft_core::Safety;
    use cleancraft_engine::{About, FileId, Freed, Item, Parts, Report};
    const DAY: i64 = 24 * 60 * 60;
    let file = |name: &str, category, safety, days: i64, shared, guarded| Item {
        path: format!("/home/drive/{name}").into(),
        root: "/home/drive".into(),
        label: name.into(),
        category,
        safety,
        in_use: false,
        usage: cleancraft_engine::Usage { bytes: 60_000_000, ..Default::default() },
        id: FileId { dev: 0, ino: 0 },
        kept: None,
        last_used: Some(400 * DAY - days * DAY),
        picture: None,
        parts: Some(Box::new(Parts { guarded, about: Some(About::Cloud { drive: "Dropbox".into(), shared }), ..Parts::default() })),
    };
    let items = vec![
        file("film.mov", Category::CloudFiles, Safety::Review, 5, false, false),
        file("team.zip", Category::CloudFiles, Safety::Review, 5, true, false),
        // A cloud without a Trash of its own.
        file("disk.img", Category::CloudFiles, Safety::Review, 5, false, true),
        file("old.pdf", Category::LocalCopies, Safety::Safe, 100, false, false),
        file("new.pdf", Category::LocalCopies, Safety::Review, 1, false, false),
    ];
    let report = Report { items, ..Report::default() };
    let cards = results::cloud(&report, std::path::Path::new("/home"));
    let rows = |n: usize| cards[n].items.iter().map(|i| (i.detail.as_str(), i.picked, i.locked)).collect::<Vec<_>>();
    assert_eq!(rows(0), [("drive", false, false), ("Shared · drive", false, false), ("Remove in Finder", false, true)]);
    assert_eq!(rows(1), [("drive", true, false), ("drive", false, false)]);
    assert!(cards[0].items.iter().all(|i| i.aside.ends_with(if i.locked { "" } else { " 1971" })), "a day of the calendar");

    let freed = |drive: &str, bytes| Freed { time: 0, drive: drive.into(), bytes };
    let shares = results::clouds(&[freed("Dropbox", 5), freed("Box", 9), freed("Dropbox", 6)]);
    assert_eq!(shares.iter().map(|s| (s.name.as_str(), s.bytes)).collect::<Vec<_>>(), [("Dropbox", 11), ("Box", 9)]);
}

/// A hidden row leaves every page, stays away after the next scan and comes back when it is wanted.
#[test]
fn hidden_rows_stay_away_until_they_are_put_back() {
    let mut r = Robot::new();
    let old = r.shell.session.home().join("Library/Logs/old.log");
    let names = |r: &mut Robot, page| -> Vec<String> {
        r.shell.flow(page).unwrap().section.groups.iter().flat_map(|g| &g.items).map(|i| i.name.clone()).filter(|n| n == "old.log").collect()
    };
    r.round();
    r.work();
    r.shell.open(Page::Cleanup);
    r.shell.scan();
    r.work();
    let tag = |r: &Robot, part| r.shell.paths[&part].iter().position(|p| *p == old).unwrap();
    let there = tag(&r, Part::Care);
    r.shell.ignore(Page::SmartCare, there);
    assert_eq!((names(&mut r, Page::SmartCare).len(), names(&mut r, Page::Cleanup).len()), (0, 0));
    r.shell.put_back();
    assert_eq!((names(&mut r, Page::SmartCare).len(), names(&mut r, Page::Cleanup).len()), (1, 1));
    let here = tag(&r, Part::Cleanup);
    r.shell.ignore(Page::Cleanup, here);
    r.shell.scan();
    r.work();
    assert!(names(&mut r, Page::Cleanup).is_empty() && r.on_disk());

    // The settings list it, and "−" brings it back.
    r.shell.show_settings_tab(7);
    r.wait(0.3);
    assert_eq!(r.shell.session.ignored().iter().count(), 1);
    r.click(400.0, 175.0);
    r.click(24.0 + 220.0 + 50.0, 146.0 + 422.0 - 18.0);
    assert_eq!(r.shell.session.ignored().iter().count(), 0);
    // "+" asks the app for a file. All lists can be emptied at once, after a question.
    let folder = r.shell.session.home().join("Library/Caches");
    r.click(24.0 + 220.0 + 22.0, 146.0 + 422.0 - 18.0);
    assert!(r.shell.asks_what_to_leave_out().is_some());
    r.shell.leave_out(Some(folder.clone()));
    assert_eq!(r.shell.session.ignored().iter().map(|i| i.1).collect::<Vec<_>>(), [folder.as_path()]);
    let empty = |r: &mut Robot, key| {
        r.click(696.0 - 27.0, 146.0 + 422.0 - 18.0);
        r.click(696.0 - 100.0, 146.0 + 422.0 - 37.0 - 14.0);
        assert_eq!(r.shell.session.ignored().iter().count(), 1, "nobody was asked");
        r.key(key);
        r.shell.session.ignored().iter().count()
    };
    assert_eq!((empty(&mut r, Key::Escape), empty(&mut r, Key::Enter)), (1, 0));
    assert!(r.shell.settings_open());
    r.key(Key::Escape);
    assert!(!r.shell.settings_open());
    r.shell.scan();
    r.work();
    assert_eq!(names(&mut r, Page::Cleanup).len(), 1);
}

/// What is switched off in the settings isn't looked for, and the settings survive a new start.
#[test]
fn settings_change_what_a_scan_looks_for() {
    let mut r = Robot::new();
    r.shell.show_settings_tab(2);
    r.wait(0.3);
    // Smart Care's fourth module, then Cleanup, its first branch, and the third kind in that.
    let row = |nth: f32| 88.0 + 24.0 + 34.0 + 38.0 + 6.0 + 36.0 * nth + 18.0;
    r.click(330.0, row(3.0));
    let kept = |r: &Robot| cleancraft_engine::Prefs::load(r.shell.session.home());
    assert_eq!(kept(&r).leave, [cleancraft_engine::Care::Applications].into());
    r.click(80.0, 146.0 + 43.0 + 34.0 + 16.0);
    r.click(272.0, row(0.0));
    let kind = |nth: f32| row(0.0) + 18.0 + 30.0 * nth + 15.0;
    r.click(400.0, kind(2.0));
    assert_eq!(kept(&r).skip, [Category::Logs].into());
    // The box of a branch that is partly on turns it all on, then all off.
    r.click(300.0, row(0.0));
    assert!(kept(&r).skip.is_empty());
    r.click(300.0, row(0.0));
    assert!(kept(&r).skip.len() == 12 && !kept(&r).skip.contains(&Category::Xcode));
    r.click(300.0, row(0.0));
    r.click(400.0, kind(2.0));
    r.shell.close_settings();
    r.round();
    r.work();
    let found = &r.shell.session.report(Part::Care).items;
    assert!(!found.is_empty() && found.iter().all(|i| i.category != Category::Logs));
    let note = |r: &mut Robot, nth: usize| r.shell.flow(Page::SmartCare).unwrap().section.groups[nth].headline.quiet.clone();
    assert_eq!([note(&mut r, 3), note(&mut r, 4)], ["in Settings", "your Downloads folder is tidy"]);
}

/// A setting of macOS isn't one of CleanCraft's own, and macOS asks for the password with a reason.
#[test]
fn a_setting_of_macos_goes_to_macos() {
    use buton3d::pages::settings::Change;
    use cleancraft_engine::{Command, Prefs, Tweak};
    let outcome = crate::settings::Deed::Tweak(Tweak::Touch).answer(Change::On(0, true), &Prefs::default());
    assert!(matches!(&outcome.commands[..], [Command::Tweak(Tweak::Touch(true), question)] if question.contains("sudo")));
}

/// Something is only installed by a button that says so, and there is always a way to the page on GitHub when it failed.
#[test]
fn a_new_version_waits_for_a_click() {
    use crate::settings::{Book, Deed, renewal};
    use buton3d::pages::settings::Line;
    use cleancraft_engine::{Command, Hitch, Prefs, Renewal, Site};
    let buttons = |state: &Renewal| -> Vec<(String, Command)> {
        let mut book = Book::default();
        let lines = renewal(&mut book, &Prefs::default(), state);
        let button = |line: &Line| match line {
            Line::State { key, button, .. } if !button.is_empty() => match &book.0[*key] {
                Deed::Do(commands) => Some((button.clone(), commands[0].clone())),
                _ => None,
            },
            _ => None,
        };
        lines.iter().filter_map(button).collect()
    };
    let new = || "9.9".to_owned();
    let page = ("Open GitHub".to_owned(), Command::Visit(Site::Release));
    assert_eq!(buttons(&Renewal::Ready(new())), [("Install and Reopen".to_owned(), Command::Renew), page.clone()]);
    for hitch in [Hitch::Load, Hitch::Signature, Hitch::Place] {
        assert_eq!(buttons(&Renewal::Failed(new(), hitch)), [("Try Again".to_owned(), Command::Renew), page.clone()]);
    }
    for state in [Renewal::Unknown, Renewal::Newest, Renewal::Silent] {
        assert!(buttons(&state).iter().all(|b| b.1 == Command::LookForRenewal) && buttons(&state).len() == 1);
    }
    for state in [Renewal::Homemade, Renewal::Looking, Renewal::Loading(new()), Renewal::Done("/x".into())] {
        assert_eq!(buttons(&state), []);
    }
    // A test is no release: it asks nobody, and nothing tells it to make room.
    let mut r = Robot::new();
    for _ in 0..200 {
        r.wait(0.05);
        if *r.shell.session.renewal() == Renewal::Homemade {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!((r.shell.session.renewal(), r.shell.newer(), r.shell.successor()), (&Renewal::Homemade, None, None));
}

/// Every control of every tab does something, and only what it says.
#[test]
fn every_control_of_the_settings_has_a_deed() {
    use buton3d::pages::settings::{Body, Change, Line};
    let mut r = Robot::new();
    r.shell.open_settings();
    let mut lines = Vec::new();
    for tab in &r.shell.settings.tabs {
        match &tab.body {
            Body::Plain(parts) => lines.extend(parts.iter().flat_map(|p| p.lines.clone())),
            Body::Beside(side, parts) => {
                lines.extend(side.switch.map(|(key, on)| Line::check(key, "switch", on)));
                lines.extend(parts.iter().flat_map(|p| p.lines.clone()));
            }
            _ => {}
        }
    }
    let mut changes = Vec::new();
    for line in lines {
        match line {
            Line::Check { key, on, menu, .. } => {
                changes.push(Change::On(key, !on));
                changes.extend(menu.map(|(key, menu)| Change::Picked(key, (menu.picked + 1) % menu.options.len())));
            }
            Line::Pick { key, menu, .. } => changes.push(Change::Picked(key, (menu.picked + 1) % menu.options.len())),
            Line::State { .. } | Line::Fact { .. } | Line::Note(_) => {}
        }
    }
    assert!(changes.len() > 25, "{}", changes.len());
    let prefs = r.shell.session.prefs().clone();
    for change in changes {
        let (Change::On(key, _) | Change::Picked(key, _) | Change::Pressed(key)) = change;
        let commands = r.shell.deeds[key].answer(change, &prefs).commands;
        let changed = |c: &Command| match c {
            Command::Prefer(new) => *new != prefs,
            c => matches!(c, Command::StartAtLogin(_)),
        };
        assert!(commands.len() == 1 && commands.iter().all(changed), "{change:?} {commands:?}");
    }
}

/// Sorting and filtering change what is seen, and the buttons above the list only touch that.
#[test]
fn a_filtered_list_only_selects_what_it_shows() {
    let mut r = Robot::new();
    let home = r.shell.session.home().to_path_buf();
    for (n, name) in ["film.mov", "disk.zip"].iter().enumerate() {
        std::fs::write(home.join(name), vec![n as u8 + 1; 60_000_000]).unwrap();
    }
    r.click(100.0, 392.0);
    r.round();
    r.work();
    r.shell.show_list(1);
    r.wait(0.3);
    // Only a list that suggests something has the buttons.
    let group = &mut r.shell.flow(Page::Clutter).unwrap().section.groups[0];
    group.items.iter_mut().for_each(|i| i.smart = true);
    // How many lines it takes depends on the system's font, and the filters come below it.
    group.note.clear();
    r.wait(0.1);
    let picked = |r: &mut Robot| -> Vec<String> { r.shell.flow(Page::Clutter).unwrap().section.groups[0].picked().map(|i| i.name.clone()).collect() };
    // "Videos" at the left, then "Select" and "All".
    r.click(130.0, 261.0);
    r.click(390.0, 115.0);
    r.click(420.0, 133.0 + 6.0 + 30.0 + 15.0);
    assert_eq!(picked(&mut r), ["film.mov"]);
}

/// A tool leads to its own list, and one with a star waits at the top, also after a new start.
#[test]
fn tools_open_their_list_and_keep_their_star() {
    let mut r = Robot::new();
    r.shell.open(Page::Tools);
    r.wait(0.5);
    // The fifth: System Junk.
    r.click(822.0, 656.0);
    // On a fast Mac the scan may be over by now, so only its end is looked at.
    r.work();
    assert_eq!((r.shell.page, r.stage(Page::Cleanup)), (Page::Cleanup, Stage::Review(0)));
    // What was found is shown again without another scan. The third in the second row has nothing.
    r.shell.open(Page::Tools);
    r.wait(0.5);
    r.click(1090.0, 656.0);
    assert!(r.shell.running.is_none() && r.shell.page == Page::Cleanup);

    r.shell.open(Page::Tools);
    r.wait(0.5);
    r.click(840.0, 226.0);
    let stars = |shell: &Shell| shell.tools.tools.iter().map(|t| t.starred).collect::<Vec<_>>();
    assert_eq!(stars(&r.shell).iter().filter(|s| **s).count(), 1);
    let again = Shell::new(&r.ctx, r.shell.session.home().to_path_buf());
    assert_eq!(stars(&again), stars(&r.shell));
    // It is the first now, below the heading of the favourites.
    r.click(551.0, 264.0);
    assert!(!stars(&r.shell).contains(&true));
}

#[cfg(target_os = "macos")]
#[test]
fn an_earlier_cleanup_can_be_undone_from_my_activity() {
    use std::os::unix::fs::MetadataExt;
    let mut r = Robot::new();
    let home = r.shell.session.home().to_path_buf();
    let (thrown, before) = (home.join(".Trash/thrown"), home.join("Documents/thrown"));
    assert!(r.shell.activity.back.is_none());
    let text = format!(
        "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>77</key><array><dict><key>from</key><string>{}</string><key>to</key><string>{}</string>\
         <key>number</key><integer>{}</integer><key>category</key><string>{}</string><key>bytes</key><integer>9000</integer></dict></array></dict></plist>",
        before.display(),
        thrown.display(),
        thrown.metadata().unwrap().ino(),
        Category::LargeFiles.key(),
    );
    let data = cleancraft_engine::own_folder(&home);
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("undo.plist"), text).unwrap();
    std::fs::write(data.join("history.tsv"), format!("77\t{}\t9000\n", Category::LargeFiles.key())).unwrap();
    r.shell = Shell::new(&r.ctx, home);
    r.shell.open(Page::Activity);
    r.wait(1.5);
    assert!(r.shell.activity.back.is_some() && r.shell.activity.storage.len() == 1);

    // The button asks first, and Esc leaves everything as it is.
    r.click(1130.0, 77.0);
    assert!(r.shell.returning.is_some());
    r.key(Key::Escape);
    assert!(r.shell.returning.is_none() && thrown.exists());
    r.click(1130.0, 77.0);
    let time = r.shell.returning.take().unwrap();
    r.shell.waiting.push_back(Job::Back(time));
    r.work();
    assert!(before.exists() && !thrown.exists());
    assert!(r.shell.activity.back.is_none() && r.shell.activity.storage.is_empty(), "it no longer counts as cleaned");
}

#[test]
fn what_grew_leads_to_its_folder_on_the_map() {
    let mut r = Robot::new();
    let child = |tag, name: &str| buton3d::pages::Node::file(name, 5_000_000_000 + tag as u64).tag(tag);
    let folder = buton3d::pages::Node::folder("Movies", vec![child(3, "film"), child(4, "other")]).tag(2);
    let root = buton3d::pages::Node::folder("Home", vec![child(1, "notes"), folder]);
    let row = buton3d::pages::GrownRow { name: "film".into(), note: "+4 GB".into(), folder: false, way: vec![2, 3] };
    let grown = buton3d::pages::Grown { button: "What Grew · +4 GB".into(), title: "Since".into(), rows: vec![row] };
    r.shell.open(Page::DiskMap);
    r.shell.flow(Page::DiskMap).unwrap().map_done(root, None, Some(grown));
    r.wait(1.0);
    r.click(1120.0, 78.0);
    r.wait(0.3);
    assert_eq!(r.shell.flow(Page::DiskMap).unwrap().map_place(), [0; 0]);
    // The only row of the list below the button.
    r.click(1000.0, 175.0);
    assert_eq!(r.shell.flow(Page::DiskMap).unwrap().map_place(), [2]);
}

/// The window says which version this is and what is known about a newer one, and its buttons lead there.
#[test]
fn about_says_what_cleancraft_is() {
    use crate::about::command;
    use crate::menu::Choice;
    use buton3d::pages::about::Press;
    use cleancraft_engine::{Command, Renewal, Site, VERSION};
    let mut r = Robot::new();
    let words = |r: &mut Robot, state: &Renewal| r.shell.about.words(&r.ctx, state);
    let first = words(&mut r, &Renewal::Unknown);
    assert!(first.version.contains(VERSION) && first.icon.is_some() && first.links.len() == 4);
    let ready = Renewal::Ready("9.9".into());
    let found = words(&mut r, &ready);
    assert!(found.calls && found.state.contains("9.9") && !first.calls);
    assert_eq!([command(Press::Button, &ready), command(Press::Button, &Renewal::Newest)], [Command::Renew, Command::LookForRenewal]);
    let sites = [Site::Release, Site::Home, Site::Report, Site::Licence];
    assert_eq!([0, 1, 2, 3].map(|n| command(Press::Link(n), &ready)), sites.map(Command::Visit));

    // The menu opens it, "Check for Updates…" too, and Escape closes it. The settings aren't touched.
    r.shell.choose(Choice::About);
    r.wait(0.3);
    assert!(r.shell.about_open() && !r.shell.settings_open() && !r.shell.take_about_call());
    r.shell.choose(Choice::Look);
    assert!(r.shell.take_about_call(), "it was open already");
    r.wait(0.3);
    r.key(Key::Escape);
    assert!(!r.shell.about_open());
    r.shell.choose(Choice::Part(7));
    assert_eq!(r.shell.page, Page::DiskMap);
}

/// Pictures that look alike stand in a strip: a click or an arrow key shows one large, and only the box picks it.
#[test]
fn alike_pictures_are_looked_at_before_they_go() {
    let mut r = Robot::new();
    let photo = |name: &str, tag: usize| {
        let mut item = buton3d::pages::Item::new(name, "Pictures", 1_000_000);
        (item.set, item.tag, item.picked) = (1, tag, false);
        item
    };
    let mut card =
        buton3d::pages::Group::new(Icon::Camera, "Similar", "", "Move to Trash", vec![photo("best", 10).locked(), photo("small", 11), photo("smaller", 12)]);
    card.gallery = true;
    r.shell.open(Page::Clutter);
    let flow = r.shell.flow(Page::Clutter).unwrap();
    flow.scan_done(vec![card]);
    flow.stage = Stage::Review(0);
    r.wait(0.3);
    let state = |r: &mut Robot| {
        let flow = r.shell.flow(Page::Clutter).unwrap();
        (flow.large_wanted(), flow.targets().iter().map(|(_, i)| i.tag).collect::<Vec<_>>())
    };
    assert_eq!(state(&mut r), (Some(10), vec![]));
    // The second one, and the box in its corner.
    r.click(450.0, 250.0);
    assert_eq!(state(&mut r), (Some(11), vec![]));
    r.click(427.0, 227.0);
    assert_eq!(state(&mut r).1, [11]);
    r.key(Key::ArrowDown);
    assert_eq!(state(&mut r), (Some(12), vec![11]));
    // One that has come isn't asked for again.
    r.shell.flow(Page::Clutter).unwrap().show_large(buton3d::pages::Large { tag: 12, picture: None, facts: Vec::new() });
    r.wait(0.1);
    assert_eq!(state(&mut r).0, None);
}
