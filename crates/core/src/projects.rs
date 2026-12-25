//! What tools build inside a project and can build again. Written for CleanCraft from what the tools say themselves.
//! `dist` and `build` of web projects aren't here: for some they are the only finished copy.

/// A folder that a tool fills.
#[derive(Debug, PartialEq, Eq)]
pub struct Build {
    pub folder: &'static str,
    /// Files beside it, one of which says that the tool can fill it again.
    pub beside: &'static [&'static str],
    /// What has to be in it, for names that people use for other things too.
    pub inside: Option<&'static str>,
}

const fn build(folder: &'static str, beside: &'static [&'static str]) -> Build {
    Build { folder, beside, inside: None }
}

const NODE: &[&str] = &["package.json"];
const PYTHON: &[&str] = &["requirements.txt", "pyproject.toml", "setup.py", "Pipfile", "environment.yml"];
const GRADLE: &[&str] = &["build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts"];

const BUILDS: &[Build] = &[
    build("node_modules", NODE),
    build(".next", NODE),
    build(".nuxt", NODE),
    build(".output", NODE),
    build(".svelte-kit", NODE),
    build(".turbo", NODE),
    build(".parcel-cache", NODE),
    build(".angular", NODE),
    Build { inside: Some("CACHEDIR.TAG"), ..build("target", &["Cargo.toml"]) },
    build("target", &["pom.xml"]),
    Build { inside: Some("pyvenv.cfg"), ..build(".venv", PYTHON) },
    Build { inside: Some("pyvenv.cfg"), ..build("venv", PYTHON) },
    build(".tox", &["tox.ini", "pyproject.toml", "setup.cfg"]),
    build("build", GRADLE),
    build(".gradle", GRADLE),
    build("build", &["pubspec.yaml"]),
    build(".dart_tool", &["pubspec.yaml"]),
    build(".build", &["Package.swift"]),
    build("Pods", &["Podfile"]),
    Build { inside: Some("autoload.php"), ..build("vendor", &["composer.json"]) },
    build("_build", &["mix.exs"]),
    build(".zig-cache", &["build.zig"]),
];

/// The tools that may have filled a folder with this name, as far as the files beside it tell.
pub fn builds(folder: &str, beside: impl Fn(&str) -> bool) -> impl Iterator<Item = &'static Build> {
    BUILDS.iter().filter(move |b| b.folder == folder && b.beside.iter().any(|file| beside(file)))
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(head)
    }
    fn number(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes(*self.take(4)?.first_chunk()?))
    }
    /// A text up to its zero, which is skipped.
    fn text(&mut self) -> Option<&'a [u8]> {
        let end = self.0.iter().position(|b| *b == 0)?;
        let text = self.take(end)?;
        self.take(1)?;
        Some(text)
    }
    /// How many letters of the name before are dropped, as version 4 writes it.
    fn dropped(&mut self) -> Option<usize> {
        let mut byte = *self.take(1)?.first()?;
        let mut n = usize::from(byte & 0x7f);
        while byte & 0x80 != 0 {
            byte = *self.take(1)?.first()?;
            n = n.checked_add(1)?.checked_mul(128)? | usize::from(byte & 0x7f);
        }
        Some(n)
    }
}

/// Whether `path` lies in `folder`. Capitals don't count. Names with letters beyond ASCII can be written in more than
/// one way, so any two of them count as the same: rather one folder too many is kept.
fn lies_in(path: &[u8], folder: &str) -> bool {
    let mut parts = path.split(|b| *b == b'/');
    folder.split('/').all(|f| parts.next().is_some_and(|p| p.eq_ignore_ascii_case(f.as_bytes()) || !(p.is_ascii() || f.is_ascii())))
}

/// Whether git keeps a file in `folder`, a path from the top of the repository, according to the repository's `index`
/// file. `None` when that can't be told.
pub fn is_tracked(index: &[u8], folder: &str) -> Option<bool> {
    const FIXED: usize = 60;
    let mut all = Reader(index);
    if all.take(4)? != b"DIRC" {
        return None;
    }
    let version = all.number().filter(|v| (2..=4).contains(v))?;
    let mut name: Vec<u8> = Vec::new();
    for _ in 0..all.number()? {
        let before = all.0.len();
        all.take(FIXED)?;
        let flags = u16::from_be_bytes(*all.take(2)?.first_chunk()?);
        if flags & 0x4000 != 0 {
            all.take(2)?;
        }
        if version == 4 {
            let kept = name.len().checked_sub(all.dropped()?)?;
            name.truncate(kept);
            name.extend(all.text()?);
        } else {
            name = all.text()?.to_vec();
            // Filled up with zeros to a multiple of eight; one of them was read already.
            let used = before - all.0.len();
            all.take(used.next_multiple_of(8) - used)?;
        }
        // The length of a short name is written down too. If it differs, something was read wrong.
        let length = usize::from(flags & 0xfff);
        if name.is_empty() || (length < 0xfff && length != name.len()) {
            return None;
        }
        if lies_in(&name, folder) {
            return Some(true);
        }
    }
    // Then come parts with a name and a length, and a checksum. Two of them say that there are more files elsewhere.
    while all.0.len() > 20 {
        let name = all.take(4)?;
        if name == b"link" || name == b"sdir" {
            return None;
        }
        let length = all.number()? as usize;
        all.take(length)?;
    }
    Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An index as git writes it, with these files.
    fn index(version: u32, files: &[&str], end: &[u8]) -> Vec<u8> {
        let mut out = b"DIRC".to_vec();
        out.extend(version.to_be_bytes());
        out.extend((files.len() as u32).to_be_bytes());
        let mut last = "";
        for file in files {
            let start = out.len();
            out.extend([7; 60]);
            out.extend((file.len() as u16).to_be_bytes());
            if version == 4 {
                let same = last.bytes().zip(file.bytes()).take_while(|(a, b)| a == b).count();
                out.push((last.len() - same) as u8);
                out.extend(&file.as_bytes()[same..]);
                out.push(0);
            } else {
                out.extend(file.as_bytes());
                out.push(0);
                while !(out.len() - start).is_multiple_of(8) {
                    out.push(0);
                }
            }
            last = file;
        }
        out.extend(end);
        out.extend([9; 20]);
        out
    }

    #[test]
    fn git_says_which_folders_it_keeps() {
        let files = ["app/node.js", "app/node_modules_old/a", "app/vendor/lib.php", "app/ürün/target/x", "readme.md"];
        for version in 2..=4 {
            let index = index(version, &files, b"TREE\0\0\0\x02ab");
            let kept = |folder: &str| is_tracked(&index, folder);
            assert_eq!((kept("app/node_modules"), kept("app/vendor"), kept("App/Vendor")), (Some(false), Some(true), Some(true)), "{version}");
            assert_eq!((kept("vendor"), kept("app/u\u{308}ru\u{308}n/target"), kept("app/urun/target")), (Some(false), Some(true), Some(false)));
        }
    }

    #[test]
    fn what_cannot_be_read_is_not_answered() {
        let whole = index(2, &["a", "b/c"], b"");
        assert_eq!(is_tracked(&whole, "x"), Some(false));
        assert_eq!(is_tracked(&whole[..90], "x"), None);
        assert_eq!(is_tracked(b"something else", "x"), None);
        // The rest of the files is in another index.
        assert_eq!(is_tracked(&index(2, &["a"], b"link\0\0\0\0"), "x"), None);
        // An index with longer checksums doesn't fit the lengths it names.
        let mut long = index(2, &["a", "b/c"], b"");
        long.splice(12..12, [7; 12]);
        assert_eq!(is_tracked(&long, "x"), None);
    }

    #[test]
    fn a_folder_needs_its_project() {
        let names = |folder, file: &'static str| builds(folder, |f| f == file).map(|b| b.inside).collect::<Vec<_>>();
        assert_eq!(names("node_modules", "package.json"), [None]);
        assert_eq!(names("target", "Cargo.toml"), [Some("CACHEDIR.TAG")]);
        assert_eq!(names("target", "package.json"), []);
        assert_eq!(names("src", "Cargo.toml"), []);
    }
}
