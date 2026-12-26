#!/usr/bin/env bash
# Build a .rpm from the staged install tree.
#   usage: build-rpm.sh <stage-dir> <version> <arch> <out-dir>
set -euo pipefail

stage=${1:?usage: build-rpm.sh <stage-dir> <version> <arch> <out-dir>}
version=${2:?version}
arch=${3:?arch}
out=${4:-dist}

stage=$(cd "$stage" && pwd)
mkdir -p "$out"
out=$(cd "$out" && pwd)

top=$(mktemp -d)
trap 'rm -rf "$top"' EXIT
mkdir -p "$top"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}

cat > "$top/SPECS/voiletxterm.spec" <<EOF
Name:           voiletxterm
Version:        $version
Release:        1
Summary:        VoiletXterm - Compose Multiplatform Material 3 SSH / Telnet / Serial Terminal
License:        MIT
URL:            https://git.linuxacme.com/liyepan/VoiletXterm
BuildArch:      $arch
AutoReqProv:    no
Requires:       glibc, libX11, libXext, libXrender, libXtst, libXi, fontconfig, freetype, zlib
Recommends:     openssh-clients, mesa-libGL, libsecret

%description
A modern cross-platform terminal workspace built with Kotlin, JetBrains Compose
Multiplatform, and official Google Material Design 3 (Material You).
Supports SSH over real PTY (pty4j), built-in Telnet (IAC/NAWS), and serial ports
(jSerialComm), with bundled JetBrains Mono NL font, stripped Temurin JRE,
multi-tab & split panes, and in-tab search.

%install
rm -rf %{buildroot}
mkdir -p %{buildroot}
cp -a "$stage"/usr %{buildroot}/usr

%files
/usr/bin/voiletxterm
/usr/lib/voiletxterm
/usr/share/applications/voiletxterm.desktop
/usr/share/icons/hicolor/256x256/apps/voiletxterm.png
/usr/share/doc/voiletxterm/OFL.txt

%changelog
EOF

rpmbuild -bb --define "_topdir $top" --define "_build_id_links none" "$top/SPECS/voiletxterm.spec"

find "$top/RPMS" -name '*.rpm' -exec cp -v {} "$out/" \;
