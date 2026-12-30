# La Paciosa, the saloon: one model for the driven and the parked car, built to models/STYLE.md.
# Run:  blender -b --python-exit-code 1 --python models/cars/paciosa/build/001-build.py -- models/cars/paciosa/start.glb target/models/paciosa
# Writes <out>/paciosa.blend and <out>/paciosa.glb. The game draws the parked car from the same file: its body, glass and wheels.
#
# Axes: nose to -Y, Z up, metres, +X the car's left (the driver's side). Origin on the ground,
# mid-wheelbase. Wheel, axle, steering-wheel, needle, lever and camera nodes are taken from the
# starting file where they stand; only meshes are replaced.
#
# Where the figures come from:
# - wheelbase 2.578, track 1.422, width 1.700: the dimensioned four-view sheet of the car's first series
#   (scale 1:10, read from a photograph of the sheet). Length 4.340: the later series', whose figures the
#   physics has (the sheet's is 4.280).
# - height 1.362: the physics' published figure (the sheet's own height figure is not legible).
# - overhangs 0.771 / 0.991: the sheet's 0.745 / 0.957, both longer in proportion to make the length
#   (estimate: no figure of the later series' overhangs found).
# - profile heights and stations (bonnet, cowl, belt, roof edges, hip, deck, arches, bumpers, lamps,
#   door lines, pillars): measured on the same side, front and rear views, +-0.015.
# - tyre 185/70 R13 (radius 0.2947, width 0.185): the physics (the sheet shows 165 SR 13).
# - what the sheet does not give (wall thickness, cabin furniture, details' depth): estimates.
import bpy, bmesh, sys, math, os
from mathutils import Vector as V

argv = sys.argv[sys.argv.index("--") + 1:]
SRC, OUT = argv[0], argv[1]

# ---------------------------------------------------------------- materials
def lin(h):
    def f(c):
        c /= 255.0
        return c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4
    return tuple(f(int(h[i:i + 2], 16)) for i in (0, 2, 4))
ROLE = {"paint": (.570, .319, .022), "dark": (.010, .010, .012), "chrome": (.748, .768, .828), "lamp": (1.0, .955, .692),
        "amber": (1.0, .342, .013), "red": (.604, .007, .005), "plate": (.787, .787, .711), "tyre": (.006, .006, .007),
        "white": (.9, .9, .9)}
def mat(name):
    m = bpy.data.materials.get(name)
    if not m:
        m = bpy.data.materials.new(name); m.use_nodes = True
        col = ROLE[name] if name in ROLE else lin(name[2:8])
        m.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (*col, 1)
    if name != "glass":
        b = m.node_tree.nodes["Principled BSDF"]; b.inputs["Roughness"].default_value = .5; b.inputs["Metallic"].default_value = 0
    m.use_backface_culling = True
    return m
PAINT, DARK, RUBBER = "paint", "dark", "c_131314"
LINING, HEAD, TAN, WOOD, FACE, MARK, NEEDLE, SEATDK = "c_29292B", "c_D6CFBA", "c_805430", "c_573017", "c_0A0A0B", "c_EBEBE0", "c_FF6B0D", "c_5C3B21"

# ---------------------------------------------------------------- solids (as il Camoscio's build)
class Part:
    def __init__(s): s.v = []; s.f = []; s.backs = True; s.unseen = set()   # backs: slabs and discs keep the face sunk in the body
    def add(s, verts, faces, m):
        o = len(s.v); s.v += [V(p) for p in verts]
        for f in faces:
            idx, fm = (f if isinstance(f, tuple) else (f, m))
            s.f.append(([o + i for i in idx], fm))
        return s
    def prism(s, outline, n, d0, d1, m, m_top=None, back=True, top=True, skip=()):
        """back=False leaves out the face at d0, top=False the one at d1, skip the side faces of those numbers:
        for faces sunk in another solid, which are never seen. The solid is made whole, so that its faces are
        turned outwards as one, and the unseen faces are taken out after that (fill_mesh)."""
        n = V(n).normalized(); k = len(outline)
        verts = [V(p) + n * d1 for p in outline] + [V(p) + n * d0 for p in outline]
        faces = [(list(range(k)), m_top or m), list(range(2 * k - 1, k - 1, -1))]
        faces += [[i, (i + 1) % k, k + (i + 1) % k, k + i] for i in range(k)]
        f0 = len(s.f); s.unseen |= {f0 + i for i in ([] if top else [0]) + ([] if back else [1]) + [2 + j for j in skip]}
        return s.add(verts, faces, m)
    def slab(s, c, n, u, w, h, proud, sink, m, m_top=None):
        c = V(c); n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized(); v = n.cross(u)
        return s.prism([c - u * w / 2 - v * h / 2, c + u * w / 2 - v * h / 2, c + u * w / 2 + v * h / 2, c - u * w / 2 + v * h / 2], n, -sink, proud, m, m_top, back=s.backs)
    def box(s, lo, hi, m):
        return s.prism([(lo[0], lo[1], lo[2]), (hi[0], lo[1], lo[2]), (hi[0], hi[1], lo[2]), (lo[0], hi[1], lo[2])], (0, 0, 1), 0, hi[2] - lo[2], m)
    def disc(s, c, n, u, r, sides, proud, sink, m, m_top=None):
        c = V(c); n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized(); v = n.cross(u)
        return s.prism([c + (u * math.cos(a) + v * math.sin(a)) * r for a in [2 * math.pi * (i + .5) / sides for i in range(sides)]], n, -sink, proud, m, m_top, back=s.backs)
    def prism_x(s, prof, x0, x1, m):
        return s.prism([(x0, y, z) for y, z in prof], (1, 0, 0), 0, x1 - x0, m)
    def loft(s, rings, m, mats=None):
        k = len(rings[0]); verts = [p for r in rings for p in r]; faces = [list(range(k)), list(range(len(verts) - k, len(verts)))]
        for i in range(len(rings) - 1):
            for j in range(k):
                f = [i * k + j, i * k + (j + 1) % k, (i + 1) * k + (j + 1) % k, (i + 1) * k + j]
                faces.append((f, mats(i, j)) if mats else f)
        return s.add(verts, faces, m)

def fill_mesh(me, part, tri=False):
    names = []
    for _, m in part.f:
        if m not in names: names.append(m)
    bm = bmesh.new(); vs = [bm.verts.new(p) for p in part.v]; unseen = []
    for k, (idx, m) in enumerate(part.f):
        try: f = bm.faces.new([vs[i] for i in idx])
        except ValueError: continue
        f.material_index = names.index(m)
        if k in part.unseen: unseen.append(f)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-6)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bmesh.ops.delete(bm, geom=[f for f in unseen if f.is_valid], context="FACES")
    if tri: bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")
    bm.to_mesh(me); bm.free()
    for n in names: me.materials.append(mat(n))

def to_obj(name, part, tri=False):
    me = bpy.data.meshes.new(name); fill_mesh(me, part, tri)
    o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); return o

def volume(o):
    bm = bmesh.new(); bm.from_mesh(o.data); v = bm.calc_volume(); n = len(bm.faces); bm.free(); return v, n

def boolean(target, part, what, op="DIFFERENCE"):
    cut = to_obj("cutter", part, True)
    m = target.modifiers.new("b", "BOOLEAN"); m.operation = op; m.object = cut; m.solver = "EXACT"; m.material_mode = "TRANSFER"
    dg = bpy.context.evaluated_depsgraph_get(); dg.update()
    me = bpy.data.meshes.new_from_object(target.evaluated_get(dg))
    target.modifiers.clear(); old = target.data; target.data = me; bpy.data.meshes.remove(old)
    cm = cut.data; bpy.data.objects.remove(cut); bpy.data.meshes.remove(cm)
    v, n = volume(target); print("OUT   cut %-14s -> faces %5d volume %.4f" % (what, n, v))

def newell(pts):
    n = V((0, 0, 0))
    for i in range(len(pts)):
        a, b = pts[i], pts[(i + 1) % len(pts)]
        n += V(((a.y - b.y) * (a.z + b.z), (a.z - b.z) * (a.x + b.x), (a.x - b.x) * (a.y + b.y)))
    return n.normalized()

def inset(pts, margins, hint):
    pts = [V(p) for p in pts]; k = len(pts); n = newell(pts)
    if n.dot(V(hint)) < 0:
        pts = pts[::-1]; margins = [margins[(k - 2 - j) % k] for j in range(k)]; n = -n
    u = (pts[1] - pts[0]).normalized(); v = n.cross(u); o = pts[0]
    p2 = [((p - o).dot(u), (p - o).dot(v)) for p in pts]
    lines = []
    for i in range(k):
        a, b = p2[i], p2[(i + 1) % k]; dx, dy = b[0] - a[0], b[1] - a[1]; l = math.hypot(dx, dy)
        nx, ny = -dy / l, dx / l
        lines.append(((a[0] + nx * margins[i], a[1] + ny * margins[i]), (dx, dy)))
    out = []
    for i in range(k):
        (p, d), (q, e) = lines[i - 1], lines[i]
        den = d[0] * e[1] - d[1] * e[0]; t = ((q[0] - p[0]) * e[1] - (q[1] - p[1]) * e[0]) / den
        out.append(o + u * (p[0] + d[0] * t) + v * (p[1] + d[1] * t))
    return out, n

def mx(p): p = V(p); return V((-p.x, p.y, p.z))
def full(h): return [V(q) for q in h] + [mx(q) for q in h[-2:0:-1]]
def lerp(a, b, t): return [V(p) + (V(q) - V(p)) * t for p, q in zip(a, b)]

def sweep(path, normals, g, depth, proud=.03):
    """A groove's cutter along points on the skin: path[i] -> path[i+1] lies on a flat panel whose
    outward normal is normals[i]. Corners and folds are mitred, so the cutter is one closed solid."""
    path = [V(p) for p in path]; m = len(path); rings = []
    d = [(path[i + 1] - path[i]).normalized() for i in range(m - 1)]
    def lines(i):
        n = V(normals[i]).normalized(); s = n.cross(d[i])
        k = (depth + proud) / depth          # a V: g wide at the skin, its point at the groove's depth
        return [(path[i] + s * (sg * g / 2) + n * h, d[i]) for sg, h in ((0, -depth), (k, proud), (-k, proud))]
    def hit(line, p0, pn):
        a, dd = line; return a + dd * ((p0 - a).dot(pn) / dd.dot(pn))
    rings.append([hit(l, path[0], d[0]) for l in lines(0)])
    for k in range(1, m):
        pn = d[k - 1] if k == m - 1 else (d[k - 1] + d[k]).normalized()
        rings.append([hit(l, path[k], pn) for l in lines(k - 1)])
    return Part().loft(rings, DARK)

# ---------------------------------------------------------------- the car's figures
WB_F, WB_R = -1.3745, 1.2045                 # wheel centres along the car (the starting file's nodes)
NOSE, TAIL = WB_F - .771, WB_R + .991        # bumper faces: length 4.340
W = .834                                     # skin's half width; handles and bumper ends stand to 0.850
T = .045                                     # wall
ZB = .22                                     # sill's underside
RA, ZA, X_IN = .365, .31, .56                # arch radius, its centre's height, housing's inner face
Y_COWL, Y_HEAD, Y_F1, Y_F2, Y_ROOFR, Y_RWB = -.798, -.32, .0, .45, 1.13, 1.509
BELT = .915                                  # glass base on the side plane
def side_x(z): return .74 - .14 * (z - BELT) / .355          # the side glass plane
def skin_x(z): return .815 + (z - .33) / .29 * .019 if z <= .62 else .834 - (z - .62) / .255 * .039
N_LOW = V((.29, 0, -.019)).normalized(); N_UP = V((.255, 0, .039)).normalized()
def zbon(y): return .835 + (y + 1.97) * (.925 - .835) / (Y_COWL + 1.97)      # bonnet plane
Y_I0 = 2.03
def zdeck(y): return .955 + (y - Y_RWB) * (.872 - .955) / (Y_I0 - Y_RWB)       # deck plane

def stations():
    def low(zb, lift=0.0): return [(0, zb), (.76, zb), (.815, max(.33, zb + .08)), (W, .62)]
    def st(y, pts): return [V((x, y, z)) for x, z in pts]
    nose_y = lambda z: NOSE + .0345 + (.80 - z) * .04
    A = [V((x, nose_y(z), z)) for x, z in [(0, .39), (.69, .39), (.74, .45), (.76, .62), (.745, .78), (.72, .812), (.70, .822), (.62, .822), (0, .822)]]
    def front(y, zb, x7=.655):
        zt = zbon(y); return st(y, low(zb) + [(.795, zt - .05), (.74, zt - .01), (.735, zt), (x7, zt), (0, zt)])
    B = front(-1.97, .30); C = front(-1.76, .25); M1 = front(-.99, ZB); D = front(Y_COWL, ZB, .715)
    def roofed(y, z7, z8, belt=BELT, x7=.50): return st(y, low(ZB) + [(.795, .875), (side_x(belt), belt), (.60, 1.27), (x7, z7), (0, z8)])
    E = roofed(Y_HEAD, 1.324, 1.334, x7=.575); F1 = roofed(Y_F1, 1.338, 1.352); F2 = roofed(Y_F2, 1.346, 1.362)
    G = roofed(Y_ROOFR, 1.280, 1.288, .9275)
    H = st(Y_RWB, low(ZB) + [(.80, .905), (side_x(.945), .945), (.70, .955), (.62, .955), (0, .955)])
    I0 = st(Y_I0, [(0, .40), (.76, .40), (.815, .46), (W, .62), (.80, .825), (.765, .86), (.74, .872), (.66, .872), (0, .872)])
    J = lerp(H, I0, (1.60 - Y_RWB) / (Y_I0 - Y_RWB))
    for i, (x, z) in enumerate([(0, .30), (.76, .30), (.815, .38)]): J[i] = V((x, 1.60, z))
    tail_y = lambda z: TAIL - .0465 - (.86 - z) * .05
    I = [V((x, tail_y(z), z)) for x, z in [(0, .45), (.69, .45), (.74, .50), (.76, .62), (.745, .815), (.72, .85), (.70, .862), (.62, .862), (0, .862)]]
    return dict(A=A, B=B, C=C, M1=M1, D=D, E=E, F1=F1, F2=F2, G=G, H=H, J=J, I0=I0, I=I, nose_y=nose_y, tail_y=tail_y)

def arch_prof(yc):
    pts = [(yc + RA, -.05)] + [(yc + RA * math.cos(math.pi * i / 8), ZA + RA * math.sin(math.pi * i / 8)) for i in range(9)] + [(yc - RA, -.05)]
    return pts

def cavity(R):
    ZF, ZS = .27, .71
    def inner(ring, roofed, rear):
        p4, p5, p6, p7, p8 = ring[4:9]
        if roofed: up = [(p4.x - T, p4.z), (p5.x - .025, p5.z - .01), (p6.x - .03, p6.z - .012), (p7.x - .02, p7.z - .028), (0, p8.z - .028)]
        else: up = [(p4.x - T, p4.z - .01), (p5.x - T, p5.z - .03), (p6.x - T, p6.z - .04), (p7.x - .035, p7.z - .04), (0, p8.z - .04)]
        lowp = [(0, .33), (.53, .33), (.53, ZS), (.775, ZS)] if rear else [(0, ZF), (.74, ZF), (.775, ZS), (.775, ZS)]
        return [V((x, ring[0].y, z)) for x, z in lowp + up]
    foot = lambda y: [V((x, y, z)) for x, z in [(0, .25), (.52, .25), (.52, .62), (.52, .62), (.52, .62), (.52, .62), (.35, .62), (.17, .62), (0, .62)]]
    y8 = .80; mid = lerp(R["F2"], R["G"], (y8 - Y_F2) / (Y_ROOFR - Y_F2)); ye = 1.55
    end = lerp(R["H"], R["I0"], (ye - Y_RWB) / (Y_I0 - Y_RWB))
    rings = [foot(-1.0), foot(Y_COWL), inner(R["D"], False, False), inner(R["E"], True, False),
             inner(mid, True, False), inner(mid, True, True), inner(R["G"], True, True),
             inner(R["H"], False, True), inner(end, False, True)]
    k = 16
    def mats(i, j):                         # the headlining over the roof, the rest dark
        return HEAD if (3 <= i <= 5 and j in (6, 7, 8, 9)) or (2 <= i <= 6 and j in (5, 10)) else LINING
    return Part().loft([full(r) for r in rings], LINING, mats)

def build_body(R):
    order = ["A", "B", "C", "M1", "D", "E", "F2", "G", "H", "J", "I0", "I"]        # F1 left out: the roof there is 6 mm off the line from E to F2
    body = to_obj("body_new", Part().loft([full(R[k]) for k in order], PAINT), True)
    v, n = volume(body); print("OUT   hull faces %d volume %.4f" % (n, v))
    boolean(body, cavity(R), "room")
    a = Part()
    for yc in (WB_F, WB_R):
        a.prism_x(arch_prof(yc), X_IN, W + .2, DARK); a.prism_x(arch_prof(yc), -W - .2, -X_IN, DARK)
    boolean(body, a, "wheel housings")
    # shut lines
    g = .01; yd0, yB, yd1 = -.770, .4495, 1.105; zb, zt = .36, .875
    for sg in (1, -1):
        f = (lambda y, z: V((sg * skin_x(z), y, z)))
        nl, nu = V((sg * N_LOW.x, 0, N_LOW.z)), V((sg * N_UP.x, 0, N_UP.z))
        yx = yd1 - (.74 - .62) / (.74 - .48) * (yd1 - .84)
        path = [f(yd0, zt), f(yd0, .62), f(yd0, zb), f(.82, zb), f(.84, .48), f(yx, .62), f(yd1, .74), f(yd1, zt)]
        boolean(body, sweep(path, [nu, nl, nl, nl, nl, nu, nu], g, g), "doors %+d" % sg)
        boolean(body, sweep([f(yB, zb), f(yB, .62), f(yB, zt)], [nl, nu], g, g - .002), "pillar line %+d" % sg)
    nB = newell([mx(R["B"][7]), R["B"][7], R["D"][7], mx(R["D"][7])]); nB = nB if nB.z > 0 else -nB
    nD = newell([mx(R["H"][7]), R["H"][7], R["I0"][7], mx(R["I0"][7])]); nD = nD if nD.z > 0 else -nD
    # Each lid's line is one outline: down both sides and across at the screen's end, running out over the nose
    # or the tail. A line that stops in the middle of a panel leaves a notch there, and the panel can then only
    # be cut into long thin triangles fanning from it.
    yn, yt = NOSE - .02, TAIL + .02
    boolean(body, sweep([(-.69, yn, zbon(yn)), (-.69, -.83, zbon(-.83)), (.69, -.83, zbon(-.83)), (.69, yn, zbon(yn))], [nB, nB, nB], g, g), "bonnet line")
    boolean(body, sweep([(-.645, yt, zdeck(yt)), (-.645, 1.56, zdeck(1.56)), (.645, 1.56, zdeck(1.56)), (.645, yt, zdeck(yt))], [nD, nD, nD], g, g), "boot line")
    # windows: holes through the wall, panes 1 cm behind the skin
    glass = Part(); wins = {}; panes = []
    def window(name, pts, margins, hint):
        o, n = inset(pts, margins, hint); wins[name] = (o, n)
        boolean(body, Part().prism(o, n, -.12, .06, RUBBER), name)
        o2, _ = inset(pts, [m - .012 for m in margins], hint)
        # a pane is one sheet, facing out, its corners the frame's own where the frame is cut (split_frames): the game
        # draws a window from outside only, clear from the seat, and a pane that meets the body needs no rim from it
        panes.append(([q - n * GLASS_IN for q in o], "glass", n))
    D, E, G, H = R["D"], R["E"], R["G"], R["H"]
    window("screen", [mx(D[7]), D[7], E[7], mx(E[7])], [.05, .012, .02, .012], (0, -1, 1))
    window("rear window", [mx(H[7]), H[7], G[7], mx(G[7])], [.025, .02, .02, .02], (0, 1, 1))
    for sg in (1, -1):
        P = lambda y, z: V((sg * side_x(z), y, z))
        window("front door %+d" % sg, [P(-.735, .94), P(.419, .94), P(.419, 1.245), P(-.34, 1.245)], [0, 0, 0, 0], (sg, 0, .3))
        window("rear door %+d" % sg, [P(.485, .94), P(1.02, .94), P(.80, 1.245), P(.485, 1.245)], [0, 0, 0, 0], (sg, 0, .3))
    # the underside is trim
    me = body.data
    if DARK not in [m.name for m in me.materials]: me.materials.append(mat(DARK))
    di = [m.name for m in me.materials].index(DARK); pi = [m.name for m in me.materials].index(PAINT)
    for q in me.polygons:
        if q.material_index == pi and q.normal.z < -.9 and q.center.z < .5: q.material_index = di

    # ------------------------------------------------ what stands proud
    d = Part(); d.backs = False               # what is sunk in the body has no back face
    def bumper(tip, sign, z0, z1, yb, yc):
        # tip: the face; yb: the body's face there less 1 cm; yc: where the corner meets the side
        ye = yc - sign * .09
        outer = [(-.85, ye), (-.85, tip - sign * .09), (-.78, tip), (.78, tip), (.85, tip - sign * .09), (.85, ye)]
        innr = [(.815, ye), (.815, yc - sign * .005), (.735, yb), (-.735, yb), (-.815, yc - sign * .005), (-.815, ye)]
        d.prism([(x, y, z0) for x, y in outer + innr], (0, 0, 1), 0, z1 - z0, "chrome", skip=range(6, 11))     # less the faces against the body
    bumper(NOSE, -1, .455, .535, R["nose_y"](.5) + .01, -1.97)
    bumper(TAIL, 1, .49, .57, R["tail_y"](.53) - .01, 2.03)
    on_nose = lambda x, z: V((x, R["nose_y"](z), z)); nN = V((0, -1, -.04)).normalized()
    d.slab(on_nose(0, .655), nN, (1, 0, 0), 1.36, .19, .014, .012, DARK)                       # grille, the lamps set in it
    for dz in (-.045, .045): d.slab(on_nose(0, .655 + dz), nN, (1, 0, 0), .92, .016, .026, .012, "chrome")
    for sg in (1, -1):
        d.disc(on_nose(sg * .575, .655), nN, (1, 0, 0), .088, 8, .032, .012, "chrome", "lamp")
        a3, b3 = R["A"][3], R["B"][3]; c = (a3 + b3) / 2; u = (b3 - a3); n = V((-u.y, u.x, 0)).normalized()   # the wing corner
        c = V((sg * c.x, c.y, .655)); n = V((sg * n.x, n.y, 0)); n = n if n.y < 0 else -n
        d.slab(c, n, (0, 0, 1), .15, .075, .020, .014, "amber")
    d.slab(on_nose(0, .42), nN, (1, 0, 0), .50, .10, .014, .012, "plate")
    # the raised centre of the bonnet, widening back to the screen
    y0, y1 = -1.965, -.84
    d.prism([(-.16, y0, zbon(y0)), (.16, y0, zbon(y0)), (.58, y1, zbon(y1)), (-.58, y1, zbon(y1))], nB, -.012, .020, PAINT, back=False)
    on_tail = lambda x, z: V((x, R["tail_y"](z), z)); nT = V((0, 1, -.05)).normalized()
    for sg in (1, -1):
        d.slab(on_tail(sg * .68, .665), nT, (1, 0, 0), .11, .11, .022, .012, "red")
        d.slab(on_tail(sg * .68, .765), nT, (1, 0, 0), .11, .07, .022, .012, "amber")
    d.slab(on_tail(0, .70), nT, (1, 0, 0), .50, .11, .014, .012, "plate")
    for sg in (1, -1):
        n = (sg * N_UP.x, 0, N_UP.z)
        for y in (.30, .975): d.slab((sg * skin_x(.80), y, .80), n, (0, 1, 0), .12, .030, .016, .012, "chrome")
    so, sn = wins["screen"]; a, b = so[0], so[1]                                                 # wipers
    if a.x > b.x: a, b = b, a
    u = (b - a).normalized(); v = sn.cross(u); v = v if v.z > 0 else -v; mid = (a + b) / 2
    wipers = []                                                                                 # flat blades, 6 mm off the glass
    for off in (-.10, .42):
        c = mid + u * (off - .12) + v * .035 + sn * (-.010 + .006)
        wipers.append(([c - u * .20 - v * .011, c + u * .20 - v * .011, c + u * .20 + v * .011, c - u * .20 + v * .011], DARK, sn))
        wipers.append(([q - sn * .001 for q in wipers[-1][0]], DARK, -sn))      # and its back, seen from the seat
    width = 2 * max(abs(q.x) for q in d.v)
    d.backs = True; d.disc((.45, 2.094, .33), (0, 1, 0), (0, 0, 1), .028, 5, .075, .10, "chrome"); d.backs = False       # tailpipe, closed at both ends
    d.prism([(.79, -.675, .862), (.79, -.655, .862), (.79, -.655, .884), (.79, -.675, .884)], (1, 0, 0), 0, .08, DARK, back=False, top=False)   # the driver's door mirror: stalk, its ends in the door and the head
    d.box((.855, -.685, .874), (.955, -.650, .944), DARK)                                        # and its head, 10 x 7 cm
    return body, d, panes, wins, width, wipers

def shared(name):                                # the steps all cars share: models/shared
    return open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", name)).read()
CLEAN = dict(crumb=5e-5, short=.006, glass_in=.010, frame=RUBBER, middle=("paint",), blade=0)
exec(shared("start.py"))
exec(shared("clean.py"))
exec(shared("check.py"))
KNOWN = [        # faces left out though an eye outside can reach their backs; open until they are closed. (node, colour, middle in mm)
    ('body', 'dark', 843, -675, 877),
    ('body', 'dark', 843, -668, 862),
    ('body', 'dark', 843, -655, 869),
]

def wheel(side):
    """12 sides, a chamfered shoulder, a domed bright cap, a flat inner face: 94 triangles. side: +1 the outer face at +X."""
    w, Rr, rf = .0925, .2947, .150; n = 12; vs = []; fs = []
    prof = [(-w, Rr), (w - .025, Rr), (w, Rr - .032), (w - .012, rf)]
    k = len(prof)
    for i in range(n):
        a = 2 * math.pi * i / n
        vs += [(side * x, r * math.cos(a), r * math.sin(a)) for x, r in prof]
    co = len(vs); vs += [(side * (w + .012), 0, 0)]
    for i in range(n):
        a, b = k * i, k * ((i + 1) % n)
        fs += [([a + j, b + j, b + j + 1, a + j + 1], "tyre") for j in range(k - 1)] + [([a + k - 1, b + k - 1, co], "chrome")]
    fs.append(([k * i for i in range(n)][::-1], "tyre"))                    # the inner face, flat
    return Part().add(vs, fs, "tyre")

def furniture(ob):
    c = Part(); t = Part(); flats = []; zf = .27
    sp = [(-.42, zf - .02), (.14, zf - .02), (.22, zf + .22), (.36, zf + .72), (.27, zf + .74), (.12, zf + .26), (-.42, zf + .22)]
    for x in (.37, -.37):
        c.prism_x(sp, x - .23, x + .23, TAN)
        c.prism_x([(.27, zf + .72), (.35, zf + .72), (.38, zf + .90), (.30, zf + .91)], x - .12, x + .12, TAN)
    c.prism_x([(.62, .26), (1.12, .26), (1.22, .52), (1.40, .88), (1.31, .90), (1.10, .56), (.62, .52)], -.52, .52, TAN)
    t.box((-.54, 1.36, .85), (.54, 1.57, .89), LINING)                                            # shelf behind the bench
    yf = Y_COWL - .022
    t.prism_x([(yf, .58), (yf + .24, .62), (yf + .30, .80), (yf + .22, .882), (yf, .887)], -.765, .765, FACE)   # dashboard
    c.slab((-.30, yf + .262, .842), (0, .72, .69), (1, 0, 0), .78, .05, .012, .012, WOOD)        # the wood strip, passenger's side
    t.box((-.09, -.80, zf - .02), (.09, .75, zf + .07), LINING)                                   # tunnel
    t.prism([(-.02, .16, zf + .05), (.02, .16, zf + .05), (.02, .19, zf + .05), (-.02, .19, zf + .05)], (0, -1, .45), 0, .24, FACE)   # handbrake
    for x, z, w in ((.50, .40, .06), (.40, .40, .07), (.28, .37, .05)):                           # pedals: an arm and its pad
        t.prism_x([(-1.01, z - .01), (-.94, z - .045), (-.92, z + .04), (-1.01, z + .012)], x - w / 2, x + w / 2, SEATDK if False else "c_333336")
    t.box((-.10, -.365, 1.225), (.10, -.345, 1.284), FACE)
    t.box((-.015, -.36, 1.27), (.015, -.335, 1.325), FACE)                                         # mirror on the header
    for sg in (1, -1):                                                                             # door cards
        for y0, y1 in ((-.70, .38), (.52, .80)):
            c.slab((sg * (skin_x(.70) - T - .004), (y0 + y1) / 2, .64), (-sg, 0, 0), (0, 1, 0), y1 - y0, .36, .012, .02, TAN)
    # the instruments: a panel behind two dials, at the needles' own places and tilt
    ns, nr = ob["needle_speed"], ob["needle_revs"]
    M = ns.matrix_world.to_3x3(); n = (M @ V((0, -1, 0))).normalized(); up = (M @ V((0, 0, 1))).normalized(); rt = up.cross(n)
    mid = (ns.matrix_world.translation + nr.matrix_world.translation) / 2
    c.slab(mid - n * .016, n, rt, .32, .135, 0, .10, FACE)
    for o, full_scale, step, red_from in ((ns, 200.0, 20.0, None), (nr, 7000.0, 1000.0, 6000.0)):
        p = o.matrix_world.translation.copy()
        c.disc(p, n, up, .058, 8, 0, .02, "c_050506", "c_050506")
        k = int(round(full_scale / step))
        for i in range(k + 1):
            th = math.radians(-135 + 270 * i / k); dr = up * math.cos(th) + rt * math.sin(th); pr = n.cross(dr)
            r0, r1, hw = .040, .053, .0035
            q = [p + dr * r0 - pr * hw, p + dr * r0 + pr * hw, p + dr * r1 + pr * hw, p + dr * r1 - pr * hw]
            flats.append(([v + n * .0015 for v in q], "red" if red_from is not None and i * step >= red_from else MARK, n))
    # the column, from the hub away from the driver
    sw = ob["steering_wheel"]; S = sw.matrix_world.to_3x3(); ax = (S @ V((0, 1, 0))).normalized(); h = sw.matrix_world.translation
    u = ax.cross(V((1, 0, 0))).normalized(); r = .022
    c.prism([h + V((1, 0, 0)) * r + u * r, h - V((1, 0, 0)) * r + u * r, h - V((1, 0, 0)) * r - u * r, h + V((1, 0, 0)) * r - u * r], ax, .02, .30, FACE)
    return c, t, flats

def steering_wheel():
    """In the node's frame: rim in XZ, the column along +Y. 12-sided rim of square section, two spokes, a hub."""
    p = Part(); n = 12; R0, s = .190, .013; vs = []; fs = []
    for i in range(n):
        a = 2 * math.pi * i / n; ca, sa = math.cos(a), math.sin(a)
        for dr, dy in ((s, 0), (0, -s), (-s, 0), (0, s)): vs.append(((R0 + dr) * ca, dy, (R0 + dr) * sa))
    for i in range(n):
        a, b = 4 * i, 4 * ((i + 1) % n)
        for j in range(4): fs.append([a + j, a + (j + 1) % 4, b + (j + 1) % 4, b + j])
    p.add(vs, fs, FACE)
    p.disc((0, .012, 0), (0, -1, 0), (1, 0, 0), .050, 8, .030, .03, FACE, "c_333336")
    for sg in (1, -1): p.box((min(sg * .035, sg * .195), -.004, -.050), (max(sg * .035, sg * .195), .014, -.018), "c_9EA1A6")
    return p

def needle():      # in the node's frame: up the dial along +Z, the driver at -Y
    return Part().prism([(-.004, -.003, -.010), (.004, -.003, -.010), (.0025, -.003, .046), (-.0025, -.003, .046)], (0, -1, 0), 0, .004, NEEDLE)

def lever():       # in the node's frame: standing along +Z from its foot
    p = Part(); p.box((-.008, -.008, -.02), (.008, .008, .25), "c_9EA1A6"); p.box((-.022, -.022, .24), (.022, .022, .285), FACE); return p

# ---------------------------------------------------------------- checks
def tris_of(o): return sum(len(q.vertices) - 2 for q in o.data.polygons)
def checks(o):
    bm = bmesh.new(); bm.from_mesh(o.data); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
    open_e = sum(1 for e in bm.edges if len(e.link_faces) != 2); sliver = 0
    for f in bm.faces:
        L = max(e.calc_length() for e in f.edges); h = 2 * f.calc_area() / L if L > 0 else 0
        if h <= 0 or L / h > 8: sliver += 1
    S = set((round(v.co.x, 4), round(v.co.y, 4), round(v.co.z, 4)) for v in bm.verts)
    lone = sum(1 for q in S if (round(-q[0], 4) + 0.0, q[1], q[2]) not in S)
    bm.free(); return dict(tris=tris_of(o), open_edges=open_e, long_thin=sliver, no_mirror_twin=lone)

# ---------------------------------------------------------------- the build
open_start(SRC)
ob = bpy.data.objects
for n in ("cabin_trim_2",):
    if n in ob: bpy.data.objects.remove(ob[n])
R = stations()
body, det, panes, wins, width, wipers = build_body(R)
FRAMES = list(wins.values())
tmp = bpy.data.objects.new("t", body.data.copy()); bpy.context.scene.collection.objects.link(tmp); tmp.data = finish(tmp, mirror=True)
print("OUT shell alone:", checks(tmp)); bpy.data.objects.remove(tmp)
def swap(name, me):
    old = ob[name].data; ob[name].data = me; me.name = name
    if old.users == 0: bpy.data.meshes.remove(old)
# The room (lining and headlining) is the cabin's: the body is the shell, as a parked car is drawn.
ROOM = {LINING, HEAD}
room = bpy.data.objects.new("room", body.data.copy()); bpy.context.scene.collection.objects.link(room); room.data = finish(room, mirror=True, only=ROOM, frames=FRAMES)
swap("body", finish(body, det, mirror=True, flats=wipers, drop=ROOM, frames=FRAMES)); bpy.data.objects.remove(body)
g = bpy.data.objects.new("glass_new", bpy.data.meshes.new("g")); bpy.context.scene.collection.objects.link(g); swap("glass", finish(g, flats=panes)); bpy.data.objects.remove(g)
fc, ft, flats = furniture(ob); tb = to_obj("trim_new", ft); swap("cabin_trim", finish(tb)); bpy.data.objects.remove(tb); cb = to_obj("cabin_new", fc); swap("cabin", finish(cb, flats=flats)); bpy.data.objects.remove(cb)
room.matrix_world = ob["cabin"].matrix_world.inverted() @ room.matrix_world; room.data.transform(room.matrix_world); room.matrix_world = ob["cabin"].matrix_world
print("OUT room, now in the cabin:", tris_of(room))
with bpy.context.temp_override(active_object=ob["cabin"], selected_editable_objects=[ob["cabin"], room], selected_objects=[ob["cabin"], room]): bpy.ops.object.join()
me = ob["cabin"].data; used = set(q.material_index for q in me.polygons)       # the joined room brought the body's unused materials
for i in reversed(range(len(me.materials))):
    if i not in used: me.materials.pop(index=i)
for name, part in (("steering_wheel", steering_wheel()), ("needle_speed", needle()), ("needle_revs", needle()), ("gear_lever", lever())):
    t = to_obj("t", part); swap(name, finish(t)); bpy.data.objects.remove(t)
for nm in ("wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr"):
    side = 1 if ob[nm].matrix_world.translation.x > 0 else -1
    w = to_obj("w", wheel(side)); swap(nm, finish(w, angle=40)); bpy.data.objects.remove(w)
for o in ob:
    if o.type == "MESH":
        for q in o.data.polygons: q.use_smooth = True
bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)

lo = [1e9] * 3; hi = [-1e9] * 3
for n in ("body", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr"):
    o = ob[n]
    for v in o.data.vertices:
        w = o.matrix_world @ v.co
        for i in range(3): lo[i] = min(lo[i], w[i]); hi[i] = max(hi[i], w[i])
print("OUT size: length %.3f (published 4.340)  front %.3f rear %.3f  width with the mirror %.3f, without %.3f (sheet 1.700)  height %.3f (physics 1.362)  lowest body point %.3f"
      % (hi[1] - lo[1], lo[1], hi[1], hi[0] - lo[0], width, hi[2], min(v.co.z for v in ob["body"].data.vertices)))
total = 0
for o in sorted(ob, key=lambda o: o.name):
    if o.type == "MESH":
        c = checks(o); total += c["tris"]; print("OUT %-15s %s  %s" % (o.name, c, sorted(set(m.name for m in o.data.materials))))
print("OUT all triangles:", total)
bpy.context.view_layer.update(); check_car(KNOWN)        # stops here, before anything is written, when the car has a gap
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, "paciosa.blend"))
bpy.ops.export_scene.gltf(filepath=os.path.join(OUT, "paciosa.glb"), export_format="GLB", export_cameras=True, export_extras=True)
print("OUT written")
