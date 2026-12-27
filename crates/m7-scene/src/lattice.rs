//! Sparse tiled lattices: a regular grid of nodes (i, k) at (x0 + i cell, z0 + k cell)
//! stored only in the square tiles that are needed (`tile` x `tile` nodes each), and a
//! dense coarse grid for everything else.
//!
//! A long scene (a 25 km road) needs its 2 m terrain only in a corridor around the roads;
//! storing the whole bounding box would cost hundreds of megabytes. Tiles share the global
//! node numbering, so bilinear interpolation across a tile seam is exactly what a dense
//! grid gives; a node in a missing tile takes the coarse grid's value there, so the
//! surface stays continuous where the fine corridor ends.

use std::sync::Arc;

/// Marks a missing tile in the index.
const ABSENT: u32 = u32::MAX;

/// A sparse tiled lattice of `f32` node values (NaN = no data).
#[derive(Clone, Debug)]
pub struct Lattice {
    pub x0: f64,
    pub z0: f64,
    pub cell: f64,
    /// Nodes across / down the whole lattice.
    pub nx: usize,
    pub nz: usize,
    /// Nodes per tile edge.
    pub tile: usize,
    /// Tiles across / down.
    pub tx: usize,
    pub tz: usize,
    index: Vec<u32>,
    /// (Shared by copies until one is written: a brick's scene, its terrain and its drawing hold the
    /// same ground.)
    data: Arc<Vec<f32>>,
    /// Present tiles in the order they were added (tile x, tile z).
    order: Vec<(u32, u32)>,
}

impl PartialEq for Lattice {
    /// Bitwise on the values (NaN = NaN).
    fn eq(&self, o: &Lattice) -> bool {
        (self.x0, self.z0, self.cell, self.nx, self.nz, self.tile) == (o.x0, o.z0, o.cell, o.nx, o.nz, o.tile)
            && self.tile_count() == o.tile_count()
            && self.tiles().all(|(i, k)| match (self.tile_values(i, k), o.tile_values(i, k)) {
                (Some(a), Some(b)) => a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits()),
                _ => false,
            })
    }
}

impl Lattice {
    pub fn new(x0: f64, z0: f64, cell: f64, nx: usize, nz: usize, tile: usize) -> Lattice {
        let tile = tile.max(2);
        let (tx, tz) = (nx.div_ceil(tile).max(1), nz.div_ceil(tile).max(1));
        Lattice { x0, z0, cell, nx, nz, tile, tx, tz, index: vec![ABSENT; tx * tz], data: Arc::default(), order: Vec::new() }
    }

    /// A lattice with every tile present, filled from a dense row-major array.
    pub fn from_dense(x0: f64, z0: f64, cell: f64, nx: usize, nz: usize, tile: usize, h: &[f32]) -> Lattice {
        let mut l = Lattice::new(x0, z0, cell, nx, nz, tile);
        for tk in 0..l.tz {
            for ti in 0..l.tx {
                l.add_tile(ti, tk);
            }
        }
        for k in 0..nz {
            for i in 0..nx {
                l.set(i, k, h[k * nx + i]);
            }
        }
        l
    }

    #[inline]
    pub fn has_tile(&self, ti: usize, tk: usize) -> bool {
        ti < self.tx && tk < self.tz && self.index[tk * self.tx + ti] != ABSENT
    }

    /// Add tile (ti, tk) (NaN-filled) if it is not there yet.
    pub fn add_tile(&mut self, ti: usize, tk: usize) {
        if ti >= self.tx || tk >= self.tz || self.has_tile(ti, tk) {
            return;
        }
        let n = self.tile * self.tile;
        self.index[tk * self.tx + ti] = (self.data.len() / n) as u32;
        Arc::make_mut(&mut self.data).extend(std::iter::repeat_n(f32::NAN, n));
        self.order.push((ti as u32, tk as u32));
    }

    /// Present tiles, in the order they were added.
    pub fn tiles(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.order.iter().map(|&(a, b)| (a as usize, b as usize))
    }

    pub fn tile_count(&self) -> usize {
        self.order.len()
    }

    /// Node index range (i0..i1, k0..k1) of a tile, clipped to the lattice.
    pub fn tile_nodes(&self, ti: usize, tk: usize) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
        let (i0, k0) = (ti * self.tile, tk * self.tile);
        (i0..(i0 + self.tile).min(self.nx), k0..(k0 + self.tile).min(self.nz))
    }

    /// Tile holding world point (x, z) (may be outside the lattice: None).
    pub fn tile_at(&self, x: f64, z: f64) -> Option<(usize, usize)> {
        let fi = ((x - self.x0) / self.cell).floor();
        let fk = ((z - self.z0) / self.cell).floor();
        if fi < 0.0 || fk < 0.0 || fi >= self.nx as f64 || fk >= self.nz as f64 {
            return None;
        }
        Some((fi as usize / self.tile, fk as usize / self.tile))
    }

    #[inline]
    fn slot(&self, i: usize, k: usize) -> Option<usize> {
        if i >= self.nx || k >= self.nz {
            return None;
        }
        let t = self.index[(k / self.tile) * self.tx + i / self.tile];
        if t == ABSENT {
            return None;
        }
        Some(t as usize * self.tile * self.tile + (k % self.tile) * self.tile + i % self.tile)
    }

    /// Whether node (i, k) is stored.
    #[inline]
    pub fn present(&self, i: usize, k: usize) -> bool {
        self.slot(i, k).is_some()
    }

    /// Node value (NaN when its tile is missing or it is outside the lattice).
    #[inline]
    pub fn get(&self, i: usize, k: usize) -> f32 {
        match self.slot(i, k) {
            Some(s) => self.data[s],
            None => f32::NAN,
        }
    }

    /// Set node (i, k) (ignored when its tile is missing).
    #[inline]
    pub fn set(&mut self, i: usize, k: usize, v: f32) {
        if let Some(s) = self.slot(i, k) {
            Arc::make_mut(&mut self.data)[s] = v;
        }
    }

    pub fn pos(&self, i: usize, k: usize) -> [f64; 2] {
        [self.x0 + i as f64 * self.cell, self.z0 + k as f64 * self.cell]
    }

    pub fn x_max(&self) -> f64 {
        self.x0 + (self.nx - 1) as f64 * self.cell
    }
    pub fn z_max(&self) -> f64 {
        self.z0 + (self.nz - 1) as f64 * self.cell
    }

    /// Apply `f` to every stored node value.
    pub fn map_values(&mut self, f: impl Fn(f32) -> f32) {
        for v in Arc::make_mut(&mut self.data) {
            *v = f(*v);
        }
    }

    /// The raw values of a present tile (row-major, `tile` x `tile`).
    pub fn tile_values(&self, ti: usize, tk: usize) -> Option<&[f32]> {
        let t = *self.index.get(tk * self.tx + ti)?;
        if t == ABSENT {
            return None;
        }
        let n = self.tile * self.tile;
        Some(&self.data[t as usize * n..(t as usize + 1) * n])
    }

    pub fn tile_values_mut(&mut self, ti: usize, tk: usize) -> Option<&mut [f32]> {
        let t = *self.index.get(tk * self.tx + ti)?;
        if t == ABSENT {
            return None;
        }
        let n = self.tile * self.tile;
        Some(&mut Arc::make_mut(&mut self.data)[t as usize * n..(t as usize + 1) * n])
    }

    /// Bytes held.
    pub fn bytes(&self) -> usize {
        self.data.len() * 4 + self.index.len() * 4
    }
}

/// A dense regular grid (the coarse far field), clamped bilinear sampling.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Dense {
    pub x0: f64,
    pub z0: f64,
    pub cell: f64,
    pub nx: usize,
    pub nz: usize,
    pub h: Vec<f32>,
}

impl Dense {
    #[inline]
    pub fn at(&self, i: usize, k: usize) -> f64 {
        self.h[k * self.nx + i] as f64
    }

    pub fn is_empty(&self) -> bool {
        self.nx < 2 || self.nz < 2
    }

    /// Bilinear, clamped at the borders.
    #[inline]
    pub fn sample(&self, x: f64, z: f64) -> f64 {
        let fx = ((x - self.x0) / self.cell).clamp(0.0, (self.nx - 1) as f64);
        let fz = ((z - self.z0) / self.cell).clamp(0.0, (self.nz - 1) as f64);
        let i = (fx as usize).min(self.nx - 2);
        let k = (fz as usize).min(self.nz - 2);
        let (u, v) = (fx - i as f64, fz - k as f64);
        let r0 = k * self.nx + i;
        let r1 = r0 + self.nx;
        let (a, b, c, d) = (self.h[r0] as f64, self.h[r0 + 1] as f64, self.h[r1] as f64, self.h[r1 + 1] as f64);
        let top = a + (b - a) * u;
        let bot = c + (d - c) * u;
        top + (bot - top) * v
    }

    pub fn contains(&self, x: f64, z: f64) -> bool {
        x >= self.x0 && z >= self.z0 && x <= self.x0 + (self.nx - 1) as f64 * self.cell && z <= self.z0 + (self.nz - 1) as f64 * self.cell
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_shares_its_nodes_until_it_is_written() {
        let a = Lattice::from_dense(0.0, 0.0, 1.0, 4, 4, 2, &[1.0; 16]);
        let mut b = a.clone();
        assert!(std::ptr::eq(a.tile_values(0, 0).unwrap(), b.tile_values(0, 0).unwrap()));
        b.set(0, 0, 2.0);
        assert_eq!((a.get(0, 0), b.get(0, 0)), (1.0, 2.0));
    }

    #[test]
    fn sparse_matches_dense_and_tracks_tiles() {
        let (nx, nz) = (37, 23);
        let h: Vec<f32> = (0..nx * nz).map(|j| ((j % nx) * 3 + (j / nx) * 7) as f32).collect();
        let l = Lattice::from_dense(-5.0, 2.0, 2.0, nx, nz, 8, &h);
        assert_eq!((l.tx, l.tz), (5, 3));
        for k in 0..nz {
            for i in 0..nx {
                assert_eq!(l.get(i, k), h[k * nx + i]);
            }
        }
        assert!(l.get(nx, 0).is_nan());
        let mut s = Lattice::new(0.0, 0.0, 1.0, 20, 20, 8);
        s.add_tile(1, 1);
        s.set(9, 9, 4.0);
        s.set(1, 1, 5.0);
        assert_eq!(s.get(9, 9), 4.0);
        assert!(s.get(1, 1).is_nan() && !s.present(1, 1) && s.present(8, 15));
        assert_eq!(s.tile_at(9.5, 12.0), Some((1, 1)));
        assert_eq!(s.tiles().collect::<Vec<_>>(), vec![(1, 1)]);
    }
}
