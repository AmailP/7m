# The olive, built by models/build.sh olive. Arguments after --: - OUT -.
# Writes OUT/olive.glb, 1 m tall by the tree's record, its foot at the origin. The crown ends at 0.902 of that.
#
# The shape and the colours are the game's own for this kind (road_view::tree, kind 6), which are by eye. What was held against measurements
# is the crown's width: on Arco's castle rock, in the Province of Trento's LiDAR (0.5 m, CC BY 4.0), 894 trees that
# the survey calls olives (models/landmarks/arco-castle/survey/trees.py) have at 0.6 of their height a crown whose radius is
# 0.45 of it (median; quartiles 0.38 and 0.52), neighbours' crowns taken in, and 0.31 where they are left out. This one
# has 0.38 there, between the two.
# The trunk is, in code, 0.04 of the height and 5 cm more: one shape for all heights has 0.05 / 5 for those,
# exact at 5 m, a round figure of our choice for a common olive. (Held against the same trees: their median height is 5.3 m.) It goes to 0.34 of the height, not the code's 0.30, well
# into the crown, since it has no lid; what is above 0.30 is not seen.
from pathlib import Path

exec((Path(__file__).resolve().parents[3] / "shared/helpers.py").read_text())
exec((Path(__file__).resolve().parents[2] / "tree.py").read_text())

KEY, FOLIAGE = "olive", "foliage_olive"
CROWN = dict(at=.58, r=.46, flat=.70)
STEM = dict(top=.34, r=.04 + .05 / 5)
NEW_MATS[FOLIAGE] = matte((.40, .46, .33))


def tree(sides, steps, trunk_sides):
    return crown(trunk(Part(), sides=trunk_sides, **STEM), sides=sides, steps=steps, material=FOLIAGE, **CROWN)


# (the sides of the code's shape at either detail)
export(KEY, tree(6, 3, 4), tree(5, 2, 3), want=(32, 16))
