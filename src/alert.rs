//! Notifications for trackers and unknown devices.

use crate::sample::Snapshot;
use crate::{sys, State};
use std::time::{Duration, Instant};

/// One notification per new tracker or unknown device, at most every ten seconds.
pub(crate) fn alert(state: &mut State, snap: &Snapshot) {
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
            sys::powershell(BALLOON, &text);
            return;
        }
        let _ = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", "on run argv", "-e", "display notification (item 1 of argv) with title \"NETWATCH\" sound name \"Basso\""])
            .args(["-e", "end run", &text])
            .output();
    });
}
