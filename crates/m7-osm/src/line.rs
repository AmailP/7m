//! Lines and rings in the plane.

pub type P2 = [f64; 2];

pub fn dist(a: P2, b: P2) -> f64 {
    ((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])).sqrt()
}

pub fn length(pts: &[P2]) -> f64 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// The line in `n` pieces of one length.
pub fn resample(pts: &[P2], n: usize) -> Vec<P2> {
    let step = length(pts) / n as f64;
    let mut out = vec![pts[0]];
    let (mut seg, mut start) = (0, 0.0);
    for k in 1..n {
        let target = k as f64 * step;
        while seg + 2 < pts.len() && start + dist(pts[seg], pts[seg + 1]) < target {
            start += dist(pts[seg], pts[seg + 1]);
            seg += 1;
        }
        let (a, b) = (pts[seg], pts[seg + 1]);
        let t = ((target - start) / dist(a, b).max(1e-12)).clamp(0.0, 1.0);
        out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
    }
    out.push(pts[pts.len() - 1]);
    out
}

/// The mean over a bell of width `sigma` samples; past its ends the row is taken to go on as
/// its mirror image through the end point, so a straight row stays as it is and the ends
/// stay where they are.
pub fn smooth(v: &[f64], sigma: f64) -> Vec<f64> {
    let r = (3.0 * sigma).ceil() as i64;
    let bell: Vec<f64> = (-r..=r).map(|i| 1.0 / (1.0 + (i as f64 / sigma) * (i as f64 / sigma)).powi(4)).collect();
    let sum: f64 = bell.iter().sum();
    let last = v.len() as i64 - 1;
    let at = |i: i64| match i {
        i if i < 0 => 2.0 * v[0] - v[(-i).min(last) as usize],
        i if i > last => 2.0 * v[last as usize] - v[(2 * last - i).max(0) as usize],
        i => v[i as usize],
    };
    (0..=last).map(|i| bell.iter().zip(-r..=r).map(|(b, j)| b * at(i + j)).sum::<f64>() / sum).collect()
}

/// A line smoothed so that a curve keeps its radius: what the bell takes off is worked out by
/// smoothing again and put back.
pub fn smooth_line(pts: &[P2], sigma: f64) -> Vec<P2> {
    let one = |k: usize| {
        let v: Vec<f64> = pts.iter().map(|p| p[k]).collect();
        let g = smooth(&v, sigma);
        let gg = smooth(&g, sigma);
        g.into_iter().zip(gg).map(|(a, b)| 2.0 * a - b).collect::<Vec<f64>>()
    };
    one(0).into_iter().zip(one(1)).map(|(x, z)| [x, z]).collect()
}

/// The unit normals to the right of a line's direction.
pub fn normals(pts: &[P2]) -> Vec<P2> {
    (0..pts.len())
        .map(|i| {
            let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(pts.len() - 1)]);
            let l = dist(a, b).max(1e-12);
            [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]
        })
        .collect()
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

/// Things with a box, found by place.
pub struct Near {
    side: f64,
    at: std::collections::HashMap<(i64, i64), Vec<u32>>,
}

impl Near {
    pub fn new(side: f64) -> Near {
        Near { side, at: Default::default() }
    }
    fn squares(&self, b: [f64; 4]) -> impl Iterator<Item = (i64, i64)> {
        let [i0, i1, k0, k1] = b.map(|v| (v / self.side).floor() as i64);
        (k0..=k1).flat_map(move |k| (i0..=i1).map(move |i| (i, k)))
    }
    pub fn add(&mut self, n: usize, b: [f64; 4]) {
        for s in self.squares(b) {
            self.at.entry(s).or_default().push(n as u32);
        }
    }
    /// Those whose box may meet this one, each once, in order.
    pub fn find(&self, b: [f64; 4]) -> Vec<usize> {
        let mut out: Vec<usize> = self.squares(b).filter_map(|s| self.at.get(&s)).flatten().map(|n| *n as usize).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_straight_line_stays_and_a_curve_keeps_its_radius() {
        let line: Vec<P2> = (0..80).map(|i| [i as f64, 0.5 * i as f64]).collect();
        for (a, b) in line.iter().zip(smooth_line(&line, 6.0)) {
            assert!(dist(*a, b) < 1e-9);
        }
        let round: Vec<P2> = (0..300).map(|i| [60.0 * (i as f64 / 60.0).cos(), 60.0 * (i as f64 / 60.0).sin()]).collect();
        let s = smooth_line(&round, 5.0);
        assert!(s[40..260].iter().all(|p| (dist(*p, [0.0; 2]) - 60.0).abs() < 0.05));
        assert!(dist(s[0], round[0]) < 1e-9 && dist(s[299], round[299]) < 1e-9);
    }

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
