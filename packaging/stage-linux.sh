#!/usr/bin/env bash
# Stage a Linux install tree for the native Rust binary.
#   usage: stage-linux.sh <stage-dir> [binary]
set -euo pipefail

stage=${1:?usage: stage-linux.sh <stage-dir> [binary]}
bin=${2:-target/release/voiletxterm}
[ -x "$bin" ] || { echo "binary not found: $bin (run cargo build --release)" >&2; exit 1; }

rm -rf "$stage"
mkdir -p "$stage/usr/bin" "$stage/usr/share/applications" \
         "$stage/usr/share/icons/hicolor/256x256/apps" "$stage/usr/share/doc/voiletxterm"

install -m 0755 "$bin" "$stage/usr/bin/voiletxterm"
strip --strip-unneeded "$stage/usr/bin/voiletxterm" 2>/dev/null || true
install -m 0644 packaging/voiletxterm.desktop "$stage/usr/share/applications/voiletxterm.desktop"
install -m 0644 packaging/voiletxterm.png "$stage/usr/share/icons/hicolor/256x256/apps/voiletxterm.png"
install -m 0644 resources/fonts/OFL.txt "$stage/usr/share/doc/voiletxterm/OFL.txt"
install -m 0644 resources/icons/LUCIDE_LICENSE.txt "$stage/usr/share/doc/voiletxterm/LUCIDE_LICENSE.txt"

if ldd "$stage/usr/bin/voiletxterm" | grep -qi webkit; then
  echo "ERROR: binary links WebKitGTK" >&2
  exit 1
fi
"$stage/usr/bin/voiletxterm" --version
