//! Assembling centre lines from OSM ways.

use super::input::Way;
use super::line::{dist, resample_n, P2};

/// Concatenate the ways with these ids in order, each flipped to continue from the end of
/// the previous one (the first is oriented towards the second).
pub fn chain(ways: &[Way], ids: &[u64]) -> Result<Vec<P2>, String> {
    let get = |id: u64| ways.iter().find(|w| w.id == id).ok_or(format!("OSM way {id} not found"));
    let mut out: Vec<P2> = Vec::new();
    for (k, &id) in ids.iter().enumerate() {
        let mut pts = get(id)?.pts.clone();
        if k == 0 {
            if let Some(&next) = ids.get(1) {
                let n = &get(next)?.pts;
                let (a, b) = (pts[0], *pts.last().unwrap());
                let dn = |p: P2| dist(p, n[0]).min(dist(p, *n.last().unwrap()));
                if dn(a) < dn(b) {
                    pts.reverse();
                }
            }
        } else {
            let end = *out.last().unwrap();
            if dist(pts[0], end) > dist(*pts.last().unwrap(), end) {
                pts.reverse();
            }
            if dist(pts[0], end) > 30.0 {
                return Err(format!("OSM way {id} does not join the previous one ({:.0} m gap)", dist(pts[0], end)));
            }
            if dist(pts[0], end) < 0.01 {
                pts.remove(0);
            }
        }
        out.extend(pts);
    }
    Ok(out)
}

/// Centre line between two roughly parallel polylines with the same direction and ends
/// (a dual carriageway): midpoints of `a` resampled every ~2 m and their nearest points on
/// `b`, plus the separation there.
pub fn midline(a: &[P2], b: &[P2]) -> (Vec<P2>, Vec<f64>) {
    let la = super::line::length(a);
    let n = (la / 2.0).round().max(2.0) as usize;
    let ra = resample_n(a, n);
    let mut mid = Vec::with_capacity(ra.len());
    let mut sep = Vec::with_capacity(ra.len());
    for p in &ra {
        let q = nearest_on(b, *p);
        mid.push([(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5]);
        sep.push(dist(*p, q));
    }
    (mid, sep)
}

/// Nearest point of a polyline to `p`.
pub fn nearest_on(pl: &[P2], p: P2) -> P2 {
    let mut best = (f64::INFINITY, pl[0]);
    for w in pl.windows(2) {
        let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
        let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
        let t = (((p[0] - w[0][0]) * d[0] + (p[1] - w[0][1]) * d[1]) / l2).clamp(0.0, 1.0);
        let q = [w[0][0] + t * d[0], w[0][1] + t * d[1]];
        let dd = dist(p, q);
        if dd < best.0 {
            best = (dd, q);
        }
    }
    best.1
}

/// Index of the polyline vertex nearest to `p`.
pub fn nearest_index(pl: &[P2], p: P2) -> usize {
    let mut best = (f64::INFINITY, 0);
    for (i, q) in pl.iter().enumerate() {
        let d = dist(*q, p);
        if d < best.0 {
            best = (d, i);
        }
    }
    best.1
}
