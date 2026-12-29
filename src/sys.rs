//! Running other programs.

use std::path::PathBuf;

/// A command that does not flash a console window when the Windows app runs it.
pub(crate) fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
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
pub(crate) fn system32(file: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32").join(file)
}

/// Runs a fixed PowerShell script. Anything variable is handed over in
/// NETWATCH_VALUE, so it is never read as part of the script.
pub(crate) fn powershell(script: &str, value: &str) -> Option<String> {
    let out = command(system32("WindowsPowerShell\\v1.0\\powershell.exe"))
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("NETWATCH_VALUE", value)
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// "chrome.exe" is shown as "chrome".
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn program_name(file: &str) -> String {
    match file.len().checked_sub(4).filter(|&at| file.get(at..).is_some_and(|e| e.eq_ignore_ascii_case(".exe"))) {
        Some(at) if at > 0 => file[..at].to_string(),
        _ => file.to_string(),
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
}
