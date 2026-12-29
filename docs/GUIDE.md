# Netwatch user guide

Netwatch shows where the apps on your computer are connecting, on a live globe.
It runs entirely on your machine. The screenshots below use **demo data**: every app,
place and device in them is invented.

![The globe with live connections](images/globe.png)

## 1. Install

### Download

Get the `.dmg` from the Releases page (`aarch64` for Apple silicon, `x64` for Intel), open it
and drag **Netwatch** into Applications. The app is not notarized by Apple, so the first launch
is blocked: try to open it, then go to **System Settings → Privacy & Security** and choose
**Open Anyway**.

On Windows, get the `-setup.exe` instead and run it. It is not signed, so Windows may warn:
choose **More info**, then **Run anyway**.

### Or build it yourself

You need [Rust](https://rustup.rs) and Apple's command line tools (`xcode-select --install`).

    cargo install tauri-cli --version "^2" --locked
    cd desktop && cargo tauri build

The app is written to `target/release/bundle/macos/`.

## 2. First start

![The Setup panel](images/setup.png)

1. Press **download data**. This fetches the location databases and the tracker list, about
   150 MB. Do it again about once a month.
2. Enter your **location** as `latitude, longitude` and press **set location**. The arcs start
   there. It is only used to draw the globe and never leaves your computer.
3. For the device list, turn on **deep scan** (section 7).

## 3. Reading the screen

| Colour | Meaning |
|---|---|
| Pink | a TCP connection |
| Cyan | a UDP connection (often video, calls or HTTP/3) |
| Red | a known tracker |
| Yellow | an app reached a company for the first time |

The panel on the right has four tabs. A red number on a tab means something there needs a look.

| Tab | What is in it |
|---|---|
| **traffic** | every connection; hover one for its address and port |
| **devices** | what is on your network; click a device for its buttons |
| **activity** | New today and Data used |
| **doors** | programs waiting for incoming connections |

Drag the globe
to turn it. The first run only learns what is normal, so nothing is marked new or unknown.

Closing the window keeps Netwatch recording. Use the menu bar icon to reopen or **quit** it.

**Click a line** on the globe to read what that connection is: which app, which company and
place, what the port is used for, and whether it is a tracker.

### New today

In the **activity** tab, **New today** lists the apps, countries and devices Netwatch had
never seen before, with yesterday's underneath. The first day it only learns what is usual. It only
knows about what happened while it was running.

### Data used

In the **activity** tab, **Data used** lists how much each app has received (↓) and sent (↑),
for **today** or the last **7 days**. Click an app to open its dossier. An app sending far more than
it receives is worth a look, though backups, video calls and games do that for good reasons.

The numbers are approximate and tend to be low. They are counted only while Netwatch is running
(closing the window keeps it running in the menu bar), and the last bytes of a connection that
closes can be missed. Traffic to other machines on your own network is included. macOS only.

### Open doors

The **doors** tab lists the programs waiting for someone to connect to your computer. Those marked in
yellow can be reached by other devices on your network. The button underneath also shows the ones
only your own computer can use, which are harmless to outsiders.

An open door is not a problem in itself: AirPlay, Spotify and games open them on purpose. Look for
ones you do not recognise, or sharing you do not need, which you can switch off in
**System Settings → General → Sharing**.

The Mac firewall may still block a door shown as reachable. Apart from Remote Login, File Sharing
and Screen Sharing, services run by the system as administrator are not listed.

## 4. Dossiers and alerts

![A dossier and an intrusion alert](images/dossier.png)

Click an app, in the list or on the timeline, to open its **dossier**: who signed the program,
where it lives, and which trackers, countries and companies it has contacted.

A new tracker or unknown device makes the screen glitch. **SOUND ON** adds beeps, and the
**notifications** box in Setup adds macOS notifications. If none appear, check
System Settings → Notifications for **Script Editor**.

## 5. LAN radar

![The LAN radar](images/radar.png)

**LAN RADAR** shows the devices your computer has recently talked to. Click a blip, or **name**
in the list, to give it a name. **Trust this device** stops it being marked unknown. Where a
blip sits is decoration, not distance or direction.

### What is this?

In the **devices** tab, click a device and press **what is this?**. Netwatch asks for its name, tries a
few common ports on that one device and looks up who made it, then gives its best guess. It is only
a guess. Phones and laptops often use a private address that hides the maker.

Nothing is tried until you press the button. Use it on your own network only. To see makers, press
**update data** in Setup once.

## 6. History and replay

![Replaying the past](images/replay.png)

The timeline shows the last hour, day or week. Drag across it, or click an empty spot, to see
the globe as it was. **▶ replay** plays the whole period and **● live** returns. Dark stretches
mean Netwatch was not running.

## 7. Deep scan: local devices and better tracker detection

macOS hides the device list from apps, and reading DNS replies needs an administrator.
Press **turn on deep scan** (in Setup, or in the devices tab) and enter your Mac password in
the box macOS shows. Netwatch never sees the password.

While it is on, a small helper runs as administrator. It reads the device list (`arp`) and DNS
replies (`tcpdump`), so Netwatch knows the name each app asked for. It stops when you quit
Netwatch or turn it off, and deletes its files. You are asked again the next time.
Encrypted DNS and names your computer had already cached cannot be seen.

## 8. Your privacy

The **data folder**, shown at the bottom of Setup, records where your apps connected. Treat it
as private, and delete `history.json` to forget the past. Netwatch only downloads what you ask
for. **Look up host names** is off by default, because it sends the addresses you connect to,
as lookups, to your DNS server.

## On Windows

- Only TCP connections are listed. Traffic over UDP, such as much of what browsers send to big
  sites, does not appear.
- There is no **Data used** list and no deep scan. The device list works without it.
- Open doors also lists Windows' own services, shown as **System** or **svchost**.

## 9. Problems

| Problem | What to try |
|---|---|
| No arcs, places say "unknown" | Press **download data** in Setup. |
| The devices tab is empty | Turn on **deep scan** (section 7). |
| A program shows as not running | It closed before the dossier was opened. |
| Few or no red connections | Turn on **deep scan**. No red does not mean no tracking. |
| Places look wrong | Location databases are approximate, and a VPN changes what you see. |
