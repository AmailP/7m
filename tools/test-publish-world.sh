#!/usr/bin/env bash
# Test scripts/publish-world.sh against a local S3 stand-in (tools/s3-stand-in.py): no
# network, no credentials, nothing outside a temporary folder.
#
#   tools/test-publish-world.sh
#
# Checked: the order (each level whole before the next, the licences, the places, the lists,
# the index last), the folder of the bricks' format (v11/), Cache-Control by key, the
# fixed names read back through the endpoint (the rest through the public address), a
# fixed name held with another Cache-Control uploaded again, paging
# of the bucket's listing, nothing uploaded twice, a changed list uploaded again,
# a damaged read-back stopping the run before the lists, a held object of another size
# stopping it, --dry-run writing nothing, a wrong key refused, the keys read from a keys
# file when they are not in the environment (and never printed); what the lists name and
# nothing else, a set that would drop a brick refused, a damaged list in the bucket stopping
# the run. Needs bash, curl with --aws-sigv4, python3, and the 7m binary for the check
# (M7_BIN, default target/release/7m).
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$PWD
tmp=$(mktemp -d)
pid=
trap '[ -n "$pid" ] && { kill "$pid"; wait "$pid" || true; } 2>/dev/null; rm -rf "$tmp"' EXIT

fail() { echo "FAIL: $*" >&2; exit 1; }
pass() { echo "ok   $*"; }

VF=v11
# Made-up scene bricks with what goes with them: two pictures from above, the list, the
# places, the index, the licences (the objects' bytes do not matter here).
bricks() { # FOLDER CELL:KIND:SUM... of the level-5 cell 4784
  python3 -I - "$@" <<'PY'
import os, struct, sys
root, rows = sys.argv[1], []
for a in sys.argv[2:]:
    t, kind, s = a.split(":")
    code = ["brick", "heights", "coarse", "coarseheights"].index(kind) + 1
    level = 9 if len(t) == 5 else 11
    d = os.path.join(root, "open" if "heights" in kind else "osm", str(level))
    os.makedirs(d, exist_ok=True)
    open(os.path.join(d, "%s.%016x.%s.m7z" % (t, int(s), kind)), "wb").write((a * 40).encode())
    rows.append((int(t.ljust(16, "0"), 16), code, int(s)))
os.makedirs(os.path.join(root, "osm", "5"), exist_ok=True)
open(os.path.join(root, "osm/5/4784.list"), "wb").write(b"M7BLIST\0" + struct.pack("<II", 1, len(rows)) + b"".join(struct.pack("<QBQ", *r) for r in sorted(rows)))
open(os.path.join(root, "osm/5/4784.places"), "w").write("[]")
open(os.path.join(root, "index.m7i"), "wb").write(b"M7BINDX\0" + struct.pack("<IIQ", 1, 1, int("4784".ljust(16, "0"), 16)))
# (two pictures from above and their list, version 2)
body, tops = b"", [(13, "4782114c", 0x31), (11, "4782114", 0x32)]
for level, t, s in tops:
    os.makedirs(os.path.join(root, "osm", str(level)), exist_ok=True)
    open(os.path.join(root, "osm", str(level), "%s.%016x.top.m7p" % (t, s)), "wb").write(b"picture %d" % s)
    body += struct.pack("<BIIQ", level, 0, 0, s)
open(os.path.join(root, "osm/5/4784.top.m7l"), "wb").write(b"M7TOPS\0\0" + struct.pack("<IBBIII", 2, 2, 5, 0, 0, len(tops)) + body + struct.pack("<BIQ", 75, 512, 7) + b"\0" * 8)
for s in ("osm", "open"):
    open(os.path.join(root, s, "LICENCE.txt"), "w").write(s + " licence")
PY
}

# (a folder whose path has a space)
world="$tmp/a world"
rows=(4782114:brick:17 4782114:heights:18 478210c:brick:19 478210c:heights:18 47821:coarse:20 47821:coarseheights:21)
bricks "$world/$VF" "${rows[@]}"

store="$tmp/bucket"
mkdir -p "$store"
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
[ "$(puts)" = 14 ] || fail "14 uploads expected, $(puts) done"
order=$(sed -E "s#^$VF/(osm|open)/(13|11|9)/.*#\\2#" "$store/put.log" | uniq | tr '\n' ' ')
[ "$order" = "13 11 9 $VF/osm/LICENCE.txt $VF/open/LICENCE.txt $VF/osm/5/4784.places $VF/osm/5/4784.top.m7l $VF/osm/5/4784.list $VF/index.m7i " ] || fail "order: $order"
grep -qv "^$VF/" "$store/put.log" && fail "a key outside $VF/: $(grep -v "^$VF/" "$store/put.log")"
pass "first publication: 14 files under $VF/, levels 13 11 9, then the licences, the places, the lists and the index"
cc() { python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["cache_control"])' "$store/objects/$1.meta"; }
for k in osm/5/4784.list osm/5/4784.places osm/5/4784.top.m7l osm/LICENCE.txt open/LICENCE.txt index.m7i; do
  [ "$(cc $VF/$k)" = "public, max-age=300" ] || fail "$k Cache-Control: $(cc $VF/$k)"
done
for k in open/11/478210c.0000000000000012.heights.m7z osm/13/4782114c.0000000000000031.top.m7p; do
  [ "$(cc $VF/$k)" = "public, max-age=31536000, immutable" ] || fail "$k Cache-Control: $(cc $VF/$k)"
done
cmp -s "$store/objects/$VF/osm/LICENCE.txt" "$world/$VF/osm/LICENCE.txt" || fail "licence bytes"
classes=$(cat "$store"/objects/$VF/*/*/*.meta "$store/objects/$VF/osm/LICENCE.txt.meta" | python3 -I -c 'import json, sys; print(sorted({json.loads(l)["class"] for l in sys.stdin.read().replace("}{", "}\n{").splitlines()}))')
[ "$classes" = "[None]" ] || fail "storage classes: $classes"
pass "Cache-Control by key; no storage class asked for; the licence's bytes"
# (the fixed names read back through the endpoint, the objects named by their checksums
# through the public address)
FIXED="^$VF/(osm/5/.*|index.m7i|(osm|open)/LICENCE.txt)\$"
grep -qE "$FIXED" "$store/public.log" && fail "a fixed name read back through the public address: $(grep -E "$FIXED" "$store/public.log" | tr '\n' ' ')"
[ "$(grep -cE "$FIXED" "$store/get.log")" = 6 ] || fail "fixed names read back through the endpoint: $(tr '\n' ' ' < "$store/get.log")"
[ "$(grep -cE "^$VF/(osm|open)/(9|11|13)/" "$store/public.log")" = 8 ] || fail "objects read back through the public address: $(tr '\n' ' ' < "$store/public.log")"
pass "the licences, the places, the lists and the index read back through the endpoint; the objects through the public address"

# 2. Again: nothing to do (the listing comes in pages of five).
publish || { cat "$tmp/out"; fail "the second publication"; }
[ "$(puts)" = 14 ] || fail "uploaded again: $(tail -n +15 "$store/put.log" | tr '\n' ' ')"
grep -q "holds 14 objects" "$tmp/out" || fail "listing: $(grep holds "$tmp/out")"
pass "published again: nothing uploaded, the 14 held objects listed over 3 pages"

# 3. A new brick: it goes up, then the list that names it.
rows+=(4782134:brick:22)
bricks "$world/$VF" "${rows[@]}"
publish || { cat "$tmp/out"; fail "the third publication"; }
[ "$(tail -n +15 "$store/put.log" | tr '\n' ' ')" = "$VF/osm/11/4782134.0000000000000016.brick.m7z $VF/osm/5/4784.list " ] ||
  fail "third: $(tail -n +15 "$store/put.log" | tr '\n' ' ')"
pass "a new brick and the changed list: uploaded, the brick first"

# 4. A read-back that differs: the run stops before the lists.
rows+=(478213c:brick:23)
bricks "$world/$VF" "${rows[@]}"
echo $VF/osm/11/478213c.0000000000000017.brick.m7z > "$store/damage"
n=$(puts)
if publish; then fail "a damaged read-back passed"; fi
grep -q "bytes differ" "$tmp/out" || { cat "$tmp/out"; fail "no word of the damage"; }
grep -q "^$VF/osm/5/" <(tail -n +$((n + 1)) "$store/put.log") && fail "a list went up after a failed level"
rm "$store/damage"
pass "a damaged read-back stops the run; the list not touched"

# 5. A held object of another size: stop, upload nothing.
n=$(puts)
held="$world/$VF/osm/11/4782114.0000000000000011.brick.m7z"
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
    p = os.path.join(d, "4782%05dc.%016x.brick.m7z" % (k, 0x1000 + k))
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
' "$store/objects/$VF/index.m7i"
n=$(puts)
rm -f "$store/head.log" "$store/get.log"
publish || { cat "$tmp/out"; fail "the index's Cache-Control"; }
grep -q "^$VF/index.m7i$" "$store/head.log" || fail "the index's Cache-Control not asked with HEAD"
# (and downloaded twice: read for what it names, and its read-back after the upload)
[ "$(grep -c "^$VF/index.m7i$" "$store/get.log")" = 2 ] || fail "the index downloaded to read its Cache-Control: $(tr '\n' ' ' < "$store/get.log")"
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "$VF/index.m7i " ] || fail "Cache-Control mended: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
[ "$(cc $VF/index.m7i)" = "public, max-age=300" ] || fail "index Cache-Control after: $(cc $VF/index.m7i)"
pass "a fixed name held with another Cache-Control goes up again, alone"

# 11. The list of pictures alone changed: it goes up again, and only it.
# (the same pictures, said to be made from other bricks)
python3 -I -c '
import sys
b = bytearray(open(sys.argv[1], "rb").read()); b[-16] ^= 1; open(sys.argv[1], "wb").write(b)
' "$world/$VF/osm/5/4784.top.m7l"
n=$(puts)
publish || { cat "$tmp/out"; fail "a changed list of pictures"; }
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "$VF/osm/5/4784.top.m7l " ] || fail "a changed list of pictures: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
pass "a changed list of pictures goes up again, alone"

# 12. A damaged list in the bucket: the run stops before any upload.
cp "$store/objects/$VF/osm/5/4784.list" "$tmp/kept"
printf 'not a list' > "$store/objects/$VF/osm/5/4784.list"
n=$(puts)
if publish; then fail "a damaged list in the bucket passed"; fi
grep -q "the bucket's list of 4784 is not whole" "$tmp/out" || { cat "$tmp/out"; fail "no word of the damaged list"; }
[ "$(puts)" = "$n" ] || fail "uploaded after a damaged list"
mv "$tmp/kept" "$store/objects/$VF/osm/5/4784.list"
pass "a damaged list in the bucket stops the run before any upload"

# 13. A bucket with nothing in it: an object no list names stays behind; the dry run through
# the public address needs no keys; a set without a brick the bucket holds is refused.
rm -r "$store/objects/$VF"
set11="$tmp/a set"
bricks "$set11/v11" 4782114:brick:17 4782114:heights:18 478210c:brick:19 478210c:heights:18 47821:coarse:20 47821:coarseheights:21
echo stray > "$set11/v11/osm/11/4782114.00000000000000ff.brick.m7z"
echo stray > "$set11/v11/osm/13/4782114c.00000000000000fe.top.m7p"
publish11() { scripts/publish-world.sh --no-check "$@" "$set11" > "$tmp/out" 2>&1; }
n=$(puts)
env -u R2_ACCESS_KEY_ID -u R2_SECRET_ACCESS_KEY scripts/publish-world.sh --no-check --dry-run --public "$set11" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "the bricks' dry run"; }
[ "$(puts)" = "$n" ] || fail "the bricks' dry run wrote"
grep -q "holds 0 of the folder's 14 files" "$tmp/out" || { cat "$tmp/out"; fail "the bricks' dry run: what is held"; }
[ "$(grep -c '^v11/' "$tmp/out")" = 14 ] || { cat "$tmp/out"; fail "the bricks' dry run: what would go up"; }
if scripts/publish-world.sh --no-check --public "$set11" > "$tmp/out" 2>&1; then fail "--public without --dry-run passed"; fi
publish11 || { cat "$tmp/out"; fail "the bricks' publication"; }
new=$(tail -n +$((n + 1)) "$store/put.log")
[ "$(echo "$new" | sed -E 's#^v11/(osm|open)/(13|11|9)/.*#\2#' | uniq | tr '\n' ' ')" = "13 11 9 v11/osm/LICENCE.txt v11/open/LICENCE.txt v11/osm/5/4784.places v11/osm/5/4784.top.m7l v11/osm/5/4784.list v11/index.m7i " ] || fail "the bricks' order: $new"
echo "$new" | grep -qE "00000000000000f[ef]" && fail "an object no list names went up"
for k in osm/5/4784.list osm/5/4784.places osm/5/4784.top.m7l osm/LICENCE.txt open/LICENCE.txt index.m7i; do
  [ "$(cc v11/$k)" = "public, max-age=300" ] || fail "$k Cache-Control: $(cc v11/$k)"
done
[ "$(cc v11/open/11/478210c.0000000000000012.heights.m7z)" = "public, max-age=31536000, immutable" ] || fail "heights Cache-Control"
n=$(puts)
publish11 || { cat "$tmp/out"; fail "the bricks again"; }
[ "$(puts)" = "$n" ] || fail "bricks uploaded again"
M7_BIN=$(type -P true) scripts/publish-world.sh --dry-run --public "$set11" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "the dry run of what is online"; }
grep -q "holds 14 of the folder's 14 files" "$tmp/out" && ! grep -q '^v11/' "$tmp/out" || { cat "$tmp/out"; fail "the dry run of what is online"; }
set11="$tmp/half a set"
bricks "$set11/v11" 4782114:brick:33 4782114:heights:18 47821:coarse:20 47821:coarseheights:21
for how in "" "--dry-run --public"; do
  # shellcheck disable=SC2086
  if publish11 $how; then fail "a set without a brick the bucket holds passed"; fi
  grep -q "the bucket has 2 objects of cells this folder does not hold" "$tmp/out" || { cat "$tmp/out"; fail "no word of the bricks that would go"; }
done
[ "$(puts)" = "$n" ] || fail "uploaded before the refusal"
set11="$tmp/a set"
mv "$set11/v11/osm/13/4782114c.0000000000000031.top.m7p" "$tmp/kept"
if publish11; then fail "a listed picture that is missing passed"; fi
grep -q "lists a picture of level 13, 0000000000000031, that is not in" "$tmp/out" || { cat "$tmp/out"; fail "no word of the missing picture"; }
mv "$tmp/kept" "$set11/v11/osm/13/4782114c.0000000000000031.top.m7p"
mv "$set11/v11/osm/5/4784.top.m7l" "$tmp/kept"
if publish11; then fail "a folder without the pictures the bucket has passed"; fi
grep -q "the bucket has pictures of cell 4784" "$tmp/out" || { cat "$tmp/out"; fail "no word of the bucket's pictures"; }
mv "$tmp/kept" "$set11/v11/osm/5/4784.top.m7l"
# (what we chose for the game: its licence and the starts go up before the places, with the lists'
# Cache-Control, read back through the endpoint; a set without a file of it the bucket has is refused)
mkdir -p "$set11/v11/metadata/starts"
echo licence > "$set11/v11/metadata/LICENCE.txt"
echo '{"starts": []}' > "$set11/v11/metadata/starts/4784.json"
echo stray > "$set11/v11/metadata/starts/notes.txt"
rm -f "$store/public.log"
n=$(puts)
publish11 || { cat "$tmp/out"; fail "the starts"; }
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "v11/metadata/LICENCE.txt v11/metadata/starts/4784.json " ] || fail "the starts: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
[ "$(cc v11/metadata/starts/4784.json)" = "public, max-age=300" ] || fail "the starts' Cache-Control: $(cc v11/metadata/starts/4784.json)"
if [ -f "$store/public.log" ] && grep -q "^v11/metadata/" "$store/public.log"; then fail "a start read back through the public address"; fi
n=$(puts)
publish11 || { cat "$tmp/out"; fail "the starts again"; }
[ "$(puts)" = "$n" ] || fail "the starts uploaded again"
mv "$set11/v11/metadata" "$tmp/kept"
for how in "" "--dry-run --public"; do
  # shellcheck disable=SC2086
  if publish11 $how; then fail "a folder without the starts the bucket has passed"; fi
  grep -q "the bucket has v11/metadata/" "$tmp/out" || { cat "$tmp/out"; fail "no word of the bucket's starts"; }
done
mv "$tmp/kept" "$set11/v11/metadata"
rm "$tmp/a set/v11/osm/9/"*
set11="$tmp/a set"
if publish11; then fail "a listed object that is missing passed"; fi
grep -q "is listed and not in" "$tmp/out" || { cat "$tmp/out"; fail "no word of the missing object"; }
cp "$set11/v11/osm/5/4784.list" "$set11/v11/osm/5/1314.list"
if publish11; then fail "a list the index does not name passed"; fi
grep -q "does not name the lists" "$tmp/out" || { cat "$tmp/out"; fail "no word of the list the index does not name"; }
rm "$set11/v11/osm/5/1314.list"
# (the real check, on a folder of another name)
mv "$set11/v11" "$set11/bricks"
if scripts/publish-world.sh --dry-run --public "$set11/bricks" > "$tmp/out" 2>&1; then fail "made-up objects passed the check"; fi
grep -q "$set11/bricks: .* faults" "$tmp/out" || { cat "$tmp/out"; fail "the check did not read the folder given"; }
pass "scene bricks: what the lists name, then licences, places, lists, index; a dry run without keys; what we chose for the game with them; a set that would drop a brick or a start refused"

echo "PUBLISH TEST PASSED"
