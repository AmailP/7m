# A square table with its four stools, built by models/build.sh table.
# Arguments after --: - OUT -. Writes OUT/table.glb.
# Axes: +X east, +Y north, +Z up. Metres. Zero is the ground at the table's middle.
# Every figure is our own choice; none is from a survey.
from pathlib import Path

for f in ("shared/helpers.py", "landmarks/landmark.py"):
    exec((Path(__file__).resolve().parents[3] / f).read_text())

WHITE = colour("table_white", (243, 242, 239))
GREY = colour("table_grey", (130, 130, 133))

T = Frame(0, 0, 0)
STOOLS = ((.62, 0), (0, .62), (-.62, 0), (0, -.62))


def table(near):
    """The table and its stools, 2 m into the ground for a slope."""
    s = Shape()
    s.block(T, -.4, .4, -.4, .4, .72, .75, WHITE, under=near)
    if near: s.block(T, -.04, .04, -.04, .04, -2, .72, GREY)
    for x, y in STOOLS:
        if near: s.block(T, x - .17, x + .17, y - .17, y + .17, -2, .45, WHITE)
        else: s.cap(plan(T, x - .17, x + .17, y - .17, y + .17), .45, WHITE)
    return s


write("table", {
    "set": (table(True), table(False),
        [(plan(T, -.4, .4, -.4, .4), -2, .75)]
        + [(plan(T, x - .17, x + .17, y - .17, y + .17), -2, .45) for x, y in STOOLS], (0, 0, 0)),
})
