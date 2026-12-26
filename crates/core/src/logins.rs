//! How Windows and the desktops of Linux say which programs start when somebody logs in, and how each of them marks one
//! as switched off. Nothing is thrown away: both can switch it on again.

const HEAD: &str = "[Desktop Entry]";

/// What a file in one of Linux' `autostart` folders starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Autostart {
    pub name: String,
    pub command: String,
    /// It only starts when this program is there.
    pub needs: Option<String>,
}

/// Reads such a file. `None` when it starts nothing on this desktop, or is a part of the desktop. `desktop` is
/// `XDG_CURRENT_DESKTOP`, like `ubuntu:GNOME`, and `language` something like `tr`.
pub fn autostart(text: &str, desktop: &str, language: &str) -> Option<Autostart> {
    let own = text.lines().map(str::trim).skip_while(|l| *l != HEAD).skip(1).take_while(|l| !l.starts_with('['));
    let fields: Vec<(&str, &str)> =
        own.filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('=')).map(|(key, value)| (key.trim(), value.trim())).collect();
    let field = |key: &str| fields.iter().find(|(k, _)| *k == key).map(|(_, value)| *value).filter(|value| !value.is_empty());
    let says = |key: &str, value: &str| field(key).is_some_and(|v| v.eq_ignore_ascii_case(value));
    let here = |list: &str| list.split(';').any(|d| !d.is_empty() && desktop.split(':').any(|own| own.eq_ignore_ascii_case(d)));

    let is_off = says("Hidden", "true") || ["X-GNOME-Autostart-enabled", "X-MATE-Autostart-enabled"].iter().any(|key| says(key, "false"));
    // The desktop doesn't show these in its own list either.
    let is_part = says("NoDisplay", "true") || ["X-GNOME-Autostart-Phase", "X-KDE-autostart-phase"].iter().any(|key| field(key).is_some());
    let is_elsewhere = field("OnlyShowIn").is_some_and(|list| !here(list)) || field("NotShowIn").is_some_and(here);
    if is_off || is_part || is_elsewhere {
        return None;
    }
    let command = field("Exec")?.to_owned();
    let name = field(&format!("Name[{language}]")).or_else(|| field("Name")).unwrap_or(&command).to_owned();
    Some(Autostart { name, command, needs: field("TryExec").map(str::to_owned) })
}

/// The name of a program in the file that puts it into the menu.
pub fn entry_name<'a>(text: &'a str, language: &str) -> Option<&'a str> {
    let own = || text.lines().map(str::trim).skip_while(|l| *l != HEAD).skip(1).take_while(|l| !l.starts_with('['));
    let field = |key: &str| own().filter_map(|l| l.split_once('=')).find(|(k, v)| k.trim() == key && !v.trim().is_empty()).map(|(_, v)| v.trim());
    field(&format!("Name[{language}]")).or_else(|| field("Name"))
}

/// The program in the `Exec` line of such a file: the first word, which may stand in quotes.
pub fn first_word(command: &str) -> String {
    let command = command.trim();
    let Some(quoted) = command.strip_prefix('"') else { return command.split_whitespace().next().unwrap_or_default().to_owned() };
    let mut word = String::new();
    let mut letters = quoted.chars();
    while let Some(letter) = letters.next().filter(|l| *l != '"') {
        // In the file itself each backslash is written twice.
        word.extend(if letter == '\\' { letters.find(|l| *l != '\\') } else { Some(letter) });
    }
    word
}

/// The same file, saying that it doesn't start any more.
pub fn switched_off(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim_end();
        if line.trim_start().starts_with('[') {
            inside = line.trim() == HEAD;
        }
        // Said once, right after the head.
        let is_old = inside && line.split_once('=').is_some_and(|(key, _)| key.trim() == "Hidden");
        if !is_old {
            out.push_str(line);
            out.push('\n');
        }
        if inside && line.trim() == HEAD {
            out.push_str("Hidden=true\n");
        }
    }
    out
}

/// Whether a file in the folder for everyone belongs to the desktop itself: without it the screen lock, the keyring or
/// the question for a password may be gone.
pub fn is_desktops_own(file: &str) -> bool {
    const OWN: &[&str] = &[
        "at-spi",
        "baloo",
        "blueman",
        "cinnamon",
        "fcitx",
        "geoclue",
        "gmenudbusmenuproxy",
        "gnome-",
        "ibus",
        "im-launch",
        "kaccess",
        "light-locker",
        "lxqt",
        "mate-",
        "nm-applet",
        "orca-autostart",
        "org.fcitx.",
        "org.freedesktop.",
        "org.gnome.",
        "org.kde.",
        "org.mate.",
        "org.xfce.",
        "pipewire",
        "polkit",
        "powerdevil",
        "print-applet",
        "pulseaudio",
        "snap-userd",
        "spice-",
        "tracker",
        "user-dirs",
        "vboxclient",
        "vmware-user",
        "xdg-",
        "xfce",
        "xfsettingsd",
        "xscreensaver",
        "xss-lock",
    ];
    let file = file.to_lowercase();
    OWN.iter().any(|own| file.starts_with(own)) || file.contains("polkit") || file.contains("keyring")
}

/// Whether Windows starts something, by the mark it keeps about it. Without a mark it does.
pub fn is_approved(mark: Option<&[u8]>) -> bool {
    // 2 and 6 say yes, 3 and 7 no; the time when that was decided follows.
    mark.and_then(|m| m.first()).is_none_or(|first| first & 1 == 0)
}

/// The mark that Task Manager leaves when somebody switches something off. `time` counts tenths of a microsecond since 1601.
pub fn refusal(time: u64) -> [u8; 12] {
    let mut mark = [0; 12];
    let (kind, when) = mark.split_at_mut(4);
    kind.copy_from_slice(&3_u32.to_le_bytes());
    when.copy_from_slice(&time.to_le_bytes());
    mark
}

/// Puts in what stands for `%NAME%` in a command of Windows. What nobody knows stays as it is.
pub fn filled_in(command: &str, known: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = command;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after.split_once('%').and_then(|(name, after)| Some((known(name)?, after))) {
            Some((value, after)) => {
                out.push_str(&value);
                rest = after;
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out + rest
}

/// The program in a command of Windows. A path with spaces should stand in quotes, but often doesn't.
pub fn program(command: &str) -> &str {
    let command = command.trim();
    if let Some(quoted) = command.strip_prefix('"') {
        return quoted.split('"').next().unwrap_or(quoted);
    }
    let lower = command.to_ascii_lowercase();
    let end = lower.match_indices(".exe").map(|(at, end)| at + end.len()).find(|end| lower.get(*end..).is_some_and(|r| r.is_empty() || r.starts_with(' ')));
    end.and_then(|end| command.get(..end)).or_else(|| command.split(' ').next()).unwrap_or(command)
}

/// What to call an entry of Windows' list. Some apps give theirs a name for machines.
pub fn login_name(entry: &str, program: &str) -> String {
    let stem = program.rsplit(['\\', '/']).next().unwrap_or(program);
    let stem = stem.rsplit_once('.').map_or(stem, |(stem, _)| stem);
    let named = entry.strip_prefix("electron.app.").or_else(|| entry.strip_prefix("com.squirrel.").map(|rest| rest.rsplit('.').next().unwrap_or(rest)));
    // `MicrosoftEdgeAutoLaunch_1A2B…`
    let is_number = |text: &str| text.len() >= 16 && text.chars().all(|c| c.is_ascii_hexdigit());
    let is_for_machines = entry.is_empty() || entry.starts_with('{') || entry.rsplit_once('_').is_some_and(|(_, end)| is_number(end));
    named.unwrap_or(if is_for_machines { stem } else { entry }).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "#!/usr/bin/env xdg-open\n[Desktop Entry]\nName=Painter\nName[tr]=Ressam\nExec=painter --quiet\nTryExec=painter\n\n[Desktop Action New]\nName=New\nExec=painter --new\n";

    #[test]
    fn a_file_says_what_it_starts() {
        let read = |text: &str| autostart(text, "ubuntu:GNOME", "tr");
        let whole = Autostart { name: "Ressam".into(), command: "painter --quiet".into(), needs: Some("painter".into()) };
        assert_eq!(read(FILE), Some(whole));
        assert_eq!(autostart(FILE, "KDE", "de").map(|a| a.name).as_deref(), Some("Painter"));
        let with = |line: &str| read(&FILE.replace("Name=Painter", &format!("Name=Painter\n{line}"))).is_some();
        for line in ["Hidden=false", "OnlyShowIn=GNOME;Unity;", "NotShowIn=KDE;", "X-GNOME-Autostart-enabled=true"] {
            assert!(with(line), "{line}");
        }
        for line in [
            "Hidden=true",
            "Hidden = True",
            "OnlyShowIn=KDE;",
            "NotShowIn=gnome;",
            "X-GNOME-Autostart-enabled=false",
            "NoDisplay=true",
            "X-GNOME-Autostart-Phase=Panel",
        ] {
            assert!(!with(line), "{line}");
        }
        assert_eq!(read("[Desktop Entry]\nName=Nothing\n"), None);
        assert_eq!(read(""), None);
    }

    #[test]
    fn a_file_is_switched_off_and_keeps_the_rest() {
        let off = switched_off(&FILE.replace("TryExec=painter\n", "TryExec=painter\nHidden=false\n"));
        assert_eq!(autostart(&off, "GNOME", "tr"), None);
        assert_eq!(off, FILE.replace("[Desktop Entry]\n", "[Desktop Entry]\nHidden=true\n"));
        assert_eq!(switched_off(&off), off);
    }

    #[test]
    fn parts_of_the_desktop_are_known() {
        for own in ["org.gnome.SettingsDaemon.Power.desktop", "polkit-gnome-authentication-agent-1.desktop", "gnome-keyring-ssh.desktop", "lxpolkit.desktop"] {
            assert!(is_desktops_own(own), "{own}");
        }
        assert!(!is_desktops_own("slack.desktop") && !is_desktops_own("com.nextcloud.desktopclient.nextcloud.desktop"));
    }

    #[test]
    fn screen_locks_belong_to_the_desktop() {
        assert!(["xscreensaver.desktop", "light-locker.desktop", "xss-lock.desktop"].into_iter().all(is_desktops_own));
    }

    #[test]
    fn the_program_of_a_line_is_found() {
        for (command, program) in [
            ("/opt/chat/chat --quiet %U", "/opt/chat/chat"),
            ("env LANG=C notes", "env"),
            (r#""/opt/My App/app" --start"#, "/opt/My App/app"),
            (r#""/opt/a\\$b/app""#, "/opt/a$b/app"),
            ("", ""),
        ] {
            assert_eq!(first_word(command), program);
        }
    }

    #[test]
    fn marks_of_windows_are_read_and_written() {
        let mark = |first: u8| [first, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        assert!(is_approved(None) && is_approved(Some(&[])) && is_approved(Some(&mark(2))) && is_approved(Some(&mark(6))));
        assert!(!is_approved(Some(&mark(3))) && !is_approved(Some(&mark(7))));
        assert_eq!(refusal(0x0102_0304_0506_0708), [3, 0, 0, 0, 8, 7, 6, 5, 4, 3, 2, 1]);
    }

    #[test]
    fn commands_of_windows_are_taken_apart() {
        let known = |name: &str| (name == "LOCALAPPDATA").then(|| r"C:\Users\me\AppData\Local".to_owned());
        assert_eq!(filled_in(r"%LOCALAPPDATA%\a.exe 100% %X%", known), r"C:\Users\me\AppData\Local\a.exe 100% %X%");
        for (command, path) in [
            (r#""C:\Program Files\A b\a.exe" --quiet"#, r"C:\Program Files\A b\a.exe"),
            (r"C:\Program Files\A b\a.EXE -x", r"C:\Program Files\A b\a.EXE"),
            (r"C:\my.exe.d\a.exe", r"C:\my.exe.d\a.exe"),
            (r"rundll32 a.dll,Start", "rundll32"),
            ("", ""),
        ] {
            assert_eq!(program(command), path);
        }
    }

    #[test]
    fn names_are_for_people() {
        for (entry, program, name) in [
            ("Steam", r"C:\Steam\steam.exe", "Steam"),
            ("com.squirrel.slack.slack", r"C:\slack\Update.exe", "slack"),
            ("electron.app.Docker Desktop", r"C:\Docker\Docker Desktop.exe", "Docker Desktop"),
            ("MicrosoftEdgeAutoLaunch_0123456789ABCDEF0123456789ABCDEF", r"C:\Edge\msedge.exe", "msedge"),
            ("My_App", r"C:\a.exe", "My_App"),
        ] {
            assert_eq!(login_name(entry, program), name);
        }
    }
}
