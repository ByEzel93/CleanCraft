//! Puts a newer version of an app in the place of the old one.
//!
//! What comes from the network is only used when macOS says that it is signed by the maker of the installed app and
//! accepts it like any new app. The old version goes to the Trash, so it can be put back.
use crate::crowd::is_open_at;
use crate::machine::{ask, ask_all, ask_long};
use crate::progress::{Mark, Progress};
use crate::remove::{Bench, FileId, RemoveError};
use crate::startup::{Tuned, Work, WorkError};
use crate::updates::Update;
use cleancraft_core::versions::compare;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LONG: Duration = Duration::from_secs(20 * 60);
/// How long an app may take to quit.
const PATIENCE: Duration = Duration::from_secs(10);

/// Where a new version is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Download {
    pub url: String,
    /// Its SHA-512 in base64, when the maker names it.
    pub sum: Option<String>,
}

impl Download {
    /// `None` for what would run an installer of its own.
    pub(crate) fn new(url: &str, sum: Option<&str>) -> Option<Self> {
        let file = url.split(['?', '#']).next()?.to_lowercase();
        let runs = ["pkg", "mpkg", "exe", "msi", "appimage", "deb"].iter().any(|end| file.ends_with(&format!(".{end}")));
        (url.starts_with("https://") && !runs).then(|| Self { url: url.replace(' ', "%20"), sum: sum.map(str::to_owned) })
    }
}

/// The bytes behind a base64 text.
fn decoded(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut count) = (Vec::new(), 0_u32, 0);
    for c in text.trim_end_matches('=').bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Some(out)
}

fn has_sum(file: &Path, sum: &str) -> bool {
    let Some(wanted) = decoded(sum).filter(|b| b.len() == 64) else { return false };
    let wanted: String = wanted.iter().map(|b| format!("{b:02x}")).collect();
    let answer = file.to_str().and_then(|f| ask_long("/usr/bin/shasum", &["-a", "512", f], LONG, &Progress::default()));
    answer.is_some_and(|(well, text)| well && text.split_whitespace().next() == Some(wanted.as_str()))
}

pub(crate) fn text(info: &plist::Dictionary, key: &str) -> Option<String> {
    info.get(key).and_then(|v| v.as_string()).map(str::to_owned)
}

pub(crate) fn info(app: &Path) -> Option<plist::Dictionary> {
    plist::Value::from_file(app.join("Contents/Info.plist")).ok()?.into_dictionary()
}

/// The app with this id in `folder` or in a folder in it.
fn app_in(folder: &Path, id: &str) -> Option<PathBuf> {
    let list = |f: &Path| -> Vec<PathBuf> {
        fs::read_dir(f).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
    };
    let is_app = |p: &PathBuf| p.extension().is_some_and(|x| x == "app");
    let top = list(folder);
    let below: Vec<PathBuf> = top.iter().filter(|p| !is_app(p)).flat_map(|p| list(p)).collect();
    top.into_iter().chain(below).filter(is_app).find(|p| info(p).and_then(|i| text(&i, "CFBundleIdentifier")).is_some_and(|own| own.eq_ignore_ascii_case(id)))
}

/// Unpacks an archive or a disk image into `bench` and returns the app in it. What the file is, its content says.
pub(crate) fn unpack(file: &Path, bench: &Path, id: &str, progress: &Progress) -> Option<PathBuf> {
    let app = take_out(file, bench, id, progress)?;
    // Some makers leave labels of Finder on their files. No signature covers them, so the strict check doesn't allow them.
    for label in ["com.apple.FinderInfo", "com.apple.ResourceFork"] {
        let _ = ask("/usr/bin/xattr", &["-d", "-r", label, app.to_str()?]);
    }
    Some(app)
}

fn take_out(file: &Path, bench: &Path, id: &str, progress: &Progress) -> Option<PathBuf> {
    let mut head = [0; 6];
    let mut open = File::open(file).ok()?;
    open.read_exact(&mut head).ok()?;
    let mut end = [0; 4];
    let is_image = open.seek(SeekFrom::End(-512)).is_ok() && open.read_exact(&mut end).is_ok() && end == *b"koly";
    let new = bench.join("new");
    fs::create_dir(&new).ok()?;
    let (from, to) = (file.to_str()?, new.to_str()?);
    let run = |program: &str, args: &[&str]| ask_long(program, args, LONG, progress).is_some_and(|a| a.0);
    if is_image {
        let disk = bench.join("disk");
        fs::create_dir(&disk).ok()?;
        let place = disk.to_str()?;
        let opened = run("/usr/bin/hdiutil", &["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint", place, from]);
        let app = if opened { app_in(&disk, id) } else { None };
        let copy = app.as_ref().and_then(|a| Some(new.join(a.file_name()?)));
        let copied = app.as_ref().zip(copy.as_ref()).is_some_and(|(a, c)| a.to_str().zip(c.to_str()).is_some_and(|(a, c)| run("/usr/bin/ditto", &[a, c])));
        // An image that is still open would keep its place in the folder.
        if opened && ask("/usr/bin/hdiutil", &["detach", "-quiet", place]).is_none_or(|a| !a.0) {
            let _ = ask("/usr/bin/hdiutil", &["detach", "-quiet", "-force", place]);
        }
        return copy.filter(|_| copied);
    }
    let unpacked = match head {
        [b'P', b'K', 3, 4, ..] => run("/usr/bin/ditto", &["-x", "-k", from, to]),
        [0x1f, 0x8b, ..] | [b'B', b'Z', b'h', ..] | [0xfd, b'7', b'z', b'X', b'Z', 0] => run("/usr/bin/tar", &["-xf", from, "-C", to]),
        _ => false,
    };
    if unpacked { app_in(&new, id) } else { None }
}

/// What macOS wants to see in the signature of anything that calls itself this app. `None` when it is signed in a way
/// that names nobody.
fn requirement(app: &Path) -> Option<String> {
    let text = ask("/usr/bin/codesign", &["-d", "-r-", app.to_str()?]).filter(|a| a.0)?.1;
    let rule = text.lines().find_map(|l| l.split_once("designated => "))?.1.trim();
    (rule.contains("anchor") && !rule.contains("cdhash")).then(|| rule.to_owned())
}

/// Whether the app's signature says who made it. Of any other nobody can tell that a new version is from the same maker.
pub(crate) fn names_its_maker(app: &Path) -> bool {
    requirement(app).is_some()
}

pub(crate) fn fits(app: &Path, requirement: &str, progress: &Progress) -> bool {
    let rule = format!("={requirement}");
    app.to_str().is_some_and(|app| ask_long("/usr/bin/codesign", &["--verify", "--deep", "--strict", "-R", &rule, app], LONG, progress).is_some_and(|a| a.0))
}

/// Whether macOS would open it as a new app.
fn is_accepted(app: &Path) -> bool {
    app.to_str().and_then(|app| ask_all("/usr/sbin/spctl", &["--assess", "--type", "execute", app])).is_some_and(|a| a.0)
}

/// Whether `new` really is a newer version, and one for this macOS.
fn is_newer(new: &plist::Dictionary, old: &plist::Dictionary, system: &str) -> bool {
    let more = |key| match (text(new, key), text(old, key)) {
        (Some(new), Some(old)) => compare(&new, &old),
        _ => Ordering::Equal,
    };
    let newer = more("CFBundleShortVersionString").then(more("CFBundleVersion")) == Ordering::Greater;
    newer && text(new, "LSMinimumSystemVersion").is_none_or(|lowest| compare(system, &lowest) != Ordering::Less)
}

/// Fetches a file. Only https, no cookies, and nothing about the person or this Mac.
pub(crate) fn load(url: &str, to: &Path, progress: &Progress) -> bool {
    let Some(to) = to.to_str() else { return false };
    let options = ["-q", "-s", "-f", "-L", "-g", "--proto", "=https", "--proto-redir", "=https", "--max-redirs", "8", "--connect-timeout", "15"];
    let what = ["--speed-limit", "1000", "--speed-time", "30", "-A", "CleanCraft", "-o", to, "--url", url];
    ask_long("/usr/bin/curl", &[options.as_slice(), &what].concat(), LONG, progress).is_some_and(|a| a.0)
}

/// Fetches the new version into `bench` and checks it. The installed app is only read.
fn prepare(update: &Update, id: &str, bench: &Path, progress: &Progress) -> Result<PathBuf, WorkError> {
    let download = update.download.as_ref().ok_or(WorkError::NoDownload)?;
    let old = info(&update.path).ok_or(WorkError::File(RemoveError::Gone))?;
    let rule = requirement(&update.path).ok_or(WorkError::NotTrusted)?;
    let file = bench.join("download");
    if !load(&download.url, &file, progress) {
        return Err(WorkError::NoDownload);
    }
    if download.sum.as_ref().is_some_and(|sum| !has_sum(&file, sum)) {
        return Err(WorkError::NotTrusted);
    }
    let new = unpack(&file, bench, id, progress).ok_or(WorkError::Unfinished)?;
    let newer = info(&new).is_some_and(|new| is_newer(&new, &old, &crate::sys::version()));
    if newer && fits(&new, &rule, progress) && is_accepted(&new) { Ok(new) } else { Err(WorkError::NotTrusted) }
}

/// Whether the app stays open. One that was asked to quit gets a moment for it.
fn stays_open(app: &Path, asked: bool, progress: &Progress) -> bool {
    let end = Instant::now() + if asked { PATIENCE } else { Duration::ZERO };
    while is_open_at(app) {
        if Instant::now() >= end || progress.is_stopped() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

fn install(update: &Update, asked: bool, progress: &Progress) -> Result<(), WorkError> {
    let app = &update.path;
    let gone = || WorkError::File(RemoveError::Gone);
    let found = FileId::of(app).map_err(|_| gone())?;
    let id = info(app).and_then(|i| text(&i, "CFBundleIdentifier")).ok_or_else(gone)?;
    if stays_open(app, asked, progress) {
        return Err(WorkError::AppIsOpen);
    }
    let folder = tempfile::Builder::new().prefix("CleanCraft-").tempdir().map_err(|_| WorkError::Unfinished)?;
    let new = prepare(update, &id, &folder.path().canonicalize().map_err(|_| WorkError::Unfinished)?, progress)?;
    let bench = Bench::new(app).map_err(WorkError::File)?;
    fs::rename(new, &bench.copy).map_err(|_| WorkError::Unfinished)?;
    // Loading takes a while, and somebody may have opened it.
    if is_open_at(app) {
        return Err(WorkError::AppIsOpen);
    }
    bench.swap(app, app.parent().ok_or_else(gone)?, found).map_err(WorkError::File)
}

/// Installs the chosen updates of `known`, one after the other. Apps in `closed` were quit for this, so they open again,
/// behind the others.
pub(crate) fn all(works: Vec<Work>, known: &[Update], closed: &HashSet<PathBuf>, progress: &Progress) -> Tuned {
    progress.expect(works.len());
    let mut out = Tuned::default();
    for work in works {
        if progress.is_stopped() {
            break;
        }
        progress.work_on(Mark::Work(work.clone()));
        let update = known.iter().find(|u| work == Work::Update(u.path.clone()));
        let asked = update.filter(|u| closed.contains(&u.path));
        let end = update.map_or(Err(WorkError::File(RemoveError::Gone)), |u| install(u, asked.is_some(), progress));
        if let Some(app) = asked.and_then(|u| u.path.to_str()).filter(|a| !is_open_at(Path::new(a))) {
            let _ = ask("/usr/bin/open", &["-g", app]);
        }
        let well = end.is_ok();
        match end {
            Ok(()) => out.done.push(work.clone()),
            Err(_) if progress.is_stopped() => break,
            Err(why) => out.failed.push((work.clone(), why)),
        }
        progress.end(Mark::Work(work), well);
        progress.step();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    use std::process::Command;

    #[cfg(target_os = "macos")]
    fn app(folder: &Path, version: &str) -> PathBuf {
        let app = folder.join("Some App.app");
        fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        fs::copy("/usr/bin/true", app.join("Contents/MacOS/run")).unwrap();
        let info = format!(
            "<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>com.example.some</string><key>CFBundleExecutable</key><string>run</string>\
             <key>CFBundleShortVersionString</key><string>{version}</string><key>LSMinimumSystemVersion</key><string>12.0</string></dict></plist>"
        );
        fs::write(app.join("Contents/Info.plist"), info).unwrap();
        run("/usr/bin/codesign", &["--force", "-s", "-", app.to_str().unwrap()]);
        app
    }

    #[cfg(target_os = "macos")]
    fn run(program: &str, args: &[&str]) {
        let out = Command::new(program).args(args).output().unwrap();
        assert!(out.status.success(), "{program}: {}", String::from_utf8_lossy(&out.stderr));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn every_kind_of_archive_gives_its_app() {
        let dir = tempfile::tempdir().unwrap();
        let base = crate::sys::real(dir.path()).unwrap();
        let source = base.join("source");
        let labelled = app(&source, "2.0");
        let label = format!("{:0<64}", "4150504C3F3F3F3F");
        run("/usr/bin/xattr", &["-wx", "com.apple.FinderInfo", &label, labelled.to_str().unwrap()]);
        assert!(!fits(&labelled, "identifier \"com.example.some\"", &Progress::default()), "Finder's label is in the way");
        let from = source.to_str().unwrap();
        let file = |name: &str| base.join(name).to_str().unwrap().to_owned();
        run("/usr/bin/ditto", &["-c", "-k", "--keepParent", from, &file("a.zip")]);
        run("/usr/bin/tar", &["-czf", &file("a.tar.gz"), "-C", from, "."]);
        crate::images::make(&base, &["-size", "5m", "-fs", "HFS+", "-srcfolder", from, &file("a.dmg")]);
        fs::write(file("a.txt"), "not an archive at all").unwrap();
        for (name, works) in [("a.zip", true), ("a.tar.gz", true), ("a.dmg", true), ("a.txt", false)] {
            let bench = base.join(format!("bench {name}"));
            fs::create_dir(&bench).unwrap();
            let found = unpack(&base.join(name), &bench, "com.example.SOME", &Progress::default());
            assert_eq!(found.is_some(), works, "{name}");
            if let Some(found) = found {
                assert!(found.starts_with(bench.join("new")) && fits(&found, "identifier \"com.example.some\"", &Progress::default()), "{name}");
                assert!(!fits(&found, "identifier \"com.example.other\"", &Progress::default()));
                assert!(!is_accepted(&found), "nobody vouches for this app");
            }
            assert!(!bench.join("disk/Some App.app").exists(), "the image is closed again");
        }
        assert_eq!(unpack(&base.join("a.zip"), &source, "com.example.missing", &Progress::default()), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_signature_that_names_nobody_is_not_enough() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(requirement(&app(dir.path(), "1.0")), None);
        assert!(requirement(Path::new("/System/Applications/Calculator.app")).is_some_and(|r| r.contains("anchor apple")));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn only_newer_versions_for_this_mac_go_in() {
        let dir = tempfile::tempdir().unwrap();
        let read = |name: &str, version: &str| info(&app(&dir.path().join(name), version)).unwrap();
        let (old, new) = (read("old", "1.9"), read("new", "1.10"));
        assert!(is_newer(&new, &old, "27.0") && !is_newer(&old, &new, "27.0") && !is_newer(&old, &old, "27.0"));
        assert!(!is_newer(&new, &old, "11.7"));
    }

    #[cfg(unix)]
    #[test]
    fn a_wrong_sum_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("abc");
        fs::write(&file, "abc").unwrap();
        // From the standard that describes SHA-512.
        let sum = "3a81oZNherrMQXNJriBBMRLm+k6JqX6iCp7u5ktV05ohkpkqJ0/BqDa6PCOj/uu9RU1EI2Q86A4qmslPpUyknw==";
        assert!(has_sum(&file, sum));
        assert!(!has_sum(&file, &sum.replace("3a81", "3a82")) && !has_sum(&file, "") && !has_sum(&file, "?"));
    }

    #[test]
    fn installers_are_left_to_the_person() {
        assert!(Download::new("https://x.dev/a b.zip?token=1", None).is_some_and(|d| d.url == "https://x.dev/a%20b.zip?token=1"));
        assert_eq!(Download::new("https://x.dev/a.pkg?x", None), None);
        assert_eq!(Download::new("http://x.dev/a.zip", None), None);
    }

    /// Fetches the newer version of the installed app in `APP` from `URL` and checks it, without putting it in place.
    #[test]
    #[ignore = "goes online and takes an installed app"]
    fn a_real_update_passes_the_checks() {
        let (app, url) = (PathBuf::from(std::env::var("APP").unwrap()), std::env::var("URL").unwrap());
        let id = text(&info(&app).unwrap(), "CFBundleIdentifier").unwrap();
        let update = Update {
            path: app,
            name: String::new(),
            from: String::new(),
            to: String::new(),
            store: false,
            system: false,
            download: Download::new(&url, None),
            hurdle: None,
            news: Default::default(),
        };
        let dir = tempfile::tempdir().unwrap();
        let new = prepare(&update, &id, &crate::sys::real(dir.path()).unwrap(), &Progress::default());
        println!("{new:?}");
        assert!(new.is_ok());
    }
}
