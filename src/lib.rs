//! The netwatch engine: samples the machine and answers the page's requests.
//! Used by the terminal server (main.rs) and the desktop app (desktop/).

mod alert;
mod api;
mod conn;
mod deep;
mod demo;
mod dns;
mod doors;
mod dossier;
mod geo;
mod history;
mod identify;
mod jobs;
mod news;
mod sample;
mod settings;
mod setup;
mod sys;
mod usage;
mod watch;
#[cfg(windows)]
mod win;

pub use api::Response;

use sample::{sample, Snapshot};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

/// Used until you set your own: Corfu, where netwatch was made.
const HOME: [f64; 2] = [39.62, 19.92];

/// "lat,lon", or nothing if it is not a place on Earth.
fn parse_home(text: &str) -> Option<[f64; 2]> {
    let (a, b) = text.split_once(',')?;
    let (lat, lon): (f64, f64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some([lat, lon])
}

pub struct Options {
    /// Where history, databases and settings live.
    pub data: PathBuf,
    /// Made-up data; nothing is written.
    pub demo: bool,
    /// Turn on reverse DNS / notifications for this run, whatever the settings say.
    pub dns: bool,
    pub notify: bool,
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
            demo::seed_history(&mut history);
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
