#!/usr/bin/env bash
# Bake the made-up area (tools/made-up-area) with both bakers, once with its rule files and once with
# rule files that hold no rule, join both and hold them to expected.json. The first set also gets the
# village's start (tools/made-up-area/metadata) and the overrides of the repository
# (assets/overrides) with the area's own among them, a tower in the place of a house
# (tools/made-up-area/overrides); the second neither, and the game's check passes on both. A copy of the first without the
# area's colours of the ground (overrides/ours/hill.ron) shows what they alone change. The programs, the game's reader among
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
cargo build --release -p m7-scene --bin m7-metadata --bin m7-overrides
cargo build --release -p m7-app --bin 7m
cargo test --release --no-run -p m7-scene --test paving
cargo test --release --no-run -p m7-app
bin=${CARGO_TARGET_DIR:-target}/release
at=tools/made-up-area lists=tools/made-up-area/lists

echo '{"drawn_from": "nothing: no rule", "elements": []}' > "$tmp/osm-edits.json"
echo '(drawn_from: "nothing: no rule", areas: [], platforms: [])' > "$tmp/open-rules.ron"
for set in told plain; do
  rules=$lists; [ "$set" = told ] || rules=$tmp
  mkdir "$tmp/$set"
  "$bin/m7-osm" "$tmp/$set" "$at/osm" "$lists/osm.txt" "$lists/osm-sources.ron" "$rules/osm-edits.json"
  "$bin/m7-open" "$tmp/$set" "$at/open" "$lists/open.txt" "$lists/open-sources.ron" "$rules/open-rules.ron"
done
"$bin/m7-metadata" "$tmp/told" "$at/metadata"
cp -R assets/overrides "$tmp/overrides"
cp -R "$at/overrides/." "$tmp/overrides"
"$bin/m7-overrides" list "$tmp/overrides"
"$bin/m7-overrides" put "$tmp/overrides" "$tmp/told"
cp -R "$tmp/told" "$tmp/uncoloured"
rm "$tmp/overrides/ours/hill.ron"
"$bin/m7-overrides" list "$tmp/overrides"
"$bin/m7-overrides" put "$tmp/overrides" "$tmp/uncoloured"
export M7_MADE_UP=$tmp/told M7_MADE_UP_PLAIN=$tmp/plain M7_MADE_UP_UNCOLOURED=$tmp/uncoloured M7_HOME=$tmp/home
for set in told plain uncoloured; do "$bin/7m" --check-bricks "$tmp/$set"; done
cargo test --release -p m7-scene --test paving -- --ignored an_area_of_files_alone
cargo test --release -p m7-app -- --ignored a_place_starts_where_its_file_says a_landmark_stands_in_the_made_up_village the_made_up_meadow_is_blue the_made_up_village_has_its_trees the_made_up_village_has_its_yard
M7_WORLD=$tmp/told cargo test --release -p m7-app -- --ignored every_selector_of_a_set_finds_its_thing
