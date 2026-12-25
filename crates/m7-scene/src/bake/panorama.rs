//! The panorama: what is seen beyond the 2 m lidar corridor. A coarse height field around
//! the whole route (`PANO_CELL` m cells, `PANO_REACH` m beyond the scene's terrain grid on
//! every side) made from the scene's own terrain (the lidar, at reduced resolution) where
//! that exists, and the Copernicus GLO-30 surface model (1 arc second) elsewhere, shifted
//! by the median lidar - Copernicus difference and blended into the lidar over
//! `PANO_BLEND` m outside the grid. The same model fills the lidar's no-data holes on land
//! (see `ground::clean_dem`). Not drivable; drawn by the game as a far-field mesh.

use super::line::P2;
use crate::format::Grid;
use crate::lattice::Dense;
pub use m7_open::copernicus::Copernicus;

pub const PANO_CELL: f64 = 60.0;
pub const PANO_REACH: f64 = 32_000.0;
pub const PANO_BLEND: f64 = 600.0;

pub const ATTRIBUTION: &str = "Panorama: contains modified Copernicus DEM data, \u{a9} DLR e.V. 2010-2014 and \u{a9} Airbus Defence and Space GmbH 2014-2018, provided under COPERNICUS by the European Union and ESA";

/// The least open water in the panorama that makes a scene one with a sea [km2]: far more
/// than the few pixels at height 0 a model may have on low land (an estimate).
const SEA_IN_VIEW: f64 = 1.0;

/// Whether the panorama of a scene with this terrain grid reaches the sea: the surface model
/// has the open sea at exactly 0 (its water bodies are flattened, a lake to its own height).
/// `raw`: its height at a point, None outside its tiles (a hole within a tile reads 0; the
/// tiles used so far have none). Not for a scene with ground of its own below 0 (reclaimed
/// land): the sea's one level would be drawn over it.
pub fn reaches_sea(grid: &Grid, raw: impl Fn(f64, f64) -> Option<f64>) -> bool {
    if grid.tiles().any(|(ti, tk)| {
        let (is, ks) = grid.tile_nodes(ti, tk);
        ks.into_iter().any(|k| is.clone().any(|i| grid.get(i, k) < 0.0))
    }) {
        return false;
    }
    let step = 4.0 * PANO_CELL;
    let along = |a: f64, b: f64| (0..=((b - a + 2.0 * PANO_REACH) / step) as usize).map(move |i| a - PANO_REACH + i as f64 * step);
    let need = (SEA_IN_VIEW * 1e6 / (step * step)).ceil() as usize;
    along(grid.z0, grid.z_max()).flat_map(|z| along(grid.x0, grid.x_max()).map(move |x| (x, z))).filter(|&(x, z)| raw(x, z) == Some(0.0)).nth(need - 1).is_some()
}

/// Median of lidar - Copernicus over valid land points of the lidar grid (every `step`
/// nodes), and the number of points used.
pub fn offset(cop: &Copernicus, dem: &super::input::Dem, step: usize) -> (f64, usize) {
    let mut d = Vec::new();
    for k in (0..dem.nz).step_by(step) {
        for i in (0..dem.nx).step_by(step) {
            let h = dem.h[k * dem.nx + i];
            if !h.is_finite() || h < 5.0 {
                continue;
            }
            let p = [dem.x0 + i as f64 * dem.cell, dem.z0 + k as f64 * dem.cell];
            if let Some(c) = cop.raw(p[0], p[1]).filter(|c| *c > 5.0) {
                d.push(h - c);
            }
        }
    }
    if d.is_empty() {
        return (0.0, 0);
    }
    d.sort_by(|a, b| a.total_cmp(b));
    (d[d.len() / 2], d.len())
}

/// The panorama height field around the scene's grid.
pub fn build(grid: &Grid, cop: Option<&Copernicus>) -> Dense {
    let (gx0, gz0, gx1, gz1) = (grid.x0, grid.z0, grid.x_max(), grid.z_max());
    let x0 = ((gx0 - PANO_REACH) / PANO_CELL).floor() * PANO_CELL;
    let z0 = ((gz0 - PANO_REACH) / PANO_CELL).floor() * PANO_CELL;
    let nx = ((gx1 + PANO_REACH - x0) / PANO_CELL).ceil() as usize + 1;
    let nz = ((gz1 + PANO_REACH - z0) / PANO_CELL).ceil() as usize + 1;
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    let mut h = vec![0f32; nx * nz];
    let rows = nz.div_ceil(threads).max(1);
    std::thread::scope(|sc| {
        for (band, chunk) in h.chunks_mut(rows * nx).enumerate() {
            sc.spawn(move || {
                for (kr, row) in chunk.chunks_mut(nx).enumerate() {
                    let k = band * rows + kr;
                    for (i, o) in row.iter_mut().enumerate() {
                        let p: P2 = [x0 + i as f64 * PANO_CELL, z0 + k as f64 * PANO_CELL];
                        // Lidar (the scene's own terrain), averaged over the cell.
                        let lid = |q: P2| {
                            let mut acc = 0.0;
                            for (a, b) in [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25), (0.0, 0.0)] {
                                acc += grid.sample(q[0] + a * PANO_CELL, q[1] + b * PANO_CELL);
                            }
                            acc / 5.0
                        };
                        let dx = (gx0 - p[0]).max(p[0] - gx1).max(0.0);
                        let dz = (gz0 - p[1]).max(p[1] - gz1).max(0.0);
                        let out = dx.hypot(dz);
                        let v = if out <= 0.0 {
                            lid(p)
                        } else {
                            let c = cop.map_or(0.0, |c| c.at(p[0], p[1]));
                            if out >= PANO_BLEND || cop.is_none() {
                                c
                            } else {
                                let e = lid([p[0].clamp(gx0, gx1), p[1].clamp(gz0, gz1)]);
                                let w = out / PANO_BLEND;
                                let w = w * w * (3.0 - 2.0 * w);
                                e * (1.0 - w) + c * w
                            }
                        };
                        *o = v as f32;
                    }
                }
            });
        }
    });
    Dense { x0, z0, cell: PANO_CELL, nx, nz, h }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sea counts wherever the far view reaches it; a few pixels at 0, land under 0, a
    /// lake at its own height and ground the model has not do not.
    #[test]
    fn a_far_view_over_the_sea_has_one() {
        let grid = Grid::dense(0.0, 0.0, 2.0, 501, 501, vec![700.0; 501 * 501]);
        let shore = |from: f64, h: f64| move |x: f64, _: f64| Some(if x > from { h } else { 300.0 });
        assert!(reaches_sea(&grid, shore(20_000.0, 0.0)));
        assert!(!reaches_sea(&grid, shore(34_000.0, 0.0)), "past the panorama's reach");
        assert!(!reaches_sea(&grid, shore(20_000.0, 65.0)), "a lake");
        assert!(!reaches_sea(&grid, shore(20_000.0, -2.0)), "low land");
        assert!(!reaches_sea(&grid, |x, z| Some(if x.hypot(z) < 400.0 { 0.0 } else { 300.0 })), "half a square kilometre");
        assert!(!reaches_sea(&grid, |_, _| None));
        let mut low = vec![700.0; 501 * 501];
        low[1000] = -2.0;
        assert!(!reaches_sea(&Grid::dense(0.0, 0.0, 2.0, 501, 501, low), shore(20_000.0, 0.0)), "ground of its own below the sea");
    }
}
