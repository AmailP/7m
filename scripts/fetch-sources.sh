#!/usr/bin/env bash
# Fetch the bakers' source files, those on the reviewed lists (packaging/inputs/osm.txt, open.txt),
# into a folder that holds osm/ and open/, one per licence.
#
#   scripts/fetch-sources.sh [options] FOLDER [AREA]
#
# AREA: one area only, the first part of its files' paths (--list names them); the coarse model,
# which every area needs, comes with it. Without it, all of them.
#
#   --only osm|open   one licence's files alone
#   --list            the areas, with their files and sizes; no FOLDER, no network
#   --check           say what is missing or wrong in FOLDER; writes nothing, no network
#
# FOLDER is the one that holds osm/ and open/, never one of the two or a folder inside them. A
# file that is there and right is kept. A download goes to NAME.part (one that is there is thrown
# away) and takes its name when its size and SHA-256 are the list's; one that is wrong is thrown
# away and named. A file that is there and wrong is named and left alone. Each list's files go to
# that list's folder and nowhere else. The list a baker asks for, sources.txt, is written anew with
# the lines of the files that are there; one that has a line of another origin stops the run before
# anything is written. Five downloads in a row that fail or are wrong end the run.
# SOURCES_URL is another address to fetch from (for tools/test-fetch-sources.sh).
# Needs curl, awk, and sha256sum or shasum.
set -euo pipefail
unset CDPATH # (with it cd could go to another folder of the same name)

root=$(cd "$(dirname "$0")/.." && pwd)
base=${SOURCES_URL:-https://bricks.gt.rattonero.com/sources}
die() { echo "fetch-sources: $*" >&2; exit 1; }
usage() { sed -n '2,/^set /p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//' >&2; exit 2; }

mode=fetch kinds="osm open" dir="" area=""
while [ $# -gt 0 ]; do
  case "$1" in
    --list) mode=list ;;
    --check) mode=check ;;
    --only) case "${2:-}" in osm|open) kinds=$2; shift ;; *) usage ;; esac ;;
    -*) usage ;;
    "") usage ;;
    *) if [ -z "$dir" ]; then dir=$1; elif [ -z "$area" ]; then area=$1; else usage; fi ;;
  esac
  shift
done

# What packaging/inputs/*-sources.ron says of its sources, a line each: "source", name, licence, and
# "folder", name, folder, what it holds. It is read in the one layout it is kept in, a key to a line; any other line
# stops the run, so nothing in it is passed over.
described() { # osm|open
  awk -v file="$1-sources.ron" '
    function bad(what) { print "fetch-sources: " file ", line " NR ": " what ": " $0 > "/dev/stderr"; failed = 1; exit 1 }
    function text(s) { sub(/^[^"]*"/, "", s); sub(/",$/, "", s); return s }
    /^ *\/\// { next }
    named && !/^        licence: "[^"\\]+",$/ { bad("no licence under the name") }
    /^\[$/ && !at { at = "list"; next }
    /^\]$/ && at == "list" { at = "end"; next }
    /^    \($/ && at == "list" { at = "source"; found = 0; next }
    /^    \),$/ && at == "source" && found { at = "list"; next }
    /^        name: "[^"\\]+",$/ && at == "source" && !found { name = text($0); named = found = 1; next }
    /^        licence: "[^"\\]+",$/ && named { print "source\t" name "\t" text($0); named = 0; n++; next }
    /^        credit: "[^"\\]+",$/ && at == "source" { next }
    /^        (folders|says): \[\],$/ && at == "source" { next }
    /^        (folders|says): \[$/ && at == "source" { at = /folders/ ? "folders" : "says"; next }
    /^        \],$/ && (at == "folders" || at == "says") { at = "source"; next }
    /^            \("[^"\\]+", "[^"\\]+"\),$/ && at == "says" { next }
    /^            \("[a-z]+", "[^"\\]+"\),$/ && at == "folders" {
      split($0, q, "\"")
      print "folder\t" name "\t" q[4] "\t" q[2]
      next
    }
    { bad("not in the layout this script reads") }
    END { if (!failed && (at != "end" || !n)) { print "fetch-sources: " file ": no whole list of sources" > "/dev/stderr"; failed = 1 } exit failed }' "$root/packaging/inputs/$1-sources.ron"
}
# The lines of a list, without its comments, once every one of them is right: a plain path, a sum,
# a size, and a source described for this licence's baker, under the licence and in a folder it is
# described with.
lines() { # osm|open
  described "$1" | awk -F'\t' -v list="$1.txt" '
    function bad(what) { print "fetch-sources: " list ": " what ": " $0 > "/dev/stderr"; failed = 1; exit 1 }
    FNR == 1 { file++ }
    file == 1 { if ($1 == "source") licence[$2] = $3; else has[$2 "\t" $3]; next }
    /^#/ || $0 == "" { next }
    NF != 6 { bad("not six columns") }
    $1 !~ /^[A-Za-z0-9_][A-Za-z0-9_.-]*(\/[A-Za-z0-9_][A-Za-z0-9_.-]*)+$/ { bad("not a plain path") }
    $2 !~ /^[0-9a-f]+$/ || length($2) != 64 || $3 !~ /^[1-9][0-9]*$/ { bad("no SHA-256 or no size") }
    !($4 in licence) || licence[$4] != $5 { bad("not one of its sources under its licence") }
    { folder = $1; sub(/\/[^\/]*$/, "", folder) }
    !(($4 "\t" folder) in has) { bad("not in a folder of its source") }
    seen[$1]++ { bad("twice") }
    { print; n++ }
    END { if (!failed && !n) { print "fetch-sources: " list ": no files" > "/dev/stderr"; failed = 1 } exit failed }' - "$root/packaging/inputs/$1.txt"
}
# Those of an area and what every area needs: the folders described as coarse.
of_area() { # osm|open
  { described "$1"; lines "$1"; } | awk -F'\t' -v area="$area" '
    $1 == "source" { next }
    $1 == "folder" { if ($4 == "coarse") coarse[$3]; next }
    { folder = $1; sub(/\/[^\/]*$/, "", folder); split($1, p, "/") }
    area == "" || p[1] == area || folder in coarse'
}

for k in $kinds; do lines "$k" >/dev/null || die "nothing fetched"; done
if [ "$mode" = list ]; then
  [ -z "$dir" ] || usage
  for k in $kinds; do
    lines "$k" | awk -F'\t' -v k="$k" '{ split($1, p, "/"); n[p[1]]++; b[p[1]] += $3 } END { for (a in n) printf "%-5s %-12s %4d files %8.1f MB\n", k, a, n[a], b[a] / 1e6 }' | sort
  done
  exit 0
fi
[ -n "$dir" ] || usage
if [ -n "$area" ]; then
  known=0
  for k in $kinds; do
    if lines "$k" | awk -F/ -v area="$area" '$1 == area { found = 1 } END { exit !found }'; then known=1; fi
  done
  [ "$known" = 1 ] || die "$area: no area of the lists (--list names them)"
fi

if command -v sha256sum >/dev/null 2>&1; then
  sum() { sha256sum < "$1" | cut -c1-64; }
else
  sum() { shasum -a 256 < "$1" | cut -c1-64; }
fi
right() { # FILE SHA256 BYTES
  [ "$(wc -c < "$1" | tr -d ' ')" = "$3" ] && [ "$(sum "$1")" = "$2" ]
}

# Where FOLDER really is: neither licence's own folder, nor inside one.
there=$dir rest=""
while [ ! -d "$there" ]; do
  [ ! -e "$there" ] && [ ! -L "$there" ] || die "$there is no folder"
  rest="/$(basename "$there")$rest"
  there=$(dirname "$there")
done
case "$rest/" in */../*) die "$dir: a plain path, please" ;; esac
case "$(printf '%s/' "$(cd "$there" && pwd -P)$rest" | tr '[:upper:]' '[:lower:]')" in
  */osm/*|*/open/*) die "$dir lies in a folder named osm or open; give the folder that holds the two" ;;
esac
[ ! -e "$dir/sources.txt" ] || die "$dir holds a sources.txt: it is one licence's folder; give the folder that holds the two"
# The two folders apart, and their lists of ours, before anything is written.
[ ! -L "$dir/osm" ] && [ ! -L "$dir/open" ] || die "$dir/osm or $dir/open is a link: each licence has a folder of its own"
for k in $kinds; do
  own="$dir/$k/sources.txt"
  [ ! -L "$own" ] || die "$own is a link"
  [ -e "$own" ] || continue
  other=$(lines "$k" | awk 'NR == FNR { ours[$0]; next } !/^#/ && $0 != "" && !($0 in ours)' - "$own")
  [ -z "$other" ] || die "$own has lines that packaging/inputs/$k.txt does not; nothing fetched. (If that list
has changed since, move $own away: it is written anew.)
$other"
done

part=""
trap '[ -z "$part" ] || rm -f "${part:?}"' EXIT
trap 'exit 130' INT TERM
# One file from the store, never more of it than about twice its size, and no wait without end.
get() { # URL FILE BYTES
  (
    ulimit -c 0 2>/dev/null || true # (that bound ends curl with a signal that would leave a core file)
    ulimit -f $(($3 / 512 + 2)) 2>/dev/null || true # (curl 7 checks only a size that is announced)
    exec curl -q -fsSL --retry 2 --connect-timeout 20 --speed-limit 1 --speed-time 30 --max-filesize "$3" -A "fetch-sources.sh (curl)" -o "$2" "$1" </dev/null
  )
}
wrong=0 kept=0 new=0 missing=0 row=0
failed() { # WHAT IS SAID
  echo "$1" >&2
  wrong=$((wrong + 1)) row=$((row + 1))
  [ "$row" -lt 5 ] || die "$row in a row failed or were wrong; the run ends here ($new fetched)"
}
for k in $kinds; do
  # (read whole first: a loop on a pipe would lose its counts)
  todo=$(of_area "$k")
  [ -n "$todo" ] || continue
  while IFS=$'\t' read -r path want bytes _; do
    to="$dir/$k/$path"
    # (a link on the way could lead to the other licence's folder)
    p=$to
    while [ "$p" != "$dir/$k" ]; do
      [ ! -L "$p" ] || die "$p is a link"
      p=${p%/*}
    done
    if [ -e "$to" ]; then
      if [ -f "$to" ] && right "$to" "$want" "$bytes"; then
        kept=$((kept + 1))
      else
        echo "wrong    $k/$path: there, and not the file on the list; move it away to fetch that one" >&2
        wrong=$((wrong + 1))
      fi
      continue
    fi
    if [ "$mode" = check ]; then
      echo "missing  $k/$path"
      missing=$((missing + 1))
      continue
    fi
    if ! mkdir -p "${to%/*}" || [ -d "$to.part" ]; then
      failed "failed   $k/$path: ${to%/*} is no folder, or $to.part is one"
      continue
    fi
    part="$to.part"
    rm -f "${part:?}"
    # (what came decides, not curl's word alone: macOS's curl 8.14.1 with --retry ends with 0 when it failed)
    if get "$base/$k/$path" "$part" "$bytes" && [ -f "$part" ]; then
      if right "$part" "$want" "$bytes"; then
        mv "$part" "$to"
        row=0
        echo "fetched  $k/$path"
        new=$((new + 1))
      else
        failed "refused  $k/$path: what came is not the file on the list"
      fi
    else
      failed "failed   $k/$path"
    fi
    rm -f "${part:?}"
    part=""
  done <<< "$todo"

  # The baker's list: the approved lines of the files that are there, of every area.
  if [ "$mode" = fetch ] && [ -d "$dir/$k" ]; then
    list=$(
      echo "# The files of this folder: path, SHA-256, bytes, source, licence, origin (tabs between)."
      echo "# Of two regions that meet, the one named first has the word."
      lines "$k" | while IFS= read -r l; do [ ! -f "$dir/$k/${l%%$'\t'*}" ] || printf '%s\n' "$l"; done
    )
    # (the same lines as before: the file stays as it is)
    if [ ! -f "$dir/$k/sources.txt" ] || [ "$(grep -v '^#' "$dir/$k/sources.txt")" != "$(grep -v '^#' <<< "$list")" ]; then
      # (first away with what is there under that name: a link would be written through)
      part="$dir/$k/sources.txt.part"
      rm -f "${part:?}"
      printf '%s\n' "$list" > "$part"
      mv "$part" "$dir/$k/sources.txt"
      part=""
    fi
  fi
done
echo "$kept there and right, $new fetched, $missing missing, $wrong wrong or failed"
[ $((wrong + missing)) = 0 ]
