//! Looks into archives and disk images. What is in an archive is never written to the disk: it is read as a stream.
use crate::machine::{ask, ask_all, ask_long};
use crate::progress::Progress;
use cleancraft_core::protection::{LARGEST, SMALLEST, can_run, is_script};
use std::ffi::OsString;
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// No archive may hold up the scan: this much is read of it, and this long.
const MOST: u64 = 6_000_000_000;
const SECONDS: u64 = 60;

/// How `tar` begins each file in a stream.
const HEAD: usize = 512;

/// A number in the head of a file: octal digits, or, when that isn't enough, plain bytes after a mark.
fn number(field: &[u8]) -> Option<u64> {
    if field.first().is_some_and(|b| b & 0x80 != 0) {
        return Some(field.iter().skip(1).fold(0u64, |sum, b| sum.wrapping_shl(8) | u64::from(*b)));
    }
    let mut digits = field.iter().filter(|b| b.is_ascii_digit());
    digits.try_fold(0u64, |sum, b| sum.checked_mul(8)?.checked_add(u64::from(b - b'0')))
}

fn skip(from: &mut impl Read, bytes: u64) -> io::Result<()> {
    let passed = io::copy(&mut from.take(bytes), &mut io::sink())?;
    if passed == bytes { Ok(()) } else { Err(io::ErrorKind::UnexpectedEof.into()) }
}

/// Reads a `tar` stream and hands over everything in it that can run, until `see` has an answer.
fn each_program<T>(mut from: impl Read, goes_on: impl Fn() -> bool, mut see: impl FnMut(&[u8]) -> Option<T>) -> io::Result<Option<T>> {
    let mut long_name: Option<Vec<u8>> = None;
    let mut read = 0;
    loop {
        let mut head = [0; HEAD];
        from.read_exact(&mut head)?;
        if head.iter().all(|b| *b == 0) {
            return Ok(None);
        }
        let size = head.get(124..136).and_then(number).ok_or(io::ErrorKind::InvalidData)?;
        read += size;
        if !goes_on() || read > MOST {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let filling = size.next_multiple_of(HEAD as u64) - size;
        let kind = head.get(156).copied().unwrap_or_default();
        if kind == b'L' && size < 10_000 {
            let mut name = Vec::new();
            (&mut from).take(size).read_to_end(&mut name)?;
            skip(&mut from, filling)?;
            long_name = Some(name);
            continue;
        }
        let name = long_name.take().unwrap_or_else(|| head.iter().take(100).copied().collect());
        let is_file = matches!(kind, 0 | b'0') && (SMALLEST..=LARGEST).contains(&size);
        if !is_file {
            skip(&mut from, size + filling)?;
            continue;
        }
        let name = String::from_utf8_lossy(&name).trim_end_matches('\0').to_owned();
        let mut file = Vec::new();
        (&mut from).take(8).read_to_end(&mut file)?;
        let script = Path::new(&name).extension().and_then(|e| e.to_str()).is_some_and(is_script);
        if !script && !can_run(&file) {
            skip(&mut from, size + filling - file.len() as u64)?;
            continue;
        }
        (&mut from).take(size - file.len() as u64).read_to_end(&mut file)?;
        skip(&mut from, filling)?;
        if let Some(found) = see(&file) {
            return Ok(Some(found));
        }
    }
}

/// Whether a zip file wants a password.
fn is_locked(file: &Path) -> bool {
    let mut head = [0; 8];
    let read = std::fs::File::open(file).and_then(|mut f| f.read_exact(&mut head));
    read.is_ok() && matches!(head, [b'P', b'K', 3, 4, _, _, flags, _] if flags & 1 == 1)
}

/// The first answer `see` has about something in an archive. An error when the search was stopped; what can't be
/// opened, like an archive with a password, has nothing to see.
pub(crate) fn in_archive<T>(file: &Path, progress: &Progress, see: impl FnMut(&[u8]) -> Option<T>) -> Result<Option<T>, ()> {
    if is_locked(file) {
        return Ok(None);
    }
    // macOS's own tool reads all kinds of archives, and can hand each of them on as a `tar` stream.
    let mut archive = OsString::from("@");
    archive.push(file);
    let mut tool = Command::new("/usr/bin/tar");
    tool.args(["-cf", "-", "--format", "gnutar"]).arg(archive).env("LC_ALL", "en_US.UTF-8");
    tool.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let alone = || {
        let limit = libc::rlimit { rlim_cur: SECONDS, rlim_max: SECONDS };
        // SAFETY: both calls are allowed between fork and exec and touch only the new process. Away from the terminal
        // it can't ask for a password there, and macOS ends it when it works for too long.
        unsafe {
            libc::setsid();
            libc::setrlimit(libc::RLIMIT_CPU, &raw const limit);
        }
        Ok(())
    };
    // SAFETY: `alone` neither allocates nor takes a lock.
    unsafe { tool.pre_exec(alone) };
    let mut tool = tool.spawn().map_err(drop)?;
    let stream = tool.stdout.take().ok_or(())?;
    let found = each_program(io::BufReader::with_capacity(1 << 16, stream), || !progress.is_stopped(), see);
    // It may be finished already.
    let _ = tool.kill();
    let _ = tool.wait();
    if progress.is_stopped() { Err(()) } else { Ok(found.unwrap_or_default()) }
}

/// Where an image is open already, because somebody looks into it.
fn places_of(file: &Path) -> Vec<PathBuf> {
    let list = ask("/usr/bin/hdiutil", &["info", "-plist"]).and_then(|(_, text)| plist::Value::from_reader(io::Cursor::new(text)).ok());
    let places = |image: &plist::Value| {
        let image = image.as_dictionary()?;
        if Path::new(image.get("image-path")?.as_string()?).canonicalize().ok()? != file.canonicalize().ok()? {
            return None;
        }
        let parts = image.get("system-entities")?.as_array()?;
        Some(parts.iter().filter_map(|p| p.as_dictionary()?.get("mount-point")?.as_string().map(PathBuf::from)).collect())
    };
    let images = list.as_ref().and_then(|l| l.as_dictionary()?.get("images")?.as_array());
    images.and_then(|all| all.iter().find_map(places)).unwrap_or_default()
}

/// The first answer `see` has about a folder of a disk image. It is opened where nobody sees it, can't be changed,
/// and is closed again.
pub(crate) fn in_image<T>(file: &Path, progress: &Progress, see: impl Fn(&Path) -> Option<T>) -> Result<Option<T>, ()> {
    const TOOL: &str = "/usr/bin/hdiutil";
    let path = file.to_str().ok_or(())?;
    let open = places_of(file);
    if !open.is_empty() {
        return Ok(open.iter().find_map(|place| see(place)));
    }
    // Otherwise macOS would ask the person for the password.
    if !ask_all(TOOL, &["isencrypted", path]).is_some_and(|(well, text)| well && text.contains("NO")) {
        return Ok(None);
    }
    let folder = tempfile::Builder::new().prefix("CleanCraft-").tempdir().map_err(drop)?;
    let root = folder.path().canonicalize().map_err(drop)?;
    let options = ["attach", "-quiet", "-nobrowse", "-readonly", "-noautoopen", "-noverify", "-mountroot", root.to_str().ok_or(())?, path];
    let well = ask_long(TOOL, &options, Duration::from_secs(SECONDS), progress).is_some_and(|a| a.0);
    let places: Vec<PathBuf> = std::fs::read_dir(&root).map_err(drop)?.flatten().map(|e| e.path()).collect();
    let found = if well { places.iter().find_map(|place| see(place)) } else { None };
    for place in places.iter().filter_map(|p| p.to_str()) {
        // One place closes the whole image, so the others may be gone already.
        if Path::new(place).exists() && !ask(TOOL, &["detach", "-quiet", place]).is_some_and(|a| a.0) {
            let _ = ask(TOOL, &["detach", "-quiet", "-force", place]);
        }
    }
    if std::fs::read_dir(&root).is_ok_and(|mut left| left.next().is_some()) {
        // Still open: the folder has to stay.
        let _ = folder.keep();
    }
    if progress.is_stopped() { Err(()) } else { Ok(found) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const LONG: &str = "a-name-that-is-much-longer-than-the-hundred-letters-that-the-head-of-a-file-in-such-a-stream-has-room-for-so-it-comes-first.py";

    fn made(folder: &Path) {
        fs::create_dir(folder.join("in")).unwrap();
        for (name, text) in [("run", "#!/bin/sh\necho hello there\n"), (LONG, "print('no mark in front')\n"), ("letter.txt", "nothing that could run\n")] {
            fs::write(folder.join("in").join(name), text).unwrap();
        }
        fs::write(folder.join("in/big"), [&b"#!"[..], &vec![b'x'; 70_000]].concat()).unwrap();
    }

    fn run(folder: &Path, program: &str, args: &[&str]) {
        assert!(Command::new(program).args(args).current_dir(folder).stdout(Stdio::null()).status().unwrap().success(), "{args:?}");
    }

    fn sizes(file: &Path) -> Vec<usize> {
        let mut seen = Vec::new();
        let end: Option<()> = in_archive(file, &Progress::default(), |bytes| {
            seen.push(bytes.len());
            None
        })
        .unwrap();
        assert!(end.is_none());
        seen.sort_unstable();
        seen
    }

    #[test]
    fn sees_what_can_run_in_an_archive() {
        let t = tempfile::tempdir().unwrap();
        made(t.path());
        run(t.path(), "/usr/bin/zip", &["-qr", "a.zip", "in"]);
        run(t.path(), "/usr/bin/zip", &["-qr", "-P", "secret", "locked.zip", "in"]);
        for (name, how) in [("b.tgz", "-czf"), ("c.tar.xz", "-cJf"), ("d.tar", "-cf")] {
            run(t.path(), "/usr/bin/tar", &[how, name, "in"]);
        }
        for name in ["a.zip", "b.tgz", "c.tar.xz", "d.tar"] {
            assert_eq!(sizes(&t.path().join(name)), [26, 27, 70_002], "{name}");
        }
        fs::write(t.path().join("none.zip"), "not an archive at all").unwrap();
        assert!(sizes(&t.path().join("locked.zip")).is_empty() && sizes(&t.path().join("none.zip")).is_empty());
        // The first answer ends it.
        let mut looks = 0;
        let found = in_archive(&t.path().join("a.zip"), &Progress::default(), |_| {
            looks += 1;
            Some(looks)
        });
        assert_eq!((found, looks), (Ok(Some(1)), 1));
    }

    #[test]
    fn a_large_size_is_read_as_well() {
        assert_eq!(number(b"00000000021\0"), Some(17));
        assert_eq!(number(&[0x80, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 1]), Some((2 << 32) + 1));
    }

    #[test]
    fn looks_into_an_image_and_closes_it() {
        let t = tempfile::tempdir().unwrap();
        made(t.path());
        run(t.path(), "/usr/bin/hdiutil", &["create", "-quiet", "-fs", "HFS+", "-volname", "Made up", "-srcfolder", "in", "a.dmg"]);
        let image = t.path().join("a.dmg");
        let found = in_image(&image, &Progress::default(), |place| place.join("run").is_file().then(|| place.to_path_buf()));
        let place = found.unwrap().unwrap();
        assert!(!place.exists() && places_of(&image).is_empty());
        fs::write(&image, "no image").unwrap();
        assert_eq!(in_image(&image, &Progress::default(), |_| Some(())), Ok(None));
    }
}
