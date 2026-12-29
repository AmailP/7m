#!/usr/bin/env python3
"""Write the outlines of an open technical map's houses as the text the CC Baker reads (docs/real-roads.md).

    tools/house-outlines.py ZIP LAYER FIELD "CODE [CODE ...]" ZONE WEST,SOUTH,EAST,NORTH OUT

ZIP      the publisher's archive of shapefiles, read where it is and left as it is
LAYER    the shapefile in it, without its ending; FIELD the attribute that holds a shape's code
CODE     the codes to write; the source's description says again which of them are houses
ZONE     the UTM zone (north) of the shapefile's coordinates, which are copied and not converted
WEST ... the box [m] the middle of an outline lies in

OUT begins "# outlines, UTM zone ZONE"; then a line to an outline: its code, a tab, its corners "east north,..." to
the centimetre. A shape's outer rings are an outline each, its holes are left out, and the lines are sorted, so
the same archive gives the same bytes. Standard library only; run it with python3 -I.
"""
import os
import struct
import sys
import zipfile


def member(z, layer, ending):
    names = [n for n in z.namelist() if n.lower().endswith("/" + layer.lower() + ending) or n.lower() == layer.lower() + ending]
    if len(names) != 1:
        sys.exit(f"{layer}{ending}: {len(names)} of them in the archive")
    return z.read(names[0])


def codes_of(dbf, field):
    """The value of a field, row by row."""
    count, head, size = struct.unpack("<IHH", dbf[4:12])
    at, o = 1, 32
    while dbf[o] != 13:
        name, wide = dbf[o : o + 11].split(b"\0")[0].decode("latin1"), dbf[o + 16]
        if name == field:
            return [dbf[head + i * size + at : head + i * size + at + wide].decode("latin1").strip() for i in range(count)]
        at, o = at + wide, o + 32
    sys.exit(f"{field}: no such field")


def shapes(shp, box):
    """The rings of each shape, in the file's order; none of one outside the box."""
    o = 100
    while o < len(shp):
        size = 2 * struct.unpack(">I", shp[o + 4 : o + 8])[0]
        p = o + 8
        kind = struct.unpack("<I", shp[p : p + 4])[0]
        if kind not in (0, 5, 15, 25):
            sys.exit(f"a shape of kind {kind}, not an area")
        rings = []
        b = struct.unpack("<4d", shp[p + 4 : p + 36]) if kind else None
        if b and b[0] < box[2] and b[2] >= box[0] and b[1] < box[3] and b[3] >= box[1]:
            parts, points = struct.unpack("<2I", shp[p + 36 : p + 44])
            first = list(struct.unpack(f"<{parts}I", shp[p + 44 : p + 44 + 4 * parts])) + [points]
            q = p + 44 + 4 * parts
            c = struct.unpack(f"<{2 * points}d", shp[q : q + 16 * points])
            rings = [[(c[2 * k], c[2 * k + 1]) for k in range(a, b)] for a, b in zip(first, first[1:])]
        yield rings
        o = p + size


def main():
    if len(sys.argv) != 8:
        sys.exit(__doc__)
    archive, layer, field, codes, zone, box, out = sys.argv[1:]
    west, south, east, north = box = [float(v) for v in box.split(",")]
    if os.path.exists(out):
        sys.exit(f"{out} is there already")
    with zipfile.ZipFile(archive) as z:
        code, all_shapes = codes_of(member(z, layer, ".dbf"), field), list(shapes(member(z, layer, ".shp"), box))
    if len(code) != len(all_shapes):
        sys.exit(f"{len(all_shapes)} shapes and {len(code)} rows")
    lines = set()
    for c, rings in zip(code, all_shapes):
        for r in rings if c in codes.split() else []:
            # (an outer ring runs clockwise with north up, a hole the other way)
            if sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(r, r[1:])) >= 0:
                continue
            e, n = ([min(p[k] for p in r), max(p[k] for p in r)] for k in (0, 1))
            if west <= sum(e) / 2 < east and south <= sum(n) / 2 < north:
                lines.add(c + "\t" + ",".join(f"{p[0]:.2f} {p[1]:.2f}" for p in (r[:-1] if r[0] == r[-1] else r)))
    with open(out, "x", encoding="ascii", newline="\n") as f:
        f.write(f"# outlines, UTM zone {int(zone)}\n" + "".join(l + "\n" for l in sorted(lines)))
    print(f"{len(lines)} outlines")


main()
