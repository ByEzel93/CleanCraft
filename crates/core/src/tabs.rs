//! Which open tabs of a browser are probably no longer needed.

/// A tab nobody loaded for this many seconds is old.
pub const OLD: i64 = 7 * 24 * 60 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// The same page is open in another tab, which stays.
    Double,
    /// Its page was loaded long ago.
    Old,
    Stays,
}

/// What a tab is judged by. `seen` is when its page was last loaded, if anybody knows.
#[derive(Clone, Copy, Debug)]
pub struct Sign<'a> {
    pub browser: &'a str,
    pub url: &'a str,
    pub in_front: bool,
    pub seen: Option<i64>,
}

/// One answer for each tab. Of tabs with the same page in one browser one stays: one that is in front if there is one,
/// else the first. A tab in front is never called old.
pub fn fates(tabs: &[Sign<'_>], now: i64) -> Vec<Fate> {
    let same = |a: &Sign<'_>, b: &Sign<'_>| a.browser == b.browser && a.url == b.url && !a.url.is_empty();
    let fate = |(n, tab): (usize, &Sign<'_>)| {
        let mut others = tabs.iter().enumerate().filter(|(m, t)| *m != n && same(t, tab));
        let double = others.any(|(m, t)| if t.in_front == tab.in_front { m < n } else { t.in_front });
        match tab.seen {
            // Somebody has it before their eyes.
            _ if double && !tab.in_front => Fate::Double,
            Some(seen) if !tab.in_front && now - seen >= OLD => Fate::Old,
            _ => Fate::Stays,
        }
    };
    tabs.iter().enumerate().map(fate).collect()
}

/// `docs.rs` for `https://www.docs.rs/egui`.
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    host.strip_prefix("www.").unwrap_or(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_of_the_same_stays() {
        let now = 100 * OLD;
        let tab = |browser, url, in_front, seen: i64| Sign { browser, url, in_front, seen: Some(now - seen) };
        let tabs = [
            tab("Chrome", "https://a.com/1", false, 0),
            tab("Chrome", "https://a.com/1", true, 0),
            tab("Chrome", "https://a.com/2", false, OLD),
            tab("Chrome", "https://a.com/2", false, OLD),
            tab("Safari", "https://a.com/2", false, OLD - 1),
            tab("Chrome", "https://b.com", true, 9 * OLD),
            tab("Chrome", "https://b.com", true, 9 * OLD),
            Sign { browser: "Chrome", url: "https://c.com", in_front: false, seen: None },
        ];
        use Fate::{Double, Old, Stays};
        assert_eq!(fates(&tabs, now), [Double, Stays, Old, Double, Stays, Stays, Stays, Stays]);
    }

    #[test]
    fn addresses_have_a_host() {
        for (url, name) in [("https://www.docs.rs/egui?x", "docs.rs"), ("chrome://newtab/", "newtab"), ("https://me:pw@x.dev:80/a", "x.dev:80"), ("", "")] {
            assert_eq!(host(url), name);
        }
    }
}
