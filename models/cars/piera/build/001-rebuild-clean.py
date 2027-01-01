# La Piera, the city car: body, glass and wheels to measurements, on the lines all cars are built on (models/shared/helpers.py):
# one closed shell with a room inside, windows cut through the wall, glass as panes 1 cm behind the skin,
# flat panels where the shape allows, every shut line a flat dark strip 5 mm wide on the skin.
# Run:  blender -b --python-exit-code 1 --python models/cars/piera/build/001-rebuild-clean.py -- models/cars/piera/start.glb target/models/piera/1.blend
# Frame: metres, nose to -Y, Z up, +X the car's left. The origin and the wheel nodes are left as in the starting file
# (front axle y -0.985, rear y 0.855; the origin is 65 mm behind mid-wheelbase).
# Where the figures come from:
#   - published: length 2.970, width 1.320, height 1.325, wheelbase 1.840 (the physics' header);
#   - two dimension drawings, measured at 4.6 and 7.3 mm a pixel (so +-5 and +-7 mm; the second leans by 0.45 degrees,
#     taken out): both lids' lines, nose and tail from the side, the waist crease (0.72 falling to 0.67 at the tail), the
#     belt falling to the rear, the window and door lines, the arches (rear one lower than the front one). They agree
#     within 10 mm along the lids and 22 mm about the rear window. The windscreen, its seal and the roof's front edge are
#     from both, which differ there by 20 mm; the glass stands as high as in the first, the red band over it is as narrow as
#     in the second. The body from above, the front arches' flare, the lamps, and the tail from behind (arcs, lid, slits, rear
#     window) are of the first alone: the wings stand out over the wheels, the crease above them lies further in;
#   - the code-built model (sections taken at these stations): the greenhouse and the roof, which the cabin and the roof
#     parts (cloth, steel panel, folded cloth, rack) are fitted to and which the drawings confirm within 20 mm; the places
#     of bumpers, plate and handles, and the sizes of the last two. The bumpers' width, 1.14 m, is of both drawings;
#   - ASSUMED, by eye from photographs: how the lamps sit in the wing, the pressed line between them, bumper section, hub caps.
# The flank is one upright plane from the scuttle to the rear window (half width 0.648), so the door lines lie on
# a flat panel.
import bpy, bmesh, sys, math, os
from mathutils import Vector as V
from mathutils.bvhtree import BVHTree

SRC, OUT = sys.argv[sys.argv.index("--") + 1:]
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "start.py")).read())
open_start(SRC)

# ---------------------------------------------------------------- materials
NEW_MATS = {"paint_055": ((.55, .03, .02), 0, .5), "room": ((.1, .1, .1), 0, .8), "c_9C9A92": ((0.332, 0.323, 0.287), 0, .55), "c_A9B6BC": ((0.397, 0.468, 0.503), 0, .5)}
def mat(name):
    m = bpy.data.materials.get(name)
    if m: return m
    col, metal, rough = NEW_MATS[name]
    m = bpy.data.materials.new(name); m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*col, 1); b.inputs["Metallic"].default_value = metal; b.inputs["Roughness"].default_value = rough
    m.diffuse_color = (*col, 1); m.use_backface_culling = True
    return m
PAINT, CHROME, DARK, HOUSING, PLATE, RIM, SEAM_ = "paint", "chrome", "dark", "c_121214", "c_131314", "c_9C9A92", "paint_055"   # the rim: painted silver, darker than the bright cap

# ---------------------------------------------------------------- solids
class Part:
    def __init__(s): s.v = []; s.f = []
    def add(s, verts, faces, m):
        o = len(s.v); s.v += [V(p) for p in verts]
        for f in faces:
            idx, fm = (f if isinstance(f, tuple) else (f, m))
            s.f.append(([o + i for i in idx], fm))
        return s
    def prism(s, outline, n, d0, d1, m, m_top=None, m_floor=None):
        n = V(n).normalized(); k = len(outline)
        verts = [V(p) + n * d1 for p in outline] + [V(p) + n * d0 for p in outline]
        faces = [(list(range(k)), m_top or m), (list(range(2 * k - 1, k - 1, -1)), m_floor or m)]
        faces += [[i, (i + 1) % k, k + (i + 1) % k, k + i] for i in range(k)]
        return s.add(verts, faces, m)
    def slab(s, c, n, u, w, h, proud, sink, m, m_top=None):
        c = V(c); n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized(); v = n.cross(u)
        return s.prism([c - u * w / 2 - v * h / 2, c + u * w / 2 - v * h / 2, c + u * w / 2 + v * h / 2, c - u * w / 2 + v * h / 2], n, -sink, proud, m, m_top)
    def strip(s, c, n, u, w, h, m, proud=.0015):
        """A flat mark on the skin, facing out."""
        c = V(c); n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized() * w / 2; v = n.cross(u).normalized() * h / 2; c = c + n * proud
        return s.add([c - u - v, c + u - v, c + u + v, c - u + v], [[0, 1, 2, 3]], m)
    def disc(s, c, n, u, r, sides, proud, sink, m, m_top=None):
        return s.prism(ring(c, n, u, r, sides), n, -sink, proud, m, m_top)
    def prism_x(s, prof, x0, x1, m):
        return s.prism([(x0, y, z) for y, z in prof], (1, 0, 0), 0, x1 - x0, m)
    def loft(s, rings, m, m_end=None):
        k = len(rings[0]); verts = [p for r in rings for p in r]
        faces = [(list(range(k)), m_end or m), (list(range(len(verts) - k, len(verts))), m_end or m)]
        for i in range(len(rings) - 1):
            for j in range(k):
                faces.append([i * k + j, i * k + (j + 1) % k, (i + 1) * k + (j + 1) % k, (i + 1) * k + j])
        return s.add(verts, faces, m)
    def mirrored(s):
        t = Part(); t.v = [V((-p.x, p.y, p.z)) for p in s.v]; t.f = [(idx[::-1], m) for idx, m in s.f]; return t
    def join(s, o):
        k = len(s.v); s.v += o.v; s.f += [([k + i for i in idx], m) for idx, m in o.f]; return s

def ring(c, n, u, r, sides):
    c = V(c); n = V(n).normalized(); u = V(u); u = (u - n * u.dot(n)).normalized(); v = n.cross(u)
    return [c + (u * math.cos(a) + v * math.sin(a)) * r for a in [2 * math.pi * (i + .5) / sides for i in range(sides)]]

def fill_mesh(me, part, tri=False):
    names = []
    for _, m in part.f:
        if m not in names: names.append(m)
    bm = bmesh.new(); vs = [bm.verts.new(p) for p in part.v]
    for idx, m in part.f:
        try: f = bm.faces.new([vs[i] for i in idx])
        except ValueError: continue
        f.material_index = names.index(m)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-6)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-6)
    # (A flat strip lies on the skin as a single face: it keeps the side it was given.)
    bmesh.ops.recalc_face_normals(bm, faces=[f for f in bm.faces if all(len(e.link_faces) == 2 for e in f.edges)])
    if tri: bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")
    bm.to_mesh(me); bm.free()
    for n in names: me.materials.append(mat(n))

def to_obj(name, part, tri=False):
    me = bpy.data.meshes.new(name); fill_mesh(me, part, tri)
    o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); return o

def boolean(target, part, op="DIFFERENCE"):
    cut = to_obj("cutter", part, True)
    m = target.modifiers.new("b", "BOOLEAN"); m.operation = op; m.object = cut; m.solver = "EXACT"; m.material_mode = "TRANSFER"
    dg = bpy.context.evaluated_depsgraph_get(); dg.update()
    me = bpy.data.meshes.new_from_object(target.evaluated_get(dg))
    target.modifiers.clear(); old = target.data; target.data = me; bpy.data.meshes.remove(old)
    cm = cut.data; bpy.data.objects.remove(cut); bpy.data.meshes.remove(cm)

def on_fold(e, folds):
    """Whether an edge lies along one of the lines (left half; the right one is its mirror)."""
    P = [V((abs(v.co.x), v.co.y, v.co.z)) for v in e.verts]
    def near(p, a, b): t = max(0, min(1, (p - a).dot(b - a) / (b - a).length_squared)); return (a + (b - a) * t - p).length < .002
    return any(all(near(p, V(a), V(b)) for p in P) for line in folds for a, b in zip(line, line[1:]))
def finish(me, extra=None, angle=30, mirror=False, folds=(), soft=()):
    """Tidy what the cuts left, make the two sides exact mirrors, add the proud parts, triangles,
    smooth within a panel and hard at a fold, and along the lines in `folds`. Returns a new mesh."""
    tmp_o = bpy.data.objects.new("fin", me); bpy.context.scene.collection.objects.link(tmp_o)
    bm = bmesh.new(); bm.from_mesh(me)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    if mirror:
        bmesh.ops.bisect_plane(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], plane_co=(0, 0, 0), plane_no=(1, 0, 0), clear_inner=True)
        bmesh.ops.mirror(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], axis="X", merge_dist=1e-4)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-4)
    bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(.3), verts=bm.verts, edges=bm.edges, delimit={"MATERIAL"})
    if extra is not None:
        tmp = bpy.data.meshes.new("tmp"); fill_mesh(tmp, extra)
        names = [m.name for m in me.materials]; remap = []
        for m in tmp.materials:
            if m.name not in names: me.materials.append(m); names.append(m.name)
            remap.append(names.index(m.name))
        old = set(bm.faces); bm.from_mesh(tmp)
        for f in bm.faces:
            if f not in old: f.material_index = remap[f.material_index]
        bpy.data.meshes.remove(tmp)
    bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="BEAUTY")
    for f in bm.faces: f.smooth = True
    for e in bm.edges:
        fs = e.link_faces
        e.smooth = len(fs) == 2 and fs[0].material_index == fs[1].material_index and (on_fold(e, soft) or e.calc_face_angle(0) < math.radians(angle) and not on_fold(e, folds))
    bm.to_mesh(me); bm.free()
    for a in list(me.attributes):
        if a.name == "custom_normal": me.attributes.remove(a)
    m = tmp_o.modifiers.new("wn", "WEIGHTED_NORMAL"); m.keep_sharp = True; m.mode = "FACE_AREA"; m.weight = 50
    dg = bpy.context.evaluated_depsgraph_get(); dg.update()
    new = bpy.data.meshes.new_from_object(tmp_o.evaluated_get(dg)); bpy.data.objects.remove(tmp_o)
    used = sorted({p.material_index for p in new.polygons})          # drop material slots nothing uses
    keep = [new.materials[i] for i in used]; idx = {u: i for i, u in enumerate(used)}
    want = [idx[p.material_index] for p in new.polygons]
    new.materials.clear()
    for m_ in keep: new.materials.append(m_)
    new.polygons.foreach_set("material_index", want); new.update()
    return new

def bvh_of(o):
    me = o.data; me.calc_loop_triangles()
    return BVHTree.FromPolygons([v.co.copy() for v in me.vertices], [tuple(t.vertices) for t in me.loop_triangles])

def rounded(pts, radii, steps=2):
    """A polygon in 2D with its corners rounded in `steps` segments."""
    out = []; k = len(pts)
    for i in range(k):
        p = V(pts[i]); a = V(pts[i - 1]); b = V(pts[(i + 1) % k]); r = radii[i] if isinstance(radii, (list, tuple)) else radii
        if r <= 0: out.append(p); continue
        da = (a - p).normalized(); db = (b - p).normalized()
        half = math.acos(max(-1, min(1, da.dot(db)))) / 2; t = r / math.tan(half)
        p0 = p + da * t; p1 = p + db * t
        for s in range(steps + 1):
            u = s / steps; out.append((1 - u) ** 2 * p0 + 2 * u * (1 - u) * p + u * u * p1)
    return out


# ---------------------------------------------------------------- the hull's rings
def gx(z): return .5796 - (z - .862) * .1924          # the plane of the side glass (the first model's)
WS, TUCK, ZW_ = .650, .028, .490                       # the flank is widest at 0.49; the waist crease over it lies 28 mm further in (drawing 1, from behind)
# half ring: 0 belly centre, 1 belly edge, 2 side low, 3 waist crease, 4 belt or wing shoulder, 5 window top or
# wing, 6 roof edge, 7 roof or deck, 8 top centre
#          y       W    waist  zlo    zu    zs    zt
DECK = [(-0.920, .644, .626, .580, .185, .720, .879)]             # for the footwell's front end alone; the skin ahead of the scuttle is NOSE
B = (gx(.862), .862)
YT = .28                                              # behind the door the cabin narrows to the tail (drawing 1, from above)
def qx(y, z): return gx(z) - .0566 * (y - YT)         # the plane of the rear side glass
#          y      W  tuck  zlo   zs     upper points 4..8
YS, YR_ = -.735, -.455                                # the windscreen's plane, foot and head (both drawings: (-0.712, 0.935) to (-0.458, 1.223))
GREEN = [(YS, WS, .054, ZW_, .715, [(.537, .822), (.515, .862), (.43, .893), (.28, .905), (0, .909)]),           # scuttle
         (-0.60, WS, .038, ZW_, .716, [(gx(.845), .845), (gx(1.03), 1.03), (.505, 1.055), (.40, 1.062), (0, 1.063)]),      # across the screen: from here back the side glass stands in its plane
         (YR_, WS, .030, ZW_, .718, [B, (gx(1.200), 1.200), (.487, 1.216), (.40, 1.225), (0, 1.228)]),      # top of the screen
         (-0.38, WS, TUCK, ZW_, .718, [B, (gx(1.222), 1.222), (.482, 1.245), (.41, 1.258), (0, 1.272)]),
         (-0.30, WS, TUCK, ZW_, .718, [B, (gx(1.228), 1.228), (.482, 1.254), (.41, 1.281), (0, 1.297)]),
         (0.00, WS, TUCK, ZW_, .716, [B, (gx(1.228), 1.228), (.482, 1.262), (.40, 1.297), (0, 1.318)]),
         (YT, WS, TUCK, ZW_, .709, [B, (gx(1.205), 1.205), (.479, 1.250), (.40, 1.287), (0, 1.313)]),       # the door's rear edge
         (0.60, .652, .036, .49, .697, [(qx(.60, .862), .862), (qx(.60, 1.165), 1.165), (.465, 1.225), (.40, 1.264), (0, 1.289)]),
         (0.74, .652, .046, .49, .694, [(qx(.74, .862), .862), (qx(.74, 1.120), 1.120), (.430, 1.195), (.36, 1.243), (0, 1.257)]),      # the roof's rear edge
         (0.81, .651, .052, .49, .692, [(qx(.81, .862), .862), (qx(.81, 1.030), 1.030), (.386, 1.177), (.345, 1.190), (0, 1.206)]),     # top of the rear window
         (1.01, .636, .068, .49, .684, [(.507, .826), (.470, .860), (.411, .945), (.345, .971), (0, .986)])]     # its foot: the room ends here; the skin goes on as TAIL
ZU = {1.01: .215}                                     # the belly's edge; .185 ahead of it
# The tail, in rows that run ACROSS the car, because its lines do (drawing 1, from behind and from above; the photographs show the same):
# two arcs, highest in the middle, each a break in the surface that goes on over the rear wing and runs into the flank's belt and waist
# crease. Between the window's foot and the upper arc lies the panel with the slits, between the arcs the band with the louvres, which
# leans; under the lower arc the lid swells out and stands nearly upright, one calm surface down to the bumper.
#        middle          louvres' ends          lid's edge            valley                wing                  wing's side
TAIL = {"U": [(0, 1.100, .876), (.12, 1.099, .872), (.332, 1.089, .853), (.400, 1.074, .834), (.426, 1.058, .826), (.497, 1.018, .831), (.516, .985, .838)],     # the upper arc: the lid's top edge
        "L": [(0, 1.247, .716), (.12, 1.246, .713), (.332, 1.232, .697), (.400, 1.212, .680), (.418, 1.197, .672), (.500, 1.165, .676), (.540, 1.085, .686)],    # the lower arc: the fold over the plate lamp's hood
        "M": [(0, 1.321, .678), (.12, 1.320, .676), (.332, 1.303, .661), (.400, 1.282, .645), (.418, 1.266, .639), (.512, 1.225, .632), (.585, 1.135, .628)],
        "N": [(0, 1.352, .600), (.12, 1.350, .600), (.332, 1.331, .592), (.400, 1.312, .582), (.418, 1.299, .574), (.520, 1.262, .565), (.594, 1.165, .560)],
        "F": [(0, 1.410, .360), (.12, 1.408, .360), (.332, 1.389, .360), (.400, 1.370, .360), (.418, 1.353, .360), (.502, 1.300, .360), (.580, 1.190, .360)],
        "S": [(0, 1.405, .250), (.12, 1.403, .250), (.332, 1.384, .250), (.400, 1.364, .250), (.418, 1.347, .250), (.485, 1.300, .250), (.555, 1.190, .250)]}
# The nose the same way (drawing 1, from ahead, from above and from the side). The bonnet is one pressed panel, crowned both ways: four lines
# along it round its top over into its side, which meets the joint (J) almost upright. It has no edge: the steepest fold is 25 degrees. Its
# outline and height are the drawing's; how round it is between them is by eye, from photographs. The joint runs level at 0.705; under it the
# wings step out in a shoulder (S) and stand upright (Q, W). Between the lamps a pressed line (P, its inner edge PI) in a flat arch, the panel
# in it one plane.
#            top's middle       top                 top's side (T3)     the round, upper    the round, lower    joint               shoulder            wing                widest              belly's edge        belly
NOSE = [[(0, -.92, .884), (.25, -.92, .878), (.415, -.92, .856), (.505, -.92, .815), (.547, -.92, .766), (.559, -.92, .713), (.608, -.92, .688), (.624, -.92, .60), (.628, -.92, .49), (.585, -.92, .185), (0, -.92, .185)],
        [(0, -1.10, .847), (.25, -1.10, .841), (.393, -1.10, .819), (.469, -1.10, .783), (.500, -1.10, .745), (.508, -1.10, .709), (.576, -1.10, .682), (.594, -1.10, .60), (.598, -1.10, .50), (.560, -1.10, .185), (0, -1.10, .185)],
        [(0, -1.22, .804), (.25, -1.21, .799), (.368, -1.215, .778), (.434, -1.22, .749), (.460, -1.22, .727), (.468, -1.22, .707), (.540, -1.22, .674), (.558, -1.22, .59), (.563, -1.22, .49), (.530, -1.22, .20), (0, -1.22, .20)]]
FACE = dict(T=(0, -1.297, .756), T2=(.25, -1.278, .751), T3=(.358, -1.262, .740), J0=(0, -1.345, .704), J1=(.20, -1.333, .704), J2=(.335, -1.308, .704), CN=(.424, -1.272, .704),
            R0=(0, -1.388, .676), R1=(.24, -1.372, .676), R2=(.345, -1.350, .675), R3=(.455, -1.312, .672), S=(.500, -1.290, .668), Q=(.520, -1.302, .585), W=(.526, -1.304, .48),
            P0=(0, -1.408, .660), P1=(.205, -1.396, .654), P2=(.285, -1.388, .618), P3=(.312, -1.387, .556), P4=(.345, -1.388, .502), P5=(.392, -1.384, .484),
            PI0=(0, -1.393, .640), PI1=(.193, -1.382, .634), PI2=(.262, -1.375, .602), PI3=(.290, -1.374, .546), PI4=(.322, -1.376, .480), PI5=(.380, -1.374, .462),
            L=(.41, -1.362, .585), X=(.478, -1.352, .482), G0=(0, -1.424, .39), G1=(.37, -1.398, .39), GX=(.460, -1.358, .37), F=(.518, -1.302, .36), H0=(0, -1.395, .25), H1=(.37, -1.372, .25), HX=(.455, -1.345, .25), B=(.480, -1.285, .25))
#        belly         its edge            widest
FOOT = [(0, .94, .205), (.590, .94, .205), (.642, .94, .49), (.630, .94, .620), (.578, .94, .690), (.526, .94, .845), (.470, 1.01, .860), (.411, 1.01, .945), (.345, 1.01, .971), (0, 1.01, .986)]
ROOF_Y = (YR_, .81)                                  # stations from the screen's top to the rear window's

def lower(W, zu, zs, tuck, zlo):
    return [(0, zu), (W - .05, zu), (W, zlo), (W - tuck, zs)]
def deck_ring(W, waist, zlo, zu, zs, zt):
    r = lower(W, zu, zs, W - waist, zlo); x5, z5 = r[3]; h = zt - z5; x8 = min(.43, .74 * x5)
    e = min(.060, .12 * x5)
    if h < .05: return r + [(x5 - e, zt), (x5 - 1.5 * e, zt), (x8, zt), (.65 * x8, zt), (0, zt)]      # so low over its edge: one flat panel
    return r + [(x5 - .035, z5 + .62 * h), (x5 - .075, z5 + .88 * h), (x8, zt - .07 * h), (.65 * x8, zt - .03 * h), (0, zt)]
HALF = sorted([(y, deck_ring(*d)) for y, *d in DECK] + [(y, lower(W, ZU.get(y, .185), zs, tuck, zlo) + up) for y, W, tuck, zlo, zs, up in GREEN])
# the waist line along the doors into the lower arc, and the arcs' run over the wing: round folds, never a hard edge
SOFT = [[n[6] for n in NOSE[::-1]] + [(h[3][0], y, h[3][1]) for y, h in HALF if -.8 < y < .9] + [FOOT[4]],
        TAIL["U"][4:] + [FOOT[5]], TAIL["L"][4:] + [FOOT[4]], [FACE[k] for k in "SQW"]]          # the last: the nose's corner beside the lamp, a round one
# the bonnet's own lines, along it from the scuttle and across it: all round (their ends on the scuttle are GREEN's first row)
SOFT += [[h_] + [n[c] for n in NOSE] + [FACE[k] for k in ends.split()] for c, h_, ends in ((1, (.28, YS, .905), "T2 J1"), (2, (.43, YS, .893), "T3 J2"), (3, (.515, YS, .862), "CN"), (4, (.537, YS, .822), "CN"))]
SOFT += [[FACE[k] for k in ("T", "T2", "T3", "CN")]] + [n[:6] for n in NOSE]
FOLDS = [TAIL["U"][:4], TAIL["L"][:4],          # the two arcs; beside the rear window, where the panel turns into the car's side
         [(.386, .81, 1.177), FOOT[7], TAIL["U"][3]],
         [FACE[k] for k in ("P0", "P1", "P2", "P3", "P4", "P5", "X")], [FACE[k] for k in ("PI0", "PI1", "PI2", "PI3", "PI4", "PI5", "X")]]          # the pressed line
def full(h, y): return [V((x, y, z)) for x, z in h] + [V((-x, y, z)) for x, z in h[-2:0:-1]]
R = [full(h, y) for y, h in HALF]
def zs_at(y):
    for (y0, h0), (y1, h1) in zip(HALF, HALF[1:]):
        if y0 <= y <= y1: return h0[3][1] + (h1[3][1] - h0[3][1]) * (y - y0) / (y1 - y0)

for o in list(bpy.data.objects):
    if o.name.startswith(("hull", "cutter")): bpy.data.objects.remove(o)
def skin(rings, y0=.59, m=PAINT):
    """The rings as a closed solid. Behind y0 each four-cornered field is split along the line that makes it bulge outwards: split the other
    way, the skin has hollows along the rear quarter, whose shaded edge runs in teeth when the sun comes from ahead."""
    p = Part().loft(rings, m); out = []
    for idx, m in p.f:
        if len(idx) == 4 and (min(p.v[i].y for i in idx) > y0 or min(p.v[i].y for i in idx) > .27 and max(p.v[i].z for i in idx) < 1):          # (the room inside the same way, or it would come through where the roof is thin)
            a, b, c, d = (p.v[i] for i in idx); n = (c - a).cross(d - b); mid = (a + b + c + d) / 4
            if n.dot(mid - V((0, .2, .5))) < 0: n = -n
            k = 0 if (a + c - b - d).dot(n) > 0 else 1           # the outer one of the two lines across
            i = idx[k:] + idx[:k]; out += [([i[0], i[1], i[2]], m), ([i[0], i[2], i[3]], m)]
        else: out.append((idx, m))
    p.f = out; return p
def swell(y, h):
    """The outer skin has one point more a side, between the waist crease and the widest line: the wing steps
    out under the crease, is soon nearly at its full width and falls almost upright from there (drawing 1, from behind: 7 mm inside its
    widest line at 0.616)."""
    if y < YS: a, b = h[2], h[3]; q = ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)          # the nose stays as it is
    else: q = (h[2][0] - .36 * (h[2][0] - h[3][0]), h[3][1] - .13 * (h[3][1] - h[2][1]))
    return h[:3] + [q] + h[3:]
def shell(m=PAINT):
    """The outer skin: rings along the car to the top of the rear window, then the tail in its own rows."""
    p = skin([full(swell(y, h), y) for y, h in HALF if -.8 < y < .9] + [[V(q) for q in FOOT] + [V((-x, y, z)) for x, y, z in FOOT[-2:0:-1]]], m=m)
    del p.f[:2]                                         # both ends stay open: the nose and the tail close them
    U, L_, M, N, F, S_ = (TAIL[k] for k in "ULMNFS"); f = FOOT; t = Part()
    def face(*q): t.add(q, [list(range(len(q)))], m)
    for hi, lo in ((U, L_), (L_, M), (M, N), (N, F), (F, S_)):
        for a, b, c, d in zip(hi, hi[1:], lo[1:], lo): face(a, b, c, d)
    for q in ((U[6], f[5], f[4], L_[6]), (L_[6], f[4], f[3], M[6]), (M[6], f[3], N[6]), (N[6], f[3], f[2], F[6]), (F[6], f[2], f[1], S_[6])): face(*q)       # to the flank
    for q in ((f[5], U[6], f[6]), (U[6], U[5], f[6]), (U[5], U[4], f[6]), (U[4], U[3], f[7], f[6]), (f[7], U[3], f[8]), (U[3], U[2], f[8]), (U[2], U[1], f[8]), (U[1], U[0], f[9], f[8])): face(*q)       # to the window's foot
    face(*S_, f[1], f[0])       # the belly
    h = [(x, YS, z) for x, z in swell(YS, dict(HALF)[YS])]; n = NOSE; e = FACE
    def round_(*q):                                     # a field of the lid, split along the line that makes it bulge outwards
        a, b, c, d = map(V, q); u = (c - a).cross(d - b); u = -u if u.dot((a + b + c + d) / 4 - V((0, -.9, .5))) < 0 else u
        if (a + c - b - d).dot(u) > 0: face(a, b, c); face(a, c, d)
        else: face(b, c, d); face(b, d, a)
    for i in range(5): round_(h[9 - i], h[8 - i], n[0][i + 1], n[0][i])
    for q in ((h[4], h[3], n[0][6], n[0][5]), (h[3], n[0][7], n[0][6]), (h[3], h[2], n[0][8], n[0][7]), (h[2], h[1], n[0][9], n[0][8]), (h[1], h[0], n[0][10], n[0][9])): face(*q)
    for a, b in zip(n, n[1:]):
        for i in range(10): (round_ if i < 5 else face)(a[i], a[i + 1], b[i + 1], b[i])
    for k in ("n0 n1 T2 T", "n1 n2 T3 T2", "n2 n3 T3", "n3 CN T3", "n3 n4 CN", "n4 n5 CN", "T T2 J1 J0", "T2 T3 J2 J1", "T3 CN J2",                  # the lid
              "n5 n6 S CN", "n6 n7 Q S", "n7 n8 W Q", "n8 n9 F W", "n9 B F",                  # the side
              "J0 J1 R1 R0", "J1 J2 R2 R1", "J2 CN R3 R2", "CN S R3", "R0 R1 P1 P0", "R1 R2 P2 P1",                                                       # under the joint
              "L R2 R3", "L R3 S", "L S Q", "L Q W", "L W X", "L X P5", "L P5 P4", "L P4 P3", "L P3 P2", "L P2 R2",                                               # round the lamp
              "P0 P1 PI1 PI0", "P1 P2 PI2 PI1", "P2 P3 PI3 PI2", "P3 P4 PI4 PI3", "P4 P5 PI5 PI4", "P5 X PI5", "PI0 PI1 PI2 PI3 PI4 G1 G0", "PI4 PI5 G1",                                               # the pressed line, the panel
              "PI5 X GX G1", "X W F GX", "G0 G1 H1 H0", "G1 GX HX H1", "GX F B HX"):
        face(*[n[2][int(q[1:])] if q[0] == "n" else e[q] for q in k.split()])
    t.add([e[k] for k in ("H0", "H1", "HX", "B")] + [n[2][9], n[2][10]], [list(range(6))], HOUSING)          # the nose's underside
    t.join(t.mirrored()); return p.join(t)
hull = to_obj("hull", shell(), True)
print("OUT hull: %d stations of %d points, %d triangles" % (len(R), len(R[0]), len(hull.data.polygons)))
H = bvh_of(hull)                                    # the uncut surface, for placing parts
def surf(p, d):
    hit, n, _, _ = H.ray_cast(V(p), V(d).normalized())
    assert hit is not None, ("no surface", p, d)
    return hit, n
def side(y, z): return surf((2, y, z), (-1, 0, 0))

# ---------------------------------------------------------------- arches (drawing: the rear one lower)
YF, YR, ZW = -0.985, 0.855, 0.25
ARCH = {YF: (.295, .280), YR: (.290, .270)}         # half width, height over the wheel centre
X_IN = .486
def arch(yc, a, b, grow=0.0, steps=10):
    return [(yc + (a + grow) * math.cos(t), ZW + (b + grow) * math.sin(t)) for t in [math.pi * i / steps for i in range(steps + 1)]]
def arch_prof(yc, a, b, grow=0.0, steps=10): return [(yc + a + grow + .07, .05)] + arch(yc, a, b, grow, steps) + [(yc - a - grow - .07, .05)]      # the lower ends lean out: no point at the sill
for yc, (a, b) in ARCH.items():
    boolean(hull, Part().prism_x(arch_prof(yc, a, b, .009, 6), X_IN, .80, HOUSING))          # six steps, their corners behind the lip that is the opening's edge to the eye

# ---------------------------------------------------------------- the room inside: the wall is 2 cm, the roof 3 mm
T, TR, TF = .020, .003, .002
def inset(h, d):
    """A half ring (x, z) moved inwards by d[k] on its side k, corners mitred; its ends stay on the centre line."""
    k = len(h); L = []
    for i in range(k - 1):
        a = V(h[i]); b = V(h[i + 1]); t = (b - a).normalized(); n = V((-t.y, t.x)); L.append((a + n * d[i], t))
    out = [(0, L[0][0].y - L[0][1].y * L[0][0].x / L[0][1].x)]
    for i in range(1, k - 1):
        (p, t), (q, u) = L[i - 1], L[i]; den = t.x * u.y - t.y * u.x
        if abs(den) < 1e-6: out.append(tuple(V(h[i]) + V((-t.y, t.x)) * d[i])); continue
        s = ((q.x - p.x) * u.y - (q.y - p.y) * u.x) / den; out.append(tuple(p + t * s))
    p, t = L[-1]; out.append((0, p.y - t.y * p.x / t.x))
    return out
room = []
foot = inset(dict(HALF)[-0.92], [TF] + [T + .004] * 7); ZFW = .680        # the footwell: under the bonnet's shoulder, to y -0.94
x3 = foot[2][0] + (foot[3][0] - foot[2][0]) * (ZFW - foot[2][1]) / (foot[3][1] - foot[2][1])
foot = foot[:3] + [(x3 * f, ZFW) for f in (1, .8, .6, .4, .2, 0)]
room += [full([(min(x, .582), z) for x, z in foot], -.94), full(foot, -.76)]          # in front no wider than 2 cm inside the body's flank
for y, h in HALF:
    if not (YS <= y <= 1.01) or y in (YT, .74): continue
    roofed = ROOF_Y[0] <= y < ROOF_Y[1]
    room.append(full(inset(h, [TF, T, T, T, T] + [TR if roofed else T] * 3), y + (T if y == YS else -T if y == 1.01 else 0)))
room_o = to_obj("room", skin(room, m="room"), True)
g = Part()
for yc, (a, b) in ARCH.items():                        # the wheel housings stand in the room: three flats round each
    box = [(yc + a + T, .05), (yc + a + T, ZW + .45 * b), (yc + .50 * a, ZW + b + T), (yc - .50 * a, ZW + b + T), (yc - a - T, ZW + .45 * b), (yc - a - T, .05)]
    g.prism_x(box, X_IN - T, .90, "room"); g.prism_x(box, -.90, -X_IN + T, "room")
boolean(room_o, g)
rp = Part(); rp.add([v.co for v in room_o.data.vertices], [list(q.vertices) for q in room_o.data.polygons], "room")
RB = bvh_of(room_o); rm = room_o.data; bpy.data.objects.remove(room_o); bpy.data.meshes.remove(rm)
boolean(hull, rp)

# ---------------------------------------------------------------- windows: holes through the wall, panes 1 cm behind the skin
glass = Part()
def window(pts, n, m=CHROME):
    n = V(n).normalized(); c = sum(pts, V()) / len(pts); low = 0.0
    for p in pts + [c]:
        hit = H.ray_cast(p + n * .3, -n)[0]
        if hit is not None: low = min(low, (hit - p).dot(n))
    boolean(hull, Part().prism(pts, n, low - .045, .08, m))
    glass.prism(pts, n, low - .014, low - .010, "glass")
    return low
def plane_pts(o, u, v, pts2): return [V(o) + V(u) * a + V(v) * b for a, b in pts2]
# windscreen: flat, between the scuttle and the roof's front edge
o = V((0, YS, .909)); v = (V((0, YR_, 1.228)) - o); L = v.length; v.normalize(); SCREEN_N = V((1, 0, 0)).cross(v)
SCREEN_ = [(0, .034), (.435, .023), (.470, .048), (.477, .10), (.460, .275), (.425, .340), (.345, .374), (0, .402)]      # half the glass, from the foot round: wide round upper corners, both edges bowed up (the front views of both drawings)
SCREEN_OUT = [(-x, t) for x, t in SCREEN_[:0:-1]] + SCREEN_[:-1]
SCREEN_LOW = window(plane_pts(o, (1, 0, 0), v, SCREEN_OUT), SCREEN_N)
def band_ring(outline, n, d, up=.0015):
    """A window's outline d further out, on the skin and a little proud."""
    k = len(outline); q = []
    for i, p in enumerate(outline):
        a, b = (V(p) - V(outline[i - 1])).normalized(), (V(outline[(i + 1) % k]) - V(p)).normalized(); n0, n1 = V((a.y, -a.x)), V((b.y, -b.x)); q.append(V(p) + (n0 + n1) / (1 + n0.dot(n1)) * d)
    return [H.ray_cast(p + n * .3, -n)[0] + n * up for p in plane_pts(o, (1, 0, 0), v, q)]
def more(outline):
    """The outline with a point more where the skin round the windscreen bends: at the station half way up, and on the scuttle's crease."""
    out = []
    for p, q in zip(outline, outline[1:] + outline[:1]):
        out.append(p)
        for k, at in ((1, .135 / v.y), (0, .28), (0, -.28)):
            f = (at - p[k]) / (q[k] - p[k]) if abs(q[k] - p[k]) > 1e-6 else 0
            if .1 < f < .9 and (k == 1 or p[1] < .1): out.append((p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f))
    return out
SEAL = more(SCREEN_OUT); SURROUND = [(band_ring(SEAL, SCREEN_N, .002, .004), band_ring(SEAL, SCREEN_N, .018, .004), DARK)]      # the seal: 18 mm wide in drawing 1
# rear window (drawing 1: 0.64 by 0.20 m high in the light, 0.24 high with its frame): the hole's wall and a narrow band round it are bright
o = V((0, .81, 1.206)); v = (V((0, 1.01, .986)) - o); L = v.length; v.normalize(); REAR_N = V((-1, 0, 0)).cross(v) * -1
RW0, RW1, RT, RB_, BOW = .318, .332, .006, L - .006, .014       # half widths above and below: a slight taper (photograph; drawing 1 shows none); both edges bow up (drawing 1: 12 mm)
REAR_OUT = rounded([(0, RT), (RW0, RT + BOW), (RW1, RB_), (0, RB_ - BOW), (-RW1, RB_), (-RW0, RT + BOW)], [0, .095, .055, 0, .055, .095], 3)
REAR_LOW = window(plane_pts(o, (-1, 0, 0), v, REAR_OUT), REAR_N, DARK)
if REAR_N.y < 0: REAR_N = -REAR_N
SURROUND += [(band_ring(REAR_OUT, REAR_N, a), band_ring(REAR_OUT, REAR_N, b), m) for a, b, m in ((.002, .007, CHROME), (.007, .015, DARK))]      # a thin bright strip, a dark rubber line round it
# side glass (drawing: door glass from -0.62 to 0.222, its front edge parallel to the screen; rear glass from 0.31,
# its top falling in a curve to 0.82)
def side_pts(yz): return [V((gx(z), y, z)) for y, z in yz]
NS_ = V((1, 0, .1924))
DOOR = rounded([(-.615, .874), (.222, .874), (.222, 1.183), (-.392, 1.183)], [0, 0, .045, 0], 1)
REAR = [(.310, .872), (.795, .860), (.822, .905), (.784, .985), (.703, 1.073), (.54, 1.145), (.310, 1.183)]
window(side_pts(DOOR), NS_)
window([V((qx(y, z), y, z)) for y, z in REAR], (1, .0566, .1924))
# the roof's opening (in the first model's frame: front edge 0.420 ahead of the car's middle, rear edge 0.340 behind); the roof parts
# made for the first model's opening move with it, each point keeping its height over the roof
OPEN_DY = -.080
OPENING = [(-.409, -.340 + OPEN_DY, 1.0), (.409, -.340 + OPEN_DY, 1.0), (.409, .420 + OPEN_DY, 1.0), (-.409, .420 + OPEN_DY, 1.0)]
boolean(hull, Part().prism(OPENING, (0, 0, 1), 0, .6, PAINT))
# the steel roof: the very piece of the roof the opening takes out (the uncut skin, 3 mm thick), so the solid roof
# has no seam; its edge normals are set to the body's further down
steel_o = to_obj("steel", shell(), True)
boolean(steel_o, Part().prism(OPENING, (0, 0, 1), 0, .6, PAINT), "INTERSECT")
rp2 = Part(); rp2.v = rp.v; rp2.f = [(i, PAINT) for i, _ in rp.f]; boolean(steel_o, rp2)
def roof_z(x, y): return H.ray_cast(V((max(-.40, min(.40, x)), y, 3)), V((0, 0, -1)))[0].z
for nm in ("roof_fabric", "roof_steel", "roof_open_rim", "roof_lining", "roof_headlining", "roof_open_lining"):
    k = 0
    for v in bpy.data.objects[nm].data.vertices:
        if -.345 < v.co.y < .46:
            v.co.z += roof_z(v.co.x, v.co.y + OPEN_DY) - roof_z(v.co.x, v.co.y); v.co.y += OPEN_DY; k += 1
    print("OUT", nm, "points moved", k)
# the linings under the roof were fitted to the first model's roof; this one is up to 2 cm lower between the
# stations, so every point of them that would come within 7 mm of the skin goes down to 7 mm under it
for nm in ("roof_lining", "roof_headlining", "roof_open_lining"):
    k = 0; far = 0.0
    for v in bpy.data.objects[nm].data.vertices:
        hit = H.ray_cast(V((v.co.x, v.co.y, 3)), V((0, 0, -1)))[0]
        if hit is not None and v.co.z > hit.z - .007: far = max(far, v.co.z - (hit.z - .007)); v.co.z = hit.z - .007; k += 1
    print("OUT %s: %d points brought under the roof, by up to %.0f mm" % (nm, k, far * 1000))
for nm in ("roof_headlining", "roof_open_lining"):     # their front edge showed through the top of the taller glass: it goes up to the glass's own edge
    k = 0
    for v in bpy.data.objects[nm].data.vertices:
        if abs(v.co.y + .48) < .002 and abs(v.co.x) < .30:
            v.co.y, v.co.z = -.456 - .026 * abs(v.co.x), 1.214 - .056 * abs(v.co.x); k += 1
    print("OUT %s: front edge, %d points up behind the screen's edge" % (nm, k)); assert k, nm
k = 0                                                  # the opening's rim stood 1 mm over the first roof: the same here
for v in bpy.data.objects["roof_open_rim"].data.vertices:
    hit = H.ray_cast(V((v.co.x, v.co.y, 3)), V((0, 0, -1)))[0]
    if hit is not None and v.co.z > hit.z + .001: v.co.z = hit.z + .001; k += 1
    elif hit is not None and v.co.z < hit.z - .019: v.co.z = hit.z - .019; k += 1          # its lower edge goes up with the roof: 2 cm deep at most
print("OUT roof_open_rim: %d points brought to the roof" % k); assert k

# ---------------------------------------------------------------- shut lines: flat lines on the skin, in a darker shade of the paint
G = .005                                             # every joint 5 mm wide
JOINTS = Part()                                      # (cut as grooves they cost three times as much: each cut splits the paint beside it)
def joint(path, dirn, g=G, lift=.002, off=.001):
    """A joint along path as a flat strip on the skin, seen along dirn. A new piece only where the skin bends by more than `off`."""
    path = [V(q) for q in path]; dirn = V(dirn).normalized()
    for e, i in ((0, 1), (-1, -2)):                    # an end past the middle goes to the middle: the joint is mirrored
        if path[e].x < 0 < path[i].x: path[e] = path[e].lerp(path[i], -path[e].x / (path[i].x - path[e].x))
    k = len(path); side_ = []
    def flat(d): d = d - dirn * d.dot(dirn); return d.normalized()
    def on(q):
        h, n, _, _ = H.ray_cast(q + dirn * .04, -dirn); return h + n * lift
    for i, q in enumerate(path):
        vp = dirn.cross(flat(q - path[i - 1])) if i > 0 else None
        vn = dirn.cross(flat(path[i + 1] - q)) if i < k - 1 else None
        side_.append(vn if vp is None else vp if vn is None else (vp + vn) / (1 + vp.dot(vn)))
    P = []                                           # its two edges on the skin, a pair of points every 3 mm
    for i in range(k - 1):
        n = max(2, int((path[i + 1] - path[i]).length / .003))
        for t in range(1 if i else 0, n + 1):
            q = path[i].lerp(path[i + 1], t / n); v = side_[i].lerp(side_[i + 1], t / n) * g / 2; P.append((on(q + v), on(q - v)))
    def off_by(a, b):                                # how far the skin's line between a and b is from the straight piece
        far = 0
        for e in (0, 1):
            o = P[a][e]; d = P[b][e] - o; l = d.length_squared
            for c in range(a + 1, b): r = P[c][e] - o; far = max(far, (r - d * (r.dot(d) / l)).length)
        return far
    keep = [0]                                       # each piece as long as it can be: the fewest there are
    while keep[-1] < len(P) - 1:
        c = keep[-1] + 1
        while c < len(P) - 1 and off_by(keep[-1], c + 1) <= off: c += 1
        keep.append(c)
    ends = [P[c] for c in keep]
    for (a, b), (c, d) in zip(ends, ends[1:]):
        f = [a, b, d, c]
        if (b - a).cross(d - a).dot(dirn) < 0: f.reverse()
        JOINTS.add(f, [[0, 1, 2, 3]], SEAM_)
def on_side(yz): return [side(y, z)[0] for y, z in yz]
def top(x, y): return surf((x, y, 3), (0, 0, -1))
ZF = .720          # the waist line: the wing's edge, the door's crease and the bonnet's level seam are this one line
ZLO = .300         # where the flank turns under
# door: on the flat flank; the front edge bends once, on the waist line (the left half only: finish() mirrors it)
joint(on_side([(-.722, .858), (-.722, ZF), (-.675, .616), (-.657, ZW_), (-.645, ZLO), (-.642, .245)]), (1, 0, 0))
joint(on_side([(.280, .858), (.280, zs_at(.280)), (.280, .610), (.280, ZW_), (.280, ZLO), (.280, .245)]), (1, 0, 0))
# the bonnet's joint: level along the side and round the front, then up behind and across the car (two strips, for two directions).
# The bonnet is round under it: with fewer pieces (`off`) the strip comes as near as 0.4 mm to the skin in places.
# It shows whole from 5 m and as a dotted line from 15 m, where every joint is thinner than a pixel; lifted to 4 mm it looked the same there
joint([V((-.02, *FACE["J0"][1:]))] + [V(FACE[k]) for k in ("J1", "J2", "CN")] + [V(n[5]) for n in NOSE[::-1]] + on_side([(-.825, .7135)]), (.62, -.72, .32), off=.0018)
joint(on_side([(-.825, .7135), (-.793, .719), (-.772, .736), (-.760, .765), (-.754, .800)]) + [top(x, y)[0] for x, y in ((.515, -.752), (.465, -.757), (.36, -.772), (.19, -.789), (-.02, -.795))], (.5, 0, .87), off=.0018)
# engine lid (drawing 1, from behind): its sides run straight down, 0.405 from the middle, to a level lower edge at 0.406 just over
# the bumper; its upper edge, under the row of slits, follows the round of the tail. A point where a side crosses each
# station, so the line keeps its width. Laid from one direction, square to the middle of the lid.
def back(x, z): return surf((x, 3, z), (0, -1, 0))
def beside(k, t=.10): return V(TAIL[k][3]).lerp(V(TAIL[k][2]), t)          # on the lid, just inside its edge: past it the line's back would show from the other side
lid = [V((-.02, *TAIL["U"][0][1:]))] + [V(q) for q in TAIL["U"][1:3]] + [V(TAIL["U"][2]).lerp(V(TAIL["U"][3]), .75), beside("U").lerp(beside("L"), .10)] + [beside(k) for k in "LMN"]
lid += [back(x, .406)[0] for x in (.393, .332, .12, -.02)]
joint(lid, (0, .766, .643))

# the room's faces: paint above the belt (the pillars and the header, seen from the seat), dark below
me = hull.data; names = [m.name for m in me.materials]
for nm in (PAINT, HOUSING):
    if nm not in names: me.materials.append(mat(nm)); names.append(nm)
ri = names.index("room")
for p_ in me.polygons:
    if p_.material_index == ri: p_.material_index = names.index(PAINT if p_.center.z > .85 else HOUSING)

# ---------------------------------------------------------------- proud parts
sym = Part(); once = Part()
# the arches' flares (drawing 1, side, plan and front view): they grow out of the body round the opening, on top at 0.616, and stand
# furthest out over the axle; towards the door they run out. (half width at the opening's edge along the car; the flare's own
# half width and height outside the opening)
FLARE = {YF: ([(-1.32, .530), (-1.29, .556), (-1.246, .605), (-1.188, .635), (-.973, .651), (-.80, .649), (-.69, .650)], .036, .082), YR: (None, .024, .024)}
def along(t, y):
    for (y0, x0), (y1, x1) in zip(t, t[1:]):
        if y <= y1: return x0 + (x1 - x0) * max(0, (y - y0) / (y1 - y0))
    return t[-1][1]
for yc, (a, b) in ARCH.items():
    secs = []; k = 1 if yc == YF else -1                # the side towards the sill, where the lip runs on down to it
    wide, ga, gb = FLARE[yc]
    def out(t): u = max(0, k * math.cos(t)); return u * u * (3 - 2 * u)          # 0 over the axle and ahead of it, 1 at the sill: the flare runs out softly
    def line(g, e):
        q = [(yc + (a + g * (ga - (ga - .020) * out(t))) * math.cos(t), ZW + (b + g * (gb - .62 * (gb - .020) * out(t))) * math.sin(t)) for t in [math.pi * i / 10 for i in range(11)]]
        foot_ = [(yc + k * (a + g * .020 + .020), .196 + e)]; return foot_ + q if k > 0 else q + foot_
    for (y0, z0), (ym, zm), (y1, z1) in zip(line(-.12, 0), line(.45, .002), line(1, .004)):          # its inner edge inside the opening, clear of the lining
        e = side(y0 + (y1 - y0) * .25, z0 + (z1 - z0) * .25)[0].x; f = side(y1, z1)[0].x
        if wide is None: secs.append([V((e - .020, y0, z0)), V((e + .004, y0, z0)), V((f - .004, y1, z1))]); continue
        o = e + .004 if z0 < .22 else max(along(wide, y0), e + .004); m_ = side(ym, zm)[0].x
        secs.append([V((e - .020, y0, z0)), V((o, y0, z0)), V((m_ + .80 * max(0, o - m_), ym, zm)), V((f - .004, y1, z1))])
    sym.loft(secs, PAINT)
# headlamp: in the surface. The skin runs up to the rim all round in a shallow slope, longest where the nose turns away from it
c, n = surf((.409, -3, .591), (0, 1, 0)); ax = (V((.04, -1, .10))).normalized(); POD = .006
rim_ = ring(c + ax * POD, ax, (1, 0, 0), .085, 12); foot_ = []
for q in rim_:
    d = (q - c - ax * POD).normalized(); k = .100 + .020 * max(0, min(1, .5 + d.x + .6 * d.z)); g_ = c + d * k
    foot_.append(surf(g_ + ax * .5, -ax)[0] - ax * .003)
sym.loft([foot_, rim_], PAINT); foot_ = [V(q) for q in foot_]; c = c + ax * POD; c0 = V(c)
sym.disc(c, ax, (1, 0, 0), .084, 12, .012, .030, CHROME)
r0, r1 = ring(c + ax * .004, ax, (1, 0, 0), .070, 12), ring(c + ax * .022, ax, (1, 0, 0), .047, 12); turn = (r0[1] - r0[0]).cross(r1[0] - r0[0]).dot(r0[0] - c) < 0
def out_(f): return f[::-1] if turn else f
sym.add(r0 + r1, [(out_([i, (i + 1) % 12, 12 + (i + 1) % 12, 12 + i]), "c_A9B6BC") for i in range(12)] + [(out_(list(range(12, 24))), "lamp")], "lamp")          # the glass' ring and its lit middle: open behind, in the rim
c, n = surf((.455, -3, .440), (0, 1, 0)); sym.disc(c, (n + V((0, -1, 0))).normalized(), (1, 0, 0), .030, 6, .016, .03, "amber")
c, n = side(-1.20, .640); sym.disc(c, n, (0, 1, 0), .022, 6, .015, .02, "amber")
# sill strip, door handle (drawing: 0.13 to 0.23 at 0.78)
c, n = side(-.055, .222); sym.slab(c, n, (0, 1, 0), 1.17, .026, .010, .012, CHROME)
c, n = side(.180, .780); sym.slab(c, n, (0, 1, 0), .105, .026, .015, .012, CHROME)
# the quarter light's divider: a bar across the door glass, from the skin to behind the pane
sym.prism(side_pts([(-.233, .864), (-.213, .864), (-.213, 1.193), (-.233, 1.193)]), NS_, -.018, .0, CHROME)
# tail lamp: tall, on the corner, amber over red on a bright base (drawing: its top at 0.66)
c, n = surf((.452, 3, .492), (0, -1, 0)); ax = V((.10, 1, .20)).normalized(); u = V((1, 0, 0)); u = (u - ax * u.dot(ax)).normalized(); v = ax.cross(u)
if v.z < 0: v = -v
def lamp_pts(uv): return [c + u * a + v * b for a, b in uv]
sym.prism(lamp_pts([(-.035, -.104), (.035, -.104), (.035, .104), (-.035, .104)]), ax, -.09, .024, CHROME)
sym.prism(lamp_pts([(-.030, -.099), (.030, -.099), (.030, -.002), (-.030, -.002)]), ax, -.03, .040, "red")
sym.prism(lamp_pts([(-.030, .002), (.030, .002), (.030, .099), (-.030, .099)]), ax, -.03, .040, "amber")
# louvres on the engine lid: seven fine slits a side, each a flat dark strip on the skin
c, n = back(.228, .792); v = n.cross(V((1, 0, 0))).normalized()
for k in range(-3, 4):
    q, m_ = back(.228, (c + v * k * .0195).z); sym.strip(q, m_, (1, 0, 0), .194, .009, DARK)
# the windscreen's seal, the rear window's bright band and its rubber
for in_, out_, m in SURROUND:
    for i in range(len(in_)):
        j = (i + 1) % len(in_); q = [in_[i], out_[i], out_[j], in_[j]]
        if (q[1] - q[0]).cross(q[3] - q[0]).dot(REAR_N if q[0].y > 0 else SCREEN_N) < 0: q.reverse()
        once.add(q, [[0, 1, 2, 3]], m)
# fine lines in a darker paint, each a flat strip 4 mm wide: the lower arc across the lid, and the joint across the panel above the slits
def fine(pts, to, w=.004):
    """Along pts, on the side towards the points `to`."""
    q = [];
    for a, b in zip(pts, to):
        d = (b - a).normalized(); h0, n0, _, _ = H.find_nearest(a + d * .003); h1, n1, _, _ = H.find_nearest(a + d * (.003 + w)); q.append((h0 + n0 * .0015, h1 + n1 * .0015))
    for (a, b), (c, d) in zip(q, q[1:]):
        f = [a, b, d, c]
        if (b - a).cross(c - a).dot((a + d) / 2 - V((0, .4, .5))) < 0: f.reverse()
        sym.add(f, [[0, 1, 2, 3]], SEAM_)
sym.join(JOINTS); print('OUT joints: %d triangles a side' % (2 * len(JOINTS.f)))
row = lambda k, i, j: [V(q) for q in TAIL[k][i:j]]
fine(row("L", 0, 4), row("M", 0, 4))
# (A point at 0.320, where the skin folds: a strip straight across the fold would touch the paint.)
j_ = [top(x, y)[0] for x, y in ((0, 1.026), (.320, 1.0155), (.345, 1.014), (.400, 1.010))]; fine(j_, [q + V((0, .1, -.1)) for q in j_])
# bumpers: a blade with a crest, round the corners
def blade(path, z, m=CHROME):
    full_ = [V((-x, y, z)) for x, y in path[:0:-1]] + [V((x, y, z)) for x, y in path]; k = len(full_); secs = []
    for i, p in enumerate(full_):
        t = (full_[min(i + 1, k - 1)] - full_[max(i - 1, 0)]).normalized(); o_ = V((t.y, -t.x, 0))
        if o_.y * path[0][1] < 0: o_ = -o_
        secs.append([p - o_ * .012 - V((0, 0, .034)), p + o_ * .014, p - o_ * .012 + V((0, 0, .034))])
    once.loft(secs, m)
blade([(0, -1.468), (.269, -1.464), (.422, -1.430), (.516, -1.365), (.557, -1.270)], .352)
blade([(0, 1.474), (.256, 1.470), (.393, 1.440), (.499, 1.368), (.5575, 1.255)], .352)
# blank badge, plate, its lamp, the lid's handle
c, n = surf((0, -3, .557), (0, 1, 0)); once.slab(c, n, (1, 0, 0), .060, .066, .012, .01, CHROME)
c, n = surf((0, 3, .5235), (0, -1, 0)); once.slab(c, n, (1, 0, 0), .269, .187, .008, .03, PLATE)
c, n = back(0, .637); u = V((1, 0, 0)); v = u.cross(n) * -1                 # a domed oval hood
if v.z < 0: v = -v
def hood(w, h, out): return [c + n * out + u * w * a + v * h * b for a, b in ((-1, .26), (-.68, 0), (.68, 0), (1, .26), (.74, .70), (.32, .96), (-.32, .96), (-.74, .70))]
once.loft([hood(.126, .062, -.014), hood(.120, .058, .022), hood(.076, .034, .048)], CHROME)
c, n = back(0, .846); once.slab(c, n, (1, 0, 0), .024, .034, .012, .01, CHROME); once.strip(c + n * .012, n, (1, 0, 0), .011, .018, DARK)          # at the lid's upper edge
# driver's mirror (left side only, as the first model)
c, n = side(-.50, .850); h = c + V((.070, 0, .075))
once.prism([c + V((-.01, -.012, 0)), c + V((-.01, .012, 0)), h + V((0, .012, 0)), h + V((0, -.012, 0))], (.6, 0, -.8), -.011, .011, CHROME)
once.disc(h, (0, 1, 0), (1, 0, 0), .046, 8, .014, .014, CHROME)
# wipers: a blade from the pane to 4 mm over the skin
o = V((0, YS, .909)); v = (V((0, YR_, 1.228)) - o).normalized()
for px in (.30, -.08):
    a = o + V((px, 0, 0)) + v * .042; b = a + V((-.27, 0, 0)) + v * .045; w_ = v * .006
    once.prism([a - w_, b - w_, b + w_, a + w_], SCREEN_N, SCREEN_LOW - .010, .004, DARK)

print('OUT shell after cuts', sum(len(p.vertices)-2 for p in hull.data.polygons), '; proud parts', sum(len(i) - 2 for i, _ in Part().join(sym).join(sym.mirrored()).join(once).f))
shell_only = finish(hull.data.copy(), mirror=True); print("OUT shell alone, finished:", len(shell_only.polygons)); bpy.data.meshes.remove(shell_only)
body_me = finish(hull.data, Part().join(sym).join(sym.mirrored()).join(once), mirror=True, folds=FOLDS, soft=SOFT)
steel_me = finish(steel_o.data, mirror=True); bpy.data.objects.remove(steel_o)
def light(me):
    """Shading by the corners' normals, no triangle more: two lines, and the bonnet as one sheet. The lamp's fairing ends in the skin: its outer corners take the skin's normals there, or
    its edge shows beside the lamp. And the waist line from the front wing to the tail catches light from above: the corners on it
    lean up by LEAN in the faces over it."""
    LEAN = .40; names = [m.name for m in me.materials]; ns = [c.vector.copy() for c in me.corner_normals]; foot = {}; a = b = 0
    for q in foot_: foot[tuple(round(c, 3) for c in q)] = q
    near = lambda p: any((V((abs(p.x), p.y, p.z)) - q).length < 2e-4 for q in foot_)
    fair = {f.index for f in me.polygons if names[f.material_index] == PAINT and sum(near(me.vertices[i].co) for i in f.vertices) and all(near(me.vertices[i].co) or (V((abs(me.vertices[i].co.x), *me.vertices[i].co[1:])) - c0).length < .088 for i in f.vertices)}
    skin = [f for f in me.polygons if f.index not in fair and names[f.material_index] == PAINT and f.center.y < -.9]
    tree = BVHTree.FromPolygons([v.co for v in me.vertices], [tuple(f.vertices) for f in skin])
    for i in fair:
        for li in me.polygons[i].loop_indices:
            p = me.vertices[me.loops[li].vertex_index].co
            if not near(p): continue
            h, n, k, _ = tree.find_nearest(p); f = skin[k]; A, B, C = (me.vertices[j].co for j in f.vertices); N = (B - A).cross(C - A); w = [max(0, (C - B).cross(h - B).dot(N)), max(0, (A - C).cross(h - C).dot(N)), max(0, (B - A).cross(h - A).dot(N))]
            ns[li] = sum((ns[l] * u for l, u in zip(f.loop_indices, w)), V()).normalized(); a += 1
    for f in me.polygons:
        if names[f.material_index] != PAINT or abs(f.center.x) < .5 or not -1.1 < f.center.y < 1.3 or abs(f.normal.x) < .3 or f.normal.x * f.center.x < 0: continue
        for li in f.loop_indices:
            p = me.vertices[me.loops[li].vertex_index].co
            part = min(1, (p.y + .95) / .20, (1.02 - p.y) / .50)          # fading out at both ends
            line = zs_at(p.y)
            if part > 0 and line and abs(p.z - line) < .006 and f.center.z > (zs_at(f.center.y) or line): ns[li] = (ns[li] + V((0, 0, LEAN * part))).normalized(); b += 1
    # the bonnet is pressed from one sheet: each of its corners takes the mean of the lid's faces round it, by their angles there
    lid_ = [f for f in me.polygons if names[f.material_index] == PAINT and f.center.y < YS and f.center.z > .7085 and f.normal.z > .05 and abs(f.center.x) < .60]; at = {}
    for f in lid_:
        for k, i in enumerate(f.vertices):
            p = me.vertices[i].co; u, w = (me.vertices[f.vertices[(k + d) % 3]].co - p for d in (1, 2))
            at[i] = at.get(i, V()) + f.normal * u.angle(w)
    for f in lid_:
        for li in f.loop_indices:
            i = me.loops[li].vertex_index
            if me.vertices[i].co.y < YS - .005: ns[li] = at[i].normalized()
    print("OUT lid: %d triangles, lowest normal z %.2f" % (len(lid_), min(f.normal.z for f in lid_)))
    me.normals_split_custom_set([tuple(n) for n in ns]); print("OUT light: %d corners of the lamps' fairing, %d on the waist line" % (a, b))
light(body_me)
def match_normals(me, ref):
    """Corners of me's upward faces that sit on a corner of ref's roof take ref's normal there."""
    from mathutils import kdtree
    pts = [(ref.vertices[ref.loops[li].vertex_index].co, ref.corner_normals[li].vector.copy()) for q in ref.polygons if q.normal.z > .3 and q.center.z > 1.1 for li in q.loop_indices]
    kd = kdtree.KDTree(len(pts))
    for i, (c_, _) in enumerate(pts): kd.insert(c_, i)
    kd.balance(); ns = [cn.vector.copy() for cn in me.corner_normals]; k = 0
    for q in me.polygons:
        if q.normal.z < .3: continue
        for li in q.loop_indices:
            near = kd.find_range(me.vertices[me.loops[li].vertex_index].co, 1e-4)
            if near: ns[li] = sum((pts[i][1] for _, i, _ in near), V()).normalized(); k += 1
    me.normals_split_custom_set([tuple(n) for n in ns]); return k
print("OUT roof_steel: %d triangles, %d edge corners given the body's normals" % (len(steel_me.polygons), match_normals(steel_me, body_me)))
gme = bpy.data.meshes.new("glass_new"); fill_mesh(gme, glass); glass_me = finish(gme, mirror=True)
bm = bmesh.new(); bm.from_mesh(glass_me)               # the rear side panes' edges, 4 mm high, lie against the holes' walls all round: nobody sees them
bm.normal_update(); rim = [f for f in bm.faces if min(e.calc_length() for e in f.edges) < .006 and abs(f.calc_center_median().x) > .45 and f.calc_center_median().y > .29]
bmesh.ops.delete(bm, geom=rim, context="FACES"); bm.to_mesh(glass_me); bm.free(); print("OUT glass: %d triangles of the panes' edges taken out" % len(rim)); assert rim

# ---------------------------------------------------------------- variant parts that sit on the new shape
def part_mesh(part):
    me = bpy.data.meshes.new("p"); fill_mesh(me, part); return finish(me)
bar = Part(); c, n = surf((0, -3, .557), (0, 1, 0))
for s in (1, -1): bar.slab(c + V((s * .145, 0, 0)), n, (1, 0, 0), .21, .018, .012, .01, CHROME)
band = Part(); SLITS = 33                                # the row of upright slits between the rear window and the lid (drawing 1: 41 of them)
for i in range(SLITS):
    x = .333 * (2 * i / (SLITS - 1) - 1); c, n = top(x, 1.061 - .012 * (x / .333) ** 2); up_ = V((0, 0, 1)); up_ = (up_ - n * up_.dot(n)).normalized()
    band.strip(c, n, up_.cross(n), .0085, .056, DARK)

# ---------------------------------------------------------------- wheels: 12 sides, tyre 125-12 (radius 0.250, width 0.139)
def wheel(sgn):
    w, Rr, rf, n = .0695, .250, .145, 12; vs = []; fs = []
    prof = [(-w, Rr), (w - .030, Rr), (w - .002, rf + .010), (w - .024, .062)]
    for i in range(n):
        a = 2 * math.pi * i / n
        vs += [(sgn * x, r * math.cos(a), r * math.sin(a)) for x, r in prof]
    ci, co = len(vs), len(vs) + 1; vs += [(-sgn * w, 0, 0), (sgn * (w + .012), 0, 0)]
    for i in range(n):
        a, b = 4 * i, 4 * ((i + 1) % n)
        fs += [([a, b, b + 1, a + 1], "tyre"), ([a + 1, b + 1, b + 2, a + 2], "tyre"),
               ([a + 2, b + 2, b + 3, a + 3], RIM), ([a + 3, b + 3, co], "chrome_r55"), ([b, a, ci], "tyre")]         # one roughness a node: the tyre's 0.55
    return Part().add(vs, fs, "tyre")

# ---------------------------------------------------------------- the cabin kept inside the room (2.6 cm inside the skin), sideways
for nm in ("cabin", "cabin_trim"):
    moved = 0
    for vtx in bpy.data.objects[nm].data.vertices:
        p = vtx.co; s_ = 1 if p.x > 0 else -1
        hit = H.ray_cast(V((2 * s_, p.y, p.z)), V((-s_, 0, 0)))[0]
        if hit is not None and abs(p.x) > abs(hit.x) - .026 and abs(p.x) > .3: vtx.co.x = s_ * (abs(hit.x) - .026); moved += 1
    print("OUT", nm, "vertices moved in", moved)
    low_ = 0                                           # and the dashboard's top edge under the scuttle
    for vtx in bpy.data.objects[nm].data.vertices:
        p = vtx.co; hit = H.ray_cast(V((p.x, p.y, 3)), V((0, 0, -1)))[0] if nm == "cabin" and p.y < -.72 and p.z > .84 else None
        if hit is not None and p.z > hit.z - .010: vtx.co.z = hit.z - .010; low_ += 1
    print("OUT", nm, "vertices moved under the scuttle", low_)
# The floor's front corners reached out through the front wheels: ahead of the wheels' back edge (y -0.735) the floor
# is as narrow as the housings' inner walls let it be.
def narrow_floor(y_full=-.66, y_in=-.72, x_in=.475):
    me = bpy.data.objects["cabin_trim"].data; mi = [m.name for m in me.materials].index("c_0D0D0E_matt")
    bm = bmesh.new(); bm.from_mesh(me)
    floor = lambda: [f for f in bm.faces if f.material_index == mi and max(v.co.z for v in f.verts) < .21 and max(abs(v.co.x) for v in f.verts) > .55]
    for y in (y_full, y_in):
        fs = floor(); geom = set(fs)
        for f in fs: geom.update(f.edges); geom.update(f.verts)
        bmesh.ops.bisect_plane(bm, geom=list(geom), plane_co=(0, y, 0), plane_no=(0, 1, 0))
    vs = {v for f in floor() for v in f.verts if v.co.y < y_in + 1e-4 and abs(v.co.x) > x_in}
    for v in vs: v.co.x = x_in if v.co.x > 0 else -x_in
    bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 3]); bm.to_mesh(me); bm.free()
    print("OUT cabin_trim: the floor's front corners moved in, %d points" % len(vs)); assert vs
narrow_floor()
# The cabin's own wipers lie parked at the screen's foot, fitted to the first model's scuttle; under this one they would lie inside the
# wall, where nobody sees them: they go.
me_ = bpy.data.objects["cabin_trim"].data; mi_ = [m.name for m in me_.materials].index("c_0F0F12_matt")
bm = bmesh.new(); bm.from_mesh(me_)
gone = [f for f in bm.faces if f.material_index == mi_ and all(-.752 < v.co.y < -.730 and v.co.z > .86 for v in f.verts)]
print("OUT cabin_trim: parked wipers taken out, %d faces" % len(gone)); assert gone
bmesh.ops.delete(bm, geom=gone, context="FACES"); bm.to_mesh(me_); bm.free()
# the inside mirror's stalk ended on the first model's lower screen: its upper end goes to the header's lower edge, the shortest way
me_ = bpy.data.objects["cabin_trim"].data; k = 0
for v in me_.vertices:
    if abs(v.co.x) < .007 and -.49 < v.co.y < -.47 and 1.17 < v.co.z < 1.19: v.co += V((0, .018, .030)); k += 1
print("OUT cabin_trim: the mirror's stalk, %d corners moved up" % k); assert k
# Small cabin parts under the roof (the sun visor) that came through the new, squarer header: each goes down as one
# piece until its top is 4 mm under the skin. A part is the faces that share corners by place (the cabin's mesh is
# not welded).
for nm in ("cabin", "cabin_trim"):
    me_ = bpy.data.objects[nm].data; par = {}
    def find(k):
        while par.setdefault(k, k) != k: par[k] = par[par[k]]; k = par[k]
        return k
    key = [tuple(round(c, 4) for c in v.co) for v in me_.vertices]
    for p_ in me_.polygons:
        r0 = find(key[p_.vertices[0]])
        for i in p_.vertices[1:]: par[find(key[i])] = r0
    parts = {}
    for i, k in enumerate(key): parts.setdefault(find(k), []).append(i)
    for vs in parts.values():
        zs = [me_.vertices[i].co.z for i in vs]
        if len(vs) > 200 or min(zs) < 1.05: continue
        dz_ = max(me_.vertices[i].co.z - (H.ray_cast(V((me_.vertices[i].co.x, me_.vertices[i].co.y, 3)), V((0, 0, -1)))[0].z - .004) for i in vs)
        if dz_ > 0:
            c_ = sum((me_.vertices[i].co for i in vs), V()) / len(vs)
            for i in vs: me_.vertices[i].co.z -= dz_
            print("OUT %s: a part of %d corners at %.2f %.2f %.2f moved down %.0f mm under the roof" % (nm, len(vs), c_.x, c_.y, c_.z, dz_ * 1000))
# The cabin's headlining follows the roof: where the new, squarer header is lower than the first model's, a face
# of it that comes through the skin (at its corners, the middles of its sides or its centre) goes down by what
# it stands out plus 7 mm, its corners moving with every corner in the same place (the cabin's mesh is not welded).
me_ = bpy.data.objects["cabin"].data; mi_ = [m.name for m in me_.materials].index("c_DBD4BD"); at = {}; k_ = 0
for v in me_.vertices: at.setdefault(tuple(round(c, 4) for c in v.co), []).append(v.index)
for _ in range(4):
    for p_ in me_.polygons:
        if p_.material_index != mi_: continue
        cs = [me_.vertices[i].co.copy() for i in p_.vertices]
        if min(c.z for c in cs) < 1.1: continue
        pts = cs + [(cs[i] + cs[(i + 1) % len(cs)]) / 2 for i in range(len(cs))] + [sum(cs, V()) / len(cs)]; over = 0
        for q in pts:
            hit = H.ray_cast(V((q.x, q.y, 3)), V((0, 0, -1)))[0]
            if hit is not None: over = max(over, q.z - (hit.z - .007))
        if over > 1e-4:
            k_ += 1
            for c in cs:
                for j in at.pop(tuple(round(x, 4) for x in c), []): me_.vertices[j].co.z -= over
            at = {}
            for v in me_.vertices: at.setdefault(tuple(round(c, 4) for c in v.co), []).append(v.index)
print("OUT cabin: headlining faces brought under the roof", k_)
# ---------------------------------------------------------------- the cabin's painted pillars go: the room's wall is there
def drop_pillars():
    cab = bpy.data.objects["cabin"]; me = cab.data; names = [m.name for m in me.materials]
    bm = bmesh.new(); bm.from_mesh(me); bm.faces.ensure_lookup_table()
    seen = set(); kill = []
    for f in bm.faces:                                   # whole pieces of paint_095 that are pillars
        if f.index in seen: continue
        st = [f]; comp = []
        while st:
            g = st.pop()
            if g.index in seen: continue
            seen.add(g.index); comp.append(g)
            for e in g.edges: st += [h for h in e.link_faces if h.index not in seen]
        if len(comp) <= 12 and all(names[g.material_index] == "paint_095" for g in comp) and min(v.co.z for g in comp for v in g.verts) > .82: kill += comp
    bmesh.ops.delete(bm, geom=kill, context="FACES"); bm.to_mesh(me); bm.free()
    print("OUT cabin: pillar pieces removed", len(kill), "triangles")
drop_pillars()
# how much of the cabin the room's wall hides: faces whose middle is outside the room
for nm in ("cabin", "cabin_trim"):
    me_ = bpy.data.objects[nm].data; out_ = 0; where = {}
    for p_ in me_.polygons:
        c_ = p_.center; hits = 0; q_ = c_.copy()
        while True:
            h_ = RB.ray_cast(q_, V((.0113, .0071, 1)).normalized())
            if h_[0] is None: break
            hits += 1; q_ = h_[0] + V((0, 0, 1e-5))
        if hits % 2 == 0:
            out_ += 1; k_ = ("front" if c_.y < -.73 else "rear" if c_.y > .95 else "roof" if c_.z > 1.1 else "floor" if c_.z < .21 else "side" if abs(c_.x) > .55 else "other", me_.materials[p_.material_index].name); where[k_] = where.get(k_, 0) + 1
    print("OUT %s: %d of %d faces outside the room %s" % (nm, out_, len(me_.polygons), sorted(where.items())))
# ---------------------------------------------------------------- into the file
def put(name, me):
    o = bpy.data.objects[name]; old = o.data; o.data = me; me.name = name
    if old.users == 0: bpy.data.meshes.remove(old)
put("body", body_me); put("glass", glass_me)
# The closed sunroof shows its black canvas from the seat: the cloth gets an underside (its upward
# faces again, turned over, in its darker colour), and the full headlining is the steel roof's only; under the
# cloth the cabin wears the lining with the opening in it, as with the roof open.
fo = bpy.data.objects["roof_fabric"]; bm = bmesh.new(); bm.from_mesh(fo.data); k = 0
di = [m.name for m in fo.data.materials].index("c_232325")
for f in [f for f in bm.faces if f.normal.z > .3]:
    g = bm.faces.new([bm.verts.new(v.co) for v in reversed(f.verts)]); g.material_index = di; g.smooth = f.smooth; k += 1
# and a skirt in the same colour round the opening, from the lining up to the cloth, facing inwards: it hides the
# opening's painted edge and closes the corners between cloth and roof from the seat
xs_ = [-.407, -.227, 0, .227, .407]; ys_ = [-.418, -.28, -.11, .06, .22, .338]
loop_ = [(x, ys_[0]) for x in xs_] + [(xs_[-1], y) for y in ys_[1:]] + [(x, ys_[-1]) for x in xs_[-2::-1]] + [(xs_[0], y) for y in ys_[-2:0:-1]]
from mathutils.bvhtree import BVHTree as _BVH
cloth_ = _BVH.FromBMesh(bm); lin_ = [v.co.copy() for v in bpy.data.objects["roof_open_lining"].data.vertices]
def low_(x, y):                                        # the lining's own point on the edge of its opening, 1 mm lower
    c_ = min(lin_, key=lambda c: (c.x - x * .404 / .407) ** 2 + (c.y - y) ** 2); return (c_.x, c_.y, c_.z - .001)
def high_(x, y):                                       # up to the cloth above (5 mm further in), or 6 mm over the roof
    h_ = cloth_.ray_cast(V((x * .985, -.04 + (y + .04) * .985, roof_z(x, y) - .05)), V((0, 0, 1)))[0]
    return (x, y, max(roof_z(x, y) + .006, h_.z if h_ else 0))
lo_ = [bm.verts.new(low_(x, y)) for x, y in loop_]; hi_ = [bm.verts.new(high_(x, y)) for x, y in loop_]
for i in range(len(loop_)):                            # both sides: it is the cloth's edge from outside too
    j = (i + 1) % len(loop_)
    for ring in ((lo_[i], lo_[j], hi_[j], hi_[i]), (hi_[i], hi_[j], lo_[j], lo_[i])):
        g = bm.faces.new([bm.verts.new(v.co) for v in ring]); g.material_index = di; k += 1
bm.to_mesh(fo.data); bm.free(); print("OUT roof_fabric: underside and skirt added,", k, "faces")
bpy.data.objects["roof_headlining"]["m7_variant"] = "roof:steel"
bpy.data.objects["roof_open_lining"]["m7_variant"] = "roof:open,cloth"
put("roof_steel", steel_me); put("nose_bar", part_mesh(bar)); put("slot_band", part_mesh(band))
for nm, sgn in (("wheel_fl", 1), ("wheel_fr", -1), ("wheel_rl", 1), ("wheel_rr", -1)): put(nm, part_mesh(wheel(sgn)))
hm = hull.data; bpy.data.objects.remove(hull); bpy.data.meshes.remove(hm)
for o in bpy.data.objects:
    if o.type == "MESH" and o.name in ("body", "glass", "wheel_fl", "nose_bar", "slot_band"):
        print("OUT %-10s %5d triangles" % (o.name, sum(len(p.vertices) - 2 for p in o.data.polygons)))
# the linings' rear edge (y .575) meets the cabin's own lining behind it (as fitted above): 4 mm under that lining's front edge at
# the same x, so no strip of the painted roof shows between the two from the seat
cme = bpy.data.objects["cabin"].data; ci = [m.name for m in cme.materials].index("c_DBD4BD")
edge = sorted({(round(abs(cme.vertices[i].co.x), 3), cme.vertices[i].co.z) for q in cme.polygons if q.material_index == ci for i in q.vertices if abs(cme.vertices[i].co.y - .575) < 2e-3 and cme.vertices[i].co.z > 1.15})
def edge_z(x):
    x = abs(x)
    for (x0, z0), (x1, z1) in zip(edge, edge[1:]):
        if x <= x1: return z0 + (z1 - z0) * (x - x0) / (x1 - x0)
    return edge[-1][1]
for nm in ("roof_headlining", "roof_open_lining"):
    k = 0
    for v in bpy.data.objects[nm].data.vertices:
        if abs(v.co.y - .575) < 2e-3: v.co.z = edge_z(v.co.x) - .004; k += 1
    print("OUT %s: %d rear edge points on the cabin's lining" % (nm, k))
bpy.ops.wm.save_as_mainfile(filepath=OUT)
print("OUT saved", OUT)
