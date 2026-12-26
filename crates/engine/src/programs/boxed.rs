//! Apps for Linux that bring everything with them: from Flatpak, and those in one file.
use super::Program;
use crate::apps::Parts;
use crate::cleanup::{self, Item};
use crate::judge::boxed_name;
use crate::machine::{Machine, opened};
use crate::remove::FileId;
use crate::walk::Walker;
use cleancraft_core::apps::Holds;
use cleancraft_core::logins::entry_name;
use cleancraft_core::programs::{image_name, is_app_image, is_flatpak, newest_release};
use cleancraft_core::{Category, Safety};
use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// A folder in which Flatpak keeps apps.
pub(super) struct Store {
    pub folder: PathBuf,
    pub for_all: bool,
    /// Flatpak itself calls the two usual ones `--user` and `--system`. Apps in others only count as installed.
    pub word: Option<&'static str>,
}

impl Store {
    /// The ids of its apps, or `None` when nobody can tell.
    fn apps(&self) -> Option<Vec<String>> {
        match std::fs::read_dir(self.folder.join("app")) {
            Ok(all) => Some(all.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|id| is_flatpak(id)).collect()),
            Err(e) => (e.kind() == ErrorKind::NotFound).then(Vec::new),
        }
    }

    fn has(&self, id: &str) -> bool {
        is_flatpak(id) && self.folder.join("app").join(id).exists()
    }

    fn program(&self, id: String, language: &str, machine: &Machine, walker: &Walker) -> Option<Program> {
        let folder = self.folder.join("app").join(&id);
        let read = |path: PathBuf| std::fs::read_to_string(path).ok();
        let shared = self.folder.join("exports/share");
        let entry = read(shared.join("applications").join(format!("{id}.desktop")));
        let name = entry.as_deref().and_then(|text| entry_name(text, language)).map(str::to_owned).or_else(|| boxed_name(&id))?;
        let inside = folder.join("current/active/files/share");
        let about = ["metainfo", "appdata"].iter().flat_map(|place| ["metainfo", "appdata"].map(|end| inside.join(place).join(format!("{id}.{end}.xml"))));
        let version = about.filter_map(read).find_map(|text| newest_release(&text).map(str::to_owned)).unwrap_or_default();
        walker.progress.look_at(&name);
        let is_open = machine.open_in(&folder).next().is_some();
        Some(Program {
            name,
            version,
            maker: cleancraft_core::origin::maker(&id),
            key: format!("{} {id}", self.word?),
            bytes: walker.measure(&folder).bytes,
            is_open,
            for_all: self.for_all,
            folder,
        })
    }
}

pub(super) fn installed(stores: &[Store], language: &str, machine: &Machine, walker: &Walker) -> Vec<Program> {
    stores.iter().flat_map(|s| s.apps().unwrap_or_default().into_iter().filter_map(|id| s.program(id, language, machine, walker))).collect()
}

/// The words that remove the program with this key, or `None` when it isn't there.
pub(super) fn words(stores: &[Store], key: &str) -> Option<[String; 5]> {
    let (word, id) = key.split_once(' ')?;
    let is_there = stores.iter().any(|s| s.word == Some(word) && s.has(id));
    is_there.then(|| ["uninstall", "--assumeyes", "--noninteractive", word, id].map(str::to_owned))
}

fn item(path: PathBuf, label: String, category: Category, machine: &Machine, walker: &Walker) -> Option<Item> {
    let usage = cleanup::usage(&path, &path.symlink_metadata().ok()?, walker);
    let holds = if category == Category::AppLeftovers { Holds::Data } else { Holds::default() };
    Some(Item {
        root: path.parent()?.to_path_buf(),
        id: FileId::of(&path).ok()?,
        label,
        category,
        safety: Safety::Review,
        in_use: machine.uses(&path),
        usage,
        kept: None,
        last_used: (category == Category::AppLeftovers).then_some(usage.newest),
        picture: None,
        parts: Some(Box::new(Parts { holds, ..Parts::default() })),
        path,
    })
}

/// Flatpak keeps the settings and data of an app when it goes, unless somebody asks for more.
pub(super) fn leftovers(home: &Path, stores: &[Store], machine: &Machine, walker: &Walker) -> Vec<Item> {
    let Some(known) = stores.iter().map(Store::apps).collect::<Option<Vec<_>>>() else { return Vec::new() };
    let known: HashSet<String> = known.into_iter().flatten().collect();
    let look = |path: PathBuf| {
        let id = path.file_name()?.to_str()?;
        let is_left = is_flatpak(id) && !known.contains(id) && path.is_dir() && !path.is_symlink();
        let name = boxed_name(id).filter(|_| is_left)?;
        item(path, name, Category::AppLeftovers, machine, walker).filter(|i| !i.in_use && i.usage.files > 0)
    };
    opened(&home.join(".var/app")).filter_map(look).collect()
}

/// Apps in one file, where people keep them. Those in Downloads count as installers.
pub(super) fn images(home: &Path, machine: &Machine, walker: &Walker) -> Vec<Item> {
    const PLACES: &[&str] = &["Applications", "AppImages", "Apps", "bin", ".local/bin"];
    let files = PLACES.iter().flat_map(|place| opened(&home.join(place)));
    let look = |path: PathBuf| {
        let file = path.file_name()?.to_str().filter(|file| is_app_image(file) && path.is_file() && !path.is_symlink())?;
        let (name, version) = image_name(file);
        let label = version.map_or_else(|| name.clone(), |version| format!("{name} {version}"));
        item(path, label, Category::Apps, machine, walker)
    };
    files.filter_map(look).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_of_flatpak_and_what_they_left_are_told_apart() {
        let dir = tempfile::tempdir().unwrap();
        let home = crate::sys::real(dir.path()).unwrap();
        let put = |place: &str, text: &str| {
            let path = home.join(place);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let store = |place: &str, word| Store { folder: home.join(place), for_all: word != Some("--user"), word };
        let stores = || [store("own", Some("--user")), store("all", Some("--system")), store("disk", None)];
        put("own/app/org.gimp.GIMP/current/active/files/bin/gimp", &"x".repeat(50_000));
        put("own/app/org.gimp.GIMP/current/active/files/share/metainfo/org.gimp.GIMP.metainfo.xml", "<releases><release version=\"3.2.4\"/></releases>");
        put("own/exports/share/applications/org.gimp.GIMP.desktop", "[Desktop Entry]\nName=GIMP Image Editor\nName[tr]=GIMP Resim Düzenleyici\n");
        put("all/app/org.telegram.desktop/current/active/files/x", "x");
        put("disk/app/com.example.Game/x", "x");
        put("own/app/not an app/x", "x");
        for id in ["org.gimp.GIMP", "org.telegram.desktop", "com.example.Game", "org.inkscape.Inkscape", "notes"] {
            put(&format!(".var/app/{id}/config/x"), "text");
        }
        std::fs::create_dir_all(home.join(".var/app/org.empty.App/cache")).unwrap();

        let (machine, walker) = (Machine::default(), Walker::default());
        let found = installed(&stores(), "tr", &machine, &walker);
        let list: Vec<_> = found.iter().map(|p| (p.name.as_str(), p.version.as_str(), p.key.as_str(), p.for_all)).collect();
        assert_eq!(list, [("GIMP Resim Düzenleyici", "3.2.4", "--user org.gimp.GIMP", false), ("telegram", "", "--system org.telegram.desktop", true)]);
        assert!(found[0].bytes >= 50_000 && found[0].maker.as_deref() == Some("Gimp"));

        let left = leftovers(&home, &stores(), &machine, &walker);
        let list: Vec<_> = left.iter().map(|i| (i.label.as_str(), i.path.strip_prefix(&home).unwrap(), i.selected_by_default())).collect();
        assert_eq!(list, [("Inkscape", Path::new(".var/app/org.inkscape.Inkscape"), false)]);
        // Nobody can tell what is installed in a place that can't be read.
        put("odd", "a file");
        let odd = Store { folder: home.join("odd"), for_all: true, word: None };
        assert!(leftovers(&home, &[odd], &machine, &walker).is_empty());

        assert_eq!(words(&stores(), "--user org.gimp.GIMP").unwrap()[3..], ["--user", "org.gimp.GIMP"]);
        for key in ["--system org.gimp.GIMP", "--user org.inkscape.Inkscape", "--user --all", "org.gimp.GIMP", "--user not an app"] {
            assert!(words(&stores(), key).is_none(), "{key}");
        }
    }

    #[test]
    fn apps_in_one_file_go_like_any_file() {
        let dir = tempfile::tempdir().unwrap();
        let home = crate::sys::real(dir.path()).unwrap();
        for place in ["Applications/Krita-5.2.9-x86_64.AppImage", "Applications/readme.txt", ".local/bin/tool.appimage", "Downloads/x.AppImage"] {
            std::fs::create_dir_all(home.join(place).parent().unwrap()).unwrap();
            std::fs::write(home.join(place), [1; 9000]).unwrap();
        }
        let found = images(&home, &Machine::default(), &Walker::default());
        let list: Vec<_> = found.iter().map(|i| (i.label.as_str(), i.category, i.selected_by_default())).collect();
        assert_eq!(list, [("Krita 5.2.9", Category::Apps, false), ("tool", Category::Apps, false)]);
        assert!(found.iter().all(Item::removable));
    }
}
