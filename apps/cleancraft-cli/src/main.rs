use clap::{Parser, Subcommand};
use cleancraft_core::{Category, human_size as human};
use cleancraft_engine::{
    About, Look, Machine, Node, Online, Places, Progress, Protection, Report, Shape, Startup, Walker, clean, find_drives, now, scan, scan_apps, scan_clutter,
    scan_drive, scan_map, scan_protection, scan_startup,
};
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
    },
    /// List large files, copies, similar pictures and old downloads; changes nothing
    Clutter {
        /// The home folder, or a folder in it
        folder: Option<PathBuf>,
        /// Items to show in each category
        #[arg(long, default_value_t = 3)]
        top: usize,
    },
    /// List apps with the files that go with them, and what removed apps left; changes nothing
    Apps {
        /// Also ask the makers of the apps and the App Store for newer versions
        #[arg(long)]
        updates: bool,
        /// Items to show in each category
        #[arg(long, default_value_t = 3)]
        top: usize,
    },
    /// List maintenance tasks and what starts by itself; changes nothing
    Startup,
    /// Look for malware and list what browsers remember and what apps may do; changes nothing
    Protect {
        /// Look in every folder
        #[arg(long)]
        deep: bool,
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
    },
    /// Measure the space a folder takes on disk
    Size { path: PathBuf },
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
            for stays in i.parts.iter().flat_map(|p| &p.stays) {
                println!("       stays      {}", stays.display());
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
    println!("In System Settings  {}", found.services.len());
    for s in &found.services {
        println!("   · {}  {}", s.name, memory(s.running));
        s.paths.iter().for_each(|p| println!("       {}", p.display()));
    }
}

fn list_protection(report: &Report, found: &Protection) {
    match found.checked {
        Some(files) => println!("{files} files compared with the malware rules of macOS"),
        None => println!("the malware rules of macOS couldn't be read"),
    }
    for item in &report.items {
        let state = if item.in_use { " (in use)" } else { "" };
        match item.parts.as_ref().and_then(|p| p.about.as_ref()) {
            Some(About::Threat { name, .. }) => println!("   ! {name}  {}{state}", item.path.display()),
            Some(About::Trace { browser, trace, profiles, entries }) => {
                let entries = entries.map(|n| format!("{n} entries, ")).unwrap_or_default();
                println!("   · {:<14}{trace:<10?}{entries}{profiles} profiles, {}{state}", browser.name, human(item.usage.bytes));
            }
            Some(About::Cloud { .. }) | None => {}
        }
    }
    println!("App permissions  {}", found.grants.len());
    for g in &found.grants {
        let rights: Vec<_> = g.rights.iter().map(|r| r.title()).collect();
        println!("   {} {}  {}", if g.free { "·" } else { "-" }, g.name, rights.join(", "));
    }
    println!("Recent items  {:?}", found.recents);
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
        let u = walker.measure(&path.canonicalize()?);
        println!("{}  ({} bytes, {} files, {} unreadable)", human(u.bytes), u.bytes, u.files, u.denied);
        println!("took {:.2?}", start.elapsed());
        return Ok(());
    }

    let home = std::env::home_dir().ok_or("no home folder")?.canonicalize()?;
    let places = Places::of(home.clone());
    if let Command::Map { folder, depth, top } = args.command {
        let map = scan_map(&places, &folder.map_or(Ok(home), |f| f.canonicalize())?, &walker);
        draw(&map.root, depth, top, 0);
        println!("\n{} in {} files, {} hidden, {} without access", human(map.root.bytes), map.root.files, human(map.hidden), map.blocked.len());
        println!("took {:.2?}", start.elapsed());
        return Ok(());
    }
    let machine = Machine::now(&places);
    match args.command {
        Command::Scan { top } => {
            let report = scan(&places, &machine, &walker);
            let own = [Category::LargeFiles, Category::OldDownloads, Category::DiskMap, Category::SimilarPhotos];
            list(&report, &Category::ALL.into_iter().filter(|c| !own.contains(c)).collect::<Vec<_>>(), top);
            println!("{} files, {:.2?}", walker.files_done(), start.elapsed());
        }
        Command::Clutter { folder, top } => {
            let folder = folder.map_or(Ok(home), |f| f.canonicalize())?;
            let report = scan_clutter(&places, &folder, &machine, &walker, now() as i64);
            list(&report, &[Category::LargeFiles, Category::OldDownloads, Category::SimilarPhotos, Category::Duplicates], top);
            println!("took {:.2?}", start.elapsed());
        }
        Command::Apps { updates, top } => {
            let online = if updates { Online::Updates } else { Online::No };
            let report = scan_apps(&places, &machine, &walker, now() as i64, online);
            list(&report, &[Category::UnusedApps, Category::Apps, Category::AppLeftovers, Category::DiskImages], top);
            for u in &report.updates {
                println!("update: {} {} → {}{}", u.name, u.from, u.to, if u.store { " (App Store)" } else { "" });
            }
            if report.offline {
                println!("nobody answered about updates");
            }
            println!("took {:.2?}", start.elapsed());
        }
        Command::Startup => {
            list_startup(&scan_startup(&places, &machine, &Progress::default(), now() as i64));
            println!("took {:.2?}", start.elapsed());
        }
        Command::Protect { deep, mail, disks } => {
            let (report, found) = scan_protection(&places, &machine, &walker, Look { deep, mail, disks });
            list_protection(&report, &found);
            println!("took {:.2?}", start.elapsed());
        }
        Command::Cloud { name, ask, top } => {
            for drive in find_drives(&places).iter().filter(|d| name.as_ref().is_none_or(|n| d.name.to_lowercase().contains(&n.to_lowercase()))) {
                let start = Instant::now();
                let (report, seen) = scan_drive(&places, drive, &machine, &Walker::default(), now() as i64, ask);
                println!("== {} {}", drive.name, drive.account);
                println!("{} files, {}; {} of it on this Mac; {} folders never opened here", seen.files, human(seen.bytes), human(seen.here), seen.unseen);
                list(&report, &[Category::CloudFiles, Category::LocalCopies], top);
                println!("took {:.2?}\n", start.elapsed());
            }
        }
        Command::Clean { yes } => {
            let report = scan(&places, &machine, &walker);
            let chosen: Vec<_> = report.items.into_iter().filter(|i| i.selected_by_default()).collect();
            let total: u64 = chosen.iter().map(|i| i.usage.bytes).sum();
            if !yes {
                println!("{} items, {}, would move to the Trash. Confirm with --yes", chosen.len(), human(total));
                return Ok(());
            }
            let out = clean(chosen, &Machine::now(&places), &Progress::default());
            println!("{} items moved to the Trash", out.moved.len());
            for (item, why) in &out.failed {
                eprintln!("skipped: {} ({why})", item.path.display());
            }
        }
        Command::Size { .. } | Command::Map { .. } => unreachable!(),
    }
    Ok(())
}
