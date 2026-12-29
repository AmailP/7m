"""Take a car model through Blender and back, and say what changed.

    blender -b --python tools/blender-roundtrip.py -- IN.glb OUT.glb

Runs in the background (-b: no window). Imports IN.glb (written by 7m --export-car
or --export-models) into an empty scene, exports it as OUT.glb with its
cameras and custom properties, and compares the two files:

- nodes: names, parents, extras; places, scales and turns within PLACE;
- triangles: how many of each material in each node, and that each comes back with its three
  corners where they were in the node's frame (exact) and the same way round; a node's
  bounds within PLACE;
- normals, corner by corner: the angle between the two within NORMAL;
- colours of corners (COLOR_0): where the file has them, they are there and within CORNER.
  Blender keeps them by mesh, so the other materials of the same mesh get them too: these
  must be white, which changes nothing;
- materials: names, colour and roughness within COLOUR, blending, double sides;
- cameras: the vertical field of view within FIELD; no images or textures.

Prints one line per difference and a summary, ending in SAME (exit status 0) when all of it
agrees, or in the number of differences (1).

Two kinds of triangle are counted apart. Those with no area (two corners in one place)
Blender drops and nobody sees. Those thinner than PLACE have no direction of their own to
speak of: their corners and colours are compared, their normals are not.

Only Blender's own Python and its standard library are used.
"""
import json
import math
import struct
import sys

import bpy

# Blender keeps places as 32-bit floats and turns the axes on the way in and out.
PLACE = 1e-5  # [m], and for the parts of a quaternion
COLOUR = 1e-5  # linear, 0..1
FIELD = 1e-4  # field of view [rad]
# Blender keeps custom normals as two 16-bit angles about each corner's own.
NORMAL = 1.0  # [deg]
# Blender's import keeps corner colours in 8 bits a channel, in sRGB: half a step, and the
# rounding of its conversion (0.506 measured).
CORNER = 0.51 / 255  # sRGB, 0..1


def load(path):
    """The file's JSON and its binary chunk."""
    data = open(path, "rb").read()
    magic, version, length = struct.unpack_from("<4sII", data, 0)
    if magic != b"glTF" or version != 2 or length != len(data):
        sys.exit(f"{path}: not a GLB file")
    size = struct.unpack_from("<I", data, 12)[0]
    return json.loads(data[20 : 20 + size]), data[20 + size + 8 :]


def values(doc, data, index):
    """An accessor's elements, as tuples."""
    a = doc["accessors"][index]
    view = doc["bufferViews"][a["bufferView"]]
    width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
    kind = {5121: "B", 5123: "H", 5125: "I", 5126: "f"}[a["componentType"]]
    full = {"B": 255, "H": 65535}[kind] if a.get("normalized") else 1
    one = struct.Struct(f"<{width}{kind}")
    step = view.get("byteStride", one.size)
    at = view.get("byteOffset", 0) + a.get("byteOffset", 0)
    rows = [one.unpack_from(data, at + i * step) for i in range(a["count"])]
    return [tuple(x / full for x in r) for r in rows] if full != 1 else rows


def height(p):
    """A triangle's height over its longest side."""
    sides = [[b - a for a, b in zip(p[i], p[(i + 1) % 3])] for i in range(3)]
    (a, b, c), (d, e, f) = sides[:2]
    twice = math.hypot(b * f - c * e, c * d - a * f, a * e - b * d)
    return twice / max(math.hypot(*s) for s in sides)


def describe(path):
    """What the comparison looks at, by name."""
    doc, data = load(path)
    parent = {c: n["name"] for n in doc["nodes"] for c in n.get("children", [])}
    out = {"nodes": {}, "materials": {}, "size": len(data)}
    for m in doc.get("materials", []):
        pbr = m.get("pbrMetallicRoughness", {})
        out["materials"][m["name"]] = {
            "colour": pbr.get("baseColorFactor", [1, 1, 1, 1]),
            "roughness": pbr.get("roughnessFactor", 1.0),
            "alpha": m.get("alphaMode", "OPAQUE"),
            "double sided": m.get("doubleSided", False),
        }
    for i, n in enumerate(doc["nodes"]):
        node = {
            "parent": parent.get(i),
            "translation": n.get("translation", [0, 0, 0]),
            "rotation": n.get("rotation", [0, 0, 0, 1]),
            "scale": n.get("scale", [1, 1, 1]),
            "extras": n.get("extras"),
            "camera": None,
            "triangles": {},
            "no area": 0,
            "corners": {},
            "coloured": 0,
            "bounds": None,
        }
        if "camera" in n:
            node["camera"] = doc["cameras"][n["camera"]]["perspective"]["yfov"]
        points = []
        for p in doc["meshes"][n["mesh"]]["primitives"] if "mesh" in n else []:
            name = doc["materials"][p["material"]]["name"]
            pos = values(doc, data, p["attributes"]["POSITION"])
            nor = values(doc, data, p["attributes"]["NORMAL"])
            col = p["attributes"].get("COLOR_0")
            col = None if col is None else values(doc, data, col)
            order = [i for (i,) in values(doc, data, p["indices"])]
            whole = 0
            for t in range(0, len(order), 3):
                tri = order[t : t + 3]
                if len({pos[i] for i in tri}) < 3:
                    node["no area"] += 1
                    continue
                whole += 1
                # (The same corner first in both files; the way round stays.)
                k = min(range(3), key=lambda k: pos[tri[k]])
                tri = tri[k:] + tri[:k]
                # (An alpha that is not written is 1.)
                shades = col and [(col[i] + (1.0,))[:4] for i in tri]
                node["coloured"] += col is not None
                node["corners"].setdefault((name, *(pos[i] for i in tri)), []).append(
                    ([nor[i] for i in tri], shades)
                )
            node["triangles"][name] = node["triangles"].get(name, 0) + whole
            points += pos
        if points:
            node["bounds"] = [f(p[k] for p in points) for f in (min, max) for k in range(3)]
        out["nodes"][n["name"]] = node
    for what in ("images", "textures"):
        out[what] = len(doc.get(what, []))
    return out


def apart(a, b):
    """The largest difference between two lists of numbers."""
    return max((abs(x - y) for x, y in zip(a, b)), default=0.0)


def angle(a, b):
    """Between two directions [deg]."""
    cross = (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])
    return math.degrees(math.atan2(math.hypot(*cross), sum(x * y for x, y in zip(a, b))))


def srgb(c):
    """A linear colour in sRGB, its opacity as it is."""
    low = lambda x: 12.92 * x if x <= 0.0031308 else 1.055 * x ** (1 / 2.4) - 0.055
    return [*map(low, c[:3]), c[3]]


def compare_corners(old, new):
    """The triangles of a node against the same ones of the other file: how many are not
    found, the normals' angles [deg], the largest difference in colour, how many lost their
    colours or came back with some that are not white, and how many are too thin for a
    direction."""
    out = {"lost": 0, "angles": [], "colour": 0.0, "colours lost": 0, "tinted": 0, "thin": 0}
    white = [(1.0,) * 4] * 3
    for key, was in old.items():
        now = new.get(key, [])
        out["lost"] += max(0, len(was) - len(now))
        thin = height(key[1:]) < PLACE
        # (Two triangles in one place, such as a two-sided panel's, in any order.)
        for (n0, c0), (n1, c1) in zip(sorted(was, key=str), sorted(now, key=str)):
            out["thin"] += thin
            if not thin:
                out["angles"] += [angle(a, b) for a, b in zip(n0, n1)]
            d = max(apart(srgb(a), srgb(b)) for a, b in zip(c0 or white, c1 or white))
            if c0 is None:
                out["tinted"] += d > CORNER
            elif c1 is None:
                out["colours lost"] += 1
            else:
                out["colour"] = max(out["colour"], d)
    return out


def compare(old, new):
    """The differences, a line each, the largest one within each tolerance, and the counts
    of the corners compared."""
    wrong = []
    most = {
        "place": 0.0,
        "bounds": 0.0,
        "normals (deg)": 0.0,
        "corner colour": 0.0,
        "material colour": 0.0,
        "field of view": 0.0,
    }
    count = {"normals": 0, "over": 0, "thin": 0, "coloured": 0}

    def measure(what, name, d, limit):
        most[what] = max(most[what], d)
        if d > limit:
            wrong.append(f"{name}: {what} off by {d:.2g}")

    for kind in ("nodes", "materials"):
        for name in old[kind].keys() - new[kind].keys():
            wrong.append(f"{kind[:-1]} {name}: lost")
        for name in new[kind].keys() - old[kind].keys():
            wrong.append(f"{kind[:-1]} {name}: added")
    for name in sorted(old["nodes"].keys() & new["nodes"].keys()):
        a, b = old["nodes"][name], new["nodes"][name]
        for what in ("parent", "extras", "triangles"):
            if a[what] != b[what]:
                wrong.append(f"node {name}: {what} {a[what]} became {b[what]}")
        # (A quaternion and its negative are the same turn.)
        turned = min(apart(a["rotation"], [s * x for x in b["rotation"]]) for s in (1, -1))
        d = max(apart(a["translation"], b["translation"]), apart(a["scale"], b["scale"]), turned)
        measure("place", f"node {name}", d, PLACE)
        if a["bounds"] and b["bounds"]:
            measure("bounds", f"node {name}", apart(a["bounds"], b["bounds"]), PLACE)
        c = compare_corners(a["corners"], b["corners"])
        for what, text in (
            ("lost", "not found again"),
            ("colours lost", "without their corners' colours"),
            ("tinted", "with corner colours they did not have"),
        ):
            if c[what]:
                wrong.append(f"node {name}: {c[what]} triangles {text}")
        measure("normals (deg)", f"node {name}", max(c["angles"], default=0.0), NORMAL)
        measure("corner colour", f"node {name}", c["colour"], CORNER)
        count["normals"] += len(c["angles"])
        count["over"] += sum(x > NORMAL for x in c["angles"])
        count["thin"] += c["thin"]
        count["coloured"] += a["coloured"]
        if (a["camera"] is None) != (b["camera"] is None):
            wrong.append(f"node {name}: camera {a['camera']} became {b['camera']}")
        elif a["camera"] is not None:
            measure("field of view", f"node {name}", abs(a["camera"] - b["camera"]), FIELD)
    for name in sorted(old["materials"].keys() & new["materials"].keys()):
        a, b = old["materials"][name], new["materials"][name]
        d = max(apart(a["colour"], b["colour"]), abs(a["roughness"] - b["roughness"]))
        measure("material colour", f"material {name}", d, COLOUR)
        for what in ("alpha", "double sided"):
            if a[what] != b[what]:
                wrong.append(f"material {name}: {what} {a[what]} became {b[what]}")
    for what in ("images", "textures"):
        if new[what]:
            wrong.append(f"{new[what]} {what} added")
    return wrong, most, count


def main():
    if "--" not in sys.argv or len(sys.argv[sys.argv.index("--") + 1 :]) != 2:
        sys.exit("usage: blender -b --python tools/blender-roundtrip.py -- IN.glb OUT.glb")
    source, target = sys.argv[sys.argv.index("--") + 1 :]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=source)
    bpy.ops.export_scene.gltf(
        filepath=target, export_format="GLB", export_cameras=True, export_extras=True
    )
    old, new = describe(source), describe(target)
    print(f"\n{source} -> Blender {bpy.app.version_string} -> {target}")
    for name, n in old["nodes"].items():
        m = new["nodes"].get(name)
        tris = [sum(x["triangles"].values()) if x else 0 for x in (n, m)]
        what = f"{tris[0]} -> {tris[1]} triangles" if n["triangles"] else ""
        if n["no area"]:
            what += f" ({n['no area']} -> {m['no area'] if m else 0} more with no area)"
        if n["camera"] is not None:
            fov = [math.degrees(x["camera"]) if x and x["camera"] else 0 for x in (n, m)]
            what = f"camera, {fov[0]:.3f} -> {fov[1]:.3f} deg"
        at = " ".join(f"{x:.4f}" for x in n["translation"])
        print(f"  {name:20} at {at:26} {what}")
    wrong, most, count = compare(old, new)
    for line in wrong:
        print("  DIFFERS", line)
    total = [sum(sum(n["triangles"].values()) for n in x["nodes"].values()) for x in (old, new)]
    print(
        f"  {len(old['nodes'])} -> {len(new['nodes'])} nodes, "
        f"{len(old['materials'])} -> {len(new['materials'])} materials, "
        f"{total[0]} -> {total[1]} triangles; largest differences: "
        + ", ".join(f"{k} {v:.2g}" for k, v in most.items())
    )
    print(
        f"  {count['normals']} normals compared, {count['over']} of them over {NORMAL:g} deg; "
        f"{count['thin']} triangles too thin for a direction; "
        f"{count['coloured']} triangles with corner colours"
    )
    print("  SAME" if not wrong else f"  {len(wrong)} DIFFERENCES")
    sys.exit(1 if wrong else 0)


main()
