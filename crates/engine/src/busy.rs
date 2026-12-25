//! The open apps that make this Mac slow right now, and asking them to quit. They are asked as with ⌘Q.
use crate::crowd::OpenApp;
use crate::machine::Places;
use crate::progress::Progress;
use crate::vitals::{Eater, eaters_now, whole_memory};
use cleancraft_core::alerts::{is_busy, is_restless};
use objc2_app_kit::NSWorkspace;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Busy {
    pub app: OpenApp,
    /// In percent of one core, over the last minute.
    pub load: f32,
    pub memory: u64,
}

/// More than these don't fit into one look.
const MOST: usize = 8;

/// Each app with what runs from inside it. Programs without an app are macOS's own business, or belong to a terminal.
fn pair(apps: Vec<OpenApp>, eaters: &[Eater]) -> impl Iterator<Item = Busy> {
    apps.into_iter().filter_map(|app| {
        let name = app.path.file_stem()?.to_str()?;
        let eater = eaters.iter().find(|e| e.name == name)?;
        Some(Busy { load: eater.load, memory: eater.memory, app })
    })
}

/// Those that work hard come first, then those that take the most memory.
fn pick(apps: Vec<OpenApp>, eaters: &[Eater], all: u64) -> Vec<Busy> {
    let mut found: Vec<Busy> = pair(apps, eaters).filter(|b| is_busy(b.load, b.memory, all)).collect();
    let tens = |b: &Busy| (b.load / 10.0) as u32;
    found.sort_by(|a, b| tens(b).cmp(&tens(a)).then(b.memory.cmp(&a.memory)).then_with(|| a.app.name.cmp(&b.app.name)));
    found.truncate(MOST);
    found
}

pub(crate) fn scan(places: &Places) -> Vec<Busy> {
    if places.is_real() { pick(OpenApp::all(), &eaters_now(), whole_memory()) } else { Vec::new() }
}

/// The app behind the others that works the hardest, if it is too hard, and its percent of one core.
pub(crate) fn restless(eaters: &[Eater]) -> Option<(String, u32)> {
    let front = NSWorkspace::sharedWorkspace().frontmostApplication().map(|app| app.processIdentifier());
    let behind = OpenApp::all().into_iter().filter(|a| Some(a.process) != front).collect();
    let hardest = pair(behind, eaters).filter(|b| is_restless(b.load)).max_by(|a, b| a.load.total_cmp(&b.load))?;
    Some((hardest.app.name, hardest.load as u32))
}

/// Asks the app of the last scan with this process to quit, and waits until it did. It may ask its person first.
pub(crate) fn quit(process: i32, found: &[Busy], progress: &Progress) -> bool {
    const PATIENCE: Duration = Duration::from_secs(20);
    let Some(Busy { app, .. }) = found.iter().find(|b| b.app.process == process) else { return false };
    let end = Instant::now() + PATIENCE;
    let mut asked = false;
    while app.is_open() {
        // Its number may have gone to another program since.
        if !asked && !OpenApp::all().contains(app) {
            return true;
        }
        if !std::mem::replace(&mut asked, true) && !OpenApp::quit(process) {
            return false;
        }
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
    fn only_apps_that_slow_the_mac_down_are_listed() {
        let app = |name: &str| OpenApp { process: 7, name: name.into(), id: format!("com.maker.{name}"), path: format!("/Applications/{name}.app").into() };
        let eater = |name: &str, load, memory| Eater { name: name.into(), load, memory };
        let eaters = [
            eater("Quiet", 3.0, 5),
            eater("Large", 1.0, 30),
            eater("Hard", 180.0, 2),
            eater("Both", 60.0, 20),
            eater("Same", 65.0, 11),
            eater("mds", 300.0, 1),
        ];
        let found = pick(["Quiet", "Large", "Hard", "Both", "Same", "Gone"].map(app).into(), &eaters, 100);
        assert_eq!(found.iter().map(|b| b.app.name.as_str()).collect::<Vec<_>>(), ["Hard", "Both", "Same", "Large"]);
        assert!(!quit(1, &found, &Progress::default()), "only what was listed is asked");
    }
}
