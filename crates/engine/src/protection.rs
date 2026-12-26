//! The Protection page: malware, what browsers and macOS remember about a person, what apps may do, and which of
//! macOS's own protections are off.
use crate::altered;
use crate::browsers::{self, Scrap};
use crate::cleanup::{Item, Report};
use crate::lists::{self, Entry};
use crate::machine::{Machine, Places, ask};
use crate::photos::Flaw;
use crate::remove::quoted;
use crate::rights::{self, Grant};
use crate::threats::{self, Look, Rules};
use crate::walk::Walker;
use cleancraft_core::protection::{Browser, Recent, Trace, Weak};
use std::path::PathBuf;

/// What there is to say about an item of this page or the Cloud page.
#[derive(Clone, Debug, PartialEq)]
pub enum About {
    /// Malware, under the name Apple gives it.
    Threat {
        name: String,
        /// What macOS calls the things that start it for this person.
        agents: Vec<String>,
        /// Not known malware, but an app that somebody changed. The name is then the one of who signed it since, and
        /// empty if they gave none.
        altered: bool,
    },
    /// What a browser remembers.
    Trace {
        browser: &'static Browser,
        trace: Trace,
        /// How many of its profiles have some.
        profiles: usize,
        /// How many things it remembers, when that can be counted.
        entries: Option<u64>,
    },
    /// What is wrong with a picture that looks like a better one.
    Shot(Flaw),
    /// The app that a download came with.
    Brought(String),
    /// A working copy of a repository.
    WorkingCopy {
        /// What git was told to overlook in it, and no tool makes again.
        overlooked: Vec<String>,
    },
    /// A file in a cloud drive.
    Cloud {
        /// The name of the service.
        drive: String,
        /// Others have it too.
        shared: bool,
    },
}

/// What the scan found besides files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Protection {
    /// How many files were compared with the malware rules. `None` when this Mac has none that can be read.
    pub checked: Option<usize>,
    pub grants: Vec<Grant>,
    /// Whether macOS showed what was allowed for this person alone, like the camera and the microphone.
    pub personal: bool,
    /// The lists of recent items that aren't empty, and how much is in them.
    pub recents: Vec<(Recent, Vec<Entry>)>,
    /// What browsers remember in one database with other things.
    pub scraps: Vec<Scrap>,
    /// The names of the wireless networks this Mac joins by itself.
    pub networks: Vec<String>,
    /// The gravest first.
    pub weak: Vec<Weak>,
}

/// The malware on this Mac.
#[derive(Default)]
pub(crate) struct Malware {
    pub items: Vec<Item>,
    /// Folders macOS would not let us look into.
    pub blocked: Vec<PathBuf>,
    pub checked: Option<usize>,
}

/// Leaves one step to whoever asked, for everything else they look at.
pub(crate) fn malware(places: &Places, machine: &Machine, walker: &Walker, look: Look) -> Malware {
    let progress = &walker.progress;
    let (rules, (files, blocked)) = rayon::join(Rules::of_macos, || threats::gather(places, look, progress));
    progress.expect(files.len() + 1);
    let altered = altered::find(places, progress);
    let hits = rules.as_ref().map(|rules| threats::compare(&files, rules, &places.home, progress, || progress.step()));
    Malware { checked: hits.is_some().then_some(files.len()), items: threats::items(hits.unwrap_or_default(), altered, places, machine, walker), blocked }
}

/// What macOS calls the part of this Mac that does Wi-Fi.
fn wireless() -> Option<String> {
    let ports = ask("/usr/sbin/networksetup", &["-listallhardwareports"]).filter(|a| a.0)?.1;
    let mut lines = ports.lines().skip_while(|l| *l != "Hardware Port: Wi-Fi");
    lines.find_map(|l| l.strip_prefix("Device: ")).map(str::to_owned)
}

/// The networks in the order in which this Mac looks for them.
pub(crate) fn networks() -> Vec<String> {
    let list = wireless().and_then(|device| ask("/usr/sbin/networksetup", &["-listpreferredwirelessnetworks", &device]));
    list.filter(|a| a.0).map(|a| names(&a.1)).unwrap_or_default()
}

/// Only the tab in front isn't part of the name.
fn names(list: &str) -> Vec<String> {
    list.lines().filter_map(|l| l.strip_prefix('\t')).filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

/// What forgets these networks, for an administrator. `None` for a name that can't be handed on as it is.
pub(crate) fn forgetting(network: &str, device: &str) -> Option<String> {
    let plain = !network.contains(char::is_control) && device.chars().all(|c| c.is_ascii_alphanumeric());
    plain.then(|| format!("/usr/sbin/networksetup -removepreferredwirelessnetwork {device} {} >/dev/null 2>&1\n", quoted(network)))
}

/// One script for all of them. What it says doesn't count: the list is read again.
pub(crate) fn forget_script(networks: &[&str]) -> String {
    let device = if networks.is_empty() { None } else { wireless() };
    device.map(|device| networks.iter().filter_map(|n| forgetting(n, &device)).collect()).unwrap_or_default()
}

/// What is said for sure to be off. A Mac that doesn't answer isn't blamed.
fn weak() -> Vec<Weak> {
    let says = |program: &str, args: &[&str], off: &str| ask(program, args).is_some_and(|(_, text)| text.contains(off));
    let update = |key: &str| {
        let file = plist::Value::from_file("/Library/Preferences/com.apple.SoftwareUpdate.plist").ok().and_then(plist::Value::into_dictionary);
        file.and_then(|f| f.get(key)?.as_boolean()) == Some(false)
    };
    let off = |weak: &Weak| match weak {
        Weak::SystemIntegrity => says("/usr/bin/csrutil", &["status"], "status: disabled"),
        Weak::Gatekeeper => says("/usr/sbin/spctl", &["--status"], "assessments disabled"),
        Weak::Updates => update("ConfigDataInstall") || update("CriticalUpdateInstall"),
        Weak::FileVault => says("/usr/bin/fdesetup", &["status"], "FileVault is Off"),
        Weak::Firewall => says("/usr/libexec/ApplicationFirewall/socketfilterfw", &["--getglobalstate"], "State = 0"),
    };
    [Weak::SystemIntegrity, Weak::Gatekeeper, Weak::Updates, Weak::FileVault, Weak::Firewall].into_iter().filter(off).collect()
}

/// Scanning only looks. A folder that merely looks like a home has nothing to do with how this Mac is set up.
pub fn scan(places: &Places, machine: &Machine, walker: &Walker, look: Look) -> (Report, Protection) {
    let real = places.is_real();
    let list = |kind: Recent| lists::entries(kind, &places.home).filter(|e| !e.is_empty()).map(|e| (kind, e));
    std::thread::scope(|s| {
        // These mostly wait for macOS.
        let recents = Recent::ALL.map(|kind| s.spawn(move || if real { list(kind) } else { None }));
        let weak = s.spawn(|| if real { weak() } else { Vec::new() });
        let grants = s.spawn(|| rights::scan(places));
        let scraps = s.spawn(|| browsers::scraps(places, machine));
        let networks = s.spawn(|| if real { networks() } else { Vec::new() });
        let (Malware { mut items, blocked, checked }, traces) =
            rayon::join(|| malware(places, machine, walker, look), || browsers::scan(places, machine, walker));
        items.extend(traces);
        let found = Protection {
            checked,
            grants: grants.join().unwrap_or_default(),
            personal: rights::is_personal(places),
            recents: recents.into_iter().filter_map(|r| r.join().ok().flatten()).collect(),
            scraps: scraps.join().unwrap_or_default(),
            networks: networks.join().unwrap_or_default(),
            weak: weak.join().unwrap_or_default(),
        };
        walker.progress.step();
        (Report { items, blocked, ..Report::default() }, found)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn networks_are_named_as_they_are() {
        assert_eq!(names("Preferred networks on en0:\n\tHome\n\t  Two spaces \n\tJane's 'place'; ls\n"), ["Home", "  Two spaces ", "Jane's 'place'; ls"]);
        let line = forgetting("Jane's; ls", "en0").unwrap();
        assert_eq!(line, "/usr/sbin/networksetup -removepreferredwirelessnetwork en0 'Jane'\\''s; ls' >/dev/null 2>&1\n");
        assert_eq!((forgetting("a\u{1}b", "en0"), forgetting("a", "en0; ls")), (None, None));
    }
}
