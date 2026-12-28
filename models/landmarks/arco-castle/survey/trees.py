# The trees of the castle's rock, from the lidar alone: where each top is, how tall it stands and what kind it is by the
# shape of its crown (tall and narrow: cypress; low and wide: olive; the rest: round). A trial for one hill, beside the
# castle's model: the lasting place of such a rule is the baker of the open data.
#
# Run:  python3 -I models/landmarks/arco-castle/survey/trees.py LIDAR_DIR OUT.tsv [PICTURE.png]
# LIDAR_DIR holds the Province of Trento's tiles (LiDAR PAT, CC BY 4.0) as dtm/*.asc and dsm_first/*.asc, 0.5 m,
# ETRS89 / UTM 32N. Needs numpy (and Pillow for the picture, which is for looking and stays out of the repository).
# Nothing here reads the map: houses are kept out by the boxes below, drawn by us on the lidar's own picture.
#
# Not a survey: a top is the highest cell of the square of 2 m to either side of it (of cells as high that pass every
# test below, the first met going north, then east), so a wide crown may give several and a tree under another none;
# none is listed within 4 m of the box's edge.
# Estimates, all of them chosen on this hill by eye, against the lidar's picture and our photographs (cypress rows by the
# keep, olive groves on the slopes): the two thresholds that tell the kinds; 2.5 to 30 m for a tree's height; a level
# top of 6 m2 for a roof; 60 degrees and 3.5 m for the cliff, within 4 m of which a tree is lost, since the two lidar
# models disagree there.
import sys, math
from pathlib import Path
import numpy as np

# Also find the survey's own helper when Python is run in isolated mode (-I).
sys.path.insert(0, str(Path(__file__).resolve().parent))
from lidar import latlon_of_utm32, tile

E0, N0, E1, N1 = 646200, 5086950, 646520, 5087260            # the rock, without the town at its foot
ROOFS = [(646361, 5087122, 646372, 5087147), (646304, 5087110, 646314, 5087121),      # the two roofed buildings north-west of the keep
         (646440, 5086950, 646520, 5087012), (646474, 5087012, 646520, 5087066)]      # the first houses of the town, south-east
# What the castle's model stands on (001-build.py), with room round it: no tree is put there.
KEEP = ((646394.1, 5087086.1), 9.1, 7.9)                      # middle, half sizes with 2 m of room, turned 45 degrees
RING = ((646447.9, 5087189.3), 9.8, 15.6)                     # the ring wall with the summit tower in it: an ellipse, 1 m of room
LONG = ((646393.9, 5087126.25), (646438.9, 5087188.05), 1.5)  # the long wall: a line and the room to either side
PALACE = [((646416.7, 5087067.2), (646419.2, 5087065.5), 2.0), ((646419.2, 5087065.5), (646423.3, 5087071.5), 2.0), ((646430.6, 5087079.1), (646440.2, 5087079.1), 7.5), ((646440.0, 5087081.0), (646447.5, 5087080.0), 2.0)]

def window(folder, kind):
    te0, tn0 = E0 // 500 * 500, N0 // 500 * 500
    rows = [np.hstack([tile(folder, kind, e, n) for e in range(te0, E1, 500)]) for n in range(tn0, N1, 500)]
    return np.vstack(rows)[(N0 - tn0) * 2:(N1 - tn0) * 2, (E0 - te0) * 2:(E1 - te0) * 2]

def grow(mask, r, shrink=False):
    """The mask grown (or shrunk) by r cells in a square; beyond the window there is nothing (or, shrinking, everything)."""
    h, w = mask.shape; wide = np.full((h + 2 * r, w + 2 * r), shrink); wide[r:r + h, r:r + w] = mask
    out = mask.copy()
    for dy in range(2 * r + 1):
        for dx in range(2 * r + 1):
            s = wide[dy:dy + h, dx:dx + w]
            out = (out & s) if shrink else (out | s)
    return out

def near_line(p, a, b, room):
    ax, ay = a; bx, by = b; dx, dy = bx - ax, by - ay; u = max(0.0, min(1.0, ((p[0] - ax) * dx + (p[1] - ay) * dy) / (dx * dx + dy * dy)))
    return math.hypot(p[0] - ax - u * dx, p[1] - ay - u * dy) <= room

def on_the_castle(e, n):
    (cx, cy), hu, hv = KEEP; c = math.sqrt(.5); u, v = c * ((e - cx) - (n - cy)), c * ((e - cx) + (n - cy))
    if abs(u) <= hu and abs(v) <= hv: return True
    (cx, cy), rx, ry = RING
    if ((e - cx) / rx) ** 2 + ((n - cy) / ry) ** 2 <= 1: return True
    return any(near_line((e, n), a, b, room) for a, b, room in [LONG] + PALACE)

def trees(folder):
    dsm, dtm = window(folder, "dsm_first"), window(folder, "dtm")
    chm = np.nan_to_num(dsm - dtm, nan=0.0)
    gy, gx = np.gradient(np.nan_to_num(dtm, nan=0.0), .5)
    steep = np.hypot(gx, gy) > 1.7                           # steeper than 60 degrees
    cliff = grow(grow(steep, 3, shrink=True), 11)            # bands of it wider than 3.5 m (a terrace wall is not), and 4 m round them
    H, W = chm.shape; yy, xx = np.mgrid[-8:9, -8:9]; near = (yy ** 2 + xx ** 2) <= 64; out = []
    for k in range(8, H - 8):
        for i in range(8, W - 8):
            h = float(chm[k, i])
            if h < 2.5 or h > 30 or cliff[k, i] or chm[k - 4:k + 5, i - 4:i + 5].max() > h: continue
            e, n = E0 + i / 2 + .25, N0 + k / 2 + .25
            if on_the_castle(e, n) or any(a <= e <= c and b <= n <= d for a, b, c, d in ROOFS): continue
            w = chm[k - 8:k + 9, i - 8:i + 9]
            if ((w > h - .3) & near).sum() * .25 > 6: continue                       # level on top over 6 m2: a roof or a wall, not a crown
            r60 = math.sqrt(((w > .6 * h) & near).sum() * .25 / math.pi)             # the crown at 0.6 of its height, as a circle's radius
            kind = "cypress" if h >= 7 and r60 <= max(1.3, .14 * h) else "olive" if h <= 6.5 and r60 >= 1.0 else "round"
            if any(abs(e - t[0]) <= 2 and abs(n - t[1]) <= 2 and t[3] == h for t in out[-400:]): continue      # one as high in its square is listed already
            out.append((e, n, float(dtm[k, i]), h, r60, kind))
    return out, chm, cliff

def write_trees(out, found):
    out.write("# Arco's castle rock: locations and heights derived from Provincia Autonoma di Trento, LiDAR PAT (CC BY 4.0).\n")
    out.write("# survey/trees.py: ETRS89 latitude and longitude of each top, height above ground in metres, estimated crown kind.\n")
    out.write("lat\tlon\theight\tkind\n")
    for e, n, _, height, _, kind in found:
        lat, lon = latlon_of_utm32(e, n)
        out.write(f"{lat:.6f}\t{lon:.6f}\t{height:.1f}\t{kind}\n")


def main():
    folder, tsv = sys.argv[1], sys.argv[2]
    found, chm, cliff = trees(folder)
    with open(tsv, "w", encoding="utf-8", newline="\n") as f:
        write_trees(f, found)
    for kind in ("cypress", "olive", "round"):
        hs = sorted(t[3] for t in found if t[5] == kind)
        print("%-8s %4d" % (kind, len(hs)) + ("  heights %.1f to %.1f m, median %.1f" % (hs[0], hs[-1], hs[len(hs) // 2]) if hs else ""))
    print("all      %4d  in %d x %d m" % (len(found), E1 - E0, N1 - N0))
    if len(sys.argv) > 3:
        from PIL import Image, ImageDraw
        S = 4; g = np.clip(chm / 25, 0, 1) * 200 + 20; rgb = np.stack([g, g, g], -1); rgb[cliff] = (70, 30, 30)
        im = Image.fromarray(rgb[::-1].astype(np.uint8)).resize((chm.shape[1] * S, chm.shape[0] * S), Image.NEAREST); d = ImageDraw.Draw(im)
        col = {"cypress": (255, 60, 60), "olive": (80, 220, 80), "round": (80, 160, 255)}
        for e, n, z, h, r, kind in found:
            x, y = (e - E0) * 2 * S, im.height - (n - N0) * 2 * S; d.ellipse([x - 5, y - 5, x + 5, y + 5], outline=col[kind], width=2)
        im.save(sys.argv[3])


if __name__ == "__main__":
    main()
