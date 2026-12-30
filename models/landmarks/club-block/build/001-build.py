# The small block at the fork in the old town, the low club in front and two houses behind it, built by
# models/build.sh club-block.
# Arguments after --: - OUT -. Writes OUT/club-block.glb.
# Axes: +X east, +Y north, +Z up. Metres. Zero: the street before the club.
# Where each figure is from: the README beside this folder ("map", "lidar", "own").
from pathlib import Path

for f in ("shared/helpers.py", "landmarks/landmark.py"):
    exec((Path(__file__).resolve().parents[3] / f).read_text())

UNDER = -2.0                                # own
# map: the outlines of the Region's 1:2,000 map, clockwise from the north-west corner.
CLUB = ((-1.8, 3.6), (2.5, 3.0), (2.3, -3.2), (-3.6, -3.5))
HOUSE = ((-3.6, -3.5), (2.3, -3.2), (2.0, -11.9), (-5.6, -10.9))
BACK = ((-5.6, -10.9), (2.0, -11.9), (1.6, -24.3), (-8.3, -21.5))
LOW = 4.0                                   # map: 3.75 m to the eaves; lidar: 4.1 to 4.5 m
EAVES, RIDGE = 9.6, 10.6                    # map: 10.2 m; lidar: 10.0 to 10.9 m
EAVES2, RIDGE2 = 12.4, 13.8                 # map: 12.2 m; lidar: 12.7 to 15.2 m

CREAM = colour("wall_cream", (226, 199, 140))
OCHRE = colour("wall_ochre", (222, 188, 122))
PALE = colour("wall_pale", (214, 196, 164))
TILES = colour("tiles", (168, 100, 74))
STONE = colour("stone", (186, 176, 158))
PAVING = colour("paving", (150, 138, 122))
WOOD = colour("door", (104, 54, 34))
INSIDE = colour("inside", (38, 30, 28))
CLOTH = colour("awning", (112, 26, 44))
FASCIA = colour("fascia", (98, 58, 52))
PLINTH = colour("plinth", (74, 76, 86))
LINEN = colour("linen", (228, 222, 210))
POT = colour("pot", (196, 182, 160))
GREEN = colour("leaves", (72, 110, 48))
GLASS = colour("pane", (58, 62, 66))
BOARD = colour("board", (52, 32, 38))
LETTER = colour("letter", (240, 236, 226))
SHUTTER = colour("shutter", (96, 76, 58))
IRON = colour("iron", (44, 44, 46))


def facade(a, b):
    """A wall's own directions, from its middle, outward to the left: `a` to `b` clockwise round the block."""
    f = Frame((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, math.degrees(math.atan2(b[1] - a[1], b[0] - a[0])))
    return f, math.hypot(b[0] - a[0], b[1] - a[1])


def gabled(s, q, eaves, ridge, wall, over=.25):
    """A house on four corners, its ridge between the middles of its north and south walls."""
    nw, ne, se, sw = (V((*p, 0)) for p in q)
    mid = sum((nw, ne, se, sw), V((0, 0, 0))) / 4 + V((0, 0, eaves - 2))
    n, t = (nw + ne) / 2, (sw + se) / 2
    s.walls(q, UNDER, eaves, wall)
    up = lambda p, z: V((p.x, p.y, z))
    for a, b, m in ((nw, ne, n), (sw, se, t)): s.face([up(a, eaves), up(b, eaves), up(m, ridge)], wall, mid)
    for a, b in ((nw, sw), (ne, se)):
        out = ((a - n) + (b - t)).normalized() * over
        drop = over * (ridge - eaves) / ((a - n).length + (b - t).length) * 2
        s.face([up(a + out, eaves - drop + .06), up(b + out, eaves - drop + .06), up(t, ridge + .06), up(n, ridge + .06)], TILES, mid)
        s.face([up(a + out, eaves - drop + .06), up(b + out, eaves - drop + .06), up(b, eaves - drop - .08), up(a, eaves - drop - .08)], TILES, up(mid, eaves + 2))


# LILIES, in plain strokes of our own: each stroke along, up, wide, high in a letter 0.24 wide and 0.36 high.
T = .065
STROKES = {
    "L": ((0, 0, T, .36), (T, 0, .24 - T, T)),
    "I": ((0, 0, T, .36),),
    "E": ((0, 0, T, .36), (T, 0, .24 - T, T), (T, .36 - T, .24 - T, T), (T, .18 - T / 2, .19 - T, T)),
    "S": ((0, 0, .24, T), (.24 - T, T, T, .18 - 1.5 * T), (0, .18 - T / 2, .24, T), (0, .18 + T / 2, T, .18 - 1.5 * T), (0, .36 - T, .24, T)),
}


def write_word(s, f, word, z, out):
    wide = lambda c: T if c == "I" else .24
    u = -(sum(map(wide, word)) + .12 * (len(word) - 1)) / 2
    # (seen from the street the wall's own direction runs from right to left)
    for c in word:
        for a, b, w, h in STROKES[c]:
            s.face([f(-(u + x), out, z + y) for x, y in ((a, b), (a + w, b), (a + w, b + h), (a, b + h))], LETTER, f(0, 0, z))
        u += wide(c) + .12


def windows(s, f, along, floors, balcony=()):
    for k, z in enumerate(floors):
        for u in along:
            s.plate(f, "v", 0, u, 1.5, z, z + 1.7, SHUTTER)
            s.plate(f, "v", 0, u, .7, z + .1, z + 1.6, GLASS, proud=.05)
            if (k, u) in balcony:
                s.block(f, u - 1.0, u + 1.0, 0, .6, z - .22, z - .08, STONE, under=True)
                s.block(f, u - 1.0, u + 1.0, .56, .6, z + .74, z + .8, IRON, under=True)
                for w in (-.98, -.5, 0, .5, .98): s.block(f, u + w - .02, u + w + .02, .56, .6, z - .08, z + .74, IRON)


STEP = .12                                  # own: the raised step along the front, which the tables and pots stand on
TABLES = [(u, .45, .32) for u in (-1.5, 1.5)]       # along, out, half its width
POTS = [(-1.6, 1.0, .27), (1.8, 1.0, .27)]


def apron(edge=0.0):
    """The step seen from above: its sides go on along the club's two side walls, towards the fork's point."""
    f = facade(*CLUB[:2])[0]
    rows = []
    for a, b, side in ((CLUB[3], CLUB[0], 1), (CLUB[2], CLUB[1], -1)):
        d = V((b[0] - a[0], b[1] - a[1], 0)).normalized()
        n = V(f(0, 1, 0)) - V(f(0, 0, 0))
        start = V((*b, 0)) + (V(f(1, 0, 0)) - V(f(0, 0, 0))) * side * edge
        rows.append([tuple((start + d * (v / d.dot(n)))[:2]) for v in (0, 1.35 - edge)])
    return [rows[0][0], rows[0][1], rows[1][1], rows[1][0]]


def front(s, f, half):
    """The club's front, all of it by eye. From the street +u is on the left."""
    # The flat roof's edge: tiles over a dark board.
    s.block(f, -half - .1, half + .1, -.35, .2, LOW - .1, LOW, TILES, under=True)
    s.block(f, -half - .04, half + .04, 0, .1, LOW - .24, LOW - .1, FASCIA, under=True)
    # The round opening in its stone arch, one leaf of its door standing open, square to the wall.
    s.plate(f, "v", 0, 0, 2.3, STEP, 1.5, STONE, arch=10, proud=.03)
    s.plate(f, "v", 0, 0, 1.9, STEP, 1.5, INSIDE, arch=10, proud=.05)
    s.block(f, 1.0, 1.06, .03, .83, STEP, 2.15, WOOD)
    for sign, u in ((-1, 1.0), (1, 1.06)):
        s.face([f(u + sign * .01, v, z) for v, z in ((.14, .95), (.72, .95), (.72, 2.03), (.14, 2.03))], GLASS, f(1.03, .4, 1.5))
    # The awning over it, the board with its word.
    for u in (-1.2, 1.2): s.face([f(u, 0, 2.7), f(u, .5, 2.7), f(u, .5, 2.8), f(u, 0, 2.98)], CLOTH, f(0, .2, 2.8))
    s.face([f(-1.2, 0, 2.98), f(1.2, 0, 2.98), f(1.2, .5, 2.8), f(-1.2, .5, 2.8)], CLOTH, f(0, 0, 2))
    s.face([f(-1.2, .5, 2.8), f(1.2, .5, 2.8), f(1.2, .5, 2.7), f(-1.2, .5, 2.7)], CLOTH, f(0, 0, 2.75))
    s.face([f(-1.2, 0, 2.7), f(1.2, 0, 2.7), f(1.2, .5, 2.7), f(-1.2, .5, 2.7)], CLOTH, f(0, .2, 3))
    s.block(f, -1.35, 1.35, 0, .06, 3.08, 3.66, BOARD, under=True)
    write_word(s, f, "LILIES", 3.19, .075)
    # The stone corner, the dark plinth, the niche, a small blank board, two lamps.
    s.block(f, half - .45, half + .04, 0, .04, UNDER, 1.9, STONE)
    s.block(f, -half, -1.15, 0, .03, UNDER, .7, PLINTH)
    s.plate(f, "v", 0, 1.5, .5, 1.75, 2.25, IRON, arch=6)
    s.plate(f, "v", 0, 1.5, .4, 1.8, 2.25, LINEN, arch=6, proud=.05)
    s.plate(f, "v", 0, -1.6, .6, 1.35, 2.05, BOARD)
    for u in (-1.95, 1.95): s.block(f, u - .09, u + .09, 0, .22, 2.45, 2.7, IRON, under=True)
    # The step, two small tables, two pots with their plants.
    s.walls(apron(), UNDER, STEP, STONE)
    s.cap(apron(), STEP, STONE)                 # (its kerb)
    s.cap(apron(.2), STEP + .015, PAVING)
    for u, v, r in TABLES:
        s.block(f, u - r, u + r, v - r, v + r, .8, .86, LINEN, under=True)
        s.block(f, u - .05, u + .05, v - .05, v + .05, STEP, .8, IRON)
    for u, v, r in POTS:
        ring = lambda q: [tuple(f(u + q * math.cos(k * math.pi / 4), v + q * math.sin(k * math.pi / 4))[:2]) for k in range(8)]
        s.walls(ring(.7 * r), STEP, .62, POT, ring_top=ring(r))
        s.cap(ring(r), .62, POT)
        for k in range(8):
            c, n = math.cos(k * math.pi / 4), math.sin(k * math.pi / 4)
            at = lambda out, side, z: f(u + out * c - side * n, v + out * n + side * c, z)
            root, a, b, tip = at(.02, 0, .6), at(.28, -.07, 1.02), at(.28, .07, 1.02), at(.55, 0, .92)
            for z in (0, 2): s.face([root, a, tip, b], GREEN, at(.28, 0, z))


def block(near):
    s = Shape()
    f, wide = facade(*CLUB[:2])
    s.walls(CLUB, UNDER, LOW - .12, CREAM)
    s.cap(CLUB, LOW - .12, STONE)
    gabled(s, HOUSE, EAVES, RIDGE, OCHRE)
    gabled(s, BACK, EAVES2, RIDGE2, PALE)
    s.plate(f, "v", 0, 0, 1.9, 0, 1.5, INSIDE, arch=4) if not near else None
    s.block(f, -1.2, 1.2, 0, .5, 2.7, 2.9, CLOTH) if not near else None
    s.block(f, -1.35, 1.35, 0, .06, 3.08, 3.66, BOARD) if not near else None
    if not near: return s
    front(s, f, wide / 2)
    g, d = facade(*CLUB[1:3])
    s.block(g, -d / 2 - .04, -d / 2 + .5, 0, .04, UNDER, 1.9, STONE)
    # The houses' fronts on the two lanes, by eye.
    for q, eaves, floors in ((HOUSE, EAVES, (3.6, 6.7)), (BACK, EAVES2, (3.6, 6.7, 9.8))):
        for a, b in ((q[1], q[2]), (q[3], q[0])):
            g, d = facade(a, b)
            along = [d * (k - .5) for k in ((.28, .72) if d < 11 else (.2, .5, .8))]
            windows(s, g, along, floors, {(0, along[0]), (1, along[-1])})
            s.plate(g, "v", 0, along[0], 1.2, 0, 2.3, WOOD)
            s.plate(g, "v", 0, along[-1], 1.8, 0, 2.4, WOOD)
    return s


FRONT = facade(*CLUB[:2])[0]
write("club-block", {"houses": (block(True), block(False),
    [(CLUB, UNDER, LOW), (HOUSE, UNDER, EAVES), (BACK, UNDER, EAVES2),
     *((plan(FRONT, u - r, u + r, v - r, v + r), STEP, .86) for u, v, r in TABLES),
     *((plan(FRONT, u - r, u + r, v - r, v + r), STEP, .62) for u, v, r in POTS)], (0, 0, 0))})
