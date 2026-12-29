//! How much data each app has sent and received, from macOS `nettop`.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const KEEP_DAYS: u64 = 7;

/// One process's counters: bytes received and sent over the connections it has open.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub pid: u32,
    pub app: String,
    pub received: u64,
    pub sent: u64,
}

/// Parses `nettop -P -L 1 -x -J bytes_in,bytes_out`: rows of `name.pid,in,out,`.
/// nettop shortens long names, so full ones are taken from `names` when known.
pub fn parse(output: &str, names: &HashMap<u32, String>) -> Vec<Reading> {
    output
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(',').collect();
            let at = fields.iter().position(|f| {
                f.rsplit_once('.').is_some_and(|(name, pid)| !name.is_empty() && pid.parse::<u32>().is_ok())
            })?;
            let (short, pid) = fields[at].rsplit_once('.')?;
            let pid = pid.parse().ok()?;
            let received = fields.get(at + 1)?.trim().parse().ok()?;
            let sent = fields.get(at + 2)?.trim().parse().ok()?;
            let app = names.get(&pid).cloned().unwrap_or_else(|| short.to_string());
            Some(Reading { pid, app, received, sent })
        })
        .collect()
}

/// Full program names by process id, from `ps -axo pid=,comm=`.
pub fn parse_names(output: &str) -> HashMap<u32, String> {
    output
        .lines()
        .filter_map(|line| {
            let (pid, path) = line.trim().split_once(' ')?;
            let name = path.trim().rsplit('/').next()?;
            Some((pid.parse().ok()?, name.to_string()))
        })
        .collect()
}

pub fn read() -> Result<Vec<Reading>, String> {
    let run = |program: &str, args: &[&str]| {
        Command::new(program)
            .args(args)
            .output()
            .map_err(|e| format!("could not run {program}: {e}"))
            .and_then(|out| {
                if out.status.success() {
                    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
                } else {
                    Err(format!("{program} failed ({})", out.status))
                }
            })
    };
    // "external" leaves out traffic that never leaves this computer.
    let counters = run("/usr/bin/nettop", &["-P", "-L", "1", "-x", "-t", "external", "-J", "bytes_in,bytes_out"])?;
    let names = parse_names(&run("/bin/ps", &["-axo", "pid=,comm="])?);
    Ok(parse(&counters, &names))
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bytes {
    pub received: u64,
    pub sent: u64,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Total {
    pub app: String,
    pub received: u64,
    pub sent: u64,
}

pub struct Usage {
    path: Option<PathBuf>,
    /// Day (days since 1970) to app to bytes.
    days: BTreeMap<u64, BTreeMap<String, Bytes>>,
    /// The counters at the previous reading.
    last: Option<HashMap<(u32, String), Bytes>>,
}

/// Days since 1970 by this computer's clock, given its offset from UTC.
pub fn day(offset: i64) -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    now.saturating_add_signed(offset) / 86400
}

/// Seconds east of UTC, from two clocks given as (weekday 0-6, seconds since midnight).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn offset_between(utc: (u16, i64), local: (u16, i64)) -> i64 {
    let days = match (local.0 + 7 - utc.0) % 7 {
        1 => 1,
        6 => -1,
        _ => 0,
    };
    let seconds: i64 = days * 86400 + local.1 - utc.1;
    // Time zones are whole quarter hours; the two clocks may be a moment apart.
    (seconds as f64 / 900.0).round() as i64 * 900
}

#[cfg(windows)]
pub fn offset() -> i64 {
    crate::win::utc_offset()
}

/// Seconds east of UTC, from `date +%z` such as "+0200".
#[cfg(not(windows))]
pub fn offset() -> i64 {
    let text = Command::new("date").arg("+%z").output().map(|o| o.stdout).unwrap_or_default();
    parse_offset(String::from_utf8_lossy(&text).trim()).unwrap_or(0)
}

#[cfg_attr(windows, allow(dead_code))]
fn parse_offset(text: &str) -> Option<i64> {
    let sign = match text.get(..1)? {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    let hours: i64 = text.get(1..3)?.parse().ok()?;
    let minutes: i64 = text.get(3..5)?.parse().ok()?;
    Some(sign * (hours * 3600 + minutes * 60))
}

impl Usage {
    pub fn load(path: Option<PathBuf>) -> Usage {
        let days = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Usage { path, days, last: None }
    }

    /// Adds what moved since the previous reading to `today`. The first reading
    /// only sets the starting point: what it counts happened before we looked.
    pub fn record(&mut self, today: u64, readings: &[Reading]) {
        let mut now = HashMap::new();
        let mut changed = false;
        for r in readings {
            let key = (r.pid, r.app.clone());
            let total = Bytes { received: r.received, sent: r.sent };
            if let Some(last) = &self.last {
                let before = last.get(&key).copied().unwrap_or_default();
                // A counter drops when a connection closes; better to miss than to count twice.
                let received = total.received.saturating_sub(before.received);
                let sent = total.sent.saturating_sub(before.sent);
                if received + sent > 0 {
                    let sum = self.days.entry(today).or_default().entry(r.app.clone()).or_default();
                    sum.received += received;
                    sum.sent += sent;
                    changed = true;
                }
            }
            now.insert(key, total);
        }
        if !readings.is_empty() {
            self.last = Some(now);
        }
        self.days.retain(|d, _| d + KEEP_DAYS > today);
        if changed {
            self.save();
        }
    }

    /// Totals per app over the last `days` days, biggest first.
    pub fn totals(&self, today: u64, days: u64) -> Vec<Total> {
        let mut sums: BTreeMap<&str, Bytes> = BTreeMap::new();
        for (_, apps) in self.days.iter().filter(|(d, _)| *d + days > today) {
            for (app, b) in apps {
                let sum = sums.entry(app).or_default();
                sum.received += b.received;
                sum.sent += b.sent;
            }
        }
        let mut totals: Vec<Total> = sums
            .into_iter()
            .map(|(app, b)| Total { app: app.to_string(), received: b.received, sent: b.sent })
            .collect();
        totals.sort_by_key(|t| std::cmp::Reverse(t.received + t.sent));
        totals
    }

    /// Made-up totals for demo mode.
    pub fn seed_demo(&mut self, today: u64) {
        let apps = self.days.entry(today).or_default();
        for (app, received, sent) in [
            ("Google Chrome", 812_000_000, 41_000_000),
            ("Spotify", 236_000_000, 3_100_000),
            ("Some Game", 18_000_000, 96_000_000),
            ("Safari", 42_000_000, 2_400_000),
            ("Mail", 6_300_000, 900_000),
        ] {
            apps.insert(app.to_string(), Bytes { received, sent });
        }
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        let json = serde_json::to_string(&self.days).expect("numbers serialize");
        if let Err(e) = std::fs::write(path, json) {
            eprintln!("warning: could not save {} ({e})", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_offset_across_midnight() {
        assert_eq!(offset_between((2, 3600), (2, 10800)), 7200);
        assert_eq!(offset_between((6, 86000), (0, 6800)), 7200);
        assert_eq!(offset_between((0, 100), (6, 68501)), -18000);
    }

    fn reading(pid: u32, app: &str, received: u64, sent: u64) -> Reading {
        Reading { pid, app: app.into(), received, sent }
    }

    #[test]
    fn reads_nettop_rows_and_uses_full_names() {
        let names = parse_names("  42 /Applications/Google Chrome.app/Contents/MacOS/Google Chrome Helper\n");
        let found = parse(",bytes_in,bytes_out,\nGoogle Chrome H.42,100,20,\ncom.apple.WebKi.7,5,6,\njunk\n", &names);
        assert_eq!(found, vec![reading(42, "Google Chrome Helper", 100, 20), reading(7, "com.apple.WebKi", 5, 6)]);
    }

    #[test]
    fn counts_only_what_moved_while_watching() {
        let mut u = Usage::load(None);
        u.record(100, &[reading(1, "a", 1000, 100)]);
        assert!(u.totals(100, 1).is_empty());
        u.record(100, &[reading(1, "a", 1500, 100), reading(2, "b", 30, 40)]);
        // A closed connection lowers the counter: nothing is added for it.
        u.record(100, &[reading(1, "a", 200, 100), reading(2, "b", 30, 40)]);
        u.record(101, &[reading(1, "a", 250, 110)]);
        let week = u.totals(101, 7);
        assert_eq!((week[0].app.as_str(), week[0].received, week[0].sent), ("a", 550, 10));
        assert_eq!(u.totals(101, 1).len(), 1);
        u.record(108, &[reading(1, "a", 250, 110)]);
        assert!(u.totals(108, 7).is_empty());
    }

    #[test]
    fn reads_the_clock_offset() {
        assert_eq!(parse_offset("+0200"), Some(7200));
        assert_eq!(parse_offset("-0330"), Some(-12600));
        assert_eq!(parse_offset("UTC"), None);
    }
}
