#!/usr/bin/env bash
# Build the web version of 7m into web/dist/ (see docs/developing.md, "Web build").
#
#   web/build.sh                 release wasm + the tusa-cefalu scene
#   SCENES="" web/build.sh       the parking lot only
#   WASM_OPT=0 web/build.sh      skip wasm-opt even when it is installed
#
# Needs: rustup target add wasm32-unknown-unknown, and wasm-bindgen-cli at the version of
# the wasm-bindgen crate in Cargo.lock (the script says which). wasm-opt (binaryen) is
# used when it is on the PATH. Scene files come from $M7_SCENES or assets/scenes/.
set -euo pipefail
cd "$(dirname "$0")/.."

OUT=web/dist
TARGET_DIR=${CARGO_TARGET_DIR:-target}
SCENES=${SCENES-tusa-cefalu}
SCENE_DIR=${M7_SCENES:-assets/scenes}

want=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/"/, "", $3); print $3; exit }' Cargo.lock)
have=$(wasm-bindgen --version 2>/dev/null | awk '{ print $2 }' || true)
if [ "$have" != "$want" ]; then
    echo "web/build.sh: needs wasm-bindgen-cli $want (found: ${have:-none})." >&2
    echo "  cargo install wasm-bindgen-cli --version $want --locked" >&2
    exit 1
fi

# (Source paths in the binary's log and panic messages: relative to the workspace and
# the cargo home, not the builder's home folder.)
RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$PWD=. --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$HOME=~" \
    cargo build --release --target wasm32-unknown-unknown -p m7-app --bin 7m

rm -rf "$OUT"
mkdir -p "$OUT/assets/scenes"
wasm-bindgen --target web --no-typescript --out-dir "$OUT" --out-name 7m \
    "$TARGET_DIR/wasm32-unknown-unknown/release/7m.wasm"

if [ "${WASM_OPT:-1}" != 0 ] && command -v wasm-opt > /dev/null; then
    echo "wasm-opt -O3 ..."
    wasm-opt -O3 --enable-bulk-memory --enable-nontrapping-float-to-int \
        --enable-sign-ext --enable-mutable-globals --enable-reference-types \
        "$OUT/7m_bg.wasm" -o "$OUT/7m_bg.opt.wasm"
    mv "$OUT/7m_bg.opt.wasm" "$OUT/7m_bg.wasm"
fi

cp web/index.html "$OUT/"
for s in $SCENES; do
    if [ -f "$SCENE_DIR/$s.m7scene" ]; then
        cp "$SCENE_DIR/$s.m7scene" "$OUT/assets/scenes/"
    else
        echo "web/build.sh: $SCENE_DIR/$s.m7scene not found; ?scene=$s will fall back to the lot" >&2
    fi
done
cp SCENE-LICENCE.md "$OUT/"

size() { wc -c < "$1" | tr -d ' '; }
w="$OUT/7m_bg.wasm"
echo "web/dist ready: 7m_bg.wasm $(size "$w") bytes, gzip $(gzip -9c "$w" | wc -c | tr -d ' ')$(
    command -v brotli > /dev/null && echo ", brotli $(brotli -c "$w" | wc -c | tr -d ' ')")"
echo "try it: python3 -m http.server 8080 --directory $OUT   (then open http://localhost:8080/)"
