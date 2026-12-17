#!/usr/bin/env bash
# Fetch and verify the source data a fresh clone needs to bake the real-road scenes
# (see docs/real-roads.md, "Getting the scene data"). Every file is listed, with its size, sha256,
# source and licence, in tools/data-manifest.txt.
#
#   tools/fetch-data.sh [options] tusa-cefalu|all
#
#   --dry-run              list what would be fetched and the total size; no network
#   --check                verify what is on disk (size and sha256); no network
#   --with-ortho           also fetch the optional orthophoto tiles (no stated licence:
#                          a measuring reference only, never to be redistributed)
#   --lidar-archive SRC    take the lidar tiles from SRC: a .zip / .tar(.gz) archive, a
#                          folder holding tiles or archives (the Ministry's own download
#                          zips work as they are), or an http(s):// or file:// URL of an
#                          archive. May be given more than once.
#
# Files already present with the right size and checksum are skipped. Downloads go to
# NAME.part beside the target and are renamed once size and sha256 match the manifest; a
# download that does not match is kept as NAME.rejected-TIME. Nothing is ever deleted or
# overwritten, except the script's own NAME.part files and the scratch folder a run makes
# for unpacking archives.
# Needs bash, curl, unzip (for .zip archives), tar and sha256sum or shasum.

set -u

root=$(cd "$(dirname "$0")/.." && pwd)
manifest="$root/tools/data-manifest.txt"
ua="fetch-data.sh (curl)"

usage() { sed -n '2,/^[^#]/p' "$0" | sed -e '$d' -e 's/^# \{0,1\}//'; exit "${1:-2}"; }
die() { echo "fetch-data: $*" >&2; exit 1; }

mode=fetch
with_ortho=0
scene=""
archives=()
while [ $# -gt 0 ]; do
    case "$1" in
        --dry-run) mode=dry ;;
        --check) mode=check ;;
        --with-ortho) with_ortho=1 ;;
        --lidar-archive) [ $# -ge 2 ] || die "--lidar-archive needs a file, folder or URL"; archives+=("$2"); shift ;;
        --lidar-archive=*) archives+=("${1#*=}") ;;
        -h|--help) usage 0 ;;
        -*) echo "fetch-data: unknown option $1" >&2; usage ;;
        *) [ -z "$scene" ] || die "give one scene (or all)"; scene=$1 ;;
    esac
    shift
done
case "$scene" in
    tusa-cefalu) scenes="$scene" ;;
    all) scenes="tusa-cefalu" ;;
    "") echo "fetch-data: which scene? tusa-cefalu or all" >&2; usage ;;
    *) die "unknown scene '$scene' (known: tusa-cefalu, all)" ;;
esac
[ -f "$manifest" ] || die "$manifest is missing"

if command -v sha256sum >/dev/null 2>&1; then
    sha256() { sha256sum "$1" | cut -d' ' -f1; }
elif command -v shasum >/dev/null 2>&1; then
    sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }
else
    die "needs sha256sum or shasum"
fi
size_of() { wc -c < "$1" | tr -d ' '; }
human() { awk -v b="$1" 'BEGIN { if (b >= 1e6) printf "%.1f MB", b / 1e6; else printf "%.0f kB", b / 1e3 }'; }
# 0 if FILE has the manifest's size and sha256.
matches() { [ "$(size_of "$1")" = "$2" ] && [ "$(sha256 "$1")" = "$3" ]; }

# The files that are in git: without them the clone is incomplete, not the data.
for s in $scenes; do
    for f in window.json osm.json; do
        [ -f "$root/data/$s/$f" ] || die "data/$s/$f is missing: it is in the repository (git checkout / git pull first)"
    done
done

# The manifest rows this run deals with: path bytes sha scenes need source licence.
wanted() { # scenes need
    case "$2" in
        required|extra) ;;
        ortho) [ "$with_ortho" = 1 ] || return 1 ;;
        *) return 1 ;;
    esac
    [ "$1" = "-" ] && return 0
    for s in $scenes; do
        case ",$1," in *",$s,"*) return 0 ;; esac
    done
    return 1
}

rows=()
while IFS=$'\t' read -r path bytes sha sc need src lic; do
    case "$path" in ""|\#*) continue ;; esac
    wanted "$sc" "$need" && rows+=("$path"$'\t'"$bytes"$'\t'"$sha"$'\t'"$need"$'\t'"$src")
done < "$manifest"

# Check what is on disk.
ok=0; bad=0; warn=0
missing=()
for r in "${rows[@]}"; do
    IFS=$'\t' read -r path bytes sha need src <<< "$r"
    f="$root/$path"
    if [ ! -e "$f" ]; then
        missing+=("$r")
    elif matches "$f" "$bytes" "$sha"; then
        ok=$((ok + 1))
    elif [ "$need" = ortho ]; then
        echo "warning: $path differs from the manifest (orthophoto: only a measuring reference; the bake compares its measurements with crates/m7-scene/measurements/)"
        warn=$((warn + 1))
    else
        echo "MISMATCH: $path is not the file the scenes were baked from (size $(size_of "$f"), want $bytes, sha256 $sha); it is left as it is: move it away to fetch it again"
        bad=$((bad + 1))
    fi
done
echo "$ok of ${#rows[@]} files present and verified, ${#missing[@]} missing, $bad wrong$([ "$warn" -gt 0 ] && echo ", $warn orthophoto warnings")"

need_bytes=0; url_n=0; url_bytes=0; man_n=0
lidar_missing=""
for r in ${missing[@]+"${missing[@]}"}; do
    IFS=$'\t' read -r path bytes sha need src <<< "$r"
    need_bytes=$((need_bytes + bytes))
    case "$src" in
        manual:*) man_n=$((man_n + 1)); lidar_missing="$lidar_missing$path"$'\n' ;;
        *) url_n=$((url_n + 1)); url_bytes=$((url_bytes + bytes)) ;;
    esac
done

lidar_help() {
    cat <<EOF

The lidar tiles ($man_n missing) cannot be downloaded by a script: the Ministry of the
Environment hands them out only through its interactive map application "Download
Banca Dati PST" (https://sim.mase.gov.it/pst/, see https://gn.mase.gov.it/portale/distribuzione-dati-pst),
which packs each request into a zip with a per-session name. Either
  - get an archive of exactly these tiles from the project (if one is published) and run
      tools/fetch-data.sh --lidar-archive URL_OR_FILE $scene
  - or download them yourself: in that application choose Sicily, the lidar products
    DTM 2x2 m and DSM First 2x2 m, select the tiles below (one request may be up to 6 GB),
    download the zips, then run
      tools/fetch-data.sh --lidar-archive FOLDER_WITH_THE_ZIPS $scene
    (the checksums tell whether the Ministry still serves the same files).
Tiles needed (tile code and product):
EOF
    printf '%s' "$lidar_missing" | sed -n 's/.*sicilia_140_\(C[0-9]*_0202\)_\(.*\)\.tiff$/\1 \2/p' | sort |
        awk '{ p[$2] = p[$2] " " $1 } END { for (k in p) printf "  %s:%s\n", (k == "DTM" ? "DTM 2x2" : "DSM First 2x2"), p[k] }' | fold -s -w 88
    echo "Licence: CC BY 4.0; credit \"Ministero dell'Ambiente e della Sicurezza Energetica - Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar)\"."
}

bake_help() {
    cat <<EOF

Then bake (from the repository root; output goes to assets/scenes/, where the game looks):
EOF
    for s in $scenes; do
        printf '  cargo run --release -p m7-scene --bin m7-bake -- --scene %-12s # -> assets/scenes/%s.m7scene\n' "$s" "$s"
    done
    cat <<EOF
Without the orthophoto tiles the bake takes the orthophoto measurements from
crates/m7-scene/measurements/<scene>.txt and gives the same bytes. The game also finds
scenes in \$M7_SCENES/ or scenes/ in the user folder (see docs/manual.md, "Where your files live").
EOF
}

if [ "$mode" = check ]; then
    if [ ${#missing[@]} -gt 0 ]; then
        echo "missing:"
        for r in "${missing[@]}"; do IFS=$'\t' read -r path bytes _ <<< "$r"; echo "  $path ($(human "$bytes"))"; done
    fi
    if [ ${#missing[@]} -gt 0 ] || [ "$bad" -gt 0 ]; then
        echo "check failed: run tools/fetch-data.sh $scene (see --dry-run first)" >&2
        exit 1
    fi
    echo "check passed"
    bake_help
    exit 0
fi

if [ "$mode" = dry ]; then
    if [ ${#missing[@]} -eq 0 ]; then
        echo "nothing to fetch"
    else
        echo "would fetch:"
        for r in "${missing[@]}"; do
            IFS=$'\t' read -r path bytes sha need src <<< "$r"
            case "$src" in
                manual:*) how=$([ ${#archives[@]} -gt 0 ] && echo "from --lidar-archive" || echo "lidar: needs --lidar-archive") ;;
                *) how=${src%%\?*} ;;
            esac
            printf '  %-72s %9s  %s\n' "$path" "$(human "$bytes")" "$how"
        done
        echo "total: ${#missing[@]} files, $(human "$need_bytes") ($url_n by direct download, $(human "$url_bytes"))"
        [ "$with_ortho" = 1 ] && echo "notice: the orthophoto tiles (AGEA 2019, Sicilian regional map service) have no stated licence: a measuring reference only, never to be redistributed."
    fi
    [ "$bad" -gt 0 ] && exit 1
    if [ "$man_n" -gt 0 ] && [ ${#archives[@]} -eq 0 ]; then
        lidar_help
        exit 1
    fi
    exit 0
fi

# Fetch.
command -v curl >/dev/null 2>&1 || die "needs curl"
[ "$bad" -gt 0 ] && die "some files on disk differ from the manifest (above); move them away first"
if [ "$with_ortho" = 1 ]; then
    echo "notice: the orthophoto tiles (AGEA 2019, Sicilian regional map service) have no stated"
    echo "licence. They are fetched only as a measuring reference: never commit, package or"
    echo "redistribute them."
fi

failed=0
# Put SRC (a verified file) at the manifest path: copy to NAME.part, check, rename.
install_file() { # src dest bytes sha
    mkdir -p "$(dirname "$2")" || return 1
    cp "$1" "$2.part" || return 1
    if matches "$2.part" "$3" "$4"; then mv "$2.part" "$2"; else mv "$2.part" "$2.rejected-$(date +%s)"; return 1; fi
}

download() { # url dest bytes sha need
    local part="$2.part"
    mkdir -p "$(dirname "$2")" || return 1
    echo "fetching ${2#$root/} ($(human "$3"))"
    curl -fL --retry 3 --connect-timeout 30 -sS -A "$ua" -C - -o "$part" "$1" ||
        curl -fL --retry 3 --connect-timeout 30 -sS -A "$ua" -o "$part" "$1" || { echo "  download failed: $1" >&2; return 1; }
    if matches "$part" "$3" "$4"; then
        mv "$part" "$2"
    elif [ "$5" = ortho ]; then
        # The service renders the tile again on every request; a different encoding is
        # still the same photo.
        echo "  warning: differs from the manifest (orthophoto re-rendered by the service); kept"
        mv "$part" "$2"
    else
        local rej="$2.rejected-$(date +%s)"
        mv "$part" "$rej"
        echo "  checksum mismatch: kept as ${rej#$root/}" >&2
        return 1
    fi
}

for r in ${missing[@]+"${missing[@]}"}; do
    IFS=$'\t' read -r path bytes sha need src <<< "$r"
    case "$src" in
        manual:*) continue ;;
        http://*|https://*|file://*)
            # One request at a time with a pause: the hosts are public services, not mirrors.
            [ "${fetched:-0}" -gt 0 ] && sleep 2
            fetched=$(( ${fetched:-0} + 1 ))
            download "$src" "$root/$path" "$bytes" "$sha" "$need" || failed=$((failed + 1)) ;;
    esac
done

# Lidar from archives / folders.
lidar_left=0
if [ "$man_n" -gt 0 ] && [ ${#archives[@]} -gt 0 ]; then
    tmp=$(mktemp -d "${TMPDIR:-/tmp}/fetch-data.XXXXXX") || die "cannot make a scratch folder"
    trap 'rm -rf "$tmp"' EXIT
    pool="$tmp/pool"; mkdir -p "$pool"
    : > "$tmp/dirs"
    unpack() { # archive
        local d
        d=$(mktemp -d "$pool/a.XXXXXX") || return 1
        case "$1" in
            *.zip|*.ZIP) unzip -qq -o "$1" -d "$d" || echo "warning: cannot unpack $1" >&2 ;;
            *) tar -xf "$1" -C "$d" || echo "warning: cannot unpack $1" >&2 ;;
        esac
        # archives inside the archive (one level)
        find "$d" -type f \( -name '*.zip' -o -name '*.ZIP' \) | while IFS= read -r z; do
            mkdir -p "$z.d" && unzip -qq -o "$z" -d "$z.d" || echo "warning: cannot unpack $z" >&2
        done
    }
    for a in "${archives[@]}"; do
        case "$a" in
            http://*|https://*|file://*)
                echo "fetching lidar archive $a"
                name=${a##*/}; name=${name%%\?*}; [ -n "$name" ] || name=archive.zip
                curl -fL --retry 3 -sS -A "$ua" -o "$tmp/$name" "$a" || { echo "fetch-data: cannot download $a" >&2; failed=$((failed + 1)); continue; }
                unpack "$tmp/$name" ;;
            *)
                if [ -d "$a" ]; then
                    echo "$a" >> "$tmp/dirs"
                    find "$a/" -type f \( -name '*.zip' -o -name '*.ZIP' -o -name '*.tar' -o -name '*.tar.gz' -o -name '*.tgz' \) | while IFS= read -r z; do unpack "$z"; done
                elif [ -f "$a" ]; then
                    unpack "$a"
                else
                    echo "fetch-data: --lidar-archive $a: no such file or folder" >&2; failed=$((failed + 1))
                fi ;;
        esac
    done
    { find "$pool" -type f \( -name '*.tif' -o -name '*.tiff' \)
      while IFS= read -r d; do find "$d/" -type f \( -name '*.tif' -o -name '*.tiff' \); done < "$tmp/dirs"; } > "$tmp/files"
    lidar_missing=""
    for r in "${missing[@]}"; do
        IFS=$'\t' read -r path bytes sha need src <<< "$r"
        case "$src" in manual:*) ;; *) continue ;; esac
        b=${path##*/}
        found=""; seen=0
        while IFS= read -r c; do
            [ "${c##*/}" = "$b" ] || continue
            seen=1
            if matches "$c" "$bytes" "$sha"; then found=$c; break; fi
        done < "$tmp/files"
        if [ -n "$found" ] && install_file "$found" "$root/$path" "$bytes" "$sha"; then
            echo "installed $path"
        elif [ "$seen" = 1 ]; then
            echo "fetch-data: $b is in the archive but differs from the manifest (not the file the scenes were baked from); not installed. Copy it to ${path%/*}/ by hand only if you accept a bake that may differ." >&2
            lidar_left=$((lidar_left + 1)); lidar_missing="$lidar_missing$path"$'\n'
        else
            echo "fetch-data: $b is not in the given archives" >&2
            lidar_left=$((lidar_left + 1)); lidar_missing="$lidar_missing$path"$'\n'
        fi
    done
elif [ "$man_n" -gt 0 ]; then
    lidar_left=$man_n
fi

if [ "$lidar_left" -gt 0 ]; then
    man_n=$lidar_left
    lidar_help
fi
if [ "$failed" -gt 0 ] || [ "$lidar_left" -gt 0 ]; then
    echo >&2
    echo "fetch-data: incomplete: $failed failed, $lidar_left lidar tiles still missing; the bake cannot run yet" >&2
    exit 1
fi
echo "all files for $scene are present and verified"
bake_help
