//! The pages of the window and everything written on them.
use crate::i18n::tr;
use buton3d::pages::{Activity, Carousel, Control, Section, Slide, Tool, Tools};
use buton3d::{Icon, Theme};
use cleancraft_engine::{Cloud, Look, Part};
use std::path::{Path, PathBuf};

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
    pub const FLOWS: [Self; 9] =
        [Self::SmartCare, Self::Cleanup, Self::Protection, Self::Performance, Self::Applications, Self::Clutter, Self::DiskMap, Self::Cloud, Self::Mail];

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

    /// Whether the work behind the page exists. The others show what is coming and offer nothing to press.
    pub fn ready(self) -> bool {
        !matches!(self, Self::Mail | Self::Browser)
    }

    /// Whose scan the page shows. The others have none.
    pub fn part(self) -> Option<Part> {
        match self {
            Self::SmartCare | Self::Cleanup => Some(Part::Cleanup),
            Self::Clutter => Some(Part::Clutter),
            Self::DiskMap => Some(Part::Map),
            Self::Applications => Some(Part::Apps),
            Self::Performance => Some(Part::Startup),
            Self::Protection => Some(Part::Protection),
            Self::Cloud => Some(Part::Cloud),
            Self::Mail | Self::Tools | Self::Activity | Self::Browser => None,
        }
    }
}

/// The folders to choose from on My Clutter's start page.
pub fn clutter_folder(home: &Path, picked: usize) -> PathBuf {
    match picked {
        1 => home.join("Downloads"),
        2 => home.join("Pictures"),
        _ => home.to_path_buf(),
    }
}

fn picker(options: [(Icon, &str); 3]) -> Option<Control> {
    Some(Control::Picker { options: options.map(|(icon, name)| (icon, name.to_owned())).to_vec(), picked: 0 })
}

/// `look` is how the Protection page starts out.
pub fn section(page: Page, look: Look) -> Section {
    let start = |line: &str, features: &[(Icon, &str)]| {
        let mut s = Section::new(page.theme(), page.label(), line);
        s.features = features.iter().map(|(icon, name)| (*icon, (*name).to_owned())).collect();
        s.soon = !page.ready();
        s
    };
    match page {
        Page::SmartCare => {
            let features = [(Icon::Search, tr("Quick Scan")), (Icon::Code, tr("Developer Leftovers")), (Icon::Shield, tr("Trash first, always"))];
            Section {
                scan_title: tr("Looking at your Mac…").into(),
                found: tr("Ready. Here is what we found:").into(),
                clean_title: tr("Taking care of it…").into(),
                done_title: tr("All taken care of!").into(),
                summary: true,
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
                rows: [
                    (tr("Deep scan"), tr("Takes longer, looks in every folder."), look.deep),
                    (tr("Look at mail attachments"), tr("What came with your mails is checked too."), look.mail),
                    (tr("Look at connected disks"), tr("External disks and memory sticks."), look.disks),
                ]
                .map(|(name, note, on)| (name.to_owned(), note.to_owned(), on))
                .into(),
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
                &[(Icon::Wrench, tr("Maintenance Tasks")), (Icon::Power, tr("Login Items")), (Icon::Rocket, tr("Background Items"))],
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
                tr("Move {} to the Trash?").into(),
                tr("Apps go together with their files. You can put them back from the Trash until you empty it.").into(),
            ]),
            ..cleaning(start(
                tr("Manage your apps: uninstall, update, or clear what old ones left."),
                &[(Icon::Crate, tr("App Uninstaller")), (Icon::Up, tr("App Updates")), (Icon::Puzzle, tr("App Leftovers"))],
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
            control: picker([(Icon::Disk, tr("Main Disk")), (Icon::Folder, tr("Home Folder")), (Icon::Folder, tr("Choose a Folder…"))]),
            scan_title: tr("Measuring every folder…").into(),
            clean_title: tr("Moving your choices…").into(),
            done_title: tr("Moved out of the way!").into(),
            empty_title: tr("Nothing to show").into(),
            empty_note: tr("Nothing in this folder takes up space.").into(),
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
        Page::Mail | Page::Tools | Page::Activity | Page::Browser => start(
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
pub fn done_note(moved: bool) -> &'static str {
    if moved { tr("moved to the Trash. Empty it to free the space.") } else { tr("finished without a problem") }
}

/// The words for a scan that ends in moving things to the Trash.
fn cleaning(start: Section) -> Section {
    Section {
        scan_title: tr("Looking for junk…").into(),
        scan_note: tr("A scan only looks. Nothing moves until you choose it.").into(),
        found: tr("{} of unneeded files found").into(),
        review_all: tr("Review All Junk").into(),
        clean_title: tr("Clearing the junk…").into(),
        done_title: tr("Cleanup finished!").into(),
        done_note: done_note(true).into(),
        empty_title: tr("Spotless!").into(),
        empty_note: tr("There are no unneeded files to clean up.").into(),
        verb: tr("Clean Up").into(),
        unit: tr("items").into(),
        confirm: Some([tr("Move {} to the Trash?").into(), tr("You can put items back from the Trash until you empty it.").into()]),
        ..start
    }
}

/// Where a tool's button leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    Scan(Page),
    Open(Page),
    /// The black screen for wiping the display.
    Wipe,
}

pub fn tools() -> (Tools, Vec<Goal>) {
    let list = [
        (
            Page::Browser.theme(),
            Icon::Browser,
            tr("Browser Care"),
            tr("Manage tabs, cut memory use and keep your browser quick."),
            tr("Learn More"),
            true,
            Goal::Open(Page::Browser),
        ),
        (
            Theme::VIOLET,
            Icon::Brush,
            tr("Screen Wipe Mode"),
            tr("Turns the whole screen black, so you can wipe it without pressing anything by mistake."),
            tr("Open"),
            true,
            Goal::Wipe,
        ),
        (
            Page::Mail.theme(),
            Icon::Mail,
            tr("Mail Cleanup"),
            tr("Empty your inbox and leave the newsletters you don't want."),
            tr("Learn More"),
            true,
            Goal::Open(Page::Mail),
        ),
        (
            Theme::GREEN,
            Icon::Spark,
            tr("AI Leftovers"),
            tr("Find what AI tools left behind and the models they downloaded."),
            tr("Scan"),
            true,
            Goal::Scan(Page::Cleanup),
        ),
        (
            Theme::BLUE,
            Icon::Puzzle,
            tr("App Leftovers"),
            tr("Find and remove files left by apps you uninstalled."),
            tr("Scan"),
            false,
            Goal::Scan(Page::Applications),
        ),
        (Theme::BLUE, Icon::Up, tr("App Updates"), tr("Keep up with the newest versions of your apps."), tr("Scan"), false, Goal::Scan(Page::Applications)),
        (Theme::TEAL, Icon::Copy, tr("Duplicate Finder"), tr("Find extra copies of the same file."), tr("Scan"), false, Goal::Scan(Page::Clutter)),
        (
            Theme::TEAL,
            Icon::Photo,
            tr("Similar Photos"),
            tr("See nearly identical shots side by side and remove the extras."),
            tr("Scan"),
            false,
            Goal::Scan(Page::Clutter),
        ),
        (Theme::MAGENTA, Icon::Bug, tr("Malware Finder"), tr("Look for threats hiding on your Mac."), tr("Scan"), false, Goal::Scan(Page::Protection)),
        (
            Theme::MAGENTA,
            Icon::Lock,
            tr("App Permissions"),
            tr("Go over who can use the camera, microphone and files."),
            tr("Scan"),
            false,
            Goal::Scan(Page::Protection),
        ),
        (
            Theme::ORANGE,
            Icon::Wrench,
            tr("Maintenance Tasks"),
            tr("Run the suggested maintenance in one go."),
            tr("Scan"),
            false,
            Goal::Scan(Page::Performance),
        ),
        (Theme::INDIGO, Icon::Disk, tr("Disk Map"), tr("See what takes up the disk, drawn as bubbles."), tr("Scan"), false, Goal::Scan(Page::DiskMap)),
    ];
    let mut goals = Vec::new();
    let mut tools = Vec::new();
    for (theme, icon, name, note, button, new, goal) in list {
        let soon = matches!(goal, Goal::Scan(page) if !page.ready());
        tools.push(Tool { theme, icon, name: name.into(), note: note.into(), button: button.into(), new, soon });
        goals.push(goal);
    }
    let line = tr("Small tools for a single job: clean, protect, and maintain in a few clicks.");
    (Tools::new(Page::Tools.theme(), Page::Tools.label(), line, tools), goals)
}

pub fn browser() -> Carousel {
    let slide = |icon, title: &str, note: &str| Slide { icon, title: title.into(), note: note.into() };
    let mut carousel = Carousel::new(
        Page::Browser.theme(),
        tr("Next"),
        tr("Start"),
        vec![
            slide(Icon::Chart, tr("See what slows your browser down"), tr("How much memory and processor each tab uses, side by side.")),
            slide(Icon::Copy, tr("Close old and duplicate tabs"), tr("Tabs you haven't looked at for a long time are put away in one click.")),
            slide(Icon::Apps, tr("All tabs in one place"), tr("Search, sort and find the one you want right away.")),
            slide(Icon::Shield, tr("You stay in control"), tr("It only makes suggestions and closes nothing without your say.")),
        ],
    );
    carousel.soon = !Page::Browser.ready();
    carousel
}

/// My Activity without its numbers.
pub fn activity() -> Activity {
    let mut a = Activity::new(Page::Activity.theme(), Page::Activity.label(), "");
    a.names = [tr("Time Saved"), tr("Cleaned Space"), tr("Malware Scans"), tr("Space Freed in the Cloud")].map(Into::into);
    a.words = [tr("this month"), tr("files checked"), ""].map(Into::into);
    a.units = [tr("h"), tr("min")].map(Into::into);
    a
}
