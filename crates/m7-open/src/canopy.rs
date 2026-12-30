//! What stands on the ground, from the two lidar models alone: the surface model less the
//! terrain model on their 2 m nodes.

use crate::lidar::Dem;
use m7_open_format::NODE;
use std::collections::BTreeMap;

/// The highest node of something: a tree's, a bush's, and a roof's or a deck's too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Top {
    /// Its node in the models' grid.
    pub i: usize,
    pub k: usize,
    /// Over the ground [m].
    pub h: f64,
    /// Low growth (a bush).
    pub low: bool,
}

/// A top is the highest thing round it within this much of its own height, and
/// [`ROUND`] metres more. Chosen, with [`WIDER`], so that half of all local peaks and bushes stay on the
/// coast road's town brick (36,000 of 72,000): a wide crown keeps one top and not one for each bough.
const OF_HEIGHT: f64 = 0.6;
const ROUND: f64 = 2.0;
/// The farthest that is looked [m] (chosen: a crown 24 m across).
const MOST_ROUND: f64 = 12.0;
/// Nodes along the side of a square of low growth that is looked at whole: 6 m.
const SQUARE: usize = 3;
/// Squares along the side of the wider one that keeps one top of low growth: 18 m (chosen, see [`OF_HEIGHT`]).
const WIDER: i64 = 3;

/// The first node of the low growth's squares of a model whose node 0 is the frame's node `at`:
/// they start on the frame's whole multiples of three nodes.
fn square_first(at: i64) -> usize {
    (-at).rem_euclid(SQUARE as i64) as usize
}

/// The tops the two models show, their node (0, 0) being the frame's node `at`. First, row
/// by row, each node above 3 m that is the highest within [`OF_HEIGHT`] of its height and
/// [`ROUND`] metres round it, with at least 3 of its 8 neighbours above half its height, so
/// wires and poles are not tops. Then the low growth: of the squares of 6 m that stay below 3 m,
/// reach 0.7 m and have none of those tops in them, the highest node of each 18 m square.
///
/// What a node is hangs on the surface within [`MOST_ROUND`] and a square of it, so it is the same in
/// every brick.
pub fn tops(dtm: &Dem, dsm: &Dem, at: (i64, i64)) -> Vec<Top> {
    let (nx, nz) = (dtm.nx, dtm.nz);
    let height = |i: usize, k: usize| dsm.at(i, k) - dtm.at(i, k);
    // The nodes round a node, the nearest first: a higher one is most often close by.
    let wide = (MOST_ROUND / NODE) as i64;
    let mut round: Vec<(i64, i64, i64)> = (-wide..=wide).flat_map(|b| (-wide..=wide).map(move |a| (a * a + b * b, b, a))).filter(|r| r.0 > 0 && r.0 <= wide * wide).collect();
    round.sort_unstable();
    // (past the models' edge there is nothing)
    let beside = |i: usize, k: usize, a: i64, b: i64| {
        let (i, k) = (i as i64 + a, k as i64 + b);
        (i >= 0 && k >= 0 && i < nx as i64 && k < nz as i64).then(|| (i as usize, k as usize))
    };
    let mut out = Vec::new();
    let mut top = vec![false; nx * nz];
    for k in 0..nz {
        for i in 0..nx {
            let h = height(i, k);
            // (the same figure as `m7_scene::tree_rules::TALL`)
            if !(h > 3.0) {
                continue;
            }
            let far = (OF_HEIGHT * h + ROUND).min(MOST_ROUND) / NODE;
            // (of equals the first in the grid's order has it)
            let over = |&(_, b, a): &(i64, i64, i64)| beside(i, k, a, b).is_some_and(|(ii, kk)| height(ii, kk) > h || (height(ii, kk) == h && (kk, ii) < (k, i)));
            if round.iter().take_while(|r| r.0 as f64 <= far * far).any(over) {
                continue;
            }
            let held = (0..9).filter_map(|j| beside(i, k, j % 3 - 1, j / 3 - 1)).filter(|&(ii, kk)| (ii, kk) != (i, k) && height(ii, kk) > 0.5 * h).count();
            if held >= 3 {
                top[k * nx + i] = true;
                out.push(Top { i, k, h, low: false });
            }
        }
    }
    // The wider squares of one row of them, by their number along it.
    let mut row: BTreeMap<i64, Top> = BTreeMap::new();
    let mut last = None;
    for k in (square_first(at.1)..(nz + 1).saturating_sub(SQUARE)).step_by(SQUARE) {
        let wider = |n: usize, at: i64| (at + n as i64).div_euclid(SQUARE as i64 * WIDER);
        if last.replace(wider(k, at.1)) != Some(wider(k, at.1)) {
            out.extend(std::mem::take(&mut row).into_values());
        }
        for i in (square_first(at.0)..(nx + 1).saturating_sub(SQUARE)).step_by(SQUARE) {
            let nodes: [(usize, usize); 9] = std::array::from_fn(|j| (i + j % 3, k + j / 3));
            if nodes.iter().any(|&(ii, kk)| top[kk * nx + ii] || !height(ii, kk).is_finite() || height(ii, kk) >= 3.0) {
                continue;
            }
            for (i, k) in nodes {
                let h = height(i, k);
                let have = row.get(&wider(i, at.0)).map_or(0.7, |t| t.h);
                if h > have || (h == 0.7 && have == 0.7) {
                    row.insert(wider(i, at.0), Top { i, k, h, low: true });
                }
            }
        }
    }
    out.extend(row.into_values());
    out
}

/// Least of what stands on the ground [m] (from the note: a storey, less the ground's own
/// scatter; under it are cars, hedges and garden walls).
const STANDS: f64 = 2.5;

/// What stands on the ground at a node, in quarter metres, where it is [`STANDS`] or more.
pub fn stands(ground: f64, surface: f64) -> Option<i32> {
    let h = surface - ground;
    (h >= STANDS).then(|| (h * 4.0).round() as i32)
}

/// Least height over the ground of a flat piece [m] (an assumption: over kerbs, low walls and
/// parked cars' bonnets, under the lowest roof and the clearance of a small bridge).
const RAISED: f64 = 1.5;
/// How far from one plane the 3 x 3 nodes of a flat piece may lie [m] (an assumption: the
/// lidar's own scatter on a paved surface is about 0.1 m).
const LEVEL: f64 = 0.15;

/// The nodes where the surface stands over the ground and is flat: on decks, and on roofs too.
/// Such a node lies [`RAISED`] over the ground and it and its eight neighbours within
/// [`LEVEL`] of the plane that fits them best, or it is raised and beside one that does.
pub fn flat(dtm: &Dem, dsm: &Dem) -> Vec<bool> {
    let (nx, nz) = (dtm.nx, dtm.nz);
    let raised = |n: usize| dsm.h[n] - dtm.h[n] >= RAISED;
    let mut out = vec![false; nx * nz];
    for k in 1..nz.saturating_sub(1) {
        for i in 1..nx.saturating_sub(1) {
            let n = k * nx + i;
            if !raised(n) {
                continue;
            }
            // Row by row from the corner before the node.
            let h: [f64; 9] = std::array::from_fn(|j| dsm.h[n - nx - 1 + j % 3 + j / 3 * nx]);
            let mean = h.iter().sum::<f64>() / 9.0;
            let east = (h[2] + h[5] + h[8] - h[0] - h[3] - h[6]) / 6.0;
            let south = (h[6] + h[7] + h[8] - h[0] - h[1] - h[2]) / 6.0;
            // (a neighbour without a height fails: the sum is no number)
            if (0..9).all(|j| (h[j] - mean - east * ((j % 3) as f64 - 1.0) - south * ((j / 3) as f64 - 1.0)).abs() <= LEVEL) {
                for j in 0..9 {
                    let m = n - nx - 1 + j % 3 + j / 3 * nx;
                    out[m] |= raised(m);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A level ground of 160 by 160 nodes and what stands on it, by the frame's nodes from `at`.
    fn models(at: (i64, i64), over: impl Fn(i64, i64) -> f64) -> (Dem, Dem) {
        let grid = |h: &dyn Fn(i64, i64) -> f64| Dem { x0: 0.0, z0: 0.0, nx: 160, nz: 160, h: (0..160 * 160).map(|n| h(at.0 + n % 160, at.1 + n / 160)).collect() };
        (grid(&|_, _| 100.0), grid(&|i, k| 100.0 + over(i, k)))
    }

    /// Their tops as frame nodes with heights in decimetres.
    fn found(at: (i64, i64), over: impl Fn(i64, i64) -> f64) -> Vec<(i64, i64, i64, bool)> {
        let (g, s) = models(at, over);
        let mut v: Vec<_> = tops(&g, &s, at).iter().map(|t| (at.0 + t.i as i64, at.1 + t.k as i64, (t.h * 10.0).round() as i64, t.low)).collect();
        v.sort_unstable();
        v
    }

    /// A round crown of this height with its peak on a node.
    fn crown(i: i64, k: i64, at: (i64, i64), h: f64) -> f64 {
        (h - 0.8 * NODE * (((i - at.0).pow(2) + (k - at.1).pow(2)) as f64).sqrt()).max(0.0)
    }

    #[test]
    fn a_top_is_the_highest_within_a_reach_that_grows_with_it() {
        // A second of 9 m, whose reach is 7.4 m, stands 6 m, then 8 m from one of 10 m.
        let two = |apart: i64| found((0, 0), move |i, k| crown(i, k, (30, 30), 10.0).max(crown(i, k, (30 + apart, 30), 9.0))).into_iter().filter(|t| !t.3).collect::<Vec<_>>();
        assert_eq!(two(3), [(30, 30, 100, false)]);
        assert_eq!(two(4), [(30, 30, 100, false), (34, 30, 90, false)]);
        // Of two as high the first in the order has it; a pole is none.
        assert_eq!(found((0, 0), |i, k| if (30..32).contains(&i) && (30..32).contains(&k) { 8.0 } else { 0.0 }), [(30, 30, 80, false)]);
        assert_eq!(found((0, 0), |i, k| if (i, k) == (30, 30) { 8.0 } else { 0.0 }), []);
    }

    #[test]
    fn low_growth_is_one_top_to_a_square_of_18_m() {
        // Bushes 1 to 1.7 m high all over: one for each nine by nine nodes of the frame, its highest.
        let bush = |i: i64, k: i64| 1.0 + ((i * 7 + k * 13).rem_euclid(37)) as f64 / 50.0;
        let v = found((0, 0), bush);
        assert_eq!(v.len(), 18 * 18, "{}", v.len());
        for t in v.iter().filter(|t| t.0 < 153 && t.1 < 153) {
            let square = |n: i64| n.div_euclid(9) * 9..n.div_euclid(9) * 9 + 9;
            let most = square(t.0).flat_map(|i| square(t.1).map(move |k| bush(i, k))).fold(0.0, f64::max);
            assert_eq!(t.2, (most * 10.0).round() as i64);
        }
        assert!(found((0, 0), |_, _| 0.6).is_empty());
    }

    #[test]
    fn the_tops_do_not_hang_on_where_the_models_start() {
        // Wild growth, low and high, seen from two windows: the same in the middle of both.
        let over = |i: i64, k: i64| ((i * 7919 + k * 104_729 + i * k * 31).rem_euclid(1000) as f64 / 1000.0).powi(3) * 14.0;
        for by in [(1, 0), (0, 1), (-7, 3), (-20, -16)] {
            // (in from both windows' edges by a reach and a wider square)
            let inside = |t: &(i64, i64, i64, bool)| (18..126).contains(&t.0) && (18..126).contains(&t.1);
            let one: Vec<_> = found((0, 0), over).into_iter().filter(inside).collect();
            let two: Vec<_> = found(by, over).into_iter().filter(inside).collect();
            assert!(one.iter().any(|t| t.3) && one.iter().filter(|t| !t.3).count() > 10, "{}", one.len());
            assert_eq!(one, two, "{by:?}");
        }
    }

    #[test]
    fn what_stands_is_in_quarters_from_two_and_a_half_metres() {
        assert_eq!([2.4, 2.5, 2.6, 2.63, 10.1].map(|h| stands(100.0, 100.0 + h)), [None, Some(10), Some(10), Some(11), Some(40)]);
        assert_eq!((stands(f64::NAN, 5.0), stands(5.0, f64::NAN)), (None, None));
    }

    #[test]
    fn the_squares_start_on_the_frames_multiples_of_three() {
        for at in [-7i64, -6, -5, -1, 0, 1, 2, 3, 1000, -1001] {
            let i = square_first(at);
            assert!(i < 3 && (at + i as i64).rem_euclid(3) == 0, "at {at}: first {i}");
        }
    }
}
