//! What is known about one app: its program file, who signed it, and where it has been.

use std::process::Command;

fn output(program: &str, args: &[&str]) -> Option<(String, String)> {
    let out = Command::new(program).args(args).output().ok()?;
    Some((
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

/// The process id of the first process with this name in `lsof -F pc` output.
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

/// Path and signer of a running app. Looks only; nothing is changed.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_process() {
        assert_eq!(find_pid("p12\ncMail\np40\ncGoogle\\x20Chrome\nf3\n", "Google Chrome").as_deref(), Some("40"));
        assert_eq!(find_pid("p12\ncMail\n", "Safari"), None);
    }

    #[test]
    fn reads_signers() {
        assert_eq!(signer("Executable=/x\nAuthority=Software Signing\nAuthority=Apple Root CA\n"), "Apple");
        assert_eq!(signer("/x: code object is not signed at all\n"), "NOT SIGNED");
        assert_eq!(signer("Signature=adhoc\n"), "ad-hoc (no developer identity)");
    }
}
