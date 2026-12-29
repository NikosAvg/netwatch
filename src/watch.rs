//! What deserves an alarm: listed trackers, first-time contacts, unknown devices.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::net::IpAddr;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NEW_FOR: Duration = Duration::from_secs(300);

/// Returns the watchlist entry that matches the host name (as a domain
/// suffix) or appears in the network owner's name.
pub fn tracker<'a>(list: &'a [String], host: Option<&str>, owner: Option<&str>) -> Option<&'a str> {
    let host = host.map(str::to_lowercase);
    let owner = owner.map(str::to_lowercase);
    list.iter()
        .find(|entry| match entry.strip_prefix("owner:") {
            Some(name) => owner.as_deref().is_some_and(|o| o.contains(name)),
            None => host.as_deref().is_some_and(|h| {
                h == entry.as_str() || h.ends_with(&format!(".{entry}"))
            }),
        })
        .map(String::as_str)
}

/// The first of the host name or its parent domains that is on the blocklist.
pub fn blocked<'a>(list: &HashSet<String>, host: &'a str) -> Option<&'a str> {
    let mut name = host;
    loop {
        if list.contains(name) {
            return Some(name);
        }
        name = name.split_once('.')?.1;
    }
}

pub fn parse_list(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim().to_lowercase())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Reverse DNS in a background thread, so a slow answer never stalls the page.
/// Off unless asked for: it sends each address to your DNS server.
pub struct Names {
    ask: Option<Sender<IpAddr>>,
    known: Arc<Mutex<HashMap<IpAddr, Option<String>>>>,
}

impl Names {
    pub fn new(enabled: bool) -> Names {
        let known = Arc::new(Mutex::new(HashMap::new()));
        let ask = enabled.then(|| {
            let (tx, rx) = channel::<IpAddr>();
            let store = Arc::clone(&known);
            std::thread::spawn(move || {
                for ip in rx {
                    let name = dns_lookup::lookup_addr(&ip).ok().filter(|n| *n != ip.to_string());
                    store.lock().expect("name cache").insert(ip, name);
                }
            });
            tx
        });
        Names { ask, known }
    }

    pub fn get(&self, ip: IpAddr) -> Option<String> {
        let mut known = self.known.lock().expect("name cache");
        if let Some(name) = known.get(&ip) {
            return name.clone();
        }
        if let Some(ask) = &self.ask {
            known.insert(ip, None);
            let _ = ask.send(ip);
        }
        None
    }
}

/// Everything seen before, saved between runs. The first run only learns.
pub struct Memory {
    path: Option<PathBuf>,
    items: BTreeSet<String>,
    fresh: BTreeMap<String, Instant>,
    learning: bool,
}

impl Memory {
    pub fn load(path: Option<PathBuf>) -> Memory {
        let saved = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
        let items: Option<BTreeSet<String>> = saved.and_then(|t| serde_json::from_str(&t).ok());
        Memory {
            learning: items.is_none(),
            items: items.unwrap_or_default(),
            fresh: BTreeMap::new(),
            path,
        }
    }

    /// Call once per refresh with everything visible now. Returns, for each
    /// key, whether it appeared for the first time in the last five minutes.
    pub fn observe(&mut self, keys: &[String]) -> Vec<bool> {
        let mut changed = false;
        for key in keys {
            if self.items.insert(key.clone()) {
                changed = true;
                if !self.learning {
                    self.fresh.insert(key.clone(), Instant::now());
                }
            }
        }
        if !keys.is_empty() {
            self.learning = false;
        }
        if changed {
            self.save();
        }
        self.fresh.retain(|_, t| t.elapsed() < NEW_FOR);
        keys.iter().map(|k| self.fresh.contains_key(k)).collect()
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        let json = serde_json::to_string_pretty(&self.items).expect("strings serialize");
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(path, json) {
            eprintln!("warning: could not save {} ({e})", path.display());
        }
    }
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Device {
    pub ip: String,
    pub mac: String,
    pub unknown: bool,
    pub name: Option<String>,
}

/// The address and hardware address on one line of `arp`.
/// macOS: `? (192.168.1.1) at a4:91:b1:0:1:2 on en0`
/// Windows: `  192.168.1.1    a4-91-b1-00-01-02    dynamic`
fn arp_line(line: &str) -> Option<(&str, &str, char)> {
    if let Some((_, rest)) = line.split_once('(') {
        let ip = rest.split_once(')')?.0;
        let raw = line.split_once(" at ")?.1.split_whitespace().next()?;
        return Some((ip, raw, ':'));
    }
    let mut words = line.split_whitespace();
    let (ip, raw) = (words.next()?, words.next()?);
    ip.parse::<std::net::Ipv4Addr>().ok()?;
    Some((ip, raw, '-'))
}

/// Parses `arp -an` (macOS drops leading zeros) or Windows `arp -a`.
pub fn parse_arp(output: &str) -> Vec<(String, String)> {
    let mut seen = BTreeSet::new();
    output
        .lines()
        .filter_map(|line| {
            let (ip, raw, separator) = arp_line(line)?;
            let bytes: Vec<u8> = raw
                .split(separator)
                .map(|b| u8::from_str_radix(b, 16))
                .collect::<Result<_, _>>()
                .ok()?;
            // Skip broadcast and multicast entries: they are not devices.
            if bytes.len() != 6 || bytes[0] & 1 == 1 {
                return None;
            }
            let mac = bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":");
            seen.insert(mac.clone()).then(|| (ip.to_string(), mac))
        })
        .collect()
}

/// Devices this computer has recently talked to on the local network. Nothing is scanned.
pub struct Devices {
    pub known: Memory,
    pub reported: bool,
    /// Output of `arp -an` saved by run.sh, used when macOS gives us nothing.
    pub saved: Option<PathBuf>,
    pub names: Labels,
}

/// Names you give your own devices, kept by hardware address.
pub struct Labels {
    path: Option<PathBuf>,
    pub items: BTreeMap<String, String>,
}

impl Labels {
    pub fn load(path: Option<PathBuf>) -> Labels {
        let items = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Labels { path, items }
    }

    /// An empty name removes the label.
    pub fn set(&mut self, mac: &str, name: &str) {
        let name: String = name.chars().filter(|c| !c.is_control()).take(32).collect();
        match name.trim() {
            "" => self.items.remove(mac),
            n => self.items.insert(mac.to_string(), n.to_string()),
        };
        let Some(path) = &self.path else { return };
        let json = serde_json::to_string_pretty(&self.items).expect("strings serialize");
        if let Err(e) = std::fs::write(path, json) {
            eprintln!("warning: could not save {} ({e})", path.display());
        }
    }
}

/// Reads the saved list, ignoring one left over from an earlier run.
fn read_saved(path: &std::path::Path) -> Vec<(String, String)> {
    let age = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    if age.is_none_or(|a| a > Duration::from_secs(60)) {
        return Vec::new();
    }
    std::fs::read_to_string(path).map(|t| parse_arp(&t)).unwrap_or_default()
}

/// macOS asks for Local Network permission only when a program reaches for the
/// local network. One empty datagram to the discard port does that.
fn ask_for_local_network() {
    if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if socket.set_broadcast(true).is_ok() && socket.connect("255.255.255.255:9").is_ok() {
            let _ = socket.send(&[]);
        }
    }
}

/// Runs `arp` and says once, in the terminal, what came back.
fn arp(report: bool) -> Vec<(String, String)> {
    let mut arp = if cfg!(windows) {
        let mut c = crate::sys::command(crate::sys::system32("arp.exe"));
        c.arg("-a");
        c
    } else {
        let mut c = Command::new("/usr/sbin/arp");
        c.arg("-an");
        c
    };
    match arp.output() {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let found = parse_arp(&text);
            if report {
                eprintln!(
                    "device check: arp gave {} lines, {} devices ({}) {}",
                    text.lines().count(),
                    found.len(),
                    out.status,
                    String::from_utf8_lossy(&out.stderr).trim()
                );
            }
            found
        }
        Err(e) => {
            if report {
                eprintln!("device check: could not run arp: {e}");
            }
            Vec::new()
        }
    }
}

impl Devices {
    pub fn read(&mut self, demo: bool) -> Vec<Device> {
        let found = if demo {
            for (mac, name) in [("a4:91:b1:00:01:02", "Router"), ("02:00:00:00:00:14", "Living room TV"), ("02:00:00:00:00:23", "Printer")] {
                self.names.items.entry(mac.into()).or_insert_with(|| name.into());
            }
            parse_arp("? (192.168.1.1) at a4:91:b1:0:1:2 on en0\n? (192.168.1.66) at de:ad:be:ef:0:1 on en0\n\
                       ? (192.168.1.20) at 2:0:0:0:0:14 on en0\n? (192.168.1.35) at 2:0:0:0:0:23 on en0\n")
        } else {
            let report = !std::mem::replace(&mut self.reported, true);
            let mut found = arp(report);
            if found.is_empty() {
                if report && cfg!(target_os = "macos") {
                    ask_for_local_network();
                }
                found = self.saved.as_deref().map(read_saved).unwrap_or_default();
            }
            found
        };
        // The first list ever seen is trusted; later arrivals stay unknown until trusted.
        if self.known.learning && !found.is_empty() {
            let macs: Vec<String> = found.iter().map(|d| d.1.clone()).collect();
            self.known.observe(&macs);
        }
        found
            .into_iter()
            .enumerate()
            .map(|(i, (ip, mac))| {
                let unknown = if demo { i == 1 } else { !self.known.items.contains(&mac) };
                let name = self.names.items.get(&mac).cloned();
                Device { ip, mac, unknown, name }
            })
            .collect()
    }

    pub fn trust(&mut self, mac: &str) {
        self.known.observe(&[mac.to_string()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_domains_not_lookalikes() {
        let list = parse_list("# c\ndoubleclick.net\nowner:criteo # ads\n");
        assert!(tracker(&list, Some("ad.DoubleClick.net"), None).is_some());
        assert!(tracker(&list, Some("notdoubleclick.net"), None).is_none());
        assert!(tracker(&list, None, Some("Criteo SA")).is_some());
    }

    #[test]
    fn first_run_learns_then_flags_new() {
        let mut m = Memory::load(None);
        assert_eq!(m.observe(&["a".into()]), [false]);
        assert_eq!(m.observe(&["a".into(), "b".into()]), [false, true]);
    }

    #[test]
    fn reads_a_fresh_saved_list() {
        let path = std::env::temp_dir().join(format!("netwatch-arp-{}", std::process::id()));
        std::fs::write(&path, "? (192.168.1.1) at a4:91:b1:0:1:2 on en0\n").unwrap();
        assert_eq!(read_saved(&path).len(), 1);
        std::fs::remove_file(&path).unwrap();
        assert!(read_saved(&path).is_empty());
    }

    #[test]
    fn blocklist_matches_subdomains_only() {
        let list = HashSet::from(["tracker.example".to_string()]);
        assert_eq!(blocked(&list, "a.b.tracker.example"), Some("tracker.example"));
        assert_eq!(blocked(&list, "nottracker.example"), None);
        assert_eq!(blocked(&list, "example"), None);
    }

    #[test]
    fn labels_are_cleaned_and_removable() {
        let mut names = Labels::load(None);
        names.set("aa", "  Tele\nvision ");
        assert_eq!(names.items["aa"], "Television");
        names.set("aa", "");
        assert!(names.items.is_empty());
    }

    #[test]
    fn reads_windows_arp_table() {
        let text = "\r\nInterface: 192.168.1.5 --- 0xb\r\n  Internet Address      Physical Address      Type\r\n  \
                    192.168.1.1           a4-91-b1-00-01-02     dynamic\r\n  \
                    192.168.1.255         ff-ff-ff-ff-ff-ff     static\r\n  \
                    224.0.0.22            01-00-5e-00-00-16     static\r\n";
        assert_eq!(parse_arp(text), [("192.168.1.1".into(), "a4:91:b1:00:01:02".into())]);
    }

    #[test]
    fn reads_arp_table() {
        let text = "? (192.168.1.1) at a4:91:b1:0:1:2 on en0 ifscope [ethernet]\n\
                    ? (192.168.1.9) at (incomplete) on en0\n\
                    ? (224.0.0.251) at 1:0:5e:0:0:fb on en0\n\
                    ? (192.168.1.255) at ff:ff:ff:ff:ff:ff on en0\n";
        assert_eq!(parse_arp(text), [("192.168.1.1".into(), "a4:91:b1:00:01:02".into())]);
    }
}
