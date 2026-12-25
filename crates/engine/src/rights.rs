//! What macOS lets apps do: the list behind "Privacy & Security" in System Settings.
use crate::apps;
use crate::machine::{Places, ask};
use cleancraft_core::is_apple;
use cleancraft_core::protection::Right;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::NSString;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What one app may do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub name: String,
    /// Its bundle id, or the path of a program without one.
    pub client: String,
    pub app: Option<PathBuf>,
    pub rights: Vec<Right>,
    /// Whether it can be taken back from here. The others are in System Settings.
    pub free: bool,
}

/// macOS 26 and older keep what was allowed for one person in their home folder. Newer ones keep that to themselves.
const LIST: &str = "Library/Application Support/com.apple.TCC/TCC.db";

/// Service, app, and whether the app is known by its path, for all that is allowed.
fn read(list: &Path) -> Vec<(Right, String, bool)> {
    let Some(path) = list.to_str().filter(|_| list.exists()) else { return Vec::new() };
    let question = "SELECT service, client_type, client FROM access WHERE auth_value IN (2, 3)";
    let text = ask("/usr/bin/sqlite3", &["-readonly", "-separator", "\t", path, question]).unwrap_or_default().1;
    let line = |line: &str| {
        let mut parts = line.splitn(3, '\t');
        let (service, kind) = (parts.next()?, parts.next()?);
        Some((Right::of(service)?, parts.next()?.to_owned(), kind == "1"))
    };
    text.lines().filter_map(line).collect()
}

fn lists(places: &Places) -> Vec<PathBuf> {
    let own = [places.home.join(LIST)];
    own.into_iter().chain(places.is_real().then(|| Path::new("/").join(LIST))).collect()
}

/// Whether the list for this person alone can be read.
pub(crate) fn is_personal(places: &Places) -> bool {
    std::fs::File::open(places.home.join(LIST)).is_ok()
}

fn place_of(id: &str) -> Option<PathBuf> {
    let url = NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(id))?;
    Some(PathBuf::from(url.path()?.to_string()))
}

/// Every app that was allowed something, those that may do the most first.
pub(crate) fn scan(places: &Places) -> Vec<Grant> {
    let mut all: BTreeMap<(String, bool), Vec<Right>> = BTreeMap::new();
    for (right, client, by_path) in lists(places).iter().flat_map(|l| read(l)) {
        // Apple's own parts aren't a person's choice.
        if !is_apple(&client) && !client.starts_with("/System/") && !client.starts_with("/usr/libexec/") {
            all.entry((client, by_path)).or_default().push(right);
        }
    }
    let known = if all.is_empty() { Vec::new() } else { apps::list(places) };
    let grant = |((client, by_path), mut rights): ((String, bool), Vec<Right>)| {
        rights.sort();
        rights.dedup();
        let app = if by_path {
            Some(PathBuf::from(&client)).filter(|p| p.exists())
        } else {
            let known = known.iter().find(|a| a.id.eq_ignore_ascii_case(&client)).map(|a| a.path.clone());
            known.or_else(|| place_of(&client).filter(|_| places.is_real()))
        };
        let name = app.as_deref().unwrap_or(Path::new(&client));
        let name = if by_path {
            name.file_name()
        } else if app.is_some() {
            name.file_stem()
        } else {
            Some(name.as_os_str())
        };
        let name = name.unwrap_or_default().to_string_lossy().into_owned();
        // `tccutil` only knows apps that are there.
        Grant { name, free: !by_path && app.is_some(), client, app, rights }
    };
    let mut grants: Vec<Grant> = all.into_iter().map(grant).collect();
    grants.sort_by(|a, b| b.rights.len().cmp(&a.rights.len()).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    grants
}

/// Makes macOS forget what it allowed an app. The app has to ask again. Looks whether that worked.
pub(crate) fn revoke(client: &str, rights: &[Right], places: &Places) -> bool {
    for right in rights {
        let _ = ask("/usr/bin/tccutil", &["reset", right.service(), client]);
    }
    !lists(places).iter().flat_map(|l| read(l)).any(|(right, left, _)| left == client && rights.contains(&right))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn lists_what_apps_may_do() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().canonicalize().unwrap();
        let app = home.join("Applications/Caller.app");
        fs::create_dir_all(app.join("Contents")).unwrap();
        let info = "<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>org.example.Caller</string></dict></plist>";
        fs::write(app.join("Contents/Info.plist"), info).unwrap();
        let list = home.join(LIST);
        fs::create_dir_all(list.parent().unwrap()).unwrap();
        let rows = [
            ("Microphone", "org.example.Caller", 0, 2),
            ("Camera", "org.example.Caller", 0, 2),
            ("Photos", "org.example.Caller", 0, 0),
            ("Camera", "org.example.gone", 0, 2),
            ("Accessibility", "/opt/tools/helper", 1, 2),
            ("Camera", "com.apple.FaceTime", 0, 2),
            ("SomethingNew", "org.example.Caller", 0, 2),
        ];
        let rows: Vec<_> = rows.iter().map(|(s, c, t, v)| format!("('kTCCService{s}','{c}',{t},{v})")).collect();
        let make = format!("CREATE TABLE access(service, client, client_type, auth_value); INSERT INTO access VALUES {};", rows.join(","));
        assert!(ask("/usr/bin/sqlite3", &[list.to_str().unwrap(), &make]).unwrap().0);

        let grants = scan(&Places::of(home));
        let seen: Vec<_> = grants.iter().map(|g| (g.name.as_str(), g.rights.as_slice(), g.free)).collect();
        let want: [(&str, &[Right], bool); 3] =
            [("Caller", &[Right::Camera, Right::Microphone], true), ("helper", &[Right::Accessibility], false), ("org.example.gone", &[Right::Camera], false)];
        assert_eq!(seen, want);
    }
}
