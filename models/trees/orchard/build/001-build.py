# The orchard tree, built by models/build.sh orchard. Arguments after --: - OUT -.
# Writes OUT/orchard.glb, 1 m tall by the tree's record, its foot at the origin. The crown ends at 0.944 of that.
#
# The shape and the colours are the game's own for this kind (road_view::tree, kind 4), which are by eye and were held against no
# measurement.
# The trunk is, in code, 0.025 of the height and 4 cm more: one shape for all heights has 0.04 / 4 for those,
# exact at 4 m, a round figure of our choice: the game's orchards have trees of 3 to 4.5 m
# (m7_scene::join::things).
# It goes to 0.35 of the height, as in code: inside the crown, so it needs no lid.
from pathlib import Path

exec((Path(__file__).resolve().parents[3] / "shared/helpers.py").read_text())
exec((Path(__file__).resolve().parents[2] / "tree.py").read_text())

KEY, FOLIAGE = "orchard", "foliage_orchard"
CROWN = dict(at=.62, r=.36, flat=.9)
STEM = dict(top=.35, r=.025 + .04 / 4)
NEW_MATS[FOLIAGE] = matte((.17, .31, .14))


def tree(sides, steps, trunk_sides):
    return crown(trunk(Part(), sides=trunk_sides, **STEM), sides=sides, steps=steps, material=FOLIAGE, **CROWN)


# (the sides of the code's shape at either detail)
export(KEY, tree(6, 3, 4), tree(5, 2, 3), want=(32, 16))
