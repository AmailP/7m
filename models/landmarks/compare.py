#!/usr/bin/env python3
"""Compare the landmarks' models with the Ministry's lidar: heights and outline, in metres.

    python3 models/landmarks/compare.py LIDAR_DIR [KEY...]

LIDAR_DIR holds the tiles (`*DSMFirst.tiff`, the surface, and `*DTM.tiff`, the ground); it is only
read. Needs numpy and GDAL's Python module. The places below are for this comparison alone
(EPSG:25833, metres above the sea).

A model's roof is read at 7 x 7 points of every lidar cell (about 1.8 x 2.2 m). A cell wholly under
the model counts for the heights; the outline is the area where either stands 1.5 m or more above
the ground. A lidar cell holds one first return, so an edge is known to about a cell.
Under it, the same for the cells whose middle lies in each solid shape of four cells or more. Most
of the heights were read in this survey, so the comparison shows how faithfully, not how true they are.
"""
import glob, json, os, re, struct, sys
import numpy as np
from osgeo import gdal, osr

gdal.UseExceptions()
HERE = os.path.dirname(os.path.abspath(__file__))
BUILT = os.path.join(HERE, "../../assets/overrides/open/models")
PLACES = {  # key: (part, east, north, height of its zero, reach of the comparison beyond the part)
    "tusa-castle": [("castle", 434178.7, 4207240.7, 29.0, 3)],
    "selichente-tower": [("tower", 430581.2, 4207734.0, 19.0, 3)],
    "lampare-restaurant": [("restaurant", 434228.7, 4207264.1, 3.6, 3)],
    "riverbed-sculpture": [("slabs", 436017.3, 4205946.0, 24.0, 3)],
    "selichente-yard": [("yard", 430556.0, 4207722.0, 19.0, 3)],
    "club-block": [("houses", 414008.0, 4210522.5, 5.9, 3)],
}


def names(path):
    b = open(path, "rb").read()
    return [x["name"] for x in json.loads(b[20:20 + struct.unpack("<I", b[12:16])[0]])["nodes"]]


def triangles(path, name):
    """A node's triangles about its own zero, as east, north, up."""
    b = open(path, "rb").read()
    n = struct.unpack("<I", b[12:16])[0]
    g, data = json.loads(b[20:20 + n]), b[28 + n:]

    def read(i):
        a = g["accessors"][i]; v = g["bufferViews"][a["bufferView"]]
        kind = {5126: "<f4", 5125: "<u4", 5123: "<u2", 5121: "u1"}[a["componentType"]]
        w = {"VEC3": 3, "SCALAR": 1}[a["type"]]
        return np.frombuffer(data, kind, a["count"] * w, v.get("byteOffset", 0) + a.get("byteOffset", 0)).reshape(-1, w)

    node = next(x for x in g["nodes"] if x["name"] == name)
    out = [read(p["attributes"]["POSITION"])[read(p["indices"])[:, 0]].reshape(-1, 3, 3)
           for p in g["meshes"][node["mesh"]]["primitives"]]
    t = np.concatenate(out).astype(float)
    return np.stack([t[..., 0], -t[..., 2], t[..., 1]], -1)


def roof(tris, x, y):
    """The highest surface over each point, -inf where there is none."""
    top = np.full(x.shape, -np.inf)
    for a, b, c in tris:
        d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1])
        if abs(d) < 1e-9: continue
        u = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / d
        v = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / d
        q = (u >= -1e-9) & (v >= -1e-9) & (u + v <= 1 + 1e-9)
        top[q] = np.maximum(top[q], (u * a[2] + v * b[2] + (1 - u - v) * c[2])[q])
    return top


def to_degrees():
    a, b = osr.SpatialReference(), osr.SpatialReference()
    a.ImportFromEPSG(25833); b.ImportFromEPSG(4326)
    for r in (a, b): r.SetAxisMappingStrategy(osr.OAMS_TRADITIONAL_GIS_ORDER)
    return osr.CoordinateTransformation(a, b), osr.CoordinateTransformation(b, a)


def survey(folder, kind, e, n, half):
    """The cells of `kind` round a place: their middles east and north of it, and their heights."""
    there, back = to_degrees()
    lon, lat, _ = there.TransformPoint(e, n)
    near = []
    for path in sorted(glob.glob(os.path.join(folder, "**", "*.tif*"), recursive=True)):
        if not re.search(kind, os.path.basename(path), re.I): continue
        d = gdal.Open(path); t = d.GetGeoTransform()
        c, r = (lon - t[0]) / t[1], (lat - t[3]) / t[5]
        if -99 < c < d.RasterXSize + 99 and -99 < r < d.RasterYSize + 99: near.append(path)
    if near:        # (the tiles round the place as one: it may stand at their edge)
        tiles = [gdal.Open(p) for p in near]
        if len({(q.GetProjection(), round(q.GetGeoTransform()[1], 9), round(q.GetGeoTransform()[5], 9)) for q in tiles}) > 1:
            raise SystemExit(f"the {kind} tiles round {e}, {n} differ in cell size or system")
        d = gdal.BuildVRT("", near); t = d.GetGeoTransform()
        c, r = int((lon - t[0]) / t[1]), int((lat - t[3]) / t[5])
        k = int(half / 1.7) + 1    # (cells either way)
        if not (k <= c < d.RasterXSize - k and k <= r < d.RasterYSize - k):
            raise SystemExit(f"the {kind} tiles in {folder} end near {e}, {n}")
        z = d.ReadAsArray(c - k, r - k, 2 * k + 1, 2 * k + 1).astype(float)
        q = [(t[0] + (c - k + i + .5) * t[1], t[3] + (r - k + j + .5) * t[5]) for j in range(2 * k + 1) for i in range(2 * k + 1)]
        held = [(g[0], g[0] + g[1] * s.RasterXSize, g[3] + g[5] * s.RasterYSize, g[3]) for s in tiles for g in [s.GetGeoTransform()]]
        if not all(any(w < u < o and b < v < a for w, o, b, a in held) for u, v in q):
            raise SystemExit(f"a {kind} tile in {folder} is missing near {e}, {n}")
        p = np.array(back.TransformPoints(q))
        return p[:, 0].reshape(z.shape) - e, p[:, 1].reshape(z.shape) - n, z
    raise SystemExit(f"no {kind} tile round {e}, {n} in {folder}")


def compare(folder, key, part, e, n, zero, reach):
    path = os.path.join(BUILT, key + ".glb")
    tris = triangles(path, part)
    half = np.abs(tris[..., :2]).max() + reach + 3
    x, y, top = survey(folder, KINDS[0], e, n, half)
    _, _, ground = survey(folder, KINDS[1], e, n, half)
    o = (np.arange(7) + .5) / 7 - .5
    m = np.stack([roof(tris, x + i * 1.756, y + j * 2.22) for i in o for j in o]) + zero
    full, some = np.isfinite(m).all(0), np.isfinite(m)
    mean = np.where(full, np.where(some, m, 0).mean(0), np.nan)
    d = (mean - top)[full]
    if len(d):
        print(f"{key}: {part}: {full.sum()} cells wholly under the model; model less lidar: "
              f"middle {np.median(d):+.1f} m, nine in ten between {np.percentile(d, 5):+.1f} and {np.percentile(d, 95):+.1f} m")
    else:       # (a model thinner than a cell)
        print(f"{key}: {part}: no cell wholly under the model; its top {tris[..., 2].max():.1f} m over its zero, "
              f"the lidar's highest cell on it {(top[some.any(0)] - zero).max():.1f} m")
    for name in names(path):
        if name != "solid_" + part and not name.startswith("solid_" + part + "_"): continue
        q = full & np.isfinite(roof(triangles(path, name), x, y))
        if q.sum() >= 4: print(f"    {name}: {q.sum()} cells, middle {np.median((mean - top)[q]):+.1f} m")
    share = (some & (m > ground + 1.5)).mean(0)
    near = np.zeros(full.shape, bool)
    for i in range(-1, 2):
        for j in range(-1, 2): near |= np.roll(np.roll(share > 0, i, 0), j, 1)
    built = (top > ground + 1.5) & near
    cell = 1.756 * 2.22
    print(f"    area: model {share.sum() * cell:.0f} m2, lidar {built.sum() * cell:.0f} m2 (its cells within one cell of the model); "
          f"model alone {(share > .5)[~built & (share > .5)].sum() * cell:.0f} m2, lidar alone {(built & (share < .5)).sum() * cell:.0f} m2")


KINDS = ("DSMFirst", "DTM")
if __name__ == "__main__":
    if len(sys.argv) < 2: raise SystemExit(__doc__)
    keys = sys.argv[2:] or list(PLACES)
    unknown = [k for k in keys if k not in PLACES]
    if unknown: raise SystemExit(f"compare.py: not compared with the lidar: {', '.join(unknown)} (these are: {', '.join(PLACES)})")
    for key in keys:
        for p in PLACES[key]: compare(sys.argv[1], key, *p)
