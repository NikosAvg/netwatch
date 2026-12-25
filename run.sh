#!/bin/bash
# Starts netwatch. macOS may hide the device list from netwatch itself, so this
# shell also saves `arp -an` to data/arp.txt every 10 seconds for it to read.
cd "$(dirname "$0")" || exit 1
mkdir -p data
while true; do
  /usr/sbin/arp -an > data/arp.tmp && mv -f data/arp.tmp data/arp.txt
  sleep 10
done &
reader=$!
trap 'kill "$reader" 2>/dev/null; rm -f data/arp.txt data/arp.tmp' EXIT
cargo run --release -- "$@"
