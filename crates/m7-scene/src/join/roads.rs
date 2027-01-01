//! The roads: the map's lines and widths laid on the ground, their bridges, tunnels, and the
//! surfaces where they meet.

use super::laid::{Boxes, Class, Laid};
use super::land::Land;
use super::meets::{box_of, Piece, Plan, MOST, NET, SIDE};
use super::plan::{bounds, dist, to_piece, P2};
use crate::format::{cut, flags, wall, Line3, Patch, Road, RoadKind, RoadPiece, RoadSample, StructKind, Structure, Wall};
use std::collections::{BTreeMap, HashMap};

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
/// So far beside a deck that crosses a road the lidar's ground is the deck's banks', not the road's
/// [m] (an estimate: an abutment and its wing), and no crossing is longer than this each way [m].
const BANKS: f64 = 4.0;
const CROSSING: usize = 40;
/// How much farther out such a bank's foot is looked for [m] (an estimate).
const FOOT: usize = 8;
/// The tightest crest or dip of a road [m] (what the baker held the streets to: a car clears it).
const TIGHTEST: f64 = 25.0;
/// Where the lidar has no ground the road's height is the coarse model's, a post every 30 m: the mean of
/// it this far each way [m].
const POSTS_APART: usize = 30;
/// A deck another one crosses has its own height where the lidar's is within this of it [m] (less than
/// a car's clearance under a bridge).
const OTHER: f64 = 2.0;
/// So far from the line between two bricks a road's grade is wholly its own [m] ([`off_the_line`]).
const FADED: f64 = 30.0;
/// Between two piers [m], and the least height under a deck for one [m] (estimates).
const PIERS: f64 = 25.0;
const PIER: f64 = 3.0;
const PARAPET: f64 = 1.0;
/// The clear height of a tunnel [m], and what lies between it and a road close over it at least [m]: the ground
/// model's half metre over a bore (`SceneTerrain::clear`) and a finger for the paving's roughness.
const BORE: f64 = 5.0;
const ROOF: f64 = 0.55;
/// Crossfall each way of a straight road and of a street, and the steepest bank of a bend.
const CROWN: f64 = 0.025;
const STREET_CROWN: f64 = 0.02;
const BANK: f64 = 0.07;
/// A road's line lies on its strip where the lidar's ground across the paving is one slope, this near
/// to a straight line [m] and no steeper than this (a road is built to 7 %; the rest is the lidar's
/// and the line's error, an estimate): steeper is the hill the line runs on.
const STRAIGHT: f64 = 0.1;
const STRIP: f64 = 0.12;
/// Two roads whose lines come this near to each other in the map meet there [m]; paving that overlaps without
/// that is one surface up to this difference in height [m] (estimates).
const TOUCH: f64 = 1.0;
const LEVEL: f64 = 1.0;
/// Past a meeting a road comes back to its own height over so many metres, and more where that would
/// change its grade by over 8 % (estimates); to its own tilt over the third number.
const BACK: [f64; 2] = [20.0, 45.0];
const UNTILT: f64 = 12.0;
/// How far inside its zone a junction's surface blends into the roads' own [m].
const BLEND: f64 = 6.0;
/// Beyond the paving a junction's surface goes over to the ground within this [m].
const FADE: f64 = 6.0;

/// A road's height and what is not on the ground of it: (tunnel, first and last point, name).
struct Profile {
    y: Vec<f64>,
    over: Vec<(bool, usize, usize, String)>,
}

/// Every road piece laid out, and where its points are.
pub struct Roads {
    pub roads: Vec<Road>,
    pub pieces: Vec<RoadPiece>,
    pub structures: Vec<Structure>,
    /// Per road, whether a point is on a bridge or in a tunnel.
    pub off_ground: Vec<Vec<bool>>,
    class: Vec<Class>,
    /// [`Laid::mapped`]
    mapped: Vec<Vec<P2>>,
    /// [`Laid::wide`]
    wide: Vec<bool>,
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

/// The middle lines of the decks that carry a road or a railway over something, and half their
/// width [m].
pub struct Decks {
    lines: Vec<(Vec<P2>, f64)>,
    near: Boxes,
}

impl Decks {
    /// Those of the roads, and the railway's.
    pub fn new(laid: &[Laid], rails: Vec<(Vec<P2>, f64)>) -> Decks {
        let of = |r: &Laid| {
            let half = (0..r.pts.len()).map(|i| r.widest(i)).fold(0.0, f64::max);
            let at = |i: usize| i.saturating_sub(r.first).min(r.pts.len() - 1);
            r.spans.iter().filter(|s| !s.tunnel).map(|s| (r.pts[at(s.from)..=at(s.to)].to_vec(), half)).filter(|l| l.0.len() > 1).collect::<Vec<_>>()
        };
        let mut out = Decks { lines: laid.iter().flat_map(of).chain(rails).collect(), near: Boxes::new(32.0) };
        for (n, (l, half)) in out.lines.iter().enumerate() {
            out.near.add(n, crate::world::grow(bounds(l), half + BANKS));
        }
        out
    }

    /// Which of a road's points on the ground lie under a deck that crosses it, or, `up`, which of those
    /// on its own decks lie where another one crosses.
    fn crossed(&self, r: &Laid, up: bool) -> Vec<bool> {
        let mut under = vec![false; r.pts.len()];
        let side = |p: P2, a: P2, b: P2| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) > 0.0;
        for n in self.near.find(bounds(&r.pts)) {
            let (line, half) = &self.lines[n];
            // (its own deck)
            if up && r.pts.iter().any(|p| dist(*p, line[0]) < 1e-6) && r.pts.iter().any(|p| dist(*p, line[line.len() - 1]) < 1e-6) {
                continue;
            }
            let near = |i: usize| line.windows(2).any(|w| to_piece(r.pts[i], w[0], w[1]) < half + BANKS);
            let crosses = |i: usize| line.windows(2).any(|w| side(w[0], r.pts[i], r.pts[i + 1]) != side(w[1], r.pts[i], r.pts[i + 1]) && side(r.pts[i], w[0], w[1]) != side(r.pts[i + 1], w[0], w[1]));
            for i in (0..r.pts.len() - 1).filter(|&i| near(i) && r.off_ground[i] == up && crosses(i)) {
                let far = |step: i64| (0..CROSSING as i64).map(|k| i as i64 + step * k).take_while(|j| (0..r.pts.len() as i64).contains(j) && near(*j as usize) && r.off_ground[*j as usize] == up).last().unwrap_or(i as i64) as usize;
                under[far(-1)..=far(1)].fill(true);
            }
        }
        under
    }
}

/// Crests and dips no tighter than [`TIGHTEST`]; the ends stay.
fn eased(y: &mut [f64], ds: f64) {
    let most = ds * ds / TIGHTEST;
    let mut look: Vec<usize> = (1..y.len().max(2) - 1).collect();
    for _ in 0..4000 {
        let mut next = Vec::new();
        for i in look {
            let c = y[i - 1] - 2.0 * y[i] + y[i + 1];
            if c.abs() > most * 1.001 {
                y[i] += 0.5 * (c - most * c.signum());
                next.extend([i - 1, i, i + 1]);
            }
        }
        next.sort_unstable();
        next.dedup();
        next.retain(|i| *i > 0 && *i + 1 < y.len());
        if next.is_empty() {
            return;
        }
        look = next;
    }
}

/// The steepest a road of a class is built: between the steepest of the design rules for new roads (DM
/// 6792/2001: motorways 5 to 6 %, roads 6 to 10 %) and what the lidar shows of the hill roads and the
/// lanes there are (an estimate).
pub fn steepest(class: Class) -> f64 {
    match class {
        Class::Motorway => 0.07,
        Class::Link => 0.10,
        Class::Main => 0.12,
        Class::Road => 0.20,
        Class::Street => 0.35,
    }
}

/// Heights that change by no more than `most` from one to the next: halfway between the lowest such
/// line above them and the highest one below. What is no steeper anywhere stays as it is.
fn no_steeper(y: &mut [f64], most: f64) {
    let line = |sign: f64| {
        let mut v: Vec<f64> = y.iter().map(|y| sign * y).collect();
        for i in 1..v.len() {
            v[i] = v[i].max(v[i - 1] - most);
        }
        for i in (1..v.len()).rev() {
            v[i - 1] = v[i - 1].max(v[i] - most);
        }
        v
    };
    let (up, down) = (line(1.0), line(-1.0));
    for (i, y) in y.iter_mut().enumerate() {
        *y = 0.5 * (up[i] - down[i]);
    }
}

/// Heights `y` made into `to`, but not where the road crosses the line between two bricks: how far a
/// long slope is cut down or a turn levelled hangs on more of the road than either brick knows of
/// the other's ground, and the two have one height there.
fn off_the_line(y: &mut [f64], to: &[f64], at: impl Fn(usize) -> P2, land: &Land) {
    for (i, y) in y.iter_mut().enumerate().filter(|(i, y)| **y != to[*i]) {
        *y += smooth(land.near.from_line(at(i)) / FADED) * (to[i] - *y);
    }
}

/// The same with the heights of some `runs` (first and last point, in order) as they are; where two of
/// those are too far apart for it, straight from one to the next.
fn between(y: &mut [f64], runs: &[(usize, usize)], most: f64) {
    let ends = std::iter::once(0).chain(runs.iter().map(|r| r.1)).zip(runs.iter().map(|r| r.0).chain([y.len() - 1]));
    for (k, (a, b)) in ends.enumerate().filter(|(_, (a, b))| b > a) {
        let y = &mut y[a..=b];
        let l = b - a;
        let held = [(k > 0).then_some((0, y[0])), (k < runs.len()).then_some((l, y[l]))];
        if let [Some((_, u)), Some((_, v))] = held {
            if (v - u).abs() >= most * l as f64 {
                (0..=l).for_each(|i| y[i] = u + (v - u) * i as f64 / l as f64);
                continue;
            }
        }
        for (at, h) in held.into_iter().flatten() {
            y.iter_mut().enumerate().for_each(|(i, y)| *y = y.clamp(h - most * i.abs_diff(at) as f64, h + most * i.abs_diff(at) as f64));
        }
        no_steeper(y, most);
    }
}

/// The ground's height where a road's first and last points lie, taken a little in from its end: at a
/// tunnel's mouth the lidar has the cutting's edge.
struct Ends {
    ground: HashMap<[i64; 2], (Class, f64)>,
    /// Where a road begins or ends on a bridge or in a tunnel, with the deck's height where the lidar
    /// shows it.
    over: HashMap<[i64; 2], Option<f64>>,
    /// Where a road's tunnel ends in the hill and another's goes on.
    inside: BTreeMap<[i64; 2], f64>,
}

pub(super) fn end_key(p: P2) -> [i64; 2] {
    p.map(|v| (v * 100.0).round() as i64)
}

/// Those of the roads whose end is on the ground, by the place; of several the largest road's.
fn ends(laid: &[Laid], land: &Land) -> Ends {
    let mut out = Ends { ground: HashMap::new(), over: HashMap::new(), inside: BTreeMap::new() };
    for r in laid {
        let n = r.pts.len();
        for (whole, first) in r.ends().into_iter().zip([true, false]) {
            let at = |k: usize| if first { k } else { n - 1 - k };
            if whole && r.off_ground[at(0)] {
                let post = r.first + at(0);
                let bore = r.spans.iter().any(|s| s.tunnel && (s.from as usize..=s.to as usize).contains(&post));
                let v: Vec<f64> = (0..4.min(n)).filter_map(|k| land.flat(r.pts[at(k)])).filter(|_| !bore).collect();
                out.over.insert(end_key(r.pts[at(0)]), (v.len() > 1).then(|| v.iter().sum::<f64>() / v.len() as f64));
            }
            if !whole || n < 8 || (0..8).any(|k| r.off_ground[at(k)]) {
                continue;
            }
            let v: Vec<f64> = (4..8).map(|k| land.at(r.pts[at(k)])).filter(|h| h.is_finite()).collect();
            if v.is_empty() {
                continue;
            }
            let h = v.iter().sum::<f64>() / v.len() as f64;
            let e = out.ground.entry(end_key(r.pts[at(0)])).or_insert((r.class, h));
            if r.class < e.0 {
                *e = (r.class, h);
            }
        }
    }
    out.inside = inside(laid, land, &out.ground);
    out
}

/// The deck's height where a road's bridge ends at the mouth of its tunnel, where the lidar shows enough of the
/// deck: `first`, at the tunnel's first point.
fn deck_at(r: &Laid, land: &Land, mouth: usize, first: bool) -> Option<f64> {
    let s = r.spans.iter().find(|s| !s.tunnel && mouth.abs_diff(if first { s.to } else { s.from }) <= 2 && s.from >= r.first && s.to < r.first + r.pts.len())?;
    let deck: Vec<f64> = (s.from..=s.to).filter_map(|i| land.flat(r.pts[i - r.first])).collect();
    let seen = 5 * deck.len() >= 3 * (s.to - s.from + 1);
    (if first { deck.last() } else { deck.first() }).copied().filter(|_| seen)
}

/// The heights where tunnels of two roads meet in the hill: they run as one, straight from the first mouth to
/// the last.
fn inside(laid: &[Laid], land: &Land, ground: &HashMap<[i64; 2], (Class, f64)>) -> BTreeMap<[i64; 2], f64> {
    // (from each such place, the other ends of its tunnels: a height or a place like it, and how far [m])
    let mut to: BTreeMap<[i64; 2], Vec<(Result<f64, [i64; 2]>, f64)>> = BTreeMap::new();
    for r in laid {
        let n = r.pts.len();
        for s in r.spans.iter().filter(|s| s.tunnel && s.from >= r.first && s.to < r.first + n && s.to > s.from) {
            let (a, b) = (s.from - r.first, s.to - r.first);
            let end = |i: usize, past: std::ops::Range<usize>| {
                let v: Vec<f64> = past.map(|k| land.at(r.pts[k])).filter(|h| h.is_finite()).collect();
                let key = end_key(r.pts[i]);
                let own = (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64);
                deck_at(r, land, i + r.first, i == a).or(own).or_else(|| ground.get(&key).map(|g| g.1)).ok_or(key)
            };
            let ends = [end(a, a.saturating_sub(3)..a), end(b, b + 1..(b + 4).min(n))];
            for (here, there) in [(ends[0], ends[1]), (ends[1], ends[0])] {
                if let Err(key) = here {
                    to.entry(key).or_default().push((there, (b - a) as f64 * r.ds));
                }
            }
        }
    }
    to.retain(|_, v| v.len() > 1);
    // Each place lies on the line between its neighbours: taken out one by one, a place hands its neighbours on
    // to each other, and then has its height from those that were left.
    let mut out: BTreeMap<[i64; 2], f64> = BTreeMap::new();
    let (keys, mut order) = (to.keys().copied().collect::<Vec<_>>(), Vec::new());
    for key in keys {
        let mut v = to.remove(&key).unwrap();
        v.retain(|(h, _)| *h != Err(key));
        for (n, (h, far)) in v.iter().enumerate() {
            let Err(next) = h else { continue };
            let Some(on) = to.get_mut(next) else { continue };
            on.retain(|(h, _)| *h != Err(key));
            let all: f64 = v.iter().map(|(_, far)| 1.0 / far).sum();
            on.extend(v.iter().enumerate().filter(|(m, (h, _))| *m != n && *h != Err(*next)).map(|(_, (h, on))| (*h, far * on * all)));
        }
        order.push((key, v));
    }
    for (key, v) in order.into_iter().rev() {
        let known = v.iter().filter_map(|(h, far)| h.or_else(|k| out.get(&k).copied().ok_or(k)).ok().map(|h| (h / far, 1.0 / far)));
        let (sum, all) = known.fold((0.0, 0.0), |s, k| (s.0 + k.0, s.1 + k.1));
        if all > 0.0 {
            out.insert(key, sum / all);
        }
    }
    out
}

fn profile(r: &Laid, decks: &Decks, ends: &Ends, land: &Land) -> Profile {
    let (pts, first, spans) = (&r.pts, r.first, &r.spans);
    let n = pts.len();
    let (deep, crossed) = (decks.crossed(r, false), decks.crossed(r, true));
    let mut under = deep.clone();
    // (to the foot of the banks: as far as the ground falls away from the deck)
    let falls = |i: usize, to: usize| !r.off_ground[to] && land.at(pts[to]) < land.at(pts[i]);
    for part in (0..n).collect::<Vec<_>>().chunk_by(|a, b| deep[*a] == deep[*b]).filter(|c| deep[c[0]]) {
        let (mut a, mut b) = (part[0], part[part.len() - 1]);
        while a > 1 && part[0] - a < FOOT && falls(a - 1, a - 2) {
            a -= 1;
        }
        while b + 2 < n && b - part[part.len() - 1] < FOOT && falls(b + 1, b + 2) {
            b += 1;
        }
        under[a..=b].fill(true);
    }
    let mut y: Vec<f64> = pts.iter().zip(&under).map(|(p, u)| if *u { f64::NAN } else { land.at(*p) }).collect();
    filled(&mut y);
    let mut deck: Vec<Option<f64>> = pts.iter().zip(&under).map(|(p, u)| land.flat(*p).filter(|_| !u)).collect();
    // (where another deck crosses its own the lidar has the upper one)
    for part in (0..n).collect::<Vec<_>>().chunk_by(|a, b| crossed[*a] == crossed[*b]).filter(|c| crossed[c[0]]) {
        let (a, b) = (part[0], part[part.len() - 1]);
        let before = (a.saturating_sub(10)..a).rev().find_map(|i| deck[i]);
        let after = (b + 1..n.min(b + 11)).find_map(|i| deck[i]);
        let Some((h0, h1)) = before.or(after).zip(after.or(before)) else { continue };
        for i in part {
            let own = h0 + (h1 - h0) * (i - a) as f64 / (b - a).max(1) as f64;
            if deck[*i].is_some_and(|h| (h - own).abs() > OTHER) {
                deck[*i] = Some(own);
            }
        }
    }
    let stands_clear = |i: usize| deck[i].is_some_and(|d| d - y[i] > CLEAR);
    let mut found = Vec::new();
    let mut taken = vec![false; n];
    for s in spans {
        let (a, b) = (s.from as i64 - first as i64, s.to as i64 - first as i64);
        if b <= 0 || a >= n as i64 - 1 {
            continue;
        }
        let (mut a, mut b) = (a.max(0) as usize, b.min(n as i64 - 1) as usize);
        if !s.tunnel {
            let (a0, b0) = (a, b);
            while a > 0 && a0 - a < PAST_END && stands_clear(a - 1) {
                a -= 1;
            }
            while b + 1 < n && b - b0 < PAST_END && stands_clear(b + 1) {
                b += 1;
            }
        }
        taken[a..=b].fill(true);
        found.push((s.tunnel, a, b, s.name.clone()));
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
                found.push((false, i, j - 1, String::new()));
            }
        }
        i = j;
    }
    // (before the mouth or the abutment too, where another road of the map goes on through it)
    for (i, step) in [(0, 1), (n - 1, -1i64)].into_iter().filter(|(i, _)| !r.off_ground[*i]) {
        let Some(deck) = ends.over.get(&end_key(pts[i])) else { continue };
        if let Some(h) = deck.or_else(|| ends.ground.get(&end_key(pts[i])).map(|e| e.1)) {
            (0..4.min(n as i64)).for_each(|k| y[(i as i64 + step * k) as usize] = h);
        }
    }
    let ground = y.clone();
    // (of the deck between two of its points, whether the lidar shows enough of it)
    let seen = |a: usize, b: usize| 5 * deck[a..=b].iter().flatten().count() >= 3 * (b - a + 1);
    // Where a tunnel begins at a bridge's end it has that deck's height: the ground before the mouth is
    // the hillside's.
    let landing = |at: usize, first: bool| {
        let (_, a, b, _) = found.iter().find(|(tunnel, a, b, _)| !tunnel && at.abs_diff(if first { *b } else { *a }) <= 2 && seen(*a, *b))?;
        let mut on = deck[*a..=*b].iter().flatten();
        if first { on.next_back().copied() } else { on.next().copied() }
    };
    for (tunnel, a, b, _) in &found {
        let (a, b) = (*a, *b);
        // (just past the ends, a little in, so that the edge of the cutting or the bank is not
        // taken for the road)
        let past = |v: [i64; 3]| {
            let v: Vec<f64> = v.iter().filter(|q| **q >= 0 && **q < n as i64).map(|q| ground[*q as usize]).collect();
            (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
        };
        let (a_, b_) = (a as i64, b as i64);
        // (a road cut in two at a bridge's or a tunnel's end: the other part's)
        let beyond = |i: usize| ends.ground.get(&end_key(pts[i])).map(|e| e.1).or_else(|| ends.inside.get(&end_key(pts[i])).copied().filter(|_| *tunnel));
        let start = past([a_ - 1, a_ - 2, a_ - 3]).or_else(|| beyond(a));
        let end = past([b_ + 1, b_ + 2, b_ + 3]).or_else(|| beyond(b));
        y[a..=b].fill(f64::NAN);
        if !tunnel && seen(a, b) {
            (a..=b).for_each(|i| y[i] = deck[i].unwrap_or(f64::NAN));
        } else {
            let (start, end) = match tunnel {
                true => (landing(a, true).or(start), landing(b, false).or(end)),
                false => (start, end),
            };
            y[a] = start.or(end).unwrap_or(ground[a]);
            y[b] = end.or(start).unwrap_or(ground[b]);
        }
    }
    filled(&mut y);
    let wide = even(&y, POSTS_APART);
    for i in 0..n {
        if !found.iter().any(|f| (f.1..=f.2).contains(&i)) && !land.measured(pts[i]) {
            y[i] = wide[i];
        }
    }
    // (the mean first: a narrow dip or spike of the lidar's is no hill)
    let mut y = even(&even(&y, EVEN), EVEN);
    let plain = y.clone();
    no_steeper(&mut y, steepest(r.class) * r.ds);
    // A place on both legs of a turn has one height: level round it, and as far before and after as the
    // grade needs to get there.
    let most = steepest(r.class) * r.ds;
    let round = (0.5 * TIGHTEST * steepest(r.class) / r.ds).ceil() as usize;
    let mut level: Vec<(usize, usize)> = Vec::new();
    for (a, b) in crate::terrain::turns(n, r.ds, |i| (r.pts[i], r.normals[i], [r.half[0][i], r.half[1][i]])) {
        let (a, b) = (a.saturating_sub(round), (b + round).min(n - 1));
        match level.last_mut() {
            Some(l) if a <= l.1 => l.1 = b,
            _ => level.push((a, b)),
        }
    }
    if !level.is_empty() {
        for (a, b) in &level {
            let h = y[*a..=*b].iter().sum::<f64>() / (b - a + 1) as f64;
            y[*a..=*b].fill(h);
        }
        between(&mut y, &level, most);
    }
    let (mut y, to) = (plain, y);
    off_the_line(&mut y, &to, |i| pts[i], land);
    eased(&mut y, r.ds);
    found.sort_by_key(|f| f.1);
    // A bridge with nothing under it is the road on its bank.
    found.retain(|(tunnel, a, b, _)| *b > *a + 1 && (*tunnel || (*a..=*b).any(|i| y[i] - ground[i] > UNDER)));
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

/// Crown and bank as the lidar shows them where the line lies on the road's strip, up to [`BANK`], and
/// from the bend elsewhere: a mean over 10 m each way, of as much as was seen there.
fn tilted(r: &Laid, bend: &[f64], over: &[bool], land: &Land) -> (Vec<f64>, Vec<f64>) {
    let (mut crown, mut bank) = crossfall(bend);
    let strip = |i: usize| -> Option<f64> {
        let (a, b) = (-r.half[0][i], r.half[1][i]);
        let xs: [f64; 9] = std::array::from_fn(|k| a + (b - a) * k as f64 / 8.0);
        let at = xs.map(|d| [r.pts[i][0] + d * r.normals[i][0], r.pts[i][1] + d * r.normals[i][1]]);
        if over[i] || !at.iter().all(|p| land.measured(*p)) {
            return None;
        }
        let ys = at.map(|p| land.at(p));
        let (mx, my) = (xs.iter().sum::<f64>() / 9.0, ys.iter().sum::<f64>() / 9.0);
        let slope = xs.iter().zip(&ys).map(|(x, y)| (x - mx) * (y - my)).sum::<f64>() / xs.iter().map(|x| (x - mx).powi(2)).sum::<f64>();
        (slope.abs() <= STRIP && xs.iter().zip(&ys).all(|(x, y)| (y - my - slope * (x - mx)).abs() <= STRAIGHT)).then_some(slope)
    };
    let seen: Vec<Option<f64>> = (0..bend.len()).map(strip).collect();
    let share = even(&seen.iter().map(|s| s.is_some() as u8 as f64).collect::<Vec<_>>(), EVEN);
    let sum = even(&seen.iter().map(|s| s.unwrap_or(0.0)).collect::<Vec<_>>(), EVEN);
    for i in 0..bend.len() {
        let w = smooth((share[i] - 0.3) / 0.4);
        let tilt = (sum[i] / share[i].max(1e-9)).clamp(-BANK, BANK);
        bank[i] += w * (tilt - bank[i]);
        crown[i] += w * ((CROWN - tilt.abs()).max(0.0) - crown[i]);
    }
    let turn = |v: Vec<f64>| even(&even(&v, 5), 5);
    (turn(crown), turn(bank))
}

/// 0 up to 0, 1 from 1, level at both.
fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The grade at each point, from its neighbours' heights.
fn graded(s: &mut [RoadSample]) {
    for i in 0..s.len() {
        let (a, b) = (i.saturating_sub(1), (i + 1).min(s.len() - 1));
        s[i].dy = (s[b].y - s[a].y) / dist(s[b].p, s[a].p).max(1e-9);
    }
}

impl Roads {
    /// Brings a road to the surface of those laid out before it wherever their paving is one with its
    /// own, and back to its own height and tilt past that.
    /// Whether two roads meet is the map's to say: it is read from the lines it has (`mapped`), wherever
    /// the houses have moved them to.
    fn meet(&self, s: &mut [RoadSample], mapped: &[P2], off: &[bool], ds: f64, most: f64, land: &Land) {
        let n = s.len();
        // By road: where its paving reaches this one's, how near its line comes, and its surface there.
        // (in the roads' order: a sum of floats depends on it)
        let mut on: BTreeMap<usize, Vec<Option<(f64, f64, f64)>>> = BTreeMap::new();
        for (i, q) in s.iter().enumerate() {
            // (where no ground is known neither has a height of its own)
            if !land.at(q.p).is_finite() {
                continue;
            }
            // (the nearest point of each road and how near it is, and how near its line is in the map)
            let mut best: HashMap<usize, (usize, f64, f64)> = HashMap::new();
            for (r, k, d) in self.around(q.p) {
                let b = best.entry(r).or_insert((k, d, f64::MAX));
                if d < b.1 {
                    (b.0, b.1) = (k, d);
                }
                b.2 = b.2.min(dist(self.mapped[r][k], mapped[i]));
            }
            for (r, (k, d, in_map)) in best {
                let meets = in_map < TOUCH;
                let l = &self.roads[r].samples[k];
                let v = [q.p[0] - l.p[0], q.p[1] - l.p[1]];
                let (across, along) = (v[0] * l.n[0] + v[1] * l.n[1], v[0] * l.n[1] - v[1] * l.n[0]);
                let reach = l.hw[(across >= 0.0) as usize];
                // (past the other one's end its last height goes on)
                let up = l.y + l.slope * across.clamp(-reach, reach) + l.dy * along.clamp(-0.5 * ds, 0.5 * ds) - q.y;
                // (one road the map cuts in two, or two that end at one place, at any height)
                let ends = (i == 0 || i == n - 1) && (k == 0 || k == self.roads[r].samples.len() - 1) && v[0].hypot(v[1]) < 0.05;
                let near = d / (reach + q.hw[0].max(q.hw[1]));
                if (near < 1.0 || meets) && (!(off[i] || self.off_ground[r][k]) || up.abs() < LEVEL || ends) {
                    let tilt = l.slope * (l.n[0] * q.n[0] + l.n[1] * q.n[1]) + l.dy * (l.n[1] * q.n[0] - l.n[0] * q.n[1]);
                    let tilt = tilt.clamp(-STRIP, STRIP);
                    on.entry(r).or_insert_with(|| vec![None; n])[i] = Some((near.min(1.0), up, tilt));
                    if meets {
                        // (marks the stretch as one where the lines meet)
                        on.get_mut(&r).unwrap()[i].as_mut().unwrap().0 *= -1.0;
                    }
                }
            }
        }
        // The change of height and the tilt where roads meet, weighed by how near each one is.
        let mut met = vec![[0.0f64; 3]; n];
        // (and the points where it is nearest to each road it meets, and to each leg of one that turns back)
        let mut nearest = Vec::new();
        for lead in on.values() {
            for part in (0..n).collect::<Vec<_>>().chunk_by(|a, b| lead[*a].is_some() == lead[*b].is_some()) {
                let of = || part.iter().filter_map(|i| lead[*i].map(|v| (*i, v)));
                if of().any(|(_, v)| v.0 <= 0.0) || of().all(|(_, v)| v.1.abs() < LEVEL) {
                    for (i, (d, up, tilt)) in of() {
                        let w = 1.05 - d.abs();
                        met[i] = [met[i][0] + w, met[i][1] + w * up, met[i][2] + w * tilt];
                    }
                    for leg in of().filter(|(_, v)| v.0 <= 0.0).collect::<Vec<_>>().chunk_by(|a, b| b.0 == a.0 + 1) {
                        nearest.extend(leg.iter().max_by(|a, b| a.1.0.total_cmp(&b.1.0)).map(|(i, _)| *i));
                    }
                }
            }
        }
        let own: Vec<f64> = s.iter().map(|q| q.slope).collect();
        let runs: Vec<(usize, usize)> = (0..n).collect::<Vec<_>>().chunk_by(|a, b| (met[*a][0] > 0.0) == (met[*b][0] > 0.0)).filter(|c| met[c[0]][0] > 0.0).map(|c| (c[0], c[c.len() - 1])).collect();
        if runs.is_empty() {
            return;
        }
        // Where the paving of one road ends as that of the next begins the height would jump from the one to the other. It
        // stays at each where the line is nearest to it, and climbs between them: at a street's limit at most, whatever
        // the road, but for two roads too close for their heights.
        nearest.sort_unstable();
        nearest.dedup();
        let step = steepest(Class::Street) * ds;
        for &(a, b) in &runs {
            let mut h: Vec<f64> = (a..=b).map(|i| s[i].y + met[i][1] / met[i][0]).collect();
            if h.windows(2).any(|w| (w[1] - w[0]).abs() > step) {
                let held: Vec<_> = nearest.iter().filter(|i| (a..=b).contains(*i)).map(|i| (i - a, i - a)).collect();
                between(&mut h, &held, step);
                (a..=b).zip(h).for_each(|(i, h)| met[i][1] = (h - s[i].y) * met[i][0]);
            }
        }
        let mean = |i: usize, k: usize| met[i][k] / met[i][0];
        for i in 0..n {
            let (mut up, mut tilt) = ([0.0; 2], [0.0; 2]);
            for (a, b) in &runs {
                let at = i.clamp(*a, *b);
                let far = i.abs_diff(at) as f64 * ds;
                let u = mean(at, 1);
                let w = [1.0 - smooth(far / (1.5 * u.abs() / 0.08).clamp(BACK[0], BACK[1])), 1.0 - smooth(far / UNTILT)];
                up = [up[0] + w[0], up[1] + w[0] * u];
                tilt = [tilt[0] + w[1], tilt[1] + w[1] * (mean(at, 2) - own[i])];
            }
            s[i].y += up[1] / up[0].max(1.0);
            s[i].slope += tilt[1] / tilt[0].max(1.0);
            s[i].crown *= 1.0 - tilt[0].min(1.0);
        }
        // Between two meetings no steeper than such a road is.
        let mut y: Vec<f64> = s.iter().map(|q| q.y).collect();
        let mut to = y.clone();
        between(&mut to, &runs, most);
        off_the_line(&mut y, &to, |i| s[i].p, land);
        s.iter_mut().zip(y).for_each(|(q, y)| q.y = y);
        graded(s);
    }

    pub fn new(laid: &[Laid], rails: Vec<(Vec<P2>, f64)>, land: &Land) -> Roads {
        let (decks, ends) = (Decks::new(laid, rails), ends(laid, land));
        let mut out = Roads { roads: Vec::new(), pieces: Vec::new(), structures: Vec::new(), off_ground: Vec::new(), class: Vec::new(), mapped: Vec::new(), wide: Vec::new(), near: HashMap::new() };
        for r in laid {
            let ri = out.roads.len();
            let (pts, ds) = (&r.pts, r.ds);
            let n = pts.len();
            let ahead: Vec<P2> = r.normals.iter().map(|n| [n[1], -n[0]]).collect();
            let Profile { y, over: spans } = profile(r, &decks, &ends, land);
            let street = r.class == Class::Street;
            let bend: Vec<f64> = (0..n)
                .map(|i| {
                    let (a, b) = (ahead[i.saturating_sub(2)], ahead[(i + 2).min(n - 1)]);
                    (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]) / (((i + 2).min(n - 1) - i.saturating_sub(2)) as f64 * ds)
                })
                .collect();
            let bend = even(&bend, 3);
            let mut off = vec![false; n];
            spans.iter().for_each(|(_, a, b, _)| off[*a..=*b].fill(true));
            let (crown, bank) = if street { (vec![STREET_CROWN; n], vec![0.0; n]) } else { tilted(r, &bend, &off, land) };
            let mut flag = vec![0u8; n];
            for i in 0..n {
                if !r.edged[i] {
                    flag[i] |= flags::NO_EDGE;
                }
                if !r.centred[i] {
                    flag[i] |= flags::NO_CENTRE;
                }
                // (no overtaking where a bend hides the road ahead)
                if bend[i].abs() > 1.0 / 250.0 {
                    flag[i.saturating_sub(30)..(i + 30).min(n)].iter_mut().for_each(|f| *f |= flags::SOLID_CENTRE);
                }
            }
            let (whole_start, whole_end) = (r.first == 0, r.first + n > r.last);
            if whole_start && r.meets[0] {
                flag[0] |= flags::ATTACHED;
            }
            if whole_end && r.meets[1] {
                flag[n - 1] |= flags::ATTACHED;
            }
            let mut samples: Vec<RoadSample> = (0..n)
                .map(|i| RoadSample {
                    s: (r.first + i) as f64 * ds,
                    p: pts[i],
                    n: r.normals[i],
                    y: y[i],
                    dy: 0.0,
                    hw: [r.half[0][i], r.half[1][i]],
                    verge: if off[i] { r.verge.min(0.3) } else { r.verge },
                    crown: crown[i],
                    slope: bank[i],
                    median: 0.0,
                    flags: flag[i],
                    kerb: [r.walk[0][i], r.walk[1][i]],
                    surf: r.surface[i],
                })
                .collect();
            graded(&mut samples);
            out.meet(&mut samples, &r.mapped, &off, ds, steepest(r.class) * ds, land);
            // (all as wide as the road is, before a tunnel's strip is widened: a bridge at its mouth shares a point with it)
            let half = |tunnel: bool, a: usize, b: usize| [0, 1].map(|k| samples[a..=b].iter().map(|s| s.hw[k] + s.verge.max(s.kerb[k])).fold(0.0, f64::max) + if tunnel { 0.7 } else { 0.35 });
            let halves: Vec<[f64; 2]> = spans.iter().map(|(tunnel, a, b, _)| half(*tunnel, *a, *b)).collect();
            for ((tunnel, a, b, name), half) in spans.into_iter().zip(halves) {
                if tunnel {
                    // (the strip beside the paving goes on to the lining: nothing else is there to stand on or to see)
                    samples[a..=b].iter_mut().for_each(|s| s.verge = (half[0] - s.hw[0]).max(half[1] - s.hw[1]));
                }
                let kind = if tunnel { StructKind::Tunnel } else { StructKind::Bridge };
                out.structures.push(Structure { kind, road: ri as u32, s: [samples[a].s, samples[b].s], half, height: if kind == StructKind::Tunnel { BORE } else { PARAPET }, piers: Vec::new(), name });
            }
            for (i, p) in pts.iter().enumerate() {
                out.near.entry(square(*p)).or_default().push((ri as u32, i as u32));
            }
            let kind = match r.class {
                Class::Motorway | Class::Main => RoadKind::Main,
                Class::Road => RoadKind::Side,
                Class::Link => RoadKind::Link,
                Class::Street => RoadKind::Street,
            };
            out.pieces.push(RoadPiece {
                id: r.key,
                cut: if whole_start { 0 } else { cut::FIRST } | if whole_end { 0 } else { cut::LAST },
                first: r.first as u32,
                s0: 0.0,
                s1: r.last as f64 * ds,
                half: r.class.half(),
                ds0: ds,
            });
            out.off_ground.push(off);
            out.class.push(r.class);
            out.mapped.push(r.mapped.clone());
            out.wide.push(r.wide);
            out.roads.push(Road { name: r.name.clone(), kind, motorway: r.class == Class::Motorway, osm: r.ways.clone(), lanes: r.lanes, oneway: r.oneway, arrows: r.oneway && r.marked, samples });
        }
        out.stand_piers(land);
        out.fit_bores();
        out
    }

    /// The road points near `p`: road, point, distance.
    pub fn around(&self, p: P2) -> impl Iterator<Item = (usize, usize, f64)> + '_ {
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

    /// The road points on whose paving a body of half thickness `r` stands at `p`: road, point and
    /// the road's height there.
    pub fn standing(&self, p: P2, r: f64) -> impl Iterator<Item = (usize, usize, f64)> + '_ {
        self.around(p).filter_map(move |(ri, i, _)| {
            // (between this point and the next: how far across and along each has it)
            let from = |s: &RoadSample| {
                let v = [p[0] - s.p[0], p[1] - s.p[1]];
                (v[0] * s.n[0] + v[1] * s.n[1], v[1] * s.n[0] - v[0] * s.n[1])
            };
            let ss = &self.roads[ri].samples;
            let (a, b) = (&ss[i], ss.get(i + 1)?);
            let ((d0, u), (d1, v)) = (from(a), from(b));
            // (across a road's end the body's half thickness counts too)
            let end = i == 0 && u.abs() < r && u.abs() < v.abs() || i + 2 == ss.len() && v.abs() < r && v.abs() < u.abs();
            if u * v > 0.0 && !end || (u - v).abs() < 1e-9 {
                return None;
            }
            let mix = |a: f64, b: f64| a + u / (u - v) * (b - a);
            let (d, k) = (mix(d0, d1), usize::from(d0 >= 0.0));
            (d.abs() < mix(a.hw[k], b.hw[k]) + r).then(|| (ri, i, mix(a.y, b.y) - a.crown * d.abs() + a.slope * d))
        })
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

    /// A tunnel under a road that passes close over it is as high as there is room for: the road over it stays where
    /// it is. (Up to [`LEVEL`] m the two are one surface, as at a mouth.)
    fn fit_bores(&mut self) {
        let high = |s: &RoadSample, d: f64| s.y - s.crown * d.abs() + s.slope * d;
        for k in 0..self.structures.len() {
            let st = &self.structures[k];
            if st.kind != StructKind::Tunnel {
                continue;
            }
            let (own, half) = (st.road as usize, st.half);
            let mut room = f64::MAX;
            for q in self.roads[own].samples.iter().filter(|q| q.s >= st.s[0] && q.s <= st.s[1]) {
                for (o, i, _) in self.around(q.p).filter(|&(o, i, _)| !self.bored(o, i)) {
                    let s = &self.roads[o].samples[i];
                    let edge = [0, 1].map(|k| s.hw[k] + s.verge.max(s.kerb[k]));
                    // (from edge to edge, a metre at a time)
                    let n = (edge[0] + edge[1]).ceil();
                    for d in (0..=n as usize).map(|j| (edge[0] + edge[1]) * j as f64 / n - edge[0]) {
                        let v = [0, 1].map(|c| s.p[c] + d * s.n[c] - q.p[c]);
                        let (across, on) = (v[0] * q.n[0] + v[1] * q.n[1], v[1] * q.n[0] - v[0] * q.n[1]);
                        let over = high(s, d) - high(q, across);
                        if on.abs() < 0.6 && across.abs() <= half[usize::from(across >= 0.0)] && over > LEVEL {
                            room = room.min(over);
                        }
                    }
                }
            }
            self.structures[k].height = BORE.min(room - ROOF);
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
                out.push(Wall { pts, foot, top, thick, kind, behind: None });
            }
        }
        out
    }

    /// Whether a road is one for fast cars at a place: 70 km/h and more. `town`: whether a place
    /// lies in a town.
    ///
    /// The Italian decree on road barriers is for roads with a design speed of 70 km/h or more
    /// (DM 223/1992, art. 2). By the road classes of DM 6792/2001 those are the motorways, and
    /// outside towns the main, the provincial and the wider local roads (from 8.5 m across). Which
    /// of the map's types they are is our reading: motorways everywhere; outside towns the types
    /// down to tertiary, and the slip roads. An unclassified road is a lane, narrower than that, unless the map gives it the width.
    pub fn fast(&self, road: usize, p: P2, town: impl Fn(P2) -> bool) -> bool {
        match self.class[road] {
            Class::Motorway => true,
            Class::Street => self.wide[road] && !town(p),
            Class::Main | Class::Road | Class::Link => !town(p),
        }
    }

    /// Guard rails: on the roads for fast cars ([`Roads::fast`]), where the ground falls away beside
    /// them, none across a road's mouth or a junction; and along any road where the map draws one
    /// beside it. `town`: whether a place lies in a town; `drawn`: whether a rail of the map's is there.
    pub fn rails(&self, land: &Land, plan: &Plan, town: impl Fn(P2) -> bool, drawn: impl Fn(P2) -> bool) -> Vec<Line3> {
        /// A bank that needs a rail falls by so much [m], and so steeply (DM 2367/2004, art. 3).
        const FALL: f64 = 1.0;
        const SLOPE: f64 = 2.0 / 3.0;
        /// As long as a rail is at least, and so much between two banks still has one [points, a
        /// metre each] (half a rail as tested, 90 m: a road project's figure).
        const LONG: usize = 45;
        /// A shorter bank is a ditch's or a drain's mouth (an estimate).
        const BANK: usize = 8;
        let mut out = Vec::new();
        let within = |p: P2| plan.inset(p) > 0.0;
        for (ri, r) in self.roads.iter().enumerate() {
            for (k, side) in [(0, -1.0), (1, 1.0)] {
                let at = |s: &RoadSample, d: f64| [s.p[0] + side * d * s.n[0], s.p[1] + side * d * s.n[1]];
                let wall = [flags::WALL_LEFT, flags::WALL_RIGHT][k];
                let has: Vec<bool> = r.samples.iter().map(|s| drawn(at(s, s.hw[k] + 0.4))).collect();
                let free: Vec<bool> = r.samples.iter().enumerate().map(|(i, s)| s.flags & wall == 0 && !self.off_ground[ri][i] && !within(s.p) && (has[i] || self.fast(ri, s.p, &town)) && self.gap(at(s, s.hw[k] + 0.4), |q, _| q == ri) > 0.3).collect();
                let bank = |s: &RoadSample| {
                    let edge = s.hw[k] + s.verge;
                    let falls = |d: f64| s.y - s.crown * edge + side * s.slope * edge - land.at(at(s, edge + d));
                    // (from the road's edge down, or from where a bank begins within 4 m of it)
                    let bank = |from: f64, y: f64, d: f64| falls(d) >= FALL && falls(d) - y >= SLOPE * (d - from);
                    (2..=12).map(|d| 0.5 * d as f64).any(|d| bank(0.0, 0.0, d) || d >= 2.0 && bank(d - 2.0, falls(d - 2.0), d))
                };
                let falls: Vec<usize> = (0..free.len()).filter(|&i| free[i] && (has[i] || bank(&r.samples[i]))).collect();
                let banks = falls.chunk_by(|a, b| b - a <= 4).filter(|r| r.len() >= BANK).map(|r| (r[0], r[r.len() - 1]));
                for run in banks.collect::<Vec<_>>().chunk_by(|a, b| b.0 - a.1 <= LONG) {
                    let (a, b) = (run[0].0, run[run.len() - 1].1);
                    let more = LONG.saturating_sub(b - a).div_ceil(2).max(4);
                    let (a, b) = (a.saturating_sub(more), (b + more).min(free.len() - 1));
                    for part in (a..=b).collect::<Vec<_>>().split(|&i| !free[i]).filter(|p| p.len() >= 8) {
                        let pts = part.iter().map(|&i| {
                            let s = &r.samples[i];
                            let d = s.hw[k] + 0.4;
                            let p = at(s, d);
                            [p[0], s.y - s.crown * d + side * s.slope * d, p[1]]
                        });
                        // (the road on the rail's right, on both its sides)
                        let mut pts: Vec<[f64; 3]> = pts.collect();
                        if k == 1 {
                            pts.reverse();
                        }
                        out.push(Line3 { pts });
                    }
                }
            }
        }
        out
    }

    /// The surface of a piece of a junction: at the roads' own surfaces weighed by how near
    /// each passes, going over to the ground beyond the paving. `yard`: how far a place lies outside paving of ours [m]
    /// ([`super::meets::MOST`] and more: that): there it goes over to the ground from a road's edge on. (A square of the map lies at
    /// a road's level as far as the road's points reach, and rises to the ground within a metre there: a ledge.)
    pub fn patch(&self, j: &Piece, land: &Land, yard: impl Fn(P2) -> f64) -> Patch {
        /// So far past a road's edge paving of ours has come to the ground [m]: a metre less than the road's points reach.
        const EASE: f64 = 5.0;
        let smooth = |t: f64| t.clamp(0.0, 1.0).powi(2) * (3.0 - 2.0 * t.clamp(0.0, 1.0));
        const N: usize = (SIDE / NET) as usize + 1;
        const M: usize = SIDE as usize + 1;
        let b = box_of(j.square);
        // The roads' heights on nodes 1 m apart, from every road point that reaches them.
        let (mut sum, mut all) = (vec![0.0f64; M * M], vec![0.0f64; M * M]);
        let (lo, hi) = (square([b[0] - 32.0, b[2] - 32.0]), square([b[1] + 32.0, b[3] + 32.0]));
        let mut near: Vec<(u32, u32)> = (lo.1..=hi.1).flat_map(|k| (lo.0..=hi.0).map(move |i| (i, k))).filter_map(|q| self.near.get(&q)).flatten().copied().collect();
        near.sort_unstable();
        for (r, i) in near {
            let (r, i) = (r as usize, i as usize);
            let s = &self.roads[r].samples[i];
            let reach = s.hw[0].max(s.hw[1]) + 6.0;
            let (u, v) = (s.p[0] - b[0], s.p[1] - b[2]);
            if self.off_ground[r][i] || u < -reach || v < -reach || u > SIDE + reach || v > SIDE + reach {
                continue;
            }
            for k in (v - reach).ceil().max(0.0) as usize..=(v + reach).floor().min(SIDE) as usize {
                for i in (u - reach).ceil().max(0.0) as usize..=(u + reach).floor().min(SIDE) as usize {
                    let d2 = (i as f64 - u).powi(2) + (k as f64 - v).powi(2);
                    let near = (1.0 - d2 / (reach * reach)).max(0.0);
                    let w = near.powi(4) / (0.25 + d2);
                    let across = (i as f64 - u) * s.n[0] + (k as f64 - v) * s.n[1];
                    sum[k * M + i] += w * (s.y + s.slope * across.clamp(-s.hw[0], s.hw[1]));
                    all[k * M + i] += w;
                }
            }
        }
        let (mut h, mut kerb, mut kerbed) = (vec![0f32; N * N], vec![0f32; N * N], false);
        let close = Close::new(self, b);
        for (n, h) in h.iter_mut().enumerate() {
            let (i, k) = (n % N, n / N);
            let p = [b[0] + i as f64 * NET, b[2] + k as f64 * NET];
            let ground = land.at(p);
            let (mut y, mut w) = (0.0, 0.0);
            for (a, c) in [(i / 2, k / 2), (i.div_ceil(2), k / 2), (i / 2, k.div_ceil(2)), (i.div_ceil(2), k.div_ceil(2))] {
                y += 0.25 * sum[c * M + a];
                w += 0.25 * all[c * M + a];
            }
            // (the ground as a very light road of its own: no jump where the last road's
            // reach ends)
            let ground = if ground.is_finite() { ground } else if w > 0.0 { y / w } else { 0.0 };
            let mut road = (y + 1e-5 * ground) / (w + 1e-5);
            let off = yard(p);
            if off < MOST {
                let past = self.around(p).filter(|(r, i, _)| !self.off_ground[*r][*i]).map(|(r, i, d)| {
                    let s = &self.roads[r].samples[i];
                    d - s.hw[((p[0] - s.p[0]) * s.n[0] + (p[1] - s.p[1]) * s.n[1] >= 0.0) as usize]
                });
                road += smooth(past.fold(EASE, f64::min) / EASE) * (1.0 - smooth(off / FADE)) * (ground - road);
            }
            let t = (j.sdf[n] as f64 / FADE).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            *h = (road + t * (ground - road)) as f32;
            if j.sdf[n] > -0.5 && (j.sdf[n] as f64) < MOST {
                if let Some((r, i)) = close.nearest(p) {
                    let s = &self.roads[r].samples[i];
                    let across = (p[0] - s.p[0]) * s.n[0] + (p[1] - s.p[1]) * s.n[1];
                    let k = (across >= 0.0) as usize;
                    // (beside paving of ours a pavement is as wide as it is drawn; round a junction of the map it is
                    // felt as far as the paving's distances reach)
                    if s.kerb[k] > 0.0 && (off >= MOST || across.abs() <= s.hw[k] + s.kerb[k]) {
                        kerb[n] = crate::terrain::KERB_UP as f32;
                        kerbed = true;
                    }
                }
            }
        }
        // (without a kerb, as most are: none is kept)
        kerb.retain(|_| kerbed);
        let mut patch = Patch { x0: b[0], z0: b[2], cell: NET, nx: N, nz: N, h, sdf: j.sdf.clone(), blend: BLEND, kerb, within: j.within.clone() };
        patch.quantise();
        patch
    }
}
