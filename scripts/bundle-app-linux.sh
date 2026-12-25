#!/bin/bash
# Packs the desktop app for Linux (Phase 19 X3, D-069), in release.yml and in CI (linux-app-e2e), as
# `devid setup --gui` and self-update unpack it: a tar of the
# folder `Devid`, with the binary and an icon per size. The menu entry is not in it, since it names the
# user's own home folder: setup writes it (crates/daemon/src/platform/linux/app.rs).
# Building needs libwebkit2gtk-4.1-dev; on Ubuntu 24.04 the binary also runs on newer systems.
# Usage: scripts/bundle-app-linux.sh [out-dir] [a built devid-gui]   (default: dist, and builds it)
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=${1:-dist}
BIN=${2:-}
if [ -z "$BIN" ]; then
  # custom-protocol: Tauri's production mode, as in bundle-app.sh.
  cargo build --release -p devid-gui --features custom-protocol
  BIN="${CARGO_TARGET_DIR:-target}/release/devid-gui"
fi

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
mkdir -p "$OUT" "$stage/Devid/icons"
install -m 755 "$BIN" "$stage/Devid/devid-gui"
install -m 644 crates/gui/icons/hicolor/*.png "$stage/Devid/icons/"
ARCHIVE="$OUT/Devid-linux-x86_64.tar.gz" # the one Linux build there is (D-057)
# COPYFILE_DISABLE: on a Mac, tar would add a `._` file beside each one.
COPYFILE_DISABLE=1 tar -czf "$ARCHIVE" -C "$stage" Devid
echo "built $ARCHIVE ($(wc -c <"$ARCHIVE" | tr -d ' ') bytes)"
