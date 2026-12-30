# The riverbed sculpture under the motorway, built by models/build.sh riverbed-sculpture.
# Arguments after --: - OUT -. Writes OUT/riverbed-sculpture.glb.
# Two thick upright slabs, a white one and a black one close behind, each open: limbs under one bowed top. The shapes
# are our own, by eye.
# Axes: +X east, +Y north, +Z up. Metres. Zero: the ground at its middle, 24.0 m above the sea.
# Where each figure is from: the README beside this folder ("lidar", "own").
from pathlib import Path

for f in ("shared/helpers.py", "landmarks/landmark.py"):
    exec((Path(__file__).resolve().parents[3] / f).read_text())

TURN = -25.0            # lidar: the line of the top edge
TOP = 17.0              # lidar: 16.7 m in the highest cell; the shapes are 13 m wide (lidar: 13.5 m, good to about a cell and a half)
THICK, GAP = 1.2, .5    # own: a slab's thickness, the way between the two
UNDER = -2.0            # own

WHITE = colour("white", (232, 231, 224))
BLACK = colour("black", (38, 38, 41))

F = Frame(0, 0, TURN)

# Each slab seen from its own side, to the right and up. The outline begins and ends at the ground and goes round
# the ways between the limbs, which are open at the foot; then the openings.
WHITE_OUT = ((-5.0, 0), (-5.7, 2.6), (-4.5, 4.7), (-5.2, 7.2), (-6.4, 9.6), (-6.3, 12.6), (-4.4, 15.3), (-1.2, 16.9), (2.4, 16.6),
    (5.3, 14.4), (6.4, 11.2), (5.4, 8.2), (6.0, 5.6), (4.7, 3.0), (5.3, 0),
    (1.5, 0), (.5, 2.6), (1.0, 4.9), (-.3, 6.2), (-2.4, 5.2), (-2.2, 2.4), (-2.9, 0))
WHITE_IN = (((-3.6, 8.0), (-4.7, 10.2), (-4.6, 12.6), (-2.6, 14.8), (1.0, 15.0), (4.2, 13.1), (4.6, 10.6), (3.2, 9.0), (1.4, 10.3), (-.9, 9.6), (-2.0, 7.9)),
    ((2.7, 2.6), (2.2, 5.2), (3.0, 7.7), (4.1, 6.2), (3.6, 3.6)))
BLACK_OUT = ((-5.6, 0), (-5.0, 3.2), (-6.2, 6.4), (-5.4, 9.2), (-6.0, 12.2), (-4.0, 14.8), (-.6, 15.3), (3.0, 16.0),
    (5.7, 13.4), (5.1, 9.9), (6.2, 7.2), (4.5, 4.2), (5.0, 0),
    (1.9, 0), (1.1, 3.2), (-.3, 6.6), (-.9, 6.5), (-.1, 3.0), (.9, 0),
    (-2.0, 0), (-2.6, 3.6), (-3.5, 7.0), (-4.1, 6.8), (-3.6, 3.4), (-3.0, 0))
BLACK_IN = (((-4.9, 10.2), (-4.8, 12.3), (-3.7, 13.2), (-3.0, 11.6), (-3.6, 9.6)),
    ((-1.9, 10.4), (-1.7, 12.9), (-.3, 13.7), (.4, 11.9), (-.6, 9.9)),
    ((1.7, 10.9), (1.7, 13.2), (3.1, 14.1), (4.0, 12.4), (3.1, 10.6)),
    ((.7, 7.3), (1.3, 8.6), (3.0, 8.3), (4.3, 8.9), (4.0, 7.3), (2.2, 6.6)))


def bent(ring, near):
    """A curve through a closed ring's corners, one point more between two of them; at the ground it goes straight down."""
    out = []
    for i, p in enumerate(ring):
        a, q, b = ring[i - 1], ring[(i + 1) % len(ring)], ring[(i + 2) % len(ring)]
        out.append((p[0], UNDER if p[1] == 0 else p[1]))
        if p[1] == 0 and q[1] == 0 or not near: continue
        if p[1] == 0: out.append(p); a = p
        if q[1] == 0: b = q
        out.append(tuple((9 * (m + n) - k - l) / 16 for k, m, n, l in zip(a, p, q, b)))
        if q[1] == 0: out.append(q)
    return out


def slab(s, side, rings, m):
    """An upright slab with openings: `side` 1 looks along +v, -1 along -v, each from half the way between the two."""
    from mathutils.geometry import tessellate_polygon
    near, far = side * GAP / 2, side * (GAP / 2 + THICK)
    at = lambda p, v: F(-side * p[0], v, p[1])      # (its own right hand, seen from outside)
    pts = [p for r in rings for p in r]
    for tri in tessellate_polygon([[V((*p, 0)) for p in r] for r in rings]):
        for v, back in ((near, far), (far, near)):
            c = [pts[i] for i in tri]
            s.face([at(p, v) for p in c], m, at((sum(p[0] for p in c) / 3, sum(p[1] for p in c) / 3), back))
    for k, r in enumerate(rings):
        turn = sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(r, r[1:] + r[:1])) * (1 if k == 0 else -1)
        for a, b in zip(r, r[1:] + r[:1]):
            u, z = (b[0] - a[0]) * math.copysign(1, turn), (b[1] - a[1]) * math.copysign(1, turn)
            inside = ((a[0] + b[0]) / 2 - z, (a[1] + b[1]) / 2 + u)
            s.face([at(a, near), at(b, near), at(b, far), at(a, far)], m, at(inside, (near + far) / 2))


def sculpture(near):
    s = Shape()
    slab(s, 1, [bent(r, near) for r in (WHITE_OUT, *WHITE_IN)], WHITE)
    slab(s, -1, [bent(r, near) for r in (BLACK_OUT, *BLACK_IN)], BLACK)
    return s


# What a car hits: every limb where it stands on the ground, as high as the ways between them, and what is over that.
LIMBS = 6.2
prisms = []
for side, out in ((1, WHITE_OUT), (-1, BLACK_OUT)):
    v0, v1 = sorted((side * GAP / 2, side * (GAP / 2 + THICK)))
    foot = sorted(p[0] for p in out if p[1] == 0)
    span = lambda a, b: plan(F, *sorted((-side * a, -side * b)), v0, v1)
    prisms += [(span(a, b), UNDER, LIMBS) for a, b in zip(foot[::2], foot[1::2])]
    prisms.append((span(min(p[0] for p in out), max(p[0] for p in out)), LIMBS, max(p[1] for p in out) - 1))
write("riverbed-sculpture", {"slabs": (sculpture(True), sculpture(False), prisms, (0, 0, 0))})
