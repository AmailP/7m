# La Cassapanca, the long square estate: a five-door estate of 1987, an original low-poly shape. Built from nothing.
# Run:  blender -b --python-exit-code 1 --python models/cars/cassapanca/build/001-build.py -- models/cars/paciosa/start.glb target/models/cassapanca <render folder or ->
# La Paciosa's starting file gives the shared materials, no shape.
# Axes: nose to -Y, Z up, metres, +X the car's left (the driver's side). Origin on the ground, mid-wheelbase.
#
# The figures below are those of the table in this car's README.md, which gives each one's source and how it was read.
#   ASSUMED: the wheel-housing inner wall, the cabin's floor, dashboard and seats, the driver's eye, the lever's pivot, the wall's thickness.
import sys, os, math
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "helpers.py")).read())
from mathutils import Matrix
from mathutils.bvhtree import BVHTree

CAR = "cassapanca"
T = .035                       # wall of the shell
G = .010                       # groove
YF, YR = -1.325, 1.325         # wheel centres
RW, WW = .325, .094            # tyre radius, half section
RA = {YF: .360, YR: .345}      # arch radii
ZA = .315                      # the arches' centre
# The wheels as the physics stands on them at rest (left, back, up), the tyres pressed flat by 2 cm; the last two are the axle's lean, back and up.
WHEELS = {"wheel_fl": (.71500, -1.32520, .30138, 0, 0), "wheel_fr": (-.71501, -1.32521, .30101, 0, 0), "wheel_rl": (.68000, 1.32478, .30449, 0, 0), "wheel_rr": (-.68000, 1.32478, .30399, 0, 0)}
X_IN = .50                     # inner wall of the wheel housings
ZF, ZL = .27, .59              # cabin floor, load floor
YN, YT = -2.295, 2.545         # bumper faces
HUB = "c_C8CACC"
SEAT, HARD, FACE, DIALC, WOOD = "c_6B4A34", "c_1B1B1E", "c_060608", "c_1A1A1B", "c_8A5A34"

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
# half ring: 0 bottom centre, 1 sill, 2 side low, 3 the widest line, 4 shoulder, 5 belt, 6 roof edge low, 7 roof edge, 8 roof corner, 9 top centre
TAIL_Z, TAIL_LEAN = .935, .345                                        # the tailgate: upright to the belt, leaning from there
BAND = .149                                                           # the dark band along the sill: from 0.235 to 0.384
def tail_y(z): return 2.448 - max(0, z - TAIL_Z) * TAIL_LEAN
def nose_y(x, z): return -2.124 - (.845 - z) * .24 + .060 * (abs(x) / .745) ** 2      # the front's face: leaning, and bowed in plan
def deck(y, W, zb, zw, zs, zt, xm=.36, yc=None, zc=0):
    """A ring without a cabin: `zw` the widest line, `zs` the shoulder, `zt` the middle of the bonnet, `yc` where its middle stands."""
    yc = y if yc is None else yc; b = V((W - .100, y, zs + .045 + zc))
    return [V((0, y, zb)), V((W - .040, y, zb)), V((W - .024, y, zb + BAND)), V((W, y, zw)), V((W - .035, y, zs)), b, b.copy(), b.copy(), V((xm, yc, zt - .005)), V((0, yc, zt))]
def cabin(y, W, zb, zw, zs, belt, edge, top, dy=lambda z: 0):
    p = [V((0, y, zb)), V((W - .040, y, zb)), V((W - .024, y, zb + BAND)), V((W, y, zw)), V((W - .035, y, zs)), V((belt[0], y, belt[1])), V((edge[0], y, edge[1])),
         V((edge[0] - .012, y, edge[1] + .022)), V((.50, y, top - .025)), V((0, y, top))]
    for q in p: q.y += dy(q.z)
    return p

def rings():
    R = NS()
    R.F = deck(0, .745, .262, .740, .800, .856, xm=.30)                # the front edge
    for q in R.F: q.y = nose_y(q.x, max(q.z, .60)) - .004 if q.z > .55 else -2.05      # (below, it stays behind the bumper)
    R.N1 = deck(YF, .818, .235, .773, .885, .962)                     # over the front axle
    R.S = deck(-.640, .835, .235, .788, .915, 1.000, xm=.40, yc=-.825, zc=.012)   # the screen's foot, bowed: 18 cm between middle and corner
    r0 = cabin(-.283, .839, .235, .791, .917, (.737, .972), (.609, 1.368), 1.430)  # the screen's head
    for i, y in ((8, -.325), (9, -.325)): r0[i].y = y
    r0[8].z = 1.418
    R.r0 = r0
    R.r1 = cabin(.180, .840, .235, .795, .917, (.737, .972), (.612, 1.374), 1.456)
    R.T = cabin(2.448, .782, .315, .779, .895, (.700, TAIL_Z), (.592, 1.372), 1.436, dy=lambda z: tail_y(z) - 2.448)
    # between them the side's upper wall is one flat panel, 2.1 m long: the car's signature
    def between(y, W, zb, top):
        r = [V((0, y, zb)), V((W - .040, y, zb)), V((W - .024, y, zb + BAND)), V((W, y, .795)), V((W - .035, y, .915))]
        for i in range(5, 10):
            a, b = R.r1[i], R.T[i]; q = lerp(a, b, (y - a.y) / (b.y - a.y)); r.append(q)
        r[3].z = lerp(R.r1[3], R.T[3], (y - .18) / 2.268).z; r[4].z = lerp(R.r1[4], R.T[4], (y - .18) / 2.268).z
        r[9].z = top; r[8].z = top - .025
        return r
    R.r2 = between(1.230, .840, .235, 1.460)
    R.all = [R.F, R.N1, R.S, R.r0, R.r1, R.r2, R.T]
    return R

def hull_part(rs, m=PAINT, whole_front=False):
    """The rings' skin, its two ends in strips from side to side, each of them flat."""
    k = len(rs[0]); p = Part(); f = [full(r) for r in rs]; n = len(f[0]); vs = [q for r in f for q in r]; fs = []
    for i in range(len(f) - 1):
        for j in range(n): fs.append([i * n + j, i * n + (j + 1) % n, (i + 1) * n + (j + 1) % n, (i + 1) * n + j])
    if whole_front: fs.append(list(range(n)))
    for o in ((len(f) - 1) * n,) if whole_front else (0, (len(f) - 1) * n):
        for j in range(k - 1):
            a, b, c, d = j, j + 1, (n - j - 1) % n, (n - j) % n
            fs.append([o + i for i in dict.fromkeys((a, b, c, d))])
    return p.add(vs, fs, m)

def ring_at(R, y):
    m = R.all; y = min(max(y, m[0][0].y), m[-1][0].y)
    for a, b in zip(m, m[1:]):
        if a[0].y <= y <= b[0].y:
            t = (y - a[0].y) / (b[0].y - a[0].y); return [lerp(p, q, t) for p, q in zip(a, b)]
    raise ValueError(y)
def out_n(pts, hint):
    n = newell([V(p) for p in pts]); return n if n.dot(V(hint)) > 0 else -n

def arch_line(y, g=0.0):                    # eight even steps, from the rear foot over the top to the front foot
    r = RA[y] + g; return [(y + r * math.cos(math.pi * i / 8), ZA + r * math.sin(math.pi * i / 8)) for i in range(9)]
def arch_cut(y, g=0.0):
    l = arch_line(y, g); return [(l[0][0], -.2)] + l + [(l[-1][0], -.2)]

def body():
    R = rings(); H = hull_part(R.all); b = to_obj("body_new", H, True)
    tmp = b.data; tmp.calc_loop_triangles()
    tree = BVHTree.FromPolygons([v.co.copy() for v in tmp.vertices], [list(t.vertices) for t in tmp.loop_triangles])
    def side(y, z):                                                     # the point of the left side at this station and height
        q = tree.ray_cast(V((2, y, z)), V((-1, 0, 0)))[0]
        if q is None: raise SystemExit("no side at %.3f %.3f" % (y, z))
        return q
    a = Part()
    for y in (YF, YR): a.prism_x(arch_cut(y), X_IN, .95, DARK); a.prism_x(arch_cut(y), -.95, -X_IN, DARK)
    boolean(b, a)
    # the room inside: the hull's rings moved inward; its floor steps up to the load floor behind the rear seat
    def inner(r, dy, zf, flat=None):
        q = [V((0, r[9].y, zf)), V((r[1].x - T, r[1].y, zf)), V((r[3].x - T, r[3].y, r[3].z)), V((r[4].x - T, r[4].y, r[4].z)), V((r[5].x - T, r[5].y, r[5].z - .5 * T)),
             V((r[6].x - T, r[6].y, r[6].z - .5 * T)), V((r[7].x - T, r[7].y, r[7].z - T)), V((r[8].x, r[8].y, r[8].z - T)), V((0, r[9].y, r[9].z - T))]
        if flat is not None:
            for p in q[3:]: p.z = flat
            q[3].x, q[3].z = q[2].x - .025, flat - .055; q[4].x = q[3].x - .045; q[5].x = q[6].x = q[4].x - .020
        for p in q: p.y += dy
        return q
    cr = [inner(R.S, .055, ZF, flat=.935), inner(R.r0, .035, ZF), inner(R.T, -.045, ZF)]
    for q in cr[-1]: q.y = tail_y(q.z) - .045
    cav = to_obj("cavity", hull_part(cr, LINING, whole_front=True), True)
    boolean(cav, Part().box((-.52, -.93, ZF), (.52, -.56, .62), LINING), "UNION")                       # the footwell, ahead between the wheel housings
    boolean(cav, Part().box((-.95, 1.22, 0), (.95, 2.6, ZL - .02), LINING))                                  # and the load floor's step
    g = Part()
    hb = lambda y: [(y + .39, -.2), (y + .39, .70), (y - .39, .70), (y - .39, -.2)]          # the housings inside are boxes
    for y in (YF, YR): g.prism_x(hb(y), X_IN - .035, .95, LINING); g.prism_x(hb(y), -.95, -X_IN + .035, LINING)
    boolean(cav, g)
    cp = Part().add([v.co for v in cav.data.vertices], [list(q.vertices) for q in cav.data.polygons], LINING); bpy.data.objects.remove(cav)
    boolean(b, cp)

    # shut lines
    def groove(path, n, along):
        """A 1 cm groove along `path` (its points on the skin), `n` out of the skin, `along` the way its width lies at each point."""
        n = V(n).normalized(); secs = []
        for q, w in zip(path, along):
            q, w = V(q), V(w) * G / 2; secs.append([q - w - n * G, q + w - n * G, q + w + n * .03, q - w + n * .03])
        boolean(b, Part().loft(secs, DARK))
    YD = (-.670, .262, 1.101)                                          # door lines: front door's front, the middle pillar, rear door's rear
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        for y in YD[:2]:
            r = ring_at(R, y); pts = [side(y, .955)] + [r[4], r[3]] + [side(y, .392)]
            groove([f(q) for q in pts], (sg, 0, 0), [(0, 1, 0)] * 4)
        r = ring_at(R, YD[2]); lo = side(.915, .392)                    # the rear door's rear line: down to the wheel arch and round it
        pts = [side(YD[2], .955), r[4], r[3], side(.990, .585), lo]
        groove([f(q) for q in pts], (sg, 0, 0), [(0, 1, 0)] * 3 + [(0, .93, -.36), (0, 1, 0)])
        # (the tailgate's side lines are given up for the budget: the lamps stand along them)

    # windows: a hole through the wall, the pane 1 cm behind the skin
    glass = Part(); wins = {}; pillars = []
    def window(name, pts, margins, hint):
        pts = [V(q) for q in pts]; n = out_n(pts, hint); c = sum(pts, V()) / len(pts); pts = [q - n * (q - c).dot(n) for q in pts]   # flat
        o, n = inset(pts, margins, hint); wins[name] = (o, n)
        boolean(b, Part().prism(o, n, -.11, .06, RUBBER))
        o2, _ = inset(pts, [m - .012 for m in margins], hint); glass.prism(o2, n, -.020, -.014, "glass")
        return n
    # the screen: three flat panels side by side, bowed in plan
    def screen():
        A, B = R.S, R.r0; lo = [V(A[5]), V(A[8]), mx(A[8]), mx(A[5])]; hi = [V(B[6]), V(B[8]), mx(B[8]), mx(B[6])]
        def rim(mb, mt, ms):
            """The outline moved inward: `mb` at the foot, `mt` at the head, `ms` at the pillars. Three columns of the panel's own corners."""
            L = []
            for l, h in zip(lo, hi):
                u = (h - l).normalized(); L.append([l + u * mb, h - u * mt])
            for i, j in ((0, 1), (3, 2)):
                for e in (0, 1): d = (L[j][e] - L[i][e]).normalized(); L[i][e] = L[i][e] + d * ms
            return L
        ns = V((0, -.60, .80)).normalized()                             # straight out of the middle panel (within a degree or two)
        ns = out_n([lo[1], hi[1], hi[2], lo[2]], (0, -1, 1))
        def sheet(L, d0, d1, m):
            vs = [L[i][e] + ns * d for d in (d1, d0) for i in range(4) for e in (0, 1)]; fs = []
            for i in range(3): fs += [[2 * i, 2 * i + 2, 2 * i + 3, 2 * i + 1], [8 + 2 * i, 8 + 2 * i + 1, 8 + 2 * i + 3, 8 + 2 * i + 2], [2 * i, 8 + 2 * i, 8 + 2 * i + 2, 2 * i + 2], [2 * i + 1, 2 * i + 3, 8 + 2 * i + 3, 8 + 2 * i + 1]]
            fs += [[0, 1, 9, 8], [6, 14, 15, 7]]
            return vs, fs, m
        boolean(b, Part().add(*sheet(rim(.030, .040, .050), -.11, .06, RUBBER)))
        glass.add(*sheet(rim(.018, .028, .038), -.020, -.014, "glass"))
        L = rim(.030, .040, .050); wins["screen"] = ([L[0][0], L[1][0], L[2][0], L[3][0]], ns)
    screen()
    tb, tt = R.T[5], R.T[7]                                             # the tailgate's window
    window("rear", [mx(tb), tb, tt, mx(tt)], [.022, .098, .040, .098], (0, 1, .3))
    zb, zt = .987, 1.348
    # one opening for the two doors with a dark post in it, and the long one behind the pillar
    PANES = {"doors": ((-.580, zb), (1.046, zb), (.936, zt), (-.235, zt)), "load": ((1.150, zb), (2.285, zb - .004), (2.172, zt), (1.050, zt))}
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        for k, o in PANES.items(): window("%s%+d" % (k, sg), [f(side(y, z)) for y, z in o], [0, 0, 0, 0], (sg, 0, .3))
        pil = [f(side(y, z)) for y, z in ((.228, zb - .01), (.330, zb - .01), (.330, zt + .01), (.245, zt + .01))]; pillars.append((pil, out_n(pil, (sg, 0, 0))))
        # the pillar behind the rear door, dark like the middle one
        pil = [f(side(y, z)) for y, z in ((1.040, zb - .004), (1.156, zb - .004), (1.057, zt + .004), (.929, zt + .004))]; pillars.append((pil, out_n(pil, (sg, 0, 0))))
    # the underside and the band along the sill, from the front wheel to the tail, are trim
    me = b.data; names = [m.name for m in me.materials]; di, pi = names.index(DARK), names.index(PAINT)
    for q in me.polygons:
        if q.material_index != pi: continue
        if q.normal.z < -.9 and q.center.z < .45: q.material_index = di
        elif abs(q.normal.x) > .5 and max(me.vertices[i].co.z - ring_at(R, me.vertices[i].co.y)[2].z for i in q.vertices) < .004 and q.center.y > YF: q.material_index = di

    # ---------------------------------------------- what stands proud
    d = Part()
    for pil, pn in pillars: k = Part().prism(pil, pn, -.035, .003, DARK); d.add(k.v, [f for i, f in enumerate(k.f) if i not in (2, 4)], DARK)    # (without the ends, which are inside the wall)
    def bar(half, rows, mats, top=True):
        """A bar round a corner: the outer line `half` from the middle outwards and back along the side, in bands; its hidden back is left out."""
        o = [(-x, y) for x, y in half[::-1]] + list(half); k = len(o); vs = [(x, y, z) for z in rows for x, y in o]; fs = []
        for i, m in enumerate(mats): fs += [([k * i + j, k * i + j + 1, k * i + k + j + 1, k * i + k + j], m) for j in range(k - 1)]
        d.add(vs, fs + [(list(range(k)), mats[0])] + ([(list(range(k * len(mats), k * len(mats) + k)), mats[-1])] if top else []), DARK)
    def plate(c, n, u, w, h, proud, m, sink=.012):
        """A slab without its back, which is sunk into the skin."""
        q = Part().slab(c, n, u, w, h, proud, sink, m); d.add(q.v, [f for i, f in enumerate(q.f) if i != 1], m)
    # bumpers: deep square bars round the corners, their upper edge bright; the dark apron under the front one
    bar([(.42, YN + .015), (.760, YN + .080), (.808, YN + .155), (.808, -1.763), (.76, -1.763)], (.384, .494, .526), (DARK, "chrome"))
    bar([(.50, -2.145), (.735, -2.065), (.765, -1.730), (.70, -1.730)], (.254, .39), (DARK,), top=False)                     # (its top is inside the bumper)
    bar([(.755, YT), (.829, YT - .070), (.829, 2.056), (.77, 2.056)], (.377, .515, .548), (DARK, "chrome"))
    plate((0, YN + .015, .440), (0, -1, 0), (1, 0, 0), .52, .10, .015, "plate")
    # the front: a leaning, bowed face, with the grille between two large square lamps and the corner lamps round onto the wings
    XS = (-.745, -.665, -.30, .30, .665, .745); z0, z1 = .500, .846; vs = []; fs = []
    for x in XS: z = {.745: .790, .665: .826}.get(abs(x), z1); vs += [(x, nose_y(x, z0), z0), (x, nose_y(x, z), z)]     # (under the shoulder at the corners)
    vs += [(sx * .745, -2.00, z) for sx in (-1, 1) for z in (z0, .770)]
    d.add(vs, [[2 * i, 2 * i + 2, 2 * i + 3, 2 * i + 1] for i in range(5)] + [[12, 0, 1, 13], [10, 14, 15, 11]], PAINT)
    def front_piece(xs, z0, z1, proud, m):
        vs = []
        for x in xs: vs += [(x, nose_y(x, z0) - proud, z0), (x, nose_y(x, z1) - proud, z1), (x, nose_y(x, z1) + .02, z1), (x, nose_y(x, z0) + .02, z0)]
        fs = [[4 * i + j, 4 * i + (j + 1) % 4, 4 * i + 4 + (j + 1) % 4, 4 * i + 4 + j] for i in range(len(xs) - 1) for j in (0, 1, 3)]
        k = 4 * len(xs) - 4; d.add(vs, fs + [[0, 1, 2, 3], [k, k + 1, k + 2, k + 3]], m)
    front_piece((-.300, .300), .562, .808, .014, "chrome"); front_piece((-.284, .284), .578, .792, .022, FACE)
    for x in (-.17, 0, .17):                                            # upright ribs, a ridge each: our own grille
        d.add([(x + dx, nose_y(x, z) - h, z) for z in (.582, .788) for dx, h in ((-.012, .018), (0, .036), (.012, .018))], [[0, 1, 4, 3], [1, 2, 5, 4], [0, 1, 2], [3, 4, 5]], DARK)
    for sg in (1, -1):
        front_piece(sorted((sg * .316, sg * .648)), .573, .797, .016, "lamp")
        o = [[(.662, nose_y(.662, z) - .016, z), (.748, nose_y(.748, z) - .008, z), (.760, nose_y(.748, z) + .035, z), (.764 if z < .7 else .760, -1.955, z), (.72, -1.955, z)] for z in (.573, .689, .797)]      # its side lies on the wing's
        d.add([(sg * x, y, z) for q in o for x, y, z in q], [([5 * i + j, 5 * i + j + 1, 5 * i + 6 + j, 5 * i + 5 + j], m) for i, m in enumerate(("amber", "white")) for j in range(3)] + [([3, 4, 14, 13], DARK), (list(range(5)), "amber"), (list(range(10, 15)), "white")], "amber")
        # the tail lamps: one upright block round the corner, in four bands
        Z = (.573, .664, .730, .806, .892); M = ("red", "amber", "white", "red"); C = ((.622, 2.462), (.778, 2.462), (.795, 2.440)); vs = []; fs = []
        for z in Z: vs += [(sg * x, y, z) for x, y in C] + [(sg * .797, 2.376, z), (sg * .62, 2.40, z)]
        for i, m in enumerate(M): fs += [([5 * i + j, 5 * i + (j + 1) % 5, 5 * i + 5 + (j + 1) % 5, 5 * i + 5 + j], m) for j in (0, 1, 2, 4)]
        fs += [(list(range(5)), "red"), (list(range(20, 25)), "red"), ([3, 4, 24, 23], DARK)]; d.add(vs, fs, "red")
        def rail(secs, m):                                              # a strip on the skin: its side towards the skin is left out
            vs = [q for c in secs for q in c]; n = 4 * len(secs) - 4
            d.add(vs, [[4 * i + j, 4 * i + j + 1, 4 * i + 5 + j, 4 * i + 4 + j] for i in range(len(secs) - 1) for j in range(3)] + [[0, 1, 2, 3], [n, n + 1, n + 2, n + 3]], m)
        # the moulding along the widest line, nose to tail
        secs = []
        for y in (-1.93, YF, -.64, 1.23, 2.355):
            r = ring_at(R, y); q = r[3]; secs.append([V((sg * (q.x + dx), y, q.z + dz)) for dx, dz in ((-.015, -.017), (.0135, -.015), (.0135, .015), (-.015, .017))])
        rail(secs, DARK)
        # the drip rail over the windows
        secs = []
        for i, r in enumerate((R.r0, R.T)):
            q = r[6]; y = q.y + (-.03 if i else 0); secs.append([V((sg * (q.x + dx), y, q.z + dz)) for dx, dz in ((-.012, -.004), (.017, -.004), (.017, .018), (-.018, .018))])
        rail(secs, "chrome")
    plate((0, 2.448, .765), (0, 1, 0), (1, 0, 0), .52, .11, .015, "plate")
    plate((0, 2.448, .648), (0, 1, 0), (1, 0, 0), .37, .034, .024, DARK)                       # the tailgate's handle
    # wipers
    so, sn = wins["screen"]; a, c2 = so[1], so[2]
    u = V((1, 0, 0)); v = sn.cross(u); v = v if v.z > 0 else -v; mid = (a + c2) / 2
    for off in (-.19, .19): c = mid + u * off + v * .030; d.add([c + u * a + v * h + sn * e for h, e in ((-.013, -.016), (0, .004), (.013, -.016)) for a in (-.17, .17)], [[0, 1, 3, 2], [2, 3, 5, 4], [0, 2, 4], [1, 3, 5]], DARK)      # a low ridge on the glass, which lies 1.4 cm behind the skin
    for sg in (1, -1):
        f = (lambda q: V(q)) if sg > 0 else (lambda q: mx(V(q)))
        for y in (.140, .975): plate(f(side(y, .866)), (sg, 0, .28), (0, 1, 0), .14, .040, .018, DARK)        # door handles
        plate(f(side(2.200, .866)), (sg, 0, .28), (0, 1, 0), .16, .060, .015, DARK)                            # the air outlet behind the long window
        d.slab((sg * .790, -.480, 1.035), (0, 1, 0), (1, 0, 0), .180, .115, .03, .05, DARK, "c_9EADBD")               # mirror, its glass to the rear
        for y in (YF, YR):                                                                                         # arch lips, painted
            il, ol = arch_line(y, -.003)[1:-1], arch_line(y, .050)[1:-1]; vs = []; fs = []; k = len(il)
            for (iy, iz), (oy, oz) in zip(il, ol): o = side(oy, oz).x; vs += [(sg * (o - .05), iy, iz), (sg * (side(iy, iz + .02).x + .021), iy, iz), (sg * (o - .003), oy, oz)]
            for i in range(k - 1): fs += [[3 * i + j, 3 * i + 1 + j, 3 * i + 4 + j, 3 * i + 3 + j] for j in (0, 1)]
            d.add(vs, fs + [[0, 1, 2], [3 * k - 1, 3 * k - 2, 3 * k - 3]], PAINT)
    R.width = 2 * max(abs(q.x) for q in d.v if not (-.60 < q.y < -.40 and .95 < q.z < 1.12))
    return b, d, glass, R

def wheel(side):
    """A 12-sided tyre with a chamfered shoulder; the car's own disc: a plain steel wheel, a dark slot in every
    other twelfth near the rim and a wide flat cap. 118 triangles (the budget says 100; il Camoscio's wheels were accepted at 120)."""
    w, Rr, rf, rc = WW, RW, .192, .146; n = 12; vs = []; fs = []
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

# ------------------------------------------------------------------ the cabin (its shapes by eye from photographs, its places ASSUMED but for the seats')
DX = .37                                    # the driver sits here
YD0 = -.640                                 # the dashboard's front, at the screen's foot
DN = V((0, .13, .03)).normalized()          # the instrument face looks at the driver
DUP = V((0, -.03, .13)).normalized()        # up the face
DC = V((DX, YD0 + .235, .885))              # its middle
DIALS = {"needle_speed": -.082, "needle_revs": .082}
TOP_KMH, TOP_RPM = 200, 7000

def furniture():
    c = Part()
    for x in (DX, -DX):                                                  # upright, square seats, their backs and headrests high
        c.prism_x([(-.190, ZF - .02), (.20, ZF - .02), (.40, ZF + .80), (.29, ZF + .82), (.17, ZF + .29), (-.200, ZF + .32)], x - .26, x + .26, SEAT)
        c.prism_x([(.33, ZF + .85), (.40, ZF + .84), (.44, ZF + 1.00), (.37, ZF + 1.02)], x - .13, x + .13, SEAT)
    xb = .62
    c.prism_x([(.64, ZF - .02), (1.02, ZF - .02), (1.20, ZF + .72), (1.10, ZF + .74), (1.00, ZF + .29), (.64, ZF + .31)], -.46, .46, SEAT)
    c.box((-xb, 1.17, ZL - .01), (xb, 2.36, ZL + .012), HARD)                                            # the load floor
    xd = .725
    c.prism_x([(YD0 + .01, .66), (YD0 + .20, .68), (YD0 + .25, .76), (YD0 + .20, .90), (YD0 + .01, .935)], -xd, xd, HARD)
    c.prism_x([(YD0 + .10, .76), (YD0 + .255, .78), (YD0 + .222, .955), (YD0 + .10, .970)], -.13, DX + .21, HARD)       # the raised part, from the driver's door to the middle
    c.prism_x([(YD0 + .235, .748), (YD0 + .262, .756), (YD0 + .258, .786), (YD0 + .235, .786)], -xd, xd, WOOD)             # a strip of wood across
    c.prism([(-.14, YD0 + .10, ZF - .02), (.14, YD0 + .10, ZF - .02), (.14, YD0 + .10, .76), (-.14, YD0 + .10, .76)], (0, 1, 0), 0, .14, HARD)   # the middle console
    P = lambda sx, t, h=0.0: DC + V((sx, 0, 0)) + DUP * t + DN * h
    def mark(pts, m):                                                   # a flat mark on a dial, facing the driver
        pts = [V(q) for q in pts]
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(DN) < 0: pts = pts[::-1]
        c.add(pts, [list(range(len(pts)))], m)
    def ray(cx, deg, r0, r1, hw, m):                                    # deg clockwise from straight up, as the driver sees it
        a = math.radians(deg); dd = V((-math.sin(a), math.cos(a))); p = V((dd.y, -dd.x))
        mark([P(cx + dd.x * r + p.x * w, dd.y * r + p.y * w, .0095) for r, w in ((r0, -hw), (r0, hw), (r1, hw), (r1, -hw))], m)
    c.slab(DC, DN, (1, 0, 0), .34, .125, .004, .012, FACE)
    for name, cx in DIALS.items(): c.disc(P(cx, 0), DN, (1, 0, 0), .055, 8, .008, .004, DIALC)
    n = TOP_KMH // 20
    for k in range(n + 1): ray(DIALS["needle_speed"], -135 + 270 / n * k, .038, .051, .003, "white")      # every 20 km/h
    n = TOP_RPM // 1000
    for k in range(n + 1): ray(DIALS["needle_revs"], -135 + 270 / n * k, .038, .051, .003, "red" if k >= 6 else "white")   # every 1000 rpm
    c.box((-.10, -.42, ZF - .02), (.10, .60, ZF + .09), HARD)                                             # tunnel
    c.prism([(-.02, .24, ZF + .08), (.02, .24, ZF + .08), (.02, .27, ZF + .08), (-.02, .27, ZF + .08)], (0, -1, .45), 0, .24, HARD)   # handbrake
    for x, w in ((DX + .13, .06), (DX + .02, .07), (DX - .10, .05)):                                      # pedals, hung from the footwell's top
        c.slab((x, -.840, .41), (0, 1, .3), (1, 0, 0), w, .08, .008, .012, SEAT)
        c.box((x - .01, -.856, .43), (x + .01, -.842, .62), HARD)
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
    """Origin at the hub; rim in local XZ, 0.390 across (estimate); the column along local +Y, away from the driver."""
    p = Part(); n = 12; Rr = .195 - .013; s = .013; vs = []; fs = []
    for i in range(n):
        a = 2 * math.pi * i / n; cx, cz = math.cos(a), math.sin(a)
        vs += [((Rr + s) * cx, 0, (Rr + s) * cz), (Rr * cx, -s, Rr * cz), ((Rr - s) * cx, 0, (Rr - s) * cz), (Rr * cx, s, Rr * cz)]
    for i in range(n):
        for j in range(4): fs.append([4 * i + j, 4 * i + (j + 1) % 4, 4 * ((i + 1) % n) + (j + 1) % 4, 4 * ((i + 1) % n) + j])
    p.add(vs, fs, HARD)
    p.box((-Rr, -.008, -.020), (Rr, .012, .020), HARD)                   # the spoke, across
    p.box((-.020, -.008, -Rr), (.020, .012, -.02), HARD)                 # and down
    p.box((-.075, -.016, -.060), (.075, .030, .050), HARD)               # a broad square pad
    p.box((-.025, .030, -.025), (.025, .180, .025), HARD)                # column, into the dashboard
    t = math.radians(24); y = V((0, -math.cos(t), -math.sin(t))); x = V((-1, 0, 0)); z = x.cross(y)
    return node("steering_wheel", part_mesh("steering_wheel", p), root, (x, y, z), V((DX, -.245, .865)))

def gear_lever(root):
    """Origin at its pivot on the tunnel; written standing in neutral along local Z."""
    p = Part(); p.box((-.010, -.010, 0), (.010, .010, .20), HARD); p.box((-.024, -.024, .19), (.024, .024, .24), FACE)
    t = math.radians(14); y = V((0, math.cos(t), -math.sin(t))); x = V((1, 0, 0)); z = x.cross(y)
    return node("gear_lever", part_mesh("gear_lever", p), root, (x, y, z), V((0, -.10, ZF + .08)))

def rear_axle(root):
    """The live axle, midway between the rear wheels' centres: its tube, and the final drive's housing that shows under the floor (sizes: estimates)."""
    p = Part(); p.disc((.600, 0, 0), (1, 0, 0), (0, 1, 0), .040, 8, 0, 1.200, DARK)
    rg = lambda y, r: [V((r * math.cos(math.pi * (k + .5) / 4), y, r * math.sin(math.pi * (k + .5) / 4))) for k in range(8)]
    p.loft([rg(-.150, .055), rg(-.060, .125), rg(.060, .125), rg(.130, .070)], DARK)
    return node("axle_rear", part_mesh("axle_rear", p), root, ((1, 0, 0), (0, 1, 0), (0, 0, 1)), V((0, YR, WHEELS["wheel_rl"][2])))

def camera(root):
    cd = bpy.data.cameras.new("camera_forward"); cd.sensor_fit = "VERTICAL"; cd.angle_y = math.radians(75); cd.clip_start = .05
    o = bpy.data.objects.new("camera_forward", cd); root.users_collection[0].objects.link(o); o.parent = root
    t = math.radians(4.6); z = V((0, math.cos(t), math.sin(t))); x = V((-1, 0, 0)); y = z.cross(x)
    m = Matrix.Identity(4)
    for i, col in enumerate((x, y, z)):
        for j in range(3): m[j][i] = col[j]
    for j, v in enumerate((DX, .12, 1.165)): m[j][3] = v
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
    needle("needle_speed", root); needle("needle_revs", root); steering_wheel(root); gear_lever(root); rear_axle(root); camera(root)
    bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)
    bpy.context.view_layer.update()
    lo = [1e9] * 3; hi = [-1e9] * 3
    for n in ("body", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr"):
        o = ob[n]
        for v in o.data.vertices:
            w = o.matrix_world @ v.co
            for i in range(3): lo[i] = min(lo[i], w[i]); hi[i] = max(hi[i], w[i])
    print("OUT size: length %.3f (published 4.840; nose %.3f, tail %.3f)  width with mirrors %.3f, without %.3f (published 1.710)  height %.3f (published 1.460)" % (hi[1] - lo[1], lo[1], hi[1], hi[0] - lo[0], R.width, hi[2]))
    bm = bmesh.new(); bm.from_mesh(ob["body"].data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    print("OUT body: %d open edges, where the room's lining, which is the cabin's, joins the window frames" % sum(1 for e in bm.edges if len(e.link_faces) != 2))
    bm.free()
    print("OUT proud parts: %d triangles" % (tris_of(ob["body"]) + tris_lining - sh["tris"]))
    cnt = {}
    for q in ob["body"].data.polygons: k = ob["body"].data.materials[q.material_index].name; cnt[k] = cnt.get(k, 0) + 1
    print("OUT body by material:", cnt)
    for n in ("body", "glass", "cabin", "wheel_fl", "steering_wheel", "needle_speed", "gear_lever", "axle_rear"): print("OUT %-14s %s" % (n, checks(ob[n])))
    print("OUT materials:", sorted(m.name for m in bpy.data.materials if m.users))
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, CAR + ".blend"))
    if REN != "-":
        sun = rig()
        V2 = {"front": ((-4.9, -6.4, 2.4), (0, .05, .62), 62, -130), "rear": ((4.9, 6.6, 2.4), (0, -.05, .62), 62, 55),
              "side": ((-15.0, 0.12, 1.0), (0, .12, .70), 100, -150), "nose": ((0, -14, .9), (0, 0, .75), 170, -150),
              "tail": ((0, 13, 1.0), (0, 0, .70), 170, 40), "low": ((-3.4, -4.6, .95), (0, -.3, .62), 60, -130),
              "wheel": ((-2.6, -2.3, .55), (-.7, -1.325, .30), 90, -150)}
        VIEWS.clear(); VIEWS.update(V2)
        for v in VIEWS: shoot(v, os.path.join(REN, "%s.png" % v), sun)
        sc.camera = ob["camera_forward"]; sc.render.resolution_x, sc.render.resolution_y = 960, 540; sc.render.filepath = os.path.join(REN, "eye.png")
        bpy.ops.render.render(write_still=True)
main()
