//! Module 4, My Clutter: goes through a person's own files. Scanning never changes anything on disk.
//! Each file is listed once, though more than one thing may be true of it.
use crate::album::{Album, Asset, Library};
use crate::apps::Parts;
use crate::cleanup::{Item, Kept, Report, usage};
use crate::machine::{Machine, Places, last_used};
use crate::photos::{self, Alike};
use crate::projects;
use crate::protection::About;
use crate::remove::FileId;
use crate::twins::{self, Loose, Twin};
use crate::walk::{Kind, Usage, Walker, list_dir};
use crate::worktrees;
use cleancraft_core::clutter::{APP_FOLDERS, CLOSED_FOLDERS, Ground, LARGE, OPEN_FOLDERS, ground, is_closed, is_part, is_picture, is_screenshot, is_seen};
use cleancraft_core::{Category, Safety};
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::ffi::CStr;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// A file worth a look.
struct Found {
    path: PathBuf,
    usage: Usage,
    len: u64,
    /// Its room on disk isn't its own.
    shared: bool,
    /// It lies somewhere in a project, or an app keeps it.
    built: bool,
}

impl Found {
    fn name(&self) -> Option<&str> {
        self.path.file_name()?.to_str()
    }
}

struct Scan<'a> {
    home: &'a Path,
    machine: &'a Machine,
    walker: &'a Walker,
    /// Folders that tools can fill again. They are listed as a whole.
    builds: BTreeSet<PathBuf>,
}

/// What is already offered, and what stays because something else is.
#[derive(Default)]
struct Listed {
    items: BTreeSet<PathBuf>,
    kept: BTreeSet<PathBuf>,
}

impl Listed {
    /// Whether this file or folder is listed, by itself or with a folder it lies in.
    fn has(&self, path: &Path) -> bool {
        self.kept.contains(path) || path.ancestors().any(|a| self.items.contains(a))
    }
}

#[derive(Default)]
struct Files {
    found: Vec<Found>,
    blocked: Vec<PathBuf>,
}

impl Files {
    fn merge(mut self, mut other: Self) -> Self {
        // The longer list takes in the shorter one.
        if self.found.len() < other.found.len() {
            std::mem::swap(&mut self, &mut other);
        }
        self.found.append(&mut other.found);
        self.blocked.append(&mut other.blocked);
        self
    }
}

impl Scan<'_> {
    /// Collects the files of some size below `folder`. Stays on one volume and never follows symlinks.
    fn gather(&self, folder: &Path, built: bool) -> Files {
        let mut files = Files::default();
        if self.walker.progress.is_stopped() {
            return files;
        }
        let inside = folder.strip_prefix(self.home).ok().and_then(Path::to_str);
        if inside.is_some_and(|f| CLOSED_FOLDERS.contains(&f)) || self.builds.contains(folder) {
            return files;
        }
        self.walker.progress.look_at(&folder.to_string_lossy());
        let mut here = Ground::Open;
        let mut folders = Vec::new();
        let listed = list_dir(folder, |e| {
            let Some(name) = e.name.to_str() else { return };
            here = here.max(ground(name));
            match e.kind {
                Kind::Dir if !e.is_mount && !is_closed(name) => folders.push(folder.join(name)),
                // A file that is only in the cloud takes no space here.
                Kind::File if e.len >= twins::SMALLEST && e.allocated > 0 && !name.starts_with('.') => {
                    let usage = Usage { bytes: e.allocated, files: 1, newest: e.modified, ..Usage::default() };
                    files.found.push(Found { path: folder.join(name), usage, len: e.len, shared: e.shares_room(), built });
                }
                _ => {}
            }
        });
        if matches!(listed, Err(e) if e.kind() == ErrorKind::PermissionDenied) {
            files.blocked.push(folder.to_path_buf());
        }
        if inside.is_some_and(|f| OPEN_FOLDERS.contains(&f)) {
            here = Ground::Open;
        }
        if here == Ground::Tool {
            return Files::default();
        }
        let built = built || here == Ground::Project || inside.is_some_and(|f| APP_FOLDERS.contains(&f));
        files.found.iter_mut().for_each(|f| f.built = built);
        folders.par_iter().map(|f| self.gather(f, built)).reduce(Files::default, Files::merge).merge(files)
    }

    fn item(&self, path: PathBuf, category: Category, usage: Usage) -> Option<Item> {
        Some(Item {
            root: self.home.to_path_buf(),
            label: path.file_name()?.to_str()?.to_owned(),
            category,
            safety: Safety::Review,
            in_use: self.machine.uses(&path),
            usage,
            id: FileId::of(&path).ok()?,
            kept: None,
            last_used: None,
            picture: None,
            parts: None,
            path,
        })
    }

    fn measure(&self, path: &Path) -> Option<Usage> {
        Some(usage(path, &path.symlink_metadata().ok()?, self.walker))
    }

    /// Extra copies. One lying loose in Downloads can go without asking when an equal file stays.
    fn copies(&self, files: &[Found], downloads: Option<&Path>) -> Vec<Item> {
        let progress = &self.walker.progress;
        let mut twins = downloads.and_then(|d| twins::folders(d, self.machine, progress).ok()).unwrap_or_default();
        let whole: BTreeSet<PathBuf> = twins.iter().map(|t| t.path.clone()).collect();
        let wanted = |f: &&Found| !f.shared && !f.name().is_none_or(is_part) && !f.path.ancestors().any(|a| whole.contains(a));
        let spare = |f: &Found| downloads.is_some_and(|d| f.path.starts_with(d));
        let all = files.iter().filter(wanted);
        let loose = all.map(|f| Loose { path: &f.path, len: f.len, modified: f.usage.newest, spare: spare(f), fixed: f.built });
        twins.extend(twins::files(loose, self.machine, progress));
        let item = |Twin { path, kept, kept_free, is_dir }: Twin| {
            let usage = self.measure(&path)?;
            if usage.bytes < twins::SMALLEST {
                return None;
            }
            let mut item = self.item(path, Category::Duplicates, usage)?;
            if !is_dir && item.path.parent() == downloads {
                item.safety = Safety::Safe;
            }
            item.kept = Some(Kept { id: FileId::of(&kept).ok()?, path: kept, picture: None, free: kept_free, usage: None });
            Some(item)
        };
        twins.into_par_iter().filter_map(item).collect()
    }

    /// Pictures that look like a better one, and all screenshots in Photos.
    fn similar(&self, pictures: Vec<(PathBuf, u64)>, album: &dyn Album) -> (Vec<Item>, Vec<Item>) {
        let (alike, assets) = photos::find(pictures, album, self.machine, &self.walker.progress);
        let usage = |a: &Asset| Usage { bytes: a.bytes, files: 1, newest: a.made, ..Usage::default() };
        let item = |Alike { path, picture, kept, kept_picture, flaw }| {
            let mut item = match assets.get(&path) {
                Some(asset) => pictured(asset, Category::SimilarPhotos, usage(asset)),
                None => {
                    let usage = self.measure(&path)?;
                    self.item(path, Category::SimilarPhotos, usage)?
                }
            };
            item.picture = Some(picture);
            item.kept = Some(match assets.get(&kept) {
                Some(best) => Kept { id: best.id, path: kept, picture: Some(kept_picture), free: !best.loved, usage: Some(usage(best)) },
                None => Kept { id: FileId::of(&kept).ok()?, path: kept, picture: Some(kept_picture), free: true, usage: None },
            });
            item.parts = flaw.map(|flaw| Box::new(Parts { about: Some(About::Shot(flaw)), ..Parts::default() }));
            Some(item)
        };
        let shots = assets.values().filter(|a| a.screenshot && !a.loved && a.bytes > 0);
        let shot = |a: &Asset| Item { last_used: Some(a.made), ..pictured(a, Category::Screenshots, usage(a)) };
        let shots = shots.map(shot).collect();
        (alike.into_iter().filter_map(item).collect(), shots)
    }

    /// Pictures and films of the screen, by the note macOS keeps at them or by their name. In a folder that came as a
    /// download they are a part of it.
    fn shots(&self, files: &[Found], downloads: &Path, listed: &Listed) -> Vec<Item> {
        const NOTE: &CStr = c"com.apple.metadata:kMDItemIsScreenCapture";
        let is_shot = |f: &Found| f.name().is_some_and(|n| is_screenshot(n) || is_seen(n) && note(&f.path, NOTE).is_some_and(|n| is_yes(&n)));
        let loose = |f: &Found| f.path.parent() == Some(downloads) || !f.path.starts_with(downloads);
        let wanted = |f: &&Found| !f.built && loose(f) && !listed.has(&f.path) && is_shot(f);
        let item = |f: &Found| Some(Item { last_used: Some(f.usage.newest), ..self.item(f.path.clone(), Category::Screenshots, f.usage)? });
        files.par_iter().filter(wanted).filter_map(item).collect()
    }

    /// What lies directly in Downloads, with the app that brought it. Large files have their own list.
    fn downloaded(&self, downloads: &Path, listed: &Listed) -> Vec<Item> {
        let mut paths = Vec::new();
        // Being unable to look into Downloads was noticed before.
        let _ = list_dir(downloads, |e| {
            let small = e.kind == Kind::Dir && !e.is_mount || e.kind == Kind::File && e.allocated < LARGE;
            if let Some(name) = e.name.to_str().filter(|n| small && !n.starts_with('.')) {
                paths.push(downloads.join(name));
            }
        });
        paths.retain(|p| !listed.has(p) && !listed.items.range(p.clone()..).next().is_some_and(|l| l.starts_with(p)));
        let used = last_used(&paths);
        let item = |(path, used): (PathBuf, i64)| {
            if self.walker.progress.is_stopped() {
                return None;
            }
            let usage = self.measure(&path).filter(|u| u.bytes > 0)?;
            let used = used.max(usage.newest);
            let by = brought_by(&path);
            let mut item = self.item(path, Category::OldDownloads, usage)?;
            item.last_used = Some(used);
            item.parts = by.map(|by| Box::new(Parts { about: Some(About::Brought(by)), ..Parts::default() }));
            Some(item)
        };
        paths.into_par_iter().zip(used).filter_map(item).collect()
    }

    fn large(&self, files: &[Found], listed: &Listed) -> Vec<Item> {
        let wanted = |f: &&Found| f.usage.bytes >= LARGE && !listed.has(&f.path);
        let mut items: Vec<Item> = files.iter().filter(wanted).filter_map(|f| self.item(f.path.clone(), Category::LargeFiles, f.usage)).collect();
        let paths: Vec<PathBuf> = items.iter().map(|i| i.path.clone()).collect();
        for (item, used) in items.iter_mut().zip(last_used(&paths)) {
            item.last_used = Some(used.max(item.usage.newest));
        }
        items
    }
}

/// A picture in the Photos app.
fn pictured(asset: &Asset, category: Category, usage: Usage) -> Item {
    Item {
        label: asset.path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        root: asset.path.parent().unwrap_or(&asset.path).to_path_buf(),
        path: asset.path.clone(),
        category,
        safety: Safety::Review,
        in_use: false,
        usage,
        id: asset.id,
        kept: None,
        last_used: None,
        picture: None,
        parts: None,
    }
}

/// What macOS wrote down at a file under this name.
fn note(path: &Path, name: &CStr) -> Option<Vec<u8>> {
    let path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
    let mut note = vec![0u8; 512];
    // SAFETY: both names are NUL-terminated and the length given is that of the buffer.
    let len = unsafe { libc::getxattr(path.as_ptr(), name.as_ptr(), note.as_mut_ptr().cast(), note.len(), 0, libc::XATTR_NOFOLLOW) };
    note.truncate(usize::try_from(len).ok()?);
    Some(note)
}

/// Whether a note is a property list that says yes.
fn is_yes(note: &[u8]) -> bool {
    plist::Value::from_reader(std::io::Cursor::new(note)).is_ok_and(|v| v.as_boolean() == Some(true))
}

/// The app that a file came with, from the note macOS keeps at it: marks, time, app and a number.
fn brought_by(path: &Path) -> Option<String> {
    app_in_note(&note(path, c"com.apple.quarantine")?)
}

fn app_in_note(note: &[u8]) -> Option<String> {
    let field = std::str::from_utf8(note).ok()?.split(';').nth(2)?;
    let mut name = String::new();
    let mut parts = field.split("\\x");
    name.push_str(parts.next()?);
    for part in parts {
        let (code, rest) = part.split_at_checked(2)?;
        name.push(char::from(u8::from_str_radix(code, 16).ok()?));
        name.push_str(rest);
    }
    match name.trim() {
        "" => None,
        // The part of macOS that takes what others send.
        "sharingd" => Some("AirDrop".to_owned()),
        name => Some(name.to_owned()),
    }
}

/// Goes through `folder`, which must be the home folder or lie in it.
pub fn scan(places: &Places, folder: &Path, machine: &Machine, walker: &Walker) -> Report {
    let mut scan = Scan { home: &places.home, machine, walker, builds: BTreeSet::new() };
    let mut report = Report::default();
    // A folder that can't be resolved for lack of permission is kept, so that listing it reports it.
    let real = |folder: &Path| folder.canonicalize().map_or_else(|e| e.kind() == ErrorKind::PermissionDenied, |real| real == folder);
    if !folder.starts_with(scan.home) || !real(folder) {
        return report;
    }
    // The library belongs to the pictures of the person, not to a folder that merely looks like a home.
    let asks = places.is_real() && scan.home.join("Pictures").starts_with(folder);
    let mut projects = projects::Found::default();
    let library = || if asks { Library::open(&walker.progress) } else { Default::default() };
    let ((library, access), Files { found: files, blocked }) = std::thread::scope(|s| {
        // The first time macOS asks the person, which takes as long as they take.
        let library = s.spawn(library);
        projects = projects::find(folder, scan.home, walker);
        scan.builds = std::mem::take(&mut projects.builds);
        let files = scan.gather(folder, false);
        (library.join().unwrap_or_default(), files)
    });
    let worktrees: Vec<PathBuf> = projects.repositories.iter().flat_map(|r| worktrees::of(r)).filter(|w| w.starts_with(folder) && *w != folder).collect();
    (report.photos, report.blocked) = (access, blocked);
    let downloads = scan.home.join("Downloads");
    let downloads = Some(downloads.as_path()).filter(|d| d.starts_with(folder) && real(d));

    let is_shot = |f: &&Found| !f.built && f.name().is_some_and(is_picture);
    let progress = &walker.progress;
    // Copies, large files, downloads and builds are a step each.
    progress.expect(photos::steps(files.iter().filter(is_shot).count(), library.len()) + 4);
    let builds = || {
        let found: Vec<Item> = scan.builds.par_iter().filter_map(|p| projects::item(p.clone(), scan.home, machine, walker)).collect();
        let tops = [projects.repositories.as_slice(), &worktrees].concat();
        let spare: Vec<Item> = worktrees.par_iter().filter_map(|w| worktrees::item(w.clone(), &tops, machine, walker, crate::now() as i64)).collect();
        progress.step();
        (found, spare)
    };
    let copies = || {
        let found = scan.copies(&files, downloads);
        progress.step();
        found
    };
    let ((mut builds, worktrees), copies) = rayon::join(builds, copies);
    let extra: BTreeSet<&Path> = copies.iter().map(|i| i.path.as_path()).collect();
    let is_extra = |path: &Path| path.ancestors().any(|a| extra.contains(a));
    let (similar, mut shots) = scan.similar(files.iter().filter(is_shot).filter(|f| !is_extra(&f.path)).map(|f| (f.path.clone(), f.len)).collect(), &library);

    let mut listed = Listed::default();
    for item in copies.iter().chain(&similar) {
        listed.items.insert(item.path.clone());
        listed.kept.extend(item.kept.as_ref().map(|k| k.path.clone()));
    }
    listed.items.extend(worktrees.iter().map(|i| i.path.clone()));
    shots.retain(|i| !listed.has(&i.path));
    shots.extend(scan.shots(&files, &scan.home.join("Downloads"), &listed));
    listed.items.extend(shots.iter().map(|i| i.path.clone()));
    let brought = downloads.map(|d| scan.downloaded(d, &listed)).unwrap_or_default();
    progress.step();
    listed.items.extend(brought.iter().map(|i| i.path.clone()));
    let large = scan.large(&files, &listed);
    progress.step();

    // A project in Downloads may go as a whole.
    builds.retain(|i| !listed.has(&i.path));
    report.items = [copies, similar, shots, brought, large, builds, worktrees].concat();
    report.blocked.sort();
    report.items.sort_by(|a, b| b.usage.bytes.cmp(&a.usage.bytes).then(a.path.cmp(&b.path)));
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::walk::Kind::File;
    use std::fs;
    use std::os::unix::fs::symlink;

    const DAY: i64 = 24 * 60 * 60;

    struct Home(Places, #[allow(dead_code)] tempfile::TempDir);

    impl Home {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            Self(Places { home: dir.path().canonicalize().unwrap(), user_cache: None }, dir)
        }
        fn at(&self, file: &str) -> PathBuf {
            self.0.home.join(file)
        }
        fn put(&self, file: &str, byte: u8, len: usize) {
            let p = self.at(file);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, vec![byte; len]).unwrap();
        }
        /// What is found: kind, path, whether it comes selected, and what stays for it.
        fn found(&self, folder: &str) -> Vec<(Category, String, bool, String)> {
            let folder = if folder.is_empty() { self.0.home.clone() } else { self.at(folder) };
            let report = scan(&self.0, &folder, &Machine::default(), &Walker::default());
            let name = |p: &Path| p.strip_prefix(&self.0.home).unwrap().to_str().unwrap().to_owned();
            let kept = |i: &Item| i.kept.as_ref().map(|k| name(&k.path)).unwrap_or_default();
            let mut got: Vec<_> = report.items.iter().map(|i| (i.category, name(&i.path), i.selected_by_default(), kept(i))).collect();
            got.sort();
            got
        }
    }

    fn row(category: Category, path: &str, picked: bool, kept: &str) -> (Category, String, bool, String) {
        (category, path.into(), picked, kept.into())
    }

    #[test]
    fn finds_large_files_but_not_inside_other_peoples_things() {
        let h = Home::new();
        let len = LARGE as usize;
        h.put("Movies/film.mov", 1, len + 1);
        h.put("work/package.json", 1, 10);
        h.put("work/logs/server.log", 2, len + 2);
        h.put("Movies/short.mov", 3, len - 100_000);
        for (i, closed) in ["Library/x", ".cache/x", "work/node_modules/x", "Big.app/x", "go/pkg/x"].into_iter().enumerate() {
            h.put(closed, 4, len + 10 + i);
        }
        h.put("rust/target/CACHEDIR.TAG", 1, 10);
        h.put("rust/target/debug/app", 5, len + 20);
        symlink(h.at("Movies"), h.at("link")).unwrap();
        let large = |path| row(Category::LargeFiles, path, false, "");
        assert_eq!(h.found(""), [large("Movies/film.mov"), large("work/logs/server.log"), row(Category::Projects, "work/node_modules", false, "")]);
        assert_eq!(h.found("Movies"), [large("Movies/film.mov")]);
        assert_eq!(h.found("link"), []);
        assert_eq!(h.found("missing"), []);
    }

    #[test]
    fn copies_in_projects_are_left_alone_and_one_always_stays() {
        let h = Home::new();
        for path in ["Documents/bill.pdf", "Downloads/bill.pdf", "Downloads/mail/bill.pdf", "shop/bill.pdf", "shop/sub/bill 2.pdf"] {
            h.put(path, 1, 200_000);
        }
        h.put("shop/composer.json", 1, 10);
        // What an app has a list of never goes, but a copy of it elsewhere can.
        h.put("Music/Music/Media/song.mp3", 3, 200_000);
        h.put("Music/Music/Media/song 1.mp3", 3, 200_000);
        h.put("Music/song.mp3", 3, 200_000);
        // A project's file lying loose in Downloads doesn't make Downloads a project.
        h.put("Downloads/index.html", 1, 10);
        h.put("Documents/a/lib.dylib", 2, 200_000);
        h.put("Documents/b/lib.dylib", 2, 200_000);
        let copy = |path, picked, kept| row(Category::Duplicates, path, picked, kept);
        let page = row(Category::OldDownloads, "Downloads/index.html", false, "");
        let want = [
            page.clone(),
            copy("Documents/bill.pdf", false, "shop/bill.pdf"),
            copy("Downloads/bill.pdf", true, "shop/bill.pdf"),
            copy("Downloads/mail/bill.pdf", false, "shop/bill.pdf"),
            copy("Music/song.mp3", false, "Music/Music/Media/song.mp3"),
        ];
        assert_eq!(h.found(""), want);

        // The files of a folder that is a copy as a whole aren't listed again.
        h.put("Downloads/set/a.bin", 7, 300_000);
        h.put("Downloads/set (1)/a.bin", 7, 300_000);
        assert_eq!(
            h.found("Downloads"),
            [page, copy("Downloads/mail/bill.pdf", false, "Downloads/bill.pdf"), copy("Downloads/set (1)", false, "Downloads/set")]
        );
    }

    #[test]
    fn downloads_are_listed_with_the_app_they_came_with() {
        let h = Home::new();
        h.put("Downloads/note.txt", 1, 100);
        h.put("Downloads/.hidden", 1, 100);
        h.put("Downloads/set/a.txt", 1, 100);
        h.put("Downloads/film.mov", 2, LARGE as usize + 5);
        h.put("Downloads/disc/film.iso", 3, LARGE as usize + 6);
        h.put("Documents/note.txt", 1, 100);
        // A large file is listed as such; one in a folder goes with its folder.
        let film = row(Category::LargeFiles, "Downloads/film.mov", false, "");
        let old = |path| row(Category::OldDownloads, path, false, "");
        assert_eq!(h.found(""), [film, old("Downloads/disc"), old("Downloads/note.txt"), old("Downloads/set")]);
        assert_eq!(h.found("Documents"), []);

        // A folder isn't kept from the list by a file in it that has a copy elsewhere.
        h.put("Downloads/site/index.php", 1, 100);
        h.put("Downloads/site/logo.png", 5, 200_000);
        h.put("Downloads/logo.png", 5, 200_000);
        let found = h.found("Downloads");
        assert!(found.contains(&old("Downloads/site")), "{found:?}");
        assert!(found.contains(&row(Category::Duplicates, "Downloads/logo.png", true, "Downloads/site/logo.png")), "{found:?}");
        fs::remove_dir_all(h.at("Downloads/site")).unwrap();
        fs::remove_file(h.at("Downloads/logo.png")).unwrap();

        // Somebody worked in the folder since.
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(20 * DAY as u64);
        fs::File::open(h.at("Downloads/set/a.txt")).unwrap().set_modified(later).unwrap();
        let mut mark = std::process::Command::new("/usr/bin/xattr");
        assert!(
            mark.args(["-w", "com.apple.quarantine", "0083;5f000000;Telegram\\x20Lite;", h.at("Downloads/set").to_str().unwrap()]).status().unwrap().success()
        );
        let report = scan(&h.0, &h.at("Downloads"), &Machine::default(), &Walker::default());
        let set = report.items.iter().find(|i| i.label == "set").unwrap();
        assert!(set.last_used.unwrap() > crate::now() as i64 + 19 * DAY);
        assert_eq!(set.parts.as_ref().unwrap().about, Some(About::Brought("Telegram Lite".into())));
        assert_eq!((app_in_note(b"0081;1;sharingd;x"), app_in_note(b"0081;1;;x"), app_in_note(b"0081")), (Some("AirDrop".into()), None, None));
    }

    #[test]
    fn a_name_with_more_parts_is_not_inside_another() {
        let h = Home::new();
        h.put("Downloads/a/x", 1, 10);
        h.put("Downloads/a.b/x", 1, 10);
        let mut names = Vec::new();
        list_dir(&h.at("Downloads"), |e| names.push((e.kind == File, e.name.to_owned()))).unwrap();
        assert_eq!(names.len(), 2);
        assert_eq!(h.found("").len(), 2);
    }
}
