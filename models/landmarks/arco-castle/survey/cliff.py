"""The cliff's crest and toe from the Province of Trento's DTM alone (LiDAR PAT, CC BY 4.0).

Run: python3 -IB cliff.py LIDAR_DIR OUT.tsv
One row per station: its trace, then the crest's place and height and the toe's. A first survey: no reader takes it yet.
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


def steep_band(profile, crest_from=0):
    """The two sample indices bracketing the strongest steep rise, low to high, its crest at crest_from or after."""
    if not np.isfinite(profile).all():
        return None
    rises = np.flatnonzero(np.diff(profile) >= CELL * MIN_SLOPE)
    if not len(rises):
        return None
    groups = np.split(rises, np.flatnonzero(np.diff(rises) > 1 + MAX_GAP / CELL) + 1)
    candidates = [(int(run[0]), int(run[-1]) + 1) for run in groups]
    return max(((i, j) for i, j in candidates if j >= crest_from and (j - i) * CELL >= MIN_WIDTH
                and profile[j] - profile[i] >= MIN_RISE),
               key=lambda span: profile[span[1]] - profile[span[0]], default=None)


def faces(dtm):
    """Traces as runs of stations (crest, toe), each a cell's (east, north, height) in metres."""
    # Windows from the DTM: south below the keep's east flank to the turn below the palace;
    # east up the palace's cliff from the turn. The southern profiles start at N 20, on the ground
    # below every toe found, but take a crest from N 40 on alone: a lower tier of the cliff ends at
    # N 38.75, under a ledge, and is higher than the upper one on some profiles.
    def idx(metres):
        return int(metres / CELL)

    south = ([(idx(e), j) for j in range(idx(20), idx(84) + 1)]
             for e in range(404, 453, TRANSECT_STEP))
    east = ([(i, idx(n)) for i in range(idx(478), idx(440) - 1, -1)]
            for n in range(80, 97, TRANSECT_STEP))
    for transects, crest_from in ((south, idx(40 - 20)), (east, 0)):
        run = []
        for pairs in transects:
            profile = [float(dtm[j, i]) for i, j in pairs]
            band = steep_band(profile, crest_from)
            if band is None:
                if len(run) >= 2:
                    yield run
                run = []
                continue
            toe, crest = ((E0 + (pairs[k][0] + .5) * CELL, N0 + (pairs[k][1] + .5) * CELL, profile[k]) for k in band)
            run.append((crest, toe))
        if len(run) >= 2:
            yield run


def write_faces(out, traces):
    out.write("# Arco's castle rock: traces derived from Provincia Autonoma di Trento, LiDAR PAT (CC BY 4.0).\n")
    out.write("# survey/cliff.py: a first survey, which no reader takes yet; README.md says what is an estimate.\n")
    out.write("# ETRS89 degrees, heights in metres above sea level; top is the crest's height, foot the toe's.\n")
    out.write("trace\tcrest_lat\tcrest_lon\ttop\ttoe_lat\ttoe_lon\tfoot\n")
    for number, trace in enumerate(traces, 1):
        for station in trace:
            places = []
            for e, n, height in station:
                lat, lon = latlon_of_utm32(e, n)
                places += [f"{lat:.6f}", f"{lon:.6f}", f"{height:.1f}"]
            out.write("\t".join([str(number), *places]) + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lidar_dir")
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    traces = list(faces(tile(args.lidar_dir, "dtm", E0, N0)))
    if not traces:
        raise SystemExit("no cliff traces found")
    with args.out.open("w", encoding="utf-8", newline="\n") as out:
        write_faces(out, traces)
    print(f"{len(traces)} traces, {sum(map(len, traces))} stations")


if __name__ == "__main__":
    main()
