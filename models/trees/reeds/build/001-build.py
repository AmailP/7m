# The reeds, built by models/build.sh reeds. Arguments after --: - OUT -.
# Writes OUT/reeds.glb, 1 m tall by the clump's record, its foot at the origin. The longest blade ends at that.
#
# The shape and the colour are the game's own for this kind (road_view::tree, kind 5), which are by eye and were held against no
# measurement: four blades, each turned 1.7 radians on from the one before, leaning out by 0.3 of the height.
# In code a blade stands 12 cm out and is 10 cm wide at its foot whatever its height: here as at 2 m, a round figure of our choice
# (the scenes of before the bricks had reeds of 1.4 to 2.6 m).
# In code each blade's length is drawn by chance, 0.8 to 1 of the height. One shape has one draw: LONG, of our choice.
from pathlib import Path

exec((Path(__file__).resolve().parents[3] / "shared/helpers.py").read_text())
exec((Path(__file__).resolve().parents[2] / "tree.py").read_text())

KEY, FOLIAGE = "reeds", "foliage_reeds"
NEW_MATS[FOLIAGE] = matte((.64, .66, .40))
LONG = (.87, 1.0, .80, .93)
OUT_BY, HALF, LEAN = .12 / 2, .05 / 2, .3


def clump():
    part = Part()
    for n, long in enumerate(LONG):
        c, s = math.cos(1.7 * n), math.sin(1.7 * n)
        foot = [(c * OUT_BY - s * w, 0.0, s * OUT_BY + c * w) for w in (-HALF, HALF)]
        leaf(part, foot + [(c * (OUT_BY + LEAN), long, s * (OUT_BY + LEAN))], [(0, 1, 2)], FOLIAGE)
    return part


# (the same at either detail, as in code)
export(KEY, clump(), clump(), want=(8, 8))
