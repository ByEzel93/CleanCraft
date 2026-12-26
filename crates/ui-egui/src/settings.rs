//! The settings window: what its tabs show, and what each of their controls does.
use crate::care::family;
use crate::i18n::{fill, tr};
use crate::pages::{MAC, Page};
use buton3d::pages::settings::{Body, Change, Line, Menu, Node, Part, Pile, Set, Settings, Side, Tab, Thing, Words};
use buton3d::pages::size_text;
use buton3d::{Icon, Outline, Theme};
use cleancraft_core::alerts::{FULL_TRASH_CHOICES, LOW_DISK_CHOICES, Topic};
use cleancraft_core::protection::Depth;
use cleancraft_core::{Category, is_looked_for};
use cleancraft_engine::{Care, Command, Hitch, Language, Motion, Prefs, Remind, Renewal, Session, Shelf, Site, Tweak, VERSION};
use std::path::PathBuf;

/// What a control does. A page knows its controls by their place among these.
#[derive(Clone, Debug)]
pub enum Deed {
    /// A box that is ticked or not.
    Set(fn(&mut Prefs, bool)),
    /// One of a list.
    Pick(fn(&mut Prefs, usize)),
    Tell(Topic),
    Skip(Vec<Category>),
    Leave(Care),
    AtLogin,
    /// Changes a setting of macOS itself.
    Tweak(fn(bool) -> Tweak),
    Do(Vec<Command>),
    /// Asks for a file that this list never shows.
    Add(Shelf),
}

/// What has to happen after a click.
#[derive(Debug, Default)]
pub struct Outcome {
    pub commands: Vec<Command>,
    pub ask_for: Option<Shelf>,
}

/// Puts `item` into the set or takes it out.
fn put<T: Ord>(set: &mut std::collections::BTreeSet<T>, item: T, inside: bool) {
    if inside {
        set.insert(item);
    } else {
        set.remove(&item);
    }
}

impl Deed {
    pub fn answer(&self, change: Change, prefs: &Prefs) -> Outcome {
        let mut new = prefs.clone();
        match (self, change) {
            (Self::Set(set), Change::On(_, on)) => set(&mut new, on),
            (Self::Pick(set), Change::Picked(_, nth)) => set(&mut new, nth),
            (Self::Tell(topic), Change::On(_, on)) => put(&mut new.quiet, *topic, !on),
            (Self::Skip(all), Change::On(_, on)) => all.iter().for_each(|c| put(&mut new.skip, *c, !on)),
            (Self::Leave(care), Change::On(_, on)) => put(&mut new.leave, *care, !on),
            (Self::AtLogin, Change::On(_, on)) => return Outcome { commands: vec![Command::StartAtLogin(on)], ask_for: None },
            (Self::Tweak(tweak), Change::On(_, on)) => {
                let question = tr("CleanCraft wants to change how sudo asks for your password.").to_owned();
                return Outcome { commands: vec![Command::Tweak(tweak(on), question)], ask_for: None };
            }
            (Self::Do(commands), Change::Pressed(_)) => return Outcome { commands: commands.clone(), ask_for: None },
            (Self::Add(shelf), Change::Pressed(_)) => return Outcome { commands: Vec::new(), ask_for: Some(*shelf) },
            _ => return Outcome::default(),
        }
        Outcome { commands: vec![Command::Prefer(new)], ask_for: None }
    }
}

/// Gives each deed its number.
#[derive(Default)]
pub(crate) struct Book(pub(crate) Vec<Deed>);

impl Book {
    fn note(&mut self, deed: Deed) -> usize {
        self.0.push(deed);
        self.0.len() - 1
    }
    fn set(&mut self, name: &str, on: bool, set: fn(&mut Prefs, bool)) -> Line {
        Line::check(self.note(Deed::Set(set)), name, on)
    }
    fn tell(&mut self, name: &str, prefs: &Prefs, topic: Topic) -> Line {
        Line::check(self.note(Deed::Tell(topic)), name, !prefs.quiet.contains(&topic))
    }
    fn pick(&mut self, name: &str, options: &[&str], picked: usize, set: fn(&mut Prefs, usize)) -> Line {
        let menu = Menu { options: options.iter().map(|o| (*o).to_owned()).collect(), picked };
        Line::Pick { key: self.note(Deed::Pick(set)), name: name.to_owned(), menu }
    }
}

fn part(title: &str, note: &str, lines: Vec<Line>) -> Part {
    Part { title: title.to_owned(), note: note.to_owned(), lines }
}

const REMIND: [Remind; 4] = [Remind::ThreeDays, Remind::Weekly, Remind::Fortnightly, Remind::Monthly];
const WIPE: [Remind; 2] = [Remind::Fortnightly, Remind::Monthly];
const MOTION: [Motion; 3] = [Motion::System, Motion::Off, Motion::On];
const LANGUAGE: [Language; 3] = [Language::System, Language::English, Language::Turkish];
const DEPTH: [Depth; 3] = [Depth::Quick, Depth::Balanced, Depth::Deep];

/// Where `now` stands among the choices.
fn place<T: PartialEq>(all: &[T], now: &T) -> usize {
    all.iter().position(|one| one == now).unwrap_or_default()
}

/// Takes the choice at this place.
fn choose<T: Copy>(value: &mut T, all: &[T], nth: usize) {
    if let Some(one) = all.get(nth) {
        *value = *one;
    }
}

/// What is known about a newer CleanCraft, and what can be done about it.
pub(crate) struct News {
    pub good: bool,
    /// Empty when there is nothing to say yet.
    pub text: String,
    /// Empty when there is nothing to press.
    pub button: &'static str,
    pub deed: Command,
    pub note: &'static str,
}

pub(crate) fn news(renewal: &Renewal) -> News {
    let (good, text, button, deed) = match renewal {
        Renewal::Unknown => (true, String::new(), tr("Look Now"), Command::LookForRenewal),
        Renewal::Homemade => (true, String::new(), "", Command::LookForRenewal),
        Renewal::Looking => (true, tr("Looking for a new version…").to_owned(), "", Command::LookForRenewal),
        Renewal::Silent => (false, tr("GitHub couldn't be reached").to_owned(), tr("Look Again"), Command::LookForRenewal),
        Renewal::Newest => (true, fill("CleanCraft {} is the newest version", &[VERSION]), tr("Look Now"), Command::LookForRenewal),
        Renewal::Ready(new) => (false, fill("CleanCraft {} is here", &[new]), tr("Install and Reopen"), Command::Renew),
        Renewal::Loading(new) => (true, fill("Installing CleanCraft {}…", &[new]), "", Command::Renew),
        Renewal::Done(_) => (true, tr("The new version is in place and opens in a moment").to_owned(), "", Command::Renew),
        Renewal::Failed(_, Hitch::Load) => (false, tr("The new version couldn't be loaded").to_owned(), tr("Try Again"), Command::Renew),
        Renewal::Failed(_, Hitch::Signature) => (false, tr("The new version isn't signed by us").to_owned(), tr("Try Again"), Command::Renew),
        Renewal::Failed(_, Hitch::Place) => (false, tr("CleanCraft can't be replaced where it is").to_owned(), tr("Try Again"), Command::Renew),
    };
    let note = match renewal {
        Renewal::Homemade => tr("This copy isn't from a release, so no new version takes its place."),
        Renewal::Failed(_, Hitch::Signature) => tr("It wasn't installed. You can tell us about it on GitHub."),
        Renewal::Failed(_, Hitch::Place) => tr("Move CleanCraft to the Applications folder and open it there, or get the new version from GitHub."),
        Renewal::Ready(_) => tr("The version you have now goes to the Trash."),
        _ => "",
    };
    News { good, text, button, deed, note }
}

pub(crate) fn renewal(book: &mut Book, prefs: &Prefs, renewal: &Renewal) -> Vec<Line> {
    let News { good, text, button, deed, note } = news(renewal);
    let text = if text.is_empty() { format!("CleanCraft {VERSION}") } else { text };
    let mut lines = vec![Line::State { key: book.note(Deed::Do(vec![deed])), good, text, button: button.to_owned() }];
    lines.extend((!note.is_empty()).then(|| Line::Note(note.to_owned())));
    if matches!(renewal, Renewal::Ready(_) | Renewal::Failed(..)) {
        let key = book.note(Deed::Do(vec![Command::Visit(Site::Release)]));
        lines.push(Line::State { key, good: true, text: tr("What has changed").to_owned(), button: tr("Open GitHub").to_owned() });
    }
    let daily = book.set(tr("Look for new versions once a day"), prefs.renew, |p, on| p.renew = on);
    lines.push(daily.tip(tr("CleanCraft asks GitHub which version is the newest. Nothing about you or your files is sent.")));
    lines
}

fn general(book: &mut Book, session: &Session, access: bool) -> Body {
    let (prefs, tweaks) = (session.prefs(), session.tweaks());
    let open = book.note(Deed::Do(vec![Command::OpenDiskAccess]));
    let state = |good, text: &str, button: &str| Line::State { key: open, good, text: text.to_owned(), button: button.to_owned() };
    let access = if access {
        vec![state(true, tr("CleanCraft has Full Disk Access"), "")]
    } else {
        vec![
            state(false, tr("CleanCraft has no Full Disk Access"), tr("Turn On…")),
            Line::Note(tr("Without it macOS keeps some folders shut, such as Mail and the Trash.").to_owned()),
        ]
    };
    let window = vec![
        book.set(tr("Play a sound when a scan or a cleanup is finished"), prefs.sounds, |p, on| p.sounds = on),
        book.set(tr("Keep the icon in the Dock while the window is closed"), prefs.dock, |p, on| p.dock = on)
            .tip(tr("Without it CleanCraft is only in the menu bar until you open its window again.")),
    ];
    let looks = [
        book.pick(tr("Reduce motion:"), &[tr("System"), tr("On"), tr("Off")], place(&MOTION, &prefs.motion), |p, n| choose(&mut p.motion, &MOTION, n)),
        book.pick(tr("Language:"), &[tr("System"), "English", "Türkçe"], place(&LANGUAGE, &prefs.language), |p, n| choose(&mut p.language, &LANGUAGE, n)),
    ];
    if !MAC {
        return Body::Plain(vec![part(tr("General"), "", looks.into())]);
    }
    let all = window.into_iter().chain(looks).collect();
    let touch = tweaks.touch.map(|on| {
        Line::check(book.note(Deed::Tweak(Tweak::Touch)), tr("Use Touch ID for sudo in the terminal"), on)
            .tip(tr("The password still works. macOS asks for it once to change this."))
    });
    let tidy = tweaks.tidy.map(|on| {
        Line::check(book.note(Deed::Tweak(Tweak::Tidy)), tr("Leave no .DS_Store files on network and USB disks"), on)
            .tip(tr("Finder keeps the look of a folder in them. It counts after you log in again."))
    });
    let mut parts = vec![part(tr("General"), "", all), part(tr("Full Disk Access"), "", access)];
    parts.push(part("CleanCraft", "", renewal(book, prefs, session.renewal())));
    let own: Vec<Line> = touch.into_iter().chain(tidy).collect();
    if !own.is_empty() {
        parts.push(part("macOS", "", own));
    }
    Body::Plain(parts)
}

/// The kinds of files Cleanup looks for. Those that belong together share a branch.
fn branches() -> [(Theme, Icon, &'static str, &'static [Category]); 5] {
    use Category::{
        AiModels, AiTools, AppCaches, AppExtras, BrokenAgents, BrokenPreferences, DeletedUsers, DevTools, DiskImages, HalfDownloads, Logs, MailDownloads,
        OldBackups, OldVersions, SystemCaches, SystemLogs, Temporary, Trash, Xcode,
    };
    const JUNK: &[Category] = &[
        AppCaches,
        SystemCaches,
        Logs,
        SystemLogs,
        Temporary,
        BrokenPreferences,
        BrokenAgents,
        OldBackups,
        DeletedUsers,
        AppExtras,
        OldVersions,
        HalfDownloads,
        DiskImages,
    ];
    [
        (Theme::GREEN, Icon::Drop, tr("System Junk"), JUNK),
        (Theme::INDIGO, Icon::Code, tr("Developer Junk"), &[Xcode, DevTools]),
        (Theme::VIOLET, Icon::Spark, tr("AI Files"), &[AiTools, AiModels]),
        (Theme::SKY, Icon::Mail, tr("Mail Attachments"), &[MailDownloads]),
        (Theme::TEAL, Icon::Trash, tr("Trash Bins"), &[Trash]),
    ]
}

fn page_of(care: Care) -> Page {
    match care {
        Care::Cleanup => Page::Cleanup,
        Care::Protection => Page::Protection,
        Care::Performance => Page::Performance,
        Care::Applications => Page::Applications,
        Care::Clutter => Page::Clutter,
    }
}

fn scanning(book: &mut Book, prefs: &Prefs) -> Body {
    let leaf = |key, theme: Theme, icon, name: &str, on| Node { key, theme, icon, name: name.to_owned(), on, inner: Vec::new() };
    let care = Care::ALL.map(|c| {
        let page = page_of(c);
        leaf(book.note(Deed::Leave(c)), page.theme(), page.theme().icon, page.label(), !prefs.leave.contains(&c))
    });
    let cleanup = branches().into_iter().filter_map(|(theme, icon, name, kinds)| {
        let kinds: Vec<Category> = kinds.iter().copied().filter(|c| is_looked_for(*c, crate::pages::HOST)).collect();
        if kinds.is_empty() {
            return None;
        }
        let on = |c: &Category| !prefs.skip.contains(c);
        let whole = leaf(book.note(Deed::Skip(kinds.clone())), theme, icon, name, kinds.iter().all(on));
        let one = |c: &Category| {
            let family = family(*c);
            leaf(book.note(Deed::Skip(vec![*c])), theme, family.icon, &family.name, on(c))
        };
        // A branch with one kind is that kind.
        Some(Node { inner: if kinds.len() > 1 { kinds.iter().map(one).collect() } else { Vec::new() }, ..whole })
    });
    let cleanup = Set { name: Page::Cleanup.label().to_owned(), head: tr("What Cleanup looks for:").to_owned(), nodes: cleanup.collect() };
    let care = Set { name: Page::SmartCare.label().to_owned(), head: tr("What Smart Care takes care of:").to_owned(), nodes: care.into() };
    let sets = Page::SmartCare.ready().then_some(care).into_iter().chain([cleanup]).collect();
    Body::Tree { note: tr("Choose what your scans take in:").to_owned(), head: tr("Scans").to_owned(), sets }
}

fn notifications(book: &mut Book, prefs: &Prefs) -> Body {
    let often = |all: &[Remind], now| all.iter().position(|r| *r == now);
    let remind = often(&REMIND, prefs.remind);
    let wipe = often(&WIPE, prefs.wipe);
    let sizes = |all: [u64; 5]| all.iter().map(|b| size_text(*b)).collect::<Vec<_>>();
    let own = |all: &[&str]| all.iter().map(|o| (*o).to_owned()).collect::<Vec<_>>();
    let mut general = vec![
        book.set(tr("Remind me to run Smart Care"), remind.is_some(), |p, on| p.remind = if on { Remind::Weekly } else { Remind::Never }).with(
            book.note(Deed::Pick(|p, n| choose(&mut p.remind, &REMIND, n))),
            own(&[tr("Every 3 days"), tr("Every week"), tr("Every 2 weeks"), tr("Every month")]),
            remind.unwrap_or(1),
        ),
        book.set(tr("Remind me to wipe the screen"), wipe.is_some(), |p, on| p.wipe = if on { Remind::Fortnightly } else { Remind::Never }).with(
            book.note(Deed::Pick(|p, n| choose(&mut p.wipe, &WIPE, n))),
            own(&[tr("Every 2 weeks"), tr("Every month")]),
            wipe.unwrap_or_default(),
        ),
        book.tell(tr("Tell me when work ends while the window is hidden"), prefs, Topic::Finished),
        book.tell(tr("Tell me when a disk is connected"), prefs, Topic::NewDrive),
        book.tell(tr("Warn me when a connected device is running empty"), prefs, Topic::DeviceBattery)
            .tip(tr("Headphones, keyboards, mice and trackpads with less than 15% left.")),
    ];
    if !prefs.menu {
        general.push(Line::Note(tr("Notifications only come while the CleanCraft menu is on.").to_owned()));
    }
    let disk = vec![
        book.tell(tr("Warn me when free space is less than"), prefs, Topic::LowDisk).with(
            book.note(Deed::Pick(|p, n| choose(&mut p.low_disk, &LOW_DISK_CHOICES, n))),
            sizes(LOW_DISK_CHOICES),
            place(&LOW_DISK_CHOICES, &prefs.low_disk),
        ),
        book.tell(tr("Tell me when the Trash is larger than"), prefs, Topic::FullTrash).with(
            book.note(Deed::Pick(|p, n| choose(&mut p.full_trash, &FULL_TRASH_CHOICES, n))),
            sizes(FULL_TRASH_CHOICES),
            place(&FULL_TRASH_CHOICES, &prefs.full_trash),
        ),
        book.tell(tr("Warn me when a connected disk is almost full"), prefs, Topic::FullDrive),
        book.tell(tr("Warn me when the disk says that it may fail"), prefs, Topic::FailingDisk),
    ];
    let apps = vec![
        book.tell(tr("Offer to take an app's files along"), prefs, Topic::AppInTrash)
            .tip(tr("When you put an app into the Trash yourself, its files stay behind.")),
        book.tell(tr("Warn me when memory runs short"), prefs, Topic::ShortMemory),
        book.tell(tr("Tell me when one app takes too much memory"), prefs, Topic::GreedyApp).tip(tr("That is more than a third of all memory.")),
        book.tell(tr("Tell me when an app keeps the processor busy in the background"), prefs, Topic::BusyApp)
            .tip(tr("That is a whole processor core or more, for ten minutes.")),
    ];
    Body::Plain(vec![part(tr("General"), "", general), part(tr("Disk Space"), "", disk), part(tr("Applications"), "", apps)])
}

fn menu(book: &mut Book, prefs: &Prefs, at_login: Option<bool>) -> Body {
    let side = Side {
        theme: Theme::VIOLET,
        icon: None,
        title: tr("Menu on").to_owned(),
        text: String::new(),
        switch: Some((book.note(Deed::Set(|p, on| p.menu = on)), prefs.menu)),
    };
    let login =
        at_login.map(|on| Line::check(book.note(Deed::AtLogin), tr("Open at login"), on).tip(tr("CleanCraft waits in the menu bar, without a window.")));
    let own = part(
        tr("CleanCraft Menu"),
        tr("Shows in the menu bar how your Mac is doing and has the most useful tools at hand. CleanCraft stays there when you close its window."),
        login.into_iter().collect(),
    );
    let hints = part(
        tr("Recommendations"),
        tr("Offers what would do your Mac good right now, such as freeing up memory or opening a full Trash."),
        vec![book.set(tr("Show recommendations"), prefs.hints, |p, on| p.hints = on)],
    );
    let drives = part(
        tr("Connected Disks and Devices"),
        tr("Lists how much room is left on connected disks, and how full the batteries of headphones, keyboards and mice are."),
        vec![book.set(tr("Show them in the menu"), prefs.drives, |p, on| p.drives = on)],
    );
    Body::Beside(side, vec![own, hints, drives])
}

fn protection(book: &mut Book, prefs: &Prefs) -> Body {
    let look = prefs.look;
    let side = Side {
        theme: Theme::MAGENTA,
        icon: Some(Icon::Shield),
        title: "XPROTECT".to_owned(),
        text: tr("Threats are found with macOS's own malware rules").to_owned(),
        switch: None,
    };
    let watch = part(
        tr("Watching for malware"),
        tr("New files are checked as they arrive, and once a day CleanCraft looks for threats by itself, even when you don't run a scan."),
        vec![
            book.set(tr("Check new files as they arrive"), prefs.live, |p, on| p.live = on)
                .tip(tr("Downloads, new apps and what starts by itself, while CleanCraft is in the menu bar.")),
            book.set(tr("Look for threats in the background"), prefs.patrol, |p, on| p.patrol = on)
                .tip(tr("A quick look once a day, while your Mac is plugged in and CleanCraft is in the menu bar.")),
        ],
    );
    let options = part(
        tr("Scan options"),
        "",
        vec![
            book.set(tr("Look into DMG disk images"), look.images, |p, on| p.look.images = on)
                .tip(tr("They are opened for a moment, without a window. Damaged ones can hold up a scan.")),
            book.set(tr("Look at mail attachments"), look.mail, |p, on| p.look.mail = on),
            book.set(tr("Look into archives"), look.archives, |p, on| p.look.archives = on),
            book.set(tr("Look at connected disks"), look.disks, |p, on| p.look.disks = on),
            book.set(tr("Leave out files from iCloud and other clouds"), !look.clouds, |p, on| p.look.clouds = !on)
                .tip(tr("What comes from your own clouds is rarely a threat. Leaving it out makes a Deep Scan shorter.")),
        ],
    );
    let [speed, depth, purpose] = match look.depth {
        Depth::Quick => [tr("Fastest"), tr("On the surface"), tr("Looks at what runs now or starts by itself. Good for every day, or when time is short.")],
        Depth::Balanced => [
            tr("Moderate"),
            tr("In between"),
            tr("Looks at Downloads, the Desktop and all apps as well, where most threats arrive. The right choice for most people."),
        ],
        Depth::Deep => {
            [tr("Slowest"), tr("Thorough"), tr("Goes through every folder of your Mac. Best after something suspicious happened, or when you want to be sure.")]
        }
    };
    let fact = |name: &str, text: &str| Line::Fact { name: name.to_owned(), text: text.to_owned() };
    let modes = [tr("Quick Scan"), tr("Balanced Scan"), tr("Deep Scan")];
    let mode = vec![
        book.pick(tr("Scan mode:"), &modes, place(&DEPTH, &look.depth), |p, n| choose(&mut p.look.depth, &DEPTH, n)),
        fact(tr("Speed:"), speed),
        fact(tr("Depth:"), depth),
        fact(tr("Purpose:"), purpose),
    ];
    Body::Beside(side, vec![watch, options, part("", "", mode)])
}

/// Nothing to press: this part doesn't work yet.
fn mail() -> Body {
    let side = Side { theme: Page::Mail.theme(), icon: Some(Icon::Mail), title: tr("Mail Cleanup").to_owned(), text: tr("Soon").to_owned(), switch: None };
    let note = tr("The mail accounts that Mail Cleanup may look into will be listed here. This part isn't finished yet.");
    Body::Beside(side, vec![part(tr("Connected Mail Accounts"), note, Vec::new())])
}

/// The lists that things can be hidden from, the one that new things go to first.
fn piles() -> Vec<(Theme, Icon, &'static str, Vec<Shelf>)> {
    let files = |all: &[Category]| all.iter().map(|c| Shelf::Files(*c)).collect::<Vec<_>>();
    let junk = [branches()[0].3, branches()[1].3, &[Category::Trash]].concat();
    let mut all = vec![
        (Theme::GREEN, Icon::Drop, tr("System Junk"), files(&junk)),
        (Theme::TEAL, Icon::Folder, tr("Large & Old Files"), files(&[Category::LargeFiles, Category::Projects, Category::Worktrees])),
        (Theme::TEAL, Icon::Copy, tr("Duplicates"), files(&[Category::Duplicates])),
        (Theme::TEAL, Icon::Photo, tr("Similar Photos"), files(&[Category::SimilarPhotos])),
        (Theme::TEAL, Icon::Camera, tr("Screenshots"), files(&[Category::Screenshots])),
        (Theme::BLUE, Icon::Save, tr("Downloads"), files(&[Category::OldDownloads])),
        (Theme::SKY, Icon::Mail, tr("Mail Attachments"), files(&[Category::MailDownloads])),
        (Theme::MAGENTA, Icon::Bug, tr("Malware"), files(&[Category::Threats])),
        (Theme::BLUE, Icon::Apps, tr("Uninstaller"), files(&[Category::Apps, Category::UnusedApps, Category::AppLeftovers, Category::PlugIns])),
        (Theme::BLUE, Icon::Up, tr("Updates"), vec![Shelf::Updates]),
        (Theme::VIOLET, Icon::Spark, tr("AI Files"), files(branches()[2].3)),
        (Theme::ORANGE, Icon::Power, tr("Starts by itself"), vec![Shelf::Startup]),
        (Theme::PLUM, Icon::Layers, tr("Other"), vec![Shelf::Other]),
    ];
    all.retain(|(.., shelves)| shelves.iter().any(has_page));
    all
}

/// Whether something can be hidden from a page: some of them aren't there yet on every system.
fn has_page(shelf: &Shelf) -> bool {
    let page = match shelf {
        Shelf::Other => return true,
        Shelf::Updates => Page::Applications,
        Shelf::Startup => Page::Performance,
        Shelf::Files(Category::Threats) => Page::Protection,
        Shelf::Files(Category::Apps | Category::UnusedApps | Category::AppLeftovers | Category::PlugIns) => Page::Applications,
        Shelf::Files(c) if branches().iter().any(|(.., kinds)| kinds.contains(c)) => Page::Cleanup,
        Shelf::Files(_) => Page::Clutter,
    };
    page.ready()
}

fn ignored(book: &mut Book, session: &Session) -> Body {
    let mut lists: Vec<_> = piles().into_iter().map(|p| (p, Vec::<(Shelf, PathBuf)>::new())).collect();
    for (shelf, path) in session.ignored().iter() {
        let nth = lists.iter().position(|((.., shelves), _)| shelves.contains(&shelf)).unwrap_or(lists.len() - 1);
        if let Some((_, things)) = lists.get_mut(nth) {
            things.push((shelf, path.to_path_buf()));
        }
    }
    let piles: Vec<Pile> = lists
        .into_iter()
        .map(|((theme, icon, name, shelves), things)| {
            let back = |(shelf, path): &(Shelf, PathBuf)| Command::Unignore(*shelf, path.clone());
            let clear = book.note(Deed::Do(things.iter().map(back).collect()));
            // What starts by itself has no file that somebody could point at.
            let add = shelves.first().filter(|s| **s != Shelf::Startup).map(|s| book.note(Deed::Add(*s)));
            let thing = |it: &(Shelf, PathBuf)| Thing {
                key: book.note(Deed::Do(vec![back(it)])),
                icon: if it.1.extension().is_some_and(|x| x == "app") { Icon::Apps } else { icon },
                name: it.1.file_name().unwrap_or(it.1.as_os_str()).to_string_lossy().into_owned(),
                note: crate::results::short(it.1.parent().unwrap_or(&it.1), session.home()),
            };
            Pile { theme, icon, name: name.to_owned(), things: things.iter().map(thing).collect(), add, clear }
        })
        .collect();
    let clear = book.note(Deed::Do(vec![Command::UnignoreAll]));
    Body::Piles { note: tr("What you hid from the results of scans:").to_owned(), piles, clear }
}

/// The tabs, and what their controls do.
pub fn tabs(session: &Session, access: bool) -> (Vec<Tab>, Vec<Deed>) {
    let (prefs, mut book) = (session.prefs(), Book::default());
    let tab = |icon, name: &str, body| Tab { icon, name: name.to_owned(), body };
    let first = tab(Outline::Gear, tr("General"), general(&mut book, session, access));
    // The others belong to pages that aren't there yet.
    if !MAC {
        let scans = Page::Cleanup.ready().then(|| tab(Outline::Screen, tr("Scanning"), scanning(&mut book, prefs)));
        let hidden = tab(Outline::Never, tr("Ignore List"), ignored(&mut book, session));
        return (std::iter::once(first).chain(scans).chain([hidden]).collect(), book.0);
    }
    let tabs = vec![
        first,
        tab(Outline::Screen, tr("Scanning"), scanning(&mut book, prefs)),
        tab(Outline::Bell, tr("Notifications"), notifications(&mut book, prefs)),
        tab(Outline::Window, tr("Menu"), menu(&mut book, prefs, session.starts_at_login())),
        tab(Outline::Hand, tr("Protection"), protection(&mut book, prefs)),
        tab(Outline::Mail, tr("Mail Cleanup"), mail()),
        tab(Outline::Never, tr("Ignore List"), ignored(&mut book, session)),
    ];
    (tabs, book.0)
}

pub fn window() -> Settings {
    Settings::new(Words {
        empty: tr("Nothing is hidden here. Right-click a row in the results and choose Ignore, or add something with +."),
        later: tr("A change counts from the next scan."),
        add: tr("Add a file or folder"),
        remove: tr("Show it again"),
        clear: [tr("Empty this list"), tr("Empty all lists")],
        ask: [tr("Empty this ignore list?"), tr("Empty all ignore lists?"), tr("What you hid shows up in results again. No file is touched.")],
        cancel: tr("Cancel"),
        confirm: tr("Empty"),
    })
}

/// The question for something to add to a list, and the button.
pub fn question() -> [&'static str; 2] {
    [tr("Choose what CleanCraft leaves alone. A folder counts with everything in it."), tr("Ignore")]
}
