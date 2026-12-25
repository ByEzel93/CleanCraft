//! The Settings page: what it shows, and what each of its lines does.
use crate::i18n::{fill, tr};
use crate::pages::Page;
use buton3d::Icon;
use buton3d::pages::{Line, Settings, Tab};
use cleancraft_core::Category;
use cleancraft_core::alerts::Topic;
use cleancraft_core::protection::Depth;
use cleancraft_engine::{Care, Command, Language, Motion, Prefs, Remind, Session, Shelf};
use std::path::PathBuf;

/// What a line does. Switches and choices are read from the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    Nothing,
    Motion,
    Language,
    Sounds,
    Menu,
    AtLogin,
    Remind,
    Wipe,
    Tell(Topic),
    Live,
    Skip(Category),
    Leave(Care),
    Depth,
    Archives,
    Images,
    Mail,
    Disks,
    DiskAccess,
    Unignore(Shelf, PathBuf),
    UnignoreAll,
}

/// The kinds of files Cleanup looks for, in the order of its cards.
const KINDS: [Category; 16] = [
    Category::AppCaches,
    Category::SystemCaches,
    Category::Logs,
    Category::SystemLogs,
    Category::BrokenPreferences,
    Category::BrokenAgents,
    Category::OldBackups,
    Category::DeletedUsers,
    Category::AppExtras,
    Category::Xcode,
    Category::DevTools,
    Category::AiTools,
    Category::AiModels,
    Category::MailDownloads,
    Category::DiskImages,
    Category::Trash,
];

fn page_of(care: Care) -> Page {
    match care {
        Care::Cleanup => Page::Cleanup,
        Care::Protection => Page::Protection,
        Care::Performance => Page::Performance,
        Care::Applications => Page::Applications,
        Care::Clutter => Page::Clutter,
    }
}

/// The tabs, and what each of their lines does.
pub fn tabs(session: &Session, access: bool) -> (Vec<Tab>, Vec<Vec<Deed>>) {
    let prefs = session.prefs();
    let head = |text: &str| (Line::Head(text.to_owned()), Deed::Nothing);
    let note = |text: &str| (Line::Note(text.to_owned()), Deed::Nothing);
    let switch = |name: &str, note: &str, on, deed| (Line::switch(name, note, on), deed);
    let choice =
        |name: &str, options: [&str; 3], picked, deed| (Line::Choice { name: name.to_owned(), options: options.map(str::to_owned).into(), picked }, deed);

    let motion = match prefs.motion {
        Motion::System => 0,
        Motion::On => 1,
        Motion::Off => 2,
    };
    let language = match prefs.language {
        Language::System => 0,
        Language::English => 1,
        Language::Turkish => 2,
    };
    let depth = match prefs.look.depth {
        Depth::Quick => 0,
        Depth::Balanced => 1,
        Depth::Deep => 2,
    };
    let entry = |icon, name: &str, note: String, button: &str| Line::Entry { icon, name: name.to_owned(), note, button: button.to_owned() };
    let (disk, button) = if access { (tr("Turned on for CleanCraft."), "") } else { (tr("Some folders can't be looked into without it."), tr("Open")) };
    let mut general = vec![
        head(tr("General")),
        choice(tr("Language"), [tr("System"), "English", "Türkçe"], language, Deed::Language),
        choice(tr("Moving colours"), [tr("System"), tr("On"), tr("Off")], motion, Deed::Motion),
        switch(tr("Sounds"), tr("A short sound when a scan or a cleanup is finished."), prefs.sounds, Deed::Sounds),
        switch(tr("Menu in the menu bar"), tr("Shows how your Mac is doing. CleanCraft stays there when you close its window."), prefs.menu, Deed::Menu),
        head(tr("Full Disk Access")),
        (entry(Icon::Lock, tr("Full Disk Access"), disk.to_owned(), button), Deed::DiskAccess),
    ];

    if let Some(on) = session.starts_at_login() {
        let line = switch(tr("Open at login"), tr("CleanCraft waits in the menu bar, without a window."), on, Deed::AtLogin);
        let below = general.iter().position(|(_, deed)| *deed == Deed::Menu).map_or(general.len(), |n| n + 1);
        general.insert(below, line);
    }

    let mut scanning = vec![head(tr("Smart Care")), note(tr("What Smart Care takes care of:"))];
    scanning.extend(Care::ALL.map(|c| switch(page_of(c).label(), "", !prefs.leave.contains(&c), Deed::Leave(c))));
    scanning.extend([head(tr("Cleanup")), note(tr("What a scan looks for, on the Cleanup page and in Smart Care:"))]);
    scanning.extend(KINDS.map(|c| switch(tr(c.title()), "", !prefs.skip.contains(&c), Deed::Skip(c))));

    let protection = vec![
        head(tr("Malware Scan")),
        choice(tr("How thoroughly"), [tr("Quick"), tr("Balanced"), tr("Deep")], depth, Deed::Depth),
        note(tr("Quick looks at what runs or starts by itself, Balanced also at downloads and apps, Deep at every folder.")),
        switch(tr("Look at mail attachments"), tr("What came with your mails is checked too."), prefs.look.mail, Deed::Mail),
        switch(tr("Look at connected disks"), tr("External disks and memory sticks."), prefs.look.disks, Deed::Disks),
        switch(tr("Look into archives"), tr("What is packed in ZIP files and the like."), prefs.look.archives, Deed::Archives),
        switch(tr("Look into disk images"), tr("DMG files are opened for a moment, without a window."), prefs.look.images, Deed::Images),
        head(tr("Live Protection")),
        switch(
            tr("Check new files as they arrive"),
            tr("Downloads, new apps and what starts by itself, while CleanCraft is in the menu bar."),
            prefs.live,
            Deed::Live,
        ),
    ];

    // The cleanup can be weekly, the wipe every two weeks.
    let often = |remind| match remind {
        Remind::Never => 0,
        Remind::Weekly | Remind::Fortnightly => 1,
        Remind::Monthly => 2,
    };
    let tell = |topic, name: &str, note: &str| switch(name, note, !prefs.quiet.contains(&topic), Deed::Tell(topic));
    let notices = vec![
        head(tr("Notifications")),
        note(tr("They come while CleanCraft is in the menu bar. Nothing is said twice on one day.")),
        choice(tr("Remind me to clean up"), [tr("Never"), tr("Every week"), tr("Every month")], often(prefs.remind), Deed::Remind),
        choice(tr("Remind me to wipe the screen"), [tr("Never"), tr("Every 2 weeks"), tr("Every month")], often(prefs.wipe), Deed::Wipe),
        tell(Topic::Finished, tr("Finished work"), tr("When a scan or a cleanup ends while the window is hidden.")),
        tell(Topic::LowDisk, tr("Disk almost full"), tr("Less than 10 GB are free.")),
        tell(Topic::FailingDisk, tr("Failing disk"), tr("The disk itself warns that it may break soon.")),
        tell(Topic::FullTrash, tr("Large Trash"), tr("More than 5 GB wait in the Trash.")),
        tell(Topic::ShortMemory, tr("Memory running short"), tr("macOS says that apps need more than there is.")),
        tell(Topic::AppInTrash, tr("Apps thrown away by hand"), tr("Their files stay behind. CleanCraft offers to take them along.")),
    ];

    let count = session.ignored().iter().count();
    let mut ignored = vec![head(tr("Ignore List"))];
    if count == 0 {
        ignored.push(note(tr("Nothing is hidden. Right-click a row in any list and choose Ignore.")));
    } else {
        ignored.push(note(tr("These don't show up in results. A change counts from the next scan.")));
        ignored.push((entry(Icon::Layers, &fill("{} items are hidden", &[&count.to_string()]), String::new(), tr("Show All Again")), Deed::UnignoreAll));
    }
    for (shelf, path) in session.ignored().iter() {
        let place = match shelf {
            Shelf::Files(category) => tr(category.title()),
            Shelf::Updates => tr("Updates"),
            Shelf::Startup => tr("Starts by itself"),
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let folder = crate::results::short(path.parent().unwrap_or(path), session.home());
        ignored.push((entry(Icon::Folder, &name, format!("{place} · {folder}"), tr("Show Again")), Deed::Unignore(shelf, path.to_path_buf())));
    }

    let tab = |icon, page: Page, name: &str, lines: Vec<(Line, Deed)>| {
        let (lines, deeds): (Vec<Line>, Vec<Deed>) = lines.into_iter().unzip();
        (Tab { icon, theme: page.theme(), name: name.to_owned(), lines }, deeds)
    };
    [
        tab(Icon::Nut, Page::SmartCare, tr("General"), general),
        tab(Icon::Search, Page::Cleanup, tr("Scanning"), scanning),
        tab(Icon::Shield, Page::Protection, tr("Protection"), protection),
        tab(Icon::Bell, Page::Performance, tr("Notifications"), notices),
        tab(Icon::Close, Page::Applications, tr("Ignore List"), ignored),
    ]
    .into_iter()
    .unzip()
}

pub fn page() -> Settings {
    Settings { theme: Page::Settings.theme(), title: Page::Settings.label().to_owned(), tabs: Vec::new(), at: 0 }
}

/// Puts `item` into the set or takes it out.
fn put<T: Ord>(set: &mut std::collections::BTreeSet<T>, item: T, inside: bool) {
    if inside {
        set.insert(item);
    } else {
        set.remove(&item);
    }
}

/// The command for a line that was changed.
pub fn command(line: &Line, deed: &Deed, prefs: &Prefs) -> Option<Command> {
    let mut new = prefs.clone();
    let on = matches!(line, Line::Switch { on: true, .. });
    let picked = if let Line::Choice { picked, .. } = line { *picked } else { 0 };
    match deed.clone() {
        Deed::Nothing => return None,
        Deed::DiskAccess => return Some(Command::OpenDiskAccess),
        Deed::Unignore(shelf, path) => return Some(Command::Unignore(shelf, path)),
        Deed::UnignoreAll => return Some(Command::UnignoreAll),
        Deed::Motion => {
            new.motion = match picked {
                0 => Motion::System,
                1 => Motion::On,
                _ => Motion::Off,
            }
        }
        Deed::Language => {
            new.language = match picked {
                0 => Language::System,
                1 => Language::English,
                _ => Language::Turkish,
            }
        }
        Deed::Sounds => new.sounds = on,
        Deed::Menu => new.menu = on,
        Deed::AtLogin => return Some(Command::StartAtLogin(on)),
        Deed::Remind => {
            new.remind = match picked {
                0 => Remind::Never,
                1 => Remind::Weekly,
                _ => Remind::Monthly,
            }
        }
        Deed::Wipe => {
            new.wipe = match picked {
                0 => Remind::Never,
                1 => Remind::Fortnightly,
                _ => Remind::Monthly,
            }
        }
        Deed::Tell(topic) => put(&mut new.quiet, topic, !on),
        Deed::Live => new.live = on,
        Deed::Skip(category) => put(&mut new.skip, category, !on),
        Deed::Leave(care) => put(&mut new.leave, care, !on),
        Deed::Depth => {
            new.look.depth = match picked {
                0 => Depth::Quick,
                1 => Depth::Balanced,
                _ => Depth::Deep,
            }
        }
        Deed::Archives => new.look.archives = on,
        Deed::Images => new.look.images = on,
        Deed::Mail => new.look.mail = on,
        Deed::Disks => new.look.disks = on,
    }
    Some(Command::Prefer(new))
}
