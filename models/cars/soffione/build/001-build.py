# Il Soffione: a 2+2 coupe of the later 1980s with a turbocharged engine, an original low-poly shape. Built from nothing.
# Run:  blender -b --python-exit-code 1 --python models/cars/soffione/build/001-build.py -- models/cars/paciosa/start.glb target/models/soffione <render folder or ->
# La Paciosa's starting file gives the shared materials, no shape.
# Axes: nose to -Y, Z up, metres, +X the car's left (the driver's side). Origin on the ground, mid-wheelbase.
#
# Figures and their basis (the whole table, with how each was measured: README.md beside this folder)
#   homologation form of such a car: wheelbase 2.400, overhangs 0.860 / 0.970, length 4.230, 16-inch wheels.
#   two data sheets that agree: tracks 1.477 / 1.451, width 1.735 (over the rear arches), height 1.275 unladen.
#   the tyres by their sizes, 205/55 R16 and 225/50 R16: radius 0.316, sections 0.205 and 0.225.
#   our measurements on a drawing in four views (+-1 cm along the car, +-2 cm across), checked on photographs square to the side,
#     the nose and the tail: every station in `rings`, the windows, the lamps, the door's lines, the bumpers.
#   ASSUMED: wheel-housing inner wall 0.50, the floor, the cabin's sizes but those named there, the lever's pivot.
import sys, os, math
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "helpers.py")).read())
from mathutils import Matrix
from mathutils.bvhtree import BVHTree

CAR = "soffione"
T, TR = .035, .025             # wall of the shell, and of the roof
G = .010                       # groove
YF, YR = -1.200, 1.200         # wheel centres
RW = .316                      # tyre radius
WF, WR = .1025, .1125          # half sections, front and rear
RA, RUP = .350, .024           # arch radius; the rear arch is so much higher
# The wheels as `m7_physics::Car` stands on them at rest, seen from this model (left, back, up), and how far the outward left end
# of each axle lies back and up of its right one, over a metre. From `assets/cars/soffione/car.ron`: a change there moves them.
WHEELS = {"wheel_fl": (.73852, -1.20002, .31583, -.00138, .00585), "wheel_fr": (-.73849, -1.20003, .31585, .00142, -.00573),
          "wheel_rl": (.72549, 1.19994, .31650, -.00136, .00723), "wheel_rr": (-.72549, 1.19994, .31652, .00138, -.00735)}
X_IN = .50                     # inner wall of the wheel housings
ZF = .225                      # cabin floor
YN, YT = -2.060, 2.170         # the foremost and the rearmost face
SPEED, REVS, RED = 300, 7000, 6500                 # the dials' ends (the rev counter's: the limiter and 400 more, rounded up), the red from the limiter, 6500
HUB = "c_C8CACC"
SEAT, HARD, FACE, DIALC = "c_4A3B34", "c_141416", "c_060608", "c_1A1A1B"

def lin(c): return ((c + .055) / 1.055) ** 2.4 if c > .04045 else c / 12.92
NEW_MATS.update({"paint": ((.60, .02, .02), 0, .5), "dark": ((.02, .02, .022), 0, .5), "tyre": ((.015, .015, .016), 0, .9),
                 "chrome": ((.80, .80, .82), 1.0, .5), "lamp": ((.9, .9, .8), 0, .3), "amber": ((1, .35, .02), 0, .4),
                 "red": ((.6, .02, .02), 0, .4), "white": ((.9, .9, .9), 0, .5), "plate": ((.85, .85, .82), 0, .6)})
def mat(name):
    m = bpy.data.materials.get(name)
    if m: return m
    if name.startswith("c_"): col, metal, rough = tuple(lin(int(name[i:i + 2], 16) / 255) for i in (2, 4, 6)), 0.0, .5
    else: col, metal, rough = NEW_MATS[name]
    m = bpy.data.materials.new(name); m.use_nodes = True; b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*col, 1); b.inputs["Metallic"].default_value = metal; b.inputs["Roughness"].default_value = rough
    m.use_backface_culling = True
    return m
def lerp(a, b, t): return a + (b - a) * t

# ------------------------------------------------------------------ the hull's rings
def up(z):
    """A height as measured on the drawing, where she sits low, at the published unladen height: the body is 3 cm higher on its
    wheels, and the last centimetre is spread over the glass and roof."""
    return z + .030 + max(0, z - .845) * .028
# Half a ring: 1 sill, 2 side low, 3 widest, 4 shoulder, 5 the windows' foot (the wing's crest ahead of it), 6 the roof's edge (the
# bonnet's ahead of it, the glass' behind), 7 between, 8 the middle. Each (x, height as drawn) or (x, height, its own station).
RINGS = [
    (-2.052, (.360, .235), (.400, .270), (.410, .350), (.400, .420), (.380, .445), (.300, .455), (.170, .457), (0, .458)),       # the nose's face
    (-1.985, (.500, .160), (.535, .210), (.548, .340), (.540, .440), (.515, .485), (.435, .500), (.250, .505), (0, .507)),
    (-1.870, (.645, .145), (.698, .210), (.708, .350), (.696, .478), (.655, .550), (.550, .582), (.300, .594), (0, .600)),
    (-1.690, (.728, .140), (.780, .210), (.792, .370), (.780, .540), (.732, .627), (.605, .659), (.320, .671), (0, .677)),
    (-1.545, (.775, .140), (.828, .210), (.842, .420), (.828, .580), (.768, .678), (.635, .707), (.340, .720), (0, .725)),       # the front arch's fore foot
    (-1.200, (.790, .140), (.846, .220), (.862, .625), (.848, .690), (.780, .750), (.660, .782), (.350, .798), (0, .803)),
    (-.840, (.785, .145), (.840, .220), (.858, .500), (.840, .690), (.770, .797), (.680, .824), (.360, .840), (0, .846)),
    (-.420, (.770, .145), (.812, .240), (.830, .500), (.817, .717), (.750, .838), (.700, .850, -.360), (.380, .878, -.475), (0, .888, -.515)),   # the screen's foot, bowed
    (.080, (.770, .145), (.812, .240), (.830, .500), (.817, .717), (.748, .845), (.585, 1.172), (.360, 1.197), (0, 1.206)),      # the roof's front edge
    (.500, (.770, .145), (.812, .240), (.830, .500), (.817, .717), (.748, .848), (.598, 1.190), (.370, 1.221), (0, 1.234)),      # its highest line
    (1.030, (.785, .145), (.845, .250), (.863, .600), (.852, .735), (.765, .872), (.582, 1.145), (.360, 1.175), (0, 1.187)),     # the hatch's front edge
    (1.300, (.790, .150), (.852, .250), (.8675, .680), (.858, .760), (.785, .890), (.698, .985), (.430, 1.108), (0, 1.155)),
    (1.620, (.765, .170), (.830, .270), (.845, .560), (.836, .740), (.775, .876), (.700, .956), (.430, 1.046), (0, 1.079)),
    (1.900, (.650, .215), (.722, .300), (.750, .500), (.748, .730), (.715, .848), (.658, .920), (.430, .958), (0, .972)),        # the hatch's rear edge
    (2.085, (.580, .262), (.632, .320), (.655, .500), (.660, .700), (.650, .770), (.600, .785), (.350, .792), (0, .795)),        # the tail's face
]
def ring(r):
    y = r[0]; pts = [V((0, y, up(r[1][1])))]
    for q in r[1:]: pts.append(V((q[0], q[2] if len(q) > 2 else y, up(q[1]))))
    return pts
R_ = [ring(r) for r in RINGS]
NOSE, N1, N2, N3, A0, A1, A2, S, F0, F1, H0, H1, H2, H3, TAIL = range(15)

def line_at(k, y):
    """Where the line of the rings' points `k` stands at the station y."""
    p = [r[k] for r in R_]; y = min(max(y, p[0].y), p[-1].y)
    for a, b in zip(p, p[1:]):
        if a.y <= y <= b.y: return lerp(a, b, (y - a.y) / (b.y - a.y)) if b.y > a.y else a.copy()
def skin(y, z, k0=1, k1=6):
    """The body's side at the station y and the height z, between the ring points k0 and k1."""
    q = [line_at(k, y) for k in range(k0, k1 + 1)]
    for a, b in zip(q, q[1:]):
        if a.z <= z <= b.z: return lerp(a, b, (z - a.z) / (b.z - a.z))
    return q[0] if z < q[0].z else q[-1]
def deck(x, y):
    """The upper surface at the station y, x to the left: from the middle to the wing's crest."""
    q = [line_at(k, y) for k in (8, 7, 6, 5)]
    for a, b in zip(q, q[1:]):
        if a.x <= x <= b.x: return lerp(a, b, (x - a.x) / (b.x - a.x))
    return q[-1]
def normal(f, a, b, d=.004):
    n = (f(a + d, b) - f(a - d, b)).cross(f(a, b + d) - f(a, b - d)).normalized(); return n
def side_n(y, z):
    n = normal(skin, y, z); return n if n.x > 0 else -n
def deck_n(x, y):
    n = normal(deck, x, y); return n if n.z > 0 else -n

def hull():
    """The rings joined. A field that twists is parted along the fold that leaves it convex."""
    p = Part(); rs = [full(r) for r in R_]; k = len(rs[0]); vs = [q for r in rs for q in r]; fs = [list(range(k)), list(range(len(vs) - k, len(vs)))]
    for i in range(len(rs) - 1):
        for j in range(k):
            a, b, c, d = i * k + j, i * k + (j + 1) % k, (i + 1) * k + (j + 1) % k, (i + 1) * k + j; A, B, C, D = (vs[x] for x in (a, b, c, d))
            tw = (B - A).cross(D - A).normalized().dot(C - A) if (B - A).cross(D - A).length else 0
            if abs(tw) < .002: fs.append([a, b, c, d]); continue
            mid = (A + B + C + D) / 4; out = mid - V((0, mid.y, .58)); m1, m2 = (A + C) / 2, (B + D) / 2
            if (m1 - m2).dot(out) > 0: fs += [[a, b, c], [a, c, d]]
            else: fs += [[a, b, d], [b, c, d]]
    return p.add(vs, fs, PAINT)

def arch_line(y, r): return [(y + r * math.cos(math.pi * i / 8), RW + (r + RUP * (y > 0)) * math.sin(math.pi * i / 8)) for i in range(9)]
def arch_cut(y):
    l = arch_line(y, RA); return [(l[0][0], -.2)] + l + [(l[-1][0], -.2)]

def groove(b, path, normals, tree, g=G):
    """A shut line: a V along points of the surface, as wide as it is deep."""
    snap = lambda q: tree.find_nearest(V(q))[0]
    path = [snap(q) for q in path]; normals = [V(n) for n in normals]; secs = []; i = 0
    while i < len(path) - 1:                                           # a point more where the straight line leaves the hull by over 2.5 mm
        far = max((((snap(lerp(path[i], path[i + 1], t)) - lerp(path[i], path[i + 1], t)).length, t) for t in (.2, .35, .5, .65, .8)))
        if far[0] > .0025 and (path[i + 1] - path[i]).length > .08: path.insert(i + 1, snap(lerp(path[i], path[i + 1], far[1]))); normals.insert(i + 1, lerp(normals[i], normals[i + 1], far[1]))
        else: i += 1
    for i, (q, n) in enumerate(zip(path, normals)):
        n = V(n).normalized(); a = (path[i] - path[i - 1]).normalized() if i else None; c = (path[i + 1] - path[i]).normalized() if i < len(path) - 1 else None
        if a is None: s = n.cross(c); m = 1
        elif c is None: s = n.cross(a); m = 1
        else:
            s1, s2 = n.cross(a).normalized(), n.cross(c).normalized(); s = s1 + s2; m = min(2.0, 2 / max(.3, s.length_squared) * s.length / 1) if s.length else 1
        s = s.normalized() * g * 1.2 * max(1, m)                     # as wide as deep at the surface
        secs.append([q - n * g, q + s + n * .02, q - s + n * .02])
    boolean(b, Part().loft(secs, DARK))
def flip(q): return V((-q[0], q[1], q[2]))

def sheet(shell, outline, hint, deep):
    """The pane of a window: the shell's own skin inside the outline, `deep` behind it and 6 mm thick, so that it follows every fold."""
    n = newell(outline); n = n if n.dot(V(hint)) > 0 else -n
    o = to_obj("pane", Part().add([v.co for v in shell.vertices], [list(q.vertices) for q in shell.polygons], PAINT), True)
    boolean(o, Part().prism(outline, n, -.30, .10, "c_000001"), "INTERSECT")
    names = [m.name for m in o.data.materials]; bm = bmesh.new(); bm.from_mesh(o.data); bpy.data.objects.remove(o)
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if names[f.material_index] != PAINT or f.normal.dot(n) < .15], context="FACES")
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4); bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(.5), verts=bm.verts, edges=bm.edges)
    bm.normal_update(); bm.verts.index_update(); k = len(bm.verts)
    top = [v.co - n * deep for v in bm.verts]; low = [q - n * .006 for q in top]
    fs = [[v.index for v in f.verts] for f in bm.faces] + [[k + v.index for v in reversed(f.verts)] for f in bm.faces]
    for e in bm.edges:
        if len(e.link_faces) == 1: a, c = e.verts[0].index, e.verts[1].index; fs.append([a, c, k + c, k + a])
    bm.free(); return Part().add(top + low, fs, "glass")

# the windows' outlines on the left, as drawn: (station, height) at the side; the screen and the hatch by how far between two rings
SIDE = [(-.262, .866), (.985, .892), (1.052, .952), (.925, 1.108), (.450, 1.134), (.115, 1.120)]
def side_outline(grow=0.0):
    o = [skin(y, up(z)) for y, z in SIDE]; c = sum(o, V()) / len(o)
    if not grow: return o
    return inset(o, [-grow] * len(o), (1, 0, 0))[0]
def between(i, v, k, u):
    """On the field between the rings i and i+1 (v) and the ring points k and k+1 (u)."""
    return lerp(lerp(R_[i][k], R_[i + 1][k], v), lerp(R_[i][k + 1], R_[i + 1][k + 1], v), u)
def top_outline(rows, edge):
    """rows: (ring, v) from the front to the back; `edge`: how far from the edge (point 6) to the line inside it (7), row by row."""
    left = [between(i, v, 6, e) for (i, v), e in zip(rows, edge)]
    (a, va), (z, vz) = rows[0], rows[-1]
    front = [between(a, va, 7, 1), between(a, va, 7, 0)]; back = [between(z, vz, 7, 0), between(z, vz, 7, 1)]
    half = front + left + back                                    # middle front, along the left, middle back
    return half + [mx(q) for q in half[-2:0:-1]]
def screen_outline(m=0.0): return top_outline([(S, .060 - m), (S, .955 + m)], [.11 - 3 * m, .12 - 3 * m])
def hatch_outline(m=0.0): return top_outline([(H0, .09 - 1.2 * m), (H1, 0.0), (H2, 0.0), (H2, .93 + m)], [.13 - 3 * m, .10 - 3 * m, .10 - 3 * m, .12 - 3 * m])

def body():
    b = to_obj("body_new", hull(), True); shell = b.data.copy(); tree = BVHTree.FromPolygons([v.co for v in shell.vertices], [list(q.vertices) for q in shell.polygons])
    a = Part()
    for y in (YF, YR): a.prism_x(arch_cut(y), X_IN, .95, DARK); a.prism_x(arch_cut(y), -.95, -X_IN, DARK)
    boolean(b, a)
    # the room inside: the hull's rings moved inward; the floor steps up behind the rear seats
    def inner(i, zf, dy=0.0, flat=None, ys=None, wide=9.0):                   # wide: the lining's half width at the doors and beside the rear seats, from the form
        r = R_[i]
        q = [V((0, 0, zf)), V((r[2].x - T - .01, 0, zf)), V((r[3].x - T, 0, max(r[3].z, zf + .05))), V((r[4].x - T, 0, max(r[4].z, zf + .08))), V((r[5].x - T, 0, r[5].z - .6 * T)), V((r[6].x - T, 0, r[6].z - TR)), V((r[7].x, 0, r[7].z - TR)), V((0, 0, r[8].z - TR))]
        if flat is not None:
            for p in q[4:]: p.z = flat
            q[4].x = r[5].x - T; q[5].x = .45; q[6].x = .22
        for p in q: p.x = min(p.x, wide)
        for k, p in enumerate(q): p.y = r[0].y + dy + (ys[k] if ys else 0)
        return q
    cr = [inner(S, ZF, .03, flat=R_[S][5].z - .035, ys=[0, 0, 0, 0, 0, -.05, -.09, -.10], wide=.65), inner(F0, ZF, .035, wide=.65), inner(F1, ZF, wide=.65), inner(H0, .50, wide=.58), inner(H1, .60), inner(H3, .60, -.05)]
    cav = to_obj("cavity", Part().loft([full(r) for r in cr], LINING), True)
    boolean(cav, Part().box((-.54, -.86, ZF), (.54, -.30, .60), LINING), "UNION")                       # the footwell, ahead between the wheel housings
    g = Part()
    hb = lambda y: [(y + .40, -.2), (y + .40, .70), (y - .40, .70), (y - .40, -.2)]          # the housings inside are boxes
    for y in (YF, YR): g.prism_x(hb(y), X_IN - .035, .95, LINING); g.prism_x(hb(y), -.95, -X_IN + .035, LINING)
    boolean(cav, g)
    cp = Part().add([v.co for v in cav.data.vertices], [list(q.vertices) for q in cav.data.polygons], LINING); bpy.data.objects.remove(cav)
    boolean(b, cp)

    # windows: a hole through the wall, the pane behind the skin
    glass = Part()
    def window(out, wide, hint, deep=.17):
        n = newell(out); n = n if n.dot(V(hint)) > 0 else -n
        boolean(b, Part().prism(out, n, -deep, .08, RUBBER)); s = sheet(shell, wide, hint, .012); glass.add(s.v, [i for i, _ in s.f], "glass")
    window(screen_outline(), screen_outline(.018), (0, -1, 1), .10); window(hatch_outline(), hatch_outline(.022), (0, 1, 1.5))
    o, w = side_outline(), side_outline(.012)
    window(o, w, (1, 0, 0), .26); window([mx(q) for q in o], [mx(q) for q in w], (-1, 0, 0), .26)      # deeper: the lining stands well inside

    # shut lines
    def side_groove(path):
        for f in (V, flip): groove(b, [f(skin(y, z)) for y, z in path], [f(side_n(y, z)) for y, z in path], tree)
    zs = lambda y, k: line_at(k, y).z
    side_groove([(-.430, zs(-.43, 5) - .002), (-.440, zs(-.44, 4)), (-.452, zs(-.452, 3)), (-.460, up(.300)), (.572, up(.300)), (.612, zs(.612, 3)), (.636, zs(.636, 4)), (.632, zs(.632, 5)), (.630, up(.876))])
    def top_groove(path):
        groove(b, path, [deck_n(max(.01, abs(q.x)), q.y) if q.x >= 0 else flip(deck_n(max(.01, -q.x), q.y)) for q in path], tree)
    YB = -1.655                                                         # the bonnet's front edge
    L6 = lambda y: line_at(6, y)
    for f in (V, flip):                                                # the bonnet's sides, on the wings' inner fold; round the lids
        top_groove([f(L6(y)) for y in (-.44, A_(A2), A_(A1), A_(A0), YB, A_(N3), A_(N2))])
        top_groove([f(deck(.392, YB - .004)), f(deck(.392, A_(N3))), f(deck(.392, A_(N2) + .004)), f(deck(L6(A_(N2)).x - .002, A_(N2) + .004))])
    top_groove([flip(deck(L6(YB).x - .004, YB)), flip(line_at(7, YB)), V(line_at(8, YB)), V(line_at(7, YB)), deck(L6(YB).x - .004, YB)])
    # the opening in the nose, for the cooler and the radiator: the plate leaves a slot over it and one under it
    yn = R_[NOSE][0].y
    boolean(b, Part().box((-.250, yn - .02, up(.278)), (.250, yn + .035, up(.443)), DARK))
    # the underside is trim
    me = b.data; names = [m.name for m in me.materials]; di, pi = names.index(DARK), names.index(PAINT)
    for q in me.polygons:
        if q.material_index == pi and q.normal.z < -.9 and q.center.z < .45: q.material_index = di

    # ---------------------------------------------- what stands proud
    d = Part()
    def plan(half, inner_half, z0, z1, m=DARK):
        pts = [(-x, y) for x, y in half[::-1]] + list(half) + list(inner_half) + [(-x, y) for x, y in inner_half[::-1]]
        d.prism([(x, y, z0) for x, y in pts], (0, 0, 1), 0, z1 - z0, m)
    # the middle pillar: a dark post over the pane
    for f in (V, flip):
        y0, y1 = .592, .668; z0, z1 = up(.868), up(1.140)
        d.prism([f(skin(y1, z0)), f(skin(y1 - .024, z1)), f(skin(y0 - .024, z1)), f(skin(y0, z0))], f(side_n(.63, up(1.0))), -.030, .003, DARK)
    # the nose: turn light over driving lamp, a blank plate between the slots, the grille in the chin
    for sg in (1, -1):
        cols = [(.330, YN), (.450, YN + .012), (.630, YN + .125)]; zn = [up(z) for z in (.295, .390, .441)]
        vs = [(sg * x, y, z) for x, y in cols for z in zn] + [(sg * (x - .02 * (i > 1)), y + .05, z) for i, (x, y) in enumerate(cols) for z in (zn[0], zn[2])]; fs = []
        for i in range(2):
            fs += [([3 * i, 3 * i + 3, 3 * i + 4, 3 * i + 1], "lamp"), ([3 * i + 1, 3 * i + 4, 3 * i + 5, 3 * i + 2], "amber"), ([3 * i + 2, 3 * i + 5, 12 + 2 * i, 10 + 2 * i], DARK), ([3 * i, 3 * i + 3, 11 + 2 * i, 9 + 2 * i], DARK), ([9 + 2 * i, 11 + 2 * i, 12 + 2 * i, 10 + 2 * i], DARK)]
        d.add(vs, fs + [([0, 1, 2, 10, 9], DARK), ([6, 7, 8, 14, 13], DARK)], DARK)
    d.slab((0, yn, up(.358)), (0, -1, 0), (1, 0, 0), .498, .092, .004, .042, "plate")
    c0, c1 = V((0, R_[NOSE][1].y, R_[NOSE][1].z)), V((0, R_[N1][1].y, R_[N1][1].z)); cn = V((0, (c1.z - c0.z), -(c1.y - c0.y))).normalized(); cn = cn if cn.y < 0 else -cn
    d.slab(lerp(c0, c1, .42), cn, (1, 0, 0), .76, .050, .004, .012, DARK)
    # the tail: the lamps round the corners, a blank plate, the bumper with its two pads, the exhaust
    zt = [up(z) for z in (.598, .676, .755)]; yt = R_[TAIL][0].y
    for sg in (1, -1):
        cols = [(.285, yt + .014), (.440, yt + .014), (.662, yt + .012), (.722, 1.985)]; k = len(cols)
        vs = [(sg * x, y, z) for x, y in cols for z in zt] + [(sg * (x - .03 * (i > 1)), y - .05, z) for i, (x, y) in enumerate(cols) for z in (zt[0], zt[2])]
        o = 3 * k; fs = []
        for i in range(k - 1):
            fs.append(([3 * i, 3 * i + 3, 3 * i + 4, 3 * i + 1], "red")); fs.append(([3 * i + 1, 3 * i + 4, 3 * i + 5, 3 * i + 2], ("white", "amber", "amber")[i]))
            fs += [([3 * i + 2, 3 * i + 5, o + 2 * i + 3, o + 2 * i + 1], DARK), ([3 * i, 3 * i + 3, o + 2 * i + 2, o + 2 * i], DARK), ([o + 2 * i, o + 2 * i + 2, o + 2 * i + 3, o + 2 * i + 1], DARK)]
        e = 3 * (k - 1); u = o + 2 * (k - 1); fs += [([0, 1, 2, o + 1, o], DARK), ([e, e + 1, e + 2, u + 1, u], DARK)]
        d.add(vs, fs, DARK)
    d.slab((0, yt, up(.672)), (0, 1, 0), (1, 0, 0), .50, .11, .012, .012, "plate")
    plan([(.600, YT - .020), (.690, YT - .080), (.768, 1.90), (.846, 1.60)], [(.62, 1.95)], up(.392), up(.548), PAINT)
    for sg in (1, -1): d.slab((sg * .400, YT - .020, up(.440)), (0, 1, 0), (1, 0, 0), .42, .092, .020, .012, DARK)
    d.disc((.330, YT - .035, up(.262)), (0, 1, 0), (1, 0, 0), .040, 6, .0, .14, "chrome", FACE)
    # the lip round the hatch: along the glass' foot, deeper across the tail. The car's signature
    lid = lambda x, y: tree.ray_cast(V((x, y, 3)), V((0, 0, -1)))[0]     # the skin under the lip
    path = [((.680, 1.240, 1.020), .004, .012, (.656, 1.236)), ((.715, 1.310, .982), .012, .022, (.658, 1.300)), ((.722, 1.620, .952), .022, .030, (.658, 1.620)),
            ((.690, 1.960, .948), .038, .050, (.622, 1.866)), ((.560, 2.095, .952), .032, .052, (.480, 1.866)), ((0, 2.128, .955), .032, .052, (0, 1.866))]
    secs = []                                                           # each: its middle line, how far over and under it, and the inner edge, which lies on the glass' frame
    for i, ((x, y, z), hi, lo, (xi, yi)) in enumerate(path):
        y0 = path[max(0, i - 1)][0]; y2 = path[min(len(path) - 1, i + 1)][0]; t = V((y2[0] - y0[0], y2[1] - y0[1], 0)).normalized()
        if i == len(path) - 1: t = V((-1, 0, 0))
        o = V((t.y, -t.x, 0)); c = V((x, y, up(z))); g = lid(xi, yi).z    # o: outward in plan
        secs.append([c + o * .012 + V((0, 0, hi)), c + o * .004 - V((0, 0, lo)), V((xi, yi, g - .012)), V((xi, yi, g + .012))])
    d.loft(secs + [[mx(q) for q in s] for s in secs[-2::-1]], DARK)
    for f in (V, flip):
        sg = f((1, 0, 0)).x
        # the side strip, in the body's colour
        ys = (-.515, .770); z = up(.560); secs = []
        for y in ys:
            q, n = skin(y, z), side_n(y, z); u = V((0, 0, .017)); secs.append([f(p) for p in (q - u - n * .012, q - u + n * .015, q + u + n * .015, q + u - n * .012)])
        d.loft(secs, PAINT)
        q, n = skin(.510, up(.705)), side_n(.510, up(.700)); d.slab(f(q), f(n), (0, 1, 0), .185, .034, .018, .012, DARK)                    # door handle
        d.prism([f(p) for p in ((.755, -.165, up(.806)), (.925, -.150, up(.812)), (.915, -.150, up(.914)), (.765, -.165, up(.918)))], (0, 1, 0), 0, .100, PAINT, "c_9EADBD")      # mirror, its glass to the rear
    # wipers: two at the screen's foot, one on the hatch
    for off, w in ((-.30, .46), (.26, .46)):
        q = between(S, .105, 7, 1 - abs(off) / R_[S][7].x); q.x = off; n = V((0, -math.sin(math.radians(29)), math.cos(math.radians(29)))); d.slab(q, n, (1, .10 * (1 if off < 0 else -.3), 0), w, .020, .020, .004, DARK)
    q0, q1 = between(H1, .55, 7, .55), between(H2, .75, 7, .62); m = (q0 + q1) / 2; u = q1 - q0; n = V((.12, .42, 1)).normalized(); d.slab(m + n * .004, n, u, u.length, .022, .018, .004, DARK)
    R = NS(); R.width = 2 * max(abs(q.x) for q in d.v if not -.2 < q.y < 0); return b, d, glass, R
def tidy(o):
    """Fields that meet almost flat become one, for the cuts leave many: within 8 degrees on the sides, 2.6 on the bonnet and the roof, whose crown shows."""
    bm = bmesh.new(); bm.from_mesh(o.data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    low = lambda e: max(v.co.z for v in e.verts) < .80 and min(abs(v.co.x) for v in e.verts) > .30
    for deg, some in ((2.6, lambda e: True), (8, low)):
        bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(deg), verts=bm.verts, edges=[e for e in bm.edges if some(e)], delimit={"MATERIAL"})
    if LINING in o.data.materials:                                       # the room's walls: 14 degrees, for they are dark; the headlining keeps its height
        li = o.data.materials.find(LINING); walls = lambda e: all(f.material_index == li for f in e.link_faces) and max(v.co.z for v in e.verts) < 1.05
        bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(14), verts=[v for v in bm.verts if all(walls(e) for e in v.link_edges)], edges=[e for e in bm.edges if walls(e)], delimit={"MATERIAL"})
    bm.to_mesh(o.data); bm.free()
def A_(i): return R_[i][0].y

def wheel(side, w):
    """A 12-sided tyre on a 16-inch wheel of the car's own: six flat spokes out to the rim, set back, round a plain middle. 92 triangles."""
    n = 12; vs = []; fs = []; prof = [(-w, RW), (w - .016, RW), (w, .212), (w - .040, .085)]; k = len(prof)
    for i in range(n):
        a = 2 * math.pi * (i + .5) / n; vs += [(side * x, r * math.cos(a), r * math.sin(a)) for x, r in prof]
    for i in range(n):
        a, b = k * i, k * ((i + 1) % n)
        fs += [([a, b, b + 1, a + 1], "tyre"), ([a + 1, b + 1, b + 2, a + 2], "tyre"), ([a + 2, b + 2, b + 3, a + 3], DARK if i % 2 else HUB)]
    fs += [([k * i for i in range(n)][::-1], "tyre"), ([k * i + 3 for i in range(n)], HUB)]
    return Part().add(vs, fs, "tyre")

# ------------------------------------------------------------------ the cabin
# From the form: 0.585 from the steering wheel to the brake pedal, 1.310 to the rear seat's back, 0.950 over the front seat, 1.300 wide.
# From photographs of the later dashboard, by proportion: one arched hood over four dials in a row that runs on into the middle
# vents, a high console, seats with their headrests in one piece. The rest is ASSUMED.
DX = .36                                    # the driver sits here
WY, WZ = -.215, .760                        # the steering wheel's hub
YD0 = -.485                                 # the dashboard's front, at the scuttle
DN = V((0, .13, .035)).normalized()         # the instrument face looks at the driver
DUP = V((0, -.035, .13)).normalized()       # up the face
DC = V((DX, -.362, .818))                   # its middle
DIALS = {"needle_speed": .056, "needle_revs": -.056}
def furniture():
    c = Part()
    # the front seats, headrest and all: cushion, back, narrower over the shoulders
    for x in (DX, -DX):
        c.prism_x([(-.16, ZF - .02), (.42, ZF - .02), (.50, ZF + .15), (.36, ZF + .125), (-.17, ZF + .17)], x - .24, x + .24, SEAT)
        a = [(x + s * .235, y, z) for s, y, z in ((-1, .36, ZF + .10), (1, .36, ZF + .10), (1, .50, ZF + .10), (-1, .50, ZF + .10))]
        m = [(x + s * .215, y, z) for s, y, z in ((-1, .455, ZF + .52), (1, .455, ZF + .52), (1, .575, ZF + .50), (-1, .575, ZF + .50))]
        t = [(x + s * .115, y, z) for s, y, z in ((-1, .525, ZF + .77), (1, .525, ZF + .77), (1, .605, ZF + .75), (-1, .605, ZF + .75))]
        c.loft([a, m, t], SEAT)
    c.prism_x([(.70, ZF - .02), (1.02, ZF - .02), (1.12, .81), (.98, ZF + .20), (.70, ZF + .19)], -.48, .48, SEAT)             # the small rear bench
    # the dashboard: one shape across, its hood arched over the dials and on to the middle
    xd = .665
    c.prism_x([(YD0, .60), (YD0 + .190, .66), (YD0 + .180, .765), (YD0 + .090, .780), (YD0 + .070, .868), (YD0, .875)], -xd, xd, HARD)
    hx = (DX + .235, DX + .195, DX, DX - .23, DX - .42); hz = (.775, .870, .918, .898, .795)               # low ahead, under the screen
    # one arched shell from the screen's foot to the brow over the dials
    c.loft([[(x, -.462, .5 * z + (.43 if 0 < i < 4 else .395)), (x, -.385, z), (x, y, z), (DX + (x - DX) * .95, y, z - .016), (DX + (x - DX) * .95, -.440, .5 * z + (.40 if 0 < i < 4 else .378))]
            for i, (x, z, y) in enumerate(zip(hx, hz, (-.345, -.320, -.312, -.320, -.345)))], HARD)
    P = lambda sx, t, h=0.0: DC + V((sx, 0, 0)) + DUP * t + DN * h
    def mark(pts, m):                                                   # a flat mark on a dial, facing the driver
        pts = [V(q) for q in pts]
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(DN) < 0: pts = pts[::-1]
        c.add(pts, [list(range(len(pts)))], m)
    def ray(cx, deg, r0, r1, hw, m):                                    # deg clockwise from straight up, as the driver sees it
        a = math.radians(deg); dd = V((-math.sin(a), math.cos(a))); p = V((dd.y, -dd.x))
        mark([P(cx + dd.x * r + p.x * w, dd.y * r + p.y * w, .0070) for r, w in ((r0, -hw), (r0, hw), (r1, hw), (r1, -hw))], m)
    c.slab(P(-.006, 0), DN, (1, 0, 0), .428, .112, .004, .06, FACE)
    for cx, t, rd in ((DIALS["needle_speed"], 0, .050), (DIALS["needle_revs"], 0, .050), (.146, -.006, .036), (-.146, -.006, .036)):
        mark([P(cx + rd * math.cos(math.pi * (k + .5) / 4), t + rd * math.sin(math.pi * (k + .5) / 4), .0055) for k in range(8)], DIALC)
    for cx in (.146, -.146): ray(cx, 60 if cx > 0 else -60, .004, .028, .003, "amber")      # the small ones, fixed
    for k in range(SPEED // 20 + 1): ray(DIALS["needle_speed"], -135 + 270 * k * 20 / SPEED, .036, .047, .0025, "white")        # every 20 km/h
    for k in range(REVS // 1000 + 1): ray(DIALS["needle_revs"], -135 + 270 * k * 1000 / REVS, .036, .047, .003, "red" if k * 1000 > RED else "white")   # every 1000 rpm
    c.slab((-.10, YD0 + .190, .742), V((0, 1, .235)), (1, 0, 0), .26, .062, .008, .012, FACE)                                 # the vents in the middle
    c.prism_x([(-.40, ZF - .02), (.62, ZF - .02), (.62, ZF + .22), (-.12, ZF + .20), (-.29, .66), (-.40, .66)], -.105, .105, HARD)      # console
    for x, w in ((DX + .13, .06), (DX + .02, .06), (DX - .09, .05)):                                      # pedals
        c.slab((x, -.795, ZF + .115), (0, 1, .3), (1, 0, 0), w, .08, .008, .012, SEAT)
    return c

def node(name, mesh, root, cols, at):
    """A part that moves: its own node, the given axes (columns: local X, Y, Z) and origin."""
    o = bpy.data.objects.new(name, mesh); root.users_collection[0].objects.link(o); o.parent = root
    m = Matrix.Identity(4)
    for i, col in enumerate(cols):
        for j in range(3): m[j][i] = col[j]
    for j in range(3): m[j][3] = at[j]
    o.matrix_world = m; return o

def split_off(me, take):
    """The faces whose numbers are in `take` out of a finished mesh, as a mesh of their own; every corner keeps its normal."""
    N = [[me.corner_normals[l].vector.copy() for l in q.loop_indices] for q in me.polygons]; out = []
    for want in (True, False):
        x = me.copy(); bm = bmesh.new(); bm.from_mesh(x); bm.faces.ensure_lookup_table()
        bmesh.ops.delete(bm, geom=[f for f in bm.faces if (f.index in take) != want], context="FACES"); bm.to_mesh(x); bm.free()
        x.normals_split_custom_set([n for i, ns in enumerate(N) if (i in take) == want for n in ns]); out.append(x)
    bpy.data.meshes.remove(me); return out
def joined(a, b):
    """Two finished meshes as one, every corner with its normal."""
    N = [c.vector.copy() for m in (a, b) for c in m.corner_normals]; names = [m.name for m in a.materials]; remap = []
    for m in b.materials:
        if m.name not in names: a.materials.append(m); names.append(m.name)
        remap.append(names.index(m.name))
    k = len(a.polygons); bm = bmesh.new(); bm.from_mesh(a); bm.from_mesh(b); bm.faces.ensure_lookup_table()
    for f in bm.faces[k:]: f.material_index = remap[f.material_index]
    bm.to_mesh(a); bm.free(); bpy.data.meshes.remove(b); a.normals_split_custom_set(N); return a
def part_mesh(name, part, angle=30):
    o = to_obj(name, part); me = finish(o, angle=angle); bpy.data.objects.remove(o); me.name = name; return me

def needle(name, root):
    """Origin on the dial's axis at its face; local -Y at the driver, local Z up the face; written straight up."""
    p = Part(); out = [(-.004, -.010), (.004, -.010), (.0015, .042), (-.0015, .042)]
    p.add([(x, -.003, z) for x, z in out] + [(x, -.006, z) for x, z in out], [[0, 1, 2, 3], [7, 6, 5, 4]] + [[i, 4 + i, 4 + (i + 1) % 4, (i + 1) % 4] for i in range(4)], "amber")
    at = DC + V((DIALS[name], 0, 0)) + DN * .0055; x = (-DN).cross(DUP)
    return node(name, part_mesh(name, p), root, (x, -DN, DUP), at)

def steering_wheel(root):
    """Origin at the hub; rim in local XZ, 0.380 across (ASSUMED); four spokes from a wide pad; the column along local +Y, away from the driver."""
    p = Part(); n = 12; s = .014; Rr = .190 - s; vs = []; fs = []
    for i in range(n):
        a = 2 * math.pi * i / n; cx, cz = math.cos(a), math.sin(a)
        vs += [((Rr + s) * cx, 0, (Rr + s) * cz), (Rr * cx, -s, Rr * cz), ((Rr - s) * cx, 0, (Rr - s) * cz), (Rr * cx, s, Rr * cz)]
    for i in range(n):
        for j in range(4): fs.append([4 * i + j, 4 * i + (j + 1) % 4, 4 * ((i + 1) % n) + (j + 1) % 4, 4 * ((i + 1) % n) + j])
    p.add(vs, fs, HARD)
    for z in (.030, -.050): p.box((-math.sqrt(Rr ** 2 - z ** 2), -.004, z - .012), (math.sqrt(Rr ** 2 - z ** 2), .014, z + .012), HARD)     # the spokes, two and two
    p.box((-.085, -.012, -.068), (.085, .020, .048), SEAT)               # the pad
    p.box((-.025, .020, -.025), (.025, .150, .025), HARD)                # column, into the dashboard
    t = math.radians(22); y = V((0, -math.cos(t), -math.sin(t))); x = V((-1, 0, 0)); z = x.cross(y)
    return node("steering_wheel", part_mesh("steering_wheel", p), root, (x, y, z), V((DX, WY, WZ)))

def gear_lever(root):
    """Origin at its pivot on the console; written standing in neutral along local Z."""
    p = Part(); p.box((-.010, -.010, 0), (.010, .010, .13), HARD); p.box((-.022, -.022, .12), (.022, .022, .175), FACE)
    t = math.radians(10); y = V((0, math.cos(t), -math.sin(t))); x = V((1, 0, 0)); z = x.cross(y)
    return node("gear_lever", part_mesh("gear_lever", p), root, (x, y, z), V((0, -.02, ZF + .205)))

def camera(root):
    cd = bpy.data.cameras.new("camera_forward"); cd.sensor_fit = "VERTICAL"; cd.angle_y = math.radians(75); cd.clip_start = .05
    o = bpy.data.objects.new("camera_forward", cd); root.users_collection[0].objects.link(o); o.parent = root
    t = math.radians(4.6); z = V((0, math.cos(t), math.sin(t))); x = V((-1, 0, 0)); y = z.cross(x)
    m = Matrix.Identity(4)
    for i, col in enumerate((x, y, z)):
        for j in range(3): m[j][i] = col[j]
    for j, v in enumerate((DX, .25, 1.03)): m[j][3] = v                  # the design note's eye
    o.matrix_world = m; return o

def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if SRC != "-":                                                      # the shared colours as the game writes them
        bpy.ops.import_scene.gltf(filepath=SRC)
        for o in list(bpy.data.objects): bpy.data.objects.remove(o)
        for m in list(bpy.data.materials):
            if m.name.startswith("paint_") or m.name.startswith("c_"): bpy.data.materials.remove(m)
            else: m.use_backface_culling = True
        if "paint" in bpy.data.materials: bpy.data.materials["paint"].node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*NEW_MATS["paint"][0], 1)
    sc = bpy.context.scene; ob = bpy.data.objects
    root = bpy.data.objects.new(CAR, None); sc.collection.objects.link(root)
    b, det, glass, R = body(); tidy(b)
    tmp = bpy.data.objects.new("t", b.data.copy()); sc.collection.objects.link(tmp); tmp.data = finish(tmp, mirror=True); sh = checks(tmp); bpy.data.objects.remove(tmp)
    print("OUT shell alone: %d triangles, open edges %d, points without a mirror twin %d" % (sh["tris"], sh["open_edges"], sh["unmirrored_verts"]))
    nb = finish(b, det, mirror=True); bpy.data.objects.remove(b)
    def fixed(name, me):
        o = bpy.data.objects.new(name, me); sc.collection.objects.link(o); o.parent = root; return o
    li = [m.name for m in nb.materials].index(LINING)                   # the room inside is the cabin's (STYLE rule 6)
    lining, nb = split_off(nb, {q.index for q in nb.polygons if q.material_index == li}); nb.name = "body"; fixed("body", nb); tris_lining = len(lining.polygons)
    fixed("glass", part_mesh("glass", glass))
    co = to_obj("n", furniture())                                       # the flat marks on the dials face the driver
    bm = bmesh.new(); bm.from_mesh(co.data)
    bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if all(e.is_boundary for e in f.edges) and f.normal.dot(DN) < 0])
    bm.to_mesh(co.data); bm.free(); cm = finish(co); bpy.data.objects.remove(co); cm = joined(cm, lining); cm.name = "cabin"; fixed("cabin", cm)
    for side, front, name in ((1, True, "wheel_fl"), (-1, True, "wheel_fr"), (1, False, "wheel_rl"), (-1, False, "wheel_rr")):
        x, back, h, dy, dz = WHEELS[name]; o = fixed(name, part_mesh(name, wheel(side, WF if front else WR), angle=40)); o.location = (x, back, h)
        o.rotation_mode = "QUATERNION"; o.rotation_quaternion = V((1, 0, 0)).rotation_difference(V((1, dy, dz)))
    needle("needle_speed", root); needle("needle_revs", root); steering_wheel(root); gear_lever(root); camera(root)
    bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)
    bpy.context.view_layer.update()
    lo = [1e9] * 3; hi = [-1e9] * 3
    for n in ("body", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr"):
        o = ob[n]
        for v in o.data.vertices:
            w = o.matrix_world @ v.co
            for i in range(3): lo[i] = min(lo[i], w[i]); hi[i] = max(hi[i], w[i])
    print("OUT size: length %.3f (4.230; nose %.3f, tail %.3f)  width without the mirrors %.3f, of its proud parts %.3f (1.735)  height %.3f (1.275)" % (hi[1] - lo[1], lo[1], hi[1], 2 * max(v.co.x for v in ob["body"].data.vertices if not -.2 < v.co.y < 0), R.width, hi[2]))
    print("OUT proud parts: %d triangles; the room's lining %d, counted with the cabin" % (tris_of(ob["body"]) + tris_lining - sh["tris"], tris_lining))
    cnt = {}
    for q in ob["body"].data.polygons: k = ob["body"].data.materials[q.material_index].name; cnt[k] = cnt.get(k, 0) + 1
    print("OUT body by material:", cnt)
    for n in ("body", "glass", "cabin", "wheel_fl", "steering_wheel", "needle_speed", "gear_lever"): print("OUT %-14s %s" % (n, checks(ob[n])))
    print("OUT materials:", sorted(m.name for m in bpy.data.materials if m.users))
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, CAR + ".blend"))
    if REN != "-":
        sun = rig()
        VIEWS.clear(); VIEWS.update({"front": ((-4.6, -6.0, 2.0), (0, .05, .58), 70, -130), "rear": ((4.6, 6.2, 2.2), (0, -.05, .58), 70, 55),
              "side": ((-13.0, 0.05, .9), (0, .05, .66), 105, -150), "nose": ((0, -13, .8), (0, 0, .62), 170, -150),
              "tail": ((0, 13, .8), (0, 0, .62), 170, 40), "low": ((-3.4, -4.6, .95), (0, -.3, .56), 60, -130), "top": ((-3.0, 2.6, 5.4), (0, .05, .5), 60, -130)})
        for v in VIEWS: shoot(v, os.path.join(REN, "%s.png" % v), sun)
        sc.camera = ob["camera_forward"]; sc.render.resolution_x, sc.render.resolution_y = 1280, 720; sc.render.filepath = os.path.join(REN, "eye.png")
        bpy.ops.render.render(write_still=True)
main()
