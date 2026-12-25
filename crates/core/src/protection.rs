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

/// A file with other files in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrapped {
    Archive,
    Image,
}

/// Larger archives take too long to read.
pub const LARGEST_ARCHIVE: u64 = 2_000_000_000;

impl Wrapped {
    pub fn of(extension: &str) -> Option<Self> {
        const ARCHIVES: &[&str] = &["7z", "bz2", "cpio", "gz", "iso", "rar", "tar", "tbz", "tbz2", "tgz", "txz", "xz", "zip"];
        let is = |e: &&str| e.eq_ignore_ascii_case(extension);
        if is(&"dmg") { Some(Self::Image) } else { ARCHIVES.iter().any(is).then_some(Self::Archive) }
    }
}

/// How thoroughly to look for malware.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Depth {
    /// What runs, starts by itself or is loaded by other programs.
    Quick,
    /// Also where files come in from outside.
    #[default]
    Balanced,
    /// Every folder.
    Deep,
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

/// What a browser remembers about its person. Cards and bookmarks are never touched.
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
    /// What was typed into search engines.
    Searches,
    /// What websites keep in the browser.
    Sites,
    Passwords,
}

/// One trace in a profile folder.
#[derive(Clone, Copy, Debug)]
pub struct Trail {
    pub trace: Trace,
    /// Files and folders in the profile. For Safari, in the home folder. A last part of `http*` means everything in
    /// that folder that belongs to a website, and not to an extension.
    pub files: &'static [&'static str],
    /// The databases with one line for each thing remembered, of which a profile has one, and the table.
    pub table: Option<Table>,
}

type Table = (&'static [&'static str], &'static str);

/// Something that a browser keeps in one database with other things. It is taken out of the database.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    pub trace: Trace,
    /// The database, in the profile.
    pub file: &'static str,
    /// The rows that are counted, as SQL has them after `FROM`.
    pub rows: &'static str,
    /// What takes them out.
    pub sql: &'static str,
}

const CHROMIUM_CUTS: &[Cut] = &[
    Cut {
        trace: Trace::Downloads,
        file: "History",
        rows: "downloads",
        sql: "DELETE FROM downloads; DELETE FROM downloads_slices; DELETE FROM downloads_url_chains;",
    },
    Cut { trace: Trace::Searches, file: "History", rows: "keyword_search_terms", sql: "DELETE FROM keyword_search_terms;" },
    // The addresses and cards in the same file stay.
    Cut { trace: Trace::Forms, file: "Web Data", rows: "autofill", sql: "DELETE FROM autofill;" },
];

/// The bookmarks are in the same file: a page with a bookmark stays, without its visits.
const FIREFOX_CUTS: &[Cut] = &[
    Cut {
        trace: Trace::History,
        file: "places.sqlite",
        rows: "moz_historyvisits",
        sql: "DELETE FROM moz_historyvisits; DELETE FROM moz_inputhistory;
              UPDATE moz_places SET visit_count = 0, last_visit_date = NULL, typed = 0;
              DELETE FROM moz_places WHERE foreign_count = 0;
              DELETE FROM moz_annos WHERE place_id NOT IN (SELECT id FROM moz_places);
              DELETE FROM moz_origins WHERE id NOT IN (SELECT origin_id FROM moz_places WHERE origin_id IS NOT NULL);",
    },
    Cut {
        trace: Trace::Downloads,
        file: "places.sqlite",
        rows: "moz_annos WHERE anno_attribute_id IN (SELECT id FROM moz_anno_attributes WHERE name = 'downloads/destinationFileURI')",
        sql: "DELETE FROM moz_annos WHERE anno_attribute_id IN (SELECT id FROM moz_anno_attributes WHERE name LIKE 'downloads/%');",
    },
];

const fn trail(trace: Trace, files: &'static [&'static str], table: Option<Table>) -> Trail {
    Trail { trace, files, table }
}

const CHROMIUM: &[Trail] = &[
    trail(Trace::Cookies, &["Network/Cookies", "Cookies"], Some((&["Network/Cookies", "Cookies"], "cookies"))),
    trail(Trace::History, &["History", "Visited Links", "Top Sites", "Shortcuts"], Some((&["History"], "urls"))),
    trail(Trace::Tabs, &["Sessions"], None),
    trail(Trace::Sites, &["IndexedDB/http*"], None),
    trail(Trace::Passwords, &["Login Data", "Login Data For Account"], Some((&["Login Data"], "logins"))),
];

const FIREFOX: &[Trail] = &[
    trail(Trace::Cookies, &["cookies.sqlite"], Some((&["cookies.sqlite"], "moz_cookies"))),
    trail(Trace::Forms, &["formhistory.sqlite"], Some((&["formhistory.sqlite"], "moz_formhistory"))),
    trail(Trace::Tabs, &["sessionstore.jsonlz4", "sessionstore-backups"], None),
    trail(Trace::Sites, &["storage/default/http*"], None),
    trail(Trace::Passwords, &["logins.json", "logins-backup.json"], None),
];

const SAFARI: &[Trail] = &[
    trail(Trace::Cookies, &["Library/Containers/com.apple.Safari/Data/Library/Cookies/Cookies.binarycookies"], None),
    trail(Trace::History, &["Library/Safari/History.db"], Some((&["Library/Safari/History.db"], "history_items"))),
    trail(Trace::Downloads, &["Library/Safari/Downloads.plist"], None),
    trail(Trace::Tabs, &["Library/Safari/LastSession.plist", "Library/Safari/RecentlyClosedTabs.plist"], None),
    trail(
        Trace::Sites,
        &["Library/Safari/LocalStorage", "Library/Safari/Databases", "Library/Containers/com.apple.Safari/Data/Library/WebKit/WebsiteData"],
        None,
    ),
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

    pub fn cuts(&self) -> &'static [Cut] {
        match self.family {
            Family::Chromium => CHROMIUM_CUTS,
            Family::Firefox => FIREFOX_CUTS,
            Family::Safari => &[],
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

/// The lists of the Apple menu's "Recent Items", and what macOS notes about every download.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Recent {
    Documents,
    Apps,
    Servers,
    /// From where a file came, when, and by which app.
    Downloads,
}

impl Recent {
    pub const ALL: [Self; 4] = [Self::Documents, Self::Apps, Self::Servers, Self::Downloads];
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
