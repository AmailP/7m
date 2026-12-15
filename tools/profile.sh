#!/usr/bin/env bash
# Profiling build and sampling of a running game.
#   tools/profile.sh build            build target/profiling/7m (release code, symbols kept)
#   tools/profile.sh sample [SECS]    sample the running game for SECS seconds (default 30)
set -euo pipefail
cd "$(dirname "$0")/.."
bin=target/profiling/7m
case "${1:-}" in
build)
    cargo build --profile profiling -p m7-app
    echo "built $bin; run it, then: tools/profile.sh sample 30"
    ;;
sample)
    secs="${2:-30}"
    pid="$(pgrep -f "$bin" | head -1 || true)"
    if [ -z "$pid" ]; then
        echo "no running $bin found (start it first; the plain release build has no symbols)" >&2
        exit 1
    fi
    out=target/profiling/reports
    mkdir -p "$out"
    f="$out/sample-$(date +%Y%m%d-%H%M%S).txt"
    case "$(uname -s)" in
    Darwin) sample "$pid" "$secs" -file "$f" >/dev/null ;;
    Linux) perf record -g -p "$pid" -o "$f.data" -- sleep "$secs" && perf report -i "$f.data" --stdio >"$f" ;;
    *) echo "no sampler known for this system" >&2; exit 1 ;;
    esac
    echo "wrote $f"
    ;;
*)
    sed -n '2,4p' "$0" | sed 's/^# \{0,1\}//'
    exit 2
    ;;
esac
