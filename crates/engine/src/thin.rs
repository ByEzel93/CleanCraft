//! Apps carry their program once for every kind of Mac, and their texts in dozens of languages. This finds what this
//! Mac doesn't need, and swaps an app for a smaller copy of itself.
//!
//! The app itself is never written to. A copy is made, the copy is made smaller, and only when macOS still accepts its
//! signature do the two trade places. The app as it was goes to the Trash.
use crate::apps::{app_paths, can_move};
use crate::cleanup::Item;
use crate::machine::{Machine, Places, ask_long};
use crate::progress::Progress;
use crate::remove::{Bench, FileId, RemoveError};
use crate::walk::{Kind, Usage, Walker, list_dir};
use cleancraft_core::thin::{HEAD, Slice, own_slice, stays};
use cleancraft_core::{Category, Safety, is_apple};
use objc2_foundation::NSLocale;
use rayon::prelude::*;
use std::collections::HashSet;
use std::ffi::CString;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Smaller gains aren't worth a new copy of an app.
const SMALLEST: u64 = 5_000_000;
/// Files below this hold no program worth a look.
const SMALL_FILE: u64 = 32 * 1024;

/// What can go from one app.
#[derive(Default)]
struct Spare {
    /// Programs with parts for other Macs, and the part that stays.
    programs: Vec<(PathBuf, Slice)>,
    /// Folders with texts in languages nobody here reads.
    texts: Vec<PathBuf>,
    bytes: u64,
}

impl Spare {
    fn merge(mut self, other: Self) -> Self {
        self.programs.extend(other.programs);
        self.texts.extend(other.texts);
        self.bytes += other.bytes;
        self
    }
}

/// The part of a program this Mac runs, if it also has parts for others.
fn slice(path: &Path) -> Option<Slice> {
    let mut head = Vec::with_capacity(HEAD);
    File::open(path).ok()?.take(HEAD as u64).read_to_end(&mut head).ok()?;
    own_slice(&head, cfg!(target_arch = "aarch64"))
}

/// Files the signature knows byte by byte, and folders with texts it doesn't allow to be missing. They have to stay as
/// they are; this is where making an app smaller without looking breaks it.
fn sealed(folder: &Path, out: &mut HashSet<PathBuf>) {
    let Some(seal) = plist::Value::from_file(folder.join("_CodeSignature/CodeResources")).ok().and_then(plist::Value::into_dictionary) else { return };
    for (name, how) in seal.get("files2").and_then(|f| f.as_dictionary()).into_iter().flatten() {
        let says = |key: &str| how.as_dictionary().and_then(|d| d.get(key));
        if says("cdhash").is_none() && says("optional").and_then(|v| v.as_boolean()) != Some(true) {
            let file = folder.join(name);
            out.extend(file.ancestors().filter(|p| p.extension().is_some_and(|x| x == "lproj")).map(Path::to_path_buf));
            out.insert(file);
        }
    }
}

struct Look<'a> {
    languages: &'a [String],
    sealed: HashSet<PathBuf>,
}

impl Look<'_> {
    fn folder(&self, path: &Path, walker: &Walker) -> Spare {
        if walker.progress.is_stopped() {
            return Spare::default();
        }
        let (mut out, mut folders, mut files) = (Spare::default(), Vec::new(), Vec::new());
        let _ = list_dir(path, |e| match e.kind {
            Kind::Dir if !e.is_mount => folders.push(path.join(e.name)),
            // A program with a second name would lose the link.
            Kind::File if e.len > SMALL_FILE && e.links < 2 && !e.held => files.push((path.join(e.name), e.allocated)),
            _ => {}
        });
        for (file, room) in files {
            if let Some(slice) = slice(&file).filter(|_| !self.sealed.contains(&file)) {
                out.bytes += room.saturating_sub(slice.size);
                out.programs.push((file, slice));
            }
        }
        folders.retain(|folder| {
            let language = folder.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".lproj"));
            let spare = language.is_some_and(|l| !stays(l, self.languages)) && !self.sealed.contains(folder);
            if spare {
                out.bytes += walker.measure(folder).bytes;
                out.texts.push(folder.clone());
            }
            !spare
        });
        folders.par_iter().map(|f| self.folder(f, walker)).reduce(Spare::default, Spare::merge).merge(out)
    }
}

/// Every folder in an app that has a signature of its own.
fn signed(folder: &Path, out: &mut HashSet<PathBuf>) {
    let mut folders = Vec::new();
    let _ = list_dir(folder, |e| {
        if e.kind == Kind::Dir && !e.is_mount {
            folders.push(folder.join(e.name));
        }
    });
    if folders.iter().any(|f| f.ends_with("_CodeSignature")) {
        sealed(folder, out);
    }
    folders.iter().filter(|f| f.extension().is_none_or(|x| x != "lproj")).for_each(|f| signed(f, out));
}

fn spare(app: &Path, languages: &[String], walker: &Walker) -> Spare {
    let mut files = HashSet::new();
    signed(app, &mut files);
    Look { languages, sealed: files }.folder(app, walker)
}

/// The languages this person reads, as macOS knows them, and the one the app was written in.
fn languages(info: Option<&plist::Dictionary>) -> Vec<String> {
    let mut all: Vec<String> = NSLocale::preferredLanguages().iter().map(|l| l.to_string()).collect();
    all.extend(info.and_then(|i| i.get("CFBundleDevelopmentRegion")).and_then(|v| v.as_string()).map(str::to_owned));
    all
}

/// Apps somebody set to run as on an Intel Mac need the part this would take away.
fn translated(home: &Path) -> Option<HashSet<String>> {
    let file = home.join("Library/Preferences/com.apple.LaunchServices/com.apple.LaunchServices.plist");
    if !file.exists() {
        return Some(HashSet::new());
    }
    let settings = plist::Value::from_file(file).ok()?.into_dictionary()?;
    let chosen = settings.get("Architectures for arm64").and_then(|v| v.as_dictionary());
    let intel = |v: &plist::Value| v.as_array().is_some_and(|a| a.iter().any(|x| x.as_string() == Some("x86_64")));
    Some(chosen.into_iter().flatten().filter(|(_, v)| intel(v)).map(|(id, _)| id.to_lowercase()).collect())
}

/// Every app that could be smaller. Those of macOS and of the App Store stay as they are: the one is sealed, the other
/// is checked by the store.
pub(crate) fn scan(places: &Places, machine: &Machine, walker: &Walker) -> Vec<Item> {
    let Some(translated) = translated(&places.home) else { return Vec::new() };
    let look = |(path, root): (PathBuf, PathBuf)| {
        let info = plist::Value::from_file(path.join("Contents/Info.plist")).ok()?.into_dictionary()?;
        let id = info.get("CFBundleIdentifier")?.as_string()?.to_lowercase();
        if is_apple(&id) || translated.contains(&id) || path.join("Contents/_MASReceipt").exists() || !can_move(&path) {
            return None;
        }
        // Only a signed app can be checked afterwards.
        if !path.join("Contents/_CodeSignature/CodeResources").exists() {
            return None;
        }
        let name = path.file_stem()?.to_str()?.to_owned();
        walker.progress.look_at(&name);
        let spare = spare(&path, &languages(Some(&info)), walker);
        (spare.bytes >= SMALLEST).then_some(())?;
        Some(Item {
            in_use: machine.runs(&id) || machine.runs(&name) || machine.uses(&path),
            label: name,
            category: Category::AppExtras,
            safety: Safety::Review,
            root: path.parent().unwrap_or(&root).to_path_buf(),
            usage: Usage {
                bytes: spare.bytes,
                files: (spare.programs.len() + spare.texts.len()) as u64,
                newest: path.metadata().ok()?.mtime(),
                ..Usage::default()
            },
            id: FileId::of(&path).ok()?,
            kept: None,
            last_used: None,
            picture: None,
            parts: None,
            path,
        })
    };
    let apps = app_paths(places);
    walker.progress.expect_more(apps.len());
    let looked = apps.into_par_iter().filter_map(|app| {
        let item = look(app);
        walker.progress.step();
        item
    });
    looked.collect()
}

/// `COPYFILE_METADATA`: rights, dates and marks.
const METADATA: u32 = 0b111;
/// `COPYFILE_ALL | COPYFILE_RECURSIVE | COPYFILE_CLONE | COPYFILE_NOFOLLOW`: takes no room until something changes.
const WHOLE: u32 = 0b1111 | 1 << 15 | 1 << 24 | 0b11 << 18;

fn copy(from: &Path, to: &Path, how: u32) -> io::Result<()> {
    let (from, to) = (CString::new(from.as_os_str().as_bytes())?, CString::new(to.as_os_str().as_bytes())?);
    // SAFETY: both are NUL-terminated strings that outlive the call, and no state is passed.
    if unsafe { libc::copyfile(from.as_ptr(), to.as_ptr(), std::ptr::null_mut(), how) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Writes the program anew with only the part that stays.
fn cut(file: &Path, part: Slice) -> io::Result<()> {
    let mut old = File::open(file)?;
    old.seek(SeekFrom::Start(part.offset))?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let new = file.with_file_name(format!(".{name}.thin"));
    let written = io::copy(&mut old.take(part.size), &mut File::create_new(&new)?)?;
    if written != part.size {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    copy(file, &new, METADATA)?;
    fs::rename(new, file)
}

/// Whether macOS accepts the signature of everything in the app.
fn is_sound(app: &Path, progress: &Progress) -> bool {
    let Some(path) = app.to_str() else { return false };
    ask_long("/usr/bin/codesign", &["--verify", "--deep", "--strict", path], Duration::from_secs(5 * 60), progress).is_some_and(|a| a.0)
}

/// Swaps the app for a smaller copy and returns how much smaller it is. Whatever goes wrong, the app stays as it was.
pub(crate) fn slim(item: &Item, progress: &Progress) -> Result<u64, RemoveError> {
    let failed = |e: io::Error| if e.kind() == io::ErrorKind::PermissionDenied { RemoveError::NotAllowed } else { RemoveError::System(e.to_string()) };
    if FileId::of(&item.path).map_err(|_| RemoveError::Gone)? != item.id {
        return Err(RemoveError::Changed);
    }
    if !is_sound(&item.path, progress) {
        return Err(RemoveError::Unsound);
    }
    let bench = Bench::new(&item.path)?;
    copy(&item.path, &bench.copy, WHOLE).map_err(failed)?;
    let info = plist::Value::from_file(bench.copy.join("Contents/Info.plist")).ok().and_then(plist::Value::into_dictionary);
    let spare = spare(&bench.copy, &languages(info.as_ref()), &Walker::default());
    spare.programs.par_iter().try_for_each(|(file, part)| cut(file, *part)).map_err(failed)?;
    spare.texts.iter().try_for_each(|folder| bench.drop_folder(folder))?;
    if progress.is_stopped() || !is_sound(&bench.copy, progress) {
        return Err(RemoveError::Unsound);
    }
    bench.swap(&item.path, &item.root, item.id)?;
    Ok(spare.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// An app with programs for both kinds of Macs, signed for this test only.
    fn app(home: &Path) -> PathBuf {
        let app = home.join("Applications/Wide.app");
        let inside = |file: &str| {
            let path = app.join("Contents").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            path
        };
        let source = home.join("wide.c");
        fs::write(&source, "char room[99999] = {1}; int main(void) { return room[1]; }").unwrap();
        let compiler = Command::new("/usr/bin/cc").args(["-arch", "x86_64", "-arch", "arm64", "-o"]).arg(inside("MacOS/Wide")).arg(source).output().unwrap();
        assert!(compiler.status.success(), "{}", String::from_utf8_lossy(&compiler.stderr));
        fs::copy(inside("MacOS/Wide"), inside("Resources/sealed.bin")).unwrap();
        for language in ["en", "zh_CN"] {
            fs::write(inside(&format!("Resources/{language}.lproj/a.strings")), "\"a\" = \"b\";").unwrap();
        }
        let info = r#"<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>com.example.wide</string><key>CFBundleExecutable</key><string>Wide</string></dict></plist>"#;
        fs::write(inside("Info.plist"), info).unwrap();
        assert!(Command::new("/usr/bin/codesign").args(["--force", "-s", "-"]).arg(&app).output().unwrap().status.success());
        app
    }

    /// The signature lists one of the two programs byte by byte, so that one has to stay whole.
    #[test]
    fn a_smaller_copy_still_has_a_good_signature() {
        let dir = tempfile::tempdir().unwrap();
        let home = crate::sys::real(dir.path()).unwrap();
        let app = app(&home);
        let (program, whole) = (app.join("Contents/MacOS/Wide"), app.join("Contents/Resources/sealed.bin"));
        assert!(slice(&program).is_some() && slice(&whole).is_some());

        let bench = Bench::new(&app).unwrap();
        copy(&app, &bench.copy, WHOLE).unwrap();
        let spare = spare(&bench.copy, &languages(None), &Walker::default());
        assert_eq!(spare.programs.iter().map(|p| p.0.clone()).collect::<Vec<_>>(), [bench.copy.join("Contents/MacOS/Wide")]);
        assert_eq!(spare.texts, [bench.copy.join("Contents/Resources/zh_CN.lproj")]);
        spare.programs.iter().for_each(|(file, part)| cut(file, *part).unwrap());
        spare.texts.iter().for_each(|folder| bench.drop_folder(folder).unwrap());
        assert!(slice(&bench.copy.join("Contents/MacOS/Wide")).is_none());
        assert!(is_sound(&bench.copy, &Progress::default()));
        // The app itself was only read.
        assert!(slice(&program).is_some() && app.join("Contents/Resources/zh_CN.lproj").exists() && is_sound(&app, &Progress::default()));
        assert_eq!(bench.drop_folder(&app.join("Contents")), Err(RemoveError::OutsideRoot));
    }

    /// Tries it on copies of the apps named in `APPS`, one path a line. The apps themselves are only read.
    #[test]
    #[ignore = "takes the paths of installed apps"]
    fn copies_of_real_apps_stay_sound() {
        let apps = std::env::var("APPS").unwrap();
        let broken: Vec<String> = apps
            .par_lines()
            .filter_map(|app| {
                let app = Path::new(app);
                if !is_sound(app, &Progress::default()) {
                    return Some(format!("{}: not sound before", app.display()));
                }
                let bench = Bench::new(app).unwrap();
                copy(app, &bench.copy, WHOLE).unwrap();
                let info = plist::Value::from_file(app.join("Contents/Info.plist")).unwrap().into_dictionary();
                let spare = spare(&bench.copy, &languages(info.as_ref()), &Walker::default());
                spare.programs.iter().for_each(|(file, part)| cut(file, *part).unwrap());
                spare.texts.iter().for_each(|folder| bench.drop_folder(folder).unwrap());
                println!("{}: {} MB less", app.display(), spare.bytes / 1_000_000);
                (!is_sound(&bench.copy, &Progress::default())).then(|| format!("{}: broken by the change", app.display()))
            })
            .collect();
        assert!(broken.is_empty(), "{broken:#?}");
    }

    /// It was replaced since the scan, so it stays, and nothing reaches the real Trash.
    #[test]
    fn an_app_that_changed_stays() {
        let dir = tempfile::tempdir().unwrap();
        let home = crate::sys::real(dir.path()).unwrap();
        let app = app(&home);
        let other = FileId::of(&home).unwrap();
        let bench = Bench::new(&app).unwrap();
        copy(&app, &bench.copy, WHOLE).unwrap();
        assert_eq!(bench.swap(&app, &home.join("Applications"), other), Err(RemoveError::Changed));
        assert!(is_sound(&app, &Progress::default()));
    }

    #[test]
    fn apps_that_run_as_on_intel_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Library/Preferences/com.apple.LaunchServices/com.apple.LaunchServices.plist");
        assert_eq!(translated(dir.path()), Some(HashSet::new()));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, r#"<plist version="1.0"><dict><key>Architectures for arm64</key><dict><key>com.Example.Old</key><array><string>x86_64</string></array></dict></dict></plist>"#).unwrap();
        assert_eq!(translated(dir.path()), Some(HashSet::from(["com.example.old".to_owned()])));
        fs::write(&file, "broken").unwrap();
        assert_eq!(translated(dir.path()), None);
    }
}
