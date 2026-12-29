//! This machine's connections: TCP and connected UDP from `lsof`, TCP only on Windows.

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
#[cfg(not(windows))]
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Conn {
    pub app: String,
    pub ip: IpAddr,
    pub port: u16,
    pub proto: &'static str,
}

#[cfg_attr(windows, allow(dead_code))]
#[derive(Default)]
struct Socket {
    proto: Option<&'static str>,
    remote: Option<SocketAddr>,
    state: Option<String>,
}

impl Socket {
    #[cfg_attr(windows, allow(dead_code))]
    fn flush(&mut self, app: &str, found: &mut BTreeMap<Conn, usize>) {
        let s = std::mem::take(self);
        let (Some(proto), Some(addr)) = (s.proto, s.remote) else { return };
        if proto == "TCP" && s.state.as_deref() != Some("ESTABLISHED") {
            return;
        }
        let ip = addr.ip().to_canonical();
        if is_public(ip) {
            let conn = Conn { app: app.to_string(), ip, port: addr.port(), proto };
            *found.entry(conn).or_insert(0) += 1;
        }
    }
}

#[cfg_attr(windows, allow(dead_code))]
/// Parses `lsof -F cPTn` output, keeping connections to public addresses.
/// Returns each distinct connection with the number of sockets it has.
pub fn parse(output: &str) -> BTreeMap<Conn, usize> {
    let mut app = String::new();
    let mut socket = Socket::default();
    let mut found = BTreeMap::new();
    for line in output.lines() {
        let Some(tag) = line.chars().next() else { continue };
        let value = &line[tag.len_utf8()..];
        match tag {
            'p' | 'f' => socket.flush(&app, &mut found),
            // lsof writes spaces in names as \x20
            'c' => app = value.replace("\\x20", " "),
            'P' => socket.proto = match value {
                "TCP" => Some("TCP"),
                "UDP" => Some("UDP"),
                _ => None,
            },
            'n' => socket.remote = value.split_once("->").and_then(|(_, r)| r.parse().ok()),
            'T' => {
                if let Some(state) = value.strip_prefix("ST=") {
                    socket.state = Some(state.to_string());
                }
            }
            _ => {}
        }
    }
    socket.flush(&app, &mut found);
    found
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, ..] = v.octets();
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_multicast()
                || v.is_broadcast()
                || v.is_unspecified()
                || (a == 100 && (64..128).contains(&b)))
        }
        IpAddr::V6(v) => {
            let first = v.segments()[0];
            !(v.is_loopback()
                || v.is_multicast()
                || v.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80)
        }
    }
}

#[cfg(windows)]
pub fn read() -> Result<BTreeMap<Conn, usize>, String> {
    let mut found = BTreeMap::new();
    for s in crate::win::sockets()?.into_iter().filter(|s| s.established) {
        let ip = s.remote.ip().to_canonical();
        if is_public(ip) {
            *found.entry(Conn { app: s.app, ip, port: s.remote.port(), proto: "TCP" }).or_insert(0) += 1;
        }
    }
    Ok(found)
}

#[cfg(not(windows))]
pub fn read() -> Result<BTreeMap<Conn, usize>, String> {
    let out = Command::new("lsof")
        .args(["-nP", "-i", "+c", "0", "-F", "cPTn"])
        .output()
        .map_err(|e| format!("could not run lsof: {e}"))?;
    // lsof exits with 1 when it finds nothing, so only the text matters.
    Ok(parse(&String::from_utf8_lossy(&out.stdout)))
}

/// Made-up connections, to see the globe without real traffic.
pub fn demo() -> BTreeMap<Conn, usize> {
    let mut found = BTreeMap::new();
    for (app, ip, port, proto, n) in [
        ("Safari", "8.8.8.8", 443, "TCP", 2),
        ("Mail", "1.1.1.1", 993, "TCP", 1),
        ("Spotify", "9.9.9.9", 4070, "TCP", 1),
        ("Google Chrome", "8.8.4.4", 443, "UDP", 4),
        ("Some Game", "208.67.222.222", 443, "TCP", 1),
    ] {
        let ip = ip.parse().expect("literal address");
        found.insert(Conn { app: app.into(), ip, port, proto }, n);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tcp_and_connected_udp() {
        let text = "p1\ncGoogle\\x20Chrome\n\
            f3\nPTCP\nn192.168.1.5:50000->142.250.1.1:443\nTST=ESTABLISHED\nTQR=0\n\
            f4\nPTCP\nn192.168.1.5:50001->142.250.1.1:443\nTST=ESTABLISHED\n\
            f5\nPTCP\nn192.168.1.5:50002->142.250.1.2:443\nTST=CLOSE_WAIT\n\
            f6\nPUDP\nn[2a02::5]:1->[2606:4700::1111]:443\n\
            f7\nPUDP\nn*:5353\n\
            f8\nPUDP\nn10.0.0.1:1->[::ffff:192.168.1.1]:53\n\
            p2\ncother\nf3\nPTCP\nn127.0.0.1:1->127.0.0.1:2\nTST=ESTABLISHED\n";
        let found = parse(text);
        assert_eq!(found.len(), 2);
        let tcp = found.keys().find(|c| c.proto == "TCP").unwrap();
        assert_eq!((tcp.app.as_str(), found[tcp]), ("Google Chrome", 2));
        assert!(found.keys().any(|c| c.proto == "UDP" && c.ip.is_ipv6()));
    }
}
