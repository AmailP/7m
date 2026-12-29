//! A race's route, found in the map: from line to line of its file (`race_file`) along the streets
//! the file names by their numbers, the shortest way, and laid as a car drives it.
//!
//! The map's bricks give each street's points to the centimetre, the same in two bricks at the cut
//! between them, so the streets join where their points are the same. Against a one-way street
//! costs `AGAINST` times its length: the way round is taken where there is one, and a last stretch
//! that is only to be had against it is still found.
//!
//! The map's corners are drawn by hand. The join lays a smooth road over them (`m7_scene::join`),
//! and the line found is smoothed by the same bell, so it lies on the asphalt.

use m7_osm_format::{key, way, Brick as Map};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

type P2 = [f64; 2];

/// Driving a metre against a one-way street counts as this many (a choice: a way round of up to ten
/// times as long is taken instead).
const AGAINST: f64 = 10.0;
/// A line's middle is this near one of the race's streets [m] (a choice: a point set on a lane or a
/// verge of a divided road; a street further off is another).
const NEAR: f64 = 25.0;
/// A street that runs against a line's heading is taken as this much farther from it [m] (a choice:
/// about two carriageways of a divided road, one of which runs the race's way).
const WRONG_SIDE: f64 = 15.0;
/// A corner of the map sharper than this is a corner of the route: the smoothing stops there (a
/// choice: 45 degrees, a junction's turn, not a bend's).
const CORNER: f64 = std::f64::consts::FRAC_PI_4;
/// A car is on a street whose middle is this near [m] (a choice: the outer lane of a wide road).
const DRIVEN: f64 = 15.0;
/// The line laid keeps the points that hold it to this [m].
const THIN: f64 = 0.02;

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// One of the map's pieces of a street, from point to point.
#[derive(Clone, Copy, Debug)]
struct Piece {
    /// Its ends [cm].
    ends: [[i32; 2]; 2],
    way: u64,
    /// +1: one way from the first end to the second; -1: the other way; 0: both.
    oneway: i32,
    /// A street of a town, not a road between places: smoothed less.
    street: bool,
}

impl Piece {
    fn ends_m(&self) -> [P2; 2] {
        self.ends.map(|p| p.map(|v| v as f64 * 0.01))
    }
}

/// The streets a race may take, of the bricks added.
#[derive(Clone, Debug, Default)]
pub struct Streets(Vec<Piece>);

impl Streets {
    /// Adds the streets of `ways` in a brick.
    pub fn add(&mut self, map: &Map, ways: &HashSet<u64>) {
        self.add_if(map, |s| ways.contains(&s.id));
    }

    /// Adds every street and road of a brick that is wide enough for a car: no footpath, no steps.
    pub fn add_all(&mut self, map: &Map) {
        self.add_if(map, |s| s.kind <= way::TRACK);
    }

    fn add_if(&mut self, map: &Map, takes: impl Fn(&m7_osm_format::Stretch) -> bool) {
        for r in &map.roads {
            // (a stretch begins at a point's number in the whole road; a cut end is not one of them)
            let number = |i: usize| (r.first as usize + i).saturating_sub(usize::from(r.cut[0]));
            for (i, w) in r.pts.windows(2).enumerate() {
                let k = r.ways.partition_point(|s| s.from as usize <= number(i)).max(1) - 1;
                let Some(s) = r.ways.get(k).filter(|s| takes(s) && w[0] != w[1]) else { continue };
                let tag = |k| s.tags.get(k).unwrap_or(0);
                self.0.push(Piece {
                    ends: [w[0], w[1]],
                    way: s.id,
                    oneway: match tag(key::ONEWAY) {
                        0 => tag(key::ROUNDABOUT).signum(),
                        k => k.signum(),
                    },
                    street: !(way::MOTORWAY..=way::TERTIARY_LINK).contains(&s.kind),
                });
            }
        }
    }

    /// Streets by their numbers, their points [m] and whether they are one way.
    #[cfg(test)]
    pub(crate) fn made(all: &[(u64, &[P2], bool)]) -> Streets {
        let piece = |way: u64, w: &[P2], one: bool| Piece { ends: [w[0], w[1]].map(|p| p.map(|v| (v * 100.0).round() as i32)), way, oneway: one.into(), street: false };
        Streets(all.iter().flat_map(|(n, p, one)| p.windows(2).map(|w| piece(*n, w, *one)).collect::<Vec<_>>()).collect())
    }

    /// The streets a car went along that left the trace `t`, in no order: for each point of it the nearest
    /// street that runs its way, `DRIVEN` at most from it.
    pub fn driven(&self, t: &[P2]) -> Vec<u64> {
        // (the streets by the squares they come near: a drive has thousands of points, a town more streets)
        const SQUARE: f64 = 50.0;
        let square = |v: f64| (v / SQUARE).floor() as i32;
        let mut by: HashMap<[i32; 2], Vec<&Piece>> = HashMap::new();
        for s in &self.0 {
            let [a, b] = s.ends_m();
            let span = |d: usize| square(a[d].min(b[d]) - DRIVEN)..=square(a[d].max(b[d]) + DRIVEN);
            for x in span(0) {
                for z in span(1) {
                    by.entry([x, z]).or_default().push(s);
                }
            }
        }
        let mut out: Vec<u64> = Vec::new();
        for w in t.windows(2) {
            let (p, l) = (w[1], dist(w[0], w[1]).max(1e-9));
            let go = [(w[1][0] - w[0][0]) / l, (w[1][1] - w[0][1]) / l];
            let near = by.get(&p.map(square)).into_iter().flatten().filter_map(|s| {
                let [a, b] = s.ends_m();
                let (d, l) = ([b[0] - a[0], b[1] - a[1]], dist(a, b));
                let f = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (l * l)).clamp(0.0, 1.0);
                let off = dist(p, [a[0] + f * d[0], a[1] + f * d[1]]);
                let along = ((d[0] * go[0] + d[1] * go[1]) / l).abs() > CORNER.cos();
                (along && off <= DRIVEN).then_some((off, s.way))
            });
            if let Some((_, way)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) {
                if !out.contains(&way) {
                    out.push(way);
                }
            }
        }
        out
    }

    /// Those of `ways` alone.
    pub fn of(&self, ways: &[u64]) -> Streets {
        let ways: HashSet<u64> = ways.iter().copied().collect();
        Streets(self.0.iter().filter(|p| ways.contains(&p.way)).copied().collect())
    }
}

/// A point the route passes, and the way it does (a unit vector); `either`: this way or back.
#[derive(Clone, Copy, Debug)]
pub struct Stop {
    pub at: P2,
    pub dir: P2,
    pub either: bool,
}

/// Why there is no route: at which stop, and what is wrong.
#[derive(Clone, Debug, PartialEq)]
pub struct NoRoute {
    pub stop: usize,
    pub what: String,
}

/// The route as the map has it: its points, the street and its kind from each to the next, and how
/// far along it each stop is [m].
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub pts: Vec<P2>,
    pub ways: Vec<u64>,
    street: Vec<bool>,
    pub at: Vec<f64>,
    pub stops: Vec<f64>,
}

/// A point of the net the route is looked for in: one of the map's, or a stop on a street.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Node {
    Map([i32; 2]),
    Stop(usize),
}

/// The shortest way through the stops in their order.
pub fn find(streets: &Streets, stops: &[Stop]) -> Result<Found, NoRoute> {
    let none = |stop: usize, what: &str| NoRoute { stop, what: what.into() };
    // Each stop on the street nearest it, and where on it.
    let mut on: HashMap<usize, Vec<(f64, usize, P2)>> = HashMap::new();
    for (k, s) in stops.iter().enumerate() {
        let near = streets.0.iter().enumerate().filter_map(|(i, p)| {
            let [a, b] = p.ends_m();
            let (d, l) = ([b[0] - a[0], b[1] - a[1]], dist(a, b));
            let f = (((s.at[0] - a[0]) * d[0] + (s.at[1] - a[1]) * d[1]) / (l * l)).clamp(0.0, 1.0);
            let q = [a[0] + f * d[0], a[1] + f * d[1]];
            let off = dist(q, s.at);
            let along = (d[0] * s.dir[0] + d[1] * s.dir[1]) / l;
            // (across the line, not along it: a side street at the junction is not the one crossed)
            let wrong = !s.either && along * f64::from(p.oneway) < 0.0 || along.abs() < 0.5;
            (off <= NEAR).then_some((off + if wrong { WRONG_SIDE } else { 0.0 }, i, f, q))
        });
        let (_, i, f, q) = near.min_by(|a, b| a.0.total_cmp(&b.0)).ok_or_else(|| none(k, &format!("no street of \"ways\" within {NEAR} m of it on this map")))?;
        on.entry(i).or_default().push((f, k, q));
    }
    // The net: every piece both ways, cut at the stops on it.
    let mut net: HashMap<Node, Vec<(Node, f64, usize)>> = HashMap::new();
    let mut at: HashMap<Node, P2> = HashMap::new();
    for (i, p) in streets.0.iter().enumerate() {
        let [a, b] = p.ends_m();
        let mut row = vec![(Node::Map(p.ends[0]), a)];
        if let Some(s) = on.get_mut(&i) {
            s.sort_by(|a, b| a.0.total_cmp(&b.0));
            row.extend(s.iter().map(|&(_, k, q)| (Node::Stop(k), q)));
        }
        row.push((Node::Map(p.ends[1]), b));
        at.extend(row.iter().copied());
        for w in row.windows(2) {
            let l = dist(w[0].1, w[1].1);
            let cost = |way: i32| if p.oneway * way < 0 { AGAINST * l } else { l };
            net.entry(w[0].0).or_default().push((w[1].0, cost(1), i));
            net.entry(w[1].0).or_default().push((w[0].0, cost(-1), i));
        }
    }
    let first = at.get(&Node::Stop(0)).ok_or_else(|| none(0, "no place to start from"))?;
    let mut out = Found { pts: vec![*first], ways: vec![], street: vec![], at: vec![0.0], stops: vec![0.0] };
    for k in 1..stops.len() {
        let leg = shortest(&net, Node::Stop(k - 1), Node::Stop(k)).ok_or_else(|| none(k, "the streets of \"ways\" do not lead here from the line before"))?;
        for (node, piece) in leg {
            let (p, q) = (streets.0[piece], at[&node]);
            let l = dist(q, out.pts[out.pts.len() - 1]);
            // (a stop on a point of the map: no piece between them)
            if l > 0.0 {
                out.at.push(out.at[out.at.len() - 1] + l);
                out.pts.push(q);
                out.ways.push(p.way);
                out.street.push(p.street);
            }
        }
        out.stops.push(out.at[out.at.len() - 1]);
    }
    for (k, s) in stops.iter().enumerate().filter(|(_, s)| !s.either) {
        // (to the line and on from it)
        let i = out.at.partition_point(|a| *a < out.stops[k] - 1e-9);
        for j in [i.wrapping_sub(1), i] {
            if let (Some(a), Some(b)) = (out.pts.get(j), out.pts.get(j.wrapping_add(1))) {
                if (b[0] - a[0]) * s.dir[0] + (b[1] - a[1]) * s.dir[1] < 0.0 {
                    return Err(none(k, "the streets of \"ways\" lead over it the other way: its heading, or a street missing"));
                }
            }
        }
    }
    Ok(out)
}

/// The shortest way from `a` to `b`: the nodes after `a`, each with the piece that leads to it.
fn shortest(net: &HashMap<Node, Vec<(Node, f64, usize)>>, a: Node, b: Node) -> Option<Vec<(Node, usize)>> {
    // (costs in whole micrometres: they have an order; ties go by the node, the same each time)
    let mut best: HashMap<Node, (u64, Option<(Node, usize)>)> = HashMap::from([(a, (0, None))]);
    let mut open = BinaryHeap::from([Reverse((0u64, a))]);
    while let Some(Reverse((c, n))) = open.pop() {
        if n == b {
            break;
        }
        if c > best[&n].0 {
            continue;
        }
        for &(to, cost, piece) in net.get(&n)? {
            let c = c + (cost * 1e6).round() as u64;
            if best.get(&to).is_none_or(|b| c < b.0) {
                best.insert(to, (c, Some((n, piece))));
                open.push(Reverse((c, to)));
            }
        }
    }
    let mut out = Vec::new();
    let mut n = b;
    while let (_, Some((from, piece))) = best.get(&n)? {
        out.push((n, *piece));
        n = *from;
    }
    out.reverse();
    Some(out)
}

/// A route laid as it is driven: its points, and how far along the route as found each lies [m].
#[derive(Clone, Debug, PartialEq)]
pub struct Laid {
    pub pts: Vec<P2>,
    pub found_at: Vec<f64>,
}

impl Found {
    /// The way the route goes over stop `k` (a unit vector).
    pub fn way_over(&self, k: usize) -> P2 {
        // (the piece that begins at the stop; at the finish the one that ends there)
        let i = self.at.partition_point(|a| *a < self.stops[k] - 1e-9).min(self.pts.len().saturating_sub(2));
        // (lines on one point: no way at all)
        let (Some(&a), Some(&b)) = (self.pts.get(i), self.pts.get(i + 1)) else { return [0.0, 0.0] };
        [0, 1].map(|d| (b[d] - a[d]) / dist(a, b))
    }

    /// The street of each stretch and where it ends along the route [m], in order.
    pub fn stretches(&self) -> Vec<(u64, [f64; 2])> {
        let mut out: Vec<(u64, [f64; 2])> = Vec::new();
        for (i, &w) in self.ways.iter().enumerate() {
            match out.last_mut().filter(|l| l.0 == w) {
                Some(l) => l.1[1] = self.at[i + 1],
                None => out.push((w, [self.at[i], self.at[i + 1]])),
            }
        }
        out
    }

    /// How far this route and `other` go the same way, from `from` along this one and from the start
    /// of the other [m, along each].
    pub fn parts_from(&self, from: f64, other: &Found) -> (f64, f64) {
        let i = self.at.partition_point(|a| *a < from - 1e-9);
        let same = |(a, b): &(&P2, &P2)| dist(**a, **b) < 1e-6;
        let n = self.pts[i..].iter().zip(&other.pts).take_while(same).count().max(1);
        (self.at[i + n - 1], other.at[n - 1])
    }

    /// The route from `from` [m] along it, smoothed as the roads are: each stretch between two
    /// corners, or of one kind of street, by itself.
    pub fn laid(&self, from: f64) -> Laid {
        let first = self.at.partition_point(|a| *a < from - 1e-9).min(self.pts.len().saturating_sub(1));
        let pts = &self.pts[first..];
        let turn = |i: usize| {
            let (a, b, c) = (pts[i - 1], pts[i], pts[i + 1]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]).abs()
        };
        let ends = |i: &usize| {
            let i = *i;
            i + 1 == pts.len() || self.street[first + i - 1] != self.street[first + i] || turn(i) > CORNER
        };
        let mut out = Laid { pts: pts.iter().take(1).copied().collect(), found_at: vec![self.at[first]] };
        let mut a = 0;
        for b in (1..pts.len()).filter(ends) {
            let whole = self.at[first + b] - self.at[first + a];
            // (the join's bells: 2.5 m in a street, 7 m on a road; a point each metre, or two)
            let (bell, step) = if self.street[first + a] { (2.5, 1.0) } else { (7.0, 2.0) };
            let n = ((whole / step).round() as usize).max(2);
            let along: Vec<f64> = (0..=n).map(|i| whole * i as f64 / n as f64).collect();
            let mut k = a;
            let row: Vec<P2> = along
                .iter()
                .map(|s| {
                    let s = self.at[first + a] + s;
                    while k + 1 < b && self.at[first + k + 1] < s {
                        k += 1;
                    }
                    let f = ((s - self.at[first + k]) / (self.at[first + k + 1] - self.at[first + k])).clamp(0.0, 1.0);
                    [0, 1].map(|d| pts[k][d] + f * (pts[k + 1][d] - pts[k][d]))
                })
                .collect();
            let row = smooth(&row, (bell / step).min(n as f64 / 6.0));
            out.pts.extend(&row[1..]);
            out.found_at.extend(along[1..].iter().map(|s| self.at[first + a] + s));
            a = b;
        }
        out.thin();
        out
    }
}

/// A line smoothed by a bell of width `sigma` points, its ends kept, a curve's radius too: what the
/// bell takes off is worked out by smoothing again, and put back (as `m7_scene::join` lays a road).
fn smooth(pts: &[P2], sigma: f64) -> Vec<P2> {
    let r = (3.0 * sigma).ceil() as i64;
    let bell: Vec<f64> = (-r..=r).map(|i| (1.0 + (i as f64 / sigma).powi(2)).powi(-4)).collect();
    let sum: f64 = bell.iter().sum();
    let last = pts.len() as i64 - 1;
    let mean = |v: &[P2]| -> Vec<P2> {
        // (past an end the line goes on as its mirror image through it)
        let at = |i: i64, d: usize| match i {
            i if i < 0 => 2.0 * v[0][d] - v[(-i).min(last) as usize][d],
            i if i > last => 2.0 * v[last as usize][d] - v[(2 * last - i).max(0) as usize][d],
            i => v[i as usize][d],
        };
        (0..=last).map(|i| [0, 1].map(|d| bell.iter().zip(-r..=r).map(|(b, j)| b * at(i + j, d)).sum::<f64>() / sum)).collect()
    };
    let once = mean(pts);
    let twice = mean(&once);
    once.iter().zip(&twice).map(|(a, b)| [2.0 * a[0] - b[0], 2.0 * a[1] - b[1]]).collect()
}

impl Laid {
    /// Leaves out the points the line does not need to stay within `THIN`.
    fn thin(&mut self) {
        let n = self.pts.len();
        let mut keep = vec![false; n];
        let mut open = vec![(0, n.saturating_sub(1))];
        while let Some((a, b)) = open.pop() {
            keep[a] = true;
            keep[b] = true;
            let (p, q) = (self.pts[a], self.pts[b]);
            let l2 = dist(p, q).powi(2);
            let off = |i: &usize| {
                let r = self.pts[*i];
                let f = if l2 > 0.0 { (((r[0] - p[0]) * (q[0] - p[0]) + (r[1] - p[1]) * (q[1] - p[1])) / l2).clamp(0.0, 1.0) } else { 0.0 };
                dist(r, [p[0] + f * (q[0] - p[0]), p[1] + f * (q[1] - p[1])])
            };
            if let Some((i, d)) = (a + 1..b).map(|i| (i, off(&i))).max_by(|x, y| x.1.total_cmp(&y.1)) {
                if d > THIN {
                    open.extend([(a, i), (i, b)]);
                }
            }
        }
        let mut k = keep.iter();
        self.pts.retain(|_| *k.next().unwrap());
        let mut k = keep.iter();
        self.found_at.retain(|_| *k.next().unwrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn streets(all: &[(u64, &[P2], bool)]) -> Streets {
        Streets::made(all)
    }

    fn stop(at: P2, dir: P2) -> Stop {
        Stop { at, dir, either: false }
    }

    const EAST: P2 = [1.0, 0.0];

    /// The shortest way, the streets in their order, each stop where it is; a stop a few metres off its
    /// street is on it.
    #[test]
    fn the_shortest_way_through_the_stops() {
        let s = streets(&[
            (1, &[[0.0, 0.0], [100.0, 0.0]], false),
            (2, &[[100.0, 0.0], [200.0, 0.0]], false),
            (3, &[[100.0, 0.0], [150.0, 90.0], [200.0, 0.0]], false),
        ]);
        let stops = [stop([10.0, 3.0], EAST), stop([180.0, -4.0], EAST)];
        let f = find(&s, &stops).unwrap();
        assert_eq!(f.stretches(), [(1, [0.0, 90.0]), (2, [90.0, 170.0])]);
        assert_eq!(f.stops, [0.0, 170.0]);
        let round = find(&s.of(&[1, 3]), &[stops[0], stop([200.0, 0.0], [0.5, -0.86])]).unwrap();
        assert_eq!(round.stretches().iter().map(|s| s.0).collect::<Vec<_>>(), [1, 3]);
    }

    /// A one-way street is not taken against its way where there is another; it is where it is the only one.
    #[test]
    fn against_a_one_way_only_where_nothing_else_leads_there() {
        let one: (u64, &[P2], bool) = (2, &[[200.0, 0.0], [100.0, 0.0]], true);
        let ends = streets(&[(1, &[[0.0, 0.0], [100.0, 0.0]], false), one, (4, &[[200.0, 0.0], [300.0, 0.0]], false)]);
        let stops = [stop([0.0, 0.0], EAST), stop([300.0, 0.0], EAST)];
        let ways = |s: &Streets| find(s, &stops).unwrap().stretches().iter().map(|s| s.0).collect::<Vec<_>>();
        assert_eq!(ways(&ends), [1, 2, 4]);
        let mut with = ends.clone();
        with.0.extend(streets(&[(3, &[[100.0, 0.0], [150.0, 90.0], [200.0, 0.0]], false)]).0);
        assert_eq!(ways(&with), [1, 3, 4]);
    }

    /// On a divided road a line is on the carriageway that runs its way, though the other is nearer.
    #[test]
    fn a_line_is_on_the_carriageway_that_runs_its_way() {
        let s = streets(&[(1, &[[0.0, 0.0], [300.0, 0.0]], true), (2, &[[300.0, -8.0], [0.0, -8.0]], true)]);
        let f = find(&s, &[stop([50.0, -5.0], EAST), stop([250.0, -5.0], EAST)]).unwrap();
        assert_eq!(f.stretches(), [(1, [0.0, 200.0])]);
        let back = [stop([250.0, -3.0], [-1.0, 0.0]), stop([50.0, -3.0], [-1.0, 0.0])];
        assert_eq!(find(&s, &back).unwrap().stretches(), [(2, [0.0, 200.0])]);
    }

    /// What cannot be driven is said at its stop: no street near, no way there, crossed the other way.
    #[test]
    fn a_stop_that_is_not_reached_is_named() {
        let s = streets(&[(1, &[[0.0, 0.0], [100.0, 0.0]], false), (2, &[[500.0, 0.0], [600.0, 0.0]], false)]);
        let start = stop([10.0, 0.0], EAST);
        let no = |b: Stop| find(&s, &[start, b]).unwrap_err();
        assert_eq!(no(stop([50.0, 40.0], EAST)).stop, 1);
        assert!(no(stop([50.0, 40.0], EAST)).what.contains("no street"));
        assert!(no(stop([550.0, 0.0], EAST)).what.contains("do not lead"));
        assert!(no(stop([50.0, 0.0], [-1.0, 0.0])).what.contains("other way"));
        assert!(find(&s, &[start, Stop { either: true, ..stop([50.0, 0.0], [-1.0, 0.0]) }]).is_ok());
    }

    /// The line laid keeps its ends and its corners, and a drawn bend's points stay near it.
    #[test]
    fn a_line_is_laid_smooth_with_its_corners() {
        let bend: Vec<P2> = (0..=9).map(|i| (i as f64 * 10f64.to_radians()).sin_cos()).map(|(s, c)| [100.0 + 80.0 * s, 80.0 - 80.0 * c]).collect();
        let mut pts = vec![[0.0, 0.0]];
        pts.extend(&bend);
        // (then a sharp corner to the east)
        pts.extend([[180.0, 200.0], [300.0, 200.0]]);
        let s = streets(&[(1, &pts, false)]);
        let f = find(&s, &[stop([0.0, 0.0], EAST), stop([300.0, 200.0], EAST)]).unwrap();
        let l = f.laid(0.0);
        assert!(dist(l.pts[0], [0.0, 0.0]) < 1e-9 && dist(l.pts[l.pts.len() - 1], [300.0, 200.0]) < 1e-9);
        assert!(l.pts.iter().any(|p| dist(*p, [180.0, 200.0]) < 1e-6), "the corner is a corner");
        let len: f64 = l.pts.windows(2).map(|w| dist(w[0], w[1])).sum();
        assert!((len - f.at[f.at.len() - 1]).abs() < 1.0, "{len}");
        for p in &bend {
            let d = l.pts.windows(2).map(|w| {
                let l = dist(w[0], w[1]);
                let u = (((p[0] - w[0][0]) * (w[1][0] - w[0][0]) + (p[1] - w[0][1]) * (w[1][1] - w[0][1])) / (l * l)).clamp(0.0, 1.0);
                dist(*p, [w[0][0] + u * (w[1][0] - w[0][0]), w[0][1] + u * (w[1][1] - w[0][1])])
            });
            assert!(d.fold(f64::MAX, f64::min) < 0.5, "{p:?}");
        }
        assert!(l.found_at.windows(2).all(|w| w[0] < w[1]) && l.found_at.len() == l.pts.len());
    }

    /// Where another way in leaves: the last point both pass.
    #[test]
    fn two_ways_part_at_the_last_point_of_both() {
        let s = streets(&[
            (1, &[[0.0, 0.0], [100.0, 0.0], [200.0, 0.0]], false),
            (2, &[[200.0, 0.0], [300.0, 0.0]], false),
            (3, &[[200.0, 0.0], [250.0, 60.0], [300.0, 0.0]], false),
        ]);
        let [a, m, b] = [10.0, 60.0, 300.0].map(|x| Stop { either: x > 200.0, ..stop([x, 0.0], EAST) });
        let own = find(&s.of(&[1, 2]), &[a, m, b]).unwrap();
        let other = find(&s.of(&[1, 3]), &[m, b]).unwrap();
        let (u, v) = own.parts_from(own.stops[1], &other);
        assert!((u - 190.0).abs() < 1e-9 && (v - 140.0).abs() < 1e-9, "{u} {v}");
    }
}
