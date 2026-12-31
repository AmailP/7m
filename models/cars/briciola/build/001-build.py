# La Briciola, the small saloon: a very small two-door saloon of 1964 with its wheels at the corners, an original low-poly shape.
# Run:  blender -b --python-exit-code 1 --python models/cars/briciola/build/001-build.py -- models/cars/paciosa/start.glb target/models/briciola <render folder or ->
# La Paciosa's starting file gives the shared materials, no shape.
# TRIMMED for the parked budget as la Lepre is: `simplify` leaves out the shell's corners that change its shape by under 12 mm (a shut line's: 5); the
#   room's lining is the cabin's; what only the driven car shows is `cabin_2`; each pane is a sheet; the mirror is a node of its own.
# Axes: nose to -Y, Z up, metres, +X the car's left (the driver's side).
# Origin: on the ground under the body's middle, 0.016 m behind the middle of the wheelbase (002 says so to the game).
#
# Figures and their basis: README.md, "The measurements". ASSUMED: wall, housings, the whole cabin, the dial's scale (200 km/h),
#   the steering wheel 0.40 across, the driver's eye, the exhaust's and the mirror's places, the colours (by eye).
import sys, os, math
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "helpers.py")).read())
from mathutils import Matrix, geometry
from mathutils.bvhtree import BVHTree

CAR = "briciola"
T = .030                       # wall of the shell
G = .010                       # groove
YF, YR = -1.034, 1.002         # wheel centres
RW, WW = .246, .0725           # tyre radius, half section
RA, ZA = .295, .255            # arch radius, its middle's height
# The wheels at rest, seen from this model (left, back, up), and how far the left end of each axle lies back and up of its right one,
# over a metre: the car simulated at rest with its driver, on `assets/cars/briciola/car.ron` (camber +2 and +1 degrees, top out; a little
# toe-out in front, toe-in behind).
WHEELS = {"wheel_fl": (.60351, -1.03397, .22821, .00218, -.03494), "wheel_fr": (-.60344, -1.03400, .22777, -.00216, .03532),
          "wheel_rl": (.58800, 1.00203, .23330, -.00435, -.01747), "wheel_rr": (-.58801, 1.00202, .23323, .00439, .01735)}
X_IN = {YF: .391, YR: .43}     # inner wall of the wheel housings; the front one clears the tyre by 1 cm at full lock (33.1 degrees on the inner
                               # wheel, turned about the steering axis of `car.ron`)
ZF = .245                      # cabin floor
YN, YT = -1.527, 1.527         # bumper faces
HUB, ROOF = "c_D9D9D4", "c_EDEADD"
def lin(c): return ((c + .055) / 1.055) ** 2.4 if c > .04045 else c / 12.92
SEAT, HARD, FACE, DIALC, GREY = "c_6E6A62", "c_161618", "c_060608", "c_1A1A1B", "c_9A9C98"
PAINTC = tuple(lin(c) for c in (.62, .12, .11))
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

GONE = "in_the_skin"            # faces sunk in the skin, seen from nowhere: they close their solid while it is built, then go (rule 6)
NEW_MATS[GONE] = ((1, 0, 1), 0, .5)
class Proud(Part):
    """Parts that stand on the skin."""
    whole = False               # set for a part whose back is seen through the glass
    def prism(s, outline, n, d0, d1, m, m_top=None):
        k = len(s.f); Part.prism(s, outline, n, d0, d1, m, m_top)
        if d0 < 0 and not s.whole: s.f[k + 1] = (s.f[k + 1][0], GONE)
        return s

# ------------------------------------------------------------------ the hull's rings
# half ring: 0 bottom centre, 1 sill, 2 widest, 3 shoulder's foot, 4 waist (the wing's outer top), 5 gutter's foot (the wing's top),
# 6 gutter (the bonnet's side line), 7 roof or bonnet between, 8 top centre. A ring's points have a station each: the screen, the
# rear window and the car's corners are round in plan.
def rings():
    R = NS()
    def ring(y, *p):                        # each point (x, z), or (x, y, z) where it leaves the ring's own station
        return [V((q[0], y, q[1])) if len(q) == 2 else V(q) for q in p]
    R.n0 = ring(-1.440, (0, .240), (.500, .240), (.575, .500), (.585, .640), (.560, .706), (.500, .732), (.360, .738), (.200, .743), (0, .743))
    R.n1 = ring(-1.385, (0, .225), (.585, .235), (.640, .520), (.636, .655), (.604, .728), (.525, .758), (.368, .760), (.200, .764), (0, .764))
    R.n2 = ring(-1.250, (0, .220), (.625, .240), (.676, .560), (.666, .672), (.630, .752), (.545, .783), (.395, .786), (.215, .796), (0, .797))
    R.b1 = ring(YF, (0, .215), (.640, .245), (.688, .595), (.675, .690), (.637, .769), (.560, .803), (.435, .813), (.230, .838), (0, .841))
    R.s1 = ring(-.800, (0, .215), (.642, .245), (.690, .600), (.677, .700), (.637, .782), (.575, .820), (.478, .838), (.240, .864), (0, .872))
    a, b, c = V((.588, -.628, .857)), V((.300, -.720, .910)), V((.270, -.490, 1.250))      # the screen: a flat middle, a flat facet each side
    m = (b - a).cross(c - a); y = lambda x, z: a.y - ((x - a.x) * m.x + (z - a.z) * m.z) / m.y
    R.s2 = ring(-.625, (0, .215), (.642, .245), (.690, .600), (.677, .700), (.607, .830), (a.x, a.y, a.z), (a.x, a.y, a.z), (b.x, b.y, b.z), (0, b.y, b.z))
    side = lambda x5: ((.642, .245), (.690, .600), (.677, .700), (.603, .830), (x5, 1.205))
    R.ra = ring(-.400, (0, .215), *side(.532), (.508, y(.508, 1.232), 1.232), (c.x, c.y, c.z), (0, c.y, c.z))
    R.r1 = ring(-.270, (0, .215), *side(.535), (.512, 1.234), (.370, -.340, 1.295), (0, -.360, 1.306))
    R.r2 = ring(.060, (0, .215), *side(.537), (.514, 1.238), (.400, 1.323), (0, 1.346))
    R.r3 = ring(.600, (0, .215), *side(.536), (.512, 1.238), (.400, 1.315), (0, 1.337))
    R.r4 = ring(.860, (0, .218), (.640, .247), (.686, .600), (.672, .700), (.599, .830), (.529, 1.205), (.504, 1.234), (.405, .905, 1.289), (0, .930, 1.300))
    R.r5 = ring(.955, (0, .220), (.638, .248), (.683, .600), (.669, .699), (.595, .830), (.505, 1.200), (.482, .975, 1.224), (.455, 1.068, 1.230), (0, 1.068, 1.230))
    R.t1 = ring(1.110, (0, .224), (.630, .252), (.674, .595), (.660, .695), (.583, .829), (.562, 1.128, .850), (.560, 1.130, .852), (.490, 1.328, .880), (0, 1.328, .880))
    R.t2 = ring(1.300, (0, .235), (.610, .260), (.652, .585), (.640, .680), (.594, .768), (.545, 1.330, .815), (.520, 1.345, .830), (.470, 1.392, .823), (0, 1.392, .823))
    R.t3 = ring(1.415, (0, .250), (.560, .275), (.602, .570), (.590, .660), (.560, .728), (.520, 1.425, .764), (.490, 1.430, .776), (.450, 1.436, .777), (0, 1.436, .777))
    R.t4 = ring(1.476, (0, .285), (.490, .285), (.525, .555), (.515, .635), (.495, .672), (.470, .690), (.455, .694), (.430, .696), (0, .696))
    R.all = [R.n0, R.n1, R.n2, R.b1, R.s1, R.s2, R.ra, R.r1, R.r2, R.r3, R.r4, R.r5, R.t1, R.t2, R.t3, R.t4]
    return R

def out_n(pts, hint):
    n = newell([V(p) for p in pts]); return n if n.dot(V(hint)) > 0 else -n
def arch_line(y, g=0.0):                    # eight even steps, from the rear foot over the top to the front foot
    r = RA + g; return [(y + r * math.cos(math.pi * i / 8), ZA + r * math.sin(math.pi * i / 8)) for i in range(9)]
def arch_cut(y):
    """What cuts a wheel housing out of the hull, behind the lip, which hides the skin's own edge."""
    at = arch_line(y, .020)[::2]
    return [(at[0][0], -.2)] + at + [(at[-1][0], -.2)]

RUBBER_IN = "frame_behind"      # the window frames behind their panes, while the shell is built: RUBBER in the file
NEW_MATS[RUBBER_IN] = (tuple(lin(int(RUBBER[i:i + 2], 16) / 255) for i in (2, 4, 6)), 0, .5)
def frame_behind(o, opening, n):
    """The frame of one window parted at its pane: what lies behind it is seen through the glass alone. The pane may be bent."""
    me = o.data; names = [m.name for m in me.materials]; old = names.index(RUBBER)
    if RUBBER_IN not in names: me.materials.append(mat(RUBBER_IN)); names.append(RUBBER_IN)
    new = names.index(RUBBER_IN)
    bm = bmesh.new(); bm.from_mesh(me)
    for i in range(len(opening)):
        a, c = opening[i - 1], opening[i]; e = (c - a).normalized(); s = n.cross(e).normalized(); at = a - n * .010; up = s.cross(e)
        if up.dot(n) < 0: up = -up
        lo, hi = sorted((a.dot(e), c.dot(e)))
        mine = lambda f: f.material_index == old and all(abs((v.co - a).dot(s)) < 1e-4 for v in f.verts) and abs(f.normal.dot(s)) > .99
        within = lambda f: all(lo - .12 < v.co.dot(e) < hi + .12 for v in f.verts)
        fs = [f for f in bm.faces if mine(f) and within(f)]
        g = set(fs) | {x for f in fs for x in f.edges} | {v for f in fs for v in f.verts}
        if g: bmesh.ops.bisect_plane(bm, geom=list(g), plane_co=at, plane_no=up)
        for f in bm.faces:
            if mine(f) and within(f) and (f.calc_center_median() - at).dot(up) < 0: f.material_index = new
    bm.to_mesh(me); bm.free()

def body():
    R = rings(); wins = {}
    b = to_obj("body_new", Part().loft([full(r) for r in R.all], PAINT), True)
    skin = BVHTree.FromPolygons([v.co.copy() for v in b.data.vertices], [list(q.vertices) for q in b.data.polygons])
    def hit(o, d):
        p, n, _, _ = skin.ray_cast(V(o), V(d))
        if p is None: raise ValueError("no skin from %s" % (o,))
        return p, (n if n.dot(V(d)) < 0 else -n)
    side = lambda y, z: hit((2, y, z), (-1, 0, 0))
    above = lambda x, y: hit((x, y, 3), (0, 0, -1))
    ahead = lambda x, z: hit((x, -3, z), (0, 1, 0))
    behind = lambda x, z: hit((x, 3, z), (0, -1, 0))
    a = Part()
    for y in (YF, YR): a.prism_x(arch_cut(y), X_IN[y], .95, DARK); a.prism_x(arch_cut(y), -.95, -X_IN[y], DARK)
    boolean(b, a)
    # the room inside: the hull's rings moved inward
    def inner(r, dy, dz=0.0, low=None):     # `low`: the station of the points under the waist, where the ring's top is far from it
        q = [V((0, 0, ZF)), V((.610, 0, ZF)), V((r[3].x - T, 0, r[3].z)), r[4] - V((T, 0, 0)), r[5] - V((T, 0, .5 * T)), r[6] - V((.8 * T, 0, .8 * T)), r[7] - V((.3 * T, 0, T)), r[8] - V((0, 0, T))]
        for p in q[:3]: p.y = low if low is not None else r[3].y
        for p in q[3:]: p.y += dy; p.z -= dz
        for p in q[:3]: p.y += 0 if low is not None else dy
        return q
    cr = [inner(R.s2, .045, .012, low=-.585), inner(R.ra, .040), inner(R.r1, .0), inner(R.r2, 0), inner(R.r3, 0), inner(R.r4, -.01), inner(R.r5, -.040), inner(R.t1, -.055, .010, low=1.05)]
    cav = to_obj("cavity", Part().loft([full(r) for r in cr], LINING), True)
    boolean(cav, Part().box((-X_IN[YF] + .035, -.80, ZF), (X_IN[YF] - .035, -.56, .60), LINING), "UNION")          # the footwell, between the wheel housings
    g = Part(); w, top = RA + .045, ZA + RA + .045                                                          # the housings inside are boxes
    for y in (YF, YR):
        hb = [(y + w, -.2), (y + w, top), (y - w, top), (y - w, -.2)]
        g.prism_x(hb, X_IN[y] - .035, .95, LINING); g.prism_x(hb, -.95, -X_IN[y] + .035, LINING)
    boolean(cav, g)
    cp = Part().add([v.co for v in cav.data.vertices], [list(q.vertices) for q in cav.data.polygons], LINING); bpy.data.objects.remove(cav)
    boolean(b, cp)

    # shut lines: grooves 1 cm wide and deep, to a point, along the skin
    both = (lambda q: V(q)), (lambda q: mx(V(q)))
    def groove(path):
        P = [p for p, _ in path]
        for f in both:
            st = []
            for i, (p, n) in enumerate(path):
                t = (P[min(i + 1, len(P) - 1)] - P[max(i - 1, 0)]).normalized(); c = n.cross(t).normalized()
                st.append([f(p - n * G), f(p + n * .03 - c * 2 * G), f(p + n * .03 + c * 2 * G)])
            boolean(b, Part().loft(st, DARK))
    YD = (-.637, .285)                                                  # the one door's front and rear lines
    for y in YD: groove([side(y, z) for z in (.27, .60, .70, .820)])
    nose = [ahead(.360, z) for z in (.590, .728)]
    groove(nose + [above(x, y) for x, y in ((.370, -1.375), (.436, YF), (.474, -.815))])     # the bonnet's side lines
    groove([behind(.462, z) for z in (.375, .560, .690)] + [behind(.462, .775)])                            # the boot lid's

    # windows: a hole through the wall, the pane 1 cm behind the skin (rule 10); a bent one in flat facets
    glass = Part(); pillars = []; panes = []
    def window(name, o, n, facets):
        o = [V(q) for q in o]; n = V(n).normalized()
        if newell(o).dot(n) < 0: k = len(o); o = o[::-1]; facets = [[k - 1 - i for i in f] for f in facets]
        wins[name] = (o, n); boolean(b, Part().prism(o, n, -.11, .06, RUBBER))
        glass.add([q - n * .010 for q in o], facets, "glass"); panes.extend([n] * len(facets))
        frame_behind(b, o, n)
    s6, s7, r6, r7 = R.s2[6], R.s2[7], R.ra[6], R.ra[7]
    at = lambda s, t: lerp(lerp(s7, s6, s), lerp(r7, r6, s), t)         # on the screen's side facet: across, up
    q = [at(.87, .06), at(0, .09), at(0, .885), at(.93, .885)]          # foot outer, foot inner, top inner, top outer
    window("screen", [q[0], q[1], mx(q[1]), mx(q[0]), mx(q[3]), mx(q[2]), q[2], q[3]], (0, -(r7 - s7).z, (r7 - s7).y), [[0, 1, 6, 7], [1, 2, 5, 6], [2, 3, 4, 5]])
    t7, u7 = R.t1[7], R.r5[7]; q = [lerp(t7, u7, .075), lerp(t7, u7, .86)]; q[0].x, q[1].x = .456, .420
    window("rear", [q[0], q[1], mx(q[1]), mx(q[0])], (0, (u7 - t7).z, (t7 - u7).y), [[0, 1, 2, 3]])
    for f, sg in zip(both, (1, -1)):
        pts = [side(y, z)[0] for y, z in ((-.560, .845), (.985, .845), (.850, 1.175), (-.358, 1.175))]
        n = out_n(pts, (1, 0, 0)); c = sum(pts, V()) / 4; off = max(abs((p - c).dot(n)) for p in pts); pts = [p - n * (p - c).dot(n) for p in pts]
        if sg > 0: print("OUT side window: its corners lie within %.1f mm of its pane's plane" % (1000 * off))
        window("side%+d" % sg, [f(p) for p in pts], f(n), [[0, 1, 2, 3]])
        x = lambda y, z: V((c.x - ((y - c.y) * n.y + (z - c.z) * n.z) / n.x, y, z))
        pillars.append(([f(x(y, z)) for y, z in ((.250, .838), (.318, .838), (.318, 1.182), (.250, 1.182))], f(n), PAINT, .004))      # the middle pillar
        pillars.append(([f(x(y, z)) for y, z in ((-.115, .838), (-.093, .838), (-.093, 1.182), (-.115, 1.182))], f(n), "chrome", -.004))  # where the sliding panes meet
    me = b.data; names = [m.name for m in me.materials]
    if ROOF not in names: me.materials.append(mat(ROOF)); names.append(ROOF)
    di, pi, ro = names.index(DARK), names.index(PAINT), names.index(ROOF)
    for q in me.polygons:
        if q.material_index != pi: continue
        if q.normal.z < -.9 and q.center.z < .45: q.material_index = di                                     # the underside is trim
        elif q.normal.z > .3 and all(me.vertices[i].co.z > 1.215 for i in q.vertices): q.material_index = ro   # the roof, above its gutter

    # ---------------------------------------------- what stands proud
    d = Proud(); d.whole = True
    for pil, pn, m, up in pillars: d.prism(pil, pn, -.035 if m == PAINT else -.014, up, m)
    d.whole = False
    def ribbon(path, w, up, m, closed=False):
        """A ridge along the skin: a wedge `w` wide that stands `up` proud, its foot 5 mm in the skin."""
        P = [p for p, _ in path]; k = len(path); vs = []; fs = []
        for i, (p, n) in enumerate(path):
            t = (P[min(i + 1, k - 1)] - P[max(i - 1, 0)]).normalized(); c = n.cross(t).normalized()
            vs += [p - c * w / 2 - n * .006, p + n * up, p + c * w / 2 - n * .006]
        for i in range(k - 1):
            for j in range(3): fs.append(([3 * i + j, 3 * i + (j + 1) % 3, 3 * i + 3 + (j + 1) % 3, 3 * i + 3 + j], GONE if j == 2 and not d.whole else m))
        d.add(vs, fs + [[0, 1, 2], [3 * k - 3, 3 * k - 2, 3 * k - 1]], m)
    # THE SIGNATURE: the shell's outer seams, from the gutter to the front arch and round the rear corner
    seams = [[(-.364, 1.222), (-.606, .861), (-.655, .790), (-.745, .660), (-.836, .530)], [(.899, 1.216), (.976, 1.053), (1.095, .840), (1.200, .700), (1.296, .541), (1.341, .381)]]
    for sg, f in zip((1, -1), both):
        for path in seams: ribbon([(f(p), f(n)) for p, n in (side(y, z) for y, z in path)], .026, .018, PAINT)
    half = [(R.r5[6], V((.8, .6, 0))), (R.r4[6], V((1, 0, 0))), (R.ra[6], V((.75, -.66, 0))), (R.ra[7], V((0, -1, 0)))]
    line = [(p - V((0, 0, .008)), n.normalized()) for p, n in half]
    ribbon(line + [(mx(p), mx(n)) for p, n in line[::-1]], .022, .026, PAINT)                               # the gutter, round the front of the roof
    def bar(plan_half, z0, z1, m, back):                                                                    # a bumper: its outline in plan, and as deep as `back`
        o = [(-x, y) for x, y in plan_half[::-1] if x > 0] + list(plan_half); i = [(x * .965, y + back) for x, y in o]
        k = len(o); vs = [(x, y, z) for z in (z0, z1) for x, y in o + i]; fs = []
        for z in (0, 2 * k): fs += [[z + j, z + j + 1, z + k + j + 1, z + k + j] for j in range(k - 1)]
        fs += [[j, j + 1, 2 * k + j + 1, 2 * k + j] for j in range(k - 1)] + [[k + j, k + j + 1, 3 * k + j + 1, 3 * k + j] for j in range(k - 1)]
        fs += [[0, k, 3 * k, 2 * k], [k - 1, 2 * k - 1, 4 * k - 1, 3 * k - 1]]
        d.add(vs, fs, m)
    bar([(.400, YN + .017), (.660, YN + .125)], .285, .340, "chrome", .055)
    bar([(.480, YT - .017), (.660, YT - .125)], .294, .350, "chrome", -.034)
    for sg in (1, -1):
        d.box((sg * .400 - .025, YN, .262), (sg * .400 + .025, YN + .055, .420), "chrome")                  # overriders
        d.box((sg * .500 - .025, YT - .055, .270), (sg * .500 + .025, YT, .425), "chrome")
    yn, yt = R.n0[0].y, R.t4[0].y
    def grille(h, proud, m, m_top):
        d.prism([(x, yn, z) for x, z in h] + [(-x, yn, z) for x, z in h[::-1]], (0, -1, 0), -.008, proud, m, m_top)
    grille([(.190, .596), (.385, .566), (.424, .362)], .014, "chrome", "chrome"); grille([(.186, .577), (.369, .550), (.404, .380)], .018, DARK, DARK)
    for i, w in enumerate((.735, .752, .770, .788)):                                                        # the bright bars: flat, on the dark field
        z = .532 - .038 * i; d.add([(-w / 2, yn - .022, z), (w / 2, yn - .022, z), (w / 2, yn - .022, z + .013), (-w / 2, yn - .022, z + .013)], [[0, 1, 2, 3]], "chrome")
    for sg, f in zip((1, -1), both):
        ribbon([(V((sg * x, y, .374)), V((sg * n, -1, 0)).normalized()) for x, y, n in ((.410, yn, 0), (.535, yn, .35), (.595, yn + .036, .7))], .026, .018, "chrome")          # the grille's foot strip, out under the lamps
        c = V((sg * .497, yn, .625)); pt = lambda r, y, k=12: [c + V((r * math.cos(t), y, r * math.sin(t))) for t in [2 * math.pi * (i + .5) / k for i in range(k)]]
        vs = pt(.113, .045) + pt(.088, -.044) + [c + V((0, -.074, 0))]; fs = []          # the round headlamp: a bright rim, a domed glass
        for i in range(12):
            j = (i + 1) % 12; fs += [([i, j, 12 + j, 12 + i], "chrome"), ([12 + i, 12 + j, 24], "lamp")]
        d.add(vs, fs + [(list(range(12)), GONE)], "chrome")
        q = [V((sg * .497 + .040 * math.cos(t), yn + .004, .418 + .040 * math.sin(t))) for t in [math.pi * (i + .5) / 4 for i in range(8)]]
        d.add(q + [V((sg * .497, yn - .028, .418))], [([i, (i + 1) % 8, 8], "amber") for i in range(8)] + [(list(range(8)), GONE)], "amber")      # side lamps, turn signals too
        p, n = V((sg * .540, 1.456, .506)), V((sg * .60, 1, .06))
        nn = n.normalized(); u = nn.cross(V((0, 0, 1))).normalized(); v = u.cross(nn)                       # tail lamps on the corners, amber over red
        q = [p + nn * h + u * a + v * b for h in (-.040, .026) for a, b in ((-.035, -.086), (.035, -.086), (.035, .020), (.035, .086), (-.035, .086), (-.035, .020))]
        d.add(q, [([0, 1, 2, 3, 4, 5], GONE), ([6, 7, 8, 11], "red"), ([11, 8, 9, 10], "amber")] + [[i, (i + 1) % 6, 6 + (i + 1) % 6, 6 + i] for i in range(6)], "chrome")
        for z in (.690, .360):                                                                              # the outer hinges
            ribbon([(f(q), f(m)) for q, m in (side(y, z) for y in (-.685, -.495))], .038, .020, PAINT)
        p, n = side(.140, .752); ribbon([(f(p + V((0, y, 0))), f(n)) for y in (-.075, .075)], .032, .024, "chrome")            # door handle
        ribbon([(f(q), f(m)) for q, m in (side(y, .267) for y in (YF + .305, YR - .305))], .030, .018, "chrome")               # the bright strip on the sill
        for y in (YF, YR):                                                                                  # the arches' bright lips
            il, ol = arch_line(y, -.004), arch_line(y, .030); vs = []; fs = []; k = len(il)
            for (iy, iz), (oy, oz) in zip(il, ol):
                x = side(oy, max(oz, .27))[0].x; vs += [(sg * .600, iy, iz), (sg * max(x + .019, .682), iy, iz), (sg * (x - .006), oy, oz)]
            for i in range(k - 1): fs += [([3 * i + j, 3 * i + (j + 1) % 3, 3 * i + 3 + (j + 1) % 3, 3 * i + 3 + j], GONE if j == 2 else "chrome") for j in range(3)]
            d.add(vs, fs + [[0, 1, 2], [3 * k - 1, 3 * k - 2, 3 * k - 3]], "chrome")
    d.whole = True; d.slab((0, yn, .238), (0, -1, 0), (1, 0, 0), .280, .072, .040, .020, "plate"); d.whole = False      # (it hangs under the skin's foot)
    d.slab((0, yt, .532), (0, 1, 0), (1, 0, 0), .440, .125, .006, .010, "plate")
    ribbon([(V((x, yt, .632)), V((0, 1, 0))) for x in (-.080, .080)], .040, .036, "chrome")                        # the boot's handle and its lamp
    p, n = side(1.264, .752); d.disc(p, n, (0, 1, 0), .037, 6, .024, .020, "chrome")                        # the fuel cap, on the left only
    so, sn = wins["screen"]; foot = sorted((q for q in so if q.z < 1), key=lambda q: q.x); up = V((0, .56, .83))
    c = (foot[1] + foot[2]) / 2
    d.whole = True                                                                                          # (their backs are seen from the seat)
    for x in (-.06, .32):                                                                                   # wipers, parked along the glass's foot
        ribbon([(V((x + h, c.y, c.z)) + up * .028 - sn * .004, sn) for h in (-.28, .02)], .022, .012, DARK)
    d.whole = False
    c, k = V((.620, -.900, .925)), 6; q = [c + V((.056 * math.cos(t), 0, .056 * math.sin(t))) for t in [2 * math.pi * (i + .5) / k for i in range(k)]]
    mirror = Part().add(q + [c + V((0, -.040, 0))], [(list(range(k)), "c_9EADBD")] + [[i, (i + 1) % k, k] for i in range(k)], "chrome")   # on the wing, the driver's side: a small cone on a stalk
    mirror.prism([(.612, -.905, .770), (.628, -.905, .770), (.620, -.921, .770)], (0, 0, 1), 0, .125, "chrome")
    return b, d, glass, mirror, panes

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
    """A 12-sided tyre; the car's own steel wheel: a light dished disc, six dark holes on it (flat), a domed bright cap."""
    w, n = WW, 12; vs = []; fs = []; prof = [(-w, RW), (w, RW), (w - .004, .144)]; pt = lambda r, a: (r * math.cos(a), r * math.sin(a))
    for i in range(n): vs += [(side * x, *pt(r, 2 * math.pi * (i + .5) / n)) for x, r in prof]
    hub = len(vs); vs += [(side * (w - .026), *pt(.082, 2 * math.pi * (i + .5) / 6)) for i in range(6)]; co = len(vs); vs += [(side * (w + .002), 0, 0)]
    fs.append(([3 * i for i in range(n)][::-1], "tyre"))
    for i in range(n): a, b = 3 * i, 3 * ((i + 1) % n); fs += [([a, b, b + 1, a + 1], "tyre"), ([a + 1, b + 1, b + 2, a + 2], "tyre")]
    i = j = 0                                                           # the disc between the two outlines, round by angle
    while i < n or j < 6:
        if j >= 6 or (i < n and (i + 1.0) / n <= (j + 1.0) / 6): fs.append(([3 * (i % n) + 2, 3 * ((i + 1) % n) + 2, hub + j % 6], HUB)); i += 1
        else: fs.append(([3 * (i % n) + 2, hub + (j + 1) % 6, hub + j % 6], HUB)); j += 1
    fs += [([hub + i, hub + (i + 1) % 6, co], "chrome") for i in range(6)]
    for i in range(6):
        a = 2 * math.pi * i / 6; k = len(vs); x = lambda r: side * (w - .026 + (r - .078) * .333 + .003)
        vs += [(x(r), *pt(r, a + t / r)) for r, t in ((.097, 0), (.126, .017), (.126, -.017))]; fs.append(([k, k + 1, k + 2], DARK))
    return Part().add(vs, fs, "tyre")
def face_out(me, side):
    """The flat marks on a wheel's disc look out."""
    bm = bmesh.new(); bm.from_mesh(me); bmesh.ops.reverse_faces(bm, faces=[f for f in bm.faces if all(e.is_boundary for e in f.edges) and f.normal.x * side < 0]); bm.to_mesh(me); bm.free()

# ------------------------------------------------------------------ the cabin (its sizes ASSUMED, after photographs)
DX = .290                                   # the driver sits here
DN = V((0, .13, .03)).normalized()          # the instrument face looks at the seats
DUP = V((0, -.03, .13)).normalized()        # up the face
DC = V((0, -.475, .738))                    # the large dial's middle, in the middle of the car
SWEEP = 135                                 # the scale's ends, degrees either side of straight up
WC, TILT = V((DX, -.335, .790)), 34         # the steering wheel's middle, how far its plane leans from upright

def furniture():
    c = Part(); s = .285
    sp = [(-.40, ZF - .02), (.08, ZF - .02), (.13, ZF + .17), (.27, ZF + .60), (.19, ZF + .62), (.05, ZF + .217), (-.38, ZF + .197)]
    for x in (DX, -DX): c.prism_x([(y + s - .06, z) for y, z in sp], x - .215, x + .215, SEAT)
    xb = .390
    c.prism_x([(.42, ZF - .02), (.76, ZF - .02), (.84, ZF + .21), (.97, ZF + .59), (.89, ZF + .61), (.76, ZF + .25), (.42, ZF + .22)], -xb, xb, SEAT)
    c.box((-.50, .93, ZF + .54), (.50, 1.12, ZF + .57), HARD)                                               # the shelf under the rear window
    # the open shelf across the car: its tray, its grey back, a padded rail above and one below
    c.box((-.565, -.640, .625), (.565, -.440, .640), GREY)
    c.box((-.565, -.640, .635), (.565, -.625, .830), GREY)
    c.prism_x([(-.450, .610), (-.420, .615), (-.420, .650), (-.450, .655)], -.565, .565, HARD)
    c.prism_x([(-.660, .815), (-.500, .815), (-.470, .835), (-.490, .860), (-.640, .868)], -.545, .545, HARD)
    P = lambda sx, t, h=0.0: DC + V((sx, 0, 0)) + DUP * t + DN * h
    oval = lambda a, b, k=12: [P(a * math.copysign(abs(math.cos(t)) ** .7, math.cos(t)), b * math.sin(t)) for t in [2 * math.pi * (i + .5) / k for i in range(k)]]
    c.prism(oval(.185, .098), DN, -.140, .000, HARD)     # the binnacle
    def mark(pts, m):                                                   # a flat mark on a dial, facing the driver
        pts = [V(q) for q in pts]
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(DN) < 0: pts = pts[::-1]
        c.add(pts, [list(range(len(pts)))], m)
    flat = lambda cx, a, b, h, m, k: mark([P(cx + a * math.cos(t), b * math.sin(t), h) for t in [2 * math.pi * (i + .5) / k for i in range(k)]], m)
    mark([q + DN * .002 for q in oval(.180, .093)], "chrome"); mark([q + DN * .004 for q in oval(.170, .084)], FACE)      # its bright edge, its face
    def ray(cx, deg, r0, r1, hw, m, h):                                 # deg clockwise from straight up, as the driver sees it
        a = math.radians(deg); dd = V((-math.sin(a), math.cos(a))); p = V((dd.y, -dd.x))
        mark([P(cx + dd.x * r + p.x * w, dd.y * r + p.y * w, h) for r, w in ((r0, -hw), (r0, hw), (r1, hw), (r1, -hw))], m)
    flat(0, .077, .077, .006, DIALC, 12)
    for k in range(11): ray(0, -SWEEP + 2 * SWEEP * k / 10, .052, .070, .0032 if k % 5 else .005, "white", .008)      # every 20 km/h of 200
    ray(0, 180, .040, .062, .012, "white", .008)                       # the fuel gauge at its foot, a plain field
    for sx in (.122, -.122):                                            # two small gauges, plain
        flat(sx, .037, .037, .006, "chrome", 8); flat(sx, .031, .031, .008, DIALC, 8); ray(sx, 25 if sx > 0 else -15, -.004, .026, .003, "white", .010)
    c.box((-.085, -.445, .575), (.085, -.415, .612), HARD)              # the switches' panel
    for x in (-.05, 0, .05): c.prism([(x - .010, -.415, .583), (x + .010, -.415, .583), (x, -.415, .605)], (0, 1, 0), -.005, .022, "chrome")
    c.disc((.38, 1.47, .232), (0, 1, 0), (0, 0, 1), .024, 6, .050, .200, HARD)                              # exhaust: under the tail, only the driven car shows it
    c.box((-.070, -.62, ZF - .02), (.070, .36, ZF + .05), HARD)         # tunnel
    c.prism([(-.016, .06, ZF + .045), (.016, .06, ZF + .045), (.016, .09, ZF + .045), (-.016, .09, ZF + .045)], (0, -1, .5), 0, .24, HARD)    # handbrake
    for x, w in ((DX + .030, .045), (DX - .040, .045), (DX - .105, .035)):                                  # pedals, hung from the bulkhead
        c.slab((x, -.775, .385), (0, 1, .3), (1, 0, 0), w, .065, .008, .012, SEAT)
        c.box((x - .008, -.790, .40), (x + .008, -.776, .58), HARD)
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
    """The faces of the body that no eye outside sees: looked for along 800 lines from ten points of each. With `panes`, the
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
        if panes and name == DARK and abs(n.x) > .99 and min(abs(abs(q.center.x) - x) for x in X_IN.values()) < .001: continue      # a housing's inner wall: nothing is behind it
        c = [vs[i] for i in q.vertices]; thin = name != PAINT and 2 * q.area / max((c[i] - c[i - 1]).length for i in range(3)) < .007
        if panes and (thin or n.z < -.7 and q.center.z < 1): out.add(q.index); continue
        P = [q.center] + [vs[i] * .9 + q.center * .1 for i in q.vertices]
        P += [vs[i] * .5 + q.center * .5 for i in q.vertices] + [(vs[i] + vs[q.vertices[k - 1]]) * .45 + q.center * .1 for k, i in enumerate(q.vertices)]     # (a long face may be covered at its ends alone)
        P = [p + n * 1e-4 for p in P]
        free = [tree.ray_cast(p, d, 20)[0] is None for d in D if d.dot(n) > least and d.z > low for p in P]
        if sum(free) <= (len(free) / 16 if panes else 0): out.add(q.index)
    return out

def part_mesh(name, part, angle=30):
    o = to_obj(name, part); me = finish(o, angle=angle); bpy.data.objects.remove(o); me.name = name; return me

def needle(root):
    """Origin on the dial's axis at its face; local -Y at the driver, local Z up the face; written straight up."""
    p = Part(); out = [(-.0045, -.014), (.0045, -.014), (.0018, .060), (-.0018, .060)]
    p.add([(x, -.003, z) for x, z in out] + [(x, -.006, z) for x, z in out], [[0, 1, 2, 3], [7, 6, 5, 4]] + [[i, 4 + i, 4 + (i + 1) % 4, (i + 1) % 4] for i in range(4)], "red")
    return node("needle_speed", part_mesh("needle_speed", p), root, ((-DN).cross(DUP), -DN, DUP), DC + DN * .008)

def steering_wheel(root):
    """Origin at the hub; the thin rim in local XZ, 0.40 across, two spokes; the column along local +Y, away from the driver."""
    p = Part(); n = 14; s = .011; Rr = .200 - s; vs = []; fs = []
    for i in range(n):
        a = 2 * math.pi * (i + .5) / n; cx, cz = math.cos(a), math.sin(a)
        vs += [((Rr + s) * cx, 0, (Rr + s) * cz), (Rr * cx, -s, Rr * cz), ((Rr - s) * cx, 0, (Rr - s) * cz), (Rr * cx, s, Rr * cz)]
    for i in range(n):
        for j in range(4): fs.append([4 * i + j, 4 * i + (j + 1) % 4, 4 * ((i + 1) % n) + (j + 1) % 4, 4 * ((i + 1) % n) + j])
    p.add(vs, fs, HARD)
    p.box((-Rr, .010, -.014), (Rr, .024, .014), HARD)                    # the two spokes, across
    p.disc((0, .020, 0), (0, -1, 0), (1, 0, 0), .040, 8, .026, .020, HARD); p.disc((0, .020, 0), (0, -1, 0), (1, 0, 0), .017, 6, .032, -.020, "chrome")
    p.box((-.018, .030, -.018), (.018, .400, .018), HARD)                # the column, down to the bulkhead
    t = math.radians(TILT); y = V((0, -math.cos(t), -math.sin(t))); x = V((-1, 0, 0))
    return node("steering_wheel", part_mesh("steering_wheel", p), root, (x, y, x.cross(y)), WC)

def gear_lever(root):
    """Origin at its pivot, ahead on the floor; written standing in neutral along local Z: a long straight lever that leans back."""
    p = Part(); p.box((-.007, -.007, 0), (.007, .007, .36), "chrome"); p.disc((0, 0, .375), (0, 0, 1), (1, 0, 0), .023, 6, .020, .020, FACE)
    t = math.radians(28); y = V((0, math.cos(t), -math.sin(t))); x = V((1, 0, 0))
    return node("gear_lever", part_mesh("gear_lever", p), root, (x, y, x.cross(y)), V((0, -.37, ZF + .045)))

def camera(root):
    cd = bpy.data.cameras.new("camera_forward"); cd.sensor_fit = "VERTICAL"; cd.angle_y = math.radians(75); cd.clip_start = .05
    o = bpy.data.objects.new("camera_forward", cd); root.users_collection[0].objects.link(o); o.parent = root
    t = math.radians(6); z = V((0, math.cos(t), math.sin(t))); x = V((-1, 0, 0))
    m = Matrix.Identity(4)
    for i, col in enumerate((x, z.cross(x), z)):
        for j in range(3): m[j][i] = col[j]
    for j, v in enumerate((DX, .130, 1.095)): m[j][3] = v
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
    b, det, glass, mirror, panes = body()
    tmp = bpy.data.objects.new("t", b.data.copy()); sc.collection.objects.link(tmp); tmp.data = finish(tmp, mirror=True); sh = checks(tmp); bpy.data.objects.remove(tmp)
    print("OUT shell alone, before it is simplified: %d triangles, open edges %d, points without a mirror twin %d" % (sh["tris"], sh["open_edges"], sh["unmirrored_verts"]))
    simplify(b, lambda m, q: .015 if m == DARK and q.z < .27 else .005 if m == DARK else .012, 25)
    nb = finish(b, det, mirror=True); bpy.data.objects.remove(b)
    def fixed(name, me):
        o = bpy.data.objects.new(name, me); sc.collection.objects.link(o); o.parent = root; return o
    names = [m.name for m in nb.materials]; sunk, nb = split_off(nb, {q.index for q in nb.polygons if names[q.material_index] == GONE}); bpy.data.meshes.remove(sunk)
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
    print("OUT cabin: its furniture %d triangles, its lining %d" % (len(cm.polygons), len(lining.polygons))); cm = joined(cm, lining); cm.name = "cabin"; fixed("cabin", cm)
    for side, names in ((1, ("wheel_fl", "wheel_rl")), (-1, ("wheel_fr", "wheel_rr"))):
        wo = to_obj("n", wheel(side)); face_out(wo.data, side); wm = finish(wo, angle=40); bpy.data.objects.remove(wo); wm.name = "wheel_l" if side > 0 else "wheel_r"
        for n in names:
            x, back, up, dy, dz = WHEELS[n]; o = fixed(n, wm); o.location = (x, back, up)
            o.rotation_mode = "QUATERNION"; o.rotation_quaternion = V((1, 0, 0)).rotation_difference(V((1, dy, dz)))
    needle(root); steering_wheel(root); gear_lever(root); camera(root)
    bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)
    bpy.context.view_layer.update()
    lo = [1e9] * 3; hi = [-1e9] * 3
    for n in ("body", "glass", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr"):
        o = ob[n]
        for v in o.data.vertices:
            w = o.matrix_world @ v.co
            for i in range(3): lo[i] = min(lo[i], w[i]); hi[i] = max(hi[i], w[i])
    mw = max(abs((ob["mirror_l"].matrix_world @ v.co).x) for v in ob["mirror_l"].data.vertices)
    print("OUT size: length %.3f (published 3.054; nose %.3f, tail %.3f)  width %.3f (published 1.410), middle %+.4f across; to the mirror's tip %.3f  height %.3f (published 1.346)" % (hi[1] - lo[1], lo[1], hi[1], hi[0] - lo[0], (hi[0] + lo[0]) / 2, mw, hi[2]))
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
              "side": ((-13.0, 0.0, 1.0), (0, 0, .62), 130, -150), "nose": ((0, -13, 1.0), (0, 0, .70), 170, -150),
              "tail": ((0, 13, 1.0), (0, 0, .70), 170, 40), "low": ((-3.4, -4.6, .95), (0, -.3, .62), 60, -130),
              "wheel": ((-2.6, -2.0, .55), (-.6, -1.03, .30), 90, -150)}
        VIEWS.clear(); VIEWS.update(V2)
        for v in VIEWS: shoot(v, os.path.join(REN, "%s.png" % v), sun)
        sc.camera = ob["camera_forward"]; sc.render.resolution_x, sc.render.resolution_y = 960, 540; sc.render.filepath = os.path.join(REN, "eye.png")
        bpy.ops.render.render(write_still=True)
main()
