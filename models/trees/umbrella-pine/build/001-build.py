# The umbrella pine, built by models/build.sh umbrella-pine. Arguments after --: - OUT -.
# Writes OUT/umbrella-pine.glb, 1 m tall by the tree's record, its foot at the origin. The crown ends at 0.973 of that.
#
# The shape and the colours are the game's own for this kind (road_view::tree, kind 1), which are by eye. They were held against no
# measurement: the survey of Arco's castle rock does not tell pines apart.
# The trunk is, in code, 0.04 of the height and 6 cm more: one shape for all heights has 0.06 / 12 for those,
# exact at 12 m, a round figure of our choice for this kind, which the game gives to trees over 9 m and up to 22 m
# (m7_scene::join::things). It goes to 0.78 of the height, as in code: well inside the crown, so it needs no lid.
from pathlib import Path

exec((Path(__file__).resolve().parents[3] / "shared/helpers.py").read_text())
exec((Path(__file__).resolve().parents[2] / "tree.py").read_text())

KEY, FOLIAGE = "umbrella-pine", "foliage_umbrella-pine"
CROWN = dict(at=.84, r=.38, flat=.35)
STEM = dict(top=.78, r=.04 + .06 / 12)
NEW_MATS[FOLIAGE] = matte((.22, .38, .19))


def tree(sides, steps, trunk_sides):
    return crown(trunk(Part(), sides=trunk_sides, **STEM), sides=sides, steps=steps, material=FOLIAGE, **CROWN)


# (the sides of the code's shape at either detail)
export(KEY, tree(7, 3, 4), tree(6, 2, 3), want=(36, 18))
