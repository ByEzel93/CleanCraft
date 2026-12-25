//! The installed apps with the files that go with them, what removed apps left behind, and newer versions.
//! Scanning only looks.
use crate::casks::{self, Cask};
use crate::cleanup::{self, Item, Report};
use crate::machine::{Machine, Noted, Places, app_dates, ask_all, opened};
use crate::plugins;
use crate::progress::Progress;
use crate::protection::About;
use crate::remove::FileId;
use crate::updates::{self, Answers, Candidate, Update};
use crate::walk::{Kind, Usage, Walker, list_dir};
use cleancraft_core::apps::{
    Anchor, Claims, Holds, Known, Owners, SHARED, SHELVES, Shelf, UNUSED, app_of_group, families, id_in, is_app_id, is_maker_entry, last_used, maker_folder,
};
use cleancraft_core::origin::{Chip, Store, chip, maker};
use cleancraft_core::{Category, Safety, is_apple};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::NSString;
use rayon::prelude::*;
use std::collections::{BTreeSet, HashMap};
use std::io::{ErrorKind, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// Something that goes to the Trash together with an item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub path: PathBuf,
    /// The folder it must stay inside when it is removed.
    pub root: PathBuf,
    pub id: FileId,
    pub bytes: u64,
    /// What is lost with it.
    pub holds: Holds,
}

/// What an app, what is left of one, a threat or a browser's memory consists of besides the item's own path.
#[derive(Clone, Debug, Default)]
pub struct Parts {
    /// Largest first.
    pub with: Vec<Piece>,
    /// Belongs to it too, in the folders for everyone. It goes with an administrator's password.
    pub shared: Vec<Piece>,
    /// The item itself needs that password. A cloud file can't go at all.
    pub guarded: bool,
    /// The most that is lost with it.
    pub holds: Holds,
    /// For items of the Protection and the Cloud page.
    pub about: Option<About>,
    /// Of an app: which of it goes.
    pub take: Take,
    pub made: Option<Made>,
}

/// What of an app somebody wants gone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Take {
    #[default]
    Everything,
    /// The app stays and starts anew, as on the first day.
    OnlyFiles,
    /// What a person made with it stays.
    KeepData,
}

impl Parts {
    /// Whether this piece goes along.
    pub(crate) fn takes(&self, piece: &Piece) -> bool {
        match self.take {
            Take::Everything => true,
            // While the app is there, Homebrew has to know about it.
            Take::OnlyFiles => !casks::is_room(&piece.root),
            Take::KeepData => piece.holds != Holds::Data,
        }
    }
}

/// What is known about an app itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub store: Store,
    pub chip: Option<Chip>,
    pub maker: Option<String>,
}

/// Reads the first bytes of the app's program. An app for the iPhone has none in the usual place, but runs.
fn made(path: &Path, info: &plist::Dictionary) -> Made {
    let id = text(info, "CFBundleIdentifier").unwrap_or_default();
    let program = path.join("Contents/MacOS").join(text(info, "CFBundleExecutable").unwrap_or_default());
    let head = std::fs::File::open(program).ok().and_then(|file| {
        let mut head = Vec::new();
        file.take(512).read_to_end(&mut head).ok().map(|_| head)
    });
    let folder = path.parent().unwrap_or(path).to_string_lossy();
    let receipt = path.join("Contents/_MASReceipt/receipt").exists() || path.join("Wrapper").exists();
    Made { store: Store::of(&id, &folder, receipt), chip: head.and_then(|h| chip(&h, cfg!(target_arch = "aarch64"))), maker: maker(&id) }
}

/// What of the scan is wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Online {
    /// Nothing goes over the network.
    No,
    /// Asks whether there are updates.
    Updates,
}

struct App {
    path: PathBuf,
    root: PathBuf,
    name: String,
    claims: Claims,
    /// It has no window of its own that somebody could open: a helper or a menu bar app.
    hidden: bool,
    update: Option<Candidate>,
    made: Made,
}

/// Something found on a shelf.
struct Found {
    path: PathBuf,
    root: PathBuf,
    holds: Holds,
}

fn read_info(bundle: &Path) -> Option<plist::Dictionary> {
    // Apps made for the iPhone lie in a wrapper.
    let inner = || std::fs::read_dir(bundle.join("Wrapper")).ok()?.flatten().map(|e| e.path()).find(|p| has_ending(p, &["app"]));
    let file = Some(bundle.join("Contents/Info.plist")).filter(|f| f.exists()).or_else(|| Some(inner()?.join("Info.plist")))?;
    plist::Value::from_file(file).ok()?.into_dictionary()
}

fn text(info: &plist::Dictionary, key: &str) -> Option<String> {
    info.get(key).and_then(|v| v.as_string()).map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned)
}

fn has_ending(path: &Path, endings: &[&str]) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| endings.iter().any(|w| w.eq_ignore_ascii_case(e)))
}

/// The apps in a folder and in the folders in it. Links lead to apps that are kept somewhere else.
fn bundles(folder: &Path, deeper: usize, found: &mut Vec<PathBuf>) {
    let mut folders = Vec::new();
    // A folder that isn't there has no apps.
    let _ = list_dir(folder, |e| {
        let path = folder.join(e.name);
        if e.kind != Kind::Dir || e.is_mount || e.name.as_bytes().starts_with(b".") {
            return;
        }
        if has_ending(&path, &["app"]) { found.push(path) } else { folders.push(path) }
    });
    if deeper > 0 {
        folders.iter().for_each(|f| bundles(f, deeper - 1, found));
    }
}

/// The ids of the helpers and extensions inside a bundle.
fn inner_ids(bundle: &Path, deeper: usize, ids: &mut Vec<String>) {
    const PLACES: &[&str] =
        &["Extensions", "Frameworks", "Helpers", "Library/LoginItems", "Library/SystemExtensions", "MacOS", "PlugIns", "Resources", "XPCServices"];
    const BUNDLES: &[&str] = &["app", "appex", "prefpane", "systemextension", "xpc"];
    for place in PLACES {
        for inner in opened(&bundle.join("Contents").join(place)).filter(|p| has_ending(p, BUNDLES)) {
            ids.extend(read_info(&inner).and_then(|i| text(&i, "CFBundleIdentifier")));
            if deeper > 0 {
                inner_ids(&inner, deeper - 1, ids);
            }
        }
    }
    // Tools for the whole Mac are named by their id.
    ids.extend(opened(&bundle.join("Contents/Library/LaunchServices")).filter_map(|p| Some(p.file_name()?.to_str()?.to_owned())));
}

/// The groups an app shares files in.
fn groups(app: &Path) -> Vec<String> {
    let read = || {
        let answer = ask_all("/usr/bin/codesign", &["-d", "--entitlements", "-", "--xml", app.to_str()?])?.1;
        let (_, xml) = answer.split_once("<plist")?;
        let (xml, _) = xml.split_once("</plist>")?;
        let rights = plist::Value::from_reader_xml(format!("<plist{xml}</plist>").as_bytes()).ok()?.into_dictionary()?;
        let groups = rights.get("com.apple.security.application-groups")?.as_array()?;
        Some(groups.iter().filter_map(|g| g.as_string()).map(str::to_owned).collect())
    };
    read().unwrap_or_default()
}

fn read_app(path: PathBuf, root: &Path) -> Option<App> {
    let name = path.file_stem()?.to_string_lossy().into_owned();
    let info = read_info(&path).unwrap_or_default();
    let mut claims = Claims::default();
    let id = text(&info, "CFBundleIdentifier");
    // Apple's apps share their files with macOS.
    if let Some(id) = id.filter(|id| !is_apple(id)) {
        claims.ids.push(id);
        inner_ids(&path, 1, &mut claims.ids);
        claims.names = [Some(name.clone()), text(&info, "CFBundleName"), text(&info, "CFBundleDisplayName")].into_iter().flatten().collect();
        claims.names.dedup();
        claims.groups = groups(&path);
    }
    let build = text(&info, "CFBundleVersion").unwrap_or_default();
    let version = text(&info, "CFBundleShortVersionString").unwrap_or_else(|| build.clone());
    let update = updates::source(&path, &info).filter(|_| !version.is_empty());
    let update = update.map(|source| Candidate { path: path.clone(), name: name.clone(), version, build, source });
    let hidden = ["LSUIElement", "LSBackgroundOnly"].iter().filter_map(|key| info.get(key)).any(|v| v.as_boolean() == Some(true) || v.as_string() == Some("1"));
    Some(App { root: path.parent().unwrap_or(root).to_path_buf(), made: made(&path, &info), path, name, claims, hidden, update })
}

/// Every app and the folder it was found in.
pub(crate) fn app_paths(places: &Places) -> Vec<(PathBuf, PathBuf)> {
    let mut found = Vec::new();
    for folder in places.app_folders() {
        // The folder itself may not be a link to somewhere else.
        if folder.canonicalize().is_ok_and(|real| real == folder) {
            let mut paths = Vec::new();
            bundles(&folder, 1, &mut paths);
            found.extend(paths.into_iter().map(|p| (p, folder.clone())));
        }
    }
    found
}

fn installed(places: &Places) -> Vec<App> {
    let mut apps: Vec<App> = app_paths(places).into_par_iter().filter_map(|(path, root)| read_app(path, &root)).collect();
    apps.sort_by(|a, b| a.path.cmp(&b.path));
    apps
}

/// An app, for other parts of the engine.
pub(crate) struct Brief {
    pub name: String,
    pub path: PathBuf,
    /// Its bundle id, in small letters.
    pub id: String,
}

pub(crate) fn list(places: &Places) -> Vec<Brief> {
    let brief = |(path, _): (PathBuf, PathBuf)| {
        let id = read_info(&path).and_then(|info| text(&info, "CFBundleIdentifier")).unwrap_or_default().to_lowercase();
        Some(Brief { name: path.file_stem()?.to_str()?.to_owned(), path, id })
    };
    app_paths(places).into_par_iter().filter_map(brief).collect()
}

/// The name that says whose an entry is. Containers of iPhone apps have a number for a name and their id inside.
fn known_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    if name.len() == 36 && !name.contains('.') {
        let about = plist::Value::from_file(path.join(".com.apple.containermanagerd.metadata.plist")).ok()?.into_dictionary()?;
        return text(&about, "MCMMetadataIdentifier");
    }
    Some(name.to_owned())
}

/// Everything on the shelves, and the shelves that may not be looked into.
fn shelves(home: &Path) -> (Vec<(&'static Shelf, String, PathBuf)>, Vec<PathBuf>) {
    let (mut found, mut blocked) = (Vec::new(), Vec::new());
    for shelf in SHELVES {
        let folder = home.join(shelf.folder);
        if folder.canonicalize().is_ok_and(|real| real != folder) {
            continue;
        }
        let mut paths = Vec::new();
        let listed = list_dir(&folder, |e| {
            if matches!(e.kind, Kind::File | Kind::Dir) && !e.is_mount {
                paths.push(folder.join(e.name));
            }
        });
        if matches!(listed, Err(e) if e.kind() == ErrorKind::PermissionDenied) {
            blocked.push(folder);
        }
        found.extend(paths.into_iter().filter_map(|p| Some((shelf, known_name(&p)?, p))));
    }
    (found, blocked)
}

/// The label and the program of a file that starts something in the background.
fn read_agent(path: &Path) -> Option<(String, PathBuf)> {
    let agent = plist::Value::from_file(path).ok()?.into_dictionary()?;
    let program = text(&agent, "Program").or_else(|| agent.get("ProgramArguments")?.as_array()?.first()?.as_string().map(str::to_owned))?;
    Some((text(&agent, "Label")?, program.into()))
}

/// Ids of everything that is on this Mac, wherever it is kept.
fn known(places: &Places, apps: &[App]) -> Known {
    const PLUGINS: &[&str] = &[
        "Audio/Plug-Ins/Components",
        "Audio/Plug-Ins/HAL",
        "Audio/Plug-Ins/VST",
        "Audio/Plug-Ins/VST3",
        "Extensions",
        "Input Methods",
        "Internet Plug-Ins",
        "PreferencePanes",
        "QuickLook",
        "Screen Savers",
        "Services",
        "Spotlight",
    ];
    let mut known = Known::default();
    apps.iter().flat_map(|a| &a.claims.ids).for_each(|id| known.add(id));

    let mut libraries = vec![places.home.join("Library")];
    let mut elsewhere: Vec<PathBuf> = places.app_folders().iter().flat_map(|f| opened(f).collect::<Vec<_>>()).filter(|p| p.is_symlink()).collect();
    if places.is_real() {
        libraries.push("/Library".into());
        elsewhere.extend(opened(Path::new("/Library/SystemExtensions")).flat_map(|f| opened(&f).collect::<Vec<_>>()));
        opened(Path::new("/Library/PrivilegedHelperTools")).filter_map(|p| Some(p.file_name()?.to_str()?.to_owned())).for_each(|id| known.add(&id));
        let found = crate::machine::ask("/usr/bin/mdfind", &["kMDItemContentType == 'com.apple.application-bundle'"]).unwrap_or_default().1;
        elsewhere.extend(found.lines().filter(|l| !l.starts_with("/System/")).map(PathBuf::from));
    }
    for library in &libraries {
        elsewhere.extend(PLUGINS.iter().flat_map(|p| opened(&library.join(p)).collect::<Vec<_>>()));
        for agent in ["LaunchAgents", "LaunchDaemons"].iter().flat_map(|f| opened(&library.join(f)).collect::<Vec<_>>()) {
            if let Some((label, _)) = read_agent(&agent).filter(|(_, program)| program.exists()) {
                known.add(&label);
            }
        }
    }
    elsewhere.retain(|p| !in_trash(p));
    let ids = elsewhere.par_iter().flat_map_iter(|bundle| {
        let mut ids: Vec<String> = read_info(bundle).and_then(|i| text(&i, "CFBundleIdentifier")).into_iter().collect();
        inner_ids(bundle, 1, &mut ids);
        ids
    });
    ids.collect::<Vec<_>>().iter().for_each(|id| known.add(id));
    known
}

fn in_trash(path: &Path) -> bool {
    path.components().any(|c| matches!(c.as_os_str().to_str(), Some(".Trash" | ".Trashes")))
}

/// Whether macOS knows an app with this id that is still there.
fn is_registered(id: &str) -> bool {
    let place = NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(id));
    place.and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string())).is_some_and(|p| p.exists() && !in_trash(&p))
}

/// Whether an app with this id is on this Mac, other than in the Trash.
pub(crate) fn has_app(id: &str, places: &Places) -> bool {
    let is_it = |app: &Path| {
        let info = plist::Value::from_file(app.join("Contents/Info.plist")).ok();
        info.is_some_and(|i| i.as_dictionary().and_then(|d| d.get("CFBundleIdentifier")?.as_string()) == Some(id))
    };
    (places.is_real() && is_registered(id)) || app_paths(places).iter().any(|(app, _)| is_it(app))
}

struct Scan<'a> {
    places: &'a Places,
    machine: &'a Machine,
    walker: &'a Walker,
}

impl Scan<'_> {
    fn piece(&self, found: &Found) -> Option<(Piece, Usage)> {
        let meta = found.path.symlink_metadata().ok()?;
        let usage = cleanup::usage(&found.path, &meta, self.walker);
        Some((Piece { path: found.path.clone(), root: found.root.clone(), id: FileId::of(&found.path).ok()?, bytes: usage.bytes, holds: found.holds }, usage))
    }

    /// Measured, largest first.
    fn pieces(&self, found: &[Found]) -> Vec<(Piece, Usage)> {
        let mut all: Vec<(Piece, Usage)> = found.par_iter().filter_map(|f| self.piece(f)).collect();
        all.sort_by(|a, b| b.0.bytes.cmp(&a.0.bytes).then(a.0.path.cmp(&b.0.path)));
        all
    }

    /// Whether the app is open. An extension that macOS started for itself doesn't count.
    fn is_open(&self, app: &App) -> bool {
        let part = |p: &Path| p.components().any(|c| Path::new(c.as_os_str()).extension().is_some_and(|e| e == "appex"));
        self.machine.blind || app.claims.ids.first().is_some_and(|id| self.machine.runs(id)) || self.machine.open_in(&app.path).any(|p| !part(p))
    }

    fn app(&self, app: &App, with: &[Found], stays: Vec<PathBuf>, noted: Noted, now: i64) -> Option<Item> {
        let own = cleanup::usage(&app.path, &app.path.symlink_metadata().ok()?, self.walker);
        let pieces = self.pieces(with);
        // An app writes files when it is open, whoever opened it.
        let last_used = last_used(noted.opened, noted.added, pieces.iter().filter_map(|(p, u)| written(p, u)).max());
        let in_use = self.is_open(app);
        // An app that can't be opened any more is of no use either.
        let unused = !in_use && (app.made.chip == Some(Chip::Gone) || (!app.hidden && last_used.is_some_and(|used| now - used > UNUSED)));
        let usage = sum(&pieces).merge(own);
        let with = pieces.into_iter().map(|(p, _)| p).collect();
        let everyones = |path: PathBuf| self.piece(&Found { root: path.parent()?.to_path_buf(), path, holds: Holds::Data }).map(|p| p.0);
        let shared = stays.into_iter().filter_map(everyones).collect();
        Some(Item {
            path: app.path.clone(),
            root: app.root.clone(),
            label: app.name.clone(),
            category: if unused { Category::UnusedApps } else { Category::Apps },
            safety: Safety::Review,
            in_use,
            usage,
            id: FileId::of(&app.path).ok()?,
            kept: None,
            last_used,
            picture: None,
            parts: Some(Box::new(Parts { with, shared, guarded: !can_move(&app.path), made: Some(app.made.clone()), ..Parts::default() })),
        })
    }

    /// One removed app: everything it left, as one item.
    fn leftover(&self, name: &str, found: &[Found], relative: bool, now: i64) -> Option<Item> {
        const RECENT: i64 = 30 * 24 * 60 * 60;
        if self.machine.runs(name) || found.iter().any(|f| self.machine.uses(&f.path)) {
            return None;
        }
        let holds = found.iter().map(|f| f.holds).max()?;
        let pieces = self.pieces(found);
        let usage = sum(&pieces);
        let mut pieces = pieces.into_iter().map(|(p, _)| p);
        let first = pieces.next()?;
        let with = pieces.collect();
        let safe = holds != Holds::Data && !relative && now - usage.newest > RECENT;
        Some(Item {
            path: first.path,
            root: first.root,
            label: name.to_owned(),
            category: Category::AppLeftovers,
            safety: if safe { Safety::Safe } else { Safety::Review },
            in_use: false,
            usage,
            id: first.id,
            kept: None,
            last_used: Some(usage.newest),
            picture: None,
            parts: Some(Box::new(Parts { with, holds, ..Parts::default() })),
        })
    }

    /// What is on the shelves without an owner on this Mac.
    fn leftovers(&self, shelves: &[(&'static Shelf, String, PathBuf)], known: &Known, now: i64) -> Vec<Item> {
        // Ids in lower case, and as they are written.
        let mut names: HashMap<String, String> = HashMap::new();
        for (shelf, name, path) in shelves {
            let id = id_in(name);
            let says_so = match shelf.anchor() {
                Some(Anchor::Sure) => path.is_dir(),
                Some(Anchor::Likely) => has_ending(path, &["plist"]) && !known.has_maker(&id),
                None => false,
            };
            if says_so && is_app_id(&id) && !known.has(&id) && !is_registered(&id) {
                let written = name.strip_suffix(".plist").filter(|n| n.len() == id.len()).or(Some(name.as_str())).filter(|n| n.len() == id.len());
                names.insert(id.clone(), written.unwrap_or(&id).to_owned());
            }
        }
        let families: Vec<(String, Vec<String>)> = families(names.keys().cloned().collect::<BTreeSet<_>>()).into_iter().collect();
        let claims: Vec<Claims> = families.iter().map(|(_, ids)| Claims { ids: ids.clone(), ..Claims::default() }).collect();
        let owners = Owners::new(claims.iter());
        let mut found: Vec<Vec<Found>> = families.iter().map(|_| Vec::new()).collect();
        for (shelf, name, path) in shelves {
            let id = app_of_group(name).unwrap_or_else(|| id_in(name));
            if let Some(own) = owners.of(&id, false).filter(|_| !known.has(&id)).and_then(|n| found.get_mut(n)) {
                own.push(Found { path: path.clone(), root: self.places.home.join(shelf.folder), holds: shelf.holds });
            }
        }
        let all: Vec<_> = families.iter().zip(&found).collect();
        let look = |((id, _), found): (&(String, Vec<String>), &Vec<Found>)| self.leftover(names.get(id).unwrap_or(id), found, known.has_maker(id), now);
        all.into_par_iter().filter_map(look).collect()
    }
}

fn sum(pieces: &[(Piece, Usage)]) -> Usage {
    pieces.iter().fold(Usage::default(), |sum, (_, u)| sum.merge(*u))
}

/// When an app last wrote this. macOS itself writes in containers, so there only the app's settings count.
fn written(piece: &Piece, usage: &Usage) -> Option<i64> {
    use std::os::unix::fs::MetadataExt;
    if piece.root.ends_with("Library/Containers") {
        let name = piece.path.file_name()?.to_str()?;
        return Some(piece.path.join(format!("Data/Library/Preferences/{name}.plist")).symlink_metadata().ok()?.mtime());
    }
    let shared = casks::is_room(&piece.root) || piece.root.ends_with("Library/Group Containers") || piece.root.ends_with("Library/Application Scripts");
    Some(usage.newest).filter(|newest| !shared && *newest > 0)
}

/// Moving a folder needs the right to change both the folder and the one it lies in.
pub(crate) fn can_move(path: &Path) -> bool {
    let writable = |p: &Path| {
        let Ok(text) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return false };
        // SAFETY: `text` is a NUL-terminated string that outlives the call.
        unsafe { libc::access(text.as_ptr(), libc::W_OK) == 0 }
    };
    writable(path) && path.parent().is_some_and(writable)
}

/// What removed apps left, for Smart Care. Caches and logs are left out: the cleanup rules find those.
pub(crate) fn leftovers(places: &Places, machine: &Machine, walker: &Walker, now: i64) -> Vec<Item> {
    let apps = installed(places);
    let (mut shelves, _) = shelves(&places.home);
    shelves.retain(|(shelf, ..)| !matches!(shelf.folder, "Library/Caches" | "Library/Logs"));
    Scan { places, machine, walker }.leftovers(&shelves, &known(places, &apps), now)
}

/// What goes with an app, and what of it only an administrator can remove.
type Own = (Vec<Found>, Vec<PathBuf>);

fn belongings(places: &Places, apps: &[App], known: &Known, shelves: &[(&'static Shelf, String, PathBuf)]) -> Vec<Own> {
    let owners = Owners::new(apps.iter().map(|a| &a.claims));
    let mut all: Vec<(Vec<Found>, Vec<PathBuf>)> = apps.iter().map(|_| (Vec::new(), Vec::new())).collect();
    // An app that isn't in the usual folders may come closer to the id.
    let owner = |name: &str, named: bool| {
        let id = id_in(name);
        let Some(closest) = known.closest(&id).filter(|_| is_app_id(&id)) else { return owners.of(name, named) };
        owners.of(name, named).filter(|n| apps.get(*n).is_some_and(|a| a.claims.ids.iter().any(|own| own.eq_ignore_ascii_case(closest))))
    };
    for (shelf, name, path) in shelves {
        if let Some((with, _)) = owner(name, shelf.named).and_then(|n| all.get_mut(n)) {
            with.push(Found { path: path.clone(), root: places.home.join(shelf.folder), holds: shelf.holds });
        }
    }
    for (app, (with, _)) in apps.iter().zip(&mut all) {
        let Some(id) = app.claims.ids.first().filter(|id| owners.of(id, false).is_some()) else { continue };
        let Some((maker, entry)) = maker_folder(id) else { continue };
        for shelf in SHELVES.iter().filter(|s| s.named) {
            let root = places.home.join(shelf.folder).join(maker);
            let fits = |p: &PathBuf| p.is_dir() && !p.is_symlink() && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| is_maker_entry(entry, n));
            if root.canonicalize().is_ok_and(|real| real == root) {
                with.extend(opened(&root).filter(fits).map(|path| Found { path, root: root.clone(), holds: shelf.holds }));
            }
        }
    }
    // What starts a program inside an app is of no use without it.
    let agents = places.home.join("Library/LaunchAgents");
    for path in opened(&agents).filter(|p| has_ending(p, &["plist"]) && !p.is_symlink()) {
        let Some((_, program)) = read_agent(&path) else { continue };
        if let Some(n) = apps.iter().position(|a| program.starts_with(&a.path))
            && let Some((with, _)) = all.get_mut(n)
        {
            with.push(Found { path, root: agents.clone(), holds: Holds::Settings });
        }
    }
    for folder in SHARED.iter().filter(|_| places.is_real()) {
        for path in opened(Path::new(folder)) {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            if let Some((_, stays)) = owner(name, folder.ends_with("Support")).and_then(|n| all.get_mut(n)) {
                stays.push(path);
            }
        }
    }
    all
}

/// What Homebrew knows about an app.
fn note(cask: &Cask) -> Found {
    Found { path: cask.folder.clone(), root: cask.room.clone(), holds: Holds::Settings }
}

/// The apps with a newer version that CleanCraft can put in place itself, for Smart Care.
pub(crate) fn newer(places: &Places, progress: &Progress) -> Vec<Update> {
    let candidates: Vec<Candidate> = installed(places).into_iter().filter_map(|a| a.update).collect();
    progress.expect(updates::steps(&candidates));
    let mut updates = updates::check(&candidates, progress, updates::fetch).updates;
    updates.retain(Update::can_install);
    updates
}

pub fn scan(places: &Places, machine: &Machine, walker: &Walker, now: i64, online: Online) -> Report {
    let apps = installed(places);
    let ((shelves, blocked), known) = rayon::join(|| shelves(&places.home), || known(places, &apps));
    let mut report = Report { blocked, ..Report::default() };
    let mut own = belongings(places, &apps, &known, &shelves);
    let casks = casks::all(places);
    for (app, (with, _)) in apps.iter().zip(&mut own) {
        // One that brought more apps stays for the others.
        with.extend(casks.iter().filter(|c| c.apps.iter().all(|a| *a == app.path)).map(note));
    }
    let candidates: Vec<Candidate> = apps.iter().filter_map(|a| a.update.clone()).filter(|_| online == Online::Updates).collect();
    let progress = &walker.progress;
    // What was left, the plug-ins and the installers are a step each.
    progress.expect(apps.len() + 3 + updates::steps(&candidates));

    let scan = Scan { places, machine, walker };
    let answers = std::thread::scope(|s| {
        // The network is slow in other ways than the disk, so it doesn't take a turn from it.
        let answers = s.spawn(|| updates::check(&candidates, progress, updates::fetch));
        let paths: Vec<PathBuf> = apps.iter().map(|a| a.path.clone()).collect();
        let all: Vec<_> = apps.iter().zip(own).zip(app_dates(&paths)).collect();
        let look = |((app, (with, stays)), noted): ((&App, Own), Noted)| {
            let item = scan.app(app, &with, stays, noted, now);
            progress.step();
            item
        };
        report.items = all.into_par_iter().filter_map(look).collect();
        report.items.extend(scan.leftovers(&shelves, &known, now));
        report.items.extend(casks.iter().filter_map(|c| scan.leftover(&c.orphan()?, &[note(c)], true, now)));
        progress.step();
        report.items.extend(plugins::scan(places, machine, walker));
        progress.step();
        report.items.extend(cleanup::installers(places, machine, walker, &mut report.blocked));
        progress.step();
        answers.join().unwrap_or_default()
    });
    let Answers { updates, silent } = answers;
    report.updates = updates;
    report.updates.extend(updates::of_macos().filter(|_| places.is_real() && online == Online::Updates));
    report.offline = silent;
    report.blocked.sort();
    report.blocked.dedup();
    report.items.sort_by(|a, b| b.usage.bytes.cmp(&a.usage.bytes).then(a.path.cmp(&b.path)));
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::clean;
    use crate::progress::Progress;
    use crate::remove::RemoveError;
    use std::fs;
    use std::time::{Duration, SystemTime};

    const DAY: i64 = 24 * 60 * 60;

    #[test]
    fn homebrew_forgets_an_app_only_when_it_goes() {
        let dir = tempfile::tempdir().unwrap();
        let id = FileId::of(dir.path()).unwrap();
        let note = Piece { path: "/opt/homebrew/Caskroom/tool".into(), root: "/opt/homebrew/Caskroom".into(), id, bytes: 1, holds: Holds::Settings };
        let takes = |take| Parts { take, ..Parts::default() }.takes(&note);
        assert_eq!([Take::Everything, Take::KeepData, Take::OnlyFiles].map(takes), [true, true, false]);
        assert_eq!(written(&note, &Usage { newest: 50, ..Usage::default() }), None, "an upgrade doesn't mean that somebody used it");
    }

    struct Home(Places, #[allow(dead_code)] tempfile::TempDir);

    impl Home {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            Self(Places::of(dir.path().canonicalize().unwrap()), dir)
        }
        fn at(&self, file: &str) -> PathBuf {
            self.0.home.join(file)
        }
        fn put(&self, files: &[&str]) {
            for file in files {
                let path = self.at(file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, [1; 9000]).unwrap();
            }
        }
        /// Makes it look as if nobody touched it for this long.
        fn age(&self, file: &str, days: u64) {
            let file = fs::File::options().write(true).open(self.at(file)).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(days * DAY as u64)).unwrap();
        }
        fn bundle(&self, path: &str, id: &str, more: &str) {
            self.put(&[&format!("{path}/Contents/MacOS/run")]);
            let info = format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string>{more}</dict></plist>");
            fs::write(self.at(path).join("Contents/Info.plist"), info).unwrap();
        }
        fn scan(&self, machine: &Machine) -> Report {
            scan(&self.0, machine, &Walker::default(), crate::history::now() as i64, Online::No)
        }
        /// The item with this label: its category, whether it can go, and what goes with it.
        fn found(&self, report: &Report, label: &str) -> (Category, bool, Vec<String>) {
            let item = report.items.iter().find(|i| i.label == label).unwrap();
            let mut with: Vec<_> = item.with().iter().map(|p| p.path.strip_prefix(&self.0.home).unwrap().to_str().unwrap().to_owned()).collect();
            with.sort();
            (item.category, item.removable(), with)
        }
    }

    fn open(id: &str) -> Machine {
        let mut machine = Machine::default();
        machine.add_app(Some(id), None);
        machine
    }

    #[test]
    fn an_app_goes_with_its_own_files_only() {
        let h = Home::new();
        h.bundle("Applications/Paint.app", "com.maker.paint", "<key>CFBundleName</key><string>Paint Studio</string>");
        h.bundle("Applications/Paint.app/Contents/PlugIns/Share.appex", "com.maker.paint.share", "");
        h.bundle("Applications/More/Paint Beta.app", "com.maker.paint.beta", "");
        h.bundle("Applications/WebStorm.app", "com.jetbrains.WebStorm", "");
        let own = [
            "Library/Application Support/Paint Studio/doc",
            "Library/Caches/com.maker.paint/x",
            "Library/Containers/com.maker.paint.share/Data/x",
            "Library/Preferences/ByHost/com.maker.paint.0A1B2C3D-0000-1111-2222-333344445555.plist",
            "Library/Preferences/com.maker.paint.plist",
        ];
        h.put(&own);
        let others = ["Library/Preferences/com.maker.paint.beta.plist", "Library/Preferences/com.maker.painter.plist", "Library/Application Support/Paint/x"];
        h.put(&others);
        h.put(&["Library/Caches/JetBrains/WebStorm2026.1/x", "Library/Caches/JetBrains/PhpStorm2026.1/x"]);
        let agent = format!(
            "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>Label</key><string>paint</string><key>Program</key><string>{}</string></dict></plist>",
            h.at("Applications/Paint.app/Contents/MacOS/run").display()
        );
        h.put(&["Library/LaunchAgents/any.plist"]);
        fs::write(h.at("Library/LaunchAgents/any.plist"), agent).unwrap();

        let report = h.scan(&Machine::default());
        // The folder called like the app's file is its own as well.
        let want = [
            "Library/Application Support/Paint",
            "Library/Application Support/Paint Studio",
            "Library/Caches/com.maker.paint",
            "Library/Containers/com.maker.paint.share",
            "Library/LaunchAgents/any.plist",
            "Library/Preferences/ByHost/com.maker.paint.0A1B2C3D-0000-1111-2222-333344445555.plist",
            "Library/Preferences/com.maker.paint.plist",
        ];
        assert_eq!(h.found(&report, "Paint"), (Category::Apps, true, want.map(str::to_owned).into()));
        assert_eq!(h.found(&report, "Paint Beta").2, ["Library/Preferences/com.maker.paint.beta.plist"]);
        assert_eq!(h.found(&report, "WebStorm").2, ["Library/Caches/JetBrains/WebStorm2026.1"]);
        assert!(report.items.iter().all(|i| i.category != Category::AppLeftovers), "a maker's other files are not left over");
        assert!(report.items.iter().all(|i| !i.selected_by_default()));
        // The size counts everything, once.
        let paint = report.items.iter().find(|i| i.label == "Paint").unwrap();
        let with: u64 = paint.with().iter().map(|p| p.bytes).sum();
        assert!(with > 0 && paint.usage.bytes > with);
    }

    /// The app stays when only its files go, and what a person made stays when somebody wants that.
    #[test]
    fn a_part_of_an_app_can_stay() {
        let h = Home::new();
        let own = ["Library/Caches/com.maker.paint/x", "Library/Application Support/com.maker.paint/drawing", "Library/Preferences/com.maker.paint.plist"];
        for (take, app, files) in [(Take::OnlyFiles, true, [false; 3]), (Take::KeepData, false, [false, true, false])] {
            h.bundle("Applications/Paint.app", "com.maker.paint", "");
            h.put(&own);
            let mut item = h.scan(&Machine::default()).items.into_iter().find(|i| i.label == "Paint").unwrap();
            let whole = item.weight();
            item.parts.as_mut().unwrap().take = take;
            assert!(item.weight() < whole && item.weight() > 0);
            let weight = item.weight();
            let out = clean(vec![item], &Machine::default(), "", &Progress::default());
            assert!(out.failed.is_empty());
            assert_eq!((out.moved[0].path.clone(), out.moved[0].usage.bytes), (h.at("Applications/Paint.app"), weight));
            assert_eq!((h.at("Applications/Paint.app").exists(), own.map(|f| h.at(f).exists())), (app, files), "{take:?}");
        }
    }

    #[test]
    fn twins_and_open_apps_keep_their_files() {
        let h = Home::new();
        h.bundle("Applications/Chat.app", "com.twin.chat", "");
        h.bundle("Applications/Chat Old.app", "com.twin.chat", "");
        h.bundle("Applications/Music Box.app", "com.maker.box", "");
        h.put(&["Library/Preferences/com.twin.chat.plist", "Library/Application Support/Chat/x", "Library/Preferences/com.maker.box.plist"]);
        let report = h.scan(&open("com.maker.box"));
        assert_eq!(h.found(&report, "Chat"), (Category::Apps, true, Vec::new()));
        assert_eq!(h.found(&report, "Chat Old"), (Category::Apps, true, Vec::new()));
        assert!(!h.found(&report, "Music Box").1);
        // An extension that macOS runs by itself doesn't keep an app from going; a program does.
        let running = |path: &str| Machine { open: [h.at(path)].into(), ..Machine::default() };
        assert!(h.found(&h.scan(&running("Applications/Chat.app/Contents/PlugIns/a.appex/Contents/MacOS/a")), "Chat").1);
        assert!(!h.found(&h.scan(&running("Applications/Chat.app/Contents/MacOS/run")), "Chat").1);
    }

    #[test]
    fn only_a_trace_of_use_says_that_an_app_is_unused() {
        let h = Home::new();
        for (name, id, more) in
            [("Old", "com.a.old", ""), ("Fresh", "com.b.fresh", ""), ("Blank", "com.c.blank", ""), ("Bar", "com.d.bar", "<key>LSUIElement</key><true/>")]
        {
            h.bundle(&format!("Applications/{name}.app"), id, more);
        }
        for id in ["com.a.old", "com.b.fresh", "com.d.bar"] {
            h.put(&[&format!("Library/Preferences/{id}.plist")]);
        }
        h.age("Library/Preferences/com.a.old.plist", 240);
        h.age("Library/Preferences/com.b.fresh.plist", 20);
        h.age("Library/Preferences/com.d.bar.plist", 400);
        // Spotlight says that a bundle was opened when it was made, so its part is played here.
        let look = |label: &str, noted: Noted, machine: &Machine| {
            let apps = installed(&h.0);
            let own = belongings(&h.0, &apps, &known(&h.0, &apps), &shelves(&h.0.home).0);
            let (app, (with, _)) = apps.iter().zip(own).find(|(a, _)| a.name == label).unwrap();
            let walker = Walker::default();
            Scan { places: &h.0, machine, walker: &walker }.app(app, &with, Vec::new(), noted, crate::history::now() as i64).unwrap().category
        };
        let quiet = |label| look(label, Noted::default(), &Machine::default());
        assert_eq!(["Old", "Fresh", "Blank", "Bar"].map(quiet), [Category::UnusedApps, Category::Apps, Category::Apps, Category::Apps]);
        let now = crate::history::now() as i64;
        assert_eq!(look("Old", Noted { opened: Some(now - 3 * DAY), added: None }, &Machine::default()), Category::Apps);
        assert_eq!(look("Blank", Noted { opened: None, added: Some(now - 300 * DAY) }, &Machine::default()), Category::UnusedApps);
        assert_eq!(look("Old", Noted::default(), &open("com.a.old")), Category::Apps);
    }

    #[test]
    fn leftovers_need_an_app_that_is_gone() {
        let h = Home::new();
        h.bundle("Applications/Here.app", "com.here.app", "");
        h.put(&[
            // Gone, only settings and caches, long ago.
            "Library/Preferences/com.gone.Player.plist",
            "Library/HTTPStorages/com.gone.player/x",
            "Library/Saved Application State/com.gone.player.savedState/x",
            // Gone, with what somebody may miss.
            "Library/Containers/org.lost.writer/Data/x",
            "Library/Containers/org.lost.writer.help/Data/x",
            "Library/Group Containers/group.org.lost.writer/x",
            // The maker's other app is here: its updater, but also an app that is gone.
            "Library/Preferences/com.here.updater.plist",
            "Library/Containers/com.here.second/Data/x",
            // Not from an app.
            "Library/Caches/com.library.data/x",
            "Library/Preferences/com.apple.something.plist",
            "Library/Preferences/org.python.python.plist",
            "Library/Preferences/com.here.app.plist",
        ]);
        for file in ["Preferences/com.gone.Player.plist", "HTTPStorages/com.gone.player/x", "Saved Application State/com.gone.player.savedState/x"] {
            h.age(&format!("Library/{file}"), 90);
        }
        // Folders have dates too.
        for folder in ["HTTPStorages/com.gone.player", "Saved Application State/com.gone.player.savedState"] {
            fs::File::open(h.at("Library").join(folder)).unwrap().set_modified(SystemTime::now() - Duration::from_secs(90 * DAY as u64)).unwrap();
        }
        let report = h.scan(&Machine::default());
        let mut left: Vec<_> = report
            .items
            .iter()
            .filter(|i| i.category == Category::AppLeftovers)
            .map(|i| (i.label.as_str(), 1 + i.with().len(), i.selected_by_default()))
            .collect();
        left.sort();
        assert_eq!(left, [("com.gone.Player", 3, true), ("com.here.second", 1, false), ("org.lost.writer", 3, false)]);
        // Smart Care finds the same ones, and a program that still runs leaves nothing over.
        assert_eq!(leftovers(&h.0, &Machine::default(), &Walker::default(), crate::history::now() as i64).len(), 3);
        let busy = h.scan(&Machine { open: [h.at("Library/HTTPStorages/com.gone.player/x")].into(), ..Machine::default() });
        assert!(busy.items.iter().all(|i| i.label != "com.gone.Player"));
    }

    /// Everything here was replaced after the scan, so nothing reaches the real Trash.
    #[test]
    fn files_stay_when_their_app_does() {
        let h = Home::new();
        h.bundle("Applications/Paint.app", "com.maker.paint", "");
        h.put(&["Library/Preferences/com.maker.paint.plist", "Library/Containers/org.lost.writer/Data/x", "Library/Containers/org.lost.writer.help/Data/x"]);
        let items = h.scan(&Machine::default()).items;
        let (apps, left): (Vec<_>, Vec<_>) = items.into_iter().partition(|i| i.category.is_app());
        fs::rename(h.at("Applications/Paint.app"), h.at("Applications/Away.app")).unwrap();
        h.bundle("Applications/Paint.app", "com.maker.paint", "");
        let out = clean(apps.clone(), &Machine::default(), "", &Progress::default());
        assert!(out.moved.is_empty());
        assert_eq!(out.failed.iter().map(|(i, e)| (i.path.clone(), e)).collect::<Vec<_>>(), [(h.at("Applications/Paint.app"), &RemoveError::Changed)]);
        assert!(h.at("Library/Preferences/com.maker.paint.plist").exists());

        // Of what was left, each part answers for itself.
        for id in ["org.lost.writer", "org.lost.writer.help"] {
            fs::rename(h.at("Library/Containers").join(id), h.at(id)).unwrap();
            h.put(&[&format!("Library/Containers/{id}/Data/y")]);
        }
        let out = clean(left, &Machine::default(), "", &Progress::default());
        assert!(out.moved.is_empty());
        assert_eq!(out.failed.iter().map(|f| &f.1).collect::<Vec<_>>(), [&RemoveError::Changed, &RemoveError::Changed]);

        // Opened after the scan.
        let running = Machine { open: [h.at("Applications/Paint.app/Contents/MacOS/run")].into(), ..Machine::default() };
        assert_eq!(clean(apps, &running, "", &Progress::default()).failed[0].1, RemoveError::InUse);
    }
}
