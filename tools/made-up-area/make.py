#!/usr/bin/env python3
"""A made-up village in the open Atlantic: every input the two bakers take for an area, both rule files too.

Nothing here is a real place, and no program holds a word or a number of it: what the bakers and the
game make of it they make from these files (README.md). Written with GDAL's Python bindings and numpy.
`mise run made-up-area` writes everything but README.md again, with the GDAL that mise.toml pins. So does
`python3 make.py`, in this folder, with a GDAL of your own; it may compress the heights otherwise.
"""
import hashlib
import json
import math
import os

import numpy as np
from osgeo import gdal, osr

gdal.UseExceptions()
gdal.SetConfigOption("GDAL_PAM_ENABLED", "NO")
# The village's own metres, east and north of this point; the line between two bricks passes some 85 m
# east of it, from the south-east to the north-west.
LAT, LON = 47.2, -27.35455
EAST, NORTH = 75_770.0, 111_170.0  # metres to a degree there, rounded: they only shape the village
EPSG = 32626
MAP, HEIGHTS = "Made-up map", "Made-up heights"


def latlon(p):
    """In the map's steps of 1e-7 degree."""
    return [round(LAT + p[1] / NORTH, 7), round(LON + p[0] / EAST, 7)]


def box(e0, e1, n0, n1):
    return [(e0, n0), (e1, n0), (e1, n1), (e0, n1)]


# The houses of the map, by number: along the south side of the main street.
HOUSES = {
    900101: box(-200, -160, -24, -13),  # long
    900102: box(-150, -122, -24, -14),
    900103: box(-100, -88, -23, -13),
    900104: box(-70, -57, -24, -13),
    900105: box(8, 24, -24, -13),  # reaches into the eastern area, its middle does not
    900106: box(30, 44, -23, -13),
    900107: box(60, 72, -24, -14),
    900108: box(100, 114, -24, -13),  # reaches out of it, its middle does not
    900109: box(140, 154, -23, -13),
}
# What stands in the heights and not on the map.
BLOCKS = {
    "over the brick line, in the area": box(30, 74, 40, 52),
    "in the area": box(26, 56, 84, 95),
    "outside the area": box(160, 190, 60, 72),
}
CROWN = (200, 130, 6.0, 9.0)  # a tree: middle, how wide [m], how high [m]
# The rules.
AREAS = [
    ("the long houses in the west", box(-212, -112, -40, -6), {"7m:houses_in_rows": "yes"}),
    ("the houses in the east", box(20, 110, -40, -6), {"7m:houses_in_rows": "yes"}),
]
FROM_LIDAR = [(12, 30), (100, 30), (112, 70), (98, 108), (12, 104)]
PLACE, PLACE_AT = 910001, (0, 60)
START, BEARING = (-150, -1.6), 91.5
HAMLET, HAMLET_AT, HAMLET_START, HAMLET_BEARING = 910002, (180, -120), (118.4, -100), 180


def ground(e, n):
    return 60 + 0.03 * e + 0.02 * n + 3 * np.sin(e / 90) * np.cos(n / 110)


def surface(e, n):
    """The ground, roofs of 6 m to the eaves with a ridge from west to east, and a crown."""
    over = np.zeros_like(e)
    for ring in [*HOUSES.values(), *BLOCKS.values()]:
        (e0, n0), (e1, n1) = ring[0], ring[2]
        inside = (e >= e0) & (e < e1) & (n >= n0) & (n < n1)
        over = np.where(inside, 6 + 0.4 * ((n1 - n0) / 2 - np.abs(n - (n0 + n1) / 2)), over)
    x, y, r, h = CROWN
    over = np.maximum(over, h * (1 - ((e - x) ** 2 + (n - y) ** 2) / r**2))
    return ground(e, n) + over


def system(epsg):
    s = osr.SpatialReference()
    s.ImportFromEPSG(epsg)
    s.SetAxisMappingStrategy(osr.OAMS_TRADITIONAL_GIS_ORDER)
    return s


def tiff(path, epsg, place, size, heights):
    """Whole centimetres, their scale in the file."""
    s, (w, h) = system(epsg), size
    col, row = np.meshgrid(np.arange(w) + 0.5, np.arange(h) + 0.5)
    x, y = place[0] + place[1] * col, place[3] + place[5] * row
    if epsg != 4326:
        ll = np.array(osr.CoordinateTransformation(s, system(4326)).TransformPoints(np.column_stack([x.ravel(), y.ravel()])))
        x, y = ll[:, 0].reshape(h, w), ll[:, 1].reshape(h, w)
    v = np.round(100 * heights((x - LON) * EAST, (y - LAT) * NORTH)).astype(np.int16)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    f = gdal.GetDriverByName("GTiff").Create(path, w, h, 1, gdal.GDT_Int16, ["COMPRESS=DEFLATE", "PREDICTOR=2", "ZLEVEL=9"])
    f.SetGeoTransform(place)
    f.SetProjection(s.ExportToWkt())
    b = f.GetRasterBand(1)
    b.SetNoDataValue(-32768)
    b.SetScale(0.01)
    b.WriteArray(v)


def text(path, t):
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(t)


def elements(path, head, all_):
    """The map's form, an element to a line."""
    lines = ",\n".join("  " + json.dumps(e, ensure_ascii=False) for e in all_)
    top = "".join(f" {json.dumps(k)}: {json.dumps(v, ensure_ascii=False)},\n" for k, v in head.items())
    text(path, "{\n" + top + ' "elements": [\n' + lines + "\n ]\n}\n")


def node(number, at, tags):
    lat, lon = latlon(at)
    return {"type": "node", "id": number, "lat": lat, "lon": lon, "tags": tags}


def way(number, pts, tags, closed=False):
    g = [dict(zip(("lat", "lon"), latlon(p))) for p in (pts + pts[:1] if closed else pts)]
    return {"type": "way", "id": number, "geometry": g, "tags": tags}


# The map. (Roads that meet have the point in common.)
elements("osm/area/map.json", {
    "version": 0.6,
    "generator": "tools/made-up-area/make.py",
    "osm3s": {"copyright": "Made up for a test, in the form of the extracts of www.openstreetmap.org: no data of that map is in it."},
}, [
    way(900001, [(-300, 0), (-40, 0), (120, 0), (300, 0)], {"highway": "tertiary", "name": "Via Inventata", "surface": "asphalt"}),
    way(900002, [(-40, 0), (-40, 180)], {"highway": "residential"}),
    way(900003, [(120, 0), (120, -150)], {"highway": "residential"}),
    way(900004, box(-220, 230, -160, 180), {"landuse": "residential"}, True),
    *[way(k, ring, {"building": "house"}, True) for k, ring in HOUSES.items()],
    node(PLACE, PLACE_AT, {"place": "village", "name": "Borgo Inventato"}),
    node(HAMLET, HAMLET_AT, {"place": "hamlet", "name": "Casale Inventato"}),
])
# The rules over the map.
elements("lists/osm-edits.json", {
    "version": 0.6,
    "generator": "7m rules",
    "drawn_from": "Made up for a test, on the made-up map beside.",
}, [
    *[way(-1 - k, ring, {"note": note, **tags}, True) for k, (note, ring, tags) in enumerate(AREAS)],
])
# The rule over the heights.
corners = ",\n".join("                ({:.5f}, {:.5f})".format(*latlon(p)) for p in FROM_LIDAR)
text("lists/open-rules.ron", f"""// Rules over the heights (docs/superpowers/specs/2026-12-27-rule-files-design.md).
(
    drawn_from: "Made up for a test, on the made-up heights beside.",
    areas: [
        (
            label: "the blocks north of the main street",
            houses_from_lidar: true,
            outline: [
{corners},
            ],
        ),
    ],
    platforms: [],
)
""")
# The heights: 640 m by 480 m of 1 m, and a coarse model round it, a metre higher.
x, y, _ = osr.CoordinateTransformation(system(4326), system(EPSG)).TransformPoint(LON, LAT)
place = [round(x) - 320, 1, 0, round(y) + 240, 0, -1]
tiff("open/area/ground/heights.tif", EPSG, place, (640, 480), ground)
tiff("open/area/surface/heights.tif", EPSG, place, (640, 480), surface)
second = 1 / 3600
west, north = round(LON * 3600) - 72, round(LAT * 3600) + 72
tiff("open/coarse/posts.tif", 4326, [(west - 0.5) * second, second, 0, (north + 0.5) * second, 0, -second], (145, 145), lambda e, n: ground(e, n) + 1)

# The lists: the reviewed one, and the same lines in the input folder.
for kind, name, licence, files in [
    ("osm", MAP, "ODbL 1.0", ["area/map.json"]),
    ("open", HEIGHTS, "CC BY 4.0", ["area/ground/heights.tif", "area/surface/heights.tif", "coarse/posts.tif"]),
]:
    lines = "# The files of this folder: path, SHA-256, bytes, source, licence, origin (tabs between).\n"
    for path in files:
        with open(f"{kind}/{path}", "rb") as f:
            b = f.read()
        lines += "\t".join([path, hashlib.sha256(b).hexdigest(), str(len(b)), name, licence, "tools/made-up-area/make.py"]) + "\n"
    text(f"{kind}/sources.txt", lines)
    text(f"lists/{kind}.txt", lines)
text("lists/osm-sources.ron", f"""[
    (
        name: "{MAP}",
        licence: "ODbL 1.0",
        credit: "Made-up map of a village that is not there, for a test of 7m.",
        folders: [
            ("map", "area"),
        ],
        says: [],
    ),
]
""")
text("lists/open-sources.ron", f"""[
    (
        name: "{HEIGHTS}",
        licence: "CC BY 4.0",
        credit: "Made-up heights of a village that is not there, for a test of 7m.",
        folders: [
            ("ground", "area/ground"),
            ("surface", "area/surface"),
            ("coarse", "coarse"),
        ],
        says: [
            ("heights", "metres above the sea"),
        ],
    ),
]
""")


# What has to come of it: a house is in an area when the middle of the box round it is.
def inside(p, ring):
    odd = False
    for a, b in zip(ring, ring[1:] + ring[:1]):
        if (a[1] > p[1]) != (b[1] > p[1]) and p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]:
            odd = not odd
    return odd


def middle(ring):
    return tuple((min(p[k] for p in ring) + max(p[k] for p in ring)) / 2 for k in (0, 1))


text("expected.json", json.dumps({
    "houses": {str(k): {t: v for _, area, tags in AREAS if inside(middle(ring), area) for t, v in tags.items()} for k, ring in HOUSES.items()},
    "blocks": [{"what": what, "middle": latlon(middle(ring)), "houses": inside(middle(ring), FROM_LIDAR)} for what, ring in BLOCKS.items()],
    "start": {"place": "Borgo Inventato", "point": latlon(PLACE_AT), "at": latlon(START), "bearing": BEARING},
    "hamlet": {"place": "Casale Inventato", "at": latlon(HAMLET_START), "bearing": HAMLET_BEARING},
}, ensure_ascii=False, indent=1) + "\n")
# Where the car starts in the village and in the hamlet: chosen for the game, of neither the map nor the heights.
starts = [
    {"name": "Borgo Inventato", "near": latlon(PLACE_AT), "at": latlon(START), "heading_deg": BEARING},
    {"name": "Casale Inventato", "near": latlon(HAMLET_AT), "at": latlon(HAMLET_START), "heading_deg": HAMLET_BEARING},
]
text("metadata/starts/borgo.json", '{\n "note": "Made up for a test: beside the main street.",\n "starts": [\n  ' + ",\n  ".join(json.dumps(s, ensure_ascii=False) for s in starts) + "\n ]\n}\n")
