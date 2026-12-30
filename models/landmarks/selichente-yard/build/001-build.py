# The yard beside the watch tower by the coast road, built by models/build.sh selichente-yard: the outbuilding
# in the terrace's edge, the garden's two low walls and the pergola.
# Arguments after --: - OUT -. Writes OUT/selichente-yard.glb.
# Axes: +X east, +Y north, +Z up. Metres. Zero: the lawn between them, 19.0 m above the sea.
# Where each figure is from: the README beside this folder ("lidar", "map", "photo", "own").
from pathlib import Path

for f in ("shared/helpers.py", "landmarks/landmark.py"):
    exec((Path(__file__).resolve().parents[3] / f).read_text())

HOUSE = Frame(-.2, -6.0, 4.9)               # map: the outline of the Region's 1:10,000 map
HU, HV = 8.1 / 2, 4.8 / 2                   # map
ROOF = 3.4                                  # lidar: 3.1; own: 0.3 more, clear of the terrace level with it behind
UNDER = -2.0                                # own
WALL = (.8, .35)                            # own: the garden walls' height and thickness
WALLS = (((-7.7, 8.0), (7.1, 12.0)), ((-7.0, 4.7), (-6.1, -3.4)))      # photo: their two ends
PERGOLA = Frame(6.6, -7.2, 38.0)            # photo
PU, PV = 3.0, 2.2                           # photo
BEAM = 2.4                                  # own

PLASTER = colour("plaster", (226, 217, 198))
TILES = colour("tiles", (184, 104, 78))
STONE = colour("stone", (196, 178, 146))
WOOD = colour("wood", (112, 84, 60))
SHADE = colour("opening", (52, 45, 38))


def yard(near):
    s = Shape()
    s.block(HOUSE, -HU, HU, -HV, HV, UNDER, ROOF - .15, PLASTER)
    s.block(HOUSE, -HU - .2, HU + .2, -HV - .2, HV + .2, ROOF - .15, ROOF, TILES, under=near)
    for a, b in WALLS:
        d = math.hypot(b[0] - a[0], b[1] - a[1])
        f = Frame(*a, math.degrees(math.atan2(b[1] - a[1], b[0] - a[0])))
        s.block(f, 0, d, -WALL[1] / 2, WALL[1] / 2, UNDER, WALL[0], STONE)
    if near:                    # openings: assumed, to the lawn
        s.plate(HOUSE, "v", HV, -1.8, 1.0, 0, 2.1, SHADE)
        s.plate(HOUSE, "v", HV, 1.4, 1.2, 1.0, 2.0, SHADE)
        for u in (-PU + .1, PU - .1):
            for v in (-PV + .1, PV - .1): s.block(PERGOLA, u - .08, u + .08, v - .08, v + .08, UNDER, BEAM, WOOD)
        for v in (-PV + .1, PV - .1): s.block(PERGOLA, -PU, PU, v - .07, v + .07, BEAM, BEAM + .16, WOOD, under=True)
        for k in range(6):
            u = -PU + .3 + (2 * PU - .6) * k / 5
            s.block(PERGOLA, u - .06, u + .06, -PV - .3, PV + .3, BEAM + .16, BEAM + .28, WOOD, under=True)
    else:
        s.cap(plan(PERGOLA, -PU, PU, -PV, PV), BEAM + .2, WOOD)
    return s


def wall(a, b):
    d = math.hypot(b[0] - a[0], b[1] - a[1])
    f = Frame(*a, math.degrees(math.atan2(b[1] - a[1], b[0] - a[0])))
    return plan(f, 0, d, -WALL[1] / 2, WALL[1] / 2), UNDER, WALL[0]


posts = [(plan(PERGOLA, u - .08, u + .08, v - .08, v + .08), UNDER, BEAM)
         for u in (-PU + .1, PU - .1) for v in (-PV + .1, PV - .1)]
write("selichente-yard", {"yard": (yard(True), yard(False),
    [(plan(HOUSE, -HU, HU, -HV, HV), UNDER, ROOF)] + [wall(*w) for w in WALLS] + posts, (0, 0, 0))})
