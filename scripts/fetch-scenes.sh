#!/usr/bin/env bash
# Put the baked scene pack listed in packaging/scenes.txt into assets/scenes/.
#
#   scripts/fetch-scenes.sh
#
# A file that is already there with the right SHA-256 is kept. A file that is there with
# another sum (your own bake) is never overwritten: the script stops and says so.
# Needs: curl, and sha256sum or shasum.
set -euo pipefail

cd "$(dirname "$0")/.."
LIST=packaging/scenes.txt
BASE=$(sed -n 's/^base *= *//p' "$LIST" | head -n1)
[ -n "$BASE" ] || { echo "$LIST has no 'base = URL' line" >&2; exit 1; }

sum() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -c1-64
}

mkdir -p assets/scenes
grep -E '^[0-9a-f]{64}  ' "$LIST" | while read -r want name; do
  f="assets/scenes/$name"
  if [ -f "$f" ]; then
    if [ "$(sum "$f")" = "$want" ]; then
      echo "ok       $name"
      continue
    fi
    echo "$f is not the file pinned in $LIST (your own bake?)." >&2
    echo "Move it away to fetch the pinned one, or update $LIST." >&2
    exit 1
  fi
  echo "fetching $name"
  curl -fsSL --retry 3 -o "$f.part" "$BASE/$name"
  if [ "$(sum "$f.part")" != "$want" ]; then
    rm -f "$f.part"
    echo "$name: SHA-256 does not match $LIST" >&2
    exit 1
  fi
  mv "$f.part" "$f"
done
