#!/usr/bin/env bash
# Test scripts/publish-world.sh against a local S3 stand-in (tools/s3-stand-in.py): no
# network, no credentials, nothing outside a temporary folder.
#
#   tools/test-publish-world.sh
#
# Checked: the order (each level whole before its parents, the licence and the directories
# last), Cache-Control by key, paging of the bucket's listing, nothing uploaded twice, a
# changed directory uploaded again, pictures from above and their lists, a damaged
# read-back stopping the run before the directories, a held object of another size stopping it, --dry-run writing nothing, a
# wrong key refused. Needs bash, curl with --aws-sigv4, python3.
set -euo pipefail

cd "$(dirname "$0")/.."
ROOT=$PWD
tmp=$(mktemp -d)
pid=
trap '[ -n "$pid" ] && { kill "$pid"; wait "$pid"; } 2>/dev/null; rm -rf "$tmp"' EXIT

fail() { echo "FAIL: $*" >&2; exit 1; }
pass() { echo "ok   $*"; }

# A small world (names as the bake writes them; the bytes do not matter here), in a folder
# whose path has a space.
world="$tmp/a world"
obj() { mkdir -p "$world/f1/$1"; head -c "$3" /dev/urandom > "$world/f1/$1/$2"; }
for k in 0 1 2 3 4 5 6; do obj 15 "4782140${k}c.$(printf '%016x' $((k + 1))).low.m7m" $((100 + k)); done
obj 15 47821404c.0000000000000101.full.m7m 300
obj 13 4782141.0000000000000201.m7t 200
obj 13 4782143.0000000000000202.m7t 210
obj 11 478214.0000000000000301.mid.m7m 150
obj 9 47821.0000000000000401.far.m7m 120
obj 5 4784.m7t 80

store="$tmp/bucket"
mkdir -p "$store"
port=$(python3 -I -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
python3 -I "$ROOT/tools/s3-stand-in.py" "$port" "$store" world-test AKTEST SKTEST/secret fr-par &
pid=$!
for _ in $(seq 50); do curl -s -o /dev/null "http://127.0.0.1:$port/public/x" && break; sleep 0.1; done

export M7_WORLD_BUCKET=world-test M7_WORLD_REGION=fr-par
export M7_WORLD_ENDPOINT="http://127.0.0.1:$port" M7_WORLD_PUBLIC="http://127.0.0.1:$port/public"
export SCW_ACCESS_KEY=AKTEST SCW_SECRET_KEY=SKTEST/secret
publish() { scripts/publish-world.sh --no-check "$@" "$world" > "$tmp/out" 2>&1; }
puts() { [ -f "$store/put.log" ] && wc -l < "$store/put.log" | tr -d ' ' || echo 0; }

# 1. A first publication.
publish || { cat "$tmp/out"; fail "the first publication"; }
[ "$(puts)" = 14 ] || fail "14 uploads expected, $(puts) done"
order=$(sed -e 's|^f1/LICENCE.txt$|L|' -e 's|^f1/\([0-9]*\)/.*|\1|' "$store/put.log" | uniq | tr '\n' ' ')
[ "$order" = "15 13 11 9 L 5 " ] || fail "order: $order"
pass "first publication: 14 objects, levels 15 13 11 9, then the licence and the directory"
cc() { python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["cache_control"])' "$store/objects/$1.meta"; }
[ "$(cc f1/5/4784.m7t)" = "public, max-age=300" ] || fail "directory Cache-Control: $(cc f1/5/4784.m7t)"
[ "$(cc f1/LICENCE.txt)" = "public, max-age=300" ] || fail "licence Cache-Control"
[ "$(cc f1/13/4782141.0000000000000201.m7t)" = "public, max-age=31536000, immutable" ] || fail "tile Cache-Control"
cmp -s "$store/objects/f1/LICENCE.txt" packaging/world/LICENCE.txt || fail "licence bytes"
classes=$(cat "$store"/objects/f1/*/*.meta "$store/objects/f1/LICENCE.txt.meta" | python3 -I -c 'import json, sys; print(sorted({json.loads(l)["class"] for l in sys.stdin.read().replace("}{", "}\n{").splitlines()}))')
[ "$classes" = "['ONEZONE_IA']" ] || fail "storage classes: $classes"
pass "Cache-Control by key; every object in one zone (ONEZONE_IA); the licence's bytes"

# 2. Again: nothing to do (the listing comes in pages of five).
publish || { cat "$tmp/out"; fail "the second publication"; }
[ "$(puts)" = 14 ] || fail "uploaded again: $(tail -n +15 "$store/put.log" | tr '\n' ' ')"
grep -q "holds 14 objects" "$tmp/out" || fail "listing: $(grep holds "$tmp/out")"
pass "published again: nothing uploaded, the 14 held objects listed over 3 pages"

# 3. A new chunk and a changed directory: those two, the chunk first.
obj 15 47821407c.0000000000000008.low.m7m 107
head -c 90 /dev/urandom > "$world/f1/5/4784.m7t"
publish || { cat "$tmp/out"; fail "the third publication"; }
[ "$(tail -n +15 "$store/put.log" | tr '\n' ' ')" = "f1/15/47821407c.0000000000000008.low.m7m f1/5/4784.m7t " ] ||
  fail "third: $(tail -n +15 "$store/put.log" | tr '\n' ' ')"
pass "a new chunk and a changed directory: uploaded, the chunk first"

# 4. A read-back that differs: the run stops before the directories.
obj 15 47821408c.0000000000000009.low.m7m 109
head -c 95 /dev/urandom > "$world/f1/5/4784.m7t"
echo f1/15/47821408c.0000000000000009.low.m7m > "$store/damage"
n=$(puts)
if publish; then fail "a damaged read-back passed"; fi
grep -q "bytes differ" "$tmp/out" || { cat "$tmp/out"; fail "no word of the damage"; }
grep -q "^f1/5/" <(tail -n +$((n + 1)) "$store/put.log") && fail "a directory went up after a failed level"
rm "$store/damage"
pass "a damaged read-back stops the run; the directory not touched"

# 5. A held object of another size: stop, upload nothing.
n=$(puts)
head -c 999 /dev/urandom > "$world/f1/13/4782141.0000000000000201.m7t"
if publish; then fail "another size passed"; fi
grep -q "another size" "$tmp/out" || { cat "$tmp/out"; fail "no word of the size"; }
[ "$(puts)" = "$n" ] || fail "uploaded after a size mismatch"
head -c 200 /dev/urandom > "$world/f1/13/4782141.0000000000000201.m7t"
pass "a held object of another size stops the run before any upload"

# 6. --dry-run: says what, writes nothing.
n=$(puts)
scripts/publish-world.sh --no-check --dry-run "$world" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "dry run"; }
[ "$(puts)" = "$n" ] || fail "the dry run wrote"
grep -q "^f1/5/4784.m7t$" "$tmp/out" || fail "the dry run does not list the changed directory"
pass "--dry-run lists what would go up and writes nothing"

# 7. A wrong key: refused at the listing.
if SCW_SECRET_KEY=wrong scripts/publish-world.sh --no-check "$world" > "$tmp/out" 2>&1; then fail "a wrong key passed"; fi
grep -q "cannot list" "$tmp/out" || { cat "$tmp/out"; fail "no word of the refusal"; }
grep -q "wrong" "$tmp/out" && fail "the secret was printed"
pass "a wrong key is refused, and not printed"

# 8. A bucket listed as Scaleway lists it (1,000 keys a page, 2,500 held): quickly.
python3 -I -c '
import hashlib, json, os, sys
store = sys.argv[1]
for k in range(2500):
    d = os.path.join(store, "objects", "f1", "15")
    p = os.path.join(d, "4782%05dc.%016x.low.m7m" % (k, 0x1000 + k))
    open(p, "wb").write(b"x")
    json.dump({"cache_control": "", "etag": hashlib.md5(b"x").hexdigest(), "class": "ONEZONE_IA"}, open(p + ".meta", "w"))
' "$store"
echo 1000 > "$store/page"
t0=$(date +%s)
timeout 120 scripts/publish-world.sh --no-check --dry-run "$world" > "$tmp/out" 2>&1 || { cat "$tmp/out"; fail "listing a large bucket"; }
t=$(( $(date +%s) - t0 ))
grep -q "holds 25[0-9][0-9] objects" "$tmp/out" || fail "listing: $(grep holds "$tmp/out")"
[ "$t" -le 30 ] || fail "listing 2,500 keys in pages of 1,000 took $t s"
pass "a bucket of 2,500 keys in pages of 1,000 listed in $t s"

# 9. Pictures from above and a directory's list of them (m7_scene::topview): a picture goes
# up with the objects of its level, for good; the list with the directories, last, and again
# when it changes.
rm -f "$store/page"
publish || { cat "$tmp/out"; fail "the publication before the pictures"; }
n=$(puts)
obj 13 4782141.00000000000000a1.top.m7p 400
obj 9 47821.00000000000000a2.top.m7p 300
obj 5 4784.top.m7l 60
publish || { cat "$tmp/out"; fail "the pictures' publication"; }
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "f1/13/4782141.00000000000000a1.top.m7p f1/9/47821.00000000000000a2.top.m7p f1/5/4784.top.m7l " ] ||
  fail "pictures: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
[ "$(cc f1/13/4782141.00000000000000a1.top.m7p)" = "public, max-age=31536000, immutable" ] || fail "picture Cache-Control"
[ "$(cc f1/5/4784.top.m7l)" = "public, max-age=300" ] || fail "list Cache-Control: $(cc f1/5/4784.top.m7l)"
n=$(puts)
head -c 70 /dev/urandom > "$world/f1/5/4784.top.m7l"
publish || { cat "$tmp/out"; fail "the changed list"; }
[ "$(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')" = "f1/5/4784.top.m7l " ] || fail "changed list: $(tail -n +$((n + 1)) "$store/put.log" | tr '\n' ' ')"
pass "pictures go up with their levels, for good; a directory's list of them last, and again when it changes"

echo "PUBLISH TEST PASSED"
