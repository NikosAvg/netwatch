#!/bin/bash
# Lets netwatch see the names your apps look up, and your local devices.
# Run it in its own Terminal tab.
# Only tcpdump runs as administrator; your own shell writes the file.
# dns.txt lists sites you visit, so it is removed when you stop (Ctrl+C).
cd "$(dirname "$0")" || exit 1
# For the desktop app its data folder is used, if that exists.
data=data
app="$HOME/Library/Application Support/io.github.nikosavg.netwatch"
[ -d "$app" ] && data=$app
mkdir -p "$data"
iface=$(/sbin/route -n get default | awk '/interface:/{print $2}')
[ -n "$iface" ] || { echo "no network connection found"; exit 1; }
sudo -v || exit 1
umask 077
: > "$data/dns.txt"
# Terminal may read the device list even when macOS hides it from the app.
while true; do
  /usr/sbin/arp -an > "$data/arp.tmp" && mv -f "$data/arp.tmp" "$data/arp.txt"
  sleep 10
done &
reader=$!
trap 'kill "$reader" 2>/dev/null; rm -f "$data/dns.txt" "$data/arp.txt" "$data/arp.tmp"' EXIT
echo "watching DNS lookups on $iface; leave this open, Ctrl+C to stop"
sudo /usr/sbin/tcpdump -i "$iface" -n -l -s 1500 -vv udp port 53 >> "$data/dns.txt"
