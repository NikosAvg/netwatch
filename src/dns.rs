//! Names your apps looked up, read from the tcpdump text that dns-watch.sh saves.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::net::IpAddr;
use std::path::PathBuf;

const MAX_FILE: u64 = 5_000_000;

pub struct Lookups {
    path: Option<PathBuf>,
    offset: u64,
    names: HashMap<IpAddr, String>,
}

/// A DNS reply line: `... 10.0.0.1.53 > ...: 4660 q: A? asked. 2/0/0 asked. A 1.2.3.4, ...`
fn parse_reply(line: &str) -> Option<(String, Vec<IpAddr>)> {
    let (head, reply) = line.split_once(" q: ")?;
    if !head.contains(".53 > ") {
        return None;
    }
    let mut words = reply.split_whitespace().skip_while(|w| !w.ends_with('?')).skip(1);
    let asked = words.next()?.trim_end_matches('.').to_lowercase();
    let mut ips = Vec::new();
    while let Some(word) = words.next() {
        if word == "A" || word == "AAAA" {
            if let Some(ip) = words.next().and_then(|w| w.trim_end_matches(',').parse().ok()) {
                ips.push(ip);
            }
        }
    }
    (!asked.is_empty()).then_some((asked, ips))
}

impl Lookups {
    pub fn new(path: Option<PathBuf>) -> Lookups {
        Lookups { path, offset: 0, names: HashMap::new() }
    }

    /// Reads from another file from now on, keeping the names already learned.
    pub fn follow(&mut self, path: PathBuf) {
        if self.path.as_ref() != Some(&path) {
            self.path = Some(path);
            self.offset = 0;
        }
    }

    /// Reads whatever was added since the last call.
    pub fn update(&mut self) {
        let Some(path) = &self.path else { return };
        let Ok(mut file) = std::fs::File::open(path) else {
            self.offset = 0;
            return;
        };
        let length = file.metadata().map(|m| m.len()).unwrap_or(0);
        if length < self.offset {
            self.offset = 0;
        }
        let mut added = Vec::new();
        if file.seek(SeekFrom::Start(self.offset)).is_err() || file.read_to_end(&mut added).is_err() {
            return;
        }
        // Keep a half-written last line for next time.
        let Some(end) = added.iter().rposition(|&b| b == b'\n') else { return };
        self.offset += end as u64 + 1;
        for line in String::from_utf8_lossy(&added[..end]).lines() {
            if let Some((name, ips)) = parse_reply(line) {
                if self.names.len() > 20_000 {
                    self.names.clear();
                }
                for ip in ips {
                    self.names.insert(ip, name.clone());
                }
            }
        }
        // tcpdump appends, so emptying the file is safe and keeps little on disk.
        if self.offset > MAX_FILE && std::fs::File::create(path).is_ok() {
            self.offset = 0;
        }
    }

    pub fn get(&self, ip: IpAddr) -> Option<&str> {
        self.names.get(&ip).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPLY: &str = "    192.168.1.1.53 > 192.168.1.235.51234: [no cksum] 4660 q: A? Ads.example.com. 3/0/0 ads.example.com. CNAME edge.cdn.net., edge.cdn.net. A 93.184.216.34, edge.cdn.net. AAAA 2606:2800:220:1:248:1893:25c8:1946 (127)";
    const QUERY: &str = "    192.168.1.235.51234 > 192.168.1.1.53: [no cksum] 4660+ A? ads.example.com. (33)";

    #[test]
    fn reads_replies_only() {
        let (name, ips) = parse_reply(REPLY).unwrap();
        assert_eq!(name, "ads.example.com");
        assert_eq!(ips.len(), 2);
        assert!(parse_reply(QUERY).is_none());
    }

    #[test]
    fn follows_a_growing_file() {
        let path = std::env::temp_dir().join(format!("netwatch-dns-{}", std::process::id()));
        let ip: IpAddr = "93.184.216.34".parse().unwrap();
        let mut lookups = Lookups::new(Some(path.clone()));
        std::fs::write(&path, &REPLY[..60]).unwrap();
        lookups.update();
        assert_eq!(lookups.get(ip), None);
        std::fs::write(&path, format!("{REPLY}\n")).unwrap();
        lookups.update();
        assert_eq!(lookups.get(ip), Some("ads.example.com"));
        std::fs::remove_file(path).unwrap();
    }
}
