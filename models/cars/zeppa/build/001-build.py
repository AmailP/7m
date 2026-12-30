# La Zeppa, the wedge saloon: a four-door sports saloon of the mid 1980s, an original low-poly shape. Built from nothing.
# Run:  blender -b --python-exit-code 1 --python models/cars/zeppa/build/001-build.py -- models/cars/paciosa/start.glb target/models/zeppa <render folder or ->
# La Paciosa's starting file gives the shared materials, no shape.
# Axes: nose to -Y, Z up, metres, +X the car's left (the driver's side). Origin on the ground, mid-wheelbase.
#
# Figures and their basis
#   homologation form of such a car: wheelbase 2.510, tracks 1.396 / 1.382, overhangs 0.865 / 1.045, width 1.678, rims 6.5 x 14.
#   factory dimension sheet of the narrow sister (type approval drawing): height 1.400, steering wheel 0.383 across,
#     heights on the sheet's end views: 0.700 top of the lamp band, 0.375 the apron's lamps, 0.780 top of the tail band.
#   read off that sheet's side view by proportion (+-2 cm): bonnet edge 0.70, scuttle 0.92,
#     roof's front edge at y -0.26, its rear edge at y +1.19, rear window's foot at y +1.74 and z 1.045,
#     boot's rear edge z 1.03, waist 0.92 rising to 0.95, arch radius 0.335, door lines, bumper and lamp bands.
#   the tyre by its size, 195/60 R14: radius 0.295, section 0.195.
#   read off the homologation form's photograph by proportion: the rear apron's lower edge, level with the wheels' centres: 0.30.
#   ASSUMED: the front apron and the skirts between the arches (in the body's colour), underside 0.21, wheel-housing inner wall
#     0.50, the whole cabin (seats, dashboard, dials: speedometer to 240 km/h, rev counter to 8000 rpm), the driver's
#     eye (0.36, 0.13, 1.10), the lever's pivot.
import sys, os, math
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "helpers.py")).read())
from mathutils import Matrix

CAR = "zeppa"
T = .035                       # wall of the shell
G = .010                       # groove
YF, YR = -1.255, 1.255         # wheel centres
TF, TR = 1.396, 1.382          # tracks
RW, WW = .295, .0975           # tyre radius, half section
RA = .335                      # arch radius
# The wheels as `m7_physics::Car` stands on them at rest, seen from this model (left, back, up), and how far the outward left end
# of each axle lies back and up of its right one, over a metre. From `assets/cars/zeppa/car.ron`: a change there moves them.
WHEELS = {"wheel_fl": (.69802, -1.25505, .29302, -.00173, .00018), "wheel_fr": (-.69796, -1.25503, .29286, .00172, -.00006),
          "wheel_rl": (.69100, 1.25493, .29577, 0, .00010), "wheel_rr": (-.69100, 1.25493, .29562, 0, .00010)}
X_IN = .50                     # inner wall of the wheel housings
ZF = .27                       # cabin floor
YN, YT = -2.120, 2.300         # bumper faces: 0.865 ahead of the front axle, 1.045 behind the rear one
HUB = "c_C8CACC"
SEAT, HARD, FACE, DIALC = "c_3A3A3E", "c_141416", "c_060608", "c_1A1A1B"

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
# half ring: 0 bottom centre, 1 sill, 2 side low, 3 side top, 4 waist, 5 roof edge low, 6 roof edge, 7 roof mid, 8 top centre
def deck(y, W, zb, zs, cr, b=.047, h=.065):
    wa = V((W - b, y, zs))
    return [V((0, y, zb)), V((W - .035, y, zb)), V((W, y, zb + .07)), V((W - .02, y, zs - h)), wa, wa.copy(), wa.copy(), V((.35, y, zs + .8 * cr)), V((0, y, zs + cr))]
def roof(y, W, zb, zs, zr, cr, xr, c=.03):
    wa = V((W - .047, y, zs)); edge = V((xr, y, zr))
    return [V((0, y, zb)), V((W - .035, y, zb)), V((W, y, zb + .07)), V((W - .02, y, zs - .065)), wa, edge + (wa - edge).normalized() * (.8 * c), V((xr - c, y, zr)), V((xr * .5, y, zr + .75 * cr)), V((0, y, zr + cr))]

def rings():
    R = NS()
    R.ncap = deck(-2.020, .745, .30, .690, .010, b=.02, h=.03)         # the nose's face, behind the bumper
    R.B1 = deck(YF, .790, .21, .826, .030)                              # over the front axle: the wedge is one straight line
    R.S2 = deck(-.660, .790, .21, .920, .035)                           # scuttle
    R.r = [roof(-.260, .790, .21, .925, 1.362, .012, .580),            # roof: front edge
           roof(.150, .790, .21, .932, 1.385, .015, .590),             # its highest line
           roof(1.190, .790, .21, .952, 1.355, .012, .570)]            # rear edge
    R.tpre = deck(1.740, .785, .24, 1.045, .012)                        # the rear window's foot: the waist has kicked up to the boot
    R.tcap = deck(2.165, .755, .30, 1.022, .008, b=.03, h=.04)
    R.all = [R.ncap, R.B1, R.S2] + R.r + [R.tpre, R.tcap]      # trimmed to the budget: no second ring at the nose and tail corners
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
    boolean(cav, Part().box((-.52, -.85, ZF), (.52, -.58, .60), LINING), "UNION")                       # the footwell, ahead to the wheel housings
    g = Part()
    hb = lambda y: [(y + .39, -.2), (y + .39, .67), (y - .39, .67), (y - .39, -.2)]          # the housings inside are boxes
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
    YD = (-.70, .32, 1.17)                                             # door lines: front door's front, the middle pillar, rear door's rear
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        quad = [ring_at(R, YD[0])[3], side_pt(R, YD[0], .30), side_pt(R, YD[1], .30), ring_at(R, YD[1])[3]]; dn = out_n([f(q) for q in quad], (sg, 0, 0))
        for y in YD[:2]: groove([f(ring_at(R, y)[3]), f(side_pt(R, y, .30))], dn, ext=0)
        # the rear door's rear line: down from the window, then forward along the wheel arch (ASSUMED)
        groove([f(ring_at(R, YD[2])[3]), f(side_pt(R, YD[2], .80)), f(side_pt(R, 1.04, .60))], dn, ext=0)
    # (the boot lid's side lines are given up for the budget)

    # windows: a hole through the wall, the pane 1 cm behind the skin
    glass = Part(); wins = {}; pillars = []
    def window(name, pts, margins, hint):
        pts = [V(q) for q in pts]; n = out_n(pts, hint); c = sum(pts, V()) / len(pts); pts = [q - n * (q - c).dot(n) for q in pts]   # flat
        o, n = inset(pts, margins, hint); wins[name] = (o, n)
        boolean(b, Part().prism(o, n, -.11, .06, RUBBER))
        o2, _ = inset(pts, [m - .012 for m in margins], hint); glass.prism(o2, n, -.020, -.014, "glass")
    e2 = R.S2[4] + V((0, 0, .012)); e3 = R.r[0][6]
    window("screen", [mx(e2), e2, e3, mx(e3)], [.035, .045, .03, .045], (0, -1, 1))
    tb = V((.665, R.tpre[0].y, R.tpre[4].z + .006)); tt = V((R.r[-1][6].x - .005, R.r[-1][0].y, R.r[-1][6].z))
    window("rear", [mx(tb), tb, tt, mx(tt)], [.04, .035, .035, .035], (0, 1, 1))
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        rc = R.r[-1]; ra, rb = ring_at(R, YD[1] - .03), ring_at(R, YD[1] + .03)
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
    d = Part()
    for pil, pn in pillars: d.prism(pil, pn, -.035, .004, DARK)          # the middle pillar: a dark post across the one side opening, over the pane
    def plan(pts_half, inner_half, z0, z1, m=DARK):
        pts = [(-x, y) for x, y in pts_half[::-1] if x > 0] + list(pts_half) + list(inner_half) + [(-x, y) for x, y in inner_half[::-1] if x > 0]
        d.prism([(x, y, z0) for x, y in pts], (0, 0, 1), 0, z1 - z0, m)
    # bumpers: a deep dark bar round the corners to the arch, the painted apron set back under it
    plan([(.70, YN + .013), (.832, YN + .11), (.832, -1.60)], [], .44, .585)
    plan([(.70, YN + .025), (.825, YN + .12), (.825, -1.595)], [], .21, .45, PAINT)
    plan([(.70, YT), (.832, YT - .11), (.832, 1.60)], [(.74, 1.60), (.74, 2.10)], .44, .61)
    plan([(.70, YT - .02), (.825, YT - .12), (.825, 1.595)], [(.735, 1.595), (.735, 2.095)], .30, .45, PAINT)
    d.slab((0, YN + .013, .5225), (0, -1, 0), (1, 0, 0), .52, .10, .013, .012, "plate")
    for sg in (1, -1): d.slab((sg * .47, YN + .025, .375), (0, -1, 0), (1, 0, 0), .17, .075, .015, .02, DARK, "lamp")
    # the lamp band on the nose, from the bumper to the bonnet's edge: a plain panel between two lamps
    yn = R.ncap[0].y; z0, z1 = .592, .686
    d.slab((0, yn, .637), (0, -1, 0), (1, 0, 0), .62, .094, .004, .012, DARK)
    def lamp_block(sg, xs, ys, yface, z0, z1, mats):
        """Lamp and turn light as one block: its face on the nose or tail, the outer piece round the corner onto the side."""
        xs = [sg * x for x in xs]
        vs = [(x, y, z) for x, y0 in zip(xs, ys) for y, z in ((y0, z0), (yface, z0), (yface, z1), (y0, z1))]
        fs = [([0, 1, 2, 3], mats[0]), ([8, 9, 10, 11], mats[1])]
        for i, m in enumerate(mats): fs += [([4 * i + j, 4 * i + (j + 1) % 4, 4 * i + 4 + (j + 1) % 4, 4 * i + 4 + j], m) for j in range(4)]
        d.add(vs, fs, DARK)
    yt = R.tcap[0].y
    d.slab((0, yt, .7225), (0, 1, 0), (1, 0, 0), 1.47, .175, .005, .012, DARK)                            # the tail band between the lamps
    d.slab((0, yt, .7225), (0, 1, 0), (1, 0, 0), .52, .11, .016, .012, "plate")
    for sg in (1, -1):
        lamp_block(sg, (.31, .66, .752), (yn + .012, yn + .012, -1.94), yn - .014, z0, z1, ("lamp", "amber"))
        lamp_block(sg, (.31, .60, .762), (yt - .012, yt - .012, 2.08), yt + .016, .645, .80, ("red", "amber"))
    # the lip on the boot's edge, which the waist strip runs into
    d.prism_x([(2.060, 1.018), (2.190, 1.004), (2.205, 1.072), (2.075, 1.052)], -.752, .752, DARK)
    # the waist strip: the car's signature. From the nose corner along the wing's edge, under the windows, up to the boot lip
    def strip(sg):
        secs = []
        for y in (-1.975, YF, -.66, 1.19, 1.74, 2.10):
            r = ring_at(R, y); a, c = r[3], r[4]; u = (c - a).normalized(); n = V((u.z, 0, -u.x)); m = lerp(a, c, .5); h = .024
            q = [m - u * h - n * .014, m - u * h + n * .016, m + u * h + n * .016, m + u * h - n * .014]
            secs.append([V((sg * p.x, p.y, p.z)) for p in q])
        d.loft(secs, DARK)
    for sg in (1, -1): strip(sg)
    # wipers
    so, sn = wins["screen"]; a, c2 = so[0], so[1]
    if a.x > c2.x: a, c2 = c2, a
    u = (c2 - a).normalized(); v = sn.cross(u); v = v if v.z > 0 else -v; mid = (a + c2) / 2
    for off in (-.10, .42): d.slab(mid + u * (off - .12) + v * .035, sn, u, .42, .022, .016, .028, DARK)
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        nx = f(V((1, 0, .03)))
        for y in (.19, 1.04): d.slab(f(side_pt(R, y, .80)), nx, (0, 1, 0), .11, .04, .018, .012, DARK)       # door handles
        d.slab((sg * .805, -.585, .985), (0, 1, 0), (1, 0, 0), .15, .09, .03, .03, DARK, "c_9EADBD")          # mirror, its glass to the rear
        for y in (YF, YR):                                                                                     # arch lips, painted
            il = arch_line(y, -.004)[1:-1]; ol = arch_line(y, .05)[1:-1]; x0, x1 = .755, .839; vs = []; fs = []; k = len(il)      # the lip fades out above the feet
            for (iy, iz), (oy, oz) in zip(il, ol): vs += [(sg * x0, iy, iz), (sg * x1, iy, iz), (sg * x1, oy, oz)]
            for i in range(k - 1):
                for j in range(3): fs.append([3 * i + j, 3 * i + (j + 1) % 3, 3 * i + 3 + (j + 1) % 3, 3 * i + 3 + j])
            fs += [[0, 1, 2], [3 * k - 1, 3 * k - 2, 3 * k - 3]]; d.add(vs, fs, PAINT)
    for sg in (1, -1): d.prism_x([(YF + .345, .21), (YR - .345, .21), (YR - .345, .335), (YF + .345, .335)], *sorted((sg * .77, sg * .822)), PAINT)     # side skirts between the arches
    # (the exhaust pipe, hidden under the valance in every view, is given back for the rear door's line: 12 triangles)
    R.width = 2 * max(abs(q.x) for q in d.v if not (-.66 < q.y < -.50 and .93 < q.z < 1.04))
    return b, d, glass, R

def wheel(side):
    """A 12-sided tyre with a chamfered shoulder; the car's own disc: dished, six dark openings between six broad
    spokes, a plain centre cap. 118 triangles (the budget says 100; il Camoscio's wheels were accepted at 120)."""
    w, Rr, rf, rc = WW, RW, .185, .080; n = 12; vs = []; fs = []
    prof = [(-w, Rr), (w - .026, Rr), (w, Rr - .034), (w, rf), (w - .045, rc)]
    for i in range(n):
        a = 2 * math.pi * (i + .5) / n
        vs += [(side * x, r * math.cos(a), r * math.sin(a)) for x, r in prof]
    ci, co = len(vs), len(vs) + 1; vs += [(-side * w, 0, 0), (side * (w - .030), 0, 0)]
    for i in range(n):
        a, b = 5 * i, 5 * ((i + 1) % n)
        fs += [([a, b, b + 1, a + 1], "tyre"), ([a + 1, b + 1, b + 2, a + 2], "tyre"), ([a + 2, b + 2, b + 3, a + 3], "tyre"),
               ([a + 3, b + 3, b + 4, a + 4], DARK if i % 2 else HUB), ([a + 4, b + 4, co], HUB), ([b, a, ci], "tyre")]
    return Part().add(vs, fs, "tyre")

# ------------------------------------------------------------------ the cabin (all of it ASSUMED: the sheet shows no cabin figures)
DX = .36                                    # the driver sits here
DS = .09                                    # how far back of the first drawing the front seats stand (estimate): the driver clears the wheel
YD0 = -.63                                  # the dashboard's front, at the scuttle
DN = V((0, .13, .02)).normalized()          # the instrument face looks at the driver
DUP = V((0, -.02, .13)).normalized()        # up the face
DC = V((DX, YD0 + .22, .8875))              # its middle
DIALS = {"needle_speed": .082, "needle_revs": -.082}

def furniture():
    c = Part()
    sp = [(-.42, ZF - .02), (.10, ZF - .02), (.18, ZF + .20), (.30, ZF + .72), (.21, ZF + .74), (.08, ZF + .26), (-.42, ZF + .23)]
    sp = [(y + DS, z) for y, z in sp]
    for x in (DX, -DX):
        c.prism_x(sp, x - .24, x + .24, SEAT); c.prism_x([(.23 + DS, ZF + .72), (.31 + DS, ZF + .72), (.34 + DS, ZF + .92), (.26 + DS, ZF + .93)], x - .12, x + .12, SEAT)
    xb = .46
    c.prism_x([(.55, ZF - .02), (.99, ZF - .02), (1.08, ZF + .24), (1.19, ZF + .68), (1.10, ZF + .70), (.99, ZF + .28), (.55, ZF + .24)], -xb, xb, SEAT)
    c.box((-xb, 1.15, ZF + .64), (xb, 1.67, ZF + .66), HARD)                                             # the shelf under the rear window
    xd = .70
    c.prism_x([(YD0, .70), (YD0 + .20, .705), (YD0 + .24, .77), (YD0 + .16, .865), (YD0, .87)], -xd, xd, HARD)
    c.prism_x([(YD0 + .06, .85), (YD0 + .23, .82), (YD0 + .21, .955), (YD0 + .08, .965)], DX - .19, DX + .19, HARD)   # binnacle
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
    for k in range(13): ray(DIALS["needle_speed"], -135 + 270 / 12 * k, .036, .049, .003, "white")        # every 20 km/h of 240
    for k in range(9): ray(DIALS["needle_revs"], -135 + 33.75 * k, .036, .049, .003, "red" if k >= 7 else "white")   # every 1000 rpm of 8000
    c.box((-.10, -.45, ZF - .02), (.10, .55, ZF + .08), HARD)                                             # tunnel
    c.prism([(-.02, .22, ZF + .07), (.02, .22, ZF + .07), (.02, .25, ZF + .07), (-.02, .25, ZF + .07)], (0, -1, .45), 0, .24, HARD)   # handbrake
    for x, w in ((DX + .13, .06), (DX + .02, .07), (DX - .10, .05)):                                      # pedals, ahead of the shoes, hung from the footwell's top
        c.slab((x, -.822, .39), (0, 1, .3), (1, 0, 0), w, .08, .008, .012, SEAT)
        c.box((x - .01, -.822 - .016, .41), (x + .01, -.822 - .002, .60), HARD)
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
    return node("steering_wheel", part_mesh("steering_wheel", p), root, (x, y, z), V((DX, -.30, .835)))

def gear_lever(root):
    """Origin at its pivot on the tunnel; written standing in neutral along local Z."""
    p = Part(); p.box((-.010, -.010, 0), (.010, .010, .20), HARD); p.box((-.024, -.024, .19), (.024, .024, .24), FACE)
    t = math.radians(14); y = V((0, math.cos(t), -math.sin(t))); x = V((1, 0, 0)); z = x.cross(y)
    return node("gear_lever", part_mesh("gear_lever", p), root, (x, y, z), V((0, -.02, ZF + .07)))

def camera(root):
    cd = bpy.data.cameras.new("camera_forward"); cd.sensor_fit = "VERTICAL"; cd.angle_y = math.radians(75); cd.clip_start = .05
    o = bpy.data.objects.new("camera_forward", cd); root.users_collection[0].objects.link(o); o.parent = root
    t = math.radians(4.6); z = V((0, math.cos(t), math.sin(t))); x = V((-1, 0, 0)); y = z.cross(x)
    m = Matrix.Identity(4)
    for i, col in enumerate((x, y, z)):
        for j in range(3): m[j][i] = col[j]
    for j, v in enumerate((DX, .13, 1.10)): m[j][3] = v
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
    b, det, glass, R = body()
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
    print("OUT size: length %.3f (sheet 4.330; nose %.3f, tail %.3f)  width with mirrors %.3f, without %.3f (sheet 1.630)  height %.3f (sheet 1.400)" % (hi[1] - lo[1], lo[1], hi[1], hi[0] - lo[0], R.width, hi[2]))
    bm = bmesh.new(); bm.from_mesh(ob["body"].data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    print("OUT body: %d open edges, where the room's lining, which is the cabin's, joins the window frames" % sum(1 for e in bm.edges if len(e.link_faces) != 2))
    bm.free()
    print("OUT proud parts: %d triangles" % (tris_of(ob["body"]) + tris_lining - sh["tris"]))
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
              "wheel": ((-2.6, -2.3, .55), (-.7, -1.255, .30), 90, -150)}
        VIEWS.clear(); VIEWS.update(V2)
        for v in VIEWS: shoot(v, os.path.join(REN, "%s.png" % v), sun)
        sc.camera = ob["camera_forward"]; sc.render.resolution_x, sc.render.resolution_y = 960, 540; sc.render.filepath = os.path.join(REN, "eye.png")
        bpy.ops.render.render(write_still=True)
main()
