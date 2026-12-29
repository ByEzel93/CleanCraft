//! The pages of the window and everything written on them.
use crate::i18n::{fill, tr};
use buton3d::pages::{Activity, Carousel, Control, Section, Slide, Tool, Tools, size_text};
use buton3d::{Icon, Theme};
use cleancraft_core::host::Host;
use cleancraft_core::is_looked_for;
use cleancraft_core::protection::Depth;
use cleancraft_engine::{Cloud, Look, Part, Session};
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    SmartCare,
    Cleanup,
    Protection,
    Performance,
    Applications,
    Clutter,
    DiskMap,
    Cloud,
    Tools,
    Activity,
    /// Reached from My Tools.
    Mail,
    Browser,
}

impl Page {
    pub const SIDEBAR: [Self; 10] = [
        Self::SmartCare,
        Self::Cleanup,
        Self::Protection,
        Self::Performance,
        Self::Applications,
        Self::Clutter,
        Self::DiskMap,
        Self::Cloud,
        Self::Tools,
        Self::Activity,
    ];
    /// Pages that run from a start page to a finished one.
    pub const FLOWS: [Self; 10] = [
        Self::SmartCare,
        Self::Cleanup,
        Self::Protection,
        Self::Performance,
        Self::Applications,
        Self::Clutter,
        Self::DiskMap,
        Self::Cloud,
        Self::Mail,
        Self::Browser,
    ];

    pub fn theme(self) -> Theme {
        match self {
            Self::SmartCare => Theme::VIOLET,
            Self::Cleanup => Theme::GREEN,
            Self::Protection | Self::Browser => Theme::MAGENTA,
            Self::Performance => Theme::ORANGE,
            Self::Applications => Theme::BLUE,
            Self::Clutter => Theme::TEAL,
            Self::DiskMap => Theme::INDIGO,
            Self::Cloud => Theme::SKY,
            Self::Tools => Theme { icon: Icon::Layers, ..Theme::PLUM },
            Self::Activity => Theme { icon: Icon::Chart, ..Theme::PLUM },
            Self::Mail => Theme { name: "Mail", icon: Icon::Mail, ..Theme::SKY },
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SmartCare => tr("Smart Care"),
            Self::Cleanup => tr("Cleanup"),
            Self::Protection => tr("Protection"),
            Self::Performance => tr("Performance"),
            Self::Applications => tr("Applications"),
            Self::Clutter => tr("My Clutter"),
            Self::DiskMap => tr("Disk Map"),
            Self::Cloud => tr("Cloud"),
            Self::Tools => tr("My Tools"),
            Self::Activity => tr("My Activity"),
            Self::Mail => tr("Mail Cleanup"),
            Self::Browser => tr("Browser Care"),
        }
    }

    /// The title of its lists.
    pub fn manager(self) -> &'static str {
        match self {
            Self::Cleanup => tr("Cleanup Manager"),
            Self::Protection => tr("Protection Manager"),
            Self::Performance => tr("Performance Manager"),
            Self::Applications => tr("Applications Manager"),
            Self::Clutter => tr("My Clutter Manager"),
            Self::Cloud => tr("Cloud Manager"),
            _ => self.label(),
        }
    }

    /// Whether the work behind the page exists. The others show what is coming and offer nothing to press.
    pub fn ready(self) -> bool {
        self != Self::Mail
            && (MAC || matches!(self, Self::Cleanup | Self::Performance | Self::Applications | Self::Clutter | Self::DiskMap | Self::Tools | Self::Activity))
    }

    /// The page CleanCraft opens with: nobody should be met by one that can't do anything yet.
    pub fn first() -> Self {
        [Self::SmartCare, Self::Cleanup].into_iter().find(|page| page.ready()).unwrap_or_default()
    }

    /// Whose scan the page shows. The others have none.
    pub fn part(self) -> Option<Part> {
        match self {
            Self::SmartCare => Some(Part::Care),
            Self::Cleanup => Some(Part::Cleanup),
            Self::Clutter => Some(Part::Clutter),
            Self::DiskMap => Some(Part::Map),
            Self::Applications => Some(Part::Apps),
            Self::Performance => Some(Part::Startup),
            Self::Protection => Some(Part::Protection),
            Self::Cloud => Some(Part::Cloud),
            Self::Browser => Some(Part::Tabs),
            Self::Mail | Self::Tools | Self::Activity => None,
        }
    }
}

/// The folders to choose from on My Clutter's start page.
pub fn clutter_folder(session: &Session, picked: usize) -> PathBuf {
    match picked {
        1 => session.downloads(),
        2 => session.pictures(),
        _ => session.home().to_path_buf(),
    }
}

fn picker(options: [(Icon, &str); 3]) -> Option<Control> {
    Some(Control::Picker { options: options.map(|(icon, name)| (icon, name.to_owned())).to_vec(), picked: 0 })
}

/// `look` is how the Protection page starts out.
/// The options of a scan for threats, in the order of [`look_rows`].
fn look_names() -> [(&'static str, &'static str); 6] {
    [
        (tr("Quick scan"), tr("Only what runs or starts by itself.")),
        (tr("Deep scan"), tr("Takes longer, looks in every folder.")),
        (tr("Look at mail attachments"), tr("What came with your mails is checked too.")),
        (tr("Look at connected disks"), tr("External disks and memory sticks.")),
        (tr("Look into archives"), tr("What is packed in ZIP files and the like.")),
        (tr("Look into disk images"), tr("DMG files are opened for a moment, without a window.")),
    ]
}

pub fn look_rows(look: Look) -> [bool; 6] {
    [look.depth == Depth::Quick, look.depth == Depth::Deep, look.mail, look.disks, look.archives, look.images]
}

/// What the rows say after a click. Only one of the first two can be on: the one that wasn't before.
pub fn look_of(rows: &[(String, String, bool)], before: Look) -> Look {
    let on = |nth: usize| rows.get(nth).is_some_and(|r| r.2);
    let depth = match (on(0), on(1)) {
        (true, true) if before.depth == Depth::Quick => Depth::Deep,
        (true, _) => Depth::Quick,
        (false, true) => Depth::Deep,
        (false, false) => Depth::Balanced,
    };
    Look { depth, mail: on(2), disks: on(3), archives: on(4), images: on(5), ..before }
}

pub fn section(page: Page, look: Look) -> Section {
    let start = |line: &str, features: &[(Icon, &str)]| {
        let mut s = Section::new(page.theme(), page.label(), line);
        s.features = features.iter().map(|(icon, name)| (*icon, (*name).to_owned())).collect();
        s.soon = !page.ready();
        page.manager().clone_into(&mut s.manager);
        s
    };
    match page {
        Page::SmartCare => {
            let features = [(Icon::Search, tr("Quick Scan")), (Icon::Code, tr("Developer Leftovers")), (Icon::Shield, tr("Trash first, always"))];
            Section {
                scan_title: tr("Looking at your Mac…").into(),
                scan_note: tr("A scan only looks. Nothing moves until you choose it, and only the question about app updates goes online.").into(),
                found: tr("Ready. Here is what we found:").into(),
                clean_title: tr("Taking care of it…").into(),
                done_title: tr("All taken care of!").into(),
                summary: true,
                confirm: Some([
                    tr("Do what is selected?").into(),
                    tr("{} selected. Files go to the Trash, and you can put them back until you empty it.").into(),
                ]),
                warning: tr("macOS may ask for your password. Files wait in the Trash, but purgeable space doesn't come back.").into(),
                forever: Some([
                    tr("Do what is selected?").into(),
                    tr("What you chose is deleted for good. You can't get it back.").into(),
                    tr("{} of it is deleted for good, like purgeable space. The rest waits in the Trash.").into(),
                ]),
                verb: tr("Run").into(),
                ..cleaning(start(tr("Quick maintenance that takes care of the essentials."), &features))
            }
        }
        Page::Cleanup => {
            let features =
                [(Icon::Trash, tr("System Junk")), (Icon::Spark, tr("AI Leftovers")), (Icon::Mail, tr("Mail Attachments")), (Icon::Crate, tr("Trash Bins"))];
            cleaning(start(tr("Clear out files you don't need, so your Mac has room to breathe."), &features))
        }
        Page::Protection => Section {
            control: Some(Control::Options {
                label: tr("Set Up the Scan").into(),
                rows: look_names().into_iter().zip(look_rows(look)).map(|((name, note), on)| (name.to_owned(), note.to_owned(), on)).collect(),
            }),
            scan_title: tr("Looking for threats…").into(),
            scan_note: tr("Your programs are compared with the malware rules of macOS. Nothing leaves your Mac.").into(),
            review_all: tr("Review What Was Found").into(),
            clean_title: tr("Removing your choices…").into(),
            done_title: tr("Removed!").into(),
            done_note: done_note(true).into(),
            verb: tr("Remove").into(),
            unit: tr("items").into(),
            confirm: Some([
                tr("Remove {}?").into(),
                tr("Files go to the Trash, where you can get them back. Permissions and recent items are gone at once.").into(),
            ]),
            ..start(
                tr("Check your Mac for threats and weak spots."),
                &[(Icon::Bug, tr("Malware Removal")), (Icon::Shield, tr("Privacy Check")), (Icon::Lock, tr("App Permissions"))],
            )
        },
        Page::Performance => Section {
            scan_title: tr("Looking at what runs on your Mac…").into(),
            scan_note: tr("Getting the maintenance ready and listing what starts by itself.").into(),
            review_all: tr("See Everything").into(),
            clean_title: tr("Working on it…").into(),
            done_title: tr("All done!").into(),
            done_note: done_note(false).into(),
            verb: tr("Apply").into(),
            unit: tr("tasks").into(),
            confirm: Some([
                tr("Go ahead with {}?").into(),
                tr("macOS asks for your password if a task needs it. What you stop from starting stays on your Mac.").into(),
            ]),
            ..start(
                tr("Keep your Mac at its best with the maintenance it needs."),
                &[(Icon::Wrench, tr("Maintenance Tasks")), (Icon::Power, tr("Login Items")), (Icon::Rocket, tr("Background Items"))]
                    .into_iter()
                    .filter(|(icon, _)| MAC || *icon == Icon::Power)
                    .collect::<Vec<_>>(),
            )
        },
        Page::Applications => Section {
            scan_title: tr("Looking through your apps…").into(),
            scan_note: tr("Apps, their updates and what old ones left. Only the question about updates goes online.").into(),
            found: tr("{} to look through in your apps").into(),
            review_all: tr("Manage My Apps").into(),
            clean_title: tr("Sorting out your apps…").into(),
            done_title: tr("All sorted out!").into(),
            empty_title: tr("Nothing to sort out").into(),
            empty_note: tr("There are no apps, leftovers or installers here.").into(),
            verb: tr("Apply").into(),
            confirm: Some([
                if MAC { tr("Move {} to the Trash?") } else { tr("Go ahead with {}?") }.into(),
                tr("Apps go together with their files. You can put them back from the Trash until you empty it.").into(),
            ]),
            ..cleaning(start(
                tr("Manage your apps: uninstall, update, or clear what old ones left."),
                &[(Icon::Crate, tr("App Uninstaller")), (Icon::Up, tr("App Updates")), (Icon::Puzzle, tr("App Leftovers"))]
                    .into_iter()
                    .filter(|(icon, _)| MAC || *icon != Icon::Up)
                    .collect::<Vec<_>>(),
            ))
        },
        Page::Clutter => Section {
            control: picker([(Icon::Folder, tr("Home Folder")), (Icon::Down, tr("Downloads")), (Icon::Photo, tr("Pictures"))]),
            scan_title: tr("Going through your files…").into(),
            found: tr("{} of files to go through").into(),
            review_all: tr("Review All Files").into(),
            clean_title: tr("Moving your choices…").into(),
            done_title: tr("Less clutter!").into(),
            empty_title: tr("Nicely tidy!").into(),
            empty_note: tr("No large, old or repeated files here.").into(),
            verb: tr("Move to Trash").into(),
            ..cleaning(start(
                tr("Go through your files and cut the clutter in a few clicks."),
                &[(Icon::Folder, tr("Large Files")), (Icon::Copy, tr("Duplicates")), (Icon::Photo, tr("Similar Photos")), (Icon::Down, tr("Downloads"))],
            ))
        },
        Page::DiskMap => Section {
            control: picker([(Icon::Disk, &crate::results::main_disk()), (Icon::Folder, tr("Home Folder")), (Icon::Folder, tr("Choose a Folder…"))]),
            scan_title: tr("Measuring every folder…").into(),
            clean_title: tr("Moving your choices…").into(),
            done_title: tr("Moved out of the way!").into(),
            empty_title: tr("Nothing to show").into(),
            empty_note: tr("Nothing in this folder takes up space.").into(),
            warning: tr("Some of it is in a cloud. It goes to the Trash of this Mac, and disappears from the cloud and all your other devices.").into(),
            verb: tr("Move to Trash").into(),
            ..cleaning(start(
                tr("See what takes the most space on the disk and free some quickly."),
                &[(Icon::Disk, tr("Visual Disk Map")), (Icon::Search, tr("Forgotten Files")), (Icon::Folder, tr("Large Folders"))],
            ))
        },
        Page::Cloud => Section {
            title: tr("Cloud Cleanup").into(),
            control: Some(Control::Accounts { rows: Vec::new(), picked: 0, add: tr("Add a Cloud Account").into() }),
            caption: Some((Icon::Shield, tr("No file is opened").into())),
            scan_title: tr("Looking through your cloud…").into(),
            scan_note: tr("Looking for large files. None of them is opened or downloaded.").into(),
            review_all: tr("Review All Files").into(),
            clean_title: tr("Taking care of your cloud files…").into(),
            done_title: tr("Your cloud is tidier!").into(),
            verb: tr("Apply").into(),
            unit: tr("items").into(),
            confirm: Some([
                tr("Go ahead with {}?").into(),
                tr("What you remove goes to the cloud's own Trash and disappears from all your devices. Copies only leave this Mac.").into(),
            ]),
            ..start(tr("Tidy your cloud files, free space and keep your storage in check."), &[])
        },
        Page::Browser => Section {
            scan_title: tr("Looking at your tabs…").into(),
            scan_note: tr("macOS may ask whether CleanCraft may talk to your browser. Private windows are left out.").into(),
            review_all: tr("See All Tabs").into(),
            clean_title: tr("Closing your choices…").into(),
            done_title: tr("Lighter already!").into(),
            done_note: done_note(false).into(),
            empty_title: tr("No tabs to show").into(),
            verb: tr("Close").into(),
            unit: tr("tabs").into(),
            confirm: Some([tr("Close {}?").into(), tr("You can open them again in the browser with Shift-Command-T.").into()]),
            ..start(
                tr("Find old and duplicate tabs and close them in one go."),
                &[(Icon::Copy, tr("Duplicate Tabs")), (Icon::Layers, tr("Old Tabs")), (Icon::Browser, tr("Safari, Chrome and more"))],
            )
        },
        Page::Mail | Page::Tools | Page::Activity => start(
            tr("Empty your inbox and leave the newsletters you don't want."),
            &[(Icon::Mail, tr("Promotions")), (Icon::Bell, tr("Newsletters")), (Icon::Trash, tr("Old Mail"))],
        ),
    }
}

/// What the Protection page says when there is nothing to show. Without rules nobody can say that a Mac is safe.
pub fn nothing_found(checked: bool) -> [&'static str; 2] {
    if checked {
        [tr("Your Mac is safe"), tr("No malware or weak spots were found.")]
    } else {
        [tr("Couldn't check for malware"), tr("The malware rules of macOS couldn't be read, so nothing was checked.")]
    }
}

/// What the Cloud page says when there is nothing to show: whether there is a drive at all, and whether it was seen whole.
pub fn nothing_in_cloud(drives: usize, seen: &Cloud) -> [&'static str; 2] {
    if drives == 0 {
        [tr("No cloud on this Mac"), tr("Install the app of your cloud and sign in. Its folder then shows up here.")]
    } else if seen.files == 0 && seen.unseen == 0 {
        [tr("This cloud looks empty"), tr("If it shouldn't be, open its app and scan again.")]
    } else if seen.unseen > 0 {
        [tr("Nothing large so far"), tr("The cloud didn't list all of its folders yet. Scan again to go on.")]
    } else {
        [tr("How did you keep it this tidy?"), tr("There are no large files in this cloud.")]
    }
}

/// What the Cloud page says at the end: files were removed from the cloud, copies from this Mac, or both.
pub fn cloud_note(removed: bool, left: bool) -> &'static str {
    match (removed, left) {
        (true, false) => tr("removed from the cloud"),
        (false, true) => tr("only in the cloud now"),
        _ => tr("tidied up in the cloud and on this Mac"),
    }
}

/// What the finished page says about the amount above it.
/// What to say when there are no tabs, for the browsers that may not be asked.
pub fn no_tabs(refused: &[&str]) -> String {
    if refused.is_empty() {
        tr("Open Safari, Chrome, Edge, Brave, Vivaldi, Opera or Arc and try again. Firefox doesn't let other apps see its tabs.").to_owned()
    } else {
        fill("Allow CleanCraft to control {} under Privacy & Security, Automation in System Settings.", &[&refused.join(", ")])
    }
}

pub fn done_note(moved: bool) -> &'static str {
    if moved { tr("moved to the Trash. Empty it to free the space.") } else { tr("finished without a problem") }
}

/// The same after a cleanup, which may have deleted some or all of it for good.
pub fn outcome(moved: u64, erased: u64) -> String {
    match (moved, erased) {
        (_, 0) => done_note(moved > 0).to_owned(),
        (0, _) => tr("deleted for good. That much space is free now.").to_owned(),
        _ => fill("cleaned up. {} of it waits in the Trash.", &[&size_text(moved)]),
    }
}

/// How to get things back. `photos` says whether pictures from the Photos app are among them.
pub fn undoing(photos: bool) -> &'static str {
    if photos {
        tr("You can put files back from the Trash until you empty it. Pictures from the Photos app stay there for 30 days under Recently Deleted.")
    } else {
        tr("You can put items back from the Trash until you empty it.")
    }
}

/// The words for a scan that ends in moving things to the Trash.
fn cleaning(start: Section) -> Section {
    Section {
        scan_title: tr("Looking for junk…").into(),
        scan_note: tr("A scan only looks. Nothing moves until you choose it.").into(),
        found: tr("{} of junk files on your Mac").into(),
        ready: tr("{} is selected. The rest is up to you.").into(),
        review_all: tr("Review All Junk").into(),
        clean_title: tr("Clearing the junk…").into(),
        done_title: tr("Cleanup finished!").into(),
        done_note: done_note(true).into(),
        empty_title: tr("Spotless!").into(),
        empty_note: tr("There are no unneeded files to clean up.").into(),
        verb: tr("Clean Up").into(),
        unit: tr("items").into(),
        confirm: Some([tr("Move {} to the Trash?").into(), undoing(false).into()]),
        warning: tr("macOS asks for your password. You can put items back from the Trash until you empty it.").into(),
        forever: Some([
            tr("Clean up {}?").into(),
            tr("What you chose is deleted for good. You can't get it back.").into(),
            tr("{} of it is deleted for good. You can put the rest back from the Trash until you empty it.").into(),
        ]),
        ..start
    }
}

/// The system whose words and rules count. The tests bring the home folder of a Mac along.
pub(crate) const HOST: Host = if cfg!(test) { Host::Mac } else { Host::HERE };

/// Whether everything is there. On other systems most pages still wait for their rules, and say so.
pub(crate) const MAC: bool = matches!(HOST, Host::Mac);

/// Where a tool's button leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// A page's scan, and then the list with this name.
    Scan(Page, &'static str),
    Open(Page),
    /// The black screen for wiping the display.
    Wipe,
}

/// Whether a page has this list on this system.
fn has_list(page: Page, list: &str) -> bool {
    MAC || match page {
        Page::Performance => list == tr("Login Items"),
        Page::Applications => list != tr("Updates"),
        Page::Cleanup => crate::results::kinds().iter().any(|k| k.name == list && k.holds.iter().any(|c| is_looked_for(*c, HOST))),
        _ => true,
    }
}

/// The tools with their goals and the names they are remembered by.
pub fn tools(stars: &BTreeSet<String>) -> (Tools, Vec<(&'static str, Goal)>) {
    let mut goals = Vec::new();
    let mut tools = Vec::new();
    let mut add = |key, theme, icon, [name, note]: [&str; 2], goal| {
        if matches!(goal, Goal::Scan(page, list) if !has_list(page, list)) {
            return;
        }
        let button = if matches!(goal, Goal::Scan(..)) { tr("Scan") } else { tr("Open") };
        let soon = matches!(goal, Goal::Scan(page, _) | Goal::Open(page) if !page.ready());
        let button = if soon { tr("Learn More") } else { button };
        let new = matches!(goal, Goal::Open(_) | Goal::Wipe) || key == "ai";
        // What isn't ready has a page that says so.
        let soon = soon && matches!(goal, Goal::Scan(..));
        tools.push(Tool { theme, icon, name: name.into(), note: note.into(), button: button.into(), new, soon, starred: stars.contains(key) });
        goals.push((key, goal));
    };
    let scan = Goal::Scan;
    add(
        "browser",
        Page::Browser.theme(),
        Icon::Browser,
        [tr("Browser Care"), tr("Manage tabs, cut memory use and keep your browser quick.")],
        Goal::Open(Page::Browser),
    );
    add(
        "wipe",
        Theme::VIOLET,
        Icon::Brush,
        [tr("Screen Wipe Mode"), tr("Turns the screen black and locks the keyboard, so you can wipe both without pressing anything by mistake.")],
        Goal::Wipe,
    );
    add("mail", Page::Mail.theme(), Icon::Mail, [tr("Mail Cleanup"), tr("Empty your inbox and leave the newsletters you don't want.")], Goal::Open(Page::Mail));
    add(
        "ai",
        Theme::GREEN,
        Icon::Spark,
        [tr("AI Leftovers"), tr("Find what AI tools left behind and the models they downloaded.")],
        scan(Page::Cleanup, tr("AI Leftovers")),
    );
    add("junk", Theme::GREEN, Icon::Trash, [tr("System Junk"), tr("Clear caches, logs and broken settings.")], scan(Page::Cleanup, tr("System Junk")));
    add(
        "code",
        Theme::GREEN,
        Icon::Code,
        [tr("Developer Leftovers"), tr("Clear what package managers downloaded and built.")],
        scan(Page::Cleanup, tr("Developer Leftovers")),
    );
    add(
        "attachments",
        Theme::GREEN,
        Icon::Mail,
        [tr("Mail Attachments"), tr("Find attachments that Mail saved to the disk.")],
        scan(Page::Cleanup, tr("Mail Attachments")),
    );
    add("trash", Theme::GREEN, Icon::Crate, [tr("Trash Bins"), tr("See how much waits in the Trash.")], scan(Page::Cleanup, tr("Trash Bins")));
    add(
        "uninstall",
        Theme::BLUE,
        Icon::Apps,
        [tr("App Uninstaller"), tr("Remove apps together with everything they saved.")],
        scan(Page::Applications, tr("Uninstaller")),
    );
    add(
        "leftovers",
        Theme::BLUE,
        Icon::Puzzle,
        [tr("App Leftovers"), tr("Find and remove files left by apps you uninstalled.")],
        scan(Page::Applications, tr("Left Behind")),
    );
    add("updates", Theme::BLUE, Icon::Up, [tr("App Updates"), tr("Keep up with the newest versions of your apps.")], scan(Page::Applications, tr("Updates")));
    add("large", Theme::TEAL, Icon::Folder, [tr("Large Files"), tr("Find the big files nobody has used for long.")], scan(Page::Clutter, tr("Large Files")));
    add(
        "downloads",
        Theme::TEAL,
        Icon::Down,
        [tr("Downloads"), tr("Go through your downloads by the app they came with.")],
        scan(Page::Clutter, tr("Downloads")),
    );
    add("copies", Theme::TEAL, Icon::Copy, [tr("Duplicate Finder"), tr("Find extra copies of the same file.")], scan(Page::Clutter, tr("Duplicates")));
    add(
        "photos",
        Theme::TEAL,
        Icon::Photo,
        [tr("Similar Photos"), tr("See nearly identical shots side by side and remove the extras.")],
        scan(Page::Clutter, tr("Similar Photos")),
    );
    add("malware", Theme::MAGENTA, Icon::Bug, [tr("Malware Finder"), tr("Look for threats hiding on your Mac.")], scan(Page::Protection, tr("Malware")));
    add(
        "traces",
        Theme::MAGENTA,
        Icon::Browser,
        [tr("Browser Data"), tr("Delete history, cookies and what else browsers remember.")],
        scan(Page::Protection, tr("Browser Data")),
    );
    add(
        "rights",
        Theme::MAGENTA,
        Icon::Lock,
        [tr("App Permissions"), tr("Go over who can use the camera, microphone and files.")],
        scan(Page::Protection, tr("App Permissions")),
    );
    add(
        "maintenance",
        Theme::ORANGE,
        Icon::Wrench,
        [tr("Maintenance Tasks"), tr("Run the suggested maintenance in one go.")],
        scan(Page::Performance, tr("Weekly Maintenance")),
    );
    add("login", Theme::ORANGE, Icon::Power, [tr("Login Items"), tr("Choose which apps open when you log in.")], scan(Page::Performance, tr("Login Items")));
    add(
        "background",
        Theme::ORANGE,
        Icon::Rocket,
        [tr("Background Items"), tr("Stop helpers that work without a window.")],
        scan(Page::Performance, tr("Background Items")),
    );
    add("map", Theme::INDIGO, Icon::Disk, [tr("Disk Map"), tr("See what takes up the disk, drawn as bubbles.")], scan(Page::DiskMap, ""));
    let line = tr("Small tools for a single job: clean, protect, and maintain in a few clicks.");
    (Tools::new(Page::Tools.theme(), Page::Tools.label(), line, tools), goals)
}

pub fn browser() -> Carousel {
    let slide = |icon, title: &str, note: &str| Slide { icon, title: title.into(), note: note.into() };
    Carousel::new(
        Page::Browser.theme(),
        tr("Next"),
        tr("Start"),
        vec![
            slide(Icon::Chart, tr("See what slows your browser down"), tr("How much memory each browser takes, and how many tabs it has open.")),
            slide(Icon::Copy, tr("Close old and duplicate tabs"), tr("Tabs you haven't looked at for a long time are put away in one click.")),
            slide(Icon::Apps, tr("All tabs in one place"), tr("Search, sort and find the one you want right away.")),
            slide(Icon::Shield, tr("You stay in control"), tr("It only makes suggestions and closes nothing without your say.")),
        ],
    )
}

/// My Activity without its numbers.
pub fn activity() -> Activity {
    let mut a = Activity::new(Page::Activity.theme(), Page::Activity.label(), "");
    a.names = [tr("Time Saved"), tr("Cleaned Space"), tr("Malware Scans"), tr("Space Freed in the Cloud")].map(Into::into);
    a.words = [tr("this month"), tr("files checked"), ""].map(Into::into);
    a.units = [tr("h"), tr("min")].map(Into::into);
    a
}
