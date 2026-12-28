#!/usr/bin/env python3
"""Rows of cones for a course, proposed from a notes file of the course map.

A note says where a side street is to be closed; the row comes from the baked roads:

  1. python3 tools/cone-rows.py places NOTES.txt > round.txt
  2. M7_WORLD=... M7_ROUND=round.txt M7_OUT=ground.json cargo test --release -p m7-app \\
         --bin 7m -- --ignored write_the_ground_round_places
  3. python3 tools/cone-rows.py rows NOTES.txt ground.json --out rows.json

Where another street is nearer to a note than the one meant: --street NOTE=WAY. An opening that an island
parts in two: --also NOTE=WAY for its second row (WAY: the street's OpenStreetMap way).

rows.json: a row for each note whose street is certain (its cones by latitude and longitude, all the
map says here kept out of it), and for every other note why it has none. Nothing is written into the
course's own file. Rows are straight, across all of the street's asphalt, clear of the course's.
"""

import argparse
import json
import math
import re
import sys

# At most this far apart [m]: the owner's word for the coast run's rows (25 December 2026).
SPACING = 1.8
# From the edge of the course's asphalt to a cone's middle [m] (a choice: its foot reaches 0.17 m).
SET_BACK = 0.5
# On past the asphalt over pavement and verge, each side [m] (a choice: a kerb is no fence).
PAST_EDGE = 1.0
# A cone's middle off a house or a wall [m]: its foot and 3 cm.
CLEAR = 0.2
# A mouth farther than this from the note is not the one meant [m] (a choice: half the widest crossroads).
REACH = 25.0
# The next mouth has to be this much farther than the nearest, or the note could mean either [m] (a choice).
APART = 3.0
# How far up the side street the row may stand [m] (a choice: past a wide mouth's flare).
UP = 30.0
# A row turns off square to the street by this much at most [degrees] (a choice).
TURN = 60
# A wider opening than this is a yard or a square, not a street's mouth [m] (a choice).
WIDEST = 40.0
# What a row wholly on the run's own road costs, as metres of a longer row or one farther off [m] (a choice).
OWN = 30.0
CELL, SIDE = 0.25, 400


def dist(a, b):
    return math.hypot(a[0] - b[0], a[1] - b[1])


def notes(path):
    """The notes of a file: number, words, kilometre, metres off, latitude and longitude."""
    text = open(path, encoding="utf-8").read()
    form = r"^note (\d+): [^\n]*?camera\); ([^\n]*)\nnote \1 place: ([^\n]*)"
    out = []
    for n, words, place in re.findall(form, text, re.M):
        ll = re.search(r"lat (-?[\d.]+) lon (-?[\d.]+)", place)
        km = re.search(r"km (-?[\d.]+)", place)
        off = re.search(r"\| ([\d.]+) m off", place)
        if not (ll and km and off):
            sys.exit(f"note {n}: no place in it")
        out.append({"note": int(n), "words": words.strip(), "km": float(km[1]), "off": float(off[1]),
                    "latlon": [float(ll[1]), float(ll[2])]})
    return out


def latlon(ground, p):
    """The latitude and longitude of a place in the region's metres (`m7_cells::geo::Tangent`, back)."""
    la, lo = (math.radians(v) for v in ground["zero"])
    a, f = 6378137.0, 1 / 298.257222101
    e2 = f * (2 - f)
    w = 1 - e2 * math.sin(la) ** 2
    e, n = p[0] / (a / math.sqrt(w)), -p[1] / (a * (1 - e2) / (w * math.sqrt(w)))
    d = [math.cos(la) * math.cos(lo) - e * math.sin(lo) - n * math.sin(la) * math.cos(lo),
         math.cos(la) * math.sin(lo) + e * math.cos(lo) - n * math.sin(la) * math.sin(lo),
         math.sin(la) + n * math.cos(la)]
    return [round(math.degrees(math.atan2(d[2], math.hypot(d[0], d[1]))), 8), round(math.degrees(math.atan2(d[1], d[0])), 8)]


class Spot:
    """The ground round a note, and the course on it."""

    def __init__(self, spot, course, ways):
        self.p, self.roads, self.walls = spot["p"], spot["roads"], spot["walls"]
        self.houses, self.rows = spot["houses"], spot["ground"].split("\n")
        near = [i for i, q in enumerate(course) if dist(q, self.p) < 90.0]
        self.course = []
        for i in near:
            if i + 1 < len(course) and dist(course[i], course[i + 1]) > 1e-6:
                self.course.append((course[i], course[i + 1], self.halves(course[i], course[i + 1])))
        # (on a divided road the run may take either carriageway: both are the course's)
        beside = []
        for r in self.roads:
            if not (r["oneway"] and ways & set(r["osm"])):
                continue
            for q, o in zip(r["at"], r["at"][1:]):
                l = dist(q[1:3], o[1:3])
                if not 0.1 < l < 6.0:
                    continue
                f = ((o[1] - q[1]) / l, (o[2] - q[2]) / l)
                for a, b, _ in self.course:
                    m = dist(a, b)
                    if dist(a, q[1:3]) < 12.0 and abs((b[0] - a[0]) * f[0] + (b[1] - a[1]) * f[1]) > 0.97 * m:
                        beside.append((tuple(q[1:3]), tuple(o[1:3]), (q[5], q[6])))
                        break
        self.line, self.course, self.seen = list(self.course), self.course + beside, {}

    def halves(self, a, b):
        """The asphalt left and right of the course's line there: of the road that runs its way."""
        l = dist(a, b)
        f, m, best = ((b[0] - a[0]) / l, (b[1] - a[1]) / l), ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2), None
        for r in self.roads:
            for q in r["at"]:
                d, along = dist(q[1:3], m), q[4] * f[0] - q[3] * f[1]
                if d < 6.0 and abs(along) > 0.8 and (best is None or d < best[0]):
                    off = (m[0] - q[1]) * q[3] + (m[1] - q[2]) * q[4]
                    h = (q[5] + off, q[6] - off)
                    best = (d, h if along > 0 else (h[1], h[0]))
        return best[1] if best else (2.0, 2.0)

    def off_course(self, p):
        """From p to the course's asphalt [m], negative on it (to 5 cm)."""
        key = (round(p[0] * 10), round(p[1] * 10))
        if key not in self.seen:
            self.seen[key] = self.gap(p)
        return self.seen[key]

    def side(self, p):
        """Which side of the course's line p is on, and how far off [m]."""
        best = (1e9, 0)
        for a, b, _ in self.line:
            l2 = dist(a, b) ** 2
            t = min(max(((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / l2, 0), 1)
            d = dist(p, (a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])))
            if d < best[0]:
                best = (d, 1 if (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) > 0 else -1)
        return best[1] * best[0]

    def way_round(self, rows, p):
        """Whether p is reached over asphalt from the course within 45 m, no row crossed."""
        size, lo = int(90 / CELL), (self.p[0] - 45, self.p[1] - 45)
        at = lambda c: (lo[0] + (c[0] + 0.5) * CELL, lo[1] + (c[1] + 0.5) * CELL)
        shut = set()
        for a, b in rows:
            n = int(dist(a, b) / 0.1) + 1
            for i in range(n + 1):
                q = (a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n)
                k = (int((q[0] - lo[0]) / CELL), int((q[1] - lo[1]) / CELL))
                shut |= {(k[0] + x, k[1] + y) for x in (0, 1) for y in (0, 1)}
        goal = (int((p[0] - lo[0]) / CELL), int((p[1] - lo[1]) / CELL))
        todo, seen = [goal], {goal}
        while todo:
            c = todo.pop()
            for n in ((c[0] + 1, c[1]), (c[0] - 1, c[1]), (c[0], c[1] + 1), (c[0], c[1] - 1)):
                if n in seen or n in shut or not (0 <= n[0] < size and 0 <= n[1] < size) or self.at(at(n)) not in "as":
                    continue
                if self.off_course(at(n)) < 0:
                    return True
                seen.add(n)
                todo.append(n)
        return False

    def gap(self, p):
        best = 1e9
        for a, b, h in self.course:
            l = dist(a, b)
            f = ((b[0] - a[0]) / l, (b[1] - a[1]) / l)
            u = (p[0] - a[0]) * f[0] + (p[1] - a[1]) * f[1]
            t = min(max(u, 0.0), l)
            q = (a[0] + f[0] * t, a[1] + f[1] * t)
            right = (p[1] - a[1]) * f[0] - (p[0] - a[0]) * f[1] > 0
            best = min(best, dist(p, q) - h[right])
        return best

    def at(self, p):
        i, k = int((p[0] - self.p[0] + 50) / CELL), int((p[1] - self.p[1] + 50) / CELL)
        return self.rows[k][i].lower() if 0 <= i < SIDE and 0 <= k < SIDE else "?"

    def own(self, p):
        """Whether p lies on the road the run goes on, a widening at the mouth included."""
        i, k = int((p[0] - self.p[0] + 50) / CELL), int((p[1] - self.p[1] + 50) / CELL)
        return self.rows[k][i].isupper() if 0 <= i < SIDE and 0 <= k < SIDE else False

    def solid(self, p):
        """Whether a cone there stands in a house or a wall."""
        def by(pts, closed, r):
            ends = zip(pts, pts[1:] + pts[:1]) if closed else zip(pts, pts[1:])
            for a, b in ends:
                l2 = (b[0] - a[0]) ** 2 + (b[1] - a[1]) ** 2
                t = 0 if l2 < 1e-12 else ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / l2
                t = min(max(t, 0), 1)
                if dist(p, (a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]))) < r:
                    return True
            return False

        def inside(pts):
            odd = False
            for a, b in zip(pts, pts[1:] + pts[:1]):
                if (a[1] > p[1]) != (b[1] > p[1]) and p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]:
                    odd = not odd
            return odd
        # (tunnel bores, kerbs and terraces aside: see `m7_scene::format::wall`)
        return any(by(h, True, CLEAR) or inside(h) for h in self.houses) or any(
            by(w["pts"], False, CLEAR + w["thick"] / 2) for w in self.walls if w["kind"] not in (4, 5, 6))

    def mouths(self):
        """Where side streets leave the course: road, centre line outward from the course's edge."""
        out = []
        for r in self.roads:
            line = []
            for a, b in zip(r["at"], r["at"][1:]):
                if b[0] - a[0] > 12.0:
                    line.append(None)
                    continue
                n = max(1, math.ceil((b[0] - a[0]) / 0.5))
                line += [tuple(a[k] + (b[k] - a[k]) * i / n for k in (1, 2)) for i in range(n)]
            line.append(tuple(r["at"][-1][1:3]))
            gap = [None if p is None or dist(p, self.p) > 60 else self.off_course(p) for p in line]
            for d in (1, -1):
                k = 0 if d > 0 else len(line) - 1
                while 0 <= k < len(line):
                    on = gap[k] is not None and gap[k] < 0.0
                    # (a street may end just short of the course's edge)
                    first = k == (0 if d > 0 else len(line) - 1) and gap[k] is not None and 0 <= gap[k] < 6.0
                    j = k + d
                    if (on and 0 <= j < len(line) and gap[j] is not None and gap[j] >= 0) or first:
                        way, i = [], j if on else k
                        while 0 <= i < len(line) and gap[i] is not None and gap[i] >= 0 and len(way) < 2 * UP:
                            way.append(line[i])
                            i += d
                        # (what stays beside the course, a metre or two off, leaves it nowhere)
                        if len(way) > 6 and max(self.off_course(p) for p in way) > 2.0:
                            out.append({"road": r, "way": way, "at": way[0]})
                    k += d
        return out

    def row(self, mouth):
        """The shortest straight row near the note that spans the street's asphalt off the course's."""
        way, best = mouth["way"], None
        for i in range(0, len(way) - 1, 1):
            c, e = way[i], way[min(i + 2, len(way) - 1)]
            l = dist(c, e)
            if l < 1e-6 or self.off_course(c) < SET_BACK or self.at(c) not in "as":
                continue
            f = ((e[0] - c[0]) / l, (e[1] - c[1]) / l)
            for turn in range(-TURN, TURN + 1, 5):
                t = math.radians(turn)
                v = (-f[1] * math.cos(t) + f[0] * math.sin(t), f[0] * math.cos(t) + f[1] * math.sin(t))
                ends = []
                for s in (-1, 1):
                    u, on = 0.0, True
                    while on and u < WIDEST:
                        q = (c[0] + s * v[0] * (u + 0.1), c[1] + s * v[1] * (u + 0.1))
                        if self.at(q) not in "as":
                            break
                        u += 0.1
                        on = self.off_course(q) >= SET_BACK
                    if not on or u >= WIDEST:
                        ends = None
                        break
                    ends.append(u)
                if ends is None:
                    continue
                mid = (ends[1] - ends[0]) / 2
                m = (c[0] + v[0] * mid, c[1] + v[1] * mid)
                cost = sum(ends) + dist(m, self.p)
                if best is not None and cost >= best[0]:
                    continue
                # (off the run's own road, its widening at the mouth too, where the street has room)
                over = math.ceil(sum(ends) / 0.25)
                cost += OWN * sum(self.own((c[0] + v[0] * (ends[1] - sum(ends) * i / over), c[1] + v[1] * (ends[1] - sum(ends) * i / over)))
                                  for i in range(over + 1)) / (over + 1)
                if best is None or cost < best[0]:
                    best = (cost, c, v, ends)
        if best is None:
            return None
        _, c, v, ends = best
        full = []
        for s, u in zip((-1, 1), ends):
            put = lambda u: (c[0] + s * v[0] * u, c[1] + s * v[1] * u)
            k = 0.0
            while k < PAST_EDGE and self.at(put(u + k + 0.1)) in "pv" and not self.solid(put(u + k + 0.1)) \
                    and self.off_course(put(u + k + 0.1)) >= SET_BACK:
                k += 0.1
            u += k
            while u > 0 and self.solid(put(u)):
                u -= 0.1
            full.append(u)
        width = sum(ends)
        a = (c[0] - v[0] * full[0], c[1] - v[1] * full[0])
        n = max(1, math.ceil(sum(full) / SPACING))
        cones = [(a[0] + v[0] * sum(full) * i / n, a[1] + v[1] * sum(full) * i / n) for i in range(n + 1)]
        return {"width": width, "gap": sum(full) / n, "cones": cones}


def rows(found, ground, file, named, also=()):
    course, ways = ground["climb"] + ground["route"] + ground["ins"][0], set(file["legs"][-1]["osm_ways"])
    others = [p for w in ground["ins"][1:] for p in w]
    spots = {tuple(s["latlon"]): s for s in ground["spots"]}
    out = []
    for n in found + [{**n, "street_way": w} for k, w in also for n in found if n["note"] == k]:
        o = dict(n)
        out.append(o)
        if n["words"] != "pins":
            o["why"] = f"says \"{n['words']}\": no row"
            continue
        if n["off"] > REACH:
            o["why"] = f"{n['off']:.0f} m off the course: the street does not meet it"
            continue
        s = Spot(spots[tuple(n["latlon"])], course, ways)
        mine = s.side(s.p)
        all_ = [{**m, "far": dist(m["at"], s.p)} for m in s.mouths()]
        # (a note well to one side of the course closes nothing on the other)
        all_ = [m for m in all_ if m["far"] < 4.0 or mine * s.side(m["way"][min(6, len(m["way"]) - 1)]) > 0]
        want = n.get("street_way") or named.get(n["note"])
        all_.sort(key=lambda m: (want not in m["road"]["osm"] if want else False, m["far"]))
        o["mouths"] = [[round(m["far"], 1), m["road"]["name"], m["road"]["osm"]] for m in all_[:3]]
        if not all_ or all_[0]["far"] > REACH:
            o["why"] = "no side street leaves the course there"
            continue
        row = s.row(all_[0])
        o["street"] = all_[0]["road"]["name"]
        o["line"] = all_[0]["way"][:40]
        if row is None:
            o["why"] = "no straight row fits across it"
            continue
        # (two centre lines that one row closes are one mouth)
        cs = row["cones"]
        def closed(m):
            w = m["way"][:40]
            side = lambda p: (cs[-1][0] - cs[0][0]) * (p[1] - cs[0][1]) - (cs[-1][1] - cs[0][1]) * (p[0] - cs[0][0])
            along = lambda p: ((p[0] - cs[0][0]) * (cs[-1][0] - cs[0][0]) + (p[1] - cs[0][1]) * (cs[-1][1] - cs[0][1])) / dist(cs[0], cs[-1])
            return any(side(a) * side(b) <= 0 and -0.5 <= along(a) <= dist(cs[0], cs[-1]) + 0.5 for a, b in zip(w, w[1:]))
        rest = [m for m in all_[1:] if not closed(m)]
        if not want and rest and rest[0]["far"] - all_[0]["far"] < APART:
            o["unsure"] = f"{rest[0]['road']['name'] or 'a street without a name'} is as near ({rest[0]['far']:.1f} m against {all_[0]['far']:.1f} m)"
        o["width"], o["gap"] = round(row["width"], 2), round(row["gap"], 2)
        o["off_course"] = round(min(s.off_course(c) for c in cs), 2)
        o["pin_to_row"] = round(min(dist(c, s.p) for c in cs), 1)
        o["past"] = all_[0]["way"][min(len(all_[0]["way"]) - 1, 1 + max((i for i, p in enumerate(all_[0]["way"]) if min(dist(p, c) for c in cs) < 2.5), default=0))]
        o["cones"] = [latlon(ground, c) for c in cs]
        o["xz"] = [[round(v, 3) for v in c] for c in cs]
        if any(dist(c, p) < 2.0 for c in cs for p in others) or any(dist(s.p, p) < 3.0 for p in others):
            o["other_way"] = True
    # (all rows out together: does asphalt still lead round one?)
    ends = [(o["xz"][0], o["xz"][-1]) for o in out if "xz" in o]
    for o in out:
        if "xz" in o:
            s = Spot(spots[tuple(o["latlon"])], course, ways)
            o["way_round"] = s.way_round([r for r in ends if dist(r[0], s.p) < 80], o.pop("past"))
    return sorted(out, key=lambda o: o["note"])


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("do", choices=["places", "rows"])
    a.add_argument("notes")
    a.add_argument("ground", nargs="?")
    a.add_argument("--out", default="rows.json")
    a.add_argument("--course", default="assets/challenges/coast.json", help="the course's file")
    a.add_argument("--street", action="append", default=[], metavar="NOTE=WAY",
                   help="the street a note means, by its OpenStreetMap way, where another is nearer")
    a.add_argument("--also", action="append", default=[], metavar="NOTE=WAY",
                   help="a second street a note closes: an opening that an island parts in two")
    a = a.parse_args()
    found = notes(a.notes)
    if a.do == "places":
        for n in found:
            print(*n["latlon"])
        return
    named = dict(map(int, s.split("=")) for s in a.street)
    also = [tuple(map(int, s.split("="))) for s in a.also]
    got = rows(found, json.load(open(a.ground)), json.load(open(a.course)), named, also)
    json.dump(got, open(a.out, "w"), indent=1)
    for o in got:
        say = o.get("why") or f"{len(o['xz'])} cones, {o['width']} m wide, {o['gap']} m apart, {o['off_course']} m off the course's asphalt, note {o['pin_to_row']} m away"
        print(o["note"], o["km"], o.get("street", ""), "|", say, "|", o.get("unsure", ""), "OTHER WAY" if o.get("other_way") else "", "WAY ROUND" if o.get("way_round") else "", o.get("mouths", ""))


main()
