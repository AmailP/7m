//! Where roads meet: the edge of the one paved surface they make, its islands, and the paint.
//!
//! The paved surface is every road's own width and the paved squares they run into, with each
//! corner between two of them rounded ([`FILLET`]). It is worked out as the distance to the
//! nearest edge on a net of points ([`CELL`]) and its outline is drawn where that is nothing,
//! so the outline is smooth and not stepped.

use crate::line::{self, dist, grown, meet, Near, P2};
use crate::map::Feature;
use crate::roads::{Meeting, Whole};
use m7_osm_format::{class, paint, Island, Junction, Paint};

/// The net's step [m].
const CELL: f64 = 0.5;
/// The radius of a corner's rounding [m] (chosen: what a kerb at a street corner has).
const FILLET: f64 = 2.5;
/// How far past where the roads' surfaces overlap a junction reaches [m]: the rounding, and
/// room for the game to lead its surface over to the roads'.
const ROUND: f64 = 9.0;
/// How far the outline is drawn past the junction's rectangle, so that it closes outside [m].
const PAST: f64 = 4.0;
/// A junction keeps this far from the end of a bridge or tunnel, which has a surface of its
/// own [m].
const OFF_BRIDGE: f64 = 8.0;
/// How far two roads that part slowly are followed [m].
const FOLLOW: f64 = 150.0;
/// Unpaved ground the paving goes round is an island from the first of these areas to the last, painted below the second [m2]; less is paved over, more is a block of the town.
const ISLAND: [f64; 3] = [3.0, 12.0, 700.0];
/// A kerb's height [cm] (chosen: 15 cm is the common one).
const KERB: u8 = 15;

/// A paved square that roads run into.
pub struct Paved {
    pub ring: Vec<P2>,
}

/// The net of a junction: at each point how far it is from the nearest paved edge (below
/// zero: paved), whose, and the same of the nearest other road, each with the way out of it.
struct Net {
    x0: f64,
    z0: f64,
    nx: usize,
    nz: usize,
    d: [Vec<f32>; 2],
    out: [Vec<[f32; 2]>; 2],
    who: Vec<u32>,
}

const NOBODY: u32 = u32::MAX;
const FAR: f32 = 9.0;
/// The way out where no corner is rounded.
const NO_CORNER: P2 = [0.0, 0.0];

impl Net {
    fn new(b: [f64; 4]) -> Net {
        let (x0, z0) = ((b[0] / CELL).floor() * CELL, (b[2] / CELL).floor() * CELL);
        let (nx, nz) = (((b[1] - x0) / CELL).ceil() as usize + 1, ((b[3] - z0) / CELL).ceil() as usize + 1);
        Net { x0, z0, nx, nz, d: [vec![FAR; nx * nz], vec![FAR; nx * nz]], out: [vec![[0.0; 2]; nx * nz], vec![[0.0; 2]; nx * nz]], who: vec![NOBODY; nx * nz] }
    }

    fn put(&mut self, n: usize, who: u32, d: f64, out: P2) {
        let (d, out) = (d as f32, out.map(|v| v as f32));
        let k = if self.who[n] == who || d < self.d[0][n] { 0 } else { 1 };
        if k == 0 && self.who[n] != who {
            (self.d[1][n], self.out[1][n]) = (self.d[0][n], self.out[0][n]);
            self.who[n] = who;
        } else if d >= self.d[k][n] {
            return;
        }
        (self.d[k][n], self.out[k][n]) = (d, out);
    }

    /// Every point of the net in a box, with its place.
    fn each(&self, b: [f64; 4]) -> impl Iterator<Item = (usize, P2)> + use<> {
        let of = |v: f64, o: f64, n: usize| (((v - o) / CELL).max(0.0) as usize).min(n);
        let (i0, i1) = (of(b[0], self.x0, self.nx), of(b[1] + CELL, self.x0, self.nx));
        let (k0, k1) = (of(b[2], self.z0, self.nz), of(b[3] + CELL, self.z0, self.nz));
        let (nx, x0, z0) = (self.nx, self.x0, self.z0);
        (k0..k1).flat_map(move |k| (i0..i1).map(move |i| (k * nx + i, [x0 + i as f64 * CELL, z0 + k as f64 * CELL])))
    }

    /// One metre of a road, between its points `i` and `i + 1`. (Past a road's own end nothing
    /// of it is there: the distance is that to the end's own edge.)
    fn road(&mut self, who: u32, r: &Whole, i: usize) {
        let (a, b) = (r.pts[i], r.pts[i + 1]);
        let l = dist(a, b).max(1e-9);
        let t = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let wide = r.half[0][i].max(r.half[1][i]) + FILLET + 1.5;
        for (n, p) in self.each(grown(line::box_of(&[a, b]), wide)) {
            let v = [p[0] - a[0], p[1] - a[1]];
            let along = v[0] * t[0] + v[1] * t[1];
            let across = v[1] * t[0] - v[0] * t[1];
            let side = &r.half[usize::from(across >= 0.0)];
            let u = (along / l).clamp(0.0, 1.0);
            let half = side[i] + u * (side[i + 1] - side[i]);
            // (round the outside of a bend the next metre goes on from this one's end point)
            let past = (along - l).max(-along).max(0.0);
            let last = along < 0.0 && i == 0 || along > l && i + 2 == r.pts.len();
            let sign = if across >= 0.0 { 1.0 } else { -1.0 };
            let beside = [-t[1] * sign, t[0] * sign];
            let ahead = if along < 0.0 { [-t[0], -t[1]] } else { t };
            let round = |x: f64| -> (f64, P2) {
                let l = x.hypot(past).max(1e-9);
                (l, std::array::from_fn(|k| (beside[k] * x + ahead[k] * past) / l))
            };
            let (d, out) = match () {
                _ if past == 0.0 => (across.abs() - half, beside),
                // (a road's end makes no corner: what it ends on goes on there)
                _ if last && across.abs() <= half => (past, NO_CORNER),
                _ if last => (round(across.abs() - half).0, NO_CORNER),
                _ => {
                    let (l, out) = round(across.abs());
                    (l - half, out)
                }
            };
            if d < FILLET + 1.5 {
                self.put(n, who, d, out);
            }
        }
    }

    fn square(&mut self, who: u32, ring: &[P2]) {
        for (n, p) in self.each(grown(line::box_of(ring), FILLET + 1.5)) {
            let to = |i: usize| line::to_segment(ring[i], ring[(i + 1) % ring.len()], p);
            let Some(i) = (0..ring.len()).min_by(|a, b| to(*a).total_cmp(&to(*b))) else { continue };
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let l = dist(a, b).max(1e-9);
            let sign = line::area(ring).signum();
            let d = if line::inside(ring, p) { -to(i) } else { to(i) };
            if d < FILLET + 1.5 {
                self.put(n, who, d, [(b[1] - a[1]) / l * sign, (a[0] - b[0]) / l * sign]);
            }
        }
    }

    /// How far from any paved edge that is not `who`'s; the nearest point of the net's.
    fn others(&self, who: u32, p: P2) -> f64 {
        let i = (((p[0] - self.x0) / CELL).round().max(0.0) as usize).min(self.nx - 1);
        let k = (((p[1] - self.z0) / CELL).round().max(0.0) as usize).min(self.nz - 1);
        let n = k * self.nx + i;
        self.d[usize::from(self.who[n] == who)][n] as f64
    }

    /// The distances with each corner between two of them rounded by a circle of [`FILLET`]
    /// that touches both edges.
    fn rounded(&self) -> Vec<f32> {
        /// Two roads that part more slowly than at 60 degrees have a smaller circle, down to this
        /// radius [m] where they are nearly parallel: a nose 2.5 m wide at its tip. (Chosen: the
        /// whole circle would pave a hundred metres between them.)
        const NOSE: f64 = 1.25;
        let one = |n: usize| {
            let (a, b) = (self.d[0][n] as f64, self.d[1][n] as f64);
            // (the cosine between the ways out of the two)
            let c = (0..2).map(|k| (self.out[0][n][k] * self.out[1][n][k]) as f64).sum::<f64>().max(-0.9999);
            let r = FILLET + (NOSE - FILLET) * ((-c - 0.5) / 0.5).clamp(0.0, 1.0);
            // (what is left to the circle's middle, from each edge)
            let (u, v) = (r - a, r - b);
            let none = self.out[0][n] == [0.0; 2] || self.out[1][n] == [0.0; 2];
            if none || c > 0.98 || u < c * v || v < c * u {
                return a as f32;
            }
            a.min(r - ((u * u + v * v - 2.0 * c * u * v) / (1.0 - c * c)).sqrt()) as f32
        };
        (0..self.who.len()).map(one).collect()
    }

    /// The lines where `d` is nothing, as rings with the paving on their left.
    fn rings(&self, d: &[f32]) -> Vec<Vec<P2>> {
        // (outside the net nothing is paved, so every ring closes)
        let v = |i: i64, k: i64| {
            let inner = i > 0 && k > 0 && i + 1 < self.nx as i64 && k + 1 < self.nz as i64;
            if inner { d[k as usize * self.nx + i as usize] as f64 } else { 0.25 }
        };
        // A crossing by the side of a square it lies on: (column, row, whether the side runs down).
        type Side = (i64, i64, bool);
        let place = |(i, k, down): Side| -> P2 {
            let (a, b) = (v(i, k), if down { v(i, k + 1) } else { v(i + 1, k) });
            let t = a / (a - b);
            [self.x0 + CELL * (i as f64 + if down { 0.0 } else { t }), self.z0 + CELL * (k as f64 + if down { t } else { 0.0 })]
        };
        let mut next: std::collections::BTreeMap<Side, Side> = Default::default();
        for k in 0..self.nz as i64 - 1 {
            for i in 0..self.nx as i64 - 1 {
                // The corners round the square, and the side after each.
                let corner = [v(i, k), v(i + 1, k), v(i + 1, k + 1), v(i, k + 1)];
                let paved = corner.map(|c| c < 0.0);
                if paved == [paved[0]; 4] {
                    continue;
                }
                let side: [Side; 4] = [(i, k, false), (i + 1, k, true), (i, k + 1, false), (i, k, true)];
                // Going round (clockwise seen from above), the paving is left where a side goes from
                // paved to not. The line runs to there from where it was met (from the nearer
                // one: a square with two opposite corners paved joins them when its middle is).
                let out: Vec<usize> = (0..4).filter(|s| paved[*s] && !paved[(s + 1) % 4]).collect();
                let into: Vec<usize> = (0..4).filter(|s| !paved[*s] && paved[(s + 1) % 4]).collect();
                let joined = corner.iter().sum::<f64>() < 0.0;
                for s in &out {
                    let from = if out.len() == 1 { into[0] } else if joined { (s + 1) % 4 } else { (s + 3) % 4 };
                    next.insert(side[from], side[*s]);
                }
            }
        }
        let mut out = Vec::new();
        while let Some((&from, _)) = next.first_key_value() {
            let mut ring = Vec::new();
            let mut at = from;
            while let Some(to) = next.remove(&at) {
                ring.push(place(at));
                at = to;
            }
            ring.dedup_by(|a, b| dist(*a, *b) < 1e-6);
            if ring.len() >= 3 {
                out.push(ring);
            }
        }
        out
    }
}

/// What the junctions of a frame are made of.
#[derive(Default)]
pub struct Made {
    pub junctions: Vec<Junction>,
    pub islands: Vec<Island>,
    pub paint: Vec<Paint>,
    /// The squares that lie in a junction.
    pub squares: Vec<usize>,
}

fn cm(p: P2) -> [i32; 2] {
    p.map(|v| (v * 100.0).round() as i32)
}

/// The rectangle of one meeting; None where the roads meet on a bridge or in a tunnel.
fn rectangle(m: &Meeting, roads: &[Whole]) -> Option<[f64; 4]> {
    let inner = |r: &Whole, i: usize| r.road.spans.iter().any(|s| i > s.from as usize && i < s.to as usize);
    if m.roads.iter().any(|(r, i)| inner(&roads[*r], *i)) {
        return None;
    }
    let mut b = [m.at[0], m.at[0], m.at[1], m.at[1]];
    let mut wide = 0.0f64;
    for &(r, at) in &m.roads {
        let me = &roads[r];
        wide = wide.max(me.half[0][at]).max(me.half[1][at]);
        for step in [1i64, -1] {
            // Followed while another road of the meeting is beside it.
            let mut i = at as i64;
            loop {
                i += step;
                if i < 0 || i >= me.pts.len() as i64 || (i - at as i64).abs() as f64 > FOLLOW || me.off_ground(i as usize) {
                    break;
                }
                let p = me.pts[i as usize];
                let beside = m.roads.iter().filter(|o| o.0 != r).any(|&(o, k)| {
                    let him = &roads[o];
                    let span = (i - at as i64).unsigned_abs() as usize + 12;
                    let (a, z) = (k.saturating_sub(span), (k + span).min(him.pts.len() - 1));
                    (a..z).any(|j| line::to_segment(him.pts[j], him.pts[j + 1], p) < him.half[0][j].max(him.half[1][j]) + me.half[0][i as usize].max(me.half[1][i as usize]) + 0.5)
                });
                b = [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])];
                if !beside {
                    break;
                }
            }
        }
    }
    let mut b = grown(b, wide.min(4.0) + ROUND);
    // Clear of the bridges and tunnels of its roads.
    for &(r, _) in &m.roads {
        for s in &roads[r].road.spans {
            for i in s.from as usize..=s.to as usize {
                let p = roads[r].pts[i];
                if p[0] <= b[0] || p[0] >= b[1] || p[1] <= b[2] || p[1] >= b[3] {
                    continue;
                }
                // (off the bridge, but not past the meeting itself)
                let off = |k: usize| {
                    let to = m.at[k] - p[k];
                    p[k] + to.signum() * OFF_BRIDGE.min(to.abs() - 2.0).max(0.0)
                };
                let cuts = [[off(0), b[1], b[2], b[3]], [b[0], off(0), b[2], b[3]], [b[0], b[1], off(1), b[3]], [b[0], b[1], b[2], off(1)]];
                let least = |c: &[f64; 4]| (c[1] - c[0]) * (c[3] - c[2]);
                let holds = |c: &&[f64; 4]| m.at[0] > c[0] + 1.0 && m.at[0] < c[1] - 1.0 && m.at[1] > c[2] + 1.0 && m.at[1] < c[3] - 1.0;
                b = *cuts.iter().filter(holds).max_by(|a, b| least(a).total_cmp(&least(b)))?;
            }
        }
    }
    (b[1] - b[0] > 4.0 && b[3] - b[2] > 4.0).then_some(b)
}

/// The junctions of these roads, with the squares that they run into.
pub fn junctions(roads: &[Whole], meetings: &[Meeting], squares: &[Paved], houses: &[Vec<P2>]) -> Made {
    let mut boxes: Vec<[f64; 4]> = meetings.iter().filter_map(|m| rectangle(m, roads)).collect();
    let mut near = Near::new(64.0);
    roads.iter().enumerate().for_each(|(n, r)| (0..r.pts.len() - 1).step_by(32).for_each(|i| near.add(n, line::box_of(&r.pts[i..(i + 33).min(r.pts.len())]))));
    let mut mine = Vec::new();
    for (n, s) in squares.iter().enumerate() {
        let b = line::box_of(&s.ring);
        let run_into = near.find(b).iter().any(|r| roads[*r].pts.iter().enumerate().any(|(i, p)| line::inside(&s.ring, *p) && !roads[*r].off_ground(i)));
        if run_into && b[1] - b[0] < 250.0 && b[3] - b[2] < 250.0 {
            mine.push(n);
            boxes.push(grown(b, ROUND));
        }
    }
    // Rectangles that meet are one, until none do.
    boxes.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[2].total_cmp(&b[2])));
    let mut done: Vec<[f64; 4]> = Vec::new();
    while let Some(mut b) = boxes.pop() {
        while let Some(n) = done.iter().position(|o| meet(*o, b)) {
            let o = done.swap_remove(n);
            b = [b[0].min(o[0]), b[1].max(o[1]), b[2].min(o[2]), b[3].max(o[3])];
        }
        done.push(b);
    }
    done.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[2].total_cmp(&b[2])));
    let mut built = Near::new(32.0);
    houses.iter().enumerate().for_each(|(n, h)| built.add(n, line::box_of(h)));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let parts = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(b) = done.get(n) else { break };
                let one = junction(*b, roads, &near, squares, &mine, houses, &built);
                parts.lock().unwrap().push((n, one));
            });
        }
    });
    let mut parts = parts.into_inner().unwrap();
    parts.sort_by_key(|p| p.0);
    let mut out = Made { squares: mine, ..Default::default() };
    for (_, p) in parts {
        out.junctions.extend(p.junctions);
        out.islands.extend(p.islands);
        out.paint.extend(p.paint);
    }
    out
}

fn junction(b: [f64; 4], roads: &[Whole], near: &Near, squares: &[Paved], mine: &[usize], houses: &[Vec<P2>], built: &Near) -> Made {
    let wide = grown(b, PAST);
    let mut field = Net::new(wide);
    let here: Vec<usize> = near.find(grown(wide, 10.0));
    for &r in &here {
        let me = &roads[r];
        for i in 0..me.pts.len() - 1 {
            if meet(grown(line::box_of(&me.pts[i..i + 2]), 12.0), wide) && !(me.off_ground(i) && me.off_ground(i + 1)) {
                field.road(r as u32, me, i);
            }
        }
    }
    for &s in mine.iter().filter(|s| meet(line::box_of(&squares[**s].ring), wide)) {
        field.square((roads.len() + s) as u32, &squares[s].ring);
    }
    let d = field.rounded();
    let mut out = Made::default();
    let mut rings = Vec::new();
    for r in field.rings(&d) {
        let area = line::area(&r);
        let pts: Vec<[i32; 2]> = line::simplified_ring(&r, 0.02).into_iter().map(cm).collect();
        if pts.len() < 3 {
            continue;
        }
        // (a hole's ring runs the other way round)
        let hole = area < 0.0;
        if hole && -area < ISLAND[0] {
            continue;
        }
        let edge = line::box_of(&r);
        let cut = edge[0] < wide[0] + 1.0 || edge[1] > wide[1] - 1.0 || edge[2] < wide[2] + 1.0 || edge[3] > wide[3] - 1.0;
        if hole && !cut && -area <= ISLAND[2] && !built.find(edge).iter().any(|h| houses[*h].iter().any(|p| line::inside(&r, *p))) {
            let mut pts = pts.clone();
            pts.reverse();
            if -area < ISLAND[1] {
                out.islands.push(Island { pts, kerb: 0 });
                continue;
            }
            out.islands.push(Island { pts, kerb: KERB });
        }
        rings.push(pts);
    }
    for &r in &here {
        lines(&field, r as u32, &roads[r], b, &mut out.paint);
    }
    out.junctions.push(Junction { from: cm([b[0], b[2]]), to: cm([b[1], b[3]]), rings });
    out
}

/// A road's own lines through a junction. Where another road's paving lies its centre line
/// stops, and its edge is a broken line if it goes through, none if it comes in there.
fn lines(field: &Net, who: u32, r: &Whole, b: [f64; 4], out: &mut Vec<Paint>) {
    if !r.road.marked {
        return;
    }
    /// An edge line stands this far in from the paving's edge [m].
    const IN: f64 = 0.3;
    /// This near to an end that lies on another road, a road comes in and does not go through [m].
    const COMES_IN: usize = 25;
    let ending = |i: usize| r.road.meets[0] && i < COMES_IN || r.road.meets[1] && i + COMES_IN >= r.pts.len();
    for side in [-1.0f64, 0.0, 1.0] {
        if side == 0.0 && r.road.oneway {
            continue;
        }
        let mut run: Vec<P2> = Vec::new();
        let mut kind = None;
        let mut flush = |run: &mut Vec<P2>, kind: Option<[u16; 2]>| {
            if let (Some(dash), true) = (kind, run.len() >= 2) {
                out.push(Paint { kind: paint::LINE, width: 15, dash, pts: line::simplified(run, 0.01).into_iter().map(cm).collect() });
            }
            run.clear();
        };
        for i in 0..r.pts.len() {
            let off = side * (r.half[usize::from(side > 0.0)][i] - IN);
            let p: P2 = std::array::from_fn(|k| r.pts[i][k] + r.normals[i][k] * off);
            let here = p[0] >= b[0] && p[0] <= b[1] && p[1] >= b[2] && p[1] <= b[3] && !r.off_ground(i);
            // (a road that only ends here is on one side of the centre line: it does not cross it)
            let crossed = match side == 0.0 {
                true => [-1.0, 1.0].iter().all(|o| field.others(who, std::array::from_fn(|k| p[k] + r.normals[i][k] * o)) < -0.3),
                false => field.others(who, p) < -0.3,
            };
            let want = match (here, crossed) {
                (false, _) => None,
                (true, false) if side == 0.0 => Some([450, 1200]),
                (true, false) => Some([0, 0]),
                (true, true) if side == 0.0 || ending(i) => None,
                (true, true) => Some([100, 200]),
            };
            if want != kind {
                flush(&mut run, kind);
                kind = want;
            }
            if want.is_some() {
                run.push(p);
            }
        }
        flush(&mut run, kind);
    }
}

/// Stop and give-way lines and zebra crossings at the map's points for them.
pub fn across(points: &[Feature], roads: &[Whole]) -> Vec<Paint> {
    let mut near = Near::new(32.0);
    roads.iter().enumerate().for_each(|(n, r)| (0..r.pts.len() - 1).step_by(16).for_each(|i| near.add(n, line::box_of(&r.pts[i..(i + 17).min(r.pts.len())]))));
    let mut out = Vec::new();
    let mut zebras: Vec<(usize, usize)> = Vec::new();
    for f in points.iter().filter(|f| f.shape() == crate::map::Shape::Node) {
        let p = f.lines[0][0];
        let kind = match f.tag("highway") {
            Some("stop") => paint::STOP,
            Some("give_way") => paint::GIVE_WAY,
            Some("crossing") if !f.is("crossing", &["unmarked", "no", "informal"]) && !f.is("crossing:markings", &["no"]) => paint::ZEBRA,
            _ => continue,
        };
        let around = near.find(grown([p[0], p[0], p[1], p[1]], 3.0));
        let at = around.iter().flat_map(|r| (0..roads[*r].pts.len()).map(move |i| (*r, i))).map(|(r, i)| (dist(roads[r].pts[i], p), r, i)).min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, r, i)) = at.filter(|a| a.0 < 2.5) else { continue };
        let me = &roads[r];
        let spot = |i: usize, off: f64| -> P2 { std::array::from_fn(|k| me.pts[i][k] + me.normals[i][k] * off) };
        if me.off_ground(i) {
            continue;
        }
        if kind == paint::ZEBRA {
            if zebras.iter().any(|z| z.0 == r && z.1.abs_diff(i) < 6) {
                continue;
            }
            zebras.push((r, i));
            // Whole bars of half a metre, a metre apart, in the middle of the road.
            let (l, w) = (me.half[0][i] - 0.3, me.half[1][i] - 0.3);
            let bars = ((l + w + 0.5).floor()).max(1.0);
            let from = 0.5 * (w - l) - 0.5 * (bars - 0.5);
            out.push(Paint { kind, width: if me.road.class == class::STREET { 250 } else { 300 }, dash: [50, 100], pts: vec![cm(spot(i, from)), cm(spot(i, from + bars - 0.5))] });
            continue;
        }
        // Towards the nearer end unless the map says which way, up to the other road's edge.
        let forward = match f.tag("direction") {
            Some("forward") if me.road.oneway => true,
            _ => me.road.oneway || i * 2 > me.pts.len(),
        };
        let mut k = i;
        let edge = loop {
            let q = me.pts[k];
            let other = around.iter().filter(|o| **o != r).any(|o| (0..roads[*o].pts.len() - 1).any(|j| line::to_segment(roads[*o].pts[j], roads[*o].pts[j + 1], q) < roads[*o].half[0][j].max(roads[*o].half[1][j]) + 0.6));
            if other {
                break Some(k);
            }
            k = match forward {
                true if k + 1 < me.pts.len() && k - i < 40 => k + 1,
                false if k > 0 && i - k < 40 => k - 1,
                _ => break None,
            };
        };
        let Some(k) = edge else { continue };
        let (a, b) = match (me.road.oneway, forward) {
            (true, _) => (-me.half[0][k] + 0.3, me.half[1][k] - 0.3),
            (_, true) => (0.15, me.half[1][k] - 0.3),
            _ => (-me.half[0][k] + 0.3, -0.15),
        };
        let mut pts = vec![cm(spot(k, a)), cm(spot(k, b))];
        if forward {
            pts.reverse();
        }
        let (width, dash) = if kind == paint::STOP { (50, [0, 0]) } else { (60, [50, 80]) };
        out.push(Paint { kind, width, dash, pts });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use m7_osm_format::{over, Road, Span};

    fn road(from: P2, to: P2, half: f64) -> Whole {
        let n = dist(from, to).round() as usize;
        let pts = line::resample(&[from, to], n);
        Whole {
            road: Road { marked: true, count: n as u32 + 1, ..Default::default() },
            normals: line::normals(&pts),
            half: [vec![half; n + 1], vec![half; n + 1]],
            bbox: line::box_of(&pts),
            pts,
        }
    }

    fn cross() -> Vec<Whole> {
        let mut side = road([0.0, 0.0], [0.0, 60.0], 2.0);
        side.road.meets = [true, false];
        vec![road([-60.0, 0.0], [60.0, 0.0], 3.0), side]
    }

    fn meeting() -> Vec<Meeting> {
        vec![Meeting { at: [0.0, 0.0], roads: vec![(0, 60), (1, 0)] }]
    }

    fn paved(m: &Made, p: P2) -> bool {
        m.junctions.iter().flat_map(|j| &j.rings).fold(false, |on, r| on ^ line::inside(&r.iter().map(|q| q.map(|v| v as f64 / 100.0)).collect::<Vec<_>>(), p))
    }

    #[test]
    fn the_paving_is_the_roads_with_their_corners_rounded() {
        let m = junctions(&cross(), &meeting(), &[], &[]);
        assert_eq!((m.junctions.len(), m.islands.len(), m.junctions[0].rings.len()), (1, 0, 1));
        // Straight on, the edge is the road's own.
        for x in [-9.0, -4.0, 0.0, 6.0] {
            assert!(paved(&m, [x, -2.95]) && !paved(&m, [x, -3.05]), "at {x}");
        }
        assert!(paved(&m, [1.95, 10.0]) && !paved(&m, [2.05, 10.0]));
        // In the corner: a quarter of a circle of 2.5 m touches both edges, so the edge is
        // that much of its diagonal in from the corner itself.
        let off = FILLET - FILLET / 2f64.sqrt();
        let on = |d: f64| paved(&m, [2.0 + d, 3.0 + d]);
        assert!(on(off - 0.06) && !on(off + 0.06));
        assert!(line::area(&m.junctions[0].rings[0].iter().map(|q| q.map(|v| v as f64)).collect::<Vec<_>>()) > 0.0);
    }

    #[test]
    fn two_roads_that_part_slowly_leave_a_smooth_nose() {
        let mut r = vec![road([-60.0, 0.0], [60.0, 0.0], 3.0), road([-60.0, 0.0], [57.0, 20.0], 3.0)];
        r[1].road.meets = [true, false];
        let m = junctions(&r, &[Meeting { at: [-60.0, 0.0], roads: vec![(0, 0), (1, 0)] }], &[], &[]);
        let ring = &m.junctions[0].rings[0];
        // No tooth: the outline turns little by little (a net's step is half a metre).
        let mut sharp = 0;
        for w in ring.windows(3) {
            let d = [[w[1][0] - w[0][0], w[1][1] - w[0][1]], [w[2][0] - w[1][0], w[2][1] - w[1][1]]].map(|v| v.map(|c| c as f64));
            let l = d.map(|v| v[0].hypot(v[1]));
            let near = w[1][0] > -5000 && (w[1][0] as f64) < 100.0 * m.junctions[0].to[0] as f64 / 100.0 - 100.0;
            if near && d[0][0] * d[1][0] + d[0][1] * d[1][1] < 0.5 * l[0] * l[1] {
                sharp += 1;
            }
        }
        assert_eq!(sharp, 0, "{ring:?}");
    }

    #[test]
    fn a_road_that_comes_in_aslant_leaves_the_far_edge_as_it_is() {
        let mut r = vec![road([-60.0, 0.0], [60.0, 0.0], 2.0), road([0.0, 0.0], [50.0, 40.0], 2.8)];
        r[1].road.meets = [true, false];
        let m = junctions(&r, &meeting(), &[], &[]);
        for x in [-4.0, -2.0, -1.0, 0.0, 1.0, 3.0] {
            assert!(!paved(&m, [x, -2.35]), "at {x}");
        }
    }

    #[test]
    fn a_road_that_goes_on_as_another_has_no_bulge() {
        let mut r = vec![road([-60.0, 0.0], [0.0, 0.0], 3.0), road([0.0, 0.0], [60.0, 0.0], 3.0)];
        r[0].road.meets = [false, true];
        r[1].road.meets = [true, false];
        let m = junctions(&r, &[Meeting { at: [0.0, 0.0], roads: vec![(0, 60), (1, 0)] }], &[], &[]);
        for x in [-1.0, -0.4, 0.0, 0.3, 1.2] {
            assert!(paved(&m, [x, 2.95]) && !paved(&m, [x, 3.05]), "at {x}");
        }
    }

    #[test]
    fn unpaved_ground_the_roads_go_round_is_an_island() {
        // Three slips round a triangle.
        let r = vec![road([0.0, 0.0], [30.0, 0.0], 2.0), road([30.0, 0.0], [15.0, 26.0], 2.0), road([15.0, 26.0], [0.0, 0.0], 2.0)];
        let at = |p: P2, a: usize, b: usize| Meeting { at: p, roads: vec![(a, if a == 0 && p[0] > 1.0 { 30 } else { 0 }), (b, 0)] };
        let mut m = vec![at([30.0, 0.0], 0, 1), at([15.0, 26.0], 1, 2), at([0.0, 0.0], 0, 2)];
        m[1].roads[0].1 = 30;
        m[2].roads[1].1 = 30;
        let made = junctions(&r, &m, &[], &[]);
        assert_eq!((made.junctions.len(), made.islands.len()), (1, 1));
        assert_eq!(made.islands[0].kerb, KERB);
        assert!(!paved(&made, [15.0, 9.0]) && paved(&made, [15.0, 0.0]));
        let house = vec![[14.0, 8.0], [14.0, 10.0], [16.0, 10.0], [16.0, 8.0]];
        assert!(junctions(&r, &m, &[], &[house]).islands.is_empty(), "a block with a house");
    }

    #[test]
    fn a_junction_keeps_off_a_bridge() {
        let mut r = cross();
        r[0].road.spans = vec![Span { kind: over::BRIDGE, from: 70, to: 100, name: String::new() }];
        let m = junctions(&r, &meeting(), &[], &[]);
        assert!(m.junctions[0].to[0] <= 1000 - 200 && m.junctions[0].to[0] > 0);
        r[0].road.spans[0].from = 30;
        assert!(junctions(&r, &meeting(), &[], &[]).junctions.is_empty(), "a meeting on the bridge");
    }

    #[test]
    fn a_road_s_lines_stop_where_another_comes_in() {
        let m = junctions(&cross(), &meeting(), &[], &[]);
        // The centre line runs through, one edge line too, the other is broken at the mouth.
        let along: Vec<&Paint> = m.paint.iter().filter(|p| p.pts.iter().all(|q| q[1].abs() < 290)).collect();
        assert_eq!(along.iter().filter(|p| p.dash == [450, 1200]).count(), 1);
        assert_eq!(along.iter().filter(|p| p.dash == [100, 200]).count(), 1);
        assert_eq!(along.iter().filter(|p| p.dash == [0, 0]).count(), 3);
    }
}
