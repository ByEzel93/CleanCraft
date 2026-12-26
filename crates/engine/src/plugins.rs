//! What apps and people added to macOS itself: audio effects, screen savers, settings panes and the like. They
//! are loaded by other programs, so nobody sees them among the apps.
use crate::apps::{Parts, can_move};
use crate::cleanup::{Item, usage};
use crate::machine::{Machine, Places, opened};
use crate::remove::FileId;
use crate::walk::Walker;
use cleancraft_core::{Category, Safety};
use rayon::prelude::*;
use std::path::{Path, PathBuf};

/// Folders below `Library`, and what counts there.
const FOLDERS: &[(&str, &[&str])] = &[
    ("Audio/Plug-Ins/Components", &["component"]),
    ("Audio/Plug-Ins/VST", &["vst"]),
    ("Audio/Plug-Ins/VST3", &["vst3"]),
    ("Audio/Plug-Ins/CLAP", &["clap"]),
    ("Audio/Plug-Ins/HAL", &["driver", "plugin"]),
    ("Application Support/Avid/Audio/Plug-Ins", &["aaxplugin"]),
    ("ColorPickers", &["colorPicker"]),
    ("Input Methods", &["app"]),
    ("Internet Plug-Ins", &["plugin", "webplugin"]),
    ("PreferencePanes", &["prefPane"]),
    ("QuickLook", &["qlgenerator"]),
    ("Screen Savers", &["saver", "qtz", "scr"]),
    ("Services", &["workflow", "service"]),
    ("Spotlight", &["mdimporter"]),
];

/// Everything of the person and of everybody on this Mac, except what Apple made.
fn found(places: &Places) -> Vec<(PathBuf, PathBuf)> {
    let libraries = [Some(places.home.join("Library")), places.is_real().then(|| PathBuf::from("/Library"))];
    let mut all = Vec::new();
    for library in libraries.into_iter().flatten() {
        for (folder, endings) in FOLDERS {
            let folder = library.join(folder);
            // A link leads somewhere else.
            if !crate::sys::real(&folder).is_ok_and(|real| real == folder) {
                continue;
            }
            let fits = |p: &PathBuf| p.extension().is_some_and(|x| endings.iter().any(|e| x.eq_ignore_ascii_case(e))) && !p.is_symlink();
            all.extend(opened(&folder).filter(fits).filter(|p| !is_apples(p)).map(|p| (p, folder.clone())));
        }
    }
    all
}

fn is_apples(bundle: &Path) -> bool {
    let info = plist::Value::from_file(bundle.join("Contents/Info.plist")).ok();
    info.is_some_and(|i| i.as_dictionary().and_then(|d| d.get("CFBundleIdentifier")?.as_string()).is_some_and(|id| id.starts_with("com.apple.")))
}

pub(crate) fn scan(places: &Places, machine: &Machine, walker: &Walker) -> Vec<Item> {
    let item = |(path, root): (PathBuf, PathBuf)| {
        let usage = usage(&path, &path.symlink_metadata().ok()?, walker);
        Some(Item {
            label: path.file_stem()?.to_string_lossy().into_owned(),
            category: Category::PlugIns,
            safety: Safety::Review,
            in_use: machine.uses(&path),
            usage,
            id: FileId::of(&path).ok()?,
            kept: None,
            last_used: None,
            picture: None,
            parts: Some(Box::new(Parts { guarded: !can_move(&path), ..Parts::default() })),
            path,
            root,
        })
    };
    found(places).into_par_iter().filter_map(item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn plug_ins_of_others_are_listed() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::of(crate::sys::real(dir.path()).unwrap());
        let put = |path: &str, id: &str| {
            let file = places.home.join("Library").join(path).join("Contents/Info.plist");
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, format!("<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string></dict></plist>")).unwrap();
        };
        put("Audio/Plug-Ins/VST3/Reverb.vst3", "com.maker.reverb");
        put("Screen Savers/Clock.saver", "com.maker.clock");
        put("PreferencePanes/Apples.prefPane", "com.apple.something");
        put("QuickLook/Cache", "com.maker.other");
        let items = scan(&places, &Machine::default(), &Walker::default());
        let mut names: Vec<_> = items.iter().map(|i| i.label.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["Clock", "Reverb"]);
        assert!(items.iter().all(|i| i.removable() && !i.selected_by_default() && !i.needs_password()));
    }
}
