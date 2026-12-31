#!/usr/bin/env bash
# Build 7m for iOS and bundle it as an app (no Xcode project: winit starts the UIKit
# application from the plain binary).
#
#   scripts/package-ios.sh            device build: dist/ios/7m.app, and with signing
#                                     settings also dist/7m-<version>-ios.ipa
#   scripts/package-ios.sh sim        simulator build: dist/ios-sim/7m.app (ad-hoc signed)
#
# Device signing (both needed, else the app is left unsigned):
#   M7_IOS_IDENTITY   codesign identity, e.g. "Apple Development: Name (TEAMID)"
#   M7_IOS_PROFILE    path to a .mobileprovision for the bundle id (or a wildcard one)
#   M7_IOS_BUNDLE_ID  bundle id (default io.github.baol.m7)
#
# Needs: macOS with Xcode (xcrun, sips, codesign, plutil, security), Rust with the target
# (`rustup target add aarch64-apple-ios`, or `aarch64-apple-ios-sim` / `x86_64-apple-ios`
# for the simulator).
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$(pwd)
KIND=${1:-device}
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
BUNDLE_ID=${M7_IOS_BUNDLE_ID:-io.github.baol.m7}
# iOS 14: the first with `UILaunchScreen` in Info.plist (full screen without a storyboard).
export IPHONEOS_DEPLOYMENT_TARGET=14.0
case "$KIND" in
  device)
    TARGET=aarch64-apple-ios PLATFORM=iPhoneOS DIST="$ROOT/dist/ios" ;;
  sim)
    case "$(uname -m)" in
      arm64) TARGET=aarch64-apple-ios-sim ;;
      x86_64) TARGET=x86_64-apple-ios ;;
      *) echo "unsupported architecture: $(uname -m)" >&2; exit 1 ;;
    esac
    PLATFORM=iPhoneSimulator DIST="$ROOT/dist/ios-sim" ;;
  *) echo "usage: $0 [device|sim]" >&2; exit 1 ;;
esac
APP="$DIST/7m.app"

echo "== build (release, $TARGET)"
export CARGO_TARGET_DIR="$ROOT/target/package-ios"
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~ --remap-path-prefix=$ROOT=."
cargo build --release --locked --target "$TARGET" -p m7-app --bin 7m
BIN="$CARGO_TARGET_DIR/$TARGET/release/7m"

echo "== bundle"
rm -rf "$APP"
mkdir -p "$APP"
cp "$BIN" "$APP/7m"
# iOS 27 stops an app at launch when it was linked against the iOS 27 SDK and does not use
# the UIScene life cycle, which winit 0.30 (under Bevy) does not. Until it does, the binary
# is stamped as built with an earlier SDK (18.0), which the check leaves alone, so the system
# runs it the old way: tried on an iPad with iOS 27 (2026-12-16). An App Store build would
# need the real UIScene work. M7_IOS_SDK_STAMP=0 leaves the binary as linked.
if [ "${M7_IOS_SDK_STAMP:-1}" != 0 ]; then
  VT_PLATFORM=ios
  [ "$KIND" = sim ] && VT_PLATFORM=iossim
  xcrun vtool -set-build-version "$VT_PLATFORM" "$IPHONEOS_DEPLOYMENT_TARGET" 18.0 -replace \
    -output "$APP/7m.stamped" "$APP/7m"
  mv "$APP/7m.stamped" "$APP/7m"
fi
cp README.md CHANGELOG.md LICENSE-MIT LICENSE-APACHE SCENE-LICENCE.md "$APP/"

# Icon: PNGs at the bundle root, named in CFBundleIcons (no asset catalog).
# iOS draws the rounded corners itself and wants an opaque square: the full-bleed picture.
icon() { sips -z "$1" "$1" assets/icon-fullbleed-1024.png --out "$APP/$2" >/dev/null; }
icon 120 AppIcon60x60@2x.png
icon 180 AppIcon60x60@3x.png
icon 152 AppIcon76x76@2x~ipad.png
icon 167 AppIcon83.5x83.5@2x~ipad.png

# The world's scene bricks (assets/world/v12): the game finds `assets/world/` next to its binary.
scripts/fetch-bricks.sh
mkdir -p "$APP/assets/world"
cp -R assets/world/v12 "$APP/assets/world/"
# The cars (assets/cars), found the same way.
cp -R assets/cars "$APP/assets/"
# Where the parking lot stands, for its pictures without a set of bricks, found the same way.
mkdir -p "$APP/assets/metadata/"
cp -R assets/metadata/grounds "$APP/assets/metadata/"

cat > "$APP/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>7m</string>
  <key>CFBundleDisplayName</key><string>7m</string>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleExecutable</key><string>7m</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleSupportedPlatforms</key><array><string>$PLATFORM</string></array>
  <key>MinimumOSVersion</key><string>$IPHONEOS_DEPLOYMENT_TARGET</string>
  <key>UIDeviceFamily</key><array><integer>1</integer><integer>2</integer></array>
  <key>UIRequiredDeviceCapabilities</key><array><string>arm64</string><string>metal</string></array>
  <key>UILaunchScreen</key><dict/>
  <key>UIRequiresFullScreen</key><true/>
  <key>UIStatusBarHidden</key><true/>
  <key>UISupportedInterfaceOrientations</key>
  <array><string>UIInterfaceOrientationLandscapeLeft</string><string>UIInterfaceOrientationLandscapeRight</string></array>
  <key>UISupportedInterfaceOrientations~ipad</key>
  <array><string>UIInterfaceOrientationLandscapeLeft</string><string>UIInterfaceOrientationLandscapeRight</string></array>
  <!-- Documents/7m (setups, telemetry, notes) shows in the Files app. -->
  <key>UIFileSharingEnabled</key><true/>
  <key>LSSupportsOpeningDocumentsInPlace</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.racing-games</string>
  <key>CFBundleIcons</key>
  <dict><key>CFBundlePrimaryIcon</key><dict><key>CFBundleIconFiles</key>
    <array><string>AppIcon60x60</string></array></dict></dict>
  <key>CFBundleIcons~ipad</key>
  <dict><key>CFBundlePrimaryIcon</key><dict><key>CFBundleIconFiles</key>
    <array><string>AppIcon60x60</string><string>AppIcon76x76</string><string>AppIcon83.5x83.5</string></array></dict></dict>
  <key>NSHumanReadableCopyright</key><string>Copyright (c) 2026 the 7m authors. MIT OR Apache-2.0.</string>
</dict>
</plist>
EOF
plutil -lint "$APP/Info.plist" >/dev/null

if [ "$KIND" = sim ]; then
  echo "== sign (ad hoc)"
  codesign --force -s - "$APP"
  echo "== done"
  du -sh "$APP"
  echo "install: xcrun simctl install booted '$APP' && xcrun simctl launch booted $BUNDLE_ID"
  exit 0
fi

if [ -z "${M7_IOS_IDENTITY:-}" ] || [ -z "${M7_IOS_PROFILE:-}" ]; then
  echo "== not signed (set M7_IOS_IDENTITY and M7_IOS_PROFILE to sign and make the ipa)"
  du -sh "$APP"
  exit 0
fi

echo "== sign ($M7_IOS_IDENTITY)"
cp "$M7_IOS_PROFILE" "$APP/embedded.mobileprovision"
ENT=$(mktemp)
trap 'rm -f "$ENT"' EXIT
security cms -D -i "$M7_IOS_PROFILE" | plutil -extract Entitlements xml1 -o "$ENT" -
# A wildcard profile grants `TEAMID.*`; the app must be signed for `TEAMID.<bundle id>`.
APP_ID=$(/usr/libexec/PlistBuddy -c 'Print :application-identifier' "$ENT")
case "$APP_ID" in
  *.\*) /usr/libexec/PlistBuddy -c "Set :application-identifier ${APP_ID%\*}$BUNDLE_ID" "$ENT" ;;
  *."$BUNDLE_ID") ;;
  *) echo "profile is for $APP_ID, not $BUNDLE_ID (set M7_IOS_BUNDLE_ID)" >&2; exit 1 ;;
esac
codesign --force -s "$M7_IOS_IDENTITY" --entitlements "$ENT" "$APP"
codesign --verify --strict "$APP"

echo "== ipa"
IPA="$ROOT/dist/7m-$VERSION-ios.ipa"
STAGE=$(mktemp -d)
mkdir -p "$STAGE/Payload"
cp -R "$APP" "$STAGE/Payload/"
rm -f "$IPA"
(cd "$STAGE" && zip -qry "$IPA" Payload)
rm -rf "$STAGE"

echo "== done"
du -sh "$APP" "$IPA"
echo "install: xcrun devicectl device install app --device <device id> '$APP'"
