//! What goes of the map before anything is laid on it: the houses and the free-standing walls that something of ours
//! stands for (`crate::taken`). A brick's roads, seats, walls and trees are worked out from the map without them.

use super::plan::{bounds, dist, inside, metres, to_piece, P2};
use super::round::Maps;
use m7_osm_format::{barrier, Brick, Line};
use std::collections::BTreeSet;

/// A wall runs along a line that turns off from it by less than this [cosine: 30 degrees] (our choice, as the contact
/// takes one wall for the next: a wall that crosses the line stays).
const ALONG: f64 = 0.866;
/// What is left of a cut wall and is shorter than this goes too [m] (the trial's figure).
const STUB: f64 = 6.0;
/// The steps a wall is cut in [m].
const STEP: f64 = 0.25;

/// The numbers of the houses whose outline holds a place of the frame, each once.
pub fn houses_at(p: P2, maps: &Maps) -> Vec<u64> {
    let holds = |h: &&Line| {
        let ring = metres(&h.pts);
        let b = bounds(&ring);
        p[0] >= b[0] && p[0] <= b[1] && p[1] >= b[2] && p[1] <= b[3] && inside(&ring, p)
    };
    let found: BTreeSet<u64> = maps.iter().flat_map(|m| &m.1.houses).filter(holds).map(|h| h.id).collect();
    found.into_iter().collect()
}

/// `map` without the houses of these numbers and without the free-standing walls that run along these lines, each with how
/// far from it a wall may lie [m]; and what each line took [m]. Walls that hold ground stay.
pub fn without(map: &Brick, houses: &BTreeSet<u64>, walls: &[(Vec<P2>, f64)]) -> (Brick, Vec<f64>) {
    let mut out = map.clone();
    out.houses.retain(|h| !houses.contains(&h.id));
    let mut took = vec![0.0; walls.len()];
    if !walls.is_empty() {
        out.barriers = map.barriers.iter().flat_map(|b| if matches!(b.kind, barrier::WALL | barrier::TOWN_WALL) { left(b, walls, &mut took) } else { vec![b.clone()] }).collect();
    }
    (out, took)
}

/// The line that takes the piece of a wall from `a` to `b`, the first of them.
fn taker(a: P2, b: P2, walls: &[(Vec<P2>, f64)]) -> Option<usize> {
    let (mid, long) = ([0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])], dist(a, b));
    let along = |p: P2, q: P2| ((b[0] - a[0]) * (q[0] - p[0]) + (b[1] - a[1]) * (q[1] - p[1])).abs() > ALONG * long * dist(p, q);
    walls.iter().position(|(line, within)| line.windows(2).any(|w| to_piece(mid, w[0], w[1]) <= *within && along(w[0], w[1])))
}

/// What is left of a wall.
fn left(wall: &Line, walls: &[(Vec<P2>, f64)], took: &mut [f64]) -> Vec<Line> {
    let pts = metres(&wall.pts);
    // (each run: its points, and whether it has the wall's own first and last)
    let (mut runs, mut run): (Vec<(Vec<P2>, [bool; 2])>, Vec<P2>) = (Vec::new(), Vec::new());
    let (mut first, mut any) = (true, false);
    for (i, w) in pts.windows(2).enumerate() {
        let n = (dist(w[0], w[1]) / STEP).ceil().max(1.0) as usize;
        let at = |k: usize| [0, 1].map(|d| w[0][d] + (w[1][d] - w[0][d]) * k as f64 / n as f64);
        for k in 0..n {
            if let Some(t) = taker(at(k), at(k + 1), walls) {
                took[t] += dist(at(k), at(k + 1));
                any = true;
                if run.len() > 1 {
                    runs.push((std::mem::take(&mut run), [first, false]));
                }
                (run, first) = (Vec::new(), false);
                continue;
            }
            if run.is_empty() {
                first = i == 0 && k == 0;
                run.push(at(k));
            }
            // (between its ends a run has the wall's own points alone)
            if k > 0 && run.len() > 1 {
                run.pop();
            }
            run.push(at(k + 1));
        }
    }
    if run.len() > 1 {
        runs.push((run, [first, true]));
    }
    if !any {
        return vec![wall.clone()];
    }
    let long = |p: &[P2]| p.windows(2).map(|w| dist(w[0], w[1])).sum::<f64>();
    let part = |(p, own): (Vec<P2>, [bool; 2])| {
        // (at a cell's side it may go on in the brick beside it)
        let cut = [own[0] && wall.cut[0], own[1] && wall.cut[1]];
        let pts = p.iter().map(|p| p.map(|v| (v * 100.0).round() as i32)).collect();
        (cut != [false; 2] || long(&p) >= STUB).then(|| Line { pts, cut, ..wall.clone() })
    };
    runs.into_iter().filter_map(part).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cm(p: &[P2]) -> Vec<[i32; 2]> {
        p.iter().map(|p| p.map(|v| (v * 100.0).round() as i32)).collect()
    }

    fn wall(id: u64, kind: u8, pts: &[P2], cut: [bool; 2]) -> Line {
        Line { id, kind, cut, pts: cm(pts), ..Default::default() }
    }

    fn house(id: u64, from: P2, to: P2) -> Line {
        Line { id, pts: cm(&[from, [from[0], to[1]], to, [to[0], from[1]]]), ..Default::default() }
    }

    #[test]
    fn a_house_goes_by_the_place_it_stands_on() {
        let one = Brick { houses: vec![house(1, [0.0, 0.0], [10.0, 8.0]), house(2, [20.0, 0.0], [30.0, 8.0])], ..Default::default() };
        let other = Brick { houses: vec![house(3, [8.0, 0.0], [16.0, 8.0])], ..Default::default() };
        let c = |n: u32| m7_cells::s2cell::Cell { face: 1, level: 11, i: n, j: 0 };
        let maps = [(c(0), &one), (c(1), &other)];
        assert_eq!(houses_at([5.0, 4.0], &maps), [1]);
        assert_eq!(houses_at([9.0, 4.0], &maps), [1, 3], "two that overlap, in two bricks");
        assert!(houses_at([18.0, 4.0], &maps).is_empty());
        let (map, _) = without(&one, &[1].into(), &[]);
        assert_eq!(map.houses, one.houses[1..]);
    }

    /// The points a wall along x is left with, by a line from 10 to 20 m along it, a metre beside it.
    fn cut(w: &Line) -> (Vec<Vec<f64>>, f64) {
        let map = Brick { barriers: vec![w.clone()], ..Default::default() };
        let (map, took) = without(&map, &BTreeSet::new(), &[(vec![[10.0, 1.0], [20.0, 1.0]], 1.5)]);
        (map.barriers.iter().map(|b| b.pts.iter().map(|p| p[0] as f64 * 0.01).collect()).collect(), took[0])
    }

    #[test]
    fn a_wall_goes_where_it_runs_along_the_line() {
        // It is taken as far past the line's ends as it lies within 1.5 m of them (1.1 m, in steps of a quarter).
        let near = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.26);
        let (left, took) = cut(&wall(1, barrier::WALL, &[[0.0, 0.0], [5.0, 0.0], [40.0, 0.0]], [false; 2]));
        assert!(left.len() == 2 && near(&left[0], &[0.0, 5.0, 8.9]) && near(&left[1], &[21.1, 40.0]), "{left:?}");
        assert!((took - 12.2).abs() < 0.3, "{took}");
        // A town's wall as well; one that holds ground, one that crosses the line and one out of reach stay whole.
        assert_eq!(cut(&wall(1, barrier::TOWN_WALL, &[[0.0, 0.0], [40.0, 0.0]], [false; 2])).0.len(), 2);
        for w in [wall(1, barrier::RETAINING, &[[0.0, 0.0], [40.0, 0.0]], [false; 2]), wall(1, barrier::WALL, &[[15.0, -9.0], [15.0, 9.0]], [false; 2]), wall(1, barrier::WALL, &[[0.0, -0.6], [40.0, -0.6]], [false; 2])] {
            let map = Brick { barriers: vec![w.clone()], ..Default::default() };
            let (map, took) = without(&map, &BTreeSet::new(), &[(vec![[10.0, 1.0], [20.0, 1.0]], 1.5)]);
            assert_eq!((map.barriers, took), (vec![w], vec![0.0]));
        }
    }

    #[test]
    fn a_stub_goes_unless_it_goes_on_in_the_brick_beside() {
        let ends = [[4.0, 0.0], [40.0, 0.0]];
        assert_eq!(cut(&wall(1, barrier::WALL, &ends, [false; 2])).0.len(), 1);
        let line = [(vec![[10.0, 1.0], [20.0, 1.0]], 1.5)];
        let map = Brick { barriers: vec![wall(1, barrier::WALL, &ends, [true, true])], ..Default::default() };
        let (map, _) = without(&map, &BTreeSet::new(), &line);
        assert_eq!(map.barriers.iter().map(|b| b.cut).collect::<Vec<_>>(), [[true, false], [false, true]]);
        // One that is taken up to the cell's side leaves no cut there.
        let map = Brick { barriers: vec![wall(1, barrier::WALL, &[[12.0, 0.0], [40.0, 0.0]], [true, false])], ..Default::default() };
        assert_eq!(without(&map, &BTreeSet::new(), &line).0.barriers.iter().map(|b| b.cut).collect::<Vec<_>>(), [[false; 2]]);
    }
}
