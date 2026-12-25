//! Maintenance tasks, and how things that start by themselves are told apart.
//!
//! CleanMyMac was the measure for which tasks there are (MECHANICS.md). Two of its tasks are left out because
//! what they clear can't be put back from the Trash.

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
}

/// Tasks that do some good now and then are suggested again after this many seconds.
const WEEK: i64 = 7 * 24 * 60 * 60;

impl Task {
    pub const ALL: [Self; 4] = [Self::FlushDns, Self::SpeedUpMail, Self::ReindexSpotlight, Self::RepairHome];

    /// The name in the file that remembers when it ran.
    pub fn key(self) -> &'static str {
        match self {
            Self::FlushDns => "flush-dns",
            Self::SpeedUpMail => "speed-up-mail",
            Self::ReindexSpotlight => "reindex-spotlight",
            Self::RepairHome => "repair-home",
        }
    }

    /// Whether macOS asks for an administrator's password.
    pub fn needs_password(self) -> bool {
        self != Self::SpeedUpMail
    }

    /// Whether to suggest it. The other two are for when something is wrong: they take long and gain nothing otherwise.
    pub fn is_due(self, last: Option<i64>, now: i64) -> bool {
        matches!(self, Self::FlushDns | Self::SpeedUpMail) && last.is_none_or(|last| now - last >= WEEK)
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
    fn only_harmless_tasks_come_up_every_week() {
        let day = 24 * 60 * 60;
        for (task, last, due) in [
            (Task::FlushDns, None, true),
            (Task::FlushDns, Some(100 * day), true),
            (Task::FlushDns, Some(104 * day), false),
            (Task::SpeedUpMail, None, true),
            (Task::ReindexSpotlight, None, false),
            (Task::RepairHome, None, false),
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
