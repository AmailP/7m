//! The roads: the map's lines and widths laid on the ground, their bridges, tunnels, and the
//! surfaces where they meet.

use super::land::Land;
use super::plan::{bounds, dist, fill, rings, to_piece, Win, P2};
use crate::format::{cut, flags, paint, surf, wall, Line3, Paint, Patch, Road, RoadKind, RoadPiece, RoadSample, StructKind, Structure, Wall};
use m7_osm_format::{class, over, surface, Brick, Junction, Span};
use std::collections::HashMap;

/// The mean of the ground this far each way along the road, taken twice, is the road's
/// height [m]. (Measured in the town brick: half its stations then lie within 5 cm of the
/// profiles baked before, and the bends felt at 50 km/h are the same.)
const EVEN: usize = 10;
/// How far past the map's ends of a bridge its deck may still stand clear of the ground [m]
/// (the map's ends are a few metres off in places), and what clear is [m].
const PAST_END: usize = 25;
const CLEAR: f64 = 0.3;
/// A deck the map does not have: at least this long [m], and both its ends this near to the
/// ground's own height just past them [m].
const FOUND: usize = 8;
const MEETS: f64 = 1.0;
/// A bridge with less than this under it everywhere is a road on the ground [m] (the deck
/// alone is 1.2 m thick).
const UNDER: f64 = 1.0;
/// Between two piers [m], and the least height under a deck for one [m] (estimates).
const PIERS: f64 = 25.0;
const PIER: f64 = 3.0;
const PARAPET: f64 = 1.0;
const BORE: f64 = 5.0;
/// Crossfall each way of a straight road and of a street, and the steepest bank of a bend.
const CROWN: f64 = 0.025;
const STREET_CROWN: f64 = 0.02;
const BANK: f64 = 0.07;
/// The nodes of a junction's surface [m], and how far inside its rectangle it blends into
/// the roads' own surfaces [m].
const PATCH: f64 = 0.5;
const BLEND: f64 = 6.0;
/// Beyond the paving a junction's surface goes over to the ground within this [m].
const FADE: f64 = 6.0;

/// A road's height and what is not on the ground of it: (kind, first and last point, name).
struct Profile {
    y: Vec<f64>,
    over: Vec<(u8, usize, usize, String)>,
}

/// Every road piece laid out, and where its points are.
pub struct Roads {
    pub roads: Vec<Road>,
    pub pieces: Vec<RoadPiece>,
    pub structures: Vec<Structure>,
    /// Per road, whether a point is on a bridge or in a tunnel.
    pub off_ground: Vec<Vec<bool>>,
    near: HashMap<(i32, i32), Vec<(u32, u32)>>,
}

/// The side of the squares the roads' points are found by [m].
const SQUARE: f64 = 16.0;

fn square(p: P2) -> (i32, i32) {
    ((p[0] / SQUARE).floor() as i32, (p[1] / SQUARE).floor() as i32)
}

/// The roads' points round a junction, by small squares in one table: thousands of nodes ask for
/// the one nearest to them.
struct Close {
    from: P2,
    n: [i32; 2],
    squares: Vec<Vec<(u32, u32, P2)>>,
}

impl Close {
    const SIDE: f64 = 4.0;

    /// The points up to `SQUARE` round box `b`; none at all where no road there has a kerb.
    fn new(roads: &Roads, b: [f64; 4]) -> Close {
        let b = crate::world::grow(b, SQUARE);
        let n = [b[1] - b[0], b[3] - b[2]].map(|l| (l / Self::SIDE).ceil() as i32);
        let mut out = Close { from: [b[0], b[2]], n, squares: vec![Vec::new(); (n[0] * n[1]) as usize] };
        let (lo, hi) = (square([b[0], b[2]]), square([b[1], b[3]]));
        let mut kerbs = false;
        for q in (lo.0..=hi.0).flat_map(|a| (lo.1..=hi.1).map(move |c| (a, c))) {
            for &(r, i) in roads.near.get(&q).into_iter().flatten() {
                let s = &roads.roads[r as usize].samples[i as usize];
                let [u, v] = out.square(s.p);
                if (0..n[0]).contains(&u) && (0..n[1]).contains(&v) {
                    kerbs |= s.kerb[0] > 0.0 || s.kerb[1] > 0.0;
                    out.squares[(v * n[0] + u) as usize].push((r, i, s.p));
                }
            }
        }
        if !kerbs {
            out.n = [0, 0];
        }
        out
    }

    fn square(&self, p: P2) -> [i32; 2] {
        [0, 1].map(|d| ((p[d] - self.from[d]) / Self::SIDE).floor() as i32)
    }

    /// The road and its point nearest `p`, within `SQUARE`.
    fn nearest(&self, p: P2) -> Option<(usize, usize)> {
        let [u, v] = self.square(p);
        let mut best = (SQUARE, None);
        // (ring after ring of squares: a point of ring `k` is at least k - 1 sides away)
        for k in 0..=(SQUARE / Self::SIDE) as i32 {
            if self.n[0] == 0 || best.0 <= (k - 1) as f64 * Self::SIDE {
                break;
            }
            for z in (v - k).max(0)..=(v + k).min(self.n[1] - 1) {
                let step = if (z - v).abs() == k { 1 } else { 2 * k as usize };
                for x in (u - k..=u + k).step_by(step).filter(|x| (0..self.n[0]).contains(x)) {
                    for &(r, i, q) in &self.squares[(z * self.n[0] + x) as usize] {
                        let d = dist(q, p);
                        if d < best.0 {
                            best = (d, Some((r as usize, i as usize)));
                        }
                    }
                }
            }
        }
        best.1
    }
}

/// Each value the mean of those up to `r` places from it (as many each way as there are
/// both ways, so an end keeps its own).
fn even(v: &[f64], r: usize) -> Vec<f64> {
    let mut sum = vec![0.0; v.len() + 1];
    for (i, x) in v.iter().enumerate() {
        sum[i + 1] = sum[i] + x;
    }
    (0..v.len())
        .map(|i| {
            let r = r.min(i).min(v.len() - 1 - i);
            (sum[i + r + 1] - sum[i - r]) / (2 * r + 1) as f64
        })
        .collect()
}

/// Values where there are none: straight between those there are, the ends held.
fn filled(v: &mut [f64]) {
    let known: Vec<usize> = (0..v.len()).filter(|&i| v[i].is_finite()).collect();
    let (Some(&a), Some(&b)) = (known.first(), known.last()) else {
        v.fill(0.0);
        return;
    };
    let (first, last) = (v[a], v[b]);
    v[..a].fill(first);
    v[b..].fill(last);
    for w in known.windows(2) {
        let (y0, y1) = (v[w[0]], v[w[1]]);
        for i in w[0] + 1..w[1] {
            v[i] = y0 + (y1 - y0) * (i - w[0]) as f64 / (w[1] - w[0]) as f64;
        }
    }
}

fn profile(pts: &[P2], first: usize, spans: &[Span], land: &Land) -> Profile {
    let n = pts.len();
    let mut y: Vec<f64> = pts.iter().map(|p| land.at(*p)).collect();
    filled(&mut y);
    let deck: Vec<Option<f64>> = pts.iter().map(|p| land.flat(*p)).collect();
    let stands_clear = |i: usize| deck[i].is_some_and(|d| d - y[i] > CLEAR);
    let mut found = Vec::new();
    let mut taken = vec![false; n];
    for s in spans {
        let (a, b) = (s.from as i64 - first as i64, s.to as i64 - first as i64);
        if b <= 0 || a >= n as i64 - 1 {
            continue;
        }
        let (mut a, mut b) = (a.max(0) as usize, b.min(n as i64 - 1) as usize);
        if s.kind == over::BRIDGE {
            let (a0, b0) = (a, b);
            while a > 0 && a0 - a < PAST_END && stands_clear(a - 1) {
                a -= 1;
            }
            while b + 1 < n && b - b0 < PAST_END && stands_clear(b + 1) {
                b += 1;
            }
        }
        taken[a..=b].fill(true);
        found.push((s.kind, a, b, s.name.clone()));
    }
    // A deck the lidar shows where the road's line has no bridge: flat, clear of the ground,
    // and joined to it at both ends (a roof over a street is not).
    let mut i = 0;
    while i < n {
        if taken[i] || !deck[i].is_some_and(|d| d - y[i] > UNDER) {
            i += 1;
            continue;
        }
        let j = (i..n).find(|&j| taken[j] || !stands_clear(j)).unwrap_or(n);
        if i > 0 && j < n && j - i >= FOUND {
            let lands = |at: usize, step: i64| {
                let level = deck[at].unwrap();
                (1..=12i64).map(|k| at as i64 + step * k).take_while(|q| *q >= 0 && *q < n as i64).any(|q| (y[q as usize] - level).abs() < MEETS)
            };
            if lands(i, -1) && lands(j - 1, 1) {
                taken[i..j].fill(true);
                found.push((over::BRIDGE, i, j - 1, String::new()));
            }
        }
        i = j;
    }
    let ground = y.clone();
    for (kind, a, b, _) in &found {
        let (a, b) = (*a, *b);
        // (just past the ends, a little in, so that the edge of the cutting or the bank is not
        // taken for the road)
        let past = |v: [i64; 3]| {
            let v: Vec<f64> = v.iter().filter(|q| **q >= 0 && **q < n as i64).map(|q| ground[*q as usize]).collect();
            (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
        };
        let (a_, b_) = (a as i64, b as i64);
        let start = past([a_ - 1, a_ - 2, a_ - 3]);
        let end = past([b_ + 1, b_ + 2, b_ + 3]);
        y[a..=b].fill(f64::NAN);
        let seen = (a..=b).filter(|&i| deck[i].is_some()).count();
        if *kind == over::BRIDGE && 5 * seen >= 3 * (b - a + 1) {
            (a..=b).for_each(|i| y[i] = deck[i].unwrap_or(f64::NAN));
        } else {
            y[a] = start.or(end).unwrap_or(ground[a]);
            y[b] = end.or(start).unwrap_or(ground[b]);
        }
    }
    filled(&mut y);
    let y = even(&even(&y, EVEN), EVEN);
    found.sort_by_key(|f| f.1);
    // A bridge with nothing under it is the road on its bank.
    found.retain(|(kind, a, b, _)| *b > *a + 1 && (*kind != over::BRIDGE || (*a..=*b).any(|i| y[i] - ground[i] > UNDER)));
    Profile { y, over: found }
}

/// Crown and bank of a road from how it bends (per metre, to the right positive): banked
/// towards the inside of bends tighter than 600 m, wholly from 250 m.
fn crossfall(bend: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let (mut crown, mut bank) = (Vec::new(), Vec::new());
    for k in bend {
        let a = k.abs();
        let t = ((a - 1.0 / 600.0) / (1.0 / 250.0 - 1.0 / 600.0)).clamp(0.0, 1.0);
        let w = t * t * (3.0 - 2.0 * t);
        crown.push(CROWN * (1.0 - w));
        bank.push(-k.signum() * w * (0.025 + 7.0 * a).min(BANK));
    }
    let turn = |v: Vec<f64>| even(&even(&v, 13), 13);
    (turn(crown), turn(bank))
}

pub fn name_of(kind: u8) -> StructKind {
    if kind == over::TUNNEL { StructKind::Tunnel } else { StructKind::Bridge }
}

impl Roads {
    pub fn new(map: &Brick, land: &Land) -> Roads {
        let mut out = Roads { roads: Vec::new(), pieces: Vec::new(), structures: Vec::new(), off_ground: Vec::new(), near: HashMap::new() };
        for r in map.roads.iter().filter(|r| r.pts.len() >= 2 && r.count >= 2) {
            let ri = out.roads.len();
            let pts: Vec<P2> = r.pts.iter().map(|p| p.map(|v| v as f64 * 0.001)).collect();
            let n = pts.len();
            let ds = r.length as f64 * 0.001 / (r.count - 1) as f64;
            let ahead: Vec<P2> = (0..n)
                .map(|i| {
                    let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)]);
                    let l = dist(a, b).max(1e-9);
                    [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
                })
                .collect();
            let Profile { y, over: spans } = profile(&pts, r.first as usize, &r.spans, land);
            let street = r.class == class::STREET;
            let bend: Vec<f64> = (0..n)
                .map(|i| {
                    let (a, b) = (ahead[i.saturating_sub(2)], ahead[(i + 2).min(n - 1)]);
                    (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]) / (((i + 2).min(n - 1) - i.saturating_sub(2)) as f64 * ds)
                })
                .collect();
            let bend = even(&bend, 3);
            let (crown, bank) = if street { (vec![STREET_CROWN; n], vec![0.0; n]) } else { crossfall(&bend) };
            let mut flag = vec![0u8; n];
            for i in 0..n {
                if !r.marked {
                    flag[i] |= flags::NO_CENTRE | flags::NO_EDGE;
                }
                if r.oneway || r.lanes < 2 {
                    flag[i] |= flags::NO_CENTRE;
                }
                // (no overtaking where a bend hides the road ahead)
                if bend[i].abs() > 1.0 / 250.0 {
                    flag[i.saturating_sub(30)..(i + 30).min(n)].iter_mut().for_each(|f| *f |= flags::SOLID_CENTRE);
                }
            }
            let (whole_start, whole_end) = (r.first == 0, r.first as usize + n >= r.count as usize);
            if whole_start && r.meets[0] {
                flag[0] |= flags::ATTACHED;
            }
            if whole_end && r.meets[1] {
                flag[n - 1] |= flags::ATTACHED;
            }
            let mut off = vec![false; n];
            spans.iter().for_each(|(_, a, b, _)| off[*a..=*b].fill(true));
            let cm = |v: &[u16], i: usize| v[i] as f64 * 0.01;
            let samples: Vec<RoadSample> = (0..n)
                .map(|i| RoadSample {
                    s: (r.first as usize + i) as f64 * ds,
                    p: pts[i],
                    n: [-ahead[i][1], ahead[i][0]],
                    y: y[i],
                    dy: (y[(i + 1).min(n - 1)] - y[i.saturating_sub(1)]) / (((i + 1).min(n - 1) - i.saturating_sub(1)) as f64 * ds),
                    hw: [cm(&r.left, i), cm(&r.right, i)],
                    verge: if off[i] { (r.verge as f64 * 0.01).min(0.3) } else { r.verge as f64 * 0.01 },
                    crown: crown[i],
                    slope: bank[i],
                    median: 0.0,
                    flags: flag[i],
                    kerb: [r.walk_left[i], r.walk_right[i]].map(|v| v as f64 * 0.01),
                    surf: match r.surface[i] {
                        surface::STONE => surf::STONE,
                        surface::GRAVEL => surf::GRAVEL,
                        _ => surf::ASPHALT,
                    },
                })
                .collect();
            for (kind, a, b, name) in spans {
                let half = [0, 1].map(|k| samples[a..=b].iter().map(|s| s.hw[k] + s.verge.max(s.kerb[k])).fold(0.0, f64::max) + if kind == over::BRIDGE { 0.35 } else { 0.7 });
                let kind = name_of(kind);
                out.structures.push(Structure { kind, road: ri as u32, s: [samples[a].s, samples[b].s], half, height: if kind == StructKind::Tunnel { BORE } else { PARAPET }, piers: Vec::new(), name });
            }
            for (i, p) in pts.iter().enumerate() {
                out.near.entry(square(*p)).or_default().push((ri as u32, i as u32));
            }
            let kind = match r.class {
                class::MOTORWAY | class::MAIN => RoadKind::Main,
                class::ROAD => RoadKind::Side,
                class::LINK => RoadKind::Link,
                _ => RoadKind::Street,
            };
            out.pieces.push(RoadPiece {
                id: r.key,
                cut: if whole_start { 0 } else { cut::FIRST } | if whole_end { 0 } else { cut::LAST },
                first: r.first,
                s0: 0.0,
                s1: r.length as f64 * 0.001,
                half: r.widest as f64 * 0.01,
                ds0: ds,
            });
            out.off_ground.push(off);
            out.roads.push(Road { name: r.name.clone(), kind, osm: r.ways.clone(), lanes: r.lanes, oneway: r.oneway, samples });
        }
        out.stand_piers(land);
        out
    }

    /// The road points near `p`: road, point, distance.
    fn around(&self, p: P2) -> impl Iterator<Item = (usize, usize, f64)> + '_ {
        let q = square(p);
        (-1..=1).flat_map(move |a| (-1..=1).map(move |b| (q.0 + a, q.1 + b))).filter_map(|q| self.near.get(&q)).flatten().map(move |&(r, i)| {
            let (r, i) = (r as usize, i as usize);
            (r, i, dist(self.roads[r].samples[i].p, p))
        })
    }

    /// How far `p` lies outside the nearest road with its verge or pavement [m] (inside:
    /// negative; 16 m and more: 16), those `left_out` apart.
    pub fn gap(&self, p: P2, left_out: impl Fn(usize, usize) -> bool) -> f64 {
        let form = |r: usize, i: usize| {
            let s = &self.roads[r].samples[i];
            let k = ((p[0] - s.p[0]) * s.n[0] + (p[1] - s.p[1]) * s.n[1] >= 0.0) as usize;
            s.hw[k] + s.verge.max(s.kerb[k])
        };
        self.around(p).filter(|(r, i, _)| !left_out(*r, *i)).map(|(r, i, d)| d - form(r, i)).fold(SQUARE, f64::min)
    }

    /// Whether a road's point is in a tunnel.
    pub fn bored(&self, road: usize, i: usize) -> bool {
        let s = self.roads[road].samples[i].s;
        self.off_ground[road][i] && self.structures.iter().any(|t| t.road as usize == road && t.kind == StructKind::Tunnel && s >= t.s[0] - 1e-6 && s <= t.s[1] + 1e-6)
    }

    /// The road point nearest `p`, within 16 m.
    pub fn nearest(&self, p: P2) -> Option<(usize, usize, f64)> {
        self.around(p).min_by(|a, b| a.2.total_cmp(&b.2))
    }

    /// Piers under the long decks, none on a road below.
    fn stand_piers(&mut self, land: &Land) {
        for k in 0..self.structures.len() {
            let st = &self.structures[k];
            let len = st.s[1] - st.s[0];
            if st.kind != StructKind::Bridge || len < 1.2 * PIERS {
                continue;
            }
            let own = st.road as usize;
            let n = (len / PIERS).ceil();
            let ss = &self.roads[own].samples;
            let piers = (1..n as usize)
                .map(|j| st.s[0] + len * j as f64 / n)
                .filter(|s| {
                    let q = &ss[ss.partition_point(|q| q.s < *s).min(ss.len() - 1)];
                    let g = land.at(q.p);
                    g.is_finite() && q.y - g > PIER && self.gap(q.p, |r, i| r == own || self.off_ground[r][i]) > 1.0
                })
                .collect();
            self.structures[k].piers = piers;
        }
    }

    /// The parapets of the bridges and the side walls of the tunnels.
    pub fn walls(&self) -> Vec<Wall> {
        let mut out = Vec::new();
        for st in &self.structures {
            let ss = &self.roads[st.road as usize].samples;
            let (kind, inset, thick) = if st.kind == StructKind::Tunnel { (wall::BORE, -0.25, 0.5) } else { (wall::PARAPET, 0.15, 0.3) };
            let on: Vec<&RoadSample> = ss.iter().filter(|s| s.s >= st.s[0] - 1e-6 && s.s <= st.s[1] + 1e-6).collect();
            let some: Vec<&RoadSample> = on.iter().enumerate().filter(|(i, _)| i % 2 == 0 || i + 1 == on.len()).map(|(_, s)| *s).collect();
            for (k, side) in [(0, -1.0), (1, 1.0)] {
                let d = side * (st.half[k] - inset);
                let pts = some.iter().map(|s| [s.p[0] + d * s.n[0], s.p[1] + d * s.n[1]]).collect();
                let foot: Vec<f64> = some.iter().map(|s| s.y - s.crown * d.abs() + s.slope * d).collect();
                let top = foot.iter().map(|f| f + st.height).collect();
                out.push(Wall { pts, foot, top, thick, kind });
            }
        }
        out
    }

    /// Guard rails where the ground falls more than 1.5 m within 4 m of a road's edge (not
    /// along streets), none across a road's mouth or a junction.
    pub fn rails(&self, land: &Land, junctions: &[Junction]) -> Vec<Line3> {
        let mut out = Vec::new();
        let within = |p: P2| junctions.iter().any(|j| (0..2).all(|d| p[d] >= j.from[d] as f64 * 0.01 && p[d] <= j.to[d] as f64 * 0.01));
        for (ri, r) in self.roads.iter().enumerate().filter(|(_, r)| r.kind != RoadKind::Street) {
            for (k, side) in [(0, -1.0), (1, 1.0)] {
                let at = |s: &RoadSample, d: f64| [s.p[0] + side * d * s.n[0], s.p[1] + side * d * s.n[1]];
                let free: Vec<bool> = r.samples.iter().enumerate().map(|(i, s)| !self.off_ground[ri][i] && !within(s.p) && self.gap(at(s, s.hw[k] + 0.4), |q, _| q == ri) > 0.3).collect();
                let falls: Vec<usize> = (0..free.len()).filter(|&i| free[i] && r.samples[i].y - land.at(at(&r.samples[i], r.samples[i].hw[k] + r.samples[i].verge + 4.0)) > 1.5).collect();
                // (gaps up to 12 m closed, runs under 16 m left out, 4 m more at each end)
                for run in falls.chunk_by(|a, b| b - a <= 12).filter(|r| r[r.len() - 1] - r[0] >= 16) {
                    let (a, b) = (run[0].saturating_sub(4), (run[run.len() - 1] + 4).min(free.len() - 1));
                    for part in (a..=b).collect::<Vec<_>>().split(|&i| !free[i]).filter(|p| p.len() >= 8) {
                        let pts = part.iter().map(|&i| {
                            let s = &r.samples[i];
                            let d = s.hw[k] + 0.4;
                            let p = at(s, d);
                            [p[0], s.y - s.crown * d + side * s.slope * d, p[1]]
                        });
                        out.push(Line3 { pts: pts.collect() });
                    }
                }
            }
        }
        out
    }

    /// Where roads meet: one surface, at the roads' own heights weighed by how near each
    /// passes, going over to the ground beyond the paving. `edge`: the box no surface leaves.
    pub fn patch(&self, j: &Junction, land: &Land, edge: [f64; 4]) -> Option<(Patch, Vec<Paint>)> {
        let mut b = [j.from[0], j.to[0], j.from[1], j.to[1]].map(|v| v as f64 * 0.01);
        // (cut by whole nodes: the nodes left are the same in every brick)
        for d in 0..2 {
            let (lo, hi) = (2 * d, 2 * d + 1);
            b[lo] += ((edge[lo] - b[lo]) / PATCH).ceil().max(0.0) * PATCH;
            b[hi] = b[hi].min(edge[hi]);
        }
        let (nx, nz) = (((b[1] - b[0]) / PATCH).ceil() as i64 + 1, ((b[3] - b[2]) / PATCH).ceil() as i64 + 1);
        if b[1] <= b[0] || b[3] <= b[2] || nx < 4 || nz < 4 {
            return None;
        }
        let (nx, nz) = (nx as usize, nz as usize);
        let place = |i: usize, k: usize| [b[0] + i as f64 * PATCH, b[2] + k as f64 * PATCH];
        // The distance to the paving's edge.
        const MOST: f64 = 6.35;
        let edges: Vec<Vec<P2>> = rings(&j.rings).into_iter().map(|r| r.into_iter().map(|p| [p[0] - b[0], p[1] - b[2]]).collect()).collect();
        let mut sdf = vec![MOST as f32; nx * nz];
        let w = Win { i0: 0, k0: 0, ni: nx, nk: nz, cell: PATCH, off: 0.0 };
        for r in &edges {
            for i in 0..r.len() {
                let (p, q) = (r[i], r[(i + 1) % r.len()]);
                let e = bounds([&p, &q]);
                let lo = |v: f64| ((v - MOST) / PATCH).ceil().max(0.0) as usize;
                let hi = |v: f64, n: usize| ((v + MOST) / PATCH).floor().min(n as f64 - 1.0);
                if hi(e[1], nx) < 0.0 || hi(e[3], nz) < 0.0 {
                    continue;
                }
                for k in lo(e[2])..=hi(e[3], nz) as usize {
                    for i in lo(e[0])..=hi(e[1], nx) as usize {
                        let d = to_piece([i as f64 * PATCH, k as f64 * PATCH], p, q) as f32;
                        sdf[k * nx + i] = sdf[k * nx + i].min(d);
                    }
                }
            }
        }
        fill(&edges, &w, |n| sdf[n] = -sdf[n]);
        // The roads' heights on nodes 1 m apart.
        let (cx, cz) = (nx / 2 + 2, nz / 2 + 2);
        let (mut sum, mut all) = (vec![0.0f64; cx * cz], vec![0.0f64; cx * cz]);
        for (ri, r) in self.roads.iter().enumerate() {
            for (i, s) in r.samples.iter().enumerate() {
                let reach = s.hw[0].max(s.hw[1]) + 6.0;
                let (u, v) = (s.p[0] - b[0], s.p[1] - b[2]);
                if self.off_ground[ri][i] || u < -reach || v < -reach || u > cx as f64 + reach || v > cz as f64 + reach {
                    continue;
                }
                for k in (v - reach).ceil().max(0.0) as usize..=(v + reach).floor().clamp(0.0, cz as f64 - 1.0) as usize {
                    for i in (u - reach).ceil().max(0.0) as usize..=(u + reach).floor().clamp(0.0, cx as f64 - 1.0) as usize {
                        let d2 = (i as f64 - u).powi(2) + (k as f64 - v).powi(2);
                        let near = (1.0 - d2 / (reach * reach)).max(0.0);
                        let w = near.powi(4) / (0.25 + d2);
                        sum[k * cx + i] += w * s.y;
                        all[k * cx + i] += w;
                    }
                }
            }
        }
        let (mut h, mut kerb) = (vec![0f32; nx * nz], vec![0f32; nx * nz]);
        let close = Close::new(self, [b[0], b[0] + nx as f64 * PATCH, b[2], b[2] + nz as f64 * PATCH]);
        for k in 0..nz {
            for i in 0..nx {
                let n = k * nx + i;
                let p = place(i, k);
                let ground = land.at(p);
                let (mut y, mut w) = (0.0, 0.0);
                let (a, c) = (i as f64 * 0.5, k as f64 * 0.5);
                for (di, dk) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let m = (c as usize + dk) * cx + a as usize + di;
                    let f = (1.0 - (a - (a as usize + di) as f64).abs()) * (1.0 - (c - (c as usize + dk) as f64).abs());
                    y += f * sum[m];
                    w += f * all[m];
                }
                // (the ground as a very light road of its own: no jump where the last road's
                // reach ends)
                let ground = if ground.is_finite() { ground } else if w > 0.0 { y / w } else { 0.0 };
                let road = (y + 1e-5 * ground) / (w + 1e-5);
                let t = (sdf[n] as f64 / FADE).clamp(0.0, 1.0);
                let t = t * t * (3.0 - 2.0 * t);
                h[n] = (road + t * (ground - road)) as f32;
                if sdf[n] > -0.5 && (sdf[n] as f64) < MOST {
                    if let Some((r, i)) = close.nearest(p) {
                        let s = &self.roads[r].samples[i];
                        let k = ((p[0] - s.p[0]) * s.n[0] + (p[1] - s.p[1]) * s.n[1] >= 0.0) as usize;
                        if s.kerb[k] > 0.0 {
                            kerb[n] = crate::terrain::KERB_UP as f32;
                        }
                    }
                }
            }
        }
        let mut patch = Patch { x0: b[0], z0: b[2], cell: PATCH, nx, nz, h, sdf, blend: BLEND, kerb };
        patch.quantise();
        let walks = self.walks(&patch);
        Some((patch, walks))
    }

    /// The raised pavements that run into a junction, as areas along its roads.
    fn walks(&self, patch: &Patch) -> Vec<Paint> {
        let mut out = Vec::new();
        for r in &self.roads {
            for (k, side) in [(0, -1.0), (1, 1.0)] {
                let has: Vec<usize> = (0..r.samples.len()).filter(|&i| r.samples[i].kerb[k] > 0.0 && patch.contains(r.samples[i].p[0], r.samples[i].p[1])).collect();
                for run in has.chunk_by(|a, b| *b == a + 1).filter(|r| r.len() >= 2) {
                    for part in run.chunks(12) {
                        // (a point into the next part, so that they meet)
                        let last = part[part.len() - 1];
                        let part: Vec<usize> = part.iter().copied().chain((last < run[run.len() - 1]).then_some(last + 1)).collect();
                        let at = |i: &usize, w: f64| {
                            let s = &r.samples[*i];
                            let d = side * (s.hw[k] + w * s.kerb[k]);
                            [s.p[0] + d * s.n[0], s.p[1] + d * s.n[1]]
                        };
                        if part.len() >= 2 {
                            let pts = part.iter().map(|i| at(i, 0.0)).chain(part.iter().rev().map(|i| at(i, 1.0))).collect();
                            out.push(Paint { pts, width: 0.0, dash: [0.0; 2], kind: paint::PAVEMENT });
                        }
                    }
                }
            }
        }
        out
    }
}
