//! Terrace walls, read from the lidar's ground alone: where it falls by a wall's height between two
//! flatter stretches, a line is followed along the fall.
//!
//! A 2 m grid shows a wall as a short steep piece, its foot and top smeared over a node or
//! two. So what is looked at is the fall over [`WIDE`] metres across it. A bank of earth of the same
//! shape is a step too: the ground does not tell a wall from it.

use crate::lidar::Dem;
use m7_open_format::{Step, NODE};

/// The fall is taken over this much ground across the step [m] (chosen: three nodes, the
/// least that holds a wall's smeared foot and top).
const WIDE: f64 = 6.0;
/// The falls over [`WIDE`] of a step where a line may start [m] (chosen: from a terrace wall a
/// person cannot step over to the highest dry-stone ones).
const FALL: [f64; 2] = [1.0, 4.0];
/// The falls as far as a line is followed [m] (chosen: less, to the wall's low end; and a
/// little more, before it is a cliff).
const FOLLOWED: [f64; 2] = [0.8, 5.0];
/// At its middle a step is steeper than this, over 2 m (chosen).
const STEEP: f64 = 0.5;
/// The ground from 3 m to 6 m above and below it is flatter than this (chosen: a worked terrace, not
/// a hillside).
const TREAD: f64 = 1.0 / 3.0;
/// Metres between the points of a line as it is followed (the grid's own spacing).
const STRIDE: f64 = 2.0;
/// Points in a row that fulfil all of the above where a line starts: 4 m (chosen).
const START: usize = 3;
/// The least length of a line [m] (chosen: a shorter one is a heap or a corner of something).
const LEAST: f64 = 12.0;
/// Points a line is followed each way: 250 m (chosen).
const MOST: usize = 125;
/// The least cosine between the ways up at two points in a row: a turn of 60 degrees (chosen: a
/// terrace's corner is rounder on this grid).
const TURN: f64 = 0.5;
/// No second line within this of one that is there [m] (chosen: half of [`WIDE`]).
const APART: f64 = 3.0;
/// A point is left out where the line without it passes this near in plan [m] (chosen: a
/// seventh of the grid's spacing, less than what the grid tells of a wall's place).
const STRAIGHT: f64 = 0.3;
/// The same for its two heights [m] (chosen: about the lidar's own scatter).
const EVEN: f64 = 0.15;
/// What a line is kept to, in plan and in height [cm] (chosen: finer than the grid tells; round numbers
/// store small).
pub const PLACE: i64 = 10;
pub const LEVEL: i64 = 5;

type P = [f64; 2];

fn along(p: P, d: P, m: f64) -> P {
    [p[0] + d[0] * m, p[1] + d[1] * m]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn apart(a: P, b: P) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1]];
    dot(d, d).sqrt()
}

/// A point of a line, metres from the grid's first node.
#[derive(Clone, Copy, Debug)]
struct Point {
    p: P,
    /// The way up, of length 1.
    up: P,
    foot: f64,
    top: f64,
    /// It is a step by every rule, not only one that a line is followed over.
    clear: bool,
}

/// The ground between the nodes; no number beside a node without a height.
fn height(d: &Dem, p: P) -> f64 {
    let (x, z) = (p[0] / NODE, p[1] / NODE);
    if !(x >= 0.0 && z >= 0.0 && x < (d.nx - 1) as f64 && z < (d.nz - 1) as f64) {
        return f64::NAN;
    }
    let (i, k) = (x as usize, z as usize);
    let (a, b) = (x - i as f64, z - k as f64);
    let n = k * d.nx + i;
    (d.h[n] * (1.0 - a) + d.h[n + 1] * a) * (1.0 - b) + (d.h[n + d.nx] * (1.0 - a) + d.h[n + d.nx + 1] * a) * b
}

/// The way up at a point, over 4 m each way; None on level ground and beside a hole.
fn up(d: &Dem, p: P) -> Option<P> {
    let h = |x: f64, z: f64| height(d, [p[0] + x * NODE, p[1] + z * NODE]);
    let (a, b, c, e) = (h(-1.0, -1.0), h(1.0, -1.0), h(-1.0, 1.0), h(1.0, 1.0));
    let g = [b + e - a - c + 2.0 * (h(1.0, 0.0) - h(-1.0, 0.0)), c + e - a - b + 2.0 * (h(0.0, 1.0) - h(0.0, -1.0))];
    let long = dot(g, g).sqrt();
    (long > 1e-6).then(|| [g[0] / long, g[1] / long])
}

/// The step at a point: its line runs where the ground is half-way between foot and top, up to
/// 2 m up or down from the point. None where the ground does not fall as much as a line is
/// followed over.
fn at(d: &Dem, p: P) -> Option<Point> {
    let u = up(d, p)?;
    let h = |p: P, m: f64| height(d, along(p, u, m));
    let half = 0.5 * (h(p, -WIDE / 2.0) + h(p, WIDE / 2.0));
    // (every half metre from the point out, and even between those: the nearest crossing)
    let cross = |a: f64, b: f64| {
        let (s, t) = (h(p, a) - half, h(p, b) - half);
        (s <= 0.0 && t > 0.0).then(|| a + (b - a) * s / (s - t))
    };
    let to = (0..4).map(|n| n as f64 / 2.0).find_map(|n| match (cross(n, n + 0.5), cross(-n - 0.5, -n)) {
        (Some(a), Some(b)) => Some(if a <= -b { a } else { b }),
        (a, b) => a.or(b),
    })?;
    let p = along(p, u, to);
    let h = |m: f64| height(d, along(p, u, m));
    let (foot, top) = (h(-WIDE / 2.0), h(WIDE / 2.0));
    let fall = top - foot;
    if !(fall >= FOLLOWED[0] && fall <= FOLLOWED[1]) {
        return None;
    }
    let tread = |a: f64, b: f64| (a - b).abs() / (WIDE / 2.0) < TREAD;
    let clear = fall >= FALL[0] && fall <= FALL[1] && (h(1.0) - h(-1.0)) / 2.0 > STEEP && tread(h(WIDE), top) && tread(foot, h(-WIDE));
    Some(Point { p, up: u, foot, top, clear })
}

/// Lines are looked for on a whole grid of ground.
struct Search<'a> {
    d: &'a Dem,
    /// The nodes near a line that is there.
    taken: Vec<bool>,
}

impl Search<'_> {
    fn free(&self, p: P) -> bool {
        let (i, k) = ((p[0] / NODE + 0.5) as usize, (p[1] / NODE + 0.5) as usize);
        !self.taken[k * self.d.nx + i]
    }

    /// The points after `from`, `most` at the most: with the higher ground on the left for `way` 1, the other
    /// way for -1. It ends where the step does, at another line, and where it comes round to
    /// `line`, the points it has already.
    fn follow(&self, from: Point, way: f64, most: usize, line: &[Point]) -> Vec<Point> {
        let mut out: Vec<Point> = Vec::new();
        let mut last = from;
        while out.len() < most {
            // (up is on the left of (-up.z, up.x), x to the right and z downwards)
            let Some(next) = at(self.d, along(last.p, [-last.up[1], last.up[0]], way * STRIDE)) else { break };
            let back = out.iter().rev().skip(2).chain(line).any(|o| apart(o.p, next.p) < STRIDE * 0.9);
            if back || dot(next.up, last.up) < TURN || apart(next.p, last.p) < STRIDE / 2.0 || !self.free(next.p) {
                break;
            }
            out.push(next);
            last = next;
        }
        out
    }

    /// The line through a point that is clearly a step.
    fn line(&self, from: Point) -> Option<Vec<Point>> {
        let clear = |way: f64| self.follow(from, way, START - 1, &[]).iter().take_while(|p| p.clear).count();
        if 1 + clear(1.0) + clear(-1.0) < START {
            return None;
        }
        let on = self.follow(from, 1.0, MOST, &[]);
        // (the first points on lie within a stride or two of the first ones back)
        let mut line = self.follow(from, -1.0, MOST, on.get(2..).unwrap_or(&[]));
        line.reverse();
        line.push(from);
        line.extend(on);
        let long: f64 = line.windows(2).map(|w| apart(w[0].p, w[1].p)).sum();
        (long >= LEAST).then_some(line)
    }

    fn take(&mut self, line: &[Point]) {
        for p in line {
            let near = |v: f64, n: usize| ((v - APART) / NODE).ceil().max(0.0) as usize..=(((v + APART) / NODE).floor() as usize).min(n - 1);
            for k in near(p.p[1], self.d.nz) {
                for i in near(p.p[0], self.d.nx) {
                    if apart([i as f64 * NODE, k as f64 * NODE], p.p) <= APART {
                        self.taken[k * self.d.nx + i] = true;
                    }
                }
            }
        }
    }
}

/// A line's points as x, z, foot and top, each but the ends the mean of itself, twice, and its
/// neighbours: the grid's stairs are taken out of it.
fn smooth(line: &[Point]) -> Vec<[f64; 4]> {
    let v: Vec<[f64; 4]> = line.iter().map(|p| [p.p[0], p.p[1], p.foot, p.top]).collect();
    let mean = |n: usize| std::array::from_fn(|d| 0.25 * v[n - 1][d] + 0.5 * v[n][d] + 0.25 * v[n + 1][d]);
    (0..v.len()).map(|n| if n == 0 || n + 1 == v.len() { v[n] } else { mean(n) }).collect()
}

/// The points that the line needs to stay within [`STRAIGHT`] and [`EVEN`] of all of them.
fn few(v: &[[f64; 4]]) -> Vec<[f64; 4]> {
    let mut keep = vec![false; v.len()];
    (keep[0], keep[v.len() - 1]) = (true, true);
    let mut todo = vec![(0, v.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let (p, q) = ([v[a][0], v[a][1]], [v[b][0], v[b][1]]);
        let d = [q[0] - p[0], q[1] - p[1]];
        let mut worst = (STRAIGHT, None);
        for n in a + 1..b {
            let r = [v[n][0] - p[0], v[n][1] - p[1]];
            let t = (dot(r, d) / dot(d, d).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
            let plan = apart(r, [t * d[0], t * d[1]]);
            let off = (2..4).map(|c| (v[a][c] + (v[b][c] - v[a][c]) * t - v[n][c]).abs() * STRAIGHT / EVEN).fold(plan, f64::max);
            if off > worst.0 {
                worst = (off, Some(n));
            }
        }
        if let (_, Some(n)) = worst {
            keep[n] = true;
            todo.extend([(a, n), (n, b)]);
        }
    }
    v.iter().zip(keep).filter(|p| p.1).map(|p| *p.0).collect()
}

/// The steps of a grid of ground whose first node is the frame's node `first`, sorted. They
/// are looked for on the whole grid, in its order, before they are cut to bricks.
pub fn steps(d: &Dem, first: (i64, i64)) -> Vec<Step> {
    let mut s = Search { d, taken: vec![false; d.nx * d.nz] };
    let mut out = Vec::new();
    for k in 1..d.nz.saturating_sub(1) {
        for i in 1..d.nx.saturating_sub(1) {
            // Most nodes are told by their neighbours: a step by the rules slopes by half of
            // what it must at its middle, over the 4 m round the node by it.
            let n = k * d.nx + i;
            let g = [d.h[n + 1] - d.h[n - 1], d.h[n + d.nx] - d.h[n - d.nx]];
            if !(dot(g, g) >= (STEEP * NODE) * (STEEP * NODE)) || s.taken[n] {
                continue;
            }
            let Some(from) = at(d, [i as f64 * NODE, k as f64 * NODE]).filter(|p| p.clear && s.free(p.p)) else { continue };
            let Some(line) = s.line(from) else { continue };
            s.take(&line);
            let to = |v: f64, whole: i64| ((v * 100.0 / whole as f64).round() as i64 * whole) as i32;
            let kept = few(&smooth(&line));
            let place = |p: &[f64; 4]| [to(p[0] + first.0 as f64 * NODE, PLACE), to(p[1] + first.1 as f64 * NODE, PLACE)];
            out.push(Step { pts: kept.iter().map(place).collect(), foot: kept.iter().map(|p| to(p[2], LEVEL)).collect(), top: kept.iter().map(|p| to(p[3], LEVEL)).collect() });
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid of 200 m by 200 m whose node 0 is the frame's (-1000, 500): each node the mean of its
    /// square, as the lidar's are.
    fn found(h: impl Fn(f64, f64) -> f64) -> Vec<Step> {
        let v = (0..101 * 101)
            .map(|n| {
                let (x, z) = ((n % 101) as f64 * NODE, (n / 101) as f64 * NODE);
                (0..16).map(|m| h(x - 0.75 + 0.5 * (m % 4) as f64, z - 0.75 + 0.5 * (m / 4) as f64)).sum::<f64>() / 16.0
            })
            .collect();
        steps(&Dem { x0: 0.0, z0: 0.0, nx: 101, nz: 101, h: v }, (-1000, 500))
    }

    /// Metres of the grid of a step's point.
    fn at(s: &Step, n: usize) -> P {
        [s.pts[n][0] as f64 / 100.0 + 2000.0, s.pts[n][1] as f64 / 100.0 - 1000.0]
    }

    fn long(s: &Step) -> f64 {
        (1..s.pts.len()).map(|n| apart(at(s, n - 1), at(s, n))).sum()
    }

    #[test]
    fn a_wall_is_a_line_with_the_higher_ground_on_its_left() {
        // A wall 2 m high and 80 m long through the middle, facing every way in turn, on ground that
        // rises 1 in 20 along it.
        for (n, u) in [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0], [0.6, 0.8], [-0.8, 0.6], [0.28, -0.96]].into_iter().enumerate() {
            let t = [-u[1], u[0]];
            let h = |x: f64, z: f64| {
                let r = [x - 100.3, z - 99.1];
                50.0 + 0.05 * dot(r, t) + if dot(r, u) > 0.0 && dot(r, t).abs() < 40.0 { 2.0 } else { 0.0 }
            };
            let s = found(h);
            // (the raised ground ends at both ends of the wall: a line may turn round the corners)
            let s = s.iter().max_by(|a, b| long(a).total_cmp(&long(b))).expect("a step");
            assert!(long(s) > 74.0, "{n}: {} m", long(s));
            let mut on = 0;
            for m in 1..s.pts.len() {
                let (a, b) = (at(s, m - 1), at(s, m));
                let r = [(a[0] + b[0]) / 2.0 - 100.3, (a[1] + b[1]) / 2.0 - 99.1];
                if dot(r, u).abs() < 1.5 && dot(r, t).abs() < 34.0 {
                    // Left of (dx, dz), z downwards, is (dz, -dx).
                    let left = [b[1] - a[1], a[0] - b[0]];
                    assert!(dot(left, u) > 0.9 * apart(a, b), "{n}: the way at point {m}");
                    on += 1;
                }
            }
            assert!(on > 0, "{n}");
            for (m, (f, t2)) in s.foot.iter().zip(&s.top).enumerate() {
                let r = [at(s, m)[0] - 100.3, at(s, m)[1] - 99.1];
                if dot(r, t).abs() < 34.0 && dot(r, u).abs() < 1.5 {
                    let g = 50.0 + 0.05 * dot(r, t);
                    assert!((*f as f64 / 100.0 - g).abs() < 0.1 && (*t2 as f64 / 100.0 - g - 2.0).abs() < 0.1, "{n}: {f} {t2} at {r:?}");
                }
            }
        }
    }

    #[test]
    fn what_is_no_wall_is_no_step() {
        let wall = |x: f64, by: f64| if x > 100.3 { by } else { 0.0 };
        assert!(found(|x, _| 0.45 * x).is_empty(), "a slope");
        assert!(found(|x, _| 0.8 * x).is_empty(), "a steep hillside");
        assert!(found(|x, z| 0.4 * x + 0.02 * z + wall(x, 1.5)).is_empty(), "a wall in a hillside steeper than its treads may be");
        assert!(found(|x, _| wall(x, 0.7)).is_empty(), "a kerb");
        assert!(found(|x, _| wall(x, 9.0)).is_empty(), "a cliff");
        assert!(found(|x, _| (x - 100.0).clamp(0.0, 6.0) / 3.0).is_empty(), "a bank of 1 in 3");
        assert!(found(|x, z| if (100.0..108.0).contains(&x) && (100.0..101.9).contains(&z) { 1.4 } else { 0.0 }).iter().all(|s| long(s) >= LEAST), "a short piece");
        // One across a slope that a terrace may have is there from edge to edge.
        let s = found(|x, z| 0.2 * x + 0.01 * z + wall(x, 1.5));
        assert!(s.len() == 1 && long(&s[0]) > 185.0 && s[0].pts.len() <= 4, "{s:?}");
    }

    #[test]
    fn terraces_one_over_another_are_a_line_each() {
        let s = found(|x, z| 1.5 * ((x + 0.2 * z) / 12.0).floor());
        // (walls at 12 m from each other, over 200 m and the slant of 40)
        assert!((17..=21).contains(&s.len()), "{} lines", s.len());
        assert!(s.iter().filter(|s| long(s) > 180.0).count() >= 13);
        assert!(s.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn a_round_step_is_one_line_that_does_not_go_round_twice() {
        let s = found(|x, z| if (x - 100.0).hypot(z - 100.0) < 30.0 { 2.0 } else { 0.0 });
        let round = std::f64::consts::TAU * 30.0;
        assert!(s.len() == 1 && (round - 8.0..round + 3.0).contains(&long(&s[0])), "{} lines, {} m", s.len(), long(&s[0]));
    }

    #[test]
    fn a_wide_hole_ends_a_line() {
        let s = found(|x, z| {
            if (90.0..110.0).contains(&z) {
                f64::NAN
            } else if x > 100.3 {
                2.0
            } else {
                0.0
            }
        });
        assert!(s.len() == 2 && s.iter().all(|s| (75.0..90.0).contains(&long(s))), "{s:?}");
        assert!(found(|_, _| f64::NAN).is_empty());
    }
}
