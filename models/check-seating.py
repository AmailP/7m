#!/usr/bin/env python3
"""Seats the figure in the cars' files by the game's rule (crates/m7-app/src/figure.rs) and measures it against
their meshes: what the game's own test (`every_car_seats_its_driver`) does not see, as the arms against trunk and
legs, the head against the roof and the legs in their full thickness. The seat, feet and hands in the cars' people
scripts were found with it.
  python3 models/check-seating.py [CAR ...]    every driven car without a name; ends with 1 if a check fails
Reads assets/models only (or the folder M7_MODELS_DIR names) and writes nothing. Needs numpy: where this Python has
none it starts itself again with the one inside Blender, at its usual place on macOS or the one BLENDER_PYTHON names.
Gaps are by separating axes (every box of the figure against every triangle): below nought it cuts, by that depth;
above nought the true gap is that or more. The bounds in `passes` are assumptions. Metres; game axes inside (ahead,
up, right), Blender's in what is printed."""
import os, sys
try:
    import numpy as np
except ImportError:
    p = os.environ.get("BLENDER_PYTHON", "/Applications/Blender.app/Contents/Resources/5.3/python/bin/python3.13")
    if os.path.exists(p) and os.path.realpath(sys.executable) != os.path.realpath(p): os.execv(p, [p] + sys.argv)
    sys.exit("numpy is needed: run this with a Python that has it, or name Blender's in BLENDER_PYTHON")
import json, math, struct
ROOT = os.environ.get("M7_MODELS_DIR") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "models")
CAR_FOLDERS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "cars")
def driven(key):
    file = os.path.join(CAR_FOLDERS, key, "car.ron")
    return os.path.isfile(file) and "\n    physics: (" in open(file, encoding="utf-8").read()
CARS = sorted(k for k in os.listdir(CAR_FOLDERS) if driven(k))
g = lambda p: np.stack([np.asarray(p)[..., 2], np.asarray(p)[..., 1], -np.asarray(p)[..., 0]], -1)   # glTF to game
bl = lambda p: (-p[2], -p[0], p[1])                                                                 # game to Blender
nz = lambda v: v / np.linalg.norm(v)

def load(path):
    b = open(path, "rb").read(); n = struct.unpack("<I", b[12:16])[0]; j = json.loads(b[20:20 + n]); bin_ = b[28 + n:]
    N = j["nodes"]; par = {c: i for i, x in enumerate(N) for c in x.get("children", [])}
    def loc(x):
        X, Y, Z, W = x.get("rotation", [0, 0, 0, 1]); M = np.eye(4)
        M[:3, :3] = np.array([[1-2*(Y*Y+Z*Z), 2*(X*Y-Z*W), 2*(X*Z+Y*W)], [2*(X*Y+Z*W), 1-2*(X*X+Z*Z), 2*(Y*Z-X*W)], [2*(X*Z-Y*W), 2*(Y*Z+X*W), 1-2*(X*X+Y*Y)]]) * np.array(x.get("scale", [1, 1, 1]))
        M[:3, 3] = x.get("translation", [0, 0, 0]); return M
    def world(i): return world(par[i]) @ loc(N[i]) if i in par else loc(N[i])
    def acc(i):
        a = j["accessors"][i]; v = j["bufferViews"][a["bufferView"]]; o = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        t = {5126: "<f4", 5125: "<u4", 5123: "<u2", 5121: "u1"}[a["componentType"]]; c = {"SCALAR": 1, "VEC3": 3}[a["type"]]
        st = v.get("byteStride") or np.dtype(t).itemsize * c
        return np.stack([np.frombuffer(bin_, t, c, o + k * st) for k in range(a["count"])])
    out = {}
    for i, x in enumerate(N):
        T = []
        for p in j["meshes"][x["mesh"]]["primitives"] if "mesh" in x else []:
            P = acc(p["attributes"]["POSITION"]).astype(float); T.append(P[acc(p["indices"]).ravel() if "indices" in p else np.arange(len(P))].reshape(-1, 3, 3))
        M = world(i); T = np.concatenate(T) if T else np.zeros((0, 3, 3))
        out[x["name"]] = dict(M=M, tri=T, T=g(T @ M[:3, :3].T + M[:3, 3]), at=g(M[:3, 3]), ex=x.get("extras") or {})
    return out

def comps(T):
    """A mesh's pieces: triangles that share corners."""
    _, ix = np.unique(np.round(T.reshape(-1, 3), 4), axis=0, return_inverse=True); ix = ix.reshape(-1, 3); p = list(range(ix.max() + 1))
    def f(a):
        while p[a] != a: p[a] = p[p[a]]; a = p[a]
        return a
    for a, b, c in ix: p[f(a)] = f(b); p[f(b)] = f(c)
    r = np.array([f(a) for a in ix[:, 0]]); return [T[r == k] for k in np.unique(r)]

class Box:
    """A convex piece: its corners, the directions of its faces and edges."""
    def __init__(s, T):
        s.P = np.unique(np.round(T.reshape(-1, 3), 5), axis=0)
        n = np.cross(T[:, 1] - T[:, 0], T[:, 2] - T[:, 0]); s.N = s.uniq(n)
        e = np.concatenate([T[:, 1] - T[:, 0], T[:, 2] - T[:, 1], T[:, 0] - T[:, 2]])
        if len(T) == 12:                       # (a box: without its faces' diagonals)
            l = np.linalg.norm(e, axis=1); r = np.array([l[[i, i + 12, i + 24]].argmax() * 12 + i for i in range(12)]); e = np.delete(e, r, 0)
        s.E = s.uniq(e)
    @staticmethod
    def uniq(v):
        v = v[np.linalg.norm(v, axis=1) > 1e-9]; v = v / np.linalg.norm(v, axis=1)[:, None]; k = []
        for x in v:
            if all(abs(x @ y) < .9999 for y in k): k.append(x)
        return np.array(k)
    def moved(s, R, piv, to):
        b = object.__new__(Box); b.P = (s.P - piv) @ R.T + to; b.N = s.N @ R.T; b.E = s.E @ R.T; return b

def gap(b, T, near=.12):
    """The least separation of a box from triangles (`near`: beyond this it is not told)."""
    lo, hi = b.P.min(0) - near, b.P.max(0) + near
    T = T[(T.min(1) <= hi).all(1) & (T.max(1) >= lo).all(1)]
    if not len(T): return near, None
    n = np.cross(T[:, 1] - T[:, 0], T[:, 2] - T[:, 0]); e = np.stack([T[:, 1] - T[:, 0], T[:, 2] - T[:, 1], T[:, 0] - T[:, 2]], 1)
    X = np.cross(e[:, :, None], b.E[None, None]).reshape(len(T), -1, 3)
    A = np.concatenate([np.broadcast_to(b.N, (len(T),) + b.N.shape), n[:, None], X], 1); l = np.linalg.norm(A, axis=2)
    ok = l > 1e-7; A = A / np.where(ok, l, 1)[..., None]
    p = A @ b.P.T; q = np.einsum("nmi,nki->nmk", A, T)
    s = np.where(ok, np.maximum(p.min(2) - q.max(2), q.min(2) - p.max(2)), -9).max(1); i = int(s.argmin())
    return min(near, float(s[i])), T[i].mean(0)

def ray(U, o, d, up=None):
    """The first face met from `o` along `d` that faces it, and which."""
    n = np.cross(U[:, 1] - U[:, 0], U[:, 2] - U[:, 0]); q = n @ d; ok = q < -1e-10
    t = np.where(ok, np.einsum("ij,ij->i", n, U[:, 0] - o) / np.where(ok, q, 1), -1); x = o + t[:, None] * d; ok &= t > 0
    for i in range(3): ok &= np.einsum("ij,ij->i", np.cross(U[:, (i + 1) % 3] - U[:, i], x - U[:, i]), n) >= -1e-9
    if not ok.any(): return None, None
    t = np.where(ok, t, 9e9); return float(t.min()), int(t.argmin())

def model_of(name):
    # A folder that is tried (M7_MODELS_DIR) has cars/<key>.glb, the game a folder for each car.
    tried = f"{ROOT}/cars/{name}.glb"; return tried if os.path.exists(tried) else os.path.join(ROOT, "..", "cars", name, name + ".glb")
F = load(ROOT + "/people/figure.glb"); HIP = F["torso"]["at"]; EX = F["figure"]["ex"]
OUTFITS = json.loads(EX["m7_outfits"]) if isinstance(EX["m7_outfits"], str) else EX["m7_outfits"]
FIXED = float(EX["m7_hands_fixed_deg"])
LIMBS = [("thigh", "shin", "sole", "foot", 1., EX["m7_knee_out_deg"]), ("upper_arm", "forearm", "grip", "hand", -1., EX["m7_elbow_out_deg"])]
BOX = {n: [Box(k) for k in comps(x["T"])] for n, x in F.items() if len(x["tri"])}

def turned(l):
    up = -nz(l); r = nz(np.array([0, 0, 1.]) - up * up[2]); return np.stack([np.cross(up, r), up, r], 1)
def middle(f, t, a, b, way, left, deg):
    way = np.array([0, way, 0]); d = np.linalg.norm(t - f); al = (t - f) / d
    if d >= a + b - 1e-4: return f + al * a
    ft = np.clip((a*a - b*b + d*d) / (2*d), -a, a); h = math.sqrt(max(0, a*a - ft*ft)); fi = nz(way - al * way.dot(al)); ac = np.cross(al, fi)
    o = ac if (ac[2] < 0) == left else -ac; r = math.radians(deg); return f + al*ft + h*(fi*math.cos(r) + o*math.sin(r))
def about(ax, deg):
    a = math.radians(deg); K = np.array([[0, -ax[2], ax[1]], [ax[2], 0, -ax[0]], [-ax[1], ax[0], 0]]); return np.eye(3) + math.sin(a)*K + (1 - math.cos(a))*K@K

class Car:
    def __init__(s, name):
        s.name = name; C = s.C = load(model_of(name)); s.outfit = OUTFITS[C["seat_driver"]["ex"]["m7_outfit"]]
        s.wheel = C["steering_wheel"]; s.wc = s.wheel["at"]; ax = nz(g(s.wheel["M"][:3, 2])); s.ax = -ax if ax[0] > 0 else ax
        s.hand = {q: C["hand_" + q]["at"] for q in "lr"}
        up = g(C["seat_driver"]["M"][:3, 1]); s.today = dict(hip=C["seat_driver"]["at"], lean=math.degrees(math.atan2(-up[0], up[1])), l=C["foot_l"]["at"], r=C["foot_r"]["at"])
        s.pieces = [(n, k) for n, x in C.items() if len(x["tri"]) and n.startswith(("body", "cabin", "glass", "gear_lever", "roof_fabric")) for k in comps(x["T"])]
        hip = s.today["hip"]; big = lambda k: np.linalg.norm(np.ptp(k.reshape(-1, 3), axis=0)) > .3
        # The driver's seat: what is under the hip and behind the back, and what lies wholly within 3 cm of those.
        own = []
        for o, d in ((hip + [0, .02, 0], (0, -1., 0)), (hip + [0, .2, 0], (-1., 0, 0))):
            at = [(t, i) for i, (n, k) in enumerate(s.pieces) if not n.startswith("glass") for t in [ray(k, o, np.array(d))[0]] if t is not None]
            if at: own.append(min(at)[1])
        lo = np.min([s.pieces[i][1].min((0, 1)) for i in own], 0) - .03; hi = np.max([s.pieces[i][1].max((0, 1)) for i in own], 0) + .03
        s.seat = np.concatenate([k for i, (n, k) in enumerate(s.pieces) if i in own or ((k.min((0, 1)) > lo).all() and (k.max((0, 1)) < hi).all())])
        s.rest = [(n, k) for i, (n, k) in enumerate(s.pieces) if not (i in own or ((k.min((0, 1)) > lo).all() and (k.max((0, 1)) < hi).all()))]
        s.car = np.concatenate([k for _, k in s.rest]); s.all = np.concatenate([s.car, s.seat])
        s.back = [ray(s.seat, np.array([hip[0] + .15, hip[1] + h, hip[2]]), np.array([-1., 0, 0]))[0] for h in (.1, .35)]
        s.slope = math.degrees(math.atan2(s.back[1] - s.back[0], .25)) if None not in s.back else float("nan")
    def pose(s, v, ang=0.):
        R = about((0, 0, 1.), v["lean"]); at = {"torso": (R, v["hip"]), "head": (np.eye(3), v["hip"] + R @ (F["head"]["at"] - HIP))}; reach = {}
        W = about(s.ax, -ang)
        for a, b, e, mk, way, deg in LIMBS:
            for q in "lr":
                J = [F[f"{n}_{q}"]["at"] - HIP for n in (a, b, e)]; la, lb = np.linalg.norm(J[1] - J[0]), np.linalg.norm(J[2] - J[1])
                f = v["hip"] + R @ J[0]; t = v[q] if mk == "foot" else s.wc + W @ (s.hand[q] - s.wc)
                m = middle(f, t, la, lb, way, q == "l", deg); reach[mk + q] = la + lb - np.linalg.norm(t - f)
                at[f"{a}_{q}"] = (turned(m - f) @ turned(J[1] - J[0]).T, f); at[f"{b}_{q}"] = (turned(t - m) @ turned(J[2] - J[1]).T, m)
        out = {}
        for n, bs in BOX.items():
            fo = F[n]["ex"].get("m7_follows")
            if (fo and n not in s.outfit["nodes"]) or n in s.outfit["hide"]: continue
            k = fo or n; out[n] = [b.moved(*((at[k][0], F[k]["at"], at[k][1]))) for b in bs]
        return out, at, reach
    def measure(s, v):
        """{check: (value, least allowed, where)}"""
        G, at, reach = s.pose(v); r = {}; W = s.wheel["T"]
        def least(names, T, pick=lambda n, i: True):
            c = [gap(b, T) + (n,) for n in names for i, b in enumerate(G[n]) if pick(n, i)]; return min(c, key=lambda x: x[0])
        def put(k, x, need=0.): r[k] = (x[0], need, "%s at %s" % (x[2], np.round(bl(x[1]), 2)) if x[1] is not None else "")
        legs = ["thigh_l", "thigh_r", "shin_l", "shin_r"]; trunk = [n for n in ("torso", "jacket", "tie") if n in G]
        put("legs-wheel", least(legs, W)); put("legs-car", least(legs[:2] + legs[2:], s.car)); put("shins-seat", least(legs[2:], s.seat))
        put("leg-leg", least(["thigh_l", "shin_l"], np.concatenate([hull(b) for n in ("thigh_r", "shin_r") for b in G[n]])))
        put("trunk-wheel", least(trunk, W)); put("trunk-car", least(trunk, s.car))
        heads = [n for n in G if n in ("head",) or F[n]["ex"].get("m7_follows") == "head"]; put("head-car", least(heads, s.car, lambda n, i: n != "glasses"))
        for q in "lr":                                   # soles over the floor: the lowest corner of the shoe, a face under it
            P = min((p for b in G["shin_" + q] for p in b.P), key=lambda p: p[1]); t, _ = ray(s.all, P + [0, .15, 0], np.array([0, -1., 0]))
            h = None if t is None else t - .15; r["sole_%s-floor" % q] = (9. if h is None else h, None, "heel at %s" % np.round(bl(P), 3))
        t, i = ray(s.all, v["hip"] + [0, .0, 0], np.array([0, -1., 0])); r["hip-cushion"] = (t if t else 9., None, "")
        r["hip-wheel sideways"] = (abs(v["hip"][2] - s.wc[2]), None, "")
        sink = min(gap(b, s.seat)[0] for n in trunk + legs[:2] for b in G[n]); r["sinks into the seat"] = (max(0, -sink), None, "")
        t, _ = ray(s.seat, v["hip"] + [.15, .1, 0], np.array([-1., 0, 0])); r["hip to seat back"] = (t - .15 if t else 9., None, "10 cm up; the trunk is 11 deep behind the hip")
        arms = ["upper_arm_l", "upper_arm_r", "forearm_l", "forearm_r"]; A = {}
        def keep(k, x, a):
            if k not in A or x[0] < A[k][0]: A[k] = (x[0], 0., ("%s " % x[2] if len(x) > 2 else "") + ("at %s " % np.round(bl(x[1]), 2) if x[1] is not None else "") + "wheel %+d" % a)
        for a in np.linspace(-FIXED, FIXED, 15):         # (as far as the hands go with the wheel)
            G, at, rc = s.pose(v, a); WT = (W - s.wc) @ about(s.ax, -a).T + s.wc
            keep("arm reach", (min(rc["handl"], rc["handr"]), None), a)
            if a == 0: r["arm reach straight"] = (min(rc["handl"], rc["handr"]), 0., "")
            keep("arms-car", least(arms, s.all), a)
            for n in arms:                               # (not the glove, nor the last 4 cm of the sleeve: the hand is closed on the rim)
                for i, b in enumerate(G[n]):
                    if i != s.glove.get(n): keep("arms-wheel", gap(clipped(b, at[n], hi=-.27) if n.startswith("fore") else b, WT) + (n,), a)
            body = np.concatenate([hull(b) for n in trunk for b in G[n]]); leg = np.concatenate([hull(b) for n in legs for b in G[n]])
            for n in arms:
                for b in G[n]:
                    if n.startswith("upper"):            # (its lower half: the shoulder is in the trunk)
                        b = clipped(b, at[n], lo=-.17)
                    keep("arms-trunk", gap(b, body) + (n,), a); keep("arms-legs", gap(b, leg) + (n,), a)
        r.update(A); return r
def clipped(b, at, lo=None, hi=None):
    """A piece of an arm from `lo` below its joint on, or down to `hi` (along the piece, which points down in its frame)."""
    R, o = at; L = (b.P - o) @ R; c = object.__new__(Box)
    if lo is not None: L[:, 1] = np.minimum(L[:, 1], lo)
    if hi is not None: L[:, 1] = np.maximum(L[:, 1], hi)
    c.P = L @ R.T + o; c.N, c.E = b.N, b.E; return c
def hull(b):
    """A box's own triangles again, from its corners (all twelve edges' faces)."""
    out = []
    for n in b.N:
        for sgn in (1, -1):
            h = b.P @ n * sgn; k = b.P[h > h.max() - 2e-3]
            if len(k) < 3: continue
            c = k.mean(0); u = nz(k[0] - c); w = np.cross(n, u); k = k[np.argsort([math.atan2((x - c) @ w, (x - c) @ u) for x in k])]
            out += [[k[0], k[i], k[i + 1]] for i in range(1, len(k) - 1)]
    return np.array(out)
Car.glove = {n: int(np.argmin([b.P[:, 1].min() for b in BOX[n]])) for n in ("forearm_l", "forearm_r")}

INFO = ("sinks into the seat", "hip to seat back")     # said, not judged: a soft seat gives
def passes(k, x, need):
    if k.endswith("-floor"): return -.002 <= x <= .02
    if k == "hip-cushion": return .03 <= x <= .12
    if k == "hip-wheel sideways": return x <= .02
    if k in INFO: return True
    if k == "head-car": return x >= -.01
    return x >= -.0005
def main():
    names = sys.argv[1:] or CARS; bad = 0
    for n in names:
        if n not in CARS: sys.exit("no driven car %r (the cars: %s)" % (n, " ".join(CARS)))
    for n in names:
        car = Car(n); v = car.today; f = lambda p: "(%.3f, %.3f, %.3f)" % bl(p)
        print("== %s: hip %s lean %.1f feet %s %s; the seat's back slopes %.1f degrees" % (n, f(v["hip"]), v["lean"], f(v["l"]), f(v["r"]), car.slope))
        print("  hands %s %s" % tuple(f(car.hand[q]) for q in "lr"))
        for k, (x, need, where) in car.measure(v).items():
            ok = passes(k, x, need); bad += not ok
            nit = " (nit: under 1 cm)" if k == "head-car" and -.01 <= x < 0 else ""
            print("  %s %-9s %-20s %s%6.1f cm  %s%s" % ("info" if k in INFO else "pass" if ok else "FAIL", n, k, ">" if x >= .12 and not k.startswith(("hip", "arm r")) else " ", 100 * x, where, nit))
    print("%d checks failed" % bad); sys.exit(bad > 0)
if __name__ == "__main__": main()
