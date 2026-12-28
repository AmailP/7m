# The rock under the castle, from the lidar alone, as a coarse sheet that lies under the true ground everywhere: what the
# castle stands on when it is seen from so far that the game draws its ground coarsely (64 m cells, in which a crag
# 130 m wide is gone). From near, the game's own ground covers it.
#
# Run:  python3 -I models/landmarks/arco-castle/survey/rock.py LIDAR_DIR models/landmarks/arco-castle/rock.json
# LIDAR_DIR as for trees.py (the Province of Trento's terrain model, 0.5 m, CC BY 4.0). Needs numpy.
#
# A 5 m grid of nodes, each cell two triangles cut from its south-west to its north-east corner (the build script cuts
# them the same way, and its check holds the finished part to that). The sheet is held under a bound of its own: the
# lowest of the lidar's ground within 2 m to either side, less 1 m (both margins are estimates, for the game's ground: its
# 2 m grid, its carved paths, a cliff's face a cell further in; the sheet was looked for in the game's pictures, not
# held to the game's ground by a test). Every node starts on that bound. Then, wherever a triangle stands over it at the
# middle of one of the lidar's cells, the triangle's corner nearest that cell is lowered until it does not, again and
# again until no cell is left: so a cliff's edge stands back by half a cell or so and the sheet hangs steep below it.
# The three outermost rows sink further (4, 12 and 30 m), so the sheet's rim goes under the coarse ground. Heights are
# written in decimetres, rounded down.
import sys
import numpy as np

E0, N0 = 646330, 5087035          # the south-west node
CELL, NX, NY = 5, 32, 58          # 31 x 57 cells: 155 x 285 m, the crag over 235 m or so: from under the palace's cliff to
                                  # where the ridge has fallen to 230 m in the north, from the west slope to the east cliff
ROOM, UNDER, RIM = 2.0, 1.0, (30.0, 12.0, 4.0)

def tile(folder, e, n):
    """A tile of 500 m as rows from the south, held to what its name says: 1000 x 1000 cells of 0.5 m from (e, n)."""
    path = "%s/dtm/5h%04d%05d_DTM.asc" % (folder, e // 100, n // 100)
    with open(path) as f:
        head = dict((k.lower(), float(v)) for k, v in (next(f).split() for _ in range(6)))
        a = np.loadtxt(f, dtype=np.float32)
    # (the Province's tiles give the middle of their south-west cell: a quarter of a metre in from the corner)
    want = {"ncols": 1000, "nrows": 1000, "xllcenter": e + .25, "yllcenter": n + .25, "cellsize": .5}
    wrong = [k for k, v in want.items() if not abs(head.get(k, float("nan")) - v) <= 1e-6]      # (a field that is missing is wrong too)
    if wrong or a.shape != (1000, 1000): raise SystemExit("%s is not the tile its name says: %s" % (path, wrong or a.shape))
    a[a == head.get("nodata_value", -9999.0)] = np.nan
    return a[::-1]                # row 0 is the south

def main():
    folder, out = sys.argv[1], sys.argv[2]
    te, tn = 646000, 5087000      # the box lies in the two tiles of this row
    dtm = np.hstack([tile(folder, te, tn), tile(folder, te + 500, tn)]).astype(np.float64)
    dtm = np.where(np.isfinite(dtm), dtm, np.nanmin(dtm))
    r = int(ROOM * 2); low = dtm.copy()
    for dk in range(-r, r + 1):
        for di in range(-r, r + 1):
            low = np.minimum(low, np.roll(np.roll(dtm, dk, 0), di, 1))
    low -= UNDER
    k0, i0, m = (N0 - tn) * 2, (E0 - te) * 2, CELL * 2
    under = low[k0:k0 + (NY - 1) * m, i0:i0 + (NX - 1) * m]                      # the cells the sheet is held under
    z = np.array([[low[k0 + j * m, i0 + i * m] for i in range(NX)] for j in range(NY)])
    # where each of the lidar's cells lies in its grid cell (0 to 1 from its south-west corner), and its triangle's corners
    c = (np.arange(m) + .5) / m; u, v = np.meshgrid(c, c)                         # u east, v north
    lower = v <= u                                                                # the triangle SW, SE, NE; the other is SW, NE, NW
    w_sw = np.where(lower, 1 - u, 1 - v); w_ne = np.where(lower, v, u); w_other = 1 - w_sw - w_ne   # the third corner: SE or NW
    rounds = 0
    while True:
        worst = 0.0; rounds += 1
        for j in range(NY - 1):
            for i in range(NX - 1):
                third = np.where(lower, z[j, i + 1], z[j + 1, i])
                over = w_sw * z[j, i] + w_ne * z[j + 1, i + 1] + w_other * third - under[j * m:(j + 1) * m, i * m:(i + 1) * m]
                a = np.unravel_index(np.argmax(over), over.shape)
                if over[a] <= 1e-6: continue
                worst = max(worst, over[a]); ws = (w_sw[a], w_ne[a], w_other[a]); k = int(np.argmax(ws)); d = over[a] / ws[k]
                if k == 0: z[j, i] -= d
                elif k == 1: z[j + 1, i + 1] -= d
                elif lower[a]: z[j, i + 1] -= d
                else: z[j + 1, i] -= d
        if worst <= 1e-6: break
    start = np.array([[low[k0 + j * m, i0 + i * m] for i in range(NX)] for j in range(NY)])
    print("%d rounds; %d of %d nodes lowered, by %.1f m at most, %.1f m in the mean of those" % (rounds, (start - z > 1e-6).sum(), z.size, (start - z).max(), (start - z)[start - z > 1e-6].mean()))
    for j in range(NY):
        for i in range(NX):
            rim = min(i, j, NX - 1 - i, NY - 1 - j)
            if rim < len(RIM): z[j, i] -= RIM[rim]
    with open(out, "w", newline="\n") as f:
        f.write('{\n "from": "survey/rock.py: a sheet held under the ground of the Province of Trento\'s lidar terrain model (CC BY 4.0); the rim sunk",\n')
        f.write(' "crs": "EPSG:25832", "e0": %d, "n0": %d, "cell": %d, "cut": "each cell from its south-west to its north-east corner",\n "rows_from_the_south": [\n' % (E0, N0, CELL))
        f.write(",\n".join("  [" + ", ".join("%.1f" % (np.floor(h * 10 + 1e-9) / 10) for h in row) + "]" for row in z) + "\n ]\n}\n")
    print("%d x %d nodes, %d triangles; heights %.1f to %.1f m" % (NX, NY, 2 * (NX - 1) * (NY - 1), z.min(), z.max()))
main()
