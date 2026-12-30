# La Codamozza: the small three-door hatchback with the cut-off black tail. One model for the parked and the
# driven car.
# Run:  blender -b --python-exit-code 1 --python models/cars/codamozza/build/001-build.py -- models/cars/codamozza/start.glb target/models/codamozza <render folder or ->
# after il Camoscio, the hatchback 4x4, whose finished file it reads.
#
# Figures and their basis (the dimension sheet decides where a photograph differs):
#   - factory dimension sheet: length 3.390, width 1.510, height 1.415, wheelbase 2.160, overhangs 0.642 front and
#     0.591 rear, tracks 1.290 / 1.280. The physics' tracks, 1.282 / 1.278, are from databases (her car.ron);
#   - the wheels stand where the physics has them at rest with the driver aboard (WHEELS, from assets/cars/codamozza/car.ron);
#     the arches are cut round y -1.035 / +1.125, z 0.275. The nose stands 0.642 ahead of the front arches' middle.
#   - stations of the outline were read off the sheets' side, front and rear views against a 10 cm grid (the
#     four-wheel-drive sister's sheet, larger, for the shape, taken 25 mm lower as the two sheets' heights
#     differ; the two-wheel-drive car's for the lengths), to about 2 cm: nose face, bonnet edge, scuttle, screen
#     top, roof, the tailgate's top, kink and foot, window sill and top, door shuts, pillar, half widths at the
#     crease, the sill and the roof edge. Where the views disagree the sheets' written figures decide: headlamp
#     centre 0.700 and tail lamp top 0.790 on the sister, 25 mm less here. ESTIMATES all, flagged here once;
#   - lamps, grille, bumpers, handles, mirrors and the black of the tail: from photographs, by eye.
#   - tyre 0.546 across and 0.135 wide: the first tyre set of the car's file.
# What the car is: a short sloping nose, a long raked screen, a long nearly flat roof and a flat tailgate leaning
# forward about 18 degrees, black with its glass whatever the body colour, low horizontal lamps under it with a
# blank plate between them, black bumpers and sills.
# The cabin (seats, steering wheel, lever from the sheets; dashboard, colours, dial scales and the eye ASSUMED):
# see its own header below. The camera is il Camoscio's (models/cars/camoscio), put at this car's eye.
# Helpers: models/shared/helpers.py; clean.py and check.py there, the clean-mesh steps and the last check;
# unseen.py, the faces no eye reaches.
import sys, os
HERE = os.path.dirname(os.path.abspath(__file__))
exec(open(os.path.join(HERE, "..", "..", "..", "shared", "helpers.py")).read())
def shared(name):                                # the steps all cars share: models/shared
    return open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", name)).read()
CLEAN = dict(crumb=3e-5, short=.008, keep=(DARK,), frame=RUBBER, middle=(PAINT,), line=True)      # larger crumbs folded the tail's edge; a shut line's walls (dark) would be pinched together
exec(shared("start.py"))
exec(shared("clean.py"))                                 # the clean-mesh steps replace the helpers' own finish
exec(shared("check.py"))
KNOWN = [        # faces left out though an eye outside can reach their backs; open until they are closed. (node, colour, middle in mm)
    ('body', 'dark', -742, -213, 230),
    ('body', 'dark', -733, -213, 190),
    ('body', 'dark', -724, 303, 190),
    ('body', 'dark', 724, 303, 190),
    ('body', 'dark', 733, -213, 190),
    ('body', 'dark', 742, -213, 230),
]
exec(open(os.path.join(HERE, "unseen.py")).read())       # the faces no eye reaches
from mathutils import Matrix

SISTER = os.path.join(HERE, "..", "..", "..", "..", "target", "models", "camoscio", "camoscio.glb")
ROOT = "codamozza"                 # the root's name, in the starting file too: the game's key for the kind
NAME = "codamozza"
T = .035                           # wall of the shell
G = .010                           # groove
YF, YR = -1.035, 1.125             # the arches' middles
ZW = .275
RW, WW = .2731, .135               # the tyre: radius and width of the first set in assets/cars/codamozza/car.ron
# The chassis' origin in this model, in the file's axes (X left, Y up, Z to the nose): the middle between the wheels, 15 mm over
# the model's ground, as the driver and a full tank settle the car about so much (estimate, as la Scatoletta's file has it).
ORIGIN = (0., .015, -.045)
# The wheels' centres there: where `m7_physics::Car` stands on its wheels at rest, (left, up, back) in the chassis' frame.
WHEELS = {"wheel_fl": (.64104, .25355, -1.07940), "wheel_fr": (-.64095, .25345, -1.07945),
          "wheel_rl": (.63898, .25873, 1.07957), "wheel_rr": (-.63901, .25868, 1.07954)}
X_IN = .50                         # inner wall of the wheel housings
HUB = "c_CCCCC7"                   # the pale wheel disc (the code model's colour): the accent
TAIL = "c_262629"                  # the tailgate's own black (the code model's), fixed in every body colour
YNOSE = YF - .642                  # the car's front end: -1.677
YTAIL = YNOSE + 3.392              # its rear end: +1.715
YN, YT = YNOSE + .055, YNOSE + 3.345  # the shell's nose and tail; the bumpers stand proud of them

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
# half ring: 0 bottom centre, 1 sill inner, 2 sill, 3 crease (the widest line), 4 window sill, 5 roof edge low,
# 6 roof edge, 7 roof mid, 8 top centre
def deck(y, W, zb, zs, zc, b=.03, rc=0):          # rc: the corner to the panel behind this ring, drawn as one strip
    wa = V((W - b, y - rc, zs))
    return [V((0, y, zb)), V((W - .06, y, zb)), V((W - .02, y, zb + .07)), V((W, y, zc)), wa, wa.copy(), V((W - b - rc, y, zs)), V((.35, y, zs)), V((0, y, zs))]
def roof(y, W, zb, zs, zr, cr, xr, zc, c=.04):
    wa = V((W - .055, y, zs)); edge = V((xr, y, zr))
    return [V((0, y, zb)), V((W - .06, y, zb)), V((W - .02, y, zb + .07)), V((W, y, zc)), wa, edge + (wa - edge).normalized() * (.8 * c), V((xr - c, y, zr)), V((xr * .5, y, zr + .75 * cr)), V((0, y, zr + cr))]

Y_SCUT, Y_HEAD, Y_PEAK, Y_REAR, Y_FOOT = YNOSE + 1.030, YNOSE + 1.590, YNOSE + 2.100, YNOSE + 3.146, YNOSE + 3.305
Z_SILL = .920                                                           # the window sill
def rings():
    R = NS()
    R.ncap = deck(YN, .700, .2886, .750, .680, b=.02)                      # the nose face above the bumper
    R.npre = deck(YNOSE + .150, .715, .28, .775, .700)                   # the bonnet's leading edge
    R.S2 = deck(Y_SCUT, .755, .20, .965, .750, b=.055)                   # scuttle
    R.r = [roof(Y_HEAD, .755, .20, Z_SILL, 1.330, .012, .535, .750),     # the screen's top
           roof(Y_PEAK, .755, .20, Z_SILL, 1.400, .015, .545, .750),     # the roof's highest point: 1.415
           roof(Y_REAR, .755, .22, Z_SILL, 1.375, .010, .545, .750)]     # the roof's rear edge, the tailgate's top
    R.tpre = deck(Y_FOOT, .750, .2839, .900, .760, b=.048)                 # the tailgate's kink; the side stays in the body side's plane
    R.tcap = deck(YT, .750, .30, .765, .760, b=.002)                     # the upright panel with the lamps; squared edges, flush with the sides (clean lines, no rounding)
    for q in R.r: q[2].x = .755 - .02 * (.75 - q[2].z) / .48              # the side under the crease is one plane from the scuttle to the tail
    R.all = [R.ncap, R.npre, R.S2] + R.r + [R.tpre, R.tcap]
    R.mid = [R.npre, R.S2] + R.r + [R.tpre]
    return R

def ring_at(R, y):
    m = R.mid; y = min(max(y, m[0][0].y), m[-1][0].y)
    for a, b in zip(m, m[1:]):
        if a[0].y <= y <= b[0].y:
            t = (y - a[0].y) / (b[0].y - a[0].y); return [lerp(p, q, t) for p, q in zip(a, b)]
    raise ValueError(y)
def side_pt(R, y, z):                       # on the body side: sill to crease, crease to window sill
    r = ring_at(R, y); a, b = (r[2], r[3]) if z <= r[3].z else (r[3], r[4])
    t = (z - a.z) / (b.z - a.z); q = lerp(a, b, t); return V((q.x, y, z))
def out_n(pts, hint):
    n = newell([V(p) for p in pts]); return n if n.dot(V(hint)) > 0 else -n

# The arch: half an eight-sided round, 2.5 cm clear of the tyre.
RA = .300
def arch_cut(y):
    l = [(y + RA * math.cos(math.pi * i / 8), ZW + RA * math.sin(math.pi * i / 8)) for i in range(9)]
    return [(l[0][0], -.2)] + l + [(l[-1][0], -.2)]

# The tailgate's plane, and the plane 5.5 cm ahead of it where the black begins on the sides.
TAIL_N = V((0, .475, Y_FOOT - Y_REAR)).normalized()
TAIL_EDGE = V((0, Y_REAR - .055, 1.375))

def body():
    R = rings()
    b = to_obj("body_new", Part().loft([full(r) for r in R.all], PAINT), True)
    a = Part()
    for y in (YF, YR): a.prism_x(arch_cut(y), X_IN, .95, DARK); a.prism_x(arch_cut(y), -.95, -X_IN, DARK)
    boolean(b, a)
    # the black tail: the tailgate, the panel under it and their 5.5 cm return on the sides and the roof, cut off the paint on
    # a plane parallel to the tailgate
    me = b.data; me.materials.append(mat(TAIL)); ti = len(me.materials) - 1
    bm = bmesh.new(); bm.from_mesh(me)
    bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=TAIL_EDGE, plane_no=TAIL_N)
    for f in bm.faces:
        c = f.calc_center_median()
        if ((c - TAIL_EDGE).dot(TAIL_N) > 1e-4 or c.y > Y_FOOT + 1e-4) and c.z > .36 and f.normal.z > -.5: f.material_index = ti      # the roof's last strip too: the door is black on top
    bmesh.ops.triangulate(bm, faces=bm.faces); bm.to_mesh(me); bm.free()
    # the room inside: the hull's rings moved inward
    zf = .24; cr = []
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
    cr.append(inner(R.r[-1], -.050))
    cr.append(inner(R.tpre, -.070, flat=R.tpre[4].z - T))
    cav = to_obj("cavity", Part().loft([full(r) for r in cr], LINING), True)
    g = Part()
    hb = lambda y: [(y + .37, -.2), (y + .37, .65), (y - .37, .65), (y - .37, -.2)]      # the housings inside are boxes
    for y in (YF, YR): g.prism_x(hb(y), X_IN - .035, .95, LINING); g.prism_x(hb(y), -.95, -X_IN + .035, LINING)
    boolean(cav, g)
    cp = Part().add([v.co for v in cav.data.vertices], [list(q.vertices) for q in cav.data.polygons], LINING); bpy.data.objects.remove(cav)
    boolean(b, cp)

    # shut lines: one long door each side
    def groove(path, n, ext=None):
        path = [V(q) for q in path]; n = V(n).normalized(); e = G / 2 if ext is None else ext; m = len(path); L = []
        for i in range(m):
            dp = (path[i] - path[i - 1]).normalized() if i > 0 else None
            dn = (path[i + 1] - path[i]).normalized() if i < m - 1 else None
            if dp is None: q = path[i] - dn * -.012; v = n.cross(dn)
            elif dn is None: q = path[i] + dp * e; v = n.cross(dp)
            else:
                vp, vn = n.cross(dp), n.cross(dn); q = path[i]; v = (vp + vn) / (1 + vp.dot(vn))
            w = G / 2 * (.016 + .03) / .016; L.append([q + v * w + n * .03, q - v * w + n * .03, q - n * .016])      # a V: 1 cm wide at the skin, 1.6 cm deep
        boolean(b, Part().loft(L, DARK))
    yd0, yd1 = YNOSE + 1.120, YNOSE + 2.190
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        for y in (yd0, yd1):
            r = ring_at(R, y); groove([f(r[4]), f(r[3]), f(side_pt(R, y, .30))], (sg, 0, 0), ext=0)

    # windows
    wins = {}; panes = []; glass_pillars = []
    def window(name, pts, margins, hint):
        pts = [V(q) for q in pts]; n = out_n(pts, hint); c = sum(pts, V()) / len(pts); pts = [q - n * (q - c).dot(n) for q in pts]   # flat
        o, n = inset(pts, margins, hint); wins[name] = (o, n)
        boolean(b, Part().prism(o, n, -.13, .06, RUBBER))
        panes.append(([q - n * GLASS_IN for q in o], "glass", n))       # one sheet, facing out, its corners the frame's own
    e2, e3 = R.S2[4], R.r[0][6]
    window("screen", [mx(e2), e2, e3, mx(e3)], [.03, .045, .03, .045], (0, -1, 1))
    tb = V((.640, Y_FOOT, R.tpre[4].z)); tt = V((.490, Y_REAR, R.r[-1][6].z))
    window("rear", [mx(tb), tb, tt, mx(tt)], [.035, .065, .070, .065], (0, 1, 1))
    yp0, yp1 = YNOSE + 2.200, YNOSE + 2.270                              # the pillar behind the door
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        ra, rb = ring_at(R, yp0), ring_at(R, yp1)
        c4 = ring_at(R, YNOSE + 3.100)[4]; c5 = ring_at(R, YNOSE + 3.030)[5]   # the rear side window's rear edge leans as the tailgate
        window("door%+d" % sg, [f(R.S2[4]), f(ra[4]), f(ra[5]), f(R.r[0][5])], [.02, 0, .022, .055], (sg, 0, 0))
        window("quarter%+d" % sg, [f(rb[4]), f(c4), f(c5), f(rb[5])], [.022, 0, .022, 0], (sg, 0, 0))
        pil = [f(ra[4]), f(rb[4]), f(rb[5]), f(ra[5])]; pn = out_n(pil, (sg, 0, 0)); pil, _ = inset(pil, [.02, 0, .022, 0], (sg, 0, 0))
        glass_pillars.append((pil, pn))
    # sills and underside are trim
    me = b.data; names = [m.name for m in me.materials]; di, pi = names.index(DARK), names.index(PAINT)
    for q in me.polygons:
        if q.material_index == pi and ((q.normal.z < -.9 and q.center.z < .45) or q.center.z < .26 or (q.center.z < .40 and not YF - RA < q.center.y < YR + RA)): q.material_index = di   # and the corners behind the aprons

    # ---------------------------------------------- what stands proud
    d = Part(); d.backs = False               # what is sunk in the body has no back face
    one = Part(); one.backs = False           # on one side on purpose: the exhaust
    for pil, pn in glass_pillars: d.prism(pil, pn, -.001, .004, DARK, back=False)          # the pillar behind the door, dark
    def plan(pts_half, inner_half, z0, z1, m=DARK):
        pts = [(-x, y) for x, y in pts_half[::-1] if x > 0] + list(pts_half) + list(inner_half) + [(-x, y) for x, y in inner_half[::-1] if x > 0]
        d.prism([(x, y, z0) for x, y in pts], (0, 0, 1), 0, z1 - z0, m)
    yf = YNOSE + .004                                                     # bumpers: a bar above a set-back apron
    plan([(.66, yf), (.722, yf + .050), (.748, YF - RA - .005)], [(.670, YF - RA - .005), (.670, YN + .025)], .44, .59)
    plan([(.68, yf + .030), (.722, yf + .070), (.745, YF - RA - .030)], [], .22, .44, "paint")   # the front apron is body colour under the black bar (photographs)
    yr = YTAIL
    plan([(.70, yr), (.755, yr - .040), (.755, YR + RA + .005)], [(.690, YR + RA + .005), (.690, YT - .030)], .40, .60)
    plan([(.70, yr - .020), (.753, yr - .055), (.753, YR + RA + .005)], [(.690, YR + RA + .005), (.690, YT - .030)], .24, .40, "paint")   # the rear apron is body colour under the black bar (photograph)
    d.slab((0, yf + .030, .31), (0, -1, 0), (1, 0, 0), .40, .09, .008, .012, "plate")
    d.slab((0, YT, .690), (0, 1, 0), (1, 0, 0), .50, .11, .004, .012, "plate")
    # the face (photographs): the grille in a bright frame, black inside with five upright bright bars
    # and a small plain plaque; wide lamps as tall as the grille and tight against it, their outer edge leaning out
    # a little; a slim turn light round each corner. All nearly flush.
    yn = YN; z0, z1 = .596, .738
    zm = (z0 + z1) / 2
    d.slab((0, yn, zm), (0, -1, 0), (1, 0, 0), .66, z1 - z0, .008, .012, "chrome")
    hx, hz = .315, (z1 - z0 - .024) / 2; d.prism([(-hx, yn, zm - hz), (hx, yn, zm - hz), (hx, yn, zm + hz), (-hx, yn, zm + hz)], (0, -1, 0), 0, .010, "c_0C0C0E", back=False, skip=(0, 1, 2, 3))      # 2 mm before the frame: its rim is left out
    for x in (-.21, -.105, 0, .105, .21): d.prism([(x - .010, yn - .008, z0 + .012), (x, yn - .018, z0 + .012), (x + .010, yn - .008, z0 + .012)], (0, 0, 1), 0, z1 - z0 - .024, "chrome")
    d.slab((0, yn, zm), (0, -1, 0), (1, 0, 0), .05, .040, .022, .012, "white")
    for sg in (1, -1):
        o = [(sg * .340, yn, z0), (sg * .582, yn, z0), (sg * .590, yn, z1), (sg * .340, yn, z1)]
        d.prism(o if sg > 0 else o[::-1], (0, -1, 0), -.012, .006, "lamp", back=False, skip=(1,))      # its outer side is against the turn light
        o = [(sg * .582, yn, z0), (sg * .699, yn, z0), (sg * .708, yn, .680), (sg * .693, yn, z1), (sg * .590, yn, z1)]   # follows the body's side: widest at the crease
        d.prism(o if sg > 0 else o[::-1], (0, -1, 0), -.055, .006, "amber", skip=(4,))      # its inner side is against the lamp, flush with it
    # wipers: flat blades 1.2 cm over the glass, one face each way (STYLE.md: a wiper may be flat)
    blades = []
    def blade(c, n, u, v, l):
        q = [c + u * (i * l / 2) + v * (j * .011) - n * .002 for i, j in ((-1, -1), (1, -1), (1, 1), (-1, 1))]; blades.extend([(q, DARK, n), (q, DARK, -n)])
    so, sn = wins["screen"]; a, c2 = so[0], so[1]
    if a.x > c2.x: a, c2 = c2, a
    u = (c2 - a).normalized(); v = sn.cross(u); v = v if v.z > 0 else -v; mid = (a + c2) / 2
    for off in (-.05, .40): blade(mid + u * (off - .12) + v * .035, sn, u, v, .36)
    ro, rn = wins["rear"]; a, c2 = sorted(ro, key=lambda q: q.z)[:2]; u = (c2 - a).normalized(); v = rn.cross(u); v = v if v.z > 0 else -v
    blade((a + c2) / 2 + u * .10 + v * .035, rn, u, v, .30)
    # tail lamps, low and wide in the black panel, from the corner inwards: the turn light (4.5 cm round the
    # corner), red, a white segment, red
    for sg in (1, -1):
        for x0, x1, y0, pr, dz, m in ((.300, .440, YT - .014, .004, 0, "red"), (.440, .490, YT - .012, .003, .005, "white"), (.490, .630, YT - .014, .004, 0, "red"), (.630, .753, YT - .045, .003, .005, "amber")):
            xa, xb = sorted((sg * x0, sg * x1)); d.prism([(xa, y0, .615 + dz), (xb, y0, .615 + dz), (xb, YT + pr, .615 + dz), (xa, YT + pr, .615 + dz)], (0, 0, 1), 0, .150 - 2 * dz, m, back=m == "amber", skip=(0, 1, 3) if m == "white" else (0, 3 if sg > 0 else 1) if m == "amber" else (0,))   # they meet edge to edge; a side against a taller neighbour is left out; so are the undersides 1.5 cm over the bumper bar; all nearly flush with the panel and the side (the owner: the design is flush)
    # sides: the black sill between the arches, a door handle
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        y0, y1 = YF + RA + .005, YR - RA - .005
        d.slab(f(side_pt(R, (y0 + y1) / 2, .25)), (sg, 0, 0), (0, 1, 0), y1 - y0, .12, .008, .020, DARK)
        d.slab(f(side_pt(R, yd1 - .070, .860)), f(V((1, 0, .13))), (0, 1, 0), .12, .05, .012, .012, DARK)
    one.disc((-.40, YTAIL - .075, .300), (0, 1, 0), (0, 0, 1), .025, 5, .060, 0, "chrome")                          # exhaust
    R.width = 2 * max(abs(q.x) for q in d.v)
    R.wins = wins; R.panes = panes; R.one = one; R.blades = blades
    return b, d, R

def extras():
    """A red line on the front bumper, fog lamps in the apron, and the door mirrors, each a node of its own."""
    yf = YNOSE + .004; out = {}
    p = Part(); p.backs = False; p.slab((0, yf, .565), (0, -1, 0), (1, 0, 0), 1.22, .020, .004, .010, "red"); out["trim_pinstripe"] = p
    p = Part(); p.backs = False
    for sg in (1, -1):
        p.slab((sg * .47, yf + .030, .31), (0, -1, 0), (1, 0, 0), .14, .08, .008, .012, DARK)
        p.slab((sg * .47, yf + .030, .31), (0, -1, 0), (1, 0, 0), .11, .055, .014, .012, "lamp")
    out["trim_fogs"] = p
    for sg, n in ((1, "mirror_l"), (-1, "mirror_r")):                    # at the foot of the screen pillar, its glass to the rear
        p = Part(); p.slab((sg * .790, YNOSE + 1.310, .985), (0, 1, 0), (1, 0, 0), .14, .09, .03, .03, DARK, "c_9EADBD"); out[n] = p
    return out

# ------------------------------------------------------------------ wheels
def wheel(side):
    """A road wheel: 12 sides, chamfered shoulder, a dished pale disc, of the tyre's size (RW, WW), centred on the
    node's origin, the axle along X, the outer face at +side."""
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

# ------------------------------------------------------------------ the cabin
# Basis: the dimension sheets' side and plan views, read to about 2 cm: the floor 0.25 above the ground; the front
# seat's cushion from 0.28 ahead of the car's middle to 0.18 behind it, its top 0.53 high at the front and 0.49 at
# the back, the backrest leaning 25 degrees to 0.98, the headrest to 1.15; the steering wheel 0.365 across, its
# middle 0.25 ahead of the car's middle, 0.86 high and 0.33 left of the centre line, leaning 31 degrees; the gear
# lever's knob 0.20 ahead and 0.63 high; the rear bench's cushion from 0.51 to 1.00 behind the middle, its backrest
# to 0.98 high over the rear axle. The sheets' written cabin figures (cushion 0.470, room 1.290 across) agree.
# From photographs of the cabin, by eye: the dashboard (a dark upper part across the car with the
# instruments, the switches and the vents let into its face, a band of cloth panels under it), the steering wheel's
# four spokes and square pad, the cloth of the door panels, the dark carpet; lining and seats are one colour.
# Set for the driver, estimates: the front seats stand SEAT_BACK behind the sheets' place, as if slid back on their runners;
# the steering wheel's middle is 2 cm behind the sheets' and 5 cm above, leaning 22 degrees, so that the knees pass under
# it; the pedals are plates against the front wall.
# ASSUMED: the heights of the dashboard's bands, the dials' scales (180 km/h, 7,000 rev/min), the pedals' places,
# the eye (a head's depth ahead of the headrest).
CLOTH = "c_A09B93"; HARD = "c_141416"; DASH = "c_232325"; INSET = "c_0C0C0E"; CARPET = "c_29292B"
ZFLOOR = .25
SEAT_BACK = .11
SW_C = V((.33, -.231, .908))                              # the steering wheel's middle
SW_LEAN = math.radians(22)
SW_N = V((0, math.cos(SW_LEAN), math.sin(SW_LEAN)))       # its axis, towards the driver
SW_UP = V((0, -math.sin(SW_LEAN), math.cos(SW_LEAN)))
EYE = V((.33, .22, 1.19))
HIP = (.33, .07 + SEAT_BACK, .58)                         # the hip point: 9 cm above the cushion, 11 cm ahead of the backrest
RAKE = math.radians(25)                                   # the backrest's lean
FACE_UP = V((0, -.011, .15)).normalized(); FACE_N = V((0, .15, .011)).normalized()      # the dashboard's face, leaning back a little
BIN_C = V((.33, -.3716, .89))                            # the instruments' middle on it
DIALS = {"needle_speed": .105, "needle_revs": -.105}      # the dials' middles on the face, to the driver's left and right
LEVER_FOOT = V((0, -.14, .30))

def needle(root, name):
    """A dial's needle as its own node: origin on the dial's axis at the face, the axis (the node's -Y here, the
    file's Z) towards the driver, the needle written straight up the dial (the node's Z)."""
    n, up = FACE_N, FACE_UP
    at = BIN_C + V((DIALS[name], 0, 0)) + n * .004
    me = bpy.data.meshes.new(name); me.materials.append(mat("amber")); bm = bmesh.new()
    out = [(-.004, -.010), (.004, -.010), (.0015, .040), (-.0015, .040)]
    a = [bm.verts.new((x, -.003, z)) for x, z in out]; b = [bm.verts.new((x, -.006, z)) for x, z in out]
    bm.faces.new(a); bm.faces.new(b[::-1])
    for i in range(4): bm.faces.new([a[i], b[i], b[(i + 1) % 4], a[(i + 1) % 4]])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces); bmesh.ops.triangulate(bm, faces=bm.faces); bm.to_mesh(me); bm.free()
    o = bpy.data.objects.new(name, me); root.users_collection[0].objects.link(o)
    o.parent = root; o.rotation_mode = "QUATERNION"
    m = Matrix.Identity(4); x = (-n).cross(up)
    for i, col in enumerate((x, -n, up)):
        for j in range(3): m[j][i] = col[j]
    for j in range(3): m[j][3] = at[j]
    o.matrix_world = m
    return o

def gear_lever(root):
    """The gear lever as its own node: origin at its foot on the tunnel (the pivot), written standing in neutral
    (leaning a little towards the dashboard)."""
    p = Part(); h = .30; s = .012
    p.prism([(-s, -s, 0), (s, -s, 0), (s, s, 0), (-s, s, 0)], (0, -.18, 1), 0, h, HARD)
    t = V((0, -.18 * h / 1.016, h)); k = .05
    p.box((t.x - k / 2, t.y - k / 2, t.z - .01), (t.x + k / 2, t.y + k / 2, t.z + k), "c_060608")
    o = to_obj("gear_lever", p); me = finish(o); old = o.data; o.data = me; bpy.data.meshes.remove(old); me.name = "gear_lever"
    o.parent = root; o.rotation_mode = "QUATERNION"; o.location = LEVER_FOOT
    return o

def steering_wheel(root):
    """The steering wheel as its own node: origin at the rim's middle, the rim in the node's XZ, the column along
    the node's +Y, away from the driver. Four spokes (two level, two down and out) and a square pad set back from
    the rim."""
    p = Part(); Rr = .170; t = .0125; n = 12; k = 6; vs = []; fs = []; W = "c_2A2A2C"
    for i in range(n):
        a = 2 * math.pi * i / n; e = V((math.cos(a), 0, math.sin(a)))
        for j in range(k):
            b = 2 * math.pi * j / k; vs.append(e * (Rr + t * math.cos(b)) + V((0, t * math.sin(b), 0)))
    for i in range(n):
        for j in range(k): fs.append([i * k + j, i * k + (j + 1) % k, ((i + 1) % n) * k + (j + 1) % k, ((i + 1) % n) * k + j])
    p.add(vs, fs, W)
    p.box((-.058, .012, -.052), (.058, .050, .034), W)                                      # the pad
    for sx in (1, -1):                                                                      # the spokes, 1 cm into the pad and the rim
        x0 = sx * .048; o = [(x0, .018, -.012), (x0, .040, -.012), (x0, .040, .020), (x0, .018, .020)]
        p.prism(o if sx > 0 else o[::-1], (sx, -.10, 0), 0, .120, W)
        x0 = sx * .035; o = [(x0 - .016, .018, -.040), (x0 + .016, .018, -.040), (x0 + .016, .040, -.040), (x0 - .016, .040, -.040)]
        p.prism(o if sx > 0 else o[::-1], (sx * .047, -.012, -.102), 0, .112, W)
    p.box((-.030, .040, -.030), (.030, .100, .030), HARD)                                   # the column's end
    o = to_obj("steering_wheel", p); me = finish(o); old = o.data; o.data = me; bpy.data.meshes.remove(old); me.name = "steering_wheel"
    o.parent = root; o.rotation_mode = "QUATERNION"
    m = Matrix.Identity(4)
    for i, col in enumerate((V((-1, 0, 0)), -SW_N, SW_UP)):
        for j in range(3): m[j][i] = col[j]
    for j in range(3): m[j][3] = SW_C[j]
    o.matrix_world = m
    return o

def furniture(R):
    c = Part(); zf = ZFLOOR
    # the front seats and their headrests
    sp = [(-.28, zf - .02), (.24, zf - .02), (.30, .46), (.48, .95), (.39, .98), (.185, .50), (-.28, .535)]
    hr = [(.40, .965), (.47, .945), (.525, 1.125), (.455, 1.145)]
    sp, hr = ([(y + SEAT_BACK, z) for y, z in q] for q in (sp, hr))
    for x in (.33, -.33): c.prism_x(sp, x - .23, x + .23, CLOTH); c.prism_x(hr, x - .12, x + .12, CLOTH)
    # the rear bench between the wheel housings, its backrest over them, the shelf behind
    c.prism_x([(.51, zf - .02), (1.10, zf - .02), (1.155, .63), (1.045, .63), (1.00, .52), (.51, .56)], -.475, .475, CLOTH)
    c.prism_x([(1.045, .62), (1.155, .62), (1.29, .96), (1.21, .985)], -.62, .62, CLOTH)
    c.box((-.685, 1.25, .925), (.685, 1.552, .945), HARD)
    # the dashboard: a dark upper part across the car, a band of cloth panels under it
    c.prism_x([(-.62, .80), (-.62, .95), (-.376, .95), (-.365, .80)], -.69, .69, DASH)
    c.prism_x([(-.60, .67), (-.60, .81), (-.36, .81), (-.365, .68)], -.69, .69, CLOTH)
    # let into its face: the instruments (speedometer, a column of warning lamps, rev counter; the needles are the
    # nodes needle_speed and needle_revs), a vent at each end, the switches and the big vent in the middle
    n, up = FACE_N, FACE_UP; C = BIN_C
    P = lambda sx, t, h=0.0: C + V((sx, 0, 0)) + up * t + n * h          # sx to the driver's left, t up the face, h towards the driver
    def mark(pts, m):                                                   # a flat mark on a dial, facing the driver
        pts = [V(q) for q in pts]
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(n) < 0: pts = pts[::-1]
        c.add(pts, [list(range(len(pts)))], m)
    def ray(cx, ct, h, deg, r0, r1, hw, m):                             # a radial mark; deg clockwise from straight up, as the driver sees it
        a = math.radians(deg); dd = V((-math.sin(a), math.cos(a))); p = V((dd.y, -dd.x))
        mark([P(cx + dd.x * rr + p.x * w, ct + dd.y * rr + p.y * w, h) for rr, w in ((r0, -hw), (r0, hw), (r1, hw), (r1, -hw))], m)
    c.slab(C, n, (1, 0, 0), .34, .11, .004, .012, "c_060608")
    for sx, w, h in ((.27, .11, .06), (-.26, .11, .105), (-.40, .12, .10), (-.91, .12, .06)): c.slab(P(sx, (.105 - h) / 2), n, (1, 0, 0), w, h, .012, .010, INSET)
    sq = lambda sx, t, h, m, r=.006: mark([P(sx - r, t - r, h), P(sx + r, t - r, h), P(sx + r, t + r, h), P(sx - r, t + r, h)], m)
    for t, m in ((.03, "c_3FA34D"), (0, "amber"), (-.03, "red")): sq(0, t, .0055, m)
    sq(-.225, .035, .0135, "red", .008)                                 # the hazard switch
    for name, steps in (("needle_speed", 9), ("needle_revs", 7)):       # a mark every 20 km/h of 180, every 1,000 of 7,000 rev/min, over 270 degrees
        for k in range(steps + 1): ray(DIALS[name], 0, .0055, -135 + 270 / steps * k, .032, .046, .0035, "red" if name == "needle_revs" and k == steps else "white")
    c.prism([SW_C + V((sx * .035, 0, 0)) + SW_UP * su * .035 for sx, su in ((-1, -1), (1, -1), (1, 1), (-1, 1))], -SW_N, .03, .25, HARD)   # column
    c.prism([SW_C + V((.03, 0, 0)) + SW_UP * su - SW_N * sn for su, sn in ((-.012, .055), (.012, .055), (.012, .08), (-.012, .08))], (1, 0, 0), 0, .15, HARD)   # the stalk, to the driver's left
    # tunnel, handbrake, pedals, carpet
    c.box((-.09, -.56, zf - .02), (.09, .45, .31), HARD)
    c.prism([(-.02, .12, .30), (.02, .12, .30), (.02, .15, .30), (-.02, .15, .30)], (0, -1, .45), 0, .24, HARD)
    for x, z, w in ((.45, .40, .06), (.34, .40, .07), (.23, .37, .05)): c.box((x - w / 2, -.605, z - .04), (x + w / 2, -.58, z + .04), "c_333336")
    c.box((-.70, -.59, zf - .03), (.70, .815, zf + .005), CARPET)
    # the doors' and the rear sides' cloth panels (the rear ones above the wheel housings), the mirror on the header
    for sx in (1, -1):
        x0, x1 = sorted((sx * .655, sx * .70))
        c.box((x0, -.60, .30), (x1, .53, .885), CLOTH); c.box((x0, .52, .63), (x1, 1.565, .885), CLOTH)
    c.box((-.10, -.105, 1.240), (.10, -.085, 1.30), HARD)
    return c

def main():
    open_start(SRC); ob = bpy.data.objects; root = ob[ROOT]; col = root.users_collection[0]
    def node(name, me=None):
        n = bpy.data.objects.new(name, me); col.objects.link(n); n.parent = root; n.rotation_mode = "QUATERNION"; return n
    b, det, R = body()
    tmp = bpy.data.objects.new("t", b.data.copy()); bpy.context.scene.collection.objects.link(tmp); shell = tmp.data = finish(tmp, mirror=True); shell.use_fake_user = True; sh = checks(tmp); bpy.data.objects.remove(tmp)
    print("OUT shell alone: %d triangles, open edges %d, points without a mirror twin %d" % (sh["tris"], sh["open_edges"], sh["unmirrored_verts"]))
    # The room (the lining) is the cabin's: the body is the shell, as a parked car is drawn (STYLE.md, rule 6).
    FRAMES = list(R.wins.values()); ROOM = {LINING}
    room = bpy.data.objects.new("room", b.data.copy()); bpy.context.scene.collection.objects.link(room); room.data = finish(room, mirror=True, only=ROOM, frames=FRAMES)
    nb = finish(b, det, mirror=True, drop=ROOM, frames=FRAMES, lone=R.one, inside=shell, flats=R.blades); bpy.data.objects.remove(b)
    old = ob["body"].data; ob["body"].data = nb; bpy.data.meshes.remove(old); nb.name = "body"
    parts = [("glass", None), ("cabin", furniture(R))] + list(extras().items())
    for name, part in parts:
        o = to_obj("n", part or Part())
        if name != "glass": print("OUT   %s: triangles inside the shell, left out: %d" % (name, drop_sunk(o.data, shell)))
        if name == "cabin":                                              # the flat marks on the dials face the driver
            bm = bmesh.new(); bm.from_mesh(o.data)
            bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if all(e.is_boundary for e in f.edges) and f.normal.dot(FACE_N) < 0])
            bm.to_mesh(o.data); bm.free()
        new = finish(o, flats=R.panes if name == "glass" else None); bpy.data.objects.remove(o); new.name = name
        if name in ob: old = ob[name].data; ob[name].data = new; bpy.data.meshes.remove(old)
        else: node(name, new)
    cb = ob["cabin"]; room.data.transform(cb.matrix_world.inverted() @ room.matrix_world); room.matrix_world = cb.matrix_world
    print("OUT room, now in the cabin:", tris_of(room))
    with bpy.context.temp_override(active_object=cb, selected_editable_objects=[cb, room], selected_objects=[cb, room]): bpy.ops.object.join()
    me = cb.data; used = set(q.material_index for q in me.polygons)
    for i in reversed(range(len(me.materials))):
        if i not in used: me.materials.pop(index=i)
    shell.use_fake_user = False
    for side, names in ((1, ("wheel_fl", "wheel_rl")), (-1, ("wheel_fr", "wheel_rr"))):
        w = to_obj("w", wheel(side)); wm = finish(w, angle=40); bpy.data.objects.remove(w); wm.name = "wheel_l" if side > 0 else "wheel_r"
        for n in names:
            x, up, back = WHEELS[n]; ob[n].data = wm; ob[n].location = (x, back - ORIGIN[2], up + ORIGIN[1])
    root["m7_chassis_origin"] = list(ORIGIN)
    needle(root, "needle_speed"); needle(root, "needle_revs"); gear_lever(root)
    steering_wheel(root); bpy.context.view_layer.update()
    drop_unseen(ob, (EYE, mx(EYE)), (0, .80, 1.08))
    # the driver's eye: the sister's camera (75 degrees upright), put at this car's eye
    for o in parts_of(SISTER, ["camera_forward"]):
        col.objects.link(o); stray = o.parent; o.parent = root
        o.matrix_parent_inverse = Matrix.Identity(4); o.location = EYE
        if stray and stray.name != ROOT and not stray.children: bpy.data.objects.remove(stray)
    # the view over the right shoulder: the same eye, turned 150 degrees to the car's right (ASSUMED: the game's own
    # comes from code and moves the head; this one is for work in Blender)
    cf = ob["camera_forward"]; cb = bpy.data.objects.new("camera_back", cf.data.copy()); col.objects.link(cb); cb.parent = root
    cb.rotation_mode = "QUATERNION"; mb = cf.matrix_basis; cb.matrix_basis = Matrix.Translation(mb.translation) @ Matrix.Rotation(math.radians(-150), 4, "Z") @ mb.to_3x3().to_4x4()
    # the seats' markers: empties at the hip points, leaned as the backrest (left-hand drive)
    for name, sx in (("seat_driver", 1), ("seat_passenger", -1)):
        e = node(name); e.empty_display_size = .15; e.rotation_mode = "XYZ"; e.location = (sx * HIP[0], HIP[1], HIP[2]); e.rotation_euler = (-RAKE, 0, 0)
    bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)
    # Blender's solid view shows a material's viewport colour, not its base colour: make them the same
    for m in bpy.data.materials:
        if m.use_nodes and "Principled BSDF" in m.node_tree.nodes: m.diffuse_color = m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value[:]
    # one roughness a node
    for o in ob:
        if o.type != "MESH": continue
        r = .12 if o.name == "glass" else .55 if o.name.startswith("wheel_") else .5
        for sl in o.material_slots: sl.material.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = r
    # ---------------------------------------------- report
    def span(names):
        lo = [1e9] * 3; hi = [-1e9] * 3
        for n in names:
            o = ob[n]
            for v in o.data.vertices:
                w = o.matrix_world @ v.co
                for i in range(3): lo[i] = min(lo[i], w[i]); hi[i] = max(hi[i], w[i])
        return lo, hi
    six = ("body", "glass", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr")
    lo, hi = span(six + ("trim_pinstripe",))
    print("OUT size: length %.3f (sheet 3.390; nose %.3f, tail %.3f, middle %+.3f)  width %.3f without mirrors (sheet 1.510), %.3f with  height %.3f (sheet 1.415)  lowest %.3f"
          % (hi[1] - lo[1], lo[1], hi[1], (hi[1] + lo[1]) / 2, hi[0] - lo[0], span(six + ("mirror_l", "mirror_r"))[1][0] * 2, hi[2], lo[2]))
    print("OUT overhangs: front %.3f (sheet 0.642), rear %.3f (sheet 0.591); body's lowest point %.3f" % (YF - lo[1], hi[1] - YR, span(("body",))[0][2]))
    print("OUT proud parts: %d triangles" % (tris_of(ob["body"]) - sh["tris"]))
    total = 0
    for o in sorted(ob, key=lambda o: o.name):
        if o.type == "MESH":
            total += tris_of(o); print("OUT %-15s %s at %s" % (o.name, checks(o), tuple(round(c, 4) for c in o.location)))
        else: print("OUT %-15s %s at %s" % (o.name, o.type, tuple(round(c, 4) for c in o.matrix_world.translation)))
    print("OUT all nodes: %d triangles; parked parts (body, glass, four wheels): %d" % (total, sum(tris_of(ob[n]) for n in six)))
    print("OUT materials:", sorted(m.name for m in bpy.data.materials if m.users))
    bpy.context.view_layer.update(); check_car(KNOWN)        # stops here, before anything is written, when the car has a gap
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, NAME + ".blend"))
    bpy.ops.export_scene.gltf(filepath=os.path.join(OUT, NAME + ".glb"), export_format="GLB", export_cameras=True, export_extras=True)
    if REN != "-":
        sun = rig()
        for v in VIEWS: shoot(v, os.path.join(REN, "lit-%s.png" % v), sun)
        sc = bpy.context.scene; sc.camera = ob["camera_forward"]; sc.render.resolution_x, sc.render.resolution_y = 1280, 720
        sc.render.filepath = os.path.join(REN, "lit-cockpit.png"); bpy.ops.render.render(write_still=True)
main()
