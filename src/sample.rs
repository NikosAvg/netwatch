//! One look at the machine: what it is connected to and who is on the network.

use crate::demo::DEMO_PLACES;
use crate::alert::alert;
use crate::{conn, deep, history, identify, now, usage, watch, State};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub(crate) struct Link {
    pub(crate) app: String,
    pub(crate) ip: String,
    pub(crate) port: u16,
    pub(crate) count: usize,
    pub(crate) lat: Option<f64>,
    pub(crate) lon: Option<f64>,
    pub(crate) city: Option<String>,
    pub(crate) country: Option<String>,
    pub(crate) owner: Option<String>,
    pub(crate) proto: &'static str,
    pub(crate) host: Option<String>,
    pub(crate) tracker: Option<String>,
    pub(crate) new: bool,
}

#[derive(Serialize, Default)]
pub(crate) struct Snapshot {
    pub(crate) home: [f64; 2],
    pub(crate) mac: bool,
    pub(crate) demo: bool,
    pub(crate) error: Option<String>,
    pub(crate) links: Vec<Link>,
    pub(crate) devices: Vec<watch::Device>,
    pub(crate) lookups: usize,
    pub(crate) identified: BTreeMap<String, identify::Identity>,
}

/// Takes one sample: refreshes what the page shows and adds it to the history.
pub(crate) fn sample(state: &mut State) {
    let snap = snapshot(state);
    let seen: Vec<history::Session> = snap
        .links
        .iter()
        .map(|l| history::Session {
            app: l.app.clone(),
            ip: l.ip.clone(),
            who: l.host.clone().or_else(|| l.owner.clone()).unwrap_or_else(|| l.ip.clone()),
            start: 0,
            end: 0,
            tracker: l.tracker.is_some(),
            new: l.new,
        })
        .collect();
    // A failed reading is not evidence of silence, so it records nothing.
    if snap.error.is_none() {
        state.history.record(now(), &seen);
        let today = usage::day(state.clock_offset);
        state.seen_before.note(today, "app", snap.links.iter().map(|l| l.app.as_str()));
        state.seen_before.note(today, "country", snap.links.iter().filter_map(|l| l.country.as_deref()));
        state.seen_before.note(today, "device", snap.devices.iter().map(|d| d.mac.as_str()));
    }
    if state.settings.notify && !state.demo {
        alert(state, &snap);
    }
    state.latest = snap;
}

fn snapshot(state: &mut State) -> Snapshot {
    let demo = state.demo;
    if !demo && deep::running() {
        let dir = std::path::Path::new(deep::DIR);
        state.lookups.follow(dir.join("dns.txt"));
        state.devices.saved = Some(dir.join("arp.txt"));
    }
    state.lookups.update();
    let (found, error) = match if demo { Ok(conn::demo()) } else { conn::read() } {
        Ok(f) => (f, None),
        Err(e) => (Default::default(), Some(e)),
    };
    let mut links: Vec<Link> = found
        .into_iter()
        .enumerate()
        .map(|(i, (c, count))| {
            let mut p = state.geo.lookup(c.ip);
            if demo {
                let (lat, lon, city, country, owner) = DEMO_PLACES[i % 5];
                (p.lat, p.lon) = (Some(lat), Some(lon));
                p.city = Some(city.into());
                p.country = Some(country.into());
                p.owner = Some(owner.into());
            }
            // The name the app asked for says more than the reverse lookup.
            let asked = state.lookups.get(c.ip).map(str::to_string);
            let reverse = if demo {
                (c.app == "Some Game").then(|| "stats.doubleclick.net".to_string())
            } else {
                state.names.get(c.ip)
            };
            let tracker = [asked.as_deref(), reverse.as_deref()].into_iter().flatten()
                .find_map(|h| {
                    watch::tracker(&state.trackers, Some(h), None)
                        .or_else(|| watch::blocked(&state.blocklist, h))
                        .map(str::to_string)
                })
                .or_else(|| watch::tracker(&state.trackers, None, p.owner.as_deref()).map(str::to_string));
            let host = asked.or(reverse);
            Link {
                app: c.app,
                ip: c.ip.to_string(),
                port: c.port,
                count,
                lat: p.lat,
                lon: p.lon,
                city: p.city,
                country: p.country,
                owner: p.owner,
                proto: c.proto,
                host,
                tracker,
                new: false,
            }
        })
        .collect();
    // "New" means an app reaching a network owner it has never reached before.
    let keys: Vec<String> = links
        .iter()
        .map(|l| format!("{}|{}", l.app, l.owner.as_deref().unwrap_or(&l.ip)))
        .collect();
    for (link, new) in links.iter_mut().zip(state.contacts.observe(&keys)) {
        link.new = new;
    }
    let devices = state.devices.read(demo);
    Snapshot { home: state.home, mac: cfg!(target_os = "macos"), demo, error, links, devices, lookups: state.lookups.len(), identified: state.identified.clone() }
}
