# The open canopy by the beach restaurant, built by models/build.sh open-canopy.
# Arguments after --: - OUT -. Writes OUT/open-canopy.glb.
# Axes: +X east, +Y north, +Z up. Metres. Zero is the ground at its middle.
# Where each figure is from: the README beside this folder ("photo", "own"). None is from a survey.
from pathlib import Path

for f in ("shared/helpers.py", "landmarks/landmark.py"):
    exec((Path(__file__).resolve().parents[3] / f).read_text())

TURN = -34.0                    # photo: the long side, from east
CU, CV = 12.0 / 2, 7.0 / 2      # photo
UNDER = -2.5                    # own

EDGE = colour("canopy_edge", (236, 236, 230))
REED = colour("reed", (196, 182, 152))
CLOTH = colour("cloth", (224, 214, 196))
RUST = colour("canopy_beam", (118, 66, 50))
RAIL = colour("rail", (48, 52, 50))

C = Frame(0, 0, TURN)
FEET = [(u, v) for u in (-CU + .3, -1.9, 1.9, CU - .3) for v in (-CV + .3, CV - .3)]


def canopy(near):
    """A flat open roof on thin posts, 2.9 m up (own): two pale strips along the long sides, reed between."""
    s, top, low = Shape(), 2.9, 2.75
    strips = ((-CV, -1.4, CLOTH), (-1.4, 1.4, REED), (1.4, CV, CLOTH)) if near else ((-CV, CV, CLOTH),)
    for v0, v1, m in strips:
        s.cap(plan(C, -CU, CU, v0, v1), top, m)
        s.cap(plan(C, -CU, CU, v0, v1), low, m, up=False)
    s.walls(plan(C, -CU, CU, -CV, CV), low, top, RUST)
    if near:
        for v in (-CV + .3, CV - .3): s.block(C, -CU + .1, CU - .1, v - .07, v + .07, 2.55, low, RUST, under=True)
        for u in sorted({u for u, _ in FEET}): s.block(C, u - .06, u + .06, -CV + .1, CV - .1, 2.6, low, RUST, under=True)
    for u, v in FEET if near else [p for p in FEET if abs(p[0]) > 3]:
        s.block(C, u - .05, u + .05, v - .05, v + .05, UNDER, 2.55 if near else low, RAIL)
    # The white boards of its fence, on the beach's side and at the end by the square.
    if near:
        for z in (.45, .95):
            s.block(C, -CU + .3, CU - .3, CV - .24, CV - .2, z, z + .14, EDGE)
            s.block(C, CU - .24, CU - .2, -CV + .3, CV - .3, z, z + .14, EDGE)
    return s


write("open-canopy", {
    "canopy": (canopy(True), canopy(False),
        [(plan(C, u - .05, u + .05, v - .05, v + .05), UNDER, 2.75) for u, v in FEET]
        + [(plan(C, -CU + .3, CU - .3, CV - .24, CV - .2), UNDER, 1.09),
           (plan(C, CU - .24, CU - .2, -CV + .3, CV - .3), UNDER, 1.09)], (0, 0, 0)),
})
