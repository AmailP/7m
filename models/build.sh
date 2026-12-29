#!/bin/sh
# Build the cars, trees and landmarks from their sources with Blender.
#
#   models/build.sh [MODEL...]  build the named models (all of them without a name), and keep
#                               the exported files with their built.txt lists: a tree's in
#                               assets/overrides/ours/models/, any other in assets/models/
#   models/build.sh --check     build every model into target/models/ only, and say which kept
#                               file is not what its sources give now
#   models/build.sh --open CAR  build CAR and open its finished .blend in Blender (the one with
#                               the driver's markers, for a car that is driven)
#
# Run it from anywhere; it works in the repository's root. What is built goes to
# target/models/<key>/. built.txt, beside a model's scripts, lists the Blender that built it,
# every file its build depends on (`in`) and its exported file (`out`), each with its SHA-256;
# a test holds the lines to the files (`cargo test -p m7-app built_txt`). All the named models
# are built first: if any step fails, neither the exports nor the lists are installed.
set -eu
cd "$(dirname "$0")/.."

WANT="5.3.1"
ALL="scheggia camoscio piera peperina paciosa bus codamozza lepre zeppa scatoletta"
# The trees are found by their folders: a new one changes neither this script nor another model's list.
TREES=$(for f in models/trees/*/build/001-build.py; do
    [ -f "$f" ] || continue
    f=${f#models/trees/}; printf '%s ' "${f%%/*}"
done)
TREES=${TREES% }
LANDMARKS="arco-castle"
MODELS="$ALL $TREES $LANDMARKS"
BLENDER=${BLENDER:-blender}
BUILT=""    # the models built in this run
LISTS=""    # whether a file of assets/overrides/ was kept

sum() {
    [ -f "$1" ] || { echo "build.sh: no file $1" >&2; exit 1; }
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
    else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

# Blender with nothing of the caller's environment but what it needs to start, and with its
# factory settings, so no preference or add-on of the user's has a part in a build.
b() {
    env -i PATH="$PATH" HOME="$HOME" "$BLENDER" -b --factory-startup --python-exit-code 1 "$@" >>"$LOG" 2>&1 ||
        { echo "build.sh: $KEY: a step failed, see $LOG" >&2; exit 1; }
}

# The source folder of a known model, grouped by family.
dir_of() {
    case " $TREES " in *" $1 "*) echo "models/trees/$1"; return ;; esac
    case " $LANDMARKS " in *" $1 "*) echo "models/landmarks/$1"; return ;; esac
    echo "models/cars/$1"
}

# The model's export, from the repository's root, or nothing for a build-only car.
out_of() {
    case $(dir_of "$1") in
        models/trees/*) echo "assets/overrides/ours/models/$1.glb"; return ;;
        models/landmarks/*) echo "assets/models/landmarks/$1.glb"; return ;;
    esac
    case $1 in
        scheggia | camoscio | piera | peperina | paciosa | bus) echo "assets/models/cars/$1.glb" ;;
        codamozza | lepre) echo "assets/models/parked/$1.glb" ;;
    esac
}

# The files a build reads beside its own build/ folder and models/shared/.
reads() {
    case $(dir_of "$1") in
        models/trees/*)                # a tree has no starting file, and may take the trees' own steps
            ! grep -q 'tree\.py' "$(dir_of "$1")"/build/*.py || echo models/trees/tree.py
            return 0 ;;
        models/landmarks/*)
            case $1 in arco-castle) echo "models/landmarks/$1/rock.json" ;; esac
            return 0 ;;
    esac
    case $1 in
        lepre | zeppa) echo "models/cars/paciosa/start.glb" ;;
        codamozza) echo "models/cars/codamozza/start.glb $(sources camoscio)" ;;
        scatoletta) echo "models/cars/codamozza/start.glb $(sources camoscio)" ;;
        *) echo "models/cars/$1/start.glb" ;;
    esac
}

# Every source of a model, sorted: its scripts, the shared steps, and what `reads` names.
sources() {
    { echo models/build.sh; ls "$(dir_of "$1")"/build/*.py models/shared/*.py; reads "$1" | tr ' ' '\n'; } |
        LC_ALL=C sort -u
}

known() {
    for k in $MODELS; do [ "$k" = "$1" ] && return 0; done
    echo "build.sh: no model '$1' (the cars: $ALL; the trees: $TREES; the landmarks: $LANDMARKS)" >&2; exit 2
}

# Il Camoscio's finished file, for the cars that read it: built in this run, never an older one.
camoscio_first() {
    case " $BUILT " in *" camoscio "*) ;; *) build camoscio ;; esac
}

# Build one model into target/models/<key>/; its export, if it has one, is $T/game.glb.
build() {
    known "$1"
    case $1 in codamozza | scatoletta) camoscio_first ;; esac
    KEY=$1; K=$(dir_of "$KEY"); T=target/models/$KEY; LOG=$T/build.log
    rm -rf "$T"; mkdir -p "$T"; : >"$LOG"
    # (The sources as they are when the build begins: a script changed while it runs shows.)
    for f in $(sources "$KEY"); do h=$(sum "$f"); echo "in   $h  $f" >>"$T/sources.txt"; done
    case "$K" in
        models/trees/* | models/landmarks/*)
            b --python "$K/build/001-build.py" -- - "$T" -
            cp "$T/$KEY.glb" "$T/game.glb" ;;
    esac
    case $KEY in
        scheggia)
            b --python $K/build/001-build.py -- $K/start.glb $T
            cp $T/scheggia.glb $T/game.glb ;;
        camoscio)
            b --python $K/build/001-build.py -- $K/start.glb $T -
            b $T/before-lever.blend --python $K/build/002-gear-lever.py -- $T/camoscio.blend $T/camoscio.glb -
            b $T/camoscio.blend --python $K/build/003-people.py -- $T/game.glb $T/people.blend ;;
        piera)
            b --python $K/build/001-rebuild-clean.py -- $K/start.glb $T/1.blend
            b $T/1.blend --python $K/build/002-folded-cloth.py -- $T/2.blend
            b $T/2.blend --python $K/build/003-trim.py -- $T/piera.blend
            b $T/piera.blend --python $K/build/004-export.py -- $T/piera.glb
            b $T/piera.blend --python $K/build/006-people.py -- $T/people.glb $T/people.blend
            b $T/people.blend --python $K/build/005-game-export.py -- $T/game.glb ;;
        peperina)
            b --python $K/build/001-build.py -- $K/start.glb $T -
            b $T/peperina.blend --python $K/build/002-people.py -- $T/game.glb $T/people.blend ;;
        paciosa)
            b --python $K/build/001-build.py -- $K/start.glb $T
            b $T/paciosa.blend --python $K/build/002-people.py -- $T/game.glb $T/people.blend ;;
        bus)
            b --python $K/build/001-build.py -- $K/start.glb $T/bus.blend
            b $T/bus.blend --python $K/build/002-people.py -- $T/game.glb $T/people.blend ;;
        codamozza)
            b --python $K/build/001-build.py -- $K/start.glb $T -
            b $T/codamozza.blend --python $K/build/002-parked-export.py -- $T/game.glb ;;
        lepre)
            b --python $K/build/001-build.py -- models/cars/paciosa/start.glb $T -
            b $T/lepre.blend --python $K/build/002-export.py
            b $T/lepre.blend --python $K/build/003-parked-export.py -- $T/game.glb ;;
        zeppa)
            b --python $K/build/001-build.py -- models/cars/paciosa/start.glb $T -
            b $T/zeppa.blend --python $K/build/002-export.py ;;
        scatoletta)
            b --python $K/build/001-build.py -- models/cars/codamozza/start.glb $T - ;;
    esac
    BUILT="$BUILT $KEY"
    echo "built $KEY in $T"
}

# Keep the export and its built.txt after every build passed: both are made whole beside
# their places and then moved there.
keep() {
    KEY=$1; OUT=$(out_of "$KEY"); [ -n "$OUT" ] || return 0
    K=$(dir_of "$KEY"); T=target/models/$KEY; NEW=$T/built.txt
    echo "blender $HAVE" >"$NEW"
    cat "$T/sources.txt" >>"$NEW"
    h=$(sum "$T/game.glb"); echo "out  $h  $OUT" >>"$NEW"
    mkdir -p "$(dirname "$OUT")"
    cp "$T/game.glb" "$OUT.new"
    mv "$OUT.new" "$OUT"
    cp "$NEW" "$K/built.txt.new"
    mv "$K/built.txt.new" "$K/built.txt"
    echo "kept $OUT and $K/built.txt"
    case $OUT in assets/overrides/*) LISTS=stale ;; esac
}

HAVE=$("$BLENDER" --version 2>/dev/null | sed -n '1s/^Blender //p' | cut -d' ' -f1)
[ -n "$HAVE" ] || { echo "build.sh: no Blender found (set BLENDER to its path)" >&2; exit 1; }
[ "$HAVE" = "$WANT" ] || echo "build.sh: Blender $HAVE, the models were built with $WANT: the files may differ" >&2

case ${1:-} in
    --check)
        bad=0
        for c in $MODELS; do
            build "$c"; OUT=$(out_of "$c"); [ -n "$OUT" ] || continue
            if cmp -s "target/models/$c/game.glb" "$OUT"; then echo "same  $OUT"
            else echo "DIFFERS  $OUT from target/models/$c/game.glb"; bad=1; fi
        done
        exit $bad ;;
    --open)
        [ $# -eq 2 ] || { echo "build.sh --open CAR" >&2; exit 2; }
        known "$2"
        [ "$(dir_of "$2")" = "models/cars/$2" ] ||
            { echo "build.sh: --open needs a car, not '$2'" >&2; exit 2; }
        build "$2"
        # (With the driver's markers: the people step's, or the car's own where one script does all.)
        OPEN=target/models/$2/people.blend; [ -f "$OPEN" ] || OPEN=target/models/$2/$2.blend
        exec "$BLENDER" "$OPEN" ;;
    -*) echo "build.sh: no option '$1' (--check, --open CAR)" >&2; exit 2 ;;
    *)
        [ $# -gt 0 ] || set -- $MODELS
        for c in "$@"; do known "$c"; done
        for c in "$@"; do build "$c"; done
        for c in "$@"; do keep "$c"; done
        [ -z "$LISTS" ] || echo "now write the lists of assets/overrides/ again:
  cargo run --release -p m7-scene --bin m7-overrides -- list assets/overrides" ;;
esac
