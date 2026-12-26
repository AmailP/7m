//! The Copernicus GLO-30 surface model (1 arc second) from its GeoTIFF tiles: the ground
//! past the lidar and in its holes.

use crate::lidar::Files;
use crate::tiff;

/// Copernicus DEM tiles (geographic, 1° x 1°).
pub struct Copernicus {
    /// (lat of the top edge, lon of the left edge, degrees per pixel, raster).
    tiles: Vec<(f64, f64, f64, tiff::Raster)>,
}

impl Copernicus {
    /// Those of these tiles that overlap one of the latitude / longitude boxes [lat0, lat1] x
    /// [lon0, lon1].
    pub fn load(files: &Files, boxes: &[[f64; 4]]) -> Result<Copernicus, String> {
        let mut tiles = Vec::new();
        for e in &files.entries {
            // ..._N38_00_E014_00_DEM.tif: south-west corner.
            let part = |k: &str, n: usize| e.name().split(k).nth(1).and_then(|s| s.get(0..n)).and_then(|s| s.parse::<f64>().ok());
            let (Some(lat), Some(lon)) = (part("_N", 2), part("_E", 3)) else {
                return Err(format!("{}: its name gives no degree square", e.path));
            };
            if boxes.iter().all(|ll| lat + 1.0 < ll[0] || lat > ll[1] || lon + 1.0 < ll[2] || lon > ll[3]) {
                continue;
            }
            let r = tiff::read_f32(&files.bytes(e)?).map_err(|x| format!("{}: {x}", e.path))?;
            let px = r.pixel.map_or(1.0 / r.width as f64, |p| p[0]);
            let o = r.origin.unwrap_or([lon, lat + 1.0]);
            // Pixel (0, 0) centre.
            let (top, left) = if r.pixel_is_point { (o[1], o[0]) } else { (o[1] - 0.5 * px, o[0] + 0.5 * px) };
            tiles.push((top, left, px, r));
        }
        Ok(Copernicus { tiles })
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
