//! What may be picked on the Disk Map. The map shows everything, but only a person's own things can go:
//! what macOS or an app's catalogue needs has to stay, however big it is.
use crate::clutter::APP_FOLDERS;
use crate::host::Host;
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
pub fn may_go(host: Host, path: &[&str]) -> bool {
    match host {
        Host::Mac => may_go_on_a_mac(path),
        Host::Windows => may_go_on_windows(path),
        Host::Linux => may_go_on_linux(path),
    }
}

/// Folders every home folder of Windows has. Their names on the disk are the English ones in every language.
const WINDOWS_HOME: &[&str] = &[
    "3D Objects",
    "AppData",
    "Contacts",
    "Desktop",
    "Documents",
    "Downloads",
    "Favorites",
    "Links",
    "Music",
    "OneDrive",
    "Pictures",
    "Saved Games",
    "Searches",
    "Videos",
];

/// What Windows itself, or whoever installs and updates programs, keeps in `AppData`.
const WINDOWS_DATA: &[&str] = &[
    // CleanCraft's own.
    "CleanCraft",
    "Comms",
    "ConnectedDevicesPlatform",
    "Microsoft",
    "Microsoft Help",
    "Package Cache",
    "Packages",
    "PeerDistRepub",
    "PlaceholderTileLogoFolder",
    "Programs",
    "Publishers",
    "Temp",
    "VirtualStore",
    "Windows",
    // The keys of GnuPG.
    "gnupg",
];

fn may_go_on_windows(path: &[&str]) -> bool {
    match path {
        [] => false,
        [first, ..] if has(PRIVATE, first) => false,
        // The person's part of the registry.
        [first, ..] if first.get(..6).is_some_and(|n| n.eq_ignore_ascii_case("ntuser")) => false,
        [top, inside @ ..] if top.eq_ignore_ascii_case("AppData") => match inside {
            [_, temp, _, ..] if temp.eq_ignore_ascii_case("Temp") => true,
            // A file right in there is the system's.
            [_, name, ..] => !has(WINDOWS_DATA, name) && !name.contains(".db") && !name.contains(".DAT"),
            _ => false,
        },
        // OneDrive keeps these when it backs them up. A company's has its name behind it.
        [drive, folder] if is_onedrive(drive) && has(&["Desktop", "Documents", "Pictures"], folder) => false,
        [name] => !has(WINDOWS_HOME, name) && !is_onedrive(name),
        _ => true,
    }
}

fn is_onedrive(folder: &str) -> bool {
    let (name, rest) = folder.split_at_checked("OneDrive".len()).unwrap_or((folder, ""));
    name.eq_ignore_ascii_case("OneDrive") && (rest.is_empty() || rest.starts_with(" - "))
}

/// Folders that a desktop makes in the home folder, and what Snap and Flatpak manage there. The engine adds the names
/// these folders have in the person's language.
const LINUX_HOME: &[&str] = &["Desktop", "Documents", "Downloads", "Music", "Pictures", "Public", "Templates", "Videos", ".cache", ".local", ".var", "snap"];

/// Hidden folders of a home folder on Linux with settings, keys, mail and sign-ins.
const LINUX_PRIVATE: &[&str] = &[".dbus", ".mozilla", ".pki", ".thunderbird"];

/// What the desktop and its tools keep in `~/.local/share`.
const LINUX_SHARE: &[&str] = &[
    // CleanCraft's own.
    "CleanCraft",
    "Trash",
    "applications",
    "backgrounds",
    "color-schemes",
    "containers",
    "dbus-1",
    "desktop-directories",
    "evolution",
    "flatpak",
    "fonts",
    "gnome-shell",
    "gvfs-metadata",
    "icc",
    "icons",
    "kactivitymanagerd",
    "keyrings",
    "kwalletd",
    "mime",
    "plasma",
    "sounds",
    "systemd",
    "themes",
    "tracker3",
    "xorg",
];

fn may_go_on_linux(path: &[&str]) -> bool {
    match path {
        [] => false,
        [first, ..] if has(PRIVATE, first) || has(LINUX_PRIVATE, first) => false,
        [".local"] | [".local", _] => false,
        [".local", "share", name, ..] => !has(LINUX_SHARE, name),
        // Who logged in and what the desktop remembers.
        [".local", "state", name, ..] => !has(&["systemd", "wireplumber"], name),
        // An app from Flathub keeps its settings and data beside its cache.
        [".var", "app", _, "cache", _, ..] => true,
        [".var" | "snap", ..] => false,
        [name] => !has(LINUX_HOME, name),
        _ => true,
    }
}

fn may_go_on_a_mac(path: &[&str]) -> bool {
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
pub fn is_in_cloud(host: Host, path: &[&str]) -> bool {
    match host {
        Host::Mac => matches!(path, ["Library", "CloudStorage" | "Mobile Documents", _, ..]),
        Host::Windows | Host::Linux => matches!(path, [name, ..] if is_onedrive(name) || has(&["Dropbox", "Google Drive", "iCloudDrive"], name)),
    }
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

/// What a system keeps at the top of a disk it doesn't run from, and where programs are installed there.
const DISK: &[&str] = &[
    "$RECYCLE.BIN",
    "Backups.backupdb",
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
    "Recovery",
    "System Volume Information",
    "WindowsApps",
    "hiberfil.sys",
    "lost+found",
    "pagefile.sys",
    "swapfile.sys",
];

/// The same as [`may_go`] for another disk, with the names below its top. Everything there is a person's own.
pub fn may_go_from_disk(path: &[&str]) -> bool {
    path.first().is_some_and(|name| !name.starts_with('.') && !has(DISK, name))
}

/// The same as [`may_go`] for what is there for everyone, with the names below the top of the main disk. macOS may
/// ask for the password.
pub fn may_go_for_all(host: Host, path: &[&str]) -> bool {
    match path {
        // Elsewhere it is the system's, or belongs to whoever installs programs.
        _ if host != Host::Mac => false,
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
pub fn is_elsewhere(host: Host, path: &str) -> bool {
    match host {
        Host::Mac => matches!(path, "/.nofollow" | "/.resolve" | "/.vol" | "/Volumes" | "/dev" | "/home" | "/net" | "/private/var/vm"),
        Host::Windows => false,
        Host::Linux => matches!(path, "/dev" | "/media" | "/mnt" | "/proc" | "/run" | "/snap" | "/sys"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(path: &str) -> bool {
        may_go(Host::Mac, &path.split('/').collect::<Vec<_>>())
    }

    #[test]
    fn on_windows_what_the_system_and_installers_keep_stays() {
        let go = |path: &str| may_go(Host::Windows, &path.split('/').collect::<Vec<_>>());
        for path in [
            "Desktop/film.mp4",
            "Downloads/setup.exe",
            "source",
            "source/repos/app/bin",
            "OneDrive/Holiday",
            "OneDrive/Documents/old.docx",
            "OneDrive - Example/a.pdf",
            ".cargo/registry",
            "AppData/Local/Temp/a",
            "AppData/Local/npm-cache",
            "AppData/Roaming/Figma/x",
        ] {
            assert!(go(path), "{path}");
        }
        for path in [
            "Desktop",
            "downloads",
            "OneDrive",
            "OneDrive - Example",
            "OneDrive/Documents",
            "onedrive",
            "OneDrive/documents",
            "ONEDRIVE - Example/Pictures",
            "NTUSER.DAT",
            "ntuser.dat.LOG1",
            ".ssh/id_ed25519",
            "AppData",
            "appdata/local",
            "AppData/Local/Temp",
            "AppData/Local/temp",
            "AppData/Local/Microsoft/Outlook/a.ost",
            "AppData/Local/Packages/App_1/LocalState",
            "AppData/Local/Programs/App",
            "AppData/Local/Package Cache/x",
            "AppData/Local/IconCache.db",
            "AppData/Roaming/Microsoft",
            "AppData/Roaming/gnupg/private-keys-v1.d",
        ] {
            assert!(!go(path), "{path}");
        }
        assert!(is_in_cloud(Host::Windows, &["OneDrive", "a"]) && is_in_cloud(Host::Linux, &["Dropbox"]));
        assert!(!may_go_for_all(Host::Windows, &["Program Files", "App"]));
        assert!(may_go_from_disk(&["Films", "a.mkv"]) && !may_go_from_disk(&[]));
        for name in [".Trash-1000", "$Recycle.Bin", "program files", "pagefile.sys", "lost+found"] {
            assert!(!may_go_from_disk(&[name, "a"]), "{name}");
        }
    }

    #[test]
    fn on_linux_what_the_desktop_and_packages_keep_stays() {
        let go = |path: &str| may_go(Host::Linux, &path.split('/').collect::<Vec<_>>());
        for path in [
            "Downloads/a.iso",
            "code",
            "code/app/target",
            ".cache/pip",
            ".cargo/registry",
            ".local/share/uv",
            ".local/share/Steam/steamapps",
            ".var/app/org.example.App/cache/x",
        ] {
            assert!(go(path), "{path}");
        }
        for path in [
            "Downloads",
            ".cache",
            ".config/app",
            ".local",
            ".local/share",
            ".local/share/Trash/files/a",
            ".local/share/keyrings/login.keyring",
            ".local/share/flatpak/app",
            ".local/share/applications/a.desktop",
            ".mozilla/firefox",
            ".gnupg/private-keys-v1.d",
            ".var/app/org.example.App",
            ".var/app/org.example.App/cache",
            ".var/app/org.example.App/data/x",
            "snap/app/current",
        ] {
            assert!(!go(path), "{path}");
        }
        assert!(is_elsewhere(Host::Linux, "/proc") && !is_elsewhere(Host::Linux, "/home"));
        assert!(!may_go_for_all(Host::Linux, &["opt", "app"]));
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
        let go = |path: &str| may_go_for_all(Host::Mac, &path.split('/').collect::<Vec<_>>());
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
        assert!(is_in_cloud(Host::Mac, &["Library", "CloudStorage", "Drive", "a"]) && !is_in_cloud(Host::Mac, &["Library", "Caches", "a"]));
    }

    #[test]
    fn what_macos_and_apps_need_stays() {
        assert!(!may_go(Host::Mac, &[]));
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
