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
Depends: libc6, libx11-6, libxext6, libxrender1, libxtst6, libxi6, libfontconfig1, libfreetype6, zlib1g
Recommends: openssh-client, libgl1, libsecret-tools
Description: VoiletXterm - Compose Multiplatform Material 3 SSH / Telnet / Serial Terminal
 A modern cross-platform terminal workspace built with Kotlin, JetBrains Compose
 Multiplatform, and official Google Material Design 3 (Material You).
 Supports SSH over real PTY (pty4j), built-in Telnet (IAC/NAWS), and serial ports
 (jSerialComm), with bundled JetBrains Mono NL font, stripped Temurin JRE,
 multi-tab & split panes, and in-tab search.
EOF

mkdir -p "$out"
dpkg-deb --root-owner-group --build "$root" "$out/${pkg}_${version}_${arch}.deb"
echo "built $out/${pkg}_${version}_${arch}.deb"
