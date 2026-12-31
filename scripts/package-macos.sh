#!/usr/bin/env bash
# Build 7m for the host architecture and package it as dist/7m.app and
# dist/7m-<version>-macos-<arch>.dmg: ad-hoc signed, or signed with a Developer ID and
# notarised when the variables below are set.
#
#   scripts/package-macos.sh            build, bundle, sign, make the dmg
#
#   M7_SIGN_IDENTITY     a Developer ID Application identity in the keychain (its name or
#                        hash): signs the app (hardened runtime) and the dmg with it
#   M7_NOTARY_PROFILE    a notarytool keychain profile: notarises and staples the app and
#                        the dmg (needs M7_SIGN_IDENTITY)
#   M7_NOTARY_KEYCHAIN   the keychain holding that profile, if not the login keychain
#
# Needs: Rust (cargo), Xcode command line tools (codesign, hdiutil, notarytool, stapler).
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

echo "== bundle"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN/7m" "$APP/Contents/MacOS/7m"
cp "$BIN/m7-mcp" "$APP/Contents/MacOS/m7-mcp"
# The icon (CFBundleIconFile below): Finder shows it, and the Dock while the game runs.
cp assets/7m.icns "$APP/Contents/Resources/7m.icns"
cp README.md CHANGELOG.md LICENSE-MIT LICENSE-APACHE SCENE-LICENCE.md "$APP/Contents/Resources/"
# The world's scene bricks (assets/world/v12), read by the game from Resources/world/.
scripts/fetch-bricks.sh
mkdir -p "$APP/Contents/Resources/world"
cp -R assets/world/v12 "$APP/Contents/Resources/world/"

# The cars (assets/cars), read by the game from Resources/cars/.
cp -R assets/cars "$APP/Contents/Resources/"
# Where the parking lot stands, for its pictures without a set of bricks, read by the game from Resources/metadata/.
mkdir -p "$APP/Contents/Resources/metadata/"
cp -R assets/metadata/grounds "$APP/Contents/Resources/metadata/"
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>7m</string>
  <key>CFBundleDisplayName</key><string>7m</string>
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

if [ -n "${M7_SIGN_IDENTITY:-}" ]; then
  echo "== sign (Developer ID: $M7_SIGN_IDENTITY)"
  # Notarisation wants the hardened runtime and a secure timestamp on every executable.
  # Nested code first, then the bundle (no --deep: it signs nested code with the bundle's
  # options, which Apple advises against). The game needs no entitlements: no JIT, no
  # unsigned libraries, no microphone (audio output needs none).
  codesign --force --options runtime --timestamp -s "$M7_SIGN_IDENTITY" \
    "$APP/Contents/MacOS/m7-mcp"
  codesign --force --options runtime --timestamp -s "$M7_SIGN_IDENTITY" "$APP"
else
  echo "== sign (ad hoc)"
  codesign --force --deep -s - "$APP"
fi
codesign --verify --deep --strict "$APP"

make_dmg() {
  local stage
  stage=$(mktemp -d)
  cp -R "$APP" "$stage/"
  ln -s /Applications "$stage/Applications"
  rm -f "$DMG"
  # hdiutil fails now and then with "Resource busy" while something (on GitHub's macOS
  # runners, the system's own file scanning) still holds the files just written: seen on
  # the second dmg of a notarising run. Tried up to five times, 10 s apart; the last
  # failure stops the script.
  local try=1
  until hdiutil create -volname "7m $VERSION" -srcfolder "$stage" -fs HFS+ -format UDZO -ov "$DMG" >/dev/null; do
    if [ "$try" -ge 5 ]; then rm -rf "$stage"; echo "hdiutil create failed $try times" >&2; exit 1; fi
    echo "hdiutil create failed (try $try), again in 10 s" >&2
    try=$((try + 1))
    sleep 10
  done
  rm -rf "$stage"
  if [ -n "${M7_SIGN_IDENTITY:-}" ]; then
    codesign --force --timestamp -s "$M7_SIGN_IDENTITY" "$DMG"
  fi
  hdiutil verify "$DMG" >/dev/null
}

echo "== dmg"
make_dmg

# Submits a file to Apple's notary service and waits; stops the run, with Apple's log, if
# it is not accepted. The credentials are a notarytool keychain profile
# (`xcrun notarytool store-credentials`), in the login keychain or in M7_NOTARY_KEYCHAIN.
notarise() {
  local name out id rc=0
  name=$(basename "$1")
  out="$DIST/notary-$name.json"
  set -- "$1" --keychain-profile "$M7_NOTARY_PROFILE"
  if [ -n "${M7_NOTARY_KEYCHAIN:-}" ]; then set -- "$@" --keychain "$M7_NOTARY_KEYCHAIN"; fi
  # Its exit status is kept, not left to `set -e`: a rejection or a timeout goes on to the
  # log below instead of stopping the script on this line.
  xcrun notarytool submit "$@" --wait --timeout 20m --output-format json | tee "$out" || rc=$?
  echo
  if [ "$rc" -ne 0 ] || ! grep -q '"status" *: *"Accepted"' "$out"; then
    id=$(sed -n 's/.*"id" *: *"\([^"]*\)".*/\1/p' "$out" | head -n1)
    if [ -n "$id" ]; then shift; xcrun notarytool log "$id" "$@" >&2 || true; fi
    echo "notarisation of $name was not accepted" >&2
    exit 1
  fi
}

if [ -n "${M7_NOTARY_PROFILE:-}" ]; then
  [ -n "${M7_SIGN_IDENTITY:-}" ] || { echo "M7_NOTARY_PROFILE needs M7_SIGN_IDENTITY" >&2; exit 1; }
  echo "== notarise (profile $M7_NOTARY_PROFILE)"
  # Two submissions, so both the app and the dmg carry a stapled ticket and Gatekeeper
  # accepts either offline: the app (as a zip, the form the service takes) is notarised and
  # stapled, then the dmg is made again around the stapled app, notarised and stapled.
  ZIP="$DIST/7m-notarise.zip"
  ditto -c -k --keepParent "$APP" "$ZIP"
  trap 'rm -f "$ZIP"' EXIT
  notarise "$ZIP"
  rm -f "$ZIP"
  trap - EXIT
  xcrun stapler staple "$APP"
  make_dmg
  notarise "$DMG"
  xcrun stapler staple "$DMG"
  xcrun stapler validate "$APP"
  xcrun stapler validate "$DMG"
  spctl --assess --type execute -v "$APP"
  spctl --assess --type open --context context:primary-signature -v "$DMG"
fi

echo "== done"
du -sh "$APP" "$DMG"
