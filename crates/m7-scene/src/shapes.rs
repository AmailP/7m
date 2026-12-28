//! Shapes the game draws and the car feels, worked out from a scene's own records: the lane
//! of a road, a railway deck's plan, one deck under bridges side by side, a tunnel portal's
//! top line, a building's roof planes and an open shelter's posts. One definition each, read
//! by the terrain, the picture and the collisions.

use crate::format::{roof, Building, Road, RoadSample, Scenery, Structure};
use crate::terrain::shoulder;
use std::collections::HashMap;

pub type P2 = [f64; 2];

pub fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Which side of a -> b the point `c` lies on: twice the triangle's area, signed as [`area2`].
pub fn orient(a: P2, b: P2, c: P2) -> f64 {
    (b[1] - a[1]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[1] - a[1])
}

/// Twice a ring's area, signed by the way it runs.
pub fn area2(pts: &[P2]) -> f64 {
    let n = pts.len();
    (0..n)
        .map(|i| pts[i][1] * pts[(i + 1) % n][0] - pts[i][0] * pts[(i + 1) % n][1])
        .sum()
}

/// Ear-clipping triangulation of a simple ring (either orientation); falls back to a fan.
pub fn triangulate(pts: &[P2]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    let sign = if area2(pts) >= 0.0 { 1.0 } else { -1.0 };
    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < 4 * n * n {
        guard += 1;
        let m = idx.len();
        let mut found = false;
        for k in 0..m {
            let (ia, ib, ic) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            if sign * orient(a, b, c) <= 1e-12 {
                continue;
            }
            let blocked = idx.iter().any(|&j| {
                if j == ia || j == ib || j == ic {
                    return false;
                }
                let p = pts[j];
                sign * orient(a, b, p) >= 0.0
                    && sign * orient(b, c, p) >= 0.0
                    && sign * orient(c, a, p) >= 0.0
            });
            if blocked {
                continue;
            }
            out.push([ia, ib, ic]);
            idx.remove(k);
            found = true;
            break;
        }
        if !found {
            break;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    } else {
        for k in 1..idx.len().saturating_sub(1) {
            out.push([idx[0], idx[k], idx[k + 1]]);
        }
    }
    out
}

/// Lane centre offset to the right of the centre line for a cross-section.
pub fn lane_offset(s: &RoadSample) -> f64 {
    let edge = s.hw[1] - shoulder(s.hw[1]);
    0.5 * (s.median + edge)
}

/// Lane centre offset to the left of the centre line (the right-hand lane when driving
/// towards decreasing station), positive.
pub fn lane_offset_left(s: &RoadSample) -> f64 {
    let edge = s.hw[0] - shoulder(s.hw[0]);
    0.5 * (s.median + edge)
}

pub struct SegIndex {
    cell: f64,
    /// (line, segment start index) per cell.
    cells: HashMap<(i32, i32), Vec<(u32, u32)>>,
    lines: Vec<Vec<P2>>,
}

fn key(cell: f64, x: f64, z: f64) -> (i32, i32) {
    ((x / cell).floor() as i32, (z / cell).floor() as i32)
}

/// Closest point to p on segment a-b and its parameter.
fn closest(a: P2, b: P2, p: P2) -> (P2, f64) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    ([a[0] + t * d[0], a[1] + t * d[1]], t)
}

/// A hit: line, segment, parameter on it, the point, distance.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    pub line: usize,
    pub seg: usize,
    pub t: f64,
    pub p: P2,
    pub d: f64,
}

impl SegIndex {
    pub fn new(lines: Vec<Vec<P2>>, cell: f64) -> SegIndex {
        let mut cells: HashMap<(i32, i32), Vec<(u32, u32)>> = HashMap::new();
        for (li, l) in lines.iter().enumerate() {
            for (si, w) in l.windows(2).enumerate() {
                let (a, b) = (key(cell, w[0][0].min(w[1][0]), w[0][1].min(w[1][1])), key(cell, w[0][0].max(w[1][0]), w[0][1].max(w[1][1])));
                for i in a.0..=b.0 {
                    for k in a.1..=b.1 {
                        cells.entry((i, k)).or_default().push((li as u32, si as u32));
                    }
                }
            }
            if l.len() == 1 {
                cells.entry(key(cell, l[0][0], l[0][1])).or_default().push((li as u32, u32::MAX));
            }
        }
        SegIndex { cell, cells, lines }
    }

    pub fn line(&self, i: usize) -> &[P2] {
        &self.lines[i]
    }

    /// Nearest point on any line within `r` of p.
    pub fn nearest(&self, p: P2, r: f64) -> Option<Near> {
        let (a, b) = (key(self.cell, p[0] - r, p[1] - r), key(self.cell, p[0] + r, p[1] + r));
        let mut best: Option<Near> = None;
        for i in a.0..=b.0 {
            for k in a.1..=b.1 {
                let Some(v) = self.cells.get(&(i, k)) else { continue };
                for &(li, si) in v {
                    let l = &self.lines[li as usize];
                    let (q, t, seg) = if si == u32::MAX { (l[0], 0.0, 0) } else {
                        let (q, t) = closest(l[si as usize], l[si as usize + 1], p);
                        (q, t, si as usize)
                    };
                    let d = (q[0] - p[0]).hypot(q[1] - p[1]);
                    if d <= r && best.is_none_or(|bb| d < bb.d - 1e-9 || (d <= bb.d + 1e-9 && (li as usize, seg) < (bb.line, bb.seg))) {
                        best = Some(Near { line: li as usize, seg, t, p: q, d });
                    }
                }
            }
        }
        best
    }
}

/// Longest span of a road bridge's deck between piers [m].
pub const SPAN: f64 = 25.0;

/// A road bridge's centre line within its range: (point, unit tangent, height) per sample.
fn bridge_line(roads: &[Road], st: &Structure) -> Vec<(P2, P2, f64)> {
    let ss = &roads[st.road as usize].samples;
    let tang = |i: usize| {
        let (a, b) = (ss[i.saturating_sub(1)].p, ss[(i + 1).min(ss.len() - 1)].p);
        let l = dist(a, b).max(1e-9);
        [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
    };
    // (the exact ends, interpolated between the samples, first and last)
    let end = |s: f64| {
        let i = ss.partition_point(|q| q.s <= s).clamp(1, ss.len() - 1) - 1;
        let (a, b) = (&ss[i], &ss[i + 1]);
        let f = ((s - a.s) / (b.s - a.s).max(1e-9)).clamp(0.0, 1.0);
        ([a.p[0] + f * (b.p[0] - a.p[0]), a.p[1] + f * (b.p[1] - a.p[1])], tang(i), a.y + f * (b.y - a.y))
    };
    let mut out = vec![end(st.s[0])];
    out.extend(ss.iter().enumerate().filter(|(_, q)| q.s > st.s[0] + 1e-6 && q.s < st.s[1] - 1e-6).map(|(i, q)| (q.p, tang(i), q.y)));
    out.push(end(st.s[1]));
    out
}

/// The frame of a group: origin, unit axis (the members' mean direction), its right normal.
fn group_axis(roads: &[Road], structs: &[Structure], g: &[usize]) -> (P2, P2, P2) {
    let (mut u, mut o, mut first): ([f64; 2], [f64; 2], Option<P2>) = ([0.0; 2], [0.0; 2], None);
    for &k in g {
        let l = bridge_line(roads, &structs[k]);
        let (a, b) = (l[0].0, l[l.len() - 1].0);
        let len = dist(a, b).max(1e-9);
        let mut t = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
        if let Some(f) = first {
            if t[0] * f[0] + t[1] * f[1] < 0.0 {
                t = [-t[0], -t[1]];
            }
        } else {
            first = Some(t);
        }
        u = [u[0] + len * t[0], u[1] + len * t[1]];
        o = [o[0] + 0.5 * (a[0] + b[0]), o[1] + 0.5 * (a[1] + b[1])];
    }
    let l = u[0].hypot(u[1]).max(1e-9);
    let u = [u[0] / l, u[1] / l];
    let o = [o[0] / g.len() as f64, o[1] / g.len() as f64];
    (o, u, [-u[1], u[0]])
}

/// One deck under a group of road bridges, as the game draws it: cross-sections square to
/// the group's axis every metre between its two end lines, each from the leftmost to the
/// rightmost deck edge of the members there.
#[derive(Clone, Debug)]
pub struct GroupDeck {
    pub o: P2,
    pub u: P2,
    pub nm: P2,
    /// (along the axis, left and right edge across it, mean centre-line height there)
    pub secs: Vec<(f64, [f64; 2], f64)>,
}

impl GroupDeck {
    pub fn at(&self, a: f64, v: f64) -> P2 {
        [self.o[0] + a * self.u[0] + v * self.nm[0], self.o[1] + a * self.u[1] + v * self.nm[1]]
    }
    pub fn along(&self, p: P2) -> (f64, f64) {
        let q = [p[0] - self.o[0], p[1] - self.o[1]];
        (q[0] * self.u[0] + q[1] * self.u[1], q[0] * self.nm[0] + q[1] * self.nm[1])
    }
}

/// Member `st`'s centre line where it crosses the line `a` along the group's axis: its
/// point, unit tangent, right normal, height and station (within its range).
fn member_at(roads: &[Road], st: &Structure, o: P2, u: P2, a: f64, tol: f64) -> Option<(P2, P2, P2, f64, f64)> {
    let ss = &roads[st.road as usize].samples;
    let pr = |p: P2| (p[0] - o[0]) * u[0] + (p[1] - o[1]) * u[1];
    for i in 0..ss.len() - 1 {
        let (q0, q1) = (&ss[i], &ss[i + 1]);
        if q1.s < st.s[0] - tol - 1.0 || q0.s > st.s[1] + tol + 1.0 {
            continue;
        }
        let (f0, f1) = (pr(q0.p) - a, pr(q1.p) - a);
        if (f0 <= 0.0 && f1 >= 0.0) || (f0 >= 0.0 && f1 <= 0.0) {
            let f = if (f1 - f0).abs() < 1e-12 { 0.0 } else { -f0 / (f1 - f0) };
            let s = q0.s + f * (q1.s - q0.s);
            if s < st.s[0] - tol || s > st.s[1] + tol {
                continue;
            }
            let p = [q0.p[0] + f * (q1.p[0] - q0.p[0]), q0.p[1] + f * (q1.p[1] - q0.p[1])];
            let l = dist(q0.p, q1.p).max(1e-9);
            let t = [(q1.p[0] - q0.p[0]) / l, (q1.p[1] - q0.p[1]) / l];
            return Some((p, t, [-t[1], t[0]], q0.y + f * (q1.y - q0.y), s));
        }
    }
    None
}

/// The deck of a group (`Scene::bridge_groups`) from the baked ribbons and structures.
pub fn group_deck(roads: &[Road], structs: &[Structure], g: &[usize]) -> GroupDeck {
    let (o, u, nm) = group_axis(roads, structs, g);
    let pr = |p: P2| (p[0] - o[0]) * u[0] + (p[1] - o[1]) * u[1];
    let (mut a0, mut a1) = (f64::INFINITY, f64::NEG_INFINITY);
    for &k in g {
        let l = bridge_line(roads, &structs[k]);
        for p in [l[0].0, l[l.len() - 1].0] {
            a0 = a0.min(pr(p));
            a1 = a1.max(pr(p));
        }
    }
    let n = ((a1 - a0) / 1.0).ceil().max(1.0) as usize;
    let mut secs = Vec::new();
    for k in 0..=n {
        let a = (a0 + 0.02) + (a1 - a0 - 0.04) * k as f64 / n as f64;
        let (mut lo, mut hi, mut ys, mut m) = (f64::INFINITY, f64::NEG_INFINITY, 0.0, 0);
        for &q in g {
            let st = &structs[q];
            let Some((p, t, nq, y, _)) = member_at(roads, st, o, u, a, 0.05) else { continue };
            let v = (p[0] - o[0]) * nm[0] + (p[1] - o[1]) * nm[1];
            let c = (t[0] * u[0] + t[1] * u[1]).abs().max(0.5);
            let (l, r) = if nq[0] * nm[0] + nq[1] * nm[1] >= 0.0 { (st.half[0], st.half[1]) } else { (st.half[1], st.half[0]) };
            lo = lo.min(v - l / c);
            hi = hi.max(v + r / c);
            ys += y;
            m += 1;
        }
        if m > 0 {
            secs.push((a, [lo, hi], ys / m as f64));
        }
    }
    GroupDeck { o, u, nm, secs }
}

/// A railway deck's plan as the game draws it (`structures_view::rail_bridge`): its line (`Scenery::pts`), arc length along it, the normals, and
/// its end faces (`Scenery::ends`: square to the line unless given; a skewed deck is a
/// parallelogram in plan, its ends along the abutments).
pub struct DeckFrame<'a> {
    pts: &'a [[f64; 3]],
    nrm: Vec<P2>,
    acc: Vec<f64>,
    pub total: f64,
    /// Per end (start, end): the along-the-line shift of the end face per metre of lateral
    /// offset (positive: further along the line, at the left side).
    shift: [f64; 2],
}

impl<'a> DeckFrame<'a> {
    pub fn new(sc: &'a Scenery) -> Option<DeckFrame<'a>> {
        let pts = &sc.pts[..];
        let n = pts.len();
        if n < 2 {
            return None;
        }
        let nrm: Vec<P2> = (0..n)
            .map(|i| {
                let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)]);
                let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
                let l = dx.hypot(dz).max(1e-9);
                [-dz / l, dx / l]
            })
            .collect();
        let mut acc = vec![0.0; n];
        for i in 1..n {
            acc[i] = acc[i - 1] + (pts[i][0] - pts[i - 1][0]).hypot(pts[i][2] - pts[i - 1][2]);
        }
        let total = acc[n - 1];
        // (an end face along c: a point s to the left lies s (c.t)/(c.n) along the line;
        // at most 2.5 m per metre, about 68 degrees of skew)
        let shift = match sc.ends {
            Some(e) => [0, 1].map(|k| {
                let i = if k == 0 { 0 } else { n - 1 };
                let (nm, c) = (nrm[i], e[k]);
                let tg = [nm[1], -nm[0]];
                let cn = c[0] * nm[0] + c[1] * nm[1];
                let ct = c[0] * tg[0] + c[1] * tg[1];
                if cn.abs() < 1e-6 { 0.0 } else { (ct / cn).clamp(-2.5, 2.5) }
            }),
            None => [0.0, 0.0],
        };
        Some(DeckFrame { pts, nrm, acc, total, shift })
    }

    /// The point at arc length u (run on straight past the ends): position, formation
    /// level, unit left normal.
    pub fn along(&self, u: f64) -> (P2, f64, P2) {
        let (pts, acc, n) = (self.pts, &self.acc, self.pts.len());
        let k = acc.partition_point(|&a| a < u).clamp(1, n - 1);
        let f = (u - acc[k - 1]) / (acc[k] - acc[k - 1]).max(1e-9);
        let (f, nm) = if u < 0.0 {
            (f, self.nrm[0])
        } else if u > self.total {
            (f, self.nrm[n - 1])
        } else {
            (f.clamp(0.0, 1.0), self.nrm[k])
        };
        let p = [pts[k - 1][0] + f * (pts[k][0] - pts[k - 1][0]), pts[k - 1][2] + f * (pts[k][2] - pts[k - 1][2])];
        let fy = f.clamp(0.0, 1.0);
        (p, pts[k - 1][1] + fy * (pts[k][1] - pts[k - 1][1]), nm)
    }

    /// Arc length of the end faces at lateral offset `s` (left positive): (start, end).
    pub fn ends_at(&self, s: f64) -> (f64, f64) {
        (s * self.shift[0], self.total + s * self.shift[1])
    }

    /// The deck's line at lateral offset `s`, at fraction `lam` of the way from its start
    /// face to its end face: plan position and formation level.
    pub fn edge(&self, s: f64, lam: f64) -> (P2, f64) {
        let (u0, u1) = self.ends_at(s);
        let (p, y, nm) = self.along(u0 + lam * (u1 - u0));
        ([p[0] + s * nm[0], p[1] + s * nm[1]], y)
    }

    /// Fraction of the way along the line at sample i.
    pub fn lam(&self, i: usize) -> f64 {
        self.acc[i] / self.total.max(1e-9)
    }

    /// An abutment block at end `end` (0 start, 1 end) as the game draws it: its plan (a
    /// parallelogram along the end face, `half + 0.6` either side of the line, from 0.2 m
    /// outside the end to 2.2 m in), and the formation level at the end.
    pub fn abutment(&self, end: usize, half: f64) -> ([P2; 4], f64) {
        let w = half + 0.6;
        let dir = if end == 0 { 1.0 } else { -1.0 };
        let corner = |s: f64, back: f64| {
            let (u0, u1) = self.ends_at(s);
            let u = if end == 0 { u0 } else { u1 } + dir * back;
            let (p, _, nm) = self.along(u);
            [p[0] + s * nm[0], p[1] + s * nm[1]]
        };
        let y = self.along(if end == 0 { 0.0 } else { self.total }).1;
        ([corner(-w, -0.2), corner(w, -0.2), corner(w, 2.2), corner(-w, 2.2)], y)
    }
}

/// A tunnel portal's headwall top line as the game draws it
/// (`structures_view::portal_scenery`): the straight line across that fits the ground
/// (`ground(d, a)` over the foot, d across, a into the hill) 3.5 and 5 m behind the face
/// from wing end to wing end (a sloping top on a sidelong hill, no steps where the hill is
/// rough). [`portal_top_at`] gives its height at an offset.
pub fn portal_top(ground: &dyn Fn(f64, f64) -> f64, half: f64) -> [f64; 2] {
    let (mut n, mut sd, mut sg, mut sdd, mut sdg) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let mut d = -half - 3.0;
    while d <= half + 3.0 + 1e-9 {
        for a in [3.5, 5.0] {
            let g = ground(d, a);
            if g.is_finite() {
                n += 1.0;
                sd += d;
                sg += g;
                sdd += d * d;
                sdg += d * g;
            }
        }
        d += 1.0;
    }
    if n < 2.0 {
        return [0.0, 0.0];
    }
    let den = n * sdd - sd * sd;
    let b = if den.abs() > 1e-9 { (n * sdg - sd * sg) / den } else { 0.0 };
    [(sg - b * sd) / n, b]
}

/// The headwall's top over its foot at offset `d` on the line [`portal_top`] fitted: 0.3 m
/// over it, at least 1 m and at most 5 m over the crown (`h`).
pub fn portal_top_at(fit: [f64; 2], d: f64, h: f64) -> f64 {
    (fit[0] + fit[1] * d).clamp(h + 0.7, h + 4.7) + 0.3
}

/// Even-odd point in polygon (ring not closed).
pub fn inside(pts: &[P2], p: P2) -> bool {
    let n = pts.len();
    let mut c = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (pts[i], pts[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

/// Centroid of a polygon (area weighted; vertex mean for degenerate rings).
pub fn centroid(pts: &[P2]) -> P2 {
    let n = pts.len();
    let (mut cx, mut cz, mut a2) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let c = p[0] * q[1] - q[0] * p[1];
        cx += (p[0] + q[0]) * c;
        cz += (p[1] + q[1]) * c;
        a2 += c;
    }
    if a2.abs() < 1e-9 {
        let m = pts.iter().fold([0.0, 0.0], |acc, p| [acc[0] + p[0], acc[1] + p[1]]);
        return [m[0] / n as f64, m[1] / n as f64];
    }
    [cx / (3.0 * a2), cz / (3.0 * a2)]
}

/// Unit vector (x, z) of a game-convention angle (0 = +X, positive towards -Z).
pub fn dir_of(yaw: f64) -> P2 {
    [yaw.cos(), -yaw.sin()]
}

/// Game-convention angle of a direction (x, z).
pub fn yaw_of(d: P2) -> f64 {
    (-d[1]).atan2(d[0])
}

/// The roof of a building as planes: each `[a, b, c]` gives a rise above the eaves of
/// `a x + b z + c` metres; the roof surface is the minimum over the planes (no planes:
/// flat at the eaves). Gable: two planes falling from the ridge (along `ridge`, through
/// the middle of the footprint's extent across it) to the eaves at the footprint's
/// extremes; hip adds two end planes with the same pitch.
pub fn roof_planes(b: &Building) -> Vec<[f64; 3]> {
    if !(b.roof == roof::GABLE || b.roof == roof::HIP) || b.roof_h <= 0.0 || b.pts.len() < 3 {
        return Vec::new();
    }
    let u = dir_of(b.ridge);
    let v = [-u[1], u[0]];
    let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for p in &b.pts {
        let pu = p[0] * u[0] + p[1] * u[1];
        let pv = p[0] * v[0] + p[1] * v[1];
        u0 = u0.min(pu);
        u1 = u1.max(pu);
        v0 = v0.min(pv);
        v1 = v1.max(pv);
    }
    let half = (0.5 * (v1 - v0)).max(0.1);
    let k = b.roof_h / half;
    // rise = k (v1 - v) and k (v - v0); hip: k (u1 - u), k (u - u0).
    let mut out = vec![[-k * v[0], -k * v[1], k * v1], [k * v[0], k * v[1], -k * v0]];
    if b.roof == roof::HIP {
        out.push([-k * u[0], -k * u[1], k * u1]);
        out.push([k * u[0], k * u[1], -k * u0]);
    }
    out
}

/// Roof rise above the eaves at (x, z) (see `roof_planes`).
pub fn roof_rise(planes: &[[f64; 3]], x: f64, z: f64) -> f64 {
    if planes.is_empty() {
        return 0.0;
    }
    planes.iter().map(|p| p[0] * x + p[1] * z + p[2]).fold(f64::INFINITY, f64::min)
}

/// Posts of an open shelter (`roof::SHELTER`), under its own footprint: one at each clear
/// convex corner (the outline turning by more than `POST_TURN_DEG`), 0.3 m in from both
/// edges, and more along each edge so that none is more than 8 m from the next (a choice: a
/// light roof's span). Posts stand at least `POST_GAP` apart (on a roof narrower than
/// that and the insets, its width less the insets, and 1 m at least), so a many-sided ring
/// (a round gazebo, bevelled corners) gets a few posts, not a fence of them, and a narrow
/// one keeps its four corners. Where fewer than two are left
/// (a sliver, a ring of shallow turns), more go near the footprint's extreme vertices along
/// and across its ridge. Every post is inside the footprint, so an L-shaped or bent
/// roof keeps its posts under it.
pub fn shelter_posts(b: &Building) -> Vec<P2> {
    let pts = &b.pts;
    let n = pts.len();
    let inset = 0.3;
    if n < 3 {
        return Vec::new();
    }
    // (the footprint's width: the least, over its edges' directions, of its extent across
    // one; the posts at the two ends of a narrow roof's short side stand that less twice
    // the inset apart)
    let width = (0..n)
        .filter_map(|i| {
            let (a, c) = (pts[i], pts[(i + 1) % n]);
            let len = dist(a, c);
            (len > 1e-6).then(|| {
                let nn = [-(c[1] - a[1]) / len, (c[0] - a[0]) / len];
                let (lo, hi) =
                    pts.iter()
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                            let x = (p[0] - a[0]) * nn[0] + (p[1] - a[1]) * nn[1];
                            (lo.min(x), hi.max(x))
                        });
                hi - lo
            })
        })
        .fold(f64::INFINITY, f64::min);
    let gap = POST_GAP.min(width - 2.0 * inset - 0.01).max(1.0);
    // Each edge's unit direction and its normal into the footprint.
    let edge = |i: usize| -> Option<(P2, P2, f64)> {
        let (a, c) = (pts[i], pts[(i + 1) % n]);
        let len = dist(a, c);
        if len < 1e-6 {
            return None;
        }
        let d = [(c[0] - a[0]) / len, (c[1] - a[1]) / len];
        let mut nn = [-d[1], d[0]];
        let mid = [
            0.5 * (a[0] + c[0]) + 0.05 * nn[0],
            0.5 * (a[1] + c[1]) + 0.05 * nn[1],
        ];
        if !inside(pts, mid) {
            nn = [-nn[0], -nn[1]];
        }
        Some((d, nn, len))
    };
    let edges: Vec<Option<(P2, P2, f64)>> = (0..n).map(edge).collect();
    let mut out: Vec<P2> = Vec::new();
    let push = |p: P2, out: &mut Vec<P2>| {
        if inside(pts, p) && out.iter().all(|q| dist(*q, p) >= gap) {
            out.push(p);
        }
    };
    for i in 0..n {
        let (Some((_, n1, _)), Some((d2, n2, _))) = (edges[(i + n - 1) % n], edges[i]) else {
            continue;
        };
        // Convex where the next edge turns into the footprint's side of the last one; a
        // corner where it turns by more than POST_TURN_DEG. `m` is 1 + cos(turn): the inset
        // point lies 0.3 m * sqrt(2 / m) from the corner, so a corner sharper than about
        // 37 degrees (m <= 0.2) is left to the fallback below.
        let turn = n1[0] * d2[0] + n1[1] * d2[1];
        let m = 1.0 + n1[0] * n2[0] + n1[1] * n2[1];
        if turn > 1e-6 && m - 1.0 < POST_TURN_DEG.to_radians().cos() && m > 0.2 {
            let p = pts[i];
            push(
                [
                    p[0] + inset * (n1[0] + n2[0]) / m,
                    p[1] + inset * (n1[1] + n2[1]) / m,
                ],
                &mut out,
            );
        }
    }
    for i in 0..n {
        let Some((d, nn, len)) = edges[i] else {
            continue;
        };
        let k = (len / 8.0).ceil() as usize;
        for j in 1..k {
            let f = len * j as f64 / k as f64;
            let a = pts[i];
            push(
                [
                    a[0] + f * d[0] + inset * nn[0],
                    a[1] + f * d[1] + inset * nn[1],
                ],
                &mut out,
            );
        }
    }
    if out.len() < 2 {
        // The vertices farthest along and across the ridge, each moved towards the
        // centroid by 1 m or half the way there (a choice: clear of a sliver's two edges).
        let c = centroid(pts);
        let (u, v) = (dir_of(b.ridge), [-dir_of(b.ridge)[1], dir_of(b.ridge)[0]]);
        let along = |p: &P2, a: P2| p[0] * a[0] + p[1] * a[1];
        let by = |a: P2, sign: f64| {
            pts.iter()
                .copied()
                .max_by(|p, q| (sign * along(p, a)).total_cmp(&(sign * along(q, a))))
                .unwrap()
        };
        for e in [by(u, -1.0), by(u, 1.0), by(v, -1.0), by(v, 1.0)] {
            let d = dist(e, c);
            if d < 1e-6 {
                continue;
            }
            let t = (1.0 / d).min(0.5);
            push(
                [e[0] + t * (c[0] - e[0]), e[1] + t * (c[1] - e[1])],
                &mut out,
            );
        }
        if out.is_empty() && inside(pts, c) {
            out.push(c);
        }
    }
    out
}

/// A shelter's corner gets a post where its outline turns by more than this (a choice: a
/// 12-sided ring turns by 30 degrees at each vertex and is drawn round, an octagon's 45
/// degrees are corners).
pub const POST_TURN_DEG: f64 = 35.0;

/// The least distance between two posts of a shelter (a choice: a light roof's posts
/// stand a bay apart, not side by side).
pub const POST_GAP: f64 = 2.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// A shelter's posts stand under its own roof: at the convex corners and along the
    /// edges, never at the corner of a rectangle around it (an L-shaped canopy round a
    /// building's corner put its posts in the street and inside the building), whichever
    /// way the ring turns and whatever its ridge.
    #[test]
    fn shelter_posts_stand_under_the_roof() {
        let shelter = |pts: Vec<P2>, ridge: f64| Building {
            pts,
            foot: 0.0,
            floor: 0.0,
            height: 2.9,
            roof: roof::SHELTER,
            roof_h: 0.15,
            ridge,
            wall_rgb: [0; 3],
            roof_rgb: [0; 3],
            marks: Default::default(),
        };
        // An L, 3 m wide, arms 20 m and 12 m; then the same ring reversed.
        let l = vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 3.0],
            [3.0, 3.0],
            [3.0, 12.0],
            [0.0, 12.0],
        ];
        let mut rev = l.clone();
        rev.reverse();
        for (pts, ridge) in [(l, 0.0), (rev, 1.1)] {
            let b = shelter(pts, ridge);
            let posts = shelter_posts(&b);
            for p in &posts {
                assert!(inside(&b.pts, *p), "post {p:?} outside the roof");
            }
            // Five convex corners (the inner one has none), and no gap over 8 m along the
            // 20 m arm's outer edge.
            for c in [
                [0.3, 0.3],
                [19.7, 0.3],
                [19.7, 2.7],
                [2.7, 11.7],
                [0.3, 11.7],
            ] {
                assert!(
                    posts.iter().any(|p| dist(*p, c) < 1e-6),
                    "no post at the corner {c:?}: {posts:?}"
                );
            }
            let mut xs: Vec<f64> = posts
                .iter()
                .filter(|p| (p[1] - 0.3).abs() < 1e-6)
                .map(|p| p[0])
                .collect();
            xs.sort_by(f64::total_cmp);
            assert!(xs.windows(2).all(|w| w[1] - w[0] <= 8.0 + 1e-9), "{xs:?}");
        }
        // The seafront pergola at Castel di Tusa (a quadrilateral): a post at each corner.
        let q = shelter(
            vec![
                [9968.9, 1089.6],
                [9981.4, 1098.5],
                [9979.0, 1102.6],
                [9966.0, 1094.6],
            ],
            0.0,
        );
        let posts = shelter_posts(&q);
        for c in &q.pts {
            assert!(
                posts.iter().any(|p| dist(*p, *c) < 0.6),
                "no post near the corner {c:?}: {posts:?}"
            );
        }
        // A round gazebo, 12 sides of 3 m radius (turns of 30 degrees): a few posts under
        // it, POST_GAP apart, not one at every vertex.
        let ring: Vec<P2> = (0..12)
            .map(|k| {
                let a = k as f64 * std::f64::consts::TAU / 12.0;
                [3.0 * a.cos(), 3.0 * a.sin()]
            })
            .collect();
        let g = shelter(ring, 0.3);
        let posts = shelter_posts(&g);
        assert!((2..=4).contains(&posts.len()), "{posts:?}");
        for (i, p) in posts.iter().enumerate() {
            assert!(inside(&g.pts, *p), "post {p:?} outside the roof");
            assert!(
                posts[..i].iter().all(|q| dist(*p, *q) >= POST_GAP),
                "{posts:?}"
            );
        }
        // An octagon of the same size: its 45-degree corners carry posts.
        let oct: Vec<P2> = (0..8)
            .map(|k| {
                let a = k as f64 * std::f64::consts::TAU / 8.0;
                [3.0 * a.cos(), 3.0 * a.sin()]
            })
            .collect();
        assert_eq!(shelter_posts(&shelter(oct, 0.0)).len(), 8);
        // A rectangle with 0.5 m bevels at its corners: one post per corner, not two.
        let bev = vec![
            [0.5, 0.0],
            [9.5, 0.0],
            [10.0, 0.5],
            [10.0, 3.5],
            [9.5, 4.0],
            [0.5, 4.0],
            [0.0, 3.5],
            [0.0, 0.5],
        ];
        assert_eq!(
            shelter_posts(&shelter(bev, 0.0)).len(),
            6,
            "four corners and the long sides' middles"
        );
        // A bus shelter, 4 m by 2.2 m, and a canopy 21 m by 1.8 m: a post at every corner.
        let bus = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 2.2], [0.0, 2.2]];
        assert_eq!(shelter_posts(&shelter(bus, 0.0)).len(), 4);
        let long = vec![[0.0, 0.0], [21.0, 0.0], [21.0, 1.8], [0.0, 1.8]];
        assert_eq!(
            shelter_posts(&shelter(long, 0.0)).len(),
            8,
            "four corners, two more along each side"
        );
        // A thin triangle, 10 m long and 0.5 m at its wide end: no corner clears the inset,
        // so the posts stand near its two ends, inside it.
        let thin = shelter(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 0.5]], 0.0);
        let posts = shelter_posts(&thin);
        assert_eq!(posts.len(), 2, "{posts:?}");
        for p in &posts {
            assert!(inside(&thin.pts, *p), "post {p:?} outside the roof");
        }
        assert!(dist(posts[0], posts[1]) > 6.0, "{posts:?}");
    }
}
