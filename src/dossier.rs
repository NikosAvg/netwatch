//! What is known about one app: its program file, who signed it, and where it has been.

use crate::demo::DEMO_PLACES;
use crate::State;
use serde::Serialize;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

#[cfg(not(windows))]
use std::process::Command;

#[cfg(not(windows))]
fn output(program: &str, args: &[&str]) -> Option<(String, String)> {
    let out = Command::new(program).args(args).output().ok()?;
    Some((
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

/// The process id of the first process with this name in `lsof -F pc` output.
#[cfg_attr(windows, allow(dead_code))]
fn find_pid(lsof: &str, app: &str) -> Option<String> {
    let mut pid = None;
    for line in lsof.lines() {
        if let Some(p) = line.strip_prefix('p') {
            pid = Some(p.to_string());
        } else if line.strip_prefix('c').is_some_and(|c| c.replace("\\x20", " ") == app) {
            return pid;
        }
    }
    None
}

/// Reads the signer from `codesign -dv --verbose=2`, which reports on stderr.
#[cfg_attr(windows, allow(dead_code))]
fn signer(report: &str) -> String {
    if report.contains("not signed at all") {
        return "NOT SIGNED".into();
    }
    if let Some(name) = report.lines().find_map(|l| l.strip_prefix("Authority=")) {
        return if name == "Software Signing" { "Apple".into() } else { name.into() };
    }
    if report.contains("Signature=adhoc") {
        return "ad-hoc (no developer identity)".into();
    }
    "unknown".into()
}

/// Reads our PowerShell answer: the certificate subject, or "status:..." if it is not valid.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_signer(answer: &str) -> String {
    if let Some(status) = answer.strip_prefix("status:") {
        return match status {
            "NotSigned" => "NOT SIGNED".into(),
            other => format!("signature not valid ({other})"),
        };
    }
    let Some((_, name)) = answer.split_once("CN=") else { return "unknown".into() };
    // A name with a comma in it is quoted.
    let name = match name.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next(),
        None => name.split(',').next(),
    };
    name.unwrap_or("unknown").to_string()
}

#[cfg(windows)]
pub fn program(app: &str) -> (Option<String>, String) {
    const SIGNATURE: &str = "$s = Get-AuthenticodeSignature -LiteralPath $env:NETWATCH_VALUE; \
        if ($s.Status -eq 'Valid') { $s.SignerCertificate.Subject } else { 'status:' + $s.Status }";
    match crate::win::program_path(app).map(|p| p.display().to_string()) {
        Some(path) => {
            let signer = crate::sys::powershell(SIGNATURE, &path).map(|a| windows_signer(&a));
            (Some(path), signer.unwrap_or_else(|| "unknown".into()))
        }
        None => (None, "unknown (not running, or path not visible)".into()),
    }
}

/// Path and signer of a running app. Looks only; nothing is changed.
#[cfg(not(windows))]
pub fn program(app: &str) -> (Option<String>, String) {
    let path = output("lsof", &["-nP", "-i", "+c", "0", "-F", "pc"])
        .and_then(|(out, _)| find_pid(&out, app))
        .and_then(|pid| output("/bin/ps", &["-o", "comm=", "-p", &pid]))
        .map(|(out, _)| out.trim().to_string())
        .filter(|p| p.starts_with('/'));
    let signed = match &path {
        Some(p) => output("/usr/bin/codesign", &["-dv", "--verbose=2", p])
            .map(|(_, report)| signer(&report))
            .unwrap_or_else(|| "unknown".into()),
        None => "unknown (not running, or path not visible)".into(),
    };
    (path, signed)
}

#[derive(Serialize)]
pub(crate) struct Dossier {
    app: String,
    path: Option<String>,
    signer: String,
    first: Option<u64>,
    seconds: u64,
    countries: BTreeSet<String>,
    companies: BTreeSet<String>,
    trackers: BTreeSet<String>,
}

pub(crate) fn collect(state: &Arc<Mutex<State>>, app: String) -> Dossier {
    // Running lsof and codesign takes a moment, so do it without holding the lock.
    let (mut path, mut signer) = program(&app);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_process() {
        assert_eq!(find_pid("p12\ncMail\np40\ncGoogle\\x20Chrome\nf3\n", "Google Chrome").as_deref(), Some("40"));
        assert_eq!(find_pid("p12\ncMail\n", "Safari"), None);
    }

    #[test]
    fn reads_windows_signers() {
        assert_eq!(windows_signer("CN=Microsoft Corporation, O=Microsoft Corporation, C=US"), "Microsoft Corporation");
        assert_eq!(windows_signer("CN=\"Acme, Inc.\", O=Acme"), "Acme, Inc.");
        assert_eq!(windows_signer("status:NotSigned"), "NOT SIGNED");
        assert_eq!(windows_signer("status:HashMismatch"), "signature not valid (HashMismatch)");
    }

    #[test]
    fn reads_signers() {
        assert_eq!(signer("Executable=/x\nAuthority=Software Signing\nAuthority=Apple Root CA\n"), "Apple");
        assert_eq!(signer("/x: code object is not signed at all\n"), "NOT SIGNED");
        assert_eq!(signer("Signature=adhoc\n"), "ad-hoc (no developer identity)");
    }
}
