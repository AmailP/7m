//! Heights at places as close as the nodes of a frame or closer, brought onto those nodes: a node's
//! height is the mean of the pixels whose middles lie in the square round it. A SIMPLIFICATION: a
//! plain mean, with no weighting and no filter against outliers. A square no pixel fell in is a
//! hole.

use crate::lidar::Dem;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// A grid of heights (NaN: none), its first row first, and where the middle of the pixel
/// (column, row) lies in a frame [m].
pub struct Grid<'a> {
    pub cols: usize,
    pub rows: usize,
    pub h: &'a [f64],
    pub local: &'a (dyn Fn(f64, f64) -> [f64; 2] + Sync),
}

/// How far apart along a row pixels are placed one by one [m]; between them they are placed on the
/// straight line: a map bends a 10 m piece of a row by micrometres.
const EXACT_EVERY: f64 = 10.0;
/// Rows of a piece of the work (a fixed number: the sums, added piece by piece in order, do
/// not depend on the number of threads).
pub const BAND: usize = 64;

/// The most nodes that are in memory as one grid, a square of 32 km: past it a file is taken to lie
/// in a wrong place. (A bake of lidar takes about 90 bytes a node, measured on up to 22 million; at this many
/// that would be some 25 GB, not tried. Ground made from a map takes more, not measured.)
pub const MOST: usize = 1 << 28;

/// The sums and counts of the pixels round each node, for the nodes from (`i0`, `k0`).
pub struct Part {
    i0: i64,
    k0: i64,
    nx: usize,
    nk: usize,
    sum: Vec<f64>,
    count: Vec<u32>,
}

/// `f` of each number below `n`, on every core, in their order.
pub fn each<R: Send>(n: usize, f: impl Fn(usize) -> R + Sync) -> Vec<R> {
    let (next, done) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16).min(n) {
            s.spawn(|| loop {
                let j = next.fetch_add(1, Ordering::Relaxed);
                if j >= n {
                    break;
                }
                let r = f(j);
                done.lock().unwrap().push((j, r));
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

impl Grid<'_> {
    /// A pixel's size at the grid's middle [m]: along a row, and down a column.
    pub fn pixel(&self) -> [f64; 2] {
        let (c, r) = (self.cols as f64 / 2.0, self.rows as f64 / 2.0);
        let at = |c, r| (self.local)(c, r);
        let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        [far(at(c - 0.5, r), at(c + 0.5, r)), far(at(c, r - 0.5), at(c, r + 0.5))]
    }

    /// The `n`th [`BAND`] of its rows, summed round nodes `cell` metres apart: node i covers x from
    /// (i - 0.5) cell up to (i + 0.5) cell, node k z likewise.
    pub fn band(&self, n: usize, cell: f64) -> Part {
        let every = ((EXACT_EVERY / self.pixel()[0]).round() as usize).max(1);
        let node = |v: f64| (v / cell + 0.5).floor() as i64;
        let rows = n * BAND..((n + 1) * BAND).min(self.rows);
        let mut at: Vec<([i64; 2], f64)> = Vec::new();
        for r in rows {
            let h = &self.h[r * self.cols..(r + 1) * self.cols];
            for c in (0..self.cols).step_by(every) {
                let d = (c + every).min(self.cols - 1);
                let a = (self.local)(c as f64, r as f64);
                let b = (self.local)(d as f64, r as f64);
                for (j, v) in h.iter().enumerate().take(c + every).skip(c).filter(|(_, v)| !v.is_nan()) {
                    let t = if d > c { (j - c) as f64 / (d - c) as f64 } else { 0.0 };
                    at.push(([node(a[0] + (b[0] - a[0]) * t), node(a[1] + (b[1] - a[1]) * t)], *v));
                }
            }
        }
        let Some(first) = at.first().map(|a| a.0) else { return Part { i0: 0, k0: 0, nx: 0, nk: 0, sum: Vec::new(), count: Vec::new() } };
        let (lo, hi) = at.iter().fold((first, first), |(a, b), (p, _)| ([a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])]));
        let (nx, nk) = ((hi[0] - lo[0] + 1) as usize, (hi[1] - lo[1] + 1) as usize);
        let (mut sum, mut count) = (vec![0.0; nx * nk], vec![0; nx * nk]);
        for (p, v) in at {
            let to = (p[1] - lo[1]) as usize * nx + (p[0] - lo[0]) as usize;
            sum[to] += v;
            count[to] += 1;
        }
        Part { i0: lo[0], k0: lo[1], nx, nk, sum, count }
    }
}

/// The nodes of a frame, `cell` metres apart at whole multiples of it, over a box [x0, z0, x1, z1]
/// of it, gathering parts.
pub struct Sums {
    i0: i64,
    k0: i64,
    nx: usize,
    nz: usize,
    cell: f64,
    sum: Vec<f64>,
    count: Vec<u32>,
}

impl Sums {
    pub fn new([x0, z0, x1, z1]: [f64; 4], cell: f64) -> Result<Sums, String> {
        let (i0, k0) = ((x0 / cell).ceil() as i64, (z0 / cell).ceil() as i64);
        let (i1, k1) = ((x1 / cell).floor() as i64, (z1 / cell).floor() as i64);
        if i1 <= i0 || k1 <= k0 {
            return Err("the region is smaller than a cell".into());
        }
        let (nx, nz) = ((i1 - i0 + 1) as usize, (k1 - k0 + 1) as usize);
        if nx.checked_mul(nz).is_none_or(|n| n > MOST) {
            return Err(format!("a grid of {:.0} km by {:.0} km, more than is in memory at once", nx as f64 * cell / 1000.0, nz as f64 * cell / 1000.0));
        }
        Ok(Sums { i0, k0, nx, nz, cell, sum: vec![0.0; nx * nz], count: vec![0; nx * nz] })
    }

    /// A part's sums added to the nodes that are here.
    pub fn add(&mut self, part: &Part) {
        for k in 0..part.nk {
            let kg = part.k0 + k as i64 - self.k0;
            if kg < 0 || kg >= self.nz as i64 {
                continue;
            }
            for i in 0..part.nx {
                let ig = part.i0 + i as i64 - self.i0;
                if ig < 0 || ig >= self.nx as i64 {
                    continue;
                }
                let (src, dst) = (k * part.nx + i, kg as usize * self.nx + ig as usize);
                self.sum[dst] += part.sum[src];
                self.count[dst] += part.count[src];
            }
        }
    }

    /// The nodes' means.
    pub fn means(self) -> Dem {
        let h = self.sum.iter().zip(&self.count).map(|(s, &c)| if c > 0 { s / c as f64 } else { f64::NAN }).collect();
        Dem { x0: self.i0 as f64 * self.cell, z0: self.k0 as f64 * self.cell, nx: self.nx, nz: self.nz, h }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_are_averaged_in_a_turned_frame() {
        // A plane at pixels of 0.5 m, in a frame turned by 5 degrees and shifted, in two grids side
        // by side.
        let (sn, cs) = 5f64.to_radians().sin_cos();
        let turn = |e: f64, n: f64| [cs * (e - 3.3) - sn * (n - 1.7), -(sn * (e - 3.3) + cs * (n - 1.7))];
        let plane = |p: [f64; 2]| 100.0 + 0.5 * p[0] - 0.25 * p[1];
        let made = |of: &dyn Fn([f64; 2]) -> f64| {
            let mut s = Sums::new([-6.0, -8.0, 16.0, 4.0], 2.0).unwrap();
            let mut n = 0;
            for east in [0.0, 8.0] {
                let local = move |c: f64, r: f64| turn(east + 0.25 + 0.5 * c, 7.75 - 0.5 * r);
                let h: Vec<f64> = (0..256).map(|n| of(local((n % 16) as f64, (n / 16) as f64))).collect();
                let p = Grid { cols: 16, rows: 16, h: &h, local: &local }.band(0, 2.0);
                n += p.count.iter().sum::<u32>();
                s.add(&p);
            }
            assert_eq!(n, 512, "every pixel is counted once");
            s.means()
        };
        let g = made(&plane);
        assert_eq!((g.x0, g.z0, g.nx, g.nz), (-6.0, -8.0, 12, 7));
        // A node inside has the mean of the pixels round it: on a plane its height at their middle,
        // within 0.25 m of the node (the plane falls 0.56 to a metre).
        let mut inside = 0;
        for k in 0..g.nz {
            for i in 0..g.nx {
                let p = [g.x0 + 2.0 * i as f64, g.z0 + 2.0 * k as f64];
                let (e, n) = (cs * p[0] - sn * p[1] + 3.3, -sn * p[0] - cs * p[1] + 1.7);
                if e > 1.5 && e < 14.5 && n > 1.5 && n < 6.5 {
                    inside += 1;
                    assert!((g.at(i, k) - plane(p)).abs() < 0.56 * 0.25, "at {p:?}");
                }
            }
        }
        assert!(inside >= 12, "{inside}");
        assert!(made(&|_| 7.0).h.iter().all(|v| v.is_nan() || *v == 7.0));
    }
}
