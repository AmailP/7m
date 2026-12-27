//! Retaining walls along the roads: a wall stands where a bank of earth from the road's edge would not
//! hold the ground beside it, or would run onto another road, the railway or a house. It holds the
//! ground over a road; in a town it also holds the street up where the ground falls away. A wall
//! belongs to its stretch of road and follows from that road, the ground beside it and the houses:
//! nothing of it is stored. Where the map has a wall that does this ([`stands`]) that one stands, on its
//! own line. The coarse model's ground, known every 30 m, says nothing of a wall: there none is added.

use super::land::{Land, DRY};
use super::laid::Outlines;
use super::meets::Plan;
use super::plan::{bounds, inside, Win, P2};
use super::roads::Roads;
use crate::format::{flags, wall, RoadKind, RoadSample, Wall};
use crate::terrain::wall_weights;
use m7_osm_format::barrier;
use std::collections::BTreeMap;

/// So much higher or lower than the road's edge is the ground behind a wall [m], and so steep the
/// ground between the two (rise over run): on 2 m nodes a face that is near to upright. Earth
/// lies no steeper than about 0.7.
const RISE: f64 = 1.5;
const STEEP: f64 = 0.75;
/// A bank is 1 in 1 from the road's edge (as steep as cut earth stands, an estimate). It does not hold
/// where the ground this near to that edge [m] is RISE over it.
const NEAR: f64 = 6.0;
/// Where that ground is read, from the road's edge [m]: nearer, the nodes still show the slope they
/// make of the face.
const BEHIND: f64 = 2.5;
/// Gaps up to this many points are closed and shorter runs left out (a point is a metre).
const GAP: usize = 5;
const LEAST: usize = 8;
/// In a town a wall goes on to a house this near to the road's edge [m], up to so many points on.
const HOUSE: f64 = 4.0;
const REACH: usize = 12;
/// A wall's middle beyond the road's edge, its thickness, how far it goes into the ground, and its
/// top over a street it holds up [m].
const OUT: f64 = 0.2;
const THICK: f64 = 0.4;
const DEEP: f64 = 0.3;
const PARAPET: f64 = 1.0;
/// The least and the most a wall shows over the road [m], and the least where it steps down past
/// its end.
const HIGH: [f64; 2] = [1.0, 8.0];
const LOW: f64 = 0.3;
/// A wall keeps this many points off a bridge or a tunnel.
const OFF: usize = 5;

/// One side of a road: its points from the road's edge out.
struct Side<'a> {
    ss: &'a [RoadSample],
    k: usize,
}

impl Side<'_> {
    fn sign(&self) -> f64 {
        [-1.0, 1.0][self.k]
    }

    /// The edge of the verge or of the pavement, from the road's line [m].
    fn edge(&self, i: usize) -> f64 {
        self.ss[i].hw[self.k] + self.ss[i].verge.max(self.ss[i].kerb[self.k])
    }

    fn at(&self, i: usize, past: f64) -> P2 {
        let (s, d) = (&self.ss[i], self.sign() * (self.edge(i) + past));
        [s.p[0] + d * s.n[0], s.p[1] + d * s.n[1]]
    }

    /// The road's height at its edge.
    fn level(&self, i: usize) -> f64 {
        let (s, e) = (&self.ss[i], self.edge(i));
        s.y - s.crown * e + self.sign() * s.slope * e
    }
}

/// A place beside a road: the road, its point, the side, how far past its edge [m], the road's height
/// there and the way out from the road.
pub struct Beside {
    pub of: (usize, usize, usize),
    past: f64,
    pub level: f64,
    out: P2,
}

/// The ground on both sides of a wall of the map is read this far from it [m].
const ASIDE: f64 = 1.5;

/// The road points beside which a wall of the map stands, with their side, and whether it holds the ground
/// over the road there.
pub type Mapped = BTreeMap<(usize, usize, usize), bool>;

impl Beside {
    /// Whether the ground behind a wall at `p` is over the road.
    pub fn over(&self, p: P2, land: &Land) -> bool {
        land.at([p[0] + ASIDE * self.out[0], p[1] + ASIDE * self.out[1]]) > self.level
    }

    /// The nodes of the ground that lie before a wall at `p`, from the road's edge on, and those under
    /// the road and behind the wall whose ground would rise between the two: a node is joined with those
    /// beside it, a cell away.
    pub fn before(&self, p: P2, w: &Win) -> Vec<usize> {
        let [x, z] = self.out;
        let joined = w.cell * x.abs().max(z.abs()).max((x + z).abs());
        let reach = ((self.past.max(0.0) + joined + w.cell) / w.cell).ceil() as i64;
        let (i, k) = ((p[0] / w.cell).round() as i64, (p[1] / w.cell).round() as i64);
        let on = |n: &usize| {
            let v = [w.place(*n)[0] - p[0], w.place(*n)[1] - p[1]];
            // (a wall's places are 2 m apart)
            (-self.past.max(0.0) - joined..=joined).contains(&(v[0] * x + v[1] * z)) && (v[0] * z - v[1] * x).abs() <= 1.5
        };
        (-reach..=reach).flat_map(|a| (-reach..=reach).map(move |b| (i + a, k + b))).filter_map(|(i, k)| w.index(i, k)).filter(on).collect()
    }

    /// How high a wall shows that holds a street up in a town.
    pub fn parapet(&self) -> f64 {
        self.level + PARAPET
    }
}

/// What `p` is beside: the edges of the roads within `NEAR`, off bridges and out of tunnels, each road's
/// nearest point.
pub fn beside(roads: &Roads, p: P2) -> Vec<Beside> {
    let mut all: Vec<(usize, usize, f64)> = roads.around(p).filter(|(r, i, _)| !roads.off_ground[*r][*i]).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.total_cmp(&b.2)).then(a.1.cmp(&b.1)));
    all.dedup_by_key(|a| a.0);
    let of = |(r, i, d): (usize, usize, f64)| {
        let s = &roads.roads[r].samples[i];
        let k = usize::from((p[0] - s.p[0]) * s.n[0] + (p[1] - s.p[1]) * s.n[1] >= 0.0);
        let side = Side { ss: &roads.roads[r].samples, k };
        Beside { of: (r, i, k), past: d - side.edge(i), level: side.level(i), out: s.n.map(|v| side.sign() * v) }
    };
    all.into_iter().map(of).filter(|b| b.past <= NEAR).collect()
}

/// Which of the map's walls stand: those that hold up a road, or the ground over one. This is the one
/// place that says so; the bricks keep them all. `p` is a place of a wall that runs along `way` there,
/// `kind` what the map calls it. On the coarse model's ground a retaining wall alone does, by its name.
pub fn stands(kind: u8, p: P2, way: P2, by: &Beside, land: &Land) -> bool {
    /// A wall runs along its road, not away from it: under 45 degrees to it.
    const ALONG: f64 = 0.7;
    if (way[0] * by.out[0] + way[1] * by.out[1]).abs() > ALONG {
        return false;
    }
    if !land.measured(p) {
        return kind == barrier::RETAINING;
    }
    let at = |d: f64| land.at([p[0] + d * by.out[0], p[1] + d * by.out[1]]);
    let (front, back) = (at(-ASIDE), at(ASIDE));
    let up = (back - by.level).signum();
    up * (back - by.level) >= RISE && up * (back - front) >= RISE
}

/// The runs of points that are on.
pub fn runs(on: &[bool]) -> Vec<(usize, usize)> {
    let all: Vec<usize> = (0..on.len()).filter(|&i| on[i]).collect();
    all.chunk_by(|a, b| *b == a + 1).map(|r| (r[0], r[r.len() - 1])).collect()
}

/// The walls of all roads. Each road's points say on which side a wall stands
/// (`flags::WALL_LEFT`, `WALL_RIGHT`): there the ground behind keeps its height up to the wall.
/// `mapped`: where walls of the map stand; `town`: whether a place is in a
/// town; `track`: whether on a railway's bed.
pub fn walls(roads: &mut Roads, land: &Land, plan: &Plan, houses: &Outlines, mapped: &Mapped, town: impl Fn(P2) -> bool, track: impl Fn(P2) -> bool) -> Vec<Wall> {
    let mut out = Vec::new();
    for ((ri, i, k), _) in mapped.iter().filter(|m| *m.1) {
        roads.roads[*ri].samples[*i].flags |= [flags::WALL_LEFT, flags::WALL_RIGHT][*k];
    }
    for ri in 0..roads.roads.len() {
        for k in 0..2 {
            let wall = [flags::WALL_LEFT, flags::WALL_RIGHT][k];
            let (free, on, caps) = {
                let side = Side { ss: &roads.roads[ri].samples, k };
                let off = &roads.off_ground[ri];
                let n = off.len();
                let free: Vec<bool> = (0..n)
                    .map(|i| {
                        let p = side.at(i, OUT);
                        !off[i.saturating_sub(OFF)..(i + OFF + 1).min(n)].contains(&true)
                            && plan.inset(side.ss[i].p) <= 0.0
                            && plan.inset(p) <= 0.0
                            && land.wet(p) == DRY
                            && land.measured(side.at(i, BEHIND))
                            && !mapped.contains_key(&(ri, i, k))
                            && roads.gap(p, |r, q| r == ri || roads.off_ground[r][q]) > OUT
                            // (nor on the road's own paving farther along: a hairpin's other leg)
                            && !roads.standing(p, 0.5 * THICK).any(|(r, q, _)| r == ri && q.abs_diff(i) > LEAST)
                    })
                    .collect();
                let holds = |i: usize| {
                    let (near, far) = (land.at(side.at(i, 0.5)), land.at(side.at(i, BEHIND)));
                    let (up, steep, town) = (far - side.level(i), (far - near) / (BEHIND - 0.5), town(side.ss[i].p));
                    // (a road just below has its own wall there, up to this one)
                    let below = || roads.gap(side.at(i, BEHIND), |r, _| r == ri) < 1.5;
                    let (over, under) = (up >= RISE, -up >= RISE && -steep >= STEEP && !below());
                    // (how far the ground stands past the bank, from the road's edge out)
                    let past = |d: f64| up.signum() * (land.at(side.at(i, d)) - side.level(i)) - d;
                    let out = || (1..=(NEAR / 0.5) as usize).map(|d| 0.5 * d as f64);
                    let slips = || out().any(|d| past(d) >= RISE);
                    // (a road below has its own wall there: this bank is the one over it)
                    let met = |p: P2| {
                        let road = || roads.standing(p, 0.0).any(|(r, q, _)| !roads.off_ground[r][q] && (r != ri || q.abs_diff(i) > LEAST));
                        track(p) || houses.near.find(bounds([&p])).iter().any(|h| inside(&houses.rings[*h], p)) || over && road()
                    };
                    let runs_onto = || out().filter(|d| past(*d) > 0.0).last().is_some_and(|foot| out().take_while(|d| *d <= foot).any(|d| met(side.at(i, d))));
                    (over && (town || steep >= STEEP) || town && under) && slips() || (over || under) && runs_onto()
                };
                let mut on: Vec<bool> = (0..n).map(|i| free[i] && holds(i)).collect();
                let mut caps: Vec<Option<P2>> = vec![None; n];
                let house = |i: usize| {
                    (1..=(HOUSE / 0.5) as usize).map(|u| side.at(i, 0.5 * u as f64)).find(|p| houses.near.find(bounds([p])).iter().any(|h| inside(&houses.rings[*h], *p)))
                };
                for (a, b) in runs(&on) {
                    let before = (a.saturating_sub(REACH)..a).rev().collect::<Vec<_>>();
                    let after = (b + 1..(b + 1 + REACH).min(n)).collect::<Vec<_>>();
                    for way in [(a, before), (b, after)].into_iter().filter(|w| town(side.ss[w.0].p)).map(|w| w.1) {
                        let some = way.iter().take_while(|i| free[**i]).enumerate().find_map(|(m, i)| house(*i).map(|p| (m, *i, p)));
                        if let Some((m, i, p)) = some {
                            way[..=m].iter().for_each(|i| on[*i] = true);
                            caps[i] = Some(p);
                        }
                    }
                }
                for w in runs(&on).windows(2) {
                    let gap = w[0].1 + 1..w[1].0;
                    if gap.len() <= GAP && free[gap.clone()].iter().all(|f| *f) {
                        on[gap].fill(true);
                    }
                }
                for (a, b) in runs(&on).into_iter().filter(|r| r.1 - r.0 + 1 < LEAST) {
                    on[a..=b].fill(false);
                }
                (free, on, caps)
            };
            if !on.contains(&true) {
                continue;
            }
            (0..on.len()).filter(|&i| on[i]).for_each(|i| roads.roads[ri].samples[i].flags |= wall);
            let road = &roads.roads[ri];
            let side = Side { ss: &road.samples, k };
            // Past a wall's end the ground behind goes back to its own slope over some metres, and
            // through a short gap it does not: there the wall goes on, as high as what it holds.
            let held: Vec<f64> = match road.kind {
                RoadKind::Street => on.iter().map(|o| *o as u8 as f64).collect(),
                _ => wall_weights(&road.samples, &|i| free[i]).iter().map(|w| w[k] as f64).collect(),
            };
            // (foot and top, over the road's edge)
            let stands = |i: usize| {
                let (y, g) = (side.level(i), land.at(side.at(i, BEHIND)));
                match g < y {
                    _ if !free[i] || held[i] <= 0.0 => None,
                    true => on[i].then_some((g.max(y - HIGH[1]) - y - DEEP, PARAPET)),
                    // (past its end no higher than the ground it still holds)
                    false => Some((-DEEP, held[i] * (g - y).clamp(if held[i] >= 1.0 { HIGH[0] } else { 0.0 }, HIGH[1]))).filter(|w| w.1 >= LOW),
                }
            };
            let some: Vec<Option<(f64, f64)>> = (0..on.len()).map(stands).collect();
            for (a, b) in runs(&some.iter().map(|s| s.is_some()).collect::<Vec<_>>()) {
                // (at the end that meets a house the wall turns in to it)
                let mut w = Wall { pts: Vec::new(), foot: Vec::new(), top: Vec::new(), thick: THICK, kind: wall::RETAINING };
                let mut add = |p: P2, i: usize| {
                    let (foot, top) = some[i].expect("a wall there");
                    w.pts.push(p);
                    w.foot.push(side.level(i) + foot);
                    w.top.push(side.level(i) + top);
                };
                // (every second point of the whole road: two bricks have the same ones)
                let first = roads.pieces[ri].first as usize;
                for i in (a..=b).filter(|&i| i == a || i == b || (first + i).is_multiple_of(2)) {
                    if let (Some(p), false) = (&caps[i], i > a && on[i - 1]) {
                        add(*p, i);
                    }
                    add(side.at(i, OUT), i);
                    if let (Some(p), false) = (&caps[i], i < b && on[i + 1]) {
                        add(*p, i);
                    }
                }
                if w.pts.len() >= 2 {
                    out.push(w);
                }
            }
        }
    }
    out
}
