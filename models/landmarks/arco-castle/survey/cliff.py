"""Cliff crest traces from the Province of Trento's DTM alone (LiDAR PAT, CC BY 4.0).

Run: python3 -IB cliff.py LIDAR_DIR OUT.tsv
One line per trace, as consecutive rows; a blank row separates two traces.
"""

import argparse
import math
from pathlib import Path
import sys

import numpy as np

# Also find the survey's own helper when Python is run in isolated mode (-I).
sys.path.insert(0, str(Path(__file__).resolve().parent))
from lidar import latlon_of_utm32, tile

E0, N0 = 646000, 5087000  # south-west corner of the single tile that contains these faces
CELL = .5                # Province DTM cell spacing; a profile visits cell centres
# Estimates from reading profiles on this hill, not a general cliff classifier.
MIN_SLOPE = math.tan(math.radians(60))
MIN_WIDTH = 2.0
MIN_RISE = 10.0
MAX_GAP = 3.0            # keep the short ledges at the palace inside the same face
TRANSECT_STEP = 2         # metres: one profile per four cells along the ridge


def steep_band(profile):
    """The two sample indices bracketing the strongest steep rise, low to high."""
    if not np.isfinite(profile).all():
        return None
    rises = np.flatnonzero(np.diff(profile) >= CELL * MIN_SLOPE)
    if not len(rises):
        return None
    groups = np.split(rises, np.flatnonzero(np.diff(rises) > 1 + MAX_GAP / CELL) + 1)
    candidates = [(int(run[0]), int(run[-1]) + 1) for run in groups]
    return max(((i, j) for i, j in candidates if (j - i) * CELL >= MIN_WIDTH
                and profile[j] - profile[i] >= MIN_RISE),
               key=lambda span: profile[span[1]] - profile[span[0]], default=None)


def faces(dtm):
    """Crest traces as runs of (east, north, foot height, top height) in metres."""
    # Windows from the DTM: south below the keep's east flank to the turn below the palace;
    # east up the palace's cliff from the turn. The west slope below the keep is not a face.
    def idx(metres):
        return int(metres / CELL)

    south = ([(idx(e), j) for j in range(idx(36), idx(84) + 1)]
             for e in range(404, 453, TRANSECT_STEP))
    east = ([(i, idx(n)) for i in range(idx(478), idx(440) - 1, -1)]
            for n in range(80, 97, TRANSECT_STEP))
    for transects in (south, east):
        run = []
        for pairs in transects:
            profile = [float(dtm[j, i]) for i, j in pairs]
            band = steep_band(profile)
            if band is None:
                if len(run) >= 2:
                    yield run
                run = []
                continue
            first, last = band
            i, j = pairs[last]
            run.append((E0 + (i + .5) * CELL, N0 + (j + .5) * CELL, profile[first], profile[last]))
        if len(run) >= 2:
            yield run


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lidar_dir")
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    traces = list(faces(tile(args.lidar_dir, "dtm", E0, N0)))
    if not traces:
        raise SystemExit("no cliff traces found")
    with args.out.open("w", encoding="utf-8", newline="\n") as out:
        out.write("# Arco's castle rock: traces derived from Provincia Autonoma di Trento, LiDAR PAT (CC BY 4.0).\n")
        out.write("# survey/cliff.py: ETRS89 degrees, heights in metres above sea level; blank row starts a new trace.\n")
        out.write("lat\tlon\tfoot\ttop\n")
        for i, trace in enumerate(traces):
            if i:
                out.write("\n")
            for e, n, foot, top in trace:
                lat, lon = latlon_of_utm32(e, n)
                out.write(f"{lat:.6f}\t{lon:.6f}\t{foot:.1f}\t{top:.1f}\n")
    print(f"{len(traces)} traces, {sum(map(len, traces))} points")


if __name__ == "__main__":
    main()
