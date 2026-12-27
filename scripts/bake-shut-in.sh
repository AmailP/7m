#!/bin/sh
# Bake both folders of scene bricks, each with every other folder of data shut to its baker and
# no network: what is in osm/ and open/ then came from that baker's input and nowhere else.
# Shut is the content of every file under /Users, /Volumes, /private, /opt, /usr/local,
# /Library and /Applications but its input, its list, its sources' description
# and its rules (packaging/inputs/), the other baker's output too; a file's size can still be asked.
# With a set to compare (the OUT_DIR of an ordinary bake), the two must be the same bytes.
#   scripts/bake-shut-in.sh NEW_OUT_DIR OSM_SOURCES OPEN_SOURCES [COMPARE_DIR]
# macOS only (sandbox-exec). It builds the two programs first.
set -eu
[ $# -ge 3 ] || { sed -n '2,9p' "$0"; exit 2; }
[ ! -e "$1" ] || { echo "bake-shut-in: $1 is there already" >&2; exit 2; }
here=$(cd "$(dirname "$0")/.." && pwd -P)
mkdir -p "$1/by-osm" "$1/by-open"
out=$(cd "$1" && pwd -P); osm=$(cd "$2" && pwd -P); open=$(cd "$3" && pwd -P)
[ $# -lt 4 ] || compare=$(cd "$4" && pwd -P)
cd "$here"
cargo build --release -p m7-osm -p m7-open
bin=$(cd "${CARGO_TARGET_DIR:-target}/release" && pwd -P)
lists=$here/packaging/inputs
rules() { # the kind: its rule file
    case $1 in osm) echo "$lists/osm-edits.json" ;; open) echo "$lists/open-rules.ron" ;; esac
}
shut() { # BAKER INPUT OUTPUT, then what to run
    baker=$1 input=$2 to=$3 kind=${1#m7-}; shift 3
    /usr/bin/sandbox-exec -p "(version 1)(allow default)(deny network*)
        (deny file-read-data (subpath \"/Users\") (subpath \"/Volumes\") (subpath \"/private\") (subpath \"/opt\")
            (subpath \"/usr/local\") (subpath \"/Library\") (subpath \"/Applications\"))
        (allow file-read-data (subpath \"$input\") (subpath \"$to\") (literal \"$bin/$baker\")
            (literal \"$lists/$kind.txt\") (literal \"$lists/$kind-sources.ron\")
            (literal \"$(rules "$kind")\"))" "$@"
}
bake() { # BAKER INPUT OUTPUT, the other's input folder and the other's kind, which must be shut to it
    # (first that its own input can be read and what is the other's cannot)
    shut "$1" "$2" "$3" /bin/cat "$2/sources.txt" >/dev/null
    for f in "$4/sources.txt" "$lists/$5.txt" "$lists/$5-sources.ron" "$(rules "$5")" "$here/Cargo.toml"; do
        [ -f "$f" ] || { echo "bake-shut-in: $f: not there to try" >&2; exit 1; }
        if shut "$1" "$2" "$3" /bin/cat "$f" >/dev/null 2>&1; then
            echo "bake-shut-in: $1 can read $f, nothing baked" >&2
            exit 1
        fi
    done
    shut "$1" "$2" "$3" "$bin/$1" "$3" "$2" "$lists/${1#m7-}.txt" "$lists/${1#m7-}-sources.ron" "$(rules "${1#m7-}")"
}
bake m7-osm "$osm" "$out/by-osm" "$open" open
bake m7-open "$open" "$out/by-open" "$osm" osm
if shut m7-open "$open" "$out/by-open" /bin/cat "$out/by-osm/osm/LICENCE.txt" >/dev/null 2>&1; then
    echo "bake-shut-in: m7-open could read osm/" >&2
    exit 1
fi
mv "$out/by-osm/osm" "$out/by-open/open" "$out/"
rmdir "$out/by-osm" "$out/by-open"
if [ $# -ge 4 ]; then
    diff -r "$compare/osm" "$out/osm"
    diff -r "$compare/open" "$out/open"
    echo "the same bytes as $4"
fi
