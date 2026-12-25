//! Whether one candidate really is junk. When something can't be read the answer is no.
use crate::machine::ask;
use std::fs;
use std::io::ErrorKind;
use std::os::macos::fs::MetadataExt;
use std::path::Path;

/// True when the agent names an absolute program that is gone. Programs on an external
/// volume are left alone because the volume may simply be unplugged.
pub fn is_dead_agent(plist_path: &Path) -> bool {
    let Ok(value) = plist::Value::from_file(plist_path) else { return false };
    let Some(dict) = value.as_dictionary() else { return false };
    let program = dict.get("Program").and_then(|v| v.as_string()).or_else(|| dict.get("ProgramArguments")?.as_array()?.first()?.as_string());
    let Some(program) = program.map(Path::new) else { return false };
    program.is_absolute() && !program.starts_with("/Volumes") && matches!(program.symlink_metadata(), Err(e) if e.kind() == ErrorKind::NotFound)
}

/// Two readers must agree: ours gives up on some files that macOS reads well.
pub fn is_broken_preference(path: &Path) -> bool {
    const LOCKED: u32 = 0x2; // UF_IMMUTABLE
    let Ok(meta) = path.symlink_metadata() else { return false };
    if meta.len() == 0 || meta.st_flags() & LOCKED != 0 || path.file_name().is_none_or(|n| n.as_encoded_bytes().starts_with(b".")) {
        return false;
    }
    let Ok(bytes) = fs::read(path) else { return false };
    let Some(text) = path.to_str() else { return false };
    plist::Value::from_reader(std::io::Cursor::new(bytes)).is_err() && ask("/usr/bin/plutil", &["-lint", "-s", "--", text]).is_some_and(|a| !a.0)
}

/// Whether every file in here is as it was when it was made.
pub fn is_untouched(path: &Path) -> bool {
    let Ok(meta) = path.symlink_metadata() else { return false };
    if meta.is_dir() {
        let Ok(entries) = fs::read_dir(path) else { return false };
        return entries.into_iter().all(|e| e.is_ok_and(|e| e.file_name() == ".DS_Store" || is_untouched(&e.path())));
    }
    // Writing a new file takes a moment.
    meta.is_file() && meta.st_mtime() <= meta.st_birthtime() + 1
}

/// Older than the version that `link` starts. Without a working link nobody knows which one is needed.
pub fn is_old_version(path: &Path, link: &Path) -> bool {
    let Ok(active) = link.canonicalize() else { return false };
    let born = |p: &Path| p.symlink_metadata().and_then(|m| m.created()).ok();
    let older = matches!((born(path), born(&active)), (Some(this), Some(active)) if this < active);
    older && !active.starts_with(path)
}

/// A version of a Homebrew package, `Cellar/name/1.2`, older than the one that `opt/name` leads to. Other packages find
/// it by that link too.
pub fn is_old_keg(path: &Path) -> bool {
    let link = || Some(path.ancestors().nth(3)?.join("opt").join(path.parent()?.file_name()?));
    link().is_some_and(|link| link.canonicalize().is_ok_and(|active| active.parent() == path.parent()) && is_old_version(path, &link))
}

/// A folder of an extension that the editor put on its list of those to delete, because it has a newer version or the
/// extension was removed. The list lies beside it.
pub fn is_written_off(path: &Path) -> bool {
    let list = || fs::read(path.parent()?.join(".obsolete")).ok();
    let list: Option<serde_json::Value> = list().and_then(|text| serde_json::from_slice(&text).ok());
    path.file_name().and_then(|n| n.to_str()).zip(list).is_some_and(|(name, list)| list.get(name).and_then(serde_json::Value::as_bool) == Some(true))
}

struct Backup {
    device: String,
    name: String,
    /// `2026-10-12T12:56:36Z`, so later dates sort last.
    date: String,
    finished: bool,
}

fn read_backup(folder: &Path) -> Option<Backup> {
    let read = |file: &str| plist::Value::from_file(folder.join(file)).ok()?.into_dictionary();
    let (info, status) = (read("Info.plist")?, read("Status.plist")?);
    let text = |key: &str| info.get(key).and_then(|v| v.as_string()).map(str::to_owned);
    Some(Backup {
        device: text("Target Identifier").or_else(|| text("Unique Identifier"))?,
        name: text("Device Name")?,
        date: status.get("Date")?.as_date()?.to_xml_format(),
        finished: status.get("SnapshotState").and_then(|v| v.as_string()) == Some("finished"),
    })
}

/// The device and day of a backup whose device has a newer one. Other apps keep folders in the same
/// place, so a folder that can't be read as a backup is not a broken backup.
pub fn old_backup(folder: &Path) -> Option<String> {
    let this = read_backup(folder)?;
    let siblings = fs::read_dir(folder.parent()?).ok()?;
    let newer = siblings.flatten().filter_map(|e| read_backup(&e.path())).any(|b| b.finished && b.device == this.device && b.date > this.date);
    newer.then(|| format!("{}, {}", this.name, this.date.get(..10).unwrap_or_default()))
}

/// `iPhone 17 Pro, iOS 27.0`.
pub fn simulator_name(folder: &Path) -> Option<String> {
    let dict = plist::Value::from_file(folder.join("device.plist")).ok()?.into_dictionary()?;
    let name = dict.get("name")?.as_string()?;
    let system = dict.get("runtime")?.as_string()?.rsplit('.').next()?;
    let (system, version) = system.split_once('-')?;
    Some(format!("{name}, {system} {}", version.replace('-', ".")))
}

/// The one file in an attachment's folder; Mail names the folder itself with a random id.
pub fn attachment_name(folder: &Path) -> Option<String> {
    let mut names = fs::read_dir(folder).ok()?.flatten().map(|e| e.file_name()).filter(|n| n != ".DS_Store");
    let first = names.next()?;
    names.next().is_none().then(|| first.to_string_lossy().into_owned())
}

/// Whether a folder in Application Support is the data folder of a Chromium app.
pub fn is_chromium(folder: &Path) -> bool {
    ["Cache/Cache_Data", "Code Cache/js"].iter().any(|d| folder.join(d).symlink_metadata().is_ok_and(|m| m.is_dir()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::time::Duration;

    #[test]
    fn only_the_editor_writes_extensions_off() {
        let dir = tempfile::tempdir().unwrap();
        let extensions = dir.path().join("extensions");
        let names = ["maker.tool-1.0", "maker.tool-1.1", "maker.back-2.0"];
        for name in names {
            fs::create_dir_all(extensions.join(name)).unwrap();
        }
        let gone = || names.map(|n| is_written_off(&extensions.join(n)));
        assert_eq!(gone(), [false; 3], "without a list all are needed");
        fs::write(extensions.join(".obsolete"), r#"{"maker.tool-1.0": true, "maker.back-2.0": false, "maker.gone-1": true}"#).unwrap();
        assert_eq!(gone(), [true, false, false]);
        fs::write(extensions.join(".obsolete"), "{\"maker.tool-1.0\": tr").unwrap();
        assert_eq!(gone(), [false; 3], "a torn list says nothing");
    }

    #[test]
    fn a_package_keeps_the_version_in_use_and_newer_ones() {
        let dir = tempfile::tempdir().unwrap();
        let brew = dir.path().canonicalize().unwrap();
        let kegs = ["1.0", "1.1", "2.0"].map(|v| brew.join("Cellar/tool").join(v));
        for keg in &kegs {
            fs::create_dir_all(keg).unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
        let old = || kegs.iter().map(|k| is_old_keg(k)).collect::<Vec<_>>();
        assert_eq!(old(), [false; 3], "without a link nobody knows which one is needed");
        fs::create_dir_all(brew.join("opt")).unwrap();
        fs::create_dir_all(brew.join("Cellar/other/9")).unwrap();
        symlink("../Cellar/other/9", brew.join("opt/tool")).unwrap();
        assert_eq!(old(), [false; 3], "the link leads to another package");
        fs::remove_file(brew.join("opt/tool")).unwrap();
        symlink("../Cellar/tool/1.1", brew.join("opt/tool")).unwrap();
        assert_eq!(old(), [true, false, false]);
    }
}
