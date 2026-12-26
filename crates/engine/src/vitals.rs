//! How this Mac is doing at this moment. Nothing here runs by itself: the numbers are read when somebody looks.
use crate::machine::ask;
use crate::net::{self, Device, Drive, Network};
use crate::walk::Walker;
use cleancraft_core::alerts::{LOW_DISK, is_hogging, is_nearly_full};
use objc2_foundation::{NSProcessInfo, NSProcessInfoThermalState};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
    pub plugged: bool,
    /// How much of its first capacity it still holds, in percent.
    pub health: Option<u8>,
    pub cycles: Option<u32>,
}

/// An app with everything that runs from inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Eater {
    pub name: String,
    /// In percent of one core.
    pub load: f32,
    pub memory: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vitals {
    /// Free and whole size of the disk, in bytes.
    pub disk: Option<(u64, u64)>,
    /// What the disk's own watch over itself says. `None` when it has none.
    pub well: Option<bool>,
    /// Memory in use and all of it, in bytes.
    pub memory: Option<(u64, u64)>,
    /// macOS says that memory is short.
    pub memory_short: bool,
    /// Work of all cores, in percent.
    pub load: Option<u8>,
    pub battery: Option<Battery>,
    /// Seconds since the Mac was started.
    pub awake: Option<u64>,
    pub trash: Option<u64>,
    /// The apps that keep the processor busiest, and those that take the most memory.
    pub busiest: Vec<Eater>,
    pub largest: Vec<Eater>,
    /// `None` without a connection.
    pub network: Option<Network>,
    pub devices: Vec<Device>,
    /// Other disks that are connected.
    pub drives: Vec<Drive>,
    /// So hot that macOS holds the processor back.
    pub hot: bool,
    /// Low Power Mode is on.
    pub saver: bool,
}

/// What matters most right now. The gravest comes first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    FailingDisk,
    Hot,
    /// The app that takes the most memory, and how much.
    ShortMemory(Option<(String, u64)>),
    /// Free bytes.
    FullDisk(u64),
    /// One app that keeps most of the processor busy.
    Hog(String),
    LowPower,
    Well,
}

impl Vitals {
    /// Why this Mac may be slow. `None` before anything was read.
    pub fn verdict(&self) -> Option<Verdict> {
        let (free, whole) = self.disk?;
        let hog = self.busiest.first().filter(|e| self.load.is_some_and(|all| is_hogging(e.load, all)));
        Some(match hog {
            _ if self.well == Some(false) => Verdict::FailingDisk,
            _ if self.hot => Verdict::Hot,
            _ if self.memory_short => Verdict::ShortMemory(self.largest.first().map(|e| (e.name.clone(), e.memory))),
            // On a small disk ten gigabytes are a lot.
            _ if is_nearly_full(free, whole) || free < LOW_DISK.min(whole / 10) => Verdict::FullDisk(free),
            Some(hog) => Verdict::Hog(hog.name.clone()),
            None if self.saver => Verdict::LowPower,
            None => Verdict::Well,
        })
    }
}

fn number(name: &str) -> Option<u64> {
    ask("/usr/sbin/sysctl", &["-n", name])?.1.trim().parse().ok()
}

/// The outermost app a program runs in, or its own name.
fn owner(program: &str) -> &str {
    let whole = program.find(".app/").map_or(program, |end| program.get(..end).unwrap_or(program));
    whole.rsplit('/').next().unwrap_or(whole)
}

/// From lines of `processor memory program`.
fn eaters(text: &str) -> Vec<Eater> {
    let mut all: HashMap<&str, Eater> = HashMap::new();
    for line in text.lines() {
        let mut parts = line.trim_start().splitn(2, char::is_whitespace);
        let (Some(load), Some((memory, program))) = (parts.next(), parts.next().and_then(|r| r.trim_start().split_once(char::is_whitespace))) else { continue };
        // Some languages write a comma.
        let (Ok(load), Ok(kilobytes)) = (load.replace(',', ".").parse::<f32>(), memory.parse::<u64>()) else { continue };
        let name = owner(program.trim());
        let one = all.entry(name).or_insert_with(|| Eater { name: name.to_owned(), load: 0.0, memory: 0 });
        one.load += load;
        one.memory += kilobytes * 1024;
    }
    all.into_values().collect()
}

fn top(all: &[Eater], by: impl Fn(&Eater) -> f64) -> Vec<Eater> {
    let mut all: Vec<Eater> = all.to_vec();
    all.sort_by(|a, b| by(b).total_cmp(&by(a)).then_with(|| a.name.cmp(&b.name)));
    all.truncate(3);
    all
}

/// Used memory the way Activity Monitor counts it: what apps hold, what can't be moved, and what is compressed.
fn used_memory(text: &str) -> Option<u64> {
    let page: u64 = text.lines().next()?.split_once("page size of ")?.1.split(' ').next()?.parse().ok()?;
    let pages = |name: &str| text.lines().find_map(|l| l.strip_prefix(name))?.trim_start_matches(':').trim().trim_end_matches('.').parse::<u64>().ok();
    let apps = pages("Anonymous pages")?.saturating_sub(pages("Pages purgeable").unwrap_or(0));
    Some((apps + pages("Pages wired down")? + pages("Pages occupied by compressor")?) * page)
}

fn battery(state: &str, details: &str) -> Option<Battery> {
    let line = state.lines().find(|l| l.contains("InternalBattery"))?;
    let percent = line.split_once('%')?.0.rsplit(char::is_whitespace).next()?.parse().ok()?;
    // Some macOS versions give a line to each value, others put them all behind one another.
    let detail = |key: &str| {
        let value = details.split_once(key)?.1.trim_start().strip_prefix('=')?.trim_start();
        value.split(|c: char| !c.is_ascii_digit()).next()?.parse::<u32>().ok()
    };
    let share = |now: u32, first: u32| u8::try_from((now * 100 / first.max(1)).min(100)).ok();
    let health =
        detail("\"NominalChargeCapacity\"").or_else(|| detail("\"AppleRawMaxCapacity\"")).zip(detail("\"DesignCapacity\"")).and_then(|(n, f)| share(n, f));
    let plugged = state.contains("'AC Power'");
    Some(Battery { percent, charging: line.contains("; charging"), plugged, health, cycles: detail("\"CycleCount\"") })
}

pub(crate) fn disk(path: &Path) -> Option<(u64, u64)> {
    let path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
    // SAFETY: `statfs` is plain integers and characters, for which zero is valid.
    let mut disk: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is a NUL-terminated string and `disk` a writable `statfs`; both outlive the call.
    let answered = unsafe { libc::statfs(path.as_ptr(), &raw mut disk) } == 0;
    answered.then(|| (disk.f_bavail * u64::from(disk.f_bsize), disk.f_blocks * u64::from(disk.f_bsize)))
}

/// Reads what `diskutil` says about a disk's watch over itself (S.M.A.R.T.).
fn wellness(info: &[u8]) -> Option<bool> {
    match plist::Value::from_reader_xml(info).ok()?.as_dictionary()?.get("SMARTStatus")?.as_string()? {
        "Verified" => Some(true),
        "Failing" | "About to Fail" => Some(false),
        _ => None,
    }
}

/// Whether the disk macOS runs from is well.
pub(crate) fn disk_is_well() -> Option<bool> {
    wellness(ask("/usr/sbin/diskutil", &["info", "-plist", "/"])?.1.as_bytes())
}

/// Whether a cable feeds this Mac.
pub(crate) fn is_plugged() -> bool {
    ask("/usr/bin/pmset", &["-g", "batt"]).is_some_and(|(_, state)| state.contains("'AC Power'"))
}

/// The app that takes the most memory, and all memory there is.
pub(crate) fn largest(all: &[Eater]) -> Option<(&Eater, u64)> {
    all.iter().max_by_key(|e| e.memory).zip(number("hw.memsize"))
}

/// Everything that runs, by app.
pub(crate) fn eaters_now() -> Vec<Eater> {
    eaters(&ask("/bin/ps", &["-Axo", "pcpu=,rss=,comm="]).unwrap_or_default().1)
}

/// 0 when macOS doesn't say.
pub(crate) fn whole_memory() -> u64 {
    number("hw.memsize").unwrap_or_default()
}

/// Reads everything at once. That takes a tenth of a second, or longer on a busy Mac: not for the thread that draws.
pub fn vitals(home: &Path) -> Vitals {
    std::thread::scope(|s| {
        let processes = s.spawn(|| ask("/bin/ps", &["-Axo", "pcpu=,rss=,comm="]).unwrap_or_default().1);
        let memory = s.spawn(|| used_memory(&ask("/usr/bin/vm_stat", &[])?.1).zip(number("hw.memsize")));
        let state = s.spawn(|| ask("/usr/bin/pmset", &["-g", "batt"]).unwrap_or_default().1);
        let details = s.spawn(|| ask("/usr/sbin/ioreg", &["-rn", "AppleSmartBattery", "-d", "1"]).unwrap_or_default().1);
        let cores = s.spawn(|| number("hw.logicalcpu"));
        let started = s.spawn(|| ask("/usr/sbin/sysctl", &["-n", "kern.boottime"])?.1.split_once("sec = ")?.1.split(',').next()?.trim().parse::<u64>().ok());
        let well = s.spawn(disk_is_well);
        let network = s.spawn(Network::now);
        let devices = s.spawn(net::devices);
        let trash = home.join(".Trash");
        let trash = std::fs::read_dir(&trash).ok().map(|_| Walker::default().measure(&trash).bytes);

        let all = eaters(&processes.join().unwrap_or_default());
        let work: f32 = all.iter().map(|e| e.load).sum();
        let cores = cores.join().ok().flatten().filter(|c| *c > 0);
        Vitals {
            disk: disk(home),
            well: well.join().ok().flatten(),
            memory: memory.join().ok().flatten(),
            memory_short: crate::startup::memory_is_short(),
            load: cores.map(|c| (work / c as f32).clamp(0.0, 100.0) as u8),
            battery: battery(&state.join().unwrap_or_default(), &details.join().unwrap_or_default()),
            awake: started.join().ok().flatten().map(|at| crate::history::now().saturating_sub(at)),
            trash,
            busiest: top(&all, |e| e.load.into()),
            largest: top(&all, |e| e.memory as f64),
            network: network.join().ok().flatten(),
            devices: devices.join().unwrap_or_default(),
            drives: net::drives(),
            hot: matches!(NSProcessInfo::processInfo().thermalState(), NSProcessInfoThermalState::Serious | NSProcessInfoThermalState::Critical),
            saver: NSProcessInfo::processInfo().isLowPowerModeEnabled(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gravest_reason_is_told_first() {
        let eater = |name: &str, load, memory| Eater { name: name.into(), load, memory };
        let fine = Vitals { disk: Some((90, 100)), load: Some(95), ..Vitals::default() };
        assert_eq!(Vitals::default().verdict(), None);
        assert_eq!(fine.verdict(), Some(Verdict::Well), "many small things at work are no reason");
        let mut now = Vitals { saver: true, busiest: vec![eater("Film", 99.0, 1)], largest: vec![eater("Web", 1.0, 7)], ..fine };
        assert_eq!(now.verdict(), Some(Verdict::LowPower));
        now.busiest = vec![eater("Film", 380.0, 1)];
        assert_eq!(now.verdict(), Some(Verdict::Hog("Film".into())));
        now.disk = Some((4, 100));
        assert_eq!(now.verdict(), Some(Verdict::FullDisk(4)));
        now.memory_short = true;
        assert_eq!(now.verdict(), Some(Verdict::ShortMemory(Some(("Web".into(), 7)))));
        now.hot = true;
        assert_eq!(now.verdict(), Some(Verdict::Hot));
        now.well = Some(false);
        assert_eq!(now.verdict(), Some(Verdict::FailingDisk));
    }

    #[test]
    fn helpers_count_for_their_app() {
        let text = " 10.5  1000 /Applications/Big Editor.app/Contents/MacOS/Big Editor\n  2,5 500 /Applications/Big Editor.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper\n\
                    99.0 10 /usr/libexec/indexer\nnot a line\n";
        let all = eaters(text);
        assert_eq!(top(&all, |e| e.load.into())[0].name, "indexer");
        assert_eq!(top(&all, |e| e.memory as f64)[0], Eater { name: "Big Editor".into(), load: 13.0, memory: 1500 * 1024 });
    }

    #[test]
    fn the_answers_of_macos_are_read() {
        let memory = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:      6012.\nPages wired down:    100.\nPages purgeable:     50.\n\
                      Anonymous pages:    350.\nPages occupied by compressor:   200.\n";
        assert_eq!(used_memory(memory), Some(600 * 16384));
        assert_eq!(used_memory("nothing"), None);
        let state = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=7667811)\t80%; discharging; 3:10 remaining present: true\n";
        let details = "      \"DesignCapacity\" = 8000\n      \"NominalChargeCapacity\" = 6800\n      \"CycleCount\" = 1118\n";
        assert_eq!(battery(state, details), Some(Battery { percent: 80, charging: false, plugged: false, health: Some(85), cycles: Some(1118) }));
        let packed = "  \"BatteryData\" = {\"DesignCapacity\"=4563,\"NominalChargeCapacity\"=3711,\"CycleCount\"=9}\n";
        assert_eq!(battery(state, packed).and_then(|b| b.health.zip(b.cycles)), Some((81, 9)));
        assert_eq!(battery("Now drawing from 'AC Power'\n", ""), None);
        let charging = battery("Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t5%; charging; 1:00 remaining\n", "").unwrap();
        assert!(charging.charging && charging.plugged && charging.health.is_none());
    }

    #[test]
    fn only_a_disk_that_says_so_is_failing() {
        let info = |status: &str| format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>SMARTStatus</key><string>{status}</string></dict></plist>");
        let all = ["Verified", "Failing", "Not Supported"].map(|s| wellness(info(s).as_bytes()));
        assert_eq!(all, [Some(true), Some(false), None]);
        assert_eq!((wellness(b""), wellness(b"<plist version=\"1.0\"><dict/></plist>")), (None, None));
    }

    /// Only looks.
    #[test]
    fn this_mac_answers() {
        let home = tempfile::tempdir().unwrap();
        let now = vitals(home.path());
        let (free, whole) = now.disk.unwrap();
        let (used, all) = now.memory.unwrap();
        assert!(free <= whole && used <= all && used > 0 && now.load.is_some_and(|l| l <= 100), "{now:?}");
        assert!(now.awake.is_some_and(|s| s > 0) && !now.busiest.is_empty() && now.trash.is_none());
    }
}
