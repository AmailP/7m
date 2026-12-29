# The beach restaurant, built by models/build.sh lampare-restaurant.
# Arguments after --: - OUT -. Writes OUT/lampare-restaurant.glb.
# Axes: +X east, +Y north, +Z up. Metres. Zero is the ground at its middle,
# 3.6 m above the sea.
# Where each figure is from: the README beside this folder ("lidar", "photo", "own").
from pathlib import Path

for f in ("shared/helpers.py", "landmarks/landmark.py"):
    exec((Path(__file__).resolve().parents[3] / f).read_text())

TURN = 107.0                    # lidar: the long side, from east
HU, HV = 27.2 / 2, 13.0 / 2     # lidar
TOP, RIDGE = 8.9, 10.3          # lidar: the walls' top and the roof's ridge
FLOOR = 4.6                     # own: the upper floor, a little over half the walls' height
UNDER = -2.5                    # own

WALL = colour("stone", (190, 149, 99))
COPING = colour("stone_dark", (152, 120, 83))
TILE = colour("tiles", (184, 112, 76))
PALE = colour("shutters", (222, 226, 222))
BROWN = colour("timber_door", (104, 76, 55))
SHADE = colour("opening", (52, 45, 38))
ROOFING = colour("canopy_top", (176, 170, 158))
EDGE = colour("canopy_edge", (236, 236, 230))
RAIL = colour("rail", (48, 52, 50))

F = Frame(0, 0, TURN)           # u towards the north-north-west end; the beach is on the side v < 0
FRONT = -HV
BAYS = (-10.6, -5.6, 0, 5.4, 10.6)          # own: five bays, the arched gate in the middle one
LEAN = 2.5                                  # photo: the grey strip along the beach front
CAN0, CAN1 = 1.6, HU + 1.0                  # own: the front canopy, from beside the gate, which stays free, past the north end
POSTS = (CAN0 + .2, 3.9, 8.0, 12.2, CAN1 - .2)    # own: beside the glazed doors, not before them


def restaurant(near):
    s = Shape()
    wall = plan(F, -HU, HU, -HV, HV)
    s.walls(wall, UNDER, TOP, WALL)
    # Two storeys of stone under a cornice and a plain parapet; the low tiled roof lies behind it.
    s.hip(F, HU - .45, HV - .45, TOP - .3, RIDGE, TILE, over=0)
    inn = plan(F, -HU + .45, HU - .45, -HV + .45, HV - .45)
    for i in range(4):
        j = (i + 1) % 4
        s.face([(*wall[i], TOP), (*wall[j], TOP), (*inn[j], TOP), (*inn[i], TOP)], COPING, (0, 0, 0))
        s.face([(*inn[i], TOP - .4), (*inn[j], TOP - .4), (*inn[j], TOP), (*inn[i], TOP)], COPING, V((*wall[i], TOP)))
    out = plan(F, -HU - .22, HU + .22, -HV - .22, HV + .22)
    s.walls(out, TOP - .85, TOP - .6, COPING)
    if near:
        s.cap(out, TOP - .6, COPING); s.cap(out, TOP - .85, COPING, up=False)
    front_canopy(s, near)
    if not near:
        for u in BAYS: s.plate(F, "v", FRONT, u, 1.3, FLOOR, FLOOR + 2.3, PALE if u > -10 else BROWN)
        s.plate(F, "v", FRONT, 0, 2.6, 0, 3.6, BROWN)
        return s
    # The upper floor: a tall door with its shutters on a balcony in each bay.
    for u in BAYS:
        dark = u == BAYS[0]
        s.plate(F, "v", FRONT, u, 1.7, FLOOR, FLOOR + 2.75, COPING, proud=.02)
        s.plate(F, "v", FRONT, u, 1.25, FLOOR, FLOOR + 2.4, BROWN if dark else PALE, proud=.05)
        if dark: s.plate(F, "v", FRONT, u, .5, FLOOR, FLOOR + 2.4, SHADE, proud=.07)
        balcony(s, u, 1.25, .9)
    # The ground floor: two timber doors, the arched gate, two glazed doors under the canopy.
    s.plate(F, "v", FRONT, BAYS[0], 1.6, -.3, 2.5, BROWN)
    s.plate(F, "v", FRONT, BAYS[1], 2.4, -.3, 2.6, BROWN)
    s.plate(F, "v", FRONT, BAYS[2], 2.6, -.3, 2.7, SHADE, arch=8)
    s.plate(F, "v", FRONT, BAYS[2], 2.4, -.3, 2.6, BROWN, proud=.06)
    for u in BAYS[3:]: s.plate(F, "v", FRONT, u, 2.4, -.3, 2.5, SHADE)
    # Two downpipes (own).
    for u in (-8.0, 8.0): s.plate(F, "v", FRONT, u, .14, 0 if u < 0 else 3.0, TOP - .85, RAIL, proud=.08)
    # The end towards the rocks: two shuttered windows upstairs. The other sides are plain.
    for v in (-3.2, .6):
        s.plate(F, "u", HU, v, 1.1, FLOOR + .6, FLOOR + 2.3, PALE)
    return s


def balcony(s, u, half, deep):
    out, z = FRONT - deep, FLOOR
    s.block(F, u - half, u + half, out, FRONT, z - .16, z - .02, COPING, under=True)
    back = F(u, FRONT, z + .5)
    e = half - .04
    bars = [(u - e + 2 * e * i / 6, out + .04, .025, 0) for i in range(7)]
    bars += [(u + k * e, out + deep * t, 0, .025) for k in (-1, 1) for t in (.35, .7)]
    for a, b, da, db in bars:
        s.face([F(a - da, b - db, z), F(a + da, b + db, z), F(a + da, b + db, z + .95), F(a - da, b - db, z + .95)], RAIL, back)
    for p, q in (((u - e, FRONT), (u - e, out + .04)), ((u - e, out + .04), (u + e, out + .04)), ((u + e, out + .04), (u + e, FRONT))):
        s.face([F(*p, z + .95), F(*q, z + .95), F(*q, z + 1.02), F(*p, z + 1.02)], RAIL, back)


def front_canopy(s, near):
    """A narrow light roof on thin posts, 3.1 m up at the wall and 2.8 m at its edge (own)."""
    a, b, out = CAN0, CAN1, FRONT - LEAN
    q = [F(a, FRONT, 3.1), F(b, FRONT, 3.1), F(b, out, 2.8), F(a, out, 2.8)]
    s.face(q, ROOFING, F(0, FRONT, 0))
    s.face([p - V((0, 0, .18)) for p in q], EDGE, F(0, FRONT, 9))
    for i in ((1, 2), (2, 3), (3, 0)):
        p, r = q[i[0]], q[i[1]]
        s.face([p, r, r - V((0, 0, .18)), p - V((0, 0, .18))], EDGE, F((a + b) / 2, FRONT, 2.9))
    for u in POSTS if near else POSTS[::4]:
        s.block(F, u - .05, u + .05, out + .08, out + .18, UNDER, 2.65, RAIL)


write("lampare-restaurant", {
    "restaurant": (restaurant(True), restaurant(False),
        [(plan(F, -HU, HU, -HV, HV), UNDER, TOP)]
        + [(plan(F, u - .05, u + .05, FRONT - LEAN + .08, FRONT - LEAN + .18), UNDER, 2.65) for u in POSTS], (0, 0, 0)),
})
