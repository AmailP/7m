# La Scatoletta, the small hatchback with the sloping hatch (two-wheel drive): one model for the parked and the driven car.
# Run:  blender -b --python-exit-code 1 --python models/cars/scatoletta/build/001-build.py -- models/cars/codamozza/start.glb target/models/scatoletta <render folder or ->
# after il Camoscio, the hatchback 4x4, whose finished file it reads.
#
# Shape: the shell of its sister il Camoscio, as modelled there (../../camoscio/build/001-build.py: rings, door,
# windows, lamps, cabin; figures measured there on the first model), set on this car's own figures:
#   - homologation form of such a car: wheelbase 2.160, tracks 1.254 / 1.249, height 1.445, overhangs 0.585 / 0.635 (those of the
#     sister's shell, so the shell keeps its length); tyre 0.546 across and 0.135 wide (the first tyre
#     set of the car's file); the wheels stand where the physics has them at rest with the driver aboard (WHEELS);
#   - width: the shell is the sister's (1.456); 1.460 over the rubbing strips (the maker's brochure, July 1980);
#   - the body stands 6 mm lower than as the sister's is written: everything of the body is written at the sister's heights and
#     lowered by ZD at the end.
# Its own: plain arches without flares, a thin rubbing strip, road wheels with a pale disc, a front panel in the body's
# colour with slots to one side, a flat roof without ribs, no bonnet vent, no mud flaps.
# ASSUMED, flagged: the driver's eye (camera_forward), the steering wheel and the speedometer's scale (160 km/h)
# are the sister's, moved with the body.
# Helpers: models/shared/helpers.py.
import sys, os
HERE = os.path.dirname(os.path.abspath(__file__))
exec(open(os.path.join(HERE, "..", "..", "..", "shared", "helpers.py")).read())
from mathutils import Matrix

exec(open(os.path.join(HERE, "..", "..", "..", "shared", "start.py")).read())
SISTER = os.path.join(HERE, "..", "..", "..", "..", "target", "models", "camoscio", "camoscio.glb")
START = "codamozza"            # the root's name in the starting file, la Codamozza's
ROOT = "scatoletta"            # and in the finished one
ZD = .006                      # the body is written at the sister's heights and lowered by this
T = .035                       # wall of the shell
G = .010                       # groove
YF, YR = -1.075, 1.085         # the arches' middles
RW, WW = .2731, .135           # the tyre: radius and width of the first set in assets/cars/scatoletta/car.ron
# The chassis' origin in this model, in the file's axes (X left, Y up, Z to the nose): the middle between the wheels, 15 mm over the
# model's ground, as the car's file has her unladen height, 1.445, at about 1.430 with the driver and a full tank (estimate).
ORIGIN = (0., .015, -.005)
# The wheels' centres there: where `m7_physics::Car` stands on its wheels at rest, (left, up, back) in the chassis' frame, and how
# they are turned there [deg]: their tops leaning out, their fronts turned in.
WHEELS = {"wheel_fl": (.62703, .25327, -1.07991, .494, .050), "wheel_fr": (-.62695, .25308, -1.07995, .507, .054),
          "wheel_rl": (.62452, .26211, 1.08010, 0, 0), "wheel_rr": (-.62448, .26172, 1.08004, 0, 0)}
X_IN = .485                    # inner wall of the wheel housings
HUB = "c_CCCCC7"               # the pale wheel disc (the first model's colour): the accent
FA, RA = 0., 0.              # how far the front and the rear of the sister's shell move to meet these wheels
YN, YT = -1.605, 1.675         # the shell's nose and tail; with the bumpers -1.695 and +1.695

def _hex(name):
    v = [int(name[i:i + 2], 16) / 255 for i in (2, 4, 6)]
    return tuple(c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4 for c in v)
def mat(name):
    m = bpy.data.materials.get(name)
    if m: return m
    col, metal, rough = NEW_MATS[name] if name in NEW_MATS else (_hex(name), 0.0, .5)
    m = bpy.data.materials.new(name); m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*col, 1); b.inputs["Metallic"].default_value = metal; b.inputs["Roughness"].default_value = rough
    m.use_backface_culling = True
    return m
NEW_MATS["chrome"] = ((.80, .80, .82), 1.0, .5)

def lerp(a, b, t): return a + (b - a) * t

# ------------------------------------------------------------------ the hull's rings
# half ring: 0 bottom centre, 1 sill, 2 side low, 3 side top, 4 waist, 5 roof edge low, 6 roof edge, 7 roof mid, 8 top centre
def deck(y, W, zb, zs, dx=0.0, b=.06, h=.07):
    wa = V((W - b - dx, y, zs))
    return [V((0, y, zb)), V((W - .035 - dx, y, zb)), V((W - dx, y, zb + .07)), V((W - b / 3 - dx, y, zs - h)), wa, wa.copy(), wa.copy(), V((.35, y, zs)), V((0, y, zs))]
def roof(y, W, zb, zs, zr, cr, xr, c=.03):
    wa = V((W - .047, y, zs)); edge = V((xr, y, zr))
    return [V((0, y, zb)), V((W - .035, y, zb)), V((W, y, zb + .07)), V((W - .02, y, zs - .065)), wa, edge + (wa - edge).normalized() * (.8 * c), V((xr - c, y, zr)), V((xr * .5, y, zr + .75 * cr)), V((0, y, zr + cr))]

def rings():
    R = NS()
    R.ncap = deck(YN, .680, .38, .786, b=.015, h=.02)                   # a square nose corner, as the sister's
    R.npre = deck(YN + .014, .682, .38, .800, b=.015, h=.02)            # the bevelled brow over the lamps
    R.B1 = deck(-1.280 + FA, .703, .26, .880)                           # the bonnet's kink
    R.S2 = deck(-.750 + FA, .722, .23, .939)                            # scuttle
    R.r = [roof(-.220 + FA, .726, .23, .945, 1.395, .000, .545),        # roof: front edge
           roof(.447, .728, .23, .958, 1.433, .018, .570),       # at the pillar behind the door
           roof(1.235, .711, .23, .975, 1.441, .000, .570)]             # rear edge
    R.tpre = deck(YT - .040, .702, .40, 1.000)                          # the rear window's foot
    R.tcap = deck(YT, .700, .40, 1.000, dx=.03)
    R.all = [R.ncap, R.npre, R.B1, R.S2] + R.r + [R.tpre, R.tcap]
    R.mid = [R.B1, R.S2] + R.r + [R.tpre]
    return R

def ring_at(R, y):
    m = R.mid; y = min(max(y, m[0][0].y), m[-1][0].y)
    for a, b in zip(m, m[1:]):
        if a[0].y <= y <= b[0].y:
            t = (y - a[0].y) / (b[0].y - a[0].y); return [lerp(p, q, t) for p, q in zip(a, b)]
    raise ValueError(y)
def side_pt(R, y, z):                       # on the body side between its low and top lines
    r = ring_at(R, y); a, b = r[2], r[3]; t = (z - a.z) / (b.z - a.z); q = lerp(a, b, t); return V((q.x, y, z))
def roof_z(R, x, y):
    r = ring_at(R, y); pts = [r[8], r[7], r[6]]
    for a, b in zip(pts, pts[1:]):
        if a.x <= x <= b.x: return lerp(a.z, b.z, (x - a.x) / (b.x - a.x))
    return pts[-1].z
def out_n(pts, hint):
    n = newell([V(p) for p in pts]); return n if n.dot(V(hint)) > 0 else -n

# The arch: the sister's five-sided opening, drawn in round the smaller road tyre (5 cm clear of it ahead and
# behind at the centre's height, 3 cm above).
def arch_line(y):
    return [(y + .335, .28), (y + .215, .555), (y + .08, .613), (y - .08, .613), (y - .215, .555), (y - .335, .28)]
def arch_cut(y):
    l = arch_line(y); return [(l[0][0], -.2)] + l + [(l[-1][0], -.2)]

def body():
    R = rings()
    b = to_obj("body_new", Part().loft([full(r) for r in R.all], PAINT), True)
    a = Part()
    for y in (YF, YR): a.prism_x(arch_cut(y), X_IN, .95, DARK); a.prism_x(arch_cut(y), -.95, -X_IN, DARK)
    boolean(b, a)
    # the room inside: the hull's rings moved inward
    zf = .29; cr = []
    def inner(r, dy, flat=None):
        q = [V((0, 0, zf)), V((r[2].x - T, 0, zf)), V((r[3].x - T, 0, r[3].z)), V((r[4].x - T, 0, r[4].z)), V((r[5].x - T, 0, r[5].z - .5 * T)), V((r[6].x - .5 * T, 0, r[6].z - T)), V((r[7].x, 0, r[7].z - T)), V((0, 0, r[8].z - T))]
        if flat is not None:
            for p in q[3:]: p.z = flat
            q[4].x = q[5].x = q[3].x
        for p in q: p.y = r[0].y + dy
        return q
    cr.append(inner(R.S2, .05, flat=R.S2[4].z - T))
    cr.append(inner(R.r[0], .035))
    for r in R.r[1:-1]: cr.append(inner(r, 0))
    cr.append(inner(R.r[-1], -.035))
    cr.append(inner(R.tpre, -.045, flat=R.tpre[4].z - T))
    cav = to_obj("cavity", Part().loft([full(r) for r in cr], LINING), True)
    g = Part()
    hb = lambda y: [(y + .37, -.2), (y + .37, .65), (y - .37, .65), (y - .37, -.2)]      # the housings inside are boxes
    for y in (YF, YR): g.prism_x(hb(y), X_IN - .035, .95, LINING); g.prism_x(hb(y), -.95, -X_IN + .035, LINING)
    boolean(cav, g)
    cp = Part().add([v.co for v in cav.data.vertices], [list(q.vertices) for q in cav.data.polygons], LINING); bpy.data.objects.remove(cav)
    boolean(b, cp)

    # shut lines
    def groove(path, n, ext=None):
        path = [V(q) for q in path]; n = V(n).normalized(); e = G / 2 if ext is None else ext; m = len(path); L = []; Rr = []
        for i in range(m):
            dp = (path[i] - path[i - 1]).normalized() if i > 0 else None
            dn = (path[i + 1] - path[i]).normalized() if i < m - 1 else None
            if dp is None: q = path[i] - dn * e; v = n.cross(dn)
            elif dn is None: q = path[i] + dp * e; v = n.cross(dp)
            else:
                vp, vn = n.cross(dp), n.cross(dn); q = path[i]; v = (vp + vn) / (1 + vp.dot(vn))
            L.append(q + v * G / 2); Rr.append(q - v * G / 2)
        boolean(b, Part().prism(L + Rr[::-1], n, -G, .03, DARK))
    yd0, yd1 = -.607 + FA, .447
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        r0, r1 = ring_at(R, yd0), ring_at(R, yd1)
        door = [r0[3], side_pt(R, yd0, .315), side_pt(R, yd1, .315), r1[3]]; dn = out_n([f(q) for q in door], (sg, 0, 0))
        for a, c in ((door[0], door[1]), (door[3], door[2])): groove([f(a), f(c)], dn, ext=0)
    xb = .45; ys = R.S2[0].y
    bz = lambda y: roof_z(R, xb, y) if y >= ys else lerp(ring_at(R, y)[7].z, ring_at(R, y)[4].z, (xb - .35) / (ring_at(R, y)[4].x - .35))
    nr = out_n([R.B1[8], R.S2[8], V((.3, R.S2[8].y, R.S2[8].z)), V((.3, R.B1[8].y, R.B1[8].z))], (0, 0, 1))
    for sg in (1, -1): groove([(sg * xb, R.B1[0].y, bz(R.B1[0].y)), (sg * xb, ys - .05, bz(ys - .05))], nr)       # the bonnet's sides
    xg, xgt = .555, .515
    tb = V((xg, R.tpre[0].y, 1.0)); tt = V((xgt, R.r[-1][0].y, R.r[-1][6].z))

    # windows
    glass = Part(); wins = {}; glass_pillars = []
    def window(name, pts, margins, hint):
        pts = [V(q) for q in pts]; n = out_n(pts, hint); c = sum(pts, V()) / len(pts); pts = [q - n * (q - c).dot(n) for q in pts]   # flat
        o, n = inset(pts, margins, hint); wins[name] = (o, n)
        boolean(b, Part().prism(o, n, -.11, .06, RUBBER))
        o2, _ = inset(pts, [m - .012 for m in margins], hint); glass.prism(o2, n, -.020, -.014, "glass")
    e2, e3 = R.S2[4], R.r[0][6]
    window("screen", [mx(e2), e2, e3, mx(e3)], [.03, .045, .03, .045], (0, -1, 1))
    window("rear", [mx(tb), tb, tt, mx(tt)], [.04, .03, .04, .03], (0, 1, 1))
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        ra, rb, rc = ring_at(R, .435), ring_at(R, .529), R.r[-1]
        window("door%+d" % sg, [f(R.S2[4]), f(ra[4]), f(ra[5]), f(R.r[0][5])], [.02, 0, .022, .055], (sg, 0, 0))
        window("quarter%+d" % sg, [f(rb[4]), f(rc[4]), f(rc[5]), f(rb[5])], [.025, .04, .022, 0], (sg, 0, 0))
        pil = [f(ra[4]), f(rb[4]), f(rb[5]), f(ra[5])]; pn = out_n(pil, (sg, 0, 0)); pil, _ = inset(pil, [.02, 0, .022, 0], (sg, 0, 0))
        glass_pillars.append((pil, pn))
    # sills and underside are trim
    me = b.data; names = [m.name for m in me.materials]; di, pi = names.index(DARK), names.index(PAINT)
    for q in me.polygons:
        if q.material_index == pi and ((q.normal.z < -.9 and q.center.z < .45) or q.center.z < .285): q.material_index = di

    # ---------------------------------------------- what stands proud
    d = Part()
    for pil, pn in glass_pillars: d.prism(pil, pn, -.02, .004, DARK)          # the pillar behind the door, dark
    def plan(pts_half, inner_half, z0, z1, m=DARK):
        pts = [(-x, y) for x, y in pts_half[::-1] if x > 0] + list(pts_half) + list(inner_half) + [(-x, y) for x, y in inner_half[::-1] if x > 0]
        d.prism([(x, y, z0) for x, y in pts], (0, 0, 1), 0, z1 - z0, m)
    yf = YN - .055                                                        # bumpers: a bar above a set-back apron
    plan([(.60, yf), (.705, yf + .070), (.726, YF - .295)], [(.666, YF - .295), (.666, YN + .025)], .50, .605)
    plan([(.66, yf + .031), (.715, yf + .080), (.722, YF - .365)], [], .30, .50)
    yr = YT + .030
    plan([(.65, yr), (.715, yr - .060), (.728, YR + .275)], [(.668, YR + .275), (.668, YT - .035)], .56, .675)
    plan([(.66, yr - .020), (.720, yr - .070), (.724, YR + .360)], [], .415, .56)
    d.slab((0, yf + .021, .40), (0, -1, 0), (1, 0, 0), .52, .11, .015, .012, "plate")
    d.slab((0, yr, .617), (0, 1, 0), (1, 0, 0), .52, .09, .015, .012, "plate")
    # the face: a dark band between the lamps, the grille in a bright frame with a small plain plaque
    yn = YN
    d.slab((0, yn, .695), (0, -1, 0), (1, 0, 0), .80, .176, .004, .012, DARK)
    d.slab((0, yn, .692), (0, -1, 0), (1, 0, 0), .75, .160, .008, .012, PAINT)
    for z in (.652, .672, .692, .712, .732): d.slab((-.22, yn, z), (0, -1, 0), (1, 0, 0), .20, .009, .011, .012, DARK)      # slots to one side: assumed
    for sg in (1, -1):
        # the lamp on the nose and the turn light round the corner onto the body side, no frame (as the sister's)
        xs = sorted((sg * .380, sg * .593, sg * .686), key=abs); y1, z0, z1 = yn - .007, .612, .770
        vs = [(x, y, z) for x, y0 in zip(xs, (yn + .012, yn + .012, yn + .052)) for y, z in ((y0, z0), (y1, z0), (y1, z1), (y0, z1))]
        fs = [([0, 1, 2, 3], "lamp"), ([8, 9, 10, 11], "amber")]
        for i, m in enumerate(("lamp", "amber")): fs += [([4 * i + j, 4 * i + (j + 1) % 4, 4 * i + 4 + (j + 1) % 4, 4 * i + 4 + j], m) for j in range(4)]
        d.add(vs, fs, DARK)
    # wipers
    so, sn = wins["screen"]; a, c2 = so[0], so[1]
    if a.x > c2.x: a, c2 = c2, a
    u = (c2 - a).normalized(); v = sn.cross(u); v = v if v.z > 0 else -v; mid = (a + c2) / 2
    for off in (-.05, .40): d.slab(mid + u * (off - .12) + v * .035, sn, u, .36, .022, .016, .028, DARK)
    ro, rn = wins["rear"]; a, c2 = sorted(ro, key=lambda q: q.z)[:2]; u = (c2 - a).normalized()          # along the window's lower edge; v = rn.cross(u); v = v if v.z > 0 else -v
    d.slab((a + c2) / 2 + u * .10 + v * .035, rn, u, .30, .022, .016, .028, DARK)
    # tail lamps round the corners: one block, three bands
    for sg in (1, -1):
        x0, x1 = sorted((sg * .57, sg * .697)); zs = (.700, .754, .860, .936)
        vs = [(x, y, z) for z in zs for x, y in ((x0, YT - .030), (x1, YT - .030), (x1, YT + .017), (x0, YT + .017))]
        d.add(vs, [[0, 1, 2, 3]], "white"); d.add(vs, [[12, 13, 14, 15]], "amber")
        for i, m in enumerate(("white", "red", "amber")): d.add(vs, [[4 * i + j, 4 * i + (j + 1) % 4, 4 * i + 4 + (j + 1) % 4, 4 * i + 4 + j] for j in range(4)], m)
    # sides
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        nx = f(V((1, 0, .033)))
        y0, y1 = YF + .215, YR - .215                                                                          # the rubbing strip, arch to arch
        d.slab(f(V((.730, (y0 + y1) / 2, .58))), nx, (0, 1, 0), y1 - y0, .055, 0, .040, DARK)
        hp = side_pt(R, .390, .835); d.slab(f(hp), nx, (0, 1, 0), .11, .04, .018, .012, DARK)
        d.slab((sg * .700, -.54, .995), (0, 1, 0), (1, 0, 0), .125, .09, .03, .03, DARK, "c_9EADBD")           # mirror, its glass to the rear
    # the roof is plain: no ribs on the two-wheel-drive car
    d.disc((-.44, YT - .055, .388), (0, 1, 0), (0, 0, 1), .028, 6, .095, 0, "chrome")                           # exhaust
    R.width_no_mirrors = 2 * max(abs(q.x) for q in d.v if not (-.62 < q.y < -.46 and .94 < q.z < 1.05))
    return b, d, glass, R

# ------------------------------------------------------------------ wheels
def wheel(side):
    """A road wheel: 12 sides, chamfered shoulder, a dished pale disc. Of the tyre's size (RW, WW), centred on
    the node's origin, the axle along X, the outer face at +side."""
    w, Rr, rf = WW / 2, RW, .170; n = 12; vs = []; fs = []
    prof = [(-w, Rr), (w - .020, Rr), (w, Rr - .028), (w, rf)]
    for i in range(n):
        a = 2 * math.pi * i / n
        vs += [(side * x, r * math.cos(a), r * math.sin(a)) for x, r in prof]
    ci, co = len(vs), len(vs) + 1; vs += [(-side * w, 0, 0), (side * (w - .035), 0, 0)]
    for i in range(n):
        a, b = 4 * i, 4 * ((i + 1) % n)
        fs += [([a, b, b + 1, a + 1], "tyre"), ([a + 1, b + 1, b + 2, a + 2], "tyre"), ([a + 2, b + 2, b + 3, a + 3], "tyre"),
               ([a + 3, b + 3, co], HUB), ([b, a, ci], "tyre")]
    return Part().add(vs, fs, "tyre")

# ------------------------------------------------------------------ the cabin (the sister's, moved with the scuttle)
DIAL = (.085, -.003)                # the speedometer's middle on the instrument face
YD = -.72 + FA                      # the dashboard's front
FACE_N = V((0, .13, .02)).normalized(); FACE_UP = V((0, -.02, .13)).normalized()
ZFLOOR = .29
LEVER_FOOT = V((.02, -.18 + FA, ZFLOOR - .02))

def needle_speed(root):
    """The speedometer's needle as its own node: origin on the dial's axis at the face, the axis (the node's -Y
    here, the file's Z) towards the driver, the needle written straight up the dial (the node's Z)."""
    n, up = FACE_N, FACE_UP
    at = V((.33, YD + .28, .885)) + V((DIAL[0], 0, 0)) + up * DIAL[1] + n * .008 - V((0, 0, ZD))
    me = bpy.data.meshes.new("needle_speed"); me.materials.append(mat("amber")); bm = bmesh.new()
    out = [(-.004, -.010), (.004, -.010), (.0015, .039), (-.0015, .039)]
    a = [bm.verts.new((x, -.003, z)) for x, z in out]; b = [bm.verts.new((x, -.006, z)) for x, z in out]
    bm.faces.new(a); bm.faces.new(b[::-1])
    for i in range(4): bm.faces.new([a[i], b[i], b[(i + 1) % 4], a[(i + 1) % 4]])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces); bmesh.ops.triangulate(bm, faces=bm.faces); bm.to_mesh(me); bm.free()
    o = bpy.data.objects.new("needle_speed", me); root.users_collection[0].objects.link(o)
    o.parent = root; o.rotation_mode = "QUATERNION"
    m = Matrix.Identity(4); x = (-n).cross(up)
    for i, col in enumerate((x, -n, up)):
        for j in range(3): m[j][i] = col[j]
    for j in range(3): m[j][3] = at[j]
    o.matrix_world = m
    return o

def gear_lever(root):
    """The gear lever as its own node: origin at its foot on the tunnel (the pivot), written standing in neutral
    (leaning a little towards the dashboard, as the sister's fixed one)."""
    p = Part(); h = .30; s = .012
    p.prism([(-s, -s, 0), (s, -s, 0), (s, s, 0), (-s, s, 0)], (0, -.25, 1), 0, h, "c_141416")
    t = V((0, -.25 * h / 1.03, h)); k = .05
    p.box((t.x - k / 2, t.y - k / 2, t.z - .01), (t.x + k / 2, t.y + k / 2, t.z + k), "c_060608")
    o = to_obj("gear_lever", p); me = finish(o); old = o.data; o.data = me; bpy.data.meshes.remove(old); me.name = "gear_lever"
    o.parent = root; o.rotation_mode = "QUATERNION"; o.location = LEVER_FOOT - V((0, 0, ZD))
    return o

def furniture(R):
    c = Part(); zf = ZFLOOR; seat = "c_333336"; hard = "c_141416"; s = FA
    sp = [(-.10 + s, zf - .02), (.42 + s, zf - .02), (.50 + s, zf + .20), (.62 + s, zf + .72), (.53 + s, zf + .74), (.40 + s, zf + .26), (-.10 + s, zf + .23)]
    for x in (.33, -.33):
        c.prism_x(sp, x - .23, x + .23, seat); c.prism_x([(.55 + s, zf + .72), (.63 + s, zf + .72), (.66 + s, zf + .92), (.58 + s, zf + .93)], x - .12, x + .12, seat)
    xb = .44; r = RA
    c.prism_x([(.80 + r, zf - .02), (1.22 + r, zf - .02), (1.31 + r, zf + .24), (1.42 + r, zf + .66), (1.33 + r, zf + .68), (1.22 + r, zf + .28), (.80 + r, zf + .24)], -xb, xb, seat)
    xd = .66; yf = YD
    c.prism_x([(yf, .56), (yf + .26, .60), (yf + .30, .78), (yf + .20, .895), (yf, .90)], -xd, xd, hard)
    # the instrument binnacle, its face leaning back towards the driver's eye, and the instruments on it:
    # a speedometer (its needle is the node needle_speed), a small fuel gauge, a switch block.
    c.prism_x([(yf + .10, .86), (yf + .29, .82), (yf + .27, .95), (yf + .12, .97)], .33 - .17, .33 + .17, hard)
    n, up = FACE_N, FACE_UP; C = V((.33, yf + .28, .885))
    P = lambda sx, t, h=0.0: C + V((sx, 0, 0)) + up * t + n * h          # sx to the driver's left, t up the face, h towards the driver
    def mark(pts, m):                                                   # a flat mark on a dial, facing the driver
        pts = [V(q) for q in pts]
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(n) < 0: pts = pts[::-1]
        c.add(pts, [list(range(len(pts)))], m)
    def ray(cx, ct, h, deg, r0, r1, hw, m):                             # a radial mark; deg clockwise from straight up, as the driver sees it
        a = math.radians(deg); dd = V((-math.sin(a), math.cos(a))); p = V((dd.y, -dd.x))
        mark([P(cx + dd.x * rr + p.x * w, ct + dd.y * rr + p.y * w, h) for rr, w in ((r0, -hw), (r0, hw), (r1, hw), (r1, -hw))], m)
    c.slab(C, n, (1, 0, 0), .30, .11, .004, .012, "c_060608")
    c.disc(P(*DIAL), n, (1, 0, 0), .046, 8, .008, .004, "c_1A1A1B")
    for k in range(9): ray(DIAL[0], DIAL[1], .0095, -135 + 33.75 * k, .031, .043, .003, "white")      # every 20 km/h of 160 over 270 degrees (ASSUMED scale: the sister's)
    c.disc(P(-.008, .020), n, (1, 0, 0), .022, 8, .008, .004, "c_1A1A1B")
    for deg in (-50, 0, 50): ray(-.008, .008, .0095, deg, .019, .027, .002, "white")
    ray(-.008, .008, .0095, -25, .002, .024, .0015, "amber")                                          # the fuel gauge's hand, fixed
    c.slab(P(-.092, -.003), n, (1, 0, 0), .085, .062, .010, .004, "c_1A1A1B")
    mark([P(-.092 + a, -.003 + b, .0115) for a, b in ((-.012, -.009), (.012, -.009), (.012, .009), (-.012, .009))], "red")
    c.prism([(.31, -.50 + s, .80), (.35, -.50 + s, .80), (.35, -.50 + s, .84), (.31, -.50 + s, .84)], (0, .93, .12), -.12, .18, hard)        # column
    c.prism([(-.02, .10 + s, zf - .02), (.02, .10 + s, zf - .02), (.02, .13 + s, zf - .02), (-.02, .13 + s, zf - .02)], (0, -1, .45), 0, .26, hard)   # handbrake
    c.box((-.09, -.40 + s, zf - .02), (.09, .40 + s, zf + .07), hard)                                                                       # tunnel
    for x, z, w in ((.47, .44, .06), (.36, .44, .07), (.24, .40, .05)):                                                                      # pedals
        c.slab((x, -.60 + s, z), (0, 1, .5), (1, 0, 0), w, .08, .02, .0, "c_333336"); c.prism([(x - .01, -.69 + s, z), (x + .01, -.69 + s, z), (x + .01, -.69 + s, z + .02), (x - .01, -.69 + s, z + .02)], (0, 1, 0), 0, .10, hard)
    c.box((-xb, 1.36 + r, zf + .64), (xb, R.tpre[0].y - .045, zf + .66), hard)                                                              # shelf
    return c

def lower(me):
    me.transform(Matrix.Translation((0, 0, -ZD)))

def main():
    open_start(SRC); ob = bpy.data.objects; root = ob[START]; root.name = ROOT
    b, det, glass, R = body()
    tmp = bpy.data.objects.new("t", b.data.copy()); bpy.context.scene.collection.objects.link(tmp); tmp.data = finish(tmp, mirror=True); sh = checks(tmp); bpy.data.objects.remove(tmp)
    print("OUT shell alone: %d triangles, open edges %d, points without a mirror twin %d" % (sh["tris"], sh["open_edges"], sh["unmirrored_verts"]))
    nb = finish(b, det, mirror=True); bpy.data.objects.remove(b)
    old = ob["body"].data; ob["body"].data = nb; bpy.data.meshes.remove(old); nb.name = "body"; lower(nb)
    for name, part in (("glass", glass), ("cabin", furniture(R))):
        o = to_obj("n", part)
        if name == "cabin":                                              # the flat marks on the dials face the driver
            bm = bmesh.new(); bm.from_mesh(o.data)
            bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if all(e.is_boundary for e in f.edges) and f.normal.dot(FACE_N) < 0])
            bm.to_mesh(o.data); bm.free()
        new = finish(o); bpy.data.objects.remove(o); lower(new); new.name = name
        if name in ob: old = ob[name].data; ob[name].data = new; bpy.data.meshes.remove(old)
        else:
            n = bpy.data.objects.new(name, new); root.users_collection[0].objects.link(n); n.parent = root; n.rotation_mode = "QUATERNION"
    for side, names in ((1, ("wheel_fl", "wheel_rl")), (-1, ("wheel_fr", "wheel_rr"))):
        w = to_obj("w", wheel(side)); wm = finish(w, angle=40); bpy.data.objects.remove(w); wm.name = "wheel_l" if side > 0 else "wheel_r"
        for n in names:
            x, up, back, lean, toe = WHEELS[n]; o = ob[n]; o.data = wm; o.location = (x, back - ORIGIN[2], up + ORIGIN[1])
            o.rotation_mode = "QUATERNION"; o.rotation_quaternion = (Matrix.Rotation(-side * math.radians(toe), 3, "Z") @ Matrix.Rotation(side * math.radians(lean), 3, "Y")).to_quaternion()
    root["m7_chassis_origin"] = list(ORIGIN)
    needle_speed(root); gear_lever(root)
    # the steering wheel and the driver's eye: the sister's, moved with the scuttle and the lowered body (ASSUMED)
    for o in parts_of(SISTER, ["steering_wheel", "camera_forward"]):
        root.users_collection[0].objects.link(o); stray = o.parent; o.parent = root
        o.matrix_parent_inverse = Matrix.Identity(4); o.location = o.location + V((0, FA, -ZD))
        if stray and stray.name != ROOT and not stray.children: bpy.data.objects.remove(stray)
        for sl in (o.material_slots if o.type == "MESH" else ()):                 # the file's own material of the same name, not a copy
            base = sl.material.name.rsplit(".", 1)[0]
            if base != sl.material.name and base in bpy.data.materials: sl.material = bpy.data.materials[base]
    bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)
    # ---------------------------------------------- report
    def span(names):
        lo = [1e9] * 3; hi = [-1e9] * 3
        for n in names:
            o = ob[n]
            for v in o.data.vertices:
                w = o.matrix_world @ v.co
                for i in range(3): lo[i] = min(lo[i], w[i]); hi[i] = max(hi[i], w[i])
        return lo, hi
    lo, hi = span(("body", "glass", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr"))
    print("OUT size: length %.3f (kind 3.390; nose %.3f, tail %.3f, middle %+.3f)  width %.3f with mirrors (kind 1.510), %.3f without  height %.3f (kind 1.430)  lowest %.3f"
          % (hi[1] - lo[1], lo[1], hi[1], (hi[1] + lo[1]) / 2, hi[0] - lo[0], R.width_no_mirrors, hi[2], lo[2]))
    print("OUT overhangs: front %.3f (kind 0.660), rear %.3f (kind 0.570); body's lowest point %.3f" % (YF - lo[1], hi[1] - YR, span(("body",))[0][2]))
    bm = bmesh.new(); bm.from_mesh(ob["body"].data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    for e in bm.edges:
        if len(e.link_faces) != 2: print("OUT open edge", [tuple(round(c, 3) for c in v.co) for v in e.verts], len(e.link_faces))
    bm.free()
    print("OUT proud parts: %d triangles" % (tris_of(ob["body"]) - sh["tris"]))
    total = 0
    for o in sorted(ob, key=lambda o: o.name):
        if o.type == "MESH":
            total += tris_of(o); print("OUT %-15s %s at %s" % (o.name, checks(o), tuple(round(c, 4) for c in o.location)))
    print("OUT all nodes: %d triangles; parked parts (body, glass, four wheels): %d" % (total, sum(tris_of(ob[n]) for n in ("body", "glass", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr"))))
    print("OUT nodes:", sorted(o.name for o in ob))
    print("OUT materials:", sorted(m.name for m in bpy.data.materials if m.users))
    blend = os.path.join(OUT, "scatoletta.blend")
    bpy.ops.wm.save_as_mainfile(filepath=blend)
    bpy.ops.export_scene.gltf(filepath=os.path.join(OUT, "scatoletta.glb"), export_format="GLB", export_cameras=True, export_extras=True)
    if REN != "-":
        sun = rig()
        for v in VIEWS: shoot(v, os.path.join(REN, "new-%s.png" % v), sun)
        sc = bpy.context.scene; sc.camera = ob["camera_forward"]; sc.render.resolution_x, sc.render.resolution_y = 1280, 720
        sc.render.filepath = os.path.join(REN, "new-cockpit.png"); bpy.ops.render.render(write_still=True)
        open_start(SRC); sun = rig()
        for v in VIEWS: shoot(v, os.path.join(REN, "first-%s.png" % v), sun)
main()
