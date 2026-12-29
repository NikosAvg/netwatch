//! Answers the page's requests.

use crate::demo::DEMO_PLACES;
use crate::{deep, dossier, now, parse_home, usage, watch, Engine};
use serde::Serialize;
use std::collections::BTreeMap;

const DOTS: &str = include_str!("../assets/dots.json");

/// The page is kept in parts and put together when asked for.
fn page() -> String {
    let script = concat!(
        include_str!("../assets/ui/globe.js"),
        include_str!("../assets/ui/panel.js"),
        include_str!("../assets/ui/history.js"),
        include_str!("../assets/ui/alerts.js"),
        include_str!("../assets/ui/setup.js"),
    );
    include_str!("../assets/index.html")
        .replacen("/*style*/\n", include_str!("../assets/ui/style.css"), 1)
        .replacen("/*script*/\n", script, 1)
}

pub struct Response {
    pub status: u16,
    pub kind: &'static str,
    pub body: Vec<u8>,
}

fn reply(status: u16, kind: &'static str, body: impl Into<Vec<u8>>) -> Response {
    Response { status, kind, body: body.into() }
}

fn json(value: &impl Serialize) -> Response {
    reply(200, "application/json", serde_json::to_vec(value).expect("serializable"))
}

impl Engine {
    /// Answers one request from the page. The caller decides who may ask.
    pub fn handle(&self, post: bool, url: &str, body: &str) -> Response {
        match (post, url) {
            (false, "/") => reply(200, "text/html; charset=utf-8", page()),
            (false, "/dots.json") => reply(200, "application/json", DOTS),
            (false, "/api/links") => json(&self.lock().latest),
            (false, "/api/setup") => {
                let state = self.lock();
                json(&serde_json::json!({
                    "databases": state.geo.loaded(), "blocklist": state.blocklist.len(),
                    "downloading": state.downloading, "error": state.download_error,
                    "notify": state.settings.notify, "names": state.settings.names,
                    "demo": state.demo, "data": state.data, "home": state.home,
                    "deep": deep::running(), "deep_starting": state.deep_starting,
                    "deep_error": state.deep_error, "mac": cfg!(target_os = "macos"),
                }))
            }
            (false, u) if u.starts_with("/api/history?h=") => {
                self.history(u["/api/history?h=".len()..].parse().unwrap_or(1))
            }
            (false, u) if u.starts_with("/api/usage?d=") => {
                let days = u["/api/usage?d=".len()..].parse().unwrap_or(1u64).clamp(1, 7);
                let state = self.lock();
                let apps = state.usage.totals(usage::day(state.clock_offset), days);
                json(&serde_json::json!({ "apps": apps, "error": state.usage_error }))
            }
            (false, "/api/doors") => {
                let state = self.lock();
                json(&serde_json::json!({ "doors": state.doors, "error": state.doors_error }))
            }
            (false, "/api/news") => {
                let state = self.lock();
                json(&state.seen_before.news(usage::day(state.clock_offset)))
            }
            (true, "/api/trust") => {
                let mut state = self.lock();
                let demo = state.demo;
                if state.devices.read(demo).iter().any(|d| d.mac == body) {
                    state.devices.trust(body);
                    reply(200, "text/plain", "ok")
                } else {
                    reply(404, "text/plain", "no such device")
                }
            }
            (true, "/api/name") => {
                let mut state = self.lock();
                let demo = state.demo;
                match body.split_once('\n') {
                    Some((mac, name)) if state.devices.read(demo).iter().any(|d| d.mac == mac) => {
                        state.devices.names.set(mac, name);
                        reply(200, "text/plain", "ok")
                    }
                    _ => reply(404, "text/plain", "no such device"),
                }
            }
            (true, "/api/identify") => {
                if self.identify(body) {
                    reply(200, "text/plain", "ok")
                } else {
                    reply(404, "text/plain", "no such device")
                }
            }
            (true, "/api/dossier") => json(&dossier::collect(&self.state, body.to_string())),
            (true, "/api/settings") => {
                let mut state = self.lock();
                match body {
                    "notify=1" => state.settings.notify = true,
                    "notify=0" => state.settings.notify = false,
                    "names=1" => state.settings.names = true,
                    "names=0" => state.settings.names = false,
                    _ => match body.strip_prefix("home=").and_then(parse_home) {
                        Some(home) => {
                            state.settings.home = Some(home);
                            state.home = home;
                            state.latest.home = home;
                        }
                        None => return reply(400, "text/plain", "unknown setting"),
                    },
                }
                state.settings.save();
                state.names = watch::Names::new(state.settings.names && !state.demo);
                reply(200, "text/plain", "ok")
            }
            (true, "/api/deep") => {
                self.deep(body == "1");
                reply(200, "text/plain", "ok")
            }
            (true, "/api/download") => {
                self.download();
                reply(200, "text/plain", "ok")
            }
            _ => reply(404, "text/plain", "not found"),
        }
    }

    fn history(&self, hours: u64) -> Response {
        let to = now();
        let from = to - hours.clamp(1, 168) * 3600;
        let state = self.lock();
        let log = state.history.since(from);
        // Where each past address is, so the globe can replay it.
        let places: BTreeMap<&str, serde_json::Value> = log
            .sessions
            .iter()
            .filter_map(|s| Some((s.ip.as_str(), s.ip.parse().ok()?)))
            .collect::<BTreeMap<_, std::net::IpAddr>>()
            .into_iter()
            .map(|(text, ip)| {
                let mut p = state.geo.lookup(ip);
                if state.demo {
                    let spot = DEMO_PLACES[text.len() % 5];
                    (p.lat, p.lon) = (Some(spot.0), Some(spot.1));
                    (p.city, p.country, p.owner) =
                        (Some(spot.2.into()), Some(spot.3.into()), Some(spot.4.into()));
                }
                (text, serde_json::json!({
                    "lat": p.lat, "lon": p.lon, "city": p.city,
                    "country": p.country, "owner": p.owner
                }))
            })
            .collect();
        json(&serde_json::json!({
            "from": from, "to": to, "sessions": log.sessions, "running": log.running,
            "places": places
        }))
    }
}
