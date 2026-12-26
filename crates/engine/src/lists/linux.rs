//! What the desktops of Linux start at login: a file for each program, in the person's own `autostart` folder and in one
//! for everyone. The person's own file wins over the other with the same name, so theirs is the one to write.
use crate::machine::opened;
use crate::startup::Login;
use crate::sys;
use cleancraft_core::logins::{autostart, first_word, is_desktops_own, switched_off};
use std::collections::HashSet;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The person's own folder, and those for everyone.
fn folders() -> Option<(PathBuf, Vec<PathBuf>)> {
    let place = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let own = place("XDG_CONFIG_HOME").or_else(|| Some(std::env::home_dir()?.join(".config")))?;
    let all = std::env::var_os("XDG_CONFIG_DIRS").filter(|dirs| !dirs.is_empty()).unwrap_or_else(|| "/etc/xdg".into());
    let all = std::env::split_paths(&all).filter(|p| p.is_absolute()).map(|p| p.join("autostart"));
    Some((own.join("autostart"), all.collect()))
}

/// The person's language, as such files name it.
pub(crate) fn language() -> String {
    let say = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let language = say("LC_ALL").or_else(|| say("LC_MESSAGES")).or_else(|| say("LANG")).unwrap_or_default();
    language.split(['_', '.', '@']).next().unwrap_or_default().to_owned()
}

/// Whether there is a program with this path, or with this name where programs are.
fn is_there(program: &str) -> bool {
    let runs = |path: &Path| path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    let path = Path::new(program);
    if path.is_absolute() {
        return runs(path);
    }
    !program.is_empty() && std::env::var_os("PATH").is_some_and(|all| std::env::split_paths(&all).any(|folder| runs(&folder.join(program))))
}

fn found(own: &Path, others: &[PathBuf], desktop: &str, language: &str) -> Vec<Login> {
    let mut seen = HashSet::new();
    let files = std::iter::once(own).chain(others.iter().map(PathBuf::as_path)).flat_map(opened);
    let read = |path: PathBuf| {
        let entry = path.file_name()?.to_str()?.to_owned();
        // The first one with a name counts, also when it says that nothing starts.
        if path.extension().is_none_or(|x| x != "desktop") || !seen.insert(entry.clone()) || is_desktops_own(&entry) {
            return None;
        }
        let start = autostart(&std::fs::read_to_string(&path).ok()?, desktop, language)?;
        // What is gone starts nothing.
        let goes = start.needs.is_none_or(|program| is_there(&program)) && is_there(&first_word(&start.command));
        goes.then_some(Login { name: start.name, path, entry })
    };
    files.filter_map(read).collect()
}

pub(crate) fn logins() -> Vec<Login> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    folders().map(|(own, others)| found(&own, &others, &desktop, &language())).unwrap_or_default()
}

/// Writes the person's own file, whole or not at all.
fn switch_off(own: &Path, login: &Login) -> std::io::Result<()> {
    let place = own.join(&login.entry);
    // The person's own file may have come after the scan, and it is the one that counts.
    let text = switched_off(&std::fs::read_to_string(if place.is_file() { &place } else { &login.path })?);
    std::fs::create_dir_all(own)?;
    // Some keep their settings in another folder and only a link here. A link to the file for the menu is something else:
    // the program would be gone from there too, so a file of its own takes the link's place.
    let is_settings =
        |real: &PathBuf| real.parent().and_then(Path::file_name).is_some_and(|folder| folder == "autostart") && real.metadata().is_ok_and(|m| sys::is_ours(&m));
    let place = sys::real(&place).ok().filter(is_settings).unwrap_or(place);
    let mut name = place.clone().into_os_string();
    name.push(".new");
    std::fs::write(&name, text)?;
    std::fs::rename(&name, &place)
}

/// The program stays, and the desktop's own settings can switch it on again.
pub(crate) fn remove_login(login: &Login) -> bool {
    folders().is_some_and(|(own, _)| switch_off(&own, login).is_ok()) && !logins().iter().any(|l| l.entry == login.entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_starts_at_login_can_be_switched_off() {
        let dir = tempfile::tempdir().unwrap();
        let [own, all] = ["own/autostart", "all/autostart"].map(|f| dir.path().join(f));
        std::fs::create_dir_all(&all).unwrap();
        let put = |folder: &Path, name: &str, more: &str| {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(name), format!("[Desktop Entry]\nName={name}\nExec=sh -c run\n{more}")).unwrap()
        };
        let list = || {
            let mut names: Vec<String> = found(&own, std::slice::from_ref(&all), "GNOME", "en").into_iter().map(|l| l.entry).collect();
            names.sort();
            names
        };
        assert!(list().is_empty());
        put(&all, "chat.desktop", "");
        put(&all, "org.gnome.Panel.desktop", "");
        put(&all, "gone.desktop", "TryExec=/no/such/program\n");
        put(&all, "mail.desktop", "");
        assert_eq!(list(), ["chat.desktop", "mail.desktop"]);
        // The person's own says something else than the one for everyone.
        put(&own, "mail.desktop", "Hidden=true\n");
        put(&own, "notes.desktop", "");
        std::fs::write(own.join("list.txt"), "x").unwrap();
        assert_eq!(list(), ["chat.desktop", "notes.desktop"]);

        for login in found(&own, std::slice::from_ref(&all), "GNOME", "en") {
            switch_off(&own, &login).unwrap();
        }
        assert!(list().is_empty());
        let text = |folder: &Path, name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
        assert!(text(&own, "chat.desktop").contains("Exec=sh -c run") && !text(&all, "chat.desktop").contains("Hidden"));
        assert_eq!(std::fs::read_dir(&own).unwrap().count(), 4, "nothing else is left there");
    }

    #[test]
    fn only_programs_that_are_there_start() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("tool");
        std::fs::write(&file, "x").unwrap();
        let path = file.to_str().unwrap();
        assert!(is_there("sh") && is_there("/bin/sh") && !is_there(path) && !is_there("/bin") && !is_there("") && !is_there("no such program"));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(is_there(path));
        let own = dir.path().join("autostart");
        std::fs::create_dir(&own).unwrap();
        std::fs::write(own.join("gone.desktop"), "[Desktop Entry]\nName=Gone\nExec=/no/such/program --x\n").unwrap();
        assert!(found(&own, &[], "GNOME", "en").is_empty());
    }

    #[test]
    fn only_the_file_for_the_login_changes() {
        let dir = tempfile::tempdir().unwrap();
        let base = sys::real(dir.path()).unwrap();
        let [own, menu, kept] = ["config/autostart", "share/applications", "dotfiles/autostart"].map(|f| base.join(f));
        let text = "[Desktop Entry]\nName=Chat\nExec=sh\n";
        for folder in [&own, &menu, &kept] {
            std::fs::create_dir_all(folder).unwrap();
        }
        for (folder, name) in [(&menu, "chat.desktop"), (&kept, "notes.desktop")] {
            std::fs::write(folder.join(name), text).unwrap();
            std::os::unix::fs::symlink(folder.join(name), own.join(name)).unwrap();
        }
        for login in found(&own, &[], "GNOME", "en") {
            switch_off(&own, &login).unwrap();
        }
        let read = |path: PathBuf| std::fs::read_to_string(path).unwrap();
        assert!(read(menu.join("chat.desktop")) == text && read(own.join("chat.desktop")).contains("Hidden=true"));
        assert!(read(kept.join("notes.desktop")).contains("Hidden=true") && own.join("notes.desktop").is_symlink());

        // Scanned as the one for everyone; meanwhile the person got one of their own.
        std::fs::write(own.join("mail.desktop"), "[Desktop Entry]\nName=Mail\nExec=sh --mine\n").unwrap();
        let login = Login { name: "Mail".into(), path: menu.join("chat.desktop"), entry: "mail.desktop".into() };
        switch_off(&own, &login).unwrap();
        assert!(read(own.join("mail.desktop")).contains("--mine"));
    }
}
