#!/usr/bin/env bash
# The full round of checks, once per change and last (AGENTS.md, "Running and checking"): the
# build, every test, the self-test, and the web build beside the tests. A warning fails a step.
#
#   scripts/check.sh
#   M7_WORLD=BRICKS VILLAGE_NEAR=PLACE scripts/check.sh    the slow street drives too (after
#                                                          scene or road-view changes)
#
# It takes one of the machine's two slots for full rounds and waits for it (scripts/slot.py).
# Settings go to a scratch folder unless M7_HOME is set, and no window opens. The web build has a
# target folder of its own, target/web: in a shared one the two cargos would wait for each other.
# Each step's output is in target/check/STEP.log. The last line is CHECK PASSED, or CHECK FAILED
# with the steps that failed. Needs: rustup target add wasm32-unknown-unknown.
set -uo pipefail
cd "$(dirname "$0")/.."

case "${M7_SLOT:-}" in full | alone) ;; *) exec scripts/slot.py full scripts/check.sh ;; esac

target=${CARGO_TARGET_DIR:-$PWD/target}
# (Warnings stop a step without building anything again, as RUSTFLAGS would.)
export CARGO_TARGET_DIR=$target CARGO_BUILD_WARNINGS=deny M7_SNAPSHOT_AT_FRAME=999999
logs=$target/check
rm -rf "$logs"
mkdir -p "$logs"
scratch=
if [ -z "${M7_HOME:-}" ]; then
  scratch=$(mktemp -d)
  export M7_HOME=$scratch
fi
trap 'kill $(jobs -p) 2>/dev/null; [ -z "$scratch" ] || rm -rf "$scratch"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP

failed=
# begin STEP COMMAND ...: starts it; its process is $!.
begin() {
  local log=$logs/$1.log
  shift
  "$@" > "$log" 2>&1 &
}
# finish STEP PROCESS: waits for it and says how it went.
finish() {
  local code=0
  wait "$2" || code=$?
  if [ $code = 0 ]; then
    echo "$1: passed, $((SECONDS - began)) s"
  else
    echo "$1: FAILED (exit $code), $((SECONDS - began)) s; the end of $logs/$1.log:"
    tail -n 40 "$logs/$1.log"
    failed="$failed $1"
  fi
}
selftest() {
  "$target/release/7m" --selftest && tail -n 1 "$logs/selftest.log" | grep -qx "SELFTEST PASSED"
}
result() {
  [ -n "$failed" ] || { echo "CHECK PASSED"; exit 0; }
  echo "CHECK FAILED:$failed"
  exit 1
}

echo "checking $(git log -1 --format='%h %s')$([ -z "$(git status --porcelain)" ] || echo ", with uncommitted changes")"

began=$SECONDS
begin build cargo build --release --workspace
finish build $!
[ -z "$failed" ] || result

began=$SECONDS
CARGO_TARGET_DIR=$target/web begin web \
  cargo build --release --target wasm32-unknown-unknown -p m7-app --bin 7m
web=$!
begin test cargo test --release --workspace --no-fail-fast
finish test $!
finish web $web

began=$SECONDS
begin selftest selftest
finish selftest $!

if [ -n "${VILLAGE_NEAR:-}" ]; then
  began=$SECONDS
  begin village cargo test --release -p m7-app -- --ignored village
  finish village $!
else
  echo "village: not run (VILLAGE_NEAR is not set)"
fi
result
