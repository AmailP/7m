#!/usr/bin/env bash
# Test scripts/fetch-sources.sh against a local web server with made-up files and lists: no
# network, nothing outside a temporary folder.
#
#   tools/test-fetch-sources.sh
#
# Needs bash, curl and python3.
set -euo pipefail

cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
pid=
trap '[ -n "$pid" ] && { kill "$pid"; wait "$pid" || true; } 2>/dev/null; rm -rf "${tmp:?}"' EXIT
fail() { echo "FAIL: $*" >&2; [ ! -f "$tmp/said" ] || cat "$tmp/said" >&2; exit 1; }
pass() { echo "ok   $*"; }

# A checkout of its own with made-up lists, what the server has, and the server.
repo="$tmp/a checkout" web="$tmp/web/sources"
mkdir -p "$repo/scripts" "$repo/packaging/inputs" "$web"
cp scripts/fetch-sources.sh "$repo/scripts/"
sum() { if command -v sha256sum >/dev/null 2>&1; then sha256sum < "$1"; else shasum -a 256 < "$1"; fi | cut -c1-64; }
row() { # osm|open PATH SOURCE LICENCE: its file on the server, its line on the list
  mkdir -p "$web/$1/$(dirname "$2")"
  echo "made up: $1/$2" > "$web/$1/$2"
  printf '%s\t%s\t%s\t%s\t%s\tmade up\n' "$2" "$(sum "$web/$1/$2")" "$(wc -c < "$web/$1/$2" | tr -d ' ')" "$3" "$4" >> "$repo/packaging/inputs/$1.txt"
}
cat > "$repo/packaging/inputs/osm-sources.ron" <<'RON'
[
    (
        name: "A map",
        licence: "ODbL 1.0",
        folders: [
            ("map", "here"),
            ("map", "there"),
        ],
    ),
]
RON
cat > "$repo/packaging/inputs/open-sources.ron" <<'RON'
[
    (
        name: "A lidar",
        licence: "CC BY 4.0",
        folders: [
            ("ground", "here/ground"),
            ("ground", "there/ground"),
        ],
    ),
    (
        name: "A model",
        licence: "Its own",
        folders: [
            ("coarse", "far"),
        ],
    ),
]
RON
for k in osm open; do echo "# a list" > "$repo/packaging/inputs/$k.txt"; done
row osm here/a.json "A map" "ODbL 1.0"
row osm there/a.json "A map" "ODbL 1.0"
row open here/ground/a.tif "A lidar" "CC BY 4.0"
row open here/ground/b.tif "A lidar" "CC BY 4.0"
row open there/ground/a.tif "A lidar" "CC BY 4.0"
row open far/a.tif "A model" "Its own"
python3 -I - "$tmp/web" "$tmp/asked" > "$tmp/port" 2>/dev/null <<'PY' &
import functools, http.server, sys
class Site(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        with open(sys.argv[2], "a") as f:
            f.write(self.path + "\n")
        if self.path.endswith("/endless.tif"):  # no length said, and no end
            self.send_response(200)
            self.end_headers()
            try:
                while True:
                    self.wfile.write(bytes(65536))
            except OSError:
                return
        super().do_GET()
s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Site, directory=sys.argv[1]))
print(s.server_address[1], flush=True)
s.serve_forever()
PY
pid=$!
for _ in $(seq 100); do [ -s "$tmp/port" ] && break; sleep 0.1; done
[ -s "$tmp/port" ] || fail "no server"
export SOURCES_URL="http://127.0.0.1:$(cat "$tmp/port")/sources"
export no_proxy=127.0.0.1

run() { : > "$tmp/asked"; "$repo/scripts/fetch-sources.sh" "$@" > "$tmp/said" 2>&1; }
says() { grep -qF -- "$1" "$tmp/said" || fail "does not say: $1"; }
files() { (cd "$1" && find . -type f | sort | tr '\n' ' '); }
rows() { grep -v '^#' "$1" | cut -f1 | tr '\n' ' '; }

run --list || fail "--list"
says "open  here            2 files"
[ ! -s "$tmp/asked" ] || fail "--list asked the server"
pass "the areas are listed"

d="$tmp/a folder"
run "$d" here || fail "one area"
[ "$(files "$d")" = "./open/far/a.tif ./open/here/ground/a.tif ./open/here/ground/b.tif ./open/sources.txt ./osm/here/a.json ./osm/sources.txt " ] || fail "one area: $(files "$d")"
[ "$(rows "$d/open/sources.txt")" = "here/ground/a.tif here/ground/b.tif far/a.tif " ] || fail "the area's list"
pass "one area, with the coarse model and the list of what is there"

run "$d" || fail "the rest"
says "4 there and right, 2 fetched, 0 missing, 0 wrong"
[ "$(sort "$tmp/asked" | tr '\n' ' ')" = "/sources/open/there/ground/a.tif /sources/osm/there/a.json " ] || fail "asked for: $(cat "$tmp/asked")"
for k in osm open; do
  [ "$(grep -v '^#' "$d/$k/sources.txt")" = "$(grep -v '^#' "$repo/packaging/inputs/$k.txt")" ] || fail "$k: not the whole list"
  for f in $(cd "$web/$k" && find . -type f); do cmp "$web/$k/$f" "$d/$k/$f" || fail "$k: other bytes"; done
done
pass "the rest, and nothing twice"

echo "# mine" >> "$d/open/sources.txt"
run "$d" || fail "all there"
[ ! -s "$tmp/asked" ] || fail "asked again"
grep -q "# mine" "$d/open/sources.txt" || fail "a right list was written again"
pass "all there: nothing asked, nothing written"

mv "$d/osm/here/a.json" "$tmp/moved.json"; echo changed > "$d/open/far/a.tif"
before=$(files "$d")
if run --check "$d"; then fail "--check is content"; fi
says "missing  osm/here/a.json"; says "wrong    open/far/a.tif"
[ ! -s "$tmp/asked" ] && [ "$(files "$d")" = "$before" ] || fail "--check did something"
if run "$d"; then fail "a wrong file on disk passes"; fi
[ "$(cat "$d/open/far/a.tif")" = changed ] && [ -f "$d/osm/here/a.json" ] || fail "a wrong file on disk"
pass "a wrong file on disk is named and left alone"

# What the server has now: of the same size, of another size, larger, and none.
mkdir "$tmp/kept"; cp -R "$web" "$tmp/kept/"
echo "made up: open/here/ground/X.tif" > "$web/open/here/ground/a.tif"
echo short > "$web/open/here/ground/b.tif"
head -c 4000 /dev/zero > "$web/open/there/ground/a.tif"
mv "$web/osm/there/a.json" "$tmp/gone.json"
d2="$tmp/two"
if run "$d2"; then fail "wrong files taken"; fi
says "refused  open/here/ground/a.tif"; says "refused  open/here/ground/b.tif"; says "failed   open/there/ground/a.tif"; says "failed   osm/there/a.json"
[ "$(files "$d2")" = "./open/far/a.tif ./open/sources.txt ./osm/here/a.json ./osm/sources.txt " ] || fail "left: $(files "$d2")"
[ "$(rows "$d2/open/sources.txt")" = "far/a.tif " ] || fail "a refused file on the list"
pass "a wrong download is refused and named, the right ones are kept"

rm -rf "${web:?}"; cp -R "$tmp/kept/sources" "$web"
d3="$tmp/three"
run --only osm "$d3" here || fail "--only"
[ "$(files "$d3")" = "./osm/here/a.json ./osm/sources.txt " ] || fail "--only: $(files "$d3")"
pass "one licence alone"

# Nothing of one licence in the other's folder.
stops() { # WHAT IT SAYS, then the arguments: stops before it asks for or writes anything
  local want=$1; shift
  if run "$@"; then fail "went on: $want"; fi
  says "$want"
  [ ! -s "$tmp/asked" ] && [ ! -e "$tmp/four" ] || fail "did something: $want"
}
map=$(grep 'here/a.json' "$repo/packaging/inputs/osm.txt" | head -n 1)
cp "$repo/packaging/inputs/open.txt" "$tmp/open.txt"
echo "$map" >> "$repo/packaging/inputs/open.txt"
stops "not one of its sources under its licence" "$tmp/four"
for l in "../osm/here/a.json" "/etc/a.tif" "here/../../a.tif" "a.tif"; do
  { cat "$tmp/open.txt"; printf '%s\t%064d\t5\tA lidar\tCC BY 4.0\tmade up\n' "$l" 0; } > "$repo/packaging/inputs/open.txt"
  stops "not a plain path" "$tmp/four"
done
cp "$tmp/open.txt" "$repo/packaging/inputs/open.txt"
mkdir -p "$tmp/five/open" "$tmp/six/osm"
echo "$map" > "$tmp/five/open/sources.txt"
stops "has lines that packaging/inputs/open.txt does not" "$tmp/five"
[ "$(files "$tmp/five")" = "./open/sources.txt " ] || fail "wrote beside a list of another licence"
ln -s osm "$tmp/six/open"
stops "is a link" "$tmp/six"
mkdir -p "$tmp/seven/osm" "$tmp/seven/open"
ln -s ../osm "$tmp/seven/open/here"
stops "is a link" --only open "$tmp/seven"
[ -z "$(files "$tmp/seven/osm")" ] || fail "wrote through a link"
pass "no file of one licence in the other's folder"

# FOLDER itself: one licence's folder, inside one, or a link to one.
mkdir -p "$tmp/eight/open"; ln -s eight/open "$tmp/eight-link"
for f in "$tmp/eight/open" "$tmp/eight/open/new" "$tmp/eight/osm" "$tmp/eight-link" "$tmp/eight-link/new"; do
  stops "lies in a folder named osm or open" "$f"
done
[ -z "$(files "$tmp/eight")" ] && [ "$(ls "$tmp/eight")" = open ] || fail "wrote into one licence's folder"
mkdir -p "$tmp/other/eight-link"
(cd "$tmp" && CDPATH="$tmp/other" stops "lies in a folder named osm or open" eight-link)
mkdir "$tmp/nine"; echo "$map" > "$tmp/nine/sources.txt"
stops "it is one licence's folder" "$tmp/nine"
mkdir -p "$tmp/ten/open"; echo mine > "$tmp/ten/mine"; ln -s ../mine "$tmp/ten/open/sources.txt"
stops "is a link" "$tmp/ten"
rm "$tmp/ten/open/sources.txt"; ln -s ../mine "$tmp/ten/open/sources.txt.part"
run "$tmp/ten" here || fail "a link left as sources.txt.part"
[ "$(cat "$tmp/ten/mine")" = mine ] && [ ! -L "$tmp/ten/open/sources.txt" ] || fail "sources.txt written through a link"
pass "no folder that is one licence's own, and nothing written through a link"

# The lists: each fault stops the run.
good=$(grep 'here/ground/a.tif' "$tmp/open.txt" | head -n 1)
IFS=$'\t' read -r _ sum1 size1 _ <<< "$good"
list() { # WHAT IT SAYS, a line more
  { cat "$tmp/open.txt"; printf "$2\\n"; } > "$repo/packaging/inputs/open.txt"
  stops "$1" "$tmp/four"
}
list "not one of its sources under its licence" "x/a.tif\\t$sum1\\t$size1\\tA lidar\\tIts own\\tmade up"
list "twice" "here/ground/a.tif\\t$sum1\\t$size1\\tA lidar\\tCC BY 4.0\\tmade up"
list "not six columns" "x/a.tif\\t$sum1\\t$size1\\tA lidar\\tCC BY 4.0"
list "no SHA-256 or no size" "x/a.tif\\t${sum1%?}\\t$size1\\tA lidar\\tCC BY 4.0\\tmade up"
list "no SHA-256 or no size" "x/a.tif\\t${sum1%?}g\\t$size1\\tA lidar\\tCC BY 4.0\\tmade up"
list "no SHA-256 or no size" "x/a.tif\\t$sum1\\t0\\tA lidar\\tCC BY 4.0\\tmade up"
list "not in a folder of its source" "here/a.tif\\t$sum1\\t$size1\\tA lidar\\tCC BY 4.0\\tmade up"
list "not in a folder of its source" "far/b.tif\\t$sum1\\t$size1\\tA lidar\\tCC BY 4.0\\tmade up"
echo "# nothing" > "$repo/packaging/inputs/open.txt"
stops "no files" "$tmp/four"
cp "$tmp/open.txt" "$repo/packaging/inputs/open.txt"
pass "a line of a list that is not right stops the run"

# The sources' description in another layout stops the run: nothing in it is passed over.
ron="$repo/packaging/inputs/open-sources.ron"; cp "$ron" "$tmp/open.ron"
layout() { # a sed script
  sed -E "$1" "$tmp/open.ron" > "$ron"
  cmp -s "$ron" "$tmp/open.ron" && fail "the same layout: $1"
  stops "open-sources.ron" "$tmp/four" here
}
layout 's/\("coarse", "far"\)/("coarse","far")/'
layout 's/("coarse", "far"\),)/\1 \/\/ the model/'
layout 's/("coarse", "far"\)),/\1/'
layout 's/\("coarse", "far"\)/( "coarse", "far" )/'
layout 's/^ *(\("coarse")/\t\1/'
layout 's/^( *licence: "Its own",)$/        credit: "x",\n\1/; s/\\n/;/'
layout 's/^    \($/    ( \/* /'
layout 's/^        licence.*$//'
layout 's/$/ /'
layout '$d'
: > "$ron"; stops "no whole list of sources" "$tmp/four"
rm "$ron"; stops "nothing fetched" "$tmp/four"
cp "$tmp/open.ron" "$ron"
pass "a description in another layout stops the run"

# One wrong file alone is enough for the exit code; a file without an end; a store that is away.
echo "made up: open/far/X.tif" > "$web/open/far/a.tif"
if run "$tmp/eleven"; then fail "a refused file alone passes"; fi
says "5 fetched, 0 missing, 1 wrong or failed"
rm "$web/open/far/a.tif"
if run "$tmp/eleven"; then fail "a failed file alone passes"; fi
says "5 there and right, 0 fetched, 0 missing, 1 wrong or failed"
mkdir "$tmp/eleven/open/far/a.tif.part"
if run "$tmp/eleven"; then fail "a folder in the way passes"; fi
says "a.tif.part is one"; says "1 wrong or failed"
printf 'here/ground/endless.tif\t%s\t%s\tA lidar\tCC BY 4.0\tmade up\n' "$sum1" "$size1" >> "$repo/packaging/inputs/open.txt"
mkdir "$tmp/cwd"
if (cd "$tmp/cwd" && run --only open "$tmp/twelve" here); then fail "a file without an end passes"; fi
[ -z "$(ls "$tmp/cwd")" ] || fail "left in the current folder: $(ls "$tmp/cwd")"
says "open/here/ground/endless.tif"
[ ! -e "$tmp/twelve/open/here/ground/endless.tif.part" ] || fail "left a part"
[ "$(rows "$tmp/twelve/open/sources.txt")" = "here/ground/a.tif here/ground/b.tif " ] || fail "a file without an end on the list"
cp "$tmp/open.txt" "$repo/packaging/inputs/open.txt"
mv "$web" "$tmp/away"
if run "$tmp/thirteen"; then fail "no store passes"; fi
says "5 in a row failed or were wrong"
[ "$(wc -l < "$tmp/asked" | tr -d ' ')" = 5 ] || fail "went on asking"
cp -R "$tmp/away" "$web"
find "$web" -type f | while IFS= read -r f; do echo "sorry" > "$f"; done
if run "$tmp/fifteen"; then fail "a store with a wrong page for every file passes"; fi
says "5 in a row failed or were wrong"
[ "$(wc -l < "$tmp/asked" | tr -d ' ')" = 5 ] || fail "went on asking for wrong files"
rm -rf "${web:?}"; mv "$tmp/away" "$web"
cp "$tmp/kept/sources/open/far/a.tif" "$web/open/far/"
gone() { for n in "$@"; do printf 'here/ground/%s.tif\t%s\t%s\tA lidar\tCC BY 4.0\tmade up\n' "$n" "$sum1" "$size1"; done; }
{ gone m1 m2 m3; cat "$tmp/open.txt"; gone m4 m5 m6; } > "$repo/packaging/inputs/open.txt"
if run --only open "$tmp/sixteen"; then fail "six failed files pass"; fi
says "4 fetched, 0 missing, 6 wrong or failed"
cp "$tmp/open.txt" "$repo/packaging/inputs/open.txt"
pass "each failure counts, and five in a row end the run"

# What the user has in curl's own settings is not for this store.
mkdir "$tmp/home"; echo 'user-agent = "somebody"' > "$tmp/home/.curlrc"; echo "output = \"$tmp/home/other\"" >> "$tmp/home/.curlrc"
HOME="$tmp/home" CURL_HOME="$tmp/home" run "$tmp/fourteen" here || fail "with a .curlrc"
[ ! -e "$tmp/home/other" ] || fail "read the .curlrc"
if run "" here; then fail "an empty FOLDER passes"; fi
[ ! -s "$tmp/asked" ] || fail "an empty FOLDER asked the store"
pass "curl's own settings and an empty folder's name"

stops "no area of the lists" "$tmp/four" nowhere
stops "no area of the lists" "$tmp/four" 'h.re'
pass "an area that is none"
echo "all right"
