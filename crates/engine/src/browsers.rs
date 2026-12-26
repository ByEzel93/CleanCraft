//! What browsers remember about their person. Each kind goes to the Trash as whole files, so it can be put back. What
//! shares a database with other things is taken out of a copy, which then trades places with the database.
use crate::apps::{Parts, Piece};
use crate::cleanup::{Item, usage};
use crate::machine::{Machine, Places, ask, ask_long, opened};
use crate::progress::Progress;
use crate::protection::About;
use crate::remove::{Bench, FileId, RemoveError};
use crate::startup::WorkError;
use crate::walk::{Usage, Walker};
use cleancraft_core::apps::Holds;
use cleancraft_core::protection::{BROWSERS, Browser, Cut, Family, Trace, Trail};
use cleancraft_core::{Category, Safety};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) fn profiles(browser: &Browser, home: &Path) -> Vec<PathBuf> {
    let folder = home.join("Library/Application Support").join(browser.folder);
    let mut all: Vec<PathBuf> = match browser.family {
        Family::Safari => vec![home.to_path_buf()],
        Family::Chromium => std::iter::once(folder.clone()).chain(opened(&folder)).filter(|p| p.join("Preferences").is_file()).collect(),
        Family::Firefox => opened(&folder.join("Profiles")).filter(|p| p.is_dir()).collect(),
    };
    all.retain(|p| crate::sys::real(p).is_ok_and(|real| real == *p));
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

/// The files of a trail in a profile, whether they are there or not.
fn files_of(trail: &Trail, profile: &Path) -> Vec<PathBuf> {
    let files = |file: &&'static str| match file.strip_suffix("/http*") {
        Some(folder) => opened(&profile.join(folder)).filter(|p| p.file_name().is_some_and(|n| n.as_encoded_bytes().starts_with(b"http"))).collect(),
        None => with_journals(&profile.join(file)).collect::<Vec<_>>(),
    };
    trail.files.iter().flat_map(files).collect()
}

fn item(browser: &'static Browser, trail: &Trail, profiles: &[PathBuf], machine: &Machine, walker: &Walker) -> Option<Item> {
    let mut pieces: Vec<(Piece, Usage)> = Vec::new();
    let mut tables: Vec<PathBuf> = Vec::new();
    let mut used = 0;
    for profile in profiles {
        let before = pieces.len();
        for path in files_of(trail, profile) {
            let Some(meta) = path.symlink_metadata().ok().filter(|m| m.is_file() || m.is_dir()) else { continue };
            let usage = usage(&path, &meta, walker);
            if let (true, Some(root), Ok(id)) = (usage.files > 0, path.parent(), FileId::of(&path)) {
                pieces.push((Piece { root: root.to_path_buf(), id, bytes: usage.bytes, holds: Holds::Data, path }, usage));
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

/// Something a browser remembers in one database with other things.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scrap {
    pub browser: &'static Browser,
    pub trace: Trace,
    pub entries: u64,
    /// How many of its profiles have some.
    pub profiles: usize,
    pub in_use: bool,
}

/// The databases of a cut that are there, with the number of rows.
fn holding(cut: &Cut, profiles: &[PathBuf]) -> Vec<(PathBuf, u64)> {
    let count = |profile: &PathBuf| {
        let file = profile.join(cut.file);
        Some((entries(&file, cut.rows).filter(|n| *n > 0 && file.is_file())?, file))
    };
    profiles.par_iter().filter_map(count).map(|(n, file)| (file, n)).collect()
}

fn is_open(browser: &Browser, profiles: &[PathBuf], machine: &Machine) -> bool {
    machine.runs(browser.id) || profiles.iter().any(|p| machine.holds_profile(p))
}

pub(crate) fn scraps(places: &Places, machine: &Machine) -> Vec<Scrap> {
    let look = |browser: &'static Browser| {
        let profiles = profiles(browser, &places.home);
        let in_use = is_open(browser, &profiles, machine);
        let scrap = |cut: &Cut| {
            let found = holding(cut, &profiles);
            let entries = found.iter().map(|f| f.1).sum();
            (entries > 0).then_some(Scrap { browser, trace: cut.trace, entries, profiles: found.len(), in_use })
        };
        browser.cuts().iter().filter_map(scrap).collect::<Vec<_>>()
    };
    BROWSERS.par_iter().flat_map_iter(look).collect()
}

/// Takes one kind of trace out of a browser's databases. What they were goes to the Trash.
pub(crate) fn erase(browser: &Browser, trace: Trace, places: &Places, machine: &Machine, progress: &Progress) -> Result<(), WorkError> {
    let profiles = profiles(browser, &places.home);
    if is_open(browser, &profiles, machine) {
        return Err(WorkError::AppIsOpen);
    }
    let cut = browser.cuts().iter().find(|c| c.trace == trace).ok_or(WorkError::Unfinished)?;
    holding(cut, &profiles).iter().try_for_each(|(file, _)| erase_in(file, cut, progress))
}

/// Whether something waits beside a database that isn't written into it yet.
fn waits(file: &Path) -> bool {
    let waits = |f: PathBuf| f.metadata().is_ok_and(|m| m.len() > 0) && !f.to_string_lossy().ends_with("-shm");
    with_journals(file).skip(1).any(waits)
}

fn erase_in(file: &Path, cut: &Cut, progress: &Progress) -> Result<(), WorkError> {
    let gone = |_| WorkError::File(RemoveError::Gone);
    let id = FileId::of(file).map_err(gone)?;
    // The browser ended before it wrote everything into the database. It does that when it is opened again.
    if waits(file) {
        return Err(WorkError::AppIsOpen);
    }
    let bench = Bench::new(file).map_err(WorkError::File)?;
    std::fs::copy(file, &bench.copy).map_err(|e| WorkError::File(RemoveError::System(e.to_string())))?;
    let copy = bench.copy.to_str().ok_or(WorkError::Unfinished)?;
    let sql = format!("PRAGMA journal_mode=DELETE; BEGIN; {} COMMIT; VACUUM;", cut.sql);
    let well = ask_long("/usr/bin/sqlite3", &["-bail", copy, &sql], Duration::from_secs(5 * 60), progress).is_some_and(|a| a.0);
    if !well || waits(&bench.copy) || entries(&bench.copy, cut.rows) != Some(0) {
        return Err(WorkError::Unfinished);
    }
    bench.tidy().map_err(WorkError::File)?;
    bench.swap(file, file.parent().ok_or(WorkError::Unfinished)?, id).map_err(WorkError::File)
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
    use std::fs;

    fn put(home: &Path, file: &str, bytes: usize) {
        let path = home.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![1; bytes]).unwrap();
    }

    #[cfg(unix)]
    fn found(home: &Path, machine: &Machine) -> Vec<(String, Trace, usize, Option<u64>, bool)> {
        let items = scan(&Places::of(home.to_path_buf()), machine, &Walker::default());
        let tell = |i: Item| match i.parts.unwrap().about {
            Some(About::Trace { trace, profiles, entries, .. }) => (i.label, trace, profiles, entries, i.in_use),
            other => panic!("{other:?}"),
        };
        items.into_iter().map(tell).collect()
    }

    #[cfg(unix)]
    #[test]
    fn adds_up_the_profiles_of_a_browser() {
        let t = tempfile::tempdir().unwrap();
        let home = crate::sys::real(t.path()).unwrap();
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
            ("Chrome".to_owned(), Trace::Passwords, 2, None, false),
            // Not a real database, so nobody can count.
            ("Firefox".to_owned(), Trace::Cookies, 1, None, false),
        ];
        assert_eq!(found(&home, &Machine::default()), want);
        let mut machine = Machine::default();
        machine.add_app(Some("com.google.Chrome"), None);
        assert_eq!(found(&home, &machine).iter().map(|f| f.4).collect::<Vec<_>>(), [true, true, true, false]);
    }

    #[cfg(unix)]
    fn sql(file: &Path, text: &str) -> String {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let (well, answer) = ask("/usr/bin/sqlite3", &[file.to_str().unwrap(), text]).unwrap();
        assert!(well, "{text}");
        answer.trim().to_owned()
    }

    #[cfg(unix)]
    #[test]
    fn takes_one_kind_out_of_a_database() {
        let t = tempfile::tempdir().unwrap();
        let places = Places::of(crate::sys::real(t.path()).unwrap());
        let brave = places.home.join("Library/Application Support/BraveSoftware/Brave-Browser/Default");
        put(&brave, "Preferences", 10);
        put(&brave, "IndexedDB/https_example.org_0.indexeddb.leveldb/1", 5000);
        put(&brave, "IndexedDB/chrome-extension_abc_0.indexeddb.leveldb/1", 5000);
        let history = brave.join("History");
        sql(
            &history,
            "CREATE TABLE downloads(a); CREATE TABLE downloads_slices(a); CREATE TABLE downloads_url_chains(a); CREATE TABLE urls(a);
                       CREATE TABLE keyword_search_terms(a); INSERT INTO downloads VALUES (1),(2); INSERT INTO urls VALUES (1),(2),(3);",
        );
        let zen = places.home.join("Library/Application Support/zen/Profiles/a.default/places.sqlite");
        sql(
            &zen,
            "PRAGMA journal_mode=WAL; CREATE TABLE moz_places(id, visit_count, last_visit_date, typed, foreign_count, origin_id);
                   CREATE TABLE moz_historyvisits(place_id); CREATE TABLE moz_inputhistory(a); CREATE TABLE moz_origins(id);
                   CREATE TABLE moz_annos(place_id, anno_attribute_id); CREATE TABLE moz_anno_attributes(id, name);
                   INSERT INTO moz_places VALUES (1, 4, 9, 1, 0, 1), (2, 5, 9, 1, 1, 2); INSERT INTO moz_origins VALUES (1), (2);
                   INSERT INTO moz_historyvisits VALUES (1), (1), (2);",
        );

        let machine = Machine::default();
        let found: Vec<_> = scraps(&places, &machine).into_iter().map(|s| (s.browser.name, s.trace, s.entries, s.profiles)).collect();
        assert_eq!(found, [("Brave", Trace::Downloads, 2, 1), ("Zen", Trace::History, 3, 1)]);
        let sites = scan(&places, &machine, &Walker::default());
        let sites = sites.iter().find(|i| matches!(i.parts.as_ref().unwrap().about, Some(About::Trace { trace: Trace::Sites, .. }))).unwrap();
        assert!(sites.path.ends_with("https_example.org_0.indexeddb.leveldb") && sites.with().is_empty(), "extensions keep theirs");

        let browser = |name: &str| BROWSERS.iter().find(|b| b.name == name).unwrap();
        let progress = Progress::default();
        let mut open = Machine::default();
        open.add_app(Some("com.brave.Browser"), None);
        assert_eq!(erase(browser("Brave"), Trace::Downloads, &places, &open, &progress), Err(WorkError::AppIsOpen));
        fs::write(brave.join("History-wal"), "x").unwrap();
        assert_eq!(erase(browser("Brave"), Trace::Downloads, &places, &machine, &progress), Err(WorkError::AppIsOpen));
        fs::remove_file(brave.join("History-wal")).unwrap();
        assert_eq!(sql(&history, "SELECT count(*) FROM downloads"), "2");
        assert_eq!(erase(browser("Brave"), Trace::Downloads, &places, &machine, &progress), Ok(()));
        assert_eq!(sql(&history, "SELECT count(*) FROM downloads; SELECT count(*) FROM urls"), "0\n3");
        // The page with a bookmark stays.
        assert_eq!(erase(browser("Zen"), Trace::History, &places, &machine, &progress), Ok(()));
        assert_eq!(sql(&zen, "SELECT id, visit_count FROM moz_places; SELECT id FROM moz_origins; SELECT count(*) FROM moz_historyvisits"), "2|0\n2\n0");
        assert!(scraps(&places, &machine).is_empty());
    }

    #[test]
    fn an_open_browser_keeps_its_data() {
        let t = tempfile::tempdir().unwrap();
        let home = crate::sys::real(t.path()).unwrap();
        put(&home, "Library/Safari/History.db", 9000);
        let items = scan(&Places::of(home.clone()), &Machine::default(), &Walker::default());
        assert!(items.len() == 1 && items[0].removable() && !items[0].selected_by_default());
        // It was opened after the scan.
        let mut machine = Machine::default();
        machine.add_app(Some("com.apple.Safari"), Some("Safari"));
        let out = clean(items, &machine, "", &Progress::default());
        assert!(out.moved.is_empty() && out.failed.len() == 1 && home.join("Library/Safari/History.db").exists());
        let items = scan(&Places::of(home), &machine, &Walker::default());
        assert!(!items[0].removable());
    }

    #[test]
    fn addresses_have_no_marks_of_their_own() {
        assert_eq!(address(Path::new("/a b/ö?#%.db")).unwrap(), "/a%20b/%C3%B6%3F%23%25.db");
    }
}
