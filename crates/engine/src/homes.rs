//! What a home folder looks like: which system it belongs to, and what its folders are called.
use cleancraft_core::host::Host;
use std::path::{Path, PathBuf};

/// The folders that a system or a desktop makes for the person.
#[derive(Clone, Debug)]
pub(crate) struct Folders {
    pub(crate) downloads: PathBuf,
    pub(crate) desktop: PathBuf,
    pub(crate) pictures: PathBuf,
    /// All of them that have a name of their own, below the home folder. Linux names them in the person's language.
    pub(crate) named: Vec<PathBuf>,
}

/// The system whose rules count in a folder that isn't the home folder of whoever uses this computer.
pub(crate) fn host_of(home: &Path) -> Host {
    let has = |place: &str| home.join(place).is_dir();
    match () {
        () if has("Library") => Host::Mac,
        () if has("AppData") => Host::Windows,
        () if has(".config") && has(".local/share") => Host::Linux,
        () => Host::HERE,
    }
}

impl Folders {
    pub(crate) fn of(home: &Path, host: Host) -> Self {
        let text = if host == Host::Linux { std::fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default() } else { String::new() };
        let named = read(&text);
        let find = |key: &str, usual: &str| home.join(named.iter().find(|(k, _)| k == key).map_or(Path::new(usual), |(_, folder)| folder));
        Self {
            downloads: find("DOWNLOAD", "Downloads"),
            desktop: find("DESKTOP", "Desktop"),
            pictures: find("PICTURES", "Pictures"),
            named: named.iter().map(|(_, folder)| folder.clone()).collect(),
        }
    }
}

/// Reads lines like `XDG_DOWNLOAD_DIR="$HOME/Downloads"`. One that names the home folder itself was turned off.
fn read(text: &str) -> Vec<(String, PathBuf)> {
    let line = |line: &str| {
        let (key, place) = line.trim().strip_prefix("XDG_")?.split_once("_DIR=")?;
        let place = place.trim().trim_matches('"').strip_prefix("$HOME/")?.trim_matches('/');
        let plain = !place.is_empty() && !Path::new(place).components().any(|c| !matches!(c, std::path::Component::Normal(_)));
        plain.then(|| (key.to_owned(), PathBuf::from(place)))
    };
    text.lines().filter_map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_have_names_in_the_language_of_the_person() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(host_of(home.path()), Host::HERE);
        std::fs::create_dir_all(home.path().join(".local/share")).unwrap();
        std::fs::create_dir_all(home.path().join(".config")).unwrap();
        let text =
            "# comment\nXDG_DOWNLOAD_DIR=\"$HOME/İndirilenler\"\nXDG_DESKTOP_DIR=\"$HOME/\"\nXDG_MUSIC_DIR=\"/srv/music\"\nXDG_VIDEOS_DIR=\"$HOME/../x\"\n";
        std::fs::write(home.path().join(".config/user-dirs.dirs"), text).unwrap();
        assert_eq!(host_of(home.path()), Host::Linux);
        let folders = Folders::of(home.path(), Host::Linux);
        assert_eq!(folders.downloads, home.path().join("İndirilenler"));
        assert_eq!(folders.pictures, home.path().join("Pictures"));
        assert_eq!(folders.named, [PathBuf::from("İndirilenler")]);
        // Elsewhere nobody asks that file.
        assert_eq!(Folders::of(home.path(), Host::Windows).downloads, home.path().join("Downloads"));
        std::fs::create_dir(home.path().join("AppData")).unwrap();
        assert_eq!(host_of(home.path()), Host::Windows);
        std::fs::create_dir(home.path().join("Library")).unwrap();
        assert_eq!(host_of(home.path()), Host::Mac);
    }
}
