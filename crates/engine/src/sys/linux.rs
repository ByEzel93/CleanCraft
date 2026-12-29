//! What Linux says about folders and disks.
use super::Disk;
pub use super::unix::real;
pub(crate) use super::unix::{ahead, end, identity, is_marked_to_run, keep_apart, may_change, room, taste, touched, user, without_window};
use crate::walk::{Entry, Kind};
use std::ffi::{CStr, CString, OsStr};
use std::fs::Metadata;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Every desktop has settings of its own, and nothing here needs them.
pub(crate) const LOGIN_SETTINGS: &str = "";

/// Whether the system says which files are open. They are listed in `/proc`.
pub(crate) const TELLS_WHAT_IS_OPEN: bool = true;

/// Whether another folder is shown at this place, maybe one of the same disk (`mount --bind`): what goes here goes there.
fn is_top(folder: &Path) -> bool {
    let Ok(text) = CString::new(folder.as_os_str().as_bytes()) else { return true };
    // SAFETY: `statx` is plain integers, for which zero is valid.
    let mut about: libc::statx = unsafe { std::mem::zeroed() };
    let marks = libc::AT_SYMLINK_NOFOLLOW | libc::AT_NO_AUTOMOUNT;
    // SAFETY: `text` is a NUL-terminated string and `about` a writable `statx`; both outlive the call.
    let answered = unsafe { libc::statx(libc::AT_FDCWD, text.as_ptr(), marks, 0, &raw mut about) } == 0;
    // Kernels before 5.8 don't say it.
    let mark = libc::STATX_ATTR_MOUNT_ROOT as u64;
    answered && about.stx_attributes_mask & about.stx_attributes & mark != 0
}

/// Calls `visit` for each direct child. Never follows a symlink at `path`. Returns how many entries were unreadable.
pub fn list_dir(path: &Path, mut visit: impl FnMut(Entry<'_>)) -> io::Result<u64> {
    let own = path.symlink_metadata()?;
    if !own.is_dir() {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    let mut unreadable = 0;
    for entry in std::fs::read_dir(path)? {
        // It never follows a link.
        let Ok((entry, meta)) = entry.and_then(|e| e.metadata().map(|m| (e, m))) else {
            unreadable += 1;
            continue;
        };
        let kind = match meta.file_type() {
            t if t.is_symlink() => Kind::Symlink,
            t if t.is_dir() => Kind::Dir,
            t if t.is_file() => Kind::File,
            _ => Kind::Other,
        };
        visit(Entry {
            name: &entry.file_name(),
            kind,
            dev: meta.dev(),
            ino: meta.ino(),
            modified: meta.mtime(),
            links: if kind == Kind::Dir { 1 } else { u32::try_from(meta.nlink()).unwrap_or(u32::MAX) },
            allocated: meta.blocks() * 512,
            len: if kind == Kind::Dir { 0 } else { meta.len() },
            is_mount: kind == Kind::Dir && (meta.dev() != own.dev() || is_top(&entry.path())),
            clone: 0,
            held: false,
            online_only: false,
            runs: meta.mode() & 0o111 != 0,
        });
    }
    Ok(unreadable)
}

pub(crate) fn disk_of(path: &Path) -> Option<Disk> {
    let text = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: `statvfs` is plain integers, for which zero is valid.
    let mut disk: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `text` is a NUL-terminated string and `disk` a writable `statvfs`; both outlive the call.
    let answered = unsafe { libc::statvfs(text.as_ptr(), &raw mut disk) } == 0;
    let bytes = |blocks: u64| blocks * disk.f_frsize;
    answered.then(|| Disk { whole: bytes(disk.f_blocks), free: bytes(disk.f_bavail), local: !is_remote(path) })
}

/// A line of `/proc/self/mounts`: what is mounted, where, its kind, and whether it can be written to.
struct Mount {
    device: String,
    place: PathBuf,
    kind: String,
    writable: bool,
}

/// Spaces and the like are written as `\040`.
fn unescaped(text: &str) -> PathBuf {
    let mut out = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((first, tail)) = rest.split_first() {
        let code = tail.get(..3).and_then(|d| std::str::from_utf8(d).ok()).and_then(|d| u8::from_str_radix(d, 8).ok());
        match code.filter(|_| *first == b'\\') {
            Some(byte) => {
                out.push(byte);
                rest = tail.get(3..).unwrap_or_default();
            }
            None => {
                out.push(*first);
                rest = tail;
            }
        }
    }
    PathBuf::from(std::ffi::OsString::from_vec(out))
}

fn mounts(text: &str) -> Vec<Mount> {
    let read = |line: &str| {
        let mut parts = line.split(' ');
        let (device, place, kind, options) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        Some(Mount { device: device.to_owned(), place: unescaped(place), kind: kind.to_owned(), writable: options.split(',').any(|o| o == "rw") })
    };
    text.lines().filter_map(read).collect()
}

fn mounted() -> Vec<Mount> {
    mounts(&std::fs::read_to_string("/proc/self/mounts").unwrap_or_default())
}

/// Whether another folder is shown here or further down.
pub(crate) fn leads_elsewhere(path: &Path) -> bool {
    mounted().iter().any(|m| m.place.starts_with(path))
}

fn is_remote(path: &Path) -> bool {
    const REMOTE: [&str; 9] = ["nfs", "nfs4", "cifs", "smb3", "smbfs", "9p", "ceph", "fuse.sshfs", "fuse.rclone"];
    let all = mounted();
    // The last one at a place covers those before it.
    let on = all.iter().filter(|m| path.starts_with(&m.place)).max_by_key(|m| m.place.components().count());
    on.is_some_and(|m| REMOTE.contains(&m.kind.as_str()))
}

fn others(all: &[Mount]) -> Vec<PathBuf> {
    let shown = |m: &&Mount| m.writable && m.device.starts_with("/dev/") && ["/media", "/run/media", "/mnt"].iter().any(|top| m.place.starts_with(top));
    let mut found: Vec<PathBuf> = all.iter().filter(shown).map(|m| m.place.clone()).collect();
    found.sort();
    found.dedup();
    found
}

/// The connected disk that a path is on.
pub(crate) fn other_disk(path: &Path) -> Option<PathBuf> {
    // One may be mounted inside another.
    other_disks().into_iter().filter(|disk| path.starts_with(disk)).max_by_key(|disk| disk.components().count())
}

fn top_of(all: &[Mount], home: &Path) -> PathBuf {
    let holds = |m: &&Mount| home.starts_with(&m.place) && m.place != home;
    all.iter().filter(holds).map(|m| m.place.clone()).max_by_key(|top| top.components().count()).unwrap_or_else(|| "/".into())
}

/// Where the disk with the home folder starts. Many systems give `/home` one of its own, and a map never leaves its disk.
pub fn main_disk(home: &Path) -> PathBuf {
    top_of(&mounted(), home)
}

/// Disks go by where they are here, not by a name.
pub fn main_disk_name() -> Option<String> {
    None
}

/// The connected disks that can be written to and that file managers show, without the one Linux runs from.
pub(crate) fn other_disks() -> Vec<PathBuf> {
    others(&mounted())
}

pub(crate) fn is_ours(meta: &Metadata) -> bool {
    meta.uid() == user()
}

/// Every process with its name.
pub(crate) fn processes() -> Vec<(u32, String)> {
    let process = |entry: std::fs::DirEntry| {
        let number = entry.file_name().to_str()?.parse().ok()?;
        Some((number, std::fs::read_to_string(entry.path().join("comm")).ok()?.trim().to_owned()))
    };
    std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(process).collect()
}

/// The file a process runs. What it calls itself may be anything.
pub(crate) fn program_of(process: u32) -> Option<PathBuf> {
    Path::new("/proc").join(process.to_string()).join("exe").read_link().ok()
}

/// The version of the kernel, like `6.17.0`.
pub(crate) fn version() -> String {
    let text = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    text.split('-').next().unwrap_or_default().trim().to_owned()
}

/// Programs have waited for memory for a tenth of the last ten seconds.
pub(crate) fn memory_is_short() -> bool {
    let text = std::fs::read_to_string("/proc/pressure/memory").unwrap_or_default();
    let share = text.lines().find_map(|l| l.strip_prefix("some avg10=")?.split(' ').next()?.parse::<f32>().ok());
    share.is_some_and(|percent| percent >= 10.0)
}

/// Not asked so far.
pub(crate) fn is_hot() -> bool {
    false
}

/// Not asked so far.
pub(crate) fn is_saving() -> bool {
    false
}

/// Only an administrator can lock a file here, and then moving it fails.
pub(crate) fn is_locked(_: &Metadata) -> bool {
    false
}

/// Linux counts its spare room as free.
pub(crate) fn purgeable(_: &Path) -> u64 {
    0
}

/// What the system wrote down at a file under this name. Only macOS does.
pub(crate) fn note(_: &Path, _: &CStr) -> Option<Vec<u8>> {
    None
}

/// Only apps of macOS have such names.
pub(crate) fn app_with_id(_: &str) -> Option<PathBuf> {
    None
}

/// Starts a tool that goes on by itself.
fn start(program: &str, args: &[&OsStr]) -> io::Result<()> {
    let mut child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Opens a file, a folder or an address with the program for it.
pub(crate) fn open(args: &[&OsStr]) -> io::Result<()> {
    start("xdg-open", args)
}

/// A path as an address, like `file:///home/me/a%20b`.
fn address(path: &Path) -> String {
    let mut text = String::from("file://");
    for byte in path.as_os_str().as_bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => text.push(char::from(*byte)),
            other => text.push_str(&format!("%{other:02X}")),
        }
    }
    text
}

/// Every file manager answers to these questions of freedesktop.org. False when none does.
pub(crate) fn ask_file_manager(what: &str, path: &Path) -> bool {
    let args = ["--session", "--print-reply", "--dest=org.freedesktop.FileManager1", "/org/freedesktop/FileManager1"];
    let (call, file) = (format!("org.freedesktop.FileManager1.{what}"), format!("array:string:{}", address(path)));
    crate::machine::ask("dbus-send", &[&args[..], &[&call, &file, "string:"]].concat()).is_some_and(|a| a.0)
}

/// Shows a file in the file manager, or at least its folder.
pub(crate) fn reveal(path: &Path) -> io::Result<()> {
    if ask_file_manager("ShowItems", path) { Ok(()) } else { open(&[path.parent().unwrap_or(path).as_os_str()]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only an administrator can show a folder at another place, so this only runs on GitHub's machines.
    #[test]
    fn a_folder_shown_at_another_place_stays() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let home = crate::sys::real(dir.path()).unwrap();
        let [own, there] = ["own", "cache/there"].map(|name| home.join(name));
        [&own, &there].iter().for_each(|folder| std::fs::create_dir_all(folder).unwrap());
        std::fs::write(own.join("thesis.txt"), "text").unwrap();
        let root = |args: &[&std::ffi::OsStr]| assert!(Command::new("sudo").arg("-n").args(args).status().unwrap().success());
        root(&["mount".as_ref(), "--bind".as_ref(), own.as_os_str(), there.as_os_str()]);
        let mut tops = Vec::new();
        list_dir(&home.join("cache"), |e| tops.push(e.is_mount)).unwrap();
        let held = crate::walk::Walker::default().measure(&home).held;
        let throw = |path: &Path| crate::remove::move_to_trash(path, &home, crate::remove::FileId::of(path).unwrap());
        let answers = [throw(&home.join("cache")), throw(&there)];
        root(&["umount".as_ref(), there.as_os_str()]);
        assert_eq!((tops, held), (vec![true], 1));
        assert_eq!(answers, [Err(crate::remove::RemoveError::NotAllowed), Err(crate::remove::RemoveError::NotAllowed)]);
        assert!(own.join("thesis.txt").exists() && !leads_elsewhere(&home));
    }

    #[test]
    fn only_disks_that_people_connect_are_listed() {
        let text = "/dev/nvme0n1p2 / ext4 rw,relatime 0 0\nproc /proc proc rw 0 0\n/dev/sda1 /media/me/My\\040Stick vfat rw,nosuid 0 0\n\
                    /dev/sr0 /media/me/CD iso9660 ro 0 0\nserver:/x /mnt/server nfs4 rw 0 0\n";
        assert_eq!(others(&mounts(text)), [PathBuf::from("/media/me/My Stick")]);
    }

    #[test]
    fn the_map_starts_where_the_disk_with_the_home_folder_does() {
        let top = |text: &str| top_of(&mounts(text), Path::new("/home/me"));
        let root = "/dev/sda2 / btrfs rw 0 0\n";
        assert_eq!(top(root), Path::new("/"));
        assert_eq!(top(&format!("{root}/dev/sda2 /home btrfs rw 0 0\n/dev/sdb1 /home/me/disk ext4 rw 0 0\n")), Path::new("/home"));
        // A home folder with a disk of its own is on the list anyway.
        assert_eq!(top(&format!("{root}/dev/mapper/me /home/me ext4 rw 0 0\n")), Path::new("/"));
    }

    #[test]
    fn a_path_becomes_an_address() {
        assert_eq!(address(Path::new("/home/me/a b,ç")), "file:///home/me/a%20b%2C%C3%A7");
    }

    #[test]
    fn processes_have_a_program() {
        let own = std::process::id();
        assert!(processes().iter().any(|(process, _)| *process == own));
        assert_eq!(program_of(own), std::env::current_exe().ok());
        assert!(version().starts_with(|c: char| c.is_ascii_digit()));
    }
}
