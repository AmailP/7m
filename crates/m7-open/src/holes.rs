//! Small holes in the measured ground, closed from the ground round them.

use crate::lidar::Dem;

/// The most nodes of a hole that is closed: 1,600 m². Chosen: over a block of old-town houses
/// (some 30 m by 40 m) or a hundred metres of a lane and the walls beside it, both of which stand on
/// ground that goes on under them; under a lake or a harbour basin, whose level is no mean of
/// its banks.
pub const SMALL: usize = 400;
/// The relaxation stops when no node moves by more than this in a turn [m] (chosen: under the
/// centimetre that heights are kept in).
const STILL: f64 = 1e-4;
/// Turns at the most (chosen: far more than a hole of [`SMALL`] nodes takes; it only bounds the work).
const TURNS: usize = 1000;
/// How far past the mean of its neighbours a node is moved each turn (chosen: between 1, slow, and
/// 2, where it no longer comes to rest).
const PAST: f64 = 1.6;

/// The nodes without a height that hang together, side by side: each hole's nodes, in the grid's order,
/// those of [`SMALL`] nodes at the most that do not touch the grid's edge.
fn small_holes(d: &Dem) -> Vec<Vec<usize>> {
    // Runs of empty nodes, row by row, each joined to those it touches in the row before.
    struct Run {
        k: usize,
        a: usize,
        b: usize,
    }
    fn root(up: &mut [u32], mut n: u32) -> u32 {
        while up[n as usize] != n {
            up[n as usize] = up[up[n as usize] as usize];
            n = up[n as usize];
        }
        n
    }
    let (mut runs, mut up): (Vec<Run>, Vec<u32>) = Default::default();
    let mut before = 0;
    for k in 0..d.nz {
        let row = &d.h[k * d.nx..(k + 1) * d.nx];
        let this = runs.len();
        let (mut i, mut p) = (0, before);
        while i < d.nx {
            if !row[i].is_nan() {
                i += 1;
                continue;
            }
            let a = i;
            while i < d.nx && row[i].is_nan() {
                i += 1;
            }
            let me = runs.len() as u32;
            up.push(me);
            while p < this && runs[p].b <= a {
                p += 1;
            }
            let mut q = p;
            while q < this && runs[q].a < i {
                let (x, y) = (root(&mut up, q as u32), root(&mut up, me));
                up[x.max(y) as usize] = x.min(y);
                q += 1;
            }
            runs.push(Run { k, a, b: i });
        }
        before = this;
    }
    // (a hole's root is its first run; one on the grid's edge is as good as endless)
    let mut size = vec![0usize; runs.len()];
    for (n, r) in runs.iter().enumerate() {
        let edge = r.k == 0 || r.k + 1 == d.nz || r.a == 0 || r.b == d.nx;
        let to = root(&mut up, n as u32) as usize;
        size[to] = size[to].saturating_add(if edge { usize::MAX } else { r.b - r.a });
    }
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut place = vec![usize::MAX; runs.len()];
    for (n, r) in runs.iter().enumerate() {
        let to = root(&mut up, n as u32) as usize;
        if size[to] > SMALL {
            continue;
        }
        if place[to] == usize::MAX {
            place[to] = out.len();
            out.push(Vec::new());
        }
        out[place[to]].extend((r.a..r.b).map(|i| r.k * d.nx + i));
    }
    out
}

/// Give the nodes of every small hole a height: the surface a sheet takes that is held at the hole's
/// rim, each node the mean of the four beside it. `whose` is what gave each node its height: a
/// filled one has all that its rim has, beside its own.
///
/// What a hole is given hangs on its rim alone, so it is the same whatever is baked.
pub fn close(d: &mut Dem, whose: &mut [u32]) {
    for hole in small_holes(d) {
        let beside = |n: usize| [n - d.nx, n - 1, n + 1, n + d.nx];
        // (every node round it that is not in it has a height: the hole ends there)
        let (mut sum, mut many, mut of) = (0.0, 0, 0);
        for m in hole.iter().flat_map(|&n| beside(n)).filter(|&m| !d.h[m].is_nan()) {
            sum += d.h[m];
            many += 1;
            of |= whose[m];
        }
        for &n in &hole {
            d.h[n] = sum / many as f64;
            whose[n] |= of;
        }
        for _ in 0..TURNS {
            let mut most = 0f64;
            for &n in &hole {
                let to = beside(n).iter().map(|&m| d.h[m]).sum::<f64>() / 4.0 - d.h[n];
                d.h[n] += PAST * to;
                most = most.max(to.abs());
            }
            if most < STILL {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(nx: usize, nz: usize, h: impl Fn(usize, usize) -> f64) -> Dem {
        Dem { x0: 0.0, z0: 0.0, nx, nz, h: (0..nx * nz).map(|n| h(n % nx, n / nx)).collect() }
    }

    fn plane(i: usize, k: usize) -> f64 {
        100.0 + 0.3 * i as f64 - 0.2 * k as f64
    }

    #[test]
    fn a_small_hole_is_closed_on_the_slope_round_it() {
        // A square of 20 by 20 nodes, a slanting line, a U, and a node alone.
        let hole = |i: usize, k: usize| {
            (5..25).contains(&i) && (5..25).contains(&k) || (i == 40 + k / 2 && (3..33).contains(&k)) || ((70..80).contains(&i) && (5..15).contains(&k) && !((73..77).contains(&i) && k < 12)) || (i, k) == (90, 7)
        };
        let mut d = grid(100, 40, |i, k| if hole(i, k) { f64::NAN } else { plane(i, k) });
        let mut whose: Vec<u32> = (0..4000).map(|n| if hole(n % 100, n / 100) { 0 } else { 1 + (n % 100 >= 15) as u32 }).collect();
        close(&mut d, &mut whose);
        for (n, h) in d.h.iter().enumerate() {
            assert!((h - plane(n % 100, n / 100)).abs() < 0.005, "{h} at {}, {}", n % 100, n / 100);
        }
        // Both that stand round the square gave its heights; one gave the others'.
        assert_eq!((whose[10 * 100 + 10], whose[7 * 100 + 90]), (3, 2));
    }

    #[test]
    fn a_wide_hole_and_the_outside_stay() {
        // 401 nodes in a row of 20, and an inlet from the grid's edge.
        let hole = |i: usize, k: usize| ((5..25).contains(&i) && (5..25).contains(&k)) || (i, k) == (25, 5) || (i >= 50 && k == 10);
        let mut d = grid(60, 40, |i, k| if hole(i, k) { f64::NAN } else { plane(i, k) });
        close(&mut d, &mut vec![1; 2400]);
        for (n, h) in d.h.iter().enumerate() {
            assert_eq!(h.is_nan(), hole(n % 60, n / 60));
        }
    }

    #[test]
    fn a_filled_height_lies_between_those_of_the_rim() {
        // A step of 3 m across the hole: no wave, and a way down without a jump at the rim.
        let hole = |i: usize, k: usize| (10..20).contains(&i) && (10..20).contains(&k);
        let mut d = grid(30, 30, |i, k| {
            if hole(i, k) {
                f64::NAN
            } else if i < 15 {
                3.0
            } else {
                0.0
            }
        });
        close(&mut d, &mut vec![1; 900]);
        for k in 10..20 {
            for i in 10..20 {
                assert!(d.at(i, k) > 0.0 && d.at(i, k) < 3.0 && d.at(i, k) < d.at(i - 1, k) + 0.001);
            }
        }
        assert!(d.at(10, 15) > 2.5 && d.at(19, 15) < 0.5);
    }
}
