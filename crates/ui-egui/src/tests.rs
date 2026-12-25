use super::*;
use egui::{Event as Input, Key, PointerButton, Pos2};
use std::time::Duration;

/// Drives the shell without a window: draws frames, clicks and presses keys.
struct Robot {
    ctx: egui::Context,
    shell: Shell,
    time: f64,
    focused: bool,
    next_frame: Duration,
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
        let shell = Shell::new(&ctx, home.path().canonicalize().unwrap());
        let mut robot = Self { ctx, shell, time: 0.0, focused: true, next_frame: Duration::ZERO, _home: home };
        robot.wait(0.5);
        robot
    }

    fn frame(&mut self, events: Vec<Input>) {
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 760.0))),
            time: Some(self.time),
            focused: self.focused,
            events,
            ..Default::default()
        };
        let shell = &mut self.shell;
        let mut out = self.ctx.run_ui(input, |ui| shell.ui(ui));
        out.textures_delta.clear();
        self.next_frame = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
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
fn a_scan_fills_both_pages_and_cleaning_asks_first() {
    let mut r = Robot::new();
    r.click(100.0, 152.0);
    assert_eq!(r.shell.page, Page::Cleanup);
    r.round();
    r.work();
    assert_eq!((r.stage(Page::Cleanup), r.stage(Page::SmartCare)), (Stage::Results, Stage::Results));
    let picked = |r: &mut Robot, page| r.shell.flow(page).unwrap().targets().len();
    assert_eq!((picked(&mut r, Page::Cleanup), picked(&mut r, Page::SmartCare)), (3, 3));

    // Review everything, then ask to clean: a question comes up and Esc drops it.
    r.click(725.0, 157.0);
    assert_eq!(r.stage(Page::Cleanup), Stage::Review(0));
    r.click(1140.0, 668.0);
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
    assert_eq!(rows(&mut r, Page::SmartCare), [3, 0, 1, 0, 1]);
    assert_eq!(rows(&mut r, Page::Cleanup).iter().sum::<usize>(), 4);
    let row = r.shell.flow(Page::SmartCare).unwrap().section.groups[4].items[0].clone();
    assert!(row.picked && row.name == "bill (1).pdf" && row.tip.contains("bill.pdf"), "{row:?}");
    // The card's own button opens the list.
    r.click(1116.0, 543.0);
    assert_eq!(r.stage(Page::SmartCare), Stage::Review(4));
}

/// The extra pictures lie under the one that stays, and that one can't be chosen.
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
    assert_eq!((r.stage(Page::Clutter), r.stage(Page::Cleanup)), (Stage::Scanning, Stage::Intro));
    r.work();
    assert_eq!(r.stage(Page::Clutter), Stage::Results);
    let rows = |r: &mut Robot, nth: usize| -> Vec<_> {
        let items = &r.shell.flow(Page::Clutter).unwrap().section.groups[nth].items;
        items.iter().map(|i| (i.name.clone(), i.detail.clone(), i.picked, i.locked, i.picture.is_some())).collect()
    };
    let row = |name: &str, detail: &str, picked, locked, picture| (name.to_owned(), detail.to_owned(), picked, locked, picture);
    assert_eq!(rows(&mut r, 0), [row("Movies.mov", "today", false, false, false)]);
    assert_eq!(rows(&mut r, 1), []);
    assert_eq!(rows(&mut r, 2), [row("view.bmp", "Stays · Downloads", false, true, true), row("view small.bmp", "Documents", false, false, true)]);
    let copies = [
        row("bill.pdf", "Stays · Documents", false, true, false),
        row("bill (1).pdf", "Downloads", true, false, false),
        row("bill.pdf", "Downloads", true, false, false),
    ];
    assert_eq!(rows(&mut r, 3), copies);
    let stays = r.shell.flow(Page::Clutter).unwrap().section.groups[3].items[0].tag;
    assert_eq!(r.shell.path(Page::Clutter, stays), Some(home.join("Documents/bill.pdf")));

    // The one that stays goes with the last of the others.
    let flow = r.shell.flow(Page::Clutter).unwrap();
    let extra: HashSet<usize> = flow.section.groups[3].items[1..].iter().map(|i| i.tag).collect();
    flow.stage = Stage::Results;
    settle(flow, &extra, &HashMap::new(), false);
    assert_eq!(rows(&mut r, 3), []);
    assert_eq!(rows(&mut r, 2).len(), 2);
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
    assert_eq!((r.stage(Page::SmartCare), r.stage(Page::Clutter), r.shell.waiting.len()), (Stage::Scanning, Stage::Scanning, 1));
    // Stopping the one that waits leaves the other alone.
    r.shell.react(Page::Clutter, Event::ScanStopped);
    assert_eq!((r.stage(Page::Clutter), r.shell.waiting.len()), (Stage::Intro, 0));
    r.shell.react(Page::Clutter, Event::ScanStarted);
    r.work();
    assert_eq!((r.stage(Page::SmartCare), r.stage(Page::Clutter)), (Stage::Results, Stage::Results));
    let large: Vec<_> = r.shell.session.report(Part::Clutter).items.iter().map(|i| i.path.clone()).collect();
    assert_eq!(large, [r.shell.session.home().join("Downloads/film.mov")]);
}

/// The files vanish between the scan and the cleanup, so nothing reaches the real Trash.
#[test]
fn a_failed_cleanup_says_why_and_counts_nothing() {
    let mut r = Robot::new();
    r.click(100.0, 152.0);
    r.round();
    r.work();
    for folder in ["Library/Caches", "Library/Logs"] {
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
    assert_eq!(flow.stage, Stage::Done);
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
        assert_eq!(r.shell.phase(), Phase::Idle);
    }
}

#[test]
fn tools_and_side_pages_answer() {
    let mut r = Robot::new();
    r.click(100.0, 614.0);
    assert_eq!(r.shell.page, Page::Tools);
    // The browser's tour: the last step has nothing to start.
    r.click(515.0, 399.0);
    assert_eq!(r.shell.page, Page::Browser);
    for _ in 0..5 {
        r.round();
    }
    assert_eq!(r.shell.page, Page::Browser);
    r.click(300.0, 35.0);
    assert_eq!(r.shell.page, Page::Tools);
    r.click(822.0, 399.0);
    assert!(r.shell.wipe.is_some());
    r.key(Key::Escape);
    assert!(r.shell.wipe.is_none());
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

#[test]
fn groups_are_ticked_off_when_their_last_item_is_done() {
    let at = |done| paced([1, 3].into_iter(), done);
    assert_eq!([at(0), at(1), at(4)], [0.0, 0.5, 1.0]);
    assert!(at(3) > 0.8 && at(3) < 1.0);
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
    assert_eq!(groups.iter().map(|g| g.items.len()).collect::<Vec<_>>(), [0, 1, 0, 1, 1]);
    assert!(groups[2].opens && groups.iter().all(|g| g.picked().count() == 0));
    let (paint, left) = (&groups[1].items[0], &groups[3].items[0]);
    assert!(paint.name == "Paint" && paint.tip.contains("~/Library/Preferences/com.maker.paint.plist"), "{}", paint.tip);
    assert_eq!((left.name.as_str(), left.detail.as_str()), ("org.gone.writer", tr("App data")));

    // An app that was replaced since the scan stays, and so do its files.
    std::fs::rename(home.join("Applications/Paint.app"), home.join("Applications/Away")).unwrap();
    put("Applications/Paint.app/Contents/Info.plist", info);
    r.shell.show_list(2);
    r.wait(0.3);
    r.click(586.0, 275.0);
    assert_eq!(r.shell.flow(Page::Applications).unwrap().targets().len(), 1);
    r.click(1130.0, 668.0);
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

    let tick = |r: &mut Robot, row: usize| r.click(304.0, 147.0 + 46.0 * row as f32);
    let review = |r: &mut Robot| {
        r.click(1140.0, 668.0);
        assert_eq!(r.stage(Page::DiskMap), Stage::Review(0));
        r.shell.flow(Page::DiskMap).unwrap().targets().iter().map(|(_, i)| (i.name.clone(), i.detail.clone(), i.tag)).collect::<Vec<_>>()
    };
    // Documents itself stays: its box only opens it. What is in it can go, and so can Projects.
    tick(&mut r, 0);
    tick(&mut r, 0);
    r.click(300.0, 87.0);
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
    flow.map_done(before);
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
    let folder = other.path().canonicalize().unwrap();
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
    assert_eq!(flow.section.found, "One suggested task is ready");
    assert_eq!(flow.section.groups.iter().map(|g| g.items.len()).collect::<Vec<_>>(), [3, 0, 1, 0]);
    assert_eq!(flow.targets().iter().map(|(_, i)| i.name.as_str()).collect::<Vec<_>>(), ["Forget remembered web addresses"]);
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
    assert_eq!(r.shell.note.as_ref().unwrap().0, "4 tasks weren't done");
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
    assert_eq!((card.items.len(), card.on, card.soon), (1, false, false));
    assert_eq!(flow.targets().len(), 3, "the card that needs the password is off");
    flow.section.groups[2].on = true;
    flow.stage = Stage::Cleaning;
    for folder in ["Library/Caches", "Library/Logs"] {
        std::fs::remove_dir_all(r.shell.session.home().join(folder)).unwrap();
    }
    r.shell.react(Page::SmartCare, Event::CleanStarted);
    assert_eq!((r.shell.waiting.len(), matches!(r.shell.running, Some(Running::Clean(Page::SmartCare, 3)))), (1, true));
    r.work();
    assert_eq!(r.stage(Page::SmartCare), Stage::Results);
    let groups = &r.shell.flow(Page::SmartCare).unwrap().section.groups;
    assert_eq!((groups[0].items[0].detail.as_str(), groups[2].items[0].detail.as_str()), ("no longer there", "only for your own home folder"));
    assert!(r.shell.flow(Page::SmartCare).unwrap().targets().is_empty());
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
        assert_eq!(rows.iter().map(|r| r.2).collect::<Vec<_>>(), [false, true, false]);
        rows[0].2 = true;
    }
    r.shell.react(Page::Protection, Event::ControlChanged);
    assert_eq!(r.shell.session.look(), Look { deep: true, mail: true, disks: false });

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
        parts: Some(Box::new(Parts { guarded, about: Some(About::Threat { name: "MACOS.TEST".into(), agents: Vec::new() }), ..Parts::default() })),
    };
    let report = Report { items: vec![threat("Bad.app", false), threat("Worse.app", true)], ..Report::default() };
    let found =
        Protection { checked: Some(1200), recents: vec![(Recent::Documents, 10)], weak: vec![Weak::FileVault, Weak::Firewall], ..Protection::default() };
    let cards = results::protection(&report, &found, std::path::Path::new("/home"));
    assert_eq!(results::protection_title(&report, &found), "2 threats found");
    let rows: Vec<_> = cards[0].items.iter().map(|i| (i.detail.as_str(), i.picked, i.locked)).collect();
    assert_eq!(rows, [("MACOS.TEST", true, false), ("MACOS.TEST · Remove in Finder", false, true)]);
    assert_eq!(cards[0].bytes(), 0, "a threat is counted, not weighed");
    // Recent items can't be put back, so nobody chooses them but the person.
    assert!(!cards[3].items[0].picked);
    assert!(cards[4].opens && cards[4].items.iter().all(|i| i.locked));
    assert_eq!(cards[4].items.len(), 2);
    let nothing = Protection { checked: None, ..Protection::default() };
    assert_eq!(results::protection(&Report::default(), &nothing, std::path::Path::new("/home")).len(), 4);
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
    let cards = results::cloud(&report, std::path::Path::new("/home"), 400 * DAY);
    let rows = |n: usize| cards[n].items.iter().map(|i| (i.detail.as_str(), i.picked, i.locked)).collect::<Vec<_>>();
    assert_eq!(rows(0), [("5 days ago", false, false), ("Shared · 5 days ago", false, false), ("Remove in Finder", false, true)]);
    assert_eq!(rows(1), [("3 months ago", true, false), ("yesterday", false, false)]);
    assert!(cards[0].verb.is_empty() && !cards[1].verb.is_empty());
    assert_eq!(results::cloud_title(&report), "5 cloud files to look at");

    let freed = |drive: &str, bytes| Freed { time: 0, drive: drive.into(), bytes };
    let shares = results::clouds(&[freed("Dropbox", 5), freed("Box", 9), freed("Dropbox", 6)]);
    assert_eq!(shares.iter().map(|s| (s.name.as_str(), s.bytes)).collect::<Vec<_>>(), [("Dropbox", 11), ("Box", 9)]);
}
