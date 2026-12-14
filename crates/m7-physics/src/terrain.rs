//! Road surface: a height field over world X/Z (Y up) with an optional friction scale.
//!
//! The car queries the terrain on the hot path (tyre enveloping rays and underbody contact
//! points, every derivative evaluation), so implementations must be allocation-free and
//! deterministic. Heights must be continuous: "vertical" faces are steep ramps over about
//! a centimetre, so the tyre and underbody penalty forces stay finite.

use std::f64::consts::PI;

/// A height field over world X/Z.
pub trait Terrain: Send + Sync {
    /// Surface height (world Y) at world (x, z) [m].
    fn height(&self, x: f64, z: f64) -> f64;
    /// Surface friction relative to the tyre's reference dry asphalt (1 = nominal).
    fn mu_scale(&self, _x: f64, _z: f64) -> f64 {
        1.0
    }
    /// If the whole rectangle [x0, x1] × [z0, z1] is flat, its height. Used to skip the
    /// enveloping contact on plain ground; returning `None` is always correct, just slower.
    fn flat_region(&self, _x0: f64, _x1: f64, _z0: f64, _z1: f64) -> Option<f64> {
        None
    }
    /// Surface height at (x, z) for a point at height `y`: on a terrain with several levels
    /// (a bridge deck over a valley, a tunnel under a hill) the level that point belongs to.
    /// The default (one level) ignores `y`; `height` must equal `height_near(x, z, +inf)`.
    fn height_near(&self, x: f64, z: f64, _y: f64) -> f64 {
        self.height(x, z)
    }
    /// `mu_scale` on the level `height_near` picks.
    fn mu_near(&self, x: f64, z: f64, _y: f64) -> f64 {
        self.mu_scale(x, z)
    }
}

/// A horizontal plane.
#[derive(Clone, Copy, Debug)]
pub struct Flat {
    pub height: f64,
    pub mu_scale: f64,
}

impl Default for Flat {
    fn default() -> Self {
        Flat { height: 0.0, mu_scale: 1.0 }
    }
}

impl Terrain for Flat {
    fn height(&self, _x: f64, _z: f64) -> f64 {
        self.height
    }
    fn mu_scale(&self, _x: f64, _z: f64) -> f64 {
        self.mu_scale
    }
    fn flat_region(&self, _x0: f64, _x1: f64, _z0: f64, _z1: f64) -> Option<f64> {
        Some(self.height)
    }
}

/// Edge profile of a raised block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    /// Near-vertical face: the full height is reached over `width` [m] (use ~0.010–0.015)
    /// with a smoothstep, i.e. a square kerb with slightly rounded arrises.
    Square { width: f64 },
    /// Straight chamfer / ramp: the full height is reached linearly over `width` [m]
    /// (e.g. 0.05 for a bevelled kerb, 0.3+ for a mountable kerb or ramp).
    Chamfer { width: f64 },
}

impl Edge {
    fn width(&self) -> f64 {
        match *self {
            Edge::Square { width } | Edge::Chamfer { width } => width.max(1e-3),
        }
    }
    /// Profile 0..1 for an inward distance `u` from the outline (u ≤ 0 outside).
    fn profile(&self, u: f64) -> f64 {
        let s = (u / self.width()).clamp(0.0, 1.0);
        match self {
            Edge::Square { .. } => s * s * (3.0 - 2.0 * s),
            Edge::Chamfer { .. } => s,
        }
    }
}

/// Cross-section of a speed bump along its length (the driving direction).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BumpProfile {
    /// Raised cosine over the full length.
    Sine,
    /// Linear ramps of `ramp` [m] each side of a flat top.
    Trapezoid { ramp: f64 },
}

/// One raised feature. All dimensions in metres; `yaw` rotates the feature's local x axis
/// from world +X towards world −Z (right-handed about +Y), in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Feature {
    /// Raised rectangular block (kerb, island, platform): footprint `2 half_x × 2 half_z`
    /// centred at (`x`, `z`), top `height` above the base, edges per `edge` (the edge band
    /// lies inside the footprint).
    Block { x: f64, z: f64, half_x: f64, half_z: f64, yaw: f64, height: f64, edge: Edge },
    /// Speed bump: profile `profile` along local x over `2 half_x`, full height across
    /// `2 half_z` with `side` [m] tapers at the ends.
    Bump { x: f64, z: f64, half_x: f64, half_z: f64, yaw: f64, height: f64, profile: BumpProfile, side: f64 },
    /// Wedge ramp: rises linearly from 0 at local x = −half_x to `height` at +half_x
    /// (then a `Square` 12 mm drop unless something else is there), full height across
    /// `2 half_z`.
    Ramp { x: f64, z: f64, half_x: f64, half_z: f64, yaw: f64, height: f64 },
}

#[derive(Clone, Copy, Debug)]
struct Prepared {
    f: Feature,
    cx: f64,
    cz: f64,
    c: f64,
    s: f64,
    aabb: [f64; 4],
}

impl Prepared {
    fn new(f: Feature) -> Prepared {
        let (x, z, hx, hz, yaw) = match f {
            Feature::Block { x, z, half_x, half_z, yaw, .. }
            | Feature::Bump { x, z, half_x, half_z, yaw, .. }
            | Feature::Ramp { x, z, half_x, half_z, yaw, .. } => (x, z, half_x, half_z, yaw),
        };
        let (s, c) = yaw.sin_cos();
        let ex = hx * c.abs() + hz * s.abs();
        let ez = hx * s.abs() + hz * c.abs();
        Prepared { f, cx: x, cz: z, c, s, aabb: [x - ex, x + ex, z - ez, z + ez] }
    }

    /// Local coordinates (along the feature's x and z axes).
    fn local(&self, x: f64, z: f64) -> (f64, f64) {
        let (dx, dz) = (x - self.cx, z - self.cz);
        // Local x axis = (cos yaw, −sin yaw) in world (x, z); local z = (sin yaw, cos yaw).
        (dx * self.c - dz * self.s, dx * self.s + dz * self.c)
    }

    fn height(&self, x: f64, z: f64) -> f64 {
        if x < self.aabb[0] || x > self.aabb[1] || z < self.aabb[2] || z > self.aabb[3] {
            return 0.0;
        }
        let (lx, lz) = self.local(x, z);
        match self.f {
            Feature::Block { half_x, half_z, height, edge, .. } => {
                // Inward distance from the outline (≤ 0 outside).
                let u = (half_x - lx.abs()).min(half_z - lz.abs());
                if u <= 0.0 {
                    0.0
                } else {
                    height * edge.profile(u)
                }
            }
            Feature::Bump { half_x, half_z, height, profile, side, .. } => {
                if lx.abs() >= half_x || lz.abs() >= half_z {
                    return 0.0;
                }
                let along = match profile {
                    BumpProfile::Sine => 0.5 * (1.0 + (PI * lx / half_x).cos()),
                    BumpProfile::Trapezoid { ramp } => ((half_x - lx.abs()) / ramp.max(1e-3)).clamp(0.0, 1.0),
                };
                let across = ((half_z - lz.abs()) / side.max(1e-3)).clamp(0.0, 1.0);
                height * along * across
            }
            Feature::Ramp { half_x, half_z, height, .. } => {
                if lx.abs() >= half_x || lz.abs() >= half_z {
                    return 0.0;
                }
                let rise = (lx + half_x) / (2.0 * half_x);
                let end = Edge::Square { width: 0.012 }.profile(half_x - lx);
                let side = Edge::Square { width: 0.012 }.profile(half_z - lz.abs());
                height * rise * end * side
            }
        }
    }
}

/// Base plane plus raised features (combined with `max`), with a uniform-grid broad phase.
/// Build once (allocates), then queries are allocation-free.
#[derive(Clone, Debug)]
pub struct Composite {
    base: f64,
    mu: f64,
    feats: Vec<Prepared>,
    origin: [f64; 2],
    cell: f64,
    nx: usize,
    nz: usize,
    start: Vec<u32>,
    items: Vec<u32>,
}

impl Composite {
    /// `base`: height of the ground between features; `features`: raised parts.
    pub fn new(base: f64, features: &[Feature]) -> Composite {
        Composite::with_cell(base, features, 2.0)
    }

    /// As `new` with an explicit broad-phase cell size [m].
    pub fn with_cell(base: f64, features: &[Feature], cell: f64) -> Composite {
        let feats: Vec<Prepared> = features.iter().map(|&f| Prepared::new(f)).collect();
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for p in &feats {
            lo = [lo[0].min(p.aabb[0]), lo[1].min(p.aabb[2])];
            hi = [hi[0].max(p.aabb[1]), hi[1].max(p.aabb[3])];
        }
        if feats.is_empty() {
            lo = [0.0, 0.0];
            hi = [0.0, 0.0];
        }
        let nx = (((hi[0] - lo[0]) / cell).ceil() as usize).max(1);
        let nz = (((hi[1] - lo[1]) / cell).ceil() as usize).max(1);
        let mut lists: Vec<Vec<u32>> = vec![Vec::new(); nx * nz];
        for (i, p) in feats.iter().enumerate() {
            let (i0, i1) = (((p.aabb[0] - lo[0]) / cell) as usize, ((p.aabb[1] - lo[0]) / cell) as usize);
            let (k0, k1) = (((p.aabb[2] - lo[1]) / cell) as usize, ((p.aabb[3] - lo[1]) / cell) as usize);
            for ix in i0..=i1.min(nx - 1) {
                for iz in k0..=k1.min(nz - 1) {
                    lists[ix * nz + iz].push(i as u32);
                }
            }
        }
        let mut start = Vec::with_capacity(nx * nz + 1);
        let mut items = Vec::new();
        for l in &lists {
            start.push(items.len() as u32);
            items.extend_from_slice(l);
        }
        start.push(items.len() as u32);
        Composite { base, mu: 1.0, feats, origin: lo, cell, nx, nz, start, items }
    }

    /// Surface friction scale for the whole terrain (1 = nominal dry asphalt).
    pub fn with_mu_scale(mut self, mu: f64) -> Composite {
        self.mu = mu;
        self
    }

    fn cell_of(&self, x: f64, z: f64) -> Option<usize> {
        let fx = (x - self.origin[0]) / self.cell;
        let fz = (z - self.origin[1]) / self.cell;
        if fx < 0.0 || fz < 0.0 {
            return None;
        }
        let (ix, iz) = (fx as usize, fz as usize);
        if ix >= self.nx || iz >= self.nz {
            return None;
        }
        Some(ix * self.nz + iz)
    }
}

impl Terrain for Composite {
    fn height(&self, x: f64, z: f64) -> f64 {
        let mut h: f64 = 0.0;
        if let Some(c) = self.cell_of(x, z) {
            for &i in &self.items[self.start[c] as usize..self.start[c + 1] as usize] {
                h = h.max(self.feats[i as usize].height(x, z));
            }
        }
        self.base + h
    }

    fn mu_scale(&self, _x: f64, _z: f64) -> f64 {
        self.mu
    }

    fn flat_region(&self, x0: f64, x1: f64, z0: f64, z1: f64) -> Option<f64> {
        let ix0 = ((x0 - self.origin[0]) / self.cell).floor().max(0.0) as usize;
        let iz0 = ((z0 - self.origin[1]) / self.cell).floor().max(0.0) as usize;
        let ix1 = ((x1 - self.origin[0]) / self.cell).floor();
        let iz1 = ((z1 - self.origin[1]) / self.cell).floor();
        if ix1 < 0.0 || iz1 < 0.0 {
            return Some(self.base);
        }
        let (ix1, iz1) = ((ix1 as usize).min(self.nx - 1), (iz1 as usize).min(self.nz - 1));
        for ix in ix0..=ix1 {
            for iz in iz0..=iz1 {
                let c = ix * self.nz + iz;
                for &i in &self.items[self.start[c] as usize..self.start[c + 1] as usize] {
                    let a = self.feats[i as usize].aabb;
                    if a[0] <= x1 && a[1] >= x0 && a[2] <= z1 && a[3] >= z0 {
                        return None;
                    }
                }
            }
        }
        Some(self.base)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_profile_and_broad_phase() {
        let k = Feature::Block { x: 5.0, z: 0.0, half_x: 0.5, half_z: 2.0, yaw: 0.0, height: 0.1, edge: Edge::Square { width: 0.012 } };
        let t = Composite::new(0.0, &[k]);
        assert_eq!(t.height(0.0, 0.0), 0.0);
        assert!((t.height(5.0, 0.0) - 0.1).abs() < 1e-12);
        assert_eq!(t.height(4.49, 0.0), 0.0);
        let mid = t.height(4.506, 0.0);
        assert!(mid > 0.04 && mid < 0.06, "{mid}");
        assert_eq!(t.flat_region(-1.0, 1.0, -1.0, 1.0), Some(0.0));
        assert_eq!(t.flat_region(4.0, 4.6, -1.0, 1.0), None);
        // Rotated block: yaw 90° puts local x along world −Z.
        let r = Composite::new(0.0, &[Feature::Block { x: 5.0, z: 0.0, half_x: 0.5, half_z: 2.0, yaw: PI / 2.0, height: 0.1, edge: Edge::Square { width: 0.012 } }]);
        assert!((r.height(5.0, 0.4) - 0.1).abs() < 1e-9);
        assert_eq!(r.height(5.0, 0.6), 0.0);
        assert!((r.height(6.9, 0.0) - 0.1).abs() < 1e-9);
        assert_eq!(r.height(7.1, 0.0), 0.0);
    }

    #[test]
    fn bump_and_ramp() {
        let t = Composite::new(
            -0.05,
            &[
                Feature::Bump { x: 0.0, z: 0.0, half_x: 0.5, half_z: 2.0, yaw: 0.0, height: 0.06, profile: BumpProfile::Sine, side: 0.1 },
                Feature::Ramp { x: 10.0, z: 0.0, half_x: 1.0, half_z: 1.0, yaw: 0.0, height: 0.2 },
            ],
        );
        assert!((t.height(0.0, 0.0) - 0.01).abs() < 1e-12);
        assert!((t.height(0.25, 0.0) - (-0.05 + 0.03)).abs() < 1e-12);
        assert!((t.height(10.0, 0.0) - (-0.05 + 0.1)).abs() < 1e-12);
        assert_eq!(t.height(20.0, 0.0), -0.05);
    }
}
