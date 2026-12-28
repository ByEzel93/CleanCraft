//! What makers write about a new version: when it came out, and their notes as plain text.

/// The longest text that is kept of a maker's notes, in characters.
const LONGEST: usize = 6_000;

/// The days from January 1970 to a day of the calendar. `month` counts from 1.
pub fn days_to(year: i64, month: i64, day: i64) -> i64 {
    // Years begin in March here, so that a leap day is the last of its year.
    let year = if month > 2 { year } else { year - 1 };
    let (era, month) = (year.div_euclid(400), (month + 9) % 12);
    let of_era = year.rem_euclid(400);
    let day = (153 * month + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + day - 719_468
}

/// Year, month from 1 and day that many days after January 1st, 1970.
pub fn day_at(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let (era, of_era) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    (era * 400 + year + i64::from(month <= 2), month, day)
}

/// The noon of the day in texts like `Mon, 28 Dec 2026 10:00:00 +0000` and `2026-12-28T10:00:00Z`, in seconds since 1970.
pub fn day_in(text: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let text = text.trim();
    let parts: Vec<&str> = text.split(['-', 'T', ' ', ',']).filter(|p| !p.is_empty()).collect();
    let number = |nth: usize| parts.get(nth)?.parse::<i64>().ok();
    let (year, month, day) = if let Some(year) = number(0).filter(|y| *y > 1_900) {
        (year, number(1)?, number(2)?)
    } else {
        // The day of the week can be missing.
        let first = usize::from(number(0).is_none());
        let name = parts.get(first + 1)?.get(..3)?.to_lowercase();
        (number(first + 2)?, MONTHS.iter().position(|m| *m == name)? as i64 + 1, number(first)?)
    };
    let fits = (1_970..=2_200).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day);
    fits.then(|| days_to(year, month, day) * 86_400 + 43_200)
}

/// The character behind a name like `amp` or `#8217`.
pub fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" | "ldquo" | "rdquo" => Some('"'),
        "apos" | "lsquo" | "rsquo" => Some('\''),
        "nbsp" => Some(' '),
        "ndash" => Some('–'),
        "mdash" => Some('—'),
        "bull" => Some('•'),
        "hellip" => Some('…'),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code).filter(|c| !c.is_control())
        }
    }
}

/// Notes without the marks of a web page: one line for each paragraph and a dot before what is listed.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    // On a web page the end of a line is only a space.
    let page = text.contains("</") || text.contains("<br");
    while let Some(at) = rest.find(['<', '&']) {
        let (before, mark) = rest.split_at(at);
        words(&mut out, before, page);
        rest = if mark.starts_with('<') { tag(&mut out, mark) } else { sign(&mut out, mark) };
    }
    words(&mut out, rest, page);
    // No more than one empty line in a row, and none at the ends.
    let mut lines: Vec<String> = Vec::new();
    for line in out.lines().map(|l| unmarked(l.trim())) {
        let double = line.is_empty() && lines.last().is_none_or(String::is_empty);
        if !double && line != "•" {
            lines.push(line);
        }
    }
    let whole = lines.join("\n");
    let whole = whole.trim();
    match whole.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", whole.get(..end).unwrap_or_default().trim_end()),
        None => whole.to_owned(),
    }
}

/// A line without the signs of Markdown: `## [2.0](https://…)` says "2.0".
fn unmarked(line: &str) -> String {
    let title = line.trim_start_matches('#');
    let line = if title.starts_with(' ') { title.trim_start() } else { line };
    let listed = line.strip_prefix("* ").or_else(|| line.strip_prefix("- "));
    let line = listed.map_or_else(|| line.to_owned(), |rest| format!("• {rest}")).replace("**", "").replace('`', "");
    let mut out = String::new();
    let mut rest = line.as_str();
    // Of a link only its name stays.
    while let Some((before, name, after)) = link(rest) {
        out.push_str(before);
        out.push_str(name);
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The first link of a text: what comes before it, its name and what comes after it.
fn link(text: &str) -> Option<(&str, &str, &str)> {
    let (before, address) = text.split_once("](")?;
    let (before, name) = before.rsplit_once('[')?;
    Some((before, name, address.split_once(')')?.1))
}

/// Adds text. Spaces in a row count as one.
fn words(out: &mut String, text: &str, page: bool) {
    for c in text.chars() {
        match c {
            '\r' => {}
            '\n' if !page => out.push('\n'),
            c if c.is_whitespace() => {
                if !out.ends_with(char::is_whitespace) {
                    out.push(' ');
                }
            }
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
}

/// Reads a mark like `<li>` and gives what comes after it.
fn tag<'a>(out: &mut String, text: &'a str) -> &'a str {
    let next = text.chars().nth(1);
    // "a < b" is no mark.
    let Some(end) = text.find('>').filter(|_| next.is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!'))) else {
        out.push('<');
        return text.get(1..).unwrap_or_default();
    };
    let inside = text.get(1..end).unwrap_or_default();
    let after = text.get(end + 1..).unwrap_or_default();
    let name = inside.trim_start_matches('/').split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or_default().to_lowercase();
    let closes = inside.starts_with('/');
    match name.as_str() {
        "style" | "script" | "head" | "title" | "nav" | "svg" | "footer" if !closes => {
            let end = format!("</{name}");
            let lower = after.to_ascii_lowercase();
            return lower.find(&end).and_then(|at| after.get(at..)).and_then(|t| t.split_once('>')).map_or("", |t| t.1);
        }
        "li" if !closes => {
            line(out);
            out.push_str("• ");
        }
        "h1" | "h2" | "h3" | "h4" | "h5" => {
            line(out);
            if !closes {
                out.push('\n');
            }
        }
        "p" | "div" | "br" | "tr" | "ul" | "ol" | "hr" | "li" => line(out),
        _ => {}
    }
    after
}

/// Begins a new line, unless the text is at the start of one.
fn line(out: &mut String) {
    let kept = out.trim_end_matches(' ').len();
    out.truncate(kept);
    if !out.is_empty() && !out.ends_with('\n') && !out.ends_with('•') {
        out.push('\n');
    }
}

/// Reads something like `&amp;` and gives what comes after it.
fn sign<'a>(out: &mut String, text: &'a str) -> &'a str {
    let name = text.get(1..).and_then(|t| t.split_once(';')).filter(|(name, _)| name.len() < 9);
    match name.and_then(|(name, after)| Some((entity(name)?, after))) {
        Some((c, after)) => {
            out.push(c);
            after
        }
        None => {
            out.push('&');
            text.get(1..).unwrap_or_default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_read_and_counted() {
        // `date -u -j -f %Y-%m-%d …`
        assert_eq!([days_to(1970, 1, 1), days_to(2000, 2, 29), days_to(2026, 12, 28)], [0, 11_016, 20_815]);
        for days in (-800..40_000).step_by(13) {
            let (year, month, day) = day_at(days);
            assert_eq!(days_to(year, month, day), days);
        }
        let noon = Some(20_815 * 86_400 + 43_200);
        assert_eq!(day_in("Mon, 28 Dec 2026 10:00:00 +0000"), noon);
        assert_eq!(day_in(" 28 December 2026"), noon);
        assert_eq!(day_in("2026-12-28T23:59:59.000Z"), noon);
        assert_eq!([day_in("soon"), day_in(""), day_in("2026-13-01"), day_in("Mon, 28 Foo 2026")], [None; 4]);
    }

    #[test]
    fn notes_become_plain_text() {
        let page = "<html><head><title>x</title></head><style>p { color: red }</style><h2>New in 2.0</h2>\n<ul><li>Faster &amp; smaller</li>\n<li><b>Don&#8217;t</b> crash</li></ul><p>Thanks!<br/>Us</p>";
        assert_eq!(plain(page), "New in 2.0\n• Faster & smaller\n• Don’t crash\nThanks!\nUs");
        // What has no marks keeps its lines.
        assert_eq!(plain("- one\n- two\n\n\n\n3 < 4 & 5 &unknown; <"), "• one\n• two\n\n3 < 4 & 5 &unknown; <");
        let marks = "## [2.0](https://x.dev/a...b) (2026)\n* **core:** `run` ([#1](https://x.dev/1)) ([2](https://x.dev/2))\n#5 [x] a](b\n";
        assert_eq!(plain(marks), "2.0 (2026)\n• core: run (#1) (2)\n#5 [x] a](b");
        assert_eq!(plain("<style>never closed"), "");
        assert_eq!(plain(""), "");
        let long = plain(&"ğ ".repeat(LONGEST));
        assert!(long.ends_with('…') && long.chars().count() <= LONGEST + 1);
    }
}
