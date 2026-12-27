//! What lies in a joined brick: its cell and [`MARGIN`] metres round it.

use m7_open_format::frame_of;
use m7_cells::s2cell::Cell;

/// How far past its cell a joined brick goes [m], in the brick's frame; that ground is its
/// neighbours'. Chosen: what is read round a point (a road's mean of 10 m each way taken twice, its
/// eight metres of blend, a wall's two sides) with room to spare.
pub const MARGIN: f64 = 64.0;

/// A brick's cell in its frame, for telling what lies within [`MARGIN`] of it. A cell's sides
/// are straight lines there and its shape is convex.
pub struct Near {
    /// Each side: its two ends, and the way out across it (of length 1).
    sides: [[[f64; 2]; 3]; 4],
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn less(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

/// From `p` to the line's piece from `a` to `b`.
fn to_piece(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (d, v) = (less(b, a), less(p, a));
    let t = (dot(v, d) / dot(d, d).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
    let r = less(v, [t * d[0], t * d[1]]);
    dot(r, r).sqrt()
}

impl Near {
    pub fn of(c: Cell) -> Near {
        Near::round(frame_of(c).corners(c))
    }

    fn round(q: [[f64; 2]; 4]) -> Near {
        let middle = [0, 1].map(|d| q.iter().map(|p| p[d]).sum::<f64>() / 4.0);
        let sides = std::array::from_fn(|n| {
            let (a, b) = (q[n], q[(n + 1) % 4]);
            let d = less(b, a);
            let long = dot(d, d).sqrt();
            let out = [d[1] / long, -d[0] / long];
            [a, b, if dot(less(middle, a), out) > 0.0 { [-out[0], -out[1]] } else { out }]
        });
        Near { sides }
    }

    /// How far a point of the frame lies from the cell [m]: 0 in it.
    pub fn distance(&self, p: [f64; 2]) -> f64 {
        // (the nearest point of a convex shape lies on a side that the point is outside of)
        let outside = self.sides.iter().filter(|s| dot(less(p, s[0]), s[2]) > 0.0);
        outside.map(|s| to_piece(p, s[0], s[1])).reduce(f64::min).unwrap_or(0.0)
    }

    /// How far a point lies from the cell's outline, in it or out of it [m].
    pub fn from_line(&self, p: [f64; 2]) -> f64 {
        self.sides.iter().map(|s| to_piece(p, s[0], s[1])).fold(f64::MAX, f64::min)
    }

    /// Whether a point lies within [`MARGIN`] of the cell.
    pub fn holds(&self, p: [f64; 2]) -> bool {
        // (most points are told by the sides' own lines)
        self.sides.iter().all(|s| dot(less(p, s[0]), s[2]) <= MARGIN) && self.distance(p) <= MARGIN
    }

    /// Of the row at `z`, the part that lies in the cell and more than [`MARGIN`] from its sides: from
    /// and to which x. None: the whole row lies nearer.
    pub fn deep(&self, z: f64) -> Option<[f64; 2]> {
        let mut x = [f64::MIN, f64::MAX];
        for [a, _, out] in &self.sides {
            // (out of side `a`: (x - a.x) out.x + (z - a.z) out.z < -MARGIN)
            let left = -MARGIN - (z - a[1]) * out[1];
            match out[0] {
                n if n.abs() < 1e-9 => {
                    if left <= 0.0 {
                        return None;
                    }
                }
                n if n > 0.0 => x[1] = x[1].min(a[0] + left / n),
                n => x[0] = x[0].max(a[0] + left / n),
            }
        }
        (x[0] < x[1]).then_some(x)
    }

    /// A point on one of the cell's sides (as near as whole centimetres are) moved 3 cm out over it;
    /// any other as it is.
    pub fn over(&self, p: [f64; 2]) -> [f64; 2] {
        self.sides.iter().fold(p, |q, s| if dot(less(p, s[0]), s[2]).abs() < 0.01 { [q[0] + 0.03 * s[2][0], q[1] + 0.03 * s[2][1]] } else { q })
    }

    /// Whether a line comes within [`MARGIN`] of the cell, between its points too.
    pub fn meets(&self, line: &[[f64; 2]]) -> bool {
        let side = |p, a, b| {
            let (u, v) = (less(b, a), less(p, a));
            u[0] * v[1] - u[1] * v[0] > 0.0
        };
        // (past its ends, a piece is nearest to the cell at a corner, or it crosses a side)
        let piece = |a: [f64; 2], b: [f64; 2]| self.sides.iter().any(|s| to_piece(s[0], a, b) <= MARGIN || (side(s[0], a, b) != side(s[1], a, b) && side(a, s[0], s[1]) != side(b, s[0], s[1])));
        line.iter().any(|p| self.holds(*p)) || line.windows(2).any(|w| piece(w[0], w[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_is_near_what_lies_within_the_margin() {
        let c = Cell::from_token("13173bc").unwrap();
        let (n, f) = (Near::of(c), frame_of(c));
        let b = f.bbox(c);
        // Against the distance to the cell's own outline, walked every metre.
        let q = f.corners(c);
        let outline: Vec<[f64; 2]> = (0..4).flat_map(|s| (0..8000).map(move |m| [0, 1].map(|d| q[s][d] + (q[(s + 1) % 4][d] - q[s][d]) * m as f64 / 8000.0))).collect();
        let (mut held, mut not) = (0, 0);
        for a in 0..=40 {
            for e in 0..=40 {
                let p = [b[0] - 150.0 + (b[1] - b[0] + 300.0) * a as f64 / 40.0, b[2] - 150.0 + (b[3] - b[2] + 300.0) * e as f64 / 40.0];
                let far = outline.iter().map(|o| (o[0] - p[0]).hypot(o[1] - p[1])).fold(f64::MAX, f64::min);
                let far = if f.cell(p[0], p[1], c.level) == c { 0.0 } else { far };
                assert!((n.distance(p) - far).abs() < 0.5, "{p:?}: {} not {far}", n.distance(p));
                assert_eq!(n.holds(p), n.distance(p) <= MARGIN);
                let deep = n.deep(p[1]).is_some_and(|x| x[0] < p[0] && p[0] < x[1]);
                let from = outline.iter().map(|o| (o[0] - p[0]).hypot(o[1] - p[1])).fold(f64::MAX, f64::min);
                assert!(deep == (far == 0.0 && from > MARGIN) || (from - MARGIN).abs() < 0.5, "{p:?}");
                assert_eq!(n.over(p), p);
                *if n.holds(p) { &mut held } else { &mut not } += 1;
            }
        }
        assert!(held > 100 && not > 100);
        // A place on a side goes over it.
        for o in outline.iter().step_by(997) {
            let q = n.over(o.map(|v| (v * 100.0).round() / 100.0));
            assert!((0.02..0.05).contains(&n.distance(q)), "{o:?} {q:?}");
        }
    }

    #[test]
    fn a_line_is_met_between_its_points_too() {
        // (corners either way round)
        for q in [[[0.0, 0.0], [1000.0, 0.0], [1000.0, 1000.0], [0.0, 1000.0]], [[0.0, 1000.0], [1000.0, 1000.0], [1000.0, 0.0], [0.0, 0.0]]] {
            let n = Near::round(q);
            assert!(n.meets(&[[-500.0, 500.0], [1500.0, 520.0]]), "across it");
            assert!(n.meets(&[[-500.0, -60.0], [1500.0, -60.0]]), "along a side");
            assert!(!n.meets(&[[-500.0, -65.0], [1500.0, -65.0]]));
            // Round a corner: 60 and 70 m from it at the nearest.
            let by = |d: f64| [[-1000.0 - d * 2f64.sqrt(), 1000.0], [1000.0, -1000.0 - d * 2f64.sqrt()]];
            assert!(n.meets(&by(60.0)) && !n.meets(&by(70.0)));
            assert!(n.meets(&[[30.0, 30.0], [40.0, 30.0]]) && !n.meets(&[[1100.0, 0.0], [1200.0, 500.0]]) && !n.meets(&[]));
        }
    }
}
