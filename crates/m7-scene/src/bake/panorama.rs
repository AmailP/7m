//! The panorama: what is seen beyond the 2 m lidar corridor. A coarse height field around
//! the whole route (`PANO_CELL` m cells, `PANO_REACH` m beyond the scene's terrain grid on
//! every side) made from the scene's own terrain (the lidar, at reduced resolution) where
//! that exists, and the Copernicus GLO-30 surface model (1 arc second) elsewhere, shifted
//! by the median lidar - Copernicus difference and blended into the lidar over
//! `PANO_BLEND` m outside the grid. The same model fills the lidar's no-data holes on land
//! (see `ground::clean_dem`). Not drivable; drawn by the game as a far-field mesh.

use super::line::P2;
use crate::format::Grid;
use crate::geo::{utm_to_latlon, LocalFrame};
use crate::lattice::Dense;
use crate::tiff;
use std::path::Path;

pub const PANO_CELL: f64 = 60.0;
pub const PANO_REACH: f64 = 32_000.0;
pub const PANO_BLEND: f64 = 600.0;

pub const ATTRIBUTION: &str = "Panorama: contains modified Copernicus DEM data, \u{a9} DLR e.V. 2010-2014 and \u{a9} Airbus Defence and Space GmbH 2014-2018, provided under COPERNICUS by the European Union and ESA";

/// Copernicus DEM tiles (geographic, 1° x 1°).
pub struct Copernicus {
    /// (lat of the top edge, lon of the left edge, degrees per pixel, raster).
    tiles: Vec<(f64, f64, f64, tiff::Raster)>,
    pub files: Vec<String>,
    frame: LocalFrame,
    /// Added to every sample (median lidar - Copernicus difference) [m].
    pub offset: f64,
}

impl Copernicus {
    /// Load the tiles of `dir` overlapping the latitude / longitude box [lat0, lat1] x
    /// [lon0, lon1] (None when the folder or the tiles are missing).
    pub fn load(dir: &Path, frame: &LocalFrame, ll: [f64; 4]) -> Result<Option<Copernicus>, String> {
        let Ok(rd) = std::fs::read_dir(dir) else { return Ok(None) };
        let mut names: Vec<String> = rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".tif")).collect();
        names.sort();
        let mut tiles = Vec::new();
        let mut files = Vec::new();
        for n in names {
            // ..._N38_00_E014_00_DEM.tif: south-west corner.
            let lat = n.split("_N").nth(1).and_then(|s| s.get(0..2)).and_then(|s| s.parse::<f64>().ok());
            let lon = n.split("_E").nth(1).and_then(|s| s.get(0..3)).and_then(|s| s.parse::<f64>().ok());
            let (Some(lat), Some(lon)) = (lat, lon) else { continue };
            if lat + 1.0 < ll[0] || lat > ll[1] || lon + 1.0 < ll[2] || lon > ll[3] {
                continue;
            }
            let p = dir.join(&n);
            let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            let r = tiff::read_f32(&bytes).map_err(|e| format!("{}: {e}", p.display()))?;
            let px = r.pixel.map_or(1.0 / r.width as f64, |p| p[0]);
            let o = r.origin.unwrap_or([lon, lat + 1.0]);
            // Pixel (0, 0) centre.
            let (top, left) = if r.pixel_is_point { (o[1], o[0]) } else { (o[1] - 0.5 * px, o[0] + 0.5 * px) };
            tiles.push((top, left, px, r));
            files.push(n);
        }
        if tiles.is_empty() {
            return Ok(None);
        }
        Ok(Some(Copernicus { tiles, files, frame: *frame, offset: 0.0 }))
    }

    /// Bilinear height at latitude / longitude (without the offset), None outside the tiles.
    pub fn at_latlon(&self, lat: f64, lon: f64) -> Option<f64> {
        for (top, left, px, r) in &self.tiles {
            let fx = (lon - left) / px;
            let fy = (top - lat) / px;
            if fx < -0.5 || fy < -0.5 || fx > r.width as f64 - 0.5 || fy > r.height as f64 - 0.5 {
                continue;
            }
            let fx = fx.clamp(0.0, (r.width - 1) as f64 - 1e-9);
            let fy = fy.clamp(0.0, (r.height - 1) as f64 - 1e-9);
            let (i, k) = (fx as usize, fy as usize);
            let (u, v) = (fx - i as f64, fy - k as f64);
            let g = |c: usize, rr: usize| {
                let x = r.get(c.min(r.width - 1), rr.min(r.height - 1)) as f64;
                if x.is_finite() && x > -1000.0 { x } else { 0.0 }
            };
            let top_v = g(i, k) * (1.0 - u) + g(i + 1, k) * u;
            let bot_v = g(i, k + 1) * (1.0 - u) + g(i + 1, k + 1) * u;
            return Some(top_v * (1.0 - v) + bot_v * v);
        }
        None
    }

    /// Height at local (x, z), offset applied (0 = sea outside the tiles).
    pub fn at(&self, x: f64, z: f64) -> f64 {
        let u = self.frame.to_utm([x, z]);
        let ll = utm_to_latlon(u[0], u[1], self.frame.zone);
        match self.at_latlon(ll[0], ll[1]) {
            Some(h) if h > 0.0 => h + self.offset,
            _ => 0.0,
        }
    }

    /// Raw height (no offset) at local (x, z).
    pub fn raw(&self, x: f64, z: f64) -> Option<f64> {
        let u = self.frame.to_utm([x, z]);
        let ll = utm_to_latlon(u[0], u[1], self.frame.zone);
        self.at_latlon(ll[0], ll[1])
    }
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
