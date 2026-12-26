//! New versions of CleanCraft itself.
//!
//! Releases are signed with a certificate of our own, whose key isn't on GitHub (`scripts/signing-key.sh`). Only an app
//! signed with it takes the place of this one, so whoever can change a release still can't pass anything off as ours.
//! Copies that weren't signed with it, such as those somebody built, are left alone and ask nobody.
use crate::apps::can_move;
use crate::install::{fits, info, load, text, unpack};
use crate::progress::Progress;
use crate::remove::{Bench, FileId};
use crate::updates::fetch;
use cleancraft_core::versions::compare;
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const REPOSITORY: &str = "ByEzel93/CleanCraft";
const ID: &str = "io.github.byezel93.cleancraft";
/// The SHA-1 of the certificate, as codesign writes it.
const SIGNER: &str = include_str!("../assets/signer.txt");
/// A page about CleanCraft on GitHub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    Home,
    /// The newest version and what has changed in it.
    Release,
    /// Where somebody can tell about a problem.
    Report,
    Licence,
}

impl Site {
    pub(crate) fn address(self) -> &'static str {
        match self {
            Self::Home => "https://github.com/ByEzel93/CleanCraft",
            Self::Release => "https://github.com/ByEzel93/CleanCraft/releases/latest",
            Self::Report => "https://github.com/ByEzel93/CleanCraft/issues/new",
            Self::Licence => "https://github.com/ByEzel93/CleanCraft/blob/main/LICENSE",
        }
    }
}

/// The version of this program.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Why a new version couldn't take this one's place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hitch {
    /// It couldn't be loaded.
    Load,
    /// It isn't signed by us, or isn't the version it should be.
    Signature,
    /// macOS doesn't let anything be put where this app is.
    Place,
}

/// What is known about a newer CleanCraft.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Renewal {
    /// Nobody has looked yet.
    #[default]
    Unknown,
    /// This copy doesn't come from a release, so no release takes its place.
    Homemade,
    Looking,
    /// GitHub didn't answer.
    Silent,
    Newest,
    /// This version is out.
    Ready(String),
    Loading(String),
    Failed(String, Hitch),
    /// The new version lies here, in the place of this one. It can open as soon as this one has ended.
    Done(PathBuf),
}

/// What codesign has to find in the signature.
fn rule() -> String {
    format!("identifier \"{ID}\" and certificate leaf = H\"{}\"", SIGNER.trim())
}

fn version(app: &Path) -> Option<String> {
    text(&info(app)?, "CFBundleShortVersionString")
}

/// The app this program runs from.
fn running() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?.canonicalize().ok()?;
    program.ancestors().find(|p| p.extension().is_some_and(|x| x == "app")).map(Path::to_path_buf)
}

/// The app this program runs from, when it comes from a release.
fn released() -> Option<PathBuf> {
    running().filter(|app| fits(app, &rule(), &Progress::default()))
}

fn file(version: &str) -> String {
    format!("CleanCraft-{version}-macos-universal.dmg")
}

/// The version of the newest release, from GitHub's answer. Its number becomes part of an address.
fn newest(answer: &str) -> Option<String> {
    let answer: serde_json::Value = serde_json::from_str(answer).ok()?;
    let version = answer.get("tag_name")?.as_str()?.strip_prefix('v')?.to_owned();
    let is_number = version.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
    // While a release is being made, its files may still be on their way.
    let name = file(&version);
    let is_there = answer.get("assets")?.as_array()?.iter().any(|a| a.get("name").and_then(|n| n.as_str()) == Some(name.as_str()));
    (is_number && is_there).then_some(version)
}

fn judge(own: &str, answer: Option<&str>) -> Renewal {
    match answer.and_then(newest) {
        None => Renewal::Silent,
        Some(new) if compare(&new, own) == Ordering::Greater => Renewal::Ready(new),
        Some(_) => Renewal::Newest,
    }
}

/// Asks GitHub for the newest release.
pub(crate) fn look() -> Renewal {
    let Some(own) = released().as_deref().and_then(version) else { return Renewal::Homemade };
    judge(&own, fetch(&format!("https://api.github.com/repos/{REPOSITORY}/releases/latest")).as_deref())
}

/// Loads this version and puts it in the place of this app. The one that runs now goes to the Trash and keeps running.
pub(crate) fn renew(wanted: &str, progress: &Progress) -> Renewal {
    let Some(app) = released() else { return Renewal::Homemade };
    let get = |to: &Path| load(&format!("https://github.com/{REPOSITORY}/releases/download/v{wanted}/{}", file(wanted)), to, progress);
    match replace(&app, wanted, &rule(), get, progress) {
        Ok(()) => Renewal::Done(app),
        Err(hitch) => Renewal::Failed(wanted.to_owned(), hitch),
    }
}

fn replace(app: &Path, wanted: &str, rule: &str, get: impl Fn(&Path) -> bool, progress: &Progress) -> Result<(), Hitch> {
    let (folder, found) = app.parent().zip(FileId::of(app).ok()).ok_or(Hitch::Place)?;
    // Also when macOS runs it from a disk image, or from the hidden place it gives to apps that were never moved.
    if !can_move(app) {
        return Err(Hitch::Place);
    }
    let bench = tempfile::Builder::new().prefix("CleanCraft-").tempdir().map_err(|_| Hitch::Place)?;
    let work = bench.path().canonicalize().map_err(|_| Hitch::Place)?;
    let image = work.join("download");
    if !get(&image) {
        return Err(Hitch::Load);
    }
    let new = unpack(&image, &work, ID, progress).ok_or(Hitch::Load)?;
    // An older one, signed by us too, could bring back what has been mended since.
    let newer = version(&new).filter(|v| v == wanted).zip(version(app)).is_some_and(|(new, old)| compare(&new, &old) == Ordering::Greater);
    if !newer || !fits(&new, rule, progress) {
        return Err(Hitch::Signature);
    }
    let place = Bench::new(app).map_err(|_| Hitch::Place)?;
    std::fs::rename(new, &place.copy).map_err(|_| Hitch::Place)?;
    place.swap(app, folder, found).map_err(|_| Hitch::Place)
}

/// Opens `app` as soon as this program has ended.
pub fn open_after(app: &Path) -> std::io::Result<()> {
    const WAIT: &str = "while /bin/kill -0 \"$1\" 2>/dev/null; do /bin/sleep 0.2; done; exec /usr/bin/open \"$2\"";
    let mut shell = Command::new("/bin/sh");
    shell.args(["-c", WAIT, "sh", &std::process::id().to_string()]).arg(app);
    shell.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    use std::fs;

    fn answer(tag: &str, asset: &str) -> String {
        format!("{{\"tag_name\":\"{tag}\",\"assets\":[{{\"name\":\"SHA256SUMS.txt\"}},{{\"name\":\"{asset}\"}}]}}")
    }

    #[test]
    fn only_a_newer_release_with_its_file_counts() {
        let say = |tag: &str, asset: &str| judge("0.0.9", Some(&answer(tag, asset)));
        assert_eq!(say("v0.0.10", "CleanCraft-0.0.10-macos-universal.dmg"), Renewal::Ready("0.0.10".into()));
        assert_eq!(say("v0.0.9", "CleanCraft-0.0.9-macos-universal.dmg"), Renewal::Newest);
        assert_eq!(say("v0.0.8", "CleanCraft-0.0.8-macos-universal.dmg"), Renewal::Newest);
        assert_eq!(say("v0.0.10", "CleanCraft-0.0.9-macos-universal.dmg"), Renewal::Silent);
        for odd in ["v1/../../x", "v", "v1..2", "1.0", "v1.0-beta"] {
            assert_eq!(say(odd, &format!("CleanCraft-{}-macos-universal.dmg", odd.trim_start_matches('v'))), Renewal::Silent, "{odd}");
        }
        assert_eq!((judge("0.0.9", None), judge("0.0.9", Some("<html>"))), (Renewal::Silent, Renewal::Silent));
    }

    #[test]
    fn a_test_is_no_release() {
        assert_eq!((look(), renew("9.9.9", &Progress::default())), (Renewal::Homemade, Renewal::Homemade));
    }

    #[cfg(target_os = "macos")]
    fn run(program: &str, args: &[&str]) {
        assert!(Command::new(program).args(args).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().success(), "{program} {args:?}");
    }

    #[cfg(target_os = "macos")]
    fn app(folder: &Path, version: &str) -> PathBuf {
        let app = folder.join("CleanCraft.app");
        fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        fs::copy("/usr/bin/true", app.join("Contents/MacOS/run")).unwrap();
        let info = format!(
            "<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{ID}</string><key>CFBundleExecutable</key><string>run</string>\
             <key>CFBundleShortVersionString</key><string>{version}</string></dict></plist>"
        );
        fs::write(app.join("Contents/Info.plist"), info).unwrap();
        run("/usr/bin/codesign", &["--force", "-s", "-", app.to_str().unwrap()]);
        app
    }

    /// Every way it can go wrong. None gets as far as the Trash.
    #[cfg(target_os = "macos")]
    #[test]
    fn nothing_strange_takes_its_place() {
        let t = tempfile::tempdir().unwrap();
        let base = crate::sys::real(t.path()).unwrap();
        let old = app(&base.join("old"), "0.0.3");
        app(&base.join("new"), "0.0.4");
        let image = base.join("a.dmg");
        crate::images::make(&base, &["-fs", "HFS+", "-srcfolder", "new", "a.dmg"]);
        let get = |to: &Path| fs::copy(&image, to).is_ok();
        let same_id = format!("identifier \"{ID}\"");
        let go = |wanted: &str, rule: &str| replace(&old, wanted, rule, get, &Progress::default());
        assert_eq!(go("0.0.4", &rule()), Err(Hitch::Signature), "not signed by us");
        assert_eq!(go("0.0.5", &same_id), Err(Hitch::Signature), "not the version it should be");
        assert_eq!(replace(&old, "0.0.4", &same_id, |_| false, &Progress::default()), Err(Hitch::Load));
        assert_eq!(replace(&old, "0.0.4", &same_id, |to| fs::write(to, "not an image").is_ok(), &Progress::default()), Err(Hitch::Load));
        let newer = app(&base.join("newer"), "0.0.5");
        assert_eq!(replace(&newer, "0.0.4", &same_id, get, &Progress::default()), Err(Hitch::Signature), "an older one");
        assert_eq!(replace(&base.join("gone/CleanCraft.app"), "0.0.4", &same_id, get, &Progress::default()), Err(Hitch::Place));
        assert_eq!((version(&old), version(&newer)), (Some("0.0.3".into()), Some("0.0.5".into())));
    }
}
