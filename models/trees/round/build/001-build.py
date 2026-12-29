# The round tree (a holm oak, or a round shrub), built by models/build.sh round. Arguments after --: - OUT -.
# Writes OUT/round.glb, 1 m tall, its foot at the origin.
#
# The shape and the colours are the game's own for this kind (road_view::tree, kind 0), which are by eye. What was held against measurements
# is the crown's width: on Arco's castle rock, in the Province of Trento's LiDAR (0.5 m, CC BY 4.0), 559 trees that
# the survey calls round (models/landmarks/arco-castle/survey/trees.py) have at 0.6 of their height a crown whose radius is
# 0.33 of it (median; quartiles 0.27 and 0.40; 0.27 where a neighbour's crown is left out). This one has 0.34 there.
# The trunk is, in code, 0.03 of the height and 5 cm more: one shape for all heights has 0.05 / 7.5 for those,
# exact at 7.5 m, a round figure of our choice for a common tree. (Held against the same trees: their median height is 7.6 m.)
from pathlib import Path

exec((Path(__file__).resolve().parents[3] / "shared/helpers.py").read_text())
exec((Path(__file__).resolve().parents[2] / "tree.py").read_text())

KEY, FOLIAGE = "round", "foliage_round"
CROWN = dict(at=.60, r=.42, flat=.85)
STEM = dict(top=.40, r=.03 + .05 / 7.5)
NEW_MATS[FOLIAGE] = matte((.26, .40, .18))


def tree(sides, steps, trunk_sides):
    return crown(trunk(Part(), sides=trunk_sides, **STEM), sides=sides, steps=steps, material=FOLIAGE, **CROWN)


# (the sides of the code's shape at either detail)
export(KEY, tree(6, 3, 4), tree(5, 2, 3), want=(32, 16))
