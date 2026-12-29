//! What every system can do, but each in its own way. The rest of the engine asks here and needn't know where it runs.
#[cfg_attr(target_os = "macos", path = "sys/mac.rs")]
#[cfg_attr(target_os = "linux", path = "sys/linux.rs")]
#[cfg_attr(windows, path = "sys/windows.rs")]
mod own;

pub use own::list_dir;
pub use own::main_disk;
pub use own::main_disk_name;
pub use own::real;
#[cfg(target_os = "macos")]
pub(crate) use own::with_cloud;
pub(crate) use own::{
    LOGIN_SETTINGS, TELLS_WHAT_IS_OPEN, ahead, app_with_id, disk_of, end, identity, is_hot, is_locked, is_marked_to_run, is_saving, keep_apart, may_change,
    memory_is_short, note, open, other_disk, other_disks, program_of, purgeable, reveal, room, taste, touched, user, version, without_window,
};
#[cfg(windows)]
pub(crate) use own::{Stay, known_folder, launch, parents, processes, target_of, wide};
#[cfg(target_os = "linux")]
pub(crate) use own::{ask_file_manager, is_ours, leads_elsewhere, processes};
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Opens a file with the program for it.
pub fn open_file(path: &Path) -> std::io::Result<()> {
    open(&[path.as_os_str()])
}

/// Year, month from 1 and day of a moment, as the calendar on the wall has it.
pub fn day_of(time: i64) -> (i64, i64, i64) {
    cleancraft_core::notes::day_at((time + ahead(time)).div_euclid(86_400))
}

/// Hour and minute of a moment on the clock on the wall.
pub fn clock_of(time: i64) -> (i64, i64) {
    let minutes = (time + ahead(time)).rem_euclid(86_400) / 60;
    (minutes / 60, minutes % 60)
}

/// Where CleanCraft keeps its settings and lists.
pub fn own_folder(home: &Path) -> PathBuf {
    let place = if cfg!(target_os = "macos") {
        "Library/Application Support"
    } else if cfg!(windows) {
        "AppData/Local"
    } else {
        ".local/share"
    };
    home.join(place).join("CleanCraft")
}

/// The disk that something lies on, in bytes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Disk {
    pub whole: u64,
    /// What this person may still fill, without what the system could give up.
    pub free: u64,
    /// Connected to this computer, not reached over the network.
    pub local: bool,
}

impl Disk {
    /// With everything that shares its room.
    pub fn used(&self) -> u64 {
        self.whole.saturating_sub(self.free)
    }
}

pub(crate) fn is_local_disk(path: &Path) -> bool {
    disk_of(path).is_some_and(|disk| disk.local)
}

/// In Unix seconds, also before 1970.
fn seconds(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(since) => i64::try_from(since.as_secs()).unwrap_or(i64::MAX),
        Err(before) => -i64::try_from(before.duration().as_secs_f64().ceil() as u64).unwrap_or(i64::MAX),
    }
}

/// When it was written last.
pub(crate) fn changed(meta: &Metadata) -> i64 {
    meta.modified().map_or(0, seconds)
}

/// When it was made. Not every disk notes that.
pub(crate) fn made(meta: &Metadata) -> Option<i64> {
    meta.created().ok().map(seconds)
}

/// When it was read last, where the system keeps count.
pub(crate) fn read(meta: &Metadata) -> i64 {
    meta.accessed().map_or(0, seconds)
}

#[cfg(unix)]
mod unix;

/// The way from `folder` to something in it, with `/` between the names on every system, as rules and git write it.
pub(crate) fn inside(folder: &Path, path: &Path) -> Option<String> {
    let names: Option<Vec<&str>> = path.strip_prefix(folder).ok()?.iter().map(|name| name.to_str()).collect();
    Some(names?.join("/"))
}

/// The same for tests, which know that it is in there.
#[cfg(test)]
pub(crate) fn below(folder: &Path, path: &Path) -> String {
    inside(folder, path).unwrap_or_else(|| panic!("{} isn't in {}", path.display(), folder.display()))
}

/// Gives a file or a folder other dates, for tests. Windows wants to know that they are to be written.
#[cfg(test)]
pub(crate) fn date(path: &Path, times: std::fs::FileTimes) {
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES};
        std::fs::File::options().access_mode(FILE_WRITE_ATTRIBUTES).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(path)
    };
    #[cfg(not(windows))]
    let file = std::fs::File::open(path);
    file.and_then(|file| file.set_times(times)).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

/// Makes a link at `at` that leads to `to`, for tests.
#[cfg(all(test, unix))]
pub(crate) fn link(to: impl AsRef<Path>, at: impl AsRef<Path>) -> std::io::Result<()> {
    std::os::unix::fs::symlink(to, at)
}

/// Makes a link at `at` that leads to `to`, for tests. Windows has two kinds.
#[cfg(all(test, windows))]
pub(crate) fn link(to: impl AsRef<Path>, at: impl AsRef<Path>) -> std::io::Result<()> {
    let is_folder = at.as_ref().parent().is_some_and(|folder| folder.join(&to).is_dir());
    if is_folder { std::os::windows::fs::symlink_dir(to, at) } else { std::os::windows::fs::symlink_file(to, at) }
}
