# La Gipippa, the open 4x4, modelled from nothing in Blender to the rules of models/STYLE.md.
# Run:  blender -b --python-exit-code 1 --python models/cars/gipippa/build/001-build.py -- - target/models/gipippa <picture folder or ->
# Writes gipippa.blend; 002-people.py seats the driver, says what the car says to the game, and writes the file.
#
# Axes: nose to -Y, Z up, metres, +X the car's left (the driver's side). Origin on the ground, mid-wheelbase.
#
# Where the figures come from:
#   factory manuals: wheelbase 2.372, length 3.891 with the spare wheel, overhangs 0.597 / 0.922, width 1.659, height of the
#     open body 1.801, tracks 1.417 / 1.400, tyre 235/75 R15 (radius 0.3667, width 0.235), the frame's rails and the leaves' hangers.
#   measured on side, front, rear and top views, scaled by the wheelbase or the width (about 1 cm): heights of bonnet (1.10 to
#     1.21), wings (0.895), tub (1.08) and sill (0.49), the door opening, the screen's foot and lean, bumper, lamps, hoop, spare wheel.
#   estimates by eye: the cabin's furniture, the wheel centres' height (0.350, the loaded radius), the axles' sections, all bevels.
#   our own drawing: the face (a mouth of level bars) and the upturned tow hooks on the bumper.
import sys, os
HERE = os.path.dirname(os.path.abspath(__file__))
def shared(name): return open(os.path.join(HERE, "..", "..", "..", "shared", name)).read()
exec(shared("helpers.py")); exec(shared("check.py"))
from mathutils import Matrix

def lin(c): return c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4
def hexcol(h): return tuple(lin(int(h[i:i + 2], 16) / 255) for i in (0, 2, 4))
SEAT, HUB, BLACK, FACE = "c_8A5A34", "c_A8ABAD", "c_141416", "c_1A1A1B"
NEW_MATS.update({"paint": (hexcol("E8641B"), 0, .5), "dark": (hexcol("1C1C1E"), 0, .5), "tyre": (hexcol("151516"), 0, .5),
    "glass": (hexcol("B8C8CC"), 0, .12), "lamp": (hexcol("FFFAD9"), 0, .5), "amber": (hexcol("FF9E1F"), 0, .5), "red": (hexcol("CC140F"), 0, .5),
    "white": (hexcol("F0EDE3"), 0, .5), "plate": (hexcol("E6E6DB"), 0, .5), "chrome": ((.80, .80, .82), 1.0, .5)})
for c in (SEAT, HUB, BLACK, FACE): NEW_MATS[c] = (hexcol(c[2:]), 0, .5)

YF, YR = -1.186, 1.186                       # wheel centres
TF, TR = 1.417 / 2, 1.400 / 2                # half tracks
RT, WT, ZW = .3667, .235 / 2, .350           # tyre radius, half width, wheel centre's height
NOSE, TAIL = YF - .597, YR + .922
X = .748                                     # half width of the tub and of the wings
XF = 1.659 / 2                               # over the arch lips
SILL, TOP = .490, 1.080                      # the tub's lower and upper edge
YT = 1.821                                   # tail panel
SPLIT = -.560                                # shut line between bonnet and scuttle

def tube(p, path, r, m, sides=6):
    """A tube along a path, its rings square to the path at the ends and mitred at the bends."""
    path = [V(q) for q in path]; rings = []; u = None
    for i, c in enumerate(path):
        a = (c - path[i - 1]).normalized() if i else (path[1] - c).normalized()
        b = (path[i + 1] - c).normalized() if i + 1 < len(path) else a
        t = (a + b).normalized()
        if u is None: u = V((0, 1, 0)) if abs(t.y) < .7 else V((1, 0, 0))
        u = (u - t * u.dot(t)).normalized(); w = t.cross(u); rr = r[i] if isinstance(r, (list, tuple)) else r
        rings.append([c + (u * math.cos(2 * math.pi * (k + .5) / sides) + w * math.sin(2 * math.pi * (k + .5) / sides)) * rr for k in range(sides)])
    p.loft(rings, m)
def bar(p, a, b, w, h, m, up=(0, 0, 1)):
    """A straight bar from a to b, w wide and h high."""
    a, b = V(a), V(b); n = (b - a).normalized(); v = V(up); v = (v - n * v.dot(n)).normalized(); u = v.cross(n)
    p.prism([a - u * w / 2 - v * h / 2, a + u * w / 2 - v * h / 2, a + u * w / 2 + v * h / 2, a - u * w / 2 + v * h / 2], n, 0, (b - a).length, m)
def lamp(p, c, n, r, lens, sides=8, ring="chrome", proud=.03):
    """A round lamp: a ring and a domed lens. Its back is sunk and left open."""
    c = V(c); n = V(n).normalized(); u = V((1, 0, 0)); v = n.cross(u); vs = []; fs = []
    for rr, d in ((r, -.012), (r, proud * .6), (r * .82, proud * .75)):
        vs += [c + (u * math.cos(2 * math.pi * (i + .5) / sides) + v * math.sin(2 * math.pi * (i + .5) / sides)) * rr + n * d for i in range(sides)]
    vs.append(c + n * proud)
    for i in range(sides):
        j = (i + 1) % sides
        fs += [([k * sides + i, k * sides + j, (k + 1) * sides + j, (k + 1) * sides + i], ring) for k in (0, 1)] + [([2 * sides + i, 2 * sides + j, 3 * sides], lens)]
    p.add(vs, fs, lens)

# ---------------------------------------------------------------- the arches (y, z), from the rear foot over the top to the front
REAR_ARCH = [(YR + .420, SILL - .005), (YR + .420, .600), (YR + .345, .745), (YR + .200, .815), (YR - .200, .815), (YR - .345, .745), (YR - .445, SILL - .005)]
FRONT_ARCH = [(-.690, SILL), (-.775, .660), (-.905, .790), (-1.050, .825), (-1.330, .825), (-1.445, .775), (-1.500, .700)]
def lip(line, t):
    """The strip outside an arch line, `t` thick: a C-shaped outline."""
    out = []
    for i, p in enumerate(line):
        a = V((*(line[i - 1] if i else p), 0)); b = V((*(line[i + 1] if i + 1 < len(line) else p), 0)); c = V((*p, 0))
        d1 = (c - a).normalized() if i else (b - c).normalized(); d2 = (b - c).normalized() if i + 1 < len(line) else d1
        d = (d1 + d2).normalized(); n = V((d.y, -d.x, 0)); s = t / max(.5, n.dot(V((d1.y, -d1.x, 0))))
        q = c + n * s; out.append((q.x, q.y))
    return line + out[::-1]

# ---------------------------------------------------------------- the painted shell, by solids
def cut_with(target, cutter):
    """Take the object `cutter` out of `target`, and the cutter away."""
    m = target.modifiers.new("b", "BOOLEAN"); m.object = cutter; m.operation = "DIFFERENCE"; m.solver = "EXACT"; m.material_mode = "TRANSFER"
    bpy.context.view_layer.objects.active = target
    with bpy.context.temp_override(object=target, active_object=target): bpy.ops.object.modifier_apply(modifier=m.name)
    bpy.data.objects.remove(cutter)
def tub():
    b = to_obj("tub", Part().box((-X, SPLIT + .02, SILL), (X, YT, TOP), PAINT), True)
    c = Part(); c.prism([(-.705, -.50, .55), (.705, -.50, .55), (.705, 1.775, .55), (-.705, 1.775, .55)], (0, 0, 1), 0, 1.0, PAINT); c.f[1] = (c.f[1][0], DARK)
    c = to_obj("cavity", c, True); box = lip(REAR_ARCH, .025)[len(REAR_ARCH):]                    # it goes round the wheel boxes
    box = [(y, .5 if z < .5 else z) for y, z in box]
    for s in (1, -1): boolean(c, Part().prism_x(box, *sorted((s * .470, s * 1.0)), PAINT))
    cut_with(b, c)
    door = [(-.165, 1.3), (-.165, .760), (-.095, .675), (.500, .675), (.610, .725), (.655, .830), (.655, 1.3)]
    boolean(b, Part().prism_x(door, -.9, .9, PAINT))
    boolean(b, Part().prism_x(REAR_ARCH, .50, .9, DARK).prism_x(REAR_ARCH, -.9, -.50, DARK))
    w, z = .460, .530                                                     # the tailgate's shut line: one U-shaped groove
    g = Part().prism([(-w, YT - .010, 1.2), (-w, YT - .010, z), (w, YT - .010, z), (w, YT - .010, 1.2), (w - .010, YT - .010, 1.2), (w - .010, YT - .010, z + .010), (-w + .010, YT - .010, z + .010), (-w + .010, YT - .010, 1.2)], (0, 1, 0), 0, .1, DARK)
    boolean(b, g); return b

def bonnet_ring(y, hw, zb, zs, zc):
    return full([V((0, y, zb)), V((hw, y, zb)), V((hw, y, zs)), V((hw - .035, y, zs + .6 * (zc - zs))), V((hw - .170, y, zc - .012)), V((0, y, zc))])
BON = [(-1.425, .505, .880, 1.020, 1.098), (-1.395, .530, .880, 1.045, 1.132), (SPLIT - .005, .742, .880, 1.077, 1.200)]
def bonnet(): return to_obj("bonnet", Part().loft([bonnet_ring(*r) for r in BON], PAINT))
def scuttle(): return to_obj("scuttle", Part().loft([bonnet_ring(SPLIT + .005, X, .880, TOP - .003, 1.202), bonnet_ring(-.170, X, .880, TOP, 1.210)], PAINT))

def wings():
    """A wing: a block with a bevelled shoulder, hollow under its top, open below its nose."""
    def sec(y, zt, zb=SILL): return [V((.475, y, zb)), V((X, y, zb)), V((X, y, zt - .035)), V((X - .045, y, zt)), V((.475, y, zt))]
    b = to_obj("wing", Part().loft([sec(-1.545, .845), sec(-1.515, .885), sec(SPLIT + .022, .905)], PAINT), True)
    boolean(b, Part().prism_x([(-.720, -.1), (-.720, .800), (-.820, .855), (-1.500, .855), (-1.505, -.1)], .30, .715, DARK))
    boolean(b, Part().prism_x([FRONT_ARCH[0], *FRONT_ARCH[1:], (-1.70, .700), (-1.70, -.1), (-.690, -.1)], .30, .9, DARK))
    return b

MOUTH = (.205, .610, .985)
def face():
    out = [(.0, 1.084), (.330, 1.072), (.445, 1.030), (.490, .945), (.490, .800), (.455, .680), (.395, .555), (0, .555)]
    pts = [V((x, -1.485, z)) for x, z in out]; pts += [mx(q) for q in pts[-2:0:-1]]
    b = to_obj("face", Part().prism(pts, (0, 1, 0), 0, .080, PAINT), True)
    w, z0, z1 = MOUTH; e = .035
    m = [(w - e, z0), (w, z0 + e), (w, z1 - e), (w - e, z1)]; m += [(-x, z) for x, z in m[::-1]]
    boolean(b, Part().prism([(x, -1.485, z) for x, z in m], (0, 1, 0), -.1, .045, DARK)); return b

# ---------------------------------------------------------------- the screen: a frame leaning back 20 degrees and its pane
S0, S1 = V((0, -.235, 1.120)), V((0, -.016, 1.735))        # foot and top of the frame, at its middle
SU = (S1 - S0).normalized(); SN = V((0, -SU.z, SU.y))      # up the frame; out of it, to the nose
def on_screen(x, z, d=0): return S0 + SU * ((z - S0.z) / SU.z) + V((x, 0, 0)) + SN * d
def loop(w0, w1, z0, z1, e, d):
    """Eight points round the frame: half widths below and above, the corners cut by e."""
    h = [(w0 - e, z0), (w0, z0 + e), (w1, z1 - e), (w1 - e, z1)]
    return [on_screen(x, z, d) for x, z in h + [(-x, z) for x, z in h[::-1]]]
def screen(p, g):
    O = lambda d: loop(.735, .705, 1.120, 1.735, .030, d); I = lambda d: loop(.655, .632, 1.285, 1.665, .045, d); k = 8; T = .022
    vs = O(T) + I(T) + O(-T) + I(-T); fs = []
    for i in range(k):
        j = (i + 1) % k
        fs += [[i, j, k + j, k + i], [2 * k + i, 3 * k + i, 3 * k + j, 2 * k + j], [i, 2 * k + i, 2 * k + j, j], ([k + i, k + j, 3 * k + j, 3 * k + i], DARK)]
    p.add(vs, fs, PAINT)
    g.prism(I(0), SN, -.004, .004, "glass")                              # a closed pane: the open car is seen from behind it too

# ---------------------------------------------------------------- what stands on the shell
HOOP_Y = .800
def details(p):
    w, z0, z1 = MOUTH
    for i in range(4):                                                                           # the mouth's level bars
        z = z0 + (z1 - z0) * (i + 1) / 5; p.box((-w - .01, -1.478, z - .013), (w + .01, -1.455, z + .013), PAINT)
    p.box((-.440, -1.420, .500), (.440, SPLIT + .03, .885), DARK)                               # engine bay between the wings
    p.box((-.660, NOSE + .015, .470), (.660, NOSE + .085, .600), DARK)                          # front bumper
    p.box((-.180, NOSE, .485), (.180, NOSE + .03, .585), "plate")
    p.box((-.700, YT - .01, .420), (.700, YT + .075, .520), DARK)                               # rear bumper
    p.box((-.190, -.45, .300), (.190, .40, .460), DARK)                                          # gearbox and its guard
    # spare wheel on its carrier
    p.box((-.100, YT - .01, .850), (.100, TAIL - .215, 1.050), DARK); wheel(p, V((0, TAIL - WT, .950)), V((0, 1, 0)), V((1, 0, 0)))
    # hoop and its stays
    foot, knee, end = V((.655, HOOP_Y - .02, .70)), V((.650, HOOP_Y + .03, 1.560)), V((.440, HOOP_Y + .035, 1.769))
    left = [foot, knee, V((.570, HOOP_Y + .035, 1.735)), end]
    tube(p, left + [mx(q) for q in left[::-1]], .028 / math.cos(math.pi / 6), DARK)
    for s in (1, -1):
        def bx(a, b, m): p.box((min(s * a[0], s * b[0]), a[1], a[2]), (max(s * a[0], s * b[0]), b[1], b[2]), m)
        px = lambda prof, a, b, m: p.prism_x(prof, *sorted((s * a, s * b)), m)
        px(lip(FRONT_ARCH, .040), X - .012, XF, DARK); px(lip(REAR_ARCH[1:-1] + [(YR - .400, SILL + .005)], .040), X - .012, XF, DARK)
        px([(-1.700, .505), (-1.050, .505), (-.780, .385), (.900, .385), (.900, .300), (-.800, .300), (-1.080, .420), (-1.700, .420)], .325, .390, DARK)   # frame rail
        lamp(p, (s * .345, -1.485, .905), (0, -1, 0), .105, "lamp"); lamp(p, (s * .345, -1.485, .700), (0, -1, 0), .050, "amber", proud=.02)
        tube(p, [(s * .400, NOSE + .050, .580), (s * .425, NOSE + .030, .665), (s * .420, NOSE + .035, .735), (s * .395, NOSE + .060, .785)], [.030, .028, .021, .006], "chrome")   # tow hook
        tube(p, [(s * .650, HOOP_Y + .020, 1.560), (s * .655, 1.500, .900)], .024, DARK)
        bx((.555, YT - .01, .785), (.675, YT + .030, .945), "red");
        bar(p, (s * .730, -.185, 1.130), (s * .860, -.200, 1.280), .024, .024, DARK); bx((.815, -.215, 1.235), (.965, -.185, 1.425), DARK); bx((.827, -.190, 1.247), (.953, -.175, 1.413), "chrome")   # mirrors
        a = on_screen(s * .10 + .10, 1.265, .030); bar(p, a, a + V((-.30, 0, 0)) + SU * .13, .016, .012, BLACK, up=SN)   # wipers
    p.box((.475, YT - .01, .560), (.725, YT + .018, .710), "plate")

def wheel(p, c, axis, u, lug=.055, rim=.215, deep=.055):
    """Il Camoscio's off-road wheel in this car's size, 94 triangles: a 12-sided tyre with six lugs standing on its outer shoulder,
    six cut-backs between them that run down to the rim, and a plain steel disc. `axis` points away from the car."""
    n = 12; v = axis.cross(u); vs = []; fs = []
    for i in range(n):
        d = u * math.cos(2 * math.pi * i / n) + v * math.sin(2 * math.pi * i / n)
        vs += [c + axis * x + d * r for x, r in ((-WT, RT), (WT - lug, RT), (WT, RT), (WT, rim))]
    vs.append(c + axis * (WT - deep))
    for i in range(n):
        a, b = 4 * i, 4 * ((i + 1) % n); fs.append(([a, b, b + 1, a + 1], "tyre"))
        if i % 2 == 0: fs += [([a + 1, b + 1, b + 2, a + 2], "tyre"), ([a + 2, b + 2, b + 3, a + 3], "tyre")]
        else: fs.append(([a + 1, b + 1, b + 3, a + 3], "tyre"))
        fs += [([a + 3, b + 3, 4 * n], HUB), ([a + 1, a + 2, a + 3] if i % 2 == 0 else [a + 3, a + 2, a + 1], "tyre")]
    fs.append(([4 * i for i in range(n)][::-1], "tyre")); p.add(vs, fs, "tyre")

# ---------------------------------------------------------------- the cabin
DASH = -.105; DIAL = V((.370, DASH, 1.203)); DIAL_R = .060
LEAN = math.radians(27); HUBW = V((.370, -.010, 1.197)); COL = V((0, -math.cos(LEAN), -math.sin(LEAN))); RIM = .190
LEVER, LEVER2 = V((.0, -.060, .690)), V((-.075, .075, .690))
def furniture():
    c = Part()
    for x in (.370, -.370):
        c.prism_x([(.130, .640), (.155, .770), (.520, .742), (.640, 1.420), (.735, 1.400), (.640, .640)], x - .235, x + .235, SEAT)
        c.box((x - .190, .180, .540), (x + .190, .600, .650), BLACK)
    c.prism_x([(1.120, .560), (1.120, .830), (1.480, .800), (1.560, 1.170), (1.640, 1.150), (1.600, .560)], -.450, .450, SEAT)
    c.prism_x([(-.200, .900), (-.200, 1.175), (-.125, 1.190), (DASH, 1.180), (DASH, .920)], -.703, .703, BLACK)      # dashboard
    c.prism_x([(-.500, .54), (-.500, .780), (-.250, .700), (.160, .690), (.160, .54)], -.150, .150, BLACK)              # tunnel
    c.box((.290, -.150, 1.150), (.450, DASH, 1.275), BLACK)                                         # the speedometer's pod, over the wheel's hub
    n = V((0, 1, 0)); c.disc(DIAL, n, (1, 0, 0), DIAL_R, 12, .010, .004, FACE)
    def mark(pts, m):
        pts = [V(q) for q in pts]
        if (pts[1] - pts[0]).cross(pts[2] - pts[0]).dot(n) < 0: pts = pts[::-1]
        c.add(pts, [list(range(len(pts)))], m)
    def ray(x, z, h, deg, r0, r1, hw, m):
        a = math.radians(deg); dx, dz = -math.sin(a), math.cos(a)
        mark([(x + dx * r + dz * w, DASH + h, z + dz * r - dx * w) for r, w in ((r0, -hw), (r0, hw), (r1, hw), (r1, -hw))], m)
    for k in range(9): ray(DIAL.x, DIAL.z, .0115, -135 + 33.75 * k, .040, .055, .003, "white")       # every 20 km/h of 160
    for x in (.215, .130):                                                                          # two small gauges, their hands fixed
        c.disc((x, DASH, 1.112), n, (1, 0, 0), .030, 8, .008, .004, FACE); ray(x, 1.105, .0095, -20 if x > .2 else 15, .002, .024, .002, "amber")
    bar(c, HUBW + COL * .015, HUBW + COL * .270, .040, .040, BLACK)                                 # steering column
    for x, w in ((.480, .055), (.370, .055), (.255, .045)): c.slab((x, -.420, .700), (0, 1, .5), (1, 0, 0), w, .085, .02, 0, BLACK)
    c.box((-.120, -.090, 1.580), (.120, -.065, 1.640), BLACK)                                       # rear-view mirror
    return c

def steering_wheel():
    """In the node's own frame: the rim in XZ, the column along +Y, away from the driver."""
    s = Part(); t = .013; n = 12; vs = []; fs = []
    for k in range(n):
        a = 2 * math.pi * k / n; c, si = math.cos(a), math.sin(a)
        vs += [((RIM - 2 * t) * c, -t, (RIM - 2 * t) * si), (RIM * c, -t, RIM * si), (RIM * c, t, RIM * si), ((RIM - 2 * t) * c, t, (RIM - 2 * t) * si)]
    for k in range(n):
        a, b = 4 * k, 4 * ((k + 1) % n); fs += [[a + j, a + (j + 1) % 4, b + (j + 1) % 4, b + j] for j in range(4)]
    s.add(vs, fs, BLACK)
    for deg in (0, 180, 270):
        a = math.radians(deg); d = V((math.cos(a), 0, math.sin(a))); bar(s, d * .030, d * (RIM - 1.6 * t), .034, .014, HUB, up=(0, 1, 0))
    s.disc((0, 0, 0), (0, -1, 0), (1, 0, 0), .036, 8, .018, .025, BLACK); return s
def needle():
    return Part().prism([(x, -.003, z) for x, z in ((-.004, -.012), (.004, -.012), (.0015, .052), (-.0015, .052))], (0, -1, 0), 0, .003, "red")
def stick(h, back, knob):
    s = Part(); top = V((0, back, h)); bar(s, (0, 0, -.03), top, .022, .022, HUB, up=(0, 1, 0)); s.disc(top, top, (1, 0, 0), knob, 8, .035, .012, BLACK); return s
def axle(half, nose):
    """A live axle in its node's frame: the tube, the final drive's housing on the car's right, the leaves' seats."""
    s = Part(); s.disc((half, 0, 0), (1, 0, 0), (0, 1, 0), .040, 8, 0, 2 * half, DARK); x = -.085; e = nose
    rg = lambda y, r: [V((x + r * math.cos(math.pi * (k + .5) / 4), y, r * math.sin(math.pi * (k + .5) / 4))) for k in range(8)]
    s.loft([rg(-e * .155, .060), rg(-e * .070, .148), rg(e * .060, .148), rg(e * .200, .050)], DARK); return s

def frame(at, to_driver, up):
    n = V(to_driver).normalized(); up = V(up).normalized(); x = (-n).cross(up); m = Matrix.Identity(4)
    for i, col in enumerate((x, -n, up)):
        for j in range(3): m[j][i] = col[j]
    for j in range(3): m[j][3] = at[j]
    return m

def main():
    bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene
    root = bpy.data.objects.new("gipippa", None); sc.collection.objects.link(root); root["m7_chassis_origin"] = [0.0, 0.0, 0.0]
    def node(name, mesh, m=None):
        o = bpy.data.objects.new(name, mesh); mesh.name = name; sc.collection.objects.link(o); o.parent = root
        if m is not None: o.matrix_world = m
        return o
    def made(part, **kw):
        t = to_obj("t", part); me = finish(t, **kw); bpy.data.objects.remove(t); return me
    shells = []
    for o in (tub(), bonnet(), scuttle(), wings(), face()): o.data = finish(o, mirror=True); print("OUT %-9s %s" % (o.name, checks(o))); shells.append(o)
    d, g = Part(), Part(); screen(d, g); details(d); d.box((-X + .012, SPLIT - .02, .90), (X - .012, SPLIT + .02, 1.060), DARK)
    x = to_obj("details", d); x.data = finish(x); print("OUT %-9s %s" % ("details", checks(x)))
    with bpy.context.temp_override(active_object=x, selected_editable_objects=[x] + shells, selected_objects=[x] + shells): bpy.ops.object.join()
    x.name = x.data.name = "body"; x.parent = root
    node("glass", made(g)); bpy.data.materials["glass"].node_tree.nodes["Principled BSDF"].inputs["Alpha"].default_value = .18
    f = to_obj("t", furniture()); me = finish(f); bpy.data.objects.remove(f); node("cabin", me)
    bm = bmesh.new(); bm.from_mesh(me)                                    # the flat marks on the dials face the driver
    bmesh.ops.reverse_faces(bm, faces=[q for q in bm.faces if any(e.is_boundary for e in q.edges) and q.normal.y < 0]); bm.to_mesh(me); bm.free()
    node("steering_wheel", made(steering_wheel()), frame(HUBW, -COL, COL.cross(V((1, 0, 0)))))
    node("needle_speed", made(needle()), frame(DIAL + V((0, .0105, 0)), (0, 1, 0), (0, 0, 1)))
    node("gear_lever", made(stick(.330, .070, .026)), Matrix.Translation(LEVER)); node("transfer_lever", made(stick(.230, .030, .022)), Matrix.Translation(LEVER2))
    node("axle_front", made(axle(TF - WT + .02, -1)), Matrix.Translation((0, YF, ZW))); node("axle_rear", made(axle(TR - WT + .02, 1)), Matrix.Translation((0, YR, ZW)))
    # (The wheels as the physics has them at rest, its springs settled under the driver: up to 0.2 mm off the round figures.
    # When a spring, a mass or a tyre of hers changes, take them anew: `chassis_pose().inverse() * wheel_pose(i)` of a new `Car`; the game's
    # test `a_car_sits_where_its_file_says` allows 0.1 mm.)
    for name, s, at in (("wheel_fl", 1, (.708587, -1.186126, .350170)), ("wheel_fr", -1, (-.708413, -1.186003, .349883)),
                        ("wheel_rl", 1, (.699958, 1.186026, .350142)), ("wheel_rr", -1, (-.700042, 1.186035, .349890))):
        w = Part(); wheel(w, V((0, 0, 0)), V((s, 0, 0)), V((0, 1, 0))); node(name, made(w, angle=40), Matrix.Translation(at))
    cd = bpy.data.cameras.new("camera_forward"); cd.sensor_fit = "VERTICAL"; cd.angle_y = math.radians(75); cd.clip_start = .03
    cam = bpy.data.objects.new("camera_forward", cd); sc.collection.objects.link(cam); cam.parent = root; cam.matrix_world = Matrix.Translation((.370, .440, 1.500)) @ Matrix.Rotation(math.pi, 4, "Z") @ Matrix.Rotation(math.radians(86), 4, "X")
    bpy.context.view_layer.update(); lo = [1e9] * 3; hi = [-1e9] * 3; wide = 0; tot = 0
    for o in bpy.data.objects:
        if o.type != "MESH": continue
        tot += tris_of(o)
        for v in o.data.vertices:
            q = o.matrix_world @ v.co
            for i in range(3): lo[i] = min(lo[i], q[i]); hi[i] = max(hi[i], q[i])
            if q.z < 1.1: wide = max(wide, abs(q.x))
    print("OUT size: length %.3f (3.891; nose %.3f, tail %.3f)  width without mirrors %.3f (1.659)  height %.3f (1.801)  lowest %.3f" % (hi[1] - lo[1], lo[1], hi[1], 2 * wide, hi[2], lo[2]))
    for o in sorted(bpy.data.objects, key=lambda o: o.name):
        if o.type == "MESH": print("OUT %-15s %s" % (o.name, checks(o)))
    print("OUT all: %d triangles; materials: %s" % (tot, sorted(m.name for m in bpy.data.materials if m.users)))
    bpy.ops.outliner.orphans_purge(do_local_ids=True, do_linked_ids=True, do_recursive=True)
    check_car(stop=False)
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, "gipippa.blend"), copy=True)
    if REN != "-":
        sun = rig(); VIEWS["low"] = ((-3.4, -4.6, .85), (0, -.1, .75), 60, -130); VIEWS["back"] = ((0, 11.5, 1.0), (0, 0, .85), 105, 30); VIEWS["ahead"] = ((0, -11.5, 1.0), (0, 0, .85), 105, -150)
        VIEWS["side"] = ((11.5, .16, 1.0), (0, .16, .85), 95, 60); VIEWS["front"] = ((4.0, -5.4, 2.2), (0, .05, .75), 65, 30)
        for v in ("front", "rear", "side", "top", "low", "ahead", "back", "tailq"): shoot(v, os.path.join(REN, v + ".png"), sun, res=(1280, 800))
        sc.camera = cam; cam.data.lens_unit = "MILLIMETERS"; sc.render.resolution_x, sc.render.resolution_y = 1280, 720; sc.render.filepath = os.path.join(REN, "eye.png"); bpy.ops.render.render(write_still=True)
main()
