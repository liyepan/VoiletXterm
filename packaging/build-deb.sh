#!/usr/bin/env bash
# Build a .deb from the staged install tree.
#   usage: build-deb.sh <stage-dir> <version> <arch> <out-dir>
set -euo pipefail

stage=${1:?usage: build-deb.sh <stage-dir> <version> <arch> <out-dir>}
version=${2:?version}
arch=${3:?arch}
out=${4:-dist}

pkg=voiletxterm
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT

cp -a "$stage"/. "$root"/
mkdir -p "$root/DEBIAN"
installed_size=$(du -sk "$root/usr" | cut -f1)

cat > "$root/DEBIAN/control" <<EOF
Package: $pkg
Version: $version
Section: utils
Priority: optional
Architecture: $arch
Maintainer: liyepan <liyepan@linuxacme.com>
Installed-Size: $installed_size
Depends: libgtk-4-1 (>= 4.14), libc6, libfontconfig1, libfreetype6
Recommends: openssh-client, libgl1, libsecret-tools
Description: VoiletXterm - Native Shell SSH / Telnet / Serial Terminal
 A native cross-platform terminal workspace written in Rust on Native Shell 0.11.1
 with a restrained desktop UI and Lucide line icons. Terminal emulation is powered
 by alacritty_terminal. Supports SSH over a real PTY (system ssh), built-in Telnet,
 and serial ports, with the bundled JetBrains Mono NL font, multi-tab & split panes,
 and in-tab search. Requires GTK 4.14 or newer (Ubuntu 24.04+, Debian 13+).
EOF

mkdir -p "$out"
dpkg-deb --root-owner-group --build "$root" "$out/${pkg}_${version}_${arch}.deb"
echo "built $out/${pkg}_${version}_${arch}.deb"
