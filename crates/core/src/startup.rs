//! Maintenance tasks, and how things that start by themselves are told apart.
//!
//! CleanMyMac was the measure for which tasks there are (MECHANICS.md). Thinning Time Machine's snapshots is left out:
//! they are backups, and what is gone from them can't be put back.

/// A maintenance task. Each runs one of macOS's own tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Task {
    /// Forgets the addresses of web sites that macOS remembered.
    FlushDns,
    /// Packs the index of Apple Mail anew. The mail itself isn't touched.
    SpeedUpMail,
    /// Lets macOS build the search index anew, which takes hours.
    ReindexSpotlight,
    /// Gives the person the usual rights to their home folder again.
    RepairHome,
    /// Empties the file cache macOS keeps in memory.
    FreeMemory,
    /// Asks macOS to give up the room it calls purgeable. macOS picks what goes, and backups stay.
    FreePurgeable,
    /// Throws away the small pictures Finder keeps of files, and starts what makes them anew.
    RefreshPreviews,
    /// Takes apps that are gone out of the list behind "Open With", and reads the others in again.
    TidyOpenWith,
}

/// Tasks that do some good now and then are suggested again after this many seconds.
const WEEK: i64 = 7 * 24 * 60 * 60;
/// Memory fills up again quickly, and emptying it all the time only slows the Mac down.
const HOUR: i64 = 60 * 60;
/// These two take a moment and harm nothing.
const DAY: i64 = 24 * HOUR;

impl Task {
    pub const ALL: [Self; 8] = [
        Self::FlushDns,
        Self::SpeedUpMail,
        Self::ReindexSpotlight,
        Self::RepairHome,
        Self::FreeMemory,
        Self::FreePurgeable,
        Self::RefreshPreviews,
        Self::TidyOpenWith,
    ];

    /// The name in the file that remembers when it ran.
    pub fn key(self) -> &'static str {
        match self {
            Self::FlushDns => "flush-dns",
            Self::SpeedUpMail => "speed-up-mail",
            Self::ReindexSpotlight => "reindex-spotlight",
            Self::RepairHome => "repair-home",
            Self::FreeMemory => "free-memory",
            Self::FreePurgeable => "free-purgeable",
            Self::RefreshPreviews => "refresh-previews",
            Self::TidyOpenWith => "tidy-open-with",
        }
    }

    /// Whether macOS asks for an administrator's password.
    pub fn needs_password(self) -> bool {
        !matches!(self, Self::SpeedUpMail | Self::FreePurgeable | Self::RefreshPreviews | Self::TidyOpenWith)
    }

    /// Whether Smart Care lists it each time. The others only come up when they are due.
    pub fn is_basic(self) -> bool {
        matches!(self, Self::FlushDns | Self::FreePurgeable)
    }

    /// Whether to suggest it. Four are for when something is wrong: they gain nothing otherwise. Freeing
    /// memory only helps while it is short, which nobody can tell from here.
    pub fn is_due(self, last: Option<i64>, now: i64) -> bool {
        let pause = match self {
            Self::FlushDns | Self::FreePurgeable => DAY,
            Self::SpeedUpMail => WEEK,
            Self::FreeMemory => HOUR,
            Self::ReindexSpotlight | Self::RepairHome | Self::RefreshPreviews | Self::TidyOpenWith => return false,
        };
        last.is_none_or(|last| now - last >= pause)
    }
}

/// A smaller index of Apple Mail is fast as it is.
pub const LARGE_INDEX: u64 = 20_000_000;

/// When something in the background starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Starts {
    AtLogin,
    /// At certain times, or every so often.
    OnTime,
    /// When something asks for it.
    WhenNeeded,
}

impl Starts {
    /// From what its file says: starts at login or is kept running, and has a timetable.
    pub fn of(at_login: bool, on_time: bool) -> Self {
        match (at_login, on_time) {
            (true, _) => Self::AtLogin,
            (false, true) => Self::OnTime,
            (false, false) => Self::WhenNeeded,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_harmless_tasks_come_up_by_themselves() {
        let day = 24 * 60 * 60;
        for (task, last, due) in [
            (Task::FlushDns, None, true),
            (Task::FlushDns, Some(100 * day), true),
            (Task::FlushDns, Some(106 * day + 1), false),
            (Task::FreePurgeable, None, true),
            (Task::SpeedUpMail, Some(104 * day), false),
            (Task::SpeedUpMail, None, true),
            (Task::ReindexSpotlight, None, false),
            (Task::RepairHome, None, false),
            (Task::RefreshPreviews, None, false),
            (Task::TidyOpenWith, None, false),
            (Task::FreeMemory, Some(107 * day - 60), false),
            (Task::FreeMemory, Some(106 * day), true),
        ] {
            assert_eq!(task.is_due(last, 107 * day), due, "{task:?} {last:?}");
        }
    }

    #[test]
    fn keys_differ() {
        let keys: std::collections::HashSet<_> = Task::ALL.map(Task::key).into();
        assert_eq!(keys.len(), Task::ALL.len());
    }
}
