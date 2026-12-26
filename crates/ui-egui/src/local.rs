//! The texts are written for a Mac. Here they take on the words of the system they are shown on.
use cleancraft_core::host::Host;

/// Whole sentences that say something else away from a Mac: the key, the English and the Turkish text.
const SENTENCES: &str = include_str!("../assets/i18n/elsewhere.tsv");

/// English words and what they become on Windows and on Linux.
const ENGLISH: &[(&str, [&str; 2])] = &[
    ("Shift-Command-T", ["Ctrl+Shift+T", "Ctrl+Shift+T"]),
    ("in Finder", ["in File Explorer", "in the File Manager"]),
    ("the Trash", ["the Recycle Bin", "the Trash"]),
    ("The Trash", ["The Recycle Bin", "The Trash"]),
    ("Trash", ["Recycle Bin", "Trash"]),
    ("macOS", ["Windows", "Linux"]),
    ("Macs", ["computers", "computers"]),
    ("Mac", ["computer", "computer"]),
];

/// The same in Turkish, where the ending belongs to the word.
const TURKISH: &[(&str, [&str; 2])] = &[
    ("Shift-Command-T", ["Ctrl+Shift+T", "Ctrl+Shift+T"]),
    ("Finder'da", ["Dosya Gezgini'nde", "Dosya Yöneticisinde"]),
    ("Çöp Sepeti'nden", ["Geri Dönüşüm Kutusu'ndan", "Çöp Sepeti'nden"]),
    ("Çöp Sepeti'nde", ["Geri Dönüşüm Kutusu'nda", "Çöp Sepeti'nde"]),
    ("Çöp Sepeti'ne", ["Geri Dönüşüm Kutusu'na", "Çöp Sepeti'ne"]),
    ("Çöp Sepeti'ni", ["Geri Dönüşüm Kutusu'nu", "Çöp Sepeti'ni"]),
    ("Çöp Sepeti", ["Geri Dönüşüm Kutusu", "Çöp Sepeti"]),
    ("Çöp'ü", ["Geri Dönüşüm Kutusu'nu", "Çöp'ü"]),
    ("sepette", ["kutuda", "sepette"]),
    ("sepeti boşalt", ["kutuyu boşalt", "sepeti boşalt"]),
    ("Sepeti boşalt", ["Kutuyu boşalt", "Sepeti boşalt"]),
    ("macOS'tan", ["Windows'tan", "Linux'tan"]),
    ("macOS'in", ["Windows'un", "Linux'un"]),
    ("macOS'un", ["Windows'un", "Linux'un"]),
    ("macOS'a", ["Windows'a", "Linux'a"]),
    ("macOS'e", ["Windows'a", "Linux'a"]),
    ("macOS", ["Windows", "Linux"]),
    ("Mac'indeki", ["bilgisayarındaki"; 2]),
    ("Mac'inden", ["bilgisayarından"; 2]),
    ("Mac'inde", ["bilgisayarında"; 2]),
    ("Mac'inin", ["bilgisayarının"; 2]),
    ("Mac'ini", ["bilgisayarını"; 2]),
    ("Mac'ine", ["bilgisayarına"; 2]),
    ("Mac'in", ["bilgisayarın"; 2]),
    ("Mac'teki", ["bilgisayardaki"; 2]),
    ("Mac'ten", ["bilgisayardan"; 2]),
    ("Mac'te", ["bilgisayarda"; 2]),
    ("Mac'lere", ["bilgisayarlara"; 2]),
    ("Mac'ler", ["bilgisayarlar"; 2]),
    ("Mac'i", ["bilgisayarı"; 2]),
    ("Mac'e", ["bilgisayara"; 2]),
    ("Mac", ["bilgisayar"; 2]),
];

/// Puts `new` in place of a whole word, with a capital where a sentence starts.
fn swap(text: &str, old: &str, new: &str) -> String {
    let mut done = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(old) {
        let (before, after) = (rest.get(..at).unwrap_or_default(), rest.get(at + old.len()..).unwrap_or_default());
        done.push_str(before);
        let inside = after.starts_with(char::is_alphabetic) || done.ends_with(char::is_alphabetic);
        let starts = done.is_empty() || [". ", ": ", "? ", "! "].iter().any(|end| done.ends_with(end));
        match new.chars().next() {
            _ if inside => done.push_str(old),
            Some(first) if starts => {
                done.extend(first.to_uppercase());
                done.push_str(new.get(first.len_utf8()..).unwrap_or_default());
            }
            _ => done.push_str(new),
        }
        rest = after;
    }
    done + rest
}

/// The text for `key`, which is `text` on a Mac, as this system says it.
pub(crate) fn adapt(key: &str, text: &str, turkish: bool, host: Host) -> String {
    let nth = match host {
        Host::Mac => return text.to_owned(),
        Host::Windows => 0,
        Host::Linux => 1,
    };
    let own = SENTENCES.lines().map(|l| l.split('\t')).find_map(|mut l| (l.next() == Some(key)).then(|| l.nth(usize::from(turkish))).flatten());
    let words = if turkish { TURKISH } else { ENGLISH };
    words.iter().fold(own.unwrap_or(text).to_owned(), |text, (old, new)| new.get(nth).map_or(text.clone(), |new| swap(&text, old, new)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_speak_of_the_system_they_are_shown_on() {
        let say = |text: &str, turkish| [Host::Mac, Host::Windows, Host::Linux].map(|h| adapt(text, text, turkish, h));
        assert_eq!(say("Your Mac is safe", false), ["Your Mac is safe", "Your computer is safe", "Your computer is safe"]);
        assert_eq!(say("Move it to the Trash?", false)[1], "Move it to the Recycle Bin?");
        assert_eq!(say("Show in Finder", false)[1..], ["Show in File Explorer", "Show in the File Manager"]);
        assert_eq!(say("Duplicate Finder", false)[1], "Duplicate Finder");
        assert_eq!(say("Mac'inde yer aç. Mac'in rahatlasın", true)[1], "Bilgisayarında yer aç. Bilgisayarın rahatlasın");
        assert_eq!(say("bu Mac'te Çöp Sepeti'ne", true)[1..], ["bu bilgisayarda Geri Dönüşüm Kutusu'na", "bu bilgisayarda Çöp Sepeti'ne"]);
    }

    #[test]
    fn no_text_speaks_of_a_mac_elsewhere() {
        for line in include_str!("../assets/i18n/tr.tsv").lines().filter(|l| !l.starts_with('#')) {
            let Some((key, turkish)) = line.split_once('\t') else { continue };
            for host in [Host::Windows, Host::Linux] {
                for text in [adapt(key, key, false, host), adapt(key, turkish, true, host)] {
                    assert!(!text.contains("Mac") && !text.contains("macOS"), "{text}");
                    assert!(host == Host::Linux || !(text.contains("Trash") || text.contains("Çöp Sepeti")), "{text}");
                    assert_eq!(text.matches("{}").count(), key.matches("{}").count(), "{text}");
                }
            }
        }
    }

    #[test]
    fn sentences_of_their_own_belong_to_a_text() {
        let known = include_str!("../assets/i18n/tr.tsv");
        for line in SENTENCES.lines().filter(|l| !l.starts_with('#')) {
            let parts: Vec<&str> = line.split('\t').collect();
            assert!(parts.len() == 3 && known.lines().any(|l| l.split('\t').next() == parts.first().copied()), "{line}");
        }
    }
}
