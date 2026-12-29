//! Downloads the data netwatch does not ship with, only when you ask for it.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const TRACKERS: &str =
    "https://raw.githubusercontent.com/disconnectme/disconnect-tracking-protection/master/services.json";
/// Which company each hardware address prefix belongs to.
const MAKERS: &str = "https://standards-oui.ieee.org/oui/oui.csv";
const CATEGORIES: [&str; 4] = ["Advertising", "Analytics", "FingerprintingInvasive", "Cryptomining"];

/// Year and month (UTC) for a count of days since 1970-01-01.
fn year_month(days: i64) -> (i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month)
}

fn get(url: &str) -> Result<impl Read, String> {
    let response = ureq::get(url).header("User-Agent", "netwatch").call().map_err(|e| format!("{url}: {e}"))?;
    // A generous cap, so a broken server cannot fill the disk.
    Ok(response.into_body().into_reader().take(400_000_000))
}

/// DB-IP publishes monthly; early in a month the new file may not be there yet.
fn database(data: &Path, kind: &str, file: &str) -> Result<(), String> {
    let days = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0) as i64;
    let (year, month) = year_month(days);
    let previous = if month == 1 { (year - 1, 12) } else { (year, month - 1) };
    let url = |(y, m): (i64, i64)| format!("https://download.db-ip.com/free/dbip-{kind}-lite-{y}-{m:02}.mmdb.gz");
    let body = get(&url((year, month))).or_else(|_| get(&url(previous)))?;
    let part = data.join(format!("{file}.part"));
    let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    std::io::copy(&mut flate2::read::GzDecoder::new(body), &mut out).map_err(|e| format!("{file}: {e}"))?;
    // Only replace the old database with one that opens.
    maxminddb::Reader::open_readfile(&part).map_err(|e| format!("{file}: {e}"))?;
    std::fs::rename(part, data.join(file)).map_err(|e| e.to_string())
}

/// The tracker domains from Disconnect's list (CC BY-NC-SA 4.0).
fn tracker_domains(json: &str) -> Result<BTreeSet<String>, String> {
    let all: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut found = BTreeSet::new();
    for category in CATEGORIES {
        for entry in all["categories"][category].as_array().into_iter().flatten() {
            for company in entry.as_object().into_iter().flat_map(|o| o.values()) {
                for list in company.as_object().into_iter().flat_map(|o| o.values()) {
                    for domain in list.as_array().into_iter().flatten().filter_map(|d| d.as_str()) {
                        if domain.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
                            found.insert(domain.to_lowercase());
                        }
                    }
                }
            }
        }
    }
    Ok(found)
}

pub fn download_all(data: &Path) -> Result<(), String> {
    std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let mut json = String::new();
    get(TRACKERS)?.read_to_string(&mut json).map_err(|e| e.to_string())?;
    let domains = tracker_domains(&json)?;
    if domains.len() < 1000 {
        return Err("tracker list looks too short, keeping the old one".into());
    }
    let text: Vec<_> = domains.into_iter().collect();
    std::fs::write(data.join("blocklist.txt"), text.join("\n")).map_err(|e| e.to_string())?;
    database(data, "city", "city.mmdb")?;
    database(data, "asn", "asn.mmdb")?;
    // Last, so a failure here does not cost you the rest.
    makers(data).map_err(|e| format!("device maker list: {e}"))
}

fn makers(data: &Path) -> Result<(), String> {
    let mut csv = String::new();
    get(MAKERS)?.read_to_string(&mut csv).map_err(|e| e.to_string())?;
    if csv.lines().count() < 10_000 {
        return Err("it looks too short, keeping the old one".into());
    }
    std::fs::write(data.join("oui.csv"), csv).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_month() {
        assert_eq!(year_month(0), (1970, 1));
        assert_eq!(year_month(20_812), (2026, 12));
        assert_eq!(year_month(11_016), (2000, 2));
    }

    #[test]
    fn reads_the_list_format() {
        let json = r#"{"categories":{"Advertising":[{"Acme":{"http://acme.example/":["Ads.example","bad domain"],"dnt":"yes"}}],
            "Content":[{"Big":{"http://big.example/":["big.example"]}}]}}"#;
        assert_eq!(tracker_domains(json).unwrap(), BTreeSet::from(["ads.example".to_string()]));
    }
}
