//! Choices made in the app, kept in settings.json.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    /// System notifications for new trackers and unknown devices.
    pub notify: bool,
    /// Reverse DNS lookups.
    pub names: bool,
    /// Where the globe's arcs start: latitude, longitude.
    pub home: Option<[f64; 2]>,
    #[serde(skip)]
    path: Option<PathBuf>,
}

impl Settings {
    pub fn load(path: Option<PathBuf>) -> Settings {
        let mut settings: Settings = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        settings.path = path;
        settings
    }

    pub fn save(&self) {
        let Some(path) = &self.path else { return };
        let json = serde_json::to_string_pretty(self).expect("settings serialize");
        if let Err(e) = std::fs::write(path, json) {
            eprintln!("warning: could not save {} ({e})", path.display());
        }
    }
}
