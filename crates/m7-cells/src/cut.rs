//! What is long or wide is cut at the edges of the cells: each part is in the one brick it lies
//! in, and two parts that meet have the point of the cut in common.
//!
//! A point is in the one cell that holds it ([`S2Frame::cell`]). A cell's sides are straight lines in
//! the frame, and two cells work out a cut from the same side and the same piece of the line,
//! so both have the same point.

use crate::s2cell::Cell;
use crate::s2frame::S2Frame;

type P2 = [f64; 2];

/// A cell in its frame, to cut by.
pub struct Cutter<'a> {
    frame: &'a S2Frame,
    cell: Cell,
    bbox: [f64; 4],
    /// Each side's ends, the lesser first, and 1 or -1: the cell is where [`beyond`] has that sign.
    sides: [(P2, P2, f64); 4],
}

/// The part of a line in a cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The number in the whole line of the first of its own points here; where there is none, of the
    /// next after the part.
    pub first: usize,
    /// Its points, and where along the whole line each lies: a whole number is that point of the line,
    /// 2.25 is a quarter of the way from the second to the third.
    pub pts: Vec<P2>,
    pub at: Vec<f64>,
    /// Whether its two ends are cuts: points put there, not the line's own.
    pub cut: [bool; 2],
}

/// How far `p` is to one side of the line from `a` to `b`, times its length.
fn beyond(a: P2, b: P2, p: P2) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

fn between(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
}

fn meet(a: P2, b: P2, of: [f64; 4]) -> bool {
    a[0].min(b[0]) <= of[1] && a[0].max(b[0]) >= of[0] && a[1].min(b[1]) <= of[3] && a[1].max(b[1]) >= of[2]
}

impl<'a> Cutter<'a> {
    pub fn new(frame: &'a S2Frame, cell: Cell) -> Cutter<'a> {
        let k = frame.corners(cell);
        let middle = [0, 1].map(|d| k.iter().map(|p| p[d]).sum::<f64>() / 4.0);
        let sides = std::array::from_fn(|n| {
            let (p, q) = (k[n], k[(n + 1) % 4]);
            let (a, b) = if (p[0], p[1]) < (q[0], q[1]) { (p, q) } else { (q, p) };
            (a, b, beyond(a, b, middle).signum())
        });
        Cutter { frame, cell, bbox: frame.bbox(cell), sides }
    }

    pub fn holds(&self, p: P2) -> bool {
        self.frame.cell(p[0], p[1], self.cell.level) == self.cell
    }

    /// Whether some points lie all to one side of the box round the cell.
    fn apart(&self, pts: &[P2]) -> bool {
        let b = pts.iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]);
        !meet([b[0], b[2]], [b[1], b[3]], self.bbox)
    }

    /// The parts of a line in the cell, in its order.
    pub fn line(&self, line: &[P2]) -> Vec<Part> {
        let mut out: Vec<Part> = Vec::new();
        if self.apart(line) {
            return out;
        }
        let mut on = false;
        let mut step = |here: bool, own: Option<usize>, p: P2, at: f64| {
            if here && !on {
                // (the line's own first point is no cut)
                let cut = own != Some(0);
                let put = if cut { (vec![p], vec![at]) } else { Default::default() };
                out.push(Part { first: own.unwrap_or(at.floor() as usize + 1), pts: put.0, at: put.1, cut: [cut, false] });
            }
            if let Some(part) = out.last_mut().filter(|_| here && own.is_some() || !here && on) {
                part.pts.push(p);
                part.at.push(at);
                part.cut[1] = !here;
            }
            on = here;
        };
        for (n, p) in line.iter().enumerate() {
            step(self.holds(*p), Some(n), *p, n as f64);
            let Some(q) = line.get(n + 1) else { break };
            if !meet(*p, *q, self.bbox) {
                step(false, None, *p, n as f64);
                continue;
            }
            let mut cuts = vec![0.0, 1.0];
            for (a, b, _) in &self.sides {
                let (u, v) = (beyond(*a, *b, *p), beyond(*a, *b, *q));
                if (u > 0.0) != (v > 0.0) {
                    cuts.push(u / (u - v));
                }
            }
            cuts.sort_by(f64::total_cmp);
            for w in cuts.windows(2).filter(|w| w[1] > w[0]) {
                step(self.holds(between(*p, *q, 0.5 * (w[0] + w[1]))), None, between(*p, *q, w[0]), n as f64 + w[0]);
            }
        }
        out.retain(|p| p.pts.len() >= 2);
        out
    }

    /// The part of a ring in the cell: its outline follows the cell's sides where it is cut. Empty: none.
    pub fn ring(&self, ring: &[P2]) -> Vec<P2> {
        if self.apart(ring) {
            return Vec::new();
        }
        let mut out = ring.to_vec();
        for (a, b, sign) in &self.sides {
            let into = std::mem::take(&mut out);
            for n in 0..into.len() {
                let (p, q) = (into[n], into[(n + 1) % into.len()]);
                let (u, v) = (beyond(*a, *b, p) * sign, beyond(*a, *b, q) * sign);
                if u >= 0.0 {
                    out.push(p);
                }
                if (u >= 0.0) != (v >= 0.0) {
                    out.push(between(p, q, u / (u - v)));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::{Tangent, FRAME_LEVEL};
    use std::collections::BTreeSet;

    /// A brick, those round it, and the frame.
    fn some() -> (Vec<Cell>, S2Frame) {
        let c = Cell::from_token("13173bc").unwrap();
        let near: BTreeSet<Cell> = c.neighbours().into_iter().flatten().chain([c]).collect();
        (near.into_iter().collect(), S2Frame::of(&Tangent::of_cell(c.parent(FRAME_LEVEL))))
    }

    /// A line that wanders over the bricks' middle, with points on a corner and on a side.
    fn wandering(f: &S2Frame, c: Cell) -> Vec<P2> {
        let k = f.corners(c);
        let turn = |n: i32| [k[0][0] + 1700.0 * (n as f64 * 0.37).sin() + n as f64 * 3.0, k[0][1] + 900.0 * (n as f64 * 0.83).cos()];
        let mut out: Vec<P2> = (0..200).map(turn).collect();
        out.insert(50, k[0]);
        out.insert(120, between(k[0], k[1], 0.25));
        out
    }

    #[test]
    fn a_line_is_in_the_cells_exactly_once_and_its_parts_meet() {
        let (cells, f) = some();
        let line = wandering(&f, Cell::from_token("13173bc").unwrap());
        let mut parts: Vec<Part> = cells.iter().flat_map(|c| Cutter::new(&f, *c).line(&line)).collect();
        assert!(parts.len() > 20);
        parts.sort_by(|a, b| (a.at[0] + a.at[a.at.len() - 1]).total_cmp(&(b.at[0] + b.at[b.at.len() - 1])).then(a.first.cmp(&b.first)));
        for w in parts.windows(2) {
            // The same point bit for bit, a cut in both.
            assert_eq!((w[0].pts.last(), w[0].at.last(), w[0].cut[1]), (w[1].pts.first(), w[1].at.first(), w[1].cut[0]));
        }
        assert_eq!((parts[0].cut[0], parts[parts.len() - 1].cut[1]), (false, false));
        // Its own points, each once and numbered.
        let mut own: Vec<P2> = Vec::new();
        for p in &parts {
            let mine = &p.pts[usize::from(p.cut[0])..p.pts.len() - usize::from(p.cut[1])];
            assert_eq!(p.first, own.len());
            own.extend(mine);
        }
        assert_eq!(own, line);
    }

    #[test]
    fn a_ring_is_in_the_cells_exactly_once() {
        let (cells, f) = some();
        let c = Cell::from_token("13173bc").unwrap();
        let k = f.corners(c)[0];
        let area = |r: &[P2]| 0.5 * (0..r.len()).map(|n| (r[n], r[(n + 1) % r.len()])).map(|(a, b)| (a[0] - k[0]) * (b[1] - k[1]) - (b[0] - k[0]) * (a[1] - k[1])).sum::<f64>();
        // A star round a corner of four cells, and one within a cell.
        let star = |m: P2| (0..24).map(|n| (n as f64 * 15f64.to_radians(), if n % 2 == 0 { 900.0 } else { 200.0 })).map(|(a, r)| [m[0] + r * a.cos(), m[1] + r * a.sin()]).collect::<Vec<P2>>();
        for (m, many) in [(k, 4), ([k[0] + 1500.0, k[1] - 1500.0], 1)] {
            let whole = star(m);
            let parts: Vec<Vec<P2>> = cells.iter().map(|c| Cutter::new(&f, *c).ring(&whole)).filter(|r| area(r).abs() > 1e-6).collect();
            assert_eq!(parts.len(), many);
            assert!((parts.iter().map(|r| area(r)).sum::<f64>() - area(&whole)).abs() < 1e-3);
        }
    }
}
