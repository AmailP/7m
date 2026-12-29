# The flowering broom, built by models/build.sh broom. Arguments after --: - OUT -.
# Writes OUT/broom.glb, 1 m tall by the bush's record, the ground at the origin. The bush ends at 0.8 of that.
#
# The shape and the colour are the game's own for this kind (road_view::tree, kind 9, and `dome`), which are by eye and were held
# against no measurement.
# The foot is, in code, 15 cm under the ground at any height: one shape for all heights has a share of the height, exact
# at 1 m, our choice, so that a bush of more than that stands deeper on a slope than in code, not shallower.
from pathlib import Path

exec((Path(__file__).resolve().parents[3] / "shared/helpers.py").read_text())
exec((Path(__file__).resolve().parents[2] / "tree.py").read_text())

KEY, FOLIAGE = "broom", "foliage_broom"
SHAPE = dict(r=.6, h=.8, foot=.15 / 1, sides=6, material=FOLIAGE)
NEW_MATS[FOLIAGE] = matte((.86, .74, .16))

export(KEY, bush(Part(), **SHAPE), bush(Part(), lighter=True, **SHAPE), want=(18, 6))
