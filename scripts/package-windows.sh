#!/usr/bin/env bash
# Build 7m for 64-bit Windows and package it as
# dist/7m-<version>-windows-x86_64.zip (a folder with 7m.exe, m7-mcp.exe, the scene
# bricks and the documents; unzip anywhere and run 7m.exe).
#
#   scripts/package-windows.sh
#
# On Windows (Git Bash, as in the release workflow): a native MSVC build with the C
# runtime linked in, so the package needs no redistributable.
# On macOS or Linux: a cross build with MinGW-w64 (x86_64-w64-mingw32-gcc on the PATH and
# `rustup target add x86_64-pc-windows-gnu`). That build cannot be run here; the release
# package is the one the workflow makes and self-tests on Windows.
#
# The world's scene bricks come from scripts/fetch-bricks.sh (packaging/bricks.txt).
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$(pwd)
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
NAME="7m-$VERSION-windows-x86_64"
OUT="$ROOT/dist/windows-x86_64"
STAGE="$OUT/$NAME"
ZIP="$ROOT/dist/$NAME.zip"

export CARGO_TARGET_DIR="$ROOT/target/package-windows"
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*)
    TRIPLE=x86_64-pc-windows-msvc
    # Source paths in panic messages without the builder's folders.
    export RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+crt-static --remap-path-prefix=$(cygpath -w "$ROOT")=. --remap-path-prefix=$(cygpath -w "$HOME")=~"
    ;;
  *)
    TRIPLE=x86_64-pc-windows-gnu
    command -v x86_64-w64-mingw32-gcc >/dev/null || {
      echo "x86_64-w64-mingw32-gcc not found: install MinGW-w64 (macOS: brew install mingw-w64)" >&2
      exit 1
    }
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
    export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~ --remap-path-prefix=$ROOT=."
    ;;
esac

echo "== build (release, $TRIPLE)"
cargo build --release --locked --target "$TRIPLE" -p m7-app -p m7-mcp
BIN="$CARGO_TARGET_DIR/$TRIPLE/release"

echo "== scene bricks"
scripts/fetch-bricks.sh

echo "== stage"
rm -rf "$OUT" "$ZIP"
mkdir -p "$STAGE/assets/world"
cp "$BIN/7m.exe" "$BIN/m7-mcp.exe" "$STAGE/"
cp -R assets/world/v12 "$STAGE/assets/world/"

# The cars, read by the game from assets/cars/ beside it.
cp -R assets/cars "$STAGE/assets/"
# Where the parking lot stands, for its pictures without a set of bricks, read by the game from assets/metadata/ beside it.
mkdir -p "$STAGE/assets/metadata/"
cp -R assets/metadata/grounds "$STAGE/assets/metadata/"
cp README.md CHANGELOG.md LICENSE-MIT LICENSE-APACHE SCENE-LICENCE.md "$STAGE/"
# The launchers and the how-to for people who just want to play (packaging/windows/, kept
# with LF in the repository; Windows line endings in the package).
for f in packaging/windows/*.bat packaging/windows/*.txt; do
  awk '{ sub(/\r$/, ""); printf "%s\r\n", $0 }' "$f" > "$STAGE/$(basename "$f")"
done

if [ "$TRIPLE" = x86_64-pc-windows-gnu ]; then
  # A cross build must not need DLLs that Windows does not ship.
  echo "DLLs needed by 7m.exe:"
  x86_64-w64-mingw32-objdump -p "$STAGE/7m.exe" | sed -n 's/.*DLL Name: /  /p' | sort -u
  if x86_64-w64-mingw32-objdump -p "$STAGE/7m.exe" "$STAGE/m7-mcp.exe" | grep -qiE 'DLL Name: (libgcc|libstdc|libwinpthread)'; then
    echo "the build depends on MinGW runtime DLLs, which are not in the package" >&2
    exit 1
  fi
fi

echo "== zip"
if command -v zip >/dev/null 2>&1; then
  (cd "$OUT" && zip -qr9 "$ZIP" "$NAME")
else
  (cd "$OUT" && 7z a -tzip -mx=9 "$(cygpath -w "$ZIP")" "$NAME" >/dev/null)
fi

echo "== done"
du -sh "$STAGE" "$ZIP"
