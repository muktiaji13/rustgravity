#!/usr/bin/env bash
set -euo pipefail

if [ -d "/mnt/hdd/home/mukti" ] && [ -w "/mnt/hdd/home/mukti" ]; then
  export CARGO_TARGET_DIR="/mnt/hdd/home/mukti/.cache/rustgravity-build/target"
  export TMPDIR="/mnt/hdd/home/mukti/.cache/rustgravity-build/tmp"
  mkdir -p "$CARGO_TARGET_DIR" "$TMPDIR"
fi

# Avoid blackholed deprecated IPv6 routes on USB-tethered Linux hosts for both Node and Cargo
export NODE_OPTIONS="${NODE_OPTIONS:+$NODE_OPTIONS }--dns-result-order=ipv4first --no-network-family-autoselection"
export CARGO_HTTP_MULTIPLEXING=false
export CARGO_NET_RETRY=3

exec "$@"
