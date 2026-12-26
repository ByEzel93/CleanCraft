//! Development servers and databases that wait at a port of this Mac, and ending them. They are found by what listens,
//! not by a list of ports. Often their terminal was closed long ago.
use crate::machine::{Places, ask};
use crate::progress::Progress;
use cleancraft_core::servers::{Kind, kind, seconds};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub process: u32,
    pub kind: Kind,
    /// Where it works. Its project, as a rule.
    pub folder: PathBuf,
    pub ports: Vec<u16>,
    /// Whether other devices in the network can reach it.
    pub is_open: bool,
    /// For how many seconds it has been running.
    pub age: u64,
    pub memory: u64,
    /// What started it is gone, like a terminal that was closed.
    pub is_alone: bool,
    /// Its folder isn't there any more.
    pub is_lost: bool,
    /// When it started, as macOS writes it: another program may get its number later.
    pub started: String,
}

impl Server {
    /// Somebody's own project whose terminal was closed or whose folder is gone. Databases are meant to run by themselves.
    pub fn is_forgotten(&self) -> bool {
        self.is_lost || (self.is_alone && matches!(self.kind, Kind::Project(_)))
    }
}

/// What `lsof` says about listeners: `p` starts a process, `n` is one of its addresses.
fn listeners(text: &str) -> BTreeMap<u32, (BTreeSet<u16>, bool)> {
    let mut all: BTreeMap<u32, (BTreeSet<u16>, bool)> = BTreeMap::new();
    let mut process = None;
    for line in text.lines() {
        if let Some(number) = line.strip_prefix('p') {
            process = number.parse().ok();
        } else if let Some((place, port)) = line.strip_prefix('n').and_then(|n| n.rsplit_once(':'))
            && let (Some(process), Ok(port)) = (process, port.parse())
        {
            let entry = all.entry(process).or_default();
            entry.0.insert(port);
            entry.1 |= !matches!(place, "127.0.0.1" | "[::1]" | "localhost");
        }
    }
    all
}

/// The folder each process works in.
fn folders(text: &str) -> HashMap<u32, PathBuf> {
    let mut all = HashMap::new();
    let mut process = None;
    for line in text.lines() {
        match line.split_at_checked(1) {
            Some(("p", number)) => process = number.parse().ok(),
            Some(("n", path)) => drop(process.map(|p: u32| all.insert(p, PathBuf::from(path)))),
            _ => {}
        }
    }
    all
}

/// One line of `ps`: process, parent, age, memory, the five words of its start, and what it was started with.
struct Line<'a> {
    process: u32,
    parent: u32,
    age: u64,
    memory: u64,
    started: String,
    words: Vec<&'a str>,
}

fn read(line: &str) -> Option<Line<'_>> {
    let mut parts = line.split_whitespace();
    let mut next = || parts.next();
    let (process, parent) = (next()?.parse().ok()?, next()?.parse().ok()?);
    let (age, memory) = (seconds(next()?)?, next()?.parse::<u64>().ok()? * 1024);
    let started: Vec<&str> = (0..5).map_while(|_| next()).collect();
    Some(Line { process, parent, age, memory, started: started.join(" "), words: parts.collect() })
}

/// The file a process runs. What it calls itself may be anything.
fn program(process: u32) -> Option<String> {
    let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer is as large as said, and macOS writes no more than that.
    let length = unsafe { libc::proc_pidpath(process.cast_signed(), path.as_mut_ptr().cast(), path.len() as u32) };
    path.truncate(usize::try_from(length).ok().filter(|n| *n > 0)?);
    String::from_utf8(path).ok()
}

fn list(
    home: &Path,
    ports: &BTreeMap<u32, (BTreeSet<u16>, bool)>,
    lines: &str,
    places: &HashMap<u32, PathBuf>,
    program: impl Fn(u32) -> Option<String>,
) -> Vec<Server> {
    let lines: Vec<Line> = lines.lines().filter_map(read).collect();
    let home = home.to_string_lossy();
    let server = |line: &Line| {
        let (own, is_open) = ports.get(&line.process)?;
        // Workers wait at the ports of the one that started them.
        if ports.get(&line.parent).is_some_and(|(its, _)| own.is_subset(its)) {
            return None;
        }
        let kind = kind(&program(line.process)?, &line.words, &home)?;
        let folder = places.get(&line.process).cloned().unwrap_or_default();
        Some(Server {
            process: line.process,
            kind,
            ports: own.iter().copied().collect(),
            is_open: *is_open,
            age: line.age,
            memory: line.memory,
            is_alone: line.parent == 1,
            // The folder of a disk that isn't connected now may come back.
            is_lost: folder.is_absolute() && !folder.starts_with("/Volumes") && !folder.exists(),
            folder,
            started: line.started.clone(),
        })
    };
    let mut all: Vec<Server> = lines.iter().filter_map(server).collect();
    // Forgotten ones come first, then those that have run the longest.
    all.sort_by_key(|s| (!s.is_forgotten(), std::cmp::Reverse(s.age)));
    all
}

const COLUMNS: &str = "pid=,ppid=,etime=,rss=,lstart=,args=";

/// `kept` are the processes that macOS starts again by itself. They are among the background items.
pub(crate) fn scan(places: &Places, kept: &HashSet<u32>) -> Vec<Server> {
    if !places.is_real() {
        return Vec::new();
    }
    let user = crate::startup::user().to_string();
    let ask = |program: &str, args: &[&str]| ask(program, args).unwrap_or_default().1;
    let mut ports = listeners(&ask("/usr/sbin/lsof", &["-nP", "-iTCP", "-sTCP:LISTEN", "-a", "-u", &user, "-Fn"]));
    ports.retain(|process, _| !kept.contains(process));
    if ports.is_empty() {
        return Vec::new();
    }
    let numbers = ports.keys().map(u32::to_string).collect::<Vec<_>>().join(",");
    let lines = ask("/bin/ps", &["-ww", "-o", COLUMNS, "-p", &numbers]);
    let places_of = folders(&ask("/usr/sbin/lsof", &["-a", "-d", "cwd", "-p", &numbers, "-Fn"]));
    list(&places.home, &ports, &lines, &places_of, program)
}

/// Whether the server still runs, and not another program with its number.
fn is_running(server: &Server) -> bool {
    let line = ask("/bin/ps", &["-ww", "-o", COLUMNS, "-p", &server.process.to_string()]).unwrap_or_default().1;
    line.lines().filter_map(read).any(|l| l.process == server.process && l.started == server.started)
}

/// Asks the server of the last scan with this process to end, as Ctrl-C and a shutdown do, and waits until it did.
/// Databases write down what they still hold first. It is never forced.
pub(crate) fn end(process: u32, found: &[Server], progress: &Progress) -> bool {
    const PATIENCE: Duration = Duration::from_secs(15);
    let Some(server) = found.iter().find(|s| s.process == process) else { return false };
    if !is_running(server) {
        return true;
    }
    // SAFETY: sends a signal to a process of this person that was looked at right before.
    if unsafe { libc::kill(process.cast_signed(), libc::SIGTERM) } != 0 {
        return !is_running(server);
    }
    let end = Instant::now() + PATIENCE;
    while is_running(server) {
        if progress.is_stopped() || Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listeners_are_put_together() {
        let ports = listeners("p10\nf3\nn127.0.0.1:3000\nf4\nn[::1]:3000\np20\nf6\nn*:80\nf7\nn*:443\np21\nf6\nn*:80\np30\nf1\nn*:7000\np40\nf1\nn*:9\n");
        assert_eq!(ports[&20], ([80, 443].into(), true));
        let lines = "   10     1 04-03:11:28   1408 Tue Dec 22 08:00:00 2026     node server.js\n\
                     20     1 10-08:51:25     32 Tue Dec 15 08:00:00 2026 nginx: master process /opt/nginx\n\
                     21    20 10-08:51:25   4400 Tue Dec 15 08:00:00 2026 nginx: worker process\n\
                     30     1 10-08:51:25   4400 Tue Dec 15 08:00:00 2026 /Applications/A.app/Contents/MacOS/A\n\
                     40    39    02:07      10 Sat Dec 26 08:00:00 2026 python3 -m http.server\n";
        let places = folders("p10\nfcwd\nn/nowhere/shop\np20\nfcwd\nn/\np40\nfcwd\nn/usr\n");
        let program = |process| {
            let path = match process {
                10 => "/opt/homebrew/bin/node",
                20 | 21 => "/opt/homebrew/bin/nginx",
                30 => "/Applications/A.app/Contents/MacOS/A",
                _ => "/usr/bin/python3",
            };
            Some(path.to_owned())
        };
        let all = list(Path::new("/Users/me"), &ports, lines, &places, program);
        assert_eq!(all.iter().map(|s| s.process).collect::<Vec<_>>(), [10, 20, 40]);
        let [node, web, python] = all.as_slice() else { panic!("{all:?}") };
        assert_eq!((node.kind.clone(), node.ports.as_slice(), node.is_open), (Kind::Project("server".into()), &[3000][..], false));
        assert!(node.is_lost && node.is_alone && web.is_open && !python.is_alone && !python.is_lost);
        assert!(node.is_forgotten() && !web.is_forgotten() && !python.is_forgotten());
        assert_eq!((python.age, python.memory), (127, 10_240));
    }

    /// A process of this test, on a port of this test.
    #[test]
    fn only_the_process_that_was_found_is_ended() {
        let mut child = std::process::Command::new("/bin/sleep").arg("60").spawn().unwrap();
        let process = child.id();
        let line = ask("/bin/ps", &["-ww", "-o", COLUMNS, "-p", &process.to_string()]).unwrap().1;
        let line = read(&line).unwrap();
        assert_eq!((line.process, line.words.as_slice(), line.started.split(' ').count()), (process, &["/bin/sleep", "60"][..], 5));
        assert_eq!(program(process).as_deref(), Some("/bin/sleep"));
        let server = |started: &str| Server {
            process,
            kind: Kind::Server("nginx"),
            folder: PathBuf::new(),
            ports: vec![1],
            is_open: false,
            age: 0,
            memory: 0,
            is_alone: false,
            is_lost: false,
            started: started.into(),
        };
        assert!(!end(process + 1, &[server(&line.started)], &Progress::default()), "only what was listed");
        assert!(end(process, &[server("Mon Jan 1 00:00:00 2001")], &Progress::default()), "that one is long gone");
        assert!(child.try_wait().unwrap().is_none(), "and this one still runs");
        // Whoever started it has to take note of its end, or it stays on the list.
        let waiting = std::thread::spawn(move || child.wait().unwrap());
        assert!(end(process, &[server(&line.started)], &Progress::default()));
        assert!(!waiting.join().unwrap().success());
    }
}
