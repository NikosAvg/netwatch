//! Offline lookups in local .mmdb files (DB-IP Lite). No address leaves the machine.

use maxminddb::{geoip2, Reader};
use std::net::IpAddr;
use std::path::Path;

#[derive(Default)]
pub struct Place {
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub city: Option<String>,
    pub country: Option<String>,
    pub owner: Option<String>,
}

pub struct Geo {
    city: Option<Reader<Vec<u8>>>,
    asn: Option<Reader<Vec<u8>>>,
}

impl Geo {
    pub fn open(dir: &Path) -> Geo {
        let load = |name: &str| {
            let path = dir.join(name);
            match Reader::open_readfile(&path) {
                Ok(r) => Some(r),
                Err(e) => {
                    eprintln!("warning: {} not loaded ({e})", path.display());
                    None
                }
            }
        };
        Geo { city: load("city.mmdb"), asn: load("asn.mmdb") }
    }

    pub fn loaded(&self) -> bool {
        self.city.is_some() && self.asn.is_some()
    }

    pub fn lookup(&self, ip: IpAddr) -> Place {
        let mut place = Place::default();
        if let Some(db) = &self.city {
            if let Ok(Some(c)) = db.lookup::<geoip2::City>(ip) {
                let english = |names: Option<std::collections::BTreeMap<&str, &str>>| {
                    names.and_then(|n| n.get("en").map(|s| s.to_string()))
                };
                if let Some(l) = c.location {
                    place.lat = l.latitude;
                    place.lon = l.longitude;
                }
                place.city = english(c.city.and_then(|x| x.names));
                place.country = english(c.country.and_then(|x| x.names));
            }
        }
        if let Some(db) = &self.asn {
            if let Ok(Some(a)) = db.lookup::<geoip2::Asn>(ip) {
                place.owner = a.autonomous_system_organization.map(str::to_string);
            }
        }
        place
    }
}
