# La Piera's cloth roof as it opens: the parts the game shows by the roof's state, and the cloth's shapes on its way.
# Run:  blender -b --python-exit-code 1 target/models/piera/people.blend --python models/cars/piera/build/007-roof.py -- OUT.blend   (the game's export reads OUT.blend)
#   roof_fabric    the cloth closed, as steps 001 to 003 made it: the parked car's too
#   roof_cloth     the cloth as soon as it is not closed: what is left of the panel, a stiff bar along its front edge and three folds
#   roof_lining    its underside, seen from the seats while it moves
#   roof_open_rim  the edge of the opening
# The front edge goes evenly from the opening's front to its rear and the folds grow evenly, so every corner goes straight but
# where the front edge takes a row of the panel with it, and where the bar has its full thickness: a shape key at each of these
# and at the end, named by its share of the way, has the movement whole.
# The folds right back are the stack the game drew before the cloth was in the file (by eye): three pillows, 69 mm high.
import bpy, bmesh, sys, os
from mathutils import Vector as V
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "game.py")).read())
obj = bpy.data.objects
closed = obj["roof_fabric"]

# ---- the panel, from the closed cloth's top
top = [[closed.data.vertices[i].co.copy() for i in p.vertices] for p in closed.data.polygons
       if closed.data.materials[p.material_index].name == "c_2B2B2E" and p.normal.z > .3]
assert len(top) == 40, len(top)
side = {}  # the cloth's height along the car at each of its places across it: right edge, .., crown, .., left edge
for c in (c for f in top for c in f): side.setdefault(round(c.x / .2), {})[round(c.y, 2)] = c
ROWS = sorted(side[0]); FRONT, REAR = ROWS[0], ROWS[-1]
assert len(ROWS) == 6 and len(side) == 5 and all(sorted(s) == ROWS for s in side.values()), ROWS
NEAR = 1e-4  # rows that the front edge has taken with it lie this far apart, so that they still face a way

def on_cloth(column, y):
    """The closed cloth's place at `y`, in a column across."""
    rows = side[column]
    a = max([r for r in ROWS if r <= y] or [FRONT]); b = min([r for r in ROWS if r > y] or [REAR])
    return rows[a].lerp(rows[b], (y - a) / (b - a)) if b > a else rows[a].copy()

def front(share): return FRONT + (REAR - FRONT) * share

def row(y, share):
    """Where the front edge has moved the row that lies at `y` with the roof closed."""
    n = len(ROWS) - 1 - ROWS.index(y)
    return max(y, front(share) - NEAR * n) if share < 1 else REAR - NEAR * n

def panel(share, drop=0):
    def at(c):
        p = on_cloth(round(c.x / .2), row(round(c.y, 2), share))
        return p + (V((0, p.y, .75)) - p).normalized() * drop if drop else p
    return [[at(c) for c in f] for f in top]

# ---- where the stack lies, behind the opening
ACROSS = (-.409, -.3, -.15, 0, .15, .3, .409)
REST = (1.2901, 1.3038, 1.3140, 1.3167, 1.3140, 1.3038, 1.2901)  # where the stack lies: 8 to 15 mm over the body's skin at the opening's rear edge
def rest(x):
    n = min(max([i for i, a in enumerate(ACROSS) if a <= x] or [0]), len(ACROSS) - 2)
    return REST[n] + (REST[n + 1] - REST[n]) * (x - ACROSS[n]) / (ACROSS[n + 1] - ACROSS[n])

# ---- the bar: a square rod on the front edge, its half thickness full when a fifth of the way is done; it ends inside the stack, its lower edge level with the stack's
def bar(share):
    h = max(.0005, .011 * min(share / .2, 1))
    line = [on_cloth(c, min(front(share), REAR)) + V((0, 0, .4 * h)) for c in sorted(side)]
    if share == 1: line = [V((p.x, p.y + .015, rest(p.x) + h)) for p in line]
    out = []
    for a, b in zip(line, line[1:]):
        d = (b - a).normalized(); u = d.cross(V((0, 0, 1))).normalized() * h; v = d.cross(u).normalized() * h
        k = [u + v, -u + v, -u - v, u - v]
        out += [[a + k[i], b + k[i], b + k[(i + 1) % 4], a + k[(i + 1) % 4]] for i in range(4)]
    return out

# ---- the folds: from the closed cloth's roll (step 001) to the stack behind the opening
roll = [v.co for p in closed.data.polygons if closed.data.materials[p.material_index].name == "c_232325"
        and all(closed.data.vertices[i].co.y > REAR + .003 for i in p.vertices) for v in (closed.data.vertices[i] for i in p.vertices)]
r0, r1 = min(c.y for c in roll), max(c.y for c in roll)
def under_roll(x):
    low = sorted({(round(c.x, 3), round(c.z, 3)) for c in roll})
    foot = {}
    for a, z in low: foot[round(a / .2)] = min(foot.get(round(a / .2), 9), z)
    k = max(-2, min(1, int(x // .2045))); t = x / .2045 - k
    return foot[k] + (foot[k + 1] - foot[k]) * t
THICK = .028  # the roll's
def folds(share):
    mix = lambda a, b: a + (b - a) * share
    length, height, mid = mix(r1 - r0, .135), mix(THICK, .069), mix((r0 + r1) / 2, .398)
    foot = [mix(under_roll(x), z) for x, z in zip(ACROSS, REST)]
    out = []
    for k in range(3):
        lo, hi = height * k / 3, height * (k + 1) / 3
        half, y, c = .5 * length * (1 - .08 * k), mid + .004 * k, .36 * (hi - lo)  # each a soft pillow, a groove between it and the next
        ring = [(half - c, lo), (c - half, lo), (-half, lo + c), (-half, hi - c), (c - half, hi), (half - c, hi), (half, hi - c), (half, lo + c)]
        at = lambda n, s: V((ACROSS[n], y + ring[s][0], foot[n] + ring[s][1]))
        for n in range(len(ACROSS) - 1):
            out += [[at(n, s), at(n, (s + 1) % 8), at(n + 1, (s + 1) % 8), at(n + 1, s)] for s in range(8)]
        out += [[at(n, s) for s in range(8)] for n in (0, len(ACROSS) - 1)]
    return out

# ---- the nodes
def material(name):
    m = bpy.data.materials.get(name)
    assert m, name
    return m

def node(name, faces, smooth, outside, mats):
    """A node of `faces(share)`: lists of corners, the same ones at every share. `outside(n, corners)`: whether a face's normal looks out."""
    old = obj.get(name)
    if old: bpy.data.objects.remove(old)
    me = bpy.data.meshes.new(name); o = obj.new(name, me); closed.users_collection[0].objects.link(o)
    o.parent = closed.parent; o.matrix_parent_inverse = closed.matrix_parent_inverse.copy(); o.matrix_basis = closed.matrix_basis.copy()
    # (Turned the right way and joined at the share where nothing lies together.)
    shape = faces(MODEL)
    turned = [f if outside(n, f) else f[::-1] for n, f in enumerate(shape)]
    index, corners, polygons = {}, [], []
    for n, f in enumerate(shape):
        ids = []
        for k, c in enumerate(f):
            key = (smooth(n), tuple(round(x, 6) for x in c)) if smooth(n) else (n, k)
            if key not in index: index[key] = len(corners); corners.append((n, k))
            ids.append(index[key])
        polygons.append(ids if turned[n] is f else ids[::-1])
    me.from_pydata([shape[n][k] for n, k in corners], [], polygons)
    for m in mats(None): me.materials.append(material(m))
    for n, p in enumerate(me.polygons): p.use_smooth = bool(smooth(n)); p.material_index = mats(n)
    basis = faces(0)
    o.shape_key_add(name="closed", from_mix=False)
    for v, (n, k) in enumerate(corners): o.data.shape_keys.key_blocks[0].data[v].co = basis[n][k]; me.vertices[v].co = basis[n][k]
    for share in SHARES:
        there = faces(share); key = o.shape_key_add(name=repr(round(share, 6)) if share < 1 else "1", from_mix=False); key.value = 0
        for v, (n, k) in enumerate(corners): key.data[v].co = there[n][k]
    return o

MODEL = .1
SHARES = sorted([(y - FRONT) / (REAR - FRONT) for y in ROWS[1:-1]] + [.2, 1])
PANEL, BAR, FOLD = len(top), 4 * (len(side) - 1), 6 * 8 + 2
def middle(f): return sum(f, V()) / len(f)
def normal(f):  # Newell
    return sum((a.cross(b) for a, b in zip(f, f[1:] + f[:1])), V())
def out_of(n, f):
    if n < PANEL: return normal(f).z > 0
    if n < PANEL + BAR:
        a = (n - PANEL) // 4 * 4 + PANEL
        return normal(f).dot(middle(f) - middle([c for g in cloth(MODEL)[a:a + 4] for c in g])) > 0
    k = (n - PANEL - BAR) // FOLD; first = PANEL + BAR + k * FOLD
    m = (n - first) // 8
    if n - first >= 48: return normal(f).x * (1 if n - first == 49 else -1) > 0
    return normal(f).dot(middle(f) - middle([c for g in cloth(MODEL)[first + m * 8:first + m * 8 + 8] for c in g])) > 0
def cloth(share): return panel(share) + bar(share) + folds(share)
SHADES = ["c_2B2B2E", "c_232325", "c_262628"]  # the cloth, and its folds and bar 0.8, 1 and 0.88 of it
def shade(n):
    if n is None: return SHADES
    return 0 if n < PANEL else 1 if n < PANEL + BAR else (1, 0, 2)[(n - PANEL - BAR) // FOLD]
c = node("roof_cloth", cloth, lambda n: n < PANEL, out_of, shade)
l = node("roof_lining", lambda share: panel(share, .008), lambda n: True, lambda n, f: normal(f).z < 0, lambda n: ["c_DBD4BD"] if n is None else 0)

say_shown("closed", "roof_fabric")
say_shown("open", "roof_cloth")
say_shown("open", "roof_open_rim", unshadowed=True)
say_shown("moving", "roof_lining", unshadowed=True)
# The light: the opening the game lit the cabin through before (its front edge 8 cm behind the hole's, so a tenth less light than
# the hole lets in), 0.6 s and the brightening by eye.
Z = 1.305
say_opens(seconds=.6, sky=3, opening=[(-.409, -.34, Z), (.409, -.34, Z), (.409, .344, Z), (-.409, .344, Z)])

# Checks: the moving cloth starts where the closed one lies, and right back only the stack is seen.
for f, g in zip(panel(0), top): assert all((a - b).length < 6e-4 for a, b in zip(f, g))
stack = [c for f in folds(1) for c in f]
print("OUT roof_cloth: keys", [k.name for k in c.data.shape_keys.key_blocks[1:]], "triangles", sum(len(p.vertices) - 2 for p in c.data.polygons))
print("OUT stack %.3f to %.3f, top %.3f; bar at the end %.3f to %.3f, top %.3f; roll %.3f to %.3f" % (
    min(p.y for p in stack), max(p.y for p in stack), max(p.z for p in stack), *(f(p.y for g in bar(1) for p in g) for f in (min, max)),
    max(p.z for g in bar(1) for p in g), r0, r1))
bpy.ops.wm.save_as_mainfile(filepath=sys.argv[sys.argv.index("--") + 1])
