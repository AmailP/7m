#!/usr/bin/env bash
# Test scripts/publish-world.sh against a local S3 stand-in (tools/s3-stand-in.py): no
# network, no credentials, nothing outside a temporary folder.
#
#   tools/test-publish-world.sh
#
# Checked: the order (each level whole before the next, the licences, the lists, the two
# indexes last), the folder of the bricks' format (v12/), nothing outside it asked for or changed, Cache-Control by key, the
# fixed names read back through the endpoint (the rest through the public address), a
# fixed name held with another Cache-Control uploaded again, paging
# of the bucket's listing, nothing uploaded twice, a changed list uploaded again,
# a damaged read-back stopping the run before the lists, a held object of another size
# stopping it, --dry-run writing nothing, a wrong key refused, the keys read from a keys
# file when they are not in the environment (and never printed); what the lists name and
# nothing else, what we chose for the game (metadata/) with it, a set that would drop a brick or a
# file of metadata/ refused, a damaged list in the bucket stopping
# the run; the overrides (overrides/) with the fixed names, a set that would drop one refused. Needs bash, curl with --aws-sigv4, python3, and the 7m binary for the check
# (M7_BIN, default target/release/7m).
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$PWD
tmp=$(mktemp -d)
pid=
trap '[ -n "$pid" ] && { kill "$pid"; wait "$pid" || true; } 2>/dev/null; rm -rf "$tmp"' EXIT

fail() { echo "FAIL: $*" >&2; exit 1; }
pass() { echo "ok   $*"; }

VF=v12
# Made-up scene bricks: the objects of both folders, their lists, indexes and licences (the
# objects' bytes do not matter here).
bricks() { # FOLDER CELL:KIND:SUM... of the level-5 cell 4784
  python3 -I - "$@" <<'PY'
import os, struct, sys
root, rows = sys.argv[1], {"osm": [], "open": []}
kinds = {"map": ("osm", 5), "mapfar": ("osm", 8), "ground": ("open", 6), "far": ("open", 7), "platforms": ("open", 9)}
for a in sys.argv[2:]:
    t, kind, s = a.split(":")
    home, code = kinds[kind]
    d = os.path.join(root, home, "9" if len(t) == 5 else "11")
    os.makedirs(d, exist_ok=True)
    open(os.path.join(d, "%s.%016x.%s.m7z" % (t, int(s), kind)), "wb").write((a * 40).encode())
    rows[home].append((int(t.ljust(16, "0"), 16), code, int(s)))
for home, v in rows.items():
    os.makedirs(os.path.join(root, home, "5"), exist_ok=True)
    open(os.path.join(root, home, "5/4784.list"), "wb").write(b"M7BLIST\0" + struct.pack("<II", 1, len(v)) + b"".join(struct.pack("<QBQ", *r) for r in sorted(v)))
    open(os.path.join(root, home, "index.m7i"), "wb").write(b"M7BINDX\0" + struct.pack("<IIQ", 1, 1, int("4784".ljust(16, "0"), 16)))
    open(os.path.join(root, home, "LICENCE.txt"), "w").write(home + " licence")
PY
}

# (a folder whose path has a space)
world="$tmp/a world"
rows=(4782114:map:17 4782114:ground:18 478210c:map:19 478210c:ground:18 47821:mapfar:20 47821:far:21)
bricks "$world/$VF" "${rows[@]}"

store="$tmp/bucket"
mkdir -p "$store/objects/v11"
# (an older format's file beside it, which stays as it is)
echo old > "$store/objects/v11/index.m7i"
echo '{"cache_control": "", "etag": "x", "class": null}' > "$store/objects/v11/index.m7i.meta"
port=$(python3 -I -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
python3 -I "$ROOT/tools/s3-stand-in.py" "$port" "$store" world-test AKTEST SKTEST/secret auto &
pid=$!
for _ in $(seq 50); do curl -s -o /dev/null "http://127.0.0.1:$port/public/x" && break; sleep 0.1; done

export M7_WORLD_BUCKET=world-test M7_WORLD_REGION=auto
export M7_WORLD_ENDPOINT="http://127.0.0.1:$port" M7_WORLD_PUBLIC="http://127.0.0.1:$port/public"
export R2_ACCESS_KEY_ID=AKTEST R2_SECRET_ACCESS_KEY=SKTEST/secret
# (no keys file of the machine's is ever read here)
export M7_WORLD_KEYS="$tmp/no-keys-here"
publish() { scripts/publish-world.sh --no-check "$@" "$world" > "$tmp/out" 2>&1; }
puts() { [ -f "$store/put.log" ] && wc -l < "$store/put.log" | tr -d ' ' || echo 0; }

# 1. A first publication.
publish || { cat "$tmp/out"; fail "the first publication"; }
[ "$(puts)" = 12 ] || fail "12 uploads expected, $(puts) done"
order=$(sed -E "s#^$VF/(osm|open)/(11|9)/.*#\\2#" "$store/put.log" | uniq | tr '\n' ' ')
[ "$order" = "11 9 $VF/osm/LICENCE.txt $VF/open/LICENCE.txt $VF/osm/5/4784.list $VF/open/5/4784.list $VF/osm/index.m7i $VF/open/index.m7i " ] || fail "order: $order"
grep -qv "^$VF/" "$store/put.log" && fail "a key outside $VF/: $(grep -v "^$VF/" "$store/put.log")"
pass "first publication: 12 files under $VF/, levels 11 9, then the licences, the lists and the two indexes"
cc() { python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["cache_control"])' "$store/objects/$1.meta"; }
for k in osm/5/4784.list open/5/4784.list osm/LICENCE.txt open/LICENCE.txt osm/index.m7i open/index.m7i; do
  [ "$(cc $VF/$k)" = "public, max-age=300" ] || fail "$k Cache-Control: $(cc $VF/$k)"
done
for k in open/11/478210c.0000000000000012.ground.m7z osm/9/47821.0000000000000014.mapfar.m7z; do
  [ "$(cc $VF/$k)" = "public, max-age=31536000, immutable" ] || fail "$k Cache-Control: $(cc $VF/$k)"
done
cmp -s "$store/objects/$VF/osm/LICENCE.txt" "$world/$VF/osm/LICENCE.txt" || fail "licence bytes"
classes=$(cat "$store"/objects/$VF/*/*/*.meta "$store/objects/$VF/osm/LICENCE.txt.meta" | python3 -I -c 'import json, sys; print(sorted({json.loads(l)["class"] for l in sys.stdin.read().replace("}{", "}\n{").splitlines()}))')
[ "$classes" = "[None]" ] || fail "storage classes: $classes"
pass "Cache-Control by key; no storage class asked for; the licence's bytes"
# (the fixed names read back through the endpoint, the objects named by their checksums
# through the public address)
FIXED="^$VF/(osm|open)/(5/.*|index.m7i|LICENCE.txt)\$"
grep -qE "$FIXED" "$store/public.log" && fail "a fixed name read back through the public address: $(grep -E "$FIXED" "$store/public.log" | tr '\n' ' ')"
[ "$(grep -cE "$FIXED" "$store/get.log")" = 6 ] || fail "fixed names read back through the endpoint: $(tr '\n' ' ' < "$store/get.log")"
[ "$(grep -cE "^$VF/(osm|open)/(9|11)/" "$store/public.log")" = 6 ] || fail "objects read back through the public address: $(tr '\n' ' ' < "$store/public.log")"
pass "the licences, the lists and the indexes read back through the endpoint; the objects through the public address"

# 2. Again: nothing to do (the listing comes in pages of five).
publish || { cat "$tmp/out"; fail "the second publication"; }
[ "$(puts)" = 12 ] || fail "uploaded again: $(tail -n +13 "$store/put.log" | tr '\n' ' ')"
grep -q "holds 12 objects" "$tmp/out" || fail "listing: $(grep holds "$tmp/out")"
pass "published again: nothing uploaded, the 12 held objects listed over 3 pages"

# 3. A new brick: it goes up, then the list that names it.
rows+=(4782134:map:22)
bricks "$world/$VF" "${rows[@]}"
publish || { cat "$tmp/out"; fail "the third publication"; }
[ "$(tail -n +13 "$store/put.log" | tr '\n' ' ')" = "$VF/osm/11/4782134.0000000000000016.map.m7z $VF/osm/5/4784.list " ] ||
  fail "third: $(tail -n +13 "$store/put.log" | tr '\n' ' ')"
pass "a new brick and the changed list: uploaded, the brick first"
n=$(puts)
rows+=(4782134:platforms:24)
bricks "$world/$VF" "${rows[@]}"
publish || { cat "$tmp/out"; fail "a brick's level platforms"; }
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "$VF/open/11/4782134.0000000000000018.platforms.m7z $VF/open/5/4784.list " ] ||
  fail "platforms: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
pass "a brick's level platforms go up with the ground's list"

# 4. A read-back that differs: the run stops before the lists.
rows+=(478213c:map:23)
bricks "$world/$VF" "${rows[@]}"
echo $VF/osm/11/478213c.0000000000000017.map.m7z > "$store/damage"
n=$(puts)
if publish; then fail "a damaged read-back passed"; fi
grep -q "bytes differ" "$tmp/out" || { cat "$tmp/out"; fail "no word of the damage"; }
grep -qE "^$VF/(osm|open)/5/" <(tail -n +$((n + 1)) "$store/put.log") && fail "a list went up after a failed level"
rm "$store/damage"
pass "a damaged read-back stops the run; the list not touched"

# 5. A held object of another size: stop, upload nothing.
n=$(puts)
held="$world/$VF/osm/11/4782114.0000000000000011.map.m7z"
cp "$held" "$tmp/kept"
head -c 999 /dev/urandom > "$held"
if publish; then fail "another size passed"; fi
grep -q "another size" "$tmp/out" || { cat "$tmp/out"; fail "no word of the size"; }
[ "$(puts)" = "$n" ] || fail "uploaded after a size mismatch"
mv "$tmp/kept" "$held"
pass "a held object of another size stops the run before any upload"

# 6. --dry-run: says what, writes nothing.
n=$(puts)
publish --dry-run || { cat "$tmp/out"; fail "dry run"; }
[ "$(puts)" = "$n" ] || fail "the dry run wrote"
grep -q "^$VF/osm/5/4784.list$" "$tmp/out" || fail "the dry run does not list the changed list"
pass "--dry-run lists what would go up and writes nothing"

# 7. A wrong key: refused at the listing.
if R2_SECRET_ACCESS_KEY=wrong scripts/publish-world.sh --no-check "$world" > "$tmp/out" 2>&1; then fail "a wrong key passed"; fi
grep -q "cannot list" "$tmp/out" || { cat "$tmp/out"; fail "no word of the refusal"; }
grep -q "wrong" "$tmp/out" && fail "the secret was printed"
pass "a wrong key is refused, and not printed"

# 8. A large bucket (1,000 keys a page, 2,500 held): listed quickly.
python3 -I -c '
import hashlib, json, os, sys
store = sys.argv[1]
for k in range(2500):
    d = os.path.join(store, "objects", sys.argv[2], "osm", "11")
    p = os.path.join(d, "4782%05dc.%016x.map.m7z" % (k, 0x1000 + k))
    open(p, "wb").write(b"x")
    json.dump({"cache_control": "", "etag": hashlib.md5(b"x").hexdigest(), "class": None}, open(p + ".meta", "w"))
' "$store" "$VF"
echo 1000 > "$store/page"
t0=$(date +%s)
timeout 120 scripts/publish-world.sh --no-check --dry-run "$world" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "listing a large bucket"; }
t=$(( $(date +%s) - t0 ))
grep -q "holds 25[0-9][0-9] objects" "$tmp/out" || fail "listing: $(grep holds "$tmp/out")"
[ "$t" -le 30 ] || fail "listing 2,500 keys in pages of 1,000 took $t s"
pass "a bucket of 2,500 keys in pages of 1,000 listed in $t s"

# 9. The keys from a keys file (NAME=value lines, `export` and quotes allowed, a comment
# and a command that must not run), with none in the environment; a missing file or a file
# without them refused, the secret never printed.
keyfile="$tmp/r2 keys.env"
printf '# the upload keys\nexport R2_ACCESS_KEY_ID="AKTEST"\nR2_SECRET_ACCESS_KEY=SKTEST/secret\r\nOTHER=$(touch %s)\n' "'$tmp/ran'" > "$keyfile"
chmod 600 "$keyfile"
env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY M7_WORLD_KEYS="$keyfile" scripts/publish-world.sh --no-check --dry-run "$world" > "$tmp/out" 2>&1 ||
  { cat "$tmp/out"; fail "keys from a file"; }
grep -q "holds" "$tmp/out" || { cat "$tmp/out"; fail "keys from a file: no listing"; }
grep -q "warning" "$tmp/out" && fail "a file of mode 600 warned about"
[ -e "$tmp/ran" ] && fail "the keys file was run"
grep -q "SKTEST" "$tmp/out" && fail "the secret was printed"
chmod 644 "$keyfile"
env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY M7_WORLD_KEYS="$keyfile" scripts/publish-world.sh --no-check --dry-run "$world" > "$tmp/out" 2>&1 ||
  { cat "$tmp/out"; fail "keys from a readable file"; }
grep -q "can be read by others" "$tmp/out" || fail "no warning for a file others can read"
if env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY M7_WORLD_KEYS="$tmp/none.env" scripts/publish-world.sh --no-check "$world" > "$tmp/out" 2>&1; then fail "no keys passed"; fi
grep -q "no keys file" "$tmp/out" || { cat "$tmp/out"; fail "no word of the missing keys file"; }
printf 'S3_ACCESS_KEY_ID=AKTEST\nS3_SECRET_ACCESS_KEY="SKTEST/secret"\n' > "$tmp/s3 keys.env"
chmod 600 "$tmp/s3 keys.env"
env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY M7_WORLD_KEYS="$tmp/s3 keys.env" scripts/publish-world.sh --no-check --dry-run "$world" > "$tmp/out" 2>&1 ||
  { cat "$tmp/out"; fail "keys under the S3_ names in a file"; }
env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY S3_ACCESS_KEY_ID=AKTEST S3_SECRET_ACCESS_KEY=SKTEST/secret M7_WORLD_KEYS="$tmp/none.env" \
  scripts/publish-world.sh --no-check --dry-run "$world" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "keys under the S3_ names in the environment"; }
grep -q "SKTEST" "$tmp/out" && fail "the secret was printed"
echo "R2_ACCESS_KEY_ID=AKTEST" > "$tmp/half.env"
if env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY M7_WORLD_KEYS="$tmp/half.env" scripts/publish-world.sh --no-check "$world" > "$tmp/out" 2>&1; then fail "half the keys passed"; fi
grep -q "holds no" "$tmp/out" || { cat "$tmp/out"; fail "no word of the missing secret"; }
pass "the keys from a keys file or under the S3_ names (not run, not printed; a warning when others can read it); none, or half, refused"

# 10. A fixed name held with the bytes but another Cache-Control (an index uploaded once
# with the year's): uploaded again, nothing else.
rm -f "$store/page"
publish || { cat "$tmp/out"; fail "the set, up to date"; }
python3 -I -c '
import json, sys
p = sys.argv[1] + ".meta"
m = json.load(open(p)); m["cache_control"] = "public, max-age=31536000, immutable"; json.dump(m, open(p, "w"))
' "$store/objects/$VF/open/index.m7i"
n=$(puts)
rm -f "$store/head.log" "$store/get.log"
publish || { cat "$tmp/out"; fail "the index's Cache-Control"; }
grep -q "^$VF/open/index.m7i$" "$store/head.log" || fail "the index's Cache-Control not asked with HEAD"
# (and downloaded twice: read for what it names, and its read-back after the upload)
[ "$(grep -c "^$VF/open/index.m7i$" "$store/get.log")" = 2 ] || fail "the index downloaded to read its Cache-Control: $(tr '\n' ' ' < "$store/get.log")"
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "$VF/open/index.m7i " ] || fail "Cache-Control mended: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
[ "$(cc $VF/open/index.m7i)" = "public, max-age=300" ] || fail "index Cache-Control after: $(cc $VF/open/index.m7i)"
pass "a fixed name held with another Cache-Control goes up again, alone"

# 11. A damaged list in the bucket: the run stops before any upload.
cp "$store/objects/$VF/osm/5/4784.list" "$tmp/kept"
printf 'not a list' > "$store/objects/$VF/osm/5/4784.list"
n=$(puts)
if publish; then fail "a damaged list in the bucket passed"; fi
grep -q "the bucket's list of 4784 in osm is not whole" "$tmp/out" || { cat "$tmp/out"; fail "no word of the damaged list"; }
[ "$(puts)" = "$n" ] || fail "uploaded after a damaged list"
mv "$tmp/kept" "$store/objects/$VF/osm/5/4784.list"
pass "a damaged list in the bucket stops the run before any upload"

# 12. A bucket with nothing in it: an object no list names stays behind; the dry run through
# the public address needs no keys; a set without a brick the bucket holds is refused.
rm -r "$store/objects/$VF"
set12="$tmp/a set"
bricks "$set12/v12" 4782114:map:17 4782114:ground:18 478210c:map:19 478210c:ground:18 47821:mapfar:20 47821:far:21
echo stray > "$set12/v12/osm/11/4782114.00000000000000ff.map.m7z"
echo stray > "$set12/v12/open/11/4782114.00000000000000fe.ground.m7z"
publish12() { scripts/publish-world.sh --no-check "$@" "$set12" > "$tmp/out" 2>&1; }
n=$(puts)
env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY scripts/publish-world.sh --no-check --dry-run --public "$set12" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "the bricks' dry run"; }
[ "$(puts)" = "$n" ] || fail "the bricks' dry run wrote"
grep -q "holds 0 of the folder's 12 files" "$tmp/out" || { cat "$tmp/out"; fail "the bricks' dry run: what is held"; }
[ "$(grep -c '^v12/' "$tmp/out")" = 12 ] || { cat "$tmp/out"; fail "the bricks' dry run: what would go up"; }
if scripts/publish-world.sh --no-check --public "$set12" > "$tmp/out" 2>&1; then fail "--public without --dry-run passed"; fi
publish12 || { cat "$tmp/out"; fail "the bricks' publication"; }
new=$(tail -n +$((n + 1)) "$store/put.log")
[ "$(echo "$new" | sed -E 's#^v12/(osm|open)/(11|9)/.*#\2#' | uniq | tr '\n' ' ')" = "11 9 v12/osm/LICENCE.txt v12/open/LICENCE.txt v12/osm/5/4784.list v12/open/5/4784.list v12/osm/index.m7i v12/open/index.m7i " ] || fail "the bricks' order: $new"
echo "$new" | grep -qE "00000000000000f[ef]" && fail "an object no list names went up"
for k in osm/5/4784.list open/5/4784.list osm/LICENCE.txt open/LICENCE.txt osm/index.m7i open/index.m7i; do
  [ "$(cc v12/$k)" = "public, max-age=300" ] || fail "$k Cache-Control: $(cc v12/$k)"
done
[ "$(cc v12/open/11/478210c.0000000000000012.ground.m7z)" = "public, max-age=31536000, immutable" ] || fail "ground Cache-Control"
n=$(puts)
publish12 || { cat "$tmp/out"; fail "the bricks again"; }
[ "$(puts)" = "$n" ] || fail "bricks uploaded again"
M7_BIN=$(type -P true) scripts/publish-world.sh --dry-run --public "$set12" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "the dry run of what is online"; }
grep -q "holds 12 of the folder's 12 files" "$tmp/out" && ! grep -q '^v12/' "$tmp/out" || { cat "$tmp/out"; fail "the dry run of what is online"; }
set12="$tmp/half a set"
bricks "$set12/v12" 4782114:map:33 4782114:ground:18 47821:mapfar:20 47821:far:21
for how in "" "--dry-run --public"; do
  # shellcheck disable=SC2086
  if publish12 $how; then fail "a set without a brick the bucket holds passed"; fi
  grep -q "the bucket has 1 objects of osm/ of cells this folder does not hold" "$tmp/out" || { cat "$tmp/out"; fail "no word of the bricks that would go"; }
done
[ "$(puts)" = "$n" ] || fail "uploaded before the refusal"
set12="$tmp/a set"
# (what we chose for the game: its licence and the starts go up before the lists, with the lists'
# Cache-Control, read back through the endpoint; a set without a file of it the bucket has is refused)
mkdir -p "$set12/v12/metadata/starts" "$set12/v12/metadata/grounds"
echo licence > "$set12/v12/metadata/LICENCE.txt"
echo '{"starts": []}' > "$set12/v12/metadata/starts/4784.json"
echo '{"grounds": []}' > "$set12/v12/metadata/grounds/4784.json"
echo stray > "$set12/v12/metadata/starts/notes.txt"
bricks "$set12/v12" 4782114:map:17 4782114:ground:18 478210c:map:19 478210c:ground:18 47821:mapfar:20 47821:far:21 4782134:map:22
rm -f "$store/public.log"
publish12 || { cat "$tmp/out"; fail "the starts"; }
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "v12/osm/11/4782134.0000000000000016.map.m7z v12/metadata/LICENCE.txt v12/metadata/starts/4784.json v12/metadata/grounds/4784.json v12/osm/5/4784.list " ] || fail "the starts: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
for k in LICENCE.txt starts/4784.json grounds/4784.json; do
  [ "$(cc v12/metadata/$k)" = "public, max-age=300" ] || fail "metadata/$k Cache-Control: $(cc v12/metadata/$k)"
done
if grep -q "^v12/metadata/" "$store/public.log"; then fail "a file of metadata/ read back through the public address"; fi
n=$(puts)
publish12 || { cat "$tmp/out"; fail "the starts again"; }
[ "$(puts)" = "$n" ] || fail "the starts uploaded again"
mv "$set12/v12/metadata" "$tmp/kept"
for how in "" "--dry-run --public"; do
  # shellcheck disable=SC2086
  if publish12 $how; then fail "a set without the starts the bucket has passed"; fi
  grep -q "the bucket has v12/metadata/.* and .* does not" "$tmp/out" || { cat "$tmp/out"; fail "no word of the bucket's starts"; }
done
[ "$(puts)" = "$n" ] || fail "uploaded before the refusal of a set without the starts"
mv "$tmp/kept" "$set12/v12/metadata"
rm "$set12/v12/osm/9/"*
if publish12; then fail "a listed object that is missing passed"; fi
grep -q "is listed and not in" "$tmp/out" || { cat "$tmp/out"; fail "no word of the missing object"; }
cp "$set12/v12/osm/5/4784.list" "$set12/v12/osm/5/1314.list"
if publish12; then fail "a list the index does not name passed"; fi
grep -q "does not name the lists" "$tmp/out" || { cat "$tmp/out"; fail "no word of the list the index does not name"; }
rm "$set12/v12/osm/5/1314.list"
# (one index alone, and the older format, are refused by name)
mv "$set12/v12/open/index.m7i" "$tmp/kept"
if publish12; then fail "a folder with one index passed"; fi
grep -q "holds no scene bricks" "$tmp/out" || { cat "$tmp/out"; fail "no word of the missing index"; }
mv "$tmp/kept" "$set12/v12/open/index.m7i"
mkdir -p "$tmp/old/v11/osm"
echo old > "$tmp/old/v11/index.m7i"
if scripts/publish-world.sh --no-check "$tmp/old" > "$tmp/out" 2>&1; then fail "bricks of the older format passed"; fi
grep -q "older format v11" "$tmp/out" || { cat "$tmp/out"; fail "no word of the older format"; }
grep -hq '^v11/' "$store"/*.log && fail "a file of the older format was asked for or changed"
[ "$(cat "$store/objects/v11/index.m7i")" = old ] || fail "the older format's file changed"
# (the real check, on a folder of another name)
mv "$set12/v12" "$set12/bricks"
if scripts/publish-world.sh --dry-run --public "$set12/bricks" > "$tmp/out" 2>&1; then fail "made-up objects passed the check"; fi
grep -q "$set12/bricks: .* faults" "$tmp/out" || { cat "$tmp/out"; fail "the check did not read the folder given"; }
pass "scene bricks: what the lists name, then licences, lists, indexes; a dry run without keys; what we chose for the game with them; a set that would drop a brick or a start refused"

# 13. The overrides: their files go up after the bricks' objects and before the lists, each part's
# files.txt after the files it names, with the lists' Cache-Control and read back through the endpoint.
rm -r "$store/objects/$VF"
set12="$tmp/a set with overrides"
bricks "$set12/v12" 4782114:map:17 4782114:ground:18 47821:mapfar:20 47821:far:21
over="$set12/v12/overrides" at=v12/overrides
mkdir -p "$over/ours/models" "$over/open"
echo licence > "$over/LICENCE.txt"
listed() { # PART FILE...: that part's files.txt (the checksums do not matter here)
  local part=$1; shift
  { echo "# path, bytes, checksum (tabs between)"
    for f in "$@"; do printf '%s\t%s\t%016x\n' "$f" "$(wc -c < "$over/$part/$f" | tr -d ' ')" 1; done; } > "$over/$part/files.txt"
}
echo "glTF tree" > "$over/ours/models/tree.glb"
echo "()" > "$over/ours/trees.ron"
echo "()" > "$over/open/tower.ron"
echo stray > "$over/open/.DS_Store"
listed ours models/tree.glb trees.ron
listed open tower.ron
n=$(puts)
rm -f "$store/public.log" "$store/get.log"
publish12 || { cat "$tmp/out"; fail "the overrides"; }
new=$(tail -n +$((n + 1)) "$store/put.log" | sed -E 's#^v12/(osm|open)/(11|9)/.*#\2#' | uniq | tr '\n' ' ')
[ "$new" = "11 9 v12/osm/LICENCE.txt v12/open/LICENCE.txt $at/LICENCE.txt $at/open/tower.ron $at/open/files.txt $at/ours/models/tree.glb $at/ours/trees.ron $at/ours/files.txt v12/osm/5/4784.list v12/open/5/4784.list v12/osm/index.m7i v12/open/index.m7i " ] ||
  fail "the overrides' order: $new"
for k in LICENCE.txt open/tower.ron open/files.txt ours/models/tree.glb ours/trees.ron ours/files.txt; do
  [ "$(cc $at/$k)" = "public, max-age=300" ] || fail "overrides/$k Cache-Control: $(cc $at/$k)"
  grep -q "^$at/$k\$" "$store/get.log" || fail "overrides/$k not read back through the endpoint"
done
if grep -q "^$at/" "$store/public.log"; then fail "a file of overrides/ read back through the public address"; fi
n=$(puts)
publish12 || { cat "$tmp/out"; fail "the overrides again"; }
[ "$(puts)" = "$n" ] || fail "the overrides uploaded again"
# (a file changed goes up, though its size is the same)
echo "glTF trea" > "$over/ours/models/tree.glb"
publish12 || { cat "$tmp/out"; fail "a changed override"; }
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "$at/ours/models/tree.glb " ] || fail "a changed override: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY scripts/publish-world.sh --no-check --dry-run --public "$set12" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "the dry run of the overrides online"; }
grep -q "holds 16 of the folder's 16 files" "$tmp/out" && ! grep -q '^v12/' "$tmp/out" || { cat "$tmp/out"; fail "the dry run of the overrides online: $(cat "$tmp/out")"; }
# (without a file of the bucket's: one file, a whole part, and the whole folder)
n=$(puts)
refused() { # WHAT
  for how in "" "--dry-run --public"; do
    # shellcheck disable=SC2086
    if publish12 $how; then fail "a set without the overrides the bucket has passed ($1)"; fi
    grep -q "the bucket has $at/.* and .* does not" "$tmp/out" || { cat "$tmp/out"; fail "no word of the bucket's overrides ($1)"; }
  done
}
mv "$over/ours/trees.ron" "$tmp/kept"; listed ours models/tree.glb
refused "a file"
mv "$tmp/kept" "$over/ours/trees.ron"; listed ours models/tree.glb trees.ron
mv "$over/open" "$tmp/kept"
refused "a part"
mv "$tmp/kept" "$over/open"
mv "$over" "$tmp/kept"
refused "the folder"
mv "$tmp/kept" "$over"
# (a file its list names and that is not there; a part without its list)
mv "$over/ours/trees.ron" "$tmp/kept"
if publish12; then fail "a list that names a missing file passed"; fi
grep -q "overrides/ours/trees.ron" "$tmp/out" || { cat "$tmp/out"; fail "no word of the missing file"; }
mv "$tmp/kept" "$over/ours/trees.ron"
mv "$over/ours/files.txt" "$tmp/kept"
if publish12; then fail "a part without its list passed"; fi
grep -q "overrides/ours/files.txt" "$tmp/out" || { cat "$tmp/out"; fail "no word of the missing list"; }
mv "$tmp/kept" "$over/ours/files.txt"
[ "$(puts)" = "$n" ] || fail "uploaded before a refusal"
publish12 || { cat "$tmp/out"; fail "the overrides, whole again"; }
[ "$(puts)" = "$n" ] || fail "the overrides uploaded a third time"
pass "the overrides: after the bricks and before the lists, each part's list after its files; a set that would drop one refused"

echo "PUBLISH TEST PASSED"
