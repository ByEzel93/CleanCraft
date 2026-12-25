//! Two settings of macOS that System Settings doesn't show.
use crate::machine::{Places, ask, ask_as_administrator};
use crate::progress::Progress;
use crate::remove::quoted;
use objc2::AnyThread;
use objc2_foundation::{NSString, NSUserDefaults};
use std::path::Path;
use std::sync::OnceLock;

/// `None` for what this Mac doesn't offer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tweaks {
    /// `sudo` in the terminal takes a finger instead of the password.
    pub touch: Option<bool>,
    /// Finder leaves no `.DS_Store` on network disks and USB sticks.
    pub tidy: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tweak {
    Touch(bool),
    Tidy(bool),
}

/// Apple's own place for changes to `sudo`; an update of macOS leaves it alone.
const SUDO: &str = "/etc/pam.d/sudo_local";
/// As Apple writes it in the template beside that file.
const TOUCH: &str = "auth       sufficient     pam_tid.so";

const FINDER: &str = "com.apple.desktopservices";
const DISKS: [&str; 2] = ["DSDontWriteNetworkStores", "DSDontWriteUSBStores"];

/// Whether this Mac knows a finger of its person. Asked once: it takes a moment.
fn knows_a_finger() -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    let count = || ask("/usr/bin/bioutil", &["-c"])?.1.split_once('\t')?.1.split(' ').next()?.parse::<u32>().ok();
    *KNOWN.get_or_init(|| count().is_some_and(|n| n > 0))
}

fn is_on(text: &str) -> bool {
    text.lines().any(|l| l.starts_with("auth") && l.contains("pam_tid.so"))
}

/// `None` where macOS has no such place, or where another tool looks after it by way of a link.
fn touch(file: &Path) -> Option<bool> {
    file.with_file_name("sudo_local.template").is_file().then_some(())?;
    match file.symlink_metadata() {
        Ok(meta) if !meta.is_file() => None,
        Ok(_) => Some(is_on(&std::fs::read_to_string(file).ok()?)),
        Err(_) => Some(false),
    }
}

/// The new file is written beside the old one and only then takes its place: `sudo` never sees half of it.
fn script(file: &Path, on: bool) -> String {
    let (file, new) = (quoted(&file.to_string_lossy()), quoted(&format!("{}.new", file.display())));
    let text =
        if on { format!("{{ echo {}; if [ -f {file} ]; then cat {file}; fi; }}", quoted(TOUCH)) } else { format!("sed '/^auth.*pam_tid\\.so/d' {file}") };
    format!("{text} > {new} && chmod 444 {new} && mv -f {new} {file}\n")
}

fn finder() -> Option<objc2::rc::Retained<NSUserDefaults>> {
    NSUserDefaults::initWithSuiteName(NSUserDefaults::alloc(), Some(&NSString::from_str(FINDER)))
}

impl Tweaks {
    pub(crate) fn now(places: &Places) -> Self {
        if !places.is_real() {
            return Self::default();
        }
        Self {
            touch: knows_a_finger().then(|| touch(Path::new(SUDO))).flatten(),
            tidy: finder().map(|f| DISKS.iter().all(|key| f.boolForKey(&NSString::from_str(key)))),
        }
    }
}

/// False when it didn't work, also when nobody gave the password. `question` is what macOS says when it asks for it.
pub(crate) fn apply(tweak: Tweak, places: &Places, question: &str) -> bool {
    match tweak {
        _ if !places.is_real() => false,
        Tweak::Touch(on) if touch(Path::new(SUDO)) == Some(on) => true,
        Tweak::Touch(on) => ask_as_administrator(&script(Path::new(SUDO), on), question, &Progress::default()).is_some_and(|a| a.0),
        Tweak::Tidy(on) => finder().is_some_and(|f| {
            DISKS.iter().map(|key| NSString::from_str(key)).for_each(|key| if on { f.setBool_forKey(true, &key) } else { f.removeObjectForKey(&key) });
            true
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sudo_keeps_what_others_wrote() {
        let dir = tempfile::tempdir().unwrap();
        // A quote and a space, as nobody would name it.
        let file = dir.path().join("sudo's local");
        assert_eq!(touch(&file), None, "an older macOS has no such place");
        std::fs::write(dir.path().join("sudo_local.template"), format!("#{TOUCH}\n")).unwrap();
        assert_eq!(touch(&file), Some(false));
        let run = |on| assert!(ask("/bin/sh", &["-c", &script(&file, on)]).unwrap().0);
        let text = || std::fs::read_to_string(&file).unwrap();
        run(true);
        assert_eq!((touch(&file), text()), (Some(true), format!("{TOUCH}\n")));
        run(false);
        assert_eq!((touch(&file), text()), (Some(false), String::new()));
        std::fs::remove_file(&file).unwrap();
        std::fs::write(&file, "# mine\nauth optional pam_reattach.so\n").unwrap();
        run(true);
        assert_eq!(text(), format!("{TOUCH}\n# mine\nauth optional pam_reattach.so\n"));
        run(false);
        assert_eq!(text(), "# mine\nauth optional pam_reattach.so\n");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2, "nothing is left beside it");
        std::fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink("sudo_local.template", &file).unwrap();
        assert_eq!(touch(&file), None, "another tool looks after it");
    }

    #[test]
    fn another_home_changes_nothing_on_this_mac() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::of(dir.path().canonicalize().unwrap());
        assert_eq!(Tweaks::now(&places), Tweaks::default());
        assert!(!apply(Tweak::Touch(true), &places, "") && !apply(Tweak::Tidy(true), &places, ""));
    }
}
