# La Scheggia, the roadster, modelled from nothing in Blender, to the modelling rules (models/STYLE.md).
# Run:  blender -b --python-exit-code 1 --python models/cars/scheggia/build/001-build.py -- models/cars/scheggia/start.glb target/models/scheggia
# Writes <out folder>/scheggia.blend and scheggia.glb.
#
# Axes: nose to -Y, Z up, metres, +X the car's left. Origin on the ground, mid-wheelbase.
# The driver sits on the right (-X), as the game's eye does.
#
# Where the figures come from:
#   dimension drawing (read off, not traced): length 3.100, width 1.575,
#     front overhang 0.450, rear overhang 0.425, wheelbase 2.225, front track 1.336,
#     scuttle top 0.745 (the drawing's "745": ASSUMED to be the scuttle, the highest fixed panel).
#   physics (assets/cars/scheggia/car.ron): wheelbase, tracks, frame nodes the skin covers
#     (scuttle hoop 0.711, cockpit rails 0.571, rear tops 0.611, nose 0.411, roll hoop 1.061 above ground),
#     tyre 185/55 R13, radius 0.2725 as drawn, widths 0.19 front and 0.215 rear.
#   the code-built model (sections every 10 cm): widths of the tub (0.286 at the front axle to 0.52 at the
#     cockpit), underside (0.115), cockpit side line (0.595 rising to 0.645), roll hoop (feet and height),
#     head lamp places.
#   estimates, flagged: screen height (top rail 1.075, above the driver's eye at 0.981), seat, dash and
#     wheel places, rear wing radii (tyre + 5 cm of travel).
# Wheel, wing and camera nodes are taken from the starting file where they stand; only their meshes are new.
import bpy, bmesh, sys, math, os
from mathutils import Vector as V, Matrix

argv = sys.argv[sys.argv.index("--") + 1:]
SRC, OUT = argv[0], argv[1]
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "start.py")).read())
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "game.py")).read())

# ---------------------------------------------------------------- materials
ROLES = {"tyre": (.07, .07, .08), "dark": (.10, .10, .11), "chrome": (.88, .89, .92), "lamp": (1, .98, .85),
         "amber": (1, .62, .12), "red": (.80, .08, .06), "plate": (.90, .90, .86), "white": (.94, .93, .89)}
def lin(c): return c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4
def mat(name):
    m = bpy.data.materials.get(name)
    if m: return m
    base, rough = name, .45
    if "_r" in name and name.rsplit("_r", 1)[1].isdigit(): base, rough = name.rsplit("_r", 1)[0], int(name.rsplit("_r", 1)[1]) / 100
    if base in ROLES: col = ROLES[base]
    else: col = tuple(int(base[2 + 2 * i:4 + 2 * i], 16) / 255 for i in range(3))
    m = bpy.data.materials.new(name); m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*[lin(c) for c in col], 1); b.inputs["Metallic"].default_value = 0; b.inputs["Roughness"].default_value = rough
    m.use_backface_culling = True
    return m
PAINT, ACCENT, TRIM, LINING, SEAT, BLACK = "paint", "c_FFCC0D", "dark", "c_141416", "c_29292B", "c_0A0A0D"

# ---------------------------------------------------------------- solids
class Part:
    def __init__(s): s.v = []; s.f = []
    def add(s, verts, faces, m):
        o = len(s.v); s.v += [V(p) for p in verts]
        for f in faces:
            idx, fm = (f if isinstance(f, tuple) else (f, m))
            s.f.append(([o + i for i in idx], fm))
        return s
    def prism(s, outline, n, d0, d1, m, m_top=None):
        n = V(n).normalized(); k = len(outline)
        verts = [V(p) + n * d1 for p in outline] + [V(p) + n * d0 for p in outline]
        faces = [(list(range(k)), m_top or m), list(range(2 * k - 1, k - 1, -1))]
        faces += [[i, (i + 1) % k, k + (i + 1) % k, k + i] for i in range(k)]
        return s.add(verts, faces, m)
    def slab(s, c, n, u, w, h, proud, sink, m, m_top=None):
        c = V(c); n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized(); v = n.cross(u)
        return s.prism([c - u * w / 2 - v * h / 2, c + u * w / 2 - v * h / 2, c + u * w / 2 + v * h / 2, c - u * w / 2 + v * h / 2], n, -sink, proud, m, m_top)
    def box(s, lo, hi, m):
        return s.prism([(lo[0], lo[1], lo[2]), (hi[0], lo[1], lo[2]), (hi[0], hi[1], lo[2]), (lo[0], hi[1], lo[2])], (0, 0, 1), 0, hi[2] - lo[2], m)
    def disc(s, c, n, u, r, sides, proud, sink, m, m_top=None):
        c = V(c); n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized(); v = n.cross(u)
        return s.prism([c + (u * math.cos(a) + v * math.sin(a)) * r for a in [2 * math.pi * (i + .5) / sides for i in range(sides)]], n, -sink, proud, m, m_top)
    def prism_x(s, prof, x0, x1, m):
        return s.prism([(x0, y, z) for y, z in prof], (1, 0, 0), 0, x1 - x0, m)
    def bar(s, a, b, size, m, up=(0, 0, 1)):
        """A square bar from a to b."""
        a, b = V(a), V(b); n = (b - a).normalized(); u = V(up)
        if abs(u.dot(n)) > .95: u = V((1, 0, 0))
        u = (u - n * u.dot(n)).normalized(); v = n.cross(u); h = size / 2
        return s.prism([a - u * h - v * h, a + u * h - v * h, a + u * h + v * h, a - u * h + v * h], n, 0, (b - a).length, m)
    def loft(s, rings, m):
        k = len(rings[0]); verts = [p for r in rings for p in r]; faces = [list(range(k)), list(range(len(verts) - k, len(verts)))]
        for i in range(len(rings) - 1):
            for j in range(k):
                faces.append([i * k + j, i * k + (j + 1) % k, (i + 1) * k + (j + 1) % k, (i + 1) * k + j])
        return s.add(verts, faces, m)
    def tube(s, path, r, plane, m):
        """A six-sided tube along a path of points in the plane with normal `plane`, mitred at its bends."""
        path = [V(p) for p in path]; u = V(plane).normalized(); rings = []
        for i, c in enumerate(path):
            a = (c - path[i - 1]).normalized() if i else (path[1] - c).normalized()
            b = (path[i + 1] - c).normalized() if i + 1 < len(path) else a
            t = (a + b).normalized(); v = t.cross(u).normalized() / t.dot(a)
            rings.append([c + (u * math.cos(k * math.pi / 3) + v * math.sin(k * math.pi / 3)) * r for k in range(6)])
        return s.loft(rings, m)
    def round_lamp(s, c, n, u, r, m, m_ring="chrome", sides=12):
        """A round lamp (or cap): a chrome ring and a domed lens, 22.5 mm proud, sunk 12 mm; its back is left open."""
        c = V(c); n = V(n).normalized(); u = V(u).normalized(); v = n.cross(u); vs = []
        for rr, d in ((r, -.012), (r, .010), (r * .80, .015)):
            for i in range(sides):
                a = 2 * math.pi * (i + .5) / sides; vs.append(c + (u * math.cos(a) + v * math.sin(a)) * rr + n * d)
        vs.append(c + n * .0225); fs = []
        for i in range(sides):
            j = (i + 1) % sides
            fs += [([k * sides + i, k * sides + j, (k + 1) * sides + j, (k + 1) * sides + i], m_ring) for k in (0, 1)]
            fs.append(([2 * sides + i, 2 * sides + j, 3 * sides], m))
        return s.add(vs, fs, m)
    def arc(s, cy, cz, ri, ro, x0, x1, t0, t1, n, m):
        """A curved strip, closed: around the axis through (cy, cz) along X, from angle t0 to t1
        (degrees, 0 pointing forward, 90 up), radii ri to ro, from x0 to x1."""
        vs = []
        for k in range(n + 1):
            t = math.radians(t0 + (t1 - t0) * k / n)
            for r in (ri, ro):
                for x in (x0, x1): vs.append((x, cy - r * math.cos(t), cz + r * math.sin(t)))
        fs = [[0, 1, 3, 2], [4 * n + 2, 4 * n + 3, 4 * n + 1, 4 * n]]
        for k in range(n):
            a, b = 4 * k, 4 * k + 4
            fs += [[a + 2, a + 3, b + 3, b + 2], [a + 1, a, b, b + 1], [a, a + 2, b + 2, b], [a + 3, a + 1, b + 1, b + 3]]
        return s.add(vs, fs, m)

def fill_mesh(me, part, tri=False):
    names = []
    for _, m in part.f:
        if m not in names: names.append(m)
    bm = bmesh.new(); vs = [bm.verts.new(p) for p in part.v]
    for idx, m in part.f:
        try: f = bm.faces.new([vs[i] for i in idx])
        except ValueError: continue
        f.material_index = names.index(m)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-6)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    if tri: bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")
    bm.to_mesh(me); bm.free()
    for n in names: me.materials.append(mat(n))

def to_obj(name, part, tri=False):
    me = bpy.data.meshes.new(name); fill_mesh(me, part, tri)
    o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); return o

def boolean(target, part, op="DIFFERENCE"):
    cut = to_obj("cutter", part, True)
    m = target.modifiers.new("b", "BOOLEAN"); m.operation = op; m.object = cut; m.solver = "EXACT"; m.material_mode = "TRANSFER"
    dg = bpy.context.evaluated_depsgraph_get(); dg.update()
    me = bpy.data.meshes.new_from_object(target.evaluated_get(dg))
    target.modifiers.clear(); old = target.data; target.data = me; bpy.data.meshes.remove(old)
    cm = cut.data; bpy.data.objects.remove(cut); bpy.data.meshes.remove(cm)

def mx(p): return V((-p.x, p.y, p.z))

def finish(obj, extra=None, angle=30, mirror=False, flat_towards=None):
    """Make the two sides exact mirrors, add the proud parts, triangles, smooth within a panel and
    hard at a fold. flat_towards: open flat faces (marks on a dial) are turned to face that way."""
    me = obj.data; bm = bmesh.new(); bm.from_mesh(me)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    if mirror:
        bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(0, 0, 0), plane_no=(1, 0, 0), clear_inner=True)
        bmesh.ops.mirror(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], axis="X", merge_dist=1e-4)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-4)
    bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(.3), verts=bm.verts, edges=bm.edges, delimit={"MATERIAL"})
    if extra is not None:
        tmp = bpy.data.meshes.new("tmp"); fill_mesh(tmp, extra)
        names = [m.name for m in me.materials]; remap = []
        for m in tmp.materials:
            if m.name not in names: me.materials.append(m); names.append(m.name)
            remap.append(names.index(m.name))
        old = set(bm.faces); bm.from_mesh(tmp)
        for f in bm.faces:
            if f not in old: f.material_index = remap[f.material_index]
        bpy.data.meshes.remove(tmp)
    if flat_towards is not None:
        d = V(flat_towards)
        bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if all(e.is_boundary for e in f.edges) and f.normal.dot(d) < 0])
    bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")
    for f in bm.faces: f.smooth = True
    for e in bm.edges:
        fs = e.link_faces
        e.smooth = len(fs) == 2 and e.calc_face_angle(0) < math.radians(angle)
    bm.to_mesh(me); bm.free()
    for a in list(me.attributes):
        if a.name == "custom_normal": me.attributes.remove(a)
    m = obj.modifiers.new("wn", "WEIGHTED_NORMAL"); m.keep_sharp = True; m.mode = "FACE_AREA"; m.weight = 50
    dg = bpy.context.evaluated_depsgraph_get(); dg.update()
    new = bpy.data.meshes.new_from_object(obj.evaluated_get(dg)); obj.modifiers.clear()
    return new

# ---------------------------------------------------------------- the tub
YN, YT = -1.5625, 1.515                      # nose rim; rear panel (the lamps stand 2.25 cm proud: 1.5375)
C30, S30, C60, S60 = math.cos(math.radians(30)), math.sin(math.radians(30)), math.cos(math.radians(60)), math.sin(math.radians(60))
STRIPE = .10                                 # the stripe's half width on the bonnet (narrower on the nose cone)
# y, half width, underside, side line (where the top begins), top at the middle
RINGS = [(YN,    .170, .240, .360, .440),    # nose rim
         (-1.44, .245, .140, .410, .500),    # nose cone's fullest
         (-1.20, .285, .120, .450, .545),    # nose cone meets bonnet
         (-0.30, .505, .115, .595, .745),    # scuttle
         (-0.27, .508, .115, .596, .745),    # scuttle's rear edge
         (-0.15, .512, .115, .600, .600),    # cockpit side
         (0.85,  .520, .115, .634, .634),
         (1.44,  .510, .195, .645, .645),    # rear deck's edge
         (YT,    .500, .215, .610, .610)]    # rear panel
def half(y, hw, zb, zs, zt, ch=.035):
    h = zt - zs; sx = min(STRIPE, .38 * hw)
    return [V((0, y, zb)), V((hw - ch, y, zb)), V((hw, y, zb + ch)), V((hw, y, zs)), V((hw * C30, y, zs + h * S30)), V((hw * C60, y, zs + h * S60)),
            V((sx, y, zs + h * math.sqrt(1 - (sx / hw) ** 2))), V((0, y, zt))]
def full(h): return h + [mx(q) for q in h[-2:0:-1]]
def lerp(a, b, t): return a + (b - a) * t
def ring_at(y):
    for a, b in zip(RINGS, RINGS[1:]):
        if a[0] <= y <= b[0]:
            t = (y - a[0]) / (b[0] - a[0]); return [lerp(p, q, t) for p, q in zip(a, b)]
def top_z(x, y):
    """The skin's height at x, y (the bonnet's and the scuttle's top)."""
    h = half(*ring_at(y)); x = abs(x)
    for a, b in zip(h[3:], h[4:]):
        if b.x <= x <= a.x: return lerp(a.z, b.z, (a.x - x) / (a.x - b.x)) if a.x > b.x else a.z
    return h[3].z

def hull():
    p = Part(); k = 14
    R = [full(half(*r)) for r in RINGS]
    for i in range(len(R) - 1):
        for j in range(k):
            nose = i < 2; stripe = i == 2 and j in (6, 7)
            p.add([R[i][j], R[i][(j + 1) % k], R[i + 1][(j + 1) % k], R[i + 1][j]], [[0, 1, 2, 3]], ACCENT if nose or stripe else PAINT)
    # the mouth: a dark funnel behind the rim, 3 cm deep
    c = V((0, YN, (RINGS[0][2] + RINGS[0][4]) / 2))
    inner = [c + (q - c) * .78 + V((0, .03, 0)) for q in R[0]]
    for j in range(k): p.add([R[0][(j + 1) % k], R[0][j], inner[j], inner[(j + 1) % k]], [[0, 1, 2, 3]], TRIM)
    p.add(inner, [list(range(k))], TRIM)
    p.add(R[-1], [list(range(k))], PAINT)
    return p

def well():
    """What is cut out of the tub: the footwell under the scuttle and the open cockpit behind it."""
    def rect(y, hw, z0, z1): return [V((-hw, y, z0)), V((hw, y, z0)), V((hw, y, z1)), V((-hw, y, z1))]
    return Part().loft([rect(-.80, .333, .16, .46), rect(-.27, .45, .16, .55), rect(-.27, .47, .15, .80), rect(.76, .47, .15, .80)], LINING)

def screen_y(z): return -.30 + (z - .745) * .11 / .30          # the screen's plane, leaning back 20 degrees

# The roll hoop: one bent tube on two leaning legs, its stays from the middle of the bends to the rear deck. Its height,
# its feet and the stays' feet stand where the first hoop of this script had them, up to 14 cm from the physics' frame nodes.
# ESTIMATES by look: the tube 44 mm across, its bends 12 cm in radius.
HOOP_Y, HOOP_R, BEND, STEPS = .80, .022, .12, 4
def hoop_path():
    """From the left foot to the right one, and the middle of the left bend."""
    foot, top = V((.43, HOOP_Y, .59)), V((.40, HOOP_Y, 1.075))
    a, b = (foot - top).normalized(), V((-1, 0, 0)); half_angle = a.angle(b) / 2
    c = top + (a + b).normalized() * BEND / math.sin(half_angle)
    p, q = top + a * BEND / math.tan(half_angle) - c, top + b * BEND / math.tan(half_angle) - c
    bend = [c + p.normalized().slerp(q.normalized(), k / STEPS) * BEND for k in range(STEPS + 1)]
    left = [foot] + bend
    return left + [mx(q) for q in left[::-1]], bend[STEPS // 2]

def details():
    d = Part(); hoop, hoop_bend = hoop_path()
    for s in (1, -1):
        # rear wings: a curved strip over the wheel, sunk 2 cm into the tub's side
        d.arc(1.1125, .273, .325, .355, s * .50, s * .7875, -8, 188, 8, PAINT)
        # head lamps on their stalks, turn lights under them
        d.disc((s * .40, -1.19, .64), (0, -1, 0), (1, 0, 0), .085, 8, .12, 0, "chrome", "lamp")
        d.bar((s * .40, -1.16, .60), (s * .22, -1.16, .46), .03, TRIM)
        d.box((s * .40 - .02, -1.275, .50), (s * .40 + .02, -1.235, .565), "amber")
        # louvres on the bonnet's shoulders
        for y in (-.92, -.80, -.68):
            h = half(*ring_at(y)); a, b = h[4], h[5]; a.x *= s; b.x *= s
            h2 = half(*ring_at(y + .05)); a2 = h2[4]; a2.x *= s
            n = (b - a).cross(a2 - a) * s
            d.slab((a + b) / 2, n, b - a, (b - a).length * .72, .04, .015, .012, TRIM)
        # the roll hoop's stays
        d.tube([(s * hoop_bend.x, hoop_bend.y, hoop_bend.z), (s * .37, 1.22, .62)], .019, (1, 0, 0), TRIM)
        # screen posts
        d.bar((s * .478, screen_y(.57), .57), (s * .455, screen_y(1.075), 1.075), .03, "chrome", up=(1, 0, 0))
        # rear lamps: two round ones a side, tail and brake outside, the turn light inside. ESTIMATE by look: 10 cm across
        # with the ring, 11.5 cm apart
        d.round_lamp((s * .415, YT, .50), (0, 1, 0), (1, 0, 0), .05, "red")
        d.round_lamp((s * .300, YT, .50), (0, 1, 0), (1, 0, 0), .05, "amber")
    d.tube(hoop, HOOP_R, (0, 1, 0), TRIM)
    d.bar((-.455, screen_y(1.06), 1.06), (.455, screen_y(1.06), 1.06), .03, "chrome", up=(0, .34, -.94))
    d.slab((0, YT, .40), (0, 1, 0), (1, 0, 0), .34, .11, .015, .012, "plate")
    d.slab((0, YT, .478), (0, 1, 0), (1, 0, 0), .10, .03, .0225, .012, TRIM)                # the plate's lamp
    d.round_lamp((.24, 1.33, top_z(.24, 1.33)), (0, 0, 1), (1, 0, 0), .05, "chrome")          # the filler cap, on the left of the deck
    # exhaust, on the left only: one pipe out of the bonnet's side into a silencer along the sill
    d.disc((.585, -.50, .27), (0, 1, 0), (1, 0, 0), .055, 8, 1.10, 0, "chrome")
    d.bar((.33, -.80, .36), (.585, -.49, .27), .05, "chrome")
    return d

GLASS = .18                                   # the screen's opacity, by eye
def glass():
    g = Part(); pts = []
    for x in (.46, .428, .189, 0, -.189, -.428, -.46):
        z = top_z(x, -.32) - .02; pts.append((x, screen_y(z), z))
    pts += [(-.445, screen_y(1.06), 1.06), (.445, screen_y(1.06), 1.06)]
    return g.add(pts, [list(range(len(pts)))], "glass")

# ---------------------------------------------------------------- the cockpit
DASH_Y = -.255                                # the dashboard's face
# The dials stand as high as the dashboard allows, so that their upper halves show above the HUD from the seat.
DIALS = {"needle_revs": (-.19, .66), "needle_speed": (-.29, .66)}; DIAL_R = .045
# The steering wheel as the code-built Scheggia has it: hub at (-0.24, -0.10, 0.72), 0.272 across, leaning 23 degrees.
HUB = V((-.24, -.10, .72)); COL = V((0, -math.cos(math.radians(23)), -math.sin(math.radians(23))))    # the column, away from the driver

def cabin():
    c = Part()
    c.box((-.09, -.81, .14), (.09, .77, .38), "c_1F1F24")                                       # tunnel
    sp = [(.12, .14), (.60, .14), (.70, .30), (.75, .84), (.66, .86), (.58, .30), (.12, .26)]
    for x in (.27, -.27): c.prism_x(sp, x - .16, x + .16, SEAT)
    # dashboard: a panel over the tub's cut face, its top under the scuttle's curve
    out = [(-.45, .56), (.45, .56), (.45, .60)] + [(x, top_z(x, -.27) - .012) for x in (.428, .19, 0, -.19, -.428)] + [(-.45, .60)]
    c.prism([(x, -.28, z) for x, z in out], (0, 1, 0), 0, DASH_Y + .28, BLACK)
    n = V((0, 1, 0))
    def mark(pts, m):
        pts = [V(q) for q in pts]
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(n) < 0: pts = pts[::-1]
        c.add(pts, [list(range(len(pts)))], m)
    def ray(cx, cz, h, deg, r0, r1, hw, m):                 # deg clockwise from straight up, as the driver sees it
        a = math.radians(deg); dx, dz = -math.sin(a), math.cos(a); px, pz = dz, -dx
        mark([(cx + dx * r + px * w, DASH_Y + h, cz + dz * r + pz * w) for r, w in ((r0, -hw), (r0, hw), (r1, hw), (r1, -hw))], m)
    for name, (x, z) in DIALS.items():
        c.disc((x, DASH_Y, z), n, (1, 0, 0), DIAL_R, 8, .008, .004, "c_1A1A1B")
    x, z = DIALS["needle_speed"]
    for k in range(7): ray(x, z, .0095, -135 + 45 * k, .029, .041, .0035, "white")           # every 40 km/h of 240
    x, z = DIALS["needle_revs"]
    for k in range(8): ray(x, z, .0095, -135 + 33.75 * k, .029, .041, .003, "white")         # every 1000 of 8000
    ray(x, z, .0095, 135 - 33.75 * .35, .029, .041, .009, "red")                             # from 7300
    for x in (.02, .11):                                                                      # two small gauges, their hands fixed
        c.disc((x, DASH_Y, .64), n, (1, 0, 0), .028, 8, .008, .004, "c_1A1A1B")
        for deg in (-50, 50): ray(x, .632, .0095, deg, .014, .022, .002, "white")
        ray(x, .632, .0095, -20 if x < .1 else 15, .002, .020, .0015, "amber")
    c.bar(HUB + COL * .01, HUB + COL * .20, .03, BLACK)                                        # steering column
    c.bar((.05, .14, .375), (.05, .32, .43), .03, BLACK)                                       # handbrake
    for x, w in ((-.31, .05), (-.23, .05), (-.15, .04)):                                       # pedals
        c.slab((x, -.74, .30), (0, 1, .4), (1, 0, 0), w, .08, .02, 0, "c_333336")
        c.bar((x, -.75, .30), (x, -.81, .30), .02, BLACK)
    return c

# The gear lever: a node of its own, its origin at the pivot (the stick's foot, 1 cm inside the tunnel's top), written
# standing in neutral. The game leans it about the pivot by `m7_gate_deg`: two angles per place, towards the nose and
# towards the car's right, reverse first, then the five gears.
# ESTIMATE by look, no source: a five-speed gate with neutral in the plane of 3 and 4, 1 and 2 to the left, 5 ahead
# on the right and reverse behind it. The knob travels 3.6 cm fore and aft and 2.8 cm to the side, as a short lever
# does; on this 14.5 cm lever that is 14 and 11 degrees.
LEVER = V((0, -.05, .37)); GATE_F, GATE_S = 14, 11
GATE = [-GATE_F, GATE_S, GATE_F, -GATE_S, -GATE_F, -GATE_S, GATE_F, 0, -GATE_F, 0, GATE_F, GATE_S]
def gear_lever():
    c = Part()
    c.bar((0, 0, 0), (0, -.04, .13), .024, BLACK); c.box((-.02, -.06, .12), (.02, -.02, .16), "c_C7CCD6")
    return c
def lean(nose, right): return Matrix.Rotation(math.radians(-right), 4, "Y") @ Matrix.Rotation(math.radians(nose), 4, "X")

def steering_wheel():
    """In the node's own frame: the rim in XZ, the column along +Y (away from the driver)."""
    s = Part(); r, t, n = .1235, .0125, 8; vs = []; fs = []
    for k in range(n):
        a = 2 * math.pi * (k + .5) / n; c, si = math.cos(a), math.sin(a)
        vs += [((r - t) * c, -t, (r - t) * si), ((r + t) * c, -t, (r + t) * si), ((r + t) * c, t, (r + t) * si), ((r - t) * c, t, (r - t) * si)]
    for k in range(n):
        a, b = 4 * k, 4 * ((k + 1) % n)
        fs += [[a + j, a + (j + 1) % 4, b + (j + 1) % 4, b + j] for j in range(4)]
    s.add(vs, fs, BLACK)
    for x0, x1 in ((-.118, -.03), (.03, .118)): s.box((x0, -.008, -.016), (x1, .008, .016), "c_C7CCD6")
    s.box((-.016, -.008, -.118), (.016, .008, -.03), "c_C7CCD6")
    s.disc((0, 0, 0), (0, -1, 0), (1, 0, 0), .035, 8, .016, .02, BLACK)
    return s

def needle():
    s = Part(); out = [(-.004, -.010), (.004, -.010), (.0015, .037), (-.0015, .037)]
    return s.prism([(x, -.003, z) for x, z in out], (0, -1, 0), 0, .003, "red")

def frame(at, to_driver, up):
    """A node's matrix: its -Y at the driver, its +Z along up."""
    n = V(to_driver).normalized(); up = V(up).normalized(); x = (-n).cross(up); m = Matrix.Identity(4)
    for i, col in enumerate((x, -n, up)):
        for j in range(3): m[j][i] = col[j]
    for j in range(3): m[j][3] = at[j]
    return m

# ---------------------------------------------------------------- wheels and front wings
def wheel(side, w, Rr=.2725, rf=.165):
    """The shared construction: a 12-sided tyre with a chamfered outer shoulder and a dished hub."""
    n = 12; vs = []; fs = []
    prof = [(-w, Rr), (w - .022, Rr), (w, Rr - .030), (w, rf)]
    for i in range(n):
        a = 2 * math.pi * i / n
        vs += [(side * x, r * math.cos(a), r * math.sin(a)) for x, r in prof]
    ci, co = len(vs), len(vs) + 1; vs += [(-side * w, 0, 0), (side * (w - .05), 0, 0)]
    for i in range(n):
        a, b = 4 * i, 4 * ((i + 1) % n)
        fs += [([a, b, b + 1, a + 1], "tyre"), ([a + 1, b + 1, b + 2, a + 2], "tyre"), ([a + 2, b + 2, b + 3, a + 3], "tyre"),
               ([a + 3, b + 3, co], "c_FFCC0D_r60"), ([b, a, ci], "tyre")]
    return Part().add(vs, fs, "tyre")

def wing(side):
    """A front wing in its wheel's frame: a curved strip over the tyre and a stay on the car's side of it."""
    p = Part(); inner = -side
    x0, x1 = sorted((inner * .13, -inner * .115))
    p.arc(0, 0, .295, .315, x0, x1, 25, 195, 8, PAINT)
    a, b = sorted((inner * .105, inner * .125))
    p.box((a, -.012, 0), (b, .012, .305), TRIM)
    return p

# ---------------------------------------------------------------- checks
def tris_of(o): return sum(len(q.vertices) - 2 for q in o.data.polygons)
def checks(o):
    bm = bmesh.new(); bm.from_mesh(o.data)
    open_e = sum(1 for e in bm.edges if len(e.link_faces) != 2); sliver = 0
    for f in bm.faces:
        L = max(e.calc_length() for e in f.edges); h = 2 * f.calc_area() / L if L > 0 else 0
        if h <= 0 or L / h > 8: sliver += 1
    S = set((round(v.co.x, 4), round(v.co.y, 4), round(v.co.z, 4)) for v in bm.verts)
    lone = sum(1 for q in S if (round(-q[0], 4) + 0.0, q[1], q[2]) not in S)
    bm.free()
    return "%4d triangles, open edges %d, long thin %d, points without a mirror twin %d" % (tris_of(o), open_e, sliver, lone)

def main():
    open_start(SRC); ob = bpy.data.objects; root = ob["scheggia"]
    off = ob["body"].matrix_world.translation.copy()              # the body node stands at the chassis' origin
    def local(part):
        part.v = [p - off for p in part.v]; return part
    def put(name, mesh):
        o = ob.get(name)
        if o is None:
            o = bpy.data.objects.new(name, mesh); root.users_collection[0].objects.link(o); o.parent = root
        else:
            old = o.data; o.data = mesh; bpy.data.meshes.remove(old)
        mesh.name = name; return o
    def made(part, **kw):
        t = to_obj("t", part); me = finish(t, **kw); bpy.data.objects.remove(t); return me

    b = to_obj("hull", hull(), True); boolean(b, well())
    sh = finish(b, mirror=True); tmp = bpy.data.objects.new("t", sh); print("OUT tub alone  ", checks(tmp)); bpy.data.objects.remove(tmp); bpy.data.meshes.remove(sh)
    for v in b.data.vertices: v.co -= off
    put("body", finish(b, local(details()), mirror=True)); bpy.data.objects.remove(b)
    put("glass", made(local(glass())))
    put("cabin", made(cabin(), flat_towards=(0, 1, 0)))
    put("steering_wheel", made(steering_wheel())).matrix_world = frame(HUB, -COL, COL.cross(V((1, 0, 0))))
    gl = put("gear_lever", made(gear_lever())); gl.matrix_world = Matrix.Translation(LEVER); gl["m7_gate_deg"] = [float(g) for g in GATE]
    for name, (x, z) in DIALS.items():
        put(name, made(needle())).matrix_world = frame((x, DASH_Y + .008, z), (0, 1, 0), (0, 0, 1))
    # What the car says to the game (models/shared/game.py): the rev counter's 8000 is the limiter plus 400 rpm, rounded up to
    # a thousand, the speedometer's 240 km/h the drawn dial's own figure; the screen is 0.08 opaque, by eye, where the body
    # is seen through.
    say_dial("needle_revs", 8000); say_dial("needle_speed", 240); say_see_through(.08)
    # Her suspension stands in the open: each of its links has its own colour and thickness (by eye). The links by the physics'
    # places: four of a wishbone pair and a tie rod for each front wheel, the De Dion axle's arms, the coils.
    dedion = (.25, .25, .28)
    say_links(
        wishbones=look(.012, (.08, .08, .09), .5, links=(0, 1, 2, 3, 5, 6, 7, 8)),
        tie_rods=look(.010, (.85, .85, .9), .3, metallic=.6, links=(4, 9)),
        de_dion_arms=look(.012, dedion, .5, links=(10, 11, 12, 13)),
        de_dion_tube=look(.035, dedion, .5, between="wheel_rl wheel_rr"),
        coils=look(.032, (1, .45, .05), .4, links=(14, 15, 16, 17)))
    # Halogen headlamps, as the parts sold for such cars show (which years is assumed): the 1980s' measured beam.
    say_lamps("halogen-1985")
    bpy.data.materials["glass"].node_tree.nodes["Principled BSDF"].inputs["Alpha"].default_value = GLASS
    for name, side, w in (("wheel_fl", 1, .095), ("wheel_fr", -1, .095), ("wheel_rl", 1, .1075), ("wheel_rr", -1, .1075)):
        put(name, made(wheel(side, w), angle=40))
    for name, side in (("wing_fl", 1), ("wing_fr", -1)): put(name, made(wing(side)))
    # The wings stand off the tub beside the wheels: for what the car touches things with, each is of its wheel's corner. The
    # rear ones stand still, in the body's frame.
    say_contact("corner", "wing_fl", "wing_fr")
    apart("wing_rl", "corner", (.644, 1.113, .426)); apart("wing_rr", "corner", (-.644, 1.113, .426))
    # The exhaust, the silencer and its pipe, hangs beside the tub on the left alone and gives way: the outline is the tub's.
    apart("tailpipe", "none", (.585, .050, .270), (.4575, -.645, .315))
    # Where the people sit: markers without a mesh, read by the game, which seats the figure of assets/models/people/
    # at the driver's (models/README.md, "The driver's place"). A seat marker is the hip point, 9 cm above the cushion and 13 cm ahead of the seat
    # back, turned as the trunk leans; `m7_outfit` names the figure's outfit. The hand markers are children of the
    # steering wheel, on its rim, so they turn with it; the foot markers are on the floor ahead of each seat.
    def mark(name, at, parent=None, lean=0, **props):
        e = ob.get(name)
        if e is None: e = bpy.data.objects.new(name, None); root.users_collection[0].objects.link(e)
        e.empty_display_size = .06; e.parent = parent or root; bpy.context.view_layer.update()
        e.matrix_world = Matrix.Translation(V(at)) @ Matrix.Rotation(-math.radians(lean), 4, "X")
        for k, v in props.items(): e[k] = v
    mark("seat_driver", (-.24, .48, .376), lean=11, m7_outfit="racer")
    mark("seat_passenger", (.24, .46, .375), lean=3, m7_outfit="suit")
    mark("foot_l", (-.157, -.334, .224)); mark("foot_r", (-.312, -.337, .224))
    mark("foot_l_passenger", (.31, -.34, .22)); mark("foot_r_passenger", (.17, -.34, .22))
    sw = ob["steering_wheel"]; bpy.context.view_layer.update(); r = .93 * max(abs(v.co.x) for v in sw.data.vertices)
    rim = sorted((sw.matrix_world @ V((s * r, 0, 0)) for s in (1, -1)), key=lambda p: -p.x)      # the car's left first
    mark("hand_l", rim[0], sw); mark("hand_r", rim[1], sw)
    bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)

    lo = [1e9] * 3; hi = [-1e9] * 3
    for o in ob:
        if o.type != "MESH": continue
        for v in o.data.vertices:
            w = o.matrix_world @ v.co
            for i in range(3): lo[i] = min(lo[i], w[i]); hi[i] = max(hi[i], w[i])
    print("OUT size: length %.3f (drawing 3.100; nose %.3f, tail %.3f)  width %.3f (drawing 1.575)  height %.3f" % (hi[1] - lo[1], lo[1], hi[1], hi[0] - lo[0], hi[2]))
    print("OUT overhangs: front %.3f (0.450), rear %.3f (0.425)" % (-1.1125 - lo[1], hi[1] - 1.1125))
    # the knob in every place of the gate: its nearest distance to the cabin's fixed parts and to the steering wheel
    from mathutils.bvhtree import BVHTree
    bpy.context.view_layer.update(); vs = []; fs = []
    for o in (ob["cabin"], ob["steering_wheel"]):
        k = len(vs); vs += [o.matrix_world @ v.co for v in o.data.vertices]; fs += [[k + i for i in q.vertices] for q in o.data.polygons]
    tree = BVHTree.FromPolygons(vs, fs); knob = [v.co.copy() for v in gl.data.vertices if v.co.z > .115]
    for i, name in enumerate(["neutral", "reverse", "1", "2", "3", "4", "5"]):
        m = Matrix.Translation(LEVER) @ (lean(*GATE[2 * i - 2:2 * i]) if i else Matrix.Identity(4)); pts = [m @ q for q in knob]
        d = min(tree.find_nearest(q)[3] for q in pts); c = sum(pts, V()) / len(pts)
        print("OUT lever %-8s lean %s  knob at (%.3f, %.3f, %.3f), lowest %.3f (tunnel top 0.380), nearest fixed part or steering wheel %.3f"
              % (name, tuple(GATE[2 * i - 2:2 * i]) if i else (0, 0), c.x, c.y, c.z, min(q.z for q in pts), d))
    total = 0
    for o in sorted(ob, key=lambda o: o.name):
        if o.type == "MESH": print("OUT %-15s %s" % (o.name, checks(o))); total += tris_of(o)
    print("OUT all: %d triangles" % total)
    print("OUT materials:", sorted(m.name for m in bpy.data.materials if m.users))
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, "scheggia.blend"))
    bpy.ops.export_scene.gltf(filepath=os.path.join(OUT, "scheggia.glb"), export_format="GLB", export_cameras=True, export_extras=True)
main()
