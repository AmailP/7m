# The watch tower by the coast road, built by models/build.sh selichente-tower.
# Arguments after --: - OUT -. Writes OUT/selichente-tower.glb.
# Axes: +X east, +Y north, +Z up. Metres. Zero: the ground at the tower's middle, 19.0 m above the sea.
# Where each figure is from: the README beside this folder ("lidar", "photo", "own").
from pathlib import Path

for f in ("shared/helpers.py", "landmarks/landmark.py"):
    exec((Path(__file__).resolve().parents[3] / f).read_text())

TURN = -3.0             # lidar: the box fits give -2 to -5 degrees
H = 10.0 / 2            # lidar: 10.8 by 9.3 m, each to about a metre; a square of the same area
DECK = 12.6             # lidar
BAND = 5.0              # own: the string course, over the part that leans out
LEAN = .5               # own: how far the foot stands out at the ground
THICK = .5              # own
UNDER = -3.0                    # own
# The rim's broken top, west to east and south to north: lidar, a cell for each piece.
SOUTH, NORTH = (13.2, 13.2, None, 12.9, 13.0, 14.2), (13.4, 13.4, None, 13.0, None, None)
WEST, EAST = (13.2, 13.1, None, 13.2), (13.2, 12.8, 13.3, None)

STONE = colour("stone", (190, 166, 128))
TOP = colour("stone_top", (170, 146, 108))
FOOTING = colour("stone_foot", (178, 154, 117))
SHADE = colour("opening", (52, 45, 38))

F = Frame(0, 0, TURN)


def tower(near):
    s = Shape()
    # (The leaning sides go on below the ground at the same slope.)
    s.walls(square(F, H + LEAN * (1 - UNDER / BAND)), UNDER, BAND, FOOTING, square(F, H))
    s.walls(square(F, H), BAND, DECK if near else 13.0, STONE)
    s.cap(square(F, H), DECK if near else 13.0, TOP)
    if not near:
        for z0, z1 in ((9.2, 11.0), (6.0, 7.8)): s.plate(F, "v", H, 0, .7, z0, z1, SHADE)
        return s
    s.rim(F, -H, H, -H, H, THICK, DECK, STONE, u=(SOUTH, NORTH), v=(WEST, EAST))
    s.walls(square(F, H + .08), BAND - .12, BAND + .12, TOP)
    s.cap(square(F, H + .08), BAND + .12, TOP)
    # The openings: own, by eye. Towards the sea one over the other, and an arched door at the foot; two to
    # the east. The south and west sides are plain: no photo shows them.
    s.plate(F, "v", H, 0, .7, 9.2, 11.0, SHADE)
    s.plate(F, "v", H, 0, .7, 6.0, 7.8, SHADE)
    foot = (LEAN / BAND, BAND)
    s.plate(F, "v", H, 0, .7, 2.4, 4.1, SHADE, lean=foot)
    s.plate(F, "v", H, -2.4, 1.1, -.3, 1.6, SHADE, arch=6, lean=foot)
    s.plate(F, "u", H, -.3, .7, 6.2, 7.8, SHADE)
    s.plate(F, "u", H, -.3, .7, 2.2, 3.9, SHADE, lean=foot)
    return s


write("selichente-tower", {"tower": (tower(True), tower(False), [
    (square(F, H + LEAN), UNDER, BAND),
    (square(F, H), BAND, 13.2),
], (0, 0, 0))})
