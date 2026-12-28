# Arco's castle: the keep, the summit tower in its ring wall, the wall that climbs between them, and what stands of
# the palace. One node per part, with its zero at the lidar terrain cell holding its foot. No terrain mesh.
# Beside each part what a car hits of it: upright convex prisms, never drawn, `solid_<part>` or `solid_<part>_<n>`; and what
# is drawn in its place from far, `lighter_<part>`, which the part names (`m7_lighter`).
# Run: models/build.sh arco-castle, or directly:
#   blender -b --factory-startup --python-exit-code 1 --python models/landmarks/arco-castle/build/001-build.py -- - target/models/arco-castle -
# (the first and the last argument are the cars' starting file and picture folder, which this build does not have.)
#
# Where the figures come from (README.md beside build/ has the list part by part):
#   - every place, length and height: read by us in the Province of Trento's lidar alone (terrain model and first-return
#     surface model, 0.5 m, CC BY 4.0), ETRS89 / UTM 32N. Written here as E less 646,000, N less 5,087,000 and metres
#     above sea level, as they were read. Nothing is taken from the map.
#   - what the lidar does not show (merlons' shape, where the openings are, colours): by eye from our own photographs
#     of 24 and 26 December 2026, taken from the south and the south-west. Proportions and counts only; the photographs
#     are not in the repository and nothing is traced from them.
#   - ASSUMED, flagged where it is used: wall thicknesses, the wall's height where trees cover it, the keep's faces no
#     photograph shows.
#   - the rock's sheet: ../rock.json, written by ../survey/rock.py from the same lidar.
# Axes: +X east, +Y north, +Z up, metres. Blender's exporter writes glTF's Y up, so that there +X is east and +Z south.
# Helpers: models/shared/helpers.py.
import sys, os, json
HERE = os.path.dirname(os.path.abspath(__file__))
exec(open(os.path.join(HERE, "..", "..", "..", "shared", "helpers.py")).read())

ROOT = "arco-castle"
E0, N0 = 646000.0, 5087000.0   # the figures below are less these

def lin(h):
    v = [int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]
    return tuple(c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4 for c in v)
# Colours: by eye from the photographs (pale grey-beige limestone in winter sun), not measured.
NEW_MATS.update({
    "stone": (lin("B8AE98"), 0.0, .9),          # the walls
    "stone_worn": (lin("968E7C"), 0.0, .95),    # wall tops and broken edges
    "stone_pale": (lin("D6D0BE"), 0.0, .9),     # the dressed frames of the keep's large windows
    "opening": (lin("24211E"), 0.0, 1.0),       # windows and doors: dark, as from far
    "rock": (lin("827A69"), 0.0, 1.0),          # the skirts only: bare rock, estimated by eye
    "solid": (lin("C040C0"), 0.0, 1.0),         # the solid shapes, which are never drawn: a colour nobody takes for stone
})
STONE, WORN, PALE, DARK_IN = "stone", "stone_worn", "stone_pale", "opening"
UP = V((0, 0, 1))

# ------------------------------------------------------------------ shared shapes
def opening(part, c, n, w, h, arched=False, m=DARK_IN, proud=.06, sink=.3):
    """A window or a door as a dark slab on the wall's face at c, w wide and h tall; arched: a pointed head."""
    c = V(c); n = V(n).normalized(); u = UP.cross(n)
    pts = [c - u * w / 2 - UP * h / 2, c + u * w / 2 - UP * h / 2]
    if arched: pts += [c + u * w / 2 + UP * (h / 2 - w / 2), c + UP * h / 2, c - u * w / 2 + UP * (h / 2 - w / 2)]
    else: pts += [c + u * w / 2 + UP * h / 2, c - u * w / 2 + UP * h / 2]
    part.prism(pts, n, -sink, proud, m)

def sides(pts, t, closed=False):
    """The two faces of a wall t thick along a line seen from above, as (left, right) at each of its points. Corners are
    mitred."""
    k = len(pts); P2 = [V((p[0], p[1])) for p in pts]
    def run(i, step):                                    # the direction of the nearest real stretch before or after a point
        j = i
        for _ in range(k):
            a, b = (j - 1, j) if step < 0 else (j, j + 1)
            if not closed and (a < 0 or b > k - 1): return None
            d = P2[b % k] - P2[a % k]
            if d.length > .05: return d.normalized()
            j += step
        return None
    out = []
    for i in range(k):
        a, b = run(i, -1), run(i, 1); a = a or b; b = b or a
        d = a + b; d = d.normalized() if d.length > 1e-6 else a
        nrm = V((-d.y, d.x)); o = nrm * (t / 2 / max(.5, nrm.dot(V((-a.y, a.x)))))
        x, y = pts[i][:2]; out.append(((x + o.x, y + o.y), (x - o.x, y - o.y)))
    return out

def wall(part, pts, t, closed=False, m=STONE, m_top=WORN):
    """A wall along a line seen from above: pts = [(x, y, top, base)], t its thickness. A step in its top is two points
    1 cm apart. A closed wall ends where it began."""
    k = len(pts); verts = []; faces = []
    for (l, r), (_, _, top, base) in zip(sides(pts, t, closed), pts):
        verts += [(*l, base), (*l, top), (*r, top), (*r, base)]
    for i in range(k if closed else k - 1):
        p, q = 4 * i, 4 * ((i + 1) % k)
        faces += [[p, q, q + 1, p + 1], ([p + 1, q + 1, q + 2, p + 2], m_top), [p + 2, q + 2, q + 3, p + 3], [p + 3, q + 3, q, p]]
    if not closed: faces += [[0, 1, 2, 3], [4 * k - 4, 4 * k - 3, 4 * k - 2, 4 * k - 1]]
    part.add(verts, faces, m)

def steps(line):
    """[(x, y, top, base)] from [(x, y, top, base)] where a point may give two tops, (before, after): a step there."""
    out = []
    for i, (x, y, top, base) in enumerate(line):
        if not isinstance(top, tuple): out.append((x, y, top, base)); continue
        nx, ny = line[i + 1][0] - x, line[i + 1][1] - y; l = math.hypot(nx, ny)
        out += [(x, y, top[0], base), (x + nx / l * .01, y + ny / l * .01, top[1], base)]
    return out

# ------------------------------------------------------------------ what a car hits
def solid(part, outline, foot, top):
    """An upright prism a car hits, about the part's foot: its outline seen from above, its foot and its top. The game takes
    it as it takes a building, so it is convex and stands on nothing else."""
    o = [V((p[0], p[1])) for p in outline]; k = len(o)
    turns = [(o[(i + 1) % k] - o[i]).cross(o[(i + 2) % k] - o[(i + 1) % k]) for i in range(k)]
    if all(c < 0 for c in turns): o.reverse()
    elif not all(c > 0 for c in turns): raise SystemExit("a solid shape is not convex: %s" % [tuple(p) for p in o])
    if not top > foot: raise SystemExit("a solid shape from %s to %s" % (foot, top))
    if not hasattr(part, "solids"): part.solids = []
    part.solids.append((o, foot, top))

def solid_wall(part, line, t, closed=False):
    """A wall's solid shapes, one for each stretch of its line [(x, y, top or (before, after), base)]: the drawn wall's own
    corners, from the lower base of the stretch to its higher top, as the game takes a wall of its own."""
    at = sides(line, t, closed); k = len(line); two = lambda top: top if isinstance(top, tuple) else (top, top)
    for i in range(k if closed else k - 1):
        a, b = line[i], line[(i + 1) % k]
        if math.hypot(b[0] - a[0], b[1] - a[1]) < .05: continue                          # the 2 cm a closed line ends short of its start
        (al, ar), (bl, br) = at[i], at[(i + 1) % k]
        solid(part, [ar, br, bl, al], min(a[3], b[3]), max(two(a[2])[1], two(b[2])[0]))

# ------------------------------------------------------------------ the rock under the castle
# The 5 m sheet held below the terrain cells (see ../survey/rock.py) bounds the skirts. It is not exported.
with open(os.path.join(HERE, "..", "rock.json")) as f:
    ROCK_DATA = json.load(f)
ROCK_E, ROCK_N = ROCK_DATA["e0"] - E0, ROCK_DATA["n0"] - N0
def sheet(e, n):
    """The height of the rock's sheet under a place (E and N less E0, N0), or None beyond it."""
    rows, c = ROCK_DATA["rows_from_the_south"], ROCK_DATA["cell"]; i, j = (e - ROCK_E) / c, (n - ROCK_N) / c
    if not (0 <= i < len(rows[0]) - 1 and 0 <= j < len(rows) - 1): return None
    i0, j0 = int(i), int(j); u, v = i - i0, j - j0
    if v <= u: return rows[j0][i0] * (1 - u) + rows[j0][i0 + 1] * (u - v) + rows[j0 + 1][i0 + 1] * v
    return rows[j0][i0] * (1 - v) + rows[j0 + 1][i0] * (v - u) + rows[j0 + 1][i0 + 1] * u
def down(e, n, base):
    """A part's skirt reaches half a metre below the sheet if it is lower than the base."""
    s = sheet(e, n)
    return base if s is None else min(base, s - .5)
def down_along(pts, bases, t, closed=False):
    """The bases of a wall through pts (E, N), t thick: each point's own, or lower where the rock's sheet is lower anywhere
    along the two stretches that meet there, looked at every half metre along them, in the middle and at both faces with
    half a metre of room (a wall's base runs straight from point to point, and the sheet between two points may dip)."""
    k = len(pts); lows = []
    for i in range(k if closed else k - 1):
        a, b = V(pts[i]), V(pts[(i + 1) % k]); d = b - a; l = d.length; low = 1e9
        if l > 1e-6:
            n = V((-d.y, d.x)) / l
            for j in range(int(l / .5) + 2):
                q = a + d * min(1.0, j * .5 / l)
                for off in (-t / 2 - .5, 0.0, t / 2 + .5):
                    low = min(low, down(q.x + n.x * off, q.y + n.y * off, 1e9))
        lows.append(low)
    out = []
    for i in range(k):
        near = [lows[j % len(lows)] for j in (i - 1, i) if closed or 0 <= j < len(lows)]
        out.append(min([bases[i]] + near))
    return out
def stands(part, foot, pts, tops, base, t, closed=False):
    """A wall of a part (its foot E, N, z) through pts (E, N) with a top at each (two where it steps), on its own base
    (one figure, or one for each point), and under that a skirt in the rock's colour down to the rock's sheet, where the
    sheet is lower: from far the wall stands on rock, not on 20 m of masonry. (The skirt is a solid of its own, kept in
    `part.skirt` and added when the part is finished, so that both stay closed.)"""
    e0, n0, z0 = foot; k = len(pts); bases = list(base) if isinstance(base, (list, tuple)) else [base] * k
    rel = lambda top: tuple(z - z0 for z in top) if isinstance(top, tuple) else top - z0
    line = [(e - e0, n - n0, rel(top), b - z0) for (e, n), top, b in zip(pts, tops, bases)]
    wall(part, steps(line), t, closed); solid_wall(part, line, t, closed)
    deep = down_along(pts, bases, t, closed)
    if any(d < b - .05 for d, b in zip(deep, bases)):
        wall(skirt_of(part), [(e - e0, n - n0, b - z0, d - z0) for (e, n), b, d in zip(pts, bases, deep)], t, closed, "rock", "rock")
def skirt_of(part):
    if not hasattr(part, "skirt"): part.skirt = Part()
    return part.skirt

# ------------------------------------------------------------------ a part from far
# The far view begins 350 m from the car on `low`, 700 on `medium`, 900 on `high` (`loaded` in assets/quality.json), where a
# pixel is 0.56 to 0.75 m (720, 1080 and 1440 lines, a lens of 60 degrees: assumed). So what is under FINE is left out, and a
# line may move by as much. By the lidar no ground from 350 m on looks down on the keep by more than 8 degrees within 700 m,
# 11 within 1,500 and 16 beyond: a level face 1.5 m deep is 0.2 to 0.4 m there, and is left out too. So is what no eye on
# that ground sees, looked at from 120 places of it (every 15 degrees, 350 to 1,500 m away) with the rock's sheet for ground:
# the inside of the ring but for what looks north (the ridge there is the one ground higher than the castle), of the uphill
# wall's stump and of the keep's north-west merlons, a skirt on a wall's uphill side, and one less than SHALLOW deep, which the
# sheet covers.
FINE = .5
SHALLOW = 3.5
class Light:
    """The faces of a lighter version, each seen from the side its corners run round counter-clockwise; with the way each
    corner is lit from, or flat."""
    def __init__(s): s.f = []
    def face(s, pts, m, lit=None): s.f.append(([V(p) for p in pts], m, lit)); return s
    def pane(s, c, n, w, h, m=DARK_IN, proud=.06):
        """An upright pane w wide and h tall before c, seen from where n points."""
        n = V(n).normalized(); u = UP.cross(n); c = V(c) + n * proud; u = u * (w / 2); v = UP * (h / 2)
        return s.face([c - u - v, c + u - v, c + u + v, c - u + v], m)

def simpler(line, closed=False):
    """The fewest points of a wall's line [(x, y, top or (before, after), base)] it can do with: between two that stay, the
    others lie within FINE of the straight wall, seen from above and at its top (its base, which is under the ground or on
    the skirt, within twice that). A step of twice FINE or less becomes a slope through its middle."""
    line = [(x, y, sum(t) / 2 if isinstance(t, tuple) and abs(t[0] - t[1]) <= 2 * FINE else t, b) for x, y, t, b in line]
    ends = lambda t: t if isinstance(t, tuple) else (t, t)
    def off(run):                                                                        # how far the points between a run's ends lie from the straight wall
        (ax, ay, at, ab), (bx, by, bt, bb) = run[0], run[-1]; at, bt = ends(at)[1], ends(bt)[0]
        dx, dy = bx - ax, by - ay; l2 = dx * dx + dy * dy; worst = 0.0
        for x, y, t, b in run[1:-1]:
            if isinstance(t, tuple) or not l2: return 1e9
            s = max(0, min(1, ((x - ax) * dx + (y - ay) * dy) / l2))
            worst = max(worst, math.hypot(x - ax - s * dx, y - ay - s * dy), abs(t - at - s * (bt - at)), abs(b - ab - s * (bb - ab)) / 2)
        return worst
    def fewest(run):                                                                     # (how many stretches, how far off in all, which points)
        best = [(0, 0.0, (0,))]
        for k in range(1, len(run)):
            best.append(min((best[i][0] + 1, best[i][1] + o, best[i][2] + (k,)) for i in range(k) for o in [off(run[i:k + 1])] if o <= FINE))
        return best[-1], run
    if not closed: (_, _, which), run = fewest(line); return [run[i] for i in which]
    (_, _, which), run = min((fewest(line[s:] + line[:s + 1]) for s in range(len(line))), key=lambda r: r[0][:2])
    return [run[i] for i in which[:-1]]

def far_wall(light, foot, pts, tops, base, t, closed=False, lid=False, skirts=(False,)):
    """A wall from far: its two faces (of a closed one the outside, and the inside that looks north), on as few points as it can do with, its two ends, its top
    where that is seen (`lid`), and the skirt in the rock's colour on its downhill side (`skirts`: on the left of its line or
    not; a closed wall's outside). As `stands` has them."""
    e0, n0, z0 = foot; bases = list(base) if isinstance(base, (list, tuple)) else [base] * len(pts)
    line = simpler([(e - e0, n - n0, top, b) for (e, n), top, b in zip(pts, tops, bases)], closed); k = len(line); face = sides(line, t, closed)
    deep = down_along([(p[0] + e0, p[1] + n0) for p in line], [p[3] for p in line], t, closed)
    way = lambda i: (V(line[(i + 1) % k][:2]) - V(line[i % k][:2])).normalized()
    clockwise = closed and sum(line[j][0] * line[(j + 1) % k][1] - line[(j + 1) % k][0] * line[j][1] for j in range(k)) < 0
    def lit(q, i, j):                                                                    # a corner of the face from i to j, smooth over a bend as the near wall is
        d = way(i); o = way(q - 1) if q == i else way(q) if q == j else d
        if not closed and (q == 0 or q == k - 1) or o.dot(d) < math.cos(math.radians(45)): return d
        far_ = lambda a: math.dist(line[a % k][:2], line[(a + 1) % k][:2])
        return (d * far_(i) + o * far_(q - 1 if q == i else q)).normalized()
    if closed: skirts = (clockwise,)
    for left in (True, False):                                     # the face on the left of the line, and the other
        at = lambda q, z: (q, (*face[q % k][0 if left else 1], z - z0))
        def look(pts, m, i, j):                                                          # (corners given as seen from the right)
            n = [(-d.y, d.x, 0) if left else (d.y, -d.x, 0) for d in (lit(q, i, j) for q, _ in pts)]; c = [xyz for _, xyz in pts]
            light.face(c[::-1] if left else c, m, n[::-1] if left else n)
        last = k if closed else k - 1; i = 0
        while i < last:
            j = i + 1
            while j < last and way(j).dot(way(i)) > math.cos(math.radians(1)): j += 1    # stretches in one line are one face
            over = []
            for q in range(j, i - 1, -1):
                before, after = line[q % k][2] if isinstance(line[q % k][2], tuple) else (line[q % k][2],) * 2
                if q != j: over.append(at(q, after))
                if q != i and (q == j or before != after): over.append(at(q, before))
            north = way(i).x if left else -way(i).x                                      # (of the way this face looks)
            if not closed or left in skirts or north > .3: look([at(i, line[i % k][3]), at(j, line[j % k][3])] + over, STONE, i, j)     # (its foot straight from end to end)
            if left in skirts and any(line[q % k][3] - deep[q % k] > SHALLOW for q in range(i, j + 1)):
                under = [at(q, z) for q, z in ((i, deep[i % k]), (j, deep[j % k]), (j, line[j % k][3]), (i, line[i % k][3]))]
                look([c for n, c in enumerate(under) if c not in under[:n]], "rock", i, j)     # (three corners where it runs out)
            i = j
    for q in () if closed else (0, k - 1):
        z = line[q][3] - z0, (max(line[q][2]) if isinstance(line[q][2], tuple) else line[q][2]) - z0; a, b = face[q] if q == 0 else face[q][::-1]
        light.face([(*a, z[0]), (*b, z[0]), (*b, z[1]), (*a, z[1])], STONE)
    for q in range(k - 1) if lid else ():                                                # (its level stretches are no more seen than any level top)
        if abs(line[q + 1][2] - line[q][2]) < .2 * math.dist(line[q][:2], line[q + 1][:2]): continue
        (al, ar), (bl, br) = face[q], face[q + 1]; za, zb = line[q][2] - z0, line[q + 1][2] - z0
        light.face([(*ar, za), (*br, zb), (*bl, zb), (*al, za)], WORN)

def lighter(name, light):
    """The faces as an object, each cut in as few triangles as it has corners less two."""
    bm = bmesh.new(); names = []; ways = []
    for pts, m, lit in light.f:
        if m not in names: names.append(m)
        f = bm.faces.new([bm.verts.new(p) for p in pts]); f.material_index = names.index(m); f.smooth = True
        f.normal_update(); ways += lit or [tuple(f.normal)] * len(pts)                   # (no corner is shared, so a corner's way is its own)
    bmesh.ops.triangulate(bm, faces=bm.faces, quad_method="BEAUTY", ngon_method="EAR_CLIP")
    me = bpy.data.meshes.new(name); bm.to_mesh(me); bm.free()
    me.normals_split_custom_set([ways[l.vertex_index] for l in me.loops])
    for n in names: me.materials.append(mat(n))
    o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); return o

# ------------------------------------------------------------------ the keep
# Lidar: a rectangle of 11.7 x 14.1 m turned 45 degrees, middle E 394.1 N 86.1; the south-west face (14.1 m, downhill),
# the south-east and the north-west (11.7 m) stand whole, their tops between 252 and 255 m (taken as sills 252.5, tips
# 255.0); the north-east wall (uphill) is down to 233-235 m but for a stub of 240-241 m at each end. No roof; the ground
# inside 231.3 m, outside 224.6-226.0 (SW), 228.9-234.5 (SE), 228.1-229.9 (NW), 231.4-234.6 (NE).
KEEP = (394.1, 86.1, 231.3)
KC = math.sqrt(.5)
def kp(u, v, z=0.0):
    """The keep's own frame: u along the south-west face towards the south-east, v uphill (north-east), z over its floor."""
    return V((KC * (u + v), KC * (v - u), z))
HU, HV = 7.05, 5.85            # half of 14.1 and of 11.7
KT = 1.5                       # ASSUMED wall thickness: the band of high cells in the lidar is 1.5 to 2 m wide
SILL, TIP = 21.2, 23.7         # 252.5 and 255.0 m over the floor's 231.3
KDEEP = min(down_along([(KEEP[0] + KC * (u + v), KEEP[1] + KC * (v - u)) for u, v in ((-7.05, -5.85), (7.05, -5.85), (7.05, 5.85), (-7.05, 5.85))], [KEEP[2] - 9.0] * 4, 0.0, True)) - KEEP[2]
                               # 2 m under the lowest ground beside it (9 m under the floor), and down to the rock's sheet all round
MW, MT, NOTCH = 1.5, .6, .9    # a merlon: width (photograph: six on the 14.1 m face, gaps of two thirds of one), thickness and the fork's depth, by eye

def ksolid(part, u0, u1, v0, v1, z0, z1): solid(part, [kp(u0, v0), kp(u1, v0), kp(u1, v1), kp(u0, v1)], z0, z1)
def kbox(part, u0, u1, v0, v1, z0, z1, m=STONE, m_top=WORN):
    part.prism([kp(u0, v0, z0), kp(u1, v0, z0), kp(u1, v1, z0), kp(u0, v1, z0)], UP, 0, z1 - z0, m, m_top)

def merlons(part, a, along, inward, length, count):
    """Forked merlons on a wall's top from `a` along it: the first and the last at the ends."""
    gap = (length - count * MW) / (count - 1)
    for i in range(count):
        p = a + along * (i * (MW + gap)); lo = UP * -.05; hi = UP * (TIP - SILL)
        part.prism([p + lo, p + along * MW + lo, p + along * MW + hi, p + along * (MW / 2) + hi - UP * NOTCH, p + hi], inward, 0, MT, STONE)

def keep():
    p = Part()
    plan = [(-HU, -HV), (HU, -HV), (HU, HV), (HU - KT, HV), (HU - KT, -HV + KT), (-HU + KT, -HV + KT), (-HU + KT, HV), (-HU, HV)]
    p.prism([kp(u, v, KDEEP) for u, v in plan], UP, 0, SILL - KDEEP, STONE, WORN)
    ksolid(p, -HU, HU, -HV, -HV + KT, KDEEP, TIP)                                        # the three walls that stand, to the merlons' tips
    for s in (1, -1): ksolid(p, *sorted((s * (HU - KT), s * HU)), -HV, HV, KDEEP, TIP)
    kbox(p, -HU + KT - .05, HU - KT + .05, HV - KT, HV, -1.0, 3.0)                       # what stands of the uphill wall: 233-235 m
    ksolid(p, -HU + KT - .05, HU - KT + .05, HV - KT, HV, -1.0, 3.0)
    for s in (1, -1):                                                                    # and its stubs at the two ends: 240-241 m
        u0, u1 = sorted((s * (HU - KT - 1.0), s * (HU - KT + .05))); kbox(p, u0, u1, HV - KT, HV, 2.9, 9.4); ksolid(p, u0, u1, HV - KT, HV, 2.9, 9.4)
    merlons(p, kp(-HU, -HV, SILL), kp(1, 0), kp(0, 1), 2 * HU, 6)                        # south-west: six in the photograph
    side = MT - .02                                                                      # the sides' rows begin 2 cm inside the corner merlons
    merlons(p, kp(HU, -HV + side, SILL), kp(0, 1), kp(-1, 0), 2 * HV - side, 5)          # south-east: five, by the same spacing
    merlons(p, kp(-HU, -HV + side, SILL), kp(0, 1), kp(1, 0), 2 * HV - side, 5)          # north-west: ASSUMED as the south-east, no photograph
    # The south-west face's openings, from the photograph taken square on to it (width 14.1 m as the scale):
    sw = kp(0, -1)
    for u in (-3.1, 2.0): opening(p, kp(u, -HV, 18.2), sw, .85, 1.2, True)               # two arched, 5.5 m under the tips
    for u, w, h, arch in ((-2.6, .8, 1.1, True), (1.5, 1.0, 1.3, True), (4.1, .5, .6, False)): opening(p, kp(u, -HV, 13.0), sw, w, h, arch)
    for u in (-5.3, -1.2, 3.0):                                                          # three large ones in dressed frames
        opening(p, kp(u, -HV, 7.9), sw, 2.0, 3.0, False, PALE, .03, .2); opening(p, kp(u, -HV, 7.9), sw, 1.4, 2.2)
    for z in (18.2, 13.0): opening(p, kp(HU, 0, z), kp(1, 0), .8, 1.1, True)             # south-east: two, one over the other, seen from far only
    return p                                                                             # north-west face: no photograph, left plain

def far_keep(l):
    a, top, low, stub = HU - KT, SILL, 3.0, 9.4                                          # the walls' inner side; the uphill wall's top and its stubs'
    q = lambda plan, m=STONE: l.face([kp(*p) for p in plan], m)
    q([(-HU, -HV, KDEEP), (HU, -HV, KDEEP), (HU, -HV, top), (-HU, -HV, top)])            # south-west, south-east, north-west
    q([(HU, -HV, KDEEP), (HU, HV, KDEEP), (HU, HV, top), (HU, -HV, top)])
    q([(-HU, HV, KDEEP), (-HU, -HV, KDEEP), (-HU, -HV, top), (-HU, HV, top)])
    gap = [(a, stub), (a - 1, stub), (a - 1, low), (1 - a, low), (1 - a, stub), (-a, stub)]
    q([(HU, HV, KDEEP), (-HU, HV, KDEEP), (-HU, HV, top), (-a, HV, top)] + [(u, HV, z) for u, z in gap[::-1]] + [(a, HV, top), (HU, HV, top)])     # uphill, with the walls' ends
    for s in (1, -1):                                                                    # the insides of the two side walls
        inner = [(s * a, HV, -1), (s * a, KT - HV, -1), (s * a, KT - HV, top), (s * a, HV, top)]
        q(inner if s > 0 else inner[::-1])
    q([(a, KT - HV, -1), (-a, KT - HV, -1), (-a, KT - HV, top), (a, KT - HV, top)])      # the inside of the south-west wall
    h = TIP - SILL - NOTCH / 2                                                           # a merlon without its fork, as high as it is in the mean
    side = MT - .02
    for a0, along, inward, length, count, backs in ((kp(-HU, -HV, SILL), kp(1, 0), kp(0, 1), 2 * HU, 6, True), (kp(HU, -HV + side, SILL), kp(0, 1), kp(-1, 0), 2 * HV - side, 5, True),
                                                    (kp(-HU, -HV + side, SILL), kp(0, 1), kp(1, 0), 2 * HV - side, 5, False)):
        for i in range(count):
            c = a0 + along * (i * (MW + (length - count * MW) / (count - 1)) + MW / 2) + UP * (h / 2)
            l.pane(c, -inward, MW, h, STONE, 0)
            if backs: l.pane(c + inward * MT, inward, MW, h, STONE, 0)
    # (an arched opening as a pane of its own area; the small square one is hardly over FINE)
    for u, z, w, t in ((-3.1, 18.2, .85, 1.2), (2.0, 18.2, .85, 1.2), (-2.6, 13.0, .8, 1.1), (1.5, 13.0, 1.0, 1.3)): l.pane(kp(u, -HV, z), kp(0, -1), w, t - w / 4)
    for u in (-5.3, -1.2, 3.0): l.pane(kp(u, -HV, 7.9), kp(0, -1), 2.0, 3.0, PALE, .03); l.pane(kp(u, -HV, 7.9), kp(0, -1), 1.4, 2.2)
    for z in (18.2, 13.0): l.pane(kp(HU, 0, z), kp(1, 0), .8, 1.1 - .2)

# ------------------------------------------------------------------ the summit tower
# Lidar: 6.5 m (east-west) by 7.0 m, square to the compass, middle E 451.0 N 186.2; wall tops 298-299 m, 299-300 at the
# south-west corner; the south wall is down to 293-294 m between 3.9 and 5.7 m from its west end and the east wall to
# 293-295 m in its southern 1.2 m. Inside, a level surface at 292.6 m. The ground 282.1-284.6 m.
TOWER = (451.0, 186.2, 284.2)
TX, TY = 3.25, 3.5
TT = .9                        # ASSUMED wall thickness: the band of high cells is about 1 m wide
TF = 8.4                       # the level inside, 292.6 m
def tower_deep(): return min(down_along([(TOWER[0] + x, TOWER[1] + y) for x, y in ((-TX, -TY), (TX, -TY), (TX, TY), (-TX, TY))], [TOWER[2] - 4.2] * 4, 0.0, True)) - TOWER[2]
def summit_tower():
    p = Part(); f = TF; deep = tower_deep()
    p.prism([(-TX, -TY, deep), (TX, -TY, deep), (TX, TY, deep), (-TX, TY, deep)], UP, 0, f - deep, STONE, WORN)
    solid(p, [(-TX, -TY), (TX, -TY), (TX, TY), (-TX, TY)], deep, f)                      # full up to the level inside, as it is drawn
    cx, cy = TX - TT / 2, TY - TT / 2; b = f - .1; hi, sw, low, mid = 14.1, 15.4, 9.3, 12.8
    line = [(-cx, -cy, sw, b), (-2.2, -cy, (sw, 13.8), b), (.65, -cy, (13.8, low), b), (cx, -cy, 9.8, b), (cx, -2.3, (9.8, mid), b),
            (cx, -1.5, (mid, hi), b), (cx, cy, hi, b), (-cx, cy, hi, b), (-cx, -2.2, (hi, sw), b), (-cx, -cy + .02, sw, b)]
    wall(p, steps(line), TT, closed=True); solid_wall(p, line, TT, closed=True)
    opening(p, (-TX + 2.2, -TY, 4.5), (0, -1, 0), .35, 1.1)                               # the one slit the photograph shows, on the south face
    return p

def far_summit_tower(l):
    d = tower_deep(); hi, sw, low = 14.0, 15.4, 9.5                                      # the walls' tops: as they stand, at the south-west corner, where they are broken
    def side(a, b, *top): l.face([(*a, d), (*b, d)] + [(*q, z) for q, z in top], STONE)  # from outside, a to b with the tower on the left
    def back(a, b, z0, z1): l.face([(*a, z0), (*b, z0), (*b, z1), (*a, z1)], STONE)      # and from inside, over the level there
    SW, SE, NE, NW = (-TX, -TY), (TX, -TY), (TX, TY), (-TX, TY); gap_s, gap_e, pillar_s, pillar_w = (.65, -TY), (TX, -2.1), (-2.2, -TY), (-TX, -2.2)
    side(SW, SE, (SE, low), (gap_s, low), (gap_s, hi), (pillar_s, hi), (pillar_s, sw), (SW, sw))
    side(SE, NE, (NE, hi), (gap_e, hi), (gap_e, low), (SE, low))
    side(NE, NW, (NW, hi), (NE, hi))
    side(NW, SW, (SW, sw), (pillar_w, sw), (pillar_w, hi), (NW, hi))
    back(gap_s, SW, TF, hi); back(NE, gap_e, TF, hi); back(NW, NE, TF, hi); back(SW, NW, TF, hi); back(pillar_s, SW, hi, sw); back(SW, pillar_w, hi, sw)

# ------------------------------------------------------------------ the ring wall round the summit
# Lidar: traced at twenty points, clockwise from the north-west; its top 285.6-287.7 m, the ground 277-283 m outside
# and 282-284.7 m inside. (E, N, top, ground outside.)
RING = (447.5, 189.0, 283.8)  # DTM cell at the foot, 283.78 m rounded to 0.1 m
RING_PTS = [(440.75, 199.75, 286.5, 279.4), (442.25, 201.25, 286.6, 281.2), (444.75, 203.75, 286.9, 281.2), (447.25, 203.25, 286.8, 282.5),
            (451.25, 199.75, 286.3, 282.7), (452.75, 196.25, 285.7, 283.3), (455.25, 192.75, 287.5, 283.3), (456.75, 185.75, 285.7, 282.1),
            (456.25, 183.25, 285.6, 281.5), (455.25, 177.25, 286.2, 281.1), (454.75, 175.25, 287.7, 279.4), (450.25, 174.75, 286.5, 279.2),
            (447.25, 175.75, 286.4, 278.9), (444.25, 176.75, 286.1, 277.5), (441.75, 178.75, 286.2, 277.3), (440.75, 182.25, 286.0, 277.1),
            (439.75, 186.25, 286.0, 277.6), (439.75, 188.25, 285.9, 278.6), (439.75, 192.75, 286.1, 279.3), (439.75, 196.25, 286.2, 279.8)]
RT = .8                        # ASSUMED thickness: one or two cells of 0.5 m
RING_LINE = ([(e, n) for e, n, _, _ in RING_PTS], [top for _, _, top, _ in RING_PTS], [g - 2.0 for _, _, _, g in RING_PTS], RT, True)
def ring_wall():
    p = Part(); e0, n0, z0 = RING
    stands(p, RING, *RING_LINE)
    # The doorway the photograph shows near the wall's south-east corner, 2.7 m under its top: on the south stretch.
    a, b = V(RING_PTS[10][:2]), V(RING_PTS[11][:2]); d = (b - a).normalized(); n = V((-d.y, d.x)); c = a + d * 1.8 + n * (RT / 2)
    opening(p, (c.x - e0, c.y - n0, 283.8 - z0), (n.x, n.y, 0), .7, 1.6)
    return p

def far_ring_wall(l):
    far_wall(l, RING, *RING_LINE)
    a, b = V(RING_PTS[10][:2]), V(RING_PTS[11][:2]); d = (b - a).normalized(); c = a + d * 1.8
    l.pane((c.x - RING[0], c.y - RING[1], 283.8 - RING[2]), (-d.y, d.x, 0), .7, 1.6, proud=RT / 2 + .06)

# ------------------------------------------------------------------ the wall from the keep's terraces up to the ring
# Lidar: a straight wall of 76 m from E 393.9 N 126.25 to E 438.9 N 188.05, read every 4 m: (metres along it, top, ground
# under it). Trees cover it from 50 to 70 m along: there its top is ASSUMED 3 m over the ground.
LONG = (393.9, 126.25, 242.4)
LONG_D = (.5886, .8084)
LONG_PTS = [(0, 243.6, 242.4), (4, 248.1, 244.1), (12, 253.4, 248.4), (20, 257.4, 252.9), (28, 261.4, 256.2), (36, 266.7, 261.0),
            (40, 265.4, 261.5), (48, 266.0, 264.7), (52, 269.8, 266.8), (60, 274.8, 271.8), (68, 278.2, 275.2), (72, 280.5, 276.4), (76.4, 281.8, 279.4)]
LONG_LINE = ([(LONG[0] + s * LONG_D[0], LONG[1] + s * LONG_D[1]) for s, _, _ in LONG_PTS], [top for _, top, _ in LONG_PTS],
             [g - 2.5 for _, _, g in LONG_PTS], .8)      # thickness ASSUMED, as the ring's
def long_wall():
    p = Part(); stands(p, LONG, *LONG_LINE)
    return p

def far_long_wall(l): far_wall(l, LONG, *LONG_LINE, lid=True, skirts=(True, False))                            # (it climbs: from below one looks along its top)

# ------------------------------------------------------------------ what stands of the palace, east of the keep
# The roughest part. Lidar:
#   - a level of 247.0 m on a four-cornered plan, W 430.6 79.1, S 435.5 74.4, E 440.2 79.1, N 434.4 84.6: flush with the
#     ground uphill, 7 to 8 m over it at its south corner (a roofed room, taken from how level it is: not known);
#   - a wall of 250-252 m along its north-east side, and one of 250-252 m going on east of it to E 447.5, on the cliff's
#     edge, 3 to 5 m over the ground behind it;
#   - a ruin's corner between keep and palace: a wall of 7.3 m from E 419.2 N 65.5 to E 423.3 N 71.5, its top at 247.0 m at
#     the corner, 245.5 m a metre on, then 247.5 m and falling at its end, over ground of 229-238 m; and a short one of 3.0 m
#     that climbs to the corner from E 416.7 N 67.2, from 239 to 247 m.
# Openings by eye from the photograph taken from the south at 500 m: two, one over the other, in the ruin's tall wall; two
# windows and a door on the room's two faces towards the town; one arched on the cliff's edge. Their number and rough places
# only.
PALACE = (435.2, 79.3, 242.5)  # DTM cell at the foot, 242.48 m rounded to 0.1 m (not the room's level top)
ROOM = [(430.6, 79.1), (435.5, 74.4), (440.2, 79.1), (434.4, 84.6)]                      # W, S, E, N
NORTH_EAST = [(433.0, 84.2), (434.7, 83.0), (436.5, 81.8), (438.2, 80.6)]                # the wall on the room's north-east side
EDGE = [(440.0, 81.5), (443.5, 81.5), (445.0, 80.2), (447.5, 80.0)]                      # the wall east of it, on the cliff's edge
CORNER = [(416.7, 67.2), (417.95, 66.35), (419.2, 65.5),                                 # the ruin: its short wall up to the corner
          (419.76, 66.33), (420.22, 66.99), (422.53, 70.37), (423.3, 71.5)]              # and the tall one from there
# The walls: through (E, N), their tops, base (the ruin's 2 m under the lowest ground beside it), thickness.
PALACE_WALLS = ((NORTH_EAST, [250.0, (250.0, 251.5), (251.5, 250.5), 250.5], 246.5, .8), (EDGE, [250.0, (250.0, 251.0), (251.0, 252.0), 252.0], 243.0, .8),
                (CORNER, [239.0, 244.0, 247.0, (247.0, 246.0), (246.0, 247.5), 247.5, 246.5], 227.0, 1.0))
ROOM_BASE, ROOM_TOP = 236.0, 247.0  # metres above sea level: base about 2 m below ground at the south corner
# Openings: face (a, b, metres along it, metres out of its line), height, width, tall, arched.
CORNER_FACE = (CORNER[2], CORNER[6], 1.4, .5)
PALACE_OPENINGS = ((ROOM[0], ROOM[1], 3.6, 0, 244.4, .8, 1.3, True),                     # the room's south-west face: a window
                   (ROOM[1], ROOM[2], 2.0, 0, 242.6, 1.0, 1.8, False), (ROOM[1], ROOM[2], 4.7, 0, 244.6, .8, 1.2, True),     # its south-east face: a door and a window
                   ((445.0, 80.1), (447.5, 80.1), 1.25, .4, 248.6, .8, 1.2, True),       # on the cliff's edge
                   (*CORNER_FACE, 241.9, .75, 1.5, True), (*CORNER_FACE, 237.9, .6, 1.1, True))      # the ruin's tall wall: two, one over the other
def palace_openings():
    """Each as its middle on the line of its face, the way it looks, how far the face stands out of that line, and its size."""
    for a, b, along, out, z, w, h, arched in PALACE_OPENINGS:
        a, b = V(a), V(b); d = (b - a).normalized(); c = a + d * along
        yield (c.x - PALACE[0], c.y - PALACE[1], z - PALACE[2]), (d.y, -d.x, 0), out, w, h, arched
def room_deep(): return min(down_along(ROOM, [ROOM_BASE] * len(ROOM), 0.0, True))
def palace():
    p = Part(); e0, n0, z0 = PALACE
    L = lambda e, n, z: (e - e0, n - n0, z - z0)
    room, base, top = ROOM, ROOM_BASE, ROOM_TOP
    p.prism([L(e, n, base) for e, n in room], UP, 0, top - base, STONE, WORN)
    solid(p, [L(e, n, 0) for e, n in room], base - z0, top - z0)                         # full, as it is drawn
    under = room_deep()
    if under < base:
        skirt_of(p).prism([L(e, n, under) for e, n in room], UP, 0, base - under, "rock")
    for c, n, out, w, h, arched in list(palace_openings())[:3]: opening(p, V(c) + V(n) * out, n, w, h, arched)
    for pts, tops, foot, t in PALACE_WALLS: stands(p, PALACE, pts, tops, foot, t)
    for c, n, out, w, h, arched in list(palace_openings())[3:]: opening(p, V(c) + V(n) * out, n, w, h, arched)
    return p

def far_palace(l):
    z = lambda h: h - PALACE[2]; at = [(e - PALACE[0], n - PALACE[1]) for e, n in ROOM]; deep = room_deep()
    for (ax, ay), (bx, by) in zip(at, at[1:] + at[:1]):
        l.face([(ax, ay, z(ROOM_BASE)), (bx, by, z(ROOM_BASE)), (bx, by, z(ROOM_TOP)), (ax, ay, z(ROOM_TOP))], STONE)
        if (ax, ay) == at[1] and ROOM_BASE - deep > SHALLOW: l.face([(ax, ay, z(deep)), (bx, by, z(deep)), (bx, by, z(ROOM_BASE)), (ax, ay, z(ROOM_BASE))], "rock")
    l.face([(x, y, z(ROOM_TOP)) for x, y in at], WORN)
    for pts, tops, foot, t in PALACE_WALLS: far_wall(l, PALACE, pts, tops, foot, t, skirts=() if pts is NORTH_EAST else (False,))     # (that one stands behind the room)
    for c, n, out, w, h, arched in palace_openings(): l.pane(c, n, w, h - w / 4 if arched else h, proud=out + .06)

# ------------------------------------------------------------------ building, counting, writing
# name, foot (E/N of the origin and DTM height rounded to 0.1 m), builder, builder of its lighter version
PARTS = (("keep", KEEP, keep, far_keep), ("summit_tower", TOWER, summit_tower, far_summit_tower), ("ring_wall", RING, ring_wall, far_ring_wall),
         ("long_wall", LONG, long_wall, far_long_wall), ("palace", PALACE, palace, far_palace))


def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    root = bpy.data.objects.new(ROOT, None); sc.collection.objects.link(root)
    total = solids = light = 0
    for name, foot, make, make_light in PARTS:
        part = make(); o = to_obj(name, part); me = finish(o, getattr(part, "skirt", None)); old = o.data; o.data = me; bpy.data.meshes.remove(old); me.name = name
        # Put the pieces together for inspection only. A placement must use the mesh in its own frame.
        o.parent = root; o.location = (foot[0] - KEEP[0], foot[1] - KEEP[1], foot[2] - KEEP[2])
        hit = getattr(part, "solids", [])
        if not hit: raise SystemExit("%s has no solid shape: a car would drive through it" % name)
        for i, (outline, low, high) in enumerate(hit, 1):
            shape = Part().prism([(q.x, q.y, low) for q in outline], UP, 0, high - low, "solid")
            s = to_obj("solid_" + name + ("_%d" % i if len(hit) > 1 else ""), shape, tri=True)
            s.parent = root; s.location = o.location; s.display_type = "WIRE"; s.hide_render = True
        l = Light(); make_light(l); far = lighter("lighter_" + name, l)
        far.parent = root; far.location = o.location; far.hide_render = True; o["m7_lighter"] = far.name
        c = checks(o); total += c["tris"]; light += tris_of(far)
        zs = [v.co.z for v in me.vertices]; xs = [v.co.x for v in me.vertices]; ys = [v.co.y for v in me.vertices]
        solids += len(hit)
        print("OUT %-13s %4d triangles, open edges %d, long thin %d; foot E %.2f N %.2f at %.1f m; from %.1f to %.1f m over it, %.1f x %.1f m; %d solid shapes; from far %d triangles"
              % (name, c["tris"], c["open_edges"], c["long_thin"], E0 + foot[0], N0 + foot[1], foot[2], min(zs), max(zs), max(xs) - min(xs), max(ys) - min(ys), len(hit), tris_of(far)))
    print("OUT all parts: %d triangles, from far %d, and %d solid shapes, which are not drawn" % (total, light, solids))
    print("OUT materials:", sorted(m.name for m in bpy.data.materials if m.users))
    os.makedirs(OUT, exist_ok=True)
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(OUT, ROOT + ".blend"))
    bpy.ops.export_scene.gltf(filepath=os.path.join(OUT, ROOT + ".glb"), export_format="GLB", export_extras=True)
main()
