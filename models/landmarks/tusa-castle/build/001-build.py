# The castle on its rock above the beach, built by models/build.sh tusa-castle.
# Arguments after --: - OUT -. Writes OUT/tusa-castle.glb.
# Axes: +X east, +Y north, +Z up. Metres. Zero: the ground at the main block's middle, 29.0 m above
# the sea. The rock is the ground's; every block's feet go under the lowest ground at its walls.
# Where each figure is from: the README beside this folder ("lidar", "photo", "own").
from pathlib import Path

for f in ("shared/helpers.py", "landmarks/landmark.py"):
    exec((Path(__file__).resolve().parents[3] / f).read_text())

MAIN = Frame(0, 0, -7)              # lidar: the turn, the same from three fits
LOW = Frame(-3.2, 23.3, 76)         # lidar: 73 to 79 degrees
BASTION = Frame(12.6, 59.4, 92)     # lidar

STONE = colour("stone", (184, 145, 100))
ROUGH = colour("stone_rough", (164, 126, 85))
RENDER = colour("stone_render", (206, 178, 134))
TILE = colour("tiles", (190, 118, 80))
FLOOR = colour("terrace", (196, 188, 150))
SHADE = colour("opening", (52, 45, 38))

# Each block: its frame, u0 u1 v0 v1, its foot (own), the solid shape's top, near the walls' (lidar).
B = {
    "main": (MAIN, -8.0, 7.5, -5.5, 5.0, -7.0, 13.4),
    "east": (MAIN, 7.5, 15.0, -3.5, 4.5, -10.0, 11.7),
    "west": (MAIN, -15.0, -8.0, 1.0, 8.0, -2.5, 11.6),
    "high": (MAIN, -10.0, -1.0, 5.0, 14.0, -2.5, 10.8),
    "low": (LOW, -10.0, 10.0, -4.25, 4.25, -3.0, 4.1),
}
BU, BV, BFOOT = 9.0 / 2, 7.0 / 2, -15.0         # the bastion: lidar; its foot: own
TERRACE, SILL, MERLON = -1.3, -.8, 0.0          # lidar: inside -1.4, rim -1.0 to -0.1


def body(s, name, m, top):
    f, u0, u1, v0, v1, foot, _ = B[name]
    s.walls(plan(f, u0, u1, v0, v1), foot, top, m)
    return f, u0, u1, v0, v1


def opening(s, name, side, sign, along, z0, z1, w=.8, arch=0):
    """An opening on a block's wall, its middle `along` the wall in the block's frame."""
    f, u0, u1, v0, v1 = B[name][:5]
    g = Frame(*f((u0 + u1) / 2, (v0 + v1) / 2)[:2], math.degrees(math.atan2(f.s, f.c)))
    half = ((u1 - u0) if side == "u" else (v1 - v0)) / 2
    mid = (v0 + v1) / 2 if side == "u" else (u0 + u1) / 2
    s.plate(g, side, sign * half, along - mid, w, z0, z1, SHADE, arch=arch)


def castle(near):
    s = Shape()
    # The keep: two bodies of bare stone. The larger has a low tiled roof that hardly shows from below.
    e = body(s, "main", STONE, 12.5); s.gable(*e, 12.6, 14.4, TILE, STONE, over=.08)
    f, u0, u1, v0, v1 = body(s, "east", ROUGH, 11.1)
    # Its tower's top falls from south to north, with a broken edge.
    s.lean(f, u0, u1, v0, v1, 12.2, 11.1, FLOOR, ROUGH, over=0, thick=0)
    if near:
        s.rim(f, u0, u1, v0, v1, .5, 10.9, ROUGH, u=((12.7, 12.5, 12.8), (None, 11.6, 11.4)), v=((), (12.5, 12.2, 12.0, 11.5)))
    # Two roofs fall along u, the west block's to the west and the high wing's to the east: their
    # frame is turned a quarter.
    f, u0, u1, v0, v1 = body(s, "west", STONE, 11.15)
    g = Frame(f.x, f.y, 83)
    s.lean(g, v0, v1, -u1, -u0, 12.2, 11.3, TILE, STONE, over=.15)
    f, u0, u1, v0, v1 = body(s, "high", ROUGH, 10.35)
    s.lean(g, v0, v1, -u1, -u0, 10.5, 13.1, TILE, ROUGH, over=.08)
    # The high wing's outer wall stands over its roof as a ruin, lower towards the north.
    if near:
        for i, z in enumerate((12.6, 12.1, 12.4, 11.3)):
            s.block(f, u1 - .1, u1 + .35, v0 + 1.6 * i, v0 + 1.6 * (i + 1), 9.0, z, ROUGH, under=True)
    e = body(s, "low", ROUGH, 3.95); s.lean(*e, 4.1, 6.8, TILE, ROUGH)
    bastion(s, near)
    # The rendered part of the keep's south wall.
    k = Frame(*MAIN(-3, 0)[:2], -7)
    s.plate(k, "v", -5.5, 0, 9.8, -7.0, 12.2, RENDER, proud=.05)
    # The openings: own, by eye; the keep has very few.
    for u in (-5.5, -2.5): s.plate(k, "v", -5.5, u + 3, .7, 8.2, 10.2, SHADE, proud=.08)
    opening(s, "east", "u", 1, .5, 8.2, 9.5, w=1.0)
    if not near: return s
    for z, w in ((9.4, .9), (5.4, .6), (2.0, .6)): opening(s, "main", "v", -1, 4.6, z, z + 1.1, w)
    return s


def bastion(s, near):
    f, t = BASTION, .55
    out, inn = plan(f, -BU, BU, -BV, BV), plan(f, -BU + t, BU - t, -BV + t, BV - t)
    if not near:
        s.walls(out, BFOOT, (SILL + MERLON) / 2, STONE)
        s.cap(out, (SILL + MERLON) / 2, FLOOR)
        return
    s.walls(out, BFOOT, SILL, STONE)
    for i in range(4):
        j = (i + 1) % 4
        s.face([(*out[i], SILL), (*out[j], SILL), (*inn[j], SILL), (*inn[i], SILL)], STONE, f(0, 0, -9))
        mid = (V((*out[i], TERRACE)) + V((*out[j], TERRACE))) / 2
        s.face([(*inn[i], TERRACE), (*inn[j], TERRACE), (*inn[j], SILL), (*inn[i], SILL)], STONE, mid)
    s.cap(inn, TERRACE, FLOOR)
    s.battlements(f, BU, BV, SILL, MERLON, STONE, 6, 5, .9, t)       # photo: 1.5 to 1.7 m apart


write("tusa-castle", {"castle": (castle(True), castle(False),
    [(plan(*b[:5]), b[5], b[6]) for b in B.values()] + [(plan(BASTION, -BU, BU, -BV, BV), BFOOT, MERLON)], (0, 0, 0))})
