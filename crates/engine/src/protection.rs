//! The Protection page: malware, what browsers and macOS remember about a person, what apps may do, and which of
//! macOS's own protections are off.
use crate::browsers;
use crate::cleanup::{Item, Report};
use crate::lists;
use crate::machine::{Machine, Places, ask};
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
    pub recents: Vec<(Recent, usize)>,
    /// The gravest first.
    pub weak: Vec<Weak>,
}

/// The malware on this Mac.
pub(crate) struct Malware {
    pub items: Vec<Item>,
    /// Folders macOS would not let us look into.
    pub blocked: Vec<PathBuf>,
    pub checked: Option<usize>,
}

/// `counts` says whether the walker's progress is that of this search.
pub(crate) fn malware(places: &Places, machine: &Machine, walker: &Walker, look: Look, counts: bool) -> Malware {
    let progress = &walker.progress;
    let (rules, (files, blocked)) = rayon::join(Rules::of_macos, || threats::gather(places, look, progress));
    if counts {
        // One more for everything else on the page.
        progress.expect(files.len() + 1);
    }
    let Some(rules) = rules else { return Malware { items: Vec::new(), blocked, checked: None } };
    let hits = threats::compare(&files, &rules, &places.home, progress, || {
        if counts {
            progress.step();
        }
    });
    Malware { items: threats::items(hits, places, machine, walker), blocked, checked: Some(files.len()) }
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
    let count = |kind: Recent| Some((kind, lists::count(kind))).filter(|(_, n)| *n > 0);
    std::thread::scope(|s| {
        // These mostly wait for macOS.
        let recents = Recent::ALL.map(|kind| s.spawn(move || if real { count(kind) } else { None }));
        let weak = s.spawn(|| if real { weak() } else { Vec::new() });
        let grants = s.spawn(|| rights::scan(places));
        let (Malware { mut items, blocked, checked }, traces) =
            rayon::join(|| malware(places, machine, walker, look, true), || browsers::scan(places, machine, walker));
        items.extend(traces);
        let found = Protection {
            checked,
            grants: grants.join().unwrap_or_default(),
            personal: rights::is_personal(places),
            recents: recents.into_iter().filter_map(|r| r.join().ok().flatten()).collect(),
            weak: weak.join().unwrap_or_default(),
        };
        walker.progress.step();
        (Report { items, blocked, ..Report::default() }, found)
    })
}
