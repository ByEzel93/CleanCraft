//! When CleanCraft may speak up by itself, and how long it stays quiet afterwards.

const DAY: u64 = 24 * 60 * 60;

/// Less free space than this is low.
pub const LOW_DISK: u64 = 10_000_000_000;
/// A Trash as large as this is worth a word.
pub const FULL_TRASH: u64 = 5_000_000_000;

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
    /// A scan or a cleanup ended while the window was out of sight.
    Finished,
}

impl Topic {
    pub const ALL: [Self; 8] =
        [Self::Reminder, Self::Wipe, Self::LowDisk, Self::FailingDisk, Self::FullTrash, Self::ShortMemory, Self::AppInTrash, Self::Finished];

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
            Self::Finished => "finished",
        }
    }

    /// Seconds before the same is said again.
    fn quiet(self) -> u64 {
        match self {
            Self::Reminder | Self::FullTrash => 7 * DAY,
            Self::LowDisk | Self::FailingDisk | Self::ShortMemory => DAY,
            // How often this comes is set by itself.
            Self::Wipe | Self::AppInTrash | Self::Finished => 0,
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
    }
}
