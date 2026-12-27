# The bus, modelled again in Blender as one model for the driven and the parked car.
# Run:  blender -b --python-exit-code 1 --python models/cars/bus/build/001-build.py -- models/cars/bus/start.glb target/models/bus/bus.blend   (writes the .glb beside it)
# full=1 after that builds the richer first form; nodoor=1, nolid=1, nogroove=1, nolouvre=1, louvre=1, arch=N and ch=M try single features.
# Axes: nose to -Y, Z up, metres, +X the car's left (the driver's side). The origin and the nodes of the
# wheels, the steering wheel, the needle, the lever and the camera stay exactly where the starting file has them.
#
# Lengths (the car's handbook, as in crates/m7-physics/src/cars/bus.rs): length 4.280, width 1.750, height 1.925,
# wheelbase 2.400, tracks 1.375 / 1.360, overhangs 1.00 / 0.88, tyres 7.00-14.
# Shape (measured on a dimension drawing, read as proportions of its own dimension lines;
# look checked against two photographs): the centreline profile of nose, roof and tail, the plan of the nose
# (a half oval below the waist, two flat screen panes in a V above it), the tail's corner radius (0.22),
# the section (upright sides to the waist at 1.25, leaning in to 0.75 half width at the gutter, a crowned
# roof), the windows, lamps, bumpers and the V of the two-tone front.
# Estimates, flagged: the rear arch (round, as the code-built model's), the wall thickness (35 mm), the
# floor heights (cab 0.60, room 0.50, engine deck 1.02), every cabin part's size.
import bpy, bmesh, sys, math, os
from mathutils import Vector as V

argv = sys.argv[sys.argv.index("--") + 1:]
SRC, OUT = argv[0], argv[1]
OPT = dict(a.split("=") for a in argv[2:])

# ------------------------------------------------------------------ materials
PAINT, WHITE, DARK, LINING, SEAT, IVORY, TRIM = "paint", "white", "dark", "c_DBD9CC", "c_4D4236", "c_E6DBB8", "c_29292B_matt"
def mat(name):
    return bpy.data.materials[name]            # every material used is one of the starting file's own

# ------------------------------------------------------------------ solids (as il Camoscio's build)
class Part:
    def __init__(s): s.v = []; s.f = []; s.backs = True; s.unseen = set()   # backs: slabs and discs keep the face sunk in the body
    def add(s, verts, faces, m):
        o = len(s.v); s.v += [V(p) for p in verts]
        for f in faces:
            idx, fm = (f if isinstance(f, tuple) else (f, m))
            s.f.append(([o + i for i in idx], fm))
        return s
    def prism(s, outline, n, d0, d1, m, m_top=None, back=True, top=True, skip=()):
        """back=False leaves out the face at d0, top=False the one at d1, skip the side faces of those numbers:
        for faces sunk in another solid, which are never seen. The solid is made whole, so that its faces are
        turned outwards as one, and the unseen faces are taken out after that (fill_mesh)."""
        n = V(n).normalized(); k = len(outline)
        verts = [V(p) + n * d1 for p in outline] + [V(p) + n * d0 for p in outline]
        faces = [(list(range(k)), m_top or m), list(range(2 * k - 1, k - 1, -1))]
        faces += [[i, (i + 1) % k, k + (i + 1) % k, k + i] for i in range(k)]
        f0 = len(s.f); s.unseen |= {f0 + i for i in ([] if top else [0]) + ([] if back else [1]) + [2 + j for j in skip]}
        return s.add(verts, faces, m)
    def slab(s, c, n, u, w, h, proud, sink, m, m_top=None):
        c = V(c); n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized(); v = n.cross(u)
        return s.prism([c - u * w / 2 - v * h / 2, c + u * w / 2 - v * h / 2, c + u * w / 2 + v * h / 2, c - u * w / 2 + v * h / 2], n, -sink, proud, m, m_top, back=s.backs)
    def box(s, lo, hi, m, back=True, top=True, skip=()):
        """Side faces by number: 0 towards the nose, 1 the car's left, 2 towards the tail, 3 the right."""
        return s.prism([(lo[0], lo[1], lo[2]), (hi[0], lo[1], lo[2]), (hi[0], hi[1], lo[2]), (lo[0], hi[1], lo[2])], (0, 0, 1), 0, hi[2] - lo[2], m, back=back, top=top, skip=skip)
    def disc(s, c, n, u, r, sides, proud, sink, m, m_top=None):
        c = V(c); n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized(); v = n.cross(u)
        return s.prism([c + (u * math.cos(a) + v * math.sin(a)) * r for a in [2 * math.pi * (i + .5) / sides for i in range(sides)]], n, -sink, proud, m, m_top, back=s.backs)
    def prism_x(s, prof, x0, x1, m, skip=()):
        return s.prism([(x0, y, z) for y, z in prof], (1, 0, 0), 0, x1 - x0, m, skip=skip)
    def plan(s, half, z0, z1, m, skip=(), back=True):
        """A solid with a mirrored outline in plan: half is the +X side, from the centre round and back."""
        pts = list(half) + [(-x, y) for x, y in half[::-1] if x > 1e-9]
        return s.prism([(x, y, z0) for x, y in pts], (0, 0, 1), 0, z1 - z0, m, skip=skip, back=back)
    def hull(s, rings, m):
        """Rings of 2k-2 points (a half ring and its mirror); the two ends closed by flat strips across."""
        k = len(rings[0]); h = k // 2 + 1; verts = [p for r in rings for p in r]; faces = []
        for i in range(len(rings) - 1):
            for j in range(k):
                faces.append([i * k + j, i * k + (j + 1) % k, (i + 1) * k + (j + 1) % k, (i + 1) * k + j])
        for i in (0, len(rings) - 1):
            o = i * k
            for j in range(h - 1):
                a, b = j, j + 1; ma, mb = (k - a) % k, (k - b) % k
                f = [o + a, o + b] + ([o + mb] if mb != b else []) + ([o + ma] if ma != a else [])
                faces.append(f)
        return s.add(verts, faces, m)

def fill_mesh(me, part, tri=False):
    names = []
    for _, m in part.f:
        if m not in names: names.append(m)
    bm = bmesh.new(); vs = [bm.verts.new(p) for p in part.v]; unseen = []
    for k, (idx, m) in enumerate(part.f):
        try: f = bm.faces.new([vs[i] for i in idx])
        except ValueError: continue
        f.material_index = names.index(m)
        if k in part.unseen: unseen.append(f)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-6)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bmesh.ops.delete(bm, geom=[f for f in unseen if f.is_valid], context="FACES")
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

def newell(pts):
    n = V((0, 0, 0))
    for i in range(len(pts)):
        a, b = pts[i], pts[(i + 1) % len(pts)]
        n += V(((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y)))
    return n.normalized()
def out_n(pts, hint):
    n = newell([V(p) for p in pts]); return n if n.dot(V(hint)) > 0 else -n
def mx(p): return V((-p.x, p.y, p.z))
def full(h): return h + [mx(q) for q in h[-2:0:-1]]
def lerp(a, b, t): return a + (b - a) * t
def interp(tab, u):
    if u <= tab[0][0]: return tab[0][1]
    for (a, va), (b, vb) in zip(tab, tab[1:]):
        if u <= b: return lerp(va, vb, (u - a) / (b - a))
    return tab[-1][1]

def shared(name):                                # the steps all cars share: models/shared
    return open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", name)).read()
CLEAN = dict(frame=DARK, middle=(PAINT, WHITE), angle=30.5)
exec(shared("start.py"))
exec(shared("clean.py"))
exec(shared("check.py"))
KNOWN = [        # faces left out though an eye outside can reach their backs; open until they are closed. (node, colour, middle in mm)
    ('body', 'white', -875, -1820, 378),
    ('body', 'white', -875, -1780, 422),
    ('body', 'white', -843, 1950, 335),
    ('body', 'white', -843, 1950, 465),
    ('body', 'white', -803, -1925, 422),
    ('body', 'white', -790, -1850, 335),
    ('body', 'white', -790, -1850, 465),
    ('body', 'white', -777, 2066, 422),
    ('body', 'white', -776, -419, 1727),
    ('body', 'white', -776, 620, 1717),
    ('body', 'white', -763, -417, 1708),
    ('body', 'white', -751, 622, 1708),
    ('body', 'white', -745, 2039, 335),
    ('body', 'white', -745, 2039, 465),
    ('body', 'white', -743, -1473, 1708),
    ('body', 'white', -732, -1990, 378),
    ('body', 'white', -718, -1955, 335),
    ('body', 'white', -718, -1955, 465),
    ('body', 'white', -678, 2102, 378),
    ('body', 'white', -547, -2080, 422),
    ('body', 'white', -533, -2045, 335),
    ('body', 'white', -533, -2045, 465),
    ('body', 'white', -433, -2105, 378),
    ('body', 'white', -313, -2033, 335),
    ('body', 'white', -213, -2130, 422),
    ('body', 'white', -107, -2130, 378),
    ('body', 'white', -107, -2093, 335),
    ('body', 'white', 107, -2130, 422),
    ('body', 'white', 107, -2093, 335),
    ('body', 'white', 213, -2130, 378),
    ('body', 'white', 313, -2033, 335),
    ('body', 'white', 433, -2105, 422),
    ('body', 'white', 533, -2045, 335),
    ('body', 'white', 533, -2045, 465),
    ('body', 'white', 547, -2080, 378),
    ('body', 'white', 678, 2102, 422),
    ('body', 'white', 718, -1955, 335),
    ('body', 'white', 718, -1955, 465),
    ('body', 'white', 732, -1990, 422),
    ('body', 'white', 743, -1473, 1708),
    ('body', 'white', 745, 2039, 335),
    ('body', 'white', 745, 2039, 465),
    ('body', 'white', 751, 622, 1708),
    ('body', 'white', 763, -417, 1708),
    ('body', 'white', 776, -419, 1717),
    ('body', 'white', 776, 620, 1727),
    ('body', 'white', 777, 2066, 378),
    ('body', 'white', 790, -1850, 335),
    ('body', 'white', 790, -1850, 465),
    ('body', 'white', 803, -1925, 378),
    ('body', 'white', 843, 1950, 335),
    ('body', 'white', 843, 1950, 465),
    ('body', 'white', 875, -1820, 422),
    ('body', 'white', 875, -1780, 378),
]

def tris_of(o): return sum(len(q.vertices) - 2 for q in o.data.polygons)
def checks(o):
    me = o.data; bm = bmesh.new(); bm.from_mesh(me); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
    open_e = sum(1 for e in bm.edges if len(e.link_faces) != 2)
    sliver = 0; worst = 0; bent = 0
    for f in bm.faces:
        L = max(e.calc_length() for e in f.edges); h = 2 * f.calc_area() / L if L > 0 else 0
        if h <= 0 or L / h > 8:
            sliver += 1
            if any(e.smooth and len(e.link_faces) == 2 and e.calc_face_angle(0) > math.radians(1) for e in f.edges): bent += 1
    for e in bm.edges:
        if e.smooth and len(e.link_faces) == 2: worst = max(worst, math.degrees(e.calc_face_angle(0)))
    S = set((round(v.co.x, 4) + 0.0, round(v.co.y, 4), round(v.co.z, 4)) for v in bm.verts)
    lone = sum(1 for q in S if (round(-q[0], 4) + 0.0, q[1], q[2]) not in S)
    bm.free()
    return dict(tris=tris_of(o), open_edges=open_e, long_thin=sliver, long_thin_on_a_curve=bent, worst_soft_fold=round(worst, 1), unmirrored=lone)

# ------------------------------------------------------------------ the shape, in figures
T = .035                                    # wall of the shell (estimate)
G = .010                                    # a shut line
ZG = 1.722                                  # the gutter
ZTOP = 1.925
# the section's columns: height, half width
W = .860                                    # half width of the body side: the handles' 15 mm make the sheet's 1.750
COLS = [(.314, W - .035), (.400, W), (1.000, W), (1.250, W), (1.317, W - .018), (1.690, .758), (ZG, .750)]
ZS = [c[0] for c in COLS]; HW = [c[1] for c in COLS]
def hw(z): return interp(COLS, z)
# the centreline, front and rear, by height
YN = [(.314, -2.040), (.400, -2.062), (1.000, -2.045), (1.250, -1.955), (1.317, -1.899), (1.690, -1.720), (ZG, -1.705)]
YT = [(.314, 2.015), (.400, 2.022), (1.000, 2.010), (1.250, 1.980), (1.317, 1.969), (1.690, 1.888), (ZG, 1.879)]
def yn(z): return interp(YN, z)
def yt(z): return interp(YT, z)
# the roof's centreline: height by station
ROOF = [(-1.705, ZG), (-1.62, 1.817), (-1.48, 1.865), (-1.245, 1.900), (-1.01, 1.915), (-.78, ZTOP), (1.09, ZTOP),
        (1.323, 1.912), (1.557, 1.865), (1.744, 1.800), (1.879, ZG)]
def zc(y): return interp(ROOF, y)
CROWN = ((.173, .53), (.52, .90), (1.0, 1.0))            # across the roof: share of the way in, share of the rise

# the nose in plan: five rings from the middle strip round to the side
WL = [.20, .44, .65, .785, W]; DL = [.004, .055, .167, .307, .475]      # below the waist: half width, set-back
DB = [.004, .058, .165, .290, .440]                                         # at the waist
WU = [.035, .35, .783, .830, W]; DU = [0, 0, 0, .037, .100]               # above: on the screen's plane, then a slim corner post in three even folds
KS = .222                                                                   # the screen's sweep: 12.5 degrees a side
YCN = [-1.69, -1.64, -1.56, -1.47, None]                                    # where each ring's roof ends on the centreline
PHI_N = [10, 15, 30, 55, 90]                                                # the skin's direction in plan, for the lining
# the tail's corner: quarter circle of 0.22 in three steps
TA = [0, 30, 60, 90]
if "full" not in OPT: TA = [TA[0], (TA[0] + TA[-1]) / 2, TA[-1]]
R_T = .22

def xu(i, z): return WU[i] / W * hw(z)
def nose_pt(i, j):
    z = ZS[j]
    if j <= 2: return V((WL[i] / W * HW[j], yn(z) + DL[i], z))
    if j == 3: return V((WL[i], yn(z) + DB[i], z))
    x = xu(i, z); return V((x, yn(z) + KS * min(x, xu(2, z)) + DU[i], z))
def tail_pt(a, j):
    z = ZS[j]; r = math.radians(a)
    return V(((W - R_T * (1 - math.cos(r))) / W * HW[j], yt(z) - R_T * (1 - math.sin(r)), z))

def ring(cols, yC, collapse=False):
    """A half ring: bottom centre, the seven columns, two crown points, top centre."""
    g = cols[-1]; zC = max(zc(yC), ZG + .011)
    top = [V((g.x * (1 - (1 if collapse else t)), lerp(g.y, yC, 1 if collapse else t), lerp(g.z, zC, 1 if collapse else s))) for t, s in CROWN]
    return [V((0, cols[0].y, cols[0].z))] + cols + top

LEAN = "full" not in OPT                    # the trimmed build (1,500 triangles); full=1 gives the first, richer one
def inner(r, phi, sgn, zf):
    """The room's ring inside a hull ring: floor centre, floor edge, waist-high column, waist, sill of the glass,
    head of the glass, two crown points, top centre."""
    s, c = math.sin(math.radians(phi)), math.cos(math.radians(phi)) * sgn
    q = lambda p, dz=0.0, k=1.0: V((max(p.x - T * s * k, 0), p.y + T * c, p.z - dz))
    lo = r[3]
    out = [V((0, lo.y + T * c, zf)), V((max(lo.x - T * s, 0), lo.y + T * c, zf))]
    out += [q(r[4]), q(r[5]), q(r[6])]
    out += [q(r[9], T, 0), q(r[10], T, 0)]
    return out

def rings():
    R = type("R", (), {})()
    R.nose = []
    for i in range(5):
        cols = [nose_pt(i, j) for j in range(7)]
        R.nose.append(ring(cols, YCN[i] if YCN[i] is not None else cols[-1].y, collapse=(i == 0)))
    R.mid = [ring([V((HW[j], y, ZS[j])) for j in range(7)], y) for y in (-1.245, -.78, 1.09, 1.40)]
    R.tail = []
    for a in TA:
        cols = [tail_pt(a, j) for j in range(7)]
        R.tail.append(ring(cols, cols[-1].y - (.02 if a == 90 else 0)))
    R.all = R.nose + R.mid + R.tail
    return R

def side_x(z): return hw(z)                                     # the body side
N_UP = V((1, 0, (W - .018 - .758) / (1.690 - 1.317))).normalized()  # the leaning side above the waist, +X

FRONT_ARCH, REAR_ARCH = (-1.14, .335, .385), (1.26, .335, .385)   # wheel centre along and up, radius
X_IN = .50                                                      # inner wall of the wheel housings
def arch_line(a, g=0.0):
    y, z, r = a; r += g
    n = int(OPT.get("arch", 6 if LEAN else 8))
    return [(y + r * math.cos(math.pi * i / n), z + r * math.sin(math.pi * i / n)) for i in range(n + 1)]
def arch_cut(a, g=0.0):
    l = arch_line(a, g); return [(l[0][0], -.2)] + l + [(l[-1][0], -.2)]

ZF = .50                                    # the room's floor
NEEDLE_BACK = .058
SIDE_WIN = [(-.657, -.199), (-.090, .361), (.478, .966)]       # the three side panes behind the cab, front and back edge
CAB_WIN = ((-1.590, -1.445), -.800)                            # the cab door's pane: front edge at foot and head, back edge
ZW = (1.335, 1.680)                                            # foot and head of the side glass
CH = float(OPT.get("ch", 0 if LEAN else .05))                                                       # the panes' corners, one cut

def chamfer(pts, c):
    out = []
    for i, p in enumerate(pts):
        a, b = pts[i - 1], pts[(i + 1) % len(pts)]
        out += [p + (a - p).normalized() * c, p + (b - p).normalized() * c]
    return out
def two_tone(o, R):
    """The upper colour: everything over the waist, and on the nose what lies over the V (one flat cut a side)."""
    me = o.data; bm = bmesh.new(); bm.from_mesh(me)
    bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(0, 0, 0), plane_no=(1, 0, 0))
    tip = V((0, yn(.531), .531)); pm = V((.45, yn(.976) + DL[1], .976)); p3 = R.nose[4][4]
    n0 = (pm - tip).cross(p3 - tip); n0 = n0 if n0.z > 0 else -n0
    planes = {1: n0, -1: V((-n0.x, n0.y, n0.z))}
    for sg, n in planes.items():
        fs = [f for f in bm.faces if f.calc_center_median().x * sg > 0 and f.calc_center_median().y < -1.45 and f.calc_center_median().z < 1.25]
        geom = set(fs)
        for f in fs: geom.update(f.edges); geom.update(f.verts)
        bmesh.ops.bisect_plane(bm, geom=list(geom), plane_co=tip, plane_no=n)
    me.materials.append(mat(WHITE)); me.materials.append(mat(DARK))
    wi = len(me.materials) - 2; di = wi + 1
    for f in bm.faces:
        c = f.calc_center_median(); sg = 1 if c.x >= 0 else -1
        if c.z > 1.2501 or (c.y < -1.45 and (c - tip).dot(planes[sg]) > 1e-6): f.material_index = wi
        if f.normal.z < -.9 and c.z < .34: f.material_index = di
    bmesh.ops.triangulate(bm, faces=bm.faces)
    bm.to_mesh(me); bm.free()

def body():
    R = rings()
    b = to_obj("body_new", Part().hull([full(r) for r in R.all], PAINT), True)
    def stage(name):
        t = bpy.data.objects.new("t", b.data.copy()); bpy.context.scene.collection.objects.link(t); t.data = finish(t, mirror=True); print("OUT   after %-10s %5d triangles" % (name, tris_of(t))); bpy.data.objects.remove(t)
    stage("hull"); two_tone(b, R); stage("two tone")
    a = Part()
    for arch in (FRONT_ARCH, REAR_ARCH): a.prism_x(arch_cut(arch), X_IN, .95, DARK); a.prism_x(arch_cut(arch), -.95, -X_IN, DARK)
    boolean(b, a); stage("arches")
    # the room: the hull's rings moved inward by the wall
    cr = [inner(R.nose[i], PHI_N[i], 1, ZF) for i in (0, 2, 4)]
    cr += [inner(R.mid[0], 90, 0, ZF), inner(R.mid[3], 90, 0, ZF)]
    cr += [inner(R.tail[0], 90, -1, ZF), inner(R.tail[-1], 0, -1, ZF)]
    cav = to_obj("cavity", Part().hull([full(r) for r in cr], LINING), True)
    g = Part()
    for (y, z, r) in (FRONT_ARCH, REAR_ARCH):
        hb = [(y + r + T, -.2), (y + r + T, z + r + T), (y - r - T, z + r + T), (y - r - T, -.2)]
        g.prism_x(hb, X_IN - T, .95, LINING); g.prism_x(hb, -.95, -X_IN + T, LINING)
    boolean(cav, g)
    cp = Part().add([v.co for v in cav.data.vertices], [list(q.vertices) for q in cav.data.polygons], LINING); bpy.data.objects.remove(cav)
    boolean(b, cp); stage("room")

    # shut lines, on the driver's side (the other side is its mirror)
    def groove(path, n, ext=0.0):
        path = [V(q) for q in path]; n = V(n).normalized(); m = len(path); L = []; Rr = []
        for i in range(m):
            dp = (path[i] - path[i - 1]).normalized() if i > 0 else None
            dn = (path[i + 1] - path[i]).normalized() if i < m - 1 else None
            if dp is None: q = path[i] - dn * ext; v = n.cross(dn)
            elif dn is None: q = path[i] + dp * ext; v = n.cross(dp)
            else:
                vp, vn = n.cross(dp), n.cross(dn); q = path[i]; v = (vp + vn) / (1 + vp.dot(vn))
            L.append(q + v * G / 2); Rr.append(q - v * G / 2)
        boolean(b, Part().prism(L + Rr[::-1], n, -G, .03, DARK))
    if not LEAN and "nodoor" not in OPT and "nogroove" not in OPT:
        groove([(W, -1.44, 1.25), (W, -1.44, .55)], (1, 0, 0))                          # the cab door, front
        groove([(W, -.76, 1.25), (W, -.76, .40)], (1, 0, 0))                            # and back,
        groove([(side_x(1.317), -.76, 1.317), (side_x(1.70), -.76, 1.70)], N_UP)                # up the pillar
    if "nolid" not in OPT and "nogroove" not in OPT:
        # the engine lid: one frame-shaped cut in the tail
        zl0, zl1, xl = .50, .93, .49; fr = Part(); o = []
        for d in (G / 2, -G / 2):
            o += [V((-xl - d, yt(zl0 - d), zl0 - d)), V((xl + d, yt(zl0 - d), zl0 - d)), V((xl + d, yt(zl1 + d), zl1 + d)), V((-xl - d, yt(zl1 + d), zl1 + d))]
        nt = out_n(o[:4], (0, 1, 0)); vs = [p + nt * .03 for p in o] + [p - nt * G for p in o]; fs = []
        for i in range(4):
            j = (i + 1) % 4
            fs += [[i, j, 4 + j, 4 + i], [8 + i, 8 + j, 12 + j, 12 + i], [i, j, 8 + j, 8 + i], [4 + i, 4 + j, 12 + j, 12 + i]]
        fr.add(vs, fs, DARK); boolean(b, fr)
    stage("shut lines")

    # windows: holes through the wall, the panes 1.4 cm behind the skin
    glass = Part(); wins = {}; panes = []
    def window(name, pts, hint):
        pts = [V(q) for q in pts]; n = out_n(pts, hint); c = sum(pts, V()) / len(pts); pts = [q - n * (q - c).dot(n) for q in pts]
        if n.dot(newell(pts)) < 0: pts = pts[::-1]
        hole = chamfer(pts, CH) if CH > 0 else pts
        wins[name] = (pts, n)
        boolean(b, Part().prism(hole, n, -.12, .06, DARK))
        panes.append(([q - n * GLASS_IN for q in pts], "glass", n))        # one sheet, facing out, its corners the frame's own
        if name != "rear": panes.append(([mx(q) - mx(n) * GLASS_IN for q in pts][::-1], "glass", mx(n)))
    scr = lambda x, z: V((x, yn(z) + KS * x, z))
    z0, z1 = 1.335, 1.682
    window("screen", [scr(.045, z0), scr(xu(2, z0) - .015, z0), scr(xu(2, z1) - .015, z1), scr(.045, z1)], (0, -1, .3))
    sp = lambda y, z: V((side_x(z), y, z))
    (cf0, cf1), cb = CAB_WIN
    window("cab", [sp(cf0, ZW[0]), sp(cb, ZW[0]), sp(cb, ZW[1]), sp(cf1, ZW[1])], (1, 0, 0))
    for i, (y0, y1) in enumerate(SIDE_WIN):
        window("side%d" % i, [sp(y0, ZW[0]), sp(y1, ZW[0]), sp(y1, ZW[1]), sp(y0, ZW[1])], (1, 0, 0))
    rw = lambda x, z: V((x, yt(z), z))
    window("rear", [rw(-.374, 1.37), rw(.374, 1.37), rw(.374, 1.675), rw(-.374, 1.675)], (0, 1, .2))

    stage("windows")
    # ---------------------------------------------- what stands proud
    flats = []
    d = Part(); d.backs = False               # what is sunk in the body has no back face
    zb0, zb1 = .335, .465                                                   # bumpers: blades bowed with the body
    if LEAN:
        d.plan([(0, -2.130), (.32, -2.130), (.66, -2.055), (.875, -1.86), (.875, -1.74), (.62, -1.95), (0, -2.02)], zb0, zb1, WHITE, skip=(4, 5, 6, 7))   # its back faces the nose, a hand's width away
        d.plan([(0, 2.138), (.58, 2.138), (.875, 2.03), (.875, 1.87), (.78, 1.95), (0, 1.99)], zb0, zb1, WHITE, skip=(3, 4, 5, 6))   # its back across the middle lies in the tail
    else:
        d.plan([(0, -2.130), (.32, -2.130), (.66, -2.055), (.875, -1.86), (.875, -1.74), (.80, -1.74), (.62, -1.95), (0, -2.02)], zb0, zb1, WHITE)
        d.plan([(0, 2.138), (.58, 2.138), (.875, 2.03), (.875, 1.87), (.82, 1.87), (.78, 1.95), (0, 1.99)], zb0, zb1, WHITE)
    d.slab((0, -2.130, .40), (0, -1, 0), (1, 0, 0), .30, .10, .012, .012, "plate")
    d.slab((0, yt(.70), .70), (0, 1, 0), (1, 0, 0), .30, .11, .015, .012, "plate")
    if not LEAN: d.slab((0, yt(.88), .88), (0, 1, 0), (1, 0, 0), .11, .03, .02, .012, "chrome")          # the lid's handle
    low = lambda x, z: yn(z) + interp(list(zip(WL, DL)), x)                 # the nose below the waist
    nl = V((DL[2] - DL[1], -(WL[2] - WL[1]), 0)).normalized()                                    # its facet between the second and third ring
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        d.disc(f((.53, low(.53, .786), .786)), f(nl), (0, 0, 1), .095, 8, .030, .02, "chrome", "lamp")
        d.disc(f((.598, low(.598, .972), .972)), f(nl), (0, 0, 1), .042, 5 if LEAN else 6, .025, .02, "amber")
        d.disc(f((.597, yt(.714), .714)), (0, 1, 0), (0, 0, 1), .045, 6, .025, .012, "red")
        d.disc(f((.597, yt(.800), .800)), (0, 1, 0), (0, 0, 1), .045, 6, .025, .012, "amber")      # the turn signal; its height is an estimate: 8 mm clear above the red lamp
        if not LEAN: d.slab(f((W, -.86, 1.06)), f((1, 0, 0)), (0, 1, 0), .11, .03, .015, .012, "chrome")                    # door handle
        # the mirror: an arm from the door's front edge, a round head
        a0 = f((.835, -1.53, 1.29)); a1 = f((.99, -1.60, 1.40)); u = (a1 - a0).normalized(); w = u.cross(V((0, 0, 1))).normalized(); v = u.cross(w)
        d.prism([a0 + v * .013, a0 - w * .012 - v * .008, a0 + w * .012 - v * .008], u, 0, (a1 - a0).length, "chrome", back=False, top=False)    # its ends are in the door and in the head
        d.disc(a1 + V((0, -.012, .03)), (0, 1, 0), (1, 0, 0), .07, 4 if LEAN else 6, .012, .012, "chrome"); d.unseen.discard(len(d.f) - (4 if LEAN else 6) - 1)      # the head's back is seen from ahead
        # the quarter light's upright: a slim chrome bar across the cab door's opening, down to the glass
        co, cn = wins["cab"]; yq = -1.335; zm = (ZW[0] + ZW[1]) / 2
        d.slab(f(V((side_x(zm), yq, zm))), f(cn), (0, 1, 0), .028, ZW[1] - ZW[0] + .02, 0, .02, "chrome")
        k0 = len(d.f) - 6; d.unseen.discard(k0 + 1); d.unseen |= {k0 + 2, k0 + 4}                       # its back is seen from the seat; its two ends are in the frame
        # wiper, parked along the screen's foot
        so, sn = wins["screen"]; so = [f(q) for q in so]; sn = f(sn)
        a, c2 = so[0], so[1]; u = (c2 - a).normalized(); v = sn.cross(u); v = v if v.z > 0 else -v
        wc = (a + c2) / 2 + v * .03 + sn * .006
        flats.append(([wc - u * .17 - v * .011, wc + u * .17 - v * .011, wc + u * .17 + v * .011, wc - u * .17 + v * .011], DARK, sn))
        flats.append(([wc - u * .17 - v * .011, wc + u * .17 - v * .011, wc + u * .17 + v * .011, wc - u * .17 + v * .011], DARK, -sn))     # and its back, seen from the seat
        if "nolouvre" not in OPT and (not LEAN or "louvre" in OPT):                                           # the engine's air: a dark panel with three slats
            c = V((W, 1.51, 1.03)); d.slab(f(c), f((1, 0, 0)), (0, 1, 0), .28, .25, .004, .012, DARK)
            for dz in (() if LEAN else (-.042, .042)): d.slab(f(c + V((0, 0, dz))), f((1, 0, 0)), (0, 1, 0), .28, .042, .015, .012, PAINT)
    # the gutter: one strip round the roof's edge
    gp = [V((0, R.nose[0][7].y, ZG))] + [r[7] for r in R.nose[2:]] + [R.tail[0][7]]      # +X side, from the middle of the brow
    loop = None
    def strip(path, closed):
        n = len(path); vs = []; fs = []
        for i, p in enumerate(path):
            a = path[i - 1] if (closed or i > 0) else None; c = path[(i + 1) % n] if (closed or i < n - 1) else None
            ds = [((q2 - q1).normalized()) for q1, q2 in ((a, p), (p, c)) if q1 is not None and q2 is not None]
            ns = [V((t.y, -t.x, 0)).normalized() for t in ds]
            o = sum(ns, V()).normalized(); o = o / max(o.dot(ns[0]), .5)
            vs += [p - o * .012 + V((0, 0, -.014)), p + o * .026 + V((0, 0, -.014)), p + o * .026 + V((0, 0, .014)), p - o * .012 + V((0, 0, .014))]
        for i in range(n if closed else n - 1):
            j = (i + 1) % n
            for k in range(3): fs.append([4 * i + k, 4 * i + (k + 1) % 4, 4 * j + (k + 1) % 4, 4 * j + k])      # the fourth side lies in the body
        if not closed: fs += [[0, 1, 2, 3], [4 * n - 1, 4 * n - 2, 4 * n - 3, 4 * n - 4]]
        d.add(vs, fs, WHITE)
    if loop: strip(loop, True)
    else:
        fr = [mx(p) for p in gp[:0:-1]] + gp; strip(fr, False)
    if not LEAN: d.disc((-.40, 2.05, .29), (0, 1, 0), (0, 0, 1), .026, 6, .07, 0, "chrome")              # exhaust
    R.wins = wins; R.panes = panes; R.flats = flats
    return b, d, glass, R

# ------------------------------------------------------------------ the cabin
def cabin(needle_m):
    c = Part(); t = Part(); ZC = .60                                                    # the cab's floor (estimate)
    XH = X_IN - T - .005                                                    # between the wheel housings
    ZH = .78                                                                # over them
    # Faces no eye reaches are left out (rule 6): undersides on the floor, sides against a wall or a housing,
    # what a bench covers, the backs of the pedals and of the dashboard.
    t.plan([(0, -1.99), (XH, -1.95), (XH, -.74), (0, -.74)], ZF - .01, ZC, TRIM, skip=(0, 5), back=False)
    bench = lambda y0, zs, zb: [(y0, ZH), (y0, zs - .03), (y0 + .03, zs), (y0 + .40, zs - .02), (y0 + .47, zb), (y0 + .53, zb), (y0 + .50, ZH)]
    c.prism_x(bench(-1.27, .86, 1.38), -.80, .80, SEAT, skip=(6,))                     # 7 cm lower with the eye (1.55 m recommended): eye 0.69 m over the cushion                     # the cab's bench, on a box between the housings
    t.box((-XH, -1.25, ZC - .01), (XH, -.78, ZH + .01), TRIM, back=False, top=False, skip=(1, 3))
    for y0 in (-.22, .55):
        c.prism_x(bench(y0, .90, 1.40), -.80, .80, SEAT, skip=(6,))
    t.plan([(0, 1.985), (.60, 1.985), (.78, 1.94), (.835, 1.80), (.835, 1.20), (0, 1.20)], ZH, 1.02, TRIM, skip=(0, 1, 2, 3, 6, 7, 8, 9), back=False)   # the engine's deck
    t.box((-XH, -.20, ZF - .01), (XH, 1.975, ZH + .01), TRIM, back=False, skip=(2,))              # one raised floor under both rear benches and the deck
    # the dashboard: a painted panel under the screen, leaning as the dial does
    n = needle_m.col[1].xyz * -1; up = needle_m.col[2].xyz; N0 = needle_m.translation
    face = lambda z: N0.y - n.y * .008 + (z - (N0.z - n.z * .008)) * (up.y / up.z)
    wall = lambda x, z: yn(z) + interp(list(zip(WL, DL)), abs(x)) + .02          # 1 cm into the lining
    shift = lambda x: interp([(0, 0), (.47, 0), (.64, .11), (.76, .24)], abs(x))    # flat across the middle, then round with the nose
    vs = []; fs = [[0, 1, 2, 3], [31, 30, 29, 28]]
    for x in (-.76, -.64, -.47, -.20, .20, .47, .64, .76):
        yb, yc = face(1.262) + shift(x), face(1.08) + shift(x)
        vs += [(x, min(wall(x, 1.262), yb - .02), 1.262), (x, yb, 1.262), (x, yc, 1.08), (x, min(wall(x, 1.08), yc - .02), 1.08)]
    for i in range(7):
        for k in range(2): fs.append([4 * i + k, 4 * i + (k + 1) % 4, 4 * i + 4 + (k + 1) % 4, 4 * i + 4 + k])      # its back is in the lining; its underside, at 1.08 m, faces the floor
    c.add(vs, fs, PAINT)
    # the speedometer: its needle is the node needle_speed. 120 km/h over 270 degrees, a mark every 20
    # The dial itself is the starting file's own (its pod, light bezel, black face and thirteen marks), kept as it
    # was and moved with the needle.
    # (joined to the cabin in main, untouched: tidying would turn its open faces)
    # the column from the wheel's hub to the floor, pedals, the mirror
    sw = bpy.data.objects["steering_wheel"].matrix_world; h = sw.translation; ax = sw.col[1].xyz.normalized(); sx = V((1, 0, 0)); sy = ax.cross(sx)
    t.prism([h + sy * .022, h - sx * .019 - sy * .011, h + sx * .019 - sy * .011], ax, .05, (h.z - ZC + .02) / -ax.z, TRIM, back=False, top=False)     # three sides; its ends are in the hub and the floor
    for x, w in ((.24, .05), (.345, .06), (.455, .05)): t.box((x - w / 2, -1.86, ZC - .01), (x + w / 2, -1.80, ZC + .12), TRIM, back=False, skip=(0,))
    t.box((-.09, yn(1.62) + .04, 1.60), (.09, yn(1.62) + .07, 1.645), TRIM)
    return c, t

def steering_wheel():
    """In the node's own axes: the rim in XZ, the column along +Y away from the driver."""
    p = Part(); n = 12; vs = []; fs = []
    for i in range(n):
        a = 2 * math.pi * i / n; ca, sa = math.cos(a), math.sin(a)
        vs += [(.195 * ca, -.010, .195 * sa), (.215 * ca, -.010, .215 * sa), (.215 * ca, .010, .215 * sa), (.195 * ca, .010, .195 * sa)]
    for i in range(n):
        j = (i + 1) % n
        for k in range(4): fs.append([4 * i + k, 4 * i + (k + 1) % 4, 4 * j + (k + 1) % 4, 4 * j + k])
    p.add(vs, fs, IVORY + "_matt")
    for sg in (1, -1): p.box((min(sg * .03, sg * .205), -.006, -.035), (max(sg * .03, sg * .205), .012, -.011), IVORY + "_matt")
    p.disc((0, 0, 0), (0, -1, 0), (1, 0, 0), .045, 8, .012, .06, IVORY + "_matt")
    return p

def gear_lever():
    """In the node's own axes: the pivot at the origin, the lever up its Z, in neutral."""
    p = Part(); p.box((-.009, -.009, 0), (.009, .009, .48), TRIM); p.box((-.024, -.024, .47), (.024, .024, .52), "c_0A0A0B_matt"); return p

def wheel(side):
    """Tyre 7.00-14 (radius 0.338, 0.178 wide), a painted disc, a plain cap. The node's X is the axle."""
    w, Rr, n = .089, .338, 12; vs = []; fs = []
    prof = [(-w, Rr), (w - .028, Rr), (w, Rr - .034), (w - .012, .205)]
    for i in range(n):
        a = 2 * math.pi * i / n
        vs += [(side * x, r * math.cos(a), r * math.sin(a)) for x, r in prof]
    for i in range(n):
        a, b = 4 * i, 4 * ((i + 1) % n)
        fs += [[a, b, b + 1, a + 1], [a + 1, b + 1, b + 2, a + 2], [a + 2, b + 2, b + 3, a + 3]]
    fs += [[4 * i for i in range(n)][::-1], ([4 * i + 3 for i in range(n)], PAINT)]
    p = Part().add(vs, fs, "tyre")
    k = len(p.v); xb = side * (w - .022)                              # the cap: a low cone, its foot 1 cm in the disc
    p.v += [V((xb, .115 * math.cos(math.pi * i / 3), .115 * math.sin(math.pi * i / 3))) for i in range(6)] + [V((side * (w + .03), 0, 0))]
    for i in range(6): p.f.append(([k + i, k + (i + 1) % 6, k + 6], "chrome"))
    # (the cap's foot is in the disc: no face there)
    return p

def set_mesh(name, part, angle=30.5, flat_marks=None):
    ob = bpy.data.objects; o = to_obj("n", part)
    if flat_marks is not None:                                      # the dial's flat marks face the driver
        bm = bmesh.new(); bm.from_mesh(o.data)
        bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if all(e.is_boundary for e in f.edges) and f.normal.dot(flat_marks) < 0])
        bm.to_mesh(o.data); bm.free()
    new = finish(o, angle=angle); bpy.data.objects.remove(o)
    old = ob[name].data; ob[name].data = new; new.name = name
    if old.users == 0: bpy.data.meshes.remove(old)

def main():
    open_start(SRC); ob = bpy.data.objects
    b, det, glass, R = body()
    FRAMES = list(R.wins.values()); ROOM = {LINING}
    tmp = bpy.data.objects.new("t", b.data.copy()); bpy.context.scene.collection.objects.link(tmp); tmp.data = finish(tmp, mirror=True); sh = checks(tmp); bpy.data.objects.remove(tmp)
    # The room (the lining) is the cabin's: the body is the shell, as a parked car is drawn.
    room = bpy.data.objects.new("room", b.data.copy()); bpy.context.scene.collection.objects.link(room); room.data = finish(room, mirror=True, only=ROOM, frames=FRAMES)
    print("OUT shell alone: %s" % sh)
    by = {}
    for idx, m in det.f: by[m] = by.get(m, 0) + len(idx) - 2
    print("OUT proud by colour, one side's parts counted once:", by)
    nb = finish(b, det, mirror=True, flats=R.flats, drop=ROOM, frames=FRAMES); bpy.data.objects.remove(b)
    old = ob["body"].data; ob["body"].data = nb; bpy.data.meshes.remove(old); nb.name = "body"
    # the glass: one sheet a pane, facing out
    g = bpy.data.objects.new("glass_new", bpy.data.meshes.new("g")); bpy.context.scene.collection.objects.link(g); gm = finish(g, flats=R.panes); bpy.data.objects.remove(g)
    old = ob["glass"].data; ob["glass"].data = gm; gm.name = "glass"
    if old.users == 0: bpy.data.meshes.remove(old)
    # the speedometer stands 58 mm nearer the driver than in the starting file: the nose is rounder, and the dial's plane
    # would otherwise run into it. The node keeps its axes; its mesh and the dial are built round its new origin.
    ob["needle_speed"].location.y += NEEDLE_BACK; bpy.context.view_layer.update()
    nm = ob["needle_speed"].matrix_world.copy()
    cab, trim = cabin(nm)
    set_mesh("cabin", cab, flat_marks=nm.col[1].xyz * -1); set_mesh("cabin_trim", trim)       # the dull parts: floor, boxes, column, pedals
    d2 = ob["cabin_2"]                                                      # in the starting file the dial is all of cabin_2
    for i, m in enumerate(d2.data.materials):
        if m.name.startswith("paint_"): d2.data.materials[i] = mat("paint")
    for v in d2.data.vertices: v.co.y += NEEDLE_BACK
    with bpy.context.temp_override(active_object=ob["cabin"], selected_editable_objects=[ob["cabin"], d2]): bpy.ops.object.join()
    room.matrix_world = ob["cabin"].matrix_world.inverted() @ room.matrix_world; room.data.transform(room.matrix_world); room.matrix_world = ob["cabin"].matrix_world
    print("OUT room, now in the cabin:", tris_of(room))
    with bpy.context.temp_override(active_object=ob["cabin"], selected_editable_objects=[ob["cabin"], room], selected_objects=[ob["cabin"], room]): bpy.ops.object.join()
    me = ob["cabin"].data; used = set(q.material_index for q in me.polygons)
    for i in reversed(range(len(me.materials))):
        if i not in used: me.materials.pop(index=i)
    set_mesh("steering_wheel", steering_wheel()); set_mesh("gear_lever", gear_lever())      # the needle is the starting file's own
    for side, names in ((1, ("wheel_fl", "wheel_rl")), (-1, ("wheel_fr", "wheel_rr"))):
        w = to_obj("w", wheel(side)); wm = finish(w, angle=40); bpy.data.objects.remove(w); wm.name = "wheel_l" if side > 0 else "wheel_r"
        for n in names: old = ob[n].data; ob[n].data = wm
    bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)
    # report
    lo = [1e9] * 3; hi = [-1e9] * 3; wb = 0
    for v in ob["body"].data.vertices:
        for i in range(3): lo[i] = min(lo[i], v.co[i]); hi[i] = max(hi[i], v.co[i])
        if not (-1.70 < v.co.y < -1.40 and v.co.z > 1.25 and abs(v.co.x) > .87): wb = max(wb, abs(v.co.x))
    print("OUT size: length %.3f (4.280; nose %.3f tail %.3f)  width %.3f without mirrors (1.750), %.3f with  height %.3f (1.925)  lowest %.3f"
          % (hi[1] - lo[1], lo[1], hi[1], 2 * wb, hi[0] - lo[0], hi[2], lo[2]))
    print("OUT proud parts: %d triangles" % (tris_of(ob["body"]) - sh["tris"]))
    for n in ("body", "glass", "cabin", "cabin_trim", "wheel_fl", "steering_wheel", "gear_lever", "needle_speed"): print("OUT %-14s %s" % (n, checks(ob[n])))
    print("OUT materials:", sorted(m.name for m in bpy.data.materials if m.users))
    print("OUT nodes:", sorted(o.name for o in ob))
    # the game draws a node with one roughness: every part's materials agree (dull ones are named _matt)
    for m in bpy.data.materials:
        b = m.node_tree.nodes.get("Principled BSDF") if m.node_tree else None
        if b: b.inputs["Roughness"].default_value = .95 if m.name.endswith("_matt") else .12 if m.name == "glass" else .5
    bpy.context.view_layer.update(); check_car(KNOWN)        # stops here, before anything is written, when the car has a gap
    bpy.ops.wm.save_as_mainfile(filepath=OUT)
    bpy.ops.export_scene.gltf(filepath=os.path.splitext(OUT)[0] + ".glb", export_format="GLB", export_cameras=True, export_extras=True)
main()
