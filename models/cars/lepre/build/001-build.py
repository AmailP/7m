# La Lepre, the sports saloon: a small boxy two-door saloon of 1972 in its sporting trim, an original low-poly shape.
# Run:  blender -b --python-exit-code 1 --python models/cars/lepre/build/001-build.py -- models/cars/paciosa/start.glb target/models/lepre <render folder or ->
# La Paciosa's starting file gives the shared materials, no shape.
# TRIMMED for the parked budget: `simplify` leaves out the shell's corners that change its shape by under 5 mm (the underside's by under
#   15); the room's lining is the cabin's (STYLE rule 6); what only the driven car shows (the underside, the lower faces of the
#   proud parts, the window frames behind the panes) is a node of the cabin's, `cabin_2`; each pane is one sheet; and the one door mirror is a node of its own, `mirror_l`: it gives way, so it is no part of
#   the car's width or of its middle (the reader measures a mirror left in the body with it).
# Axes: nose to -Y, Z up, metres, +X the car's left (the driver's side).
# Origin: on the ground under the body's middle, 0.094 m behind the middle of the wheelbase (002 says so to the game).
#
# Figures and their basis
#   homologation form of such a car: length 3.886, width 1.590, height 1.390, wheelbase 2.448, tracks 1.308 and 1.313.
#   proportions (the cabin's taper, the shoulder, where the lamps, the panel and the bumpers are): measured in the views of the
#     front and the rear, within 1 cm across and up; lengths from a photograph of the side, within 5 cm. The shapes are our own.
#   ASSUMED: how the length is shared by the overhangs, tyre section 0.145, arch radius 0.32, housing wall 0.48, the outer tail
#     lamps' amber middle, the whole cabin, the dial scales (speedometer to 180 km/h, rev counter to 8000 rpm, red from 7000),
#     the steering wheel 0.383 across, the driver's eye. The green is judged by eye.
import sys, os, math
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "helpers.py")).read())
from mathutils import Matrix, geometry
from mathutils.bvhtree import BVHTree

CAR = "lepre"
T = .035                       # wall of the shell
G = .010                       # groove
YF, YR = -1.318, 1.130         # wheel centres
TF, TR = 1.308, 1.313          # tracks
RW, WW = .280, .0725           # tyre radius, half section
RA = .320                      # arch radius
# The wheels as `m7_physics::Car` stands on them at rest, seen from this model (left, back, up), and how far the outward left end
# of each axle lies back and up of its right one, over a metre. From `assets/cars/lepre/car.ron`: a change there moves them.
WHEELS = {"wheel_fl": (.65404, -1.31797, .27874, 0, .00891), "wheel_fr": (-.65397, -1.31799, .27857, .00005, -.00873),
          "wheel_rl": (.65650, 1.13002, .28337, 0, .00878), "wheel_rr": (-.65651, 1.13001, .28330, 0, -.00879)}
X_IN = .48                     # inner wall of the wheel housings
ZF = .25                       # cabin floor
YN, YT = -1.943, 1.943         # bumper faces
HUB = "c_C8CACC"; RIM = "c_7E8082"
def lin(c): return ((c + .055) / 1.055) ** 2.4 if c > .04045 else c / 12.92
SEAT, HARD, FACE, DIALC = "c_2E2A26", "c_141416", "c_060608", "c_1A1A1B"
PAINTC = tuple(lin(c) for c in (.44, .70, .25))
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
# half ring: 0 bottom centre, 1 sill, 2 widest, 3 shoulder's foot, 4 waist, 5 roof edge low, 6 roof edge, 7 roof mid, 8 top centre
# (the side is widest low down, turns in at the shoulder and leans in to the roof)
def low(y, sill, wide, sh, wa, zb): return [V((0, y, zb)), V((sill, y, zb)), V((wide[0], y, wide[1])), V((sh[0], y, sh[1])), V((wa[0], y, wa[1]))]
def deck(y, sill, wide, sh, wa, zb, cr):
    l = low(y, sill, wide, sh, wa, zb); return l + [l[4].copy(), l[4].copy(), V((.35, y, wa[1] + .8 * cr)), V((0, y, wa[1] + cr))]
def roof(y, sill, wide, sh, wa, zb, xr, zr, cr, c=.028):
    l = low(y, sill, wide, sh, wa, zb); w = l[4]; e = V((xr, y, zr))
    return l + [e + (w - e).normalized() * (.8 * c), V((xr - c, y, zr + .008)), V((xr * .55, y, zr + .008 + .72 * (cr - .008))), V((0, y, zr + cr))]

def rings():
    R = NS()
    R.ncap = deck(-1.870, .600, (.722, .550), (.716, .655), (.655, .738), .262, .010)
    R.n1 = deck(-1.760, .650, (.757, .555), (.744, .685), (.664, .770), .240, .014)
    R.B1 = deck(YF, .700, (.772, .560), (.753, .705), (.670, .808), .215, .020)
    R.S2 = deck(-.780, .712, (.772, .560), (.753, .720), (.680, .852), .215, .018)
    m = (.712, (.772, .560), (.753, .720), (.680, .852), .215)
    R.r = [roof(-.380, *m, .583, 1.292, .030), roof(-.060, *m, .585, 1.302, .080), roof(.460, *m, .584, 1.302, .088), roof(.870, *m, .575, 1.286, .050)]
    R.tpre = deck(1.220, .705, (.766, .560), (.750, .705), (.680, .828), .220, .010)
    R.t1 = deck(1.720, .665, (.754, .555), (.738, .690), (.667, .808), .235, .010)
    R.tcap = deck(1.890, .634, (.716, .550), (.710, .660), (.655, .752), .250, .012)
    R.all = [R.ncap, R.n1, R.B1, R.S2] + R.r + [R.tpre, R.t1, R.tcap]
    return R

def ring_at(R, y):
    m = R.all; y = min(max(y, m[0][0].y), m[-1][0].y)
    for a, b in zip(m, m[1:]):
        if a[0].y <= y <= b[0].y:
            t = (y - a[0].y) / (b[0].y - a[0].y); return [lerp(p, q, t) for p, q in zip(a, b)]
    raise ValueError(y)
def side_pt(R, y, z):                       # on the body side, from the sill to the waist
    q = ring_at(R, y)
    for a, b in ((q[1], q[2]), (q[2], q[3]), (q[3], q[4])):
        if z <= b.z: return V((lerp(a.x, b.x, (z - a.z) / (b.z - a.z)), y, z))
    return V((q[4].x, y, z))
def side_n(R, y, z): a, b = side_pt(R, y, z - .01), side_pt(R, y, z + .01); return V((b.z - a.z, 0, a.x - b.x)).normalized()
def out_n(pts, hint):
    n = newell([V(p) for p in pts]); return n if n.dot(V(hint)) > 0 else -n

def arch_line(y, g=0.0):                    # eight even steps, from the rear foot over the top to the front foot
    r = RA + g; return [(y + r * math.cos(math.pi * i / 8), RW + r * math.sin(math.pi * i / 8)) for i in range(9)]
def arch_cut(y):
    """What cuts a wheel housing out of the hull: under the lip, where the skin's own edge does not show, with three corners in
    place of five."""
    ang = [(0, RA), (22.5, RA), (45, .342), (90, .340), (135, .342), (157.5, RA), (180, RA)]
    at = [(y + r * math.cos(math.radians(a)), RW + r * math.sin(math.radians(a))) for a, r in ang]
    return [(at[0][0], -.2)] + at + [(at[-1][0], -.2)]

RUBBER_IN = "frame_behind"      # the window frames behind their panes, while the shell is built: RUBBER in the file
NEW_MATS[RUBBER_IN] = (tuple(lin(int(RUBBER[i:i + 2], 16) / 255) for i in (2, 4, 6)), 0, .5)
def frame_behind(o, opening, n):
    """The frame of one window parted at its pane: what lies behind it is seen through the glass alone."""
    me = o.data; names = [m.name for m in me.materials]; old = names.index(RUBBER)
    if RUBBER_IN not in names: me.materials.append(mat(RUBBER_IN)); names.append(RUBBER_IN)
    new = names.index(RUBBER_IN)
    bm = bmesh.new(); bm.from_mesh(me); at = opening[0] - n * .010
    edges = [(opening[i - 1], opening[i]) for i in range(4)]
    def of(f):                                                          # a face of this window's frame lies in the plane through one side of it
        return f.material_index == old and any(all(abs((v.co - a).dot(n.cross(c - a).normalized())) < 1e-4 for v in f.verts) for a, c in edges)
    fs = [f for f in bm.faces if of(f)]
    g = set(fs) | {e for f in fs for e in f.edges} | {v for f in fs for v in f.verts}
    bmesh.ops.bisect_plane(bm, geom=list(g), plane_co=at, plane_no=n)
    for f in bm.faces:
        if of(f) and (f.calc_center_median() - at).dot(n) < 0: f.material_index = new
    bm.to_mesh(me); bm.free()

def body():
    R = rings()
    b = to_obj("body_new", Part().loft([full(r) for r in R.all], PAINT), True)
    a = Part()
    for y in (YF, YR): a.prism_x(arch_cut(y), X_IN, .95, DARK); a.prism_x(arch_cut(y), -.95, -X_IN, DARK)
    boolean(b, a)
    # the room inside: the hull's rings moved inward
    cr = []
    def inner(r, dy, flat=None):
        q = [V((0, 0, ZF)), V((side_pt(R, r[0].y, ZF).x - T, 0, ZF)), V((r[3].x - T, 0, r[3].z)), V((r[4].x - T, 0, r[4].z)), V((r[5].x - T, 0, r[5].z - .5 * T)), V((r[6].x - .5 * T, 0, r[6].z - T)), V((r[7].x, 0, r[7].z - T)), V((0, 0, r[8].z - T))]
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
    boolean(cav, Part().box((-.52, -.94, ZF), (.52, -.70, .60), LINING), "UNION")                       # the footwell, ahead to the wheel housings
    g = Part()
    hb = lambda y: [(y + .37, -.2), (y + .37, .64), (y - .37, .64), (y - .37, -.2)]          # the housings inside are boxes
    for y in (YF, YR): g.prism_x(hb(y), X_IN - .035, .95, LINING); g.prism_x(hb(y), -.95, -X_IN + .035, LINING)
    boolean(cav, g)
    cp = Part().add([v.co for v in cav.data.vertices], [list(q.vertices) for q in cav.data.polygons], LINING); bpy.data.objects.remove(cav)
    boolean(b, cp)

    # shut lines: grooves 1 cm wide and deep, to a point
    YD = (-.80, .21)                                                    # the one door's front and rear lines
    YP = .25                                                            # the middle pillar
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        for y in YD:                                                    # follows the bent side: a wedge along the section
            o = [side_pt(R, y, z) for z in (.28, .56, .72, .845)]
            boolean(b, Part().loft([[f(q - V((G, 0, 0))), f(q + V((.03, -2 * G, 0))), f(q + V((.03, 2 * G, 0)))] for q in o], DARK))

    # windows: a hole through the wall, the pane one sheet 1 cm behind the skin (rule 10)
    glass = Part(); wins = {}; pillars = []; quarter = []; panes = []
    def window(name, pts, margins, hint):
        pts = [V(q) for q in pts]; n = out_n(pts, hint); c = sum(pts, V()) / len(pts); pts = [q - n * (q - c).dot(n) for q in pts]   # flat
        o, n = inset(pts, margins, hint); wins[name] = (o, n)
        boolean(b, Part().prism(o, n, -.11, .06, RUBBER))
        glass.add([q - n * .010 for q in o], [[0, 1, 2, 3]], "glass"); panes.append(n)      # its edge is an edge of the frame, so no light passes it
        frame_behind(b, o, n)
    e2 = R.S2[4] + V((0, 0, .012)); e3 = R.r[0][6]
    window("screen", [mx(e2), e2, e3, mx(e3)], [.035, .045, .03, .045], (0, -1, 1))
    tb = V((.612, R.tpre[0].y, R.tpre[4].z + .006)); tt = V((R.r[-1][6].x - .005, R.r[-1][0].y, R.r[-1][6].z))
    window("rear", [mx(tb), tb, tt, mx(tt)], [.04, .035, .035, .035], (0, 1, 1))
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        rc = R.r[-1]; ra, rb = ring_at(R, YP - .03), ring_at(R, YP + .03)
        window("side%+d" % sg, [f(R.S2[4]), f(lerp(rc[4], R.tpre[4], .40)), f(rc[5]), f(R.r[0][5])], [.02, .03, .022, .055], (sg, 0, 0))
        pil = [f(ra[4]), f(rb[4]), f(rb[5]), f(ra[5])]; pn = out_n(pil, (sg, 0, 0)); pil, _ = inset(pil, [.008, 0, .010, 0], (sg, 0, 0))
        pillars.append((pil, pn))
        qa, qb = V(lerp(R.S2[4], R.r[0][4], .965)), V(lerp(R.S2[4], R.r[0][4], 1.0)); ta, tb2 = R.r[0][5] + V((0, .02, 0)), R.r[0][5] + V((0, .034, 0))      # the quarter light's post
        qp = [f(qa), f(qb), f(tb2), f(ta)]; qn = out_n(qp, (sg, 0, 0)); qp, _ = inset(qp, [.022, 0, .024, 0], (sg, 0, 0)); quarter.append((qp, qn))
    # the underside is trim
    me = b.data; names = [m.name for m in me.materials]; di, pi = names.index(DARK), names.index(PAINT)
    for q in me.polygons:
        if q.material_index == pi and q.normal.z < -.9 and q.center.z < .45: q.material_index = di
        # the sill: the hull's lowest strip along the side is trim, between the arches (ASSUMED)
        if q.material_index == pi and q.normal.z < -.3 and abs(q.normal.x) > .5 and q.center.z < 0 and YF < q.center.y < YR: q.material_index = di

    # ---------------------------------------------- what stands proud
    d = Proud(); d.whole = True
    for pil, pn in pillars: d.prism(pil, pn, -.035, .004, DARK)          # the middle pillar: a dark post across the one side opening, over the pane
    for pil, pn in quarter: d.prism(pil, pn, -.013, .003, DARK)
    d.whole = False
    def plan(pts_half, inner_half, z0, z1, m=DARK):
        pts = [(-x, y) for x, y in pts_half[::-1] if x > 0] + list(pts_half) + list(inner_half) + [(-x, y) for x, y in inner_half[::-1] if x > 0]
        d.prism([(x, y, z0) for x, y in pts], (0, 0, 1), 0, z1 - z0, m)
    def poly(pts, z0, z1, m):
        d.prism([(x, y, z0) for x, y in pts], (0, 0, 1), 0, z1 - z0, m)
    yn, yt = R.ncap[0].y, R.tcap[0].y
    # places by the measures of the front and rear views; shapes our own
    half = [(.300, YN), (.655, YN), (.745, YN + .07), (.770, -1.74), (.725, -1.74), (.690, yn + .012), (.300, yn + .012)]
    poly(half, .382, .438, "chrome"); poly([(-x, y) for x, y in half[::-1]], .382, .438, "chrome")
    plan([(.665, YT - .014), (.750, YT - .084), (.770, 1.66)], [(.725, 1.66), (.690, yt - .012)], .330, .400, "chrome")
    for sg in (1, -1): d.box((sg * .420 - .030, yt, .262), (sg * .420 + .030, YT, .460), DARK)                  # overriders
    # the raised bar between the front bumper's halves, over the plate
    d.whole = True
    d.box((-.262, YN + .004, .462), (.262, YN + .028, .490), "chrome")
    for sg in (1, -1): d.prism([V((sg * x, YN + .028, z)) for x, z in ((.262, .490), (.240, .462), (.306, .366), (.336, .378))], (0, -1, 0), 0, .024, "chrome")
    d.whole = False
    d.slab((0, yn, .334), (0, -1, 0), (1, 0, 0), .284, .070, .012, .012, "plate")
    # the black panel, a round headlamp at each end of it
    d.slab((0, yn, .598), (0, -1, 0), (1, 0, 0), 1.27, .250, .006, 0, DARK)
    for sg in (1, -1): d.disc((sg * .507, yn, .597), (0, -1, 0), (1, 0, 0), .086, 12, .016, .012, "chrome", "lamp")
    # ADDITIONAL LAMPS, rally style: pods of their own ahead of the nose, daylight behind them, each on a stalk from the bar
    d.whole = True
    for sg in (1, -1):
        c = (sg * .337, YN + .038, .538)
        pt = lambda r, y: [(c[0] + r * math.sin(a), c[1] + y, c[2] + r * math.cos(a)) for a in [math.pi * (i + .5) / 6 for i in range(12)]]
        vs = pt(.070, 0) + pt(.070, -.034) + pt(.062, -.038); fs = [(list(range(12)), DARK), (list(range(24, 36)), "lamp")]      # a dark pod, a bright ring, the glass
        for i in range(12): j = (i + 1) % 12; fs += [([i, j, 12 + j, 12 + i], DARK), ([12 + i, 12 + j, 24 + j, 24 + i], "chrome")]
        d.add(vs, fs, DARK)
        d.box((sg * .337 - .012, YN + .008, .437), (sg * .337 + .012, YN + .028, .478), DARK)
    d.whole = False
    for sg in (1, -1):                                                                                      # the front indicators, on the wings' corners
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        q0, q1 = side_pt(R, yn + .015, .595), side_pt(R, yn + .085, .595); m = (q0 + q1) / 2; w = q1 - q0; nn = V((w.y, -w.x, .03))
        d.slab(f(m), f(nn), f(w), .07, .11, .012, .012, "amber"); d.slab((sg * .681, yn, .595), (0, -1, 0), (1, 0, 0), .076, .11, .010, .012, "amber")
        a0, a1 = side_pt(R, YF + .385, .335), side_pt(R, YR - .385, .335)                                      # the stripe low on the side, no lettering
        d.slab(f((a0 + a1) / 2), f(side_n(R, 0, .335)), (0, 1, 0), a1.y - a0.y, .055, .004, .002, DARK)
    def lamp_block(sg, xs, ys, yface, z0, z1, mats):
        """Two lamps as one block: its face on the tail, the outer piece round the corner onto the side."""
        xs = [sg * x for x in xs]
        vs = [(x, y, z) for x, y0 in zip(xs, ys) for y, z in ((y0, z0), (yface, z0), (yface, z1), (y0, z1))]
        fs = [([0, 1, 2, 3], mats[0]), ([8, 9, 10, 11], mats[1])]
        for i, m in enumerate(mats): fs += [([4 * i + j, 4 * i + (j + 1) % 4, 4 * i + 4 + (j + 1) % 4, 4 * i + 4 + j], m) for j in range(4)]
        d.add(vs, fs, DARK)
    d.slab((0, yt, .536), (0, 1, 0), (1, 0, 0), .262, .200, .012, .012, "plate")
    def outer_lamp(x, y, z):
        """As its neighbour, round an amber middle that lies in its glass."""
        pt = lambda r, n, dy: [(x + r * math.cos(a), y + dy, z + r * math.sin(a)) for a in [2 * math.pi * (i + .5) / n for i in range(n)]]
        vs = pt(.067, 12, -.012) + pt(.067, 12, .018) + pt(.030, 8, .018)
        fs = [([i, (i + 1) % 12, 12 + (i + 1) % 12, 12 + i], "chrome") for i in range(12)] + [(list(range(24, 32)), "amber")]
        i = j = 0                                                       # the red between the two outlines, round by angle
        while i < 12 or j < 8:
            if j >= 8 or (i < 12 and (i + 1.0) / 12 <= (j + 1.0) / 8): fs.append(([12 + i % 12, 12 + (i + 1) % 12, 24 + j % 8], "red")); i += 1
            else: fs.append(([12 + i % 12, 24 + (j + 1) % 8, 24 + j % 8], "red")); j += 1
        d.add(vs, fs, "chrome")
    for sg in (1, -1):                                                                                      # four round tail lamps; the outer pair's amber middle: assumed
        outer_lamp(sg * .530, yt, .537); d.disc((sg * .369, yt, .537), (0, 1, 0), (1, 0, 0), .067, 12, .018, .012, "chrome", "red")
    # wipers
    so, sn = wins["screen"]; a, c2 = so[0], so[1]
    if a.x > c2.x: a, c2 = c2, a
    u = (c2 - a).normalized(); v = sn.cross(u); v = v if v.z > 0 else -v; mid = (a + c2) / 2
    d.whole = True
    for off in (-.10, .40): d.slab(mid + u * (off - .12) + v * .035, sn, u, .40, .022, .016, .028, DARK)
    d.whole = False
    mirror = Part().slab((.742, -.63, .872), (0, 1, 0), (1, 0, 0), .13, .09, .03, .03, "chrome", "c_9EADBD")   # one door mirror, the driver's: a node of its own
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        nx = f(V((1, 0, .03)))
        d.slab(f(side_pt(R, .09, .765)), f(side_n(R, .09, .765)), (0, 1, 0), .11, .035, .018, .012, "chrome")                      # door handle
        for y in (YF, YR):                                                                                     # arch lips, painted
            il = arch_line(y, -.004)[1:-1]; ol = arch_line(y, .045)[1:-1]; x0, x1 = .735, (.795 if y < 0 else .778); vs = []; fs = []; k = len(il)
            for (iy, iz), (oy, oz) in zip(il, ol): vs += [(sg * x0, iy, iz), (sg * x1, iy, iz), (sg * x1, oy, oz)]
            for i in range(k - 1):
                for j in range(3): fs.append([3 * i + j, 3 * i + (j + 1) % 3, 3 * i + 3 + (j + 1) % 3, 3 * i + 3 + j])
            fs += [[0, 1, 2], [3 * k - 1, 3 * k - 2, 3 * k - 3]]; d.add(vs, fs, PAINT)
    d.disc((-.42, 1.80, .295), (0, 1, 0), (0, 0, 1), .028, 4, .115, 0, "chrome")                           # exhaust
    R.width = 2 * max(abs(q.x) for q in d.v)
    return b, d, glass, R, mirror, panes

def simplify(o, tol, fold):
    """The left half of a shell with as few corners as its shape needs: a corner goes into a neighbour where every point of
    the first surface stays within `tol(material, point)` [m] of the new one, no face turns by more than `fold` degrees, and
    the lines between two materials, at a fold and along an opening stay where they are."""
    bm = bmesh.new(); bm.from_mesh(o.data)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(0, 0, 0), plane_no=(1, 0, 0), clear_inner=True)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-4)
    bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")
    names = [m.name for m in o.data.materials]; P = [v.co.copy() for v in bm.verts]
    for i, v in enumerate(bm.verts): v.index = i
    F = {i: (tuple(v.index for v in f.verts), f.material_index) for i, f in enumerate(bm.faces)}; bm.free()
    at = {i: set() for i in range(len(P))}
    for k, (t, _) in F.items():
        for i in t: at[i].add(k)
    nrm = lambda t: (P[t[1]] - P[t[0]]).cross(P[t[2]] - P[t[0]])
    first = {k: nrm(t).normalized() for k, (t, _) in F.items()}
    def dist(p, t): return (geometry.closest_point_on_tri(p, *(P[i] for i in t)) - p).length
    pts = {}                                                            # the first surface's points, by the face nearest to them now
    for k, (t, m) in F.items():
        a, b, c = (P[i] for i in t); pts[k] = [(q, tol(names[m], q)) for q in (a, b, c, (a + b) / 2, (b + c) / 2, (c + a) / 2, (a + b + c) / 3)]
    def fixed_lines(v):                                                 # neighbours along a line that must stay
        by = {}
        for k in at[v]:
            for i in F[k][0]:
                if i != v: by.setdefault(i, []).append(k)
        return by, [i for i, ks in by.items() if len(ks) != 2 or F[ks[0]][1] != F[ks[1]][1] or first[ks[0]].dot(first[ks[1]]) < math.cos(math.radians(30))]
    def cost(v, u, by, lines):
        if lines:
            if len(lines) != 2 or u not in lines: return None
            w = lines[1 - lines.index(u)]; d = P[w] - P[u]
            if d.length < 1e-9: return None
        gone = [k for k in at[v] if u in F[k][0]]; stay = [k for k in at[v] if u not in F[k][0]]
        if not stay: return None
        ring = {i for k in at[v] for i in F[k][0]} & {i for k in at[u] for i in F[k][0]} - {u, v}
        if len(ring) != len(gone): return None
        new = {}
        for k in stay:
            t = tuple(u if i == v else i for i in F[k][0]); n = nrm(t); L = max((P[t[i]] - P[t[i - 1]]).length for i in range(3))
            if n.length < 1e-7 or n.length / L < .004 or n.normalized().dot(first[k]) < math.cos(math.radians(fold)): return None
            new[k] = t
        worst = 0; put = {k: [] for k in stay}
        for k in at[v]:
            for q, most in pts[k]:
                same = [j for j in stay if F[j][1] == F[k][1]] or stay
                j = min(same, key=lambda j: dist(q, new[j])); e = dist(q, new[j]) / most
                if e > 1: return None
                worst = max(worst, e); put[j].append((q, most))
        if lines:                                                       # the line itself, across the new edge
            q = P[v]; d = P[w] - P[u]; e = (q - P[u] - d * ((q - P[u]).dot(d) / d.dot(d))).length / (.5 * min(m for k in at[v] for _, m in pts[k]))
            if e > 1: return None
            worst = max(worst, e)
        return worst, new, put, gone
    while True:
        todo = []
        for v in at:
            if not at[v]: continue
            by, lines = fixed_lines(v)
            c = [(r[0], v, u) for u in sorted(by) for r in [cost(v, u, by, lines)] if r]
            if c: todo.append(min(c))
        done = set(); n = 0
        for _, v, u in sorted(todo):
            near = {i for x in (v, u) for k in at[x] for i in F[k][0]}
            if near & done: continue
            r = cost(v, u, *fixed_lines(v))
            if not r: continue
            _, new, put, gone = r; done |= near; n += 1
            for k in gone:
                for i in F[k][0]: at[i].discard(k)
                del F[k]
            for k, t in new.items(): F[k] = (t, F[k][1]); pts[k] = put[k]; at[u].add(k)
            at[v] = set()
        if not n: break
    bm = bmesh.new(); use = sorted({i for t, _ in F.values() for i in t}); vs = {i: bm.verts.new(P[i]) for i in use}
    for k in sorted(F): bm.faces.new([vs[i] for i in F[k][0]]).material_index = F[k][1]
    bmesh.ops.mirror(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], axis="X", merge_dist=1e-4)
    bm.to_mesh(o.data); bm.free()

def wheel(side):
    """A 12-sided tyre; the car's own steel wheel: a dished bright disc with four dark slots and a plain cap. 94 triangles."""
    w, Rr, rf, rc = WW, RW, .180, .105; n = 12; vs = []; fs = []
    prof = [(-w, Rr), (w, Rr), (w, rf), (w - .035, rc)]
    for i in range(n):
        a = 2 * math.pi * (i + .5) / n
        vs += [(side * x, r * math.cos(a), r * math.sin(a)) for x, r in prof]
    co = len(vs); vs += [(side * (w - .022), 0, 0)]; fs.append((([4 * i for i in range(n)][::-1]), "tyre"))
    for i in range(n):
        a, b = 4 * i, 4 * ((i + 1) % n)
        fs += [([a, b, b + 1, a + 1], "tyre"), ([a + 1, b + 1, b + 2, a + 2], "tyre"),
               ([a + 2, b + 2, b + 3, a + 3], DARK if i % 3 == 0 else RIM), ([a + 3, b + 3, co], HUB)]
    return Part().add(vs, fs, "tyre")

# ------------------------------------------------------------------ the cabin (all of it ASSUMED: the sheet shows no cabin figures)
DX = .33                                    # the driver sits here
DS = .10                                    # how far back of the first drawing the front seats stand (estimate): the driver clears the wheel
YD0 = -.785                                 # the dashboard's front, at the scuttle
DN = V((0, .13, .02)).normalized()          # the instrument face looks at the driver
DUP = V((0, -.02, .13)).normalized()        # up the face
DC = V((DX, YD0 + .22, .8275))              # its middle
DIALS = {"needle_speed": .082, "needle_revs": -.082}

def furniture():
    c = Part()
    sp = [(-.54, ZF - .02), (-.02, ZF - .02), (.06, ZF + .20), (.18, ZF + .70), (.09, ZF + .72), (-.04, ZF + .26), (-.54, ZF + .23)]
    sp = [(y + DS, z) for y, z in sp]
    for x in (DX, -DX):
        c.prism_x(sp, x - .24, x + .24, SEAT); c.prism_x([(.11 + DS, ZF + .70), (.19 + DS, ZF + .70), (.21 + DS, ZF + .86), (.13 + DS, ZF + .87)], x - .12, x + .12, SEAT)
    xb = .43
    c.prism_x([(.30, ZF - .02), (.72, ZF - .02), (.80, ZF + .24), (.90, ZF + .62), (.81, ZF + .64), (.72, ZF + .28), (.30, ZF + .24)], -xb, xb, SEAT)
    c.box((-xb, .86, ZF + .58), (xb, 1.08, ZF + .60), HARD)                                              # the shelf under the rear window
    xd = .640
    c.prism_x([(YD0, .66), (YD0 + .20, .665), (YD0 + .24, .72), (YD0 + .16, .805), (YD0, .81)], -xd, xd, HARD)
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
    c.box((-.10, -.56, ZF - .02), (.10, .32, ZF + .08), HARD)                                             # tunnel
    c.prism([(-.02, .02, ZF + .07), (.02, .02, ZF + .07), (.02, .05, ZF + .07), (-.02, .05, ZF + .07)], (0, -1, .45), 0, .24, HARD)   # handbrake
    for x, w in ((DX + .13, .06), (DX + .02, .07), (DX - .10, .05)):                                      # pedals, ahead of the shoes, hung from the footwell's top
        c.slab((x, -.922, .39), (0, 1, .3), (1, 0, 0), w, .08, .008, .012, SEAT)
        c.box((x - .01, -.922 - .016, .41), (x + .01, -.922 - .002, .60), HARD)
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
def unseen(me, panes=None):
    """The faces of the body that no eye outside sees: looked for along 800 lines from four points of each. With `panes`, the
    parked car's, whose glass is solid, seen from 1 m up or higher and from 8 m or further: neither what looks down nor what is
    seen at less than 9 degrees, nor what the rest of the car hides from 15 of 16 such lines, nor what is less than 7 mm
    high (under one pixel there)."""
    vs = [v.co.copy() for v in me.vertices]; fs = [list(q.vertices) for q in me.polygons]
    if panes: k = len(vs); vs += [v.co.copy() for v in panes.vertices]; fs += [[k + i for i in q.vertices] for q in panes.polygons]
    tree = BVHTree.FromPolygons(vs, fs); out = set(); D = []
    for i in range(400):
        z = 1 - 2 * (i + .5) / 400; r = math.sqrt(1 - z * z); x, y = r * math.cos(i * 2.399963), r * math.sin(i * 2.399963); D += [V((x, y, z)), V((-x, y, z))]
    for q in me.polygons:
        n = q.normal; least = .15 if panes else .02; low = -1 if not panes else -.04 if q.center.z > 1 else 0
        name = me.materials[q.material_index].name
        if panes and name == DARK and abs(n.x) > .99 and abs(abs(q.center.x) - X_IN) < .001: continue      # a housing's inner wall: nothing is behind it
        c = [vs[i] for i in q.vertices]; thin = name != PAINT and 2 * q.area / max((c[i] - c[i - 1]).length for i in range(3)) < .007
        if panes and (thin or n.z < -.7 and q.center.z < 1): out.add(q.index); continue
        P = [q.center + n * 1e-4] + [vs[i] * .9 + q.center * .1 + n * 1e-4 for i in q.vertices]
        free = [tree.ray_cast(p, d, 20)[0] is None for d in D if d.dot(n) > least and d.z > low for p in P]
        if sum(free) <= (len(free) / 16 if panes else 0): out.add(q.index)
    return out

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
    return node("steering_wheel", part_mesh("steering_wheel", p), root, (x, y, z), V((DX, YD0 + .33, .81)))

def gear_lever(root):
    """Origin at its pivot on the tunnel; written standing in neutral along local Z."""
    p = Part(); p.box((-.010, -.010, 0), (.010, .010, .20), HARD); p.box((-.024, -.024, .19), (.024, .024, .24), FACE)
    t = math.radians(14); y = V((0, math.cos(t), -math.sin(t))); x = V((1, 0, 0)); z = x.cross(y)
    return node("gear_lever", part_mesh("gear_lever", p), root, (x, y, z), V((0, -.15, ZF + .07)))

def camera(root):
    cd = bpy.data.cameras.new("camera_forward"); cd.sensor_fit = "VERTICAL"; cd.angle_y = math.radians(75); cd.clip_start = .05
    o = bpy.data.objects.new("camera_forward", cd); root.users_collection[0].objects.link(o); o.parent = root
    t = math.radians(4.6); z = V((0, math.cos(t), math.sin(t))); x = V((-1, 0, 0)); y = z.cross(x)
    m = Matrix.Identity(4)
    for i, col in enumerate((x, y, z)):
        for j in range(3): m[j][i] = col[j]
    for j, v in enumerate((DX, 0, 1.11)): m[j][3] = v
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
    print("OUT shell alone, before it is simplified: %d triangles, open edges %d, points without a mirror twin %d" % (sh["tris"], sh["open_edges"], sh["unmirrored_verts"]))
    simplify(b, lambda m, q: .015 if m == DARK and q.z < .27 else .005, 9)
    nb = finish(b, det, mirror=True); bpy.data.objects.remove(b)
    def fixed(name, me):
        o = bpy.data.objects.new(name, me); sc.collection.objects.link(o); o.parent = root; return o
    kind = [m.name for m in nb.materials]; is_ = lambda m: {q.index for q in nb.polygons if kind[q.material_index] == m}
    lining, nb = split_off(nb, is_(LINING))                             # the room inside is the cabin's
    go = to_obj("n", glass)                                             # each pane a sheet that faces out
    bm = bmesh.new(); bm.from_mesh(go.data); bm.faces.ensure_lookup_table()
    bmesh.ops.reverse_faces(bm, faces=[f for f, n in zip(bm.faces, panes) if f.normal.dot(n) < 0])
    bm.to_mesh(go.data); bm.free(); gm = finish(go); bpy.data.objects.remove(go); gm.name = "glass"; fixed("glass", gm)
    gone, nb = split_off(nb, unseen(nb) - is_(RUBBER_IN)); print("OUT seen from nowhere, left out: %d triangles" % len(gone.polygons)); bpy.data.meshes.remove(gone)
    # What the car shows only when it is driven, seen from below or from its seats: the underside, the lower faces of the proud
    # parts, the frames behind their panes. A node of the cabin's, which the parked car leaves out.
    below, nb = split_off(nb, unseen(nb, gm) | is_(RUBBER_IN)); nb.name = "body"; below.name = "cabin_2"
    for me in (nb, below):
        for i, m in enumerate(me.materials):
            if m.name == RUBBER_IN: me.materials[i] = mat(RUBBER)
    fixed("body", nb); fixed("cabin_2", below)
    fixed("mirror_l", part_mesh("mirror_l", mirror))
    co = to_obj("n", furniture())                                       # the flat marks on the dials face the driver
    bm = bmesh.new(); bm.from_mesh(co.data)
    bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if all(e.is_boundary for e in f.edges) and f.normal.dot(DN) < 0])
    bm.to_mesh(co.data); bm.free(); cm = finish(co); bpy.data.objects.remove(co)
    cm = joined(cm, lining); cm.name = "cabin"; fixed("cabin", cm)
    for side, names in ((1, ("wheel_fl", "wheel_rl")), (-1, ("wheel_fr", "wheel_rr"))):
        wm = part_mesh("wheel_l" if side > 0 else "wheel_r", wheel(side), angle=40)
        for n in names:
            x, back, up, dy, dz = WHEELS[n]; o = fixed(n, wm); o.location = (x, back, up)
            o.rotation_mode = "QUATERNION"; o.rotation_quaternion = V((1, 0, 0)).rotation_difference(V((1, dy, dz)))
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
    print("OUT size: length %.3f (form 3.886; nose %.3f, tail %.3f)  width %.3f (kind 1.590), middle %+.4f across; to the mirror's tip %.3f  height %.3f (form 1.390)" % (hi[1] - lo[1], lo[1], hi[1], hi[0] - lo[0], (hi[0] + lo[0]) / 2, mw, hi[2]))
    pk = ("body", "glass", "mirror_l", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr")
    print("OUT parked parts: %d triangles (budget 1,500): %s" % (sum(tris_of(ob[n]) for n in pk), ", ".join("%s %d" % (n, tris_of(ob[n])) for n in pk)))
    bm = bmesh.new(); bm.from_mesh(ob["body"].data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    print("OUT body: %d open edges, all where faces no eye reaches were left out (the room's side of the window frames, the backs of the sunk parts)" % sum(1 for e in bm.edges if len(e.link_faces) != 2))
    bm.free()
    cnt = {}
    for q in ob["body"].data.polygons: k = ob["body"].data.materials[q.material_index].name; cnt[k] = cnt.get(k, 0) + 1
    print("OUT body by material:", cnt)
    for n in ("body", "glass", "mirror_l", "cabin", "cabin_2", "wheel_fl", "steering_wheel", "needle_speed", "gear_lever"): print("OUT %-14s %s" % (n, checks(ob[n])))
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
