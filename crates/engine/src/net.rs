//! How this Mac is connected, what is connected to it, and how fast the line is. Everything comes from macOS's own
//! tools, which need no permission. Only the speed test sends anything, and it runs only when somebody asks for it.

use crate::machine::{ask, ask_long};
use crate::progress::Progress;
use crate::vitals::disk;
use crate::walk::other_disks;
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How well a Wi-Fi network keeps others out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    Open,
    /// Can be broken within minutes: WEP and the first WPA.
    Weak,
    Good,
    Strong,
}

impl Guard {
    /// From the name macOS gives it, like `WPA2_PSK` or `FT_SAE`.
    fn of(name: &str) -> Option<Self> {
        let name = name.trim().to_uppercase();
        Some(match name.as_str() {
            "" => return None,
            "NONE" | "OPEN" => Self::Open,
            n if n.contains("SAE") || n.contains("WPA3") || n.contains("SUITE_B") => Self::Strong,
            n if n.contains("WPA2") || n.contains("OWE") || n.contains("RSN") => Self::Good,
            n if n.contains("WEP") || n.contains("WPA") => Self::Weak,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Wifi(Option<Guard>),
    Wired,
    /// Through a phone.
    Phone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    pub link: Link,
    pub vpn: bool,
    device: String,
    /// Bytes since the Mac was started, and when they were counted.
    received: u64,
    sent: u64,
    at: Instant,
}

impl Network {
    /// Bytes per second that came in and went out since an earlier look at the same connection.
    pub fn speed(&self, before: &Self) -> Option<(u64, u64)> {
        let seconds = self.at.checked_duration_since(before.at)?.as_secs_f64();
        let rate = |now: u64, then: u64| now.checked_sub(then).map(|bytes| (bytes as f64 / seconds) as u64);
        (self.device == before.device && seconds >= 0.5).then_some(())?;
        rate(self.received, before.received).zip(rate(self.sent, before.sent))
    }

    pub(crate) fn now() -> Option<Self> {
        let lines = ask("/usr/sbin/scutil", &["--nwi"])?.1;
        let (device, vpn) = way(&lines)?;
        let ports = ask("/usr/sbin/networksetup", &["-listallhardwareports"]).unwrap_or_default().1;
        let link = match port(&ports, &device) {
            Some(name) if name.contains("Wi-Fi") => {
                let about = ask("/usr/sbin/ipconfig", &["getsummary", &device]).unwrap_or_default().1;
                Link::Wifi(about.lines().find_map(|l| l.trim().strip_prefix("Security : ")).and_then(Guard::of))
            }
            Some(name) if name.contains("iPhone") || name.contains("Bluetooth") => Link::Phone,
            _ => Link::Wired,
        };
        let (received, sent) = counted(&ask("/usr/sbin/netstat", &["-ibnI", &device])?.1)?;
        Some(Self { link, vpn, device, received, sent, at: Instant::now() })
    }
}

/// The device the way out goes through, and whether a VPN lies over it.
fn way(text: &str) -> Option<(String, bool)> {
    let devices: Vec<&str> = text.lines().filter_map(|l| l.trim().split_once(" : flags")).map(|(name, _)| name.trim()).collect();
    let tunnel = |d: &&str| ["utun", "ppp", "ipsec", "tun", "tap"].iter().any(|t| d.starts_with(t));
    let device = devices.iter().find(|d| !tunnel(d)).or(devices.first())?;
    Some(((*device).to_owned(), devices.iter().any(tunnel)))
}

fn port<'a>(text: &'a str, device: &str) -> Option<&'a str> {
    let mut name = None;
    for line in text.lines() {
        if let Some(port) = line.strip_prefix("Hardware Port: ") {
            name = Some(port);
        } else if line.strip_prefix("Device: ") == Some(device) {
            return name;
        }
    }
    None
}

/// The first line of a device counts all of it. Its address may be missing, so the columns are counted from the end.
fn counted(text: &str) -> Option<(u64, u64)> {
    let columns: Vec<&str> = text.lines().find(|l| l.contains("<Link#"))?.split_whitespace().collect();
    let from_end = |n: usize| columns.get(columns.len().checked_sub(n)?)?.parse().ok();
    Some((from_end(5)?, from_end(2)?))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Headphones,
    Keyboard,
    Mouse,
    Trackpad,
    Other,
}

/// Something connected over Bluetooth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub kind: Kind,
    /// In percent; of two earbuds the emptier one. Not every device says it.
    pub battery: Option<u8>,
}

pub(crate) fn devices() -> Vec<Device> {
    ask("/usr/sbin/system_profiler", &["SPBluetoothDataType", "-json"]).map(|a| read_devices(&a.1)).unwrap_or_default()
}

fn read_devices(text: &str) -> Vec<Device> {
    let all: Value = serde_json::from_str(text).unwrap_or_default();
    let controllers = all.get("SPBluetoothDataType").and_then(Value::as_array).into_iter().flatten();
    let connected = controllers.filter_map(|c| c.get("device_connected")?.as_array()).flatten().filter_map(Value::as_object).flatten();
    let mut found: Vec<Device> = connected
        .map(|(name, about)| {
            let says = |key: &str| about.get(key).and_then(Value::as_str);
            let charge = |key: &str| says(key)?.trim_end_matches('%').trim().parse::<u8>().ok();
            let kind = match says("device_minorType").unwrap_or_default() {
                "Headphones" | "Headset" => Kind::Headphones,
                "Keyboard" => Kind::Keyboard,
                "Mouse" => Kind::Mouse,
                "Trackpad" | "Magic Trackpad" => Kind::Trackpad,
                _ => Kind::Other,
            };
            let sides = ["device_batteryLevelLeft", "device_batteryLevelRight"].into_iter().filter_map(charge).min();
            Device { name: name.clone(), kind, battery: charge("device_batteryLevelMain").or(sides) }
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// A connected disk that can be written to, with its free and whole size. Disk images of apps can't.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    pub name: String,
    pub free: u64,
    pub whole: u64,
}

pub(crate) fn drives() -> Vec<Drive> {
    let look = |path: PathBuf| {
        let (free, whole) = disk(&path)?;
        Some(Drive { name: path.file_name()?.to_string_lossy().into_owned(), free, whole })
    };
    other_disks().into_iter().filter_map(look).collect()
}

/// What a speed test measured: bits per second in both directions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Speed {
    pub down: u64,
    pub up: u64,
    /// How long an answer takes while the line is quiet, in milliseconds.
    pub delay: Option<u64>,
}

/// Runs macOS's own test, which loads files from Apple and sends some there. It takes about 15 seconds.
pub fn test_speed() -> Option<Speed> {
    let (_, text) = ask_long("/usr/bin/networkQuality", &["-c"], Duration::from_secs(60), &Progress::default())?;
    read_speed(&text)
}

fn read_speed(text: &str) -> Option<Speed> {
    let all: Value = serde_json::from_str(text.get(text.find('{')?..=text.rfind('}')?)?).ok()?;
    let number = |key: &str| all.get(key).and_then(Value::as_f64).filter(|n| *n > 0.0).map(|n| n as u64);
    Some(Speed { down: number("dl_throughput")?, up: number("ul_throughput")?, delay: number("base_rtt") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_out_is_found_under_a_vpn() {
        let plain = "Network information\n\nIPv4 network interface information\n     en0 : flags      : 0x5 (IPv4,DNS)\n           address    : 1.2.3.4\n";
        assert_eq!(way(plain), Some(("en0".into(), false)));
        assert_eq!(way("   utun4 : flags : 0x5\n   en7 : flags : 0x5\n"), Some(("en7".into(), true)));
        assert_eq!(way("Network information\n   No IPv4 states found\n"), None);
        let ports = "\nHardware Port: Thunderbolt 1\nDevice: en1\n\nHardware Port: Wi-Fi\nDevice: en0\nEthernet Address: x\n";
        assert_eq!((port(ports, "en0"), port(ports, "en9")), (Some("Wi-Fi"), None));
    }

    #[test]
    fn traffic_is_counted_between_two_looks() {
        let head = "Name Mtu Network Address Ipkts Ierrs Ibytes Opkts Oerrs Obytes Coll\n";
        assert_eq!(counted(&format!("{head}en0 1500 <Link#11> aa:bb 10 0 5000 7 0 300 0\nen0 1500 fe80::1 fe80::1 10 - 1 7 - 1 -\n")), Some((5000, 300)));
        assert_eq!(counted(&format!("{head}utun4 1380 <Link#20> 10 0 5000 7 0 300 0\n")), Some((5000, 300)));
        assert_eq!(counted(head), None);
        let look = |device: &str, received, sent, at| Network { link: Link::Wired, vpn: false, device: device.into(), received, sent, at };
        let start = Instant::now();
        let before = look("en0", 1000, 500, start);
        let later = start + Duration::from_secs(2);
        assert_eq!(look("en0", 5000, 700, later).speed(&before), Some((2000, 100)));
        assert_eq!(look("en1", 5000, 700, later).speed(&before), None);
        assert_eq!(look("en0", 10, 700, later).speed(&before), None);
        assert_eq!(before.speed(&before), None);
    }

    #[test]
    fn networks_are_judged_by_their_lock() {
        let guards = ["FT_SAE", "WPA2_PSK", "WPA_PSK", "WEP", "NONE", "", "news"].map(Guard::of);
        assert_eq!(guards, [Some(Guard::Strong), Some(Guard::Good), Some(Guard::Weak), Some(Guard::Weak), Some(Guard::Open), None, None]);
    }

    #[test]
    fn devices_say_their_charge() {
        let text = r#"{"SPBluetoothDataType": [{"device_connected": [
            {"Mouse": {"device_minorType": "Mouse", "device_batteryLevelMain": "45%"}},
            {"Buds": {"device_minorType": "Headphones", "device_batteryLevelLeft": "80%", "device_batteryLevelRight": "60 %", "device_batteryLevelCase": "10%"}},
            {"Pad": {}}], "device_not_connected": [{"Old": {"device_batteryLevelMain": "5%"}}]}]}"#;
        let own = |name: &str, kind, battery| Device { name: name.into(), kind, battery };
        assert_eq!(read_devices(text), [own("Buds", Kind::Headphones, Some(60)), own("Mouse", Kind::Mouse, Some(45)), own("Pad", Kind::Other, None)]);
        assert!(read_devices("nothing").is_empty());
    }

    #[test]
    fn a_speed_test_is_read() {
        let text = "note\n{\"base_rtt\": 21.4, \"dl_throughput\": 250000000, \"ul_throughput\": 40000000.5}\n";
        assert_eq!(read_speed(text), Some(Speed { down: 250_000_000, up: 40_000_000, delay: Some(21) }));
        assert_eq!(read_speed("{\"error_code\": -1009}"), None);
    }

    /// Only looks.
    #[test]
    fn this_mac_says_how_it_is_connected() {
        if let Some(now) = Network::now() {
            assert!(!now.device.is_empty() && now.speed(&now).is_none());
        }
        assert!(drives().iter().all(|d| d.free <= d.whole));
        devices();
    }
}
