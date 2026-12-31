#!/usr/bin/env bash
# Build 7m for Linux in a Debian bookworm container and assemble an AppDir; optionally
# turn it into an AppImage.
#
#   scripts/package-linux.sh x86_64|aarch64
#   M7_NATIVE=1 scripts/package-linux.sh <host arch>   build on this Linux machine, no Docker
#   (used by the release workflow; needs the packages listed in packaging/linux/Dockerfile)
#
# Stages:
#   1. build image (packaging/linux/Dockerfile: rust:1-bookworm + dev packages; for
#      x86_64 on an arm64 host, Debian multiarch cross compilation)
#   2. cargo build --release in the container (volumes m7-cargo for the registry and
#      m7-target-<arch> for the build), stripped binaries to dist/linux-<arch>/
#   3. AppDir: dist/linux-<arch>/7m.AppDir (AppRun, 7m.desktop, icon, usr/bin/7m,
#      usr/bin/m7-mcp), plus a report of NEEDED libraries and the glibc floor
#   4. AppImage, only if APPIMAGETOOL points at an appimagetool binary for the host
#      (it is not downloaded by this script)
set -euo pipefail

ARCH=${1:-}
case "$ARCH" in
  x86_64) TRIPLE=x86_64-unknown-linux-gnu ;;
  aarch64) TRIPLE=aarch64-unknown-linux-gnu ;;
  *) echo "usage: $0 x86_64|aarch64" >&2; exit 2 ;;
esac

cd "$(dirname "$0")/.."
ROOT=$(pwd)
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
OUT="$ROOT/dist/linux-$ARCH"
APPDIR="$OUT/7m.AppDir"
IMAGE="m7-linux-build:$ARCH"
mkdir -p "$OUT"

NATIVE=${M7_NATIVE:-}
if [ -n "$NATIVE" ]; then
  if [ "$(uname -s)" != Linux ] || [ "$(uname -m)" != "$ARCH" ]; then
    echo "M7_NATIVE=1 needs a Linux $ARCH host (this is $(uname -s) $(uname -m))" >&2
    exit 1
  fi
  echo "== 1-2. native cargo build ($TRIPLE)"
  # Source paths in panic messages without the builder's folders.
  RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~ --remap-path-prefix=$ROOT=." \
    cargo build --release --locked -p m7-app -p m7-mcp
  install -m 755 target/release/7m target/release/m7-mcp "$OUT/"
else
echo "== 1. build image $IMAGE"
docker build -q -t "$IMAGE" --build-arg TARGET_ARCH="$ARCH" packaging/linux >/dev/null

echo "== 2. cargo build ($TRIPLE)"
CROSS_ENV=()
if [ "$ARCH" = x86_64 ]; then
  CROSS_ENV=(
    -e CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc
    -e CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc
    -e CXX_x86_64_unknown_linux_gnu=x86_64-linux-gnu-g++
    -e AR_x86_64_unknown_linux_gnu=x86_64-linux-gnu-ar
    -e PKG_CONFIG_ALLOW_CROSS=1
    -e PKG_CONFIG_LIBDIR=/usr/lib/x86_64-linux-gnu/pkgconfig:/usr/share/pkgconfig
  )
fi
# Native aarch64 images build for the image's own architecture; the x86_64 image may be
# native (x86_64 host) or cross (arm64 host): pass --target either way.
docker run --rm \
  -v "$ROOT":/src:ro \
  -v "$OUT":/out \
  -v m7-cargo:/usr/local/cargo/registry \
  -v "m7-target-$ARCH":/target \
  -e CARGO_TARGET_DIR=/target \
  ${CROSS_ENV[@]+"${CROSS_ENV[@]}"} \
  -w /src "$IMAGE" bash -euo pipefail -c "
    cargo build --release --locked --target $TRIPLE -p m7-app -p m7-mcp
    install -m 755 /target/$TRIPLE/release/7m /target/$TRIPLE/release/m7-mcp /out/
  "

fi

echo "== 3. AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/256x256/apps" "$APPDIR/usr/share/doc/7m"
cp "$OUT/7m" "$OUT/m7-mcp" "$APPDIR/usr/bin/"
cp packaging/linux/AppRun "$APPDIR/AppRun"
chmod 755 "$APPDIR/AppRun"
cp packaging/linux/7m.desktop "$APPDIR/7m.desktop"
cp packaging/linux/7m.desktop "$APPDIR/usr/share/applications/7m.desktop"
cp assets/icon-256.png "$APPDIR/7m.png"
cp assets/icon-256.png "$APPDIR/usr/share/icons/hicolor/256x256/apps/7m.png"
ln -sf 7m.png "$APPDIR/.DirIcon"
cp README.md CHANGELOG.md LICENSE-MIT LICENSE-APACHE SCENE-LICENCE.md packaging/linux/70-7m-wheel.rules "$APPDIR/usr/share/doc/7m/"
# The world's scene bricks (assets/world/v12), read by the game from usr/share/7m/world/.
scripts/fetch-bricks.sh
mkdir -p "$APPDIR/usr/share/7m/world"
cp -R assets/world/v12 "$APPDIR/usr/share/7m/world/"

# The cars (assets/cars), read by the game from usr/share/7m/cars/.
cp -R assets/cars "$APPDIR/usr/share/7m/"
# Where the parking lot stands, for its pictures without a set of bricks, read by the game from usr/share/7m/metadata/.
mkdir -p "$APPDIR/usr/share/7m/metadata/"
cp -R assets/metadata/grounds "$APPDIR/usr/share/7m/metadata/"
rm -f "$OUT/7m" "$OUT/m7-mcp"

if [ -n "$NATIVE" ]; then
  for b in "$APPDIR/usr/bin/7m" "$APPDIR/usr/bin/m7-mcp"; do
    echo "-- $(basename "$b"): $(stat -c %s "$b") bytes"
    echo "NEEDED: $(readelf -d "$b" | sed -n 's/.*Shared library: \[\(.*\)\]/\1/p' | tr '\n' ' ')"
    echo "glibc floor: $(objdump -T "$b" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -n1)"
  done | tee "$OUT/libs.txt"
else
# Library and glibc report (inside the container, which has the target's binutils).
OBJDUMP=objdump; READELF=readelf; LDD=ldd
if [ "$ARCH" = x86_64 ] && [ "$(docker run --rm "$IMAGE" uname -m)" != x86_64 ]; then
  OBJDUMP=x86_64-linux-gnu-objdump; READELF=x86_64-linux-gnu-readelf; LDD=
fi
docker run --rm -v "$APPDIR":/app:ro "$IMAGE" bash -euo pipefail -c "
  for b in /app/usr/bin/7m /app/usr/bin/m7-mcp; do
    echo \"-- \$(basename \$b): \$(stat -c %s \$b) bytes; \$(file -b \$b | cut -d, -f1-2)\"
    echo 'NEEDED:' \$($READELF -d \$b | sed -n 's/.*Shared library: \[\(.*\)\]/\1/p' | tr '\n' ' ')
    echo 'glibc floor:' \$($OBJDUMP -T \$b | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -n1)
    if [ -n '$LDD' ]; then $LDD \$b | sed 's/^/  /'; else echo '  (ldd: not available for a foreign architecture)'; fi
  done
" | tee "$OUT/libs.txt"
fi

echo "== AppDir ready: $APPDIR ($(du -sh "$APPDIR" | cut -f1))"

echo "== 4. AppImage"
if [ -z "${APPIMAGETOOL:-}" ]; then
  echo "APPIMAGETOOL is not set: stopping after the AppDir."
  echo "To make dist/linux-$ARCH/7m-$VERSION-linux-$ARCH.AppImage, get appimagetool for your"
  echo "machine yourself and run: APPIMAGETOOL=/path/to/appimagetool $0 $ARCH"
  exit 0
fi
if [ ! -x "$APPIMAGETOOL" ]; then
  echo "APPIMAGETOOL=$APPIMAGETOOL is not an executable file" >&2
  exit 1
fi
ARCH="$ARCH" "$APPIMAGETOOL" ${APPIMAGETOOL_ARGS:-} "$APPDIR" "$OUT/7m-$VERSION-linux-$ARCH.AppImage"
du -sh "$OUT/7m-$VERSION-linux-$ARCH.AppImage"
