#!/bin/sh
# Bake both folders of scene bricks with everything but each baker's own input folder shut to
# it, and no network: what is in osm/ and open/ then came from there and nowhere else.
# With a set to compare (OUT_DIR of an ordinary bake), the two must be the same bytes.
#   scripts/bake-shut-in.sh OUT_DIR FOR_OSM FOR_OPEN [COMPARE_DIR]
# macOS only (sandbox-exec). It builds the two programs first.
set -eu
[ $# -ge 3 ] || { sed -n '2,7p' "$0"; exit 2; }
here=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$1"
out=$(cd "$1" && pwd -P); osm=$(cd "$2" && pwd -P); open=$(cd "$3" && pwd -P)
cd "$here"
cargo build --release -p m7-osm -p m7-open
bin=$(cd "${CARGO_TARGET_DIR:-target}/release" && pwd -P)
shut() { # BAKER INPUT, then what to run
    baker=$1 input=$2; shift 2
    /usr/bin/sandbox-exec -p "(version 1)(allow default)(deny network*)
        (deny file-read-data (subpath \"/Users\") (subpath \"/Volumes\") (subpath \"/private\"))
        (allow file-read-data (subpath \"$input\") (subpath \"$out\") (literal \"$bin/$baker\"))" "$@"
}
# (first that the door is shut: neither may read the other's list)
if shut m7-osm "$osm" /bin/cat "$open/sources.txt" >/dev/null 2>&1 ||
    shut m7-open "$open" /bin/cat "$osm/sources.txt" >/dev/null 2>&1; then
    echo "bake-shut-in: the other folder can be read, nothing baked" >&2
    exit 1
fi
shut m7-osm "$osm" "$bin/m7-osm" "$out" "$osm"
shut m7-open "$open" "$bin/m7-open" "$out" "$open"
if [ $# -ge 4 ]; then
    diff -r "$4/osm" "$out/osm"
    diff -r "$4/open" "$out/open"
    echo "the same bytes as $4"
fi
