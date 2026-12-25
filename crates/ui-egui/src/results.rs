//! Turns what the engine found into the design's cards and lists.
use crate::i18n::{fill, tr};
use crate::pages::Page;
use buton3d::Icon;
use buton3d::pages::{Group, Item, Node, Slice, thousands};
use cleancraft_core::apps::Holds;
use cleancraft_core::protection::{Family, Recent, Trace, Weak};
use cleancraft_core::startup::{Starts, Task};
use cleancraft_core::{Category, Safety};
use cleancraft_engine::{About, Agent, Chore, Cleaned, Drive, Freed, Grant, Map, Parts, Picture, Protection, Report, Service, Shape, Startup, Update, Work};
use egui::load::SizedTexture;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One card of the Cleanup page. A results page has room for six.
struct Kind {
    icon: Icon,
    name: &'static str,
    note: &'static str,
    holds: &'static [Category],
}

/// What was picked on the Disk Map. It has no card, only a share of the cleaned space.
fn map_kind() -> Kind {
    Kind { icon: Icon::Disk, name: Page::DiskMap.label(), note: "", holds: &[Category::DiskMap] }
}

/// The cards of the Applications page, in the order of [`Category::ALL`]. Updates come after the first two.
fn app_kinds() -> [Kind; 4] {
    let kind = |icon, name, note, holds| Kind { icon, name, note, holds };
    [
        kind(Icon::Crate, tr("Unused Apps"), tr("You haven't opened these for six months, but they take up space."), &[Category::UnusedApps]),
        kind(Icon::Apps, tr("Other Apps"), tr("All the others. An app goes together with its own files."), &[Category::Apps]),
        kind(Icon::Puzzle, tr("Left Behind"), tr("Files of apps that are no longer on this Mac."), &[Category::AppLeftovers]),
        kind(Icon::Disk, tr("Installer Images"), tr("Disk images and installers waiting in Downloads and on the Desktop."), &[Category::DiskImages]),
    ]
}

/// The cards of My Clutter, in the order of [`Category::ALL`] too.
fn clutter_kinds() -> [Kind; 4] {
    [
        Kind {
            icon: Icon::Folder,
            name: tr("Large Files"),
            note: tr("Files over 50 MB, with the last sign that somebody used them."),
            holds: &[Category::LargeFiles],
        },
        Kind { icon: Icon::Down, name: tr("Downloads"), note: tr("What nobody touched in Downloads for 30 days."), holds: &[Category::OldDownloads] },
        Kind {
            icon: Icon::Photo,
            name: tr("Similar Photos"),
            note: tr("Pictures that look alike. The one with the most detail stays."),
            holds: &[Category::SimilarPhotos],
        },
        Kind {
            icon: Icon::Copy,
            name: tr("Duplicates"),
            note: tr("The same file more than once, compared byte by byte. One always stays."),
            holds: &[Category::Duplicates],
        },
    ]
}

/// In the order of [`Category::ALL`], which is also the order they are cleaned in.
fn kinds() -> [Kind; 6] {
    use Category::{AiModels, AiTools, AppCaches, BrokenAgents, BrokenPreferences, DevTools, DiskImages, Logs, MailDownloads, OldBackups, Trash, Xcode};
    let kind = |icon, name, note, holds| Kind { icon, name, note, holds };
    [
        kind(
            Icon::Trash,
            tr("System Junk"),
            tr("Caches, logs, damaged settings and old backups. Apps rebuild the caches they need."),
            &[AppCaches, Logs, BrokenAgents, BrokenPreferences, OldBackups],
        ),
        kind(Icon::Code, tr("Developer Leftovers"), tr("What Xcode, simulators, package managers and builds leave behind."), &[Xcode, DevTools]),
        kind(Icon::Spark, tr("AI Leftovers"), tr("What AI tools leave behind, and the models they downloaded."), &[AiTools, AiModels]),
        kind(Icon::Mail, tr("Mail Attachments"), tr("Attachments you opened in Mail, saved to the disk."), &[MailDownloads]),
        kind(Icon::Disk, tr("Installer Images"), tr("Disk images and installers waiting in Downloads and on the Desktop."), &[DiskImages]),
        kind(Icon::Crate, tr("Trash Bins"), tr("Empty the Trash in Finder when you are sure."), &[Trash]),
    ]
}

/// The files on the Protection page, in the order of [`Category::ALL`]. What to say about them depends on the scan.
fn protection_kinds() -> [Kind; 2] {
    [
        Kind { icon: Icon::Bug, name: tr("Malware"), note: "", holds: &[Category::Threats] },
        Kind {
            icon: Icon::Browser,
            name: tr("Browser Data"),
            note: tr("Delete what browsers remember, for privacy and space."),
            holds: &[Category::BrowserData],
        },
    ]
}

/// What was left to the cloud. Like the Disk Map's, it is only a share of the cleaned space.
fn copies_kind() -> Kind {
    Kind { icon: Icon::Cloud, name: Page::Cloud.label(), note: "", holds: &[Category::LocalCopies] }
}

/// The Cloud page's cards. Only what this Mac has twice comes with a button: deleting from a cloud is for the list.
pub fn cloud(report: &Report, home: &Path, now: i64) -> Vec<Group> {
    let rows = |category| {
        let mut rows = rows(report, home, &[category]);
        for row in &mut rows {
            let Some(item) = report.items.get(row.tag) else { continue };
            let shared = matches!(item.parts.as_ref().and_then(|p| p.about.as_ref()), Some(About::Cloud { shared: true, .. }));
            if item.removable() && !item.in_use {
                let used = item.last_used.map(|used| ago(now - used)).unwrap_or_default();
                row.detail = if shared { format!("{} · {used}", tr("Shared")) } else { used };
            }
            row.tip = tip(&item.path, home, "");
        }
        rows
    };
    let note = tr("Files over 50 MB that are only in the cloud. Removing one removes it everywhere.");
    let copies = tr("The cloud has these too. Left there, they free space on this Mac.");
    vec![
        Group::new(Icon::Cloud, tr("Large Cloud Files"), note, "", rows(Category::CloudFiles)),
        Group::new(Icon::Disk, tr("Also on This Mac"), copies, tr("Leave in the Cloud"), rows(Category::LocalCopies)),
    ]
}

pub fn cloud_title(report: &Report) -> String {
    match report.items.len() {
        1 => tr("1 cloud file to look at").to_owned(),
        n => fill("{} cloud files to look at", &[&thousands(n as u64)]),
    }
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
fn row(tag: usize, item: &cleancraft_engine::Item, home: &Path) -> Item {
    let parts = item.parts.as_deref();
    let note = match (item.in_use, item.safety) {
        (true, _) => tr("In use"),
        _ if parts.is_some_and(|p| p.guarded) => tr("Remove in Finder"),
        _ if item.category.is_app() => "",
        _ if item.category == Category::AppLeftovers => match parts.map(|p| p.holds) {
            Some(Holds::Cache) => tr("Caches"),
            Some(Holds::Settings) => tr("Settings"),
            Some(Holds::Data) | None => tr("App data"),
        },
        (false, Safety::Review) if item.removable() => tr("Check first"),
        _ => tr(item.category.title()),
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
    row
}

/// What goes to the Trash with an app, and what doesn't.
fn belongings(parts: &Parts, home: &Path) -> String {
    let list = |title: &str, paths: &mut dyn ExactSizeIterator<Item = &PathBuf>, most: usize| {
        let more = paths.len().saturating_sub(most);
        let lines: String = paths.take(most).map(|p| format!("  {}\n", short(p, home))).collect();
        let rest = if more > 0 { format!("  {}\n", fill("and {} more", &[&more.to_string()])) } else { String::new() };
        if lines.is_empty() { lines } else { format!("{title}\n{lines}{rest}") }
    };
    let guarded = if parts.guarded {
        format!("{}\n", tr("An administrator installed it. Finder asks for the password when you drag it to the Trash."))
    } else {
        String::new()
    };
    let with = list(tr("Goes with it:"), &mut parts.with.iter().map(|p| &p.path), 8);
    let stays = list(tr("Stays, because only an administrator can remove it:"), &mut parts.stays.iter(), 4);
    format!("{guarded}{with}{stays}")
}

/// A path as people write it.
fn short(path: &Path, home: &Path) -> String {
    path.strip_prefix(home).map_or_else(|_| path.display().to_string(), |p| format!("~/{}", p.display()))
}

fn tip(path: &Path, home: &Path, more: &str) -> String {
    format!("{}\n{more}{}", short(path, home), tr("Right-click to show it in Finder."))
}

/// The folder a file lies in, to tell files with one name apart. The main folders have the name Finder gives them.
fn folder(path: &Path, home: &Path) -> String {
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
        let node = node.tag(n.tag);
        match n.shape {
            Shape::Rest => node.note(tr("Each of them is too small to list.")),
            _ if !n.free => node.system(),
            _ => node,
        }
    }
    let name = match map.folder.file_name() {
        None => tr("Main Disk").into(),
        Some(_) if map.folder == home => tr("Home Folder").into(),
        Some(name) => name.to_string_lossy(),
    };
    let mut root = draw(&map.root, &name, Some(&map.folder), home);
    if map.hidden > 0 {
        let hidden = Node::file(tr("Hidden space"), map.hidden).tag(usize::MAX);
        root.children.push(hidden.note(tr("Snapshots, swap files and folders that only macOS can look into.")));
        root = Node::folder(root.name, root.children).system();
    }
    root
}

/// How long ago a moment was, in whole days, months or years.
fn ago(seconds: i64) -> String {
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
    let mut card = |kind: Kind| {
        let mut rows = Vec::new();
        for (tag, item) in report.items.iter().enumerate().filter(|(_, i)| kind.holds.contains(&i.category)) {
            let mut row = row(tag, item, home);
            row.picture = item.picture.as_ref().map(&mut picture);
            if let Some(kept) = &item.kept {
                let next = sets.len() + 1;
                let set = *sets.entry(&kept.path).or_insert(next);
                row.set = set;
                if set == next {
                    // Its size isn't counted: it isn't going anywhere.
                    let place = format!("{} · {}", tr("Stays"), folder(&kept.path, home));
                    let mut stays = Item::new(kept.path.file_name().unwrap_or_default().to_string_lossy(), place, 0).locked();
                    stays.tip = tip(&kept.path, home, "");
                    stays.tag = report.items.len() + tag;
                    stays.set = set;
                    stays.picture = kept.picture.as_ref().map(&mut picture);
                    rows.push(stays);
                }
                if !item.in_use {
                    row.detail = folder(&item.path, home);
                }
            }
            if let Some(used) = item.last_used.filter(|_| !item.in_use) {
                row.detail = ago(now - used);
            }
            rows.push(row);
        }
        Group::new(kind.icon, kind.name, kind.note, tr("Move to Trash"), rows)
    };
    clutter_kinds().map(&mut card).into()
}

/// The path of each tag: those of the items, then what stays for each of them, then the apps with an update.
pub fn paths(report: &Report) -> Vec<PathBuf> {
    let kept = report.items.iter().map(|i| i.kept.as_ref().map(|k| k.path.clone()).unwrap_or_default());
    report.items.iter().map(|i| i.path.clone()).chain(kept).chain(report.updates.iter().map(|u| u.path.clone())).collect()
}

/// The Applications page's cards.
pub fn apps(report: &Report, home: &Path, now: i64) -> Vec<Group> {
    let update = |(n, u): (usize, &Update)| {
        let versions = format!("{} → {}", u.from, u.to);
        let mut row = Item::new(&*u.name, if u.store { format!("App Store · {versions}") } else { versions }, 0).unpicked();
        row.tag = 2 * report.items.len() + n;
        row.tip = tip(&u.path, home, "");
        row
    };
    let note = tr("New versions are out. An app updates itself once it is open, or in the App Store.");
    let updates = Group::new(Icon::Up, tr("Updates"), note, tr("Update"), report.updates.iter().enumerate().map(update).collect());

    let mut cards: Vec<Group> = app_kinds()
        .into_iter()
        .map(|k| {
            let mut rows = rows(report, home, k.holds);
            for row in rows.iter_mut().filter(|r| r.detail.is_empty()) {
                row.detail = report.items.get(row.tag).and_then(|i| i.last_used).map(|used| ago(now - used)).unwrap_or_default();
            }
            let card = Group::new(k.icon, k.name, k.note, tr("Remove"), rows);
            if k.holds.iter().any(|c| c.is_app()) { card.unit(tr("apps")) } else { card }
        })
        .collect();
    cards.insert(2, updates.unit(tr("updates")).opens());
    cards
}

/// Rows that aren't files have tags from here on: tasks on Smart Care's page, in the order of [`Task::ALL`], and on
/// the Protection page what [`guards`] lists.
pub const TASKS: usize = usize::MAX / 2;

/// The task behind a tag on Smart Care's page.
pub fn task(tag: usize) -> Option<Work> {
    Task::ALL.get(tag.checked_sub(TASKS)?).copied().map(Work::Run)
}

fn chore(chore: &Chore, tag: usize, now: i64) -> Item {
    let (name, tip) = match chore.task {
        Task::FlushDns => (tr("Forget remembered web addresses"), tr("Empties the DNS cache. Helps when a site won't open although it works elsewhere.")),
        Task::SpeedUpMail => (tr("Speed up Mail"), tr("Packs Mail's index, so mailboxes open and search faster. Your mail isn't touched.")),
        Task::ReindexSpotlight => (
            tr("Build the search index anew"),
            tr("For when search gives wrong results. It takes hours, and until then search finds little. macOS also forgets when you last opened your apps."),
        ),
        Task::RepairHome => {
            (tr("Repair the rights to your home folder"), tr("For when you can't open or save your own files. macOS gives you the usual rights again."))
        }
    };
    let password = chore.task.needs_password().then(|| tr("Asks for your password").to_owned());
    let last = chore.last.map(|last| fill("Last run: {}", &[&ago(now - last)]));
    let detail = if chore.busy { tr("Quit Mail first").to_owned() } else { last.or(password).unwrap_or_default() };
    let mut row = Item::new(name, detail, 0);
    if chore.busy {
        row = row.locked();
    } else if !chore.due {
        row = row.unpicked();
    }
    row.tag = tag;
    row.tip = tip.to_owned();
    row.no_file = true;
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

/// The Performance page's cards. A row's tag is its place among the tasks, login items, agents and services.
pub fn startup(found: &Startup, home: &Path, now: i64) -> Vec<Group> {
    let mut tags = 0..;
    let mut tag = || tags.next().unwrap_or_default();
    let tasks: Vec<Item> = found.chores.iter().map(|c| chore(c, tag(), now)).collect();
    let mut row = |name: &str, detail: String, tip: String| {
        let mut row = Item::new(name, detail, 0).unpicked();
        row.tag = tag();
        row.tip = tip;
        row
    };
    let logins = found.logins.iter().map(|l| row(&l.name, tr("Opens at login").to_owned(), tip(&l.path, home, ""))).collect();
    let agent = |a: &Agent| {
        let starts = match a.starts {
            Starts::AtLogin => tr("Starts at login"),
            Starts::OnTime => tr("Starts from time to time"),
            Starts::WhenNeeded => tr("Starts when needed"),
        };
        let program = format!("{}\n", fill("Runs {}", &[&short(&a.program, home)]));
        row(&a.name, running(a.running, starts), tip(&a.path, home, &program))
    };
    let agents = found.agents.iter().map(agent).collect();
    let service = |s: &Service| {
        let files: String = s.paths.iter().skip(1).map(|p| format!("{}\n", short(p, home))).collect();
        let first = s.paths.first().map(PathBuf::as_path).unwrap_or(home);
        row(&s.name, running(s.running, tr("Not running now")), tip(first, home, &files)).locked()
    };
    let services = found.services.iter().map(service).collect();

    let due = found.chores.iter().any(|c| c.due);
    let weekly =
        if due { tr("Your weekly maintenance is ready. Run it in one go.") } else { tr("This week's maintenance is done. You can run it again if you like.") };
    let settings = tr("These start for everyone or from inside an app. Only System Settings can switch them off.");
    vec![
        Group::new(Icon::Wrench, tr("Weekly Maintenance"), weekly, tr("Run"), tasks),
        Group::new(Icon::Power, tr("Login Items"), tr("Apps that open by themselves when you log in."), "", logins).unit(tr("apps")),
        Group::new(Icon::Rocket, tr("Background Items"), tr("Helpers that work without a window. Stop those you don't need."), "", agents).unit(tr("programs")),
        Group::new(Icon::Lock, tr("In System Settings"), settings, tr("Open"), services).unit(tr("programs")).opens(),
    ]
}

/// The headline of the Performance page.
pub fn startup_title(found: &Startup) -> String {
    match found.chores.iter().filter(|c| c.due && !c.busy).count() {
        0 => tr("No maintenance is due. Here is what starts by itself:").to_owned(),
        1 => tr("One suggested task is ready").to_owned(),
        n => fill("{} suggested tasks are ready", &[&n.to_string()]),
    }
}

/// What each tag of the Performance page stands for: something to do and the file to show. Services come last and only have a file.
pub fn works(found: &Startup) -> (Vec<Work>, Vec<PathBuf>) {
    let tasks = found.chores.iter().map(|c| Work::Run(c.task));
    let logins = found.logins.iter().map(|l| Work::StopLogin(l.path.clone()));
    let agents = found.agents.iter().map(|a| Work::StopAgent(a.path.clone()));
    let works: Vec<Work> = tasks.chain(logins).chain(agents).collect();
    let file = |w: &Work| match w {
        Work::Run(_) | Work::Revoke(..) | Work::Forget(_) => PathBuf::new(),
        Work::StopLogin(path) | Work::StopAgent(path) => path.clone(),
    };
    let services = found.services.iter().map(|s| s.paths.first().cloned().unwrap_or_default());
    let paths = works.iter().map(file).chain(services).collect();
    (works, paths)
}

/// A threat or what a browser remembers.
fn guarded_row(tag: usize, item: &cleancraft_engine::Item, home: &Path) -> Item {
    let mut row = row(tag, item, home);
    match item.parts.as_ref().and_then(|p| p.about.as_ref()) {
        Some(About::Threat { name, .. }) => {
            // It is there to be removed, not to make room.
            row.bytes = 0;
            row.detail = if item.removable() { name.clone() } else { format!("{name} · {}", tr("Remove in Finder")) };
        }
        Some(About::Trace { browser, trace, profiles, entries }) => {
            let (name, loss) = match trace {
                Trace::Cookies => (tr("Cookies"), tr("You will have to sign in to websites again.")),
                Trace::History if browser.family == Family::Chromium => {
                    (tr("History and downloads"), tr("If this browser syncs, its history comes back from your account."))
                }
                Trace::History => (tr("Browsing history"), tr("If this browser syncs, its history comes back from your account.")),
                Trace::Downloads => (tr("Download history"), tr("Only the list goes. The files you downloaded stay.")),
                Trace::Forms => (tr("Search and form entries"), tr("What you typed into search fields and forms is no longer suggested.")),
                Trace::Tabs => (tr("Last open tabs"), tr("The tabs that were open last won't come back.")),
            };
            row.name = format!("{} · {name}", browser.name);
            let count = entries.map(|n| fill("{} entries", &[&thousands(n)]));
            let count = count.or_else(|| (*profiles > 1).then(|| fill("{} profiles", &[&profiles.to_string()])));
            row.detail = if item.in_use { fill("Quit {} first", &[browser.name]) } else { count.unwrap_or_default() };
            row.tip = format!("{loss}\n{}", tip(&item.path, home, &belongings(item.parts.as_deref().unwrap_or(&Parts::default()), home)));
        }
        Some(About::Cloud { .. }) | None => {}
    }
    row
}

fn guarded_rows(report: &Report, home: &Path, holds: &[Category]) -> Vec<Item> {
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
    grants.chain(found.recents.iter().map(|(list, _)| (Work::Forget(*list), PathBuf::new()))).collect()
}

/// The Protection page's cards.
pub fn protection(report: &Report, found: &Protection, home: &Path) -> Vec<Group> {
    let mut tags = TASKS..;
    let mut tag = || tags.next().unwrap_or_default();
    let mut cards: Vec<Group> =
        protection_kinds().into_iter().map(|k| Group::new(k.icon, k.name, k.note, tr("Remove"), guarded_rows(report, home, k.holds))).collect();
    if let Some(malware) = cards.first_mut() {
        malware.unit = tr("threats").to_owned();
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
    cards.push(Group::new(Icon::Lock, tr("App Permissions"), note, "", grants).unit(tr("apps")));
    let recent = |(list, count): &(Recent, usize)| {
        let name = match list {
            Recent::Documents => tr("Recent documents"),
            Recent::Apps => tr("Recent apps"),
            Recent::Servers => tr("Recent servers"),
        };
        let mut row = Item::new(name, fill("{} entries", &[&count.to_string()]), 0).unpicked();
        row.tip = tr("Empties the list in the Apple menu. The files and apps themselves stay.").to_owned();
        row.no_file = true;
        row.tag = tag();
        row
    };
    let recents = found.recents.iter().map(recent).collect();
    let note = tr("Clear the traces of the documents and apps you opened last.");
    cards.push(Group::new(Icon::Clock, tr("Recent Items"), note, tr("Clear"), recents).unit(tr("lists")));
    if !found.weak.is_empty() {
        let rows = found.weak.iter().map(|w| weak(*w, tag())).collect();
        let note = tr("These protections of macOS are off. Switch them on in System Settings.");
        cards.push(Group::new(Icon::Shield, tr("Protections That Are Off"), note, tr("Open"), rows).unit(tr("settings")).opens());
    }
    cards
}

/// The headline of the Protection page.
pub fn protection_title(report: &Report, found: &Protection) -> String {
    match (found.checked, report.items.iter().filter(|i| i.category == Category::Threats).count()) {
        (None, 0) => tr("Here is what your Mac remembers and allows:").to_owned(),
        (Some(_), 0) => tr("No threats found. Your privacy, if you like:").to_owned(),
        (_, 1) => tr("One threat found").to_owned(),
        (_, n) => fill("{} threats found", &[&n.to_string()]),
    }
}

/// The threats that were removed last, for My Activity.
pub fn threats(removed: &[(u64, String)], now: u64) -> Vec<(String, String)> {
    removed.iter().rev().take(3).map(|(time, name)| (name.clone(), ago(now as i64 - *time as i64))).collect()
}

fn rows(report: &Report, home: &Path, holds: &[Category]) -> Vec<Item> {
    report.items.iter().enumerate().filter(|(_, i)| holds.contains(&i.category)).map(|(tag, i)| row(tag, i, home)).collect()
}

pub fn groups(report: &Report, home: &Path) -> Vec<Group> {
    kinds()
        .into_iter()
        .map(|k| {
            // Emptying the Trash is permanent, so that stays with Finder.
            let verb = if k.holds == [Category::Trash] { "" } else { tr("Clean Up") };
            Group::new(k.icon, k.name, k.note, verb, rows(report, home, k.holds))
        })
        .collect()
}

/// Smart Care's cards: one for each part of the app. Parts that aren't built say so. What AI tools
/// leave is only on the Cleanup page: people should see what they lose there before they clean it.
pub fn summary(report: &Report, home: &Path, now: i64) -> Vec<Group> {
    let ai = [Category::AiTools, Category::AiModels];
    let wanted = |i: &Item| !i.locked && report.items.get(i.tag).is_some_and(|found| !ai.contains(&found.category));
    let found = groups(report, home).into_iter().flat_map(|g| g.items).filter(wanted).collect();
    let mut cards = vec![Group::new(Icon::Trash, Page::Cleanup.label(), tr("to clean up"), "", found).theme(Page::Cleanup.theme())];
    for (icon, page) in [(Icon::Shield, Page::Protection), (Icon::Bolt, Page::Performance), (Icon::Puzzle, Page::Applications)] {
        // Files that a person may miss are only on the Applications page.
        let left = |i: &Item| report.items.get(i.tag).is_some_and(|found| found.selected_by_default());
        let (note, found) = match page {
            Page::Protection => {
                let threats = guarded_rows(report, home, &[Category::Threats]);
                let note = if threats.is_empty() { tr("no threats found") } else { tr("to remove") };
                (if report.unchecked { tr("couldn't be checked") } else { note }, threats)
            }
            Page::Applications => (tr("left by removed apps"), rows(report, home, &[Category::AppLeftovers]).into_iter().filter(left).collect()),
            Page::Performance => {
                let place = |c: &Chore| Task::ALL.iter().position(|t| *t == c.task).unwrap_or_default();
                let due = report.chores.iter().filter(|c| c.due && !c.busy);
                (tr("to run · asks for your password"), due.map(|c| chore(c, TASKS + place(c), now)).collect())
            }
            _ => ("", Vec::new()),
        };
        let mut card = Group::new(icon, page.label(), note, "", found).theme(page.theme());
        card.soon = !page.ready();
        if page == Page::Protection {
            card = card.unit(tr("threats"));
        }
        if page == Page::Performance {
            card = card.unit(tr("tasks"));
            // A password window nobody expects would be a bad surprise.
            card.on = !report.chores.iter().any(|c| c.due && c.task.needs_password());
        }
        cards.push(card);
    }
    // Smart Care looks for copies in Downloads only; the page itself looks everywhere.
    let copies = rows(report, home, &[Category::Duplicates]);
    cards.push(Group::new(Icon::Copy, Page::Clutter.label(), tr("identical copies in Downloads"), "", copies).theme(Page::Clutter.theme()));
    cards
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
    let mut days = time / (24 * 60 * 60);
    let mut year = 1970;
    loop {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        if days < 365 + u64::from(leap) {
            let lengths = [31, 28 + u64::from(leap), 31, 30, 31, 30, 31, 31, 30, 31, 30];
            let nth = lengths
                .iter()
                .scan(0, |end, length| {
                    *end += length;
                    Some(*end)
                })
                .take_while(|end| *end <= days)
                .count();
            return (year - 1970) * 12 + nth as u64;
        }
        days -= 365 + u64::from(leap);
        year += 1;
    }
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
    fn smart_care_leaves_ai_tools_to_the_cleanup_page() {
        let item = |category| cleancraft_engine::Item {
            path: "/home/x".into(),
            root: "/home".into(),
            label: "Tool · x".into(),
            category,
            safety: Safety::Safe,
            in_use: false,
            usage: Default::default(),
            id: cleancraft_engine::FileId { dev: 0, ino: 0 },
            kept: None,
            last_used: None,
            picture: None,
            parts: None,
        };
        let report = Report { items: Category::ALL.map(item).into(), ..Report::default() };
        // The last four are My Clutter's, the one before them is the Disk Map's, three are the Applications page's
        // two the Protection page's and two the Cloud page's.
        let all = Category::ALL.len() - 12;
        assert_eq!(groups(&report, Path::new("/home")).iter().map(|g| g.items.len()).sum::<usize>(), all);
        // Neither the AI tools and their models nor the Trash. Copies have their own card.
        let cards = summary(&report, Path::new("/home"), 0);
        assert_eq!([0, 1, 3, 4].map(|n| cards[n].items.len()), [all - 3, 1, 1, 1]);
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
        assert_eq!(slices.iter().map(|s| s.bytes).collect::<Vec<_>>(), [40, 30, 26]);
        assert_eq!(month, 51);
        assert_eq!(line, "2 cleanups so far");
        assert_eq!(cleaned(&[], 5).0.len(), 0);
    }
}
