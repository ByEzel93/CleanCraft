//! What an app carries for other Macs and other people.

/// How much of a file is needed to know its parts.
pub const HEAD: usize = 8 + 20 * MOST;
/// Files of Java begin with the same four bytes, followed by a number far above this.
const MOST: usize = 8;
const ARM: u32 = 0x0100_000c;
const INTEL: u32 = 0x0100_0007;

/// One part of a program: where it begins and how long it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slice {
    pub offset: u64,
    pub size: u64,
}

/// The part this Mac runs, when a program has others besides. `None` when there is nothing to gain, or when more than
/// one part would fit this Mac.
pub fn own_slice(head: &[u8], is_arm: bool) -> Option<Slice> {
    let number = |at: usize| Some(u32::from_be_bytes(*head.get(at..at + 4)?.first_chunk()?));
    if number(0)? != 0xcafe_babe {
        return None;
    }
    let count = number(4)? as usize;
    if !(2..=MOST).contains(&count) {
        return None;
    }
    let own = if is_arm { ARM } else { INTEL };
    let mut found = None;
    for part in 0..count {
        let at = 8 + 20 * part;
        if number(at)? == own {
            let slice = Slice { offset: number(at + 8)?.into(), size: number(at + 12)?.into() };
            if found.replace(slice).is_some() {
                return None;
            }
        }
    }
    found
}

/// Whether texts in this language stay: `Base`, English and the languages somebody reads here. `pt_BR` and `pt-PT` are
/// both Portuguese, and old apps write `German`.
pub fn stays(language: &str, read: &[String]) -> bool {
    const OLD: &[(&str, &str)] =
        &[("english", "en"), ("german", "de"), ("french", "fr"), ("spanish", "es"), ("italian", "it"), ("japanese", "ja"), ("dutch", "nl"), ("turkish", "tr")];
    let first = |name: &str| {
        let name = name.split(['-', '_']).next().unwrap_or_default().to_lowercase();
        OLD.iter().find(|(old, _)| *old == name).map_or(name, |(_, new)| (*new).to_owned())
    };
    let this = first(language);
    // Anything that doesn't look like a language is none of our business.
    !(2..=3).contains(&this.len()) || this == "en" || read.iter().any(|r| first(r) == this)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(parts: &[(u32, u32, u32)]) -> Vec<u8> {
        let mut head = vec![0xca, 0xfe, 0xba, 0xbe];
        head.extend((parts.len() as u32).to_be_bytes());
        for (cpu, offset, size) in parts {
            [*cpu, 0, *offset, *size, 14].iter().for_each(|n| head.extend(n.to_be_bytes()));
        }
        head
    }

    #[test]
    fn the_part_for_this_mac_is_found() {
        let both = program(&[(INTEL, 16384, 100), (ARM, 32768, 90)]);
        assert_eq!(own_slice(&both, true), Some(Slice { offset: 32768, size: 90 }));
        assert_eq!(own_slice(&both, false), Some(Slice { offset: 16384, size: 100 }));
        assert_eq!(own_slice(&program(&[(ARM, 16384, 90)]), true), None);
        assert_eq!(own_slice(&program(&[(ARM, 16384, 90), (ARM, 32768, 90)]), true), None);
        assert_eq!(own_slice(&program(&[(INTEL, 16384, 90), (7, 32768, 90)]), true), None);
        // A Java class, and a file that ends too early.
        assert_eq!(own_slice(&[0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 65, 0, 0], true), None);
        assert_eq!(own_slice(&both[..20], true), None);
    }

    #[test]
    fn languages_somebody_reads_stay() {
        let read = ["tr-TR".to_owned(), "de".to_owned()];
        for name in ["Base", "en", "en-GB", "en_US", "English", "tr", "German", "de_CH", "Localized"] {
            assert!(stays(name, &read), "{name}");
        }
        for name in ["fr", "pt-BR", "zh_CN", "zh-Hans", "French", "yue"] {
            assert!(!stays(name, &read), "{name}");
        }
    }
}
