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
Summary:        VoiletXterm - Native Shell SSH / Telnet / Serial Terminal
License:        MIT
URL:            https://git.linuxacme.com/liyepan/VoiletXterm
BuildArch:      $arch
AutoReqProv:    no
Requires:       gtk4 >= 4.14, glibc, fontconfig, freetype
Recommends:     openssh-clients, mesa-libGL, libsecret

%description
A native cross-platform terminal workspace written in Rust on Native Shell 0.11.1
with a restrained desktop UI and Lucide line icons. Terminal emulation is powered
by alacritty_terminal. Supports SSH over a real PTY (system ssh), built-in Telnet,
and serial ports, with the bundled JetBrains Mono NL font, multi-tab & split panes,
and in-tab search. Requires GTK 4.14 or newer (Fedora 40+).

%install
rm -rf %{buildroot}
mkdir -p %{buildroot}
cp -a "$stage"/usr %{buildroot}/usr

%files
/usr/bin/voiletxterm
/usr/share/applications/voiletxterm.desktop
/usr/share/icons/hicolor/256x256/apps/voiletxterm.png
/usr/share/doc/voiletxterm/OFL.txt
/usr/share/doc/voiletxterm/LUCIDE_LICENSE.txt

%changelog
EOF

rpmbuild -bb --define "_topdir $top" --define "_build_id_links none" "$top/SPECS/voiletxterm.spec"

find "$top/RPMS" -name '*.rpm' -exec cp -v {} "$out/" \;
