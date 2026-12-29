//! Open doors: programs on this computer waiting for incoming connections.

use serde::Serialize;
use std::collections::BTreeMap;
use std::net::SocketAddr;
#[cfg(not(windows))]
use std::{net::TcpStream, process::Command, time::Duration};

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Door {
    pub app: String,
    pub port: u16,
    /// Listening beyond this computer, so others on the network may get in.
    pub network: bool,
}

#[cfg_attr(windows, allow(dead_code))]
/// Parses `lsof -nP -iTCP -sTCP:LISTEN -F cPn`. One door per app and port,
/// the ones reachable from the network first.
pub fn parse(output: &str) -> Vec<Door> {
    let mut app = String::new();
    let mut found: BTreeMap<(String, u16), bool> = BTreeMap::new();
    for line in output.lines() {
        let Some(tag) = line.chars().next() else { continue };
        let value = &line[tag.len_utf8()..];
        match tag {
            'c' => app = value.replace("\\x20", " "),
            'n' => {
                let Some((address, port)) = value.rsplit_once(':') else { continue };
                let Ok(port) = port.parse() else { continue };
                // "*" is every interface; otherwise only loopback stays on this computer.
                let local = address != "*"
                    && value.parse::<SocketAddr>().is_ok_and(|a| a.ip().to_canonical().is_loopback());
                *found.entry((app.clone(), port)).or_default() |= !local;
            }
            _ => {}
        }
    }
    sorted(found)
}

/// Whether a socket waiting on this address can be reached by others.
#[cfg_attr(not(windows), allow(dead_code))]
fn from_network(address: std::net::IpAddr) -> bool {
    !address.to_canonical().is_loopback()
}

#[cfg(windows)]
pub fn read() -> Result<Vec<Door>, String> {
    let mut found: BTreeMap<(String, u16), bool> = BTreeMap::new();
    for s in crate::win::sockets()?.into_iter().filter(|s| s.listening) {
        *found.entry((s.app, s.local.port())).or_default() |= from_network(s.local.ip());
    }
    Ok(sorted(found))
}

fn sorted(found: BTreeMap<(String, u16), bool>) -> Vec<Door> {
    let mut doors: Vec<Door> =
        found.into_iter().map(|((app, port), network)| Door { app, port, network }).collect();
    doors.sort_by_key(|d| !d.network);
    doors
}

/// Sharing services macOS runs as administrator, which lsof does not show us.
#[cfg_attr(windows, allow(dead_code))]
const SHARING: [(u16, &str); 3] =
    [(22, "Remote Login"), (445, "File Sharing"), (5900, "Screen Sharing")];

/// Adds the sharing services that answer and are not listed already.
#[cfg_attr(windows, allow(dead_code))]
fn add_sharing(doors: &mut Vec<Door>, answers: impl Fn(u16) -> bool) {
    for (port, name) in SHARING {
        if !doors.iter().any(|d| d.port == port) && answers(port) {
            doors.insert(0, Door { app: name.to_string(), port, network: true });
        }
    }
}

#[cfg(not(windows))]
pub fn read() -> Result<Vec<Door>, String> {
    let out = Command::new("lsof")
        .args(["-nP", "-iTCP", "-sTCP:LISTEN", "+c", "0", "-F", "cPn"])
        .output()
        .map_err(|e| format!("could not run lsof: {e}"))?;
    let mut doors = parse(&String::from_utf8_lossy(&out.stdout));
    add_sharing(&mut doors, |port| {
        TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(200)).is_ok()
    });
    Ok(doors)
}

/// Made-up doors for demo mode.
pub fn demo() -> Vec<Door> {
    [("File Sharing", 445, true), ("Some Game", 27036, true), ("Spotify", 57621, true), ("Code Helper", 3000, false)]
        .map(|(app, port, network)| Door { app: app.into(), port, network })
        .to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_local_doors_from_network_ones() {
        let found = parse(
            "p1\ncmine\nf3\nPTCP\nn127.0.0.1:3000\nf4\nPTCP\nn[::1]:3000\n\
             p2\ncControl\\x20Center\nf5\nPTCP\nn*:7000\nf6\nPTCP\nn*:7000\n\
             p3\ncboth\nf3\nPTCP\nn127.0.0.1:80\nf4\nPTCP\nn192.168.1.5:80\n",
        );
        let brief: Vec<_> = found.iter().map(|d| (d.app.as_str(), d.port, d.network)).collect();
        assert_eq!(brief, [("Control Center", 7000, true), ("both", 80, true), ("mine", 3000, false)]);
    }

    #[test]
    fn adds_sharing_services_that_answer_once() {
        let mut doors = vec![Door { app: "sshd".into(), port: 22, network: true }];
        add_sharing(&mut doors, |port| port != 5900);
        let names: Vec<_> = doors.iter().map(|d| d.app.as_str()).collect();
        assert_eq!(names, ["File Sharing", "sshd"]);
    }
}
