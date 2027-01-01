"""La Piera: the GLB the game reads, from the one model. Changes no file but OUT.

    blender -b --python-exit-code 1 target/models/piera/roof.blend --python models/cars/piera/build/005-game-export.py -- OUT.glb [part ...]

The game does not know the variant parts (`m7_variant`). This leaves the car one of them:

  body         body + the named ones of nose_bar, nose_guard, slot_band, roof_steel, roof_rack (without names: nose_bar and
               slot_band, the red car as it was)
  cabin        cabin + roof_open_lining, the lining with the opening in it, so the cloth shows from the seat; under a steel
               roof roof_headlining, the whole one

and leaves out the others and `roof_folded`, the folds of the poster. The parts of the cloth roof (step 007) go as they are.

What nobody sees of her parked goes into a node of its own, `body_2`, which the parked car does not draw (`m7_driven_only`): the
room behind her dark windows and what lies behind other parts. Driven she has it as before. Seen is a triangle of which more than SPECK shows, squared to the eye, in any of 1,200 views from 2.3 to 12 m and
from 0.3 m over the ground up, past her own parts, with the windows closed, or more than SPECK_BELOW in any of 600 from under
her: pushed over a ledge she leans with the ground. The distances and heights are assumptions: nearer, one drives past with the
eye at about 1.1 m, which the views from 2.3 m cover. The joints of her doors and lids (JOINT) stay whole: in a line the gap of one
triangle shows, small as it is.
"""
import math
import random
import sys

import bpy
from mathutils import Vector
from mathutils.bvhtree import BVHTree

SPECK = 20e-6  # m2: a square of 4.5 mm, about one point of the screen at 2.3 m (estimate)
SPECK_BELOW = 1000e-6  # m2, from under her: a square of 32 mm (by eye: one sees her so only when she hangs over a ledge)
JOINT = "paint_055"  # the joints' colour

args = sys.argv[sys.argv.index("--") + 1 :]
out, wear = args[0], set(args[1:] or ["nose_bar", "slot_band"])
obj = bpy.data.objects
for col in bpy.data.collections:
    col.hide_viewport = False
for o in obj:
    o.hide_viewport = False
    o.hide_set(False)


def join(target, parts):
    bpy.ops.object.select_all(action="DESELECT")
    for p in parts:
        p.select_set(True)
    target.select_set(True)
    bpy.context.view_layer.objects.active = target
    bpy.ops.object.join()


lining, other = ("roof_headlining", "roof_open_lining") if "roof_steel" in wear else ("roof_open_lining", "roof_headlining")
for name in {"nose_bar", "nose_guard", "slot_band", "roof_steel", "roof_rack", "roof_folded", other} - wear:
    bpy.data.objects.remove(obj[name])
join(obj["body"], [obj[n] for n in sorted(wear)])
join(obj["cabin"], [obj[lining]])


def solid(o):
    o.data.calc_loop_triangles()
    return [o.matrix_world @ v.co for v in o.data.vertices], [(tuple(t.vertices), t.polygon_index) for t in o.data.loop_triangles]


def faces_seen(name, among):
    """The faces of `name` that show on the car parked, which has the parts `among`."""
    points, tris = [], []
    for n in among:
        v, t = solid(obj[n])
        k = len(points)
        points += v
        tris += [tuple(i + k for i in c) for c, _ in t]
        if n == "glass":
            # (The game closes the gap of some millimetres round a pane: here every pane goes 15 mm on into the wall, an assumption. A pane is a
            # slab 4 mm thick: of its faces the two large ones count.)
            place = {}
            for c, _ in t:
                turned = (v[c[1]] - v[c[0]]).cross(v[c[2]] - v[c[0]]).dot(v[c[0]] - Vector((0, 0.1, 1))) < 0
                if turned or min((v[c[i]] - v[c[i - 1]]).length for i in range(3)) < 0.006:
                    continue
                for i in range(3):
                    ends = tuple(tuple(round(x, 4) for x in v[c[(i + j) % 3]]) for j in (0, 1))
                    place.setdefault(tuple(sorted(ends)), []).append((v[c[i]], v[c[(i + 1) % 3]], v[c[(i + 2) % 3]]))
            for sides in place.values():
                if len(sides) == 1:
                    a, b, c = sides[0]
                    along = (b - a).normalized()
                    on = (a - c) - along * (a - c).dot(along)
                    on = on.normalized() * 0.015
                    k = len(points)
                    points += [a - along * 0.015, b + along * 0.015, b + along * 0.015 + on, a - along * 0.015 + on]
                    tris += [(k, k + 1, k + 2), (k, k + 2, k + 3)]
    tree = BVHTree.FromPolygons(points, tris)
    random.seed(7)
    eyes = []
    for i in range(1200):
        a, r = random.uniform(0, 2 * math.pi), (2.3, 3.5, 6, 12)[i % 4]
        z = (random.uniform(0.3, 1.2), random.uniform(1.2, 3), random.uniform(1, 0.9 * r + 1))[i % 3]
        eyes.append((Vector((r * math.cos(a), 1.15 * r * math.sin(a), z)), SPECK))
    # (And from under her.)
    for i in range(600):
        a, r, up = random.uniform(0, 2 * math.pi), (2.3, 4)[i % 2], random.uniform(-1, 0.1)
        flat = r * math.sqrt(1 - up * up)
        eyes.append((Vector((flat * math.cos(a), flat * math.sin(a), 0.5 + r * up)), SPECK_BELOW))
    grid = [(i / 5, j / 5, (5 - i - j) / 5) for i in range(6) for j in range(6 - i)]
    v, t = solid(obj[name])
    out = set()
    for (a, b, c), face in t:
        a, b, c = v[a], v[b], v[c]
        n = (b - a).cross(c - a)
        area = n.length / 2
        if face in out or area < 1e-10:
            continue
        n.normalize()
        mid = (a + b + c) / 3
        spots = [mid + (a * i + b * j + c * k - mid) * 0.97 for i, j, k in grid]
        for e, speck in eyes:
            lean = (e - mid).normalized().dot(n)
            if lean * area <= speck:
                continue
            free = 0
            for p in spots:
                d = e - p
                far = d.length
                d /= far
                free += d.dot(n) > 0.01 and tree.ray_cast(p + n * 4e-4 + d * 1e-4, d, far)[0] is None
            if free / len(spots) * lean * area > speck:
                out.add(face)
                break
    return out


def split(name, seen, other):
    """The faces of `name` that are neither in `seen` nor of a joint, as the node `other`. Corners and normals stay as they are."""
    o = obj[name]
    joint = o.data.materials.find(JOINT)
    assert joint >= 0, JOINT
    seen = seen | {f.index for f in o.data.polygons if f.material_index == joint}
    new = o.copy()
    new.data = o.data.copy()
    new.name = new.data.name = other
    o.users_collection[0].objects.link(new)
    new.parent = o.parent
    new.matrix_parent_inverse = o.matrix_parent_inverse
    for key in list(new.keys()):
        del new[key]
    import bmesh

    for part, keep in ((o, True), (new, False)):
        me = part.data
        gone = {f.index for f in me.polygons if (f.index in seen) != keep}
        normals = [tuple(me.corner_normals[i].vector) for f in me.polygons if f.index not in gone for i in f.loop_indices]
        bm = bmesh.new()
        bm.from_mesh(me)
        bm.faces.ensure_lookup_table()
        bmesh.ops.delete(bm, geom=[bm.faces[i] for i in gone], context="FACES")
        bm.to_mesh(me)
        bm.free()
        me.normals_split_custom_set(normals)
    new["m7_driven_only"] = True
    count = [sum(len(f.vertices) - 2 for f in p.data.polygons) for p in (o, new)]
    print("OUT %s: %d triangles; %d that a parked car does not show in %s" % (name, count[0], count[1], other))
    assert count[1], name


parked = ["body", "glass", "roof_fabric", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr", "mirror_l", "plate_rear"]
bpy.context.view_layer.update()
split("body", faces_seen("body", parked), "body_2")
for o in obj:
    if "m7_variant" in o:
        del o["m7_variant"]
# (Whole shape keys: the game reads no sparse ones.)
bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_cameras=True, export_extras=True, export_morph=True,
                          export_morph_normal=True, export_try_sparse_sk=False)
