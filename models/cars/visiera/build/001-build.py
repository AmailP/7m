# La Visiera, the very short wedge coupé of the 1970s, an original low-poly shape. Built from nothing.
# Run:  blender -b --python-exit-code 1 --python models/cars/visiera/build/001-build.py -- models/cars/paciosa/start.glb target/models/visiera <render folder or ->
# La Paciosa's starting file gives the shared materials, no shape.
# Axes: nose to -Y, Z up, metres, +X the car's left (the driver's side). Origin on the ground, mid-wheelbase.
#
# Every figure and its source is in the table of ../README.md: length, width, height, wheelbase and tracks from the
# homologation form, tyres published; the lines below (nose, bonnet, belt, screen, roof, deck, tail, arches, door and lamp places)
# measured on a four-view drawing, good to about 1 cm; the flank's line, the wings' front ends and the opening under the tail on
# the form's small views, good to about 2 cm; trim seen on photographs. ESTIMATED: the shoulder's rounding, how far the blisters bulge, the floor, the whole
# cabin's sizes, the driver's eye, the lever's pivot.
#
# How she is made: one half is a skin of panels between measured lines (side, top, glasshouse, roof, nose, tail, underside), each
# line shared by the panels it parts; the other half is its mirror. Shut lines are V grooves in the panels.
import sys, os, math
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "helpers.py")).read())
from mathutils import Matrix
from mathutils.geometry import delaunay_2d_cdt

CAR = "visiera"
LENGTH, WIDTH, HEIGHT = 3.710, 1.760, 1.110
YF, YR = -1.090, 1.090                      # wheel centres
RW, WW = .321, .1025                        # tyre: radius unloaded, half section
AF, AR = (YF, .3025, .365), (YR, .302, .355)   # arches: centre and radius
# The wheels as `m7_physics::Car` stands on them at rest, seen from this model (left, back, up), and how far the outward left end
# of each axle lies back and up of its right one, over a metre. From `assets/cars/visiera/car.ron`: a change there moves them.
WHEELS = {"wheel_fl": (.7150, YF, .3073, 0, .01758), "wheel_fr": (-.7150, YF, .3073, -.00004, -.01754),
          "wheel_rl": (.7300, YR, .3029, -.00264, .01748), "wheel_rr": (-.7300, YR, .3027, .00266, -.01746)}
X_IN = .50                                  # inner wall of the wheel housings
YT = 1.717                                  # the tail's face; its lamps stand out to 1.735
GW, GD = .012, .010                         # groove: width, depth
HUB = "c_B08A4A"
SUEDE, HARD, ALLOY, CARPET, DIALC = "c_C09A55", "c_1B1B1D", "c_B9BBBD", "c_7A2418", "c_0C0C0E"

def lin(c): return ((c + .055) / 1.055) ** 2.4 if c > .04045 else c / 12.92
NEW_MATS.update({"paint": ((.694, .029, .010), 0, .5), "dark": ((.02, .02, .022), 0, .5), "tyre": ((.015, .015, .016), 0, .9),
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

# ------------------------------------------------------------------ a skin of faces that know which way they look
class Skin:
    def __init__(s): s.f = []
    def face(s, pts, m, hint):
        pts = [V(p) for p in pts]; keep = []
        for p in pts:
            if all((p - q).length > 1e-6 for q in keep): keep.append(p)
        if len(keep) > 2: s.f.append((keep if newell(keep).dot(V(hint)) > 0 else keep[::-1], m))
    def strip(s, a, b, m, hint):
        for i in range(len(a) - 1): s.face([a[i], a[i + 1], b[i + 1], b[i]], m, hint(lerp(V(a[i]), V(b[i + 1]), .5)) if callable(hint) else hint)
    def mirrored(s):
        o = Skin(); o.f = s.f + [([mx(p) for p in reversed(f)], m) for f, m in s.f]; return o
    def obj(s, name):
        names = []; [names.append(m) for _, m in s.f if m not in names]; me = bpy.data.meshes.new(name); bm = bmesh.new()
        for f, m in s.f:
            q = bm.faces.new([bm.verts.new(p) for p in f]); q.material_index = names.index(m)
        bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=2e-5); bm.to_mesh(me); bm.free()
        for n in names: me.materials.append(mat(n))
        o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); return o

class Panel:
    """A panel seen flat: `uv(p)` its two coordinates. `rim` the polygon round it, `lines` the folds and points inside."""
    def __init__(s, uv, rim, lines=()):
        s.uv = uv; s.rim = [V(p) for p in rim]; s.lines = [[V(p) for p in l] for l in lines]
    def cut(s, extra=(), low=None):
        """The panel in triangles, `extra` lines in it. Where two lines cross, `low(u, v)` says how far under the panel the place lies."""
        pts = []; edges = []
        def at(p):
            for i, q in enumerate(pts):
                if (q - p).length < 1e-5: return i
            pts.append(p); return len(pts) - 1
        r = [at(p) for p in s.rim]; edges += [(r[i - 1], r[i]) for i in range(len(r))]
        for l in s.lines + [[V(p) for p in l] for l in extra]:
            k = [at(p) for p in l]; edges += [(a, b) for a, b in zip(k, k[1:]) if a != b]
        flat = [V(s.uv(p)) for p in pts]
        co, _, fs, orig, _, _ = delaunay_2d_cdt(flat, edges, [r], 1, 1e-7)
        if any(not o for o in orig) and low is None: raise SystemExit("two lines of a panel cross at %s" % [tuple(co[i]) for i, o in enumerate(orig) if not o][:4])
        out = [pts[o[0]] if o else s.on(*c) - low(c) for c, o in zip(co, orig)]
        return [[out[i] for i in f] for f in fs]
    def on(s, u, v):
        """The place on the panel over (u, v)."""
        if not hasattr(s, "tri"): s.tri = s.cut()
        best = None; q = V((u, v))
        for t in s.tri:
            a, b, c = (V(s.uv(p)) for p in t); d = (b - a).cross(c - a)
            if abs(d) < 1e-12: continue
            w1 = (b - q).cross(c - q) / d; w2 = (c - q).cross(a - q) / d; w3 = 1 - w1 - w2; m = min(w1, w2, w3)
            if best is None or m > best[0]: best = (m, t[0] * w1 + t[1] * w2 + t[2] * w3)
        return best[1]
def groove(panel, path, n, ends=(True, True)):
    """A shut line along `path` (u, v): its two lips on the panel and its bottom under it. An end that is True runs out in a point."""
    p = [V(q) for q in path]; m = len(p); lips = ([], [], [])
    for i in range(m):
        dp = (p[i] - p[i - 1]).normalized() if i else None; dn = (p[i + 1] - p[i]).normalized() if i < m - 1 else None
        side = lambda d: V((-d.y, d.x))
        w = side(dn) if dp is None else side(dp) if dn is None else (side(dp) + side(dn)) / (1 + side(dp).dot(side(dn)))
        if (i == 0 and ends[0]) or (i == m - 1 and ends[1]):
            q = panel.on(*p[i]); [l.append(q) for l in lips]; continue
        for l, k in zip(lips, (-.5, 0, .5)):
            q = panel.on(*(p[i] + w * GW * k)); l.append(q if k else q - V(n).normalized() * GD)
    return lips
def ring(panel, corners, n):
    """The same all round a lid."""
    c = [V(q) for q in corners]; k = len(c); lips = ([], [], []); mid = sum(c, V((0, 0))) / k
    for i in range(k):
        a, b = (c[i] - c[i - 1]).normalized(), (c[(i + 1) % k] - c[i]).normalized(); side = lambda d: V((-d.y, d.x)); w = (side(a) + side(b)) / (1 + side(a).dot(side(b)))
        for l, s in zip(lips, (-.5, 0, .5)):
            q = panel.on(*(c[i] + w * GW * s)); l.append(q if s else q - V(n).normalized() * GD)
    return tuple(l + [l[0]] for l in lips)

# ------------------------------------------------------------------ the measured lines, the car's left half
NOSE = [(0, -1.975, .445), (.375, -1.952, .445), (.580, -1.918, .445), (.728, -1.868, .445)]      # its edge, from the middle to the corner
#        y       lower lip of the shoulder   upper lip
SHOULDER = [(-1.868, (.728, .445), (.728, .445)), (-1.72, (.752, .512), (.727, .541)), (-1.45, (.768, .588), (.732, .622)),
            (-1.09, (.784, .688), (.735, .712)), (-.66, (.778, .676), (.735, .730)), (-.30, (.777, .698), (.733, .755)), (.20, (.777, .733), (.733, .790)),
            (.62, (.777, .760), (.733, .817)), (1.09, (.776, .770), (.730, .827)), (1.45, (.766, .743), (.720, .800)), (YT, (.738, .718), (.712, .757))]
SLOW = [V((a[0], y, a[1])) for y, a, _ in SHOULDER]; SUP = [V((b[0], y, b[1])) for y, _, b in SHOULDER]
WIDEST = [(.728, -1.868, .445), (.768, -1.72, .455), (.788, -1.50, .480), (.806, -1.09, .525), (.822, -.76, .545), (.827, .20, .575), (.826, .79, .597), (.818, 1.09, .608), (.805, 1.36, .615), (.768, YT, .622)]
LOWER = [(.700, -1.785, .262), (.722, -1.64, .212), (.740, -1.436, .187), (.752, -1.09, .240), (.758, -.73, .300), (.752, .73, .300), (.750, 1.09, .300), (.725, 1.445, .300), (.705, 1.60, .345), (.745, YT, .450)]
CORNER = (.712, -1.806, .305)               # the lamps' panel ends here
SILL = [(.715, -1.2, .163), (.715, -.7527, .163), (.715, .7646, .160), (.715, 1.2, .160)]
#        foot of the glasshouse, its top at the roof
FOOT = [(0, -.930, .790), (.200, -.893, .790), (.395, -.735, .789), (.540, -.480, .787), (.567, -.405, .790), (.638, -.020, .813), (.648, .200, .842), (.650, .330, .856), (.651, .430, .866), (.652, .600, .874)]
ROOF = [(0, -.300, 1.055), (.120, -.286, 1.055), (.255, -.235, 1.054), (.372, -.140, 1.051), (.393, -.085, 1.050), (.432, .080, 1.049), (.468, .260, 1.043), (.483, .380, 1.040), (.492, .470, 1.040), (.480, .575, 1.060)]
FOOT, ROOF = [V(p) for p in FOOT], [V(p) for p in ROOF]
PIL, END = 3, 8                             # the pillar stands between stations 3 and 4; the side glass ends at 8
LO = [.045, .045, .045, .045, .050, .045, .055, .11, .50]      # the panes' lower and upper edges, as shares of the way from foot to roof
HI = [.955, .955, .955, .955, .950, .950, .945, .94, .90]
DECK = [(0, 1.125, .872), (0, 1.24, .860), (0, 1.45, .820), (0, YT, .772)]
LOUV = [(0, .575, 1.090), (.480, .575, 1.060), (.648, 1.10, .890), (0, 1.125, .897)]        # the engine cover's slope: roof's rear edge, its lower edge
BONNET = [(0, -1.89, .500), (0, -1.75, .562), (0, -1.60, .614), (0, -1.43, .666), (0, -1.24, .718), (0, -1.09, .756)]
CREASE = [(.382, -1.86, .506), (.385, -1.72, .566), (.400, -1.45, .654), (.420, -1.24, .708), (.450, -1.09, .744), (.500, -.75, .783)]

def arch(c, a0, a1, n=8):
    """Even steps from the rear foot over the top to the front foot: (y, z)."""
    y, z, r = c; return [(y + r * math.cos(lerp(a0, a1, i / n)), z + r * math.sin(lerp(a0, a1, i / n))) for i in range(n + 1)]
ARCH_F = arch(AF, -math.asin((.3025 - .163) / .365), math.pi + math.asin((.3025 - .187) / .365))
ARCH_R = arch(AR, -math.asin(.002 / .355), math.pi + math.asin((.302 - .160) / .355))
UP, OUT_, DOWN, AHEAD, BACK = (0, 0, 1), (1, 0, 0), (0, 0, -1), (0, -1, 0), (0, 1, 0)
YZ, XY = (lambda p: (p.y, p.z)), (lambda p: (p.x, p.y))
IN = lambda p: V((0, .10, .62)) - p         # towards the middle of the cabin

def glasshouse_at(k, t): return lerp(FOOT[k], ROOF[k], t)
def normal_at(k):
    a = FOOT[max(k - 1, 0)] if k else mx(FOOT[1]); b = FOOT[k + 1] if k + 1 < len(FOOT) else FOOT[k]
    n = (b - a).cross(ROOF[k] - FOOT[k]).normalized(); return n if n.dot(V((FOOT[k].x, FOOT[k].y - .1, .3))) > 0 else -n
def opening(d):
    """The panes' lower and upper edges, `d` behind the skin."""
    return [glasshouse_at(k, LO[k]) - normal_at(k) * d for k in range(END + 1)], [glasshouse_at(k, HI[k]) - normal_at(k) * d for k in range(END + 1)]

def body():
    s = Skin(); R = NS()
    # ---- the side: whole first, to place things on it; then with its arches and shut lines
    whole = Panel(YZ, SLOW + [WIDEST[-1], LOWER[-1]] + LOWER[-2:-4:-1] + SILL[::-1] + LOWER[2::-1], [WIDEST, LOWER])
    side = lambda y, z: whole.on(y, z); R.side = side
    af = [side(*q) for q in ARCH_F]; ar = [side(*q) for q in ARCH_R]; R.af, R.ar = af, ar
    # The swelling's contour round each arch, foot to foot: on the front wing it runs over the shoulder onto the bonnet.
    def along(l, y): return next(lerp(a, b, (y - a.y) / (b.y - a.y)) for a, b in zip(l, l[1:]) if a.y <= y <= b.y)
    top = Panel(XY, NOSE[:-1] + SLOW + [V((.45, YT, .768))] + [V(p) for p in DECK[::-1]] + [V(LOUV[2]) - V((0, 0, .030))] + FOOT[::-1] + [V(p) for p in BONNET[::-1]], [SUP, CREASE]); R.top = top; tp = top.on
    LOW = [V(p) for p in LOWER]
    cf = [side(-.700, .163), side(-.692, .420), along(SLOW, -.790), along(SUP, -.870), tp(.565, -1.030), tp(.600, -1.215), along(SUP, -1.345), SLOW[2], along(LOW, -1.485)]
    cr = [along(LOW, 1.480), side(1.490, .470), side(1.405, .635), side(1.250, .722), side(1.090, .752), side(.925, .722), side(.790, .625), side(.722, .460), side(.715, .160)]
    lip = V((.7245, -1.850, .422))                                          # under the nose's edge
    doorF = groove(whole, [(-.632, .312), (-.670, .50), (-.670, .600), (-.660, .6759)], OUT_, (True, False))
    doorR = groove(whole, [(.215, .312), (.340, .50), (.400, .65), (.430, .7472)], OUT_, (True, False))
    tailF = groove(whole, [(.742, .608), (.715, .640), (.655, .705), (.617, .7596)], OUT_, (True, False))
    slow = []                                                               # the shoulder's lower lip, with the shut lines that cross it
    line = sorted(SLOW + [cf[2]], key=lambda p: p.y)
    for a, b in zip(line, line[1:]):
        slow.append(a)
        for g in (doorF, doorR, tailF):
            e = [l[-1] for l in g]
            if a.y < e[1].y <= b.y or a.y <= e[1].y < b.y: slow += sorted(e, key=lambda p: p.y)
    slow = [p for i, p in enumerate(slow) if not any((p - q).length < .02 and any(q is l[-1] for g in (doorF, doorR, tailF) for l in g) and not any(p is l[-1] for g in (doorF, doorR, tailF) for l in g) for q in slow)] + [SLOW[-1]]
    def grooved(panel, gs, m, hint):
        """The panel with its shut lines: their floors dark."""
        flat = [[[V(panel.uv(p)) for p in l] for l in g] for g in gs]
        def within(q, poly):
            c = False
            for a, b in zip(poly, poly[1:] + poly[:1]):
                if (a.y > q.y) != (b.y > q.y) and q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x): c = not c
            return c
        def off(q, a, b):
            d = b - a; k = max(0, min(1, (q - a).dot(d) / max(d.dot(d), 1e-12))); return (a + d * k - q).length
        low = lambda c: V(hint) * GD if any(off(c, a, b) < 1e-4 for g in flat for a, b in zip(g[1], g[1][1:])) else V((0, 0, 0))
        for f in panel.cut([l for g in gs for l in g], low):
            c = sum((V(panel.uv(p)) for p in f), V((0, 0))) / 3
            s.face(f, DARK if any(within(c, g[0] + g[2][::-1]) for g in flat) else m, hint)
    sill = groove(whole, [(-.682, .300), (.200, .300), (.702, .300)], OUT_)
    i7, i2 = (next(i for i, p in enumerate(slow) if (p - q).length < 1e-6) for q in (cf[7], cf[2])); wide = lambda y: along([V(p) for p in WIDEST], y)
    grooved(Panel(YZ, slow[:i7 + 1] + [cf[8], LOW[1], LOW[0], V(CORNER), lip], [WIDEST[1:3]]), [], PAINT, OUT_)                                       # ahead of the wheel
    grooved(Panel(YZ, slow[i2:] + [WIDEST[-1], LOW[-1], LOW[-2]] + cr + cf[:2], [[wide(-.655), wide(.200), wide(.690)], [wide(1.530), wide(YT)]]), [doorF, doorR, tailF, sill], PAINT, OUT_)
    # ---- the top: bonnet, shoulders, rear deck
    foot = FOOT + [V(LOUV[2]) - V((0, 0, .030)), V(DECK[0])]
    def through(a, end):
        """A shut line on from the side, over the shoulder to the glasshouse."""
        e = [l[-1] for l in a]; e = e if e[0].y < e[2].y else e[::-1]; k = [top.on(.735, p.y) for p in e]; k[1] -= V((0, 0, GD)); m = [lerp(k[i], end, .85) for i in range(3)]
        d = V((0, GW / 2, 0)); m = [m[1] - d + V((0, 0, GD * .85)), m[1], m[1] + d + V((0, 0, GD * .85))]
        return tuple([e[i], k[i], m[i], end] for i in range(3))
    lines = [through(doorF, FOOT[3]), through(doorR, FOOT[8]), through(tailF, FOOT[9])]
    lid = ring(top, [(.432, -1.842), (.640, -1.808), (.652, -1.622), (.430, -1.622)], UP)
    boot = groove(top, [(.525, YT - .012), (.420, 1.240), (0, 1.240)], UP, (True, False))
    boot = tuple([q for q in l[:-1]] + [V((0, l[-1].y, l[-1].z))] for l in boot)
    deck = [V(DECK[0])] + sorted([l[-1] for l in boot], key=lambda p: p.y) + [V(p) for p in DECK[2:]]
    sup = []                                                                # the upper lip bends at the shut lines too
    for a, b in zip(SUP, SUP[1:]):
        sup.append(a); sup += [q for g in lines for q in sorted((l[1] for l in g), key=lambda p: p.y) if a.y < q.y <= b.y]
    marks = [q for g in lines for l in g for q in l[1:2]]
    sup = [p for p in sup if any(p is q for q in marks) or all((p - q).length > .03 for q in marks)] + [SUP[-1]]
    sup = [p for p in sup if p.y < cf[6].y - .03] + [cf[6]], [cf[3]] + [p for p in sup if p.y > cf[3].y + .03]
    t2 = Panel(XY, NOSE[:-1] + slow[:i7] + cf[:1:-1][1:] + slow[i2 + 1:] + [V((.45, YT, .768))] + deck[::-1] + foot[::-1] + [V(p) for p in BONNET[::-1]], [sup[0][1:], sup[1], CREASE])
    grooved(t2, lines + [lid, boot], PAINT, UP)
    # ---- the glasshouse: seals, frames, the openings' edges
    out = lambda p: V((p.x, p.y - .1, .35)) if p.y < .55 else V((1, .1, .3))
    lo, hi = opening(0); li, hu = opening(.022); R.li, R.hu = li, hu
    for k in range(END):
        glassy = k != PIL; c = out(lerp(FOOT[k], ROOF[k + 1], .5))
        s.face([FOOT[k], FOOT[k + 1], lo[k + 1], lo[k]], RUBBER if k < 6 and glassy else PAINT, c)
        s.face([hi[k], hi[k + 1], ROOF[k + 1], ROOF[k]], RUBBER if k < PIL else PAINT, c)
        if not glassy: s.face([lo[k], lo[k + 1], hi[k + 1], hi[k]], PAINT, c); continue
        s.face([lo[k], lo[k + 1], li[k + 1], li[k]], RUBBER, UP); s.face([hi[k], hi[k + 1], hu[k + 1], hu[k]], RUBBER, DOWN)
    for k, to in ((PIL, -1), (PIL + 1, 1), (END, -1)): s.face([lo[k], hi[k], hu[k], li[k]], RUBBER, (FOOT[k + to] - FOOT[k]))
    s.face([FOOT[END], FOOT[END + 1], ROOF[END + 1], ROOF[END], hi[END], lo[END]], PAINT, OUT_)
    # ---- the roof
    rp = Panel(XY, ROOF + [(.30, .580, 1.080), LOUV[0], (0, .28, HEIGHT), (0, -.06, 1.099)], [[(.25, -.02, 1.090), (.32, .30, 1.099), (.30, .580, 1.080)]]); R.roof = rp
    for f in rp.cut(): s.face(f, PAINT, UP)
    # ---- the engine cover: sail, frame, and the opening the slats stand in
    L = [V(p) for p in LOUV]; slope = Panel(XY, L)
    e = foot[-2]; s.face([FOOT[9], e, L[2], L[1]], PAINT, (1, 0, .6))
    s.face([L[2], L[3], V(DECK[0]), e], PAINT, BACK)
    n = V((0, .32, 1)).normalized(); o = [slope.on(0, .625), slope.on(.385, .625), slope.on(.560, 1.085), slope.on(0, 1.095)]; d = [p - n * .035 for p in o]
    r1 = V((.30, .580, 1.080)); s.face([L[0], r1, L[1], o[1], o[0]], PAINT, n); s.face([L[1], L[2], o[2], o[1]], PAINT, n); s.face([L[2], L[3], o[3], o[2]], PAINT, n)
    s.face(d, DARK, n); s.face([o[0], o[1], d[1], d[0]], DARK, BACK); s.face([o[1], o[2], d[2], d[1]], DARK, (-1, 0, 0)); s.face([o[2], o[3], d[3], d[2]], DARK, AHEAD)
    R.slat = (o, n)
    # ---- the nose: a thin painted edge, the lamps' panel, the intake, a painted lower lip
    N = [V(p) for p in NOSE]; E = [V((p.x * .995, p.y + .016, .422)) for p in N[:-1]] + [lip]
    F = [V((0, -1.887, .300)), V((.375, -1.866, .300)), V((.580, -1.824, .302)), V(CORNER)]; G = [V((0, -1.835, .215)), V((.375, -1.815, .215)), V((.580, -1.770, .235)), V(LOWER[0])]
    s.strip(N, E, PAINT, AHEAD); s.strip(E[1:], F[1:], DARK, (0, -1, -.4)); s.strip(F[1:], G[1:], PAINT, (0, -1, -.5))
    dp = V((0, .10, 0)); mouth = [E[0], E[1], F[1], G[1], G[0]]; inner = [p + dp + V((0, 0, .02 if i > 2 else 0)) for i, p in enumerate(mouth)]
    s.face(inner, DARK, AHEAD); s.face([mouth[0], mouth[1], inner[1], inner[0]], DARK, DOWN); s.face([mouth[1], mouth[2], mouth[3], inner[3], inner[2], inner[1]], DARK, (-1, 0, 0)); s.face([mouth[3], mouth[4], inner[4], inner[3]], DARK, UP)
    R.lampface = lambda x, t: lerp(*[next(lerp(a, b, (x - a.x) / (b.x - a.x)) for a, b in zip(l[1:], l[2:]) if a.x <= x <= b.x + 1e-6) for l in (E, F)], t)
    # ---- the tail: upright, the plate's recess under it, then slanting in
    a, a1, b, c = V((.490, YT, .455)), V((.445, YT, .550)), V((.350, YT, .605)), V((0, YT, .612)); a2, c2, l2 = V((.400, 1.600, .355)), V((0, 1.600, .360)), V(LOWER[-2])
    s.face([DECK[-1], (.45, YT, .768), SUP[-1], SLOW[-1], WIDEST[-1], LOWER[-1], a, a1, b, c], PAINT, BACK)
    s.face([c, b, a2, c2], PAINT, (0, 1, -.6)); s.face([b, a1, a2], PAINT, (-1, .3, -.3)); s.face([a1, a, a2], PAINT, (-1, .3, 0)); s.face([a, LOWER[-1], l2, a2], PAINT, (0, 1, -.6)); R.recess = (lerp(c, c2, .5), (c2 - c).cross(V((1, 0, 0))))
    h = lambda q: V((X_IN, q.y, q.z))
    # ---- the front wings' blisters and the rear arches: a lip outside the tyre, faired into the body
    def flare(A, xs, inn, bulge):
        O = [V((x, p.y, p.z)) for x, p in zip(xs, A)]; M = []
        for i in range(len(A)):
            n = V((.6, 0, .8)) if inn[i].z > .60 else V((1, 0, 0)); M.append(lerp(O[i], inn[i], .5) + n * bulge[i])
        c0 = sum(O, V()) / len(O); hint = lambda p: V((.8, (p.y - c0.y) * .6, (p.z - .3) * 1.5 + .1))
        s.strip(O, M, PAINT, hint); s.strip(M, inn, PAINT, hint)
        I = [h(p) for p in A]; ins = lambda p: V((0, c0.y - p.y, .25 - p.z))             # the housing, from the lip to the inner wall
        I = [I[i] if i in (0, len(A) - 1) else c0 + (p - c0) * 1.12 for i, p in enumerate(I)]; I = [V((X_IN, p.y, p.z)) for p in I]      # wider than the lip, so that its corners stay out of sight
        s.face(I[::2], DARK, OUT_)
        for i in range(0, len(A) - 1, 2): s.face([O[i], O[i + 1], I[i]], DARK, ins(O[i])); s.face([O[i + 1], O[i + 2], I[i + 2]], DARK, ins(O[i + 2])); s.face([O[i + 1], I[i + 2], I[i]], DARK, ins(O[i + 1]))
        return [O[0], M[0], inn[0]], [inn[-1], M[-1], O[-1]]
    f0, f8 = flare(af, [.802, .816, .840, .857, .862, .852, .822, .782, .762], cf, [.004, .014, .024, .034, .040, .036, .026, .012, .002])
    r0, r8 = flare(ar, [.790, .815, .849, .873, WIDTH / 2, .873, .855, .835, .806], cr, [.002, .008, .016, .022, .022, .022, .016, .008, .002])
    # ---- the underside and the wheel housings
    s.face(G + [LOWER[1]] + f8 + [h(af[-1]), V((0, af[-1].y, .23))], DARK, DOWN)
    sole = V((0, -.7527, .163)); s.face([V((0, af[-1].y, .23)), h(af[-1]), h(af[0]), sole], DARK, DOWN)          # (two pieces, each about flat: the cabin's floor lies close above)
    s.face([sole, h(af[0])] + f0 + r8 + [h(ar[-1]), V((0, .7646, .16))], DARK, DOWN)
    s.face([V((0, .7646, .16)), h(ar[-1]), h(ar[0])] + r0 + [l2, a2, c2], DARK, DOWN)
    return s.mirrored(), R

def slab4(d, p, n, proud, sink, m, m_top=None):
    """A slab on four given corners."""
    n = V(n).normalized(); d.prism([V(q) for q in p], n, -sink, proud, m, m_top)

def details(R):
    d = Part()
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        nl = f(V((.15, -1, -.55)))                                          # front lamps: the clear one inside, the turn light at the corner
        for x0, x1, m in ((.428, .572, "lamp"), (.584, .700, "amber")): slab4(d, [f(R.lampface(x, t)) for x, t in ((x0, .95), (x1, .95), (x1, .08), (x0, .08))], nl, .016, .02, DARK, m)
        c = V((sg * .600, YT, .635)); ring8 = lambda r: [c + V((math.cos(a), 0, math.sin(a))) * r for a in [2 * math.pi * i / 8 for i in range(8)]]
        d.prism(ring8(.112), BACK, -.01, .011, DARK); o = ring8(.084)       # tail lamps: round, in a black ring; the upper half is the turn light
        d.prism(o[:5], BACK, 0, .018, "amber"); d.prism(o[4:] + o[:1], BACK, 0, .018, "red")
        d.slab((sg * .410, YT, .645), BACK, (1, 0, 0), .125, .058, .015, .01, "lamp")
        p = R.side(.295, .705); d.slab(f(p), f(V((1, 0, .2))), (0, 1, 0), .125, .055, .015, .012, DARK)        # door handle
        p = R.side(-1.560, .472); d.slab(f(p), f(V((1, -.12, 0))), (0, 1, 0), .085, .026, .015, .012, "amber")  # side repeater
        for y, z in ((-.652, .440), (.672, .420)): d.slab(f(R.side(y, z)), f(V((1, 0, 0))), (0, 1, 0), .030, .095, .022, .012, DARK)      # the covers' latches
        v = [(.560, .690, .965), (.630, .690, .908), (.644, .850, .893)]    # the air vent in the sail
        nv = f((V(v[1]) - V(v[0])).cross(V(v[2]) - V(v[0]))); nv = nv if nv.x * sg > 0 else -nv
        d.prism([f(V(q)) for q in v], nv, -.02, .006, DARK)
        # mirrors: a stalk on the door, a black head, its glass to the rear
        b = f(R.top.on(.690, -.330)); hd = b + V((sg * .045, .010, .118))
        d.prism([b + V((-.016, -.02, 0)), b + V((.016, -.02, 0)), b + V((.016, .02, 0)), b + V((-.016, .02, 0))], hd - b, -.015, .085, DARK)
        d.slab(hd, BACK, (1, 0, 0), .150, .095, .022, .030, DARK, "c_9EADBD")
    o, n = R.slat; w = lambda t: lerp(o[1], o[2], t)                         # the engine cover's slats, each lifted at its lower edge
    for i in range(5):
        a, b = w(i / 5 + .01), w((i + .80) / 5); q = [mx(a) - n * .012, a - n * .012, b + n * .010, mx(b) + n * .010]
        d.prism(q, newell([V(p) for p in q]) * (1 if newell([V(p) for p in q]).z > 0 else -1), -.012, .004, DARK)
    for i in range(6):                                                      # the bonnet's louvres
        y = -1.687 + .087 * i; p = R.top.on(.17, y); q = R.top.on(.17, y + .03); d.slab(V((0, y, R.top.on(0, y).z - .001)), V((0, -(q.z - p.z), .03)), (1, 0, 0), .75, .026, .003, .012, DARK)
    d.slab((0, -1.852, .270), (0, -1, -.45), (1, 0, 0), .752, .040, .006, .020, DARK)        # a bar across the intake carries the plate
    d.slab((0, -1.852, .270), (0, -1, -.45), (1, 0, 0), .330, .085, .018, .004, "plate")
    c, nn = R.recess; nn = V(nn); nn = nn if nn.y > 0 else -nn; d.slab(c, nn, (1, 0, 0), .400, .115, .012, .012, "plate")
    # one wiper, at rest along the screen's foot on the passenger's side, bent as the screen is (where the real one rests: not found)
    q = [mx(glasshouse_at(k, .09)) for k in (0, 1, 2)]
    for k in (0, 1):
        nw = newell([mx(FOOT[k]), mx(FOOT[k + 1]), mx(ROOF[k + 1]), mx(ROOF[k])]); nw = nw if nw.z > 0 else -nw
        d.slab(lerp(q[k], q[k + 1], .5), nw, q[k + 1] - q[k], (q[k + 1] - q[k]).length, .022, .014, .012, DARK)
    # the silencer across the tail and its two pipes: what gives way, a node of its own (002)
    d.prism([(-.42, 1.560 + .062 * math.cos(t), .268 + .062 * math.sin(t)) for t in [math.pi * i / 3 for i in range(6)]], (1, 0, 0), 0, .84, DARK)
    for sg in (1, -1): d.prism([(sg * .300 + .027 * math.cos(t), 1.590, .262 + .027 * math.sin(t)) for t in [math.pi * i / 3 for i in range(6)]], BACK, 0, .120, "chrome")
    return d

def glass():
    """The visor and the two side panes: closed, 6 mm thick, 1 cm behind the skin, each ending on its frame."""
    s = Skin(); (a, b), (a2, b2) = opening(.010), opening(.016)
    for ks in (range(0, PIL + 1), range(PIL + 1, END + 1)):
        ks = list(ks); g = lambda l: [l[k] for k in ks]; A, B, A2, B2 = g(a), g(b), g(a2), g(b2); out = lambda p: V((p.x, p.y - .1, .35))
        s.strip(A, B, "glass", out); s.strip(A2, B2, "glass", lambda p: -out(p))
        s.strip(A, A2, "glass", DOWN); s.strip(B, B2, "glass", UP)
        for i, to in ((0, 1), (-1, -2)):
            if ks[i]: s.face([A[i], B[i], B2[i], A2[i]], "glass", A[i] - A[to])
    return s.mirrored()

def wheel(side):
    """A 12-sided tyre with a chamfered shoulder; the car's own disc: dished, five dark openings between five broad spokes."""
    w, r, rf = WW, RW, .186; n = 12; vs = []; fs = []
    prof = [(-w, r), (w - .026, r), (w, r - .034), (w - .006, rf)]
    for i in range(n):
        a = 2 * math.pi * (i + .5) / n; vs += [(side * x, q * math.cos(a), q * math.sin(a)) for x, q in prof]
    hub = w - .030; vs.append((side * hub, 0, 0)); c = 4 * n
    for i in range(n):
        a, b = 4 * i, 4 * ((i + 1) % n); fs += [([a + j, b + j, b + j + 1, a + j + 1], "tyre") for j in range(3)] + [([a + 3, b + 3, c], HUB)]
    fs.append(([4 * i for i in range(n)], "tyre"))
    p = Part().add(vs, fs, "tyre")
    x = lambda q: side * (lerp(hub, w - .006, q / (rf * math.cos(math.pi / n))) + .003)
    for i in range(5):                                                      # (flat marks in the dish, told apart by colour)
        m = 2 * math.pi * i / 5 + math.pi / 2; q = [(.066, m), (.152, m + .36), (.152, m - .36)]
        p.add([(x(r_), r_ * math.cos(t), r_ * math.sin(t)) for r_, t in q], [[0, 1, 2]], DARK)
    return p

# ------------------------------------------------------------------ the cabin (its sizes are estimates)
DX, ZF = .34, .19                           # the driver sits here; the floor
WALL = .725
HUBC = V((DX, -.225, .690))                 # the steering wheel's hub
DN = V((0, .13, .035)).normalized(); DUP = V((0, -.035, .13)).normalized()      # the dials' panel looks at the driver
DC = V((.345, -.375, .690))
DIALS = {"needle_revs": .020, "needle_speed": -.110}                            # seen through the wheel, the speedometer towards the car's middle
TOPS = {"needle_revs": 9, "needle_speed": 10}                                    # marks: every 1000 rpm of 9000, every 25 km/h of 250

def lining(R):
    s = Skin()
    low = [V((p.x * .955, lerp(p.y, 0, .035), p.z - .040)) for p in FOOT]; top = [V((p.x * .95, lerp(p.y, .1, .04), p.z - .028)) for p in ROOF]
    low[-1].y = top[-1].y = .560
    s.strip(low[:END + 1], R.li, LINING, IN); s.strip(R.hu, top[:END + 1], LINING, IN)
    s.face([R.li[PIL], R.li[PIL + 1], R.hu[PIL + 1], R.hu[PIL]], LINING, IN(R.li[PIL])); s.face([low[END], low[-1], top[-1], top[END], R.hu[END], R.li[END]], LINING, (-1, 0, -.3))
    s.face(top + [V((0, .560, 1.058)), V((0, .28, 1.084)), V((0, -.05, 1.070))], LINING, DOWN)
    b = V((WALL, -.72, .640)); d = V((WALL, .560, .640)); s.face([b] + low[PIL:] + [d], LINING, (-1, 0, -.2))
    e, g = V((WALL, -.72, ZF)), V((WALL, .560, ZF)); s.face([b, d, g, e], LINING, (-1, 0, 0))
    s.face([V((0, .560, 1.058)), top[-1], low[-1], d, g, V((0, .560, ZF))], LINING, AHEAD)
    xi = .478; yb = -.90
    s.face([b, e, V((xi, -.72, ZF)), V((xi, -.72, .640))], LINING, BACK)
    s.face([V((xi, -.72, ZF)), V((xi, yb, ZF)), V((xi, yb, .62)), V((xi, -.72, .640))], LINING, (-1, 0, 0)); s.face([V((0, yb, ZF)), V((xi, yb, ZF)), V((xi, yb, .62)), V((0, yb, .62))], LINING, BACK)
    s.face([V((0, yb, ZF)), V((xi, yb, ZF)), V((xi, -.72, ZF)), e, g, V((0, .560, ZF))], CARPET, UP)
    s.face(low[:PIL + 1] + [V((low[PIL].x, -.440, low[PIL].z)), V((0, -.440, .750))], HARD, UP)       # the shelf under the screen
    return s.mirrored()

def furniture():
    c = Part()
    sp = [(-.27, ZF - .01), (.25, ZF - .01), (.548, .865), (.500, .900), (.245, .365), (.15, .275), (-.25, .335)]
    for x in (DX, -DX):                                                     # two buckets, narrower towards the head
        k = len(c.v); c.prism_x(sp, x - .225, x + .225, SUEDE)
        for v in c.v[k:]: v.x = x + (v.x - x) * (.62 if v.z > .8 else 1)
    c.prism_x([(-.50, .565), (-.420, .565), (-.400, .620), (-.428, .752), (-.50, .752)], -.60, .60, HARD)                    # the dashboard
    c.prism_x([(-.45, .60), (-.368, .60), (-.414, .775), (-.45, .775)], .135, .612, HARD)                                    # the dials' box
    c.box((-.085, -.70, ZF - .01), (.085, .52, ZF + .10), CARPET)                                                            # tunnel
    c.prism([(.04, .06, ZF + .09), (.075, .06, ZF + .09), (.075, .085, ZF + .09), (.04, .085, ZF + .09)], (0, -1, .35), 0, .20, HARD)       # handbrake
    P = lambda sx, t, h=0.0: DC + V((sx, 0, 0)) + DUP * t + DN * h
    def mark(pts, m):                                                       # a flat mark on a dial, facing the driver
        pts = [V(q) for q in pts]; c.add(pts if newell(pts).dot(DN) > 0 else pts[::-1], [list(range(len(pts)))], m)
    def poly(cx, cz, r, k, h, m): mark([P(cx + r * math.cos(a), cz + r * math.sin(a), h) for a in [2 * math.pi * (i + .5) / k for i in range(k)]], m)
    def ray(cx, deg, r0, r1, hw, m):                                        # deg clockwise from straight up, as the driver sees it
        a = math.radians(deg); dd = V((-math.sin(a), math.cos(a))); p = V((dd.y, -dd.x))
        mark([P(cx + dd.x * r + p.x * w, dd.y * r + p.y * w, .0095) for r, w in ((r0, -hw), (r0, hw), (r1, hw), (r1, -hw))], m)
    c.slab(DC + V((.0325, 0, 0)), DN, (1, 0, 0), .455, .145, .005, .022, ALLOY)
    for name, cx in DIALS.items():
        poly(cx, 0, .060, 8, .0065, DIALC); k = TOPS[name]
        for i in range(k + 1): ray(cx, -135 + 270 / k * i, .040, .054, .003, "red" if name == "needle_revs" and i >= 8 else "white")
    for cx, cz in ((.230, .034), (.170, .034), (.110, .034), (.200, -.036), (.140, -.036)): poly(cx, cz, .026, 6, .0065, DIALC)
    for x, w in ((.420, .055), (.315, .055), (.225, .045)): c.slab((x, -.845, .325), (0, 1, .35), (1, 0, 0), w, .075, .008, .012, DARK)     # pedals, well towards the middle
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
    o = to_obj(name, part) if isinstance(part, Part) else part.obj(name)
    me = finish(o, angle=angle); bpy.data.objects.remove(o); me.name = name; return me
def facing(me, want):
    """Open flat faces (marks) turned to where they are to be seen from."""
    bm = bmesh.new(); bm.from_mesh(me); bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if all(e.is_boundary for e in f.edges) and f.normal.dot(V(want)) < 0]); bm.to_mesh(me); bm.free()

def needle(name, root):
    """Origin on the dial's axis at its face; local -Y at the driver, local Z up the face; written straight up."""
    p = Part(); out = [(-.004, -.012), (.004, -.012), (.0015, .050), (-.0015, .050)]
    p.add([(x, -.004, z) for x, z in out] + [(x, -.007, z) for x, z in out], [[0, 1, 2, 3], [7, 6, 5, 4]] + [[i, 4 + i, 4 + (i + 1) % 4, (i + 1) % 4] for i in range(4)], "amber")
    x = (-DN).cross(DUP); return node(name, part_mesh(name, p), root, (x, -DN, DUP), DC + V((DIALS[name], 0, 0)) + DN * .0075)
def steering_wheel(root):
    """Origin at the hub; rim in local XZ, 0.35 across; the column along local +Y, away from the driver."""
    p = Part(); n = 12; s = .013; r = .175 - s; vs = []; fs = []
    for i in range(n):
        a = 2 * math.pi * i / n; cx, cz = math.cos(a), math.sin(a)
        vs += [((r + s) * cx, 0, (r + s) * cz), (r * cx, -s, r * cz), ((r - s) * cx, 0, (r - s) * cz), (r * cx, s, r * cz)]
    for i in range(n):
        for j in range(4): fs.append([4 * i + j, 4 * i + (j + 1) % 4, 4 * ((i + 1) % n) + (j + 1) % 4, 4 * ((i + 1) % n) + j])
    p.add(vs, fs, HARD)
    for a in (-15, 195, 270):                                               # three spokes, the dials between them
        t = math.radians(a); u = V((math.cos(t), 0, math.sin(t))); p.slab(u * (r + .03) / 2 + V((0, .010, 0)), (0, -1, 0), u, r - .03, .030, .008, .006, ALLOY)
    p.disc((0, .010, 0), (0, -1, 0), (1, 0, 0), .032, 8, .026, .010, HARD); p.box((-.022, .012, -.022), (.022, .175, .022), HARD)
    t = math.radians(22); y = V((0, -math.cos(t), -math.sin(t))); x = V((-1, 0, 0)); z = x.cross(y)
    return node("steering_wheel", part_mesh("steering_wheel", p), root, (x, y, z), HUBC)
def gear_lever(root):
    """Origin at its pivot on the tunnel; written standing in neutral along local Z."""
    p = Part(); p.box((-.009, -.009, 0), (.009, .009, .16), HARD); p.box((-.020, -.020, .15), (.020, .020, .215), "c_9A5A24")
    t = math.radians(8); y = V((0, math.cos(t), -math.sin(t))); x = V((1, 0, 0)); z = x.cross(y)
    return node("gear_lever", part_mesh("gear_lever", p), root, (x, y, z), V((.030, -.200, ZF + .10)))
EYE = V((DX, .235, .862))
def camera(root):
    cd = bpy.data.cameras.new("camera_forward"); cd.sensor_fit = "VERTICAL"; cd.angle_y = math.radians(75); cd.clip_start = .05
    o = bpy.data.objects.new("camera_forward", cd); root.users_collection[0].objects.link(o); o.parent = root
    t = math.radians(5); z = V((0, math.cos(t), math.sin(t))); x = V((-1, 0, 0)); y = z.cross(x); m = Matrix.Identity(4)
    for i, col in enumerate((x, y, z)):
        for j in range(3): m[j][i] = col[j]
    for j in range(3): m[j][3] = EYE[j]
    o.matrix_world = m; return o

def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if SRC != "-":                                                          # the shared colours as the game writes them
        bpy.ops.import_scene.gltf(filepath=SRC)
        for o in list(bpy.data.objects): bpy.data.objects.remove(o)
        for m in list(bpy.data.materials):
            if m.name.startswith("paint_") or m.name.startswith("c_"): bpy.data.materials.remove(m)
            else: m.use_backface_culling = True
        if "paint" in bpy.data.materials: bpy.data.materials["paint"].node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*NEW_MATS["paint"][0], 1)
    sc = bpy.context.scene; ob = bpy.data.objects
    root = bpy.data.objects.new(CAR, None); sc.collection.objects.link(root)
    def fixed(name, me):
        o = bpy.data.objects.new(name, me); sc.collection.objects.link(o); o.parent = root; me.name = name; return o
    skin, R = body(); so = skin.obj("skin"); shell = finish(so); t = bpy.data.objects.new("t", shell); print("OUT shell alone:", checks(t)); bpy.data.objects.remove(t)
    det = details(R); nb = finish(so, det); bpy.data.objects.remove(so); fixed("body", nb)
    fixed("glass", part_mesh("glass", glass()))
    fu = to_obj("n", furniture()); facing(fu.data, DN); fm = finish(fu); bpy.data.objects.remove(fu); nl = part_mesh("lining", lining(R)); print("OUT cabin: furniture %d, lining %d" % (len(fm.polygons), len(nl.polygons)))
    fixed("cabin", joined(fm, nl))
    for side, names in ((1, ("wheel_fl", "wheel_rl")), (-1, ("wheel_fr", "wheel_rr"))):
        w = to_obj("w", wheel(side)); facing(w.data, (side, 0, 0)); wm = finish(w, angle=40); bpy.data.objects.remove(w); wm.name = "wheel_l" if side > 0 else "wheel_r"
        for n in names:
            x, back, up, dy, dz = WHEELS[n]; o = bpy.data.objects.new(n, wm); sc.collection.objects.link(o); o.parent = root; o.location = (x, back, up)
            o.rotation_mode = "QUATERNION"; o.rotation_quaternion = V((1, 0, 0)).rotation_difference(V((1, dy, dz)))
    needle("needle_speed", root); needle("needle_revs", root); steering_wheel(root); gear_lever(root); camera(root)
    bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True); bpy.context.view_layer.update()
    loose = lambda q: abs(q.x) > .60 and -.42 < q.y < -.26 and q.z > .79     # the mirrors
    P = [o.matrix_world @ v.co for o in (ob[n] for n in ("body", "wheel_fl", "wheel_rr")) for v in o.data.vertices]; P = [q for q in P if not loose(q)]
    print("OUT size: length %.3f (%.3f to %.3f), width %.3f, height %.3f; wanted %.3f, %.3f, %.3f" % (max(q.y for q in P) - min(q.y for q in P), min(q.y for q in P), max(q.y for q in P), 2 * max(q.x for q in P), max(q.z for q in P), LENGTH, WIDTH, HEIGHT))
    cnt = {}
    for q in ob["body"].data.polygons: k = ob["body"].data.materials[q.material_index].name; cnt[k] = cnt.get(k, 0) + 1
    print("OUT body by material:", cnt)
    for n in ("body", "glass", "cabin", "wheel_fl", "steering_wheel", "needle_speed", "gear_lever"): print("OUT %-14s %s" % (n, checks(ob[n])))
    print("OUT materials:", sorted(m.name for m in bpy.data.materials if m.users))
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, CAR + ".blend"))
    if REN != "-":
        sun = rig()
        VIEWS.clear(); VIEWS.update({"front": ((-4.0, -5.4, 2.1), (0, -.1, .50), 56, -130), "rear": ((4.0, 5.4, 2.1), (0, -.1, .50), 56, 55),
            "side": ((-13.0, -.12, .9), (0, -.12, .56), 120, -150), "nose": ((0, -13, .9), (0, 0, .56), 190, -150), "tail": ((0, 13, .9), (0, 0, .56), 190, 40),
            "low": ((-2.7, -4.2, .8), (0, -.3, .50), 42, -130), "high": ((2.4, -3.6, 3.6), (0, -.1, .4), 48, -40), "wheel": ((-2.6, -2.0, .55), (-.7, -1.09, .34), 90, -150)})
        for v in VIEWS: shoot(v, os.path.join(REN, "%s.png" % v), sun)
        sc.camera = ob["camera_forward"]; sc.render.resolution_x, sc.render.resolution_y = 960, 540; sc.render.filepath = os.path.join(REN, "eye.png"); bpy.ops.render.render(write_still=True)
main()
