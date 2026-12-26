//! The Performance page: maintenance tasks, and what starts by itself.
use crate::apps::{self, Brief, Piece};
use crate::browsers;
use crate::busy::{self, Busy};
use crate::images::{self, Image};
use crate::lists;
use crate::machine::{Machine, Places, ask, ask_as_administrator, ask_long, opened};
use crate::programs;
use crate::progress::{Mark, Progress};
use crate::protection::{forget_script, networks};
use crate::remove::{FileId, Handover, RemoveError, free_purgeable, move_to_trash, purgeable, trash};
use crate::rights;
use crate::servers::{self, Server};
use crate::sys::{memory_is_short, user};
use crate::tabs::{self, TabKey};
use cleancraft_core::apps::Holds;
use cleancraft_core::apps::maker;
use cleancraft_core::host::Host;
use cleancraft_core::is_apple;
use cleancraft_core::protection::{BROWSERS, Recent, Right, Trace};
use cleancraft_core::startup::{LARGE_INDEX, Starts, Task};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fmt, fs};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chore {
    pub task: Task,
    /// When CleanCraft last ran it, in Unix seconds.
    pub last: Option<i64>,
    pub due: bool,
    /// It would disturb an open app.
    pub busy: bool,
    /// How much room it makes at most, if that is known beforehand.
    pub room: Option<u64>,
}

/// An app that opens at login.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Login {
    pub name: String,
    /// The app, or the file that makes the system start it.
    pub path: PathBuf,
    /// What its list calls it, where the path isn't enough to find it again.
    pub entry: String,
}

impl Service {
    /// Whether a password is enough to stop it for good.
    pub fn can_stop(&self) -> bool {
        !self.files.is_empty()
    }
}

/// Something in the background that belongs to the person, so they can stop it for good.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agent {
    pub name: String,
    /// The file that makes macOS start it.
    pub path: PathBuf,
    id: FileId,
    label: String,
    pub program: PathBuf,
    pub starts: Starts,
    /// The memory it takes while it runs, in bytes.
    pub running: Option<u64>,
}

/// What an app starts that only System Settings can turn off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    /// The app, or the files that make macOS start it.
    pub paths: Vec<PathBuf>,
    /// The same files, when all of them can go to the Trash with an administrator's password. Else empty.
    files: Vec<Piece>,
    /// The memory its running parts take, in bytes.
    pub running: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Startup {
    pub chores: Vec<Chore>,
    pub logins: Vec<Login>,
    pub agents: Vec<Agent>,
    pub services: Vec<Service>,
    pub images: Vec<Image>,
    pub busy: Vec<Busy>,
    pub servers: Vec<Server>,
}

/// One thing to do that isn't moving a file to the Trash, on the Performance and Protection pages.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Work {
    Run(Task),
    /// Takes this app off the list of apps that open at login.
    StopLogin(Login),
    /// Moves the file that starts an agent to the Trash and stops what it started.
    StopAgent(PathBuf),
    /// The same for something that starts for everyone, by its first file. macOS asks for the password.
    StopService(PathBuf),
    /// Takes these rights back from an app, which then has to ask again.
    Revoke(String, Vec<Right>),
    /// Takes the entry with this key off a list of recent items.
    Forget(Recent, String),
    /// Takes one kind of trace out of the databases of the browser with this id.
    Erase(&'static str, Trace),
    /// Lets this Mac no longer join a wireless network by itself. macOS asks for the password.
    ForgetNetwork(String),
    /// Puts the newer version of this app in its place.
    Update(PathBuf),
    /// Has the program with this key removed by the tool that brought it.
    Uninstall(String),
    CloseTab(TabKey),
    /// Closes the disk image that is open at this place. Its file stays.
    Eject(PathBuf),
    /// Asks the app with this process to quit.
    Quit(i32),
    /// Ends the server with this process.
    EndServer(u32),
}

#[derive(Debug, PartialEq, Eq)]
pub enum WorkError {
    /// Nobody gave the password macOS asked for.
    NoPassword,
    MailIsOpen,
    /// Tasks are for the Mac and its owner, not for a folder that merely looks like a home.
    OtherHome,
    Unfinished,
    /// macOS had nothing it could do without.
    NothingFreed,
    AppIsOpen,
    /// Something in the disk image is open, or it is gone already.
    ImageInUse,
    NoDownload,
    /// The new version isn't surely from the maker of the old one.
    NotTrusted,
    /// Another page is in it now, or it is closed.
    TabChanged,
    /// macOS didn't take the rights back.
    StillAllowed,
    /// An app didn't quit. It may be asking about something that isn't saved.
    StaysOpen,
    /// A server didn't end.
    KeepsRunning,
    File(RemoveError),
}

impl fmt::Display for WorkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPassword => f.write_str("needs the password"),
            Self::MailIsOpen => f.write_str("quit Mail first"),
            Self::OtherHome => f.write_str("only for your own home folder"),
            Self::Unfinished => f.write_str("didn't finish"),
            Self::NothingFreed => f.write_str("macOS had nothing to give up"),
            Self::AppIsOpen => f.write_str("quit the app first"),
            Self::ImageInUse => f.write_str("something in it is open"),
            Self::NoDownload => f.write_str("couldn't be downloaded"),
            Self::NotTrusted => f.write_str("the new version couldn't be verified"),
            Self::TabChanged => f.write_str("changed or closed by now"),
            Self::StillAllowed => f.write_str("only in System Settings"),
            Self::KeepsRunning => f.write_str("it is still running"),
            Self::StaysOpen => f.write_str("it is still open, maybe with a question for you"),
            Self::File(e) => e.fmt(f),
        }
    }
}

#[derive(Debug, Default)]
pub struct Tuned {
    pub done: Vec<Work>,
    pub failed: Vec<(Work, WorkError)>,
}

// ---- When tasks ran ----

fn log(home: &Path) -> PathBuf {
    crate::sys::own_folder(home).join("maintenance.tsv")
}

fn last_runs(home: &Path) -> HashMap<String, i64> {
    let text = fs::read_to_string(log(home)).unwrap_or_default();
    // Later lines win.
    text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(time, key)| Some((key.to_owned(), time.parse().ok()?))).collect()
}

/// Not being able to remember only means that the task is suggested again too early.
fn remember(home: &Path, task: Task, now: i64) {
    let path = log(home);
    let folder = path.parent().map_or(Ok(()), fs::create_dir_all);
    let file = folder.and_then(|()| fs::OpenOptions::new().create(true).append(true).open(path));
    let _ = file.and_then(|mut f| writeln!(f, "{now}\t{}", task.key()));
}

// ---- Looking ----

/// The index of Apple Mail and its size. The folder's name changes with Mail's version.
fn mail_index(home: &Path) -> Option<(PathBuf, u64)> {
    let number = |p: &Path| p.file_name()?.to_str()?.strip_prefix('V')?.parse::<u32>().ok();
    let newest = opened(&home.join("Library/Mail")).filter_map(|p| Some((number(&p)?, p))).max()?.1;
    let index = newest.join("MailData/Envelope Index");
    let size = index.symlink_metadata().ok().filter(|m| m.is_file())?.len();
    Some((index, size))
}

/// The tasks that make sense on this Mac.
pub(crate) fn chores(places: &Places, machine: &Machine, now: i64) -> Vec<Chore> {
    let last = last_runs(&places.home);
    let index = mail_index(&places.home).filter(|(_, size)| *size >= LARGE_INDEX);
    let chore = |task: Task| {
        let last = last.get(task.key()).copied();
        let busy = task == Task::SpeedUpMail && machine.uses(&index.as_ref()?.0);
        let room = (task == Task::FreePurgeable && places.is_real()).then(purgeable);
        let needed = room != Some(0) && (task != Task::FreeMemory || (places.is_real() && memory_is_short()));
        Some(Chore { task, last, due: needed && task.is_due(last, now), busy, room })
    };
    // They are macOS's own tools.
    Task::ALL.into_iter().filter(|_| places.host == Host::Mac).filter_map(chore).collect()
}

/// What macOS says about everything it starts: the number of the process by label, 0 when it doesn't run now.
#[derive(Default)]
struct Loaded(HashMap<String, u32>);

impl Loaded {
    fn now() -> Self {
        let mut all = HashMap::new();
        // "PID Status Label" for the person's own.
        let own = ask("/bin/launchctl", &["list"]).unwrap_or_default().1;
        let system = ask("/bin/launchctl", &["print", "system"]).unwrap_or_default().1;
        let system = system.lines().skip_while(|l| l.trim() != "services = {").skip(1).take_while(|l| l.trim() != "}");
        for line in own.lines().skip(1).chain(system) {
            let mut parts = line.split_whitespace();
            if let (Some(process), Some(_), Some(label)) = (parts.next(), parts.next(), parts.next()) {
                all.insert(label.to_owned(), process.parse().unwrap_or(0));
            }
        }
        Self(all)
    }

    fn process(&self, label: &str) -> Option<u32> {
        self.0.get(label).copied().filter(|p| *p > 0)
    }
}

/// The memory of every process, in bytes.
fn memory() -> HashMap<u32, u64> {
    let text = ask("/bin/ps", &["-axo", "pid=,rss="]).unwrap_or_default().1;
    let read = |line: &str| {
        let (process, kilobytes) = line.trim().split_once(char::is_whitespace)?;
        Some((process.parse().ok()?, kilobytes.trim().parse::<u64>().ok()? * 1024))
    };
    text.lines().filter_map(read).collect()
}

/// What a file in `LaunchAgents` or `LaunchDaemons` says.
pub(crate) struct Recipe {
    pub label: String,
    /// The program and what it is given.
    pub words: Vec<String>,
    starts: Starts,
}

fn read_recipe(path: &Path) -> Option<Recipe> {
    let file = plist::Value::from_file(path).ok()?.into_dictionary()?;
    let label = file.get("Label")?.as_string()?.to_owned();
    let words = file.get("ProgramArguments").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_string().map(str::to_owned));
    let program = file.get("Program").or_else(|| file.get("BundleProgram")).and_then(|v| v.as_string()).map(str::to_owned);
    // A set of conditions for keeping it running counts as well.
    let on = |key: &str| file.get(key).is_some_and(|v| v.as_boolean() != Some(false));
    let starts = Starts::of(on("RunAtLoad") || on("KeepAlive"), on("StartInterval") || on("StartCalendarInterval"));
    Some(Recipe { label, words: program.into_iter().chain(words).collect(), starts })
}

/// The app that something in it belongs to: the outermost one, as in `/Applications/A.app/Contents/Helpers/B.app`.
fn app_of(words: &[String]) -> Option<String> {
    let app =
        |word: &String| Path::new(word).ancestors().filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("app"))).last().map(Path::to_path_buf);
    words.iter().filter(|w| w.starts_with('/')).find_map(app)?.file_stem()?.to_str().map(str::to_owned)
}

/// The name for something in the background: that of the app it runs, or of the one app its label belongs to.
fn name_of(recipe: &Recipe, apps: &[Brief]) -> String {
    let label = recipe.label.to_lowercase();
    let part = || apps.iter().filter(|a| label.strip_prefix(&a.id).is_some_and(|rest| !a.id.is_empty() && rest.starts_with('.'))).max_by_key(|a| a.id.len());
    let only = || {
        let mut same = apps.iter().filter(|a| a.id.contains('.') && maker(&a.id) == maker(&label));
        same.next().filter(|_| same.next().is_none())
    };
    app_of(&recipe.words).or_else(|| part().or_else(only).map(|a| a.name.clone())).unwrap_or_else(|| recipe.label.clone())
}

/// Those of others than Apple, going by the label.
fn recipes(folder: &Path) -> Vec<(PathBuf, Recipe)> {
    all_recipes(folder).into_iter().filter(|(_, r)| !is_apple(&r.label)).collect()
}

pub(crate) fn all_recipes(folder: &Path) -> Vec<(PathBuf, Recipe)> {
    if crate::sys::real(folder).is_ok_and(|real| real != folder) {
        return Vec::new();
    }
    let files = opened(folder).filter(|p| p.extension().is_some_and(|x| x == "plist") && !p.is_symlink());
    files.filter_map(|p| read_recipe(&p).map(|r| (p, r))).collect()
}

fn agents(home: &Path, apps: &[Brief], loaded: &Loaded, memory: &HashMap<u32, u64>) -> Vec<Agent> {
    let agent = |(path, recipe): (PathBuf, Recipe)| {
        // Agents of apps that are gone are on the Cleanup page.
        let program = PathBuf::from(recipe.words.first().filter(|_| !crate::judge::is_dead_agent(&path))?);
        let running = loaded.process(&recipe.label).map(|p| memory.get(&p).copied().unwrap_or(0));
        let name = name_of(&recipe, apps);
        Some(Agent { name, id: FileId::of(&path).ok()?, path, label: recipe.label, program, starts: recipe.starts, running })
    };
    let mut all: Vec<Agent> = recipes(&home.join("Library/LaunchAgents")).into_iter().filter_map(agent).collect();
    all.sort_by(|a, b| b.running.cmp(&a.running).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    all
}

/// What starts for everyone on this Mac, and what apps carry inside themselves. One entry an app.
fn services(apps: &[Brief], loaded: &Loaded, memory: &HashMap<u32, u64>) -> Vec<Service> {
    let mut all: BTreeMap<String, Service> = BTreeMap::new();
    let mut add = |name: String, path: &Path, label: &str| {
        let service = all.entry(name.to_lowercase()).or_insert_with(|| Service { name, paths: Vec::new(), files: Vec::new(), running: None });
        if !service.paths.iter().any(|p| p == path) {
            service.paths.push(path.to_path_buf());
        }
        if let Some(process) = loaded.process(label) {
            *service.running.get_or_insert(0) += memory.get(&process).copied().unwrap_or(0);
        }
    };
    for folder in ["/Library/LaunchAgents", "/Library/LaunchDaemons"] {
        for (path, recipe) in recipes(Path::new(folder)) {
            add(name_of(&recipe, apps), &path, &recipe.label);
        }
    }
    for app in apps {
        let inside = app.path.join("Contents/Library");
        let helpers = opened(&inside.join("LoginItems")).filter_map(|p| {
            let info = plist::Value::from_file(p.join("Contents/Info.plist")).ok()?.into_dictionary()?;
            info.get("CFBundleIdentifier")?.as_string().map(str::to_owned)
        });
        let own = ["LaunchAgents", "LaunchDaemons"].into_iter().flat_map(|f| recipes(&inside.join(f))).map(|(_, r)| r.label);
        // They only count once the app has registered them.
        for label in helpers.chain(own).filter(|l| !is_apple(l) && loaded.0.contains_key(l)) {
            add(app.name.clone(), &app.path, &label);
        }
    }
    for service in all.values_mut() {
        let file = |path: &PathBuf| {
            Some(Piece { path: path.clone(), root: path.parent()?.to_path_buf(), id: FileId::of(path).ok()?, bytes: 0, holds: Holds::Settings })
        };
        let own = service.paths.iter().all(|p| p.extension().is_some_and(|x| x == "plist"));
        service.files = service.paths.iter().filter(|_| own).filter_map(file).collect();
    }
    all.into_values().collect()
}

/// Programs that Windows starts for everyone.
#[cfg(windows)]
fn others() -> Vec<Service> {
    let service = |login: Login| {
        let running = crate::crowd::is_open_at(&login.path).then_some(0);
        Service { name: login.name, paths: vec![login.path], files: Vec::new(), running }
    };
    lists::everyones().into_iter().map(service).collect()
}

#[cfg(not(windows))]
fn others() -> Vec<Service> {
    Vec::new()
}

pub fn scan(places: &Places, machine: &Machine, progress: &Progress, now: i64) -> Startup {
    progress.expect(3);
    // A folder that merely looks like a home has nothing to do with what runs on this Mac.
    let (loaded, memory) = if places.is_real() { (Loaded::now(), memory()) } else { Default::default() };
    let apps = apps::list(places);
    progress.step();
    let mut services = if places.is_real() { services(&apps, &loaded, &memory) } else { Vec::new() };
    services.extend(others().into_iter().filter(|_| places.is_real()));
    progress.step();
    let mut logins = if places.is_real() { lists::logins() } else { Vec::new() };
    logins.sort_by_key(|l| l.name.to_lowercase());
    let images = images::scan(places, machine);
    let found = Startup {
        chores: chores(places, machine, now),
        logins,
        agents: agents(&places.home, &apps, &loaded, &memory),
        services,
        images,
        busy: busy::scan(places),
        servers: servers::scan(places, &loaded.0.values().copied().collect()),
    };
    progress.step();
    found
}

// ---- Doing ----

/// The tools behind the tasks that need the password.
fn command(task: Task, user: u32) -> Option<String> {
    match task {
        Task::FlushDns => Some("/usr/bin/dscacheutil -flushcache && /usr/bin/killall -HUP mDNSResponder".into()),
        Task::ReindexSpotlight => Some("/usr/bin/mdutil -E /".into()),
        Task::RepairHome => Some(format!("/usr/sbin/diskutil resetUserPermissions / {user}")),
        Task::FreeMemory => Some("/usr/sbin/purge".into()),
        Task::SpeedUpMail | Task::FreePurgeable | Task::RefreshPreviews | Task::TidyOpenWith => None,
    }
}

/// One script for all of them, so that macOS asks once. It says how each one ended.
pub(crate) fn script(tasks: &[Task]) -> String {
    let line = |t: &Task| command(*t, user()).map(|c| format!("{{ {c}; }} >/dev/null 2>&1; echo \"{} $?\"\n", t.key()));
    tasks.iter().filter_map(line).collect()
}

/// -128 is "User canceled.".
fn is_declined(answer: Option<&(bool, String)>) -> bool {
    answer.is_some_and(|(well, text)| !well && text.contains("(-128)"))
}

pub(crate) fn endings(tasks: &[Task], answer: Option<&(bool, String)>) -> Tuned {
    let text = answer.filter(|a| a.0).map_or("", |a| a.1.as_str());
    let went_well = |t: &Task| text.lines().any(|l| l.split_once(' ') == Some((t.key(), "0")));
    let (done, failed): (Vec<Task>, Vec<Task>) = tasks.iter().partition(|t| went_well(t));
    let why = || if is_declined(answer) { WorkError::NoPassword } else { WorkError::Unfinished };
    Tuned { done: done.into_iter().map(Work::Run).collect(), failed: failed.into_iter().map(|t| (Work::Run(t), why())).collect() }
}

/// Writes down which tasks ran.
pub(crate) fn note(home: &Path, ran: &Tuned, now: i64) {
    for work in &ran.done {
        if let Work::Run(task) = work {
            remember(home, *task, now);
        }
    }
}

/// SQLite's own way of packing a database. It works on a copy and only then replaces the old one.
fn pack_index(home: &Path, machine: &Machine, progress: &Progress) -> Result<(), WorkError> {
    let (index, _) = mail_index(home).ok_or(WorkError::File(RemoveError::Gone))?;
    if machine.uses(&index) || machine.runs("com.apple.mail") {
        return Err(WorkError::MailIsOpen);
    }
    let path = index.to_str().ok_or(WorkError::Unfinished)?;
    let answer = ask_long("/usr/bin/sqlite3", &["-bail", path, "PRAGMA busy_timeout=2000; VACUUM;"], Duration::from_secs(10 * 60), progress);
    if answer.is_some_and(|a| a.0) { Ok(()) } else { Err(WorkError::Unfinished) }
}

/// The pictures come back one by one as Finder needs them.
fn refresh_previews(progress: &Progress) -> Result<(), WorkError> {
    let run = |args: &[&str]| ask_long("/usr/bin/qlmanage", args, Duration::from_secs(60), progress).is_some_and(|a| a.0);
    if run(&["-r", "cache"]) && run(&["-r"]) { Ok(()) } else { Err(WorkError::Unfinished) }
}

/// Apps that are gone leave the list, and what is installed is read in again.
fn tidy_open_with(progress: &Progress) -> Result<(), WorkError> {
    const TOOL: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
    let answer = ask_long(TOOL, &["-gc", "-r", "-f", "-apps", "user,local,system"], Duration::from_secs(5 * 60), progress);
    if answer.is_some_and(|a| a.0) { Ok(()) } else { Err(WorkError::Unfinished) }
}

fn stop_agent(agent: &Agent, home: &Path, is_real: bool) -> Result<(), WorkError> {
    move_to_trash(&agent.path, &home.join("Library/LaunchAgents"), agent.id).map_err(WorkError::File)?;
    if is_real {
        // It may not be running; the file is gone either way, so it won't start again.
        let _ = ask("/bin/launchctl", &["bootout", &format!("gui/{}/{}", user(), agent.label)]);
    }
    Ok(())
}

/// Does what was chosen from the last scan, `found`. What needs the password comes first, all at once, while
/// the person is still there.
/// Takes entries off the lists of recent items, all of a list together: macOS takes its time to hand one out.
fn forget(entries: Vec<Work>, places: &Places, progress: &Progress, end: &mut impl FnMut(Work, Result<(), WorkError>)) {
    let mut lists: HashMap<Recent, Vec<String>> = HashMap::new();
    for work in entries {
        if let Work::Forget(list, key) = work {
            lists.entry(list).or_default().push(key);
        }
    }
    for (list, keys) in lists {
        if progress.is_stopped() {
            return;
        }
        let left = places.is_real().then(|| lists::forget(list, &keys.iter().map(String::as_str).collect(), &places.home));
        for key in keys {
            let result = match &left {
                None => Err(WorkError::OtherHome),
                Some(Some(left)) if !left.contains(&key) => Ok(()),
                Some(_) => Err(WorkError::Unfinished),
            };
            end(Work::Forget(list, key), result);
        }
    }
}

/// `machine` must be fresh.
pub fn tune(works: Vec<Work>, found: &Startup, places: &Places, machine: &Machine, question: &str, progress: &Progress, now: i64) -> Tuned {
    progress.expect(works.len());
    let mut out = Tuned::default();
    let (tasks, others): (Vec<Work>, Vec<Work>) = works.into_iter().partition(|w| matches!(w, Work::Run(t) if t.needs_password()));
    let (services, others): (Vec<Work>, Vec<Work>) = others.into_iter().partition(|w| matches!(w, Work::StopService(_)));
    let (nets, others): (Vec<Work>, Vec<Work>) = others.into_iter().partition(|w| matches!(w, Work::ForgetNetwork(_)));
    let on = |work: Option<&Work>| work.into_iter().for_each(|w| progress.work_on(Mark::Work(w.clone())));
    let mut end = |work: Work, result: Result<(), WorkError>| {
        progress.end(Mark::Work(work.clone()), result.is_ok());
        match (result, &work) {
            (Ok(()), Work::Run(task)) => {
                remember(&places.home, *task, now);
                out.done.push(work);
            }
            (Ok(()), _) => out.done.push(work),
            (Err(e), _) => out.failed.push((work, e)),
        }
        progress.step();
    };
    on(tasks.iter().chain(&nets).chain(&services).next());
    let names: Vec<Task> = tasks.iter().filter_map(|w| if let Work::Run(t) = w { Some(*t) } else { None }).collect();
    if !places.is_real() {
        tasks.into_iter().chain(services).chain(nets).for_each(|work| end(work, Err(WorkError::OtherHome)));
    } else if !names.is_empty() || !services.is_empty() || !nets.is_empty() {
        let named: Vec<&str> = nets.iter().filter_map(|w| if let Work::ForgetNetwork(n) = w { Some(n.as_str()) } else { None }).collect();
        let files = |w: &Work| found.services.iter().find(|s| matches!(w, Work::StopService(p) if s.paths.first() == Some(p))).map_or(&[][..], |s| &s.files);
        let things: Vec<_> = services.iter().flat_map(files).map(|f| (f.path.as_path(), f.root.as_path(), f.id)).collect();
        let plan = Handover::new(&things, &trash(&places.home));
        let script = script(&names) + &forget_script(&named) + &plan.script;
        let answer = if script.is_empty() { None } else { ask_as_administrator(&script, question, progress) };
        let Tuned { done, failed } = endings(&names, answer.as_ref());
        let mut moved = plan.end(answer.as_ref()).into_iter();
        done.into_iter().for_each(|work| end(work, Ok(())));
        failed.into_iter().for_each(|(work, why)| end(work, Err(why)));
        let still = if nets.is_empty() { Vec::new() } else { networks() };
        for work in nets {
            let stays = matches!(&work, Work::ForgetNetwork(name) if still.contains(name));
            let why = if is_declined(answer.as_ref()) { WorkError::NoPassword } else { WorkError::StillAllowed };
            end(work, if stays { Err(why) } else { Ok(()) });
        }
        for work in services {
            let all: Vec<_> = moved.by_ref().take(files(&work).len()).collect();
            let known = !all.is_empty();
            let result = all.into_iter().try_for_each(|r| r.map(drop)).map_err(WorkError::File);
            end(work, if known { result } else { Err(WorkError::File(RemoveError::Gone)) });
        }
    }
    let (tabs, others): (Vec<Work>, Vec<Work>) = others.into_iter().partition(|w| matches!(w, Work::CloseTab(_)));
    let keys: Vec<TabKey> = tabs.iter().filter_map(|w| if let Work::CloseTab(key) = w { Some(key.clone()) } else { None }).collect();
    if !keys.is_empty() {
        on(tabs.first());
        let results = if places.is_real() { tabs::close(&keys, progress) } else { keys.iter().map(|_| Err(WorkError::OtherHome)).collect() };
        tabs.into_iter().zip(results).for_each(|(work, result)| end(work, result));
    }
    let (entries, others): (Vec<Work>, Vec<Work>) = others.into_iter().partition(|w| matches!(w, Work::Forget(..)));
    on(entries.first());
    forget(entries, places, progress, &mut end);
    for work in others {
        if progress.is_stopped() {
            break;
        }
        on(Some(&work));
        let result = match &work {
            Work::Run(Task::FreePurgeable) if places.is_real() => match free_purgeable(progress) {
                0 => Err(WorkError::NothingFreed),
                _ => Ok(()),
            },
            Work::Run(Task::FreePurgeable | Task::RefreshPreviews | Task::TidyOpenWith) if !places.is_real() => Err(WorkError::OtherHome),
            Work::Run(Task::RefreshPreviews) => refresh_previews(progress),
            Work::Run(Task::TidyOpenWith) => tidy_open_with(progress),
            Work::Run(_) => pack_index(&places.home, machine, progress),
            Work::StopLogin(_) | Work::Revoke(..) if !places.is_real() => Err(WorkError::OtherHome),
            Work::StopService(_) | Work::Update(_) | Work::CloseTab(_) | Work::ForgetNetwork(_) | Work::Forget(..) => Err(WorkError::Unfinished),
            Work::Erase(id, trace) => match BROWSERS.iter().find(|b| b.id == *id) {
                Some(browser) => browsers::erase(browser, *trace, places, machine, progress),
                None => Err(WorkError::Unfinished),
            },
            Work::Uninstall(key) => programs::uninstall(key, places, progress),
            Work::StopLogin(login) if lists::remove_login(login) => Ok(()),
            Work::StopLogin(_) => Err(WorkError::File(RemoveError::NotAllowed)),
            Work::Revoke(client, rights) => rights::revoke(client, rights, places).then_some(()).ok_or(WorkError::StillAllowed),
            Work::Quit(process) => busy::quit(*process, &found.busy, progress).then_some(()).ok_or(WorkError::StaysOpen),
            Work::EndServer(process) => servers::end(*process, &found.servers, progress).then_some(()).ok_or(WorkError::KeepsRunning),
            Work::Eject(volume) => images::eject(volume, &found.images, progress).then_some(()).ok_or(WorkError::ImageInUse),
            Work::StopAgent(path) => match found.agents.iter().find(|a| a.path == *path) {
                Some(agent) => stop_agent(agent, &places.home, places.is_real()),
                None => Err(WorkError::File(RemoveError::Gone)),
            },
        };
        end(work, result);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(Places, #[allow(dead_code)] tempfile::TempDir);

    impl Home {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            Self(Places::like_a_mac(crate::sys::real(dir.path()).unwrap()), dir)
        }
        fn at(&self, file: &str) -> PathBuf {
            self.0.home.join(file)
        }
        fn put(&self, file: &str, text: &str) {
            fs::create_dir_all(self.at(file).parent().unwrap()).unwrap();
            fs::write(self.at(file), text).unwrap();
        }
        fn agent(&self, label: &str, words: &[&str], more: &str) {
            let words: String = words.iter().map(|w| format!("<string>{w}</string>")).collect();
            let text = format!(
                "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>Label</key><string>{label}</string><key>ProgramArguments</key><array>{words}</array>{more}</dict></plist>"
            );
            self.put(&format!("Library/LaunchAgents/{label}.plist"), &text);
        }
        fn scan(&self) -> Startup {
            scan(&self.0, &Machine::default(), &Progress::default(), 1_000_000_000)
        }
    }

    const AT_LOGIN: &str = "<key>RunAtLoad</key><true/>";

    /// These lists belong to the Mac, not to a folder that merely looks like a home.
    #[test]
    fn recent_items_of_another_home_stay() {
        let h = Home::new();
        let works = vec![Work::Forget(Recent::Apps, "a".into()), Work::Forget(Recent::Downloads, "b".into())];
        let out = tune(works, &Startup::default(), &h.0, &Machine::default(), "", &Progress::default(), 0);
        assert!(out.done.is_empty() && out.failed.len() == 2 && out.failed.iter().all(|f| f.1 == WorkError::OtherHome));
    }

    #[cfg(unix)]
    #[test]
    fn agents_go_by_their_app() {
        let h = Home::new();
        h.agent("com.maker.sync", &["/bin/sh", "/Applications/Notes Plus.app/Contents/Helpers/Sync.app/Contents/MacOS/sync"], AT_LOGIN);
        h.agent("com.me.backup", &["/bin/sh"], "<key>StartInterval</key><integer>60</integer><key>RunAtLoad</key><false/>");
        h.agent("com.me.listener", &["/bin/sh"], "<key>KeepAlive</key><false/>");
        h.agent("com.apple.mine", &["/bin/sh"], AT_LOGIN);
        h.agent("com.gone.helper", &["/no/such/program"], AT_LOGIN);
        h.put("Library/LaunchAgents/broken.plist", "not a list");
        let found = h.scan();
        let rows: Vec<_> = found.agents.iter().map(|a| (a.name.as_str(), a.starts, a.running)).collect();
        assert_eq!(rows, [("com.me.backup", Starts::OnTime, None), ("com.me.listener", Starts::WhenNeeded, None), ("Notes Plus", Starts::AtLogin, None)]);
        assert!(found.logins.is_empty() && found.services.is_empty(), "another folder says nothing about this Mac");
    }

    #[test]
    fn labels_lead_to_their_app() {
        let app = |name: &str, id: &str| Brief { name: name.into(), path: "/".into(), id: id.into() };
        let apps = [
            app("Docker", "com.docker.docker"),
            app("Paint", "com.big.paint"),
            app("Paint Pro", "com.big.paint.pro"),
            app("Editor", "io.github.someone.editor"),
            app("Odd", ""),
        ];
        for (label, name) in [
            ("com.docker.socket", "Docker"),
            ("com.big.Paint.helper", "Paint"),
            ("com.big.paint.pro.helper", "Paint Pro"),
            // More than one app of that maker, another person on the same host, and nobody.
            ("com.big.updater", "com.big.updater"),
            ("io.github.other.tool", "io.github.other.tool"),
            ("org.x.y", "org.x.y"),
        ] {
            assert_eq!(name_of(&Recipe { label: label.into(), words: vec!["/bin/sh".into()], starts: Starts::AtLogin }, &apps), name);
        }
    }

    #[test]
    fn a_folder_that_looks_like_a_home_changes_nothing_on_this_mac() {
        let h = Home::new();
        h.agent("com.me.backup", &["/bin/sh"], AT_LOGIN);
        let found = h.scan();
        // It was replaced since the scan, so it stays, and nothing reaches the real Trash.
        fs::rename(h.at("Library/LaunchAgents/com.me.backup.plist"), h.at("away")).unwrap();
        h.agent("com.me.backup", &["/bin/sh"], AT_LOGIN);
        let path = found.agents[0].path.clone();
        let works = vec![
            Work::Run(Task::FlushDns),
            Work::StopLogin(Login { path: "/Applications/Safari.app".into(), ..Login::default() }),
            Work::StopAgent(path.clone()),
            Work::Run(Task::RepairHome),
        ];
        let progress = Progress::default();
        let out = tune(works.clone(), &found, &h.0, &Machine::default(), "", &progress, 5);
        // Those with the password come first, and each says for itself that it is over.
        let order = [0, 3, 1, 2].map(|n: usize| (Mark::Work(works[n].clone()), false));
        assert_eq!((progress.ended(0), progress.ended(3), progress.current()), (order.to_vec(), vec![order[3].clone()], Some(order[3].0.clone())));
        assert!(out.done.is_empty() && path.exists() && !log(&h.0.home).exists());
        let reasons: Vec<_> = out.failed.into_iter().map(|f| f.1).collect();
        assert_eq!(reasons, [WorkError::OtherHome, WorkError::OtherHome, WorkError::OtherHome, WorkError::File(RemoveError::Changed)]);
    }

    #[cfg(unix)]
    #[test]
    fn a_large_mail_index_is_packed_while_mail_is_closed() {
        let h = Home::new();
        let index = h.at("Library/Mail/V10/MailData/Envelope Index");
        h.put("Library/Mail/V9/MailData/Envelope Index", "old");
        h.put("Library/Mail/V10/MailData/x", "");
        let sql = |text: &str| ask("/usr/bin/sqlite3", &[index.to_str().unwrap(), text]).unwrap();
        let fill = "CREATE TABLE messages(id INTEGER PRIMARY KEY, subject TEXT); WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i < 30000) \
                    INSERT INTO messages SELECT i, hex(zeroblob(400)) FROM n; DELETE FROM messages WHERE id % 10 > 0;";
        assert!(sql(fill).0);
        let size = || index.metadata().unwrap().len();
        let before = size();
        assert!(before > LARGE_INDEX, "{before}");
        let mail = |found: &Startup| found.chores.iter().find(|c| c.task == Task::SpeedUpMail).copied();
        let chore = Chore { task: Task::SpeedUpMail, last: None, due: true, busy: false, room: None };
        assert_eq!(mail(&h.scan()), Some(chore));

        let run = |machine: &Machine| tune(vec![Work::Run(Task::SpeedUpMail)], &h.scan(), &h.0, machine, "", &Progress::default(), 999_999_999);
        let mut open = Machine::default();
        open.add_app(Some("com.apple.mail"), None);
        assert_eq!(run(&open).failed[0].1, WorkError::MailIsOpen);
        assert_eq!(size(), before);
        assert_eq!(run(&Machine::default()).done, [Work::Run(Task::SpeedUpMail)]);
        assert!(size() < before / 5 && sql("SELECT count(*) FROM messages").1.trim() == "3000");
        // Small now, so there is nothing to gain; and it was remembered.
        assert_eq!(mail(&h.scan()), None);
        assert_eq!(last_runs(&h.0.home).get("speed-up-mail"), Some(&999_999_999));
    }

    #[cfg(unix)]
    #[test]
    fn one_script_tells_how_each_task_ended() {
        let tasks = [Task::FlushDns, Task::RepairHome, Task::ReindexSpotlight];
        let text = script(&tasks);
        assert_eq!(text.lines().count(), 3);
        assert!(text.contains(&format!("resetUserPermissions / {}", user())));
        let ended = |answer: Option<(bool, String)>| endings(&tasks, answer.as_ref());
        let mixed = ended(Some((true, "flush-dns 0\nrepair-home 1\nreindex-spotlight 0\n".into())));
        assert_eq!(mixed.done, [Work::Run(Task::FlushDns), Work::Run(Task::ReindexSpotlight)]);
        assert_eq!(mixed.failed, [(Work::Run(Task::RepairHome), WorkError::Unfinished)]);
        let all = |answer, why: WorkError| {
            let Tuned { done, failed } = ended(answer);
            done.is_empty() && failed.len() == 3 && failed.iter().all(|f| f.1 == why)
        };
        assert!(all(Some((false, "execution error: User canceled. (-128)".into())), WorkError::NoPassword));
        assert!(all(None, WorkError::Unfinished));
        // The shell understands it; the tools themselves aren't run here.
        assert!(ask("/bin/sh", &["-n", "-c", &text]).unwrap().0);
        let harmless = "{ true; } >/dev/null 2>&1; echo \"flush-dns $?\"\n{ false; } >/dev/null 2>&1; echo \"repair-home $?\"\n";
        assert_eq!(ask("/bin/sh", &["-c", harmless]).unwrap().1, "flush-dns 0\nrepair-home 1\n");
    }
}
