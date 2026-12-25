//! What browsers remember about their person. Each kind goes to the Trash as whole files, so it can be put back.
use crate::apps::{Parts, Piece};
use crate::cleanup::{Item, usage};
use crate::machine::{Machine, Places, ask, opened};
use crate::protection::About;
use crate::remove::FileId;
use crate::walk::{Usage, Walker};
use cleancraft_core::protection::{BROWSERS, Browser, Family, Trail};
use cleancraft_core::{Category, Safety};
use rayon::prelude::*;
use std::path::{Path, PathBuf};

fn profiles(browser: &Browser, home: &Path) -> Vec<PathBuf> {
    let folder = home.join("Library/Application Support").join(browser.folder);
    let mut all: Vec<PathBuf> = match browser.family {
        Family::Safari => vec![home.to_path_buf()],
        Family::Chromium => std::iter::once(folder.clone()).chain(opened(&folder)).filter(|p| p.join("Preferences").is_file()).collect(),
        Family::Firefox => opened(&folder.join("Profiles")).filter(|p| p.is_dir()).collect(),
    };
    all.retain(|p| p.canonicalize().is_ok_and(|real| real == *p));
    all
}

/// A database lies beside what wasn't written into it yet.
fn with_journals(file: &Path) -> impl Iterator<Item = PathBuf> {
    ["", "-wal", "-shm", "-journal"].into_iter().filter_map(move |end| {
        let mut name = file.file_name()?.to_owned();
        name.push(end);
        Some(file.with_file_name(name))
    })
}

/// A file as SQLite wants it in an address.
pub(crate) fn address(file: &Path) -> Option<String> {
    let plain = |b: u8| if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") };
    Some(file.to_str()?.bytes().map(plain).collect())
}

/// How many entries a table has. The browser may be writing: this neither waits nor leaves anything behind.
fn entries(file: &Path, table: &str) -> Option<u64> {
    let (ok, text) = ask("/usr/bin/sqlite3", &["-readonly", &format!("file:{}?immutable=1", address(file)?), &format!("SELECT count(*) FROM {table}")])?;
    text.trim().parse().ok().filter(|_| ok)
}

fn item(browser: &'static Browser, trail: &Trail, profiles: &[PathBuf], machine: &Machine, walker: &Walker) -> Option<Item> {
    let mut pieces: Vec<(Piece, Usage)> = Vec::new();
    let mut tables: Vec<PathBuf> = Vec::new();
    let mut used = 0;
    for profile in profiles {
        let before = pieces.len();
        for path in trail.files.iter().flat_map(|f| with_journals(&profile.join(f)).collect::<Vec<_>>()) {
            let Some(meta) = path.symlink_metadata().ok().filter(|m| m.is_file() || m.is_dir()) else { continue };
            let usage = usage(&path, &meta, walker);
            if let (true, Some(root), Ok(id)) = (usage.files > 0, path.parent(), FileId::of(&path)) {
                pieces.push((Piece { root: root.to_path_buf(), id, bytes: usage.bytes, path }, usage));
            }
        }
        used += usize::from(pieces.len() > before);
        tables.extend(trail.table.iter().filter_map(|(files, _)| files.iter().map(|f| profile.join(f)).find(|p| p.is_file())));
    }
    let sum = pieces.iter().fold(Usage::default(), |sum, (_, u)| sum.merge(*u));
    let entries = trail.table.filter(|_| !tables.is_empty()).and_then(|(_, table)| tables.par_iter().map(|file| entries(file, table)).sum::<Option<u64>>());
    if sum.bytes == 0 || entries == Some(0) {
        return None;
    }
    let in_use = machine.runs(browser.id) || profiles.iter().any(|p| machine.holds_profile(p)) || pieces.iter().any(|(p, _)| machine.uses(&p.path));
    pieces.sort_by_key(|(p, _)| std::cmp::Reverse(p.bytes));
    let mut pieces = pieces.into_iter().map(|p| p.0);
    let first = pieces.next()?;
    Some(Item {
        label: browser.name.to_owned(),
        category: Category::BrowserData,
        // Without cookies people have to sign in everywhere again, and nobody else can tell what they still need.
        safety: Safety::Review,
        in_use,
        usage: sum,
        path: first.path,
        root: first.root,
        id: first.id,
        kept: None,
        last_used: None,
        picture: None,
        parts: Some(Box::new(Parts {
            with: pieces.collect(),
            about: Some(About::Trace { browser, trace: trail.trace, profiles: used, entries }),
            ..Parts::default()
        })),
    })
}

/// One item for each browser and kind, in the order of [`BROWSERS`].
pub(crate) fn scan(places: &Places, machine: &Machine, walker: &Walker) -> Vec<Item> {
    let look = |browser: &'static Browser| {
        let profiles = profiles(browser, &places.home);
        browser.trails().iter().filter_map(|t| item(browser, t, &profiles, machine, walker)).collect::<Vec<_>>()
    };
    BROWSERS.par_iter().flat_map_iter(look).collect()
}

/// Whether the browser was opened since the scan.
pub(crate) fn reopened(item: &Item, machine: &Machine) -> bool {
    let Some(About::Trace { browser, .. }) = item.parts.as_ref().and_then(|p| p.about.as_ref()) else { return false };
    machine.runs(browser.id) || machine.holds_profile(&item.root) || item.with().iter().any(|p| machine.uses(&p.path) || machine.holds_profile(&p.root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::clean;
    use crate::progress::Progress;
    use cleancraft_core::protection::Trace;
    use std::fs;

    fn put(home: &Path, file: &str, bytes: usize) {
        let path = home.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![1; bytes]).unwrap();
    }

    fn found(home: &Path, machine: &Machine) -> Vec<(String, Trace, usize, Option<u64>, bool)> {
        let items = scan(&Places::of(home.to_path_buf()), machine, &Walker::default());
        let tell = |i: Item| match i.parts.unwrap().about {
            Some(About::Trace { trace, profiles, entries, .. }) => (i.label, trace, profiles, entries, i.in_use),
            other => panic!("{other:?}"),
        };
        items.into_iter().map(tell).collect()
    }

    #[test]
    fn adds_up_the_profiles_of_a_browser() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().canonicalize().unwrap();
        let chrome = "Library/Application Support/Google/Chrome";
        for profile in ["Default", "Profile 1"] {
            put(&home, &format!("{chrome}/{profile}/Preferences"), 10);
            put(&home, &format!("{chrome}/{profile}/Login Data"), 9000);
            put(&home, &format!("{chrome}/{profile}/Sessions/Tabs_1"), 5000);
            let file = home.join(chrome).join(profile).join("History");
            let made = ask("/usr/bin/sqlite3", &[file.to_str().unwrap(), "CREATE TABLE urls(u); INSERT INTO urls VALUES (1),(2),(3);"]);
            assert!(made.unwrap().0);
        }
        // No profile of a browser.
        put(&home, &format!("{chrome}/Crash Reports/History"), 5000);
        put(&home, "Library/Application Support/Firefox/Profiles/a.default/cookies.sqlite", 7000);
        put(&home, "Library/Application Support/Firefox/Profiles/a.default/cookies.sqlite-wal", 7000);
        put(&home, "Library/Application Support/Firefox/Profiles/a.default/places.sqlite", 7000);

        let want = [
            ("Chrome".to_owned(), Trace::History, 2, Some(6), false),
            ("Chrome".to_owned(), Trace::Tabs, 2, None, false),
            // Not a real database, so nobody can count.
            ("Firefox".to_owned(), Trace::Cookies, 1, None, false),
        ];
        assert_eq!(found(&home, &Machine::default()), want);
        let mut machine = Machine::default();
        machine.add_app(Some("com.google.Chrome"), None);
        assert_eq!(found(&home, &machine).iter().map(|f| f.4).collect::<Vec<_>>(), [true, true, false]);
    }

    #[test]
    fn an_open_browser_keeps_its_data() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().canonicalize().unwrap();
        put(&home, "Library/Safari/History.db", 9000);
        let items = scan(&Places::of(home.clone()), &Machine::default(), &Walker::default());
        assert!(items.len() == 1 && items[0].removable() && !items[0].selected_by_default());
        // It was opened after the scan.
        let mut machine = Machine::default();
        machine.add_app(Some("com.apple.Safari"), Some("Safari"));
        let out = clean(items, &machine, &Progress::default());
        assert!(out.moved.is_empty() && out.failed.len() == 1 && home.join("Library/Safari/History.db").exists());
        let items = scan(&Places::of(home), &machine, &Walker::default());
        assert!(!items[0].removable());
    }

    #[test]
    fn addresses_have_no_marks_of_their_own() {
        assert_eq!(address(Path::new("/a b/ö?#%.db")).unwrap(), "/a%20b/%C3%B6%3F%23%25.db");
    }
}
