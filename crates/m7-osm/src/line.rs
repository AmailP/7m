//! Lines and rings in the plane.

pub type P2 = [f64; 2];

pub fn dist(a: P2, b: P2) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt()
}

pub fn length(pts: &[P2]) -> f64 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// A ring's area, above zero when it runs counter-clockwise seen from above (x east, z south).
pub fn area(ring: &[P2]) -> f64 {
    let n = ring.len();
    -0.5 * (0..n).map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1]).sum::<f64>()
}

pub fn inside(ring: &[P2], p: P2) -> bool {
    let n = ring.len();
    (0..n).fold(false, |on, i| {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        on ^ ((a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]))
    })
}

/// The box round some points [x0, x1, z0, z1].
pub fn box_of<'a>(pts: impl IntoIterator<Item = &'a P2>) -> [f64; 4] {
    pts.into_iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])])
}

pub fn grown(b: [f64; 4], by: f64) -> [f64; 4] {
    [b[0] - by, b[1] + by, b[2] - by, b[3] + by]
}

pub fn meet(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[1] && a[1] >= b[0] && a[2] <= b[3] && a[3] >= b[2]
}

/// The part of a ring in a box: its outline follows the box's sides where the ring is cut.
pub fn cut_ring(ring: &[P2], b: [f64; 4]) -> Vec<P2> {
    let mut out = ring.to_vec();
    for (axis, limit, sign) in [(0, b[0], 1.0), (0, b[1], -1.0), (1, b[2], 1.0), (1, b[3], -1.0)] {
        let into = std::mem::take(&mut out);
        let past = |p: P2| (p[axis] - limit) * sign;
        for i in 0..into.len() {
            let (p, q) = (into[i], into[(i + 1) % into.len()]);
            let (a, c) = (past(p), past(q));
            if a >= 0.0 {
                out.push(p);
            }
            if (a >= 0.0) != (c >= 0.0) {
                let t = a / (a - c);
                out.push(std::array::from_fn(|k| if k == axis { limit } else { p[k] + t * (q[k] - p[k]) }));
            }
        }
    }
    out
}

/// The points of a line that it needs to stay within `off` of itself; its ends stay.
pub fn simplified(pts: &[P2], off: f64) -> Vec<P2> {
    let mut keep = vec![false; pts.len()];
    let mut todo = vec![(0, pts.len() - 1)];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    while let Some((a, b)) = todo.pop() {
        let far = (a + 1..b).map(|i| (to_segment(pts[a], pts[b], pts[i]), i)).max_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((d, i)) = far.filter(|f| f.0 > off) {
            debug_assert!(d > off);
            keep[i] = true;
            todo.extend([(a, i), (i, b)]);
        }
    }
    pts.iter().zip(keep).filter(|k| k.1).map(|k| *k.0).collect()
}

/// A ring simplified as [`simplified`], split where it is widest.
pub fn simplified_ring(ring: &[P2], off: f64) -> Vec<P2> {
    let far = (0..ring.len()).max_by(|&a, &b| dist(ring[0], ring[a]).total_cmp(&dist(ring[0], ring[b]))).unwrap_or(0);
    if far == 0 {
        return ring.to_vec();
    }
    let mut out = simplified(&ring[..=far], off);
    let back: Vec<P2> = ring[far..].iter().chain(&ring[..1]).copied().collect();
    out.pop();
    out.extend(simplified(&back, off));
    out.pop();
    out
}

/// How far `p` is from the piece a to b.
pub fn to_segment(a: P2, b: P2, p: P2) -> f64 {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dz * dz;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0) } else { 0.0 };
    dist([a[0] + t * dx, a[1] + t * dz], p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_is_cut_by_a_box() {
        let ring = [[-10.0, -10.0], [-10.0, 10.0], [10.0, 10.0], [10.0, -10.0]];
        assert_eq!(area(&ring), 400.0);
        assert_eq!(area(&cut_ring(&ring, [0.0, 50.0, -50.0, 4.0])), 140.0);
        assert!(cut_ring(&ring, [20.0, 30.0, 0.0, 1.0]).is_empty());
        assert_eq!(cut_ring(&ring, [-1.0, 1.0, -1.0, 1.0]).len(), 4);
    }

    #[test]
    fn a_simplified_line_stays_near_itself() {
        let pts: Vec<P2> = (0..200).map(|i| [i as f64, 3.0 * (i as f64 / 9.0).sin()]).collect();
        let s = simplified(&pts, 0.1);
        assert!(s.len() < 80 && s[0] == pts[0] && s[s.len() - 1] == pts[199]);
        assert!(pts.iter().all(|p| s.windows(2).any(|w| to_segment(w[0], w[1], *p) <= 0.1)));
        assert_eq!(simplified_ring(&[[0.0, 0.0], [5.0, 0.0], [10.0, 0.0], [10.0, 9.0]], 0.1).len(), 3);
    }
}
