//! Where an app comes from, who made it, and which Macs it was made for.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Store {
    AppStore,
    Setapp,
    Steam,
    /// The maker's own site, or anywhere else.
    Elsewhere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Chip {
    /// Made for this Mac.
    Own,
    /// Made for Intel Macs; Rosetta translates it.
    Intel,
    /// Made for processors macOS gave up. It can't be opened.
    Gone,
}

impl Store {
    /// `folder` is where the app lies.
    pub fn of(id: &str, folder: &str, has_receipt: bool) -> Self {
        if has_receipt {
            Self::AppStore
        } else if folder.split('/').any(|part| part == "Setapp") {
            Self::Setapp
        } else if id.starts_with("com.valvesoftware.") || folder.contains("/Steam/steamapps") {
            Self::Steam
        } else {
            Self::Elsewhere
        }
    }
}

const ARM: u32 = 0x0100_000c;
const INTEL: u32 = 0x0100_0007;

/// What a program was made for, from its first bytes. `None` when it isn't one of macOS's programs, like a script.
pub fn chip(head: &[u8], is_arm: bool) -> Option<Chip> {
    let bytes = |at: usize| head.get(at..at + 4)?.first_chunk::<4>().copied();
    let big = |at: usize| bytes(at).map(u32::from_be_bytes);
    let kinds: Vec<u32> = match big(0)? {
        // Several programs in one file. Java's files begin the same way, but with a large number.
        0xcafe_babe => {
            let count = big(4).filter(|c| *c < 20)? as usize;
            (0..count).filter_map(|n| big(8 + 20 * n)).collect()
        }
        // One program for 64 bits.
        0xcffa_edfe => vec![bytes(4).map(u32::from_le_bytes)?],
        // For 32 bits, and for PowerPC.
        0xcefa_edfe | 0xfeed_face | 0xfeed_facf => Vec::new(),
        _ => return None,
    };
    Some(if kinds.contains(&ARM) || (!is_arm && kinds.contains(&INTEL)) {
        Chip::Own
    } else if kinds.contains(&INTEL) {
        Chip::Intel
    } else {
        Chip::Gone
    })
}

/// The maker's part of a bundle id, for a person to read: `Google` for `com.google.Chrome`.
pub fn maker(id: &str) -> Option<String> {
    let mut parts = id.split('.');
    let first = parts.next()?;
    let word = parts.next().filter(|_| parts.next().is_some())?;
    // `io.github.somebody.app` and the like belong to somebody.
    let hosts = ["github", "gitlab", "sourceforge", "googlecode"];
    let word = if hosts.contains(&word.to_lowercase().as_str()) { id.split('.').nth(2)? } else { word };
    // Some write it the wrong way round.
    let word = if first.len() > 3 && ["com", "org", "net", "io"].contains(&word) { first } else { word };
    let mut letters = word.chars();
    letters.next().map(|c| c.to_uppercase().chain(letters).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fat(kinds: &[u32]) -> Vec<u8> {
        let mut head = [0xcafe_babe_u32.to_be_bytes(), (kinds.len() as u32).to_be_bytes()].concat();
        kinds.iter().for_each(|k| head.extend([*k, 0, 0, 0, 0].iter().flat_map(|n| n.to_be_bytes())));
        head
    }

    #[test]
    fn programs_say_what_they_were_made_for() {
        let one = |kind: u32| [0xcffa_edfe_u32.to_be_bytes(), kind.to_le_bytes()].concat();
        assert_eq!([chip(&one(ARM), true), chip(&one(INTEL), true), chip(&one(INTEL), false)], [Some(Chip::Own), Some(Chip::Intel), Some(Chip::Own)]);
        assert_eq!(
            [chip(&fat(&[INTEL, ARM]), true), chip(&fat(&[7, INTEL]), true), chip(&fat(&[7, 18]), true)],
            [Some(Chip::Own), Some(Chip::Intel), Some(Chip::Gone)]
        );
        assert_eq!(chip(&[0xce, 0xfa, 0xed, 0xfe, 7, 0, 0, 0], true), Some(Chip::Gone));
        assert_eq!([chip(b"#!/bin/sh", true), chip(b"", true), chip(&[0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 52], true)], [None; 3]);
    }

    #[test]
    fn apps_have_a_store_and_a_maker() {
        assert_eq!(Store::of("com.a.b", "/Applications", true), Store::AppStore);
        assert_eq!(Store::of("com.a.b", "/Applications/Setapp", false), Store::Setapp);
        assert_eq!(Store::of("com.valvesoftware.steam.220", "/Users/me/Applications", false), Store::Steam);
        assert_eq!(Store::of("com.a.b", "/Applications", false), Store::Elsewhere);
        let names = ["com.google.Chrome", "io.github.byezel.app", "org.videolan.vlc", "sketch.com.app", "single", "two.parts"].map(maker);
        assert_eq!(names.map(|n| n.unwrap_or_default()), ["Google", "Byezel", "Videolan", "Sketch", "", ""]);
    }
}
