# What the trees have in common (a round crown, a trunk, a bush, a leaf, the export): read by a tree's 001-build.py (exec) after
# models/shared/helpers.py. It lies here and not in models/shared/, so that it is a source of these trees alone.
#
# Shapes are worked out in the game's axes (x, y up, z), 1 m tall with the foot at the origin, as road_view.rs has them
# (`blob`, `cylinder`, `dome`), and go into Blender's as (-z, -x, y): the export and the game's reader (`glb::axes`)
# give the same x, y and z back. Triangles are written one by one, so that nothing here is left to Blender's choice.


def linear(c):
    return c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4


def matte(rgb):
    """A colour of road_view::tree (sRGB) as the file takes it: linear, not metallic, fully rough (a plain surface: a choice)."""
    return tuple(map(linear, rgb)), 0.0, 1.0


TRUNK = "trunk"                              # the game shades every material of a tree from tree to tree but this one
NEW_MATS[TRUNK] = matte((.40, .30, .20))


def blender(p):
    x, y, z = p
    return (-z, -x, y)


def crown(part, at, r, flat, sides, steps, material):
    """A ball of radius r about the height `at`, flattened: `steps` equal angles from pole to pole, every other ring turned half a side."""
    verts, rings = [], []
    for i in range(steps + 1):
        phi = math.pi * i / steps
        ring = []
        for k in range(1 if i in (0, steps) else sides):
            a = (k + .5 * (i % 2)) / sides * 2 * math.pi
            wide = 0.0 if i in (0, steps) else math.sin(phi)
            ring.append(len(verts))
            verts.append(blender((wide * math.cos(a) * r, at + math.cos(phi) * r * flat, wide * math.sin(a) * r)))
        rings.append(ring)
    faces = []
    for i in range(steps):
        for k in range(sides):
            j = (k + 1) % sides
            if i == 0: faces.append([rings[0][0], rings[1][j], rings[1][k]])
            elif i == steps - 1: faces.append([rings[i][k], rings[i][j], rings[steps][0]])
            else:
                a, b, c, d = rings[i][k], rings[i][j], rings[i + 1][j], rings[i + 1][k]
                faces += [[a, b, c], [a, c, d]]
    return part.add(verts, faces, material)


def trunk(part, top, r, sides):
    """An upright prism from the foot to `top`, without its two ends: one is under the ground, the other inside the crown."""
    turns = [2 * math.pi * k / sides for k in range(sides)]
    verts = [blender((-math.sin(t) * r, y, -math.cos(t) * r)) for y in (0.0, top) for t in turns]
    faces = []
    for k in range(sides):
        j = (k + 1) % sides
        faces += [[k, j, sides + j], [k, sides + j, sides + k]]
    return part.add(verts, faces, TRUNK)


def bush(part, r, h, foot, sides, material, lighter=False):
    """A clump on the ground: a ring of radius r at `foot` under it, one of 0.78 r at 0.55 h turned half a side, a point at h.
    The lighter one goes from the foot straight to the point."""
    def ring(y, wide, off):
        turns = [2 * math.pi * (k + off) / sides for k in range(sides)]
        return [blender((wide * math.cos(t), y, wide * math.sin(t))) for t in turns]
    verts = ring(-foot, r, 0.0) + ([] if lighter else ring(.55 * h, .78 * r, .5)) + [blender((0.0, h, 0.0))]
    top, faces = len(verts) - 1, []
    for k in range(sides):
        j = (k + 1) % sides
        if lighter: faces.append([j, k, top]); continue
        faces += [[sides + k, j, k], [sides + k, sides + j, j], [sides + j, sides + k, top]]
    return part.add(verts, faces, material)


def leaf(part, corners, triangles, material):
    """A flat piece seen from both sides, since the game draws a face from its front alone: `triangles` of `corners` (the game's
    axes, anticlockwise seen from the upper side), and the same the other way round on corners of their own."""
    part.leaves = True
    for ways in ([list(t) for t in triangles], [list(t[::-1]) for t in triangles]):
        part.add([blender(c) for c in corners], ways, material)
    return part


def as_written(name, part):
    """`to_obj` for a part with leaves, face by face as it stands: that step makes one corner of two in one place and turns the
    faces to look one way, so of a leaf's two sides one would be lost and the other could look either way."""
    names = list(dict.fromkeys(m for _, m in part.f))
    me = bpy.data.meshes.new(name)
    me.from_pydata([tuple(p) for p in part.v], [], [f for f, _ in part.f])
    for n in names: me.materials.append(mat(n))
    for p, (_, m) in zip(me.polygons, part.f): p.material_index = names.index(m)
    o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); return o


def export(key, near, lighter, want, tones=()):
    """OUT/<key>.glb: the root by the key, the two shapes at its origin; `want` is how many triangles each must have.
    `tones`: the colours (sRGB) the foliage has from tree to tree, its material's own first, if it has more than one."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    root = bpy.data.objects.new(key, None)
    bpy.context.scene.collection.objects.link(root)
    for name, part, tris in (("near", near, want[0]), ("lighter", lighter, want[1])):
        node = (as_written if hasattr(part, "leaves") else to_obj)(name, part)
        node.parent = root
        if tris_of(node) != tris: raise RuntimeError(f"{key}, {name}: {tris_of(node)} triangles, expected {tris}")
        if name == "near":
            node["m7_lighter"] = "lighter"
            if tones: node["m7_tones"] = [linear(c) for rgb in tones for c in rgb]
    bpy.ops.export_scene.gltf(filepath=str(Path(OUT) / f"{key}.glb"), export_format="GLB", export_extras=True)
