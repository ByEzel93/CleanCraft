//! Which installed apps have a newer version. Asks the address each app names for its own updates, and
//! Apple for apps from the App Store. Nothing is downloaded or installed: the app or the App Store does that.
use crate::apps::can_move;
use crate::install::{Download, names_its_maker};
use crate::machine::ask;
use crate::progress::Progress;
use cleancraft_core::notes::{day_in, entity, plain};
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
    /// macOS itself, which System Settings updates.
    pub system: bool,
    /// Where the new version is, when CleanCraft can put it in place itself.
    pub(crate) download: Option<Download>,
    /// Why CleanCraft leaves it to the app, although it knows where the new version is.
    pub hurdle: Option<Hurdle>,
    pub news: News,
}

/// What the maker says about a new version.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct News {
    /// When it came out, in seconds since 1970.
    pub date: Option<i64>,
    /// How much there is to load, in bytes.
    pub size: Option<u64>,
    /// In plain text.
    pub notes: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hurdle {
    /// Its signature doesn't say who made it, so nobody can tell that a new version is from the same maker. An app that
    /// somebody changed on this Mac is like that too.
    Nameless,
    /// This account may not replace it.
    Locked,
}

impl Hurdle {
    fn of(app: &Path) -> Option<Self> {
        if !can_move(app) {
            Some(Self::Locked)
        } else if !names_its_maker(app) {
            Some(Self::Nameless)
        } else {
            None
        }
    }
}

impl Update {
    pub fn can_install(&self) -> bool {
        self.download.is_some()
    }
    /// Where the new version comes from, when CleanCraft can fetch it.
    pub fn source(&self) -> Option<&str> {
        self.download.as_ref().map(|d| d.url.as_str())
    }
}

/// Where System Settings updates macOS.
pub(crate) const SOFTWARE_UPDATE: &str = "x-apple.systempreferences:com.apple.Software-Update-Settings.extension";

/// The newer macOS that this Mac already knows about. It looks by itself every day, so nobody is asked.
pub(crate) fn of_macos() -> Option<Update> {
    let known = plist::Value::from_file("/Library/Preferences/com.apple.SoftwareUpdate.plist").ok()?;
    let (well, now) = ask("/usr/bin/sw_vers", &["-productVersion"])?;
    newer_macos(&known, now.trim()).filter(|_| well)
}

fn newer_macos(known: &plist::Value, now: &str) -> Option<Update> {
    let list = known.as_dictionary()?.get("RecommendedUpdates")?.as_array()?;
    let text = |update: &plist::Dictionary, key: &str| update.get(key).and_then(|v| v.as_string()).map(str::to_owned);
    let read = |update: &plist::Value| {
        let update = update.as_dictionary()?;
        let name = text(update, "Display Name").filter(|n| n.starts_with("macOS"))?;
        Some((name, text(update, "Display Version")?))
    };
    let newer = list.iter().filter_map(read).filter(|(_, version)| compare(version, now) == Ordering::Greater);
    let (_, to) = newer.max_by(|a, b| compare(&a.1, &b.1))?;
    Some(Update {
        path: SOFTWARE_UPDATE.into(),
        name: "macOS".into(),
        from: now.to_owned(),
        to,
        store: false,
        system: true,
        download: None,
        hurdle: None,
        news: News::default(),
    })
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
    /// Where to get it.
    url: String,
    version: String,
    build: String,
    news: News,
    /// Where the notes are, if they aren't in the feed.
    page: String,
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

/// A long value at the top level, which is written on the lines below its key.
fn yaml_block(text: &str, key: &str) -> Option<String> {
    let mut lines = text.lines().skip_while(|l| !l.strip_prefix(key).is_some_and(|rest| rest.starts_with(':')));
    let first = lines.next()?.split_once(':')?.1.trim();
    if !first.starts_with(['|', '>']) {
        return Some(first.trim_matches(['"', '\'']).to_owned()).filter(|v| !v.is_empty() && v != "null");
    }
    let lines: Vec<&str> = lines.take_while(|l| l.is_empty() || l.starts_with(' ')).collect();
    Some(lines.join("\n"))
}

/// The archive for this Mac among the files an electron-builder feed names, which lie next to the feed at `url`, and its size.
fn electron_file(text: &str, url: &str) -> Option<(Download, Option<u64>)> {
    let mut files: Vec<(&str, Option<&str>, Option<u64>)> = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches("- ");
        let value = |key: &str| line.strip_prefix(key).map(|v| v.trim().trim_matches(['"', '\''])).filter(|v| !v.is_empty());
        if let Some(name) = value("url:") {
            files.push((name, None, None));
        } else if let Some((_, sum, size)) = files.last_mut() {
            *sum = sum.or(value("sha512:"));
            *size = size.or(value("size:").and_then(|v| v.parse().ok()));
        }
    }
    // A zip is what such an app updates itself from.
    files.retain(|(name, ..)| name.to_lowercase().ends_with(".zip"));
    let named = |part: &str| files.iter().find(|(name, ..)| name.to_lowercase().contains(part));
    let plain = || files.iter().find(|(name, ..)| !["arm64", "x64"].iter().any(|p| name.to_lowercase().contains(p)));
    let own = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    let (name, sum, size) = named(own).or_else(|| named("universal")).or_else(plain)?;
    let place = if name.contains("://") { (*name).to_owned() } else { format!("{}/{name}", url.rsplit_once('/')?.0) };
    // Without the sum the maker's own updater would refuse it too.
    Some((Download::new(&place, Some((*sum)?))?, *size))
}

/// One entry of a Sparkle feed.
#[derive(Default)]
struct Entry {
    release: Release,
    lowest: String,
    highest: String,
    /// Not for everybody, or not for Macs.
    other: bool,
    notes: String,
}

impl Entry {
    fn note(&mut self, key: &str, value: &str) {
        let value = value.trim();
        match key {
            "url" => value.clone_into(&mut self.release.url),
            "sparkle:version" => value.clone_into(&mut self.release.build),
            "sparkle:shortVersionString" => value.clone_into(&mut self.release.version),
            "sparkle:minimumSystemVersion" => value.clone_into(&mut self.lowest),
            "sparkle:maximumSystemVersion" => value.clone_into(&mut self.highest),
            "sparkle:channel" => self.other = true,
            "sparkle:os" => self.other |= !value.eq_ignore_ascii_case("macos"),
            "length" => self.release.news.size = value.parse().ok().filter(|size| *size > 0),
            "pubDate" => self.release.news.date = day_in(value),
            // The first is for everybody, the others for one language each.
            "sparkle:releaseNotesLink" if self.release.page.is_empty() => value.clone_into(&mut self.release.page),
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
            // Notes can come in pieces, with signs like `&lt;` between them.
            Ok(Event::Text(value)) if key == "description" => entry.iter_mut().for_each(|e| e.notes.push_str(&value)),
            Ok(Event::CData(value)) if key == "description" => entry.iter_mut().for_each(|e| e.notes.push_str(&value)),
            Ok(Event::GeneralRef(name)) if key == "description" => entry.iter_mut().for_each(|e| e.notes.extend(entity(&name))),
            Ok(Event::Text(value)) => entry.iter_mut().filter(|_| !patches).for_each(|e| e.note(&key, &value)),
            Ok(Event::CData(value)) => entry.iter_mut().filter(|_| !patches).for_each(|e| e.note(&key, &value)),
            Ok(Event::End(tag)) => {
                key.clear();
                match tag.name().as_ref() {
                    "sparkle:deltas" => patches = false,
                    "item" => {
                        let release = entry.take().filter(|e| e.runs_on(system)).map(|mut e| {
                            e.release.news.notes = plain(&e.notes);
                            e.release
                        });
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

/// Apple's answer about several apps: bundle id, in lower case, newest version and what is new in it.
fn read_store(text: &str, system: &str) -> Vec<(String, String, News)> {
    let Ok(answer) = serde_json::from_str::<serde_json::Value>(text) else { return Vec::new() };
    let read = |app: &serde_json::Value| {
        let get = |key: &str| app.get(key).and_then(|v| v.as_str());
        let too_new = get("minimumOsVersion").is_some_and(|lowest| compare(system, lowest) == Ordering::Less);
        let news = News {
            date: get("currentVersionReleaseDate").and_then(day_in),
            size: get("fileSizeBytes").and_then(|size| size.parse().ok()),
            notes: get("releaseNotes").map(plain).unwrap_or_default(),
        };
        (!too_new).then_some((get("bundleId")?.to_lowercase(), get("version")?.to_owned(), news))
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
    let system = crate::sys::version();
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
    let add = |app: &Candidate, to: String, download: Option<Download>, news: News| {
        let hurdle = download.as_ref().and_then(|_| Hurdle::of(&app.path));
        let download = download.filter(|_| hurdle.is_none());
        let store = matches!(app.source, Source::Store(_));
        let update = Update { path: app.path.clone(), name: app.name.clone(), from: app.version.clone(), to, store, system: false, download, hurdle, news };
        found.lock().unwrap_or_else(PoisonError::into_inner).push(update);
    };
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        if let Some(url) = &store {
            s.spawn(|| {
                let newest = get(url).map(|text| read_store(&text, &system)).unwrap_or_default();
                for app in apps {
                    let Source::Store(id) = &app.source else { continue };
                    let version = newest.iter().find(|(other, ..)| other.eq_ignore_ascii_case(id));
                    if let Some((_, version, news)) = version.filter(|v| compare(&v.1, &app.version) == Ordering::Greater) {
                        add(app, version.clone(), None, news.clone());
                    }
                }
            });
        }
        for _ in 0..own.len().min(12) {
            s.spawn(|| {
                while let Some(app) = own.get(next.fetch_add(1, Relaxed)) {
                    if let Some((to, download, news)) = newer(app, &system, &get) {
                        add(app, to, download, news);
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
fn newer(app: &Candidate, system: &str, get: &impl Fn(&str) -> Option<String>) -> Option<(String, Option<Download>, News)> {
    match &app.source {
        Source::Sparkle(url) => {
            let release = newest_in_feed(&get(url)?, system).filter(|r| compare(&r.build, &app.build) == Ordering::Greater)?;
            let Release { version, build, url, mut news, page } = release;
            // An address that an app has left can still offer an old version with a big number.
            let to = match compare(&version, &app.version) {
                _ if version.is_empty() => Some(build),
                Ordering::Greater => Some(version),
                Ordering::Equal => Some(format!("{version} ({build})")),
                Ordering::Less => None,
            };
            let to = to?;
            if news.notes.is_empty() {
                news.notes = https(&page).and_then(|page| get(&page)).map(|text| plain(&text)).unwrap_or_default();
            }
            Some((to, Download::new(&url, None), news))
        }
        Source::Electron(url) => {
            let text = get(url)?;
            let version = yaml(&text, "version").filter(|v| compare(v, &app.version) == Ordering::Greater)?;
            let (download, size) = electron_file(&text, url).unzip();
            let notes = yaml_block(&text, "releaseNotes").map(|notes| plain(&notes)).unwrap_or_default();
            Some((version.to_owned(), download, News { date: yaml(&text, "releaseDate").and_then(day_in), size: size.flatten(), notes }))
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

    #[cfg(target_os = "macos")]
    fn candidate(name: &str, version: &str, build: &str, source: Source) -> Candidate {
        Candidate { path: format!("/Applications/{name}.app").into(), name: name.into(), version: version.into(), build: build.into(), source }
    }

    #[test]
    fn a_newer_macos_is_known() {
        let entry = |name: &str, version: &str| {
            format!("<dict><key>Display Name</key><string>{name}</string><key>Display Version</key><string>{version}</string></dict>")
        };
        let list = [entry("macOS 27.3.1", "27.3.1"), entry("macOS 27.4", "27.4"), entry("Safari", "99.0")].concat();
        let text = format!("<plist version=\"1.0\"><dict><key>RecommendedUpdates</key><array>{list}</array></dict></plist>");
        let known = plist::Value::from_reader(std::io::Cursor::new(text)).unwrap();
        let update = newer_macos(&known, "27.3").unwrap();
        assert_eq!((update.name.as_str(), update.to.as_str(), update.system, update.can_install()), ("macOS", "27.4", true, false));
        assert_eq!(newer_macos(&known, "27.4"), None);
        assert_eq!(newer_macos(&plist::Value::Boolean(true), "27.3"), None);
    }

    #[test]
    fn the_newest_release_for_this_mac_counts() {
        let release =
            |build: &str, version: &str, url: &str| Some(Release { version: version.into(), build: build.into(), url: url.into(), ..Release::default() });
        let newest = |system: &str| newest_in_feed(FEED, system).map(|r| Release { news: News::default(), ..r });
        assert_eq!(newest("27.0"), release("200", "2.0", "https://x/2.zip"));
        assert_eq!(newest("13.6"), release("100", "1.0", "https://x/1.zip"));
        assert_eq!(newest_in_feed("<html>gone</html>", "27.0"), None);
        assert_eq!(newest_in_feed(FEED.get(..700).unwrap(), "27.0").is_some(), FEED.get(..700).unwrap().contains("</item>"));
    }

    #[test]
    fn a_feed_says_when_how_large_and_what_is_new() {
        let feed = |notes: &str| {
            let head = "<rss><channel><item><title>2.0</title><pubDate>Mon, 28 Dec 2026 10:00:00 +0000</pubDate>";
            format!(r#"{head}{notes}<enclosure url="https://x/2.zip" sparkle:version="2" length="5000"/></item></channel></rss>"#)
        };
        let date = Some(20_815 * 86_400 + 43_200);
        let news = |notes: &str| News { date, size: Some(5000), notes: notes.into() };
        let read = |notes: &str| newest_in_feed(&feed(notes), "27.0").unwrap();
        assert_eq!(read("<description><![CDATA[<ul><li>Faster</li><li>Smaller</li></ul>]]></description>").news, news("• Faster\n• Smaller"));
        assert_eq!(read("<description>&lt;p&gt;Q &amp;amp; A&lt;/p&gt;</description>").news, news("Q & A"));
        let link = "<sparkle:releaseNotesLink>https://x/n.html</sparkle:releaseNotesLink><sparkle:releaseNotesLink xml:lang=\"de\">https://x/de</sparkle:releaseNotesLink>";
        assert_eq!((read(link).page, read(link).news), ("https://x/n.html".into(), news("")));

        let text = "version: 2.0.0\nreleaseNotes: |\n  # New\n\n  - One\nreleaseDate: '2026-12-28T10:00:00.000Z'\n";
        assert_eq!(yaml_block(text, "releaseNotes").map(|t| plain(&t)).as_deref(), Some("New\n\n• One"));
        assert_eq!(yaml(text, "releaseDate").and_then(day_in), date);
        assert_eq!([yaml_block("releaseNotes: 'Short'\n", "releaseNotes").as_deref(), yaml_block(text, "gone").as_deref()], [Some("Short"), None]);
        let store = r#"{"results":[{"bundleId":"A.b","version":"3","currentVersionReleaseDate":"2026-12-28T08:00:00Z","fileSizeBytes":"5000","releaseNotes":"One\nTwo"}]}"#;
        assert_eq!(read_store(store, "27.0"), [("a.b".into(), "3".into(), news("One\nTwo"))]);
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
    fn electron_feeds_name_the_file_for_this_mac() {
        let feed = "version: 2.0.0\nfiles:\n  - url: App-2.0.0-mac.zip\n    sha512: aa==\n    size: 5\n  - url: App 2.0.0-arm64-mac.zip\n    sha512: bb==\n\
                    \x20 - url: App-2.0.0-arm64.dmg\n    sha512: cc==\npath: App-2.0.0-mac.zip\nsha512: aa==\n";
        let found = |text: &str| electron_file(text, "https://x.dev/mac/latest-mac.yml").map(|(d, size)| (d.url, d.sum.unwrap(), size));
        let own = if cfg!(target_arch = "aarch64") {
            ("https://x.dev/mac/App%202.0.0-arm64-mac.zip", "bb==", None)
        } else {
            ("https://x.dev/mac/App-2.0.0-mac.zip", "aa==", Some(5))
        };
        assert_eq!(found(feed), Some((own.0.into(), own.1.into(), own.2)));
        assert_eq!(
            found("files:\n  - url: App-universal.zip\n    sha512: dd==\n    size: 7\n"),
            Some(("https://x.dev/mac/App-universal.zip".into(), "dd==".into(), Some(7)))
        );
        assert_eq!(found("files:\n  - url: App-mac.zip\n    size: 5\n"), None);
        assert_eq!(found("files:\n  - url: App.dmg\n    sha512: ee==\n"), None);
    }

    #[test]
    fn an_app_that_nobody_signed_is_left_to_itself() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("Some.app");
        assert_eq!(Hurdle::of(&app), Some(Hurdle::Locked), "nothing there that could be replaced");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        assert_eq!(Hurdle::of(&app), Some(Hurdle::Nameless));
        assert_eq!(Hurdle::of(Path::new("/System/Applications/Calculator.app")), Some(Hurdle::Locked));
    }

    #[cfg(target_os = "macos")]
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
