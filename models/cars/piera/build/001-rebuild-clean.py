# La Piera, the city car: body, glass and wheels to measurements, on the lines all cars are built on (models/shared/helpers.py):
# one closed shell with a room inside, windows cut through the wall, glass as panes 1 cm behind the skin,
# flat panels where the shape allows, every shut line one mitred cut 1 cm wide and deep.
# Run:  blender -b --python-exit-code 1 --python models/cars/piera/build/001-rebuild-clean.py -- models/cars/piera/start.glb target/models/piera/1.blend
# Frame: metres, nose to -Y, Z up, +X the car's left. The origin and the wheel nodes are left as in the starting file
# (front axle y -0.985, rear y 0.855; the origin is 65 mm behind mid-wheelbase).
# Where the figures come from:
#   - published: length 2.970, width 1.320, height 1.325, wheelbase 1.840 (the physics' header);
#   - a four-view dimension drawing, measured at 7.35 mm a pixel (so +-7 mm): bonnet, nose and tail lines, the waist
#     crease (0.72 falling to 0.67 at the tail), the belt falling to the rear, the window and door lines, the arches
#     (rear one lower than the front one);
#   - the code-built model (sections taken at these stations): the greenhouse and the roof, which the cabin and the roof
#     parts (cloth, steel panel, folded cloth, rack) are fitted to and which the drawing confirms within 15 mm; the
#     places and sizes of lamps, bumpers, plate and handles;
#   - ASSUMED, by eye from photographs: the shapes of lamps, bumper section, louvres, hub caps.
# The flank is one upright plane from the scuttle to the rear window (half width 0.648), so the door lines are cut into
# a flat panel.
import bpy, bmesh, sys, math, os
from mathutils import Vector as V
from mathutils.bvhtree import BVHTree

SRC, OUT = sys.argv[sys.argv.index("--") + 1:]
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "start.py")).read())
open_start(SRC)

# ---------------------------------------------------------------- materials
NEW_MATS = {"room": ((.1, .1, .1), 0, .8), "c_E4DCC6": ((.77, .71, .56), 0, .5), "c_2A2A2C": ((.023, .023, .025), 0, .5)}
def mat(name):
    m = bpy.data.materials.get(name)
    if m: return m
    col, metal, rough = NEW_MATS[name]
    m = bpy.data.materials.new(name); m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*col, 1); b.inputs["Metallic"].default_value = metal; b.inputs["Roughness"].default_value = rough
    m.diffuse_color = (*col, 1); m.use_backface_culling = True
    return m
PAINT, CHROME, DARK, HOUSING, PLATE, RIM = "paint", "chrome", "dark", "c_121214", "c_131314", "c_E6E0CC"   # the rim: the first model's wheel colour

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
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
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

def finish(me, extra=None, angle=30, mirror=False):
    """Tidy what the cuts left, make the two sides exact mirrors, add the proud parts, triangles,
    smooth within a panel and hard at a fold. Returns a new mesh."""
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
        e.smooth = len(fs) == 2 and fs[0].material_index == fs[1].material_index and e.calc_face_angle(0) < math.radians(angle)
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
WS = .648
# half ring: 0 belly centre, 1 belly edge, 2 side low, 3 waist crease, 4 belt or wing shoulder, 5 window top or
# wing, 6 roof edge, 7 roof or deck, 8 top centre
#          y       W     zu    zs    zt
DECK = [(-1.412, .410, .345, .585, .600),      # nose cap: the front panel, upright
        (-1.385, .500, .300, .630, .655),
        (-1.330, .560, .255, .695, .738),
        (-1.250, .600, .215, .720, .800),
        (-1.100, .620, .195, .720, .860),
        (-0.920, .638, .188, .720, .897),
        (1.100, .628, .195, .676, .905),       # engine lid
        (1.220, .580, .215, .668, .772),
        (1.375, .490, .290, .585, .605),
        (1.445, .360, .365, .440, .455)]       # the tail ends in an edge over the bumper
B = (gx(.862), .862)
#          y      W     zs     upper points 4..8
GREEN = [(-0.75, WS, .720, [(.574, .862), (.548, .890), (.43, .902), (.28, .908), (0, .912)]),     # scuttle
         (-0.47, WS, .720, [B, (gx(1.168), 1.168), (.495, 1.178), (.40, 1.184), (0, 1.190)]),      # top of the screen
         (-0.38, WS, .720, [B, (gx(1.190), 1.190), (.48, 1.231), (.40, 1.252), (0, 1.267)]),
         (-0.30, WS, .720, [B, (gx(1.195), 1.195), (.48, 1.243), (.40, 1.273), (0, 1.293)]),
         (0.00, WS, .720, [B, (gx(1.195), 1.195), (.48, 1.257), (.40, 1.293), (0, 1.318)]),
         (0.60, WS, .697, [B, (gx(1.165), 1.165), (.478, 1.221), (.40, 1.257), (0, 1.280)]),
         (0.74, WS, .692, [B, (gx(1.130), 1.130), (.47, 1.205), (.40, 1.233), (0, 1.257)]),      # the roof's rear edge
         (0.81, WS, .690, [B, (gx(.960), .960), (.52, 1.070), (.40, 1.176), (0, 1.200)]),          # top of the rear window
         (0.98, .642, .684, [(.567, .862), (.548, .925), (.50, .978), (.40, .995), (0, 1.008)])]     # its foot
ROOF_Y = (-.47, .81)                                  # stations from the screen's top to the rear window's

def lower(W, zu, zs, tuck):
    s = zs - zu; zlo = zu + min(.115, .45 * s)
    return [(0, zu), (W - .05, zu), (W, zlo), (W - tuck, zs)]
def deck_ring(W, zu, zs, zt):
    r = lower(W, zu, zs, .010); x5, z5 = r[3]; h = zt - z5; x8 = min(.43, .74 * x5)
    return r + [(x5 - .035, z5 + .62 * h), (x5 - .075, z5 + .88 * h), (x8, zt - .07 * h), (.65 * x8, zt - .03 * h), (0, zt)]
HALF = sorted([(y, deck_ring(W, zu, zs, zt)) for y, W, zu, zs, zt in DECK] + [(y, lower(W, .185, zs, 0) + up) for y, W, zs, up in GREEN])
def full(h, y): return [V((x, y, z)) for x, z in h] + [V((-x, y, z)) for x, z in h[-2:0:-1]]
R = [full(h, y) for y, h in HALF]
def zs_at(y):
    for (y0, h0), (y1, h1) in zip(HALF, HALF[1:]):
        if y0 <= y <= y1: return h0[3][1] + (h1[3][1] - h0[3][1]) * (y - y0) / (y1 - y0)

for o in list(bpy.data.objects):
    if o.name.startswith(("hull", "cutter")): bpy.data.objects.remove(o)
hull = to_obj("hull", Part().loft(R, PAINT), True)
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
def arch(yc, a, b, grow=0.0, steps=8):
    return [(yc + (a + grow) * math.cos(t), ZW + (b + grow) * math.sin(t)) for t in [math.pi * i / steps for i in range(steps + 1)]]
def arch_prof(yc, a, b, grow=0.0): return [(yc + a + grow, .05)] + arch(yc, a, b, grow) + [(yc - a - grow, .05)]
for yc, (a, b) in ARCH.items():
    boolean(hull, Part().prism_x(arch_prof(yc, a, b), X_IN, .80, HOUSING))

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
        if abs(den) < 1e-6: out.append(tuple((p + (V(h[i]) - V(h[i - 1])).length * t + q) / 2 if False else (V(h[i]) + V((-t.y, t.x)) * d[i]))); continue
        s = ((q.x - p.x) * u.y - (q.y - p.y) * u.x) / den; out.append(tuple(p + t * s))
    p, t = L[-1]; out.append((0, p.y - t.y * p.x / t.x))
    return out
room = []
foot = inset(dict(HALF)[-0.92], [TF] + [T + .004] * 7); ZFW = .680        # the footwell: under the bonnet's shoulder, to y -0.94
x3 = foot[2][0] + (foot[3][0] - foot[2][0]) * (ZFW - foot[2][1]) / (foot[3][1] - foot[2][1])
foot = foot[:3] + [(x3 * f, ZFW) for f in (1, .8, .6, .4, .2, 0)]
room += [full(foot, -.94), full(foot, -.76)]
for y, h in HALF:
    if not (-.75 <= y <= .98): continue
    roofed = ROOF_Y[0] <= y <= ROOF_Y[1]
    room.append(full(inset(h, [TF, T, T, T, T] + [TR if roofed else T] * 3), y + (T if y == -.75 else -T if y == .98 else 0)))
room_o = to_obj("room", Part().loft(room, "room"), True)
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
def window(pts, n):
    n = V(n).normalized(); c = sum(pts, V()) / len(pts); low = 0.0
    for p in pts + [c]:
        hit = H.ray_cast(p + n * .3, -n)[0]
        if hit is not None: low = min(low, (hit - p).dot(n))
    boolean(hull, Part().prism(pts, n, low - .045, .08, CHROME))
    glass.prism(pts, n, low - .014, low - .010, "glass")
    return low
def plane_pts(o, u, v, pts2): return [V(o) + V(u) * a + V(v) * b for a, b in pts2]
# windscreen: flat, between the scuttle and the roof's front edge
o = V((0, -.75, .905)); v = (V((0, -.47, 1.182)) - o); L = v.length; v.normalize(); SCREEN_N = V((1, 0, 0)).cross(v)
SCREEN_LOW = window(plane_pts(o, (1, 0, 0), v, rounded([(-.500, .030), (.500, .030), (.462, L - .028), (-.462, L - .028)], .045, 1)), SCREEN_N)
o = V((0, .81, 1.192)); v = (V((0, .98, 1.004)) - o); L = v.length; v.normalize()
window(plane_pts(o, (-1, 0, 0), v, rounded([(-.330, .022), (.330, .022), (.345, L - .030), (-.345, L - .030)], .05, 1)), V((-1, 0, 0)).cross(v) * -1)
# side glass (drawing: door glass from -0.62 to 0.222, its front edge parallel to the screen; rear glass from 0.31,
# its top falling in a curve to 0.82)
def side_pts(yz): return [V((gx(z), y, z)) for y, z in yz]
NS_ = V((1, 0, .1924))
DOOR = rounded([(-.615, .874), (.222, .874), (.222, 1.183), (-.392, 1.183)], [0, 0, .045, 0], 1)
REAR = [(.310, .872), (.795, .860), (.822, .905), (.784, .985), (.703, 1.073), (.54, 1.145), (.310, 1.183)]
for W_ in (DOOR, REAR):
    window(side_pts(W_), NS_)
# the roof's opening (as 010: front edge 0.420 ahead of the car's middle, rear edge 0.340 behind); the roof parts
# made for the first model's opening move with it, each point keeping its height over the roof
OPEN_DY = -.080
OPENING = [(-.409, -.340 + OPEN_DY, 1.0), (.409, -.340 + OPEN_DY, 1.0), (.409, .420 + OPEN_DY, 1.0), (-.409, .420 + OPEN_DY, 1.0)]
boolean(hull, Part().prism(OPENING, (0, 0, 1), 0, .6, PAINT))
# the steel roof: the very piece of the roof the opening takes out (the uncut skin, 3 mm thick), so the solid roof
# has no seam; its edge normals are set to the body's further down
steel_o = to_obj("steel", Part().loft(R, PAINT), True)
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
k = 0                                                  # the opening's rim stood 1 mm over the first roof: the same here
for v in bpy.data.objects["roof_open_rim"].data.vertices:
    hit = H.ray_cast(V((v.co.x, v.co.y, 3)), V((0, 0, -1)))[0]
    if hit is not None and v.co.z > hit.z + .001: v.co.z = hit.z + .001; k += 1
print("OUT roof_open_rim: %d points brought down to 1 mm over the roof" % k)

# ---------------------------------------------------------------- shut lines (rule 9): grooves 1 cm wide and deep
G = .010
def groove(path, dirn, g=G, depth=G, m=DARK):
    path = [V(q) for q in path]; dirn = V(dirn).normalized(); k = len(path); secs = []
    def flat(d): d = d - dirn * d.dot(dirn); return d.normalized()
    for i, q in enumerate(path):
        vp = dirn.cross(flat(q - path[i - 1])) if i > 0 else None
        vn = dirn.cross(flat(path[i + 1] - q)) if i < k - 1 else None
        v = vn if vp is None else vp if vn is None else (vp + vn) / (1 + vp.dot(vn))
        secs.append([q + v * g / 2 - dirn * depth, q - v * g / 2 - dirn * depth, q - v * g / 2 + dirn * .04, q + v * g / 2 + dirn * .04])
    boolean(hull, Part().loft(secs, m))
def on_side(yz): return [side(y, z)[0] for y, z in yz]
def top(x, y): return surf((x, y, 3), (0, 0, -1))
def offset2(P, d):
    out = []
    for i, (y, z) in enumerate(P):
        ns = []
        for a_, b_ in ((i - 1, i), (i, i + 1)):
            if a_ < 0 or b_ >= len(P): continue
            t = V((P[b_][0] - P[a_][0], P[b_][1] - P[a_][1])).normalized(); ns.append(V((-t.y, t.x)))
        v = ns[0] if len(ns) == 1 else (ns[0] + ns[1]) / (1 + ns[0].dot(ns[1]))
        out.append((y + v.x * d, z + v.y * d))
    return out
def add_obj(o):
    names = [m.name for m in hull.data.materials]; remap = []
    for m in o.data.materials:
        if m.name not in names: hull.data.materials.append(m); names.append(m.name)
        remap.append(names.index(m.name))
    bm = bmesh.new(); bm.from_mesh(hull.data); n_old = len(bm.faces); bm.from_mesh(o.data); bm.faces.ensure_lookup_table()
    for f in bm.faces[n_old:]: f.material_index = remap[f.material_index]
    bm.to_mesh(hull.data); bm.free(); me = o.data; bpy.data.objects.remove(o); bpy.data.meshes.remove(me)
ZF = .720          # the waist line: the wing's edge, the door's crease and the bonnet's level seam are this one line
ZLO = .300         # where the flank turns under
# door: on the flat flank; the front edge bends once, on the waist line (cuts on the left half only: finish() mirrors it)
groove(on_side([(-.722, .858), (-.722, ZF), (-.655, .540), (-.645, ZLO), (-.642, .245)]), (1, 0, 0))
groove(on_side([(.280, .858), (.280, zs_at(.280)), (.280, ZLO), (.280, .245)]), (1, 0, 0))
# bonnet lid, as 010: ONE line in the side view, cut straight across the car; the lid a piece of its own, its
# flank 18 mm inside the body's. The body is cut off 5 mm under the line and the lid 5 mm over it; the two cut faces are
# dark, so the line is the 1 cm slot between them
LIP, FADE, YE = .018, .100, -.815
Cy, Cz, By, Bz = -.778, ZF + .045, -.803, .888
SEAM = [(-1.70, ZF), (YE, ZF), (-.792, ZF + .012), (Cy, Cz)]
SEAM += [(Cy + (By - Cy) * t + .010 * math.sin(math.pi * t), Cz + (Bz - Cz) * t) for t in (.33, .66)] + [(By, Bz), (By + .002, 1.25)]
def above(d): return offset2(SEAM, d) + [(-1.70, 1.25)]
def pulled():
    out = []; k = len(R[0]); c0 = V((0, -.6, .45))
    for i, r in enumerate(R):
        row = []
        for j, p in enumerate(r):
            a_ = r[(j + 1) % k] - r[j - 1]
            n_ = a_.cross(R[min(i + 1, len(R) - 1)][j] - R[max(i - 1, 0)][j]).normalized()
            if n_.dot(p - c0) < 0: n_ = -n_
            w_ = max(0, min(1, (ZF + FADE - p.z) / (FADE - .010))) if p.y <= -.75 + 1e-6 else 0
            row.append(p - n_ * LIP * w_)
        out.append(row)
    return [r for r, (y, _) in zip(out, HALF) if y < -.4]
boolean(hull, Part().prism_x(above(-G / 2), -.8, .8, DARK))
lid_o = to_obj("lid", Part().loft(pulled(), PAINT), True)
boolean(lid_o, Part().prism_x(above(G / 2), -.8, .8, DARK), "INTERSECT")
# engine lid (drawing, plan and rear view): 0.406 wide to the lamps' inner edges, parallel sides, lower corners cut off, lower edge at y 1.437 just over the bumper. One cutting direction, square to the middle of the lid.
lid = [(-.02, 1.030), (.38, 1.030), (.406, 1.058), (.406, 1.36), (.36, 1.425), (.15, 1.437), (-.02, 1.437)]
groove([top(x, y)[0] for x, y in lid], (0, .766, .643))
add_obj(lid_o)

# the room's faces: paint above the belt (the pillars and the header, seen from the seat), dark below
me = hull.data; names = [m.name for m in me.materials]
for nm in (PAINT, HOUSING):
    if nm not in names: me.materials.append(mat(nm)); names.append(nm)
ri = names.index("room")
for p_ in me.polygons:
    if p_.material_index == ri: p_.material_index = names.index(PAINT if p_.center.z > .85 else HOUSING)

# ---------------------------------------------------------------- proud parts
sym = Part(); once = Part()
# arch lips: a flared band round each opening
for yc, (a, b) in ARCH.items():
    secs = []
    for (y0, z0), (y1, z1) in zip(arch(yc, a, b, 0, 5), arch(yc, a, b, .034, 5)):
        e = side(y0 + (y1 - y0) * .1, z0 + (z1 - z0) * .1)[0].x; f = side(y1, z1)[0].x
        secs.append([V((e - .020, y0, z0)), V((e + .010, y0, z0)), V((f - .004, y1, z1))])
    sym.loft(secs, PAINT)
# headlamp: a short painted pod, a bright rim, a domed lens, on the round corner of the nose
c, n = surf((.42, -3, .59), (0, 1, 0)); ax = (V((.16, -1, .25))).normalized(); POD = .028
sym.disc(c, ax, (1, 0, 0), .092, 8, POD, .060, PAINT); c = c + ax * POD
sym.disc(c, ax, (1, 0, 0), .084, 8, .012, .030, CHROME)
sym.loft([ring(c + ax * .004, ax, (1, 0, 0), .070, 8), ring(c + ax * .022, ax, (1, 0, 0), .044, 8)], "lamp")
c, n = surf((.455, -3, .440), (0, 1, 0)); sym.disc(c, (n + V((0, -1, 0))).normalized(), (1, 0, 0), .030, 6, .016, .03, "amber")
c, n = side(-1.20, .672); sym.disc(c, n, (0, 1, 0), .027, 6, .015, .02, "amber")
# sill strip, door handle (drawing: 0.13 to 0.23 at 0.78)
c, n = side(-.055, .222); sym.slab(c, n, (0, 1, 0), 1.17, .026, .010, .012, CHROME)
c, n = side(.180, .780); sym.slab(c, n, (0, 1, 0), .105, .026, .015, .012, CHROME)
# the quarter light's divider: a bar across the door glass, from the skin to behind the pane
sym.prism(side_pts([(-.233, .864), (-.213, .864), (-.213, 1.193), (-.233, 1.193)]), NS_, -.018, .0, CHROME)
# tail lamp: tall, on the corner, amber over red on a bright base (drawing: its top at 0.66)
c, n = surf((.455, 3, .545), (0, -1, 0)); ax = V((.28, .95, .12)).normalized(); u = V((1, 0, 0)); u = (u - ax * u.dot(ax)).normalized(); v = ax.cross(u)
if v.z < 0: v = -v
def lamp_pts(uv): return [c + u * a + v * b for a, b in uv]
sym.prism(lamp_pts([(-.038, -.105), (.038, -.105), (.038, .075), (.020, .105), (-.020, .105), (-.038, .075)]), ax, -.07, .006, CHROME)
sym.prism(lamp_pts([(-.029, -.096), (.029, -.096), (.029, -.004), (-.029, -.004)]), ax, -.03, .022, "red")
sym.prism(lamp_pts([(-.029, .004), (.029, .004), (.029, .070), (.014, .094), (-.014, .094), (-.029, .070)]), ax, -.03, .022, "amber")
# louvres on the engine lid: a dark field with two slats
c, n = surf((.235, 3, .800), (0, -1, 0)); u = V((1, 0, 0)); v = n.cross(u).normalized()
if v.z < 0: v = -v
sym.slab(c, n, u, .21, .135, .004, .02, DARK)
for k in (-.5, .5):
    q = c + v * k * .060
    sym.add([q - u * .10 - v * .013 - n * .005, q + u * .10 - v * .013 - n * .005, q + u * .10 + v * .013 - n * .005, q - u * .10 + v * .013 - n * .005, q - u * .10 + v * .013 + n * .018, q + u * .10 + v * .013 + n * .018], [[0, 1, 2, 3], [0, 3, 4], [1, 5, 2], [3, 2, 5, 4], [0, 4, 5, 1]], PAINT)
# bumpers: a blade with a crest, round the corners
def blade(path, z, m=CHROME):
    full_ = [V((-x, y, z)) for x, y in path[:0:-1]] + [V((x, y, z)) for x, y in path]; k = len(full_); secs = []
    for i, p in enumerate(full_):
        t = (full_[min(i + 1, k - 1)] - full_[max(i - 1, 0)]).normalized(); o_ = V((t.y, -t.x, 0))
        if o_.y * path[0][1] < 0: o_ = -o_
        secs.append([p - o_ * .012 - V((0, 0, .034)), p + o_ * .014, p - o_ * .012 + V((0, 0, .034))])
    once.loft(secs, m)
blade([(0, -1.468), (.30, -1.464), (.47, -1.430), (.575, -1.365), (.624, -1.270)], .352)
blade([(0, 1.474), (.28, 1.470), (.43, 1.440), (.545, 1.368), (.612, 1.255)], .352)
# blank badge, plate, its lamp, the lid's handle
c, n = surf((0, -3, .557), (0, 1, 0)); once.slab(c, n, (1, 0, 0), .060, .066, .012, .01, CHROME)
c, n = surf((0, 3, .5235), (0, -1, 0)); once.slab(c, n, (1, 0, 0), .269, .187, .008, .03, PLATE)
c, n = surf((0, 3, .665), (0, -1, 0)); once.slab(c, n, (1, 0, 0), .17, .040, .034, .01, CHROME)
c, n = surf((0, 3, .815), (0, -1, 0)); once.slab(c, n, (1, 0, 0), .030, .070, .020, .01, CHROME)
# driver's mirror (left side only, as the first model)
c, n = side(-.50, .850); h = c + V((.070, 0, .075))
once.prism([c + V((-.01, -.012, 0)), c + V((-.01, .012, 0)), h + V((0, .012, 0)), h + V((0, -.012, 0))], (.6, 0, -.8), -.011, .011, CHROME)
once.disc(h, (0, 1, 0), (1, 0, 0), .046, 8, .014, .014, CHROME)
# wipers: a blade from the pane to 4 mm over the skin
o = V((0, -.75, .905)); v = (V((0, -.47, 1.182)) - o).normalized()
for px in (.30, -.08):
    a = o + V((px, 0, 0)) + v * .042; b = a + V((-.27, 0, 0)) + v * .045; w_ = v * .006
    once.prism([a - w_, b - w_, b + w_, a + w_], SCREEN_N, SCREEN_LOW - .010, .004, DARK)

print('OUT shell after cuts', sum(len(p.vertices)-2 for p in hull.data.polygons), '; proud parts', sum(len(i) - 2 for i, _ in Part().join(sym).join(sym.mirrored()).join(once).f))
shell_only = finish(hull.data.copy(), mirror=True); print("OUT shell alone, finished:", len(shell_only.polygons)); bpy.data.meshes.remove(shell_only)
body_me = finish(hull.data, Part().join(sym).join(sym.mirrored()).join(once), mirror=True)
steel_me = finish(steel_o.data, mirror=True); bpy.data.objects.remove(steel_o)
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

# ---------------------------------------------------------------- variant parts that sit on the new shape
def part_mesh(part):
    me = bpy.data.meshes.new("p"); fill_mesh(me, part); return finish(me)
bar = Part(); c, n = surf((0, -3, .557), (0, 1, 0))
for s in (1, -1): bar.slab(c + V((s * .145, 0, 0)), n, (1, 0, 0), .21, .018, .012, .01, CHROME)
band = Part(); c, n = surf((0, 3, .930), (0, -1, 0)); band.slab(c, n, (1, 0, 0), .68, .045, .006, .01, DARK)

# ---------------------------------------------------------------- wheels: 12 sides, tyre 125-12 (radius 0.250, width 0.139)
def wheel(sgn):
    w, Rr, rf, n = .0695, .250, .158, 12; vs = []; fs = []
    prof = [(-w, Rr), (w - .030, Rr), (w - .002, rf + .012), (w - .022, .088)]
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
    print("OUT cabin_trim: the floor's front corners moved in, %d points" % len(vs))
narrow_floor()
# The cabin's own wipers lie parked at the screen's foot, fitted to the first model's scuttle; this scuttle is 2 cm
# higher and they came through it as a dark bar. They go down as one piece until their top is 4 mm under the skin.
me_ = bpy.data.objects["cabin_trim"].data; mi_ = [m.name for m in me_.materials].index("c_0F0F12_matt"); wv = set()
for p_ in me_.polygons:
    if p_.material_index == mi_ and all(-.752 < me_.vertices[i].co.y < -.730 and me_.vertices[i].co.z > .86 for i in p_.vertices): wv |= set(p_.vertices)
dz_ = max(me_.vertices[i].co.z - (H.ray_cast(V((me_.vertices[i].co.x, me_.vertices[i].co.y, 3)), V((0, 0, -1)))[0].z - .004) for i in wv)
if dz_ > 0:
    for i in wv: me_.vertices[i].co.z -= dz_
print("OUT cabin_trim: parked wipers, %d points, moved down %.0f mm" % (len(wv), max(dz_, 0) * 1000))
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
