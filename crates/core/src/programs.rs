//! Installed programs on Windows and Linux. Each goes with the tool that brought it: its own uninstaller, Windows
//! Installer or Flatpak. Only what lies in one file goes to the trash like any other file.

/// What Windows' list of installed programs says about one of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// The name of its key in the list.
    pub key: String,
    pub name: String,
    pub version: String,
    pub maker: String,
    /// The command that removes it.
    pub remover: String,
    /// Where it lies, if it says so.
    pub folder: String,
    /// In thousands of bytes.
    pub size: u64,
    /// Windows Installer brought it.
    pub is_msi: bool,
    /// Its maker doesn't want it on the list.
    pub is_hidden: bool,
    /// The key of the program it is a part or an update of.
    pub parent: String,
    /// Like `Security Update` or `Hotfix`.
    pub kind: String,
}

/// How a program is removed: what to start, and what to tell it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Remover {
    pub program: String,
    pub words: String,
}

impl Entry {
    /// Whether a person installed this and can remove it. Settings leaves out the same.
    pub fn is_program(&self) -> bool {
        let is_update = !self.parent.is_empty() || ["Update", "Hotfix", "Service Pack"].iter().any(|word| self.kind.contains(word));
        !self.name.is_empty() && !self.is_hidden && !is_update && self.remover().is_some()
    }

    pub fn remover(&self) -> Option<Remover> {
        // The command of such a program often only offers to repair it.
        if self.is_msi && is_number(&self.key) {
            return Some(Remover { program: "msiexec.exe".into(), words: format!("/x {}", self.key) });
        }
        let command = self.remover.trim();
        let program = crate::logins::program(command);
        let rest = command.split_once(program).map(|(_, rest)| rest.strip_prefix('"').unwrap_or(rest).trim())?;
        (!program.is_empty()).then(|| Remover { program: program.to_owned(), words: rest.to_owned() })
    }

    /// Without the version, which stands beside it.
    pub fn title(&self) -> &str {
        let name = self.name.trim();
        let short = name.strip_suffix(self.version.as_str()).filter(|_| !self.version.is_empty()).unwrap_or(name);
        let short = short.trim_end().trim_end_matches(['-', '–']).trim_end();
        let short = ["version", "Version", "v"].iter().find_map(|word| short.strip_suffix(&format!(" {word}"))).unwrap_or(short).trim_end();
        if short.is_empty() { name } else { short }
    }
}

/// `{90160000-008C-0000-1000-0000000FF1CE}`. Anything else must not get into a command.
fn is_number(key: &str) -> bool {
    let inner = key.strip_prefix('{').and_then(|k| k.strip_suffix('}')).unwrap_or_default();
    let lengths = inner.split('-').map(str::len);
    lengths.eq([8, 4, 4, 4, 12]) && inner.chars().all(|c| c == '-' || c.is_ascii_hexdigit())
}

/// Whether a folder in `~/.var/app` or a Flatpak installation has the name of an app: `org.gimp.GIMP`. Only such a name
/// gets into a command.
pub fn is_flatpak(id: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            && !p.starts_with(['-', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9'])
    };
    id.len() <= 255 && id.split('.').count() >= 3 && id.split('.').all(part)
}

/// The version at the top of the list that an app from Flatpak brings about itself.
pub fn newest_release(about: &str) -> Option<&str> {
    let (_, rest) = about.split_once("<release ")?;
    let (tag, _) = rest.split_once('>')?;
    let (_, value) = tag.split_once("version=")?;
    let sign = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    value.get(1..)?.split(sign).next().filter(|v| !v.is_empty())
}

/// An app in one file, which nobody has to install.
pub fn is_app_image(file: &str) -> bool {
    file.rsplit_once('.').is_some_and(|(name, ending)| !name.is_empty() && ending.eq_ignore_ascii_case("AppImage"))
}

/// `Krita-5.2.9-x86_64.AppImage` is Krita, version 5.2.9.
pub fn image_name(file: &str) -> (String, Option<String>) {
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let is_version = |word: &str| {
        let word = word.strip_prefix(['v', 'V']).unwrap_or(word);
        word.starts_with(|c: char| c.is_ascii_digit()) && word.contains('.')
    };
    let words: Vec<&str> = stem.split(['-', '_', ' ']).filter(|w| !w.is_empty()).collect();
    let is_noise = |word: &str| ["x86", "64", "x64", "amd64", "arm64", "aarch64", "linux", "appimage", "x86.64"].iter().any(|n| word.eq_ignore_ascii_case(n));
    let end = words.iter().position(|w| is_version(w) || is_noise(w)).unwrap_or(words.len());
    let name = words.get(..end).unwrap_or_default().join(" ");
    let version = words.iter().find(|w| is_version(w)).map(|v| v.trim_start_matches(['v', 'V']).to_owned());
    (if name.is_empty() { stem.to_owned() } else { name }, version)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, version: &str, remover: &str) -> Entry {
        Entry { key: "App".into(), name: name.into(), version: version.into(), remover: remover.into(), ..Entry::default() }
    }

    #[test]
    fn programs_go_with_their_own_uninstaller() {
        let own = |remover: &str| entry("App", "", remover).remover().map(|r| (r.program, r.words));
        let is = |program: &str, words: &str| Some((program.to_owned(), words.to_owned()));
        assert_eq!(own(r#""C:\Program Files\App\unins000.exe""#), is(r"C:\Program Files\App\unins000.exe", ""));
        assert_eq!(own(r#""C:\Program Files\App\uninst.exe" /a "b c""#), is(r"C:\Program Files\App\uninst.exe", r#"/a "b c""#));
        assert_eq!(own(r"C:\Program Files\App\uninst.exe --remove"), is(r"C:\Program Files\App\uninst.exe", "--remove"));
        assert_eq!(own(" "), None);
        let key = "{90160000-008C-0000-1000-0000000FF1CE}";
        let msi = |key: &str| Entry { is_msi: true, key: key.into(), ..entry("Office", "", "MsiExec.exe /I{90160000}") };
        assert_eq!(msi(key).remover().map(|r| r.words), Some(format!("/x {key}")));
        assert_eq!(msi("{x} /quiet").remover().map(|r| r.words), Some("/I{90160000}".into()), "only a number gets into the command");
    }

    #[test]
    fn updates_and_parts_are_no_programs() {
        let app = entry("App", "1.0", "uninstall.exe");
        assert!(app.is_program());
        for other in [
            Entry { name: String::new(), ..app.clone() },
            Entry { is_hidden: true, ..app.clone() },
            Entry { parent: "Office".into(), ..app.clone() },
            Entry { kind: "Security Update".into(), ..app.clone() },
            Entry { remover: String::new(), ..app.clone() },
        ] {
            assert!(!other.is_program(), "{other:?}");
        }
    }

    #[test]
    fn the_version_stands_beside_the_name() {
        let title = |name: &str, version: &str| entry(name, version, "").title().to_owned();
        assert_eq!(title("7-Zip 26.01 (x64)", "26.01"), "7-Zip 26.01 (x64)");
        assert_eq!(title("Git version 2.55.0", "2.55.0"), "Git");
        assert_eq!(title("Inkscape 1.5", "1.5"), "Inkscape");
        assert_eq!(title("App - 2", "2"), "App");
        assert_eq!([title("2048", "2048"), title("Node.js", "")], ["2048", "Node.js"]);
    }

    #[test]
    fn only_names_of_apps_reach_flatpak() {
        assert!(is_flatpak("org.gimp.GIMP") && is_flatpak("io.github.some_body.App-x"));
        for name in ["GIMP", "org.gimp", "org..x", "--all.x.y", "org.gimp.GIMP;rm", "org.gimp.GIMP x", "org.gimp.-x", ".org.gimp.x"] {
            assert!(!is_flatpak(name), "{name}");
        }
    }

    #[test]
    fn apps_say_which_version_they_are() {
        let text = "<component><releases>\n<release date='2026-10-01' version='3.2.4'><description/></release><release version=\"3.2\"/></releases>";
        assert_eq!([newest_release(text), newest_release("<releases/>"), newest_release("<release date=\"x\">")], [Some("3.2.4"), None, None]);
    }

    #[test]
    fn an_app_in_one_file_has_a_name_and_a_version() {
        assert!(is_app_image("a.appimage") && !is_app_image(".AppImage") && !is_app_image("a.zip"));
        let read = |file: &str| {
            let (name, version) = image_name(file);
            format!("{name}|{}", version.unwrap_or_default())
        };
        assert_eq!(read("Krita-5.2.9-x86_64.AppImage"), "Krita|5.2.9");
        assert_eq!(read("Some_App v1.0.AppImage"), "Some App|1.0");
        assert_eq!(read("tool-x86_64.AppImage"), "tool|");
        assert_eq!(read("1.2.AppImage"), "1.2|1.2");
    }
}
