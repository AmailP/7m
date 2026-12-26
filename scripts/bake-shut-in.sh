#!/bin/sh
# Bake both folders of scene bricks, each with every other folder of data shut to its baker and
# no network: what is in osm/ and open/ then came from that baker's input and nowhere else.
# Shut is the content of every file under /Users, /Volumes, /private, /opt, /usr/local,
# /Library and /Applications, the other baker's output too; a file's size can still be asked.
# With a set to compare (the OUT_DIR of an ordinary bake), the two must be the same bytes.
#   scripts/bake-shut-in.sh NEW_OUT_DIR FOR_OSM FOR_OPEN [COMPARE_DIR]
# macOS only (sandbox-exec). It builds the two programs first.
set -eu
[ $# -ge 3 ] || { sed -n '2,8p' "$0"; exit 2; }
[ ! -e "$1" ] || { echo "bake-shut-in: $1 is there already" >&2; exit 2; }
here=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$1/for-osm" "$1/for-open"
out=$(cd "$1" && pwd -P); osm=$(cd "$2" && pwd -P); open=$(cd "$3" && pwd -P)
[ $# -lt 4 ] || compare=$(cd "$4" && pwd -P)
cd "$here"
cargo build --release -p m7-osm -p m7-open
bin=$(cd "${CARGO_TARGET_DIR:-target}/release" && pwd -P)
shut() { # BAKER INPUT OUTPUT, then what to run
    baker=$1 input=$2 to=$3; shift 3
    /usr/bin/sandbox-exec -p "(version 1)(allow default)(deny network*)
        (deny file-read-data (subpath \"/Users\") (subpath \"/Volumes\") (subpath \"/private\") (subpath \"/opt\")
            (subpath \"/usr/local\") (subpath \"/Library\") (subpath \"/Applications\"))
        (allow file-read-data (subpath \"$input\") (subpath \"$to\") (literal \"$bin/$baker\"))" "$@"
}
bake() { # BAKER INPUT OUTPUT and what must be shut to it
    # (first that its own list can be read and the others cannot)
    shut "$1" "$2" "$3" /bin/cat "$2/sources.txt" >/dev/null
    for f in "$4" "$here/Cargo.toml"; do
        [ -f "$f" ] || { echo "bake-shut-in: $f: not there to try" >&2; exit 1; }
        if shut "$1" "$2" "$3" /bin/cat "$f" >/dev/null 2>&1; then
            echo "bake-shut-in: $1 can read $f, nothing baked" >&2
            exit 1
        fi
    done
    shut "$1" "$2" "$3" "$bin/$1" "$3" "$2"
}
bake m7-osm "$osm" "$out/for-osm" "$open/sources.txt"
bake m7-open "$open" "$out/for-open" "$osm/sources.txt"
if shut m7-open "$open" "$out/for-open" /bin/cat "$out/for-osm/osm/LICENCE.txt" >/dev/null 2>&1; then
    echo "bake-shut-in: m7-open could read osm/" >&2
    exit 1
fi
mv "$out/for-osm/osm" "$out/for-open/open" "$out/"
rmdir "$out/for-osm" "$out/for-open"
if [ $# -ge 4 ]; then
    diff -r "$compare/osm" "$out/osm"
    diff -r "$compare/open" "$out/open"
    echo "the same bytes as $4"
fi
