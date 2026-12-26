//! When CleanCraft may speak up by itself, and how long it stays quiet afterwards.

const DAY: u64 = 24 * 60 * 60;

const GB: u64 = 1_000_000_000;
/// Less free space than this is low: what a person can choose from, and what it is at first.
pub const LOW_DISK_CHOICES: [u64; 5] = [5 * GB, 10 * GB, 20 * GB, 50 * GB, 100 * GB];
pub const LOW_DISK: u64 = 10 * GB;
/// A Trash as large as this is worth a word.
pub const FULL_TRASH_CHOICES: [u64; 5] = [GB, 2 * GB, 5 * GB, 10 * GB, 20 * GB];
pub const FULL_TRASH: u64 = 5 * GB;
/// A connected device with less charge than this, in percent, needs a cable soon.
pub const LOW_BATTERY: u8 = 15;

/// Whether a connected disk is nearly full: less than a twentieth of it is free.
pub fn is_nearly_full(free: u64, whole: u64) -> bool {
    whole > 0 && free < whole / 20
}

/// Whether one app holds too much of the memory: more than a third.
pub fn is_greedy(memory: u64, all: u64) -> bool {
    all > 0 && memory > all / 3
}

/// Whether an app is worth a look when the Mac is slow: it takes half a core, or a tenth of the memory.
/// `load` is in percent of one core.
pub fn is_busy(load: f32, memory: u64, all: u64) -> bool {
    load >= 50.0 || (all > 0 && memory > all / 10)
}

/// Whether one app is what makes the whole Mac slow: it takes a core or more, and most of the processor is busy.
/// `load` is in percent of one core, `all` in percent of all of them.
pub fn is_hogging(load: f32, all: u8) -> bool {
    load >= 100.0 && all >= 60
}

/// Whether an app that isn't in front works too hard: a whole core or more.
pub fn is_restless(load: f32) -> bool {
    load >= 100.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Topic {
    /// It has been a while since the last cleanup.
    Reminder,
    /// The screen could do with a wipe.
    Wipe,
    LowDisk,
    /// The disk says about itself that it will break.
    FailingDisk,
    FullTrash,
    ShortMemory,
    /// An app was thrown away, but its files are still here.
    AppInTrash,
    /// A mouse, a keyboard or the like is about to run empty.
    DeviceBattery,
    NewDrive,
    /// There is hardly any room left on a connected disk.
    FullDrive,
    /// One app takes a large part of the memory.
    GreedyApp,
    /// An app that isn't in front keeps the processor busy.
    BusyApp,
    /// A scan or a cleanup ended while the window was out of sight.
    Finished,
}

impl Topic {
    pub const ALL: [Self; 13] = [
        Self::Reminder,
        Self::Wipe,
        Self::LowDisk,
        Self::FailingDisk,
        Self::FullTrash,
        Self::ShortMemory,
        Self::AppInTrash,
        Self::DeviceBattery,
        Self::NewDrive,
        Self::FullDrive,
        Self::GreedyApp,
        Self::BusyApp,
        Self::Finished,
    ];

    /// Its name in CleanCraft's own files.
    pub fn key(self) -> &'static str {
        match self {
            Self::Reminder => "reminder",
            Self::Wipe => "wipe",
            Self::LowDisk => "disk",
            Self::FailingDisk => "failing",
            Self::FullTrash => "trash",
            Self::ShortMemory => "memory",
            Self::AppInTrash => "app",
            Self::DeviceBattery => "device",
            Self::NewDrive => "drive",
            Self::FullDrive => "full-drive",
            Self::GreedyApp => "greedy",
            Self::BusyApp => "busy",
            Self::Finished => "finished",
        }
    }

    /// Whether it is said before anybody chose. A person knows that they connected a disk.
    pub fn speaks_at_first(self) -> bool {
        self != Self::NewDrive
    }

    /// Seconds before the same is said again.
    fn quiet(self) -> u64 {
        match self {
            Self::Reminder | Self::FullTrash | Self::FullDrive => 7 * DAY,
            Self::LowDisk | Self::FailingDisk | Self::ShortMemory | Self::DeviceBattery | Self::GreedyApp | Self::BusyApp => DAY,
            // How often this comes is set by itself.
            Self::Wipe | Self::AppInTrash | Self::NewDrive | Self::Finished => 0,
        }
    }

    /// Whether it may be said now. `last` is when it was said before, in Unix seconds.
    pub fn may_speak(self, last: Option<u64>, now: u64) -> bool {
        last.is_none_or(|last| now >= last.saturating_add(self.quiet()))
    }
}

/// Whether a cleanup is due: `days` without one, counted from the last cleanup or from the first day.
pub fn is_due(since: u64, days: u64, now: u64) -> bool {
    now >= since.saturating_add(days * DAY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_said_twice_in_a_row() {
        for topic in [Topic::Reminder, Topic::LowDisk, Topic::FailingDisk, Topic::FullTrash, Topic::ShortMemory] {
            assert!(topic.may_speak(None, 5));
            assert!(!topic.may_speak(Some(1000), 1000 + DAY - 1), "{topic:?}");
            assert!(topic.may_speak(Some(1000), 1000 + 7 * DAY), "{topic:?}");
        }
        assert!(Topic::AppInTrash.may_speak(Some(1000), 1000));
        assert!(!is_due(1000, 7, 1000 + 7 * DAY - 1) && is_due(1000, 7, 1000 + 7 * DAY));
        assert!(is_nearly_full(4, 100) && !is_nearly_full(5, 100) && !is_nearly_full(0, 0));
        assert!(is_greedy(34, 100) && !is_greedy(33, 100) && !is_greedy(1, 0));
        assert!(LOW_DISK_CHOICES.contains(&LOW_DISK) && FULL_TRASH_CHOICES.contains(&FULL_TRASH));
    }
}
