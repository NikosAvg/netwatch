//! A best guess at what a device on your network is. Runs only when asked.

use serde::Serialize;
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

/// Ports that say something about what kind of device is listening.
const PORTS: [(u16, &str); 12] = [
    (22, "remote login"),
    (53, "name lookups"),
    (80, "web page"),
    (443, "secure web page"),
    (445, "file sharing"),
    (554, "video stream"),
    (631, "printing"),
    (7000, "AirPlay"),
    (8008, "casting"),
    (8009, "casting"),
    (9100, "printing"),
    (62078, "iPhone sync"),
];

#[derive(Serialize, Debug, Clone, Default)]
pub struct Identity {
    /// Still looking.
    pub busy: bool,
    pub guess: String,
    pub name: Option<String>,
    pub maker: Option<String>,
    /// A made-up hardware address, which hides the maker.
    pub private: bool,
    pub services: Vec<String>,
    /// Whether the list of makers has been downloaded.
    pub maker_list: bool,
}

/// Phones and laptops often use a random address: it has this bit set.
pub fn is_private_address(mac: &str) -> bool {
    mac.get(..2).and_then(|b| u8::from_str_radix(b, 16).ok()).is_some_and(|b| b & 2 != 0)
}

/// Finds the maker of an address in the IEEE list (`oui.csv`).
pub fn maker(list: &str, mac: &str) -> Option<String> {
    let prefix: String = mac.chars().filter(|c| *c != ':').take(6).collect::<String>().to_uppercase();
    list.lines().find_map(|line| {
        let mut fields = line.splitn(3, ',');
        let (_, assigned, rest) = (fields.next()?, fields.next()?, fields.next()?);
        if assigned != prefix {
            return None;
        }
        // Names with a comma in them are quoted.
        let name = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next()?,
            None => rest.split(',').next()?,
        };
        Some(name.trim().to_string()).filter(|n| !n.is_empty())
    })
}

pub fn guess(ip: &str, name: Option<&str>, maker: Option<&str>, private: bool, ports: &[u16]) -> String {
    let open = |p: u16| ports.contains(&p);
    let said = format!("{} {}", name.unwrap_or(""), maker.unwrap_or("")).to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| said.contains(w));
    let text = if ip.ends_with(".1") && (open(53) || open(80) || open(443)) {
        "your router"
    } else if open(9100) || open(631) || has(&["printer", "epson", "brother", "canon"]) {
        "a printer"
    } else if has(&["iphone"]) {
        "an iPhone"
    } else if has(&["ipad"]) {
        "an iPad"
    } else if open(62078) {
        "an iPhone or iPad"
    } else if has(&["macbook", "imac", "mac-mini", "macmini"]) {
        "a Mac"
    } else if has(&["android", "galaxy", "pixel", "redmi"]) {
        "an Android phone or tablet"
    } else if open(8008) || open(8009) {
        "a Chromecast, smart TV or smart speaker"
    } else if open(554) || has(&["hikvision", "dahua", "camera"]) {
        "a camera"
    } else if open(7000) {
        "an Apple TV, Mac or AirPlay speaker"
    } else if has(&["espressif", "tuya", "shelly", "sonoff"]) {
        "a smart plug, bulb or other home gadget"
    } else if has(&["raspberry"]) {
        "a Raspberry Pi"
    } else if open(445) {
        "a computer or storage box"
    } else if open(22) {
        "a computer running Linux or similar"
    } else if private {
        "probably a phone, tablet or laptop"
    } else {
        return match maker {
            Some(m) => format!("something made by {m}"),
            None => "not enough to tell".to_string(),
        };
    };
    format!("probably {}", text.trim_start_matches("probably "))
}

/// Asks the device for its name and tries a few doors on it. Takes a few seconds.
pub fn identify(ip: &str, mac: &str, data: &Path) -> Identity {
    let private = is_private_address(mac);
    let list = std::fs::read_to_string(data.join("oui.csv")).ok();
    let maker = list.as_deref().filter(|_| !private).and_then(|l| maker(l, mac));
    let mut name = None;
    let mut ports = Vec::new();
    if let Ok(address) = ip.parse::<IpAddr>() {
        name = dns_lookup::lookup_addr(&address).ok().filter(|n| n != ip);
        let tries: Vec<_> = PORTS
            .iter()
            .map(|&(port, _)| {
                std::thread::spawn(move || {
                    let to = SocketAddr::new(address, port);
                    TcpStream::connect_timeout(&to, Duration::from_millis(600)).ok().map(|_| port)
                })
            })
            .collect();
        ports = tries.into_iter().filter_map(|t| t.join().ok().flatten()).collect();
    }
    let mut services: Vec<String> = PORTS.iter().filter(|p| ports.contains(&p.0)).map(|p| p.1.to_string()).collect();
    services.dedup();
    Identity {
        busy: false,
        guess: guess(ip, name.as_deref(), maker.as_deref(), private, &ports),
        name,
        maker,
        private,
        services,
        maker_list: list.is_some(),
    }
}

/// A made-up answer for demo mode.
pub fn demo(mac: &str) -> Identity {
    Identity {
        busy: false,
        guess: "probably a smart plug, bulb or other home gadget".into(),
        name: Some("esp-4f2a.local".into()),
        maker: (!is_private_address(mac)).then(|| "Espressif Inc.".into()),
        private: is_private_address(mac),
        services: vec!["web page".into()],
        maker_list: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_makers() {
        let list = "Registry,Assignment,Organization Name,Organization Address\n\
                    MA-L,A491B1,Example Co.,Somewhere\nMA-L,001122,\"Acme, Inc.\",\"1 Road, Town\"\n";
        assert_eq!(maker(list, "a4:91:b1:00:01:02").as_deref(), Some("Example Co."));
        assert_eq!(maker(list, "00:11:22:33:44:55").as_deref(), Some("Acme, Inc."));
        assert_eq!(maker(list, "ff:ff:ff:00:00:00"), None);
    }

    #[test]
    fn guesses_from_what_it_sees() {
        assert!(is_private_address("de:ad:be:ef:00:01"));
        assert!(!is_private_address("a4:91:b1:00:01:02"));
        assert_eq!(guess("192.168.1.1", None, None, false, &[53, 80]), "probably your router");
        assert_eq!(guess("192.168.1.9", None, None, false, &[9100]), "probably a printer");
        assert_eq!(guess("192.168.1.9", Some("Nikos-iPhone.local"), None, true, &[]), "probably an iPhone");
        assert_eq!(guess("192.168.1.9", None, None, true, &[]), "probably a phone, tablet or laptop");
        assert_eq!(guess("192.168.1.9", None, Some("Acme"), false, &[]), "something made by Acme");
        assert_eq!(guess("192.168.1.9", None, None, false, &[]), "not enough to tell");
    }
}
