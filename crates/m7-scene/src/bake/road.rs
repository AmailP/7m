//! Road ribbons from OSM centre lines: smoothing, profile from the terrain model, widths
//! from the orthophoto, crossfall and superelevation, markings flags.

use super::input::{Dem, Ortho};
use super::line::{self, P2};
use super::measure;
use crate::format::{flags, RoadSample};

/// Horizontal smoothing of the centre line ("twicing" Gaussian sigma) [m].
pub const PLAN_SIGMA: f64 = 8.0;
/// Profile smoothing [m].
pub const PROFILE_SIGMA: f64 = 12.0;
/// Crown crossfall on straights (2.5 %).
pub const CROWN: f64 = 0.025;
/// Largest superelevation (7 %, the Italian design maximum for this class of road).
pub const MAX_BANK: f64 = 0.07;
/// Gravel verge beyond the asphalt [m].
pub const VERGE: f64 = 1.0;

/// Running max (`dilate`) or min over ±`half` samples.
fn morph(v: &[f64], half: usize, max: bool) -> Vec<f64> {
    let n = v.len();
    (0..n)
        .map(|i| {
            let w = &v[i.saturating_sub(half)..(i + half + 1).min(n)];
            if max {
                w.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            } else {
                w.iter().copied().fold(f64::INFINITY, f64::min)
            }
        })
        .collect()
}

/// Morphological closing (dilate, then erode) with a window of 2 `half` + 1 samples. The
/// line is extended past both ends by point reflection (a straight slope continues as
/// itself), so the ends are not flattened: a plain truncated window raises a descending
/// line's end to its height `half` samples earlier.
fn closing(v: &[f64], half: usize) -> Vec<f64> {
    let n = v.len();
    if n < 2 {
        return v.to_vec();
    }
    let pad = 2 * half;
    let at = |i: isize| -> f64 {
        let last = n as isize - 1;
        if i < 0 {
            2.0 * v[0] - v[(-i).min(last) as usize]
        } else if i > last {
            2.0 * v[last as usize] - v[(2 * last - i).max(0) as usize]
        } else {
            v[i as usize]
        }
    };
    let ext: Vec<f64> = (-(pad as isize)..(n + pad) as isize).map(at).collect();
    let c = morph(&morph(&ext, half, true), half, false);
    c[pad..pad + n].to_vec()
}

/// Centre-line heights along `pts` (1 m apart): the median of five terrain samples across
/// the carriageway; dips narrower than 60 m are filled (bridges and culverts are missing
/// from a bare-earth model: a morphological closing), climbs steeper than `max_grade` are
/// cut down (the ground over a tunnel mouth), then the line is smoothed.
/// Returns (y, dy/ds, metres of dips filled, metres cut down).
pub fn profile(dem: &Dem, pts: &[P2], normals: &[P2], max_grade: f64) -> (Vec<f64>, Vec<f64>, usize, usize) {
    let p = profile_with(dem, pts, normals, max_grade, &[]);
    (p.y, p.dy, p.dips, p.cut)
}

/// A road profile and the ground it was made from.
pub struct Profile {
    pub y: Vec<f64>,
    pub dy: Vec<f64>,
    /// Ground under the centre line (median across the carriageway; NaN-free).
    pub ground: Vec<f64>,
    pub dips: usize,
    pub cut: usize,
}

/// As [`profile`], with sample index ranges `spans` (tunnels, tagged bridges) where the
/// ground is ignored and the line runs straight between the span's ends.
pub fn profile_with(dem: &Dem, pts: &[P2], normals: &[P2], max_grade: f64, spans: &[(usize, usize)]) -> Profile {
    profile_opts(dem, pts, normals, max_grade, spans, &PROFILE_ROAD)
}

/// How a profile is made from the ground (see [`profile_with`]).
pub struct ProfileOpts {
    /// Lateral offsets of the ground samples across the carriageway [m].
    pub across: [f64; 5],
    /// Half window of the dip-filling closing [samples] (dips narrower than twice this).
    pub close: usize,
    /// Smoothing (twicing Gaussian σ, then a plain one) [m].
    pub sigma: [f64; 2],
    /// Also fill: descents steeper than the grade limit are raised (an embankment), so the
    /// limit holds both ways, not only on climbs.
    pub fill: bool,
}

/// Roads and links.
pub const PROFILE_ROAD: ProfileOpts = ProfileOpts { across: [-3.0, -1.5, 0.0, 1.5, 3.0], close: 30, sigma: [PROFILE_SIGMA, 4.0], fill: false };
/// Village streets: narrow, short, steep, often between houses (the ground sampled within
/// the carriageway, only small dips filled: an underpass is a real dip), smoothed less.
pub const PROFILE_STREET: ProfileOpts = ProfileOpts { across: [-1.2, -0.6, 0.0, 0.6, 1.2], close: 4, sigma: [5.0, 2.0], fill: false };
/// A lane to a site kept drivable (`network::LinkLine::max_grade`): as a street, the
/// grade limit held by cutting and filling.
pub const PROFILE_LANE: ProfileOpts = ProfileOpts { fill: true, ..PROFILE_STREET };

/// As [`profile_with`], with the sampling and smoothing of `o`.
pub fn profile_opts(dem: &Dem, pts: &[P2], normals: &[P2], max_grade: f64, spans: &[(usize, usize)], o: &ProfileOpts) -> Profile {
    let mut raw: Vec<f64> = pts
        .iter()
        .zip(normals)
        .map(|(p, n)| {
            let mut v: Vec<f64> = o.across
                .iter()
                .map(|d| dem.sample(p[0] + d * n[0], p[1] + d * n[1]))
                .filter(|h| h.is_finite())
                .collect();
            if v.is_empty() {
                return f64::NAN;
            }
            v.sort_by(|a, b| a.total_cmp(b));
            v[v.len() / 2]
        })
        .collect();
    line::fill_gaps(&mut raw, 0.0);
    let ground = raw.clone();
    let n = raw.len();
    for &(a, b) in spans {
        let (a, b) = (a.min(n - 1), b.min(n - 1));
        if b > a {
            let (ya, yb) = (raw[a], raw[b]);
            for (k, v) in raw.iter_mut().enumerate().take(b + 1).skip(a) {
                *v = ya + (yb - ya) * (k - a) as f64 / (b - a) as f64;
            }
        }
    }
    let closed = closing(&raw, o.close);
    let mut dips = 0;
    let mut work: Vec<f64> = raw
        .iter()
        .zip(&closed)
        .map(|(&r, &c)| {
            if r < c - 0.3 {
                dips += 1;
                c
            } else {
                r
            }
        })
        .collect();
    let before = work.clone();
    for i in 1..work.len() {
        work[i] = work[i].min(work[i - 1] + max_grade);
    }
    for i in (0..work.len() - 1).rev() {
        work[i] = work[i].min(work[i + 1] + max_grade);
    }
    if o.fill {
        for i in 1..work.len() {
            work[i] = work[i].max(work[i - 1] - max_grade);
        }
        for i in (0..work.len() - 1).rev() {
            work[i] = work[i].max(work[i + 1] - max_grade);
        }
    }
    let cut = work.iter().zip(&before).filter(|(a, b)| **a < **b - 0.05).count();
    let y = line::gauss(&line::gauss_twice(&work, o.sigma[0]), o.sigma[1]);
    let n = y.len();
    let dy = (0..n)
        .map(|i| {
            let a = i.saturating_sub(1);
            let b = (i + 1).min(n - 1);
            (y[b] - y[a]) / (b - a) as f64
        })
        .collect();
    Profile { y, dy, ground, dips, cut }
}

/// Total asphalt width along `pts` measured on the orthophoto every 2 m (NaN where it
/// cannot be read), as (left, right) extents.
pub fn ortho_widths(ortho: &Ortho, pts: &[P2], normals: &[P2]) -> Vec<f64> {
    let mut w = vec![f64::NAN; pts.len()];
    for i in (0..pts.len()).step_by(2) {
        let (l, r) = measure::ortho_edges(ortho, pts[i], normals[i]);
        w[i] = l + r;
    }
    w
}

/// Robust width profile: running median over ±`half` m, clamped, gaps filled, smoothed.
pub fn smooth_width(w: &[f64], half: usize, lo: f64, hi: f64, default: f64) -> Vec<f64> {
    let mut m = line::median(w, half);
    for v in &mut m {
        if v.is_finite() {
            *v = v.clamp(lo, hi);
        }
    }
    line::fill_gaps(&mut m, default);
    line::gauss(&m, 15.0)
}

/// Superelevation from curvature: (crown, plane slope) per sample, smoothed so the
/// cross-section rotates over ~40 m. Curves tighter than about R 600 m are banked towards
/// their inside (full plane tilt from R 250 m), up to `MAX_BANK`.
pub fn crossfall(kappa: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let mut crown = Vec::with_capacity(kappa.len());
    let mut slope = Vec::with_capacity(kappa.len());
    for &k in kappa {
        let a = k.abs();
        let t = ((a - 1.0 / 600.0) / (1.0 / 250.0 - 1.0 / 600.0)).clamp(0.0, 1.0);
        let w = t * t * (3.0 - 2.0 * t);
        let e = (0.025 + 7.0 * a).clamp(0.025, MAX_BANK);
        crown.push(CROWN * (1.0 - w));
        // Turning right (k > 0, towards +d): the right side is lower.
        slope.push(-k.signum() * w * e);
    }
    (line::gauss(&crown, 15.0), line::gauss(&slope, 15.0))
}

/// Uniform 1 m samples of a smoothed centre line with unit right normals.
pub fn frame(pts: &[P2]) -> (Vec<P2>, Vec<P2>) {
    let n = line::length(pts).round().max(1.0) as usize;
    let p = line::resample_n(pts, n);
    let t = line::tangents(&p);
    let nn = t.iter().map(|v| [-v[1], v[0]]).collect();
    (p, nn)
}

/// Assemble the samples. `hw`: asphalt half widths (left, right); `median`: hatched half
/// width; `flag`: per-sample flags.
#[allow(clippy::too_many_arguments)]
pub fn samples(pts: &[P2], normals: &[P2], y: &[f64], dy: &[f64], hw: &[[f64; 2]], crown: &[f64], slope: &[f64], median: &[f64], flag: &[u8]) -> Vec<RoadSample> {
    let mut s = 0.0;
    let mut out = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        if i > 0 {
            s += line::dist(pts[i - 1], pts[i]);
        }
        out.push(RoadSample {
            s,
            p: pts[i],
            n: normals[i],
            y: y[i],
            dy: dy[i],
            hw: hw[i],
            verge: VERGE,
            crown: crown[i],
            slope: slope[i],
            median: median[i],
            flags: flag[i],
            kerb: [0.0, 0.0],
            surf: 0,
        });
    }
    out
}

/// Solid centre line in curves tighter than R 250 m (with 30 m lead-in either side).
pub fn solid_in_curves(kappa: &[f64], flag: &mut [u8]) {
    let n = kappa.len();
    for i in 0..n {
        if kappa[i].abs() > 1.0 / 250.0 {
            for f in flag.iter_mut().take((i + 30).min(n)).skip(i.saturating_sub(30)) {
                *f |= flags::SOLID_CENTRE;
            }
        }
    }
}
