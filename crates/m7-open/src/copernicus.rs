//! The Copernicus GLO-30 surface model (1 arc second) from its GeoTIFF tiles: the ground
//! past the lidar and in its holes.

use crate::geo::LocalFrame;
use crate::tiff;
use std::path::Path;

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
        let ll = self.frame.local_to_latlon([x, z]);
        match self.at_latlon(ll[0], ll[1]) {
            Some(h) if h > 0.0 => h + self.offset,
            _ => 0.0,
        }
    }

    /// Raw height (no offset) at local (x, z).
    pub fn raw(&self, x: f64, z: f64) -> Option<f64> {
        let ll = self.frame.local_to_latlon([x, z]);
        self.at_latlon(ll[0], ll[1])
    }

    /// The model's own post `a` arc seconds north and `b` east, None outside the tiles or
    /// where it has no data. (Posts lie on whole arc seconds up to 50 degrees north.)
    pub fn post(&self, a: i64, b: i64) -> Option<f32> {
        self.tiles.iter().find_map(|(top, left, _, r)| {
            let (row, col) = ((top * 3600.0).round() as i64 - a, b - (left * 3600.0).round() as i64);
            let inside = row >= 0 && col >= 0 && row < r.height as i64 && col < r.width as i64;
            inside.then(|| r.get(col as usize, row as usize)).filter(|h| h.is_finite() && *h > -1000.0)
        })
    }

    /// Whether there is a tile of the degree square with this south and west side.
    pub fn has_square(&self, south: i64, west: i64) -> bool {
        self.tiles.iter().any(|(top, left, ..)| (top - 1.0).round() as i64 == south && left.round() as i64 == west)
    }

    /// Whether every tile's posts lie on whole arc seconds ([`Copernicus::post`]).
    pub fn on_seconds(&self) -> bool {
        let whole = |v: f64| (v - v.round()).abs() < 1e-3;
        self.tiles.iter().all(|(top, left, px, _)| whole(top * 3600.0) && whole(left * 3600.0) && (px * 3600.0 - 1.0).abs() < 1e-6)
    }
}
