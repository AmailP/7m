# La Tozza, the short wide hatchback: engine behind the two seats, very wide rear arches. An original low-poly shape. Built from nothing.
# Run:  blender -b --python-exit-code 1 --python models/cars/tozza/build/001-build.py -- models/cars/paciosa/start.glb target/models/tozza <render folder or ->
# La Paciosa's starting file gives the shared materials, no shape.
# Axes: nose to -Y, Z up, metres, +X the car's left (the driver's side). Origin on the ground, mid-wheelbase.
# The figures and what each rests on: the table in models/cars/tozza/README.md.
import sys, os, math
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "helpers.py")).read())
from mathutils import Matrix

CAR = "tozza"
T = .035                       # wall of the shell
G = .010                       # groove
YF, YR = -1.215, 1.215         # wheel centres
RF, RR = .2745, .3035          # tyre radii: 190/55-340 and 220/55-365
WF, WR = .095, .110            # half sections
RAF, RAR = .320, .335          # arch radii
ZAF, ZAR = .285, .280          # and the heights of their centres
# The wheels at rest seen from this model (left, back, up), and how far the outward left end of each axle lies back and up of its
# right one, over a metre.
WHEELS = {"wheel_fl": (.67303, -1.21498, .25613, 0, .01070), "wheel_fr": (-.67298, -1.21500, .25633, .00003, -.01070),
          "wheel_rl": (.73698, 1.21494, .28620, -.00356, .04821), "wheel_rr": (-.73699, 1.21492, .28604, .00361, -.04818)}
XF_IN, XR_IN = .48, .58        # inner walls of the wheel housings
ZF = .22                       # cabin floor
DECK, YB = .775, .50           # the engine's cover behind the seats: its top, and the bulkhead at its front
YN, YT = -1.799, 1.865         # bumper faces: 0.584 ahead of the front axle, 0.650 behind the rear one
HUB = "c_B4B7BA"
TRIM, RED, BLUE, POD, FACE, INK = "c_3B3D40", "c_A3202B", "c_23498F", "c_2E2E31", "c_060608", "c_FF6A2A"
LINING = RED; CEIL = "c_29292B"

def lin(c): return ((c + .055) / 1.055) ** 2.4 if c > .04045 else c / 12.92
NEW_MATS.update({"paint": ((.55, .012, .025), 0, .5), "dark": ((.02, .02, .022), 0, .5), "tyre": ((.015, .015, .016), 0, .9),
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

# Faces that no eye reaches are left out (STYLE rule 6): a solid is made whole, so that its faces are turned outwards as one, and
# the faces in `unseen` are taken out after that.
def unsee(s, *k): s.unseen = getattr(s, "unseen", set()) | {len(s.f) + i for i in k}      # of the part made next
def prism_open(s, outline, n, d0, d1, m, m_top=None): s.unseen = getattr(s, "unseen", set()) | {len(s.f) + 1}; return Part.prism(s, outline, n, d0, d1, m, m_top)
def slab(s, c, n, u, w, h, proud, sink, m, m_top=None):
    s.unseen = getattr(s, "unseen", set()) | {len(s.f) + 1}; return Part.slab(s, c, n, u, w, h, proud, sink, m, m_top)
def fill_mesh(me, part, tri=False):
    names = []
    for _, m in part.f:
        if m not in names: names.append(m)
    bm = bmesh.new(); vs = [bm.verts.new(p) for p in part.v]; gone = []
    for k, (idx, m) in enumerate(part.f):
        try: f = bm.faces.new([vs[i] for i in idx])
        except ValueError: continue
        f.material_index = names.index(m)
        if k in getattr(part, "unseen", ()): gone.append(f)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6); bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-6)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bmesh.ops.delete(bm, geom=[f for f in gone if f.is_valid], context="FACES")
    if tri: bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")
    bm.to_mesh(me); bm.free()
    for n in names: me.materials.append(mat(n))

# ------------------------------------------------------------------ the hull's rings
# half ring: 0 bottom centre, 1 sill, 2 side's widest, 3 shoulder, 4 waist, 5 roof edge low, 6 roof edge, 7 top, 8 top centre
def ring(y, sill, side, shoulder, waist, edge=None, top=None, crown=0.0, back=0.0):
    """`edge` None: a deck, whose top runs from the waist to `crown`. `back`: how far the corner points stand ahead of the ring."""
    p = lambda q, d=0.0: V((q[0], y - d, q[1]))
    wa = p(waist, back)
    if edge is None: e5 = e6 = wa
    else: e6 = p(edge, back); e5 = e6 + (wa - e6).normalized() * .024 + V((.012, 0, 0)); e6 = e6 + V((-.012, 0, 0))
    t = p(top) if top else V((waist[0] * .55, y, lerp(edge[1] if edge else waist[1], crown, .72)))
    return [V((0, y, sill[1])), p(sill), p(side, back), p(shoulder, back), wa, e5.copy(), e6.copy(), t, V((0, y, crown))]

def rings():
    R = NS()
    R.A = ring(-1.719, (.63, .195), (.690, .600), (.660, .700), (.605, .737), crown=.750)                     # the nose's face
    R.B = ring(-1.654, (.64, .195), (.752, .600), (.690, .712), (.592, .762), crown=.790)                     # the bonnet's rounded lip
    R.C = ring(YF, (.745, .19), (.776, .600), (.712, .716), (.600, .806), crown=.854)                        # over the front axle
    R.E = ring(-.720, (.715, .19), (.738, .690), (.716, .760), (.660, .853), crown=.880)                     # scuttle
    R.F = ring(-.165, (.715, .19), (.742, .700), (.720, .762), (.664, .855), (.538, 1.264), crown=1.298)     # the roof's front edge
    R.H = ring(.560, (.715, .19), (.744, .710), (.722, .766), (.667, .854), (.554, 1.284), crown=1.328)      # the door's rear, where the air intakes begin; the roof's highest
    R.I = ring(.860, (.805, .19), (.830, .715), (.772, .768), (.667, .848), (.564, 1.250), crown=1.301)      # the rear arch's shoulder
    R.J = ring(1.215, (.845, .19), (.866, .605), (.795, .757), (.667, .842), (.564, 1.205), (.495, 1.222), 1.240, back=.05)   # the roof's rear edge
    R.K = ring(1.585, (.845, .345), (.860, .600), (.787, .735), (.667, .810), None, (.530, .816), .824, back=.05)              # the hatch meets the shoulder
    R.L = ring(1.765, (.825, .34), (.845, .500), (.822, .572), (.772, .600), None, (.540, .608), .612, back=.05)              # the tail's edge
    # the side windows' panels are flat, and their folds run beside the windows: up the screen's pillar and down the middle one
    R.F[4].y = -.450
    for k in range(4, 9): R.H[k].y = .490
    R.J[4].y = 1.220
    n = (R.J[4] - R.H[4]).cross(R.H[5] - R.H[4])
    for q in (R.F[5], R.J[5]): q.x = R.H[4].x - ((q.y - R.H[4].y) * n.y + (q.z - R.H[4].z) * n.z) / n.x
    n2 = (R.H[5] - R.F[5]).cross(R.H[4] - R.F[5]); R.F[4].x = R.F[5].x - ((R.F[4].y - R.F[5].y) * n2.y + (R.F[4].z - R.F[5].z) * n2.z) / n2.x
    for k in (4, 5): R.I[k] = lerp(R.H[k], R.J[k], (R.I[k].y - R.H[k].y) / (R.J[k].y - R.H[k].y))
    print("OUT waist and roof edge half widths:", [(round(r[4].x, 3), round(r[5].x, 3)) for r in (R.F, R.H, R.I, R.J)])
    R.all = [R.A, R.B, R.C, R.E, R.F, R.H, R.I, R.J, R.K, R.L]
    return R

def ring_at(R, y):
    """The section at y: along each of the rings' lines (its points may stand ahead of their ring)."""
    out = []
    for k in range(9):
        l = [r[k] for r in R.all]
        if y <= l[0].y: out.append(l[0].copy()); continue
        for a, b in zip(l, l[1:]):
            if a.y <= y <= b.y: out.append(lerp(a, b, (y - a.y) / (b.y - a.y))); break
        else: out.append(l[-1].copy())
    return out
def side_pt(R, y, z):                       # on the body's side between its low line and its roof edge
    r = ring_at(R, y)
    for a, b in zip(r[1:6], r[2:7]):
        if a.z <= z <= b.z and b.z > a.z: q = lerp(a, b, (z - a.z) / (b.z - a.z)); return V((q.x, y, z))
    raise ValueError((y, z))
def out_n(pts, hint):
    n = newell([V(p) for p in pts]); return n if n.dot(V(hint)) > 0 else -n

def arch_line(y, r, zc):                    # eight even steps, from the rear foot over the top to the front foot
    return [(y + r * math.cos(math.pi * i / 8), zc + r * math.sin(math.pi * i / 8)) for i in range(9)]
def arch_cut(y, r, zc):
    l = arch_line(y, r, zc); return [(l[0][0], -.2)] + l + [(l[-1][0], -.2)]
ARCHES = ((YF, RAF, ZAF, XF_IN, .788), (YR, RAR, ZAR, XR_IN, .873))      # axle, radius, centre's height, the housing's inner wall, the lip's face

def body():
    R = rings()
    b = to_obj("body_new", Part().loft([full(r) for r in R.all], PAINT), True)
    a = Part()
    for y, r, zc, xi, _ in ARCHES: a.prism_x(arch_cut(y, r, zc), xi, .95, DARK); a.prism_x(arch_cut(y, r, zc), -.95, -xi, DARK)
    boolean(b, a)
    # the room inside: from the scuttle to the hatch's foot; behind the bulkhead its floor is the engine's cover
    def inner(r, y, flat=None):
        x5, z5, x7, z7 = r[4].x, r[4].z, r[6].x, r[6].z
        q = [V((0, y, ZF)), V((.685, y, ZF)), V((.685, y, .755)), V((x5 - T, y, z5)), V((x7 - T, y, z7 - .5 * T)), V((x7 - .5 * T, y, z7 - T)), V((r[7].x, y, r[7].z - T)), V((0, y, r[8].z - T))]
        if flat is not None:
            for p in q[3:]: p.z = flat
            q[4].x = q[5].x = q[3].x
        return q
    cr = [inner(R.E, -.640, flat=.82), inner(R.F, -.135), inner(R.H, .56), inner(R.J, 1.130), inner(R.K, 1.480, flat=.795)]
    cav = to_obj("cavity", Part().loft([full(r) for r in cr], LINING), True)
    boolean(cav, Part().box((-.56, -.86, ZF), (.56, -.58, .56), LINING), "UNION")                       # the footwell, between the wheel housings
    boolean(cav, Part().box((-.95, YB, -.2), (.95, 1.9, DECK), LINING))
    cp = Part().add([v.co for v in cav.data.vertices], [list(q.vertices) for q in cav.data.polygons], LINING); bpy.data.objects.remove(cav)
    boolean(b, cp)

    # shut lines
    def groove(path, n):
        path = [V(q) for q in path]; n = V(n).normalized(); m = len(path); L = []; Rr = []
        for i in range(m):
            dp = (path[i] - path[i - 1]).normalized() if i > 0 else None
            dn = (path[i + 1] - path[i]).normalized() if i < m - 1 else None
            q = path[i]
            if dp is None: v = n.cross(dn)
            elif dn is None: v = n.cross(dp)
            else: vp, vn = n.cross(dp), n.cross(dn); v = (vp + vn) / (1 + vp.dot(vn))
            L.append(q + v * G / 2); Rr.append(q - v * G / 2)
        boolean(b, Part().prism(L + Rr[::-1], n, -G, .03, DARK))
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        # the door: its front edge curves forward from the waist, its rear one follows the seat; down the side, then over the shoulder to the waist
        for path in (((-.655, .305), (-.640, .690)), ((-.640, .698), (-.560, .838)), ((.512, .305), (.530, .706))):
            p = [f(side_pt(R, y, z)) for y, z in path]
            groove(p, out_n([p[0], f(side_pt(R, path[0][0] + .1, path[0][1])), p[-1]], (sg, 0, 0)))

    # windows: a hole through the wall, the pane 1 cm behind the skin
    glass = Part(); wins = {}
    def window(name, pts, margins, hint):
        pts = [V(q) for q in pts]; n = out_n(pts, hint); c = sum(pts, V()) / len(pts); pts = [q - n * (q - c).dot(n) for q in pts]   # flat
        o, n = inset(pts, margins, hint); wins[name] = (o, n)
        boolean(b, Part().prism(o, n, -.11, .06, DARK))
        o2, _ = inset(pts, [m - .012 for m in margins], hint); glass.prism(o2, n, -.020, -.014, "glass")
    e2 = V((R.E[4].x, R.E[4].y, R.E[4].z + .010)); e3 = R.F[6]
    window("screen", [mx(e2), e2, e3, mx(e3)], [.025, .050, .062, .050], (0, -1, 1))
    hatch = lambda x, t: lerp(V((x, R.J[8].y, lerp(R.J[8].z, R.J[7].z, abs(x) / .53))), V((x, R.K[8].y, lerp(R.K[8].z, R.K[7].z, abs(x) / .53))), t)      # on the hatch, t from the roof to its foot
    window("rear", [hatch(-.500, .985), hatch(.500, .985), hatch(.455, .10), hatch(-.455, .10)], [.012] * 4, (0, 1, 1))
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        S = lambda y, z: f(side_pt(R, y, z))
        window("door%+d" % sg, [S(-.330, .870), S(.450, .870), S(.450, 1.205), S(-.075, 1.205)], [0] * 4, (sg, 0, 0))
        window("quarter%+d" % sg, [S(.530, .870), S(1.185, .870), S(.985, 1.200), S(.530, 1.205)], [0] * 4, (sg, 0, 0))
    # the underside is dark, and so is the sill behind its cover
    me = b.data; names = [m.name for m in me.materials]; di, pi = names.index(DARK), names.index(PAINT)
    for q in me.polygons:
        if q.material_index == pi and q.normal.z < -.9 and q.center.z < .45: q.material_index = di

    # ---------------------------------------------- what stands proud
    d = Part()
    def bar(plan, section, m, hidden):
        """A bumper: `section` [(how far behind the face, z)] carried along the plan's half and its mirror; `hidden`: the section's sides left out, towards the body."""
        secs = []; k = len(plan)
        for i, (x, y) in enumerate(plan):
            a, c = V((*plan[max(i - 1, 0)], 0)), V((*plan[min(i + 1, k - 1)], 0)); t = (c - a).normalized(); n = V((-t.y, t.x, 0))
            if i == 0: n = V((0, 1 if y < 0 else -1, 0))
            elif n.x > 0: n = -n
            secs.append([V((x, y, z)) + n * o for o, z in section])
        j = len(section); f0 = len(d.f) + 2; d.unseen = getattr(d, "unseen", set()) | {f0 + i * j + h for i in range(2 * k - 1) for h in hidden}
        d.loft([[mx(p) for p in s] for s in secs[::-1]] + secs, m)
    # the nose: a deep bumper with two bars and a lip, round the corners to the arches
    bar([(.60, YN + .004), (.738, YN + .058), (.780, YF - RAF - .004)], [(.10, .583), (0, .578), (0, .468), (.045, .425), (.050, .270), (0, .235), (0, .180), (.10, .180)], TRIM, (7,))
    for x in (-.205, 0, .205): slab(d, (x, YN + .004, .512), (0, -1, 0), (1, 0, 0), .185, .070, .004, .015, FACE)                  # three air slots
    slab(d, (0, YN + .052, .366), (0, -1, 0), (1, 0, 0), .48, .110, .016, .02, "plate")
    # its face: two square lamps, the grille between them
    for sg in (1, -1):
        q = lambda x, y, z: V((sg * x, y, z)); yl = -1.738
        d.add([q(.365, yl, .588), q(.622, yl + .004, .588), q(.612, yl + .012, .732), q(.375, yl + .008, .732), q(.365, yl + .10, .588), q(.622, yl + .10, .588), q(.612, yl + .10, .732), q(.375, yl + .10, .732)],
              [([0, 1, 2, 3], "lamp"), [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0]], DARK)
        for x0, x1, m, k in ((.330, .480, "white", 3), (.480, .626, "amber", 5)):                                                 # side light, turn light
            unsee(d, k); prism_open(d, [q(x, YN, z) for x, z in ((x0, .487), (x1, .487), (x1, .537), (x0, .537))], (0, -1, 0), -.030, 0, m)
        slab(d, (sg * .500, YN + .052, .360), (0, -1, 0), (1, 0, 0), .155, .085, .030, .02, DARK, "lamp")                         # fog lamps
    slab(d, (0, -1.720, .636), (0, -1, 0), (1, 0, 0), .735, .098, .006, .02, FACE)
    # the bonnet's slot
    bz = lambda y: ring_at(R, y)[8].z
    c0 = V((0, -.965, bz(-.965))); u = (V((0, -.90, bz(-.90))) - V((0, -1.03, bz(-1.03)))).normalized()
    slab(d, c0, V((1, 0, 0)).cross(u), (1, 0, 0), .47, .085, .006, .03, FACE)
    # the tail: the bumper, dark valance and exhaust
    bar([(.715, YT), (.850, YT - .055), (.876, YR + RAR + .004)], [(.17, .512), (.012, .512), (0, .500), (0, .345), (.050, .272), (.17, .345)], TRIM, (5,))
    unsee(d, 4); d.prism_x([(1.66, .19), (1.772, .205), (1.80, .30), (1.66, .30)], -.60, .60, DARK)
    d.disc((.337, 1.765, .235), (0, 1, 0), (1, 0, 0), .036, 8, .085, .02, "chrome", FACE)
    # the hatch: plate, reversing lamps
    tail = lambda x, t: lerp(V((x, R.K[8].y, R.K[8].z)), V((x, R.L[8].y, R.L[8].z)), t)
    tn = out_n([tail(-.4, 0), tail(.4, 0), tail(0, 1)], (0, 1, 1))
    slab(d, tail(0, .50), tn, (1, 0, 0), .56, .125, .018, .02, "plate")
    for sg in (1, -1):
        slab(d, tail(sg * .365, .50), tn, (1, 0, 0), .115, .075, .034, .02, DARK, "white")
        # the lamps and the black louvres beside them, on the slope outside the hatch; above, the pillar's strip
        c8, c5, l5, l8 = [V((sg * p.x, p.y, p.z)) for p in (R.K[7], R.K[4], R.L[4], R.L[7])]
        P = lambda s, t: lerp(lerp(c8, c5, s), lerp(l8, l5, s), t)
        pn = out_n([c8, c5, l5, l8], (sg * .5, 1, 1))
        def patch(s0, s1, t0, t1, m, proud, s0b=None, s1b=None, skip=None):
            s0b = s0 if s0b is None else s0b; s1b = s1 if s1b is None else s1b
            if skip: unsee(d, skip)
            prism_open(d, [P(s0, t0), P(s1, t0), P(s1b, t1), P(s0b, t1)], pn, -.022, proud, DARK, m)
        patch(.03, .60, .02, .42, "amber", .016, s1b=.50, skip=4); patch(.03, .50, .42, .95, "red", .016, s1b=.40, skip=2)
        patch(.64, .95, .10, .93, FACE, .006, s0b=.45)
        j8, j5 = [V((sg * p.x, p.y, p.z)) for p in (R.J[7], R.J[6])]
        Q = lambda s, t: lerp(lerp(j8, j5, s), lerp(c8, c5, s), t)
        prism_open(d, [Q(.16, .15), Q(.86, .15), Q(.50, .95), Q(.12, .95)], out_n([j8, j5, c5, c8], (sg, 1, 1)), -.02, .016, FACE)
    # the lip over the hatch
    sec = lambda x, z: [V((x, 1.13, z - .008)), V((x, 1.205, z - .044)), V((x, 1.282, z + .004)), V((x, 1.274, z + .024)), V((x, 1.15, z + .012))]
    d.loft([sec(-.548, 1.226), sec(-.30, 1.244), sec(.30, 1.244), sec(.548, 1.226)], PAINT)
    # the air intakes ahead of the rear arches: the car's signature. A deep recess each, with slats across it
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        for (y0, y1, y1b, z0, z1, n) in ((.590, .845, .812, .535, .708, 2), (.592, .808, .790, .360, .512, 2)):
            c = [side_pt(R, y0, z0), side_pt(R, y1b, z0), side_pt(R, y1, z1), side_pt(R, y0, z1)]; c = [f(p) for p in c]
            nn = out_n(c, (sg, 0, 0)); m = sum(c, V()) / 4; c = [p - nn * (p - m).dot(nn) for p in c]
            boolean(b, Part().prism(c, nn, -.055, .05, FACE))
            for i in range(n):
                t = (i + 1) / (n + 1); a0, a1 = lerp(c[0], c[3], t), lerp(c[1], c[2], t); h = V((0, 0, .013)); i0 = -nn * .004; i1 = -nn * .034
                e = (a1 - a0).normalized() * .01; a0 = a0 - e; a1 = a1 + e
                d.add([a0 - h + i0, a1 - h + i0, a1 + h + i0, a0 + h + i0, a1 + h + i1, a0 + h + i1], [[0, 1, 2, 3], [3, 2, 4, 5]], TRIM)
    # the sills: from arch to arch, wider as the body widens
    for sg in (1, -1):
        secs = []
        for y, xo in ((YF + RAF + .02, .776), (.56, .776), (YR - RAR - .002, .862)):
            secs.append([V((sg * x, y, z)) for x, z in ((xo - .085, .174), (xo - .012, .174), (xo, .200), (xo - .016, .300), (xo - .085, .300))])
        unsee(d, 6, 11); d.loft(secs, TRIM)                                # the faces against the body are left out
    # wipers
    so, sn = wins["screen"]; a, c2 = so[0], so[1]
    if a.x > c2.x: a, c2 = c2, a
    u = (c2 - a).normalized(); v = sn.cross(u); v = v if v.z > 0 else -v; mid = (a + c2) / 2
    for off in (-.27, .22): d.slab( mid + u * off + v * .035, sn, u, .42, .022, .016, .012, DARK)
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        slab(d, f(side_pt(R, .548, .775)), f(V((1, 0, .1))), (0, 1, 0), .06, .04, .018, .012, DARK)                                # door handle
        d.slab((sg * .734, -.385, .905), (0, 1, 0), (1, 0, 0), .202, .100, .035, .045, DARK, "c_9EADBD")                          # mirror, its glass to the rear
    for y, r, zc, _, x1 in ARCHES:                                                                                                # arch lips, painted; the front one ends over the bumper
        for sg in (1, -1):
            end = -2 if y < 0 else -1; il = arch_line(y, r - .004, zc)[1:end]; ol = arch_line(y, r + .055, zc)[1:end]; x0 = x1 - .075; vs = []; fs = []; k = len(il)
            for (iy, iz), (oy, oz) in zip(il, ol): vs += [(sg * x0, iy, iz), (sg * x1, iy, iz), (sg * x0, oy, oz)]
            for i in range(k - 1):
                for j in range(3): fs.append([3 * i + j, 3 * i + (j + 1) % 3, 3 * i + 3 + (j + 1) % 3, 3 * i + 3 + j])
            fs += [[0, 1, 2], [3 * k - 1, 3 * k - 2, 3 * k - 3]]; d.unseen = getattr(d, "unseen", set()) | {len(d.f) + 3 * i + 2 for i in range(k - 1)}; d.add(vs, fs, PAINT)
    R.width = 2 * max(abs(q.x) for q in d.v if not (-.46 < q.y < -.33 and .84 < q.z < .97 and abs(q.x) < .9))
    return b, d, glass, R

def wheel(side, w, Rr, rf):
    """A 12-sided tyre with a chamfered shoulder; the car's own disc: a flat bright middle, a ring of dark openings
    between bright blades close under the rim. 116 triangles."""
    n = 12; vs = []; fs = []; rm = rf * .70
    prof = [(-w, Rr), (w - .026, Rr), (w, Rr - .030), (w - .004, rf), (w - .030, rm)]
    for i in range(n):
        a = 2 * math.pi * (i + .5) / n
        vs += [(side * x, r * math.cos(a), r * math.sin(a)) for x, r in prof]
        vs[-1] = (side * (w - .030), rm * math.cos(a + math.pi / n), rm * math.sin(a + math.pi / n))
    for i in range(n):
        a, b = 5 * i, 5 * ((i + 1) % n)
        fs += [([a, b, b + 1, a + 1], "tyre"), ([a + 1, b + 1, b + 2, a + 2], "tyre"), ([a + 2, b + 2, b + 3, a + 3], "tyre"),
               ([a + 3, b + 3, a + 4], HUB), ([b + 3, b + 4, a + 4], DARK)]
    fs += [([5 * i + 4 for i in range(n)], HUB), ([5 * i for i in range(n)][::-1], "tyre")]
    return Part().add(vs, fs, "tyre")

# ------------------------------------------------------------------ the cabin (read off cabin photographs by eye; the sizes are estimates)
DX = .30                                    # the driver sits here
YD0 = -.62                                  # the dashboard's front, at the scuttle
DN = V((0, .13, .025)).normalized()         # the instrument face looks at the driver
DUP = V((0, -.025, .13)).normalized()       # up the face
DC = V((DX, -.385, .800))                   # its middle
DIALS = {"needle_speed": .075, "needle_revs": -.075}

def furniture():
    c = Part()
    for x in (DX, -DX):                     # two high-backed seats
        c.prism_x([(-.36, ZF - .02), (.16, ZF - .02), (.25, ZF + .20), (.385, ZF + .64), (.300, ZF + .67), (.165, ZF + .13), (.10, ZF + .09), (-.36, ZF + .16)], x - .24, x + .24, RED)
        c.prism_x([(.315, ZF + .64), (.385, ZF + .64), (.415, ZF + .84), (.345, ZF + .85)], x - .13, x + .13, RED)
    c.box((-.68, -.60, ZF - .02), (.68, YB + .01, ZF + .006), BLUE)                                     # carpet
    c.box((-.66, YB - .01, DECK - .02), (.66, 1.44, DECK + .012), BLUE)                                 # the engine's cover, in the same cloth
    xd = .675
    c.prism_x([(YD0, .62), (YD0 + .22, .60), (YD0 + .27, .66), (YD0 + .20, .80), (YD0, .825)], -xd, xd, RED)
    c.prism_x([(YD0, .81), (YD0 + .205, .785), (YD0 + .213, .806), (YD0, .837)], -xd, xd, POD)            # its padded top, with a lip over the face
    # the passenger's side of its face: a lid, and over it two air vents (their places are estimates)
    fu = V((0, .20 - .27, .80 - .66)).normalized(); fn = V((0, fu.z, -fu.y)); face = lambda x, t: V((x, YD0 + .27, .66)) + fu * t
    c.slab(face(-.490, .050), fn, (1, 0, 0), .290, .066, .012, .01, RED)
    for x in (-.395, -.585): c.slab(face(x, .111), fn, (1, 0, 0), .100, .036, .008, .01, POD)
    # the instruments' block: a square-cut charcoal box from the door to the car's middle
    P = lambda sx, t, h=0.0: DC + V((sx, 0, 0)) + DUP * t + DN * h
    x0, x1 = -.300, .355
    c.prism([P(x0, -.080), P(x1, -.080), P(x1, .070), P(x0, .070)], DN, -.10, 0, POD)
    def mark(pts, m):                                                   # a flat mark on a dial, facing the driver
        pts = [V(q) for q in pts]
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(DN) < 0: pts = pts[::-1]
        c.add(pts, [list(range(len(pts)))], m)
    def ray(cx, deg, r0, r1, hw, m, h=.0065, cy=0.0):                   # deg clockwise from straight up, as the driver sees it
        a = math.radians(deg); dd = V((-math.sin(a), math.cos(a))); p = V((dd.y, -dd.x))
        mark([P(cx + dd.x * r + p.x * w, cy + dd.y * r + p.y * w, h) for r, w in ((r0, -hw), (r0, hw), (r1, hw), (r1, -hw))], m)
    for name, cx in DIALS.items(): c.disc(P(cx, .009), DN, (1, 0, 0), .058, 8, .005, .004, FACE)
    for k in range(13): ray(DIALS["needle_speed"], -135 + 270 / 12 * k, .040, .053, .003, INK, cy=.009)      # every 20 km/h of 240
    for k in range(8): ray(DIALS["needle_revs"], -135 + 270 / 7 * k, .040, .053, .003, "red" if k == 7 else INK, cy=.009)   # every 1000 rpm of 7000
    for cx in (.180, .262, -.178, -.250):                               # eight small gauges, two by two on either side
        for cy in (.032, -.040):
            mark([P(cx + .026 * math.cos(math.pi * (i + .5) / 4), cy + .026 * math.sin(math.pi * (i + .5) / 4), .0015) for i in range(8)], FACE)
            ray(cx, -60, 0, .020, .003, INK, h=.003, cy=cy)
    c.box((-.09, -.50, ZF - .02), (.09, YB, ZF + .07), BLUE)                                              # tunnel
    c.prism([(-.02, .18, ZF + .06), (.02, .18, ZF + .06), (.02, .21, ZF + .06), (-.02, .21, ZF + .06)], (0, -1, .45), 0, .22, POD)   # handbrake
    for x, w in ((DX + .035, .055), (DX - .060, .065), (DX - .150, .05)):                                    # pedals, hung from the footwell's top
        c.slab((x, -.815, .345), (0, 1, .3), (1, 0, 0), w, .08, .008, .012, POD)
        c.box((x - .01, -.831, .365), (x + .01, -.817, .565), POD)
    return c

def node(name, mesh, root, cols, at):
    """A part that moves: its own node, the given axes (columns: local X, Y, Z) and origin."""
    o = bpy.data.objects.new(name, mesh); root.users_collection[0].objects.link(o); o.parent = root
    m = Matrix.Identity(4)
    for i, col in enumerate(cols):
        for j in range(3): m[j][i] = col[j]
    for j in range(3): m[j][3] = at[j]
    o.matrix_world = m; return o

def tidy_half(o):
    """Points on a straight edge or in a flat face go, on the car's left half alone: `finish` then mirrors a half that is done, and the two sides stay the same."""
    bm = bmesh.new(); bm.from_mesh(o.data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(0, 0, 0), plane_no=(1, 0, 0), clear_inner=True)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-4)
    bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(.3), verts=bm.verts, edges=bm.edges, delimit={"MATERIAL"})
    bm.to_mesh(o.data); bm.free()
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
    p = Part(); out = [(-.004, -.012), (.004, -.012), (.0015, .048), (-.0015, .048)]
    p.add([(x, -.003, z) for x, z in out] + [(x, -.006, z) for x, z in out], [[0, 1, 2, 3], [7, 6, 5, 4]] + [[i, 4 + i, 4 + (i + 1) % 4, (i + 1) % 4] for i in range(4)], INK)
    at = DC + V((DIALS[name], 0, 0)) + DUP * .009 + DN * .005; x = (-DN).cross(DUP)
    return node(name, part_mesh(name, p), root, (x, -DN, DUP), at)

def steering_wheel(root):
    """Origin at the hub; rim in local XZ, 0.33 across (data sheet); the column along local +Y, away from the driver, local X the driver's right.
    Two broad spokes, one to the right and one down, and a pad across the corner where they meet."""
    p = Part(); n = 12; Rr = .165 - .014; s = .014; vs = []; fs = []
    for i in range(n):
        a = 2 * math.pi * i / n; cx, cz = math.cos(a), math.sin(a)
        vs += [((Rr + s) * cx, 0, (Rr + s) * cz), (Rr * cx, -s, Rr * cz), ((Rr - s) * cx, 0, (Rr - s) * cz), (Rr * cx, s, Rr * cz)]
    for i in range(n):
        for j in range(4): fs.append([4 * i + j, 4 * i + (j + 1) % 4, 4 * ((i + 1) % n) + (j + 1) % 4, 4 * ((i + 1) % n) + j])
    p.add(vs, fs, POD)
    p.box((-.050, -.010, -.028), (Rr, .014, .030), POD)                  # the spoke to the right
    p.box((-.050, -.010, -Rr), (.018, .014, -.02), POD)                  # and the one down
    p.box((-.036, -.018, -.018), (.050, .0, .022), RED)                  # the pad
    p.box((-.030, .014, -.030), (.030, .110, .030), POD)                 # column, into the instruments' block
    t = math.radians(24); y = V((0, -math.cos(t), -math.sin(t))); x = V((-1, 0, 0)); z = x.cross(y)
    return node("steering_wheel", part_mesh("steering_wheel", p), root, (x, y, z), V((DX, -.300, .775)))

def gear_lever(root):
    """Origin at its pivot on the tunnel; written standing in neutral along local Z."""
    p = Part(); p.box((-.010, -.010, 0), (.010, .010, .20), POD); p.box((-.024, -.024, .19), (.024, .024, .235), FACE)
    t = math.radians(12); y = V((0, math.cos(t), -math.sin(t))); x = V((1, 0, 0)); z = x.cross(y)
    return node("gear_lever", part_mesh("gear_lever", p), root, (x, y, z), V((0, -.17, ZF + .06)))

EYE = (DX, .20, 1.07)
def camera(root):
    cd = bpy.data.cameras.new("camera_forward"); cd.sensor_fit = "VERTICAL"; cd.angle_y = math.radians(75); cd.clip_start = .05
    o = bpy.data.objects.new("camera_forward", cd); root.users_collection[0].objects.link(o); o.parent = root
    t = math.radians(4.6); z = V((0, math.cos(t), math.sin(t))); x = V((-1, 0, 0)); y = z.cross(x)
    m = Matrix.Identity(4)
    for i, col in enumerate((x, y, z)):
        for j in range(3): m[j][i] = col[j]
    for j, v in enumerate(EYE): m[j][3] = v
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
    b, det, glass, R = body(); tidy_half(b)
    tmp = bpy.data.objects.new("t", b.data.copy()); sc.collection.objects.link(tmp); tmp.data = finish(tmp, mirror=True); sh = checks(tmp); bpy.data.objects.remove(tmp)
    print("OUT shell alone: %d triangles, open edges %d, points without a mirror twin %d" % (sh["tris"], sh["open_edges"], sh["unmirrored_verts"]))
    nb = finish(b, det, mirror=True); bpy.data.objects.remove(b)
    def fixed(name, me):
        o = bpy.data.objects.new(name, me); sc.collection.objects.link(o); o.parent = root; return o
    li = [m.name for m in nb.materials].index(LINING)                   # the room inside is the cabin's (STYLE rule 6)
    lining, nb = split_off(nb, {q.index for q in nb.polygons if q.material_index == li}); nb.name = "body"; fixed("body", nb); tris_lining = len(lining.polygons)
    lining.materials.append(mat(CEIL)); ci = len(lining.materials) - 1
    for q in lining.polygons:                                           # the ceiling is dark
        if q.normal.z < -.5: q.material_index = ci
    fixed("glass", part_mesh("glass", glass))
    co = to_obj("n", furniture())                                       # the flat marks on the dials face the driver
    bm = bmesh.new(); bm.from_mesh(co.data)
    bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if all(e.is_boundary for e in f.edges) and f.normal.dot(DN) < 0])
    bm.to_mesh(co.data); bm.free(); cm = finish(co); bpy.data.objects.remove(co); cm = joined(cm, lining); cm.name = "cabin"; fixed("cabin", cm)
    for side, s in ((1, "l"), (-1, "r")):
        for ax, w, rr, rf in (("f", WF, RF, .182), ("r", WR, RR, .194)):
            n = "wheel_%s%s" % (ax, s); x, back, up, dy, dz = WHEELS[n]; o = fixed(n, part_mesh(n, wheel(side, w, rr, rf), angle=40)); o.location = (x, back, up)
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
    print("OUT size: length %.3f (published 3.664; nose %.3f, tail %.3f)  width with mirrors %.3f, without %.3f (published 1.752)  height %.3f (the form's 1.328)" % (hi[1] - lo[1], lo[1], hi[1], hi[0] - lo[0], R.width, hi[2]))
    bm = bmesh.new(); bm.from_mesh(ob["body"].data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    print("OUT body: %d open edges, where the room's lining, which is the cabin's, joins the window frames" % sum(1 for e in bm.edges if len(e.link_faces) != 2))
    bm.free()
    print("OUT lining %d, proud parts: %d triangles" % (tris_lining, tris_of(ob["body"]) + tris_lining - sh["tris"]))
    cnt = {}
    for q in ob["body"].data.polygons: k = ob["body"].data.materials[q.material_index].name; cnt[k] = cnt.get(k, 0) + 1
    print("OUT body by material:", cnt)
    for n in ("body", "glass", "cabin", "wheel_fl", "wheel_rl", "steering_wheel", "needle_speed", "gear_lever"): print("OUT %-14s %s" % (n, checks(ob[n])))
    print("OUT materials:", sorted(m.name for m in bpy.data.materials if m.users))
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, CAR + ".blend"))
    if REN != "-":
        sun = rig()
        V2 = {"front": ((-4.0, -5.4, 1.9), (0, .02, .58), 70, -130), "rear": ((4.0, 5.4, 2.0), (0, -.02, .58), 70, 55),
              "side": ((13.0, 0.06, 1.0), (0, .06, .66), 120, 60), "nose": ((0, -13, 1.0), (0, 0, .62), 190, -150),
              "tail": ((0, 13, 1.0), (0, 0, .62), 190, 40), "low": ((3.2, 4.0, .75), (.2, .5, .55), 60, 60),
              "top": ((-2.4, -3.2, 5.4), (0, 0, .5), 75, -130)}
        VIEWS.clear(); VIEWS.update(V2)
        for v in VIEWS: shoot(v, os.path.join(REN, "%s.png" % v), sun)
        sc.camera = ob["camera_forward"]; sc.render.resolution_x, sc.render.resolution_y = 960, 540; sc.render.filepath = os.path.join(REN, "eye.png")
        bpy.ops.render.render(write_still=True)
main()
