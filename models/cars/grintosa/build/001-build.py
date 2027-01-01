# La Grintosa, the turbocharged hatchback: a square five-door of the early 1990s on four driven wheels, an original low-poly shape. Built from nothing.
# Run:  blender -b --python-exit-code 1 --python models/cars/grintosa/build/001-build.py -- models/cars/paciosa/start.glb target/models/grintosa <render folder or ->
# La Paciosa's starting file gives the shared materials, no shape.
# Axes: nose to -Y, Z up, metres, +X the car's left (the driver's side). Origin on the ground, mid-wheelbase.
#
# Figures and their basis: the table of README.md, "Measurements" (published dimensions; stations read off a four-view drawing,
# each of its axes scaled to them, +-1.5 cm; the homologation form for the cabin's places and widths; colours and dials by eye from photographs). ASSUMED: the wheel-housing inner
# wall, the cabin's floor, the heights of its furniture, the driver's eye.
import sys, os, math
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "helpers.py")).read())
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "camoscio", "build", "trim.py")).read())
from mathutils import Matrix
from mathutils.bvhtree import BVHTree

CAR = "grintosa"
TOL = .005                     # how far `thin` (trim.py) may move the shell
SOFT |= {LINING, RUBBER, DARK}
G = .010                       # groove
# --- the frame, from the design note docs/superpowers/specs/2026-12-29-grintosa-design.md and assets/cars/grintosa/car.ron
YF, YR = -1.2395, 1.2395       # wheel centres
RW, WW = .293, .1025           # tyre radius, half section
ZWF, ZWR = .2685, .279         # the wheel centres' heights, front and rear
YN, YT = -2.0015, 1.8965       # bumper faces
WIDTH, HEIGHT = 1.767, 1.365
# The wheels as `m7_physics::Car` stands on them at rest, seen from this model (left, back, up), and how far the outward left end
# of each axle lies back and up of its right one, over a metre. From `assets/cars/grintosa/car.ron`: a change there moves them.
WHEELS = {"wheel_fl": (.75805, -1.23942, .26870, -.00137, .01760), "wheel_fr": (-.75795, -1.23939, .26869, .00123, -.01732),
          "wheel_rl": (.75199, 1.23966, .27906, -.00521, .02612), "wheel_rr": (-.75200, 1.23961, .27910, .00526, -.02633)}
ARCH = {YF: (.3475, .4195, ZWF), YR: (.332, .352, ZWR)}      # half length and height of the arch over the wheel's centre, and that centre's height
X_IN = .50                     # inner wall of the wheel housings
ZF = .25                       # cabin floor
ZS = .290                      # top of the sill
RIM = "c_C8CACC"
SEAT, HARD, FACE, PANEL, MARK = "c_4A4A4E", "c_1C1C1E", "c_060608", "c_868B90", "c_E8B020"

def lin(c): return ((c + .055) / 1.055) ** 2.4 if c > .04045 else c / 12.92
NEW_MATS.update({"paint": ((.62, .015, .015), 0, .5), "dark": ((.02, .02, .022), 0, .5), "tyre": ((.015, .015, .016), 0, .9),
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
# half ring: 0 bottom centre, 1 sill, 2 the sill's top, 3 the crease along the doors, 4 waist, 5 roof edge low (the gutter), 6 roof edge,
# 7 and 8 the foot and the top of the bonnet's bulge (one point on the roof), 9 top centre
def deck(y, W, zb, zc, wx, wz, bulge, step, top, yc=None, lean=None):
    """A ring without a roof: the crease at (W, zc), the waist at (wx, wz), the bonnet's middle, `bulge` to either side, raised by
    `step`, its top at `top`; `yc`: the middle's own place along the car, where it lies further forward than the sides (the scuttle is
    bowed); `lean`: how far the ring leans back over a metre of height, about (y, 0.66)."""
    ym = lambda t: y if yc is None else lerp(y, yc, t)
    wa = V((wx, y, wz)); z8 = top - .008
    r = [V((0, y, zb)), V((W - .05, y, zb)), V((W - .010, y, max(ZS, zb + .02))), V((W, y, zc)), wa, wa.copy(), wa.copy(),
         V((bulge, ym(.85), z8 - step)), V((bulge - .028, ym(.86), z8)), V((0, ym(1), top))]
    if lean:
        for q in r: q.y += (q.z - .66) * lean
    return r
def roof(y, W, wx, wz, xr, zr, top, zb=.165, zc=.683, c=.028):
    wa = V((wx, y, wz)); edge = V((xr, y, zr)); m = V((xr * .55, y, zr + .8 * (top - zr)))
    return [V((0, y, zb)), V((W - .05, y, zb)), V((W - .010, y, ZS)), V((W, y, zc)), wa, edge + (wa - edge).normalized() * c, V((xr - .012, y, zr + .008)), m, m.copy(), V((0, y, top))]

LEAN = .188                                                                        # the nose's face leans back
def rings():
    R = NS()
    R.ncap = deck(-1.913, .745, .45, .655, .724, .742, .430, 0, .772, lean=LEAN)   # the nose's face: the band of the lamps
    R.edge = deck(-1.860, .765, .36, .672, .735, .772, .440, .012, .792)           # the bonnet's front edge
    R.B0 = deck(-1.478, .795, .24, .683, .762, .835, .585, .026, .895)
    R.B1 = deck(-1.300, .802, .18, .683, .764, .848, .610, .034, .926)
    R.B2 = deck(-1.080, .805, .165, .683, .765, .860, .635, .030, .925)
    R.S2 = deck(-.765, .806, .165, .683, .766, .875, .500, .008, .905, yc=-.945)   # scuttle
    R.r = [roof(-.300, .806, .767, .880, .553, 1.290, 1.314),                      # the roof's front edge
           roof(.270, .806, .770, .883, .570, 1.335, 1.365),                       # its highest line
           roof(1.120, .804, .765, .892, .533, 1.299, 1.325)]                      # its rear edge
    R.t1 = deck(1.765, .775, .46, .683, .742, .930, .400, 0, .945)                 # the hatch falls in one slope to its lip
    R.tcap = deck(1.833, .764, .46, .683, .742, .866, .400, 0, .875)               # the tail, upright
    R.all = [R.ncap, R.edge, R.B0, R.B1, R.B2, R.S2] + R.r + [R.t1, R.tcap]
    return R

def ring_at(R, y):
    m = R.all; y = min(max(y, m[1][0].y), m[-1][0].y)
    for a, b in zip(m[1:], m[2:]):
        if a[0].y <= y <= b[0].y:
            t = (y - a[0].y) / (b[0].y - a[0].y); return [lerp(p, q, t) for p, q in zip(a, b)]
    raise ValueError(y)
def side_pt(R, y, z):                       # on the body side between the sill's top and the waist
    r = ring_at(R, y); a, b = (r[2], r[3]) if z <= r[3].z else (r[3], r[4]); q = lerp(a, b, (z - a.z) / (b.z - a.z)); return V((q.x, y, z))
def out_n(pts, hint):
    n = newell([V(p) for p in pts]); return n if n.dot(V(hint)) > 0 else -n

def arch_line(y):                           # eight even steps, from the rear foot over the top to the front foot
    a, b, z = ARCH[y]; return [(y + a * math.cos(math.pi * i / 8), z + b * math.sin(math.pi * i / 8)) for i in range(9)]
def arch_cut(y):
    l = arch_line(y); return [(l[0][0], -.2)] + l + [(l[-1][0], -.2)]
def cut_arches(o):
    a = Part()
    for y in (YF, YR): a.prism_x(arch_cut(y), X_IN, .95, DARK); a.prism_x(arch_cut(y), -.95, -X_IN, DARK)
    boolean(o, a)
def taken(o, m):
    """A cut object's faces as a part again, its materials kept, and the object gone."""
    names = [q.name for q in o.data.materials] or [m]
    p = Part().add([v.co for v in o.data.vertices], [(list(q.vertices), names[q.material_index]) for q in o.data.polygons], m); bpy.data.objects.remove(o); return p

# The swollen arches, the car's signature: over each wheel the side comes out by 8 cm as a box of its own, under a sloping shelf that
# starts behind the lamps and ends at the front door; the rear one grows out of the rear door and dies away at the tail lamp.
# Station: (along the car, the shelf's outer edge out, its height, the height where the shelf meets the side); None: flush there.
SWELL = {YF: [(-1.850, None, .610, .655), (-1.600, .846, .690, .735), (-1.425, .876, .708, .765), (-1.210, WIDTH / 2, .712, .770), (-1.000, .866, .704, .762), (-.800, None, .630, .688)],
         YR: [(.370, None, .640, .690), (.590, .834, .676, .735), (.800, .859, .704, .764), (1.2395, .870, .712, .768), (1.560, .843, .696, .756), (1.795, None, .620, .675)]}
def swellings(R):
    p = Part()
    for sg in (1, -1):
        for st in SWELL.values():
            rs = []
            for y, x, z, zq in st:
                zl = .45 if abs(y) > 1.5 else ZS + .002                 # (there the bumpers cover it)
                lo, hi = side_pt(R, y, zl), side_pt(R, y, zq); lo.x -= .012; hi.x -= .012; mid = side_pt(R, y, z); mid.x -= .012
                if x: mid = V((x, y, z)); lo.x = x - .030; hi.x += .004
                rs.append([V((sg * q.x, q.y, q.z)) for q in (V((.62, y, zl)), lo, mid, hi, V((.62, y, zq)))])
            p.loft(rs, PAINT)
    return p

def bumper(y0, front, rows):
    """A bumper round the corners to the wheel, joined to the hull before the arches are cut: `rows` from the bottom up, each (height,
    set back from the face, set in from the side)."""
    s = 1 if front else -1; ye = (YF - .18) if front else (YR + .18); rs = []
    plan = [(.660, 0), (.735, .042), (.768, .148), (.840, .360)] if front else [(.640, 0), (.740, .036), (.788, .095), (.838, .250)]
    for z, back, inn in rows:
        half = [(x - inn * (x > .7), y0 + s * (back * (1 - .5 * (d > .3)) + d)) for x, d in plan] + [(.852 - inn, ye), (.60, ye)]
        rs.append([V((x, y, z)) for x, y in half] + [V((-x, y, z)) for x, y in half[::-1]])
    return Part().loft(rs, PAINT)
F_ROWS = [(.250, .058, .045), (.402, .005, .004), (.560, 0, 0), (.588, .030, .012)]
R_ROWS = [(.255, .135, .040), (.410, .010, .004), (.560, 0, 0), (.586, .026, .010)]

def body():
    R = rings()
    b = to_obj("body_new", Part().loft([full(r) for r in R.all], PAINT), True)
    boolean(b, swellings(R), "UNION")
    for sg in (1, -1):                                                  # the sills: a skirt from arch to arch
        boolean(b, Part().prism([(sg * x, YF + .10, z) for x, z in ((.60, .165), (.740, .165), (.772, .210), (.816, .262), (.800, .294), (.60, .294))][::sg], (0, 1, 0), 0, YR - YF - .20, PAINT), "UNION")
    boolean(b, bumper(YN, True, F_ROWS), "UNION"); boolean(b, bumper(YT, False, R_ROWS), "UNION")
    cut_arches(b)
    # the room inside: the hull moved inward; the front end leans forward to the bowed scuttle
    def inner(y, xs, zw, xw, xe, ze, xm, zm, zt, ym=0, yt=0, zf=ZF):
        return [V((0, y, zf)), V((xs, y, zf)), V((xs + .01, y, .69)), V((xw, y, zw)), V((xe, y, ze - .02)), V((xe - .02, y, ze)), V((xm, y + ym, zm)), V((0, y + yt, zt))]
    cr = [inner(-.715, .660, .838, .722, .712, .843, .40, .855, .858, -.145, -.165),
          inner(-.266, .660, .880, .730, .528, 1.260, .30, 1.276, 1.280),
          inner(.270, .660, .883, .733, .546, 1.303, .32, 1.323, 1.329),
          inner(1.085, .660, .892, .728, .510, 1.268, .30, 1.286, 1.291),
          inner(1.690, .725, .880, .700, .690, .915, .38, .934, .936, zf=.52)]
    cav = to_obj("cavity", Part().loft([full(r) for r in cr], LINING), True)
    boolean(cav, Part().box((-.52, -.915, ZF), (.52, -.60, .60), LINING), "UNION")                       # the footwell, ahead between the wheel housings
    g = Part()
    hb = lambda y: [(y + .39, -.2), (y + .39, .73), (y - .39, .73), (y - .39, -.2)]          # the housings inside are boxes
    for y in (YF, YR): g.prism_x(hb(y), X_IN - .035, .95, LINING); g.prism_x(hb(y), -.95, -X_IN + .035, LINING)
    boolean(cav, g); boolean(b, taken(cav, LINING))

    # the band of the lamps lies 1.5 cm deep in the nose's face, the plate's recess 2 cm deep in the tail
    fwd = V((0, -1, LEAN)).normalized(); ex = (1, 0, 0); face = lambda x, z: V((x, -1.913 + (z - .66) * LEAN, z)); yt = R.tcap[0].y; back = (0, 1, 0)
    boolean(b, Part().slab(face(0, .659), fwd, ex, 1.390, .166, .05, .015, DARK)); boolean(b, Part().slab((0, yt, .760), back, ex, .72, .165, .05, .02, DARK))

    # the front bumper's openings: three in its face, one below in the apron
    an = V((0, -(F_ROWS[1][0] - F_ROWS[0][0]), -(F_ROWS[0][1] - F_ROWS[1][1]))).normalized(); ap = lambda x, z: V((x, YN + lerp(F_ROWS[0][1], F_ROWS[1][1], (z - F_ROWS[0][0]) / (F_ROWS[1][0] - F_ROWS[0][0])), z))
    ahead = (0, -1, 0); cuts = Part().slab((0, YN, .470), ahead, ex, .690, .096, .05, .024, DARK).slab(ap(0, .325), an, ex, 1.21, .080, .05, .024, DARK)
    for sg in (1, -1): cuts.slab((sg * .518, YN, .477), ahead, ex, .270, .082, .05, .024, DARK)
    boolean(b, cuts)

    # shut lines: one mitred cutter each
    def groove(path, n):
        path = [V(q) for q in path]; n = V(n).normalized(); m = len(path); L = []; Rr = []
        for i in range(m):
            dp = (path[i] - path[i - 1]).normalized() if i > 0 else None
            dn = (path[i + 1] - path[i]).normalized() if i < m - 1 else None
            if dp is None: q = path[i]; v = n.cross(dn)
            elif dn is None: q = path[i]; v = n.cross(dp)
            else:
                vp, vn = n.cross(dp), n.cross(dn); q = path[i]; v = (vp + vn) / (1 + vp.dot(vn))
            L.append(q + v * G / 2); Rr.append(q - v * G / 2)
        boolean(b, Part().prism(L + Rr[::-1], n, -G, .03, DARK))
    YD = (-.785, .257, 1.230)                                          # door lines: front door's front, the middle pillar, rear door's rear
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        for y in YD[:2]: groove([f(ring_at(R, y)[4]), f(ring_at(R, y)[3]), f(side_pt(R, y, ZS))], (sg, 0, 0))
        groove([f(ring_at(R, YD[2])[4]), f(side_pt(R, YD[2], .768)), f(V((.871, YD[2], .712))), f(V((.862, YD[2], .640)))], (sg, 0, 0))
        # the ribbed panel at the foot of the rear pillar: one line where it meets the wing
        rc = R.r[-1]; groove([f(lerp(rc[4], rc[5], .97) + V((-.045, -.075, 0))), f(ring_at(R, 1.345)[4])], (sg, 0, .35))

    # windows: a hole through the wall, the pane 1 cm behind the skin
    glass = Part(); wins = {}; pillars = []
    def window(name, pts, margins, hint):
        pts = [V(q) for q in pts]; n = out_n(pts, hint); c = sum(pts, V()) / len(pts); pts = [q - n * (q - c).dot(n) for q in pts]   # flat
        o, n = inset(pts, margins, hint); wins[name] = (o, n)
        boolean(b, Part().prism(o, n, -.11, .06, RUBBER))
        o2, _ = inset(pts, [m - .012 for m in margins], hint); glass.prism(o2, n, -.020, -.014, "glass")
    # the screen is bowed: a flat middle and two sides turned back to the pillars, one opening
    s, r0 = R.S2, R.r[0]
    def screen(side, lo, hi, d0, d1, m):
        cols = []
        ends = [(s[8], r0[7]), (lerp(s[8], s[4], side), lerp(r0[7], r0[6], side))]
        nm = out_n([s[8], mx(s[8]), mx(r0[7]), r0[7]], (0, -1, 1)); ns = out_n([s[8], s[4], r0[6], r0[7]], (0, -1, 1)); nn = [(nm + ns).normalized(), ns]
        for (a, c), n in zip(ends, nn):
            p, q = lerp(a, c, lo), lerp(a, c, hi); cols.append([p + n * d0, q + n * d0, q + n * d1, p + n * d1])
        return Part().loft([[mx(q) for q in cols[1]], [mx(q) for q in cols[0]], cols[0], cols[1]], m)
    boolean(b, screen(.86, .055, .950, .06, -.13, RUBBER))
    pane = screen(.90, .040, .965, -.010, -.016, "glass"); glass.add(pane.v, pane.f, "glass")
    R.wipe = (lerp(s[8], r0[7], .055), out_n([s[8], mx(s[8]), mx(r0[7]), r0[7]], (0, -1, 1)))
    tc, rr = R.t1, R.r[-1]
    window("rear", [mx(tc[4]), tc[4], rr[6], mx(rr[6])], [.165, .105, .065, .105], (0, 1, 1))
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        on = lambda y: ring_at(R, y)
        window("side%+d" % sg, [f(R.S2[4]), f(on(1.190)[4]), f(on(.920)[5]), f(R.r[0][5])], [.016, .022, .012, .040], (sg, 0, 0))
        for lo, hi, wl, wh in ((.268, .305, .055, .038), (.900, .880, .014, .014)):          # the posts: between the doors, leaning, and the rear door's thin one
            pil = [on(lo - wl)[4], on(lo + wl)[4], on(hi + wh)[5], on(hi - wh)[5]]; pn = out_n(pil, (1, 0, 0))      # the left one; the right one is its mirror image
            pil, _ = inset(pil, [.006, 0, .008, 0], (1, 0, 0)); pillars.append((pil, pn) if sg > 0 else ([mx(q) for q in pil[::-1]], mx(pn)))
    # the underside and the gutters over the doors are trim
    me = b.data; names = [m.name for m in me.materials]; di, pi = names.index(DARK), names.index(PAINT)
    for q in me.polygons:
        if q.material_index != pi: continue
        c, n = q.center, q.normal
        if n.z < -.9 and c.z < .5: q.material_index = di
        elif c.z > 1.24 and abs(n.x) > .55 and R.r[0][0].y < c.y < 1.12 and c.z > ring_at(R, c.y)[5].z: q.material_index = di

    # ---------------------------------------------- what stands proud
    d = Part(); flats = []
    # flat marks 6 mm off the surface behind them, as on a dial: of a thin plate only the outer face would be seen
    def flat(q, n, u, w, h, m, off=.006):
        n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized(); v = n.cross(u); c = V(q) + n * off
        flats.append(([c - u * w / 2 - v * h / 2, c + u * w / 2 - v * h / 2, c + u * w / 2 + v * h / 2, c - u * w / 2 + v * h / 2], n, m))
    inner_faces = set()                                                 # the posts' (each prism's second face): seen from the cabin and across it, through glass, which the test below takes for a wall
    for pil, pn in pillars: inner_faces.add(len(d.f) + 1); d.prism(pil, pn, -.032, .003, DARK)
    # what sits on the skin is placed by a ray that meets it
    tree = BVHTree.FromPolygons([v.co for v in me.vertices], [q.vertices for q in me.polygons])
    def beside(y, z): q, n, _, _ = tree.ray_cast(V((2, y, z)), V((-1, 0, 0))); return q, n
    def above(x, y): q, n, _, _ = tree.ray_cast(V((x, y, 2)), V((0, 0, -1))); return q, n
    flat((0, YN + .024, .470), ahead, ex, .50, .090, "plate")
    d.slab(ap(0, .325), an, ex, .90, .020, -.002, .030, PAINT)
    for sg in (1, -1):
        d.slab((sg * .612, YN, .477), ahead, ex, .082, .082, -.002, .030, DARK, "amber")
        flat(ap(sg * .530, .325) - an * .024, an, ex, .125, .066, "lamp")
    # in the band four round lamps, and between them a grille in two halves, each with a red line round it, in a bright frame
    for sg in (1, -1):
        d.disc(face(sg * .614, .659), fwd, ex, .067, 8, .008, .025, DARK, "lamp"); d.disc(face(sg * .467, .659), fwd, ex, .062, 8, .008, .025, DARK, "lamp")
        half = lambda g: [face(sg * x, z) for x, z in ((.028 + g, .587 + g), (.346 - g, .587 + g), (.358 - g, .728 - g), (.052 + g, .728 - g))]
        for g, h, m in ((0, .010, "red"), (.011, .014, FACE)): o = half(g); d.prism(o if sg > 0 else o[::-1], fwd, -.020, h, m)
    d.prism([face(x, z) for x, z in ((-.370, .571), (.370, .571), (.384, .744), (-.384, .744))], fwd, -.025, .005, "chrome")
    # the bonnet's vents: rows of long slots across it, two rows on the bulge and a short one beside it on either side
    def vent(y0, y1, x0, x1, n):
        for i in range(n):
            y = lerp(y0, y1, (i + .5) / n); q, m = above((x0 + x1) / 2, y); e = min(above(x0 + .002, y)[0].z, above(x1 - .002, y)[0].z)
            flat((q.x, q.y, (q.z + e) / 2), (0 if x0 < 0 < x1 else m.x, m.y, m.z), ex, x1 - x0, .64 * abs(y1 - y0) / n, DARK)
    vent(-1.735, -1.630, -.40, .40, 3); vent(-1.212, -1.088, -.45, .45, 3)
    for sg in (1, -1): vent(-1.705, -1.600, *sorted((sg * .565, sg * .675)), 2)
    # the wing over the hatch: a blade on two feet
    d.prism_x([(1.130, 1.268), (1.305, 1.266), (1.305, 1.306), (1.130, 1.294)], -.520, .520, PAINT)
    for sg in (1, -1): d.prism_x([(1.140, 1.270), (1.245, 1.215), (1.305, 1.266), (1.305, 1.306), (1.130, 1.294)], *sorted((sg * .500, sg * .535)), PAINT)
    # the tail: lamps round the corner, red, amber and red; the plate
    lv = [(.592, .572, "red"), (.660, .586, "amber"), (.755, .603, "red"), (.842, .616, None)]
    for sg in (1, -1):
        vs = []; fs = []
        for z, xi, _ in lv:
            xo = side_pt(R, yt - .02, z).x + .013; vs += [(sg * xi, yt - .012, z), (sg * xi, yt + .018, z), (sg * (xo - .022), yt + .018, z), (sg * xo, yt - .022, z), (sg * (xo + .004), yt - .070, z), (sg * (xo - .05), yt - .070, z)]
        for i in range(3): fs += [([6 * i + j, 6 * i + (j + 1) % 6, 6 * i + 6 + (j + 1) % 6, 6 * i + 6 + j], lv[i][2] if j else DARK) for j in range(5)]
        fs += [(list(range(6)), DARK), (list(range(18, 24)), DARK)] + [([6 * i + 5, 6 * i, 6 * i + 6, 6 * i + 11], DARK) for i in range(3)]; d.add(vs, fs, DARK)
        for a, c, w in (((.560, .592), (.604, .842), .024), ((.592, .853), (.748, .853), .022)):                 # a dark edge, inside and over it
            a, c = V((sg * a[0], yt, a[1])), V((sg * c[0], yt, c[1])); flat((a + c) / 2, back, c - a, (c - a).length, w, DARK)
    flat((0, yt - .020, .760), back, ex, .52, .11, "plate")
    d.disc((.630, YT, .262), back, ex, .038, 6, .0, .14, "chrome", FACE)                                                 # the tail pipe, on the left
    # wipers: two on the screen, one on the rear window
    base, sn = R.wipe; u = V((1, 0, 0)); v = sn.cross(u); v = v if v.z > 0 else -v
    for x in (-.21, .24): d.slab(V((x, base.y, base.z)) + v * .035, sn, u, .42, .022, .016, .028, DARK)
    ro, rn = wins["rear"]; lowest = sorted(ro, key=lambda q: q.z)[:2]; m = (lowest[0] + lowest[1]) / 2; v = rn.cross(u); v = v if v.z > 0 else -v
    d.slab(m + v * .03 + V((-.06, 0, 0)), rn, u, .44, .022, .016, .028, DARK)
    for sg in (1, -1):
        out = lambda q: V((sg * q.x, q.y, q.z))
        for y, z, w, h, m, m2 in ((.110, .787, .130, .060, DARK, None), (1.070, .812, .130, .060, DARK, None)):
            q, n = beside(y, z); d.slab(out(q), out(n), (0, 1, 0), w, h, .010, .015, m, m2)                              # door handles
        for y, z, w, h, m in ((-.905, .800, .050, .026, "amber"), (-.848, .600, .034, .120, DARK)): q, n = beside(y, z); flat(out(q), out(n), (0, 1, 0), w, h, m, .012)      # repeater, the vent behind the arch
        k = [(sg * x, y, z) for y, x0, x1, z0, z1 in ((-.665, .770, .925, .880, .955), (-.565, .752, .950, .862, .968)) for x, z in ((x0, z0), (x1, z0), (x1, z1), (x0, z1))]
        d.add(k, [([4, 5, 6, 7], "c_9EADBD"), [3, 2, 1, 0]] + [[i, (i + 1) % 4, 4 + (i + 1) % 4, 4 + i] for i in range(4)], PAINT)          # mirror in the body's colour, its glass to the rear
    q, n = beside(1.536, .790); u = V((0, 1, 0)); v = n.cross(u); flats.append(([q + n * .006 + (u * math.cos(a) + v * math.sin(a)) * .050 for a in [math.pi * (i + .5) / 4 for i in range(8)]], n, DARK))                                       # the filler's round cap, on the left
    # of what stands proud only the faces that an eye outside sees are kept; each colour's first face, an outer one, is not put to the test
    first = {}
    for k, (_, m) in enumerate(d.f): first.setdefault(m, k)
    d.f = [(idx, m if first[m] == k or k in inner_faces else hidden(m)) for k, (idx, m) in enumerate(d.f)]
    R.width = 2 * max(abs(q.x) for q in d.v if not (-.70 < q.y < -.50 and .85 < q.z < 1.02)); R.width = max(R.width, 2 * max(abs(v.co.x) for v in b.data.vertices))
    F = Part()
    for pts, n, m in flats: F.add(pts, [list(range(len(pts)))], m)
    R.flats = F, [n for _, n, _ in flats]
    return b, d, glass, R

def wheel(side):
    """A 12-sided tyre; in it a bright wheel: a rim and a flat disc with twelve dark slots (flat marks, 5 mm off it) between its spokes."""
    w, Rr, rf, rl = WW, RW, .203, .184; n = 12; vs = []; fs = []
    prof = [(-w, Rr), (w - .010, Rr), (w, rf), (w - .016, rl)]; k = len(prof)
    for i in range(n):
        a = 2 * math.pi * (i + .5) / n
        vs += [(side * x, r * math.cos(a), r * math.sin(a)) for x, r in prof]
        b = k * i; q = k * ((i + 1) % n)
        fs += [([b, q, q + 1, b + 1], "tyre"), ([b + 1, q + 1, q + 2, b + 2], "tyre"), ([b + 2, q + 2, q + 3, b + 3], RIM)]
    fs += [([k * i + 3 for i in range(n)], RIM), ([k * i for i in range(n)][::-1], "tyre")]
    p = Part().add(vs, fs, "tyre")
    for i in range(n):                                                  # a slot: narrow towards the hub
        a = 2 * math.pi * i / n; u, v = V((0, math.cos(a), math.sin(a))), V((0, -math.sin(a), math.cos(a))); o = V((side * (w - .011), 0, 0))
        q = [o + u * r + v * t for r, t in ((.098, -.014), (.166, -.026), (.166, .026), (.098, .014))]
        p.add(q if newell(q).x * side > 0 else q[::-1], [([0, 1, 2, 3], FACE)], FACE)
    return p

# ------------------------------------------------------------------ the cabin (places and widths from README.md, "Measurements"; its heights are ASSUMED)
DX = .32                                    # the driver sits here
HUB = (-.359, .830)                         # the steering wheel's middle: along, up
YD0 = -.700                                 # the dashboard's front, at the scuttle
DN = V((0, .13, .02)).normalized()          # the instrument face looks at the driver
DUP = V((0, -.02, .13)).normalized()        # up the face
DC = V((DX, YD0 + .232, .864))              # its middle
DIALS = {"needle_speed": .112, "needle_revs": -.112}
SWEEP = (-135, 135)                         # the dials' marks run from the lower left over the top to the lower right, as the HUD's

def furniture():
    c = Part()
    # front seats with their head restraints
    back = lambda t, o: (lerp(.155, .325, t) + o, lerp(.45, .995, t))
    for x in (DX, -DX):
        c.prism_x([(-.37, ZF - .02), (.13, ZF - .02), (.16, .42), (-.37, .445)], x - .25, x + .25, SEAT)
        c.prism_x([back(0, 0), back(1, 0), back(1, .095), back(0, .13)], x - .24, x + .24, SEAT)
        c.prism_x([back(1.02, .02), back(1.30, .02), back(1.30, .10), back(1.02, .10)], x - .13, x + .13, SEAT)
    # the rear bench and the shelf behind it
    xb = .46
    c.prism_x([(.65, ZF - .02), (1.11, ZF - .02), (1.25, .92), (1.16, .94), (1.05, .49), (.65, .47)], -xb, xb, SEAT)
    c.box((-.715, 1.23, .885), (.715, 1.700, .905), HARD)
    # dashboard: a deep square block, the instruments' hood and the middle part in one, the console under it
    xd = .70
    c.prism_x([(YD0, .60), (YD0 + .20, .640), (YD0 + .25, .72), (YD0 + .19, .892), (YD0, .866)], -xd, xd, HARD)
    c.prism([(-.40, -.86, .82), (.40, -.86, .82), (.62, YD0 + .02, .82), (-.62, YD0 + .02, .82)], (0, 0, 1), 0, .035, HARD)       # its top, ahead into the bowed screen
    c.prism_x([(YD0 + .06, .80), (YD0 + .245, .795), (YD0 + .215, .937), (YD0 + .06, .925)], -.10, DX + .235, HARD)
    c.prism_x([(YD0 + .10, ZF), (-.20, ZF), (-.20, .42), (YD0 + .30, .50), (YD0 + .262, .80), (YD0 + .10, .80)], -.12, .12, HARD)
    P = lambda sx, t, h=0.0: DC + V((sx, 0, 0)) + DUP * t + DN * h
    def mark(pts, m):                                                   # a flat mark on a dial, facing the driver
        pts = [V(q) for q in pts]
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(DN) < 0: pts = pts[::-1]
        c.add(pts, [list(range(len(pts)))], m)
    def ray(cx, deg, r0, r1, hw, m, t=0):                               # deg clockwise from straight up, as the driver sees it
        a = math.radians(deg); dd = V((-math.sin(a), math.cos(a))); p = V((dd.y, -dd.x))
        mark([P(cx + dd.x * r + p.x * w, t + dd.y * r + p.y * w, .0095) for r, w in ((r0, -hw), (r0, hw), (r1, hw), (r1, -hw))], m)
    c.slab(DC, DN, (1, 0, 0), .37, .125, .004, .012, PANEL)
    for name, cx in DIALS.items(): c.disc(P(cx, 0), DN, (1, 0, 0), .054, 8, .008, .004, FACE)
    for k in range(13): ray(DIALS["needle_speed"], lerp(*SWEEP, k / 12), .036, .050, .003, MARK)                                   # every 20 km/h of 240
    for k in range(8): ray(DIALS["needle_revs"], lerp(*SWEEP, k / 7), .036, .050, .003, "red" if k == 7 else MARK)          # every 1000 rpm of 7000
    for cx, t, a in ((.0275, .029, -50), (-.0275, .029, -40), (.0275, -.029, -30), (-.0275, -.029, -45)):   # four small dials between the large ones, flat faces with fixed hands: boost, volts, fuel, water
        mark([P(cx + .026 * math.cos(math.pi * (i + .5) / 4), t + .026 * math.sin(math.pi * (i + .5) / 4), .0065) for i in range(8)], FACE)
        ray(cx, a, -.004, .020, .0025, MARK, t)
    c.box((-.10, -.21, ZF - .02), (.10, .50, ZF + .10), HARD)                                             # tunnel
    c.prism([(-.02, .16, ZF + .09), (.02, .16, ZF + .09), (.02, .19, ZF + .09), (-.02, .19, ZF + .09)], (0, -1, .45), 0, .24, HARD)   # handbrake
    for x, w in ((DX + .13, .06), (DX + .02, .07), (DX - .10, .05)):                                      # pedals, ahead of the shoes, hung from the footwell's top
        c.slab((x, -.782, .365), (0, 1, .3), (1, 0, 0), w, .08, .008, .012, SEAT)
        c.box((x - .01, -.798, .385), (x + .01, -.784, .60), HARD)
    return c

def node(name, mesh, root, cols, at):
    """A part that moves: its own node, the given axes (columns: local X, Y, Z) and origin."""
    o = bpy.data.objects.new(name, mesh); root.users_collection[0].objects.link(o); o.parent = root
    m = Matrix.Identity(4)
    for i, col in enumerate(cols):
        for j in range(3): m[j][i] = col[j]
    for j in range(3): m[j][3] = at[j]
    o.matrix_world = m; return o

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
    p = Part(); out = [(-.004, -.012), (.004, -.012), (.0015, .046), (-.0015, .046)]
    p.add([(x, -.003, z) for x, z in out] + [(x, -.006, z) for x, z in out], [[0, 1, 2, 3], [7, 6, 5, 4]] + [[i, 4 + i, 4 + (i + 1) % 4, (i + 1) % 4] for i in range(4)], MARK)
    at = DC + V((DIALS[name], 0, 0)) + DN * .008; x = (-DN).cross(DUP)
    return node(name, part_mesh(name, p), root, (x, -DN, DUP), at)

def steering_wheel(root):
    """Origin at the hub; rim in local XZ, 0.38 across; the column along local +Y, away from the driver. Three spokes: two level,
    under the dials as the driver sees them, one down."""
    p = Part(); n = 12; Rr = .190 - .013; s = .013; vs = []; fs = []
    for i in range(n):
        a = 2 * math.pi * i / n; cx, cz = math.cos(a), math.sin(a)
        vs += [((Rr + s) * cx, 0, (Rr + s) * cz), (Rr * cx, -s, Rr * cz), ((Rr - s) * cx, 0, (Rr - s) * cz), (Rr * cx, s, Rr * cz)]
    for i in range(n):
        for j in range(4): fs.append([4 * i + j, 4 * i + (j + 1) % 4, 4 * ((i + 1) % n) + (j + 1) % 4, 4 * ((i + 1) % n) + j])
    p.add(vs, fs, HARD)
    for deg in (3, 177, 270):                                           # local Z is up the wheel's face
        a = math.radians(deg); u = V((math.cos(a), 0, math.sin(a))); q = V((-u.z, 0, u.x))
        o = [u * .03 - q * .026, u * Rr - q * .017, u * Rr + q * .017, u * .03 + q * .026]; p.prism(o, (0, -1, 0), -.008, .002, HARD)
    p.disc((0, 0, 0), (0, -1, 0), (1, 0, 0), .048, 8, .012, .030, SEAT, HARD)      # the pad
    p.box((-.025, .030, -.025), (.025, .135, .025), HARD)                # column, into the dashboard
    t = math.radians(24); y = V((0, -math.cos(t), -math.sin(t))); x = V((-1, 0, 0)); z = x.cross(y)
    return node("steering_wheel", part_mesh("steering_wheel", p), root, (x, y, z), V((DX, HUB[0], HUB[1])))

def gear_lever(root):
    """Origin at its pivot on the tunnel; written standing in neutral along local Z."""
    p = Part(); p.box((-.010, -.010, 0), (.010, .010, .20), HARD); p.box((-.024, -.024, .19), (.024, .024, .24), FACE)
    t = math.radians(14); y = V((0, math.cos(t), -math.sin(t))); x = V((1, 0, 0)); z = x.cross(y)
    return node("gear_lever", part_mesh("gear_lever", p), root, (x, y, z), V((0, -.10, ZF + .09)))

def camera(root):
    cd = bpy.data.cameras.new("camera_forward"); cd.sensor_fit = "VERTICAL"; cd.angle_y = math.radians(75); cd.clip_start = .05
    o = bpy.data.objects.new("camera_forward", cd); root.users_collection[0].objects.link(o); o.parent = root
    t = math.radians(4.6); z = V((0, math.cos(t), math.sin(t))); x = V((-1, 0, 0)); y = z.cross(x)
    m = Matrix.Identity(4)
    for i, col in enumerate((x, y, z)):
        for j in range(3): m[j][i] = col[j]
    for j, v in enumerate((DX, .13, 1.08)): m[j][3] = v
    o.matrix_world = m; return o

# Stations read off the drawing (README.md, "Measurements"): the top line down the middle of the car (along, height), and the outline
# from ahead (height, half the width). The build says how far the model is from each.
TOP = [(-1.86, .792), (-1.637, .854), (-1.478, .895), (-1.319, .926), (-1.107, .926), (-1.00, .916), (-.945, .905), (-.62, 1.111), (-.30, 1.314), (.27, 1.363), (.80, 1.350), (1.12, 1.325), (1.29, 1.300), (1.446, 1.120), (1.62, 1.020), (1.78, .937), (1.83, .880)]
SIDE = [(.214, .768), (.390, .830), (.520, .857), (.580, .875), (.695, .884), (.716, .860), (.758, .800), (.842, .768), (.968, .726), (1.156, .647), (1.300, .580)]
PLAN = [(-1.85, .767), (-1.64, .840), (-1.43, .876), (-1.21, .884), (-1.00, .865), (-.84, .820), (.38, .810), (.59, .834), (.80, .860), (1.23, .870), (1.44, .860), (1.65, .824), (1.81, .770)]      # the outline from above (along, half the width)
def against_the_table(obs):
    E = []
    for o in obs:
        co = [o.matrix_world @ v.co for v in o.data.vertices]; E += [(co[a], co[b]) for a, b in (e.vertices for e in o.data.edges)]
    def cut(axis, at, of, keep=lambda q: True):
        best = 0
        for p, q in E:
            if (p[axis] - at) * (q[axis] - at) < 0:
                h = p.lerp(q, (at - p[axis]) / (q[axis] - p[axis]))
                if keep(h): best = max(best, of(h))
        return best
    body = lambda h: not (h.x > .75 and -.70 < h.y < -.50 and h.z > .85)          # without the mirrors
    for name, table, axis, of in (("top line", TOP, 1, lambda h: h.z), ("outline from ahead", SIDE, 2, lambda h: h.x), ("outline from above", PLAN, 1, lambda h: h.x)):
        off = [(at, 100 * (cut(axis, at + 1e-5, of, body) - want)) for at, want in table]
        print("OUT %s, cm off at each station: %s; most %.1f, mean %.1f" % (name, " ".join("%.2f:%+.1f" % k for k in off), max(abs(k[1]) for k in off), sum(abs(k[1]) for k in off) / len(off)))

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
    b, det, glass, R = body()
    def copy(n): o = bpy.data.objects.new(n, b.data.copy()); sc.collection.objects.link(o); return o
    # the room inside is the cabin's (STYLE rule 6): the body is the shell and what stands on it
    room = copy("room"); lining = finish(room, mirror=True, tol=TOL, only={LINING})
    probe, pane = copy("probe"), to_obj("pane", glass); SEEN = seen_from_outside(finish(probe, det, mirror=True, tol=TOL, drop={LINING}), [pane.data])
    for o in (room, probe, pane): bpy.data.objects.remove(o)
    shell = copy("shell"); shell.data = finish(shell, mirror=True, tol=TOL, drop={LINING}); alone = tris_of(shell); bpy.data.objects.remove(shell)
    nb = finish(b, det, mirror=True, tol=TOL, drop={LINING}, seen=SEEN); bpy.data.objects.remove(b)
    def fixed(name, me):
        o = bpy.data.objects.new(name, me); sc.collection.objects.link(o); o.parent = root; return o
    fo = to_obj("flats", R.flats[0]); bm = bmesh.new(); bm.from_mesh(fo.data); bm.faces.ensure_lookup_table()
    def off(f): return next(n for (pts, _), n in zip([([R.flats[0].v[i] for i in idx], m) for idx, m in R.flats[0].f], R.flats[1]) if (sum(pts, V()) / len(pts) - sum((v.co for v in f.verts), V()) / len(f.verts)).length < 1e-4)
    bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if f.normal.dot(off(f)) < 0]); bm.to_mesh(fo.data); bm.free()
    fm = finish(fo); bpy.data.objects.remove(fo); nb = joined(nb, fm)
    nb.name = "body"; fixed("body", nb)
    fixed("glass", part_mesh("glass", glass))
    co = to_obj("n", furniture())                                       # the flat marks on the dials face the driver
    bm = bmesh.new(); bm.from_mesh(co.data)
    bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if all(e.is_boundary for e in f.edges) and f.normal.dot(DN) < 0])
    bm.to_mesh(co.data); bm.free(); cm = finish(co); bpy.data.objects.remove(co); print("OUT cabin: furniture %d triangles, the room's lining %d" % (len(cm.polygons), len(lining.polygons))); cm = joined(cm, lining); cm.name = "cabin"; fixed("cabin", cm)
    for side, names in ((1, ("wheel_fl", "wheel_rl")), (-1, ("wheel_fr", "wheel_rr"))):
        wm = part_mesh("wheel_l" if side > 0 else "wheel_r", wheel(side), angle=40)
        for n in names:
            x, back, up, dy, dz = WHEELS[n]; o = fixed(n, wm); o.location = (x, back, up)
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
    print("OUT size: length %.3f (published %.3f; nose %.3f, tail %.3f)  width without mirrors %.3f (published %.3f)  height %.3f (published %.3f)" % (hi[1] - lo[1], YT - YN, lo[1], hi[1], R.width, WIDTH, hi[2], HEIGHT))
    against_the_table([ob["body"], ob["glass"]])
    bm = bmesh.new(); bm.from_mesh(ob["body"].data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    print("OUT body: %d open edges: the flat marks, the backs left out, and where the room's lining, which is the cabin's, joins the window frames" % sum(1 for e in bm.edges if len(e.link_faces) != 2))
    bm.free()
    print("OUT the shell: %d triangles, what stands on it: %d" % (alone, tris_of(ob["body"]) - alone))
    cnt = {}
    for q in ob["body"].data.polygons: k = ob["body"].data.materials[q.material_index].name; cnt[k] = cnt.get(k, 0) + 1
    print("OUT body by material:", cnt)
    for n in ("body", "glass", "cabin", "wheel_fl", "steering_wheel", "needle_speed", "gear_lever"): print("OUT %-14s %s" % (n, checks(ob[n])))
    print("OUT materials:", sorted(m.name for m in bpy.data.materials if m.users))
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, CAR + ".blend"))
    if REN != "-":
        sun = rig()
        V2 = {"front": ((-4.6, -6.0, 2.4), (0, .05, .62), 70, -130), "rear": ((4.6, 6.2, 2.4), (0, -.05, .62), 70, 55),
              "side": ((-13.0, 0.06, 1.0), (0, .06, .70), 105, -150), "nose": ((0, -13, 1.0), (0, 0, .70), 170, -150),
              "tail": ((0, 13, 1.0), (0, 0, .70), 170, 40), "low": ((-3.4, -4.6, .95), (0, -.3, .62), 60, -130),
              "wheel": ((-2.6, -2.3, .55), (-.7, YF, .30), 90, -150)}
        VIEWS.clear(); VIEWS.update(V2)
        for v in VIEWS: shoot(v, os.path.join(REN, "%s.png" % v), sun)
        sc.camera = ob["camera_forward"]; sc.render.resolution_x, sc.render.resolution_y = 960, 540; sc.render.filepath = os.path.join(REN, "eye.png")
        bpy.ops.render.render(write_still=True)
main()
