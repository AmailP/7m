# La Lepre, the sports saloon: a small upright two-door saloon of the early 1970s in its sporting trim, an original low-poly shape.
# PROVISIONAL SHAPE: built without a drawing, from the parked kind's figures and the proportions of the
# code-built model it replaces. To be refitted when there is a shape reference.
# Run:  blender -b --python-exit-code 1 --python models/cars/lepre/build/001-build.py -- models/cars/paciosa/start.glb target/models/lepre <render folder or ->
# La Paciosa's starting file gives the shared materials, no shape.
# TRIMMED for the parked budget (body, glass, wheels and the door mirror: 1,500 triangles), the shape unchanged:
#   the room's lining is the cabin's (STYLE rule 6), each pane is one sheet, the backs of the parts sunk into the skin are
#   left out, and the one door mirror is a node of its own, `mirror_l`: it gives way, so it is no part of the car's width
#   or of its middle (the reader measures a mirror left in the body with it).
# Axes: nose to -Y, Z up, metres, +X the car's left (the driver's side).
# Origin: as the parked kind's file has it, on the ground under the body's middle (NOT mid-wheelbase):
#   wheels at y -1.310 and +1.140. A driven car wants its origin where its physics puts it; that is decided with its physics.
#
# Figures and their basis
#   `parked` in assets/cars/lepre/car.ron (no basis stated there): length 3.86, width 1.59,
#     height 1.42, wheelbase 2.45, track 1.31 both ends, wheel 0.56 across.
#   measured on the code-built model: wheel centres x +-0.655, y -1.310 / +1.140, z 0.280;
#     bonnet 0.79 at the nose to 0.84 at the scuttle, screen foot y -0.88, roof y -0.47 to +0.85, rear window foot y +1.10.
#   ASSUMED: tyre section 0.145 (the size such a car wore, 145 R13: radius 0.28 agrees with the kind), underside 0.20,
#     waist 0.845 level to the tail (the code model's boot stood at 0.95: lowered, a boxy saloon of the time has a level waist),
#     arch radius 0.32, housing wall 0.48, two doors, every lamp and bumper size, the whole cabin, the dial scales
#     (speedometer to 180 km/h, rev counter to 8000 rpm, red from 7000), steering wheel 0.383 across, the driver's eye.
import sys, os, math
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "helpers.py")).read())
from mathutils import Matrix

CAR = "lepre"
T = .035                       # wall of the shell
G = .010                       # groove
YF, YR = -1.310, 1.140         # wheel centres, as the parked kind has them
TF, TR = 1.310, 1.310          # tracks
RW, WW = .280, .0725           # tyre radius, half section
RA = .320                      # arch radius
X_IN = .48                     # inner wall of the wheel housings
ZF = .25                       # cabin floor
YN, YT = -1.930, 1.930         # bumper faces
HUB = "c_C8CACC"
SEAT, HARD, FACE, DIALC = "c_2E2A26", "c_141416", "c_060608", "c_1A1A1B"
PAINTC = (.22, .45, .80)
def lin(c): return ((c + .055) / 1.055) ** 2.4 if c > .04045 else c / 12.92
NEW_MATS.update({"paint": (PAINTC, 0, .5), "dark": ((.02, .02, .022), 0, .5), "tyre": ((.015, .015, .016), 0, .9),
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

class Proud(Part):
    """Parts that stand on the skin. The back of one sunk into the skin is seen from nowhere and is left out (rule 6)."""
    whole = False                           # set for a part whose back is seen through the glass, from the seat
    def prism(s, outline, n, d0, d1, m, m_top=None):
        k = len(s.f); Part.prism(s, outline, n, d0, d1, m, m_top)
        if d0 < 0 and not s.whole: del s.f[k + 1]
        return s

# ------------------------------------------------------------------ the hull's rings
# half ring: 0 bottom centre, 1 sill, 2 side low, 3 side top, 4 waist, 5 roof edge low, 6 roof edge, 7 roof mid, 8 top centre
def deck(y, W, zb, zs, cr, b=.047, h=.065):
    wa = V((W - b, y, zs))
    return [V((0, y, zb)), V((W - .035, y, zb)), V((W, y, zb + .07)), V((W - .02, y, zs - h)), wa, wa.copy(), wa.copy(), V((.35, y, zs + .8 * cr)), V((0, y, zs + cr))]
def roof(y, W, zb, zs, zr, cr, xr, c=.03):
    wa = V((W - .047, y, zs)); edge = V((xr, y, zr))
    return [V((0, y, zb)), V((W - .035, y, zb)), V((W, y, zb + .07)), V((W - .02, y, zs - .065)), wa, edge + (wa - edge).normalized() * (.8 * c), V((xr - c, y, zr)), V((xr * .5, y, zr + .75 * cr)), V((0, y, zr + cr))]

def rings():
    R = NS()
    R.ncap = deck(-1.885, .745, .30, .775, .008, b=.02, h=.03)         # the nose's face, upright
    R.B1 = deck(YF, .780, .20, .815, .020)                              # over the front axle
    R.S2 = deck(-.880, .780, .20, .845, .025)                           # scuttle
    R.r = [roof(-.470, .780, .20, .845, 1.398, .012, .600),            # roof: front edge
           roof(.150, .780, .20, .845, 1.405, .015, .605),             # its highest line
           roof(.820, .780, .20, .845, 1.392, .012, .595)]             # rear edge
    R.tpre = deck(1.140, .780, .22, .870, .010)                         # the rear window's foot, the boot's front
    R.tcap = deck(1.885, .745, .32, .860, .008, b=.03, h=.04)
    R.all = [R.ncap, R.B1, R.S2] + R.r + [R.tpre, R.tcap]
    return R

def ring_at(R, y):
    m = R.all; y = min(max(y, m[0][0].y), m[-1][0].y)
    for a, b in zip(m, m[1:]):
        if a[0].y <= y <= b[0].y:
            t = (y - a[0].y) / (b[0].y - a[0].y); return [lerp(p, q, t) for p, q in zip(a, b)]
    raise ValueError(y)
def side_pt(R, y, z):                       # on the body side between its low and top lines
    r = ring_at(R, y); a, b = r[2], r[3]; t = (z - a.z) / (b.z - a.z); q = lerp(a, b, t); return V((q.x, y, z))
def out_n(pts, hint):
    n = newell([V(p) for p in pts]); return n if n.dot(V(hint)) > 0 else -n

def arch_line(y, g=0.0):                    # eight even steps, from the rear foot over the top to the front foot
    r = RA + g; return [(y + r * math.cos(math.pi * i / 8), RW + r * math.sin(math.pi * i / 8)) for i in range(9)]
def arch_cut(y, g=0.0):
    l = arch_line(y, g); return [(l[0][0], -.2)] + l + [(l[-1][0], -.2)]

def body():
    R = rings()
    b = to_obj("body_new", Part().loft([full(r) for r in R.all], PAINT), True)
    a = Part()
    for y in (YF, YR): a.prism_x(arch_cut(y), X_IN, .95, DARK); a.prism_x(arch_cut(y), -.95, -X_IN, DARK)
    boolean(b, a)
    # the room inside: the hull's rings moved inward
    cr = []
    def inner(r, dy, flat=None):
        q = [V((0, 0, ZF)), V((r[2].x - T, 0, ZF)), V((r[3].x - T, 0, r[3].z)), V((r[4].x - T, 0, r[4].z)), V((r[5].x - T, 0, r[5].z - .5 * T)), V((r[6].x - .5 * T, 0, r[6].z - T)), V((r[7].x, 0, r[7].z - T)), V((0, 0, r[8].z - T))]
        if flat is not None:
            for p in q[3:]: p.z = flat
            q[4].x = q[5].x = q[3].x
        for p in q: p.y = r[0].y + dy
        return q
    cr.append(inner(R.S2, .05, flat=R.S2[4].z - T))
    cr.append(inner(R.r[0], .035))
    cr.append(inner(R.r[-1], -.035))
    cr.append(inner(R.tpre, -.045, flat=R.tpre[4].z - T))
    cav = to_obj("cavity", Part().loft([full(r) for r in cr], LINING), True)
    g = Part()
    hb = lambda y: [(y + .37, -.2), (y + .37, .64), (y - .37, .64), (y - .37, -.2)]          # the housings inside are boxes
    for y in (YF, YR): g.prism_x(hb(y), X_IN - .035, .95, LINING); g.prism_x(hb(y), -.95, -X_IN + .035, LINING)
    boolean(cav, g)
    cp = Part().add([v.co for v in cav.data.vertices], [list(q.vertices) for q in cav.data.polygons], LINING); bpy.data.objects.remove(cav)
    boolean(b, cp)

    # shut lines: one mitred cutter each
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
    YD = (-.80, .21)                                                    # the one door's front and rear lines
    YP = .25                                                            # the middle pillar
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        quad = [ring_at(R, YD[0])[3], side_pt(R, YD[0], .28), side_pt(R, YD[1], .28), ring_at(R, YD[1])[3]]; dn = out_n([f(q) for q in quad], (sg, 0, 0))
        for y in YD: groove([f(ring_at(R, y)[3]), f(side_pt(R, y, .28))], dn, ext=0)

    # windows: a hole through the wall, the pane one sheet 1 cm behind the skin (rule 10; it was a slab from 1.4 to 2 cm)
    glass = Part(); wins = {}; pillars = []; panes = []
    def window(name, pts, margins, hint):
        pts = [V(q) for q in pts]; n = out_n(pts, hint); c = sum(pts, V()) / len(pts); pts = [q - n * (q - c).dot(n) for q in pts]   # flat
        o, n = inset(pts, margins, hint); wins[name] = (o, n)
        boolean(b, Part().prism(o, n, -.11, .06, RUBBER))
        o2, _ = inset(pts, [m - .012 for m in margins], hint); glass.add([q - n * .010 for q in o2], [[0, 1, 2, 3]], "glass"); panes.append(n)   # one sheet, its edge 1.2 cm inside the wall
    e2 = R.S2[4] + V((0, 0, .012)); e3 = R.r[0][6]
    window("screen", [mx(e2), e2, e3, mx(e3)], [.035, .045, .03, .045], (0, -1, 1))
    tb = V((.640, R.tpre[0].y, R.tpre[4].z + .006)); tt = V((R.r[-1][6].x - .005, R.r[-1][0].y, R.r[-1][6].z))
    window("rear", [mx(tb), tb, tt, mx(tt)], [.04, .035, .035, .035], (0, 1, 1))
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        rc = R.r[-1]; ra, rb = ring_at(R, YP - .03), ring_at(R, YP + .03)
        window("side%+d" % sg, [f(R.S2[4]), f(rc[4]), f(rc[5]), f(R.r[0][5])], [.02, .03, .022, .055], (sg, 0, 0))
        pil = [f(ra[4]), f(rb[4]), f(rb[5]), f(ra[5])]; pn = out_n(pil, (sg, 0, 0)); pil, _ = inset(pil, [.008, 0, .010, 0], (sg, 0, 0))
        pillars.append((pil, pn))
    # the underside is trim
    me = b.data; names = [m.name for m in me.materials]; di, pi = names.index(DARK), names.index(PAINT)
    for q in me.polygons:
        if q.material_index == pi and q.normal.z < -.9 and q.center.z < .45: q.material_index = di
        # the sill: the hull's lowest strip along the side is trim, between the arches (ASSUMED)
        if q.material_index == pi and q.normal.z < -.3 and abs(q.normal.x) > .5 and q.center.z < .30 and YF < q.center.y < YR: q.material_index = di

    # ---------------------------------------------- what stands proud
    d = Proud(); d.whole = True
    for pil, pn in pillars: d.prism(pil, pn, -.035, .004, DARK)          # the middle pillar: a dark post across the one side opening, over the pane
    d.whole = False
    def plan(pts_half, inner_half, z0, z1, m=DARK):
        pts = [(-x, y) for x, y in pts_half[::-1] if x > 0] + list(pts_half) + list(inner_half) + [(-x, y) for x, y in inner_half[::-1] if x > 0]
        d.prism([(x, y, z0) for x, y in pts], (0, 0, 1), 0, z1 - z0, m)
    def poly(pts, z0, z1, m):
        d.prism([(x, y, z0) for x, y in pts], (0, 0, 1), 0, z1 - z0, m)
    yn, yt = R.ncap[0].y, R.tcap[0].y
    # bumpers, bright: the front one in two halves round the corners with the plate between (with the four lamps, the car's signature), the rear one whole
    half = [(.27, YN), (.70, YN), (.795, YN + .06), (.795, -1.72), (.745, -1.72), (.745, yn + .012), (.27, yn + .012)]
    poly(half, .49, .565, "chrome"); poly([(-x, y) for x, y in half[::-1]], .49, .565, "chrome")
    plan([(.70, YT), (.795, YT - .06), (.795, 1.56)], [(.75, 1.56), (.75, yt - .012)], .49, .565, "chrome")
    d.slab((0, yn, .527), (0, -1, 0), (1, 0, 0), .46, .105, .020, .012, "plate")
    # the grille: a dark panel across the nose, two large round lamps and two smaller ones inboard
    d.slab((0, yn, .668), (0, -1, 0), (1, 0, 0), 1.40, .145, .006, .012, DARK)
    for sg in (1, -1):
        d.disc((sg * .555, yn, .668), (0, -1, 0), (1, 0, 0), .078, 8, .022, .012, "chrome", "lamp")
        d.disc((sg * .330, yn, .660), (0, -1, 0), (1, 0, 0), .052, 8, .020, .012, "chrome", "lamp")
        d.slab((sg * .56, yn, .425), (0, -1, 0), (1, 0, 0), .16, .05, .015, .012, "amber")
    def lamp_block(sg, xs, ys, yface, z0, z1, mats):
        """Two lamps as one block: its face on the tail, the outer piece round the corner onto the side."""
        xs = [sg * x for x in xs]
        vs = [(x, y, z) for x, y0 in zip(xs, ys) for y, z in ((y0, z0), (yface, z0), (yface, z1), (y0, z1))]
        fs = [([0, 1, 2, 3], mats[0]), ([8, 9, 10, 11], mats[1])]
        for i, m in enumerate(mats): fs += [([4 * i + j, 4 * i + (j + 1) % 4, 4 * i + 4 + (j + 1) % 4, 4 * i + 4 + j], m) for j in range(4)]
        d.add(vs, fs, DARK)
    d.slab((0, yt, .665), (0, 1, 0), (1, 0, 0), .46, .105, .014, .012, "plate")
    for sg in (1, -1): lamp_block(sg, (.36, .60, .752), (yt - .012, yt - .012, 1.80), yt + .016, .61, .74, ("red", "amber"))
    # wipers
    so, sn = wins["screen"]; a, c2 = so[0], so[1]
    if a.x > c2.x: a, c2 = c2, a
    u = (c2 - a).normalized(); v = sn.cross(u); v = v if v.z > 0 else -v; mid = (a + c2) / 2
    d.whole = True
    for off in (-.10, .40): d.slab(mid + u * (off - .12) + v * .035, sn, u, .40, .022, .016, .028, DARK)
    d.whole = False
    mirror = Part().slab((.785, -.70, .875), (0, 1, 0), (1, 0, 0), .13, .09, .03, .03, "chrome", "c_9EADBD")   # one door mirror, the driver's: a node of its own
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        nx = f(V((1, 0, .03)))
        d.slab(f(side_pt(R, .09, .75)), nx, (0, 1, 0), .11, .035, .018, .012, "chrome")                      # door handle
        for y in (YF, YR):                                                                                     # arch lips, painted
            il = arch_line(y, -.004)[1:-1]; ol = arch_line(y, .045)[1:-1]; x0, x1 = .745, .795; vs = []; fs = []; k = len(il)
            for (iy, iz), (oy, oz) in zip(il, ol): vs += [(sg * x0, iy, iz), (sg * x1, iy, iz), (sg * x1, oy, oz)]
            for i in range(k - 1):
                for j in range(3): fs.append([3 * i + j, 3 * i + (j + 1) % 3, 3 * i + 3 + (j + 1) % 3, 3 * i + 3 + j])
            fs += [[0, 1, 2], [3 * k - 1, 3 * k - 2, 3 * k - 3]]; d.add(vs, fs, PAINT)
    d.disc((-.42, 1.80, .295), (0, 1, 0), (0, 0, 1), .028, 4, .115, 0, "chrome")                           # exhaust
    R.width = 2 * max(abs(q.x) for q in d.v)
    return b, d, glass, R, mirror, panes

def wheel(side):
    """A 12-sided tyre; the car's own steel wheel: a dished bright disc with four dark slots and a plain cap. 96 triangles."""
    w, Rr, rf, rc = WW, RW, .180, .070; n = 12; vs = []; fs = []
    prof = [(-w, Rr), (w, Rr), (w, rf), (w - .035, rc)]
    for i in range(n):
        a = 2 * math.pi * (i + .5) / n
        vs += [(side * x, r * math.cos(a), r * math.sin(a)) for x, r in prof]
    ci, co = len(vs), len(vs) + 1; vs += [(-side * w, 0, 0), (side * (w - .022), 0, 0)]
    for i in range(n):
        a, b = 4 * i, 4 * ((i + 1) % n)
        fs += [([a, b, b + 1, a + 1], "tyre"), ([a + 1, b + 1, b + 2, a + 2], "tyre"),
               ([a + 2, b + 2, b + 3, a + 3], DARK if i % 3 == 0 else HUB), ([a + 3, b + 3, co], HUB), ([b, a, ci], "tyre")]
    return Part().add(vs, fs, "tyre")

# ------------------------------------------------------------------ the cabin (all of it ASSUMED: the sheet shows no cabin figures)
DX = .33                                    # the driver sits here
YD0 = -.85                                  # the dashboard's front, at the scuttle
DN = V((0, .13, .02)).normalized()          # the instrument face looks at the driver
DUP = V((0, -.02, .13)).normalized()        # up the face
DC = V((DX, YD0 + .22, .8275))              # its middle
DIALS = {"needle_speed": .082, "needle_revs": -.082}

def furniture():
    c = Part()
    sp = [(-.62, ZF - .02), (-.10, ZF - .02), (-.02, ZF + .20), (.10, ZF + .72), (.01, ZF + .74), (-.12, ZF + .26), (-.62, ZF + .23)]
    for x in (DX, -DX):
        c.prism_x(sp, x - .24, x + .24, SEAT); c.prism_x([(.03, ZF + .72), (.11, ZF + .72), (.14, ZF + .90), (.06, ZF + .91)], x - .12, x + .12, SEAT)
    xb = .43
    c.prism_x([(.30, ZF - .02), (.72, ZF - .02), (.80, ZF + .24), (.90, ZF + .62), (.81, ZF + .64), (.72, ZF + .28), (.30, ZF + .24)], -xb, xb, SEAT)
    c.box((-xb, .86, ZF + .58), (xb, 1.08, ZF + .60), HARD)                                              # the shelf under the rear window
    xd = .69
    c.prism_x([(YD0, .50), (YD0 + .20, .54), (YD0 + .24, .70), (YD0 + .16, .805), (YD0, .81)], -xd, xd, HARD)
    c.prism_x([(YD0 + .06, .79), (YD0 + .23, .76), (YD0 + .21, .895), (YD0 + .08, .905)], DX - .19, DX + .19, HARD)   # binnacle
    P = lambda sx, t, h=0.0: DC + V((sx, 0, 0)) + DUP * t + DN * h
    def mark(pts, m):                                                   # a flat mark on a dial, facing the driver
        pts = [V(q) for q in pts]
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(DN) < 0: pts = pts[::-1]
        c.add(pts, [list(range(len(pts)))], m)
    def ray(cx, deg, r0, r1, hw, m):                                    # deg clockwise from straight up, as the driver sees it
        a = math.radians(deg); dd = V((-math.sin(a), math.cos(a))); p = V((dd.y, -dd.x))
        mark([P(cx + dd.x * r + p.x * w, dd.y * r + p.y * w, .0095) for r, w in ((r0, -hw), (r0, hw), (r1, hw), (r1, -hw))], m)
    c.slab(DC, DN, (1, 0, 0), .34, .12, .004, .012, FACE)
    for name, cx in DIALS.items(): c.disc(P(cx, 0), DN, (1, 0, 0), .052, 8, .008, .004, DIALC)
    for k in range(10): ray(DIALS["needle_speed"], -135 + 30 * k, .036, .049, .003, "white")              # every 20 km/h of 180
    for k in range(9): ray(DIALS["needle_revs"], -135 + 33.75 * k, .036, .049, .003, "red" if k >= 7 else "white")   # every 1000 rpm of 8000
    c.box((-.10, -.66, ZF - .02), (.10, .32, ZF + .08), HARD)                                             # tunnel
    c.prism([(-.02, .02, ZF + .07), (.02, .02, ZF + .07), (.02, .05, ZF + .07), (-.02, .05, ZF + .07)], (0, -1, .45), 0, .24, HARD)   # handbrake
    for x, z, w in ((DX + .13, .40, .06), (DX + .02, .40, .07), (DX - .11, .36, .05)):                    # pedals
        c.slab((x, YD0 + .10, z), (0, 1, .5), (1, 0, 0), w, .08, .02, .0, SEAT)
        c.prism([(x - .01, YD0 + .02, z), (x + .01, YD0 + .02, z), (x + .01, YD0 + .02, z + .02), (x - .01, YD0 + .02, z + .02)], (0, 1, 0), 0, .09, HARD)
    return c

def node(name, mesh, root, cols, at):
    """A part that moves: its own node, the given axes (columns: local X, Y, Z) and origin."""
    o = bpy.data.objects.new(name, mesh); root.users_collection[0].objects.link(o); o.parent = root
    m = Matrix.Identity(4)
    for i, col in enumerate(cols):
        for j in range(3): m[j][i] = col[j]
    for j in range(3): m[j][3] = at[j]
    o.matrix_world = m; return o

def split_off(me, material):
    """The faces of one material taken out of a finished mesh, as a mesh of their own."""
    i = [m.name for m in me.materials].index(material)
    out = me.copy(); bm = bmesh.new(); bm.from_mesh(out)
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.material_index != i], context="FACES"); bm.to_mesh(out); bm.free()
    bm = bmesh.new(); bm.from_mesh(me)
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.material_index == i], context="FACES"); bm.to_mesh(me); bm.free()
    return out
def joined(a, b):
    """Two finished meshes as one: b's faces added to a."""
    names = [m.name for m in a.materials]; remap = []
    for m in b.materials:
        if m.name not in names: a.materials.append(m); names.append(m.name)
        remap.append(names.index(m.name))
    bm = bmesh.new(); bm.from_mesh(a); old = set(bm.faces); bm.from_mesh(b)
    for f in bm.faces:
        if f not in old: f.material_index = remap[f.material_index]
    bm.to_mesh(a); bm.free(); bpy.data.meshes.remove(b); return a
def renormal(me, name):
    """The shading of a finished mesh again, after faces left it or joined it: smooth within a panel, hard at the folds it has."""
    for a in list(me.attributes):
        if a.name == "custom_normal": me.attributes.remove(a)
    o = bpy.data.objects.new("n", me); bpy.context.scene.collection.objects.link(o)
    m = o.modifiers.new("wn", "WEIGHTED_NORMAL"); m.keep_sharp = True; m.mode = "FACE_AREA"; m.weight = 50
    dg = bpy.context.evaluated_depsgraph_get(); dg.update()
    new = bpy.data.meshes.new_from_object(o.evaluated_get(dg)); bpy.data.objects.remove(o); bpy.data.meshes.remove(me); new.name = name; return new

def part_mesh(name, part, angle=30):
    o = to_obj(name, part); me = finish(o, angle=angle); bpy.data.objects.remove(o); me.name = name; return me

def needle(name, root):
    """Origin on the dial's axis at its face; local -Y at the driver, local Z up the face; written straight up."""
    p = Part(); out = [(-.004, -.010), (.004, -.010), (.0015, .044), (-.0015, .044)]
    p.add([(x, -.003, z) for x, z in out] + [(x, -.006, z) for x, z in out], [[0, 1, 2, 3], [7, 6, 5, 4]] + [[i, 4 + i, 4 + (i + 1) % 4, (i + 1) % 4] for i in range(4)], "amber")
    at = DC + V((DIALS[name], 0, 0)) + DN * .008; x = (-DN).cross(DUP)
    return node(name, part_mesh(name, p), root, (x, -DN, DUP), at)

def steering_wheel(root):
    """Origin at the hub; rim in local XZ, 0.383 across; the column along local +Y, away from the driver."""
    p = Part(); n = 12; Rr = .1915 - .013; s = .013; vs = []; fs = []
    for i in range(n):
        a = 2 * math.pi * i / n; cx, cz = math.cos(a), math.sin(a)
        vs += [((Rr + s) * cx, 0, (Rr + s) * cz), (Rr * cx, -s, Rr * cz), ((Rr - s) * cx, 0, (Rr - s) * cz), (Rr * cx, s, Rr * cz)]
    for i in range(n):
        for j in range(4): fs.append([4 * i + j, 4 * i + (j + 1) % 4, 4 * ((i + 1) % n) + (j + 1) % 4, 4 * ((i + 1) % n) + j])
    p.add(vs, fs, HARD)
    p.box((-Rr, -.008, -.020), (Rr, .012, .020), HARD)                   # the spoke, across
    p.box((-.020, -.008, -Rr), (.020, .012, -.02), HARD)                 # and down
    p.box((-.045, -.014, -.045), (.045, .030, .045), SEAT)               # hub pad
    p.box((-.025, .030, -.025), (.025, .135, .025), HARD)                # column, into the dashboard
    t = math.radians(24); y = V((0, -math.cos(t), -math.sin(t))); x = V((-1, 0, 0)); z = x.cross(y)
    return node("steering_wheel", part_mesh("steering_wheel", p), root, (x, y, z), V((DX, YD0 + .33, .77)))

def gear_lever(root):
    """Origin at its pivot on the tunnel; written standing in neutral along local Z."""
    p = Part(); p.box((-.010, -.010, 0), (.010, .010, .20), HARD); p.box((-.024, -.024, .19), (.024, .024, .24), FACE)
    t = math.radians(14); y = V((0, math.cos(t), -math.sin(t))); x = V((1, 0, 0)); z = x.cross(y)
    return node("gear_lever", part_mesh("gear_lever", p), root, (x, y, z), V((0, -.24, ZF + .07)))

def camera(root):
    cd = bpy.data.cameras.new("camera_forward"); cd.sensor_fit = "VERTICAL"; cd.angle_y = math.radians(75); cd.clip_start = .05
    o = bpy.data.objects.new("camera_forward", cd); root.users_collection[0].objects.link(o); o.parent = root
    t = math.radians(4.6); z = V((0, math.cos(t), math.sin(t))); x = V((-1, 0, 0)); y = z.cross(x)
    m = Matrix.Identity(4)
    for i, col in enumerate((x, y, z)):
        for j in range(3): m[j][i] = col[j]
    for j, v in enumerate((DX, -.08, 1.11)): m[j][3] = v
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
    b, det, glass, R, mirror, panes = body()
    tmp = bpy.data.objects.new("t", b.data.copy()); sc.collection.objects.link(tmp); tmp.data = finish(tmp, mirror=True); sh = checks(tmp); bpy.data.objects.remove(tmp)
    print("OUT shell alone: %d triangles, open edges %d, points without a mirror twin %d" % (sh["tris"], sh["open_edges"], sh["unmirrored_verts"]))
    nb = finish(b, det, mirror=True); bpy.data.objects.remove(b); nb.name = "body"
    def fixed(name, me):
        o = bpy.data.objects.new(name, me); sc.collection.objects.link(o); o.parent = root; return o
    lining = split_off(nb, LINING); ltris = len(lining.polygons)                                      # the room inside is the cabin's
    fixed("body", renormal(nb, "body"))
    go = to_obj("n", glass)                                             # each pane a sheet that faces out
    bm = bmesh.new(); bm.from_mesh(go.data); bm.faces.ensure_lookup_table()
    bmesh.ops.reverse_faces(bm, faces=[f for f, n in zip(bm.faces, panes) if f.normal.dot(n) < 0])
    bm.to_mesh(go.data); bm.free(); gm = finish(go); bpy.data.objects.remove(go); gm.name = "glass"; fixed("glass", gm)
    fixed("mirror_l", part_mesh("mirror_l", mirror))
    co = to_obj("n", furniture())                                       # the flat marks on the dials face the driver
    bm = bmesh.new(); bm.from_mesh(co.data)
    bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if all(e.is_boundary for e in f.edges) and f.normal.dot(DN) < 0])
    bm.to_mesh(co.data); bm.free(); cm = finish(co); bpy.data.objects.remove(co)
    fixed("cabin", renormal(joined(cm, lining), "cabin"))
    for side, names, tr in ((1, ("wheel_fl", "wheel_rl"), 1), (-1, ("wheel_fr", "wheel_rr"), -1)):
        wm = part_mesh("wheel_l" if side > 0 else "wheel_r", wheel(side), angle=40)
        for n, y, t in zip(names, (YF, YR), (TF, TR)):
            o = fixed(n, wm); o.location = (side * t / 2, y, RW)
    needle("needle_speed", root); needle("needle_revs", root); steering_wheel(root); gear_lever(root); camera(root)
    bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)
    bpy.context.view_layer.update()
    lo = [1e9] * 3; hi = [-1e9] * 3
    for n in ("body", "glass", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr"):
        o = ob[n]
        for v in o.data.vertices:
            w = o.matrix_world @ v.co
            for i in range(3): lo[i] = min(lo[i], w[i]); hi[i] = max(hi[i], w[i])
    mw = max(abs((ob["mirror_l"].matrix_world @ v.co).x) for v in ob["mirror_l"].data.vertices)
    print("OUT size: length %.3f (kind 3.860; nose %.3f, tail %.3f)  width %.3f (kind 1.590), middle %+.4f across; to the mirror's tip %.3f  height %.3f (kind 1.420)" % (hi[1] - lo[1], lo[1], hi[1], hi[0] - lo[0], (hi[0] + lo[0]) / 2, mw, hi[2]))
    pk = ("body", "glass", "mirror_l", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr")
    print("OUT parked parts: %d triangles (budget 1,500): %s" % (sum(tris_of(ob[n]) for n in pk), ", ".join("%s %d" % (n, tris_of(ob[n])) for n in pk)))
    bm = bmesh.new(); bm.from_mesh(ob["body"].data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    print("OUT body: %d open edges, all where faces no eye reaches were left out (the room's side of the window frames, the backs of the sunk parts)" % sum(1 for e in bm.edges if len(e.link_faces) != 2))
    bm.free()
    print("OUT proud parts: %d triangles, the lining gone to the cabin: %d" % (tris_of(ob["body"]) + ltris - sh["tris"], ltris))
    cnt = {}
    for q in ob["body"].data.polygons: k = ob["body"].data.materials[q.material_index].name; cnt[k] = cnt.get(k, 0) + 1
    print("OUT body by material:", cnt)
    for n in ("body", "glass", "mirror_l", "cabin", "wheel_fl", "steering_wheel", "needle_speed", "gear_lever"): print("OUT %-14s %s" % (n, checks(ob[n])))
    print("OUT materials:", sorted(m.name for m in bpy.data.materials if m.users))
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, CAR + ".blend"))
    if REN != "-":
        sun = rig()
        V2 = {"front": ((-4.6, -6.0, 2.4), (0, .05, .62), 70, -130), "rear": ((4.6, 6.2, 2.4), (0, -.05, .62), 70, 55),
              "side": ((-13.0, 0.06, 1.0), (0, .06, .70), 105, -150), "nose": ((0, -13, 1.0), (0, 0, .70), 170, -150),
              "tail": ((0, 13, 1.0), (0, 0, .70), 170, 40), "low": ((-3.4, -4.6, .95), (0, -.3, .62), 60, -130),
              "wheel": ((-2.6, -2.3, .55), (-.7, -1.31, .30), 90, -150)}
        VIEWS.clear(); VIEWS.update(V2)
        for v in VIEWS: shoot(v, os.path.join(REN, "%s.png" % v), sun)
        sc.camera = ob["camera_forward"]; sc.render.resolution_x, sc.render.resolution_y = 960, 540; sc.render.filepath = os.path.join(REN, "eye.png")
        bpy.ops.render.render(write_still=True)
main()
