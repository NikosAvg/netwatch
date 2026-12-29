//! The netwatch engine: samples the machine and answers the page's requests.
//! Used by the terminal server (main.rs) and the desktop app (desktop/).

mod conn;
mod deep;
mod doors;
mod dns;
mod dossier;
mod geo;
mod history;
mod identify;
mod news;
mod settings;
mod setup;
mod usage;
mod watch;
#[cfg(windows)]
mod win;

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PAGE: &str = include_str!("../assets/index.html");
const DOTS: &str = include_str!("../assets/dots.json");

#[derive(Serialize)]
struct Link {
    app: String,
    ip: String,
    port: u16,
    count: usize,
    lat: Option<f64>,
    lon: Option<f64>,
    city: Option<String>,
    country: Option<String>,
    owner: Option<String>,
    proto: &'static str,
    host: Option<String>,
    tracker: Option<String>,
    new: bool,
}

#[derive(Serialize, Default)]
struct Snapshot {
    home: [f64; 2],
    mac: bool,
    demo: bool,
    error: Option<String>,
    links: Vec<Link>,
    devices: Vec<watch::Device>,
    lookups: usize,
    identified: BTreeMap<String, identify::Identity>,
}

struct State {
    geo: geo::Geo,
    names: watch::Names,
    contacts: watch::Memory,
    devices: watch::Devices,
    trackers: Vec<String>,
    blocklist: HashSet<String>,
    lookups: dns::Lookups,
    home: [f64; 2],
    demo: bool,
    history: history::History,
    latest: Snapshot,
    settings: settings::Settings,
    downloading: bool,
    download_error: Option<String>,
    deep_starting: bool,
    deep_error: Option<String>,
    data: PathBuf,
    usage: usage::Usage,
    usage_error: Option<String>,
    clock_offset: i64,
    identified: BTreeMap<String, identify::Identity>,
    seen_before: news::Seen,
    doors: Vec<doors::Door>,
    doors_error: Option<String>,
    notified: HashSet<String>,
    notified_at: Option<Instant>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Takes one sample: refreshes what the page shows and adds it to the history.
fn sample(state: &mut State) {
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

/// One notification per new tracker or unknown device, at most every ten seconds.
fn alert(state: &mut State, snap: &Snapshot) {
    if state.notified_at.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
        return;
    }
    let trackers = snap.links.iter().filter_map(|l| {
        let t = l.tracker.as_deref()?;
        Some((format!("t|{}|{t}", l.app), format!("Tracker: {} contacted {t}", l.app)))
    });
    let strangers = snap.devices.iter().filter(|d| d.unknown).map(|d| {
        (format!("d|{}", d.mac), format!("Unknown device on your network: {}", d.ip))
    });
    let Some((key, text)) = trackers.chain(strangers).find(|(k, _)| !state.notified.contains(k)) else {
        return;
    };
    state.notified.insert(key);
    state.notified_at = Some(Instant::now());
    // The text is passed as an argument, never as part of the script.
    std::thread::spawn(move || {
        if cfg!(windows) {
            const BALLOON: &str = "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
                $n = New-Object System.Windows.Forms.NotifyIcon; $n.Icon = [System.Drawing.SystemIcons]::Warning; \
                $n.Visible = $true; $n.ShowBalloonTip(10000, 'NETWATCH', $env:NETWATCH_VALUE, 'Warning'); \
                Start-Sleep -Seconds 10; $n.Dispose()";
            powershell(BALLOON, &text);
            return;
        }
        let _ = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", "on run argv", "-e", "display notification (item 1 of argv) with title \"NETWATCH\" sound name \"Basso\""])
            .args(["-e", "end run", &text])
            .output();
    });
}

#[derive(Serialize)]
struct Dossier {
    app: String,
    path: Option<String>,
    signer: String,
    first: Option<u64>,
    seconds: u64,
    countries: BTreeSet<String>,
    companies: BTreeSet<String>,
    trackers: BTreeSet<String>,
}

fn dossier(state: &Arc<Mutex<State>>, app: String) -> Dossier {
    // Running lsof and codesign takes a moment, so do it without holding the lock.
    let (mut path, mut signer) = dossier::program(&app);
    let state = state.lock().expect("state");
    if state.demo {
        path = Some(format!("/Applications/{app}.app"));
        signer = "Developer ID Application: Example Developer (demo)".into();
    }
    let mut d = Dossier {
        app, path, signer, first: None, seconds: 0,
        countries: BTreeSet::new(), companies: BTreeSet::new(), trackers: BTreeSet::new(),
    };
    for s in state.history.log.sessions.iter().filter(|s| s.app == d.app) {
        d.first = Some(d.first.map_or(s.start, |f| f.min(s.start)));
        d.seconds += s.end - s.start;
        if s.tracker {
            d.trackers.insert(s.who.clone());
        }
        if state.demo {
            let (.., country, owner) = DEMO_PLACES[s.ip.len() % 5];
            d.countries.insert(country.into());
            d.companies.insert(owner.into());
        } else if let Some(place) = s.ip.parse().ok().map(|ip| state.geo.lookup(ip)) {
            d.countries.extend(place.country);
            d.companies.extend(place.owner);
        }
    }
    d
}

/// Invented past sessions, so the demo timeline has something to show.
fn seed_demo(history: &mut history::History) {
    let t = now();
    for (app, ago, length, tracker) in [
        ("Safari", 3000, 900, false), ("Mail", 2400, 120, false), ("Some Game", 1800, 420, true),
        ("Spotify", 3500, 2600, false), ("Google Chrome", 900, 600, false), ("Mail", 600, 100, false),
    ] {
        history.log.sessions.push(history::Session {
            app: app.into(), ip: format!("192.0.2.{}", ago % 250), who: if tracker { "stats.doubleclick.net".into() } else { "example.net".into() },
            start: t - ago, end: t - ago + length, tracker, new: false,
        });
    }
    history.log.running.push((t - 3600, t));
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

/// A command that does not flash a console window when the Windows app runs it.
fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

/// A program that ships with Windows, by full path, so no look-alike is run instead.
fn system32(file: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32").join(file)
}

/// Runs a fixed PowerShell script. Anything variable is handed over in
/// NETWATCH_VALUE, so it is never read as part of the script.
fn powershell(script: &str, value: &str) -> Option<String> {
    let out = command(system32("WindowsPowerShell\\v1.0\\powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("NETWATCH_VALUE", value)
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// "chrome.exe" is shown as "chrome".
#[cfg_attr(not(windows), allow(dead_code))]
fn program_name(file: &str) -> String {
    match file.len().checked_sub(4).filter(|&at| file.get(at..).is_some_and(|e| e.eq_ignore_ascii_case(".exe"))) {
        Some(at) if at > 0 => file[..at].to_string(),
        _ => file.to_string(),
    }
}

/// Used until you set your own: Corfu, where netwatch was made.
const HOME: [f64; 2] = [39.62, 19.92];

/// "lat,lon", or nothing if it is not a place on Earth.
fn parse_home(text: &str) -> Option<[f64; 2]> {
    let (a, b) = text.split_once(',')?;
    let (lat, lon): (f64, f64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some([lat, lon])
}

/// Invented places for demo mode, so it works with no databases.
const DEMO_PLACES: [(f64, f64, &str, &str, &str); 5] = [
    (37.4, -122.1, "Mountain View", "United States", "Example Cloud"),
    (-33.9, 151.2, "Sydney", "Australia", "Example Hosting"),
    (59.3, 18.1, "Stockholm", "Sweden", "Example Media"),
    (35.7, 139.7, "Tokyo", "Japan", "Example Ads"),
    (-23.5, -46.6, "Sao Paulo", "Brazil", "Example Networks"),
];


pub struct Options {
    /// Where history, databases and settings live.
    pub data: PathBuf,
    /// Made-up data; nothing is written.
    pub demo: bool,
    /// Turn on reverse DNS / notifications for this run, whatever the settings say.
    pub dns: bool,
    pub notify: bool,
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

fn read_trackers(data: &std::path::Path) -> Vec<String> {
    // A list in the data folder wins, then one next to the program, then the built-in one.
    let text = std::fs::read_to_string(data.join("trackers.txt"))
        .or_else(|_| std::fs::read_to_string("trackers.txt"))
        .unwrap_or_else(|_| include_str!("../trackers.txt").to_string());
    watch::parse_list(&text)
}

fn read_blocklist(data: &std::path::Path) -> HashSet<String> {
    watch::parse_list(&std::fs::read_to_string(data.join("blocklist.txt")).unwrap_or_default())
        .into_iter()
        .collect()
}

#[derive(Clone)]
pub struct Engine {
    state: Arc<Mutex<State>>,
}

impl Engine {
    /// Loads saved data and starts sampling every two seconds in the background.
    pub fn start(options: Options) -> Engine {
        let Options { data, demo, dns, notify } = options;
        if !demo {
            if let Err(e) = std::fs::create_dir_all(&data) {
                eprintln!("warning: cannot create {} ({e})", data.display());
            }
        }
        // Demo runs never write to disk.
        let saved = |name: &str| (!demo).then(|| data.join(name));
        let mut history = history::History::load(saved("history.json"));
        if demo {
            seed_demo(&mut history);
        }
        let mut settings = settings::Settings::load(saved("settings.json"));
        settings.names |= dns;
        settings.notify |= notify;
        let mut usage = usage::Usage::load(saved("usage.json"));
        let clock_offset = usage::offset();
        if demo {
            usage.seed_demo(usage::day(clock_offset));
        }
        let mut seen_before = news::Seen::load(saved("seen.json"));
        if demo {
            seen_before.seed_demo(usage::day(clock_offset));
        }
        let blocklist = read_blocklist(&data);
        println!("tracker blocklist: {} domains", blocklist.len());
        let mut state = State {
            history,
            latest: Snapshot::default(),
            geo: geo::Geo::open(&data),
            names: watch::Names::new(settings.names && !demo),
            contacts: watch::Memory::load(saved("contacts.json")),
            devices: watch::Devices {
                known: watch::Memory::load(saved("devices.json")),
                reported: false,
                saved: saved("arp.txt"),
                names: watch::Labels::load(saved("devicenames.json")),
            },
            trackers: read_trackers(&data),
            blocklist,
            lookups: dns::Lookups::new(saved("dns.txt")),
            home: std::env::var("NETWATCH_HOME")
                .ok()
                .and_then(|t| parse_home(&t))
                .or(settings.home)
                .unwrap_or(HOME),
            demo,
            settings,
            downloading: false,
            download_error: None,
            deep_starting: false,
            deep_error: None,
            data,
            usage,
            usage_error: (!cfg!(target_os = "macos") && !demo).then(|| "only measured on macOS for now".to_string()),
            clock_offset,
            identified: BTreeMap::new(),
            seen_before,
            doors: if demo { doors::demo() } else { Vec::new() },
            doors_error: None,
            notified: HashSet::new(),
            notified_at: None,
        };
        sample(&mut state);
        let state = Arc::new(Mutex::new(state));
        let sampler = Arc::clone(&state);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(2));
            sample(&mut sampler.lock().expect("state"));
        });
        if !demo {
            let watcher = Arc::clone(&state);
            std::thread::spawn(move || loop {
                let found = doors::read();
                let mut state = watcher.lock().expect("state");
                if cfg!(windows) {
                    state.clock_offset = usage::offset();
                }
                match found {
                    Ok(d) => (state.doors, state.doors_error) = (d, None),
                    Err(e) => state.doors_error = Some(e),
                }
                drop(state);
                std::thread::sleep(Duration::from_secs(10));
            });
        }
        // nettop takes a moment, so it has its own thread and reads without the lock.
        if cfg!(target_os = "macos") && !demo {
            let counter = Arc::clone(&state);
            std::thread::spawn(move || loop {
                let readings = usage::read();
                // Asked each time, so summer time and travel are followed.
                let offset = usage::offset();
                let mut state = counter.lock().expect("state");
                state.clock_offset = offset;
                match readings {
                    Ok(r) => {
                        state.usage.record(usage::day(offset), &r);
                        state.usage_error = None;
                    }
                    Err(e) => state.usage_error = Some(e),
                }
                drop(state);
                std::thread::sleep(Duration::from_secs(5));
            });
        }
        Engine { state }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("state")
    }

    /// Answers one request from the page. The caller decides who may ask.
    pub fn handle(&self, post: bool, url: &str, body: &str) -> Response {
        match (post, url) {
            (false, "/") => reply(200, "text/html; charset=utf-8", PAGE),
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
            (true, "/api/dossier") => json(&dossier(&self.state, body.to_string())),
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

    /// Starts looking at one device from the current list.
    fn identify(&self, mac: &str) -> bool {
        let mut state = self.lock();
        let demo = state.demo;
        let Some(device) = state.devices.read(demo).into_iter().find(|d| d.mac == mac) else {
            return false;
        };
        if state.identified.get(mac).is_some_and(|i| i.busy) {
            return true;
        }
        if demo {
            state.identified.insert(device.mac.clone(), identify::demo(&device.mac));
            state.latest.identified = state.identified.clone();
            return true;
        }
        state.identified.insert(device.mac.clone(), identify::Identity { busy: true, ..Default::default() });
        state.latest.identified = state.identified.clone();
        let data = state.data.clone();
        let engine = self.clone();
        std::thread::spawn(move || {
            let found = identify::identify(&device.ip, &device.mac, &data);
            engine.lock().identified.insert(device.mac, found);
        });
        true
    }

    /// Turns the administrator helper on or off.
    fn deep(&self, on: bool) {
        let data = {
            let mut state = self.lock();
            if state.demo || state.deep_starting {
                return;
            }
            state.deep_error = None;
            if !on {
                deep::stop(&state.data);
                return;
            }
            if deep::running() {
                return;
            }
            state.deep_starting = true;
            state.data.clone()
        };
        let engine = self.clone();
        std::thread::spawn(move || {
            // The lock is not held while the password box is open.
            let result = deep::start(&data);
            let mut state = engine.lock();
            state.deep_starting = false;
            state.deep_error = result.err();
        });
    }

    /// Fetches the location databases and the tracker list without blocking.
    fn download(&self) {
        let data = {
            let mut state = self.lock();
            if state.demo || state.downloading {
                return;
            }
            state.downloading = true;
            state.download_error = None;
            state.data.clone()
        };
        let engine = self.clone();
        std::thread::spawn(move || {
            let result = setup::download_all(&data);
            let (geo, blocklist) = (geo::Geo::open(&data), read_blocklist(&data));
            let mut state = engine.lock();
            state.geo = geo;
            state.blocklist = blocklist;
            state.downloading = false;
            state.download_error = result.err();
        });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_the_exe_ending() {
        assert_eq!(program_name("chrome.exe"), "chrome");
        assert_eq!(program_name("Code.EXE"), "Code");
        assert_eq!(program_name("System"), "System");
        assert_eq!(program_name(".exe"), ".exe");
        assert_eq!(program_name("Ελληνικά"), "Ελληνικά");
    }

    #[test]
    fn home_falls_back_on_bad_input() {
        assert_eq!(parse_home("40.6, 22.9"), Some([40.6, 22.9]));
        assert_eq!(parse_home("200,0"), None);
        assert_eq!(parse_home("here"), None);
    }

    #[test]
    fn demo_engine_answers_without_writing() {
        let data = std::env::temp_dir().join(format!("netwatch-demo-{}", std::process::id()));
        let engine = Engine::start(Options { data: data.clone(), demo: true, dns: false, notify: false });
        assert_eq!(engine.handle(false, "/api/links", "").status, 200);
        assert_eq!(engine.handle(false, "/api/history?h=1", "").status, 200);
        assert_eq!(engine.handle(false, "/api/usage?d=7", "").status, 200);
        assert_eq!(engine.handle(false, "/api/doors", "").status, 200);
        assert_eq!(engine.handle(false, "/api/news", "").status, 200);
        assert_eq!(engine.handle(true, "/api/identify", "de:ad:be:ef:00:01").status, 200);
        assert_eq!(engine.handle(true, "/api/identify", "nobody").status, 404);
        assert_eq!(engine.handle(true, "/api/settings", "bogus").status, 400);
        assert_eq!(engine.handle(false, "/api/trust", "").status, 404);
        assert!(!data.exists());
    }
}
