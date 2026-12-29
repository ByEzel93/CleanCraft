//! Turns what the engine found into the design's cards and lists.
use crate::i18n::{fill, tr};
use crate::pages::Page;
use buton3d::Icon;
use buton3d::pages::{Details, Family as Sort, Group, Item, Node, Room, Shelf, Slice, thousands};
use cleancraft_core::apps::Holds;
use cleancraft_core::clutter::FileKind;
use cleancraft_core::clutter::OLD;
use cleancraft_core::origin::{Chip, Store};
use cleancraft_core::protection::{BROWSERS, Browser, Family, Recent, Trace, Weak};
use cleancraft_core::servers::Kind as ServerKind;
use cleancraft_core::startup::{Starts, Task};
use cleancraft_core::tabs::{Fate, host};
use cleancraft_core::{Category, Safety};
use cleancraft_engine::{
    About, Agent, Busy, Chore, Cleaned, Cloud, Drive, Entry, Flaw, Freed, Grant, Growth, Hurdle, Image, Map, Parts, Picture, Program, Protection, Report,
    Scrap, Server, Service, Shape, Startup, Tab, Tabs, Take, Update, Work, is_in_photos,
};
use egui::load::SizedTexture;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One card of the Cleanup page. A results page has room for nine.
pub(crate) struct Kind {
    pub icon: Icon,
    pub name: &'static str,
    pub note: &'static str,
    pub holds: &'static [Category],
    /// What its card says about the size.
    pub found: &'static str,
}

impl Kind {
    pub(crate) fn card(&self, verb: &str, rows: Vec<Item>) -> Group {
        Group::new(self.icon, self.name, self.note, verb, rows).sized(self.found)
    }
}

/// What was picked on the Disk Map. It has no card, only a share of the cleaned space.
fn map_kind() -> Kind {
    Kind { icon: Icon::Disk, name: Page::DiskMap.label(), note: "", holds: &[Category::DiskMap], found: "" }
}

/// The cards of the Applications page, in the order of [`Category::ALL`]. Updates come before them.
fn app_kinds() -> [Kind; 4] {
    let kind = |icon, name, note, holds, found| Kind { icon, name, note, holds, found };
    [
        kind(
            Icon::Apps,
            tr("Uninstaller"),
            tr("An app goes together with all of its files, so nothing stays behind."),
            &[Category::UnusedApps, Category::Apps],
            tr("{} of Apps"),
        ),
        kind(Icon::Puzzle, tr("Left Behind"), tr("Files of apps that are no longer on this Mac."), &[Category::AppLeftovers], tr("{} of App Leftovers Found")),
        kind(
            Icon::Layers,
            tr("Plug-ins"),
            tr("What was added to macOS: audio effects, screen savers, settings panes, services."),
            &[Category::PlugIns],
            tr("{} of Plug-ins Found"),
        ),
        kind(
            Icon::Disk,
            tr("Installer Images"),
            tr("Disk images and installers waiting in Downloads and on the Desktop."),
            &[Category::DiskImages],
            tr("{} of Installers Found"),
        ),
    ]
}

/// The cards of My Clutter, in the order of [`Category::ALL`] too.
fn clutter_kinds() -> [Kind; 6] {
    [
        Kind {
            icon: Icon::Folder,
            name: tr("Large Files"),
            note: tr("Files over 50 MB, with the last sign that somebody used them."),
            holds: &[Category::LargeFiles],
            found: tr("{} of Large Files Found"),
        },
        Kind {
            icon: Icon::Down,
            name: tr("Downloads"),
            note: tr("What is in your Downloads folder, and which app it came with. Smart picks what nobody touched for 30 days."),
            holds: &[Category::OldDownloads],
            found: tr("{} of Downloads Found"),
        },
        Kind {
            icon: Icon::Camera,
            name: tr("Screenshots"),
            note: tr("Pictures and recordings of the screen, also in the Photos app. Smart picks those older than 30 days."),
            holds: &[Category::Screenshots],
            found: tr("{} of Screenshots Found"),
        },
        Kind {
            icon: Icon::Code,
            name: tr("Project Builds"),
            note: tr("Packages and builds that the project's own tool makes again, and git worktrees nobody touched for a week. Of those git has everything."),
            holds: &[Category::Projects, Category::Worktrees],
            found: tr("{} of Project Builds Found"),
        },
        Kind {
            icon: Icon::Photo,
            name: tr("Similar Photos"),
            note: tr("Pictures that look alike, also in the Photos app. The sharpest one with the most detail stays."),
            holds: &[Category::SimilarPhotos],
            found: tr("{} of Similar Photos Found"),
        },
        Kind {
            icon: Icon::Copy,
            name: tr("Duplicates"),
            note: tr("The same file more than once, compared byte by byte. One always stays."),
            holds: &[Category::Duplicates],
            found: tr("{} of Duplicates Found"),
        },
    ]
}

/// In the order of [`Category::ALL`], which is also the order they are cleaned in.
pub(crate) fn kinds() -> [Kind; 8] {
    use Category::{
        AiModels, AiTools, AppCaches, AppExtras, BrokenAgents, BrokenPreferences, DeletedUsers, DevTools, DiskImages, HalfDownloads, Logs, MailDownloads,
        OldBackups, OldVersions, SystemCaches, SystemLogs, Temporary, Trash, Xcode,
    };
    let kind = |icon, name, note, holds, found| Kind { icon, name, note, holds, found };
    [
        kind(
            Icon::Trash,
            tr("System Junk"),
            tr("Caches, logs, damaged settings and old backups. Apps rebuild the caches they need."),
            &[AppCaches, SystemCaches, Logs, SystemLogs, Temporary, BrokenAgents, BrokenPreferences, OldBackups, DeletedUsers, OldVersions, HalfDownloads],
            tr("{} of System Junk Found"),
        ),
        kind(
            Icon::Spark,
            tr("AI Leftovers"),
            tr("What AI tools leave behind, and the models they downloaded."),
            &[AiTools, AiModels],
            tr("{} of AI Leftovers Found"),
        ),
        kind(
            Icon::Halves,
            tr("Spare App Parts"),
            tr("Parts of apps for other Macs and languages. The app is swapped for a smaller copy that keeps its signature."),
            &[AppExtras],
            tr("{} of Spare App Parts Found"),
        ),
        kind(
            Icon::Wrench,
            tr("Xcode Junk"),
            tr("Build results, device files and simulators. Xcode makes most of them again, which takes a while."),
            &[Xcode],
            tr("{} of Xcode Junk Found"),
        ),
        kind(
            Icon::Crate,
            tr("Developer Leftovers"),
            tr("Downloads and builds of package managers. They come back when a project needs them."),
            &[DevTools],
            tr("{} of Developer Leftovers Found"),
        ),
        kind(
            Icon::Mail,
            tr("Mail Attachments"),
            tr("Attachments you opened in Mail, saved to the disk."),
            &[MailDownloads],
            tr("{} of Mail Attachments Found"),
        ),
        kind(
            Icon::Disk,
            tr("Installer Images"),
            tr("Disk images and installers waiting in Downloads and on the Desktop."),
            &[DiskImages],
            tr("{} of Installers Found"),
        ),
        kind(
            Icon::Crate,
            tr("Trash Bins"),
            tr("What you threw away before, also on connected disks. It is deleted for good."),
            &[Trash],
            tr("{} Waiting in the Trash"),
        ),
    ]
}

/// The files on the Protection page, in the order of [`Category::ALL`]. What to say about them depends on the scan.
fn protection_kinds() -> [Kind; 2] {
    [
        Kind { icon: Icon::Bug, name: tr("Malware"), note: "", holds: &[Category::Threats], found: "" },
        Kind {
            icon: Icon::Browser,
            name: tr("Browser Data"),
            note: tr("Delete what browsers remember, for privacy and space."),
            holds: &[Category::BrowserData],
            found: tr("{} of Browser Data Found"),
        },
    ]
}

/// What was left to the cloud. Like the Disk Map's, it is only a share of the cleaned space.
fn copies_kind() -> Kind {
    Kind { icon: Icon::Cloud, name: Page::Cloud.label(), note: "", holds: &[Category::LocalCopies], found: "" }
}

/// The Cloud page's cards. Only what this Mac has twice comes with a button: deleting from a cloud is for the list.
pub fn cloud(report: &Report, home: &Path) -> Vec<Group> {
    let rows = |category| {
        let mut rows = rows(report, home, &[category]);
        for row in &mut rows {
            let Some(item) = report.items.get(row.tag) else { continue };
            let shared = matches!(item.parts.as_ref().and_then(|p| p.about.as_ref()), Some(About::Cloud { shared: true, .. }));
            if item.removable() && !item.in_use {
                let place = folder(&item.path, home);
                row.detail = if shared { format!("{} · {place}", tr("Shared")) } else { place };
                row.aside = item.last_used.map(day).unwrap_or_default();
            }
            row.tip = tip(&item.path, home, "");
        }
        rows
    };
    let note = tr("Files over 50 MB that are only in the cloud. Removing one removes it everywhere.");
    let copies = tr("The cloud has these too. Left there, they free space on this Mac.");
    let mut cards = vec![
        Group::new(Icon::Cloud, tr("Large Cloud Files"), note, tr("Remove"), rows(Category::CloudFiles)).sized(tr("{} of Large Cloud Files Found")),
        Group::new(Icon::Disk, tr("Also on This Mac"), copies, tr("Leave in the Cloud"), rows(Category::LocalCopies)).sized(tr("{} Also on This Mac")),
    ];
    // They show the files by their own icons.
    cards.iter_mut().for_each(|card| card.faces = true);
    cards
}

pub fn cloud_title(seen: &Cloud) -> String {
    format!("{}\n{}", fill("{} of Cloud", &[&buton3d::pages::size_text(seen.bytes)]), tr("Files Found"))
}

/// Whose cloud it is: its name, and the account if macOS tells it.
pub fn owner(drive: &Drive) -> String {
    if drive.account.is_empty() { drive.name.clone() } else { format!("{} · {}", drive.name, drive.account) }
}

/// What the files take in the cloud, and what of it is on this Mac's disk. How much a cloud holds isn't known.
pub fn stores(drive: &Drive, seen: &Cloud) -> Vec<(Icon, Room)> {
    let used = |bytes: u64| fill("{} used", &[&buton3d::pages::size_text(bytes)]);
    let [taken, whole] = seen.disk.unwrap_or([seen.here, seen.here]);
    let share = |bytes: u64| (bytes as f64 / whole.max(1) as f64) as f32;
    let cloud = Room { name: drive.name.clone(), text: used(seen.bytes), used: 1.0, spare: 0.0 };
    let disk = Room { name: main_disk(), text: used(seen.here), used: share(taken), spare: share(taken.saturating_sub(seen.here)) };
    vec![(Icon::Cloud, cloud), (Icon::Disk, disk)]
}

/// The rows of the Cloud page's start: the drives of this Mac.
pub fn drives(drives: &[Drive]) -> Vec<(Icon, String, String)> {
    let account = |d: &Drive| if d.account.is_empty() { tr("Signed in on this Mac").to_owned() } else { d.account.clone() };
    drives.iter().map(|d| (Icon::Cloud, d.name.clone(), account(d))).collect()
}

/// The room made in each cloud, the largest first.
pub fn clouds(freed: &[Freed]) -> Vec<Slice> {
    let mut sums: BTreeMap<&str, u64> = BTreeMap::new();
    freed.iter().for_each(|f| *sums.entry(&f.drive).or_default() += f.bytes);
    shares(sums.into_iter().collect(), [0x55_B8_FF, 0x86_92_FF, 0x97_FE_F2])
}

/// The largest shares under their own names, and the rest as one.
fn shares(mut shares: Vec<(&str, u64)>, colors: [u32; 3]) -> Vec<Slice> {
    shares.sort_by_key(|s| std::cmp::Reverse(s.1));
    if shares.len() > colors.len() {
        let rest = shares.split_off(colors.len() - 1).iter().map(|s| s.1).sum();
        shares.push((tr("Other items"), rest));
    }
    shares.into_iter().zip(colors).map(|((name, bytes), c)| Slice { name: name.into(), bytes, color: buton3d::hex(c) }).collect()
}

/// The row's tag is the item's place in the report.
pub(crate) fn row(tag: usize, item: &cleancraft_engine::Item, home: &Path) -> Item {
    let parts = item.parts.as_deref();
    let note = match (item.in_use, item.safety) {
        (true, _) => tr("In use"),
        _ if item.needs_password() => tr("Asks for your password"),
        _ if item.is_simulator_system() => tr("Deleted for good; Xcode can load it again"),
        _ if !item.removable() && parts.is_some_and(|p| p.guarded) => tr("Remove in Finder"),
        _ if item.category.is_app() => "",
        _ if item.is_cask() => tr("Homebrew still counts it as installed"),
        _ if item.category == Category::AppLeftovers => match parts.map(|p| p.holds) {
            Some(Holds::Cache) => tr("Caches"),
            Some(Holds::Settings) => tr("Settings"),
            Some(Holds::Data) | None => tr("App data"),
        },
        // Somebody can try it, but nothing is promised.
        (false, Safety::Review) if item.category == Category::Trash => tr("macOS or a lock holds on to it"),
        (false, Safety::Review) if item.removable() => tr("Check first"),
        _ => "",
    };
    let mut row = Item::new(&*item.label, note, item.usage.bytes);
    if !item.removable() {
        row = row.locked();
    } else if !item.selected_by_default() {
        row = row.unpicked();
    }
    let kept = item.kept.as_ref().map(|k| format!("{}\n", fill("This one stays: {}", &[&short(&k.path, home)])));
    let kept = kept.or_else(|| parts.map(|p| belongings(p, home)));
    row.tip = tip(&item.path, home, &kept.unwrap_or_default());
    row.tag = tag;
    row.warns = item.needs_password();
    row.forever = item.goes_for_good();
    row.inside = item.can_open().then_some(false);
    row.date = item.last_used;
    row.ignorable = !matches!(item.category, Category::Trash | Category::BrowserData);
    row
}

const DAY: i64 = 24 * 60 * 60;

/// The filters of My Clutter's lists. [`fits`] numbers them in this order.
fn filters() -> Vec<[String; 2]> {
    let kinds = FileKind::ALL.map(|k| match k {
        FileKind::Pictures => tr("Images"),
        FileKind::Videos => tr("Videos"),
        FileKind::Audio => tr("Audio"),
        FileKind::Documents => tr("Text and Documents"),
        FileKind::Archives => tr("Archives"),
        FileKind::Other => tr("Other"),
    });
    [headed(tr("Kind"), &kinds), sizes_and_ages()].concat()
}

/// The filters an item fits, one bit each.
fn fits(name: &str, bytes: u64, used: Option<i64>, now: i64) -> u64 {
    let kind = FileKind::ALL.iter().position(|k| *k == FileKind::of(name)).unwrap_or_default();
    1 << kind | fits_size_and_age(bytes, used, now) << FileKind::ALL.len()
}

fn headed(title: &str, names: &[&str]) -> Vec<[String; 2]> {
    names.iter().map(|n| [title.to_owned(), (*n).to_owned()]).collect()
}

/// Eight filters, which [`fits_size_and_age`] numbers in this order.
fn sizes_and_ages() -> Vec<[String; 2]> {
    let sizes = [tr("Over 1 GB"), tr("100 MB to 1 GB"), tr("Under 100 MB")];
    let ages = [tr("In the last week"), tr("Over a week ago"), tr("Over a month ago"), tr("Over six months ago"), tr("Over a year ago")];
    [headed(tr("Size"), &sizes), headed(tr("Last used"), &ages)].concat()
}

fn fits_size_and_age(bytes: u64, used: Option<i64>, now: i64) -> u64 {
    let size = match bytes {
        1_000_000_000.. => 0,
        100_000_000.. => 1,
        _ => 2,
    };
    let Some(age) = used.map(|used| now - used) else { return 1 << size };
    let past = [age < 7 * DAY, age >= 7 * DAY, age >= 30 * DAY, age >= 182 * DAY, age >= 365 * DAY];
    past.iter().enumerate().filter(|(_, on)| **on).fold(1 << size, |all, (n, _)| all | 1 << (3 + n))
}

const CHIPS: [Chip; 3] = [Chip::Own, Chip::Intel, Chip::Gone];
const STORES: [Store; 4] = [Store::AppStore, Store::Setapp, Store::Steam, Store::Elsewhere];

/// What is wrong with a shot, and its place among the filters.
fn flaw_text(flaw: Flaw) -> (&'static str, usize) {
    match flaw {
        Flaw::Blurry => (tr("Blurry"), 0),
        Flaw::Noisy => (tr("Noisy"), 1),
    }
}

/// Makers with more than one app here, those with the most first.
fn makers(report: &Report) -> Vec<String> {
    most(report.items.iter().filter_map(|i| i.parts.as_ref()?.made.as_ref()?.maker.clone()), 2)
}

/// The names that come at least so many times, the most frequent first.
fn most(names: impl Iterator<Item = String>, least: usize) -> Vec<String> {
    /// The list of filters has to fit the window.
    const MOST: usize = 8;
    let mut count: HashMap<String, usize> = HashMap::new();
    names.for_each(|name| *count.entry(name).or_default() += 1);
    let mut all: Vec<(String, usize)> = count.into_iter().filter(|(_, n)| *n >= least).collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    all.into_iter().take(MOST).map(|(name, _)| name).collect()
}

/// The filters of the lists of apps. [`fits_app`] numbers them in this order.
fn app_filters(makers: &[String]) -> Vec<[String; 2]> {
    let chips = [tr("This Mac"), tr("Intel Macs"), tr("Macs of the past")];
    let stores = [tr("App Store"), "Setapp", "Steam", tr("Elsewhere")];
    let makers: Vec<&str> = makers.iter().map(String::as_str).collect();
    [headed("", &[tr("Unused")]), headed(tr("Made for"), &chips), headed(tr("Comes from"), &stores), sizes_and_ages(), headed(tr("Maker"), &makers)].concat()
}

fn fits_app(app: &cleancraft_engine::Item, makers: &[String], now: i64) -> u64 {
    let unused = u64::from(app.category == Category::UnusedApps);
    let rest = fits_size_and_age(app.usage.bytes, app.last_used, now) << (CHIPS.len() + STORES.len());
    let Some(made) = app.parts.as_ref().and_then(|p| p.made.as_ref()) else { return rest << 1 | unused };
    let chip = CHIPS.iter().position(|c| Some(*c) == made.chip).map_or(0, |n| 1 << n);
    let store = STORES.iter().position(|s| *s == made.store).map_or(0, |n| 1 << (CHIPS.len() + n));
    let maker = makers.iter().position(|m| Some(m) == made.maker.as_ref()).map_or(0, |n| 1 << (CHIPS.len() + STORES.len() + 8 + n));
    (chip | store | rest | maker) << 1 | unused
}

pub const TAKES: [Take; 3] = [Take::Everything, Take::KeepData, Take::OnlyFiles];

/// Says what of an app goes, and lets a person choose it.
pub fn dress(row: &mut Item, app: &cleancraft_engine::Item) {
    let take = app.take();
    row.bytes = app.weight();
    let names = [tr("Take everything"), tr("Keep its data"), tr("Reset: only its files")];
    row.choices = names.into_iter().zip(TAKES).map(|(name, t)| (name.to_owned(), t == take)).collect();
    match take {
        Take::Everything if app.parts.as_ref().and_then(|p| p.made.as_ref()?.chip) == Some(Chip::Gone) => {
            row.detail = tr("Can't be opened on this Mac").to_owned()
        }
        Take::Everything => {}
        Take::KeepData => row.detail = tr("Its data stays").to_owned(),
        Take::OnlyFiles => row.detail = tr("The app stays").to_owned(),
    }
}

/// What goes to the Trash with an app, and what doesn't.
fn belongings(parts: &Parts, home: &Path) -> String {
    let list = |title: &str, paths: &mut dyn ExactSizeIterator<Item = &PathBuf>, most: usize| {
        let more = paths.len().saturating_sub(most);
        let lines: String = paths.take(most).map(|p| format!("  {}\n", short(p, home))).collect();
        let rest = if more > 0 { format!("  {}\n", fill("and {} more", &[&more.to_string()])) } else { String::new() };
        if lines.is_empty() { lines } else { format!("{title}\n{lines}{rest}") }
    };
    let guarded = if parts.guarded { format!("{}\n", tr("An administrator installed it, so macOS asks for the password.")) } else { String::new() };
    let with = list(tr("Goes with it:"), &mut parts.with.iter().map(|p| &p.path), 8);
    let shared = list(tr("Goes too, once you give the password:"), &mut parts.shared.iter().map(|p| &p.path), 4);
    format!("{guarded}{with}{shared}")
}

/// A path as people write it. Windows has no sign for the home folder.
pub fn short(path: &Path, home: &Path) -> String {
    if is_in_photos(path) {
        return fill("{} in the Photos app", &[&path.file_name().unwrap_or_default().to_string_lossy()]);
    }
    match path.strip_prefix(home) {
        Ok(inside) if !cfg!(windows) => format!("~/{}", inside.display()),
        // Its parts put together anew have the sign between them that belongs there.
        _ => path.components().collect::<PathBuf>().display().to_string(),
    }
}

fn tip(path: &Path, home: &Path, more: &str) -> String {
    let last =
        if is_in_photos(path) { tr("Photos asks once more and keeps it for 30 days under Recently Deleted.") } else { tr("Right-click to show it in Finder.") };
    format!("{}\n{more}{last}", short(path, home))
}

/// The folder a file lies in, to tell files with one name apart. The main folders have the name Finder gives them.
fn folder(path: &Path, home: &Path) -> String {
    if is_in_photos(path) {
        return tr("Photos app").to_owned();
    }
    let parent = path.parent().unwrap_or(home);
    if parent == home {
        return tr("Home Folder").to_owned();
    }
    let name = parent.file_name().unwrap_or_default().to_string_lossy();
    if parent.parent() == Some(home) { main_folder(&name).to_owned() } else { name.into_owned() }
}

/// What Finder calls a folder of the home folder.
fn main_folder(name: &str) -> &str {
    match name {
        "Desktop" => tr("Desktop"),
        "Documents" => tr("Documents"),
        "Downloads" => tr("Downloads"),
        "Movies" => tr("Movies"),
        "Music" => tr("Music"),
        "Pictures" => tr("Pictures"),
        _ => name,
    }
}

/// The Disk Map's tree. Its tags are the map's.
pub fn map(map: &Map, home: &Path) -> Node {
    // `way` is where a node lies, as long as that is on the way to the home folder.
    fn draw(n: &cleancraft_engine::Node, name: &str, way: Option<&Path>, home: &Path) -> Node {
        let children = n.children.iter().map(|c| {
            let name = match c.shape {
                Shape::Rest => tr("Smaller items"),
                _ if way == Some(home) => main_folder(&c.name),
                _ => &c.name,
            };
            let on = way.map(|w| w.join(&c.name)).filter(|w| home.starts_with(w));
            draw(c, name, on.as_deref(), home)
        });
        let node = if n.children.is_empty() { Node::file(name, n.bytes) } else { Node::folder(name, children.collect()) };
        let node = node.tag(n.tag).warns(n.cloud).files(n.files).changed(changed(n.modified));
        match n.shape {
            Shape::Rest => node.note(tr("Each of them is too small to list.")),
            _ if !n.free => node.system(),
            _ => node,
        }
    }
    let name = match map.folder.file_name() {
        _ if map.folder == home => tr("Home Folder").into(),
        _ if map.folder == cleancraft_engine::main_disk(home) => main_disk().into(),
        None => main_disk().into(),
        Some(name) => name.to_string_lossy(),
    };
    let mut root = draw(&map.root, &name, Some(&map.folder), home);
    if map.purgeable > 0 {
        let node = Node::file(tr("Purgeable space"), map.purgeable).tag(usize::MAX - 1);
        root.children.push(node.note(tr("macOS frees this by itself as soon as room runs short: snapshots, caches and what it can download again.")));
    }
    if map.hidden > 0 {
        let hidden = Node::file(tr("Hidden space"), map.hidden - map.purgeable).tag(usize::MAX);
        root.children.push(hidden.note(tr("Snapshots, swap files and folders that only macOS can look into.")));
        let files = root.files;
        root = Node::folder(root.name, root.children).files(files).system();
    }
    root
}

/// The name of the startup disk, as Finder has it.
pub(crate) fn main_disk() -> String {
    cleancraft_engine::main_disk_name().unwrap_or_else(|| tr("Main Disk").to_owned())
}

/// "Modified: 15 Dec 2026, 21:32".
fn changed(time: i64) -> String {
    if time == 0 {
        return String::new();
    }
    let (hour, minute) = cleancraft_engine::clock_of(time);
    format!("{}: {}, {hour:02}:{minute:02}", tr("Modified"), day(time))
}

/// How full the disk of the map is.
pub fn room(map: &Map) -> Option<Room> {
    let [used, whole] = map.disk.filter(|[_, whole]| *whole > 0)?;
    let size = buton3d::pages::size_text;
    let share = |bytes: u64| (bytes as f64 / whole as f64) as f32;
    let other = map.folder.starts_with("/Volumes").then(|| map.folder.iter().nth(2)).flatten();
    let name = other.map_or_else(main_disk, |n| n.to_string_lossy().into_owned());
    Some(Room { name, text: fill("{} of {} used", &[&size(used), &size(whole)]), used: share(used), spare: share(map.purgeable) })
}

/// What grew since an earlier look at the same place. `None` if nothing did.
pub fn grown(growth: &Growth, map: &Map, home: &Path, now: u64) -> Option<buton3d::pages::Grown> {
    let size = buton3d::pages::size_text;
    let row = |g: &cleancraft_engine::Grown| {
        let place = short(g.path.parent().unwrap_or(home), home);
        let by = if g.is_new { fill("New: {}", &[&size(g.by)]) } else { format!("+{}", size(g.by)) };
        Some(buton3d::pages::GrownRow {
            name: g.path.file_name()?.to_string_lossy().into_owned(),
            note: format!("{by} · {place}"),
            folder: g.path.is_dir(),
            way: map.way(&g.path)?,
        })
    };
    let rows: Vec<_> = growth.all.iter().filter_map(row).collect();
    let all: u64 = growth.all.iter().map(|g| g.by).sum();
    let when = ago(now.saturating_sub(growth.since) as i64);
    let (button, title) = (format!("{} · +{}", tr("What Grew"), size(all)), fill("Compared with the look {}", &[&when]));
    (!rows.is_empty()).then_some(buton3d::pages::Grown { button, title, rows })
}

/// A day of the calendar: "24 Nov 2026".
pub(crate) fn day(time: i64) -> String {
    let (year, month, day) = cleancraft_engine::day_of(time);
    format!("{day} {} {year}", month_name(month.unsigned_abs().saturating_sub(1)))
}

/// Where a file lies: "me › Documents › Work". Of a long way only the start and the end are named.
fn crumbs(path: &Path, home: &Path) -> String {
    if is_in_photos(path) {
        return tr("Photos app").to_owned();
    }
    let parent = path.parent().unwrap_or(home);
    let names = |p: &Path| p.iter().map(|n| n.to_string_lossy().into_owned()).filter(|n| n != "/" && n != "\\").collect::<Vec<_>>();
    let mut way = match parent.strip_prefix(home) {
        Ok(inside) => {
            let mut way = names(inside);
            if let Some(first) = way.first_mut() {
                *first = main_folder(first).to_owned();
            }
            way.insert(0, home.file_name().unwrap_or_default().to_string_lossy().into_owned());
            way
        }
        Err(_) => names(parent),
    };
    if way.len() > 4 {
        way.splice(1..way.len() - 2, ["…".to_owned()]);
    }
    way.join(" › ")
}

/// How long ago a moment was, in whole days, months or years.
pub(crate) fn ago(seconds: i64) -> String {
    let days = seconds / (24 * 60 * 60);
    match days {
        ..1 => tr("today").to_owned(),
        1 => tr("yesterday").to_owned(),
        2..30 => fill("{} days ago", &[&days.to_string()]),
        30..60 => tr("a month ago").to_owned(),
        60..365 => fill("{} months ago", &[&(days / 30).min(11).to_string()]),
        365..730 => tr("a year ago").to_owned(),
        _ => fill("{} years ago", &[&(days / 365).to_string()]),
    }
}

/// My Clutter's cards. A card with files that go together shows the one that stays above the others;
/// its tag comes after those of the items, in the order of [`clutter_paths`].
pub fn clutter(report: &Report, home: &Path, now: i64, mut picture: impl FnMut(&Arc<Picture>) -> SizedTexture) -> Vec<Group> {
    let mut sets: BTreeMap<&Path, usize> = BTreeMap::new();
    let about = |i: &cleancraft_engine::Item| i.parts.as_ref().and_then(|p| p.about.clone());
    let bringer = |i: &cleancraft_engine::Item| if let Some(About::Brought(by)) = about(i) { Some(by) } else { None };
    let bringers = most(report.items.iter().filter_map(bringer), 1);
    let own = FileKind::ALL.len() + 8;
    let mut card = |kind: Kind| {
        let mut rows = Vec::new();
        for (tag, item) in report.items.iter().enumerate().filter(|(_, i)| kind.holds.contains(&i.category)) {
            let mut row = row(tag, item, home);
            row.picture = item.picture.as_ref().map(&mut picture);
            row.no_file = item.is_in_photos();
            row.fits = fits(&item.path.file_name().unwrap_or_default().to_string_lossy(), item.usage.bytes, item.last_used, now);
            if let Some(kept) = &item.kept {
                let next = sets.len() + 1;
                let set = *sets.entry(&kept.path).or_insert(next);
                row.set = set;
                if set == next {
                    // Its size isn't counted: it isn't going anywhere.
                    let place = format!("{} · {}", tr("Stays"), crumbs(&kept.path, home));
                    let mut stays = Item::new(kept.path.file_name().unwrap_or_default().to_string_lossy(), place, 0).locked();
                    stays.tip = tip(&kept.path, home, "");
                    stays.no_file = is_in_photos(&kept.path);
                    stays.tag = report.items.len() + tag;
                    stays.set = set;
                    stays.picture = kept.picture.as_ref().map(&mut picture);
                    rows.push(stays);
                }
                if kept.free {
                    row.choices = vec![(tr("Keep this one instead").to_owned(), false)];
                }
            }
            if !item.in_use {
                row.detail = crumbs(&item.path, home);
            }
            if let Some(used) = item.last_used {
                row.aside = day(used);
                if !item.in_use {
                    row.smart = matches!(item.category, Category::OldDownloads | Category::Screenshots) && now - used > OLD;
                }
            }
            let word = match about(item) {
                Some(About::Brought(by)) => {
                    row.fits |= bringers.iter().position(|b| *b == by).map_or(0, |n| 1 << (own + n));
                    Some(by)
                }
                Some(About::Shot(flaw)) => {
                    let (word, bit) = flaw_text(flaw);
                    row.fits |= 1 << (own + bit);
                    Some(word.to_owned())
                }
                Some(About::WorkingCopy { overlooked }) => {
                    let names = overlooked.iter().take(2).map(String::as_str).collect::<Vec<_>>().join(", ");
                    let more = if overlooked.len() > 2 { "…" } else { "" };
                    Some(if names.is_empty() { tr("Git worktree").to_owned() } else { fill("Git worktree, also holds {}", &[&format!("{names}{more}")]) })
                }
                _ => None,
            };
            if let Some(word) = word.filter(|_| !item.in_use) {
                row.detail = format!("{word} · {}", row.detail);
            }
            rows.push(row);
        }
        let mut card = kind.card(tr("Move to Trash"), rows);
        card.filters = filters();
        card.gallery = kind.holds == [Category::SimilarPhotos];
        // In the order of `Favour::ALL`.
        card.sides = match kind.holds {
            [Category::SimilarPhotos] => {
                let kept = |i: &cleancraft_engine::Item| i.kept.as_ref().is_some_and(|k| is_in_photos(&k.path));
                let outside = report.items.iter().any(|i| i.is_in_photos() || kept(i)).then(|| tr("Those Photos has too"));
                [tr("The oldest"), tr("The newest"), tr("The smallest"), tr("The largest")].into_iter().chain(outside).collect()
            }
            // Copies are equally large.
            [Category::Duplicates] => vec![tr("The oldest"), tr("The newest")],
            _ => Vec::new(),
        }
        .into_iter()
        .map(str::to_owned)
        .collect();
        let names: Vec<&str> = bringers.iter().map(String::as_str).collect();
        card.filters.extend(match kind.holds {
            [Category::OldDownloads] => headed(tr("Came with"), &names),
            [Category::SimilarPhotos] => headed(tr("Flaws"), &[Flaw::Blurry, Flaw::Noisy].map(|f| flaw_text(f).0)),
            _ => Vec::new(),
        });
        card
    };
    clutter_kinds().map(&mut card).into()
}

/// What the list of My Clutter with this number holds, if it comes in sets of which one stays.
pub fn sided(nth: usize) -> Option<Category> {
    match clutter_kinds().get(nth)?.holds {
        [category @ (Category::SimilarPhotos | Category::Duplicates)] => Some(*category),
        _ => None,
    }
}

/// The updates among a report's tags that CleanCraft installs itself.
pub fn installs(report: &Report) -> HashSet<usize> {
    report.updates.iter().enumerate().filter(|(_, u)| u.can_install()).map(|(n, _)| 2 * report.items.len() + n).collect()
}

/// The programs among a report's tags, with the keys that remove them.
pub fn removals(report: &Report) -> HashMap<usize, String> {
    let first = 2 * report.items.len() + report.updates.len();
    report.programs.iter().enumerate().map(|(n, p)| (first + n, p.key.clone())).collect()
}

/// The path of each tag: those of the items, then what stays for each of them, then the apps with an update, then programs.
pub fn paths(report: &Report) -> Vec<PathBuf> {
    let kept = report.items.iter().map(|i| i.kept.as_ref().map(|k| k.path.clone()).unwrap_or_default());
    report
        .items
        .iter()
        .map(|i| i.path.clone())
        .chain(kept)
        .chain(report.updates.iter().map(|u| u.path.clone()))
        .chain(report.programs.iter().map(|p| p.folder.clone()))
        .collect()
}

/// The row of an app with a newer version.
pub(crate) fn update(report: &Report, home: &Path, n: usize, u: &Update) -> Item {
    let versions = format!("{} → {}", u.from, u.to);
    let source = match () {
        () if u.system => "Apple",
        () if u.store => tr("App Store"),
        () => tr("Elsewhere"),
    };
    let mut facts = vec![[tr("Comes from").to_owned(), source.to_owned()], [tr("Version").to_owned(), versions.clone()]];
    facts.extend(u.news.date.map(|date| [tr("Came out").to_owned(), day(date)]));
    facts.extend(u.news.size.map(|size| [tr("Size").to_owned(), buton3d::pages::size_text(size)]));
    let mut row = Item::new(&*u.name, versions, 0);
    row.tag = 2 * report.items.len() + n;
    row.ignorable = true;
    row.no_file = u.system;
    let mut more = String::new();
    if let Some([word, why]) = u.hurdle.map(hurdle_text) {
        word.clone_into(&mut row.detail);
        facts.push([tr("Why not here").to_owned(), word.to_owned()]);
        more = format!("{why}\n");
    }
    let text = if u.news.notes.is_empty() { tr("Its maker didn't say what is new.").to_owned() } else { u.news.notes.clone() };
    row.details = Some(Box::new(Details { facts, heading: tr("What's New").to_owned(), text }));
    row.tip = tip(&u.path, home, &more);
    row
}

/// The row of a program that goes with the tool that brought it.
fn program(report: &Report, home: &Path, n: usize, p: &Program) -> Item {
    let running = p.is_open.then(|| tr("Running"));
    let detail = [Some(p.version.as_str()).filter(|v| !v.is_empty()), running].into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let mut row = Item::new(&*p.name, detail, p.bytes).unpicked();
    row.tag = 2 * report.items.len() + report.updates.len() + n;
    row.no_file = p.folder.as_os_str().is_empty();
    let maker = p.maker.as_ref().map(|m| format!("{m}\n")).unwrap_or_default();
    let rights = if p.for_all { format!("{}\n", tr("Installed for everyone. An administrator may have to agree.")) } else { String::new() };
    row.tip = if row.no_file { format!("{maker}{rights}").trim_end().to_owned() } else { tip(&p.folder, home, &format!("{maker}{rights}")) };
    row
}

/// The page on Windows and Linux: programs, what old ones left, and installers.
fn programs(report: &Report, home: &Path) -> Vec<Group> {
    let kinds = app_kinds().into_iter().filter(|k| k.holds.iter().any(|c| matches!(c, Category::Apps | Category::AppLeftovers | Category::DiskImages)));
    let card = |k: Kind| {
        let mut rows = rows(report, home, k.holds);
        if k.holds.contains(&Category::Apps) {
            rows.extend(report.programs.iter().enumerate().map(|(n, p)| program(report, home, n, p)));
            rows.sort_by_key(|row| std::cmp::Reverse(row.bytes));
            return k.card(tr("Remove"), rows).unit(tr("apps"));
        }
        k.card(tr("Remove"), rows)
    };
    kinds.map(card).collect()
}

/// Why CleanCraft doesn't install an update itself: beside the versions, and in full.
fn hurdle_text(hurdle: Hurdle) -> [&'static str; 2] {
    match hurdle {
        Hurdle::Nameless => [
            tr("maker can't be verified"),
            tr("CleanCraft can't check that the new version is from the same maker. If you changed this app yourself, an update undoes that."),
        ],
        Hurdle::Locked => [tr("needs an administrator"), tr("Your account may not replace this app.")],
    }
}

/// The Applications page's cards.
pub fn apps(report: &Report, home: &Path, now: i64) -> Vec<Group> {
    if !crate::pages::MAC {
        return programs(report, home);
    }
    let update = |(n, u): (usize, &Update)| update(report, home, n, u).unpicked();
    let (ready, others): (Vec<_>, Vec<_>) = report.updates.iter().enumerate().partition(|(_, u)| u.can_install());
    let rows_of = |list: Vec<_>| list.into_iter().map(update).collect::<Vec<Item>>();
    let note = tr("CleanCraft fetches the new version and checks who signed it. The old one goes to the Trash.");
    let mut ready = Group::new(Icon::Up, tr("Updates"), note, tr("Update"), rows_of(ready));
    ready.faces = true;
    let ready = ready.counted(tr("{} App Update Found"), tr("{} App Updates Found"));
    let note = tr("These update themselves once they are open, or in the App Store.");
    let others = Group::new(Icon::Rocket, tr("Open to Update"), note, tr("Open"), rows_of(others));
    let others = others.counted(tr("{} App Updates Itself"), tr("{} Apps Update Themselves"));

    let makers = makers(report);
    let mut cards: Vec<Group> = app_kinds()
        .into_iter()
        .map(|k| {
            let mut rows = rows(report, home, k.holds);
            for row in &mut rows {
                row.aside = row.date.map(day).unwrap_or_default();
            }
            let is_app = k.holds.iter().any(|c| c.is_app());
            for row in rows.iter_mut().filter(|_| is_app) {
                if let Some(app) = report.items.get(row.tag) {
                    row.fits = fits_app(app, &makers, now);
                    dress(row, app);
                }
            }
            let mut card = k.card(tr("Remove"), rows);
            if is_app {
                card.filters = app_filters(&makers);
                card.faces = true;
                card = card.unit(tr("apps"));
                let title = match report.items.iter().filter(|i| i.category == Category::UnusedApps).count() {
                    0 => tr("Remove Apps You Don't Need").to_owned(),
                    1 => tr("1 App You Hardly Use").to_owned(),
                    n => fill("{} Apps You Hardly Use", &[&n.to_string()]),
                };
                card = card.counted(&title, &title);
            }
            card
        })
        .collect();
    cards.insert(0, ready.unit(tr("updates")));
    cards.push(others.unit(tr("updates")).opens());
    cards
}

/// The headline of the Applications page.
pub fn apps_title(report: &Report) -> String {
    match report.items.iter().filter(|i| i.category.is_app()).count() + report.programs.len() {
        0 => tr("Here is what your apps left behind:").to_owned(),
        1 => tr("There is one app on your Mac.").to_owned(),
        n => fill("There are {} apps on your Mac.", &[&thousands(n as u64)]),
    }
}

/// The headline of My Clutter.
pub fn clutter_title(report: &Report) -> String {
    let first = match report.items.len() {
        1 => tr("There is one file to sort through.").to_owned(),
        n => fill("There are {} files to sort through.", &[&thousands(n as u64)]),
    };
    format!("{first}\n{}", tr("Start with a suggestion, or go through them yourself."))
}

/// Rows that aren't files have tags from here on: tasks on Smart Care's page, in the order of [`Task::ALL`], and on
/// the Protection page what [`guards`] lists.
pub const TASKS: usize = usize::MAX / 2;

/// The task behind a tag on Smart Care's page.
pub fn task(tag: usize) -> Option<Work> {
    Task::ALL.get(tag.checked_sub(TASKS)?).copied().map(Work::Run)
}

pub(crate) fn chore(chore: &Chore, tag: usize, now: i64) -> Item {
    let (name, tip) = match chore.task {
        Task::FlushDns => (tr("Forget remembered web addresses"), tr("Empties the DNS cache. Helps when a site won't open although it works elsewhere.")),
        Task::SpeedUpMail => (tr("Speed up Mail"), tr("Packs Mail's index, so mailboxes open and search faster. Your mail isn't touched.")),
        Task::ReindexSpotlight => (
            tr("Build the search index anew"),
            tr("For when search gives wrong results. It takes hours, and until then search finds little. macOS also forgets when you last opened your apps."),
        ),
        Task::FreeMemory => (
            tr("Free up memory"),
            tr("Empties the file cache of macOS. It is suggested only while memory is short: at other times the cache makes your Mac faster."),
        ),
        Task::RepairHome => {
            (tr("Repair the rights to your home folder"), tr("For when you can't open or save your own files. macOS gives you the usual rights again."))
        }
        Task::FreePurgeable => (
            tr("Free up purgeable space"),
            tr("Asks macOS to give up files it can do without, like copies of what is in iCloud. They don't pass through the Trash."),
        ),
        Task::RefreshPreviews => (
            tr("Refresh the previews of files"),
            tr("For when Finder shows a wrong or an empty preview. The small pictures come back as you open your folders."),
        ),
        Task::TidyOpenWith => {
            (tr("Tidy up the “Open With” menu"), tr("For when it lists apps twice, or apps that are gone. Your choices of what opens a file stay."))
        }
    };
    let password = chore.task.needs_password().then(|| tr("Asks for your password").to_owned());
    let last = chore.last.map(|last| fill("Last run: {}", &[&ago(now - last)]));
    let room = chore.room.filter(|r| *r > 0).map(|room| fill("Up to {}", &[&buton3d::pages::size_text(room)]));
    let detail = if chore.busy { tr("Quit Mail first").to_owned() } else { room.or(last).or(password).unwrap_or_default() };
    let mut row = Item::new(name, detail, 0);
    if chore.busy {
        row = row.locked();
    } else if !chore.due {
        row = row.unpicked();
    }
    row.tag = tag;
    row.tip = tip.to_owned();
    row.no_file = true;
    row.warns = chore.task.needs_password() || chore.task == Task::FreePurgeable;
    row.mark = Some(match chore.task {
        Task::FlushDns => Icon::Globe,
        Task::SpeedUpMail => Icon::Mail,
        Task::ReindexSpotlight => Icon::Search,
        Task::FreeMemory => Icon::Chip,
        Task::RepairHome => Icon::Lock,
        Task::FreePurgeable => Icon::Disk,
        Task::RefreshPreviews => Icon::Photo,
        Task::TidyOpenWith => Icon::Apps,
    });
    row
}

/// "Running · 45 MB". `idle` is for what isn't running now.
fn running(memory: Option<u64>, idle: &str) -> String {
    match memory {
        None => idle.to_owned(),
        Some(0) => tr("Running").to_owned(),
        Some(bytes) => format!("{} · {}", tr("Running"), buton3d::pages::size_text(bytes)),
    }
}

/// "82% of a core · 3,4 GB of memory"
fn hunger(busy: &Busy) -> String {
    let memory = fill("{} of memory", &[&buton3d::pages::size_text(busy.memory)]);
    // Less than this is nothing to talk about.
    if busy.load < 10.0 { memory } else { format!("{} · {memory}", fill("{}% of a core", &[&format!("{:.0}", busy.load)])) }
}

/// "Port 3000 · 4 days ago · its terminal is closed"
fn waiting(server: &Server) -> String {
    let ports = server.ports.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
    let port = if server.ports.len() == 1 { fill("Port {}", &[&ports]) } else { fill("Ports {}", &[&ports]) };
    let since = match server.age {
        0..3_600 => fill("for {} min", &[&(server.age / 60).to_string()]),
        3_600..86_400 => fill("for {} h", &[&(server.age / 3_600).to_string()]),
        age => fill("for {} d", &[&(age / 86_400).to_string()]),
    };
    let why = if server.is_lost { tr("its folder is gone") } else { tr("its terminal is closed") };
    if server.is_forgotten() { format!("{port} · {since} · {why}") } else { format!("{port} · {since}") }
}

/// "shop · vite": the project and what runs in it.
fn server_name(server: &Server) -> String {
    match &server.kind {
        ServerKind::Server(name) => (*name).to_owned(),
        ServerKind::Project(tool) => match server.folder.file_name() {
            Some(project) if project.to_string_lossy() != tool.as_str() => format!("{} · {tool}", project.to_string_lossy()),
            _ => tool.clone(),
        },
    }
}

/// The Performance page's cards. A row's tag is its place among the tasks, login items, agents, disk images, busy apps, servers and services.
pub fn startup(found: &Startup, home: &Path, now: i64) -> Vec<Group> {
    let mut tags = 0..;
    let mut tag = || tags.next().unwrap_or_default();
    let tasks: Vec<Item> = found.chores.iter().map(|c| chore(c, tag(), now)).collect();
    let mut row = |name: &str, detail: String, tip: String| {
        let mut row = Item::new(name, detail, 0).unpicked();
        row.tag = tag();
        row.tip = tip;
        row.ignorable = true;
        row
    };
    let logins = found.logins.iter().map(|l| row(&l.name, String::new(), tip(&l.path, home, ""))).collect();
    let agent = |a: &Agent| {
        let starts = match a.starts {
            Starts::AtLogin => tr("Starts at login"),
            Starts::OnTime => tr("Starts from time to time"),
            Starts::WhenNeeded => tr("Starts when needed"),
        };
        let program = format!("{}\n", fill("Runs {}", &[&short(&a.program, home)]));
        row(&a.name, running(a.running, starts), tip(&a.path, home, &program))
    };
    let mut agents: Vec<Item> = found.agents.iter().map(agent).collect();
    // Their tags come before those of the services.
    let image = |i: &Image| {
        let mut row = row(&i.name, fill("{} on the disk", &[&buton3d::pages::size_text(i.bytes)]), tip(&i.file, home, ""));
        row.ignorable = false;
        row
    };
    let images = found.images.iter().map(image).collect();
    let app = |b: &Busy| {
        let mut row = row(&b.app.name, hunger(b), tip(&b.app.path, home, ""));
        row.ignorable = false;
        row
    };
    let busy = found.busy.iter().map(app).collect();
    let server = |s: &Server| {
        let open = if s.is_open { tr("Other devices in your network can reach it.") } else { tr("Only this Mac can reach it.") };
        let memory = fill("{} of memory", &[&buton3d::pages::size_text(s.memory)]);
        let mut row = row(&server_name(s), waiting(s), format!("{}\n{open}\n{memory}", short(&s.folder, home)));
        (row.ignorable, row.no_file, row.smart) = (false, true, s.is_forgotten());
        row
    };
    let servers = found.servers.iter().map(server).collect();
    let mut service = |s: &Service| {
        let files: String = s.paths.iter().skip(1).map(|p| format!("{}\n", short(p, home))).collect();
        let first = s.paths.first().map(PathBuf::as_path).unwrap_or(home);
        // A script or a shortcut to the Store doesn't tell which program to look for.
        let is_known = crate::pages::HOST != cleancraft_core::host::Host::Windows || first.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"));
        let idle = if is_known { tr("Not running now") } else { tr("Opens at login") };
        let mut row = row(&s.name, running(s.running, idle), tip(first, home, &files));
        row.ignorable = false;
        if s.can_stop() {
            row.detail = format!("{} · {}", tr("For everyone"), row.detail);
            row
        } else {
            row.locked()
        }
    };
    let (everyones, services): (Vec<&Service>, Vec<&Service>) = found.services.iter().partition(|s| s.can_stop());
    agents.extend(everyones.into_iter().map(&mut service));
    let services = services.into_iter().map(&mut service).collect();

    let due = found.chores.iter().filter(|c| c.due && !c.busy).count();
    let weekly = if due > 0 {
        tr("Your weekly maintenance is ready. Run it in one go to keep your Mac in shape.")
    } else {
        tr("This week's maintenance is done. You can run it again if you like.")
    };
    let settings = tr("These start from inside an app. Only System Settings can switch them off.");
    let note = tr("Apps that open by themselves when you log in. You may not need all of them right away.");
    let mut logins = Group::new(Icon::Power, tr("Login Items"), note, tr("Switch Off"), logins)
        .unit(tr("apps"))
        .counted(tr("{} Login Item Found"), tr("{} Login Items Found"));
    logins.faces = true;
    let services = Group::new(Icon::Lock, tr("In System Settings"), settings, tr("Open"), services)
        .unit(tr("programs"))
        .counted(tr("{} Item in System Settings"), tr("{} Items in System Settings"))
        .opens();
    // The rest is only looked for on a Mac so far.
    if !crate::pages::MAC {
        return std::iter::once(logins).chain(Some(services).filter(|s| !s.items.is_empty())).collect();
    }
    let maintenance = Group::new(Icon::Wrench, tr("Weekly Maintenance"), weekly, tr("Run"), tasks);
    vec![
        match due {
            0 => maintenance.counted(tr("{} Maintenance Task"), tr("{} Maintenance Tasks")),
            1 => maintenance.counted(tr("1 Maintenance Task Suggested"), tr("1 Maintenance Task Suggested")),
            n => {
                let title = fill("{} Maintenance Tasks Suggested", &[&n.to_string()]);
                maintenance.counted(&title, &title)
            }
        },
        logins,
        Group::new(Icon::Rocket, tr("Background Items"), tr("Helpers that work without a window. Stop those you don't need."), tr("Stop"), agents)
            .unit(tr("programs"))
            .counted(tr("{} Background Item Found"), tr("{} Background Items Found")),
        Group::new(Icon::Disk, tr("Open Disk Images"), tr("Installers that are still open. Ejecting one deletes nothing."), tr("Eject"), images)
            .unit(tr("disk images"))
            .counted(tr("{} Open Disk Image"), tr("{} Open Disk Images")),
        Group::new(
            Icon::Chip,
            tr("Busy Apps"),
            tr("These open apps keep your Mac busy right now. They are asked to quit, so you can save your work first."),
            tr("Quit"),
            busy,
        )
        .unit(tr("apps"))
        .counted(tr("{} Busy App"), tr("{} Busy Apps")),
        Group::new(
            Icon::Globe,
            tr("Local Servers"),
            tr("Development servers and databases that hold a port of your Mac, often long after their terminal was closed."),
            tr("End"),
            servers,
        )
        .unit(tr("servers"))
        .counted(tr("{} Local Server"), tr("{} Local Servers")),
        services,
    ]
}

/// The headline of the Performance page.
pub fn startup_title(found: &Startup) -> String {
    match found.chores.iter().filter(|c| c.due && !c.busy).count() {
        0 if !crate::pages::MAC && found.logins.is_empty() && found.services.is_empty() => tr("Nothing starts by itself").to_owned(),
        0 => tr("No maintenance is due. Here is what starts by itself:").to_owned(),
        1 => format!("{}\n{}", tr("One suggested task is ready."), tr("Run it now, or pick what you want to do yourself.")),
        n => format!("{}\n{}", fill("{} suggested tasks are ready.", &[&n.to_string()]), tr("Run them now, or pick what you want to do yourself.")),
    }
}

/// What each tag of the Performance page stands for: something to do and the file to show. Services come last and only have a file.
pub fn works(found: &Startup) -> (Vec<Work>, Vec<PathBuf>) {
    let tasks = found.chores.iter().map(|c| Work::Run(c.task));
    let logins = found.logins.iter().map(|l| Work::StopLogin(l.clone()));
    let agents = found.agents.iter().map(|a| Work::StopAgent(a.path.clone()));
    let (everyones, services): (Vec<&Service>, Vec<&Service>) = found.services.iter().partition(|s| s.can_stop());
    let everyones = everyones.into_iter().filter_map(|s| s.paths.first().cloned()).map(Work::StopService);
    let images = found.images.iter().map(|i| Work::Eject(i.volume.clone()));
    let busy = found.busy.iter().map(|b| Work::Quit(b.app.process));
    let servers = found.servers.iter().map(|s| Work::EndServer(s.process));
    let works: Vec<Work> = tasks.chain(logins).chain(agents).chain(images).chain(busy).chain(servers).chain(everyones).collect();
    let file = |w: &Work| match w {
        Work::Run(_)
        | Work::Revoke(..)
        | Work::Forget(..)
        | Work::Update(_)
        | Work::Uninstall(_)
        | Work::CloseTab(_)
        | Work::Erase(..)
        | Work::ForgetNetwork(_) => PathBuf::new(),
        Work::StopLogin(login) => login.path.clone(),
        Work::StopAgent(path) | Work::StopService(path) => path.clone(),
        Work::EndServer(process) => found.servers.iter().find(|s| s.process == *process).map(|s| s.folder.clone()).unwrap_or_default(),
        Work::Quit(process) => found.busy.iter().find(|b| b.app.process == *process).map(|b| b.app.path.clone()).unwrap_or_default(),
        Work::Eject(volume) => found.images.iter().find(|i| i.volume == *volume).map(|i| i.file.clone()).unwrap_or_default(),
    };
    let services = services.into_iter().map(|s| s.paths.first().cloned().unwrap_or_default());
    let paths = works.iter().map(file).chain(services).collect();
    (works, paths)
}

/// The Browser Care page's cards. A row's tag is the tab's place in the list.
pub fn tabs(found: &Tabs, now: i64) -> Vec<Group> {
    let rows = |fate: Fate| -> Vec<Item> {
        let row = |(tag, tab): (usize, &Tab)| {
            let name = if tab.title.is_empty() { tab.url() } else { &tab.title };
            let when = if tab.in_front { tr("in front").to_owned() } else { tab.seen.map(|seen| ago(now - seen)).unwrap_or_default() };
            let detail = [tab.browser, host(tab.url())].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ");
            let mut row = Item::new(name, detail, 0);
            if fate != Fate::Double {
                row = row.unpicked();
            }
            row.tag = tag;
            row.date = tab.seen;
            row.aside = when;
            row.no_file = true;
            row.tip = tab.url().to_owned();
            row
        };
        found.tabs.iter().enumerate().filter(|(_, t)| t.fate == fate).map(row).collect()
    };
    let card = |icon, name, note, fate| Group::new(icon, name, note, tr("Close"), rows(fate)).unit(tr("tabs"));
    vec![
        card(Icon::Copy, tr("Duplicate Tabs"), tr("The same page is open in another tab of that browser, which stays."), Fate::Double)
            .counted(tr("{} Duplicate Tab Found"), tr("{} Duplicate Tabs Found")),
        card(Icon::Layers, tr("Old Tabs"), tr("Their pages were loaded more than a week ago."), Fate::Old)
            .counted(tr("{} Old Tab Found"), tr("{} Old Tabs Found")),
        card(Icon::Browser, tr("Other Tabs"), tr("All the others. Search and sort to find the one you want."), Fate::Stays)
            .counted(tr("{} Other Tab"), tr("{} Other Tabs")),
    ]
}

/// `Chrome takes 3.2 GB of memory with 48 tabs`, for the browser that takes the most.
pub fn tabs_title(found: &Tabs) -> String {
    match found.memory.iter().max_by_key(|m| m.1) {
        Some((browser, bytes)) => {
            let count = found.tabs.iter().filter(|t| t.browser == *browser).count();
            fill("{} takes {} of memory with {} tabs", &[browser, &buton3d::pages::size_text(*bytes), &count.to_string()])
        }
        None => fill("{} tabs are open", &[&found.tabs.len().to_string()]),
    }
}

/// A threat or what a browser remembers.
fn guarded_row(tag: usize, item: &cleancraft_engine::Item, home: &Path) -> Item {
    let mut row = row(tag, item, home);
    match item.parts.as_ref().and_then(|p| p.about.as_ref()) {
        Some(About::Threat { name, altered, .. }) => {
            // It is there to be removed, not to make room.
            row.bytes = 0;
            row.detail = match (altered, name.as_str()) {
                (false, _) => name.clone(),
                (true, "") => tr("Altered app").to_owned(),
                (true, _) => format!("{} · {name}", tr("Altered app")),
            };
            if *altered {
                let by = if name.is_empty() { String::new() } else { format!("{}\n", fill("Signed by: {}", &[name])) };
                row.tip = tip(&item.path, home, &format!("{}\n{by}", tr("Somebody changed this app after its maker had signed it, as cracked copies are.")));
            }
            if item.needs_password() {
                row.detail = format!("{} · {}", row.detail, tr("Asks for your password"));
            }
        }
        Some(About::Trace { browser, trace, profiles, entries }) => {
            let (name, loss) = trace_text(browser, *trace, true);
            row.name = format!("{} · {name}", browser.name);
            let count = entries.map(|n| fill("{} entries", &[&thousands(n)]));
            let count = count.or_else(|| (*profiles > 1).then(|| fill("{} profiles", &[&profiles.to_string()])));
            row.detail = if item.in_use { fill("Quit {} first", &[browser.name]) } else { count.unwrap_or_default() };
            row.tip = format!("{loss}\n{}", tip(&item.path, home, &belongings(item.parts.as_deref().unwrap_or(&Parts::default()), home)));
        }
        Some(About::Cloud { .. } | About::Shot(_) | About::Brought(_) | About::WorkingCopy { .. }) | None => {}
    }
    row
}

/// What a trace is called and what is lost with it. `whole` is for all the files of it, and not for one kind in a database.
fn trace_text(browser: &Browser, trace: Trace, whole: bool) -> (&'static str, &'static str) {
    match trace {
        Trace::Cookies => (tr("Cookies"), tr("You will have to sign in to websites again.")),
        Trace::History if whole && browser.family == Family::Chromium => {
            (tr("History and downloads"), tr("If this browser syncs, its history comes back from your account."))
        }
        Trace::History => (tr("Browsing history"), tr("If this browser syncs, its history comes back from your account.")),
        Trace::Downloads => (tr("Download history"), tr("Only the list goes. The files you downloaded stay.")),
        Trace::Searches => (tr("Searches"), tr("What you searched for is no longer suggested.")),
        Trace::Forms => (tr("Search and form entries"), tr("What you typed into search fields and forms is no longer suggested.")),
        Trace::Tabs => (tr("Last open tabs"), tr("The tabs that were open last won't come back.")),
        Trace::Sites => (tr("Website storage"), tr("Websites start anew: drafts, settings and sign-ins that they keep in the browser are gone.")),
        Trace::Passwords => {
            (tr("Saved passwords"), tr("Make sure that you have them somewhere else. If this browser syncs, they come back from your account."))
        }
    }
}

/// Something that shares a database with other things.
fn scrap(scrap: &Scrap, tag: usize) -> Item {
    let (name, loss) = trace_text(scrap.browser, scrap.trace, false);
    let count = fill("{} entries", &[&thousands(scrap.entries)]);
    let detail = if scrap.in_use { fill("Quit {} first", &[scrap.browser.name]) } else { count.clone() };
    let mut row = Item::new(format!("{} · {name}", scrap.browser.name), detail, 0).unpicked();
    row.tip = format!("{loss}\n{count}");
    row.no_file = true;
    row.tag = tag;
    if scrap.in_use { row.locked() } else { row }
}

fn network(name: &str, tag: usize) -> Item {
    let mut row = Item::new(name, "", 0).unpicked();
    row.tip = tr("Your Mac no longer joins it by itself. To join it again you need its password.").to_owned();
    row.no_file = true;
    row.tag = tag;
    row
}

pub(crate) fn guarded_rows(report: &Report, home: &Path, holds: &[Category]) -> Vec<Item> {
    report.items.iter().enumerate().filter(|(_, i)| holds.contains(&i.category)).map(|(tag, i)| guarded_row(tag, i, home)).collect()
}

fn grant(grant: &Grant, tag: usize, home: &Path) -> Item {
    let titles: Vec<&str> = grant.rights.iter().map(|r| tr(r.title())).collect();
    let more = titles.len().saturating_sub(2);
    let shown = titles.iter().take(2).copied().collect::<Vec<_>>().join(", ");
    let mut row = Item::new(&*grant.name, if more > 0 { format!("{shown} +{more}") } else { shown }, 0).unpicked();
    let all: String = titles.iter().map(|t| format!("  {t}\n")).collect();
    let how = if grant.free { tr("The app has to ask again for what you take back.") } else { tr("Can only be changed in System Settings.") };
    row.tip = match &grant.app {
        Some(app) => tip(app, home, &format!("{all}{how}\n")),
        None => format!("{}\n{all}{how}", grant.client),
    };
    row.no_file = grant.app.is_none();
    row.tag = tag;
    if grant.free { row } else { row.locked() }
}

fn weak(weak: Weak, tag: usize) -> Item {
    let (name, why) = match weak {
        Weak::SystemIntegrity => (tr("System Integrity Protection"), tr("Programs can change parts of macOS. It is switched on from the recovery system.")),
        Weak::Gatekeeper => (tr("Check of new apps"), tr("Apps open without macOS checking where they come from.")),
        Weak::Updates => (tr("Security updates"), tr("macOS doesn't fetch security updates and new malware rules by itself.")),
        Weak::FileVault => (tr("Disk encryption (FileVault)"), tr("Whoever has your Mac in their hands can read the disk without your password.")),
        Weak::Firewall => (tr("Firewall"), tr("Apps can take connections from the network without asking you.")),
    };
    let mut row = Item::new(name, tr("Off"), 0).locked();
    row.tip = why.to_owned();
    row.no_file = true;
    row.tag = tag;
    row
}

/// What the rows of the Protection page do that aren't files, and the app to show for each. Their tags begin at [`TASKS`].
pub fn guards(found: &Protection) -> Vec<(Work, PathBuf)> {
    let grants = found.grants.iter().map(|g| (Work::Revoke(g.client.clone(), g.rights.clone()), g.app.clone().unwrap_or_default()));
    let entries = found.recents.iter().flat_map(|(list, entries)| entries.iter().map(move |e| (*list, e)));
    let recents = entries.map(|(list, e)| (Work::Forget(list, e.key.clone()), if has_file(list, e) { PathBuf::from(&e.place) } else { PathBuf::new() }));
    let scraps = found.scraps.iter().map(|s| Work::Erase(s.browser.id, s.trace));
    let networks = found.networks.iter().map(|n| Work::ForgetNetwork(n.clone()));
    grants.chain(recents).chain(scraps.chain(networks).map(|work| (work, PathBuf::new()))).collect()
}

/// Whether there is something to show of a recent item.
fn has_file(list: Recent, entry: &Entry) -> bool {
    matches!(list, Recent::Documents | Recent::Apps) && entry.place.starts_with('/')
}

/// What was opened last and where downloads came from, one by one.
fn recents(found: &Protection, mut tag: impl FnMut() -> usize, home: &Path) -> Group {
    let mut families = Vec::new();
    let mut rows = Vec::new();
    for (list, entries) in &found.recents {
        let menu = tr("From the Apple menu. The files and apps themselves stay.");
        let family = match list {
            Recent::Documents => Sort::new(Icon::Paper, tr("Recent documents"), menu),
            Recent::Apps => Sort::new(Icon::Apps, tr("Recent apps"), menu),
            Recent::Servers => Sort::new(Icon::Globe, tr("Recent servers"), menu),
            Recent::Downloads => {
                let note = tr("macOS notes where every download came from, even when the file is long gone. The files themselves stay.");
                Sort::new(Icon::Paper, tr("Download history"), note).emblem(Icon::Down)
            }
        };
        rows.extend(entries.iter().map(|e| {
            let mut row = Item::new(&*e.name, "", 0).unpicked();
            row.no_file = !has_file(*list, e);
            row.detail = if row.no_file { e.by.clone() } else { folder(Path::new(&e.place), home) };
            row.tip = if row.no_file { e.place.clone() } else { tip(Path::new(&e.place), home, "") };
            row.date = e.time;
            row.aside = e.time.map(day).unwrap_or_default();
            row.family = families.len();
            row.tag = tag();
            row
        }));
        families.push(family);
    }
    let note = tr("Clear the traces of what you opened last and where you downloaded from.");
    let mut card = Group::new(Icon::Clock, tr("Recent Items"), note, tr("Clear"), rows)
        .unit(tr("entries"))
        .counted(tr("{} Recent Item Found"), tr("{} Recent Items Found"));
    if !families.is_empty() {
        card.shelves = vec![Shelf::new(tr("Recent Items"), note, families)];
    }
    card
}

/// The Protection page's cards.
pub fn protection(report: &Report, found: &Protection, home: &Path) -> Vec<Group> {
    let mut tags = TASKS..;
    let mut tag = || tags.next().unwrap_or_default();
    let mut cards: Vec<Group> = protection_kinds().into_iter().map(|k| k.card(tr("Remove"), guarded_rows(report, home, k.holds))).collect();
    // An app that somebody changed is a risk, but no known malware.
    let mut altered = None;
    if let Some(malware) = cards.first_mut() {
        let is_altered = |row: &Item| report.items.get(row.tag).is_some_and(cleancraft_engine::Item::is_altered);
        let (changed, threats): (Vec<Item>, Vec<Item>) = std::mem::take(&mut malware.items).into_iter().partition(is_altered);
        if !changed.is_empty() {
            let note = tr("Somebody changed these apps after their makers had signed them. Remove what you don't trust.");
            let mut card = Group::new(Icon::Wrench, tr("Altered Apps"), note, tr("Remove"), changed).unit(tr("apps"));
            card.faces = true;
            altered = Some(card.counted(tr("{} Altered App Found"), tr("{} Altered Apps Found")));
        }
        *malware = Group { items: threats, ..malware.clone() }.unit(tr("threats")).counted(tr("{} Threat Found"), tr("{} Threats Found"));
        malware.note = match found.checked {
            None => tr("The malware rules of macOS couldn't be read, so nothing was checked.").to_owned(),
            Some(_) if !malware.items.is_empty() => tr("Remove these soon to stay safe.").to_owned(),
            Some(files) => fill("{} files compared with the malware rules of macOS. None of them is a threat.", &[&thousands(files as u64)]),
        };
    }
    let grants = found.grants.iter().map(|g| grant(g, tag(), home)).collect();
    let note = if found.personal {
        tr("See who can use the camera, the microphone, the screen and your files.")
    } else {
        tr("See who can use the screen, the keyboard and your files. macOS shows the camera and microphone only in System Settings.")
    };
    cards.push(
        Group::new(Icon::Lock, tr("App Permissions"), note, tr("Take Back"), grants)
            .unit(tr("apps"))
            .counted(tr("{} App With Permissions"), tr("{} Apps With Permissions")),
    );
    cards.push(recents(found, &mut tag, home));
    if let Some(browsers) = cards.get_mut(1) {
        browsers.items.extend(found.scraps.iter().map(|s| scrap(s, tag())));
        // Everything of one browser together, in the order of the browsers.
        let place = |row: &Item| BROWSERS.iter().position(|b| row.name.split(" · ").next() == Some(b.name));
        browsers.items.sort_by_key(place);
    }
    if !found.networks.is_empty() {
        let rows = found.networks.iter().map(|n| network(n, tag())).collect();
        let note = tr("Your Mac joins these by itself. Forget the ones of hotels and cafés: anybody can use the same name.");
        let card = Group::new(Icon::Globe, tr("Wi-Fi Networks"), note, tr("Forget"), rows).unit(tr("networks"));
        cards.push(card.counted(tr("{} Known Wi-Fi Network"), tr("{} Known Wi-Fi Networks")));
    }
    if !found.weak.is_empty() {
        let rows = found.weak.iter().map(|w| weak(*w, tag())).collect();
        let note = tr("These protections of macOS are off. Switch them on in System Settings.");
        let card = Group::new(Icon::Shield, tr("Protections That Are Off"), note, tr("Open"), rows).unit(tr("settings")).opens();
        cards.push(card.counted(tr("{} Protection Is Off"), tr("{} Protections Are Off")));
    }
    // Next to the threats, or in their place.
    match (altered, cards.first_mut()) {
        (Some(card), Some(malware)) if malware.items.is_empty() => *malware = card,
        (Some(card), _) => cards.insert(1, card),
        (None, _) => {}
    }
    cards
}

/// Whether a tool that asks for one list means this card. Altered apps stand where malware would.
pub(crate) fn is_list(card: &Group, wanted: &str) -> bool {
    card.name == wanted || (wanted == tr("Malware") && card.name == tr("Altered Apps"))
}

/// How many pieces of malware there are, and how many apps that somebody changed.
fn threats_and_altered(report: &Report) -> (usize, usize) {
    let (altered, threats): (Vec<_>, Vec<_>) = report.items.iter().filter(|i| i.category == Category::Threats).partition(|i| i.is_altered());
    (threats.len(), altered.len())
}

/// Something was found that shouldn't wait.
pub fn is_alarming(report: &Report) -> bool {
    threats_and_altered(report) != (0, 0)
}

/// The headline of the Protection page.
pub fn protection_title(report: &Report, found: &Protection) -> String {
    let (threats, altered) = threats_and_altered(report);
    let next = tr("Remove what is dangerous, and look after your privacy.");
    match (found.checked, threats) {
        (Some(_), 0) if altered == 1 => tr("No known threats, but one altered app").to_owned(),
        (Some(_), 0) if altered > 1 => fill("No known threats, but {} altered apps", &[&altered.to_string()]),
        (None, 0) => tr("Here is what your Mac remembers and allows:").to_owned(),
        (Some(_), 0) => tr("No threats found. Your privacy, if you like:").to_owned(),
        (_, 1) => format!("{}\n{next}", tr("One threat found.")),
        (_, n) => format!("{}\n{next}", fill("{} threats found.", &[&n.to_string()])),
    }
}

/// The threats that were removed last, for My Activity.
pub fn threats(removed: &[(u64, String)], now: u64) -> Vec<(String, String)> {
    removed.iter().rev().take(3).map(|(time, name)| (name.clone(), ago(now as i64 - *time as i64))).collect()
}

pub(crate) fn rows(report: &Report, home: &Path, holds: &[Category]) -> Vec<Item> {
    report.items.iter().enumerate().filter(|(_, i)| holds.contains(&i.category)).map(|(tag, i)| row(tag, i, home)).collect()
}

const MONTH: u64 = 30 * 24 * 60 * 60;

/// How many minutes it takes to find and pick one kind of file by hand. An estimate: nobody measured it.
const BY_HAND: u32 = 5;

/// The time cleanups saved, in minutes.
pub struct TimeSaved {
    pub all: u32,
    /// In the last 30 days.
    pub month: u32,
    /// For each of the last six calendar months, with its name.
    pub months: Vec<(&'static str, f32)>,
}

/// Counts every kind of file that a cleanup took care of, here or in a cloud, once.
pub fn time_saved(history: &[Cleaned], freed: &[Freed], now: u64) -> TimeSaved {
    let times: Vec<u64> = history.iter().map(|e| e.time).chain(freed.iter().map(|f| f.time)).collect();
    let minutes = |wanted: &dyn Fn(u64) -> bool| times.iter().filter(|t| wanted(**t)).count() as u32 * BY_HAND;
    let this = month(now);
    let months = (0..6).rev().map(|back| this.saturating_sub(back));
    TimeSaved {
        all: minutes(&|_| true),
        month: minutes(&|t| t + MONTH > now),
        months: months.map(|m| (month_name(m), minutes(&|t| month(t) == m) as f32)).collect(),
    }
}

/// The calendar month of a moment, counted from January 1970.
fn month(time: u64) -> u64 {
    let (year, month, _) = cleancraft_core::notes::day_at((time / (24 * 60 * 60)) as i64);
    ((year - 1970) * 12 + month - 1).unsigned_abs()
}

fn month_name(month: u64) -> &'static str {
    match month % 12 {
        0 => tr("Jan"),
        1 => tr("Feb"),
        2 => tr("Mar"),
        3 => tr("Apr"),
        4 => tr("May"),
        5 => tr("Jun"),
        6 => tr("Jul"),
        7 => tr("Aug"),
        8 => tr("Sep"),
        9 => tr("Oct"),
        10 => tr("Nov"),
        _ => tr("Dec"),
    }
}

/// The cleaned space for My Activity: its three largest shares, the last 30 days, and a line on how many cleanups there were.
pub fn cleaned(history: &[Cleaned], now: u64) -> (Vec<Slice>, u64, String) {
    // Installers are on two pages and count once.
    let apps = app_kinds().into_iter().filter(|k| k.holds != [Category::DiskImages]);
    let sums: Vec<(&str, u64)> = kinds()
        .into_iter()
        .chain(protection_kinds())
        .chain(apps)
        .chain([map_kind(), copies_kind()])
        .chain(clutter_kinds())
        .map(|k| (k.name, history.iter().filter(|e| k.holds.contains(&e.category)).map(|e| e.bytes).sum()))
        .filter(|s| s.1 > 0)
        .collect();
    let slices = shares(sums, [0x54_FF_A3, 0x54_B7_FF, 0x54_FF_CC]);
    let month = history.iter().filter(|e| e.time + MONTH > now).map(|e| e.bytes).sum();
    let mut times: Vec<u64> = history.iter().map(|e| e.time).collect();
    times.dedup();
    let line = if times.is_empty() { tr("No cleanups yet").to_owned() } else { fill("{} cleanups so far", &[&times.len().to_string()]) };
    (slices, month, line)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row of the Performance page finds its work and its file by its tag alone.
    #[test]
    fn a_busy_app_is_quit_and_nothing_else() {
        let app = |process, name: &str| cleancraft_engine::OpenApp {
            process,
            name: name.into(),
            id: format!("com.maker.{name}"),
            path: format!("/Applications/{name}.app").into(),
        };
        let chore = Chore { task: Task::FlushDns, last: None, due: true, busy: false, room: None };
        let found = Startup {
            chores: vec![chore],
            busy: vec![Busy { app: app(7, "Hard"), load: 182.4, memory: 2_000_000_000 }, Busy { app: app(9, "Large"), load: 1.0, memory: 9_000_000_000 }],
            ..Startup::default()
        };
        let (cards, (works, paths)) = (startup(&found, Path::new("/Users/me"), 0), works(&found));
        let card = cards.iter().find(|c| c.icon == Icon::Chip).unwrap();
        let rows: Vec<_> = card.items.iter().map(|i| (i.detail.as_str(), i.picked, works[i.tag].clone(), paths[i.tag].to_str().unwrap())).collect();
        assert_eq!(
            rows,
            [
                ("182% of a core · 2 GB of memory", false, Work::Quit(7), "/Applications/Hard.app"),
                ("9 GB of memory", false, Work::Quit(9), "/Applications/Large.app"),
            ]
        );
    }

    #[test]
    fn a_forgotten_server_says_why_it_is_one() {
        let server = |process, kind, folder: &str, is_alone| Server {
            process,
            kind,
            folder: folder.into(),
            ports: vec![3000, 3001],
            is_open: process == 5,
            age: 4 * 86_400,
            memory: 90_000_000,
            is_alone,
            is_lost: process == 6,
            started: String::new(),
        };
        let tool = |name: &str| ServerKind::Project(name.into());
        let found = Startup {
            servers: vec![
                server(5, tool("vite"), "/Users/me/shop", true),
                server(6, tool("api"), "/Users/me/api", false),
                server(7, ServerKind::Server("Redis"), "/", true),
            ],
            ..Startup::default()
        };
        let (cards, (works, paths)) = (startup(&found, Path::new("/Users/me"), 0), works(&found));
        let card = cards.iter().find(|c| c.icon == Icon::Globe).unwrap();
        let rows: Vec<_> = card.items.iter().map(|i| (i.name.as_str(), i.detail.as_str(), i.picked, works[i.tag].clone())).collect();
        assert_eq!(
            rows,
            [
                ("shop · vite", "Ports 3000, 3001 · for 4 d · its terminal is closed", false, Work::EndServer(5)),
                ("api", "Ports 3000, 3001 · for 4 d · its folder is gone", false, Work::EndServer(6)),
                ("Redis", "Ports 3000, 3001 · for 4 d", false, Work::EndServer(7)),
            ]
        );
        assert_eq!(paths[card.items[0].tag], Path::new("/Users/me/shop"));
        assert!(card.items[0].tip.contains("Other devices") && card.items[1].tip.contains("Only this Mac"));
    }

    #[test]
    fn cards_cover_every_category_in_cleaning_order() {
        let held = |kinds: &[Kind]| kinds.iter().flat_map(|k| k.holds.iter().copied()).collect::<Vec<_>>();
        let pages = [
            held(&protection_kinds()),
            vec![Category::CloudFiles],
            held(&[copies_kind()]),
            held(&kinds()),
            held(&app_kinds()),
            held(&[map_kind()]),
            held(&clutter_kinds()),
        ];
        assert!(pages.iter().all(|page| page.is_sorted()));
        let all: std::collections::BTreeSet<_> = pages.concat().into_iter().collect();
        assert_eq!(all.into_iter().collect::<Vec<_>>(), Category::ALL);
    }

    #[test]
    fn ages_read_well() {
        const DAY: i64 = 24 * 60 * 60;
        let days = [0, 1, 5, 30, 59, 60, 364, 365, 730, 1200];
        let texts =
            ["today", "yesterday", "5 days ago", "a month ago", "a month ago", "2 months ago", "11 months ago", "a year ago", "2 years ago", "3 years ago"];
        assert_eq!(days.map(|d| ago(d * DAY + 5)), texts);
        // A clock that was set back.
        assert_eq!(ago(-DAY), "today");
        // Nobody knows when, and long before computers counted.
        assert!(changed(0).is_empty() && changed(-DAY * 400).contains("1968"));
    }

    #[test]
    fn months_follow_the_calendar() {
        // `date -u -j -f %Y-%m-%dT%H:%M:%S … +%s` for the first and the last second of some months.
        let known = [
            (0, 0),
            (951_782_399, 30 * 12 + 1),
            (951_868_800, 30 * 12 + 2),
            (1_709_164_800, 54 * 12 + 1),
            (1_767_225_599, 55 * 12 + 11),
            (1_767_225_600, 56 * 12),
        ];
        assert_eq!(known.map(|(time, _)| month(time)), known.map(|(_, month)| month));
        assert_eq!([month_name(0), month_name(56 * 12 + 11)], ["Jan", "Dec"]);
    }

    #[test]
    fn saved_time_is_counted_by_kind_and_cleanup() {
        // 1 December and 1 October 2026.
        let (now, before) = (1_796_083_200 + 9 * 24 * 60 * 60, 1_790_812_800);
        let entry = |time, category| Cleaned { time, category, bytes: 1 };
        let history = [entry(before, Category::Logs), entry(before, Category::Xcode), entry(now, Category::Logs)];
        let saved = time_saved(&history, &[Freed { time: now, drive: "Box".into(), bytes: 1 }], now);
        assert_eq!((saved.all, saved.month), (20, 10));
        assert_eq!(saved.months, [("Jul", 0.0), ("Aug", 0.0), ("Sep", 0.0), ("Oct", 10.0), ("Nov", 0.0), ("Dec", 10.0)]);
    }

    #[test]
    fn activity_adds_up() {
        let entry = |time, category, bytes| Cleaned { time, category, bytes };
        let old = [
            entry(10, Category::Logs, 5),
            entry(10, Category::Xcode, 40),
            entry(MONTH * 2, Category::AiModels, 30),
            entry(MONTH * 2, Category::DiskImages, 20),
            entry(MONTH * 2, Category::AppCaches, 1),
        ];
        let (slices, month, line) = cleaned(&old, MONTH * 2 + 5);
        // Xcode and the AI models have cards of their own; the smaller rest shares the last slice, and nothing is lost.
        assert_eq!(slices.iter().map(|s| s.bytes).collect::<Vec<_>>(), [40, 30, 26]);
        assert_eq!(slices.iter().map(|s| s.bytes).sum::<u64>(), old.iter().map(|e| e.bytes).sum::<u64>());
        assert_eq!(month, 51);
        assert_eq!(line, "2 cleanups so far");
        assert_eq!(cleaned(&[], 5).0.len(), 0);
    }
}
