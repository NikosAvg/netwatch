//! Work started from the page that takes a while, each on its own thread.

use crate::{deep, geo, identify, read_blocklist, setup, Engine};

impl Engine {
    /// Starts looking at one device from the current list.
    pub(crate) fn identify(&self, mac: &str) -> bool {
        let mut state = self.lock();
        let demo = state.demo;
        let Some(device) = state.devices.read(demo).into_iter().find(|d| d.mac == mac) else {
            return false;
        };
        if state.identified.get(mac).is_some_and(|i| i.busy) {
            return true;
        }
        if demo {
            state.identified.insert(device.mac.clone(), identify::demo(&device.mac));
            state.latest.identified = state.identified.clone();
            return true;
        }
        state.identified.insert(device.mac.clone(), identify::Identity { busy: true, ..Default::default() });
        state.latest.identified = state.identified.clone();
        let data = state.data.clone();
        let engine = self.clone();
        std::thread::spawn(move || {
            let found = identify::identify(&device.ip, &device.mac, &data);
            engine.lock().identified.insert(device.mac, found);
        });
        true
    }

    /// Turns the administrator helper on or off.
    pub(crate) fn deep(&self, on: bool) {
        let data = {
            let mut state = self.lock();
            if state.demo || state.deep_starting {
                return;
            }
            state.deep_error = None;
            if !on {
                deep::stop(&state.data);
                return;
            }
            if deep::running() {
                return;
            }
            state.deep_starting = true;
            state.data.clone()
        };
        let engine = self.clone();
        std::thread::spawn(move || {
            // The lock is not held while the password box is open.
            let result = deep::start(&data);
            let mut state = engine.lock();
            state.deep_starting = false;
            state.deep_error = result.err();
        });
    }

    /// Fetches the location databases and the tracker list without blocking.
    pub(crate) fn download(&self) {
        let data = {
            let mut state = self.lock();
            if state.demo || state.downloading {
                return;
            }
            state.downloading = true;
            state.download_error = None;
            state.data.clone()
        };
        let engine = self.clone();
        std::thread::spawn(move || {
            let result = setup::download_all(&data);
            let (geo, blocklist) = (geo::Geo::open(&data), read_blocklist(&data));
            let mut state = engine.lock();
            state.geo = geo;
            state.blocklist = blocklist;
            state.downloading = false;
            state.download_error = result.err();
        });
    }
}
