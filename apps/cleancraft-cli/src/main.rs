use clap::{Parser, Subcommand};
use cleancraft_core::protection::Depth;
use cleancraft_core::tabs::Fate;
use cleancraft_core::{Category, human_size as human};
use cleancraft_engine::{
    About, Cleaned, Ignored, Item, Look, Machine, Node, Online, Places, Prefs, Progress, Protection, Report, Shape, Startup, Walker, clean, find_drives,
    growth, load_history, now, real_path, remember, scan, scan_apps, scan_clutter, scan_drive, scan_map, scan_protection, scan_startup, scan_tabs, undo,
    undoable, vitals,
};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Parser)]
#[command(name = "cleancraft-cli", version, about = "CleanCraft without a window")]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List what can be cleaned; changes nothing
    Scan {
        /// Items to show in each category
        #[arg(long, default_value_t = 3)]
        top: usize,
        /// Write everything as JSON, for other programs
        #[arg(long)]
        json: bool,
    },
    /// List large files, copies, similar pictures and old downloads; changes nothing
    Clutter {
        /// The home folder, or a folder in it
        folder: Option<PathBuf>,
        /// Items to show in each category
        #[arg(long, default_value_t = 3)]
        top: usize,
        /// Write everything as JSON, for other programs
        #[arg(long)]
        json: bool,
    },
    /// List apps with the files that go with them, and what removed apps left; changes nothing
    Apps {
        /// Also ask the makers of the apps and the App Store for newer versions
        #[arg(long)]
        updates: bool,
        /// Items to show in each category
        #[arg(long, default_value_t = 3)]
        top: usize,
        /// Write everything as JSON, for other programs
        #[arg(long)]
        json: bool,
    },
    /// List what earlier cleanups moved to the Trash
    History {
        /// Write everything as JSON, for other programs
        #[arg(long)]
        json: bool,
    },
    /// List maintenance tasks and what starts by itself; changes nothing
    Startup,
    /// Say how this Mac is doing: disk, memory, processor, battery
    Status,
    /// List the open tabs of browsers that are double or old; macOS asks you first. Closes nothing
    Tabs,
    /// Look for malware and list what browsers remember and what apps may do; changes nothing
    Protect {
        /// Look in every folder
        #[arg(long)]
        deep: bool,
        /// Only look at what runs or starts by itself
        #[arg(long, conflicts_with = "deep")]
        quick: bool,
        /// Also look into archives
        #[arg(long)]
        archives: bool,
        /// Also look into disk images
        #[arg(long)]
        images: bool,
        /// Also look at what came with mails
        #[arg(long)]
        mail: bool,
        /// Also look at connected disks
        #[arg(long)]
        disks: bool,
    },
    /// List the cloud drives of this Mac with their large files, and copies that also take room here; changes nothing
    Cloud {
        /// Only drives with this in their name, like `Dropbox`
        name: Option<String>,
        /// Also ask the cloud for folders that were never opened on this Mac
        #[arg(long)]
        ask: bool,
        /// Items to show in each category
        #[arg(long, default_value_t = 3)]
        top: usize,
    },
    /// Show what takes up the space, folder by folder; changes nothing
    Map {
        /// Any folder; `/` for the whole disk
        folder: Option<PathBuf>,
        /// How many folders deep
        #[arg(long, default_value_t = 2)]
        depth: usize,
        /// Entries to show in each folder
        #[arg(long, default_value_t = 8)]
        top: usize,
    },
    /// Move the recommended items to the Trash
    Clean {
        /// Without this, only say what would happen
        #[arg(long)]
        yes: bool,
        /// Also empty the Trash, which can't be undone
        #[arg(long)]
        empty_trash: bool,
    },
    /// Put back what the last cleanup moved to the Trash
    PutBack {
        /// Without this, only say what would happen
        #[arg(long)]
        yes: bool,
    },
    /// Measure the space a folder takes on disk
    Size { path: PathBuf },
}

/// Sizes are bytes and times Unix seconds.
fn as_json(report: &Report, categories: &[Category]) -> Value {
    let item = |i: &Item| {
        let with: Vec<Value> = i.with().iter().map(|p| json!({ "path": p.path, "bytes": p.bytes })).collect();
        json!({
            "category": i.category.key(),
            "name": i.label,
            "path": i.path,
            "bytes": i.usage.bytes,
            "recommended": i.selected_by_default(),
            "in_use": i.in_use,
            "deleted_for_good": i.goes_for_good(),
            "last_used": i.last_used,
            "copy_of": i.kept.as_ref().map(|k| &k.path),
            "with": with,
        })
    };
    let update = |u: &cleancraft_engine::Update| json!({ "name": u.name, "from": u.from, "to": u.to });
    json!({
        "items": report.items.iter().filter(|i| categories.contains(&i.category)).map(item).collect::<Vec<_>>(),
        "updates": report.updates.iter().map(update).collect::<Vec<_>>(),
        "no_access": report.blocked,
    })
}

fn history(home: &std::path::Path, json: bool) {
    let all = load_history(home);
    if json {
        let entry = |e: &Cleaned| json!({ "time": e.time, "category": e.category.key(), "bytes": e.bytes });
        println!("{:#}", Value::Array(all.iter().map(entry).collect()));
        return;
    }
    let mut last = None;
    for e in &all {
        // Everything one cleanup moved has the same time.
        if last.replace(e.time) != Some(e.time) {
            println!("{} days ago", now().saturating_sub(e.time) / 86_400);
        }
        println!("   {:>9}  {}", human(e.bytes), e.category.title());
    }
    println!("{} in all", human(all.iter().map(|e| e.bytes).sum()));
}

fn put_back(home: &std::path::Path, yes: bool) -> Result<(), Box<dyn std::error::Error>> {
    let Some((time, count, bytes)) = undoable(home) else {
        println!("nothing of an earlier cleanup lies in the Trash any more");
        return Ok(());
    };
    if !yes {
        println!("{count} items, {}, would go back where they were. Confirm with --yes", human(bytes));
        return Ok(());
    }
    let done = undo(home, time, "CleanCraft wants to put back what it moved to the Trash.", &Progress::default())?;
    println!("{} items, {}, are back where they were", done.back.len(), human(done.bytes()));
    for (thing, why) in &done.failed {
        eprintln!("stayed in the Trash: {} ({why})", thing.from.display());
    }
    Ok(())
}

fn list(report: &Report, categories: &[Category], top: usize) {
    for c in categories {
        let items: Vec<_> = report.items.iter().filter(|i| i.category == *c).collect();
        println!("{:<30}{:>10}  {} items", c.title(), human(report.total(*c)), items.len());
        for i in items.iter().take(top) {
            let mark = if i.selected_by_default() { "✓" } else { "·" };
            let state = if i.in_use { " (in use)" } else { "" };
            let kept = i.kept.as_ref().map(|k| format!("  = {}", k.path.display())).unwrap_or_default();
            println!("   {mark} {:>9}  {}{state}  {}{kept}", human(i.usage.bytes), i.label, i.path.display());
            for part in i.with() {
                println!("       + {:>9}  {}", human(part.bytes), part.path.display());
            }
            for shared in i.shared() {
                println!("       password   {}", shared.path.display());
            }
        }
    }
    let safe = report.items.iter().filter(|i| i.selected_by_default());
    println!("\nrecommended: {}", human(safe.map(|i| i.usage.bytes).sum()));
    for b in &report.blocked {
        println!("no access: {}", b.display());
    }
}

fn list_startup(found: &Startup) {
    let memory = |running: Option<u64>| running.map_or_else(|| "not running".to_owned(), |bytes| format!("running, {}", human(bytes)));
    println!("Maintenance tasks");
    for c in &found.chores {
        let password = if c.task.needs_password() { "  (password)" } else { "" };
        println!("   {} {}{password}", if c.due { "✓" } else { "·" }, c.task.key());
    }
    println!("Login items  {}", found.logins.len());
    found.logins.iter().for_each(|l| println!("   · {}  {}", l.name, l.path.display()));
    println!("Background items  {}", found.agents.len());
    found.agents.iter().for_each(|a| println!("   · {}  {:?}, {}  {}", a.name, a.starts, memory(a.running), a.path.display()));
    println!("Open disk images  {}", found.images.len());
    found.images.iter().for_each(|i| println!("   · {}  {}  {}", i.name, human(i.bytes), i.file.display()));
    println!("Busy apps  {}", found.busy.len());
    found.busy.iter().for_each(|b| println!("   · {}  {:.0}% of a core, {}", b.app.name, b.load, human(b.memory)));
    println!("Local servers  {}", found.servers.len());
    for s in &found.servers {
        let ports: Vec<String> = s.ports.iter().map(u16::to_string).collect();
        let alone = if s.is_forgotten() { ", forgotten" } else { "" };
        println!("   · {:?}  port {}, {} hours, {}{alone}  {}", s.kind, ports.join(", "), s.age / 3600, human(s.memory), s.folder.display());
    }
    println!("In System Settings  {}", found.services.len());
    for s in &found.services {
        println!("   · {}  {}", s.name, memory(s.running));
        s.paths.iter().for_each(|p| println!("       {}", p.display()));
    }
}

/// What My Clutter is about.
const CLUTTER: [Category; 7] = [
    Category::LargeFiles,
    Category::OldDownloads,
    Category::Screenshots,
    Category::Projects,
    Category::Worktrees,
    Category::SimilarPhotos,
    Category::Duplicates,
];

fn list_protection(report: &Report, found: &Protection) {
    match found.checked {
        Some(files) => println!("{files} files compared with the malware rules of macOS"),
        None => println!("the malware rules of macOS couldn't be read"),
    }
    for item in &report.items {
        let state = if item.in_use { " (in use)" } else { "" };
        match item.parts.as_ref().and_then(|p| p.about.as_ref()) {
            Some(About::Threat { name, altered: true, .. }) => println!("   ! altered app, signed by {name:?}  {}{state}", item.path.display()),
            Some(About::Threat { name, .. }) => println!("   ! {name}  {}{state}", item.path.display()),
            Some(About::Trace { browser, trace, profiles, entries }) => {
                let entries = entries.map(|n| format!("{n} entries, ")).unwrap_or_default();
                println!("   · {:<14}{trace:<10?}{entries}{profiles} profiles, {}{state}", browser.name, human(item.usage.bytes));
            }
            Some(About::Cloud { .. } | About::Shot(_) | About::Brought(_) | About::WorkingCopy { .. }) | None => {}
        }
    }
    println!("App permissions  {}", found.grants.len());
    for g in &found.grants {
        let rights: Vec<_> = g.rights.iter().map(|r| r.title()).collect();
        println!("   {} {}  {}", if g.free { "·" } else { "-" }, g.name, rights.join(", "));
    }
    for s in &found.scraps {
        let state = if s.in_use { " (in use)" } else { "" };
        println!("   · {:<14}{:<10?}{} entries inside a database, {} profiles{state}", s.browser.name, s.trace, s.entries, s.profiles);
    }
    for (list, entries) in &found.recents {
        println!("Recent items  {list:?}: {}", entries.len());
    }
    println!("Wi-Fi networks  {}", found.networks.len());
    println!("Protections that are off  {:?}", found.weak);
    report.blocked.iter().for_each(|b| println!("no access: {}", b.display()));
}

fn draw(node: &Node, depth: usize, top: usize, indent: usize) {
    for child in node.children.iter().take(top) {
        let name = if child.shape == Shape::Rest { "(smaller things)" } else { &child.name };
        println!("{}{} {:>9}  {name}", "    ".repeat(indent), if child.free { "✓" } else { "·" }, human(child.bytes));
        if indent + 1 < depth {
            draw(child, depth, top, indent + 1);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let walker = Walker::default();
    let start = Instant::now();
    if let Command::Size { path } = &args.command {
        let u = walker.measure(&real_path(path)?);
        println!("{}  ({} bytes, {} files, {} unreadable)", human(u.bytes), u.bytes, u.files, u.denied);
        println!("took {:.2?}", start.elapsed());
        return Ok(());
    }

    let home = real_path(&std::env::home_dir().ok_or("no home folder")?)?;
    let places = Places::of(home.clone());
    if let Command::Map { folder, depth, top } = args.command {
        let map = scan_map(&places, &folder.map_or_else(|| Ok(home.clone()), |f| real_path(&f))?, &walker);
        draw(&map.root, depth, top, 0);
        println!("\n{} in {} files, {} hidden, {} without access", human(map.root.bytes), map.root.files, human(map.hidden), map.blocked.len());
        // Compared with what the app remembered. This look isn't remembered.
        if let Some(found) = growth(&home, &map, now()).filter(|g| !g.all.is_empty()) {
            println!("\ngrown within {} days", now().saturating_sub(found.since).div_ceil(86_400));
            found.all.iter().for_each(|g| println!("{:>10}  {}{}", format!("+{}", human(g.by)), g.path.display(), if g.is_new { "  (new)" } else { "" }));
        }
        println!("took {:.2?}", start.elapsed());
        return Ok(());
    }
    if let Command::History { json } = args.command {
        history(&home, json);
        return Ok(());
    }
    if let Command::PutBack { yes } = args.command {
        return put_back(&home, yes);
    }
    let machine = Machine::now(&places);
    let (prefs, ignored) = (Prefs::load(&places.home), Ignored::load(&places.home));
    match args.command {
        Command::Scan { top, json } => {
            let mut report = scan(&places, &machine, &walker, &prefs);
            ignored.hide(&mut report);
            let own = CLUTTER.into_iter().chain([Category::DiskMap]).filter(|c| *c != Category::Duplicates).collect::<Vec<_>>();
            let here: Vec<_> = Category::ALL.into_iter().filter(|c| !own.contains(c)).collect();
            if json {
                println!("{:#}", as_json(&report, &here));
                return Ok(());
            }
            list(&report, &here, top);
            println!("{} files, {:.2?}", walker.files_done(), start.elapsed());
        }
        Command::Clutter { folder, top, json } => {
            let folder = folder.map_or(Ok(home), |f| real_path(&f))?;
            let mut report = scan_clutter(&places, &folder, &machine, &walker);
            ignored.hide(&mut report);
            if json {
                println!("{:#}", as_json(&report, &CLUTTER));
                return Ok(());
            }
            list(&report, &CLUTTER, top);
            println!("took {:.2?}", start.elapsed());
        }
        Command::Apps { updates, top, json } => {
            let online = if updates { Online::Updates } else { Online::No };
            let mut report = scan_apps(&places, &machine, &walker, now() as i64, online);
            ignored.hide(&mut report);
            let here = [Category::UnusedApps, Category::Apps, Category::AppLeftovers, Category::PlugIns, Category::DiskImages];
            if json {
                println!("{:#}", as_json(&report, &here));
                return Ok(());
            }
            list(&report, &here, top);
            for u in &report.updates {
                let how = if u.system {
                    " (System Settings)"
                } else if u.store {
                    " (App Store)"
                } else {
                    u.source().unwrap_or(" (in the app itself)")
                };
                println!("update: {} {} → {} {how}", u.name, u.from, u.to);
            }
            if report.offline {
                println!("nobody answered about updates");
            }
            println!("took {:.2?}", start.elapsed());
        }
        Command::Startup => {
            let mut found = scan_startup(&places, &machine, &Progress::default(), now() as i64);
            ignored.hide_startup(&mut found);
            list_startup(&found);
            println!("took {:.2?}", start.elapsed());
        }
        Command::Status => {
            println!("{:#?}\ntook {:.2?}", vitals(&places.home), start.elapsed());
        }
        Command::Tabs => {
            let found = scan_tabs(&places, &machine, &Progress::default(), now() as i64);
            for tab in found.tabs.iter().filter(|t| t.fate != Fate::Stays) {
                println!("{:?}: {} · {} · {}", tab.fate, tab.browser, tab.title, tab.url());
            }
            println!("{} tabs open; not allowed to ask: {:?}", found.tabs.len(), found.refused);
            found.memory.iter().for_each(|(browser, bytes)| println!("{browser}: {} of memory", human(*bytes)));
        }
        Command::Protect { deep, quick, archives, images, mail, disks } => {
            let depth = match (quick, deep) {
                (true, _) => Depth::Quick,
                (_, true) => Depth::Deep,
                _ => Depth::Balanced,
            };
            let (mut report, found) = scan_protection(&places, &machine, &walker, Look { depth, mail, disks, archives, images, clouds: true });
            ignored.hide(&mut report);
            list_protection(&report, &found);
            println!("took {:.2?}", start.elapsed());
        }
        Command::Cloud { name, ask, top } => {
            for drive in find_drives(&places).iter().filter(|d| name.as_ref().is_none_or(|n| d.name.to_lowercase().contains(&n.to_lowercase()))) {
                let start = Instant::now();
                let (mut report, seen) = scan_drive(&places, drive, &machine, &Walker::default(), now() as i64, ask);
                ignored.hide(&mut report);
                println!("== {} {}", drive.name, drive.account);
                println!("{} files, {}; {} of it on this Mac; {} folders never opened here", seen.files, human(seen.bytes), human(seen.here), seen.unseen);
                list(&report, &[Category::CloudFiles, Category::LocalCopies], top);
                println!("took {:.2?}\n", start.elapsed());
            }
        }
        Command::Clean { yes, empty_trash } => {
            let mut report = scan(&places, &machine, &walker, &prefs);
            ignored.hide(&mut report);
            let wanted = |i: &Item| i.selected_by_default() && (empty_trash || !i.goes_for_good());
            let chosen: Vec<_> = report.items.into_iter().filter(wanted).collect();
            let sums = |items: &[Item]| {
                let (gone, moved): (Vec<&Item>, Vec<&Item>) = items.iter().partition(|i| i.goes_for_good());
                [moved, gone].map(|part| (part.len(), human(part.iter().map(|i| i.usage.bytes).sum())))
            };
            let [moves, goes] = sums(&chosen);
            if !yes {
                println!("{} items, {}, would move to the Trash. Confirm with --yes", moves.0, moves.1);
                if goes.0 > 0 {
                    println!("{} items, {}, in the Trash would be deleted for good", goes.0, goes.1);
                }
                return Ok(());
            }
            let out = clean(chosen, &Machine::now(&places), "CleanCraft wants to move what was found to the Trash.", &Progress::default());
            let [moved, gone] = sums(&out.moved);
            println!("{} items moved to the Trash", moved.0);
            if gone.0 > 0 {
                println!("{} items, {}, deleted for good", gone.0, gone.1);
            }
            for (item, why) in &out.failed {
                eprintln!("skipped: {} ({why})", item.path.display());
            }
            if remember(&places.home, out).is_err() {
                eprintln!("this cleanup couldn't be added to your activity");
            }
        }
        Command::Size { .. } | Command::Map { .. } | Command::History { .. } | Command::PutBack { .. } => unreachable!(),
    }
    Ok(())
}
