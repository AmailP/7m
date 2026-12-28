//! Level platforms (`m7_open_format::platform`) in a scene: their tops, cut into pieces for the ground
//! set ([`crate::ground`]), which is what is drawn of them and what a wheel stands on.

use crate::ground::CHUNK;
use crate::lattice::Dense;
use crate::shapes::{triangulate, P2};

/// A level platform, or the part of one that a brick has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deck {
    /// Its corners in turn [m].
    pub outline: Vec<P2>,
    /// What else lies on it, its own ground and picture with it: convex outlines [m], inside which it
    /// has no top.
    pub covered: Vec<Vec<P2>>,
    /// Its top over the sea and how far down its underside is from there [m].
    pub top: f64,
    pub thick: f64,
    /// Whether its top is asphalt; else concrete.
    pub asphalt: bool,
}

/// The part of a convex shape on the side of a line where `side` is not below 0.
fn part(of: &[P2], side: impl Fn(P2) -> f64) -> Vec<P2> {
    let mut out = Vec::with_capacity(of.len() + 1);
    for (n, &a) in of.iter().enumerate() {
        let b = of[(n + 1) % of.len()];
        let (da, db) = (side(a), side(b));
        if da >= 0.0 {
            out.push(a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            // (from the same end whichever way the side is walked: two parts share the point's bits)
            let (a, b, da, db) = if a < b { (a, b, da, db) } else { (b, a, db, da) };
            let t = da / (da - db);
            out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
        }
    }
    out
}

fn area(p: &[P2]) -> f64 {
    0.5 * (0..p.len()).map(|n| (p[n], p[(n + 1) % p.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>()
}

/// Parts smaller than this are none [m²].
const LEAST: f64 = 1e-6;

/// A convex shape less another.
fn less(of: Vec<P2>, hole: &[P2]) -> Vec<Vec<P2>> {
    let turn = area(hole).signum();
    let (mut rest, mut out) = (of, Vec::new());
    for (n, a) in hole.iter().enumerate() {
        let b = hole[(n + 1) % hole.len()];
        // (above 0 on the hole's side of this side of it)
        let side = |p: P2| turn * ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]));
        out.push(part(&rest, |p| -side(p)));
        rest = part(&rest, side);
    }
    out.retain(|p| p.len() >= 3 && area(p).abs() > LEAST);
    out
}

impl Deck {
    /// The box round it [x0, x1, z0, z1].
    pub fn bounds(&self) -> [f64; 4] {
        self.outline.iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, p| [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])])
    }

    /// Whether a point lies in its outline.
    pub fn holds(&self, p: P2) -> bool {
        let n = self.outline.len();
        (0..n).map(|k| (self.outline[k], self.outline[(k + 1) % n])).filter(|(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])).count() % 2 == 1
    }

    /// Its plan as convex parts, each within one chunk of the ground set, but for what is `covered`.
    pub fn parts(&self) -> Vec<Vec<P2>> {
        self.cut(&self.covered)
    }

    /// The same with nothing left out: its underside.
    pub fn whole(&self) -> Vec<Vec<P2>> {
        self.cut(&[])
    }

    fn cut(&self, covered: &[Vec<P2>]) -> Vec<Vec<P2>> {
        let mut out = Vec::new();
        for t in triangulate(&self.outline) {
            let t = t.map(|k| self.outline[k]);
            let of = |d: usize| {
                let v = t.map(|p| p[d]);
                let k = |v: f64| (v / CHUNK).floor() as i64;
                k(v[0].min(v[1]).min(v[2]))..=k(v[0].max(v[1]).max(v[2]))
            };
            for k in of(1) {
                for i in of(0) {
                    let (x, z) = (i as f64 * CHUNK, k as f64 * CHUNK);
                    let p = part(&t, |p| p[0] - x);
                    let p = part(&p, |p| x + CHUNK - p[0]);
                    let p = part(&p, |p| p[1] - z);
                    let p = part(&p, |p| z + CHUNK - p[1]);
                    if p.len() >= 3 && area(&p).abs() > LEAST {
                        out.push(p);
                    }
                }
            }
        }
        for hole in covered {
            out = out.into_iter().flat_map(|p| less(p, hole)).collect();
        }
        out
    }

    /// Its height on every node of a grid of step `cell` that lies on it, `margin` nodes more on every
    /// side; NaN beside it.
    pub fn grid(&self, cell: f64, margin: i64) -> Dense {
        let b = self.bounds();
        let (i0, k0) = ((b[0] / cell).floor() as i64 - margin, (b[2] / cell).floor() as i64 - margin);
        let (nx, nz) = (((b[1] / cell).ceil() as i64 + margin - i0 + 1) as usize, ((b[3] / cell).ceil() as i64 + margin - k0 + 1) as usize);
        let at = |m: usize| [(i0 + (m % nx) as i64) as f64 * cell, (k0 + (m / nx) as i64) as f64 * cell];
        let h = (0..nx * nz).map(|m| if self.holds(at(m)) { self.top as f32 } else { f32::NAN }).collect();
        Dense { x0: i0 as f64 * cell, z0: k0 as f64 * cell, cell, nx, nz, h }
    }
}

/// The middle of a part: in it, since it is convex.
pub fn middle(p: &[P2]) -> P2 {
    let n = p.len() as f64;
    p.iter().fold([0.0; 2], |m, q| [m[0] + q[0] / n, m[1] + q[1] / n])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck(outline: Vec<P2>) -> Deck {
        Deck { outline, top: 30.0, thick: 2.0, ..Default::default() }
    }

    fn sum(p: &[Vec<P2>]) -> f64 {
        p.iter().map(|p| area(p).abs()).sum()
    }

    /// An L, one corner turned in, over several chunks: its parts are the whole of it once, each in one
    /// chunk, and its middle in the chunk and in the deck.
    #[test]
    fn a_deck_is_cut_into_parts_of_one_chunk_each() {
        let d = deck(vec![[-400.0, -100.0], [410.0, -100.0], [410.0, 90.0], [10.0, 90.0], [10.0, 300.0], [-400.0, 300.0]]);
        let parts = d.parts();
        assert!((sum(&parts) - area(&d.outline).abs()).abs() < 1e-3);
        for p in &parts {
            let m = middle(p);
            let key = crate::ground::key_of(m[0], m[1]);
            assert!(d.holds(m), "{p:?}");
            assert!(p.iter().all(|q| (0..2).all(|k| (q[k] - [key.0, key.1][k] as f64 * CHUNK - 0.5 * CHUNK).abs() <= 0.5 * CHUNK + 1e-9)), "{p:?}");
        }
        assert!(!d.holds([200.0, 200.0]) && d.holds([-200.0, 200.0]));
    }

    /// Where something else lies on it, however turned, it has no top; its underside is whole.
    #[test]
    fn a_covered_deck_leaves_what_lies_on_it_free() {
        let (s, c) = 0.3f64.sin_cos();
        let turned: Vec<P2> = [[-50.0, -20.0], [50.0, -20.0], [50.0, 20.0], [-50.0, 20.0]].map(|p| [c * p[0] - s * p[1], s * p[0] + c * p[1]]).into();
        for hole in [turned.clone(), turned.into_iter().rev().collect()] {
            let mut d = deck(vec![[-300.0, -100.0], [300.0, -100.0], [300.0, 100.0], [-300.0, 100.0]]);
            d.covered = vec![hole.clone()];
            assert!((sum(&d.parts()) - (600.0 * 200.0 - 4000.0)).abs() < 1e-3);
            assert!((sum(&d.whole()) - 120_000.0).abs() < 1e-3);
            let on = Deck { outline: hole, ..d.clone() };
            assert!(d.parts().iter().all(|p| !on.holds(middle(p))));
            // The whole of it covered: no top at all.
            d.covered = vec![d.outline.clone()];
            assert!(d.parts().is_empty());
        }
    }

    #[test]
    fn a_deck_from_far_is_level_nodes() {
        let g = deck(vec![[8.0, 8.0], [56.0, 8.0], [56.0, 40.0], [8.0, 40.0]]).grid(16.0, 1);
        assert_eq!(g.h.iter().filter(|h| **h == 30.0).count(), 3 * 2);
        assert_eq!(g.h.iter().filter(|h| h.is_nan()).count(), g.h.len() - 6);
    }
}
