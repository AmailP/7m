//! Road surface: a height field over world X/Z (Y up) with an optional friction scale.
//!
//! The car queries the terrain on the hot path (tyre enveloping rays and underbody contact
//! points, every derivative evaluation), so implementations must be allocation-free and
//! deterministic. Heights must be continuous: "vertical" faces are steep ramps over about
//! a centimetre, so the tyre and underbody penalty forces stay finite.

use crate::tyre::Slide;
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
    /// The default (one level) ignores `y`; `height` must equal `height_near(x, z, +inf)`,
    /// except on a terrain whose wheels feel a surface that is left out of the top seen
    /// from above (the road scenes' railway bed: `m7_scene::SceneTerrain::height_at`).
    fn height_near(&self, x: f64, z: f64, _y: f64) -> f64 {
        self.height(x, z)
    }
    /// `mu_scale` on the level `height_near` picks.
    fn mu_near(&self, x: f64, z: f64, _y: f64) -> f64 {
        self.mu_scale(x, z)
    }
    /// What the ground is on the level `height_near` picks: its friction scale and whether
    /// it gives way under a tyre (see [`Soil`]). The default is rigid ground with
    /// `mu_near`'s friction, so a terrain that does not override it drives exactly as
    /// before. Called once per wheel and evaluation: allocation-free.
    fn ground_near(&self, x: f64, z: f64, y: f64) -> Ground {
        Ground::rigid(self.mu_near(x, z, y))
    }
}

/// A road tyre's peak grip on dry asphalt, the one the figures for unpaved ground are relative to:
/// the middle of Wong's 0.80-0.90 ("Theory of Ground Vehicles", Table 1.2).
pub const ROAD_TYRE_PEAK: f64 = 0.85;

/// The ground under a point: friction scale (relative to the tyre's reference dry
/// asphalt) and, for ground that gives way, its soil.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// Used on rigid ground (the tyre's rubber friction is scaled by it); on loose ground
    /// the soil's own shear strength sets the forces and this is ignored.
    pub mu_scale: f64,
    /// The most of a tyre's own peak on dry asphalt that counts here: ground that shears
    /// under a tyre holds no more for a stickier one (`unpaved`). Infinite elsewhere.
    pub tyre_most: f64,
    /// What a tyre's forces do at large slip, on rigid ground.
    pub slide: Slide,
    pub soil: Option<Soil>,
}

impl Ground {
    pub const fn rigid(mu_scale: f64) -> Ground {
        Ground { mu_scale, tyre_most: f64::INFINITY, slide: Slide::Falls, soil: None }
    }
    /// Gravel, packed or loose, a verge or dry grass: `mu_scale` holds up to a road tyre's grip on dry asphalt,
    /// `ROAD_TYRE_PEAK`. ASSUMED: no source found measures a stickier tyre on
    /// any of them. The forces level off at large slip (`Slide::Levels`).
    pub const fn unpaved(mu_scale: f64) -> Ground {
        Ground { mu_scale, tyre_most: ROAD_TYRE_PEAK, slide: Slide::Levels, soil: None }
    }
    /// Loose gravel: as `unpaved`, `mu_scale` being what a locked wheel holds (`Slide::Ploughs`).
    pub const fn stones(mu_scale: f64) -> Ground {
        Ground { mu_scale, tyre_most: ROAD_TYRE_PEAK, slide: Slide::Ploughs, soil: None }
    }
    pub const fn loose(mu_scale: f64, soil: Soil) -> Ground {
        Ground { mu_scale, tyre_most: f64::INFINITY, slide: Slide::Falls, soil: Some(soil) }
    }
    /// The friction scale for a tyre whose peak on dry asphalt is `peak`.
    pub fn mu_for(&self, peak: f64) -> f64 {
        if peak > self.tyre_most { self.mu_scale * self.tyre_most / peak } else { self.mu_scale }
    }
}

/// Wet or dry ground: picks the tabled soil of the matching moisture (see `SoilKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Moisture {
    #[default]
    Dry,
    Wet,
}

/// Terrain values of a soil that gives way under a wheel: Bekker's pressure-sinkage law
/// p = (k_c / b + k_phi) z^n for a contact of width b at sinkage z, the Mohr-Coulomb
/// shear strength τ_max = c + p tan φ, and Janosi and Hanamoto's shear build-up
/// τ = τ_max (1 − e^(−j / K)) with shear displacement j. SI units: k_c in N/m^(n+1),
/// k_phi in N/m^(n+2), c in Pa, φ in rad, K in m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Soil {
    pub n: f64,
    pub k_c: f64,
    pub k_phi: f64,
    pub c: f64,
    pub phi: f64,
    /// Shear deformation modulus K [m].
    pub k_shear: f64,
    /// Unloading and reloading (Wong, Theory of Ground Vehicles, Eq. 2.54 and Fig. 2.40;
    /// Table 2.5): from the deepest sinkage z_u reached at pressure p_u the soil follows
    /// the straight line p = p_u − k_u (z_u − z), k_u = k_0 + A_u z_u (Eq. 2.55, p. 144;
    /// k_u depends on z_u, p. 143).
    /// k_0 [N/m³], A_u [N/m⁴].
    pub unload_k0: f64,
    pub unload_a: f64,
    /// Sliding friction coefficient of steel on this soil (the car's floor) [-].
    pub steel_mu: f64,
    /// Depth of the soft layer over firm ground [m] (infinite: no firm bottom within
    /// reach of a wheel). A tyre that reaches it bears on the firm bottom.
    pub depth: f64,
    /// Density of the soil a rolling tyre throws aside [kg/m³], 0 where that is left out
    /// (see `soil`, "Speed").
    pub thrown: f64,
}

impl Soil {
    /// The same soil as a layer `depth` [m] deep over firm ground.
    pub fn with_depth(self, depth: f64) -> Soil {
        Soil { depth: depth.max(0.0), ..self }
    }
}

/// The soils the scenes use. The Bekker values n, k_c, k_phi, c, φ are rows of Wong,
/// "Theory of Ground Vehicles", Table 2.3 "Terrain Values" (after the book's references
/// 2.3, 2.4, 2.35, 2.36; kN/m^(n+1), kN/m^(n+2), kPa, degrees, with the moisture
/// content): VERIFIED against the book (a photograph of the table) and against its
/// reproduction in Schepelmann et al., NASA/TM-20250006958 (2025), Table 1. The book's
/// shear tests support using c and φ for a tyre: shear box, annuli and rigid tracks give
/// one strength line for a sand (p. 147, Fig. 2.45).
///
/// The other figures, by soil, with their basis:
/// - K, the shear deformation modulus (Wong p. 145, Eq. 2.56: a third of the shear
///   displacement at 95 % of the strength). Not in Table 2.3. Wong p. 148 (after the
///   book's references 2.4 and 2.37): about 1 cm for firm sandy terrain, 2.5 cm for
///   loose sand, about 0.6 cm for clay at maximum compaction. K is held constant, as in
///   the book's own practice (it notes K may depend on the normal pressure, in a way
///   not yet determined): a limit.
/// - Unloading (k_0, A_u): Wong, Table 2.5 (after the book's references 2.4 and 2.32)
///   tables LETE sand, k_0 = 0, A_u = 503 000 kN/m⁴, and otherwise muskeg (peat) and
///   snow. LETE sand's values are used for every soil: for the dry sand an assumption
///   (the same class of material); for the loams and clays UNVERIFIED (no tabled value
///   for a mineral soil other than sand found; muskeg is an organic, fibrous terrain and
///   snow is not soil, so the one mineral soil tabled is the nearest).
/// - Steel on soil (the floor): slider tests after Fountaine and Payne (1954) as tabled
///   by Abbaspour-Gilandeh et al., Acta Technologica Agriculturae 21 (2018) 44-50, Table
///   2 (sliding friction angle on metal: sand 16-17°, sandy loam 27-31°), and the NAVFAC
///   steel-on-soil friction factors (clean sand 0.30, silty sand 0.25, fine sandy silt
///   0.20). Past a soil's "lubrication limit" (sandy loam 39 % moisture, loam 46 %) the
///   friction falls (same paper); no figure was found for wet clay or mud: estimates,
///   flagged at each soil.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoilKind {
    /// Dry sand (LLL), 0 % moisture: n 1.1, k_c 0.99, k_phi 1528.43, c 1.04 kPa, φ 28°
    /// (Table 2.3, verified). K 2.5 cm: loose sand, Wong p. 148; cross-checked against
    /// Wong p. 146, Fig. 2.44(c), a sand sheared by a rigid track 13.2 × 71.1 cm (the
    /// device nearest a tyre's long contact; shear rings give larger K), read off the
    /// graph: near flat by 75-100 mm, so K about 2-3 cm. Steel 0.29 (sand 16°).
    DrySand,
    /// LETE sand (a moist, compacted test sand measured by Wong): n 0.79, k_c 102, k_phi
    /// 5301, c 1.3 kPa, φ 31.1° (Table 2.3, verified). K 1.2 cm (the Chrono SCM terrain
    /// demo's LETE sand, no paper with LETE sand's measured K found; near Wong's about 1
    /// cm for firm sandy terrain, p. 148: interpolated, flagged). Steel 0.30
    /// (NAVFAC clean sand). Stands in for wet beach sand, which is firmer than dry sand
    /// (assumed stand-in: the table has no wet state of the dry sand).
    WetSand,
    /// Sandy loam (LLL), 15 % moisture: n 0.7, k_c 5.27, k_phi 1515.04, c 1.72 kPa, φ 29°
    /// (Table 2.3, verified). K 1 cm: firm sandy terrain, Wong p. 148 (Iagnemma et al.
    /// 2004 as tabled by Vattiata, Politecnico di Torino thesis 2020, Table 2.1, give 2.5
    /// cm for a sandy loam; the book is followed).
    /// Steel 0.51 (sandy loam 27°).
    SandyLoam,
    /// Rubicon sandy loam (measured by Wong), 43 % moisture: n 0.66, k_c 6.9, k_phi 752,
    /// c 3.7 kPa, φ 29.8° (Table 2.3, verified). K 1.75 cm (interpolated, flagged:
    /// midway in Wong's 1-2.5 cm sandy range, p. 148, as a wet loam is looser than the
    /// firm dry loam and firmer than loose sand). Steel 0.25 (estimate: past the sandy loam's lubrication
    /// limit, the NAVFAC silty-sand factor). The wet state of the loam under grass: the
    /// table's wettest sandy loam with a loam's friction angle (choice).
    WetLoam,
    /// Clayey soil (Thailand), 38 % moisture: n 0.5, k_c 13.19, k_phi 692.15, c 4.14 kPa,
    /// φ 13° (Table 2.3, verified). K 1.0 cm (Iagnemma / Vattiata; above Wong's 0.6 cm
    /// for clay at maximum compaction, p. 148, as a moist clay is not at its densest;
    /// flagged).
    /// Steel 0.25 (estimate: no figure for a wet clay found; between the dry clay loam's
    /// 35° and the 5-10° given for clay in an agricultural guideline seen as a search
    /// snippet only).
    Clay,
    /// Mud: Hanamoto's sandy loam at 32 % moisture: n 0.5, k_c 0.77, k_phi 51.91, c 5.17
    /// kPa, φ 11° (Table 2.3; the owner's photograph, cross-checked against the NASA TM
    /// copy). Soft (about 18 kPa at 10 cm under a car tyre's width) and greasy (φ 11°).
    /// Chosen over the table's other wet, low-friction rows: the Thailand clayey soil at
    /// 55 % (φ 10°, the wet state of the soil used for dry wetland) carries about 270
    /// kPa at 10 cm, so a car tyre hardly sinks in it, which is not how mud behaves; the
    /// WES heavy clay at 40 % (φ 6°, c 20.7 kPa) carries about 80 kPa at any depth, a
    /// sticky clay. K 2.5 cm (argued, flagged: a soft, wet, disturbed soil, far from
    /// Wong's 0.6 cm for compacted clay and taken at the 2.5 cm of loose sand, the
    /// soft end of the book's ranges, p. 148). Steel 0.20 (estimate: past the lubrication limit, the
    /// NAVFAC fine-sandy-silt factor). Stands in for wet wetland ground (assumed: no
    /// tabled soil of a reed bed).
    Mud,
}

impl SoilKind {
    pub const ALL: [SoilKind; 6] = [SoilKind::DrySand, SoilKind::WetSand, SoilKind::SandyLoam, SoilKind::WetLoam, SoilKind::Clay, SoilKind::Mud];

    pub fn name(self) -> &'static str {
        match self {
            SoilKind::DrySand => "dry sand",
            SoilKind::WetSand => "wet sand",
            SoilKind::SandyLoam => "sandy loam",
            SoilKind::WetLoam => "wet sandy loam",
            SoilKind::Clay => "clayey soil",
            SoilKind::Mud => "mud (sandy loam, 32 %)",
        }
    }

    /// The soil's terrain values in SI units.
    pub fn soil(self) -> Soil {
        // (n, k_c kN/m^(n+1), k_phi kN/m^(n+2), c kPa, φ deg, K cm, steel μ)
        let (n, kc, kphi, c, phi, k, steel) = match self {
            SoilKind::DrySand => (1.1, 0.99, 1528.43, 1.04, 28.0, 2.5, 0.29),
            SoilKind::WetSand => (0.79, 102.0, 5301.0, 1.3, 31.1, 1.2, 0.30),
            SoilKind::SandyLoam => (0.7, 5.27, 1515.04, 1.72, 29.0, 1.0, 0.51),
            SoilKind::WetLoam => (0.66, 6.9, 752.0, 3.7, 29.8, 1.75, 0.25),
            SoilKind::Clay => (0.5, 13.19, 692.15, 4.14, 13.0, 1.0, 0.25),
            SoilKind::Mud => (0.5, 0.77, 51.91, 5.17, 11.0, 2.5, 0.20),
        };
        Soil {
            n,
            k_c: kc * 1e3,
            k_phi: kphi * 1e3,
            c: c * 1e3,
            phi: f64::to_radians(phi),
            k_shear: k * 1e-2,
            unload_k0: 0.0,
            unload_a: 503_000e3,
            steel_mu: steel,
            depth: f64::INFINITY,
            // Worked out: quartz, 2648 kg/m³, with the pore space measured in place on a beach of
            // fine sand, 0.42: 2648 x 0.58 = 1536 (Coastal Engineering Manual EM 1110-2-1100,
            // Part III, ch. 1, pp. III-1-27 and 28). Another beach than ours. The
            // same manual's table of loose dry sands has 1430, 1590 and 1610 (p. III-1-30). The law
            // is for dry grains: the soils that hold together are left without it.
            thrown: if self == SoilKind::DrySand { 1540.0 } else { 0.0 },
        }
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

    /// Unpaved ground holds a tyre by its share of asphalt up to a road tyre's peak, and a
    /// stickier one no more than that; every other ground scales whatever the tyre brings.
    #[test]
    fn a_sticky_tyre_gains_nothing_off_the_road() {
        let g = Ground::unpaved(0.72);
        for (peak, holds) in [(0.80, 0.72 * 0.80), (0.85, 0.72 * 0.85), (1.05, 0.72 * 0.85), (1.6, 0.72 * 0.85)] {
            assert!((g.mu_for(peak) * peak - holds).abs() < 1e-12, "{peak}");
        }
        assert_eq!(g.mu_for(0.80), 0.72);
        assert_eq!(Ground::rigid(0.55).mu_for(1.6), 0.55);
    }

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
