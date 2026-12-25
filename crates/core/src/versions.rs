//! Which of two versions is newer.
use std::cmp::Ordering;

#[derive(Debug, PartialEq, Eq)]
enum Part<'a> {
    Number(&'a str),
    Word(&'a str),
}

fn parts(version: &str) -> Vec<Part<'_>> {
    let mut all = Vec::new();
    for piece in version.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut rest = piece;
        while let Some(first) = rest.chars().next() {
            let digits = first.is_ascii_digit();
            let end = rest.find(|c: char| c.is_ascii_digit() != digits).unwrap_or(rest.len());
            let (part, next) = rest.split_at(end);
            all.push(if digits { Part::Number(part.trim_start_matches('0')) } else { Part::Word(part) });
            rest = next;
        }
    }
    all
}

/// Compares two versions the way people read them: `1.10` is newer than `1.9`, and `2.0` than `2.0-beta.3`.
pub fn compare(a: &str, b: &str) -> Ordering {
    // A letter that only starts the version, as in `v1.2`, says nothing.
    let plain = |v| parts(v).into_iter().skip_while(|p| matches!(p, Part::Word(_))).collect::<Vec<_>>();
    let (a, b) = (plain(a), plain(b));
    let number = |a: &str, b: &str| a.len().cmp(&b.len()).then_with(|| a.cmp(b));
    for n in 0..a.len().max(b.len()) {
        let order = match (a.get(n), b.get(n)) {
            (Some(Part::Number(a)), Some(Part::Number(b))) => number(a, b),
            (Some(Part::Word(a)), Some(Part::Word(b))) => a.to_lowercase().cmp(&b.to_lowercase()),
            (Some(Part::Number(_)), Some(Part::Word(_))) | (None, Some(Part::Word(_))) => Ordering::Greater,
            (Some(Part::Word(_)), Some(Part::Number(_))) | (Some(Part::Word(_)), None) => Ordering::Less,
            // `1.2` and `1.2.0` are the same.
            (Some(Part::Number(a)), None) => number(a, ""),
            (None, Some(Part::Number(b))) => number("", b),
            (None, None) => Ordering::Equal,
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_people_read_them() {
        for (newer, older) in [
            ("1.10", "1.9"),
            ("2.0", "2.0-beta.3"),
            ("2.0-beta.10", "2.0-beta.3"),
            ("0.4.31+2", "0.4.31+1"),
            ("3.0.1", "3.0"),
            ("261210143515", "91210143515"),
            ("v1.2.1", "1.2"),
            ("1.0rc2", "1.0b7"),
        ] {
            assert_eq!(compare(newer, older), Ordering::Greater, "{newer} {older}");
            assert_eq!(compare(older, newer), Ordering::Less, "{older} {newer}");
        }
        for (a, b) in [("1.2", "1.2.0"), ("1.02", "1.2"), ("V3", "3"), ("", "")] {
            assert_eq!(compare(a, b), Ordering::Equal, "{a} {b}");
        }
    }
}
