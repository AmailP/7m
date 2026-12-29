#!/usr/bin/env bash
# Publish a folder of scene bricks to its bucket (docs/world-publishing.md).
#
#   scripts/publish-world.sh [--dry-run [--public]] [--no-check] DIR
#                                              publish the bricks in DIR into the bucket's
#                                              folder of their format, v12/
#
# The bucket: Cloudflare R2, `rattonero-gt`, through its S3 endpoint (signing region
# `auto`), read by players at https://bricks.gt.rattonero.com (packaging/world.txt). Its
# public access (that address) and its CORS rules (GET and HEAD from any origin, ETag and
# Content-Length exposed) are set in Cloudflare's dashboard, not by this script.
#
# DIR holds the two folders osm/ and open/, or holds them in its v12/, and is the whole set to
# be online; metadata/, what we chose for the game, and overrides/, what is put over the bricks,
# go with them where DIR has them. A brick the bucket's lists hold and DIR's do not stops the
# run, and so does a file of metadata/ or of overrides/: bake or copy it into DIR first.
#
# Publishing: the folder is checked first (`7m --check-bricks DIR`, unless --no-check). The
# bucket's keys under v12/ are listed, and no others: what an older format has beside it is
# neither read nor changed. What DIR's lists name and the bucket does not hold yet is
# uploaded, objects first (levels 11, 9), and each is read back through the public address
# and compared byte for byte, with its Cache-Control. Only when all of them, of both folders,
# are there are the fixed names uploaded: the two licences, the files of metadata/ (its licence
# and the starts and grounds), those of overrides/ (its licence, and each part's files, then
# the files.txt that names them), the lists, a cell's two together,
# and the two indexes, last (those whose bytes or whose Cache-Control in the bucket differ),
# read back through the S3 endpoint (a copy at the public address may be an older one). So no
# list ever names a missing object, and a first set is there for a player when the last file,
# open/'s index, is: the game reads neither folder without both indexes. Over a set that is
# online already the lists change one after the other: a game that starts in those seconds may
# read a cell's new map with its old ground. An object the bucket already holds under the
# same name must have the same size, or the run stops. Nothing is deleted. One publisher at a
# time.
#
# --dry-run lists the bucket and says what would be uploaded; nothing is written to the
# bucket. With --public it asks the public address about each of DIR's files instead, and
# needs no credentials.
#
# Credentials: R2_ACCESS_KEY_ID and R2_SECRET_ACCESS_KEY (an R2 API token's S3 key, with
# write access to the bucket), or under the names S3_ACCESS_KEY_ID and S3_SECRET_ACCESS_KEY
# where the R2_ ones are absent. When they are not in the environment they are read from the
# file M7_WORLD_KEYS (default $HOME/dev/7m/.r2-upload.env): lines NAME=value, read as text
# (never run), on the uploading machine only, mode 600, never in git. The key goes to curl
# on its standard input, never on a command line, and is never printed.
#
# Environment (the defaults are the bucket above; the test sets its own):
#   M7_WORLD_BUCKET    the bucket's name (default rattonero-gt)
#   M7_WORLD_ENDPOINT  the S3 endpoint (requests go to ENDPOINT/BUCKET/KEY; default the
#                      account's R2 endpoint)
#   M7_WORLD_PUBLIC    where players read it (default https://bricks.gt.rattonero.com)
#   M7_WORLD_REGION    the signing region (default auto)
#   M7_WORLD_KEYS      the file the keys are read from when not in the environment
#   M7_BIN             the 7m binary for the check (default target/release/7m)
#   JOBS               uploads at once (default 8)
#
# Needs: bash, curl 7.75 or later (--aws-sigv4), xargs, shasum or sha256sum, md5 or md5sum.
set -euo pipefail
# (`sort` and `comm` in one order, whatever the machine's language)
export LC_ALL=C

cd "$(dirname "$0")/.."
ROOT=$PWD

die() { echo "publish-world: $*" >&2; exit 1; }

dry=0 check=1 public=0 dir=
for a in "$@"; do
  case "$a" in
    --dry-run) dry=1 ;;
    --no-check) check=0 ;;
    --public) public=1 ;;
    -h|--help) sed -n '2,/^set -euo/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit 0 ;;
    -*) die "unknown option $a" ;;
    *) [ -z "$dir" ] || die "one folder only"; dir=$a ;;
  esac
done
[ "$public" = 0 ] || [ "$dry" = 1 ] || die "--public goes with --dry-run: an upload needs the endpoint"

export BUCKET=${M7_WORLD_BUCKET:-rattonero-gt}
export REGION=${M7_WORLD_REGION:-auto}
export ENDPOINT=${M7_WORLD_ENDPOINT:-https://7ad8be97d9e8197aa41097f9dfe2f775.r2.cloudflarestorage.com}
export PUBLIC=${M7_WORLD_PUBLIC:-https://bricks.gt.rattonero.com}

# The keys: from the environment, else from the keys file (NAME=value lines; an optional
# `export ` and quotes are allowed; nothing in it is run).
keys=${M7_WORLD_KEYS:-$HOME/dev/7m/.r2-upload.env}
key_from_file() { # NAME -> its value in the keys file, if any
  tr -d '\r' < "$keys" | sed -n "s/^[[:space:]]*\(export[[:space:]]\{1,\}\)\{0,1\}$1[[:space:]]*=[[:space:]]*//p" | tail -n 1 |
    sed -e 's/[[:space:]]*$//' -e 's/^"\(.*\)"$/\1/' -e "s/^'\(.*\)'\$/\1/"
}
# (S3_ACCESS_KEY_ID and S3_SECRET_ACCESS_KEY are taken too, where the R2_ names are absent)
[ -n "${R2_ACCESS_KEY_ID:-}" ] || R2_ACCESS_KEY_ID=${S3_ACCESS_KEY_ID:-}
[ -n "${R2_SECRET_ACCESS_KEY:-}" ] || R2_SECRET_ACCESS_KEY=${S3_SECRET_ACCESS_KEY:-}
if [ "$public" = 0 ] && { [ -z "${R2_ACCESS_KEY_ID:-}" ] || [ -z "${R2_SECRET_ACCESS_KEY:-}" ]; }; then
  [ -f "$keys" ] || die "R2_ACCESS_KEY_ID and R2_SECRET_ACCESS_KEY are not set, and there is no keys file $keys (set M7_WORLD_KEYS)"
  case "$(ls -l "$keys" | cut -c5-10)" in
    ------) ;;
    *) echo "publish-world: warning: $keys can be read by others (chmod 600 it)" >&2 ;;
  esac
  [ -n "${R2_ACCESS_KEY_ID:-}" ] || R2_ACCESS_KEY_ID=$(key_from_file R2_ACCESS_KEY_ID)
  [ -n "${R2_SECRET_ACCESS_KEY:-}" ] || R2_SECRET_ACCESS_KEY=$(key_from_file R2_SECRET_ACCESS_KEY)
  [ -n "${R2_ACCESS_KEY_ID:-}" ] || R2_ACCESS_KEY_ID=$(key_from_file S3_ACCESS_KEY_ID)
  [ -n "${R2_SECRET_ACCESS_KEY:-}" ] || R2_SECRET_ACCESS_KEY=$(key_from_file S3_SECRET_ACCESS_KEY)
  [ -n "$R2_ACCESS_KEY_ID" ] && [ -n "$R2_SECRET_ACCESS_KEY" ] || die "$keys holds no R2_ACCESS_KEY_ID or no R2_SECRET_ACCESS_KEY line"
fi
[ "$public" = 1 ] || export R2_ACCESS_KEY_ID R2_SECRET_ACCESS_KEY

[ -n "$dir" ] || die "which folder? (see --help)"
dir=$(cd "$dir" && pwd)
# The bricks' folder: DIR itself or its v12/.
export VF=v12
two() { [ -f "$1/osm/index.m7i" ] && [ -f "$1/open/index.m7i" ]; }
if two "$dir"; then
  root=$dir
elif two "$dir/$VF"; then
  root=$dir/$VF
elif [ -f "$dir/index.m7i" ] || [ -f "$dir/v11/index.m7i" ]; then
  die "$dir holds scene bricks of the older format v11: this publishes $VF"
else
  die "$dir holds no scene bricks (no osm/index.m7i and open/index.m7i, in it or in $VF/)"
fi
bin=${M7_BIN:-$ROOT/target/release/7m}
[ "$check" = 0 ] || [ -x "$bin" ] || die "$bin not found: build it (cargo build --release) or set M7_BIN"

if command -v sha256sum >/dev/null; then sha() { sha256sum "$1" | cut -c1-64; }; else sha() { shasum -a 256 "$1" | cut -c1-64; }; fi
if command -v md5sum >/dev/null; then md5() { md5sum "$1" | cut -c1-32; }; else md5() { command md5 -q "$1"; }; fi
size() { wc -c < "$1" | tr -d ' '; }
export -f sha md5 size

# Cache-Control of a key (packaging/world/cache-control.txt: the first matching pattern).
RULES=$(grep -v '^#' packaging/world/cache-control.txt | sed '/^ *$/d')
export RULES
cache_control() {
  local key=$1 pat rule
  while read -r pat rule; do
    # shellcheck disable=SC2254
    case "$key" in $pat) echo "$rule"; return ;; esac
  done <<< "$RULES"
  echo "no Cache-Control rule for $key" >&2
  return 1
}
export -f cache_control

# One signed S3 request: METHOD KEY_OR_QUERY [curl options...]. The key goes to curl on its
# standard input (a config line), never on a command line.
s3() {
  local method=$1 path=$2
  shift 2
  printf 'user = "%s:%s"\n' "$R2_ACCESS_KEY_ID" "$R2_SECRET_ACCESS_KEY" |
    curl -sS --fail-with-body --retry 3 --retry-all-errors --connect-timeout 10 --max-time 120 \
      -K - --aws-sigv4 "aws:amz:$REGION:s3" -X "$method" "$@" "$ENDPOINT/$BUCKET$path"
}
export -f s3

# Whether a key has a fixed name (a list, an index, a licence, a file of metadata/ or overrides/): its bytes
# change when bricks are published, unlike an object named by its checksum.
fixed_name() {
  case "$1" in */5/*|*/metadata/*|*/overrides/*|*/index.m7i|*/LICENCE.txt) return 0 ;; *) return 1 ;; esac
}
export -f fixed_name

# The bucket's Cache-Control of a key, through the S3 endpoint (empty when it has none):
# its headers alone (HEAD), not its bytes.
held_cache_control() {
  if [ "$public" = 1 ]; then
    curl -sSI --fail --connect-timeout 10 --max-time 60 "$PUBLIC/$1" | tr -d '\r' | sed -n 's/^[Cc]ache-[Cc]ontrol: //p' | tail -n 1
    return
  fi
  s3 HEAD "/$1" --head -H "x-amz-content-sha256: e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855" |
    tr -d '\r' | sed -n 's/^[Cc]ache-[Cc]ontrol: //p' | tail -n 1
  [ "${PIPESTATUS[0]}" = 0 ]
}

# Upload one object (KEY under the bucket, FILE) and read it back: an object named by its
# checksum through the public address, as a player reads it; one of a fixed name through
# the S3 endpoint, since the public address may serve an older copy of it for a while
# (Cloudflare's cache ignores a request's no-cache). Prints the key when done.
put() {
  local key=$1 file=$2 cc hdr got
  cc=$(cache_control "$key") || return 1
  if ! s3 PUT "/$key" -T "$file" -H "x-amz-content-sha256: $(sha "$file")" \
      -H "Cache-Control: $cc" -H "Content-Type: application/octet-stream" -o /dev/null; then
    echo "publish-world: $key: the upload failed" >&2
    return 1
  fi
  got=$(mktemp)
  hdr=$(mktemp)
  if fixed_name "$key"; then
    if ! s3 GET "/$key" -H "x-amz-content-sha256: e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855" \
        -D "$hdr" -o "$got"; then
      rm -f "$got" "$hdr"
      echo "publish-world: $key: not readable through the endpoint" >&2
      return 1
    fi
  elif ! curl -sS --fail --retry 3 --retry-all-errors --connect-timeout 10 --max-time 120 \
      -D "$hdr" -o "$got" "$PUBLIC/$key"; then
    rm -f "$got" "$hdr"
    echo "publish-world: $key: not readable at $PUBLIC/$key" >&2
    return 1
  fi
  if [ "$(sha "$got")" != "$(sha "$file")" ]; then
    rm -f "$got" "$hdr"
    echo "publish-world: $key: read back, the bytes differ" >&2
    return 1
  fi
  if ! tr -d '\r' < "$hdr" | grep -qi "^cache-control: $cc\$"; then
    echo "publish-world: $key: read back, Cache-Control is '$(tr -d '\r' < "$hdr" | sed -n 's/^[Cc]ache-[Cc]ontrol: //p')', not '$cc'" >&2
    rm -f "$got" "$hdr"
    return 1
  fi
  rm -f "$got" "$hdr"
  echo "$key"
}
export -f put

if [ "$check" = 1 ]; then
  echo "checking $dir"
  "$bin" --check-bricks "$root" || die "the folder did not pass its check"
fi

# What the bucket holds: "key size etag" lines.
held=$(mktemp)
work=$(mktemp -d)
trap 'rm -rf "$held" "$work"' EXIT

# ---- What DIR's lists name -------------------------------------------------
# The rows of a list of folder SET as "cell kind checksum" lines. A list is 16 bytes, then
# rows of 17: the cell's number, the kind's code, the checksum, the numbers' low byte first
# (m7_cells::object::List). A cell's token is its number in hexadecimal without the zeros at
# its end. An object of the other folder, or of no known kind, has the kind "?".
hex() { od -An -v -tx1 -j16 "$1" | tr -d ' \n' | fold -w "$2"; echo; }
rows() { # SET FILE
  hex "$2" 34 | awk -v set="$1" '
    function swap(h,  k, o) { o = ""; for (k = 15; k >= 1; k -= 2) o = o substr(h, k, 2); return o }
    BEGIN {
      if (set == "osm") { kind["05"] = "map"; kind["08"] = "mapfar" }
      else { kind["06"] = "ground"; kind["07"] = "far"; kind["09"] = "platforms" }
    }
    length($0) == 34 {
      t = swap(substr($0, 1, 16)); sub(/0+$/, "", t)
      c = substr($0, 17, 2)
      print t, (c in kind ? kind[c] : "?"), swap(substr($0, 19, 16))
    }'
}
# Whether a file is an index or a list: FILE MAGIC BYTES-A-ROW (its count fits its length).
whole() {
  local n
  [ "$(head -c 7 "$1")" = "$2" ] || return 1
  n=$(od -An -tu1 -j12 -N4 "$1" | awk 'NF { print $1 + 256 * ($2 + 256 * ($3 + 256 * $4)) }')
  [ "$(size "$1")" = $((16 + $3 * n)) ]
}
# The cells an index names, by their tokens.
cells() {
  local id
  for id in $(hex "$1" 16); do
    echo "$id" | sed 's/\(..\)\(..\)\(..\)\(..\)\(..\)\(..\)\(..\)\(..\)/\8\7\6\5\4\3\2\1/; s/0*$//'
  done
}
# (the game reads the lists an index names, and no other: a region it forgets is lost)
for set in osm open; do
  whole "$root/$set/index.m7i" M7BINDX 8 || die "$root/$set/index.m7i is not a whole index"
  cells "$root/$set/index.m7i" | sort > "$work/$set-cells"
  for f in "$root/$set"/5/*.list; do f=${f##*/}; echo "${f%.list}"; done | sort | cmp -s - "$work/$set-cells" ||
    die "$root/$set/index.m7i does not name the lists in $set/5, one for one: bake the folder again"
  for f in "$root/$set"/5/*.list; do whole "$f" M7BLIST 17 || die "$f is not a whole list"; done
  for f in "$root/$set"/5/*.list; do rows "$set" "$f"; done > "$work/$set-rows"
  [ -s "$work/$set-rows" ] || die "$root/$set lists no brick"
  while read -r cell kind sum; do
    [ "$kind" != "?" ] || die "a list of $root/$set names an object of $cell that is none of that folder's"
    found=
    for level in 11 9; do
      rel=$set/$level/$cell.$sum.$kind.m7z
      [ ! -f "$root/$rel" ] || found=$rel
    done
    [ -n "$found" ] || die "$cell.$sum.$kind.m7z is listed and not in $root/$set"
    printf '%s\t%s\n' "$VF/$found" "$root/$found"
  done < "$work/$set-rows"
done > "$work/named"
# The files a list of overrides/ names (m7_scene::overrides), by their paths in their part.
overrides_named() { awk -F '\t' 'NF == 3 { print $1 }' "$1"; }
{ # the fixed names, in the order they go up (the game takes the regions from open/'s index)
  printf '%s\n' osm/LICENCE.txt open/LICENCE.txt
  if [ -d "$root/metadata" ]; then
    echo metadata/LICENCE.txt
    for d in starts grounds; do
      for f in "$root/metadata/$d"/*.json; do [ ! -f "$f" ] || echo "metadata/$d/${f##*/}"; done
    done
  fi
  if [ -d "$root/overrides" ]; then
    echo overrides/LICENCE.txt
    for part in osm open ours; do
      [ -d "$root/overrides/$part" ] || continue
      [ ! -f "$root/overrides/$part/files.txt" ] || overrides_named "$root/overrides/$part/files.txt" | sed "s#^#overrides/$part/#"
      echo "overrides/$part/files.txt"
    done
  fi
  sort -u "$work/osm-cells" "$work/open-cells" | while read -r cell; do
    for set in osm open; do [ ! -f "$root/$set/5/$cell.list" ] || echo "$set/5/$cell.list"; done
  done
  printf '%s\n' osm/index.m7i open/index.m7i
} | while read -r rel; do
  [ -f "$root/$rel" ] || die "$root has no $rel"
  printf '%s\t%s\n' "$VF/$rel" "$root/$rel"
done > "$work/fixed-names"

# The headers of a key at the public address as a "key size etag" line; nothing when it is
# not there (404); any other answer fails.
public_line() {
  local h code
  h=$(curl -sSI --retry 3 --connect-timeout 10 --max-time 60 "$PUBLIC/$1" | tr -d '\r') || return 1
  code=$(printf '%s\n' "$h" | sed -n 's/^HTTP[^ ]* \([0-9]*\).*/\1/p' | tail -n 1)
  case "$code" in
    404) return 0 ;;
    200) printf '%s\n' "$h" | awk -v k="$1" 'tolower($1) == "content-length:" { z = $2 } tolower($1) == "etag:" { e = $2 } END { gsub(/"|W\//, "", e); print k, z, e }' ;;
    *) echo "publish-world: $PUBLIC/$1 answers $code" >&2; return 1 ;;
  esac
}
export -f public_line

token=
while [ "$public" = 0 ]; do
  page=$(if [ -z "$token" ]; then
    s3 GET "" -G --data-urlencode "list-type=2" --data-urlencode "prefix=$VF/" \
      -H "x-amz-content-sha256: e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
  else
    s3 GET "" -G --data-urlencode "list-type=2" --data-urlencode "prefix=$VF/" --data-urlencode "continuation-token=$token" \
      -H "x-amz-content-sha256: e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
  fi) || die "cannot list the bucket $BUCKET at $ENDPOINT"
  flat=$(printf '%s' "$page" | tr -d '\r\n')
  # One <Contents> a line (sed with an escaped newline: bash's own ${x//...} takes minutes on
  # a page of 1,000 keys), its fields in any order (R2 gives Size before ETag, others after).
  # ETags come quoted as &quot;, &#34; or ".
  printf '%s\n' "$flat" | sed 's/<Contents>/\
/g' | sed -n '/<\/Contents>/s/<\/Contents>.*//p' |
    awk '{
      k = $0; if (!sub(/.*<Key>/, "", k)) next; sub(/<\/Key>.*/, "", k)
      z = $0; if (!sub(/.*<Size>/, "", z)) next; sub(/<\/Size>.*/, "", z)
      e = $0; if (!sub(/.*<ETag>/, "", e)) next; sub(/<\/ETag>.*/, "", e)
      print k " " z " " e
    }' |
    sed 's/&quot;//g; s/&#34;//g; s/"//g' >> "$held"
  token=$(printf '%s' "$flat" | sed -n 's/.*<NextContinuationToken>\([^<]*\)<\/NextContinuationToken>.*/\1/p')
  [ -n "$token" ] || break
done
if [ "$public" = 1 ]; then
  cat "$work/named" "$work/fixed-names" | cut -f1 | tr '\n' '\0' | xargs -0 -n 1 -P "${JOBS:-8}" bash -c 'public_line "$0"' > "$held" ||
    die "the public address does not answer for every file"
  echo "$PUBLIC holds $(wc -l < "$held" | tr -d ' ') of the folder's $(cat "$work/named" "$work/fixed-names" | wc -l | tr -d ' ') files (asked one by one, without credentials)"
else
  echo "the bucket holds $(wc -l < "$held" | tr -d ' ') objects under $VF/"
fi

# An object of the bucket, by its key, into a file.
fetch() {
  if [ "$public" = 1 ]; then
    curl -sS --fail --retry 3 --connect-timeout 10 --max-time 120 -o "$2" "$PUBLIC/$1"
  else
    s3 GET "/$1" -H "x-amz-content-sha256: e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855" -o "$2"
  fi
}
# Whatever the bucket's lists hold has to be in DIR's too (an object of the same
# cell and kind, of this bake or another), or the new lists would drop it.
for set in osm open; do
  awk -v k="$VF/$set/index.m7i" '$1 == k { f = 1 } END { exit !f }' "$held" || continue
  fetch "$VF/$set/index.m7i" "$work/index" || die "cannot fetch the bucket's index of $set"
  whole "$work/index" M7BINDX 8 || die "the bucket's index of $set is not whole"
  cells "$work/index" >> "$work/online-cells"
  for cell in $(cells "$work/index"); do
    fetch "$VF/$set/5/$cell.list" "$work/list" || die "cannot fetch the bucket's list of $cell in $set"
    whole "$work/list" M7BLIST 17 || die "the bucket's list of $cell in $set is not whole"
    rows "$set" "$work/list"
  done | cut -d' ' -f1,2 | sort > "$work/online" || die "the bucket's lists of $set could not be read"
  cut -d' ' -f1,2 "$work/$set-rows" | sort | comm -23 "$work/online" - > "$work/dropped"
  [ ! -s "$work/dropped" ] ||
    die "the bucket has $(wc -l < "$work/dropped" | tr -d ' ') objects of $set/ of cells this folder does not hold ($(head -n 3 "$work/dropped" | tr '\n' ';') ...): the folder has to be the whole set"
done
# (a file of metadata/ would stay online as it is, for places it may not fit any more; one of
# overrides/ too, though no list names it)
if [ "$public" = 0 ]; then
  awk -v m="$VF/metadata/" -v o="$VF/overrides/" 'index($1, m) == 1 || index($1, o) == 1' "$held" > "$work/chosen"
elif [ -f "$work/online-cells" ]; then
  sort -u "$work/online-cells" | while read -r cell; do
    for d in starts grounds; do public_line "$VF/metadata/$d/$cell.json" || exit 1; done
  done > "$work/chosen" ||
    die "the public address does not answer for the files of metadata/"
  public_line "$VF/overrides/LICENCE.txt" >> "$work/chosen" || die "the public address does not answer for overrides/"
  for part in osm open ours; do
    line=$(public_line "$VF/overrides/$part/files.txt") || die "the public address does not answer for overrides/"
    [ -n "$line" ] || continue
    fetch "$VF/overrides/$part/files.txt" "$work/list" || die "cannot fetch the list of overrides/$part"
    { echo "$line"; overrides_named "$work/list" | sed "s#^#$VF/overrides/$part/#"; } >> "$work/chosen"
  done
else
  : > "$work/chosen"
fi
while read -r key _; do
  [ -f "$root/${key#"$VF/"}" ] || die "the bucket has $key and $root does not"
done < "$work/chosen"

# The held line of a key, if any.
held_line() { awk -v k="$1" '$1 == k { print; exit }' "$held"; }

# Fixed names: uploaded when their bytes differ (the listing's ETag is the MD5 of a single
# upload), or when the bucket's copy has another Cache-Control (asked of the endpoint).
fixed() { # KEY FILE
  local line cc
  line=$(held_line "$1")
  if [ -n "$line" ] && [ "$(echo "$line" | cut -d' ' -f3)" = "$(md5 "$2")" ]; then
    cc=$(held_cache_control "$1") || die "cannot read $1 from the bucket"
    [ "$cc" = "$(cache_control "$1")" ] && return 0
    echo "publish-world: $1: Cache-Control in the bucket is '$cc': uploaded again" >&2
  fi
  printf '%s\t%s\n' "$1" "$2"
}

while IFS=$'\t' read -r key f; do
  line=$(held_line "$key")
  if [ -z "$line" ]; then
    printf '%s\t%s\n' "$key" "$f"
  elif [ "$(echo "$line" | cut -d' ' -f2)" != "$(size "$f")" ]; then
    die "$key is in the bucket with another size: stopping"
  fi
done < "$work/named" > "$work/objects"
while IFS=$'\t' read -r key f; do fixed "$key" "$f"; done < "$work/fixed-names" > "$work/fixed"

count() { wc -l < "$1" | tr -d ' '; }
mb() { cut -f2 "$1" | while read -r f; do size "$f"; done | awk '{s += $1} END {printf "%.1f", s / 1e6}'; }
echo "to upload: $(count "$work/objects") objects ($(mb "$work/objects") MB), then $(count "$work/fixed") of the licences, the files of metadata/ and overrides/, the lists and the indexes"
if [ "$dry" = 1 ]; then
  cat "$work/objects" "$work/fixed" | cut -f1
  echo "(dry run: nothing written)"
  exit 0
fi

# The objects, each level of both folders whole before the next; then the fixed names.
for level in 11 9; do
  grep -E "^$VF/(osm|open)/$level/" "$work/objects" > "$work/level" || continue
  n=$(count "$work/level")
  tr '\t\n' '\0\0' < "$work/level" | xargs -0 -n 2 -P "${JOBS:-8}" bash -c 'put "$0" "$1"' > "$work/done" ||
    die "level $level: not every object went up and read back (see above); the lists were not touched"
  [ "$(count "$work/done")" = "$n" ] || die "level $level: $(count "$work/done") of $n read back"
  echo "level $level: $n objects up and read back"
done
if [ -s "$work/fixed" ]; then
  tr '\t\n' '\0\0' < "$work/fixed" | xargs -0 -n 2 -P 1 bash -c 'put "$0" "$1"' > "$work/done" ||
    die "a licence, a start, an override, a list or an index did not go up (see above)"
  echo "licences, starts, overrides, lists, indexes: $(count "$work/done") up and read back"
fi
echo "published $dir to $PUBLIC/$VF/"
