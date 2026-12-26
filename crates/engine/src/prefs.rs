//! What a person set. One line each: a name and a value, parted by a tab, in `settings.tsv` in CleanCraft's own folder.
//! Only what differs from the start is written down.
use crate::threats::Look;
use cleancraft_core::Category;
use cleancraft_core::alerts::{FULL_TRASH, FULL_TRASH_CHOICES, LOW_DISK, LOW_DISK_CHOICES, Topic};
use cleancraft_core::protection::Depth;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The cards of Smart Care that can be left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Care {
    Cleanup,
    Protection,
    Performance,
    Applications,
    Clutter,
}

impl Care {
    pub const ALL: [Self; 5] = [Self::Cleanup, Self::Protection, Self::Performance, Self::Applications, Self::Clutter];

    fn key(self) -> &'static str {
        match self {
            Self::Cleanup => "cleanup",
            Self::Protection => "protection",
            Self::Performance => "performance",
            Self::Applications => "applications",
            Self::Clutter => "clutter",
        }
    }
}

/// Whether the pages move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Motion {
    /// As macOS is set.
    #[default]
    System,
    On,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    System,
    English,
    Turkish,
}

impl Language {
    /// Its code, or `None` for the one macOS uses.
    pub fn code(self) -> Option<&'static str> {
        match self {
            Self::System => None,
            Self::English => Some("en"),
            Self::Turkish => Some("tr"),
        }
    }
}

/// How often to remember a cleanup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Remind {
    Never,
    ThreeDays,
    #[default]
    Weekly,
    Fortnightly,
    Monthly,
}

impl Remind {
    pub(crate) fn days(self) -> Option<u64> {
        match self {
            Self::Never => None,
            Self::ThreeDays => Some(3),
            Self::Weekly => Some(7),
            Self::Fortnightly => Some(14),
            Self::Monthly => Some(30),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::ThreeDays => "three-days",
            Self::Weekly => "weekly",
            Self::Fortnightly => "fortnightly",
            Self::Monthly => "monthly",
        }
    }

    fn of(key: &str) -> Self {
        [Self::ThreeDays, Self::Weekly, Self::Fortnightly, Self::Monthly].into_iter().find(|r| r.key() == key).unwrap_or(Self::Never)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prefs {
    /// Kinds of files that Cleanup doesn't look for.
    pub skip: BTreeSet<Category>,
    /// Cards that Smart Care leaves out.
    pub leave: BTreeSet<Care>,
    pub look: Look,
    pub motion: Motion,
    pub language: Language,
    pub sounds: bool,
    /// CleanCraft has a menu in the menu bar and stays there when its window is closed.
    pub menu: bool,
    pub remind: Remind,
    /// How often to remember wiping the screen.
    pub wipe: Remind,
    /// The tools at the top of their page, by the names CleanCraft gives them.
    pub stars: BTreeSet<String>,
    /// What CleanCraft doesn't speak up about.
    pub quiet: BTreeSet<Topic>,
    /// New files are looked at as they come in.
    pub live: bool,
    /// Once a day a quick look for threats, without a window.
    pub patrol: bool,
    /// Less free space than this is worth a word, and a Trash larger than that.
    pub low_disk: u64,
    pub full_trash: u64,
    /// The icon stays in the Dock while there is no window.
    pub dock: bool,
    /// The menu in the menu bar offers what would do the Mac good, and lists connected disks and devices.
    pub hints: bool,
    pub drives: bool,
    /// Asks once a day whether there is a newer CleanCraft.
    pub renew: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            skip: BTreeSet::new(),
            leave: BTreeSet::new(),
            look: Look { mail: true, archives: true, images: true, clouds: true, ..Look::default() },
            motion: Motion::default(),
            language: Language::default(),
            sounds: true,
            menu: true,
            remind: Remind::default(),
            wipe: Remind::Never,
            stars: BTreeSet::new(),
            quiet: Topic::ALL.into_iter().filter(|t| !t.speaks_at_first()).collect(),
            live: true,
            patrol: true,
            low_disk: LOW_DISK,
            full_trash: FULL_TRASH,
            dock: true,
            hints: true,
            drives: true,
            renew: true,
        }
    }
}

fn file(home: &Path) -> PathBuf {
    home.join("Library/Application Support/CleanCraft/settings.tsv")
}

impl Prefs {
    /// The same settings for a scan that does one of Smart Care's cards, whether Smart Care itself shows it or not.
    pub fn only(&self, care: Care) -> Self {
        Self { leave: Care::ALL.into_iter().filter(|c| *c != care).collect(), ..self.clone() }
    }

    /// Lines that can't be read are skipped.
    pub fn load(home: &Path) -> Self {
        let mut prefs = Self::default();
        for (name, value) in fs::read_to_string(file(home)).unwrap_or_default().lines().filter_map(|l| l.split_once('\t')) {
            let on = value == "on";
            let topic = || Topic::ALL.into_iter().find(|t| t.key() == value);
            // Only sizes that can be chosen.
            let size = |choices: [u64; 5], first| value.parse().ok().filter(|v| choices.contains(v)).unwrap_or(first);
            match name {
                "skip" => prefs.skip.extend(Category::ALL.into_iter().find(|c| c.key() == value)),
                "leave" => prefs.leave.extend(Care::ALL.into_iter().find(|c| c.key() == value)),
                "deep" => prefs.look.depth = if on { Depth::Deep } else { Depth::Quick },
                "archives" => prefs.look.archives = on,
                "images" => prefs.look.images = on,
                "mail" => prefs.look.mail = on,
                "disks" => prefs.look.disks = on,
                "motion" => prefs.motion = if on { Motion::On } else { Motion::Off },
                "sounds" => prefs.sounds = on,
                "menu" => prefs.menu = on,
                "live" => prefs.live = on,
                "clouds" => prefs.look.clouds = on,
                "patrol" => prefs.patrol = on,
                "dock" => prefs.dock = on,
                "hints" => prefs.hints = on,
                "drives" => prefs.drives = on,
                "renew" => prefs.renew = on,
                "low-disk" => prefs.low_disk = size(LOW_DISK_CHOICES, LOW_DISK),
                "full-trash" => prefs.full_trash = size(FULL_TRASH_CHOICES, FULL_TRASH),
                "quiet" => prefs.quiet.extend(topic()),
                "say" => prefs.quiet.retain(|t| topic() != Some(*t)),
                "remind" => prefs.remind = Remind::of(value),
                "wipe" => prefs.wipe = Remind::of(value),
                "star" => {
                    prefs.stars.insert(value.to_owned());
                }
                "language" => prefs.language = if value == "tr" { Language::Turkish } else { Language::English },
                _ => {}
            }
        }
        prefs
    }

    pub fn save(&self, home: &Path) -> io::Result<()> {
        let start = Self::default();
        let mut lines: Vec<(&str, &str)> = self.skip.iter().map(|c| ("skip", c.key())).chain(self.leave.iter().map(|c| ("leave", c.key()))).collect();
        let flags = [
            ("archives", self.look.archives, start.look.archives),
            ("images", self.look.images, start.look.images),
            ("mail", self.look.mail, start.look.mail),
            ("disks", self.look.disks, start.look.disks),
            ("clouds", self.look.clouds, start.look.clouds),
            ("sounds", self.sounds, start.sounds),
            ("menu", self.menu, start.menu),
            ("live", self.live, start.live),
            ("patrol", self.patrol, start.patrol),
            ("dock", self.dock, start.dock),
            ("hints", self.hints, start.hints),
            ("drives", self.drives, start.drives),
            ("renew", self.renew, start.renew),
        ];
        lines.extend(flags.into_iter().filter(|(_, now, first)| now != first).map(|(name, now, _)| (name, if now { "on" } else { "off" })));
        match self.look.depth {
            Depth::Balanced => {}
            Depth::Deep => lines.push(("deep", "on")),
            Depth::Quick => lines.push(("deep", "off")),
        }
        match self.motion {
            Motion::System => {}
            Motion::On => lines.push(("motion", "on")),
            Motion::Off => lines.push(("motion", "off")),
        }
        lines.extend(self.quiet.difference(&start.quiet).map(|t| ("quiet", t.key())));
        lines.extend(start.quiet.difference(&self.quiet).map(|t| ("say", t.key())));
        let sizes = [("low-disk", self.low_disk, start.low_disk), ("full-trash", self.full_trash, start.full_trash)];
        let sizes: Vec<_> = sizes.into_iter().filter(|(_, now, first)| now != first).map(|(name, now, _)| (name, now.to_string())).collect();
        lines.extend(sizes.iter().map(|(name, now)| (*name, now.as_str())));
        let reminders = [("remind", self.remind, start.remind), ("wipe", self.wipe, start.wipe)];
        lines.extend(reminders.into_iter().filter(|(_, now, first)| now != first).map(|(name, now, _)| (name, now.key())));
        lines.extend(self.stars.iter().map(|s| ("star", s.as_str())));
        lines.extend(self.language.code().map(|code| ("language", code)));
        let text: String = lines.iter().map(|(name, value)| format!("{name}\t{value}\n")).collect();
        crate::history::replace(&file(home), &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_kept() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(Prefs::load(home.path()), Prefs::default());
        let prefs = Prefs {
            renew: false,
            skip: [Category::Logs, Category::Xcode].into(),
            leave: [Care::Clutter].into(),
            look: Look { depth: Depth::Quick, mail: false, disks: false, archives: false, images: true, clouds: false },
            motion: Motion::Off,
            language: Language::Turkish,
            sounds: false,
            menu: false,
            remind: Remind::ThreeDays,
            wipe: Remind::Fortnightly,
            stars: ["wipe".to_owned(), "browser".to_owned()].into(),
            quiet: [Topic::LowDisk, Topic::Finished].into(),
            live: false,
            patrol: false,
            low_disk: 50_000_000_000,
            full_trash: 1_000_000_000,
            dock: false,
            hints: false,
            drives: false,
        };
        prefs.save(home.path()).unwrap();
        assert_eq!(Prefs::load(home.path()), prefs);
        // `quiet` above leaves this one out, so it is said although it isn't at first.
        assert!(Prefs::default().quiet.contains(&Topic::NewDrive));
        fs::write(file(home.path()), "low-disk\t7\nfull-trash\tmuch\n").unwrap();
        assert_eq!(Prefs::load(home.path()), Prefs::default());
        Prefs::default().save(home.path()).unwrap();
        assert_eq!((fs::read_to_string(file(home.path())).unwrap(), Prefs::load(home.path())), (String::new(), Prefs::default()));
    }
}
