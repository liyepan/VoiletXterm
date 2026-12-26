#!/usr/bin/env bash
# Stage a self-contained Linux install tree (stripped Temurin JRE + app JARs + POSIX launcher)
#   usage: stage-linux.sh <stage-dir>
set -euo pipefail

stage=${1:?usage: stage-linux.sh <stage-dir>}
rm -rf "$stage"

if [ -z "${JAVA_HOME:-}" ]; then
  JAVA_BIN=$(command -v java || true)
  if [ -n "$JAVA_BIN" ]; then
    JAVA_HOME=$(dirname "$(dirname "$(readlink -f "$JAVA_BIN")")")
  else
    echo "JAVA_HOME is not set and java is not in PATH" >&2
    exit 1
  fi
fi

JLINK="$JAVA_HOME/bin/jlink"
if [ ! -x "$JLINK" ]; then
  echo "jlink not found at $JLINK" >&2
  exit 1
fi

./gradlew copyAppLibs --no-daemon

mkdir -p "$stage/usr/bin"          "$stage/usr/lib/voiletxterm/app"          "$stage/usr/share/applications"          "$stage/usr/share/icons/hicolor/256x256/apps"          "$stage/usr/share/doc/voiletxterm"

cp -a build/app-libs/*.jar "$stage/usr/lib/voiletxterm/app/"

"$JLINK"   --add-modules java.base,java.desktop,java.logging,java.management,java.naming,java.net.http,java.prefs,java.sql,jdk.unsupported,jdk.crypto.ec   --strip-debug   --no-man-pages   --no-header-files   --compress=2   --output "$stage/usr/lib/voiletxterm/runtime"

cat > "$stage/usr/bin/voiletxterm" <<'EOF'
#!/bin/sh
set -e
APP_HOME="/usr/lib/voiletxterm"
exec "$APP_HOME/runtime/bin/java"   -Dfile.encoding=UTF-8   -Dapple.awt.application.name=VoiletXterm   -cp "$APP_HOME/app/*"   com.linuxacme.voiletxterm.MainKt "$@"
EOF
chmod 0755 "$stage/usr/bin/voiletxterm"

install -m 0644 packaging/voiletxterm.desktop "$stage/usr/share/applications/voiletxterm.desktop"
install -m 0644 packaging/voiletxterm.png "$stage/usr/share/icons/hicolor/256x256/apps/voiletxterm.png"
install -m 0644 resources/fonts/OFL.txt "$stage/usr/share/doc/voiletxterm/OFL.txt"

# Smoke-test the staged runtime directly
"$stage/usr/lib/voiletxterm/runtime/bin/java"   -Dfile.encoding=UTF-8   -cp "$stage/usr/lib/voiletxterm/app/*"   com.linuxacme.voiletxterm.MainKt --version

# Verify NO GLIBC_2.36+ / GLIBC_2.39 requirement in any staged ELF binary or shared library
bad_glibc=$(find "$stage/usr/lib/voiletxterm/runtime" -type f \( -name '*.so*' -o -executable \) -exec sh -c '
  for f in "$@"; do
    readelf -V "$f" 2>/dev/null | grep -oE "GLIBC_2\.(3[6-9]|[4-9][0-9])" && echo "IN $f"
  done
' _ {} + | head -n 20 || true)
if [ -n "$bad_glibc" ]; then
  echo "ERROR: Found high GLIBC version requirement:" >&2
  echo "$bad_glibc" >&2
  exit 1
fi
echo "GLIBC compatibility check passed (no GLIBC_2.36+ / GLIBC_2.39 symbols)."
