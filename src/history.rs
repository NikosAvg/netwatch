//! What connected, and when. Kept for seven days in data/history.json.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const KEEP: u64 = 7 * 24 * 3600;
const GAP: u64 = 15;
const SAVE_EVERY: u64 = 30;
const MAX_SESSIONS: usize = 20_000;

/// One stretch of time during which an app was connected to an address.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Session {
    pub app: String,
    pub ip: String,
    pub who: String,
    pub start: u64,
    pub end: u64,
    pub tracker: bool,
    pub new: bool,
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Log {
    pub sessions: Vec<Session>,
    /// Stretches when netwatch was running. Outside them nothing was recorded.
    pub running: Vec<(u64, u64)>,
}

pub struct History {
    path: Option<PathBuf>,
    pub log: Log,
    saved_at: u64,
}

impl History {
    pub fn load(path: Option<PathBuf>) -> History {
        let mut log = Log::default();
        if let Some(p) = &path {
            if let Ok(text) = std::fs::read_to_string(p) {
                match serde_json::from_str(&text) {
                    Ok(saved) => log = saved,
                    // Keep the unreadable file for inspection instead of overwriting it.
                    Err(e) => {
                        eprintln!("warning: history unreadable ({e}); keeping a .bad copy");
                        let _ = std::fs::rename(p, p.with_extension("bad"));
                    }
                }
            }
        }
        History { path, log, saved_at: 0 }
    }

    /// Records what is connected at time `now` (unix seconds).
    pub fn record(&mut self, now: u64, seen: &[Session]) {
        match self.log.running.last_mut() {
            Some(span) if now.saturating_sub(span.1) <= GAP => span.1 = now,
            _ => self.log.running.push((now, now)),
        }
        for s in seen {
            let open = self.log.sessions.iter_mut().rev().find(|o| {
                o.app == s.app && o.ip == s.ip && now.saturating_sub(o.end) <= GAP
            });
            match open {
                Some(o) => {
                    o.end = now;
                    o.tracker |= s.tracker;
                    o.new |= s.new;
                }
                None => self.log.sessions.push(Session { start: now, end: now, ..s.clone() }),
            }
        }
        let oldest = now.saturating_sub(KEEP);
        self.log.sessions.retain(|s| s.end >= oldest);
        self.log.running.retain(|r| r.1 >= oldest);
        let extra = self.log.sessions.len().saturating_sub(MAX_SESSIONS);
        self.log.sessions.drain(..extra);
        if now.saturating_sub(self.saved_at) >= SAVE_EVERY {
            self.saved_at = now;
            self.save();
        }
    }

    pub fn since(&self, from: u64) -> Log {
        Log {
            sessions: self.log.sessions.iter().filter(|s| s.end >= from).cloned().collect(),
            running: self.log.running.iter().filter(|r| r.1 >= from).copied().collect(),
        }
    }

    /// Writes a temporary file first, so a crash cannot leave half a history.
    fn save(&self) {
        let Some(path) = &self.path else { return };
        let tmp = path.with_extension("tmp");
        let json = serde_json::to_string(&self.log).expect("history serializes");
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&tmp, json).and_then(|_| std::fs::rename(&tmp, path)) {
            eprintln!("warning: could not save history ({e})");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(app: &str) -> Session {
        Session { app: app.into(), ip: "1.1.1.1".into(), who: "x".into(), start: 0, end: 0, tracker: false, new: false }
    }

    #[test]
    fn joins_close_samples_and_splits_after_a_gap() {
        let mut h = History::load(None);
        h.record(1000, &[seen("a")]);
        h.record(1002, &[seen("a")]);
        h.record(2000, &[seen("a")]);
        let spans: Vec<_> = h.log.sessions.iter().map(|s| (s.start, s.end)).collect();
        assert_eq!(spans, [(1000, 1002), (2000, 2000)]);
        assert_eq!(h.log.running, [(1000, 1002), (2000, 2000)]);
        assert_eq!(h.since(1500).sessions.len(), 1);
    }

    #[test]
    fn forgets_after_a_week() {
        let mut h = History::load(None);
        h.record(1000, &[seen("a")]);
        h.record(1000 + KEEP + 1, &[]);
        assert!(h.log.sessions.is_empty());
    }
}
