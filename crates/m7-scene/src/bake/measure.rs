//! Measurements on the reference data: asphalt extent across the road on the orthophoto,
//! and the road's flat band in the terrain model.

use super::input::{Dem, Ortho};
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

/// Asphalt extent left / right of the centre line [m] (NaN where it cannot be read: no
/// photo, no road colour near the centre, or an implausible run).
pub fn ortho_edges(ortho: &Ortho, p: P2, n: P2) -> (f64, f64) {
    const STEP: f64 = 0.2;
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
                None => return (f64::NAN, f64::NAN),
                Some(true) if start.is_none() => start = Some(kk),
                _ => {}
            }
        }
        if start.is_some() {
            break;
        }
    }
    let Some(k0) = start else { return (f64::NAN, f64::NAN) };
    let gap = (GAP / STEP) as i32;
    let walk = |dir: i32| -> f64 {
        let mut last = k0;
        let mut k = k0;
        while (k - k0).abs() < 2 * k_max {
            k += dir;
            if k.abs() > k_max {
                return f64::NAN;
            }
            match road(k) {
                Some(true) => last = k,
                Some(false) => {
                    if (k - last).abs() > gap {
                        break;
                    }
                }
                None => return f64::NAN,
            }
        }
        (last as f64 + 0.5 * dir as f64) * STEP
    };
    let (l, r) = (-walk(-1), walk(1));
    if !(l.is_finite() && r.is_finite()) || l + r < 4.0 || l < 0.5 || r < 0.5 {
        return (f64::NAN, f64::NAN);
    }
    (l, r)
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
