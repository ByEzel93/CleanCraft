//! What the desktops of Linux start at login: a file for each program, in the person's own `autostart` folder and in one
//! for everyone. The person's own file wins over the other with the same name, so theirs is the one to write.
use crate::machine::opened;
use crate::startup::Login;
use crate::sys;
use cleancraft_core::logins::{autostart, is_desktops_own, switched_off};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The person's own folder, and those for everyone.
fn folders() -> Option<(PathBuf, Vec<PathBuf>)> {
    let place = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let own = place("XDG_CONFIG_HOME").or_else(|| Some(std::env::home_dir()?.join(".config")))?;
    let all = std::env::var_os("XDG_CONFIG_DIRS").filter(|dirs| !dirs.is_empty()).unwrap_or_else(|| "/etc/xdg".into());
    let all = std::env::split_paths(&all).filter(|p| p.is_absolute()).map(|p| p.join("autostart"));
    Some((own.join("autostart"), all.collect()))
}

/// The person's desktop and language, as the files name them.
fn manner() -> (String, String) {
    let say = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let language = say("LC_ALL").or_else(|| say("LC_MESSAGES")).or_else(|| say("LANG")).unwrap_or_default();
    (say("XDG_CURRENT_DESKTOP").unwrap_or_default(), language.split(['_', '.', '@']).next().unwrap_or_default().to_owned())
}

fn is_there(program: &str) -> bool {
    let path = Path::new(program);
    path.is_absolute() && path.exists() || std::env::var_os("PATH").is_some_and(|all| std::env::split_paths(&all).any(|folder| folder.join(program).is_file()))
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
        start.needs.is_none_or(|program| is_there(&program)).then_some(Login { name: start.name, path, entry })
    };
    files.filter_map(read).collect()
}

pub(crate) fn logins() -> Vec<Login> {
    let (desktop, language) = manner();
    folders().map(|(own, others)| found(&own, &others, &desktop, &language)).unwrap_or_default()
}

/// Writes the person's own file, whole or not at all.
fn switch_off(own: &Path, login: &Login) -> std::io::Result<()> {
    let text = switched_off(&std::fs::read_to_string(&login.path)?);
    std::fs::create_dir_all(own)?;
    let place = own.join(&login.entry);
    // Some keep their settings in another folder and only a link here.
    let place = sys::real(&place).unwrap_or(place);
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
            std::fs::write(folder.join(name), format!("[Desktop Entry]\nName={name}\nExec=run\n{more}")).unwrap()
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
        assert!(text(&own, "chat.desktop").contains("Exec=run") && !text(&all, "chat.desktop").contains("Hidden"));
        assert_eq!(std::fs::read_dir(&own).unwrap().count(), 4, "nothing else is left there");
    }
}
