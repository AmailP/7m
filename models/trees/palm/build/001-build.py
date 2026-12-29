# The palm, built by models/build.sh palm. Arguments after --: - OUT -.
# Writes OUT/palm.glb, 1 m tall by the tree's record, its foot at the origin; the fronds rise a little over that.
#
# The shape and the colours are the game's own for this kind (road_view::tree, kind 8), which are by eye and were held against no
# measurement: a thin trunk in two pieces that leans a little, and seven fronds bent in the middle.
# In code the trunk is 17 cm in radius below and 13 cm above at any height, and the fronds grow with the height up to 8 m and no
# more. One shape for all heights has them as at 8 m, where the two are the same (our choice: the height at which the
# code's fronds stop). A taller palm has longer fronds and a thicker trunk than in code, a lower one a thinner trunk.
from pathlib import Path

exec((Path(__file__).resolve().parents[3] / "shared/helpers.py").read_text())
exec((Path(__file__).resolve().parents[2] / "tree.py").read_text())

KEY, FOLIAGE, AT = "palm", "foliage_palm", 8
NEW_MATS[FOLIAGE] = matte((.30, .46, .20))
NEW_MATS[TRUNK] = matte((.50, .42, .32))
FOOT, MIDDLE, TOP = (0.0, 0.0, 0.0), (.06 * .3, .5, 0.0), (.06, 1.0, 0.0)
FRONDS, LONG, ROOT = 7, .38, .05 / AT


def piece(part, a, b, r):
    """A piece of the trunk from a to b, of three sides, with the upper end alone: the lower is under the ground or in the piece below."""
    a, b = V(blender(a)), V(blender(b))
    up = (b - a).normalized()
    u = up.cross(V((1, 0, 0))).normalized(); v = up.cross(u)
    turns = [2 * math.pi * k / 3 for k in range(3)]
    ring = [c + (u * math.cos(t) + v * math.sin(t)) * r for c in (a, b) for t in turns]
    faces = [[3, 4, 5]]
    for k in range(3):
        j = (k + 1) % 3
        faces += [[k, j, 3 + j], [k, 3 + j, 3 + k]]
    return part.add(ring, faces, TRUNK)


def palm():
    part = piece(piece(Part(), FOOT, MIDDLE, .17 / AT), MIDDLE, TOP, .13 / AT)
    for n in range(FRONDS):
        t = 2 * math.pi * n / FRONDS
        c, s = math.cos(t), math.sin(t)
        # (along the frond, up from the trunk's top, across)
        at = lambda along, up, across: (TOP[0] + c * along - s * across, TOP[1] + up, s * along + c * across)
        wide = .35 * LONG / 2
        bend = [at(.5 * LONG, .12 * LONG, wide), at(.5 * LONG, .12 * LONG, -wide)]
        leaf(part, [at(0, 0, -ROOT), at(0, 0, ROOT)] + bend, [(0, 1, 2), (0, 2, 3)], FOLIAGE)
        leaf(part, bend[::-1] + [at(LONG, -.35 * LONG, 0)], [(0, 1, 2)], FOLIAGE)
    return part


# (the same at either detail, as in code)
export(KEY, palm(), palm(), want=(56, 56))
