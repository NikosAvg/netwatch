//! What showed up for the first time today or yesterday.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    /// The day Netwatch started keeping this. What it saw then is not news.
    since: u64,
    /// "kind|value" to the day it was first seen (days since 1970).
    first: BTreeMap<String, u64>,
}

#[derive(Serialize, Debug, PartialEq, Default)]
pub struct Day {
    pub apps: Vec<String>,
    pub countries: Vec<String>,
    pub devices: Vec<String>,
}

#[derive(Serialize, Debug)]
pub struct News {
    /// Only the first day so far, so nothing can be called new yet.
    pub learning: bool,
    pub today: Day,
    pub yesterday: Day,
}

pub struct Seen {
    path: Option<PathBuf>,
    saved: Saved,
}

impl Seen {
    pub fn load(path: Option<PathBuf>) -> Seen {
        let saved = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Seen { path, saved }
    }

    /// `kind` is "app", "country" or "device".
    pub fn note<'a>(&mut self, today: u64, kind: &str, values: impl IntoIterator<Item = &'a str>) {
        let mut changed = false;
        for value in values {
            if self.saved.since == 0 {
                self.saved.since = today;
            }
            self.saved.first.entry(format!("{kind}|{value}")).or_insert_with(|| {
                changed = true;
                today
            });
        }
        if changed {
            self.save();
        }
    }

    pub fn news(&self, today: u64) -> News {
        let on = |day: u64| {
            let mut found = Day::default();
            if day <= self.saved.since {
                return found;
            }
            for (key, _) in self.saved.first.iter().filter(|(_, d)| **d == day) {
                match key.split_once('|') {
                    Some(("app", v)) => found.apps.push(v.to_string()),
                    Some(("country", v)) => found.countries.push(v.to_string()),
                    Some(("device", v)) => found.devices.push(v.to_string()),
                    _ => {}
                }
            }
            found
        };
        News { learning: today <= self.saved.since || self.saved.since == 0, today: on(today), yesterday: on(today.saturating_sub(1)) }
    }

    /// Made-up news for demo mode.
    pub fn seed_demo(&mut self, today: u64) {
        self.note(today.saturating_sub(5), "app", ["Safari", "Google Chrome", "Mail"]);
        self.note(today.saturating_sub(5), "country", ["Australia", "Sweden", "United States"]);
        self.note(today.saturating_sub(5), "device", ["a4:91:b1:00:01:02", "02:00:00:00:00:14", "02:00:00:00:00:23"]);
        self.note(today.saturating_sub(1), "app", ["Spotify"]);
        self.note(today.saturating_sub(1), "country", ["Brazil"]);
        self.note(today, "app", ["Some Game"]);
        self.note(today, "country", ["Japan"]);
        self.note(today, "device", ["de:ad:be:ef:00:01"]);
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        let json = serde_json::to_string(&self.saved).expect("strings serialize");
        if let Err(e) = std::fs::write(path, json) {
            eprintln!("warning: could not save {} ({e})", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_day_is_not_news() {
        let mut seen = Seen::load(None);
        assert!(seen.news(100).learning);
        seen.note(100, "app", ["Safari"]);
        assert!(seen.news(100).learning);
        assert_eq!(seen.news(100).today, Day::default());
        seen.note(101, "app", ["Safari", "Mail"]);
        seen.note(101, "country", ["Japan"]);
        let news = seen.news(101);
        assert!(!news.learning);
        assert_eq!((news.today.apps, news.today.countries), (vec!["Mail".to_string()], vec!["Japan".to_string()]));
        assert_eq!(news.yesterday, Day::default());
        assert_eq!(seen.news(102).yesterday.apps, ["Mail"]);
    }
}
