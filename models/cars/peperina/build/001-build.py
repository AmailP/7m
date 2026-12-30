# The body of la Peperina, the cup hatchback, modelled again from nothing, to the style rules (models/STYLE.md).
# Run:  blender -b --python-exit-code 1 --python models/cars/peperina/build/001-build.py -- models/cars/peperina/start.glb target/models/peperina <render folder or ->
# Makes <out>/peperina.blend and peperina.glb. The game draws the parked car from the same file: its body, glass and wheels.
# (models/shared/clean.py holds the clean-mesh steps, models/shared/check.py the check at the end.)
# Where the figures come from:
#   factory dimension sheet: wheelbase 2.446, length 3.743 and 3.801 with the
#     spoilers, width 1.606 (1.630 with the wide arches), height 1.389 for the road car;
#   the physics (peperina.rs): the wheels' places, the race car 68 mm lower than the road car;
#   a three-view line drawing (look and measurement only): heights of the top line, the waist,
#     the bumpers and the sill read at stations, the overhangs' split (0.727 front, 0.631 rear), the door's
#     and the pillars' places. Read by eye and by station, +-2 cm.
#   ASSUMED: the half-widths of the roof and of the nose and tail in plan (no plan view measured yet),
#     the wide arch lips over the slicks (0.832 front, 0.812 rear), the wall of the shell.
# Helpers (solids, cuts, finishing, checks, pictures) come from models/shared/helpers.py.
import sys, os
_here = os.path.dirname(os.path.abspath(__file__))
exec(open(os.path.join(_here, "..", "..", "..", "shared", "helpers.py")).read())
def shared(name):                                # the steps all cars share: models/shared
    return open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", name)).read()
CLEAN = dict(frame=RUBBER)                       # this car has triangles to spare: every panel that crosses the middle keeps its centre line, so its triangles mirror too
exec(shared("start.py"))
exec(shared("clean.py"))                         # the clean-mesh steps replace the helpers' own finish
exec(shared("check.py"))
KNOWN = [        # faces left out though an eye outside can reach their backs; open until they are closed. (node, colour, middle in mm)
    ('body', 'dark', -672, 1632, 242),
    ('body', 'dark', -606, 339, 180),
    ('body', 'dark', -599, 1632, 234),
    ('body', 'dark', -530, 1081, 203),
    ('body', 'dark', -530, 1090, 269),
    ('body', 'dark', -530, 1122, 347),
    ('body', 'dark', -530, 1181, 406),
    ('body', 'dark', -530, 1259, 438),
    ('body', 'dark', -530, 1343, 438),
    ('body', 'dark', -530, 1421, 406),
    ('body', 'dark', -530, 1481, 347),
    ('body', 'dark', -530, 1513, 269),
    ('body', 'dark', -530, 1521, 219),
    ('body', 'dark', -353, 486, 180),
    ('body', 'dark', -177, -286, 180),
    ('body', 'dark', 177, -286, 180),
    ('body', 'dark', 353, 486, 180),
    ('body', 'dark', 530, 1081, 203),
    ('body', 'dark', 530, 1090, 269),
    ('body', 'dark', 530, 1122, 347),
    ('body', 'dark', 530, 1181, 406),
    ('body', 'dark', 530, 1259, 438),
    ('body', 'dark', 530, 1343, 438),
    ('body', 'dark', 530, 1421, 406),
    ('body', 'dark', 530, 1481, 347),
    ('body', 'dark', 530, 1513, 269),
    ('body', 'dark', 530, 1521, 219),
    ('body', 'dark', 599, 1632, 234),
    ('body', 'dark', 606, 339, 180),
    ('body', 'dark', 672, 1632, 242),
    ('body', 'paint', -780, -256, 227),
    ('body', 'paint', -769, 302, 203),
    ('body', 'paint', -738, 1691, 242),
    ('body', 'paint', 738, 1691, 242),
    ('body', 'paint', 769, 302, 203),
    ('body', 'paint', 780, -256, 227),
]
NEW_MATS.update({"chrome": ((.80, .80, .82), 1.0, .5), "lamp": ((.85, .85, .75), 0.0, .5)})
_mat0 = mat
def mat(name):                                   # a c_RRGGBB colour that is not in the file yet is made from its name
    if bpy.data.materials.get(name) or name in NEW_MATS or not name.startswith("c_"): return _mat0(name)
    lin = lambda c: c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4
    NEW_MATS[name] = (tuple(lin(int(name[i:i + 2], 16) / 255) for i in (2, 4, 6)), 0.0, .5); return _mat0(name)

LINING = "c_EBEBE6"   # the pale lining of the game's own cabin for this car (the colour of its matt trim)
PIL_S, PIL_D = .033, .028; PIL_C = .028; LIP_N = 3; HDR_Z = 1.16   # the screen pillar's two frame margins
T = .035                       # wall of the shell (assumed)
G = .010                       # groove
YF, YR = -1.144, 1.302         # wheel centres (the physics')
ZW = .25                       # wheel centre height on slicks (the physics')
RA = .33                       # arch radius (drawing: 0.333)
X_IN = .53                     # inner wall of the wheel housings
ZF = .24                       # cabin floor
def lerp(a, b, t): return a + (b - a) * t

# half ring: 0 bottom centre, 1 sill, 2 side low, 3 the side's widest line, 4 waist, 5 roof edge low, 6 roof edge, 7 roof mid, 8 top centre
def ring(y, W, zb, zs, zc=.56, b=.028, cr=0.0, xr=None, zr=None, c=None):
    c = PIL_C if c is None else c
    low = [V((0, y, zb)), V((W - .045, y, zb)), V((W - .012, y, zb + .07)), V((W, y, zc))]; wa = V((W - b, y, zs))
    if zr is None: return low + [wa, wa.copy(), wa.copy(), V((.38, y, zs + .8 * cr)), V((0, y, zs + cr))]
    edge = V((xr, y, zr))
    return low + [wa, edge + (wa - edge).normalized() * (.8 * c), V((xr - c, y, zr)), V((xr * .5, y, zr + .75 * cr)), V((0, y, zr + cr))]

def rings():
    R = NS()
    R.n0 = ring(-1.830, .695, .30, .560, zc=.47, b=.02)                 # the lamp face's foot, at the bumper's top
    R.n1 = ring(-1.766, .742, .27, .685, zc=.52, b=.03, cr=.020)        # the bonnet's lip
    R.n2 = ring(-1.600, .775, .22, .748, b=.04, cr=.025)
    R.B1 = ring(-1.345, .795, .18, .812, b=.04, cr=.025)
    R.S2 = ring(-.880, .803, .18, .865)                                 # scuttle
    R.r = [ring(-.137, .803, .18, .853, xr=.555, zr=1.292),             # roof: front edge
           ring(.150, .803, .18, .855, xr=.565, zr=1.309, cr=.020),
           ring(.860, .803, .18, .859, xr=.565, zr=1.309, cr=.020),
           ring(1.300, .795, .18, .862, xr=.545, zr=1.284)]             # rear edge
    R.tpre = ring(1.808, .775, .25, .832, zc=.60)                       # the rear window's foot
    R.tcap = ring(1.852, .765, .28, .826, zc=.60)
    R.all = [R.n0, R.n1, R.n2, R.B1, R.S2] + R.r + [R.tpre, R.tcap]
    R.mid = [R.n1, R.n2, R.B1, R.S2] + R.r + [R.tpre]
    return R

def ring_at(R, y):
    m = R.mid; y = min(max(y, m[0][0].y), m[-1][0].y)
    for a, b in zip(m, m[1:]):
        if a[0].y <= y <= b[0].y:
            t = (y - a[0].y) / (b[0].y - a[0].y); return [lerp(p, q, t) for p, q in zip(a, b)]
    raise ValueError(y)
def out_n(pts, hint):
    n = newell([V(p) for p in pts]); return n if n.dot(V(hint)) > 0 else -n
def arc(y, r, n=8): return [(y + r * math.cos(math.pi * i / n), ZW + r * math.sin(math.pi * i / n)) for i in range(n + 1)]
def arch_cut(y, r=RA): l = arc(y, r); return [(l[0][0], -.2)] + l + [(l[-1][0], -.2)]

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
    for r in R.r[1:-1]: cr.append(inner(r, 0))
    cr.append(inner(R.r[-1], -.035))
    cr.append(inner(R.tpre, -.045, flat=R.tpre[4].z - T))
    cav = to_obj("cavity", Part().loft([full(r) for r in cr], LINING), True)
    g = Part()
    hb = lambda y: [(y + RA + .035, -.2), (y + RA + .035, ZW + RA + .035), (y - RA - .035, ZW + RA + .035), (y - RA - .035, -.2)]
    for y in (YF, YR): g.prism_x(hb(y), X_IN - .035, .95, LINING); g.prism_x(hb(y), -.95, -X_IN + .035, LINING)
    boolean(cav, g)
    cp = Part().add([v.co for v in cav.data.vertices], [list(q.vertices) for q in cav.data.polygons], LINING); bpy.data.objects.remove(cav)
    boolean(b, cp)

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
    yd0, yd1 = -.706, .255                                              # the front door's shut lines (drawing; the pillar behind it where the physics has it)
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        for y in (yd0, yd1):
            r = ring_at(R, y); groove([f(r[4]), f(r[3]), f(V((r[2].x, y, .30)))], (sg, 0, 0), ext=0)
        # the rear door's back edge: down from the waist, forward round the arch (estimate)
        r = ring_at(R, 1.06); groove([f(r[4]), f(r[3]), f(V((r[2].x, .93, .44))), f(V((r[2].x, .93, .30)))], (sg, 0, 0), ext=0)
    xb = .62; bz = lambda y: lerp(ring_at(R, y)[7].z, ring_at(R, y)[4].z, (xb - .38) / (ring_at(R, y)[4].x - .38))
    for sg in (1, -1): groove([(sg * xb, y, bz(y)) for y in (-1.60, -1.345, -.93)], (0, -.15, 1))      # the bonnet's sides
    xg, zg = .50, .60
    groove([(xg, 1.852, .815), (xg, 1.852, zg), (-xg, 1.852, zg), (-xg, 1.852, .815)], (0, 1, 0))          # the hatch

    glass = Part(); wins = {}; pillars = []; panes = []
    def window(name, pts, margins, hint):
        pts = [V(q) for q in pts]; n = out_n(pts, hint); c = sum(pts, V()) / len(pts); pts = [q - n * (q - c).dot(n) for q in pts]   # flat
        o, n = inset(pts, margins, hint); wins[name] = (o, n)
        boolean(b, Part().prism(o, n, -.11, .06, RUBBER))
        panes.append(([q - n * GLASS_IN for q in o], "glass", n))       # one sheet, facing out, its corners the frame's own
    e2, e3 = R.S2[4], R.r[0][6]
    window("screen", [mx(e2), e2, e3, mx(e3)], [.03, PIL_S, .035, PIL_S], (0, -1, 1))
    tb, tt = R.tpre[4], R.r[-1][6]
    window("rear", [mx(tb), tb, tt, mx(tt)], [.05, .075, .05, .075], (0, 1, 1))
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        ra, rb, rc = ring_at(R, .225), ring_at(R, .285), R.r[-1]
        window("door%+d" % sg, [f(R.S2[4]), f(ra[4]), f(ra[5]), f(R.r[0][5])], [.02, 0, .025, PIL_D], (sg, 0, 0))
        window("quarter%+d" % sg, [f(rb[4]), f(rc[4]), f(rc[5]), f(rb[5])], [.025, .09, .025, 0], (sg, 0, 0))
        pil = [f(ra[4]), f(rb[4]), f(rb[5]), f(ra[5])]; pn = out_n(pil, (sg, 0, 0)); pil, _ = inset(pil, [.02, 0, .025, 0], (sg, 0, 0))
        pillars.append((pil, pn))
    me = b.data; names = [m.name for m in me.materials]; di, pi = names.index(DARK), names.index(PAINT)
    for q in me.polygons:                                               # the underside is trim
        if q.material_index == pi and q.normal.z < -.9 and q.center.z < .45: q.material_index = di

    # ---------------------------------------------- what stands proud
    d = Part(); d.backs = False               # what is sunk in the body has no back face
    one = Part(); one.backs = False           # on one side on purpose: the wiper, the exhaust
    for pil, pn in pillars: d.prism(pil, pn, -.001, .004, DARK, back=False)          # the pillar behind the door
    def plan(pts_half, inner_half, z0, z1, m=DARK):
        pts = [(-x, y) for x, y in pts_half[::-1] if x > 0] + list(pts_half) + list(inner_half) + [(-x, y) for x, y in inner_half[::-1] if x > 0]
        d.prism([(x, y, z0) for x, y in pts], (0, 0, 1), 0, z1 - z0, m)
    yf = -1.871                                                          # bumpers: a bar above a set-back apron, bowed in plan, wrapped to the arches
    plan([(.52, yf), (.70, yf + .04), (.775, yf + .13), (.805, -1.50)], [(.745, -1.50), (.70, -1.79)], .40, .56)
    plan([(.52, yf + .015), (.70, yf + .055), (.77, yf + .14), (.798, -1.50)], [(.735, -1.50)], .19, .41, PAINT)     # a plain block under the nose
    yr = 1.933
    plan([(.55, yr), (.76, yr - .07), (.80, 1.66)], [(.74, 1.66), (.70, 1.83)], .40, .56)
    plan([(.70, yr - .03), (.795, 1.66)], [(.73, 1.66), (.69, 1.80)], .25, .41, PAINT)      # hollow behind: a plain block showed in the boot
    # the lamp face: lamps to the corners, turn lights round them, a slot between
    a0, a1 = R.n0[4], R.n1[4]; s = (V((0, a1.y, a1.z)) - V((0, a0.y, a0.z))); nl = V((0, -s.z, s.y)).normalized(); cz = lambda x: V((x, (a0.y + a1.y) / 2, (a0.z + a1.z) / 2 + .004))
    d.slab(cz(0), nl, (1, 0, 0), .44, .045, .004, .012, DARK)
    for sg in (1, -1):
        d.slab(cz(sg * .44), nl, (1, 0, 0), .40, .105, .015, .02, "lamp")
        d.slab(cz(sg * .672), nl, (1, 0, 0), .06, .105, .015, .03, "amber")
    for sg in (1, -1):                                                   # tail lamps beside the hatch: one block, three bands
        x0, x1 = sorted((sg * .52, sg * .755)); zs = (.615, .665, .755, .815)
        vs = [(x, y, z) for z in zs for x, y in ((x0, 1.84), (x1, 1.84), (x1, 1.867), (x0, 1.867))]
        d.add(vs, [[3, 2, 1, 0]], "white"); d.add(vs, [[12, 13, 14, 15]], "amber")
        for i, m in enumerate(("white", "red", "amber")): d.add(vs, [[4 * i + j, 4 * i + (j + 1) % 4, 4 * i + 4 + (j + 1) % 4, 4 * i + 4 + j] for j in range(4)], m)
    # wipers (flat parts are allowed to stand off the glass)
    so, sn = wins["screen"]; a, c2 = so[0], so[1]
    if a.x > c2.x: a, c2 = c2, a
    u = (c2 - a).normalized(); v = sn.cross(u); v = v if v.z > 0 else -v; mid = (a + c2) / 2
    for off in (.16,): one.slab(mid + u * (off - .12) + v * .035, sn, u, .50, .022, .016, .028, DARK)
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        nx = f(V((1, 0, -.04)))
        d.slab(f(V((.798, .08, .505))), nx, (0, 1, 0), 1.76, .05, .012, .03, DARK)                            # the rubbing strip
        for y in (.14, .92): r = ring_at(R, y); hp = lerp(r[3], r[4], .78); d.slab(f(hp), f(V((1, 0, .09))), (0, 1, 0), .11, .035, .015, .012, DARK)   # handles
        d.slab((sg * .80, -.66, .93), (0, 1, 0), (1, 0, 0), .15, .09, .03, .03, DARK, "c_9EADBD"); d.unseen.discard(len(d.f) - 5)              # mirror, its glass to the rear
        r = ring_at(R, -.20); dp = lerp(r[3], r[4], .45); d.slab(f(V((dp.x, -.20, dp.z))), f(V((1, 0, .09))), (0, 1, 0), .46, .34, .004, .012, "white")   # blank number panel
        for y, xo in ((YF, .832),):                                                               # arch lips over the slicks
            W = ring_at(R, y)[3].x; il = arc(y, RA - .004, LIP_N); ol = arc(y, RA + .05, LIP_N); x0 = W - .04; vs = []; fs = []
            for (iy, iz), (oy, oz) in zip(il, ol): vs += [(sg * x0, iy, iz), (sg * xo, iy, iz), (sg * xo, oy, oz)]
            for i in range(LIP_N):
                for j in range(3): fs.append([3 * i + j, 3 * i + (j + 1) % 3, 3 * i + 3 + (j + 1) % 3, 3 * i + 3 + j])
            fs += [[0, 1, 2], [3 * LIP_N + 2, 3 * LIP_N + 1, 3 * LIP_N]]; d.add(vs, fs, PAINT)
    # the roof spoiler over the hatch
    r3 = R.r[-1]; d.prism_x([(1.25, r3[8].z - .01), (1.385, r3[8].z - .075), (1.40, r3[8].z + .012), (1.27, r3[8].z + .02)], -.50, .50, PAINT)
    one.disc((-.40, 1.85, .225), (0, 1, 0), (0, 0, 1), .03, 3, .09, 0, "chrome")                                 # exhaust
    R.width = 2 * max(abs(q.x) for q in d.v if not (-.75 < q.y < -.57 and .86 < q.z < 1.0))
    R.wins = wins; R.panes = panes; R.one = one
    return b, d, glass, R

def furniture(R):
    """A simple cabin for the new shell: dashboard, the driver's bucket seat, tunnel, pedals, column, a rear hoop.
    The walls, floor and roof are the body's own lining; the instrument pod, wheel, lever, needle and lamps are the
    starting file's nodes, left where they stand. ASSUMED sizes throughout."""
    c = Part(); zf = ZF; seat = "c_333336"; hard = "c_141416"
    yf = -.82; c.prism_x([(yf, .50), (yf + .26, .54), (yf + .32, .72), (yf + .22, .835), (yf, .84)], -.70, .70, hard)      # dashboard
    sp = [(-.02, zf - .02), (.44, zf - .02), (.52, zf + .16), (.66, zf + .70), (.57, zf + .72), (.44, zf + .22), (-.02, zf + .17)]
    c.prism_x(sp, .36 - .23, .36 + .23, seat); c.prism_x([(.59, zf + .70), (.67, zf + .70), (.71, zf + .90), (.63, zf + .91)], .36 - .12, .36 + .12, seat)
    c.box((-.09, -.62, zf - .02), (.15, .50, zf + .06), hard)                                                              # tunnel
    c.prism([(.34, -.50, .78), (.38, -.50, .78), (.38, -.50, .82), (.34, -.50, .82)], (0, .93, .05), -.14, .20, hard)       # column
    for x, z, w in ((.50, .40, .06), (.39, .40, .07), (.27, .37, .05)):                                                    # pedals
        c.slab((x, -.70, z), (0, 1, .5), (1, 0, 0), w, .08, .02, .0, seat); c.prism([(x - .01, -.80, z), (x + .01, -.80, z), (x + .01, -.80, z + .02), (x - .01, -.80, z + .02)], (0, 1, 0), 0, .11, hard)
    for x0, x1 in ((.60, .64), (-.64, -.60)): c.box((x0, .80, zf - .02), (x1, .84, 1.20), "c_4D4F54", top=False)                       # hoop behind the seat
    c.box((-.64, .80, 1.17), (.64, .84, 1.21), "c_4D4F54")
    # the rail over the screen: the roof's front edge as the seat sees it. Its ends lean in with the pillars, inside the skin.
    rail = [(-.16, 1.258, .515), (-.17, HDR_Z, .575), (-.14, HDR_Z, .575), (.06, 1.258, .515)]
    c.add([(-x, y, z) for y, z, x in rail] + [(x, y, z) for y, z, x in rail], [[3, 2, 1, 0], [4, 5, 6, 7]] + [[i, (i + 1) % 4, 4 + (i + 1) % 4, 4 + i] for i in range(4)], LINING)
    # the speedometer: a small housing on the dashboard beside the pod, seen past the wheel's rim, its face at the driver's eye.
    # Scale 0-240 km/h (the car's `speedo` in the game), a mark every 40 km/h = every 45 degrees of the 270.
    n, up, left = DIAL_AXES(); P = lambda sx, t, h=0.0: DIAL_C + left * sx + up * t + n * h
    def ray(deg, r0, r1, hw, m):                                         # a flat mark, deg clockwise from straight up as the driver sees it
        a = math.radians(deg); dx, dt = -math.sin(a), math.cos(a); px, pt = dt, -dx
        pts = [P(dx * r + px * w, dt * r + pt * w, .0095) for r, w in ((r0, -hw), (r0, hw), (r1, hw), (r1, -hw))]
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(n) < 0: pts = pts[::-1]
        c.add(pts, [[0, 1, 2, 3]], "white")
    c.slab(DIAL_C, n, left, .105, .10, 0, .08, hard)
    c.disc(DIAL_C, n, left, .044, 8, .008, .004, "c_1A1A1B")
    for k in range(7): ray(-135 + 45 * k, .030, .041, .003, "white")
    return c

DIAL_C = V((.13, -.56, .875))                # the speedometer's middle (ASSUMED place: clear of the wheel's rim from the eye)
def DIAL_AXES():
    n = (V((.36, .21, 1.08)) - DIAL_C).normalized(); up = V((0, 0, 1)); up = (up - n * up.dot(n)).normalized(); return n, up, n.cross(up)

def needle_speed(root):
    """The speedometer's hand as its own node, as needle_revs: origin on the dial's axis, the node's -Y at the driver,
    the hand written straight up the dial (the node's Z): the game turns it."""
    n, up, left = DIAL_AXES(); at = DIAL_C + n * .008
    me = bpy.data.meshes.new("needle_speed"); me.materials.append(mat("c_FF730D")); bm = bmesh.new()
    out = [(-.004, -.010), (.004, -.010), (.0015, .036), (-.0015, .036)]
    a = [bm.verts.new((x, -.003, z)) for x, z in out]; b = [bm.verts.new((x, -.006, z)) for x, z in out]
    bm.faces.new(a); bm.faces.new(b[::-1])
    for i in range(4): bm.faces.new([a[i], b[i], b[(i + 1) % 4], a[(i + 1) % 4]])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces); bmesh.ops.triangulate(bm, faces=bm.faces); bm.to_mesh(me); bm.free()
    o = bpy.data.objects.new("needle_speed", me); root.users_collection[0].objects.link(o); o.parent = root; o.rotation_mode = "QUATERNION"
    from mathutils import Matrix
    m = Matrix.Identity(4)
    for i, col in enumerate((-left, -n, up)):
        for j in range(3): m[j][i] = col[j]
    for j in range(3): m[j][3] = at[j]
    o.matrix_world = m
    return o

def slick(side):
    """La Peperina's wheel: a square-shouldered slick on a 13 inch rim, the rim a dish in six light and six dark
    fields. Same radius and width as the starting file's wheel (0.254, 0.203), 12 sides, 96 triangles. ASSUMED rim shape."""
    w, Rr, rf, rh, dish = .1015, .254, .172, .055, .05; n = 12; vs = []; fs = []; rim, dk = "c_EDEDE8_r55", "c_212124"
    prof = [(-w, Rr), (w, Rr), (w, rf), (w - dish, rh)]
    for i in range(n):
        a = 2 * math.pi * i / n; vs += [(side * x, r * math.cos(a), r * math.sin(a)) for x, r in prof]
    ci, co = len(vs), len(vs) + 1; vs += [(-side * w, 0, 0), (side * (w - dish), 0, 0)]
    for i in range(n):
        a, b = 4 * i, 4 * ((i + 1) % n)
        q = [([a, b, b + 1, a + 1], "tyre"), ([a + 1, b + 1, b + 2, a + 2], "tyre"), ([a + 2, b + 2, b + 3, a + 3], rim if i % 2 else dk), ([a + 3, b + 3, co], rim), ([b, a, ci], "tyre")]
        fs += q if side > 0 else [(f[::-1], m) for f, m in q]
    return Part().add(vs, fs, "tyre")

def main():
    open_start(SRC); ob = bpy.data.objects
    b, det, glass, R = body()
    FRAMES = list(R.wins.values()); ROOM = {LINING}
    tmp = bpy.data.objects.new("t", b.data.copy()); bpy.context.scene.collection.objects.link(tmp); shell = tmp.data = finish(tmp, mirror=True); shell.use_fake_user = True; sh = checks(tmp); bpy.data.objects.remove(tmp)
    # The room (the lining) is the cabin's: the body is the shell, as a parked car is drawn.
    room = bpy.data.objects.new("room", b.data.copy()); bpy.context.scene.collection.objects.link(room); room.data = finish(room, mirror=True, only=ROOM, frames=FRAMES)
    print("OUT shell alone: %d triangles, open edges %d, points without a mirror twin %d" % (sh["tris"], sh["open_edges"], sh["unmirrored_verts"]))
    nb = finish(b, det, mirror=True, drop=ROOM, frames=FRAMES, halves=True, lone=R.one, inside=shell); bpy.data.objects.remove(b)
    old = ob["body"].data; ob["body"].data = nb; bpy.data.meshes.remove(old); nb.name = "body"
    o = bpy.data.objects.new("glass_new", bpy.data.meshes.new("g")); bpy.context.scene.collection.objects.link(o); new = finish(o, flats=R.panes); bpy.data.objects.remove(o); old = ob["glass"].data; ob["glass"].data = new; bpy.data.meshes.remove(old); new.name = "glass"
    o = to_obj("n", furniture(R))
    bm = bmesh.new(); bm.from_mesh(o.data); pn = DIAL_AXES()[0]                # the flat marks on the dial face the driver
    bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if all(e.is_boundary for e in f.edges) and f.normal.dot(pn) < 0]); bm.to_mesh(o.data); bm.free()
    print("OUT   triangles of the cabin's parts inside the shell, left out:", drop_sunk(o.data, shell))
    new = finish(o); bpy.data.objects.remove(o); old = ob["cabin"].data; ob["cabin"].data = new; bpy.data.meshes.remove(old); new.name = "cabin"
    room.matrix_world = ob["cabin"].matrix_world.inverted() @ room.matrix_world; room.data.transform(room.matrix_world); room.matrix_world = ob["cabin"].matrix_world
    print("OUT room, now in the cabin:", tris_of(room))
    with bpy.context.temp_override(active_object=ob["cabin"], selected_editable_objects=[ob["cabin"], room], selected_objects=[ob["cabin"], room]): bpy.ops.object.join()
    me = ob["cabin"].data; used = set(q.material_index for q in me.polygons)
    for i in reversed(range(len(me.materials))):
        if i not in used: me.materials.pop(index=i)
    for side, names in ((1, ("wheel_fl", "wheel_rl")), (-1, ("wheel_fr", "wheel_rr"))):
        w = to_obj("w", slick(side)); wm = finish(w, angle=40); bpy.data.objects.remove(w); wm.name = "wheel_l" if side > 0 else "wheel_r"
        for nm in names: old = ob[nm].data; ob[nm].data = wm; bpy.data.meshes.remove(old)
    needle_speed(ob["peperina"])
    shell.use_fake_user = False
    bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)
    lo = [1e9] * 3; hi = [-1e9] * 3
    for n in ("body", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr"):
        o = ob[n]
        for v in o.data.vertices:
            w = o.matrix_world @ v.co
            for i in range(3): lo[i] = min(lo[i], w[i]); hi[i] = max(hi[i], w[i])
    print("OUT size: length %.3f (sheet 3.801 with spoilers; nose %.3f, tail %.3f)  width with mirrors and wheels %.3f, body %.3f (sheet 1.606 / 1.630)  height %.3f (physics 1.329)" % (hi[1] - lo[1], lo[1], hi[1], hi[0] - lo[0], R.width, hi[2]))
    bm = bmesh.new(); bm.from_mesh(ob["body"].data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    for e in bm.edges:
        if len(e.link_faces) != 2: print("OUT open edge", [tuple(round(c, 3) for c in v.co) for v in e.verts], len(e.link_faces))
    bm.free()
    print("OUT proud parts: %d triangles" % (tris_of(ob["body"]) - sh["tris"]))
    for n in ("body", "glass", "cabin", "wheel_fl", "wheel_fr", "needle_speed"): print("OUT %-9s %s" % (n, checks(ob[n])))
    for n in ("wheel_fl", "cabin", "needle_speed"): print("OUT %s roughness" % n, sorted({round(m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value, 2) for m in ob[n].data.materials}), [round(c, 4) for c in ob[n].data.vertices[0].co] if n == "wheel_fl" else "")
    print("OUT body roughness:", sorted({round(m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value, 2) for m in ob["body"].data.materials}), sorted(m.name for m in ob["body"].data.materials))
    bpy.context.view_layer.update(); check_car(KNOWN)        # stops here, before anything is written, when the car has a gap
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, "peperina.blend"), copy=True)
    bpy.ops.export_scene.gltf(filepath=os.path.join(OUT, "peperina.glb"), export_format="GLB", export_cameras=True, export_extras=True)
    if REN != "-":
        sun = rig()
        VIEWS.update({"front": ((-4.6, -5.9, 2.3), (0, .1, .62), 70, -130), "rear": ((4.6, 6.1, 2.3), (0, .0, .62), 70, 55), "side": ((-12.5, 0.05, .95), (0, .05, .68), 105, -150)})
        for v in ("front", "rear", "side", "nose", "tailq", "top"): shoot(v, os.path.join(REN, "new-%s.png" % v), sun)
main()
