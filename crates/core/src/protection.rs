//! What the Protection page knows: which files can hold something that runs, where browsers keep what they
//! remember, what apps can be allowed to do, and which of macOS's own protections can be off.
//! What the page looks at was compared with CleanMyMac (MECHANICS.md).

// ---- Files that run ----

/// The rules of macOS look at nothing larger.
pub const LARGEST: u64 = 100_000_000;
/// Nothing shorter can do harm.
pub const SMALLEST: u64 = 16;

/// Scripts for what macOS brings along. They can come without a mark at their beginning.
const SCRIPTS: &[&str] = &["applescript", "command", "pl", "py", "rb", "scpt", "sh", "tool"];

/// Parts of programs and installers. They need no mark to do their work.
const PROGRAMS: &[&str] = &["bundle", "dylib", "exe", "node", "pkg", "so"];

/// Whether the name alone says that a file may be part of a program.
pub fn is_program(extension: &str) -> bool {
    PROGRAMS.iter().any(|p| p.eq_ignore_ascii_case(extension))
}

/// How files begin that macOS can run: programs, scripts, packed AppleScripts, installers and Windows programs.
const BEGINNINGS: &[&[u8]] = &[
    &[0xCF, 0xFA, 0xED, 0xFE],
    &[0xCE, 0xFA, 0xED, 0xFE],
    &[0xFE, 0xED, 0xFA, 0xCF],
    &[0xFE, 0xED, 0xFA, 0xCE],
    &[0xCA, 0xFE, 0xBA, 0xBE],
    &[0xCA, 0xFE, 0xBA, 0xBF],
    b"#!",
    b"FasdUAS",
    b"JsOsaDAS",
    b"xar!",
    b"MZ",
];

/// Whether the name alone says that a file is a script.
pub fn is_script(extension: &str) -> bool {
    SCRIPTS.iter().any(|s| s.eq_ignore_ascii_case(extension))
}

/// Whether a file that begins like this can run.
pub fn can_run(beginning: &[u8]) -> bool {
    BEGINNINGS.iter().any(|b| beginning.starts_with(b))
}

/// What macOS protects by itself: nothing but Apple's updates can change it.
pub fn is_sealed(path: &str) -> bool {
    let within = |folder: &str| path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'));
    ["/System", "/bin", "/sbin", "/Library/Apple"].into_iter().any(within) || (within("/usr") && !within("/usr/local"))
}

/// A threat's name from a rule: what Apple calls it, or the name of the rule.
pub fn threat_name(rule: &str, description: Option<&str>) -> String {
    let said = description.map(str::trim).filter(|d| !d.is_empty() && !d.contains(char::is_whitespace));
    said.unwrap_or_else(|| rule.trim_start_matches("XProtect_")).to_owned()
}

// ---- Browsers ----

/// What a browser remembers about its person. Passwords, cards and bookmarks are never touched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Trace {
    Cookies,
    /// In browsers like Chrome this holds the downloads too.
    History,
    Downloads,
    /// What was typed into search fields and forms.
    Forms,
    /// The tabs that were open last.
    Tabs,
}

/// One trace in a profile folder.
#[derive(Clone, Copy, Debug)]
pub struct Trail {
    pub trace: Trace,
    /// Files and folders in the profile. For Safari, in the home folder.
    pub files: &'static [&'static str],
    /// The databases with one line for each thing remembered, of which a profile has one, and the table.
    pub table: Option<Table>,
}

type Table = (&'static [&'static str], &'static str);

const fn trail(trace: Trace, files: &'static [&'static str], table: Option<Table>) -> Trail {
    Trail { trace, files, table }
}

const CHROMIUM: &[Trail] = &[
    trail(Trace::Cookies, &["Network/Cookies", "Cookies"], Some((&["Network/Cookies", "Cookies"], "cookies"))),
    trail(Trace::History, &["History", "Visited Links", "Top Sites", "Shortcuts"], Some((&["History"], "urls"))),
    trail(Trace::Tabs, &["Sessions"], None),
];

/// Its history is in one file with the bookmarks, so it isn't here.
const FIREFOX: &[Trail] = &[
    trail(Trace::Cookies, &["cookies.sqlite"], Some((&["cookies.sqlite"], "moz_cookies"))),
    trail(Trace::Forms, &["formhistory.sqlite"], Some((&["formhistory.sqlite"], "moz_formhistory"))),
    trail(Trace::Tabs, &["sessionstore.jsonlz4", "sessionstore-backups"], None),
];

const SAFARI: &[Trail] = &[
    trail(Trace::Cookies, &["Library/Containers/com.apple.Safari/Data/Library/Cookies/Cookies.binarycookies"], None),
    trail(Trace::History, &["Library/Safari/History.db"], Some((&["Library/Safari/History.db"], "history_items"))),
    trail(Trace::Downloads, &["Library/Safari/Downloads.plist"], None),
    trail(Trace::Tabs, &["Library/Safari/LastSession.plist", "Library/Safari/RecentlyClosedTabs.plist"], None),
];

/// How a browser arranges its folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Profiles are folders with a `Preferences` file: the browser's folder itself or the ones in it.
    Chromium,
    /// Profiles are the folders in `Profiles`.
    Firefox,
    Safari,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Browser {
    pub name: &'static str,
    /// The bundle id.
    pub id: &'static str,
    /// In `Library/Application Support`.
    pub folder: &'static str,
    pub family: Family,
}

impl Browser {
    pub fn trails(&self) -> &'static [Trail] {
        match self.family {
            Family::Chromium => CHROMIUM,
            Family::Firefox => FIREFOX,
            Family::Safari => SAFARI,
        }
    }
}

const fn browser(name: &'static str, id: &'static str, folder: &'static str, family: Family) -> Browser {
    Browser { name, id, folder, family }
}

pub const BROWSERS: &[Browser] = &[
    browser("Safari", "com.apple.Safari", "", Family::Safari),
    browser("Chrome", "com.google.Chrome", "Google/Chrome", Family::Chromium),
    browser("Chrome Beta", "com.google.Chrome.beta", "Google/Chrome Beta", Family::Chromium),
    browser("Chrome Canary", "com.google.Chrome.canary", "Google/Chrome Canary", Family::Chromium),
    browser("Chromium", "org.chromium.Chromium", "Chromium", Family::Chromium),
    browser("Edge", "com.microsoft.edgemac", "Microsoft Edge", Family::Chromium),
    browser("Brave", "com.brave.Browser", "BraveSoftware/Brave-Browser", Family::Chromium),
    browser("Vivaldi", "com.vivaldi.Vivaldi", "Vivaldi", Family::Chromium),
    browser("Opera", "com.operasoftware.Opera", "com.operasoftware.Opera", Family::Chromium),
    browser("Arc", "company.thebrowser.Browser", "Arc/User Data", Family::Chromium),
    browser("Yandex", "ru.yandex.desktop.yandex-browser", "Yandex/YandexBrowser", Family::Chromium),
    browser("Firefox", "org.mozilla.firefox", "Firefox", Family::Firefox),
    browser("Zen", "app.zen-browser.zen", "zen", Family::Firefox),
];

// ---- What apps are allowed to do ----

macro_rules! rights {
    ($($name:ident = $service:literal, $title:literal;)*) => {
        /// Something macOS asks a person about before an app may do it.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Right { $($name),* }

        impl Right {
            pub const ALL: &[Self] = &[$(Self::$name),*];

            /// What macOS calls it, without `kTCCService`.
            pub fn service(self) -> &'static str {
                match self { $(Self::$name => $service),* }
            }

            /// English, which is also the translation key.
            pub fn title(self) -> &'static str {
                match self { $(Self::$name => $title),* }
            }
        }
    };
}

// The ones that say the most about an app come first.
rights! {
    Camera = "Camera", "Camera";
    Microphone = "Microphone", "Microphone";
    Screen = "ScreenCapture", "Screen Recording";
    Sound = "AudioCapture", "Sound Recording";
    Disk = "SystemPolicyAllFiles", "Full Disk Access";
    Accessibility = "Accessibility", "Accessibility";
    Input = "ListenEvent", "Input Monitoring";
    Typing = "PostEvent", "Typing and Clicking";
    Remote = "RemoteDesktop", "Remote Control";
    Desktop = "SystemPolicyDesktopFolder", "Desktop Folder";
    Documents = "SystemPolicyDocumentsFolder", "Documents Folder";
    Downloads = "SystemPolicyDownloadsFolder", "Downloads Folder";
    Network = "SystemPolicyNetworkVolumes", "Network Disks";
    Removable = "SystemPolicyRemovableVolumes", "Removable Disks";
    Contacts = "AddressBook", "Contacts";
    Calendar = "Calendar", "Calendar";
    Reminders = "Reminders", "Reminders";
    Photos = "Photos", "Photos";
    Speech = "SpeechRecognition", "Speech Recognition";
    Bluetooth = "BluetoothAlways", "Bluetooth";
    Automation = "AppleEvents", "Controlling Other Apps";
}

impl Right {
    /// The right behind a name like `kTCCServiceCamera`.
    pub fn of(service: &str) -> Option<Self> {
        let name = service.strip_prefix("kTCCService")?;
        Self::ALL.iter().copied().find(|r| r.service() == name)
    }
}

/// The lists of the Apple menu's "Recent Items".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Recent {
    Documents,
    Apps,
    Servers,
}

impl Recent {
    pub const ALL: [Self; 3] = [Self::Documents, Self::Apps, Self::Servers];
}

/// A protection of macOS that is off. The gravest comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Weak {
    /// Changed system files wouldn't be noticed.
    SystemIntegrity,
    /// Apps open without being checked.
    Gatekeeper,
    /// macOS doesn't fetch security updates and new malware rules by itself.
    Updates,
    /// The disk can be read without the password.
    FileVault,
    /// Any app may take connections from outside.
    Firewall,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_can_run() {
        for (beginning, runs) in [(&b"#!/bin/sh"[..], true), (&[0xCF, 0xFA, 0xED, 0xFE, 7], true), (b"%PDF-1.7", false), (b"#", false), (b"", false)] {
            assert_eq!(can_run(beginning), runs, "{beginning:?}");
        }
        assert!(is_script("SH") && is_script("scpt") && !is_script("txt") && !is_script(""));
    }

    #[test]
    fn leaves_what_macos_protects() {
        for (path, sealed) in [
            ("/System/Library/x", true),
            ("/usr/bin/true", true),
            ("/usr/local/bin/x", false),
            ("/Systems/x", false),
            ("/Library/Apple/x", true),
            ("/Library/LaunchAgents/x", false),
            ("/Applications/A.app", false),
        ] {
            assert_eq!(is_sealed(path), sealed, "{path}");
        }
    }

    #[test]
    fn threats_have_the_name_apple_gives_them() {
        assert_eq!(threat_name("XProtect_MACOS_644e18d", Some("MACOS.644e18d")), "MACOS.644e18d");
        assert_eq!(threat_name("XProtect_AdLoad_B", Some("a longer text")), "AdLoad_B");
        assert_eq!(threat_name("GenieoDropper", None), "GenieoDropper");
    }

    #[test]
    fn rights_are_found_by_service() {
        assert_eq!(Right::of("kTCCServiceScreenCapture"), Some(Right::Screen));
        assert_eq!(Right::of("kTCCServiceUbiquity"), None);
        let services: std::collections::HashSet<_> = Right::ALL.iter().map(|r| r.service()).collect();
        assert_eq!(services.len(), Right::ALL.len());
    }

    #[test]
    fn browsers_have_their_own_folders() {
        let folders: std::collections::HashSet<_> = BROWSERS.iter().map(|b| b.folder).collect();
        assert_eq!(folders.len(), BROWSERS.len());
        // A trail must not lead out of the profile.
        assert!(BROWSERS.iter().flat_map(|b| b.trails()).flat_map(|t| t.files).all(|f| !f.starts_with('/') && !f.contains("..")));
    }
}
