# The steel pyramid on the hill, built by models/build.sh steel-pyramid.
# Arguments after --: - OUT -. Writes OUT/steel-pyramid.glb.
# Axes: +X east, +Y north, +Z up. Metres. Zero: the ground at its middle.
# Where each figure is from: the README beside this folder ("photo", "lidar", "published", "own").
from pathlib import Path

for f in ("shared/helpers.py", "landmarks/landmark.py"):
    exec((Path(__file__).resolve().parents[3] / f).read_text())

# photo: the corners from the middle, east and north; lidar: how far under the middle's ground each is
CORNERS = ((-11.3, 5.7, -6.3), (6.7, 7.7, -1.5), (4.7, -12.8, -2.0))
APEX = V((0, 0, 30.0))                      # published; own: over the middle
FOOT = -10.0                                # own: under the ground, for the slope
STEPS = (-6.3, -1.5, 2, 7, 17)                      # own: where the solid shapes step in; the flat faces have corners there
SLIT = (3.0, 26.0, .2)                      # own, an estimate: from, to, half its width

RUST = colour("steel", (128, 74, 46))
DARK = colour("slit", (30, 24, 21))


def at(i, z):
    """The point of corner `i`'s edge at the height `z`."""
    c = V(CORNERS[i])
    return c + (APEX - c) * ((z - c.z) / (APEX.z - c.z))


def pyramid(near):
    s = Shape()
    inside = V((0, 0, 6))
    cuts = (FOOT, *STEPS) if near else (FOOT,)
    for i in range(3):
        j = (i + 1) % 3
        for a, b in zip(cuts, cuts[1:]): s.face([at(i, a), at(j, a), at(j, b), at(i, b)], RUST, inside)
        s.face([at(i, cuts[-1]), at(j, cuts[-1]), APEX], RUST, inside)
    if not near: return s
    # The slit up the western edge, a dark strip on both of its faces.
    z0, z1, w = SLIT
    a, b = at(0, z0), at(0, z1)
    out = V((a.x, a.y, 0)).normalized() * .05
    for i in (1, 2):
        d = (V(CORNERS[i]) - V(CORNERS[0])); d.z = 0; d = d.normalized() * w
        s.face([a + out, a + d + out, b + d * .5 + out, b + out], DARK, inside)
    return s


ring = lambda z: [tuple(at(i, z)[:2]) for i in range(3)]
write("steel-pyramid", {"pyramid": (pyramid(True), pyramid(False),
    [(ring(-6.3), -10, -3), (ring(-1.5), -3, 2), (ring(2), 2, 7), (ring(7), 7, 17), (ring(17), 17, 27)], (0, 0, 0))})
