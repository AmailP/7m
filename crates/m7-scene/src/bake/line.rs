//! Polyline and 1-D signal helpers for the baker (deterministic, allocation-happy).

pub type P2 = [f64; 2];

pub fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

pub fn length(pts: &[P2]) -> f64 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// Resample at uniform arc-length spacing `step` (the last point is kept, so the last
/// interval may be shorter; use `resample_n` for an exact count).
pub fn resample(pts: &[P2], step: f64) -> Vec<P2> {
    let total = length(pts);
    let n = (total / step).round().max(1.0) as usize;
    resample_n(pts, n)
}

/// Resample into `n` equal intervals (n + 1 points).
pub fn resample_n(pts: &[P2], n: usize) -> Vec<P2> {
    let total = length(pts);
    let step = total / n as f64;
    let mut out = Vec::with_capacity(n + 1);
    out.push(pts[0]);
    let mut seg = 0;
    let mut seg_start = 0.0;
    for k in 1..n {
        let target = k as f64 * step;
        while seg + 1 < pts.len() - 1 && seg_start + dist(pts[seg], pts[seg + 1]) < target {
            seg_start += dist(pts[seg], pts[seg + 1]);
            seg += 1;
        }
        let l = dist(pts[seg], pts[seg + 1]).max(1e-12);
        let t = ((target - seg_start) / l).clamp(0.0, 1.0);
        out.push([pts[seg][0] + t * (pts[seg + 1][0] - pts[seg][0]), pts[seg][1] + t * (pts[seg + 1][1] - pts[seg][1])]);
    }
    out.push(*pts.last().unwrap());
    out
}

fn kernel(sigma: f64) -> Vec<f64> {
    let r = (3.0 * sigma).ceil().max(1.0) as usize;
    let mut k: Vec<f64> = (0..=2 * r).map(|i| (-(((i as f64) - r as f64).powi(2)) / (2.0 * sigma * sigma)).exp()).collect();
    let s: f64 = k.iter().sum();
    for v in &mut k {
        *v /= s;
    }
    k
}

/// Gaussian smoothing of a 1-D signal (sigma in samples); the ends are padded by point
/// reflection (v[-k] = 2 v[0] - v[k]), which keeps straight lines straight.
pub fn gauss(v: &[f64], sigma: f64) -> Vec<f64> {
    if sigma <= 0.0 || v.len() < 3 {
        return v.to_vec();
    }
    let k = kernel(sigma);
    let r = k.len() / 2;
    let n = v.len() as isize;
    let at = |i: isize| -> f64 {
        if i < 0 {
            let j = (-i).min(n - 1);
            2.0 * v[0] - v[j as usize]
        } else if i >= n {
            let j = (2 * (n - 1) - i).max(0);
            2.0 * v[n as usize - 1] - v[j as usize]
        } else {
            v[i as usize]
        }
    };
    (0..n)
        .map(|i| k.iter().enumerate().map(|(j, w)| w * at(i + j as isize - r as isize)).sum())
        .collect()
}

/// "Twicing" Gaussian: 2 G v - G G v. Still a low-pass filter, but with much less bias
/// on curves (corner cutting is O(sigma^4) instead of O(sigma^2)).
pub fn gauss_twice(v: &[f64], sigma: f64) -> Vec<f64> {
    let g = gauss(v, sigma);
    let gg = gauss(&g, sigma);
    g.iter().zip(&gg).map(|(a, b)| 2.0 * a - b).collect()
}

pub fn smooth_pts(pts: &[P2], sigma: f64, twice: bool) -> Vec<P2> {
    let xs: Vec<f64> = pts.iter().map(|p| p[0]).collect();
    let zs: Vec<f64> = pts.iter().map(|p| p[1]).collect();
    let f = if twice { gauss_twice } else { gauss };
    let (xs, zs) = (f(&xs, sigma), f(&zs, sigma));
    xs.into_iter().zip(zs).map(|(x, z)| [x, z]).collect()
}

/// Running median over ±`half` samples, ignoring NaN (NaN where the window is all NaN).
pub fn median(v: &[f64], half: usize) -> Vec<f64> {
    let n = v.len();
    let mut out = Vec::with_capacity(n);
    let mut buf = Vec::with_capacity(2 * half + 1);
    for i in 0..n {
        buf.clear();
        for &x in &v[i.saturating_sub(half)..(i + half + 1).min(n)] {
            if x.is_finite() {
                buf.push(x);
            }
        }
        if buf.is_empty() {
            out.push(f64::NAN);
        } else {
            buf.sort_by(|a, b| a.total_cmp(b));
            out.push(buf[buf.len() / 2]);
        }
    }
    out
}

/// Fill NaN gaps by linear interpolation (ends: nearest value).
pub fn fill_gaps(v: &mut [f64], default: f64) {
    let n = v.len();
    let idx: Vec<usize> = (0..n).filter(|&i| v[i].is_finite()).collect();
    if idx.is_empty() {
        v.iter_mut().for_each(|x| *x = default);
        return;
    }
    for i in 0..n {
        if v[i].is_finite() {
            continue;
        }
        let after = idx.partition_point(|&j| j < i);
        v[i] = match (after.checked_sub(1).map(|a| idx[a]), idx.get(after)) {
            (Some(a), Some(&b)) => v[a] + (v[b] - v[a]) * (i - a) as f64 / (b - a) as f64,
            (Some(a), None) => v[a],
            (None, Some(&b)) => v[b],
            (None, None) => default,
        };
    }
}

/// Unit tangents by central differences.
pub fn tangents(pts: &[P2]) -> Vec<P2> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let a = pts[i.saturating_sub(1)];
            let b = pts[(i + 1).min(n - 1)];
            let d = [b[0] - a[0], b[1] - a[1]];
            let l = d[0].hypot(d[1]).max(1e-12);
            [d[0] / l, d[1] / l]
        })
        .collect()
}

/// Signed curvature [1/m] (positive turning right, i.e. towards +normal), uniform spacing.
pub fn curvature(pts: &[P2], step: f64) -> Vec<f64> {
    let t = tangents(pts);
    let n = pts.len();
    let mut h: Vec<f64> = t.iter().map(|v| v[1].atan2(v[0])).collect();
    for i in 1..n {
        while h[i] - h[i - 1] > std::f64::consts::PI {
            h[i] -= std::f64::consts::TAU;
        }
        while h[i] - h[i - 1] < -std::f64::consts::PI {
            h[i] += std::f64::consts::TAU;
        }
    }
    (0..n)
        .map(|i| {
            let a = i.saturating_sub(1);
            let b = (i + 1).min(n - 1);
            // atan2(z, x) grows when turning from +X towards +Z (south): a right turn when
            // driving east. Right normal = (-tz, tx), so this is curvature towards +normal.
            (h[b] - h[a]) / (step * (b - a) as f64)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothing_keeps_lines_and_circles() {
        let line: Vec<P2> = (0..100).map(|i| [i as f64, 0.5 * i as f64]).collect();
        let s = smooth_pts(&line, 8.0, true);
        for (a, b) in line.iter().zip(&s) {
            assert!(dist(*a, *b) < 1e-9);
        }
        // Circle radius 100 m: twicing keeps the radius within a few cm at sigma 8 m.
        let circ: Vec<P2> = (0..400).map(|i| {
            let a = i as f64 / 100.0;
            [100.0 * a.cos(), 100.0 * a.sin()]
        }).collect();
        let s = smooth_pts(&circ, 8.0, true);
        for p in &s[50..350] {
            assert!((p[0].hypot(p[1]) - 100.0).abs() < 0.05, "{}", p[0].hypot(p[1]));
        }
        let k = curvature(&s, 1.0);
        assert!((k[200].abs() - 0.01).abs() < 2e-4, "{}", k[200]);
    }

    #[test]
    fn median_and_gaps() {
        let v = [1.0, 100.0, 1.0, 1.0, f64::NAN, 2.0];
        let m = median(&v, 1);
        assert_eq!(m[1], 1.0);
        let mut g = vec![f64::NAN, 1.0, f64::NAN, 3.0, f64::NAN];
        fill_gaps(&mut g, 0.0);
        assert_eq!(g, vec![1.0, 1.0, 2.0, 3.0, 3.0]);
        let r = resample_n(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], 4);
        assert_eq!(r.len(), 5);
        assert!(dist(r[2], [10.0, 0.0]) < 1e-9);
    }
}
