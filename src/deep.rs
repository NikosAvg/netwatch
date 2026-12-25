//! "Deep scan": the two things that need administrator rights, started from the app.
//! macOS hides the device list from apps (not from root), and reading DNS replies
//! needs root too. macOS shows its own password box; netwatch never sees the password.

use std::path::Path;
use std::time::Duration;

/// Root-owned folder, so nobody else can plant a link for root to write through.
pub const DIR: &str = "/private/var/run/netwatch";

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// What runs as root. It ends when netwatch does, or when the stop file appears,
/// and takes its files with it. The files are readable only by `uid`.
fn script(uid: u32, pid: u32, stop: &Path) -> String {
    let stop = quote(&stop.to_string_lossy());
    format!(
        "(d={DIR}; mkdir -p $d; chmod 755 $d; umask 077
rm -f $d/arp.txt $d/dns.txt $d/arp.tmp; : > $d/dns.txt; chown {uid} $d/dns.txt
iface=$(/sbin/route -n get default | /usr/bin/awk '/interface:/{{print $2}}')
/usr/sbin/tcpdump -i \"$iface\" -n -l -s 1500 -vv udp port 53 >> $d/dns.txt &
dump=$!
while kill -0 {pid} && [ ! -e {stop} ]; do
  /usr/sbin/arp -an > $d/arp.tmp && chown {uid} $d/arp.tmp && mv -f $d/arp.tmp $d/arp.txt
  sleep 5
done
kill $dump; rm -f $d/arp.txt $d/dns.txt $d/arp.tmp) </dev/null >/dev/null 2>&1 &"
    )
}

/// True while the root helper is refreshing its list.
pub fn running() -> bool {
    std::fs::metadata(Path::new(DIR).join("arp.txt"))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < Duration::from_secs(20))
}

fn stop_file(data: &Path) -> std::path::PathBuf {
    data.join("deep.stop")
}

pub fn stop(data: &Path) {
    let _ = std::fs::write(stop_file(data), "");
}

/// Asks macOS for the password and starts the helper. Blocks while the box is open.
#[cfg(target_os = "macos")]
pub fn start(data: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let data = std::fs::canonicalize(data).map_err(|e| e.to_string())?;
    let uid = std::fs::metadata(&data).map_err(|e| e.to_string())?.uid();
    let _ = std::fs::remove_file(stop_file(&data));
    let command = script(uid, std::process::id(), &stop_file(&data));
    // The script is passed as an argument, so nothing has to be escaped for AppleScript.
    let out = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", "on run argv", "-e", "do shell script (item 1 of argv) with administrator privileges"])
        .args(["-e", "end run", &command])
        .output()
        .map_err(|e| e.to_string())?;
    let error = String::from_utf8_lossy(&out.stderr);
    match out.status.success() {
        true => Ok(()),
        false if error.contains("-128") => Err("cancelled".into()),
        false => Err(error.trim().to_string()),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn start(data: &Path) -> Result<(), String> {
    let _ = script(0, 0, &stop_file(data));
    Err("only available on macOS for now".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_quotes_awkward_paths() {
        let s = script(501, 42, Path::new("/Users/o'neil/Application Support/deep.stop"));
        assert!(s.contains(r"[ ! -e '/Users/o'\''neil/Application Support/deep.stop' ]"));
        assert!(s.contains("kill -0 42") && s.contains("chown 501"));
    }
}
