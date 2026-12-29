# The last step of a car's build: it stops the build when the finished car has a gap an eye outside can find.
# In a build script, after the nodes are made and before anything is saved:
#   exec(open(.../shared/check.py).read()); check_car(known)
# On a finished file:  blender -b CAR.blend --python models/shared/check.py -- check
# 1. Panes: a pane is flat within .1 mm, and at eight points of each of its edges it either meets the body (corners within
#    .1 mm, the edge between them within .5 mm, and then all round) or runs on behind the frame (then the frame covers all of it by 3 mm).
# 2. Backs: from 144 eyes round the car (3 m and 8 m away, .3 to 2.6 m over the ground) no face is looked at from behind,
#    where the game draws nothing. What is then seen instead has to be the same colour within 2 cm to pass.
# `known` lists, face by face, what an accepted car lacks already: (node, colour, middle in mm). Any other face seen from
# behind stops the build. A failed check prints its faces in that form ("OUT KNOWN").
# Not looked at: a face that is missing where a drawn or a known face shows in its place; a known face that has grown about
# the same middle; panes that are closed solids (all of la Piera's); what shows through the glass; the view from the
# seats; the underside from below .3 m. A pane's corner counts as on its frame when it lies on the body's surface there, at
# a corner of it or not. Which side of the glass a frame's faces belong to is judged by clean.py, for the cars that use it.
import bpy, math, collections
from mathutils import Vector as V
from mathutils.bvhtree import BVHTree
PANE = 1e-4                  # [m] how far a pane may stand off its frame or out of its plane
EDGE = .5e-3                 # [m] the same between a pane's corners, chosen from la Codamozza: .37 mm at its front pillar shows nothing in pictures from 45 cm, its hairline of .84 mm did
COVER = 3e-3                 # [m] how far a frame has to reach over a pane that runs on behind it
DEEP = .022                  # [m] and how far behind the frame's face such a pane may stand: il Camoscio's stand up to 20.3 mm behind
STEP = .012                  # [m] between two lines of sight, at the car
SEEN = 3                     # lines of sight from one eye that make a spot
OUTER = ("body", "glass", "wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr", "mirror_l", "mirror_r", "plate_front", "plate_rear", "mudflap_fl", "mudflap_fr", "mudflap_rl", "mudflap_rr", "trim_pinstripe", "trim_fogs", "roof_fabric")

def _soup(names):
    P, T, W = [], [], []
    for n in names:
        o = bpy.data.objects.get(n)
        if not o or o.type != "MESH": continue
        o.data.calc_loop_triangles(); b = len(P); P += [o.matrix_world @ v.co for v in o.data.vertices]
        for t in o.data.loop_triangles: T.append(tuple(i + b for i in t.vertices)); W.append((n, o.data.materials[t.material_index].name))
    return P, T, W

def check_panes():
    """[(what is wrong, where, mm)]"""
    bad = []; P, T, _ = _soup(("glass",)); B = BVHTree.FromPolygons(*_soup(("body", "cabin"))[:2]); S = BVHTree.FromPolygons(*_soup(("body",))[:2])
    ids = {}; I = [ids.setdefault(tuple(round(c, 5) for c in p), len(ids)) for p in P]; C = [V(k) for k in ids]; F = [tuple(I[i] for i in t) for t in T]
    F = [f for f in F if len(set(f)) == 3]; by = collections.defaultdict(list)
    for k, f in enumerate(F):
        for i in range(3): by[frozenset((f[i], f[i - 1]))].append(k)
    left = set(range(len(F)))
    while left:
        st = [left.pop()]; g = list(st)
        while st:
            k = st.pop()
            for i in range(3):
                for h in by[frozenset((F[k][i], F[k][i - 1]))]:
                    if h in left: left.remove(h); st.append(h); g.append(h)
        nr = [(C[F[k][1]] - C[F[k][0]]).cross(C[F[k][2]] - C[F[k][0]]) for k in g]; n = max(nr, key=lambda q: q.length).normalized()
        if all(len(by[frozenset((F[k][i], F[k][i - 1]))]) == 2 for k in g for i in range(3)): continue      # a closed solid, not a sheet
        pts = {i for k in g for i in F[k]}; o = C[F[g[0]][0]]; mid = sum((C[i] for i in pts), V()) / len(pts)
        o = C[F[g[nr.index(max(nr, key=lambda q: q.length))]][0]]; d = max(abs((C[i] - o).dot(n)) for i in pts)
        if d > PANE: bad.append(("a pane is not flat", mid, d * 1000))
        rim = []; at = []
        for k in g:
            for i in range(3):
                a, b = F[k][i], F[k][i - 1]
                if len(by[frozenset((a, b))]) == 1: rim += [C[a] + (C[b] - C[a]) * t for t in (0, .02, .1, .25, .5, .75, .9, .98)]; at += [PANE] + [EDGE] * 7
        gaps = [S.find_nearest(q)[3] for q in rim]; meets = min(gaps) <= PANE            # against the body alone: the room's half of the frame does not close a gap seen from outside
        for q, gap, most in zip(rim, gaps, at):
            if gap <= most or not meets and any(B.ray_cast(q + (mid - q).normalized() * COVER, m, DEEP)[0] is not None for m in (n, -n)): continue
            bad.append(("a pane's edge stands off its frame", q, gap * 1000))
    return bad

def check_backs(known=()):
    """[(node, colour, middle, square cm seen, eye, what is seen instead, the faces)], without the faces in `known`"""
    P, T, W = _soup(OUTER); B = BVHTree.FromPolygons(P, T); lo = [min(p[i] for p in P) for i in range(3)]; hi = [max(p[i] for p in P) for i in range(3)]
    mid = V(((lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2, 0)); L = (hi[1] - lo[1]) / 2 + .1; known = set(known)
    nrm = [(P[t[1]] - P[t[0]]).cross(P[t[2]] - P[t[0]]).normalized() for t in T]; found = []
    face = [(*w, *(round(c * 1000) for c in (P[t[0]] + P[t[1]] + P[t[2]]) / 3)) for w, t in zip(W, T)]      # a face: its node, its colour, its middle [mm]
    for dist in (3.0, 8.0):
        for h in (.3, 1.2, 2.6):
            for a in range(24):
                az = math.radians(15 * a + (7.5 if dist > 5 else 0)); eye = mid + V((math.sin(az) * dist * .85, -math.cos(az) * (dist + .6), h)); aim = mid + V((0, 0, .65)); f = (aim - eye).normalized()
                r = f.cross(V((0, 0, 1))).normalized(); u = r.cross(f); D = (aim - eye).length; hit = collections.defaultdict(list)
                nx = int(L / STEP); nz = int(1.1 / STEP)
                for i in range(-nx, nx + 1):
                    base = f * D + r * (i * STEP)
                    for j in range(-nz, nz + 1):
                        d = (base + u * (j * STEP)).normalized(); q, _, k, s = B.ray_cast(eye, d)
                        if k is None or nrm[k].dot(d) <= 0 or face[k] in known: continue
                        if any(nrm[m].dot(d) < 0 for _, _, m, _ in B.find_nearest_range(q, 1.5e-3)): continue      # two sheets back to back: the other one is drawn
                        p = q; w = W[k]; to = "nothing"
                        for _ in range(12):                                               # on to the first face that is drawn
                            q, _, m, _ = B.ray_cast(q + d * 1e-5, d)
                            if m is None: break
                            if nrm[m].dot(d) < 0: to = W[m][0] + "/" + W[m][1]; break
                        if m is not None and W[m][1] == w[1] and (q - p).length < .02: continue
                        hit[w].append((p, to, face[k], (STEP * s / D) ** 2 * 1e4))
                for w, H in hit.items():                                                  # spots: lines of sight within 5 cm of each other
                    left = list(H)
                    while left:
                        st = [left.pop()]; g = list(st)
                        while st:
                            c = st.pop()[0]; near = [x for x in left if (x[0] - c).length < .05]; left = [x for x in left if (x[0] - c).length >= .05]; st += near; g += near
                        if len(g) >= SEEN: found.append((*w, sum((x[0] for x in g), V()) / len(g), sum(x[3] for x in g), eye, collections.Counter(x[1] for x in g).most_common(1)[0][0], {x[2] for x in g}))
    found.sort(key=lambda t: -t[3]); return found

def check_car(known=(), stop=True):
    r3 = lambda p: tuple(round(c, 3) for c in p); bad = 0
    if known: print("OUT CHECK %d faces known to lack a back, not judged again" % len(known))
    for what, p, mm in check_panes(): bad += 1; print("OUT CHECK %s: %.2f mm at %s" % (what, mm, r3(p)))
    new = set()
    for n, m, c, area, eye, to, faces in check_backs(known):
        if faces <= new: continue                                                         # said already, from an eye that sees more of it
        new |= faces; bad += 1; print("OUT CHECK no back, seen from outside: %s/%s at %s, %.0f square cm from %s; %s shows" % (n, m, r3(c), area, r3(eye), to))
    for f in sorted(new): print("OUT KNOWN", f, flush=True)        # whole lines, so that they can be copied into `known`
    print("OUT CHECK %s" % ("passed" if not bad else "FAILED: %d places" % bad))
    if bad and stop: raise SystemExit("the car's check failed: %d places, listed above" % bad)
    return bad

import sys
if "--" in sys.argv and sys.argv[sys.argv.index("--") + 1:] == ["check"]: check_car(stop=False)
