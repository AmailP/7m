//! A place's ground as one height field (plain data, no Bevy): the Scrub Loop's land and
//! track (`circuit`). A lattice of square blocks `BLOCK` m wide over the place; each block
//! is cut into n × n cells (n 1, 4, 8 or 16: one cell for open land, finer where the track
//! and its features lie), every cell two triangles split along (i, k)-(i + 1, k + 1), as
//! the training area's pieces are. The triangles are both the ground the physics rolls
//! on and the ground drawn, so the drawn ground is the driven ground by construction.
//!
//! Where a finer block meets a coarser one, the finer block's nodes on the shared edge
//! are set on the coarser block's edge line (`Field::new`), so the surface has no step
//! and the drawn mesh no crack.
//!
//! Each cell carries a surface (`Surface`: how it looks, what the tyres feel, and which
//! way round it belongs to, if it is part of one).

use crate::training::Look;
use m7_physics::Ground;

/// A block's side [m] (a choice: the open land's facets, and the broad phase).
pub const BLOCK: f64 = 4.0;
/// The finest cut of a block (cells along a side): every node of every block lies on
/// the lattice of `BLOCK / FINEST`.
pub const FINEST: usize = 16;

/// What a cell of the field is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub look: Look,
    pub ground: Ground,
    /// The way round the cell is part of ("A": the lap's own line; else the other
    /// line's key), or none: land, a verge, a windrow.
    pub line: Option<&'static str>,
}

#[derive(Clone, Debug)]
struct Block {
    /// Cells along a side.
    n: usize,
    /// Node heights, `[a * (n + 1) + c]` for node (a along x, c along z) [m].
    h: Vec<f64>,
    /// Surface index per cell, `[a * n + c]`.
    surf: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Field {
    /// The corner (x0, z0) and the number of blocks along x and z.
    pub origin: [f64; 2],
    pub nx: usize,
    pub nz: usize,
    blocks: Vec<Block>,
    pub surfaces: Vec<Surface>,
}

impl Field {
    /// World coordinate of lattice index `i` (in `BLOCK / FINEST` steps) from `o`: the
    /// same expression for every block, so shared nodes get the very same number.
    #[inline]
    pub fn coord(o: f64, i: usize) -> f64 {
        o + i as f64 * (BLOCK / FINEST as f64)
    }

    /// A field over `nx` × `nz` blocks from `origin`: block (i, k) cut into `cut(i, k)`
    /// cells a side, node heights `height(x, z)`, a cell's surface `surface(x, z)` at its
    /// middle (an index into `surfaces`).
    pub fn new(
        origin: [f64; 2],
        nx: usize,
        nz: usize,
        surfaces: Vec<Surface>,
        cut: impl Fn(usize, usize) -> usize,
        height: impl Fn(f64, f64) -> f64,
        surface: impl Fn(f64, f64) -> u8,
    ) -> Field {
        let mut blocks = Vec::with_capacity(nx * nz);
        for i in 0..nx {
            for k in 0..nz {
                let n = cut(i, k);
                assert!(
                    FINEST % n == 0,
                    "a block of {n} cells does not nest in {FINEST}"
                );
                let step = FINEST / n;
                let mut h = Vec::with_capacity((n + 1) * (n + 1));
                for a in 0..=n {
                    for c in 0..=n {
                        let x = Field::coord(origin[0], i * FINEST + a * step);
                        let z = Field::coord(origin[1], k * FINEST + c * step);
                        let v = height(x, z);
                        h.push(if v.abs() < 1e-12 { 0.0 } else { v });
                    }
                }
                let mut surf = Vec::with_capacity(n * n);
                let half = 0.5 * BLOCK / n as f64;
                for a in 0..n {
                    for c in 0..n {
                        let x = Field::coord(origin[0], i * FINEST + a * step) + half;
                        let z = Field::coord(origin[1], k * FINEST + c * step) + half;
                        surf.push(surface(x, z));
                    }
                }
                blocks.push(Block { n, h, surf });
            }
        }
        let mut f = Field {
            origin,
            nx,
            nz,
            blocks,
            surfaces,
        };
        f.join_edges();
        f
    }

    /// Finer blocks' edge nodes onto their coarser neighbours' edge lines.
    fn join_edges(&mut self) {
        let nz = self.nz;
        // (Along x: block (i, k)'s edge at its far x against (i + 1, k)'s near x; along
        // z likewise. `edge(b, far, along_x)` lists a block's node indices on that edge.)
        let edge = |n: usize, far: bool, x_edge: bool| -> Vec<usize> {
            (0..=n)
                .map(|j| {
                    let (a, c) = if x_edge {
                        (if far { n } else { 0 }, j)
                    } else {
                        (j, if far { n } else { 0 })
                    };
                    a * (n + 1) + c
                })
                .collect()
        };
        let mut pairs = Vec::new();
        for i in 0..self.nx {
            for k in 0..nz {
                if i + 1 < self.nx {
                    pairs.push((i * nz + k, (i + 1) * nz + k, true));
                }
                if k + 1 < nz {
                    pairs.push((i * nz + k, i * nz + k + 1, false));
                }
            }
        }
        for (b0, b1, x_edge) in pairs {
            let (n0, n1) = (self.blocks[b0].n, self.blocks[b1].n);
            if n0 == n1 {
                continue;
            }
            let (e0, e1) = (edge(n0, true, x_edge), edge(n1, false, x_edge));
            // (coarse block, its edge, fine block, its edge)
            let (bc, ec, bf, ef) = if n0 < n1 {
                (b0, e0, b1, e1)
            } else {
                (b1, e1, b0, e0)
            };
            let (nc, nf) = (ec.len() - 1, ef.len() - 1);
            let r = nf / nc;
            for (j, &node) in ef.iter().enumerate() {
                if j % r == 0 {
                    continue;
                }
                let (m, t) = (j / r, (j % r) as f64 / r as f64);
                let (ha, hb) = (self.blocks[bc].h[ec[m]], self.blocks[bc].h[ec[m + 1]]);
                self.blocks[bf].h[node] = ha + t * (hb - ha);
            }
        }
    }

    #[inline]
    fn block_of(&self, x: f64, z: f64) -> (usize, usize) {
        let i = (((x - self.origin[0]) / BLOCK).floor().max(0.0) as usize).min(self.nx - 1);
        let k = (((z - self.origin[1]) / BLOCK).floor().max(0.0) as usize).min(self.nz - 1);
        (i, k)
    }

    /// The block holding (x, z), the cell in it and the place in the cell (0 to 1).
    #[inline]
    fn cell(&self, x: f64, z: f64) -> (&Block, usize, usize, f64, f64) {
        let (i, k) = self.block_of(x, z);
        let b = &self.blocks[i * self.nz + k];
        let n = b.n as f64;
        let u = ((x - self.origin[0] - i as f64 * BLOCK) * (n / BLOCK)).clamp(0.0, n);
        let v = ((z - self.origin[1] - k as f64 * BLOCK) * (n / BLOCK)).clamp(0.0, n);
        let a = (u as usize).min(b.n - 1);
        let c = (v as usize).min(b.n - 1);
        (b, a, c, u - a as f64, v - c as f64)
    }

    /// Height at (x, z): planar over the cell's triangle.
    #[inline]
    pub fn height(&self, x: f64, z: f64) -> f64 {
        let (b, a, c, u, v) = self.cell(x, z);
        let m = b.n + 1;
        let h00 = b.h[a * m + c];
        let h11 = b.h[(a + 1) * m + c + 1];
        if u >= v {
            let h10 = b.h[(a + 1) * m + c];
            h00 + u * (h10 - h00) + v * (h11 - h10)
        } else {
            let h01 = b.h[a * m + c + 1];
            h00 + v * (h01 - h00) + u * (h11 - h01)
        }
    }

    /// The surface at (x, z).
    #[inline]
    pub fn surface(&self, x: f64, z: f64) -> &Surface {
        let (b, a, c, _, _) = self.cell(x, z);
        &self.surfaces[b.surf[a * b.n + c] as usize]
    }

    /// The highest node within the square of half side `r` round (x, z), if any lies in
    /// it (a facet's highest point is a node).
    pub fn highest_node(&self, x: f64, z: f64, r: f64) -> Option<f64> {
        let (i0, k0) = self.block_of(x - r, z - r);
        let (i1, k1) = self.block_of(x + r, z + r);
        let mut top: Option<f64> = None;
        for i in i0..=i1 {
            for k in k0..=k1 {
                let b = &self.blocks[i * self.nz + k];
                let step = FINEST / b.n;
                for a in 0..=b.n {
                    for c in 0..=b.n {
                        let px = Field::coord(self.origin[0], i * FINEST + a * step);
                        let pz = Field::coord(self.origin[1], k * FINEST + c * step);
                        if (px - x).abs() <= r && (pz - z).abs() <= r {
                            let h = b.h[a * (b.n + 1) + c];
                            top = Some(top.map_or(h, |t| t.max(h)));
                        }
                    }
                }
            }
        }
        top
    }

    /// Whether every node of the blocks meeting the rectangle is at 0.
    pub fn flat(&self, x0: f64, x1: f64, z0: f64, z1: f64) -> bool {
        let (i0, k0) = self.block_of(x0, z0);
        let (i1, k1) = self.block_of(x1, z1);
        (i0..=i1)
            .all(|i| (k0..=k1).all(|k| self.blocks[i * self.nz + k].h.iter().all(|&h| h == 0.0)))
    }

    /// Every triangle of the field: its three corners (x, y, z), wound with the normal
    /// up, its surface index and its block's cut.
    pub fn triangles(&self, mut f: impl FnMut([[f64; 3]; 3], u8, usize)) {
        for i in 0..self.nx {
            for k in 0..self.nz {
                let b = &self.blocks[i * self.nz + k];
                let step = FINEST / b.n;
                let m = b.n + 1;
                let p = |a: usize, c: usize| {
                    [
                        Field::coord(self.origin[0], i * FINEST + a * step),
                        b.h[a * m + c],
                        Field::coord(self.origin[1], k * FINEST + c * step),
                    ]
                };
                for a in 0..b.n {
                    for c in 0..b.n {
                        let s = b.surf[a * b.n + c];
                        // (u >= v: (a, c), (a + 1, c), (a + 1, c + 1); normal up with
                        // X east, Z south: wound (a, c), (a + 1, c + 1), (a + 1, c).)
                        f([p(a, c), p(a + 1, c + 1), p(a + 1, c)], s, b.n);
                        f([p(a, c), p(a, c + 1), p(a + 1, c + 1)], s, b.n);
                    }
                }
            }
        }
    }

    /// How many triangles.
    pub fn triangle_count(&self) -> usize {
        self.blocks.iter().map(|b| 2 * b.n * b.n).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bumpy() -> Field {
        let s = Surface {
            look: Look::Scrub,
            ground: Ground::rigid(1.0),
            line: None,
        };
        Field::new(
            [10.3, -7.1],
            6,
            5,
            vec![s],
            |i, k| [1, 4, 8, 16][(i * 3 + k * 5) % 4],
            |x, z| 0.3 * (0.7 * x).sin() + 0.2 * (0.9 * z + 0.3 * x).cos(),
            |_, _| 0,
        )
    }

    /// Blocks of different cuts meet without a step: across every block edge, and
    /// everywhere else, the height changes by no more than the slope allows.
    #[test]
    fn blocks_meet_without_a_step() {
        let f = bumpy();
        let (x1, z1) = (10.3 + 6.0 * BLOCK, -7.1 + 5.0 * BLOCK);
        let d = 1e-4;
        let mut worst = 0.0f64;
        let mut x = 10.3 + 0.013;
        while x < x1 - 0.02 {
            let mut z = -7.1 + 0.017;
            while z < z1 - 0.02 {
                let h = f.height(x, z);
                worst = worst
                    .max((f.height(x + d, z) - h).abs())
                    .max((f.height(x, z + d) - h).abs());
                z += 0.0371;
            }
            x += 0.0413;
        }
        // (The surface's slopes are under 0.5, a finer block's cells beside a coarser
        // one's edge up to about 1.5: 1e-4 m apart, under 2e-4 m of height. A step
        // would be millimetres.)
        assert!(worst < 2e-4, "a step of {worst} m");
    }

    /// The triangles handed out for drawing are the surface `height` gives.
    #[test]
    fn triangles_are_the_surface() {
        let f = bumpy();
        let mut n = 0;
        f.triangles(|t, _, _| {
            n += 1;
            for (a, b, c) in [(0.2, 0.3, 0.5), (0.6, 0.3, 0.1), (1.0, 0.0, 0.0)] {
                let p: [f64; 3] = std::array::from_fn(|j| a * t[0][j] + b * t[1][j] + c * t[2][j]);
                assert!((f.height(p[0], p[2]) - p[1]).abs() < 1e-9, "{p:?}");
            }
            let n = [
                (t[1][1] - t[0][1]) * (t[2][2] - t[0][2])
                    - (t[1][2] - t[0][2]) * (t[2][1] - t[0][1]),
                (t[1][2] - t[0][2]) * (t[2][0] - t[0][0])
                    - (t[1][0] - t[0][0]) * (t[2][2] - t[0][2]),
            ];
            assert!(n[1] > 0.0, "wound down");
        });
        assert_eq!(n, f.triangle_count());
    }
}
