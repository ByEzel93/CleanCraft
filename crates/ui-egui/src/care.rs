//! The Cleanup page's cards with the kinds of files on them, and Smart Care's cards, which bring the pages together.
use crate::i18n::{fill, tr};
use crate::pages::{HOST, Page};
use crate::results::{TASKS, chore, guarded_rows, kinds, rows, update};
use buton3d::Icon;
use buton3d::pages::{Family, Group, Headline, Item, Shelf};
use cleancraft_core::startup::Task;
use cleancraft_core::{Category, is_looked_for};
use cleancraft_engine::{Care, Chore, Prefs, Report};
use std::path::Path;

/// What a kind of file is called in the manager, and what to say about it.
pub fn family(category: Category) -> Family {
    let family = |icon, name, note| Family::new(icon, name, note);
    match category {
        Category::AppCaches => family(
            Icon::Clock,
            tr("User Cache Files"),
            tr("What apps keep to be faster. They build it again when they need it. While an app is open, what it is using stays."),
        )
        .emblem(Icon::Person),
        Category::SystemCaches => {
            family(Icon::Clock, tr("System Cache Files"), tr("Caches that all people on this Mac share. macOS asks for your password.")).emblem(Icon::Gear)
        }
        Category::Logs => {
            family(Icon::Paper, tr("User Log Files"), tr("Notes that apps write about their work. Only somebody looking for an error needs them."))
                .emblem(Icon::Person)
        }
        Category::SystemLogs => {
            family(Icon::Paper, tr("System Log Files"), tr("Closed notes of macOS and of helpers that work for everyone. macOS asks for your password."))
                .emblem(Icon::Gear)
        }
        Category::Temporary => {
            family(Icon::Clock, tr("Temporary Files"), tr("What programs put aside for a moment and forgot. Nothing in them changed for a week."))
                .emblem(Icon::Paper)
        }
        Category::BrokenAgents => family(Icon::Power, tr("Broken Login Items"), tr("They should start a program that is no longer on this Mac.")),
        Category::BrokenPreferences => {
            family(Icon::Wrench, tr("Broken Preferences"), tr("Settings files that macOS can't read any more. Their apps start with new ones."))
        }
        Category::OldBackups => family(Icon::Phone, tr("iOS Device Backups"), tr("Backups of an iPhone or iPad that has a newer one.")),
        Category::DeletedUsers => {
            family(Icon::Person, tr("Deleted Users"), tr("The home folders of removed accounts, kept as disk images. macOS asks for your password."))
        }
        Category::AppExtras => family(
            Icon::Halves,
            tr("Universal Binaries"),
            tr("Parts of apps for other Macs and languages. The app is swapped for a smaller copy that keeps its signature."),
        ),
        Category::OldVersions => {
            family(Icon::Copy, tr("Old App Versions"), tr("What the last update of a browser or another app left behind. The version you use stays."))
        }
        Category::HalfDownloads => {
            family(Icon::Down, tr("Unfinished Downloads"), tr("Downloads that stopped halfway and that nobody went on with for a week."))
        }
        Category::Xcode => {
            family(Icon::Wrench, tr("Xcode Junk"), tr("Build results, device files and simulators. Xcode makes most of them again, which takes a while."))
                .emblem(Icon::Code)
        }
        Category::DevTools => family(
            Icon::Crate,
            tr("Package Managers"),
            tr("Downloads of Homebrew, npm, pip, Cargo and others. They are fetched again when a project needs them."),
        ),
        Category::AiTools => family(Icon::Spark, tr("AI Tool Files"), tr("Caches, logs and old versions. Your chats and settings stay.")),
        Category::AiModels => family(Icon::Chip, tr("AI Models"), tr("Models you downloaded to this Mac. Getting one back is a large download.")),
        Category::MailDownloads => family(Icon::Mail, tr("Mail Attachments"), tr("Attachments you opened in Mail, saved to the disk.")),
        Category::DiskImages => family(Icon::Disk, tr("Installer Images"), tr("Disk images and installers waiting in Downloads and on the Desktop.")),
        Category::Trash => family(Icon::Trash, tr("Trash Bins"), tr("What you threw away before, also on connected disks. It is deleted for good.")),
        other => family(Icon::Folder, tr(other.title()), ""),
    }
}

/// The cards of the Cleanup page. On a card with more than one kind of file each row knows its kind.
pub fn groups(report: &Report, home: &Path) -> Vec<Group> {
    let card = |k: crate::results::Kind| {
        let mut card = k.card(tr("Clean Up"), rows(report, home, k.holds));
        for row in &mut card.items {
            let place = |i: &cleancraft_engine::Item| k.holds.iter().position(|c| *c == i.category);
            row.family = report.items.get(row.tag).and_then(place).unwrap_or_default();
        }
        // The largest kind stands first, without those that this system doesn't have.
        let sum = |nth: usize| card.items.iter().filter(|row| row.family == nth).map(|row| row.bytes).sum::<u64>();
        let mut order: Vec<usize> = (0..k.holds.len()).filter(|nth| k.holds.get(*nth).is_some_and(|c| is_shown(report, *c))).collect();
        order.sort_by_cached_key(|nth| std::cmp::Reverse(sum(*nth)));
        for row in &mut card.items {
            row.family = order.iter().position(|nth| *nth == row.family).unwrap_or_default();
        }
        let kinds = order.iter().filter_map(|nth| k.holds.get(*nth)).map(|c| family(*c)).collect();
        card.shelves = vec![Shelf::new(k.name, k.note, kinds)];
        // Everybody knows their AI tools by their icons.
        card.faces = k.holds.contains(&Category::AiTools);
        card
    };
    kinds().into_iter().filter(|k| k.holds.iter().any(|c| is_shown(report, *c))).map(card).collect()
}

/// Whether this system has such files. What was found is shown in any case.
fn is_shown(report: &Report, category: Category) -> bool {
    is_looked_for(category, HOST) || report.total(category) > 0
}

/// Everything the Cleanup page shows, on one card, with the same rows picked and the same amounts.
fn cleanup(report: &Report, home: &Path) -> Group {
    let mut card = Group::new(Icon::Trash, Page::Cleanup.label(), tr("to clean up"), "", Vec::new());
    for part in groups(report, home) {
        let before: usize = card.shelves.iter().map(|s| s.families.len()).sum();
        card.shelves.extend(part.shelves);
        card.items.extend(part.items.into_iter().map(|mut row| {
            row.family += before;
            row
        }));
    }
    card.headline = Headline::size([tr("No junk"), tr("nothing to clean up")], tr("{} of junk"));
    card
}

fn protection(report: &Report, home: &Path) -> Group {
    let mut threats = guarded_rows(report, home, &[Category::Threats]);
    // An app that somebody changed is a risk, but no known malware. The Protection page lists it.
    let is_altered = |row: &Item| report.items.get(row.tag).is_some_and(cleancraft_engine::Item::is_altered);
    let altered = threats.iter().filter(|row| is_altered(row)).count();
    threats.retain(|row| !is_altered(row));
    let mut card = Group::new(Icon::Shield, Page::Protection.label(), tr("to remove"), "", threats).unit(tr("threats"));
    card.shelves = vec![Shelf::new("", "", vec![Family::new(Icon::Bug, tr("Malware"), tr("Remove these soon to stay safe."))])];
    let none =
        if report.unchecked { [tr("Not checked"), tr("macOS's malware rules couldn't be read")] } else { [tr("No threats"), tr("none found on this Mac")] };
    card.headline = Headline::count(none, tr("{} threat"), tr("{} threats"));
    if altered > 0 && !report.unchecked {
        card.headline.quiet =
            if altered == 1 { tr("1 altered app, see Protection").to_owned() } else { fill("{} altered apps, see Protection", &[&altered.to_string()]) };
    }
    card
}

fn performance(report: &Report, now: i64) -> Group {
    let place = |c: &Chore| Task::ALL.iter().position(|t| *t == c.task).unwrap_or_default();
    // The basic ones are for every time; the others come up when they are due.
    let ready = report.chores.iter().filter(|c| !c.busy && c.room != Some(0) && (c.due || c.task.is_basic()));
    let row = |c: &Chore| {
        let mut row = chore(c, TASKS + place(c), now);
        row.picked = true;
        row
    };
    let mut card = Group::new(Icon::Bolt, Page::Performance.label(), tr("to run"), "", ready.map(row).collect()).unit(tr("tasks"));
    card.shelves = vec![Shelf::new(
        "",
        "",
        vec![Family::new(Icon::Wrench, tr("Maintenance Tasks"), tr("What keeps your Mac quick. More tasks are on the Performance page."))],
    )];
    card.headline = Headline::count([tr("No tasks"), tr("maintenance is up to date")], tr("{} task"), tr("{} tasks"));
    card
}

fn applications(report: &Report, home: &Path) -> Group {
    // Files that a person may miss are only on the Applications page.
    let left = |i: &Item| report.items.get(i.tag).is_some_and(|found| found.selected_by_default());
    let left: Vec<Item> = rows(report, home, &[Category::AppLeftovers]).into_iter().filter(left).collect();
    let newer: Vec<Item> = report.updates.iter().enumerate().filter(|(_, u)| u.can_install()).map(|(n, u)| update(report, home, n, u)).collect();
    let (updates, others) = (newer.len(), left.len());
    let mut card = Group::new(Icon::Puzzle, Page::Applications.label(), tr("to remove"), "", newer);
    card.items.extend(left.into_iter().map(|mut row| {
        row.family = 1;
        row
    }));
    card.shelves = vec![Shelf::new(
        Page::Applications.label(),
        "",
        vec![
            Family::new(Icon::Up, tr("Updates"), tr("CleanCraft fetches the new version and checks who signed it. The old one goes to the Trash.")),
            Family::new(Icon::Puzzle, tr("Left Behind"), tr("Files of apps that are no longer on this Mac.")),
        ],
    )];
    card.headline = Headline::size([tr("No app updates"), tr("and nothing left by removed apps")], tr("{} of leftovers"));
    if updates > 0 {
        // New versions can be large, and an app may be open. A person should say yes first.
        card.on = false;
        let none = [tr("No app updates"), tr("and nothing left by removed apps")];
        (card.note, card.headline) = if others == 0 {
            (tr("to install").to_owned(), Headline::count(none, tr("{} app update"), tr("{} app updates")))
        } else {
            let note = fill("updates: {}, leftovers: {}", &[&updates.to_string(), &others.to_string()]);
            (note, Headline::count(none, tr("{} thing to do"), tr("{} things to do")))
        };
    }
    card
}

fn clutter(report: &Report, home: &Path) -> Group {
    // Smart Care looks for copies in Downloads only; the page itself looks everywhere.
    let copies = rows(report, home, &[Category::Duplicates]);
    let mut card = Group::new(Icon::Copy, Page::Clutter.label(), tr("to remove"), "", copies);
    let note = tr("The same file more than once in Downloads, compared byte by byte. One always stays.");
    card.shelves = vec![Shelf::new("", "", vec![Family::new(Icon::Copy, tr("Duplicate Downloads"), note)])];
    card.headline =
        Headline::count([tr("No duplicate downloads"), tr("your Downloads folder is tidy")], tr("{} duplicate download"), tr("{} duplicate downloads"));
    card
}

/// What a card says while it is its turn: in a scan, and at work.
fn busy(care: Care) -> [&'static str; 2] {
    match care {
        Care::Cleanup => [tr("Looking for junk…"), tr("Clearing the junk…")],
        Care::Protection => [tr("Looking for threats…"), tr("Removing threats…")],
        Care::Performance => [tr("Looking for tasks…"), tr("Running tasks…")],
        Care::Applications => [tr("Looking for updates…"), tr("Updating apps…")],
        Care::Clutter => [tr("Looking for duplicates…"), tr("Removing duplicates…")],
    }
}

/// Smart Care's cards: one for each part of the app, in the order of [`Care::ALL`].
pub fn summary(report: &Report, home: &Path, now: i64, prefs: &Prefs) -> Vec<Group> {
    let cards = [cleanup(report, home), protection(report, home), performance(report, now), applications(report, home), clutter(report, home)];
    let pages = [Page::Cleanup, Page::Protection, Page::Performance, Page::Applications, Page::Clutter];
    let dress = |((card, page), care): ((Group, Page), Care)| {
        let mut card = card.theme(page.theme());
        card.busy = busy(care).map(str::to_owned);
        card.manager = page.manager().to_owned();
        if prefs.leave.contains(&care) {
            card.items.clear();
            card.headline.none = tr("Turned off").to_owned();
            card.headline.quiet = tr("in Settings").to_owned();
        }
        card
    };
    cards.into_iter().zip(pages).zip(Care::ALL).map(dress).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_care_shows_all_junk_but_picks_no_ai_files() {
        let item = |category| cleancraft_engine::Item {
            path: "/home/x".into(),
            root: "/home".into(),
            label: "Tool · x".into(),
            category,
            safety: cleancraft_core::Safety::Safe,
            in_use: false,
            usage: cleancraft_engine::Usage { bytes: 1_000_000, ..Default::default() },
            id: cleancraft_engine::FileId { dev: 0, ino: 0 },
            kept: None,
            last_used: None,
            picture: None,
            parts: None,
        };
        let report = Report { items: Category::ALL.map(item).into(), ..Report::default() };
        let page = groups(&report, Path::new("/home"));
        let cards = summary(&report, Path::new("/home"), 0, &Prefs::default());
        // The last seven are My Clutter's, the one before them is the Disk Map's, four are the Applications page's,
        // two the Protection page's and two the Cloud page's.
        let all = Category::ALL.len() - 16;
        assert_eq!(page.iter().map(|g| g.items.len()).sum::<usize>(), all);
        assert_eq!([0, 1, 3, 4].map(|n| cards[n].items.len()), [all, 1, 1, 1]);
        // Not the AI tools and their models.
        assert_eq!(cards[0].picked().count(), all - 2);
        // Each row lies under the name of its own kind.
        let names = |g: &Group| -> Vec<String> {
            let kinds: Vec<&Family> = g.shelves.iter().flat_map(|s| &s.families).collect();
            g.items.iter().map(|i| kinds[i.family].name.clone()).collect()
        };
        assert_eq!(names(&cards[0]), page.iter().flat_map(names).collect::<Vec<_>>());
        // Both pages pick the same rows, so they also write the same amounts.
        let sums = |groups: &[Group]| groups.iter().fold([0, 0], |[all, picked], g| [all + g.bytes(), picked + g.picked_bytes()]);
        assert_eq!(sums(&cards[..1]), sums(&page));
        assert!(cards[0].note == "to clean up" && sums(&page)[1] > 0);
        assert_eq!(names(&cards[0]).into_iter().collect::<std::collections::BTreeSet<_>>().len(), all);
    }
}
