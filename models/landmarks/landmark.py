# Helpers for the landmarks (models/landmarks/): walls, roofs, battlements, solid shapes, the file.
# Read by a landmark's build/001-build.py (exec) after models/shared/helpers.py.
# Axes in Blender: +X east, +Y north (grid north), +Z up, metres; a part's zero is the ground at its place.
#
# A face is written with a point behind it, so it always looks away from that point: open shapes
# (a wall without its underside, a window's plate) keep their faces the right way round.


def colour(name, rgb):
    """A plain, rough, non-metallic surface of an sRGB colour (0..255)."""
    lin = tuple(c / 255 / 12.92 if c <= 10 else ((c / 255 + .055) / 1.055) ** 2.4 for c in rgb)
    NEW_MATS[name] = (lin, 0.0, 1.0)
    return name


class Frame:
    """A block's own directions: u along it, v to the left of u, turned `deg` anticlockwise from east."""

    def __init__(s, x=0., y=0., deg=0.):
        a = math.radians(deg)
        s.x, s.y, s.c, s.s = x, y, math.cos(a), math.sin(a)

    def __call__(s, u, v, z=0.):
        return V((s.x + u * s.c - v * s.s, s.y + u * s.s + v * s.c, z))


class Shape:
    def __init__(s): s.faces = []

    def face(s, pts, m, behind):
        pts = [V(p) for p in pts]
        pts = [p for i, p in enumerate(pts) if (p - pts[i - 1]).length > 1e-6]     # (no corner twice)
        if len(pts) < 3: return
        mid = sum(pts, V((0, 0, 0))) / len(pts)
        s.faces.append((pts if newell(pts).dot(mid - V(behind)) > 0 else pts[::-1], m))

    def walls(s, ring, z0, z1, m, ring_top=None):
        """The upright (or leaning, with `ring_top`) sides of a convex ring of (x, y)."""
        top = ring_top or ring
        mid = sum((V((p[0], p[1], 0)) for p in ring), V((0, 0, 0))) / len(ring) + V((0, 0, (z0 + z1) / 2))
        for i in range(len(ring)):
            j = (i + 1) % len(ring)
            s.face([(*ring[i][:2], z0), (*ring[j][:2], z0), (*top[j][:2], z1), (*top[i][:2], z1)], m, mid)

    def cap(s, ring, z, m, up=True):
        s.face([(*p[:2], z) for p in ring], m, V((ring[0][0], ring[0][1], z - 1 if up else z + 1)))

    def block(s, f, u0, u1, v0, v1, z0, z1, m, top=None, under=False):
        """An upright box in frame `f`; its underside only when asked."""
        r = plan(f, u0, u1, v0, v1)
        s.walls(r, z0, z1, m)
        s.cap(r, z1, top or m)
        if under: s.cap(r, z0, m, up=False)

    def plate(s, f, side, at, along, w, z0, z1, m, arch=0, proud=.03, lean=None):
        """A flat opening on a wall: `side` 'u' or 'v' is the direction the wall faces, `at` the wall's
        place on it (its sign says which way out), `along` the opening's middle on the other. On a wall that
        leans out below, `lean` is how much a metre and the height where it stands at `at`."""
        rate, level = lean or (0, 0)
        d = lambda z: at + math.copysign(proud + rate * (level - z), at)
        p = (lambda a, z: f(d(z), a, z)) if side == "u" else (lambda a, z: f(a, d(z), z))
        pts = [p(along - w / 2, z0), p(along + w / 2, z0), p(along + w / 2, z1), p(along - w / 2, z1)]
        for k in range(1, arch):
            t = math.pi * k / arch
            pts.insert(2 + k, p(along + w / 2 * math.cos(t), z1 + w / 2 * math.sin(t)))
        s.face(pts, m, p(along, (z0 + z1) / 2) - (f(1, 0) - f(0, 0) if side == "u" else f(0, 1) - f(0, 0)) * math.copysign(1, at))

    def gable(s, f, u0, u1, v0, v1, eave, ridge, m, wall, over=.3, thick=.15):
        """A tiled roof with its ridge along u, over the walls by `over`; the gables in the wall's colour."""
        vm = (v0 + v1) / 2
        k = (ridge - eave) / (vm - v0)
        a, b, lo, hi, e = u0 - over, u1 + over, v0 - over, v1 + over, eave - k * over
        inside = f((u0 + u1) / 2, vm, eave - 2)
        for v in (lo, hi):
            s.face([f(a, v, e), f(b, v, e), f(b, vm, ridge), f(a, vm, ridge)], m, inside)
            s.face([f(a, v, e), f(b, v, e), f(b, v, e - thick), f(a, v, e - thick)], m, inside)
        for u in (a, b):
            s.face([f(u, lo, e), f(u, vm, ridge), f(u, vm, ridge - thick), f(u, lo, e - thick)], m, inside)
            s.face([f(u, hi, e), f(u, vm, ridge), f(u, vm, ridge - thick), f(u, hi, e - thick)], m, inside)
        for u in (u0, u1):
            s.face([f(u, v0, eave - thick), f(u, v1, eave - thick), f(u, vm, ridge - thick)], wall, inside)

    def hip(s, f, hu, hv, eave, ridge, m, over=.3, thick=.15):
        """A tiled roof sloping on all four sides, all at one pitch, over half sizes `hu` (the longer), `hv`."""
        a, b = hu + over, hv + over
        e = eave - (ridge - eave) / hv * over
        inside, r = f(0, 0, eave - 2), hu - hv
        ends = [f(-r, 0, ridge), f(r, 0, ridge)]
        for v in (-b, b): s.face([f(-a, v, e), f(a, v, e), ends[1], ends[0]], m, inside)
        for u, top in ((-a, ends[0]), (a, ends[1])): s.face([f(u, -b, e), f(u, b, e), top], m, inside)
        s.walls(plan(f, -a, a, -b, b), e - thick, e, m)

    def lean(s, f, u0, u1, v0, v1, z_v0, z_v1, m, wall, over=.3, thick=.15):
        """A one-way roof, `z_v0` high along v0 and `z_v1` along v1, with the walls' tops under it."""
        k = (z_v1 - z_v0) / (v1 - v0)
        z = lambda v: z_v0 + k * (v - v0)
        a, b, lo, hi = u0 - over, u1 + over, v0 - over, v1 + over
        inside = f((u0 + u1) / 2, (v0 + v1) / 2, min(z_v0, z_v1) - 2)
        s.face([f(a, lo, z(lo)), f(b, lo, z(lo)), f(b, hi, z(hi)), f(a, hi, z(hi))], m, inside)
        for p, q in (((a, lo), (b, lo)), ((b, lo), (b, hi)), ((b, hi), (a, hi)), ((a, hi), (a, lo))):
            s.face([f(*p, z(p[1])), f(*q, z(q[1])), f(*q, z(q[1]) - thick), f(*p, z(p[1]) - thick)], m, inside)
        low = min(z_v0, z_v1) - thick
        for u in (u0, u1):
            s.face([f(u, v0, low), f(u, v1, low), f(u, v1, z_v1 - thick), f(u, v0, z_v0 - thick)], wall, inside)
        v, t = (v0, z_v0) if z_v0 > z_v1 else (v1, z_v1)
        s.face([f(u0, v, low), f(u1, v, low), f(u1, v, t - thick), f(u0, v, t - thick)], wall, inside)

    def battlements(s, f, hu, hv, z0, z1, m, nu, nv, wide, thick):
        """Merlons round a rectangle of half sizes `hu`, `hv`: a square one on each corner, and as
        many as make `nu` along u and `nv` along v, evenly."""
        for su in (-1, 1):
            for sv in (-1, 1):
                a, b = sorted((su * hu, su * (hu - wide))); c, d = sorted((sv * hv, sv * (hv - wide)))
                s.block(f, a, b, c, d, z0, z1, m)
        for sign in (-1, 1):
            for n, along, across, turned in ((nu, hu, hv, False), (nv, hv, hu, True)):
                a, b = sorted((sign * across, sign * (across - thick)))
                for k in range(1, n - 1):
                    c = -along + wide / 2 + (2 * along - wide) * k / (n - 1)
                    if turned: s.block(f, a, b, c - wide / 2, c + wide / 2, z0, z1, m)
                    else: s.block(f, c - wide / 2, c + wide / 2, a, b, z0, z1, m)


    def rim(s, f, u0, u1, v0, v1, thick, base, m, u=(), v=()):
        """A broken wall top round a rectangle: `u` gives the tops along the sides v0 and v1, from u0 to
        u1, `v` those along u0 and u1, from v0 to v1; evenly long pieces, None for a gap."""
        for tops, w in zip(u, (v0, v1 - thick)):
            d = (u1 - u0) / len(tops)
            for i, z in enumerate(tops):
                if z: s.block(f, u0 + i * d, u0 + (i + 1) * d, w, w + thick, base, z, m)
        for tops, w in zip(v, (u0, u1 - thick)):
            d = (v1 - v0 - 2 * thick) / max(1, len(tops))
            for i, z in enumerate(tops):
                if z: s.block(f, w, w + thick, v0 + thick + i * d, v0 + thick + (i + 1) * d, base, z, m)


def plan(f, u0, u1, v0, v1):
    return [tuple(f(u, v)[:2]) for u, v in ((u0, v0), (u1, v0), (u1, v1), (u0, v1))]


def square(f, h): return plan(f, -h, h, -h, h)


def node(name, shape, root, at=(0, 0, 0)):
    """A part as a child of the root: flat faces, three corners each. `at` is where the part stands in
    the file, for looking at the whole; its shape is written about its own zero."""
    me = bpy.data.meshes.new(name); bm = bmesh.new(); names = []
    for pts, m in shape.faces:
        if m not in names: names.append(m)
        f = bm.faces.new([bm.verts.new(p) for p in pts]); f.material_index = names.index(m)
    bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")
    bm.to_mesh(me); bm.free()
    for n in names: me.materials.append(mat(n))
    o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); o.parent = root; o.location = at
    return o


def solids(part, prisms, root, at):
    """What a car hits: upright prisms (a ring seen from above, a foot, a top), never drawn:
    `solid_<part>_1`, `solid_<part>_2` and so on, or `solid_<part>` for a part with one."""
    for i, (ring, foot, top) in enumerate(prisms, 1):
        s = Shape(); s.walls(ring, foot, top, SOLID); s.cap(ring, top, SOLID); s.cap(ring, foot, SOLID, up=False)
        node(f"solid_{part}" + (f"_{i}" if len(prisms) > 1 else ""), s, root, at)


SOLID = colour("solid", (255, 0, 255))


def write(key, parts):
    """parts: name -> (near Shape, lighter Shape, prisms, its place in the file). Prints the counts, writes OUT/<key>.glb."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    root = bpy.data.objects.new(key, None); bpy.context.scene.collection.objects.link(root)
    for name, (near, lighter, prisms, at) in parts.items():
        a, b = node(name, near, root, at), node("lighter_" + name, lighter, root, at)
        a["m7_lighter"] = b.name
        solids(name, prisms, root, at)
        print(f"{key}: {name}: {tris_of(a)} triangles near, {tris_of(b)} far, {len(prisms)} solid shapes")
    bpy.ops.export_scene.gltf(filepath=os.path.join(OUT, key + ".glb"), export_format="GLB", export_extras=True)
