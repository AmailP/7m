#!/usr/bin/env bash
# Build 7m for the host architecture and package it as dist/7m.app and
# dist/7m-<version>-macos-<arch>.dmg (ad-hoc signed, not notarised).
#
#   scripts/package-macos.sh            build, bundle, sign, make the dmg
#
# Needs: Rust (cargo), Xcode command line tools (sips, iconutil, codesign, hdiutil).
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$(pwd)
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
case "$(uname -m)" in
  arm64) ARCH=arm64 ;;
  x86_64) ARCH=x86_64 ;;
  *) echo "unsupported architecture: $(uname -m)" >&2; exit 1 ;;
esac
DIST="$ROOT/dist"
APP="$DIST/7m.app"
DMG="$DIST/7m-$VERSION-macos-$ARCH.dmg"

echo "== build (release, $ARCH)"
# Own target dir, and source paths in panic messages without the builder's home folder.
export CARGO_TARGET_DIR="$ROOT/target/package-macos"
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~ --remap-path-prefix=$ROOT=."
cargo build --release --locked -p m7-app -p m7-mcp
BIN="$CARGO_TARGET_DIR/release"

echo "== icon"
if [ ! -f assets/icon-1024.png ]; then
  cargo run -q --release --locked -p m7-app --example make_icon -- assets/icon-1024.png 1024
fi
ICONSET=$(mktemp -d)/7m.iconset
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z "$s" "$s" assets/icon-1024.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z "$d" "$d" assets/icon-1024.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o assets/7m.icns
rm -rf "$(dirname "$ICONSET")"

echo "== bundle"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN/7m" "$APP/Contents/MacOS/7m"
cp "$BIN/m7-mcp" "$APP/Contents/MacOS/m7-mcp"
cp assets/7m.icns "$APP/Contents/Resources/7m.icns"
cp README.md CHANGELOG.md LICENSE-MIT LICENSE-APACHE SCENE-LICENCE.md "$APP/Contents/Resources/"
# The scene pack (packaging/scenes.txt), read by the game from Resources/scenes/.
scripts/fetch-scenes.sh
mkdir -p "$APP/Contents/Resources/scenes"
grep -E '^[0-9a-f]{64}  ' packaging/scenes.txt | while read -r _ name; do
  cp "assets/scenes/$name" "$APP/Contents/Resources/scenes/"
done
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>7m</string>
  <key>CFBundleDisplayName</key><string>7m: Parking Lot Drift</string>
  <key>CFBundleIdentifier</key><string>io.github.baol.m7</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleExecutable</key><string>7m</string>
  <key>CFBundleIconFile</key><string>7m</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.games</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>Copyright (c) 2026 the 7m authors. MIT OR Apache-2.0.</string>
</dict>
</plist>
EOF
plutil -lint "$APP/Contents/Info.plist" >/dev/null

echo "== sign (ad hoc)"
codesign --force --deep -s - "$APP"
codesign --verify --deep --strict "$APP"

echo "== dmg"
STAGE=$(mktemp -d)
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
rm -f "$DMG"
hdiutil create -volname "7m $VERSION" -srcfolder "$STAGE" -fs HFS+ -format UDZO -ov "$DMG" >/dev/null
rm -rf "$STAGE"
hdiutil verify "$DMG" >/dev/null

echo "== done"
du -sh "$APP" "$DMG"
