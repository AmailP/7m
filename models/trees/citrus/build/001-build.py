# The citrus tree, built by models/build.sh citrus. Arguments after --: - OUT -.
# Writes OUT/citrus.glb, 1 m tall by the tree's record, its foot at the origin. The crown ends at 0.95 of that.
#
# The shape and the colours are the game's own for this kind (road_view::tree, kind 7), which are by eye and were held against no
# measurement.
# The trunk is, in code, 0.02 of the height and 4 cm more: one shape for all heights has 0.04 / 3 for those,
# exact at 3 m, a round figure of our choice: the scenes of before the bricks had citrus trees of 2.6 to 3.4 m
# (docs/design.md, the groves).
# It goes to 0.25 of the height, as in code: inside the crown, so it needs no lid.
from pathlib import Path

exec((Path(__file__).resolve().parents[3] / "shared/helpers.py").read_text())
exec((Path(__file__).resolve().parents[2] / "tree.py").read_text())

KEY, FOLIAGE = "citrus", "foliage_citrus"
CROWN = dict(at=.55, r=.4, flat=1)
STEM = dict(top=.25, r=.02 + .04 / 3)
NEW_MATS[FOLIAGE] = matte((.11, .26, .10))


def tree(sides, steps, trunk_sides):
    return crown(trunk(Part(), sides=trunk_sides, **STEM), sides=sides, steps=steps, material=FOLIAGE, **CROWN)


# (the sides of the code's shape at either detail)
export(KEY, tree(6, 3, 4), tree(5, 2, 3), want=(32, 16))
