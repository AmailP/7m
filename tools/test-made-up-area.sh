#!/usr/bin/env bash
# Bake the made-up area (tools/made-up-area) with both bakers, once with its rule files and once with
# rule files that hold no rule, join both and hold them to expected.json. The first set also gets the
# village's start (tools/made-up-area/metadata), the second none. The programs, the game's reader among
# them, are built first and are the same files for both.
#
#   tools/test-made-up-area.sh
#
# Writes in a temporary folder and in cargo's target alone; no network but cargo's own.
set -euo pipefail

cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "${tmp:?}"' EXIT
cargo build --release -p m7-osm -p m7-open
cargo build --release -p m7-scene --bin m7-metadata
cargo test --release --no-run -p m7-scene --test paving
cargo test --release --no-run -p m7-app
bin=${CARGO_TARGET_DIR:-target}/release
at=tools/made-up-area lists=tools/made-up-area/lists

echo '{"drawn_from": "nothing: no rule", "elements": []}' > "$tmp/osm-edits.json"
echo '(drawn_from: "nothing: no rule", areas: [], platforms: [], paved: [])' > "$tmp/open-rules.ron"
for set in told plain; do
  rules=$lists; [ "$set" = told ] || rules=$tmp
  mkdir "$tmp/$set"
  "$bin/m7-osm" "$tmp/$set" "$at/osm" "$lists/osm.txt" "$lists/osm-sources.ron" "$rules/osm-edits.json"
  "$bin/m7-open" "$tmp/$set" "$at/open" "$lists/open.txt" "$lists/open-sources.ron" "$rules/open-rules.ron"
done
"$bin/m7-metadata" "$tmp/told" "$at/metadata"
export M7_MADE_UP=$tmp/told M7_MADE_UP_PLAIN=$tmp/plain M7_HOME=$tmp/home
cargo test --release -p m7-scene --test paving -- --ignored an_area_of_files_alone
cargo test --release -p m7-app -- --ignored a_place_starts_where_its_file_says
