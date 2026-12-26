//! From a world frame's metres to S2 cells with plain arithmetic.
//!
//! In a [`Tangent`] frame the direction of (x, z) is `p0 + x ex + z ez` with
//! `ex = e / Ne` and `ez = -n / Nn` (`Tangent::local_to_xyz`): linear in (x, z). Its face
//! and (u, v) are ratios of its components, (s, t) take a square root each, and the cell
//! is a floor. So the nine numbers `p0`, `ex`, `ez`, made once by the baker with `sin`
//! and `cos` and written in every world object, give every machine and the browser the
//! same cell for the same (x, z): `+ - * /` and `sqrt` are exact to the last bit by IEEE
//! 754, and Rust neither fuses nor reorders them.
//! (docs/superpowers/specs/2026-12-19-world-scene-design.md, 5.3)

use crate::geo::Tangent;
use crate::s2cell::{self, Cell};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct S2Frame {
    pub p0: [f64; 3],
    pub ex: [f64; 3],
    pub ez: [f64; 3],
}

/// The Busa's world frame (45.885 N, 10.842 E) as fixed numbers, recorded on
/// aarch64-apple-darwin: the cross-machine checksum (`table_checksum`) starts from these, not
/// from `Tangent::new`, whose `sin` and `cos` come from the platform's maths library and may
/// differ in the last bit between systems. The game reads the frame stored in the objects,
/// so the cells it names are the same everywhere.
pub fn busa_frame_fixed() -> S2Frame {
    let b = |v: [u64; 3]| v.map(f64::from_bits);
    S2Frame {
        p0: b([0x3fe5_e0aa_a594_953e, 0x3fc0_c28f_2450_994e, 0x3fe6_f965_deee_f59e]),
        ex: b([0xbe5f_9c95_ad62_b50f, 0x3e84_a1d0_5207_54c9, 0x0000_0000_0000_0000]),
        ez: b([0x3e7d_b8dc_694c_5c3b, 0x3e56_c4ff_33b8_7542, 0xbe7d_5771_ea2a_31e7]),
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

impl S2Frame {
    /// The frame's numbers (baker; uses the frame's `sin` and `cos` results).
    pub fn of(t: &Tangent) -> S2Frame {
        S2Frame { p0: t.p0, ex: t.e.map(|v| v / t.ne), ez: t.n.map(|v| -v / t.nn) }
    }

    /// The direction (not unit length) of (x, z).
    #[inline]
    pub fn xyz(&self, x: f64, z: f64) -> [f64; 3] {
        std::array::from_fn(|k| self.p0[k] + x * self.ex[k] + z * self.ez[k])
    }

    /// (face, s, t) of (x, z).
    #[inline]
    pub fn st(&self, x: f64, z: f64) -> (u8, f64, f64) {
        s2cell::face_st(self.xyz(x, z))
    }

    /// The cell of `level` holding (x, z): the partition. Every point is in exactly one.
    #[inline]
    pub fn cell(&self, x: f64, z: f64, level: u8) -> Cell {
        Cell::of_xyz(self.xyz(x, z), level)
    }

    /// (x, z) of a direction (any length, on the frame's side of the earth).
    pub fn local_of(&self, d: [f64; 3]) -> [f64; 2] {
        // (p0 + x ex + z ez lies on the line of d: scale d onto the plane, then read x and
        // z off it; ex and ez are orthogonal)
        let w = cross(self.ex, self.ez);
        let lam = dot(self.p0, w) / dot(d, w);
        let v = [lam * d[0] - self.p0[0], lam * d[1] - self.p0[1], lam * d[2] - self.p0[2]];
        [dot(v, self.ex) / dot(self.ex, self.ex), dot(v, self.ez) / dot(self.ez, self.ez)]
    }

    /// A cell's corners in the frame, in the order (s0, t0), (s1, t0), (s1, t1), (s0, t1).
    /// Its edges are great circles: straight lines in the frame (a plane through the
    /// earth's centre meets the tangent plane in a line).
    pub fn corners(&self, c: Cell) -> [[f64; 2]; 4] {
        c.corners_xyz().map(|p| self.local_of(p))
    }

    /// The cell's bounding box in the frame [x0, x1, z0, z1].
    pub fn bbox(&self, c: Cell) -> [f64; 4] {
        let k = self.corners(c);
        let (xs, zs) = (k.map(|p| p[0]), k.map(|p| p[1]));
        [xs.iter().copied().fold(f64::INFINITY, f64::min), xs.iter().copied().fold(f64::NEG_INFINITY, f64::max), zs.iter().copied().fold(f64::INFINITY, f64::min), zs.iter().copied().fold(f64::NEG_INFINITY, f64::max)]
    }

    /// The cells of `level` meeting the box [x0, x1, z0, z1], found by walking a grid of
    /// points `step` m apart over the box and its edges (`step` under the cells' smallest
    /// side, so none is missed), sorted.
    pub fn cells_in(&self, bbox: [f64; 4], level: u8, step: f64) -> Vec<Cell> {
        let mut out = std::collections::BTreeSet::new();
        let nx = ((bbox[1] - bbox[0]) / step).ceil().max(1.0) as usize;
        let nz = ((bbox[3] - bbox[2]) / step).ceil().max(1.0) as usize;
        for k in 0..=nz {
            for i in 0..=nx {
                let x = bbox[0] + (bbox[1] - bbox[0]) * i as f64 / nx as f64;
                let z = bbox[2] + (bbox[3] - bbox[2]) * k as f64 / nz as f64;
                out.insert(self.cell(x, z, level));
            }
        }
        out.into_iter().collect()
    }

    /// The cells of `level` whose box in the frame meets this one [x0, x1, z0, z1]. `step` is a
    /// third of a cell's side or less: the box is walked grown by two of them, so a cell that
    /// only pokes a corner into it is found by its body.
    pub fn cells_meeting(&self, b: [f64; 4], level: u8, step: f64) -> Vec<Cell> {
        let mut out = self.cells_in([b[0] - 2.0 * step, b[1] + 2.0 * step, b[2] - 2.0 * step, b[3] + 2.0 * step], level, step);
        out.retain(|&c| {
            let o = self.bbox(c);
            o[0] <= b[1] && o[1] >= b[0] && o[2] <= b[3] && o[3] >= b[2]
        });
        out
    }
}

/// FNV-1a 64 over the leaf cells' numbers and (s, t) bits of 10,000 points of a 20 km
/// square round the frame's point (the cross-machine check, `examples/s2_table.rs`).
pub fn table_checksum(f: &S2Frame) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |v: u64| {
        for b in v.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
    };
    for k in 0..100 {
        for i in 0..100 {
            let (x, z) = (-10_000.0 + 202.020_202 * i as f64 + 0.137 * k as f64, -10_000.0 + 202.020_202 * k as f64 - 0.071 * i as f64);
            let (face, s, t) = f.st(x, z);
            eat(face as u64);
            eat(s.to_bits());
            eat(t.to_bits());
            eat(f.cell(x, z, 30).id());
        }
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    fn busa() -> (Tangent, S2Frame) {
        let t = Tangent::new(45.885, 10.842);
        (t, S2Frame::of(&t))
    }

    #[test]
    fn frame_cells_are_s2_cells() {
        // The frame's partition names the cells S2 gives the same place (away from a
        // cell's edge by more than the frame's rounding).
        let (t, f) = busa();
        for (x, z) in [(0.0, 0.0), (1234.5, -987.0), (-4000.0, 3000.0), (8000.0, 8000.0)] {
            let [lat, lon] = t.local_to_latlon(x, z);
            for level in [5, 9, 11, 13, 15, 22] {
                assert_eq!(f.cell(x, z, level), Cell::of_latlon(lat, lon, level), "({x}, {z}) level {level}");
            }
        }
        // The Busa's figures: the start's tile.
        let c = f.cell(0.0, 0.0, 13);
        assert_eq!((c.face, c.i, c.j), (2, 147, 3097));
    }

    #[test]
    fn corners_and_partition_agree() {
        let (_, f) = busa();
        let c = f.cell(0.0, 0.0, 13);
        let k = f.corners(c);
        // Side lengths of the Busa's tile (computed: 1,067 and 918 m).
        let len = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let sides = [len(k[0], k[1]), len(k[1], k[2]), len(k[2], k[3]), len(k[3], k[0])];
        assert!(sides.iter().all(|&s| (900.0..1080.0).contains(&s)), "{sides:?}");
        // Points just inside each corner are in the cell, just outside in a neighbour.
        let mid = [(k[0][0] + k[2][0]) / 2.0, (k[0][1] + k[2][1]) / 2.0];
        for p in k {
            let towards = |a: f64| [p[0] + (mid[0] - p[0]) * a, p[1] + (mid[1] - p[1]) * a];
            let inside = towards(1e-6);
            let outside = towards(-1e-6);
            assert_eq!(f.cell(inside[0], inside[1], 13), c);
            assert_ne!(f.cell(outside[0], outside[1], 13), c);
        }
        // Corners come back as themselves through the direction.
        for (p, d) in k.iter().zip(c.corners_xyz()) {
            let q = f.xyz(p[0], p[1]);
            let n = |v: [f64; 3]| { let l = dot(v, v).sqrt(); v.map(|x| x / l) };
            let (a, b) = (n(q), n(d));
            assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-14));
        }
    }

    #[test]
    fn the_busa_window() {
        // The lidar window (UTM 32N, E 640,000..649,000, N 5,080,000..5,089,000): 104
        // tiles, 1,413 chunks, 12 mids, one far, one directory (the design's figures).
        let (t, f) = busa();
        let mut tiles = std::collections::BTreeSet::new();
        let mut chunks = std::collections::BTreeSet::new();
        let n = 900;
        for a in 0..=n {
            for b in 0..=n {
                let [lat, lon] = crate::geo::utm_to_latlon(640_000.0 + 9000.0 * a as f64 / n as f64, 5_080_000.0 + 9000.0 * b as f64 / n as f64, 32);
                let [x, z] = t.latlon_to_local(lat, lon);
                tiles.insert(f.cell(x, z, 13));
                chunks.insert(f.cell(x, z, 15));
            }
        }
        let mids: std::collections::BTreeSet<Cell> = tiles.iter().map(|c| c.parent(11)).collect();
        let fars: std::collections::BTreeSet<Cell> = tiles.iter().map(|c| c.parent(9)).collect();
        assert_eq!((tiles.len(), chunks.len(), mids.len(), fars.len()), (104, 1413, 12, 1));
    }

    #[test]
    fn same_numbers_everywhere() {
        // A checksum of 10,000 cells from plain arithmetic, the same on every machine
        // (the wasm32 build prints it with `cargo run --example s2_table`), from the
        // frame's fixed numbers (`busa_frame_fixed`), which are the ones `Tangent::new` gives
        // on the machine the checksum was recorded on.
        let f = busa_frame_fixed();
        assert_eq!(table_checksum(&f), TABLE_CHECKSUM);
    }

    /// The checksum (`same_numbers_everywhere`); recorded on aarch64-apple-darwin.
    pub const TABLE_CHECKSUM: u64 = 0x3292_bd02_9b69_04a9;

    pub fn table_checksum(f: &S2Frame) -> u64 {
        super::table_checksum(f)
    }
}
