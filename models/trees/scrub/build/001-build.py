# The scrub, built by models/build.sh scrub. Arguments after --: - OUT -.
# Writes OUT/scrub.glb, 1 m tall by the bush's record, the ground at the origin. The bush ends at 0.75 of that.
#
# The shape and the colours are the game's own for this kind (road_view::tree, kind 3, and `dome`), which are by eye and were held
# against no measurement.
# The foot is, in code, 15 cm under the ground at any height: one shape for all heights has a share of the height, exact
# at 1 m, our choice, so that a bush of more than that stands deeper on a slope than in code, not shallower.
from pathlib import Path

exec((Path(__file__).resolve().parents[3] / "shared/helpers.py").read_text())
exec((Path(__file__).resolve().parents[2] / "tree.py").read_text())

KEY, FOLIAGE = "scrub", "foliage_scrub"
SHAPE = dict(r=.6, h=.75, foot=.15 / 1, sides=6, material=FOLIAGE)
# (olive, dry yellow-green, dark macchia: the game gives each bush one of them, by its place)
TONES = (.34, .39, .21), (.48, .48, .29), (.20, .28, .14)
NEW_MATS[FOLIAGE] = matte(TONES[0])

export(KEY, bush(Part(), **SHAPE), bush(Part(), lighter=True, **SHAPE), want=(18, 6), tones=TONES)
