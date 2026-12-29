//! Made-up data for demo mode, so it works with no databases.

use crate::{history, now};

/// Invented places for demo mode, so it works with no databases.
pub(crate) const DEMO_PLACES: [(f64, f64, &str, &str, &str); 5] = [
    (37.4, -122.1, "Mountain View", "United States", "Example Cloud"),
    (-33.9, 151.2, "Sydney", "Australia", "Example Hosting"),
    (59.3, 18.1, "Stockholm", "Sweden", "Example Media"),
    (35.7, 139.7, "Tokyo", "Japan", "Example Ads"),
    (-23.5, -46.6, "Sao Paulo", "Brazil", "Example Networks"),
];

/// Invented past sessions, so the demo timeline has something to show.
pub(crate) fn seed_history(history: &mut history::History) {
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
