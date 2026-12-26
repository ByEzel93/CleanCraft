//! Disk images that are still open, mostly because somebody installed an app from one and forgot it.
use crate::machine::{Machine, Places, ask, ask_long};
use crate::progress::Progress;
use std::path::{Path, PathBuf};
use std::time::Duration;

const HDIUTIL: &str = "/usr/bin/hdiutil";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub name: String,
    /// Where it can be looked into.
    pub volume: PathBuf,
    pub file: PathBuf,
    /// The size of the file, which can only go once the image is closed.
    pub bytes: u64,
}

/// The images in the answer of `hdiutil info` that nobody can write to and that aren't part of macOS.
fn read(text: &str) -> Vec<(PathBuf, PathBuf)> {
    let mut found = Vec::new();
    for block in text.split("\n====") {
        let field = |name: &str| block.lines().find_map(|l| l.strip_prefix(name)?.trim_start().strip_prefix(": "));
        let mut volumes = block.lines().filter(|l| l.starts_with("/dev/")).filter_map(|l| l.split('\t').rfind(|p| p.starts_with("/Volumes/")));
        let plain = field("system-image") == Some("false") && field("writeable") == Some("false") && field("removable") == Some("TRUE");
        // One with more than one volume isn't a usual installer.
        if let (true, Some(file), Some(volume), None) = (plain, field("image-path"), volumes.next(), volumes.next()) {
            found.push((PathBuf::from(volume), PathBuf::from(file)));
        }
    }
    found
}

fn open() -> Vec<(PathBuf, PathBuf)> {
    ask(HDIUTIL, &["info"]).map(|(_, text)| read(&text)).unwrap_or_default()
}

/// Those from the person's own files with nothing running or open in them, largest first.
pub(crate) fn scan(places: &Places, machine: &Machine) -> Vec<Image> {
    let image = |(volume, file): (PathBuf, PathBuf)| {
        let own = file.starts_with(&places.home) && !machine.uses(&volume);
        own.then(|| Some(Image { name: volume.file_name()?.to_str()?.to_owned(), bytes: file.symlink_metadata().ok()?.len(), volume, file }))?
    };
    let mut found: Vec<Image> = open().into_iter().filter_map(image).collect();
    found.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.name.cmp(&b.name)));
    found
}

/// Closes an image. macOS refuses while something in it is open, and is never made to.
pub(crate) fn eject(volume: &Path, found: &[Image], progress: &Progress) -> bool {
    let same = |i: &Image| i.volume == volume && open().contains(&(i.volume.clone(), i.file.clone()));
    let Some(path) = volume.to_str().filter(|_| found.iter().any(same)) else { return false };
    ask_long(HDIUTIL, &["detach", path], Duration::from_secs(60), progress).is_some_and(|a| a.0)
}

#[cfg(target_os = "macos")]
/// Makes an image for a test, beside or in `folder`. One after the other: of several made at the same moment, macOS now
/// and then leaves one half open, and then nobody can look into it.
#[cfg(test)]
pub(crate) fn make(folder: &Path, options: &[&str]) {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let done = std::process::Command::new(HDIUTIL).args(["create", "-quiet"]).args(options).current_dir(folder).status().unwrap();
    assert!(done.success(), "{options:?}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_installers_are_read() {
        let block = |file: &str, system: &str, writes: &str, volumes: &str| {
            format!(
                "\n================================================\nimage-path      : {file}\nsystem-image    : {system}\nwriteable       : {writes}\nremovable       : TRUE\n/dev/disk4\tGUID_partition_scheme\t\n{volumes}"
            )
        };
        let volume = |name: &str| format!("/dev/disk4s1\t48465300-0000-11AA-AA11-00306543ECAC\t/Volumes/{name}\n");
        let text = [
            "framework       : 710.60.3\nimages          : 5".to_owned(),
            block("/Users/me/Downloads/A: 1.dmg", "false", "false", &volume("A 1")),
            block("/System/x.dmg", "true", "false", &volume("System")),
            block("/Users/me/work.sparsebundle", "false", "TRUE", &volume("Work")),
            block("/Users/me/two.dmg", "false", "false", &(volume("One") + &volume("Two"))),
            block("/Users/me/closed.dmg", "false", "false", ""),
        ];
        assert_eq!(read(&text.concat()), [(PathBuf::from("/Volumes/A 1"), PathBuf::from("/Users/me/Downloads/A: 1.dmg"))]);
        assert_eq!(read(""), []);
    }

    /// Makes a small image of its own, opens it without showing it, and closes it again.
    #[cfg(target_os = "macos")]
    #[test]
    fn an_image_is_closed_again() {
        let dir = tempfile::tempdir().unwrap();
        let home = crate::sys::real(dir.path()).unwrap();
        let (inside, file, name) = (home.join("in"), home.join("small.dmg"), format!("cleancraft-test-{}", std::process::id()));
        std::fs::create_dir(&inside).unwrap();
        std::fs::write(inside.join("x"), "x").unwrap();
        let run = |args: &[&str]| ask_long(HDIUTIL, args, Duration::from_secs(60), &Progress::default()).is_some_and(|a| a.0);
        make(&home, &["-volname", &name, "-srcfolder", "in", "-format", "UDZO", "small.dmg"]);
        assert!(run(&["attach", "-quiet", "-nobrowse", "-readonly", file.to_str().unwrap()]));

        let volume = Path::new("/Volumes").join(&name);
        let found = scan(&Places::of(home.clone()), &Machine::default());
        assert!(matches!(found.as_slice(), [image] if image.volume == volume && image.file == file && image.bytes > 0), "{found:?}");
        // What the scan didn't find is left alone.
        assert!(!eject(&volume, &[], &Progress::default()) && volume.exists());
        assert!(eject(&volume, &found, &Progress::default()) && !volume.exists());
        assert!(!eject(&volume, &found, &Progress::default()));
        assert!(file.exists());
    }
}
