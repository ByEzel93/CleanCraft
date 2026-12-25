//! The open tabs of the browsers that let other apps ask about them. macOS asks the person once for each browser.
//! Nothing about a tab is written down anywhere. Private windows are left out.
use crate::browsers::{address, profiles};
use crate::machine::{Machine, Places, ask, ask_long};
use crate::progress::Progress;
use crate::startup::WorkError;
use cleancraft_core::protection::{BROWSERS, Browser, Family};
use cleancraft_core::tabs::{Fate, Sign, fates};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::NSString;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Duration;

/// Enough to find a tab again.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TabKey {
    app: String,
    window: String,
    /// Its number, or for Safari, which has none, its place in the window.
    tab: String,
    url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub key: TabKey,
    pub browser: &'static str,
    pub title: String,
    pub in_front: bool,
    /// When the browser last loaded its page, in Unix seconds.
    pub seen: Option<i64>,
    pub fate: Fate,
}

impl Tab {
    pub fn url(&self) -> &str {
        &self.key.url
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tabs {
    pub tabs: Vec<Tab>,
    /// Open browsers that CleanCraft may not ask.
    pub refused: Vec<&'static str>,
    /// The memory an open browser takes, in bytes.
    pub memory: Vec<(&'static str, u64)>,
}

/// Asks only browsers that are open: asking another one would open it.
const LIST: &str = "function run(ids) {
  return JSON.stringify(ids.map(id => {
    try {
      const app = Application(id);
      if (!app.running()) return { id, windows: [] };
      const safari = id.startsWith('com.apple.Safari');
      const windows = app.windows().map(w => {
        try {
          if (!safari && w.mode() === 'incognito') return null;
          const t = w.tabs;
          const urls = t.url(), names = safari ? t.name() : t.title();
          const ids = safari ? t.index() : t.id();
          const front = safari ? w.currentTab().index() - 1 : w.activeTabIndex() - 1;
          return { id: String(w.id()), tabs: urls.map((u, i) => [String(ids[i]), u || '', names[i] || '', i === front]) };
        } catch (e) { return null; }
      }).filter(w => w);
      return { id, windows };
    } catch (e) { return { id, error: e.errorNumber || 1, windows: [] }; }
  }));
}";

/// Closes the tabs that are still what they were. Safari's go from the last to the first, or their places would change.
const CLOSE: &str = "function run([text]) {
  return JSON.stringify(JSON.parse(text).map(([id, window, tab, url]) => {
    try {
      const app = Application(id);
      if (!app.running()) return false;
      const w = app.windows.byId(id.startsWith('com.apple.Safari') ? Number(window) : window);
      const t = id.startsWith('com.apple.Safari') ? w.tabs[Number(tab) - 1] : w.tabs.byId(tab);
      if (t.url() !== url) return false;
      t.close();
      return true;
    } catch (e) { return false; }
  }));
}";

/// The person has to answer macOS's question first.
const PATIENCE: Duration = Duration::from_secs(120);

fn script(text: &str, args: &[&str], progress: &Progress) -> Option<Value> {
    let (well, answer) = ask_long("/usr/bin/osascript", &[&["-l", "JavaScript", "-e", text], args].concat(), PATIENCE, progress)?;
    serde_json::from_str(answer.trim()).ok().filter(|_| well)
}

fn read(answer: &Value) -> Tabs {
    let mut found = Tabs::default();
    for one in answer.as_array().into_iter().flatten() {
        let Some(browser) = BROWSERS.iter().find(|b| one.get("id").and_then(Value::as_str) == Some(b.id)) else { continue };
        if one.get("error").is_some() {
            found.refused.push(browser.name);
        }
        for window in one.get("windows").and_then(Value::as_array).into_iter().flatten() {
            let Some(id) = window.get("id").and_then(Value::as_str) else { continue };
            for tab in window.get("tabs").and_then(Value::as_array).into_iter().flatten() {
                let word = |n: usize| tab.get(n).and_then(Value::as_str).unwrap_or_default().to_owned();
                found.tabs.push(Tab {
                    key: TabKey { app: browser.id.into(), window: id.into(), tab: word(0), url: word(1) },
                    browser: browser.name,
                    title: word(2),
                    in_front: tab.get(3).and_then(Value::as_bool) == Some(true),
                    seen: None,
                    fate: Fate::Stays,
                });
            }
        }
    }
    found
}

/// When a browser last loaded each of these pages, from its history.
fn seen(browser: &Browser, places: &Places, urls: &[&str]) -> HashMap<String, i64> {
    // Chromium counts microseconds from the year 1601.
    const START: i64 = 11_644_473_600;
    let mut all = HashMap::new();
    if browser.family != Family::Chromium || urls.is_empty() {
        return all;
    }
    let list = urls.iter().map(|u| format!("'{}'", u.replace('\'', "''"))).collect::<Vec<_>>().join(",");
    let question = format!("SELECT last_visit_time / 1000000 - {START}, url FROM urls WHERE url IN ({list})");
    for file in profiles(browser, &places.home).into_iter().map(|p| p.join("History")) {
        let Some(place) = address(&file) else { continue };
        let answer = ask("/usr/bin/sqlite3", &["-readonly", "-separator", "\t", &format!("file:{place}?immutable=1"), &question]).unwrap_or_default().1;
        for (time, url) in answer.lines().filter_map(|l| l.split_once('\t')) {
            if let Ok(time) = time.parse::<i64>() {
                let newest = all.entry(url.to_owned()).or_insert(time);
                *newest = time.max(*newest);
            }
        }
    }
    all
}

/// The memory of everything that runs from inside an app.
fn memory(browser: &Browser, processes: &str) -> Option<u64> {
    // Safari's pages run in processes of macOS, where nobody can tell whose they are.
    if browser.family == Family::Safari {
        return None;
    }
    let app = NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(browser.id))?.path()?.to_string();
    let inside = format!("{app}/");
    let one = |line: &str| {
        let (kilobytes, program) = line.trim().split_once(char::is_whitespace)?;
        program.trim_start().starts_with(&inside).then(|| kilobytes.parse::<u64>().ok()).flatten()
    };
    Some(processes.lines().filter_map(one).sum::<u64>() * 1024).filter(|sum| *sum > 0)
}

pub fn scan(places: &Places, machine: &Machine, progress: &Progress, now: i64) -> Tabs {
    progress.expect(2);
    // Firefox has no way to ask about its tabs.
    let open: Vec<&Browser> = BROWSERS.iter().filter(|b| places.is_real() && b.family != Family::Firefox && machine.runs(b.id)).collect();
    if open.is_empty() {
        return Tabs::default();
    }
    let ids: Vec<&str> = open.iter().map(|b| b.id).collect();
    let mut found = script(LIST, &ids, progress).map(|answer| read(&answer)).unwrap_or_default();
    progress.step();
    for browser in &open {
        let mut urls: Vec<&str> = found.tabs.iter().filter(|t| t.key.app == browser.id).map(|t| t.key.url.as_str()).collect();
        urls.sort_unstable();
        urls.dedup();
        let seen = seen(browser, places, &urls);
        found.tabs.iter_mut().filter(|t| t.key.app == browser.id).for_each(|t| t.seen = seen.get(&t.key.url).copied());
    }
    let signs: Vec<Sign<'_>> = found.tabs.iter().map(|t| Sign { browser: t.browser, url: &t.key.url, in_front: t.in_front, seen: t.seen }).collect();
    let fates = fates(&signs, now);
    found.tabs.iter_mut().zip(fates).for_each(|(tab, fate)| tab.fate = fate);
    let processes = ask("/bin/ps", &["-axo", "rss=,comm="]).unwrap_or_default().1;
    found.memory = open.iter().filter_map(|b| Some((b.name, memory(b, &processes)?))).collect();
    progress.step();
    found
}

/// Closes these tabs and says for each whether it is closed.
pub(crate) fn close(keys: &[TabKey], progress: &Progress) -> Vec<Result<(), WorkError>> {
    let mut order: Vec<usize> = (0..keys.len()).collect();
    let place = |n: &usize| keys.get(*n).and_then(|k| k.tab.parse::<u64>().ok());
    order.sort_by_key(|n| std::cmp::Reverse(place(n)));
    let list: Vec<Value> = order.iter().filter_map(|n| keys.get(*n)).map(|k| json!([k.app, k.window, k.tab, k.url])).collect();
    let answer = script(CLOSE, &[&Value::from(list).to_string()], progress);
    let closed = |n: usize| {
        let at = order.iter().position(|o| *o == n)?;
        answer.as_ref()?.get(at)?.as_bool()
    };
    (0..keys.len()).map(|n| if closed(n) == Some(true) { Ok(()) } else { Err(WorkError::TabChanged) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_becomes_tabs() {
        let answer = json!([
            { "id": "com.google.Chrome", "windows": [{ "id": "7", "tabs": [["71", "https://a.com/", "A", false], ["72", "https://b.com/", "B", true]] }] },
            { "id": "com.apple.Safari", "error": -1743, "windows": [] },
            { "id": "com.example.unknown", "windows": [{ "id": "1", "tabs": [["1", "x", "x", true]] }] },
        ]);
        let found = read(&answer);
        let rows: Vec<_> = found.tabs.iter().map(|t| (t.browser, t.key.tab.as_str(), t.url(), t.title.as_str(), t.in_front)).collect();
        assert_eq!(rows, [("Chrome", "71", "https://a.com/", "A", false), ("Chrome", "72", "https://b.com/", "B", true)]);
        assert_eq!(found.refused, ["Safari"]);
        assert_eq!(read(&json!("nonsense")), Tabs::default());
    }

    #[test]
    fn the_history_tells_when_a_page_was_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::of(dir.path().canonicalize().unwrap());
        let chrome = BROWSERS.iter().find(|b| b.name == "Chrome").unwrap();
        for (profile, time) in [("Default", 100), ("Profile 1", 300)] {
            let folder = places.home.join("Library/Application Support/Google/Chrome").join(profile);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("Preferences"), "{}").unwrap();
            let sql = format!(
                "CREATE TABLE urls(url TEXT, last_visit_time INTEGER); INSERT INTO urls VALUES('https://a.com/it''s', {}), ('https://b.com/', 5)",
                (11_644_473_600_i64 + time) * 1_000_000
            );
            assert!(ask("/usr/bin/sqlite3", &[folder.join("History").to_str().unwrap(), &sql]).unwrap().0);
        }
        assert_eq!(seen(chrome, &places, &["https://a.com/it's", "https://c.com/"]), HashMap::from([("https://a.com/it's".to_owned(), 300)]));
    }

    /// Both scripts are understood. No browser is asked: the only id belongs to nobody.
    #[test]
    fn the_scripts_answer() {
        let nobody = "com.example.cleancraft.nobody";
        let listed = script(LIST, &[nobody], &Progress::default()).unwrap();
        assert_eq!(listed[0]["windows"], json!([]));
        let key = |tab: &str| TabKey { app: nobody.into(), window: "1".into(), tab: tab.into(), url: "https://a.com".into() };
        assert_eq!(close(&[key("1"), key("2")], &Progress::default()), [Err(WorkError::TabChanged), Err(WorkError::TabChanged)]);
    }
}
