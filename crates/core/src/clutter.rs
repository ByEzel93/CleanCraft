//! What My Clutter looks for in a person's own files, and what it leaves alone. The sizes and the 30
//! days were compared with CleanMyMac (MECHANICS.md); the lists were written for CleanCraft.
use crate::host::Host;

/// Files that take at least this much of the disk are large.
pub const LARGE: u64 = 50_000_000;
/// Downloads nobody touched for this many seconds are old: 30 days.
pub const OLD: i64 = 30 * 24 * 60 * 60;

/// What the names in a folder say about it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ground {
    #[default]
    Open,
    /// Somebody builds or runs something here. Equal files and pictures in it are there for a reason.
    Project,
    /// A tool filled it and can fill it again. Not a person's files.
    Tool,
}

const TOOLS: &[&str] = &["CACHEDIR.TAG", "pyvenv.cfg", "conda-meta"];

const PROJECTS: &[&str] = &[
    ".git",
    ".hg",
    ".idea",
    ".svn",
    ".vscode",
    "AndroidManifest.xml",
    "CMakeLists.txt",
    "Cargo.toml",
    "Dockerfile",
    "Gemfile",
    "Makefile",
    "PG_VERSION",
    "Package.swift",
    "artisan",
    "build.gradle",
    // Web sites keep smaller versions of their pictures in one.
    "cache",
    "composer.json",
    "docker-compose.yml",
    "go.mod",
    "ibdata1",
    "index.htm",
    "index.html",
    "index.php",
    "manage.py",
    "manifest.json",
    "node_modules",
    "package.json",
    "pom.xml",
    "pubspec.yaml",
    "pyproject.toml",
    "requirements.txt",
    "setup.py",
    "tsconfig.json",
    "wp-config.php",
];

/// Folders that are one thing to their owner: apps, libraries of other apps, virtual machines.
const PACKAGES: &[&str] = &[
    "aplibrary",
    "app",
    "backupbundle",
    "band",
    "bundle",
    "fcpbundle",
    "framework",
    "imovielibrary",
    "kext",
    "key",
    "logicx",
    "migratedphotolibrary",
    "mpkg",
    "musiclibrary",
    "numbers",
    "pages",
    "parallels",
    "photolibrary",
    "photoslibrary",
    "pkg",
    "plugin",
    "pvm",
    "rtfd",
    "sparsebundle",
    "theater",
    "tvlibrary",
    "utm",
    "vmwarevm",
    "xcarchive",
    "xcassets",
    "xcodeproj",
];

const PICTURES: &[&str] = &["bmp", "gif", "heic", "heif", "jpeg", "jpg", "png", "tif", "tiff", "webp"];

/// Files that programs and web pages look for in their own folder.
const PARTS: &[&str] = &[
    "a", "class", "cpp", "crt", "css", "dll", "dylib", "eot", "go", "h", "htm", "html", "jar", "java", "js", "json", "map", "node", "o", "pak", "pem", "php",
    "py", "pyi", "rb", "rs", "so", "svg", "swift", "ts", "wasm", "woff", "woff2", "xml",
];

/// What a file is, by its name, to look at one kind at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Pictures,
    Videos,
    Audio,
    Documents,
    Archives,
    Other,
}

impl FileKind {
    pub const ALL: [Self; 6] = [Self::Pictures, Self::Videos, Self::Audio, Self::Documents, Self::Archives, Self::Other];

    pub fn of(name: &str) -> Self {
        const PHOTOS: &[&str] = &["ai", "arw", "avif", "cr2", "cr3", "dng", "eps", "nef", "orf", "psb", "psd", "raf", "raw", "rw2", "svg", "xcf"];
        const VIDEOS: &[&str] = &["3gp", "avi", "flv", "m2ts", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "mts", "ogv", "ts", "vob", "webm", "wmv"];
        const AUDIO: &[&str] = &["aac", "aif", "aiff", "alac", "caf", "flac", "m4a", "m4b", "mid", "mp3", "ogg", "opus", "wav", "wma"];
        const DOCUMENTS: &[&str] = &[
            "csv",
            "doc",
            "docx",
            "epub",
            "htm",
            "html",
            "json",
            "key",
            "log",
            "md",
            "mobi",
            "numbers",
            "odp",
            "ods",
            "odt",
            "pages",
            "pdf",
            "ppt",
            "pptx",
            "rtf",
            "srt",
            "tex",
            "tsv",
            "txt",
            "webarchive",
            "xls",
            "xlsx",
            "xml",
        ];
        const ARCHIVES: &[&str] = &[
            "7z", "aab", "apk", "bz2", "cab", "cpgz", "dmg", "gz", "img", "ipa", "iso", "jar", "mpkg", "pkg", "rar", "tar", "tbz", "tgz", "xip", "xz", "zip",
            "zst",
        ];
        match () {
            () if is_picture(name) || ends_in(name, PHOTOS) => Self::Pictures,
            () if ends_in(name, VIDEOS) => Self::Videos,
            () if ends_in(name, AUDIO) => Self::Audio,
            () if ends_in(name, DOCUMENTS) => Self::Documents,
            () if ends_in(name, ARCHIVES) => Self::Archives,
            () => Self::Other,
        }
    }
}

fn ends_in(name: &str, list: &[&str]) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, ext)| !stem.is_empty() && list.iter().any(|e| e.eq_ignore_ascii_case(ext)))
}

/// What one name says about the folder it lies in.
pub fn ground(name: &str) -> Ground {
    let named = |list: &[&str]| list.iter().any(|n| n.eq_ignore_ascii_case(name));
    match () {
        () if named(TOOLS) => Ground::Tool,
        () if named(PROJECTS) || ends_in(name, &["csproj", "dll", "sln", "xcodeproj"]) => Ground::Project,
        () => Ground::Open,
    }
}

/// Folders nobody has to look into, by their name.
pub fn is_closed(folder: &str) -> bool {
    folder.starts_with('.') || folder == "node_modules" || is_package(folder)
}

/// A folder that is one thing to its owner.
pub fn is_package(folder: &str) -> bool {
    ends_in(folder, PACKAGES)
}

/// Raw camera files aren't pictures here: they look like the finished one next to them on purpose.
pub fn is_picture(file: &str) -> bool {
    ends_in(file, PICTURES)
}

/// How programs call a picture or a film of the screen, in small plain letters. A date or a number follows.
const SHOTS: &[&str] = &[
    // macOS, in the languages most people use it in.
    "screenshot",
    "screen shot",
    "screen recording",
    "ekran resmi",
    "ekran goruntusu",
    "ekran kaydi",
    "bildschirmfoto",
    "bildschirmaufnahme",
    "capture d’ecran",
    "capture d'ecran",
    "enregistrement de l’ecran",
    "captura de pantalla",
    "grabacion de pantalla",
    "schermata",
    "registrazione schermo",
    "captura de tela",
    "gravacao de tela",
    "schermafbeelding",
    "schermopname",
    "skarmavbild",
    "снимок экрана",
    "запись экрана",
    "スクリーンショット",
    "画面収録",
    "截屏",
    "录屏",
    "截圖",
    // Phones, simulators and other tools.
    "simulator screenshot",
    "simulator screen recording",
    "rpreplay_final",
    "cleanshot",
    "shottr",
    "snapzy",
    "xnapper",
    "scr-",
];

/// Whether a file is named like a picture or a film of the screen.
pub fn is_screenshot(file: &str) -> bool {
    // An accent is either a part of its letter or a sign of its own after it.
    let plain = |c: char| match c {
        'á' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'é' => 'e',
        'ı' => 'i',
        'ó' | 'ö' => 'o',
        'ü' => 'u',
        c => c,
    };
    let is_sign = |c: &char| ('\u{300}'..='\u{36f}').contains(c);
    let name: String = file.to_lowercase().chars().filter(|c| !is_sign(c)).map(plain).collect();
    let told = |shot: &str| name.strip_prefix(shot).is_some_and(|rest| rest.contains(|c: char| c.is_ascii_digit()));
    is_seen(file) && SHOTS.iter().any(|s| told(s))
}

/// A picture or a film.
pub fn is_seen(file: &str) -> bool {
    matches!(FileKind::of(file), FileKind::Pictures | FileKind::Videos)
}

/// Part of a program or a web page rather than something a person keeps. So is a file whose name says nothing.
pub fn is_part(file: &str) -> bool {
    ends_in(file, PARTS) || file.rsplit_once('.').is_none_or(|(stem, _)| stem.is_empty())
}

/// Folders in the home folder that are never a project or a tool's, whatever lies loose in them.
pub const OPEN_FOLDERS: &[&str] = &["", "Desktop", "Documents", "Downloads", "Movies", "Music", "Pictures", "Public", "Videos"];

/// Folders in the home folder that belong to the system or to a tool, by their names with `/` between them.
pub fn closed_folders(host: Host) -> &'static [&'static str] {
    match host {
        Host::Mac => &["Library", "Applications", "go/pkg"],
        Host::Windows => &["AppData", "go/pkg", "scoop"],
        Host::Linux => &["snap", "go/pkg"],
    }
}

/// Folders in the home folder where an app keeps files it has a list of.
pub fn app_folders(host: Host) -> &'static [&'static str] {
    match host {
        Host::Mac => APP_FOLDERS,
        Host::Windows => &["Documents/My Games", "Documents/Outlook Files", "Music/Apple Music", "Music/iTunes", "Saved Games"],
        Host::Linux => &["Games"],
    }
}

/// The same on a Mac.
pub(crate) const APP_FOLDERS: &[&str] = &["Movies/CapCut", "Movies/TV", "Music/Audio Music Apps", "Music/GarageBand", "Music/Music", "Music/iTunes"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_have_a_kind() {
        let kinds = ["a.HEIC", "a.psd", "film.MKV", "song.flac", "bill.pdf", "a.tar.gz", "disk.dmg", "Folder", ".zip"].map(FileKind::of);
        use FileKind::{Archives, Audio, Documents, Other, Pictures, Videos};
        assert_eq!(kinds, [Pictures, Pictures, Videos, Audio, Documents, Archives, Archives, Other, Other]);
    }

    #[test]
    fn names_say_what_they_are() {
        assert_eq!(
            ["CACHEDIR.TAG", "package.json", "Shop.xcodeproj", "holiday.jpg"].map(ground),
            [Ground::Tool, Ground::Project, Ground::Project, Ground::Open]
        );
        assert!(is_closed(".config") && is_closed("Photos Library.photoslibrary") && is_closed("Notes.APP"));
        assert!(!is_closed("2026 Holiday") && !is_closed("app"));
        assert!(is_picture("a.HEIC") && !is_picture("a.dng") && !is_picture("jpg"));
        for shot in [
            "Screenshot 2026-12-26 at 10.00.00.png",
            "Ekran Resmi 2026-12-26 10.00.00.png",
            "Ekran Go\u{308}ru\u{308}ntu\u{308}su\u{308} 2026.png",
            "Ekran Görüntüsü 3.png",
            "Capture d’écran 2026.png",
            "CleanShot 2026-12-26.mp4",
            "SCR-20261226-abcd.png",
        ] {
            assert!(is_screenshot(shot), "{shot}");
        }
        for other in ["Screenshot design.png", "My Screenshot 1.png", "Screenshot 2026.zip", "Screen.png", "holiday 1.jpg"] {
            assert!(!is_screenshot(other), "{other}");
        }
        assert!(is_part("index.php") && is_part("16384") && !is_part("bill.pdf"));
    }
}
