//! Measurements on the reference data: asphalt extent across the road on the orthophoto,
//! and the road's flat band in the terrain model.

use super::input::{Dem, OrthoTiles};
use super::line::P2;

/// Is this orthophoto colour road surface (asphalt, light or new and dark, or paint)?
pub fn is_road_rgb(c: [f64; 3]) -> bool {
    let (r, g, b) = (c[0], c[1], c[2]);
    let lum = (r + g + b) / 3.0;
    let sat = r.max(g).max(b) - r.min(g).min(b);
    // Light, worn asphalt and paint: neutral grey.
    if lum >= 120.0 && sat <= 10.0 {
        return true;
    }
    if lum >= 165.0 && sat <= 14.0 {
        return true;
    }
    // New, dark asphalt: bluish grey (vegetation is greener, dry grass redder).
    (70.0..=140.0).contains(&lum) && b >= g - 2.0 && b >= r + 2.0 && sat <= 22.0
}

/// Step [m] of the asphalt walk across the road (`edge_steps`).
const EDGE_STEP: f64 = 0.2;

/// Asphalt extent left / right of the centre line [m] from the walk's last road steps
/// (`edge_steps`): the same arithmetic whether the steps were just read off the tiles or
/// come from the measurement cache (`ocache`), so the widths are the same to the bit.
pub fn edges_from_steps(kl: i32, kr: i32) -> (f64, f64) {
    let at = |last: i32, dir: i32| (last as f64 + 0.5 * dir as f64) * EDGE_STEP;
    (-at(kl, -1), at(kr, 1))
}

/// Asphalt extent across the road at `p` (normal `n`) on the orthophoto tiles, as the
/// walk's last road step on the left and on the right (`edges_from_steps` makes metres of
/// them); None where it cannot be read: no photo, no road colour near the centre, or an
/// implausible run.
pub fn edge_steps(ortho: &OrthoTiles, p: P2, n: P2) -> Option<(i32, i32)> {
    const STEP: f64 = EDGE_STEP;
    const MAX: f64 = 14.0;
    const GAP: f64 = 1.0;
    let k_max = (MAX / STEP) as i32;
    let road = |k: i32| -> Option<bool> {
        let d = k as f64 * STEP;
        ortho.rgb(p[0] + d * n[0], p[1] + d * n[1]).map(is_road_rgb)
    };
    // Start at the road pixel nearest the centre (within 3 m).
    let mut start = None;
    for k in 0..=(3.0 / STEP) as i32 {
        for kk in [k, -k] {
            match road(kk) {
                None => return None,
                Some(true) if start.is_none() => start = Some(kk),
                _ => {}
            }
        }
        if start.is_some() {
            break;
        }
    }
    let k0 = start?;
    let gap = (GAP / STEP) as i32;
    let walk = |dir: i32| -> Option<i32> {
        let mut last = k0;
        let mut k = k0;
        while (k - k0).abs() < 2 * k_max {
            k += dir;
            if k.abs() > k_max {
                return None;
            }
            match road(k) {
                Some(true) => last = k,
                Some(false) => {
                    if (k - last).abs() > gap {
                        break;
                    }
                }
                None => return None,
            }
        }
        Some(last)
    };
    let (kl, kr) = (walk(-1)?, walk(1)?);
    let (l, r) = edges_from_steps(kl, kr);
    if !(l.is_finite() && r.is_finite()) || l + r < 4.0 || l < 0.5 || r < 0.5 {
        return None;
    }
    Some((kl, kr))
}

/// Bare ground (bright, not green) at `q` on the tiles, or no photo there (a river bed's
/// test, `ground::river_beds`).
pub fn bare_bed(ortho: &OrthoTiles, q: P2) -> bool {
    ortho.rgb(q[0], q[1]).is_none_or(|c| {
        let lum = (c[0] + c[1] + c[2]) / 3.0;
        lum > 125.0 && c[1] < c[0] + 4.0
    })
}

/// Road colour at any of `pts` on the tiles (`terraces`: asphalt on a tread).
pub fn any_road(ortho: &OrthoTiles, pts: &[P2]) -> bool {
    pts.iter().any(|q| ortho.rgb(q[0], q[1]).is_some_and(is_road_rgb))
}

/// Vegetation at `p` on the tiles (or no photo there): not bare ground, roofs, paving
/// (`terraces`: the groves).
pub fn vegetation(ortho: &OrthoTiles, p: P2) -> bool {
    match ortho.rgb(p[0], p[1]) {
        None => true,
        Some(q) => {
            let (r, g, b) = (q[0], q[1], q[2]);
            let lum = (r + g + b) / 3.0;
            let green = g + 8.0 >= r && g > b + 4.0;
            !is_road_rgb(q) && !(r > g + 25.0 && r > 110.0) && (green || lum < 95.0)
        }
    }
}

/// Road colour at half or more of those of `pts` the tiles cover (false where they cover
/// none) (`junction`: a painted island, not a kerbed one).
pub fn mostly_road(ortho: &OrthoTiles, pts: &[P2]) -> bool {
    let (mut road, mut seen) = (0usize, 0usize);
    for p in pts {
        if let Some(rgb) = ortho.rgb(p[0], p[1]) {
            seen += 1;
            if is_road_rgb(rgb) {
                road += 1;
            }
        }
    }
    !(seen == 0 || (road as f64) < 0.5 * seen as f64)
}

/// Land-cover colour code of a cover cell (`ground::cover`): no photo there, or which of the
/// colour tests of the cell's mean orthophoto colour hold (bit 0: blue and dark, water;
/// bit 1: very light, sand; bits 2-4: the first of light and neutral (paving), light,
/// dark green (trees), green (scrub), or none of them). `ground::cover_class` turns it,
/// with the height and slope, into the class.
pub const COVER_NO_PHOTO: u8 = 31;

/// The cover cell's colour code (`COVER_NO_PHOTO`) from the mean of 3 x 3 samples over the
/// cell of side `cell` centred on (x, z).
pub fn cover_code(ortho: &OrthoTiles, x: f64, z: f64, cell: f64) -> u8 {
    let mut acc = [0.0; 3];
    let mut n = 0;
    for a in [-0.33, 0.0, 0.33] {
        for b in [-0.33, 0.0, 0.33] {
            if let Some(rgb) = ortho.rgb(x + a * cell, z + b * cell) {
                for q in 0..3 {
                    acc[q] += rgb[q];
                }
                n += 1;
            }
        }
    }
    if n < 5 {
        return COVER_NO_PHOTO;
    }
    let (r, g, b) = (acc[0] / n as f64, acc[1] / n as f64, acc[2] / n as f64);
    let lum = (r + g + b) / 3.0;
    let sat = r.max(g).max(b) - r.min(g).min(b);
    let water = b > g + 4.0 && b > r + 8.0 && lum < 140.0;
    let sand = lum > 165.0;
    let rest = [lum > 150.0 && sat < 16.0, lum > 150.0, g >= r - 2.0 && lum < 78.0, g >= r - 6.0 && lum < 115.0].iter().position(|&t| t).unwrap_or(4) as u8;
    water as u8 | (sand as u8) << 1 | rest << 2
}

/// Lateral offset of the centre of the road's flat band in the terrain model [m], or NaN.
/// The road is the planar strip (small second difference across) about 7 m wide; the
/// embankment edges are kinks.
pub fn dem_offset(dem: &Dem, p: P2, n: P2) -> f64 {
    let hs: Vec<f64> = (-12..=12).map(|k| dem.sample(p[0] + k as f64 * n[0], p[1] + k as f64 * n[1])).collect();
    if hs.iter().any(|h| !h.is_finite()) {
        return f64::NAN;
    }
    // |second difference| at each metre.
    let curv: Vec<f64> = (1..hs.len() - 1).map(|i| (hs[i + 1] - 2.0 * hs[i] + hs[i - 1]).abs()).collect();
    let mut best = (f64::INFINITY, f64::NAN);
    for o in -5..=5 {
        // Band of 7 m centred at o (indices: curv[i] is at d = i - 11).
        let c: f64 = (-3..=3).map(|d| curv[(o + d + 11) as usize]).sum();
        if c < best.0 {
            best = (c, o as f64);
        }
    }
    best.1
}
