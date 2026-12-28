//! Retaining walls along the roads: a wall stands where a bank of earth from the road's edge would not
//! hold the ground beside it, or would run onto another road, the railway or a house. It holds the
//! ground over a road, and holds the road up where the ground falls away beside it. A wall
//! belongs to its stretch of road and follows from that road, the ground beside it and the houses:
//! nothing of it is stored. Where the map has a wall that does this ([`stands`]) that one stands, on its
//! own line. The coarse model's ground, known every 30 m, says nothing of a wall: there none is added, and
//! the map's retaining walls are fitted to their roads ([`fitted`]).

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
/// A wall of the map this near to it runs along the road: counted by metre from the edge in the bricks of
/// the Tyrrhenian coast and Lake Garda, the map's retaining walls are 7 to 11 km each up to 4 m, 7 at 6 m,
/// and an even 5 or 6 from there on, as in the fields.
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
#[derive(Clone, Copy)]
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

    /// How far across the road a node of the ground is joined with those beside it [m].
    pub fn joined(&self, w: &Win) -> f64 {
        let [x, z] = self.out;
        w.cell * x.abs().max(z.abs()).max((x + z).abs())
    }

    /// So far before a wall the ground is the road's: to its edge, and the nodes under it that are joined
    /// with those past the edge [m].
    pub fn to_road(&self, w: &Win) -> f64 {
        self.past.max(0.0) + self.joined(w)
    }

    /// The nodes of the ground that lie up to `far` before a wall at `p`, and those behind it whose ground
    /// would rise before it: a node is joined with those beside it, a cell away. Each with how far out from
    /// the wall it lies (negative: before it) [m].
    pub fn before(&self, p: P2, w: &Win, far: f64) -> Vec<(usize, f64)> {
        let ([x, z], joined) = (self.out, self.joined(w));
        let reach = ((far.max(joined) + w.cell) / w.cell).ceil() as i64;
        let (i, k) = ((p[0] / w.cell).round() as i64, (p[1] / w.cell).round() as i64);
        let on = |n: usize| {
            let v = [w.place(n)[0] - p[0], w.place(n)[1] - p[1]];
            let d = v[0] * x + v[1] * z;
            // (a wall's places are 2 m apart)
            ((-far..=joined).contains(&d) && (v[0] * z - v[1] * x).abs() <= 1.5).then_some((n, d))
        };
        (-reach..=reach).flat_map(|a| (-reach..=reach).map(move |b| (i + a, k + b))).filter_map(|(i, k)| on(w.index(i, k)?)).collect()
    }

    /// The nodes of the ground behind a wall at `p` as far as the coarse model does not say how it lies,
    /// with how far along the way there each is (0 to 1) and how far from `p` [m]. Of a wall that holds the
    /// road up (`below`) with those before it whose ground would stand out past it.
    pub fn behind(&self, p: P2, w: &Win, below: bool) -> Vec<(usize, f64, f64)> {
        let (far, from) = (POST - self.past, if below { -self.joined(w) } else { 0.0 });
        let reach = (far / w.cell).ceil() as i64 + 1;
        let (i, k) = ((p[0] / w.cell).round() as i64, (p[1] / w.cell).round() as i64);
        let on = |n: usize| {
            let v = [w.place(n)[0] - p[0], w.place(n)[1] - p[1]];
            let (d, aside) = (v[0] * self.out[0] + v[1] * self.out[1], v[0] * self.out[1] - v[1] * self.out[0]);
            // (a wall's places are 2 m apart, and farther behind the outside of a bend)
            (d > from && d < far && aside.abs() <= 3.0).then(|| (n, d.max(0.0) / far, v[0].hypot(v[1])))
        };
        (-reach..=reach).flat_map(|a| (-reach..=reach).map(move |b| (i + a, k + b))).filter_map(|(i, k)| on(w.index(i, k)?)).collect()
    }

    pub fn past(&self) -> f64 {
        self.past
    }

    /// The way out from the road.
    pub fn out(&self) -> P2 {
        self.out
    }

    /// Whether a wall that runs along `way` runs along the road, not away from it: under 45 degrees to it.
    pub fn along(&self, way: P2) -> bool {
        (way[0] * self.out[0] + way[1] * self.out[1]).abs() <= 0.7
    }

    /// The height of the road's bank at the place, which goes from the road's edge to the ground, at `y`.
    pub fn on_bank(&self, y: f64) -> f64 {
        let bank = crate::terrain::EMBANK_SLOPE * self.past.max(0.0);
        y.clamp(self.level - bank, self.level + bank)
    }

    /// How high a wall shows that holds a street up in a town.
    pub fn parapet(&self) -> f64 {
        self.level + PARAPET
    }
}

/// A retaining wall of the map beside a road on the coarse model's ground, fitted to that road: the model
/// has a height every 30 m and the map's line is good to a metre or two, and the road is known better
/// than either.
pub struct Fitted {
    pub of: (usize, usize, usize),
    /// Where it stands if it holds the hill: on the map's line, or beside the road's edge where that line is
    /// nearer.
    pub on: P2,
    /// Where it stands if it holds the road up: at its edge, as one of the game's own. Farther out the nodes,
    /// 2 m apart, would leave a trench before it.
    pub edge: P2,
    /// The ground half the model's spacing beyond the road's edge, over the road [m].
    pub hill: f64,
}

impl Fitted {
    /// The place `t` (0 to 1) of the way from this one to `to`, if the two are beside one stretch of a road.
    pub fn between(&self, to: &Fitted, t: f64) -> Option<Fitted> {
        let mid = |a: P2, b: P2| [0, 1].map(|c| a[c] + t * (b[c] - a[c]));
        let near = if t < 0.5 { self.of } else { to.of };
        same(self.of, to.of, LEAST).then(|| Fitted { of: near, on: mid(self.on, to.on), edge: mid(self.edge, to.edge), hill: self.hill + t * (to.hill - self.hill) })
    }
}

/// Half the distance between the coarse model's posts [m]: nearer to the road's edge it does not say
/// where the hill begins.
const POST: f64 = 15.0;

/// How the map's line at `p`, running along `way`, fits a road beside it; none on ground the lidar has.
pub fn fitted(p: P2, way: P2, roads: &Roads, land: &Land) -> Option<Fitted> {
    /// So far inside a road's edge the map's line is still that of a wall at the edge [m] (an estimate:
    /// a road's width follows from its type and is that much more than the map draws between walls).
    const INSIDE: f64 = 2.0;
    /// A wall's middle beyond the road's edge [m]: clear of the paving with half its thickness.
    const CLEAR: f64 = 0.4;
    if land.measured(p) {
        return None;
    }
    let b = beside(roads, p).into_iter().filter(|b| b.past > -INSIDE && b.along(way)).min_by(|a, b| a.past.abs().total_cmp(&b.past.abs()))?;
    let out = |past: f64| [0, 1].map(|c| p[c] + (past - b.past) * b.out[c]);
    let hill = land.at(out(POST)) - b.level;
    hill.is_finite().then(|| Fitted { of: b.of, on: out(b.past.max(CLEAR)), edge: out(OUT), hill })
}

/// Whether two places are beside one stretch of a road, on one side: `far` points apart at most.
pub fn same(a: (usize, usize, usize), b: (usize, usize, usize), far: usize) -> bool {
    a.0 == b.0 && a.2 == b.2 && a.1.abs_diff(b.1) <= far
}

/// How much a fitted wall holds [m]: what a bank from behind it leaves of the hill, up (positive) or down.
pub fn holds(hill: f64) -> f64 {
    /// The least a retaining wall holds, and the most (estimates, no source: 95 % of the map's walls
    /// the game draws in the bricks of the Tyrrhenian coast and Lake Garda hold less).
    const HOLDS: [f64; 2] = [1.0, 7.0];
    (hill.abs() - crate::terrain::EMBANK_SLOPE * POST).clamp(HOLDS[0], HOLDS[1]).copysign(hill)
}

/// What `p` is beside: the edges of the roads within `NEAR`, off bridges and out of tunnels, each road's
/// nearest point.
pub fn beside(roads: &Roads, p: P2) -> Vec<Beside> {
    let mut near: Vec<(usize, usize, f64)> = roads.around(p).filter(|(r, i, _)| !roads.off_ground[*r][*i]).collect();
    near.sort_by_key(|a| (a.0, a.1));
    // (the nearest point of each stretch: both legs of a hairpin are beside a wall between them)
    let stretches = near.chunk_by(|a, b| a.0 == b.0 && b.1 - a.1 <= LEAST);
    let all: Vec<_> = stretches.filter_map(|s| s.iter().copied().min_by(|a, b| a.2.total_cmp(&b.2))).collect();
    let of = |(r, i, d): (usize, usize, f64)| {
        let s = &roads.roads[r].samples[i];
        let k = usize::from((p[0] - s.p[0]) * s.n[0] + (p[1] - s.p[1]) * s.n[1] >= 0.0);
        let side = Side { ss: &roads.roads[r].samples, k };
        Beside { of: (r, i, k), past: d - side.edge(i), level: side.level(i), out: s.n.map(|v| side.sign() * v) }
    };
    // (nor is it beside a road with another one between the two)
    let between = |b: &Beside| {
        let q = |d: f64| [p[0] - d * b.out[0], p[1] - d * b.out[1]];
        (1..(b.past.max(0.0) / 0.5) as usize).any(|d| roads.standing(q(0.5 * d as f64), 0.0).any(|(r, i, _)| !roads.off_ground[r][i] && (r != b.of.0 || i.abs_diff(b.of.1) > LEAST)))
    };
    all.into_iter().map(of).filter(|b| b.past <= NEAR && !between(b)).collect()
}

/// Which of the map's walls stand: those that hold up a road, or the ground over one. This is the one
/// place that says so; the bricks keep them all. `p` is a place of a wall that runs along `way` there,
/// `kind` what the map calls it. On the coarse model's ground a retaining wall alone does, by its name.
pub fn stands(kind: u8, p: P2, way: P2, by: &Beside, land: &Land) -> bool {
    if !by.along(way) {
        return false;
    }
    if !land.measured(p) {
        return kind == barrier::RETAINING;
    }
    let at = |d: f64| land.at([p[0] + d * by.out[0], p[1] + d * by.out[1]]);
    // (over 3 m, since nodes 2 m apart make a slope of an upright face: one of the map's may stand on a
    // slope of 1 in 2, which a bank would hold too; it is on the map, so it stays)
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
    let flagged: std::collections::BTreeSet<(usize, usize)> = mapped.iter().filter(|m| *m.1).map(|((r, _, k), _)| (*r, *k)).collect();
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
                            && [0.5, BEHIND].iter().all(|d| land.measured(side.at(i, *d)))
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
                    let past = |d: f64| match land.measured(side.at(i, d)) {
                        true => up.signum() * (land.at(side.at(i, d)) - side.level(i)) - d,
                        false => f64::NEG_INFINITY,
                    };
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
            // (past the end of one of the map's the ground is held some metres on, as past one of these)
            if !on.contains(&true) && !flagged.contains(&(ri, k)) {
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
                let mut w = Wall { pts: Vec::new(), foot: Vec::new(), top: Vec::new(), thick: THICK, kind: wall::RETAINING, behind: None };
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
