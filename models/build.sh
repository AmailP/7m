#!/bin/sh
# Build the cars, trees and landmarks from their sources with Blender.
#
#   models/build.sh [MODEL...]  build the named models (all of them without a name), and keep
#                               the exported files in the game's folders (a car's its own,
#                               assets/cars/<key>/) with their built.txt lists
#   models/build.sh --check     build every model into target/models/ only, and say which file
#                               of assets/ is not what its sources give now
#   models/build.sh --open CAR  build CAR and open its finished .blend in Blender (the one with
#                               the driver's markers, for a car that is driven)
#   models/build.sh --identify FILE
#                               say which model a .glb is and whether it is the one kept now
#
# Run it from anywhere; it works in the repository's root. What is built goes to
# target/models/<key>/. built.txt, beside a model's scripts, lists the Blender that built it,
# every file its build depends on (`in`) and its exported file (`out`), each with its SHA-256;
# a test holds the lines to the files (`cargo test -p m7-app built_txt`). All the named models
# are built first: if any step fails, neither the exports nor the lists are installed.
set -eu
FROM=$PWD
cd "$(dirname "$0")/.."

WANT="5.3.1"
# (By their folders: a new car, tree or landmark is built by being there.)
ALL=$(ls models/cars/*/build/001-*.py | cut -d/ -f3 | paste -sd' ' -)
TREES=$(ls models/trees/*/build/001-build.py | cut -d/ -f3 | paste -sd' ' -)
LANDMARKS=$(ls models/landmarks/*/build/001-build.py | cut -d/ -f3 | paste -sd' ' -)
MODELS="$ALL $TREES $LANDMARKS"
BLENDER=${BLENDER:-blender}
BUILT=""    # the models built in this run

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

# The model's export, or nothing for a build-only car.
out_of() {
    case $(dir_of "$1") in
        models/trees/*)
            echo "assets/overrides/ours/models/$1.glb"; return ;;
        models/landmarks/*)    # (the part its card says)
            PART=$(sed -n 's/^- Group: //p' "$(dir_of "$1")/README.md")
            echo "assets/overrides/$PART/models/$1.glb"; return ;;
    esac
    # (A car of the game's has its folder there with a car.ron; the others are only built.)
    [ ! -f "assets/cars/$1/car.ron" ] || echo "assets/cars/$1/$1.glb"
}

# The files a build reads beside its own build/ folder and models/shared/.
reads() {
    case $(dir_of "$1") in
        models/trees/*) ! grep -q 'tree\.py' "$(dir_of "$1")"/build/*.py || echo models/trees/tree.py; return 0 ;;    # no starting file
        models/landmarks/*)
            case $1 in
                arco-castle) echo "models/landmarks/$1/rock.json" ;;
                *) echo "models/landmarks/landmark.py" ;;
            esac
            return 0 ;;
    esac
    start_of "$1"
    # (Another car's script that one of its own runs.)
    sed -n 's|.*"\.\.", "\.\.", "\([a-z]*\)", "build", "\([^"]*\)".*|models/cars/\1/build/\2|p' models/cars/"$1"/build/*.py
    [ "$1" = camoscio ] || ! reads_camoscio "$1" || sources camoscio
}

# The starting file a car's first script names in its line "Run:", its own or another car's; nothing for a car modelled from nothing.
start_of() {
    sed -n 's|^# Run:.* -- \(models/cars/[^ ]*/start\.glb\) .*|\1|p' models/cars/"$1"/build/001-*.py
}

# Whether a car's scripts take shapes from il Camoscio's finished file.
reads_camoscio() {
    grep -q '"target", "models", "camoscio"' models/cars/"$1"/build/*.py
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
    case $(dir_of "$1") in models/cars/*) [ "$1" = camoscio ] || ! reads_camoscio "$1" || camoscio_first ;; esac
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
            b $T/people.blend --python $K/build/007-roof.py -- $T/roof.blend
            b $T/roof.blend --python $K/build/005-game-export.py -- $T/game.glb ;;
        berta)
            b --python $K/build/001-build.py -- $K/start.glb $T/berta.blend
            b $T/berta.blend --python $K/build/002-people.py -- $T/game.glb $T/people.blend ;;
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
        *)
            # Every other car: 001-build.py makes the car from its starting file, 002-people.py puts the driver's markers in.
            case $K in models/cars/*)
                START=$(start_of "$KEY")
                [ -n "$START" ] || grep -q '^# Run:.* -- - ' "$K/build/001-build.py" ||
                    { echo "build.sh: $KEY: the line '# Run:' of its first script names no starting file (- for none)" >&2; exit 1; }
                b --python "$K/build/001-build.py" -- "${START:--}" "$T" -
                if [ -f "$K/build/002-people.py" ]; then
                    b "$T/$KEY.blend" --python "$K/build/002-people.py" -- "$T/game.glb" "$T/people.blend"
                else cp "$T/$KEY.glb" "$T/game.glb"; fi
            esac ;;
    esac
    # What its card says, its key and its sources' fingerprint, into the finished file.
    [ ! -f "$T/game.glb" ] || python3 models/shared/identity.py stamp "$K" "$T/game.glb" "$T/sources.txt"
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
}

# (Before Blender is looked for: it takes none.)
if [ "${1:-}" = --identify ]; then
    [ $# -eq 2 ] || { echo "build.sh --identify FILE" >&2; exit 2; }
    case $2 in /*) FILE=$2 ;; *) FILE=$FROM/$2 ;; esac
    exec python3 models/shared/identity.py identify "$FILE"
fi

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
    -*) echo "build.sh: no option '$1' (--check, --open CAR, --identify FILE)" >&2; exit 2 ;;
    *)
        [ $# -gt 0 ] || set -- $MODELS
        for c in "$@"; do known "$c"; done
        for c in "$@"; do build "$c"; done
        for c in "$@"; do keep "$c"; done ;;
esac
