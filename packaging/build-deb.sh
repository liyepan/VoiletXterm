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
Depends: libc6, libgcc-s1, libdbus-1-3, libudev1, libvulkan1, libfontconfig1, libxkbcommon0
Recommends: openssh-client, libwayland-client0, libxcb1, libxkbcommon-x11-0
Description: VoiletXterm - SSH / Telnet / serial terminal (Rust + GPUI)
 A lightweight GPU-accelerated terminal workspace built with Rust and GPUI.
 Supports SSH over real PTY, built-in Telnet (IAC/NAWS), and serial ports,
 with bundled JetBrains Mono NL font, multi-tab & split panes, and in-tab search.
EOF

mkdir -p "$out"
dpkg-deb --root-owner-group --build "$root" "$out/${pkg}_${version}_${arch}.deb"
echo "built $out/${pkg}_${version}_${arch}.deb"
