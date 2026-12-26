//! How macOS says what is open: with `lsof`, the list of open apps, the disk images and Xcode's simulators.
use super::{Machine, Noted, Places, Runtime, ask};
use objc2_app_kit::NSWorkspace;
use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// macOS gives everyone `/var/folders/xx/…/` with a `T` folder, which is `$TMPDIR`, and a `C` folder.
pub(super) fn user_cache(home: &Path) -> Option<PathBuf> {
    let temp = std::env::temp_dir().canonicalize().ok()?;
    let cache = temp.parent()?.join("C");
    let owner = |p: &Path| p.symlink_metadata().ok().filter(|m| m.is_dir()).map(|m| m.uid());
    let ours = temp.starts_with("/private/var/folders") && temp.ends_with("T") && owner(&cache).is_some() && owner(&cache) == owner(home);
    ours.then_some(cache)
}

/// Xcode's simulators belong to the person, not to a folder that merely looks like a home.
fn has_simulators(places: &Places) -> bool {
    places.is_real() && places.home.join("Library/Developer/CoreSimulator/Devices").is_dir()
}

/// They lie where everybody expects them, or where the home folder says.
pub(super) fn name_folders(_: &mut crate::homes::Folders) {}

pub(super) fn look(machine: &mut Machine, places: &Places) {
    let uid = places.home.metadata().map(|m| m.uid().to_string()).unwrap_or_default();
    let (files, images, simulators, runtimes) = std::thread::scope(|s| {
        // -b and -w keep lsof from waiting for a disk that doesn't answer.
        let images = s.spawn(|| ask("/usr/bin/hdiutil", &["info"]));
        let simulators = s.spawn(|| if has_simulators(places) { simulators() } else { None });
        let runtimes = s.spawn(|| if has_simulators(places) { runtimes() } else { Vec::new() });
        let files = ask("/usr/sbin/lsof", &["-n", "-P", "-w", "-b", "+c", "0", "-u", &uid, "-F", "pcfan"]);
        (files, images.join().ok().flatten(), simulators.join().ok().flatten(), runtimes.join().unwrap_or_default())
    });
    machine.read_files(&files.unwrap_or_default().1);
    machine.blind = machine.open.is_empty();
    let images = images.unwrap_or_default().1;
    machine.open.extend(images.lines().filter_map(|l| l.strip_prefix("image-path")?.split_once(": ")).map(|(_, path)| PathBuf::from(path)));
    machine.runtimes = runtimes;
    machine.dead_simulators = simulators.map(|text| dead_simulators(&text)).unwrap_or_default();
    for app in NSWorkspace::sharedWorkspace().runningApplications().iter() {
        let id = app.bundleIdentifier().map(|id| id.to_string());
        machine.add_app(id.as_deref(), app.localizedName().map(|n| n.to_string()).as_deref());
    }
}

/// `xcrun` offers to install Apple's tools when there are none; `xcode-select -p` only says so.
fn simulators() -> Option<String> {
    ask("/usr/bin/xcode-select", &["-p"]).filter(|a| a.0)?;
    ask("/usr/bin/xcrun", &["simctl", "list", "devices"]).filter(|a| a.0).map(|a| a.1)
}

/// Those that `simctl` can remove.
fn runtimes() -> Vec<Runtime> {
    let listed = || {
        ask("/usr/bin/xcode-select", &["-p"]).filter(|a| a.0)?;
        ask("/usr/bin/xcrun", &["simctl", "runtime", "list", "-j"]).filter(|a| a.0).map(|a| a.1)
    };
    listed().map(|text| read_runtimes(&text)).unwrap_or_default()
}

fn read_runtimes(text: &str) -> Vec<Runtime> {
    let all: serde_json::Map<String, serde_json::Value> = serde_json::from_str(text).unwrap_or_default();
    let read = |r: &serde_json::Value| {
        let text = |key: &str| r.get(key)?.as_str();
        // `com.apple.CoreSimulator.SimRuntime.iOS-27-2`
        let system = text("runtimeIdentifier")?.rsplit('.').next()?.split('-').next()?;
        r.get("deletable")?.as_bool()?.then_some(())?;
        Some(Runtime {
            id: text("identifier")?.to_owned(),
            name: format!("{system} {}", text("version")?),
            path: PathBuf::from(text("path")?),
            bytes: r.get("sizeBytes")?.as_u64()?,
        })
    };
    all.values().filter_map(read).collect()
}

/// The ids in lines like `iPhone 17 (223EA959-…) (Shutdown) (unavailable, runtime profile not found)`.
fn dead_simulators(text: &str) -> HashSet<String> {
    let is_id = |s: &&str| s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    text.lines().filter(|l| l.contains("(unavailable")).filter_map(|l| l.split(['(', ')']).find(is_id)).map(str::to_owned).collect()
}

/// What Spotlight noted about these files.
pub(super) fn noted(batch: &[PathBuf]) -> Vec<Noted> {
    let noted = batch.iter().map(|p| p.to_str()).collect::<Option<Vec<_>>>().and_then(|p| spotlight(&p));
    noted.filter(|n| n.len() == batch.len()).unwrap_or_else(|| vec![Noted::default(); batch.len()])
}

fn spotlight(paths: &[&str]) -> Option<Vec<Noted>> {
    let options = ["-name", "kMDItemLastUsedDate", "-name", "kMDItemDateAdded", "-plist", "-"];
    let (_, text) = ask("/usr/bin/mdls", &[options.as_slice(), paths].concat())?;
    let seconds = |v: &plist::Value| SystemTime::from(v.as_date()?).duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs() as i64);
    let date = |v: &plist::Value, key: &str| v.as_dictionary().and_then(|d| d.get(key)).and_then(seconds);
    let read = |v: &plist::Value| Noted { opened: date(v, "kMDItemLastUsedDate"), added: date(v, "kMDItemDateAdded") };
    Some(plist::Value::from_reader_xml(text.as_bytes()).ok()?.as_array()?.iter().map(read).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulator_systems_are_read() {
        let entry = |key: &str, deletable: bool| {
            format!(
                r#""{key}": {{"identifier": "{key}", "deletable": {deletable}, "runtimeIdentifier": "com.apple.CoreSimulator.SimRuntime.iOS-27-2", "version": "27.2", "path": "/System/x", "sizeBytes": 8315434484}}"#
            )
        };
        // Xcode brings some along that can't be removed.
        let text = format!(r#"{{{}, {}, "C": {{"state": "Unusable"}}}}"#, entry("A", true), entry("B", false));
        assert_eq!(read_runtimes(&text), [Runtime { id: "A".into(), name: "iOS 27.2".into(), path: "/System/x".into(), bytes: 8_315_434_484 }]);
        assert!(read_runtimes("no Xcode").is_empty());
    }

    #[test]
    fn finds_simulators_without_a_system() {
        let text = "-- iOS 27.0 --\n    iPhone 17 (223EA959-227E-4B52-A5B7-6FD5B4E8D053) (Shutdown) (unavailable, runtime profile not found)\n    \
                    iPad (A16) (EABED401-5F15-46FC-9A0D-E872C2F8CFB7) (Shutdown) (unavailable, gone)\n    iPhone 18 (B3E07443-007B-402C-9C36-76C3B23D63ED) (Booted)\n";
        let want = ["223EA959-227E-4B52-A5B7-6FD5B4E8D053", "EABED401-5F15-46FC-9A0D-E872C2F8CFB7"].map(str::to_owned);
        assert_eq!(dead_simulators(text), HashSet::from(want));
    }
}
