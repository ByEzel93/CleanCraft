//! The icons the system shows for files and apps, as small pictures.
use own::app_of;
#[cfg(target_os = "macos")]
pub(crate) use own::{drawn, points};
use std::path::{Path, PathBuf};

#[cfg_attr(target_os = "macos", path = "icons/mac.rs")]
#[cfg_attr(not(target_os = "macos"), path = "icons/none.rs")]
mod own;

/// The width and height that is enough for a row, in points of the picture. Larger places ask for more.
pub const SIDE: usize = 96;

/// What a file is shown with. Things that look the same share one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// The app a cache or a log belongs to, or an app itself.
    App(PathBuf),
    Folder,
    /// A disk, or a folder with a picture of its own, like Applications.
    Own(PathBuf),
    /// A file with this ending.
    Kind(String),
}

/// Folders of AI tools and editors, whose names say nothing to macOS, and the app that shares them. A tool without a
/// window, or whose app isn't installed, gets the Terminal's icon.
const TOOLS: [(&str, &str); 17] = [
    ("/.gemini/antigravity-ide", "com.google.antigravity-ide"),
    ("/.gemini/antigravity", "com.google.antigravity"),
    ("/.codex/", "com.openai.codex"),
    ("/.cache/codex-runtimes", "com.openai.codex"),
    ("/.claude/", "com.anthropic.claudefordesktop"),
    ("/.local/share/claude/", "com.anthropic.claudefordesktop"),
    ("/Library/Caches/claude-cli-nodejs", "com.anthropic.claudefordesktop"),
    ("/Library/Application Support/Claude/", "com.anthropic.claudefordesktop"),
    ("/.local/share/opencode/", "ai.opencode.desktop"),
    ("/.cache/chrome-devtools-mcp/", "com.google.Chrome"),
    ("/.ollama/", "com.electron.ollama"),
    ("/.lmstudio/", "ai.elementlabs.lmstudio"),
    ("/.cursor/", "com.todesktop.230313mzl4w4u92"),
    ("/.vscode/", "com.microsoft.VSCode"),
    ("/.cache/huggingface/", TERMINAL),
    ("/.cache/torch/", TERMINAL),
    ("/.cache/whisper/", TERMINAL),
];
const TERMINAL: &str = "com.apple.Terminal";

/// The app of a tool that keeps its files in a hidden folder.
fn tool_of(path: &Path) -> Option<PathBuf> {
    let path = path.to_str()?;
    let (_, id) = TOOLS.iter().find(|(folder, _)| path.contains(folder))?;
    app_of(id).or_else(|| app_of(TERMINAL))
}

/// `com.google.Chrome.helper` as people know it: `Google Chrome · helper`. `None` when no installed app goes by that name.
pub(crate) fn known_name(id: &str) -> Option<String> {
    let app = app_of(id)?;
    let own = plist::Value::from_file(app.join("Contents/Info.plist")).ok()?.into_dictionary()?;
    let rest = id.get(own.get("CFBundleIdentifier")?.as_string()?.len()..)?.trim_start_matches('.');
    let name = app.file_stem()?.to_str()?;
    Some(if rest.is_empty() { name.to_owned() } else { format!("{name} · {rest}") })
}

impl Face {
    /// For a file, or for something below a folder with an app's name, like `Containers/com.example.app/Data/…`.
    pub fn of(path: &Path) -> Option<Self> {
        let bundle = |p: &&Path| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("app"));
        if let Some(app) = path.ancestors().find(bundle) {
            return Some(Self::App(app.to_path_buf()));
        }
        let library = path.ancestors().any(|p| p.ends_with("Library")) || path.starts_with("/private/var/folders");
        if library {
            let names = path.ancestors().filter_map(|p| p.file_name()?.to_str());
            if let Some(app) = names.take(5).find_map(app_of) {
                return Some(Self::App(app));
            }
        }
        if let Some(app) = tool_of(path) {
            return Some(Self::App(app));
        }
        Self::plain(path)
    }

    /// Only what the thing itself is, whoever it belongs to.
    pub fn plain(path: &Path) -> Option<Self> {
        let meta = path.symlink_metadata().ok()?;
        if meta.is_dir() && !own::is_package(path) {
            return Some(if own::is_special(path) { Self::Own(path.to_path_buf()) } else { Self::Folder });
        }
        Some(Self::Kind(path.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default()))
    }

    /// The icon as red, green, blue and see-through values, `side` by `side`, already multiplied.
    /// `path` is the file it is for.
    pub fn draw(&self, path: &Path, side: usize) -> Option<Vec<u8>> {
        let shown = match self {
            Self::App(own) | Self::Own(own) => own.as_path(),
            // A folder with a picture of its own shouldn't lend it to all others.
            Self::Folder => own::PLAIN_FOLDER.as_ref(),
            Self::Kind(_) => path,
        };
        own::picture(shown, side)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_get_a_face_and_a_picture() {
        let dir = tempfile::tempdir().unwrap();
        let home = crate::sys::real(dir.path()).unwrap();
        let file = home.join("Notes.TXT");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(Face::of(&home), Some(Face::Folder));
        assert_eq!(Face::of(&file), Some(Face::Kind("txt".into())));
        assert_eq!(Face::of(&home.join("gone")), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn apps_lend_their_picture_to_their_files() {
        let home = std::env::temp_dir();
        assert_eq!(Face::plain(Path::new("/System/Library/CoreServices/Finder.app/Contents")), Some(Face::Folder));
        assert_eq!(known_name("com.apple.finder.helper").as_deref(), Some("Finder · helper"));
        assert_eq!(known_name("com.example.nothing"), None);
        // Something of Finder, which every Mac has.
        let cache = Path::new("/Users/me/Library/Caches/com.apple.finder.helper/x");
        assert_eq!(Face::of(cache), Some(Face::App("/System/Library/CoreServices/Finder.app".into())));
        // Every Mac has a Terminal, which stands in for tools without an app.
        let app = |path: &str| matches!(Face::of(Path::new(path)), Some(Face::App(_)));
        assert!(app("/Users/me/.cache/huggingface/hub") && app("/Users/me/.gemini/antigravity-ide/browser_recordings"));
        assert!(!app("/Users/me/Projects/claude/notes"));
        for face in [Face::Folder, Face::App("/System/Library/CoreServices/Finder.app".into())] {
            for side in [SIDE, 320] {
                let picture = face.draw(&home, side).unwrap();
                assert!(picture.len() == side * side * 4 && picture.iter().any(|b| *b > 100), "{face:?}");
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn known_folders_and_disks_have_their_own_picture() {
        let plain = Face::Folder.draw(Path::new("/"), SIDE);
        for path in ["/", "/Applications", "/Library", "/System", "/Users"].map(Path::new) {
            let face = Face::of(path).unwrap();
            assert_eq!(face, Face::Own(path.to_path_buf()));
            assert!(face.draw(path, SIDE) != plain, "{path:?}");
        }
        assert_eq!(Face::of(Path::new("/private/var")), Some(Face::Folder));
        // One that somebody gave a picture, and one that Finder shows as a file.
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Face::plain(dir.path()), Some(Face::Folder));
        std::fs::write(dir.path().join("Icon\r"), "").unwrap();
        assert_eq!(Face::plain(dir.path()), Some(Face::Own(dir.path().to_path_buf())));
        let notes = dir.path().join("Notes.rtfd");
        std::fs::create_dir(&notes).unwrap();
        assert_eq!(Face::plain(&notes), Some(Face::Kind("rtfd".into())));
    }
}
