//! What may be picked on the Disk Map. The map shows everything, but only a person's own things can go:
//! what macOS or an app's catalogue needs has to stay, however big it is.
use crate::clutter::APP_FOLDERS;
use crate::is_apple;

/// Things smaller than this are shown together, as one entry.
pub const SMALL: u64 = 1_000_000;

/// Folders every home folder has. They stay; what is in them can go.
const HOME: &[&str] = &["Applications", "Desktop", "Documents", "Downloads", "Library", "Movies", "Music", "Pictures", "Public", "Sites"];

/// Hidden things in the home folder that hold keys and settings, and the Trash, which Finder empties.
const PRIVATE: &[&str] = &[".Trash", ".aws", ".azure", ".config", ".gnupg", ".kube", ".password-store", ".ssh"];

/// Libraries with a catalogue. Their app removes things from them.
const CATALOGUES: &[&str] = &["aplibrary", "migratedphotolibrary", "musiclibrary", "photolibrary", "photoslibrary", "theater", "tvlibrary"];

/// macOS's own folders in `Application Support` that don't have Apple's name on them.
const SYSTEM_SUPPORT: &[&str] = &[
    "Accounts",
    "AddressBook",
    "Animoji",
    "App Store",
    "CallHistoryDB",
    "CallHistoryTransactions",
    // CleanCraft's own.
    "CleanCraft",
    "CloudDocs",
    "ControlCenter",
    "CrashReporter",
    "DifferentialPrivacy",
    "DiskImages",
    "Dock",
    "FaceTime",
    "FileProvider",
    "Knowledge",
    "Music",
    "Quick Look",
    "SESStorage",
    "SiriPreferenceExtension",
    "Spotlight",
    "SyncServices",
    "appplaceholdersyncd",
    "contactsd",
    "familycircled",
    "homeenergyd",
    "iCloud",
    "icdd",
    "icloudmailagent",
    "identityservicesd",
    "locationaccessstored",
    "networkserviceproxy",
    "stickersd",
    "tipsd",
];

/// Whether macOS itself keeps a folder with this name in `Application Support`.
pub fn is_system_support(name: &str) -> bool {
    has(SYSTEM_SUPPORT, name)
}

fn has(list: &[&str], name: &str) -> bool {
    list.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// Whether what lies at `path`, the names below the home folder, may be moved to the Trash.
pub fn may_go(path: &[&str]) -> bool {
    let catalogue = |name: &&str| name.rsplit_once('.').is_some_and(|(_, ext)| has(CATALOGUES, ext));
    let app_folder = || APP_FOLDERS.iter().any(|f| f.split('/').zip(path).filter(|(a, b)| a.eq_ignore_ascii_case(b)).count() == 2);
    match path {
        [] => false,
        [first, ..] if has(PRIVATE, first) => false,
        // Programs keep what they installed and their data in here.
        [".local"] | [".local", _] => false,
        ["Library", inside @ ..] => may_leave_library(inside),
        [name] => !has(HOME, name) && !catalogue(name),
        _ => !path.iter().any(catalogue) && !app_folder(),
    }
}

/// Most of `Library` is not a person's to clear by hand. These parts hold what apps and tools left there.
fn may_leave_library(path: &[&str]) -> bool {
    match path {
        // Backups of iPhones and iPads.
        ["Application Support", "MobileSync", "Backup", _, ..] => true,
        ["Application Support", "MobileSync", ..] | ["Developer", "CoreSimulator", ..] => false,
        ["Application Support", name, ..] => !is_apple(name) && !is_system_support(name),
        ["Caches" | "Logs", name, ..] => !is_apple(name),
        ["Developer", _, _, ..] | ["Android" | "pnpm", _, ..] => true,
        // iCloud Drive keeps the Desktop and Documents in these two when it syncs them.
        ["Mobile Documents", ICLOUD, "Desktop" | "Documents"] => false,
        ["Mobile Documents", ICLOUD, _, ..] | ["CloudStorage", _, _, ..] => true,
        _ => false,
    }
}

/// iCloud Drive's folder in `Library/Mobile Documents`.
const ICLOUD: &str = "com~apple~CloudDocs";

/// Whether what lies at `path`, the names below the home folder, is in a cloud too: gone here means gone there.
pub fn is_in_cloud(path: &[&str]) -> bool {
    matches!(path, ["Library", "CloudStorage" | "Mobile Documents", _, ..])
}

/// macOS's own things in the folders for everyone that don't have Apple's name on them.
const SYSTEM_SHARED: &[&str] = &[
    "App Store",
    "BTServer",
    "ColorSync",
    "CrashReporter",
    "Desktop Pictures",
    "DiagnosticReports",
    "GPU Bundles",
    "LKDC-setup.log",
    "MCXTools.log",
    "ProApps",
    "SC Info",
    "Script Editor",
    "WindowServer",
    "Xsan",
    "iLifeMediaBrowser",
    "livefsd",
];

/// The same as [`may_go`] for what is there for everyone, with the names below the top of the main disk. macOS may
/// ask for the password.
pub fn may_go_for_all(path: &[&str]) -> bool {
    match path {
        ["Applications", name] => !has(&["Utilities"], name),
        ["Applications", _, _, ..] => true,
        ["Library", "Application Support" | "Caches" | "Logs", name, ..] => {
            let apple = is_apple(name) || name.get(..5).is_some_and(|n| n.eq_ignore_ascii_case("apple"));
            !apple && !is_system_support(name) && !has(SYSTEM_SHARED, name)
        }
        ["Users", "Shared", name, ..] => !name.starts_with('.') && !has(SYSTEM_SHARED, name),
        _ => false,
    }
}

/// Folders right below a disk's top that aren't on it or lead back to it.
pub fn is_elsewhere(path: &str) -> bool {
    matches!(path, "/.nofollow" | "/.resolve" | "/.vol" | "/Volumes" | "/dev" | "/home" | "/net" | "/private/var/vm")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(path: &str) -> bool {
        may_go(&path.split('/').collect::<Vec<_>>())
    }

    #[test]
    fn a_persons_own_things_may_go() {
        for path in [
            "Desktop/film.mov",
            "Documents/Old project",
            "Downloads/setup.dmg",
            "Movies/Holiday.fcpbundle",
            "code",
            "code/app/target",
            ".cache",
            ".cargo/registry",
            ".local/share/uv",
            "Library/Caches/Homebrew",
            "Library/Application Support/Figma",
            "Library/Application Support/MobileSync/Backup/0001",
            "Library/Developer/Xcode/DerivedData",
            "Library/Android/sdk",
            "Library/Mobile Documents/com~apple~CloudDocs/a",
            "Library/Mobile Documents/com~apple~CloudDocs/Desktop/a",
            "Library/CloudStorage/Drive/a",
        ] {
            assert!(go(path), "{path}");
        }
    }

    #[test]
    fn of_what_is_for_everyone_only_what_apps_brought_may_go() {
        let go = |path: &str| may_go_for_all(&path.split('/').collect::<Vec<_>>());
        for path in [
            "Applications/Paint.app",
            "Applications/Utilities/Tool.app",
            "Library/Caches/com.example.a",
            "Library/Application Support/Adobe/x",
            "Users/Shared/game",
        ] {
            assert!(go(path), "{path}");
        }
        for path in [
            "Applications",
            "Applications/Utilities",
            "Library",
            "Library/Extensions/a.kext",
            "Library/Application Support/Apple/x",
            "Library/Application Support/com.apple.TCC",
            "Library/Caches/com.apple.iconservices.store",
            "Library/Logs/DiagnosticReports",
            "Users/Shared",
            "Users/other/file",
            "System/Applications/Mail.app",
            "usr/local/bin/tool",
            "private/var/db",
        ] {
            assert!(!go(path), "{path}");
        }
        assert!(is_in_cloud(&["Library", "CloudStorage", "Drive", "a"]) && !is_in_cloud(&["Library", "Caches", "a"]));
    }

    #[test]
    fn what_macos_and_apps_need_stays() {
        assert!(!may_go(&[]));
        for path in [
            "Desktop",
            "Library",
            "Library/Keychains",
            "Library/Keychains/login.keychain-db",
            "Library/Mail/V10",
            "Library/Messages/chat.db",
            "Library/Containers/com.example.app/Data",
            "Library/Mobile Documents/com~apple~CloudDocs",
            "Library/Mobile Documents/com~apple~CloudDocs/Documents",
            "Library/Mobile Documents/iCloud~com~example/a",
            "Library/CloudStorage/Drive",
            "Library/Application Support",
            "Library/Application Support/AddressBook/a",
            "Library/Application Support/com.apple.TCC",
            "Library/Application Support/MobileSync",
            "Library/Application Support/MobileSync/Backup",
            "Library/Caches",
            "Library/Caches/com.apple.Safari/a",
            "Library/Developer/Xcode",
            "Pictures/Photos Library.photoslibrary",
            "Pictures/Photos Library.photoslibrary/originals/1",
            "Archive/Old.photoslibrary",
            "Music/Music/Media",
            "Movies/TV",
            ".Trash/old",
            ".ssh/id_ed25519",
            ".config/gcloud",
            ".local/share",
        ] {
            assert!(!go(path), "{path}");
        }
    }
}
