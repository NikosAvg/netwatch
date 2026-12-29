# Netwatch

A live 3D globe of where the apps on your computer are connecting, with a cyberpunk look.
Everything runs on your machine: no account, no server, nothing sent about you.

![Netwatch showing connections on a globe (demo data)](docs/images/globe.png)

See the [user guide](docs/GUIDE.md).

**Status:** macOS first. Windows support is new and still being tried out. Linux builds but is
barely tested.

## What it does

- Live globe of TCP and UDP connections, by app
- Flags trackers, first-time contacts and unknown devices on your network
- Data sent and received per app, today and over seven days (macOS)
- Open doors: apps waiting for incoming connections, and whether your network can reach them
- New today: apps, countries and devices seen for the first time, and yesterday's
- Dossier per app: program path, code signer, countries, companies, trackers
- Seven days of history, with replay
- LAN radar with your own names for devices, and a "what is this?" guess for each one
- Keeps recording from the menu bar when the window is closed

## Install (macOS)

Download the `.dmg` from the Releases page (Apple silicon: `aarch64`; Intel: `x64`).
The app is not notarized by Apple, so the first launch is blocked. After trying to open it,
go to System Settings → Privacy & Security and choose **Open Anyway**.

On first start, press **download data** in the Setup panel.

## Install (Windows)

Download the `-setup.exe` from the Releases page. The installer is not signed, so Windows may
warn about it: choose **More info**, then **Run anyway**.

On Windows, Netwatch shows TCP connections only, and there is no data-used list or deep scan.

## Build from source

    cargo install tauri-cli --version "^2" --locked
    cd desktop && cargo tauri build

The app appears in `target/release/bundle/`. Without the desktop shell, `cargo run --release`
serves the same page at http://127.0.0.1:7878 and stores data in `data/`.

## Deep scan (optional, macOS)

A button in the app asks for your password and starts a helper that reads the device list and
DNS replies as administrator, until you quit. See the [guide](docs/GUIDE.md).

## Privacy

The data folder (shown in Setup) holds a record of where your apps connected. Do not share it.
The only downloads are the ones you ask for in Setup. "Look up host names" (off by default)
sends the addresses you connect to, as reverse lookups, to your DNS server.

## Limits

- Tracker detection is partial. No red does not mean no tracking.
- Very short connections can be missed; only your own user's processes are seen.
- Data totals are approximate and tend to be low: they are counted only while Netwatch runs,
  and the last bytes of a closing connection can be missed. Traffic to your own network is included.
- The device list only has devices your computer recently talked to, and on macOS needs
  deep scan.
- A VPN or proxy changes what you see.
- To change the built-in tracker entries, put your own `trackers.txt` in the data folder.

## Credits and licences

Code: MIT, see `LICENSE`. Data you download keeps its own terms:
[IP geolocation by DB-IP](https://db-ip.com) (CC BY 4.0) and
Device makers: the IEEE registry.
[Disconnect's tracking protection list](https://github.com/disconnectme/disconnect-tracking-protection)
(CC BY-NC-SA 4.0, non-commercial). Land outline: Natural Earth, via world-atlas.
