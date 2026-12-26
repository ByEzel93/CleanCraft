//! Whether one candidate really is junk. When something can't be read the answer is no.
use crate::machine::ask;
use crate::sys;
use cleancraft_core::versions::compare;
use std::cmp::Ordering;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

const WEEK: i64 = 7 * 24 * 60 * 60;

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
    let Ok(meta) = path.symlink_metadata() else { return false };
    if meta.len() == 0 || sys::is_locked(&meta) || path.file_name().is_none_or(|n| n.as_encoded_bytes().starts_with(b".")) {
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
    meta.is_file() && sys::made(&meta).is_some_and(|made| sys::changed(&meta) <= made + 1)
}

/// Older than the version that `link` starts. Without a working link nobody knows which one is needed.
pub fn is_old_version(path: &Path, link: &Path) -> bool {
    let Ok(active) = crate::sys::real(link) else { return false };
    let born = |p: &Path| p.symlink_metadata().and_then(|m| m.created()).ok();
    let older = matches!((born(path), born(&active)), (Some(this), Some(active)) if this < active);
    // Some systems start a copy that lies elsewhere, which says nothing about the versions here.
    let is_beside = path.parent().is_some_and(|folder| active.starts_with(folder));
    older && is_beside && !active.starts_with(path)
}

/// A version of a Homebrew package, `Cellar/name/1.2`, older than the one that `opt/name` leads to. Other packages find
/// it by that link too.
pub fn is_old_keg(path: &Path) -> bool {
    let link = || Some(path.ancestors().nth(3)?.join("opt").join(path.parent()?.file_name()?));
    link().is_some_and(|link| crate::sys::real(&link).is_ok_and(|active| active.parent() == path.parent()) && is_old_version(path, &link))
}

/// A folder of an extension that the editor put on its list of those to delete, because it has a newer version or the
/// extension was removed. The list lies beside it.
pub fn is_written_off(path: &Path) -> bool {
    let list = || fs::read(path.parent()?.join(".obsolete")).ok();
    let list: Option<serde_json::Value> = list().and_then(|text| serde_json::from_slice(&text).ok());
    path.file_name().and_then(|n| n.to_str()).zip(list).is_some_and(|(name, list)| list.get(name).and_then(serde_json::Value::as_bool) == Some(true))
}

/// Whether the browser around it says that it uses a newer one, which is there too. An updated browser that is still
/// open works with the old one, so somebody has to look at that as well.
pub fn is_old_engine(path: &Path) -> bool {
    let own = || {
        // Some.app/Contents/Frameworks/Some.framework/Versions/1.2.3
        let info = plist::Value::from_file(path.ancestors().nth(4)?.join("Info.plist")).ok()?.into_dictionary()?;
        let name = path.file_name()?.to_str()?;
        // Browsers disagree about which of the two holds the full version.
        let says = ["CFBundleShortVersionString", "CFBundleVersion"].into_iter().filter_map(|key| info.get(key)?.as_string());
        let current = says.into_iter().find(|v| path.with_file_name(v).is_dir())?;
        Some(name.starts_with(|c: char| c.is_ascii_digit()) && compare(name, current) == Ordering::Less)
    };
    own() == Some(true)
}

/// `WebStorm` and `2025.2` of `WebStorm2025.2`.
fn name_and_version(name: &str) -> Option<(&str, &str)> {
    name.split_at_checked(name.find(|c: char| c.is_ascii_digit())?)
}

/// Whether a folder beside it has the same name with a newer version.
pub fn is_superseded(path: &Path) -> bool {
    let newer = || {
        let (name, version) = name_and_version(path.file_name()?.to_str()?)?;
        let mut others = fs::read_dir(path.parent()?).ok()?.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
        Some(others.any(|e| e.file_name().to_str().and_then(name_and_version).is_some_and(|(n, v)| n == name && compare(v, version) == Ordering::Greater)))
    };
    newer() == Some(true)
}

/// Whether an updater names the folder of a version like this: `app-1.2.3`.
pub fn is_app_version(name: &str) -> bool {
    name.strip_prefix("app-").is_some_and(|version| version.starts_with(|c: char| c.is_ascii_digit()))
}

/// A version of an app that its own updater left beside a newer one.
pub fn is_outrun(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(is_app_version) && path.with_file_name("Update.exe").is_file() && is_superseded(path)
}

/// Whether nothing in it was changed or came there for a week, as far as every part of it says. `now` in Unix seconds.
pub fn is_left_alone(path: &Path, now: u64) -> bool {
    // It would have to stay anyway, and what is shown there may be large and far away.
    #[cfg(target_os = "linux")]
    if sys::leads_elsewhere(path) {
        return false;
    }
    let mut next = vec![path.to_path_buf()];
    while let Some(path) = next.pop() {
        let Ok(meta) = path.symlink_metadata() else { return false };
        if sys::touched(&meta).0.max(sys::changed(&meta)) + WEEK > now as i64 {
            return false;
        }
        if meta.is_dir() {
            let inside = fs::read_dir(&path).and_then(|inside| inside.map(|e| e.map(|e| e.path())).collect::<Result<Vec<_>, _>>());
            let Ok(inside) = inside else { return false };
            next.extend(inside);
        }
    }
    true
}

/// What a thing in the Recycle Bin was called before.
pub fn name_in_bin(path: &Path) -> Option<String> {
    let note = path.with_file_name(format!("$I{}", path.file_name()?.to_str()?.strip_prefix("$R")?));
    let from = cleancraft_core::recycled::thrown_from(&fs::read(note).ok()?)?;
    Some(cleancraft_core::recycled::name_in(&from).to_owned())
}

/// Whether nothing was added to a download for a week. `now` in Unix seconds.
pub fn is_given_up(path: &Path, now: u64) -> bool {
    let changed = |p: &Path| p.symlink_metadata().map(|m| sys::changed(&m));
    let Ok(own) = changed(path) else { return false };
    let inside = fs::read_dir(path).into_iter().flatten().flatten().filter_map(|e| changed(&e.path()).ok());
    inside.chain([own]).all(|time| time + WEEK <= now as i64)
}

/// Every text in a property list and in the lists packed inside it.
fn texts(value: &plist::Value, all: &mut Vec<String>) {
    match value {
        plist::Value::String(text) => all.push(text.to_lowercase()),
        plist::Value::Array(values) => values.iter().for_each(|v| texts(v, all)),
        plist::Value::Dictionary(values) => values.values().for_each(|v| texts(v, all)),
        plist::Value::Data(bytes) => {
            if let Ok(inner) = plist::Value::from_reader(std::io::Cursor::new(bytes)) {
                texts(&inner, all);
            }
        }
        _ => {}
    }
}

/// What Apple calls this film. `None` while the desktop picture or the screen saver may show it, or when nobody can tell.
pub fn spare_film(path: &Path) -> Option<String> {
    let id = path.file_stem()?.to_str()?;
    // com.apple.wallpaper/aerials/videos/<id>.mov
    let (films, all) = (path.ancestors().nth(2)?, path.ancestors().nth(3)?);
    let mut choices = plist::Value::from_file(all.join("Store/Index.plist")).ok()?.into_dictionary()?;
    // What a new screen starts with. A film that is missing then is fetched again.
    choices.remove("SystemDefault");
    let mut chosen = Vec::new();
    texts(&plist::Value::Dictionary(choices), &mut chosen);
    let known: serde_json::Value = serde_json::from_slice(&fs::read(films.join("manifest/entries.json")).ok()?).ok()?;
    let entry = known.get("assets")?.as_array()?.iter().find(|a| a.get("id").and_then(serde_json::Value::as_str) == Some(id))?;
    // Somebody may have picked a whole group of films, shown in turn.
    let groups = ["categories", "subcategories"].into_iter().filter_map(|key| entry.get(key)?.as_array()).flatten().filter_map(serde_json::Value::as_str);
    let may_show = |name: &str| chosen.iter().any(|c| c.contains(&name.to_lowercase()));
    // macOS doesn't say which film its own choice is.
    let by_macos = chosen.is_empty() || chosen.iter().any(|c| c == "default");
    (!by_macos && !may_show(id) && !groups.into_iter().any(may_show)).then(|| entry.get("accessibilityLabel").and_then(|l| l.as_str()).unwrap_or(id).to_owned())
}

/// What somebody typed after `npx`. The folder itself is named by a number.
pub fn npx_tool(folder: &Path) -> Option<String> {
    let about: serde_json::Value = serde_json::from_slice(&fs::read(folder.join("package.json")).ok()?).ok()?;
    let names: Vec<&str> = about.get("dependencies")?.as_object()?.keys().map(String::as_str).collect();
    (!names.is_empty()).then(|| names.join(", "))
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

/// What people call a Flatpak app: `org.gimp.GIMP` is GIMP, and `org.telegram.desktop` is telegram.
pub(crate) fn boxed_name(id: &str) -> Option<String> {
    let mut parts = id.split('.').skip(1).collect::<Vec<_>>();
    let is_general = |part: &str| ["desktop", "app", "client"].iter().any(|word| part.eq_ignore_ascii_case(word));
    if parts.len() > 1 && parts.last().is_some_and(|last| is_general(last)) {
        parts.pop();
    }
    parts.last().filter(|last| !last.is_empty()).map(|last| (*last).to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn flatpak_apps_go_by_their_own_name() {
        for (id, name) in [("org.gimp.GIMP", "GIMP"), ("org.telegram.desktop", "telegram"), ("com.example.App", "example"), ("org.mozilla.firefox", "firefox")]
        {
            assert_eq!(boxed_name(id).as_deref(), Some(name));
        }
        assert_eq!([boxed_name("painter"), boxed_name("org.")], [None, None]);
    }

    use super::*;
    #[cfg(unix)]
    use crate::sys::link as symlink;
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
    fn a_browser_keeps_the_engine_it_uses() {
        let dir = tempfile::tempdir().unwrap();
        let contents = dir.path().join("Browser.app/Contents");
        let versions = contents.join("Frameworks/Browser Framework.framework/Versions");
        let engines = ["9.0.1", "10.0.2", "10.0.3", "Current"].map(|v| versions.join(v));
        engines.iter().for_each(|e| fs::create_dir_all(e).unwrap());
        let old = || engines.iter().map(|e| is_old_engine(e)).collect::<Vec<_>>();
        assert_eq!(old(), [false; 4], "nobody knows which one is needed");
        let says = |short: &str, long: &str| {
            let info = plist::Dictionary::from_iter([("CFBundleShortVersionString", short), ("CFBundleVersion", long)]);
            plist::Value::Dictionary(info).to_file_xml(contents.join("Info.plist")).unwrap();
        };
        says("10.0", "10.0.2");
        assert_eq!(old(), [true, false, false, false], "a newer one waits for the next start");
        says("10.0.3", "77");
        assert_eq!(old(), [true, true, false, false]);
        says("11.0", "11.0.1");
        assert_eq!(old(), [false; 4], "its own engine isn't here");
    }

    #[test]
    fn only_a_newer_version_of_the_same_supersedes() {
        let dir = tempfile::tempdir().unwrap();
        let all = ["WebStorm2025.2", "WebStorm2025.10", "PhpStorm2025.1", "Toolbox", "2.1.9", "2.1.10"].map(|n| dir.path().join(n));
        all.iter().for_each(|p| fs::create_dir(p).unwrap());
        fs::write(dir.path().join("PhpStorm2026.1"), "not a folder").unwrap();
        assert_eq!(all.iter().map(|p| is_superseded(p)).collect::<Vec<_>>(), [true, false, false, false, true, false]);
    }

    #[test]
    fn a_folder_is_left_alone_when_all_of_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("setup");
        fs::create_dir_all(folder.join("inner")).unwrap();
        fs::write(folder.join("inner/file"), "x").unwrap();
        let day = |n: u64| crate::history::now() + n * 24 * 60 * 60;
        assert_eq!([0, 6, 8].map(|n| is_left_alone(&folder, day(n))), [false, false, true]);
        // An archive gives its files their old dates, but they are new here.
        let old = std::time::SystemTime::now() - Duration::from_secs(400 * 24 * 60 * 60);
        crate::sys::date(&folder.join("inner/file"), fs::FileTimes::new().set_modified(old));
        assert!(!is_left_alone(&folder, day(0)) && is_left_alone(&folder, day(8)));
        let soon = std::time::SystemTime::now() + Duration::from_secs(5 * 24 * 60 * 60);
        crate::sys::date(&folder.join("inner/file"), fs::FileTimes::new().set_modified(soon));
        assert!(!is_left_alone(&folder, day(8)), "one new file is enough");
        assert!(!is_left_alone(&dir.path().join("gone"), day(8)));
    }

    #[test]
    fn a_version_is_outrun_by_a_newer_one_with_its_updater() {
        let dir = tempfile::tempdir().unwrap();
        for version in ["app-1.0.9", "app-1.0.10", "app-data"] {
            fs::create_dir(dir.path().join(version)).unwrap();
        }
        let outrun = || ["app-1.0.9", "app-1.0.10", "app-data"].map(|v| is_outrun(&dir.path().join(v)));
        assert_eq!(outrun(), [false; 3], "nobody knows who put them there");
        fs::write(dir.path().join("Update.exe"), "x").unwrap();
        assert_eq!(outrun(), [true, false, false]);
    }

    #[test]
    fn a_download_is_given_up_after_a_week() {
        let dir = tempfile::tempdir().unwrap();
        let (file, folder) = (dir.path().join("film.crdownload"), dir.path().join("film.download"));
        fs::write(&file, "half").unwrap();
        fs::create_dir(&folder).unwrap();
        let day = |n: u64| crate::history::now() + n * 24 * 60 * 60;
        assert_eq!([0, 6, 8].map(|n| is_given_up(&file, day(n))), [false, false, true]);
        assert!(is_given_up(&folder, day(8)));
        fs::write(folder.join("film"), "still coming").unwrap();
        crate::sys::date(&folder.join("film"), fs::FileTimes::new().set_modified(std::time::SystemTime::now() + Duration::from_secs(5 * 24 * 60 * 60)));
        assert!(!is_given_up(&folder, day(8)));
    }

    #[test]
    fn a_film_that_may_be_shown_stays() {
        let dir = tempfile::tempdir().unwrap();
        let (films, store) = (dir.path().join("aerials"), dir.path().join("Store"));
        let names = || ["AB-1", "CD-2", "EF-3"].map(|id| spare_film(&films.join("videos").join(id).with_extension("mov")));
        fs::create_dir_all(films.join("manifest")).unwrap();
        fs::create_dir_all(&store).unwrap();
        fs::write(
            films.join("manifest/entries.json"),
            r#"{"assets": [{"id": "AB-1", "accessibilityLabel": "Desert", "categories": ["LAND"]}, {"id": "CD-2", "accessibilityLabel": "Golden Gate", "categories": ["CITY"]}]}"#,
        )
        .unwrap();
        assert_eq!(names(), [None, None, None], "nobody knows what is chosen");
        let choose = |provider: &str, name: &str| {
            let mut packed = Vec::new();
            plist::Value::Dictionary(plist::Dictionary::from_iter([("assetID", name)])).to_writer_binary(&mut packed).unwrap();
            let choice = plist::Dictionary::from_iter([("Provider", plist::Value::from(provider)), ("Configuration", plist::Value::Data(packed))]);
            let by_macos = plist::Dictionary::from_iter([("Provider", "default")]);
            let all = plist::Dictionary::from_iter([("Displays", plist::Value::Array(vec![choice.into()])), ("SystemDefault", by_macos.into())]);
            plist::Value::Dictionary(all).to_file_binary(store.join("Index.plist")).unwrap();
        };
        let (desert, gate) = (Some("Desert".to_owned()), Some("Golden Gate".to_owned()));
        choose("com.apple.wallpaper.choice.aerials", "ab-1");
        assert_eq!(names(), [None, gate, None]);
        choose("com.apple.wallpaper.choice.aerials", "CITY");
        assert_eq!(names(), [desert, None, None], "one of a group is shown after the other");
        choose("default", "");
        assert_eq!(names(), [None, None, None], "macOS chose one itself");
    }

    #[test]
    fn npx_folders_go_by_their_tool() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(npx_tool(dir.path()), None);
        fs::write(dir.path().join("package.json"), r#"{"dependencies": {"cowsay": "^1.6.0"}}"#).unwrap();
        assert_eq!(npx_tool(dir.path()).as_deref(), Some("cowsay"));
    }

    #[cfg(unix)]
    #[test]
    fn a_package_keeps_the_version_in_use_and_newer_ones() {
        let dir = tempfile::tempdir().unwrap();
        let brew = crate::sys::real(dir.path()).unwrap();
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
