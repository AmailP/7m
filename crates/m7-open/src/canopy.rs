//! What stands on the ground, from the two lidar models alone: the surface model less the
//! terrain model on their 2 m nodes.

use crate::lidar::Dem;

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

/// The first node, from 2 on, of the bush blocks of a model whose node 0 is the frame's
/// node `at`: the blocks start on the frame's whole multiples of three nodes.
fn block_first(at: i64) -> usize {
    2 + (-(at + 2)).rem_euclid(3) as usize
}

/// The tops the two models show, their node (0, 0) being the frame's node `at`. First, row
/// by row, each local maximum above 3 m (the highest node within 2 m, 4 m for one above 6 m;
/// at least 3 of its 8 neighbours above half its height, so wires and poles are not tops).
/// Then the low growth: in each block of 3 x 3 nodes (6 m) that stays below 3 m, reaches
/// 0.7 m and has no top in it, its highest node.
pub fn tops(dtm: &Dem, dsm: &Dem, at: (i64, i64)) -> Vec<Top> {
    let (nx, nz) = (dtm.nx, dtm.nz);
    let height = |i: usize, k: usize| dsm.at(i, k) - dtm.at(i, k);
    let mut out = Vec::new();
    let mut top = vec![false; nx * nz];
    for k in 2..nz.saturating_sub(2) {
        for i in 2..nx.saturating_sub(2) {
            let h = height(i, k);
            if !(h > 3.0) {
                continue;
            }
            let r: i64 = if h > 6.0 { 2 } else { 1 };
            let mut is_max = true;
            let mut support = 0;
            'n: for dk in -r..=r {
                for di in -r..=r {
                    if di == 0 && dk == 0 {
                        continue;
                    }
                    let (ii, kk) = ((i as i64 + di) as usize, (k as i64 + dk) as usize);
                    let v = height(ii, kk);
                    // Ties: the first in scan order wins.
                    if v > h || (v == h && (kk, ii) < (k, i)) {
                        is_max = false;
                        break 'n;
                    }
                    if di.abs() <= 1 && dk.abs() <= 1 && v > 0.5 * h {
                        support += 1;
                    }
                }
            }
            if is_max && support >= 3 {
                top[k * nx + i] = true;
                out.push(Top { i, k, h, low: false });
            }
        }
    }
    for k in (block_first(at.1)..nz.saturating_sub(4)).step_by(3) {
        for i in (block_first(at.0)..nx.saturating_sub(4)).step_by(3) {
            let nodes: [(usize, usize); 9] = std::array::from_fn(|j| (i + j % 3, k + j / 3));
            if nodes.iter().any(|&(ii, kk)| top[kk * nx + ii] || !height(ii, kk).is_finite() || height(ii, kk) >= 3.0) {
                continue;
            }
            let (i, k) = nodes.iter().copied().max_by(|a, b| height(a.0, a.1).total_cmp(&height(b.0, b.1))).unwrap();
            let h = height(i, k);
            if h >= 0.7 {
                out.push(Top { i, k, h, low: true });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bush_blocks_start_on_the_frames_multiples_of_three() {
        for at in [-7i64, -6, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 1000, -1001] {
            let i = block_first(at);
            assert!((2..5).contains(&i) && (at + i as i64).rem_euclid(3) == 0, "at {at}: first {i}");
        }
    }
}
