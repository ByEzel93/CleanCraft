//! Which installed apps have a newer version. Asks the address each app names for its own updates, and
//! Apple for apps from the App Store. Nothing is downloaded or installed: the app or the App Store does that.
use crate::machine::{Machine, ask};
use crate::progress::Progress;
use cleancraft_core::versions::compare;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub path: PathBuf,
    pub name: String,
    pub from: String,
    pub to: String,
    /// It comes from the App Store; other apps update themselves once they are open.
    pub store: bool,
}

/// Where an app's newest version is written down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// The feed of the Sparkle updater.
    Sparkle(String),
    /// The file of electron-builder's updater.
    Electron(String),
    /// The App Store, by bundle id.
    Store(String),
}

/// What has to be known about an app to look for its update.
#[derive(Clone, Debug)]
pub(crate) struct Candidate {
    pub path: PathBuf,
    pub name: String,
    /// The version people see.
    pub version: String,
    /// The one Sparkle counts by.
    pub build: String,
    pub source: Source,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Release {
    version: String,
    build: String,
}

fn https(url: &str) -> Option<String> {
    let rest = url.trim().strip_prefix("https://").or_else(|| url.trim().strip_prefix("http://"))?;
    (!rest.is_empty() && !rest.contains(|c: char| c.is_whitespace() || c.is_control())).then(|| format!("https://{rest}"))
}

/// The source an app names in its own files.
pub(crate) fn source(app: &Path, info: &plist::Dictionary) -> Option<Source> {
    let id = info.get("CFBundleIdentifier").and_then(|v| v.as_string());
    if app.join("Contents/_MASReceipt/receipt").exists() {
        return Some(Source::Store(id?.to_owned()));
    }
    if let Some(feed) = info.get("SUFeedURL").and_then(|v| v.as_string()).and_then(https) {
        return Some(Source::Sparkle(feed));
    }
    let text = std::fs::read_to_string(app.join("Contents/Resources/app-update.yml")).ok()?;
    electron_feed(&text).map(Source::Electron)
}

/// The value of a top-level line `key: value`.
fn yaml<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let value = text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))?.trim().trim_matches(['"', '\'']);
    (!value.is_empty() && value != "null").then_some(value)
}

/// Where electron-builder keeps the file about the newest version for Macs.
fn electron_feed(text: &str) -> Option<String> {
    let get = |key| yaml(text, key);
    let file = format!("{}-mac.yml", get("channel").unwrap_or("latest"));
    let folder = match get("provider")? {
        "generic" => get("url")?.to_owned(),
        "github" if get("host").is_none() => format!("https://github.com/{}/{}/releases/latest/download", get("owner")?, get("repo")?),
        "s3" => {
            let bucket = get("bucket")?;
            let top = get("endpoint").map_or_else(|| format!("https://{bucket}.s3.amazonaws.com"), |e| format!("{}/{bucket}", e.trim_end_matches('/')));
            get("path").map_or(top.clone(), |path| format!("{top}/{}", path.trim_matches('/')))
        }
        _ => return None,
    };
    https(&format!("{}/{file}", folder.trim_end_matches('/')))
}

/// One entry of a Sparkle feed.
#[derive(Default)]
struct Entry {
    release: Release,
    lowest: String,
    highest: String,
    /// Not for everybody, or not for Macs.
    other: bool,
}

impl Entry {
    fn note(&mut self, key: &str, value: &str) {
        let value = value.trim();
        match key {
            "sparkle:version" => value.clone_into(&mut self.release.build),
            "sparkle:shortVersionString" => value.clone_into(&mut self.release.version),
            "sparkle:minimumSystemVersion" => value.clone_into(&mut self.lowest),
            "sparkle:maximumSystemVersion" => value.clone_into(&mut self.highest),
            "sparkle:channel" => self.other = true,
            "sparkle:os" => self.other |= !value.eq_ignore_ascii_case("macos"),
            _ => {}
        }
    }

    fn read_enclosure(&mut self, tag: &BytesStart<'_>) {
        if tag.name().as_ref() == "enclosure" {
            for a in tag.attributes().flatten() {
                self.note(a.key.as_ref(), &a.value);
            }
        }
    }

    fn runs_on(&self, system: &str) -> bool {
        let fits = |limit: &str, wrong| limit.is_empty() || compare(system, limit) != wrong;
        !self.other && !self.release.build.is_empty() && fits(&self.lowest, Ordering::Less) && fits(&self.highest, Ordering::Greater)
    }
}

/// The newest release in a Sparkle feed that this macOS can run.
fn newest_in_feed(text: &str, system: &str) -> Option<Release> {
    let mut reader = Reader::from_str(text);
    let mut best: Option<Release> = None;
    let mut entry: Option<Entry> = None;
    let mut key = String::new();
    // Patches from one version to another look like releases.
    let mut patches = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(tag)) => {
                tag.name().as_ref().clone_into(&mut key);
                match key.as_str() {
                    "item" => entry = Some(Entry::default()),
                    "sparkle:deltas" => patches = true,
                    _ => {}
                }
                entry.iter_mut().filter(|_| !patches).for_each(|e| e.read_enclosure(&tag));
            }
            Ok(Event::Empty(tag)) => entry.iter_mut().filter(|_| !patches).for_each(|e| e.read_enclosure(&tag)),
            Ok(Event::Text(value)) => entry.iter_mut().filter(|_| !patches).for_each(|e| e.note(&key, &value)),
            Ok(Event::CData(value)) => entry.iter_mut().filter(|_| !patches).for_each(|e| e.note(&key, &value)),
            Ok(Event::End(tag)) => {
                key.clear();
                match tag.name().as_ref() {
                    "sparkle:deltas" => patches = false,
                    "item" => {
                        let release = entry.take().filter(|e| e.runs_on(system)).map(|e| e.release);
                        if let Some(release) = release.filter(|r| best.as_ref().is_none_or(|b| compare(&r.build, &b.build) == Ordering::Greater)) {
                            best = Some(release);
                        }
                    }
                    _ => {}
                }
            }
            // What was read of a feed that breaks off still counts.
            Ok(Event::Eof) | Err(_) => return best,
            Ok(_) => {}
        }
    }
}

/// Apple's answer about several apps: bundle id, in lower case, and newest version.
fn read_store(text: &str, system: &str) -> Vec<(String, String)> {
    let Ok(answer) = serde_json::from_str::<serde_json::Value>(text) else { return Vec::new() };
    let read = |app: &serde_json::Value| {
        let get = |key: &str| app.get(key).and_then(|v| v.as_str());
        let too_new = get("minimumOsVersion").is_some_and(|lowest| compare(system, lowest) == Ordering::Less);
        (!too_new).then_some((get("bundleId")?.to_lowercase(), get("version")?.to_owned()))
    };
    answer.get("results").and_then(|r| r.as_array()).into_iter().flatten().filter_map(read).collect()
}

/// Gets a text from the network. Only https, no cookies, and nothing about the person or this Mac.
pub(crate) fn fetch(url: &str) -> Option<String> {
    let options = ["-q", "-s", "-f", "-L", "-g", "--proto", "=https", "--proto-redir", "=https", "--max-redirs", "5", "--max-time", "8"];
    let limits = ["--max-filesize", "8000000", "-A", "CleanCraft", "--url", url];
    ask("/usr/bin/curl", &[options.as_slice(), &limits].concat()).filter(|a| a.0).map(|a| a.1)
}

/// The country whose App Store counts, from settings like `tr_TR` or `en-Latn_TR@currency=EUR`.
fn country() -> String {
    let text = ask("/usr/bin/defaults", &["read", "-g", "AppleLocale"]).map(|a| a.1).unwrap_or_default();
    let region = text.split('@').next().and_then(|l| l.trim().rsplit_once(['_', '-'])).map(|(_, region)| region);
    region.filter(|r| r.len() == 2 && r.chars().all(|c| c.is_ascii_alphabetic())).unwrap_or("us").to_lowercase()
}

/// What came of asking.
#[derive(Debug, Default)]
pub(crate) struct Answers {
    pub updates: Vec<Update>,
    /// There was something to ask, but nobody answered.
    pub silent: bool,
}

/// Asks for all of them, a few at a time. `fetch` gets the text behind an address.
pub(crate) fn check(apps: &[Candidate], progress: &Progress, fetch: impl Fn(&str) -> Option<String> + Sync) -> Answers {
    let system = Machine::system_version();
    // One question about all apps from the App Store, and one for each of the others.
    let ids: Vec<&str> = apps.iter().filter_map(|a| if let Source::Store(id) = &a.source { Some(id.as_str()) } else { None }).collect();
    let plain = |id: &&&str| id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    let store = ids.iter().filter(plain).copied().collect::<Vec<_>>().join(",");
    let store = (!store.is_empty()).then(|| format!("https://itunes.apple.com/lookup?entity=macSoftware&country={}&bundleId={store}", country()));
    let own: Vec<&Candidate> = apps.iter().filter(|a| !matches!(a.source, Source::Store(_))).collect();
    let answered = AtomicUsize::new(0);
    let get = |url: &str| {
        let text = if progress.is_stopped() { None } else { fetch(url) };
        answered.fetch_add(usize::from(text.is_some()), Relaxed);
        text
    };

    let found = Mutex::new(Vec::new());
    let add = |app: &Candidate, to: String| {
        let update = Update { path: app.path.clone(), name: app.name.clone(), from: app.version.clone(), to, store: matches!(app.source, Source::Store(_)) };
        found.lock().unwrap_or_else(PoisonError::into_inner).push(update);
    };
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        if let Some(url) = &store {
            s.spawn(|| {
                let newest = get(url).map(|text| read_store(&text, &system)).unwrap_or_default();
                for app in apps {
                    let Source::Store(id) = &app.source else { continue };
                    let version = newest.iter().find(|(other, _)| other.eq_ignore_ascii_case(id)).map(|(_, version)| version);
                    if let Some(version) = version.filter(|v| compare(v, &app.version) == Ordering::Greater) {
                        add(app, version.clone());
                    }
                }
            });
        }
        for _ in 0..own.len().min(12) {
            s.spawn(|| {
                while let Some(app) = own.get(next.fetch_add(1, Relaxed)) {
                    if let Some(to) = newer(app, &system, &get) {
                        add(app, to);
                    }
                    progress.step();
                }
            });
        }
    });
    let mut updates = found.into_inner().unwrap_or_else(PoisonError::into_inner);
    updates.sort_by_key(|u| u.name.to_lowercase());
    let asked = own.len() + usize::from(store.is_some());
    Answers { updates, silent: asked > 0 && answered.into_inner() == 0 && !progress.is_stopped() }
}

/// The newest version of an app that isn't from the App Store, if it is newer than the installed one.
fn newer(app: &Candidate, system: &str, get: &impl Fn(&str) -> Option<String>) -> Option<String> {
    match &app.source {
        Source::Sparkle(url) => {
            let Release { version, build } = newest_in_feed(&get(url)?, system).filter(|r| compare(&r.build, &app.build) == Ordering::Greater)?;
            // An address that an app has left can still offer an old version with a big number.
            match compare(&version, &app.version) {
                _ if version.is_empty() => Some(build),
                Ordering::Greater => Some(version),
                Ordering::Equal => Some(format!("{version} ({build})")),
                Ordering::Less => None,
            }
        }
        Source::Electron(url) => {
            let text = get(url)?;
            let version = yaml(&text, "version").filter(|v| compare(v, &app.version) == Ordering::Greater)?;
            Some(version.to_owned())
        }
        Source::Store(_) => None,
    }
}

/// How many steps of the progress the check takes.
pub(crate) fn steps(apps: &[Candidate]) -> usize {
    apps.iter().filter(|a| !matches!(a.source, Source::Store(_))).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0"?><rss xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle"><channel><title>9.9</title>
        <item><title>2.0</title><sparkle:version>200</sparkle:version><sparkle:shortVersionString>2.0</sparkle:shortVersionString>
          <sparkle:minimumSystemVersion>14.0</sparkle:minimumSystemVersion><enclosure url="https://x/2.zip" length="5"/>
          <sparkle:deltas><enclosure url="https://x/d" sparkle:version="999" sparkle:deltaFrom="100"/></sparkle:deltas></item>
        <item><enclosure url="https://x/1.zip" sparkle:version="100" sparkle:shortVersionString="1.0"/></item>
        <item><sparkle:version>300</sparkle:version><sparkle:channel>beta</sparkle:channel></item>
        <item><sparkle:version>400</sparkle:version><sparkle:minimumSystemVersion>99.0</sparkle:minimumSystemVersion></item>
        <item><enclosure url="https://x/w.exe" sparkle:version="500" sparkle:os="windows"/></item></channel></rss>"#;

    fn candidate(name: &str, version: &str, build: &str, source: Source) -> Candidate {
        Candidate { path: format!("/Applications/{name}.app").into(), name: name.into(), version: version.into(), build: build.into(), source }
    }

    #[test]
    fn the_newest_release_for_this_mac_counts() {
        let release = |build: &str, version: &str| Some(Release { version: version.into(), build: build.into() });
        assert_eq!(newest_in_feed(FEED, "27.0"), release("200", "2.0"));
        assert_eq!(newest_in_feed(FEED, "13.6"), release("100", "1.0"));
        assert_eq!(newest_in_feed("<html>gone</html>", "27.0"), None);
        assert_eq!(newest_in_feed(FEED.get(..700).unwrap(), "27.0").is_some(), FEED.get(..700).unwrap().contains("</item>"));
    }

    #[test]
    fn electron_apps_name_their_file() {
        for (text, url) in [
            ("owner: a\nrepo: b\nprovider: github\n", Some("https://github.com/a/b/releases/latest/download/latest-mac.yml")),
            ("provider: generic\nurl: \"https://x.dev/mac/\"\nchannel: stable\n", Some("https://x.dev/mac/stable-mac.yml")),
            ("provider: s3\nbucket: b\nendpoint: https://e.com\nacl: null\n", Some("https://e.com/b/latest-mac.yml")),
            ("provider: s3\nbucket: b\nregion: us-east-1\npath: /p/q\n", Some("https://b.s3.amazonaws.com/p/q/latest-mac.yml")),
            ("provider: custom\nurl: ''\n", None),
            ("provider: generic\nurl: file:///etc\n", None),
        ] {
            assert_eq!(electron_feed(text).as_deref(), url, "{text}");
        }
        assert_eq!(https("http://x.dev/feed.xml").as_deref(), Some("https://x.dev/feed.xml"));
        assert_eq!(https("-o /tmp/x"), None);
    }

    #[test]
    fn only_newer_versions_are_listed() {
        let apps = [
            candidate("Old", "1.0", "100", Source::Sparkle("https://feed".into())),
            candidate("Current", "2.0", "200", Source::Sparkle("https://feed".into())),
            candidate("Moved away", "5.0", "150", Source::Sparkle("https://feed".into())),
            candidate("Electron", "1.9.0", "1", Source::Electron("https://yml".into())),
            candidate("Broken", "1.0", "1", Source::Electron("https://missing".into())),
            candidate("Bought", "3.1", "7", Source::Store("com.maker.Bought".into())),
            candidate("Too new", "1.0", "7", Source::Store("com.maker.next".into())),
        ];
        let progress = Progress::default();
        let answers = check(&apps, &progress, |url| match url {
            "https://feed" => Some(FEED.into()),
            "https://yml" => Some("version: 1.10.0\nfiles:\n  - url: x\n    version: 9\n".into()),
            _ if url.contains("com.maker.Bought,com.maker.next") => Some(
                r#"{"resultCount":2,"results":[{"bundleId":"com.maker.bought","version":"3.2","minimumOsVersion":"11.0"},
                    {"bundleId":"com.maker.next","version":"9.0","minimumOsVersion":"99.0"}]}"#
                    .into(),
            ),
            _ => None,
        });
        let found: Vec<_> = answers.updates.iter().map(|u| (u.name.as_str(), u.from.as_str(), u.to.as_str(), u.store)).collect();
        assert_eq!(found, [("Bought", "3.1", "3.2", true), ("Electron", "1.9.0", "1.10.0", false), ("Old", "1.0", "2.0", false)]);
        assert!(!answers.silent);
        assert_eq!(progress.steps().0, steps(&apps));
        assert!(check(&apps, &progress, |_| None).silent);
        assert!(!check(&[], &progress, |_| None).silent);
    }
}
