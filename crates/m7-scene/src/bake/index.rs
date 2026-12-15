//! A uniform-grid index of polyline segments, for "nearest point on these lines" and
//! "anything within r of p" queries that would otherwise scan every point of a 25 km road.

use super::line::P2;
use std::collections::HashMap;

pub struct SegIndex {
    cell: f64,
    /// (line, segment start index) per cell.
    cells: HashMap<(i32, i32), Vec<(u32, u32)>>,
    lines: Vec<Vec<P2>>,
}

fn key(cell: f64, x: f64, z: f64) -> (i32, i32) {
    ((x / cell).floor() as i32, (z / cell).floor() as i32)
}

/// Closest point to p on segment a-b and its parameter.
fn closest(a: P2, b: P2, p: P2) -> (P2, f64) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    ([a[0] + t * d[0], a[1] + t * d[1]], t)
}

/// A hit: line, segment, parameter on it, the point, distance.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    pub line: usize,
    pub seg: usize,
    pub t: f64,
    pub p: P2,
    pub d: f64,
}

impl SegIndex {
    pub fn new(lines: Vec<Vec<P2>>, cell: f64) -> SegIndex {
        let mut cells: HashMap<(i32, i32), Vec<(u32, u32)>> = HashMap::new();
        for (li, l) in lines.iter().enumerate() {
            for (si, w) in l.windows(2).enumerate() {
                let (a, b) = (key(cell, w[0][0].min(w[1][0]), w[0][1].min(w[1][1])), key(cell, w[0][0].max(w[1][0]), w[0][1].max(w[1][1])));
                for i in a.0..=b.0 {
                    for k in a.1..=b.1 {
                        cells.entry((i, k)).or_default().push((li as u32, si as u32));
                    }
                }
            }
            if l.len() == 1 {
                cells.entry(key(cell, l[0][0], l[0][1])).or_default().push((li as u32, u32::MAX));
            }
        }
        SegIndex { cell, cells, lines }
    }

    pub fn line(&self, i: usize) -> &[P2] {
        &self.lines[i]
    }

    /// Nearest point on any line within `r` of p.
    pub fn nearest(&self, p: P2, r: f64) -> Option<Near> {
        let (a, b) = (key(self.cell, p[0] - r, p[1] - r), key(self.cell, p[0] + r, p[1] + r));
        let mut best: Option<Near> = None;
        for i in a.0..=b.0 {
            for k in a.1..=b.1 {
                let Some(v) = self.cells.get(&(i, k)) else { continue };
                for &(li, si) in v {
                    let l = &self.lines[li as usize];
                    let (q, t, seg) = if si == u32::MAX { (l[0], 0.0, 0) } else {
                        let (q, t) = closest(l[si as usize], l[si as usize + 1], p);
                        (q, t, si as usize)
                    };
                    let d = (q[0] - p[0]).hypot(q[1] - p[1]);
                    if d <= r && best.is_none_or(|bb| d < bb.d - 1e-9 || (d <= bb.d + 1e-9 && (li as usize, seg) < (bb.line, bb.seg))) {
                        best = Some(Near { line: li as usize, seg, t, p: q, d });
                    }
                }
            }
        }
        best
    }

    /// Whether any line passes within r of p.
    pub fn within(&self, p: P2, r: f64) -> bool {
        self.nearest(p, r).is_some()
    }
}
