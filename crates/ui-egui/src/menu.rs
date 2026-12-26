//! What the menu in the menu bar says, and the menus beside the Apple logo. The app draws them with macOS's own menus.
use crate::i18n::{fill, tr};
use crate::pages::Page;
use buton3d::pages::size_text;
use cleancraft_engine::{DeviceKind, Eater, Guard, Link, Network, Prefs, Site, Speed, Verdict, Vitals};

/// What a line of the menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Open,
    SmartCare,
    Trash,
    Memory,
    /// Handled in the menu itself: no window has to open for it.
    Speed,
    Settings,
    /// Installs the newer CleanCraft.
    Renew,
    /// Shows what CleanCraft is and which version.
    About,
    /// Looks whether there is a newer CleanCraft.
    Look,
    /// Opens a page by its place in the sidebar, from 1.
    Part(usize),
    Visit(Site),
    Quit,
}

/// What macOS itself does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Native {
    Hide,
    HideOthers,
    ShowAll,
    Quit,
    Close,
    Minimize,
    Zoom,
    AllToFront,
}

/// A line of a menu beside the Apple logo, with its key that is pressed together with ⌘.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Do(Choice, String, Option<char>),
    Native(Native, String, Option<char>),
    /// The services of other apps, which macOS lists by itself.
    Services(String),
    Line,
}

/// What macOS adds to a menu by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Plain,
    /// The open windows.
    Windows,
    /// A field to search all menus.
    Help,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub title: String,
    pub kind: Kind,
    pub entries: Vec<Entry>,
}

/// The menus beside the Apple logo.
pub fn bar() -> Vec<Menu> {
    let act = |choice, text: &str, key| Entry::Do(choice, text.to_owned(), key);
    let native = |native, text: &str, key| Entry::Native(native, text.to_owned(), key);
    let menu = |title: &str, kind, entries| Menu { title: title.to_owned(), kind, entries };
    let own = vec![
        act(Choice::About, tr("About CleanCraft"), None),
        Entry::Line,
        act(Choice::Settings, &format!("{}…", tr("Settings")), Some(',')),
        act(Choice::Look, tr("Check for Updates…"), None),
        Entry::Line,
        Entry::Services(tr("Services").to_owned()),
        Entry::Line,
        native(Native::Hide, tr("Hide CleanCraft"), Some('h')),
        native(Native::HideOthers, tr("Hide Others"), Some('h')),
        native(Native::ShowAll, tr("Show All"), None),
        Entry::Line,
        native(Native::Quit, tr("Quit CleanCraft"), Some('q')),
    ];
    // ⌘1 to ⌘9, and ⌘0 for the tenth.
    let pages = Page::SIDEBAR.iter().zip("1234567890".chars()).enumerate();
    let pages = pages.map(|(i, (page, key))| act(Choice::Part(i + 1), page.label(), Some(key))).collect();
    let window = vec![
        native(Native::Minimize, tr("Minimize"), Some('m')),
        native(Native::Zoom, tr("Zoom"), None),
        native(Native::Close, tr("Close Window"), Some('w')),
        Entry::Line,
        native(Native::AllToFront, tr("Bring All to Front"), None),
    ];
    let help = vec![
        act(Choice::Visit(Site::Home), tr("CleanCraft on GitHub"), None),
        act(Choice::Visit(Site::Release), tr("What's New"), None),
        act(Choice::Visit(Site::Report), tr("Report a Problem"), None),
    ];
    vec![
        menu("CleanCraft", Kind::Plain, own),
        menu(tr("Go"), Kind::Plain, pages),
        menu(tr("Window"), Kind::Windows, window),
        menu(tr("Help"), Kind::Help, help),
    ]
}

/// The test of the connection's speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Test {
    #[default]
    Never,
    Running,
    /// `None` if it didn't work.
    Done(Option<Speed>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// A title above the lines that follow.
    Head(&'static str),
    /// The name of a symbol of macOS, and a line that only says something.
    Fact(&'static str, String),
    Do(Choice, String),
    Line,
}

const WEEK: u64 = 7 * 86_400;

fn time(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3600 % 24, seconds / 60 % 60);
    if days > 0 { fill("{} d {} h", &[&days.to_string(), &hours.to_string()]) } else { fill("{} h {} min", &[&hours.to_string(), &minutes.to_string()]) }
}

/// "250 Mbit/s": lines are sold in bits.
fn bits(speed: u64) -> String {
    match speed {
        1_000_000_000.. => format!("{:.1} Gbit/s", speed as f64 / 1e9),
        10_000_000.. => format!("{} Mbit/s", speed / 1_000_000),
        _ => format!("{:.1} Mbit/s", speed as f64 / 1e6),
    }
}

/// What a finished test says.
pub fn tested(speed: Option<Speed>) -> String {
    let Some(speed) = speed else { return tr("The speed couldn't be tested. Is this Mac online?").to_owned() };
    let delay = speed.delay.map(|d| format!(" · {d} ms")).unwrap_or_default();
    format!("{}{delay}", fill("Speed: ↓ {} · ↑ {}", &[&bits(speed.down), &bits(speed.up)]))
}

fn network(now: &Network, before: Option<&Network>) -> Vec<Row> {
    let (symbol, name) = match now.link {
        Link::Wifi(_) => ("wifi", "Wi-Fi"),
        Link::Wired => ("cable.connector", tr("cable")),
        Link::Phone => ("personalhotspot", tr("through a phone")),
    };
    let name = if now.vpn { format!("{name}, VPN") } else { name.to_owned() };
    let speed = before.and_then(|b| now.speed(b)).map(|(down, up)| format!(" · ↓ {}/s ↑ {}/s", size_text(down), size_text(up)));
    let mut rows = vec![Row::Fact(symbol, format!("{}{}", fill("Network: {}", &[&name]), speed.unwrap_or_default()))];
    let warning = match now.link {
        Link::Wifi(Some(Guard::Open)) => tr("This Wi-Fi has no password: be careful what you send"),
        Link::Wifi(Some(Guard::Weak)) => tr("This Wi-Fi uses an old lock that is easily broken"),
        _ => return rows,
    };
    rows.push(Row::Fact("exclamationmark.triangle", warning.to_owned()));
    rows
}

/// What is connected: devices with their charge, then disks with their room.
fn connected(now: &Vitals) -> Vec<Row> {
    let device = |d: &cleancraft_engine::Device| {
        let symbol = match d.kind {
            DeviceKind::Headphones => "headphones",
            DeviceKind::Keyboard => "keyboard",
            DeviceKind::Mouse => "computermouse",
            DeviceKind::Trackpad => "rectangle.and.hand.point.up.left",
            DeviceKind::Other => "dot.radiowaves.left.and.right",
        };
        let text = match d.battery {
            Some(low) if low <= 15 => format!("{} · {low}%, {}", d.name, tr("charge it soon")),
            Some(charge) => format!("{} · {charge}%", d.name),
            None => d.name.clone(),
        };
        Row::Fact(symbol, text)
    };
    let drive = |d: &cleancraft_engine::Volume| Row::Fact("externaldrive", fill("{}: {} free of {}", &[&d.name, &size_text(d.free), &size_text(d.whole)]));
    let all: Vec<Row> = now.devices.iter().map(device).chain(now.drives.iter().map(drive)).collect();
    if all.is_empty() { all } else { [vec![Row::Line, Row::Head(tr("Connected"))], all].concat() }
}

/// The first line: whether something slows this Mac down, and what.
fn verdict(now: &Vitals) -> Option<Row> {
    let text = match now.verdict()? {
        Verdict::FailingDisk => tr("Your disk is failing: back up your files now").to_owned(),
        Verdict::Hot => tr("Your Mac is hot and slows itself down to cool off").to_owned(),
        Verdict::ShortMemory(Some((app, bytes))) => fill("Memory is running short: {} takes {}", &[&app, &size_text(bytes)]),
        Verdict::ShortMemory(None) => tr("Memory is running short").to_owned(),
        Verdict::FullDisk(free) => fill("Your disk is nearly full: {} left", &[&size_text(free)]),
        Verdict::Hog(app) => fill("{} keeps your Mac busy", &[&app]),
        Verdict::LowPower => return Some(Row::Fact("leaf", tr("Low Power Mode makes your Mac slower").to_owned())),
        Verdict::Well => return Some(Row::Fact("checkmark.seal", tr("Nothing slows your Mac down").to_owned())),
    };
    Some(Row::Fact("exclamationmark.triangle", text))
}

/// `before` are the numbers read before these; how much runs through the network is known only between two looks. `newer`
/// is the version of a newer CleanCraft.
pub fn rows(now: &Vitals, before: Option<&Vitals>, test: Test, prefs: &Prefs, newer: Option<&str>) -> Vec<Row> {
    let mut rows: Vec<Row> = verdict(now).into_iter().flat_map(|v| [v, Row::Line]).collect();
    if let Some((free, whole)) = now.disk {
        rows.push(Row::Fact("internaldrive", fill("Disk: {} free of {}", &[&size_text(free), &size_text(whole)])));
    }
    // Bad news about it is the first line.
    if now.well == Some(true) {
        rows.push(Row::Fact("checkmark.circle", tr("Disk health: good").to_owned()));
    }
    if let Some((used, all)) = now.memory {
        let text = fill("Memory: {} of {} in use", &[&size_text(used), &size_text(all)]);
        rows.push(Row::Fact("memorychip", if now.memory_short { format!("{text} · {}", tr("running short")) } else { text }));
    }
    if let Some(load) = now.load {
        rows.push(Row::Fact("cpu", fill("Processor: {}%", &[&load.to_string()])));
    }
    if let Some(b) = now.battery {
        let state = if b.charging {
            tr("charging")
        } else if b.plugged {
            tr("plugged in")
        } else {
            tr("on battery")
        };
        rows.push(Row::Fact("battery.75percent", fill("Battery: {}%, {}", &[&b.percent.to_string(), state])));
        if let Some((health, cycles)) = b.health.zip(b.cycles) {
            rows.push(Row::Fact("heart", fill("Battery health: {}%, {} cycles", &[&health.to_string(), &cycles.to_string()])));
        }
    }
    if let Some(awake) = now.awake {
        let text = fill("Running for {}", &[&time(awake)]);
        rows.push(Row::Fact("clock", if awake >= WEEK && prefs.hints { format!("{text} · {}", tr("a restart would do it good")) } else { text }));
    }
    match &now.network {
        Some(n) => rows.extend(network(n, before.and_then(|b| b.network.as_ref()))),
        // Without a disk there are no numbers yet.
        None if now.disk.is_some() => rows.push(Row::Fact("wifi.slash", tr("Network: not connected").to_owned())),
        None => {}
    }
    match test {
        Test::Running => rows.push(Row::Fact("speedometer", tr("Testing the speed, about 15 seconds…").to_owned())),
        Test::Done(speed) => rows.push(Row::Fact("speedometer", tested(speed))),
        Test::Never => {}
    }
    if prefs.drives {
        rows.extend(connected(now));
    }
    let mut list = |title, all: &[Eater], text: &dyn Fn(&Eater) -> String| {
        if !all.is_empty() {
            rows.extend([Row::Line, Row::Head(title)]);
            rows.extend(all.iter().map(|e| Row::Fact("", format!("{} · {}", e.name, text(e)))));
        }
    };
    let busy: Vec<Eater> = now.busiest.iter().filter(|e| e.load >= 5.0).cloned().collect();
    list(tr("Keep the processor busy"), &busy, &|e| format!("{:.0}%", e.load));
    list(tr("Take the most memory"), &now.largest, &|e| size_text(e.memory));
    rows.push(Row::Line);
    rows.push(Row::Do(Choice::SmartCare, tr("Run Smart Care").to_owned()));
    if now.network.is_some() && test != Test::Running {
        rows.push(Row::Do(Choice::Speed, tr("Test the connection speed").to_owned()));
    }
    if now.memory_short && prefs.hints {
        rows.push(Row::Do(Choice::Memory, tr("Free up memory").to_owned()));
    }
    if let Some(trash) = now.trash.filter(|t| *t > 0 && prefs.hints) {
        rows.push(Row::Do(Choice::Trash, fill("Open the Trash ({})", &[&size_text(trash)])));
    }
    rows.push(Row::Line);
    rows.extend(newer.map(|version| Row::Do(Choice::Renew, fill("Install CleanCraft {}…", &[version]))));
    rows.extend([
        Row::Do(Choice::Open, tr("Open CleanCraft").to_owned()),
        Row::Do(Choice::Settings, format!("{}…", tr("Settings"))),
        Row::Do(Choice::Quit, tr("Quit CleanCraft").to_owned()),
    ]);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use cleancraft_engine::{Device, Volume};

    fn texts(now: &Vitals, test: Test) -> Vec<String> {
        let text = |r: Row| match r {
            Row::Fact(_, text) | Row::Do(_, text) => Some(text),
            Row::Head(text) => Some(text.to_owned()),
            Row::Line => None,
        };
        rows(now, None, test, &Prefs::default(), Some("9.9")).into_iter().filter_map(text).collect()
    }

    #[test]
    fn every_key_does_one_thing() {
        let entries: Vec<Entry> = bar().into_iter().flat_map(|m| m.entries).collect();
        let key = |e: &Entry| match e {
            Entry::Do(_, _, key) => *key,
            // "Hide Others" goes with ⌥ too.
            Entry::Native(n, _, key) => key.filter(|_| *n != Native::HideOthers),
            _ => None,
        };
        let mut keys: Vec<char> = entries.iter().filter_map(key).collect();
        let all = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!((keys.len(), all), (15, 15));
        let pages = entries.iter().filter(|e| matches!(e, Entry::Do(Choice::Part(_), ..))).count();
        assert_eq!(pages, Page::SIDEBAR.len());
        let has = |choice| entries.iter().any(|e| matches!(e, Entry::Do(c, ..) if *c == choice));
        assert!([Choice::About, Choice::Settings, Choice::Look].into_iter().all(has));
    }

    #[test]
    fn the_menu_lists_what_is_connected() {
        let device = |name: &str, battery| Device { name: name.into(), kind: DeviceKind::Mouse, battery };
        let now = Vitals {
            awake: Some(8 * 86_400),
            well: Some(false),
            disk: Some((500, 1000)),
            devices: vec![device("Mouse", Some(12)), device("Keys", None)],
            drives: vec![Volume { name: "Backup".into(), free: 5_000_000_000, whole: 9_000_000_000 }],
            ..Vitals::default()
        };
        let all = texts(&now, Test::Never);
        for line in [
            "Your disk is failing: back up your files now",
            "Running for 8 d 0 h · a restart would do it good",
            "Connected",
            "Mouse · 12%, charge it soon",
            "Keys",
            "Install CleanCraft 9.9…",
        ] {
            assert!(all.iter().any(|t| t == line), "{line} isn't in {all:?}");
        }
        assert!(all.iter().any(|t| t.starts_with("Backup: ") && t.contains("free of")));
        assert_eq!(all[0], "Your disk is failing: back up your files now");
        let bare = Prefs { hints: false, drives: false, ..Prefs::default() };
        let fewer = rows(&now, None, Test::Never, &bare, None);
        assert!(!fewer.iter().any(|r| matches!(r, Row::Do(Choice::Renew, _))));
        assert!(!fewer.iter().any(|r| *r == Row::Head("Connected") || matches!(r, Row::Fact(_, t) if t.contains("restart"))));
        // Without a connection there is nothing to test.
        assert!(!all.iter().any(|t| t.contains("speed")));
    }

    #[test]
    fn a_speed_test_says_how_it_went() {
        let speed = Speed { down: 250_900_000, up: 8_400_000, delay: Some(21) };
        assert_eq!(tested(Some(speed)), "Speed: ↓ 250 Mbit/s · ↑ 8.4 Mbit/s · 21 ms");
        assert!(texts(&Vitals::default(), Test::Done(None)).iter().any(|t| t.starts_with("The speed couldn't be tested")));
        assert_eq!(bits(1_250_000_000), "1.2 Gbit/s");
    }
}
