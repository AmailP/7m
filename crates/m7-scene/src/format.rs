//! A scene in memory: what the join makes of a brick's objects, what the terrain is built on and
//! the pictures are drawn from. Plain data; the runtime queries live in `terrain`.

use crate::lattice::{Dense, Lattice};

/// Land cover of the ground away from the roads (drives friction and colour).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Cover {
    /// Below sea level / open water.
    Sea = 0,
    /// Beach: sand and shingle.
    Sand = 1,
    /// Dry grass, bare earth, tracks.
    Grass = 2,
    /// Mediterranean scrub (macchia).
    Scrub = 3,
    /// Dense trees.
    Trees = 4,
    /// Bare rock, steep ground.
    Rock = 5,
    /// Other paved ground (yards, minor roads, the motorway junction).
    Paved = 6,
    /// Railway ballast.
    Ballast = 7,
    /// Orchard (citrus / olive rows on tilled earth).
    Orchard = 8,
    /// Wetland, reeds, inland water margins.
    Wetland = 9,
    /// River and stream beds: gravel and shingle (the torrents are mostly dry).
    Gravel = 10,
    /// Vines in rows. To a wheel an orchard's ground; to the eye earthier, and nothing is strewn over it on a hillside.
    Vineyard = 11,
}

impl Cover {
    pub const ALL: [Cover; 12] = [
        Cover::Sea,
        Cover::Sand,
        Cover::Grass,
        Cover::Scrub,
        Cover::Trees,
        Cover::Rock,
        Cover::Paved,
        Cover::Ballast,
        Cover::Orchard,
        Cover::Wetland,
        Cover::Gravel,
        Cover::Vineyard,
    ];

    /// The class of land nothing maps, from its height, its slope and its place: the baker's
    /// where there is no orthophoto, and the game's beyond a scene's land cover, so the two
    /// meet without an edge.
    pub fn unmapped(h: f64, slope: f64, x: f64, z: f64) -> Cover {
        if slope > 1.1 {
            return Cover::Rock;
        }
        if h < 4.0 {
            return Cover::Sand;
        }
        // Hills: scrub with patches of trees and dry grass.
        let v = ((x * 0.013).sin() * (z * 0.017).cos() + (x * 0.031 + z * 0.023).sin() * 0.5) * 0.7;
        if v > 0.35 {
            Cover::Trees
        } else if v < -0.45 {
            Cover::Grass
        } else {
            Cover::Scrub
        }
    }

    pub fn from_u8(v: u8) -> Cover {
        Cover::ALL.get(v as usize).copied().unwrap_or(Cover::Grass)
    }

    /// Tyre friction relative to dry asphalt.
    pub fn mu(self) -> f64 {
        match self {
            Cover::Sea => 0.3,
            Cover::Sand => 0.35,
            // Dry grass, bare earth and tracks over firm ground: published locked-wheel
            // sliding friction of a car, slide to stop, on dry rye-grass over hard ground
            // 0.36 (long) and 0.38 (short) (Cenek, Jamieson and McLarin 2005, Table 4) and
            // on gravel and dirt roads 0.35, over 0.65 on dry asphaltic concrete (the
            // accident-reconstruction table they reproduce as their Table 1): 0.54-0.58 of
            // dry asphalt. Forkenbrock and others (SAE 1999-01-1287, Fig. 8 by eye): 0.35-0.42 g on
            // grass from 40 km/h, dry for eight of the nine cars. Taken as 0.50, whose locked stops are 0.39-0.42 g. Assumed: the peak scales as the sliding value
            // does (the measurements are slides). Dry white clover slid at 0.21 (0.32 of
            // asphalt): a clover verge is slipperier, not modelled. It was 0.45 without a
            // source.
            Cover::Grass => 0.50,
            Cover::Scrub => 0.45,
            Cover::Trees => 0.45,
            Cover::Rock => 0.7,
            Cover::Paved => 0.9,
            Cover::Ballast => 0.55,
            Cover::Orchard | Cover::Vineyard => 0.5,
            Cover::Wetland => 0.3,
            // Loose gravel and shingle, what a locked wheel holds. Wong, "Theory of Ground
            // Vehicles", Fig. 1.18 by eye: 0.48-0.54 locked over 0.82 on dry asphalt, so
            // 0.59-0.66. Nine cars locked on 5 cm of crushed stone (SAE 1999-01-1287, Fig. 9
            // by eye; very wet for one of them): 0.48-0.57 g. Baker's table (Traffic Accident Investigation Manual, 1975;
            // dry, under 30 mph): 0.40-0.70. A choice: the upper end of Wong's.
            Cover::Gravel => 0.66,
        }
    }
}

/// The terrain heights: a sparse 2 m lattice in the corridor around the roads (see
/// `lattice`), and a coarse dense far field everywhere else (a node of a missing tile takes
/// the far field's value there, outside the lattice the far field is sampled directly; with
/// no far field the lattice is clamped at its borders).
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub fine: Lattice,
    pub far: Dense,
}

impl std::ops::Deref for Grid {
    type Target = Lattice;
    fn deref(&self) -> &Lattice {
        &self.fine
    }
}

impl Grid {
    /// A grid with every tile present (tests, small scenes).
    pub fn dense(x0: f64, z0: f64, cell: f64, nx: usize, nz: usize, h: Vec<f32>) -> Grid {
        Grid { fine: Lattice::from_dense(x0, z0, cell, nx, nz, GRID_TILE, &h), far: Dense::default() }
    }

    /// Height at node (i, k) (the far field where its tile is missing).
    #[inline]
    pub fn node(&self, i: usize, k: usize) -> f64 {
        let v = self.fine.get(i, k);
        if v.is_nan() {
            let p = self.fine.pos(i, k);
            if self.far.is_empty() {
                0.0
            } else {
                self.far.sample(p[0], p[1])
            }
        } else {
            v as f64
        }
    }

    /// Kept for the dense-grid callers: node height.
    #[inline]
    pub fn at(&self, i: usize, k: usize) -> f64 {
        self.node(i, k)
    }

    /// Bilinear interpolation; outside the lattice the far field (or the lattice clamped
    /// at its borders when there is none).
    #[inline]
    pub fn sample(&self, x: f64, z: f64) -> f64 {
        let l = &self.fine;
        let mut fx = (x - l.x0) / l.cell;
        let mut fz = (z - l.z0) / l.cell;
        let (mx, mz) = ((l.nx - 1) as f64, (l.nz - 1) as f64);
        if !(0.0..=mx).contains(&fx) || !(0.0..=mz).contains(&fz) {
            if !self.far.is_empty() {
                return self.far.sample(x, z);
            }
            fx = fx.clamp(0.0, mx);
            fz = fz.clamp(0.0, mz);
        }
        let i = (fx as usize).min(l.nx - 2);
        let k = (fz as usize).min(l.nz - 2);
        let (u, v) = (fx - i as f64, fz - k as f64);
        let (a, b, c, d) = (self.node(i, k), self.node(i + 1, k), self.node(i, k + 1), self.node(i + 1, k + 1));
        let top = a + (b - a) * u;
        let bot = c + (d - c) * u;
        top + (bot - top) * v
    }

}

/// Nodes per tile edge of the terrain lattice (128 x 2 m = 256 m).
pub const GRID_TILE: usize = 128;
/// Cells per tile edge of the cover lattice (64 x 4 m = 256 m).
pub const COVER_TILE: usize = 64;


/// The `Scene::sea_level` of a scene with no sea (below any ground): nothing lies under it and no sea is drawn.
pub const NO_SEA: f64 = -1000.0;

/// A lake or reservoir: a body of standing water with its own level.
#[derive(Clone, Debug, PartialEq)]
pub struct Water {
    pub name: String,
    /// Height of its surface [m].
    pub level: f64,
}

/// Land-cover grid: cell (i, k) covers [x0 + i cell, x0 + (i+1) cell) × [z0 + k cell, ...);
/// sparse tiles like the terrain (class as a number, NaN = missing), and a coarse far
/// field for the rest (nearest cell).
#[derive(Clone, Debug, PartialEq)]
pub struct CoverGrid {
    pub cells: Lattice,
    pub far: Dense,
}

impl std::ops::Deref for CoverGrid {
    type Target = Lattice;
    fn deref(&self) -> &Lattice {
        &self.cells
    }
}

impl CoverGrid {
    /// A cover grid with every tile present.
    pub fn dense(x0: f64, z0: f64, cell: f64, nx: usize, nz: usize, c: Vec<u8>) -> CoverGrid {
        let h: Vec<f32> = c.iter().map(|&v| v as f32).collect();
        CoverGrid { cells: Lattice::from_dense(x0, z0, cell, nx, nz, COVER_TILE, &h), far: Dense::default() }
    }

    /// Class of cell (i, k), None when it is not stored.
    #[inline]
    pub fn class(&self, i: usize, k: usize) -> Option<Cover> {
        let v = self.cells.get(i, k);
        if v.is_nan() {
            None
        } else {
            Some(Cover::from_u8(v as u8))
        }
    }

    pub fn set(&mut self, i: usize, k: usize, c: Cover) {
        self.cells.set(i, k, c as u8 as f32);
    }

    /// The far field's class at (x, z) (Scrub without one).
    pub fn far_at(&self, x: f64, z: f64) -> Cover {
        let f = &self.far;
        if f.is_empty() {
            return Cover::Scrub;
        }
        let i = (((x - f.x0) / f.cell).round().max(0.0) as usize).min(f.nx - 1);
        let k = (((z - f.z0) / f.cell).round().max(0.0) as usize).min(f.nz - 1);
        Cover::from_u8(f.h[k * f.nx + i] as u8)
    }

    #[inline]
    pub fn at(&self, x: f64, z: f64) -> Cover {
        let c = &self.cells;
        let i = ((x - c.x0) / c.cell).floor();
        let k = ((z - c.z0) / c.cell).floor();
        if i < 0.0 || k < 0.0 || i >= c.nx as f64 || k >= c.nz as f64 {
            return if self.far.is_empty() { Cover::Scrub } else { self.far_at(x, z) };
        }
        match self.class(i as usize, k as usize) {
            Some(v) => v,
            None => self.far_at(x, z),
        }
    }
}

/// Sample flags.
pub mod flags {
    /// Centre line drawn solid (no overtaking: curves, junction).
    pub const SOLID_CENTRE: u8 = 1;
    /// No centre line (junction mouth, turning area).
    pub const NO_CENTRE: u8 = 2;
    /// Beyond an end barrier (drawn, not reachable).
    pub const CLOSED: u8 = 4;
    /// No edge line on the left / right (junction mouths, turning areas).
    pub const NO_EDGE_LEFT: u8 = 8;
    pub const NO_EDGE_RIGHT: u8 = 16;
    pub const NO_EDGE: u8 = NO_EDGE_LEFT | NO_EDGE_RIGHT;
    /// Retaining wall at the formation edge on the left / right (the cut face is the wall).
    pub const WALL_LEFT: u8 = 32;
    pub const WALL_RIGHT: u8 = 64;
    /// On the first / last section: the ribbon starts / ends inside another road (a
    /// junction); nothing of it exists beyond that end.
    pub const ATTACHED: u8 = 128;
}

/// One cross-section of a road ribbon. `n` is the unit normal to the right of the
/// direction of increasing `s`; lateral offset `d` is positive to the right.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoadSample {
    /// Distance along the centre line [m].
    pub s: f64,
    /// Centre point (x, z) [m].
    pub p: [f64; 2],
    /// Unit right normal (x, z).
    pub n: [f64; 2],
    /// Centre-line surface height [m] and its gradient dy/ds.
    pub y: f64,
    pub dy: f64,
    /// Asphalt half widths to the left (d < 0) and right (d > 0) [m].
    pub hw: [f64; 2],
    /// Gravel verge beyond the asphalt, each side [m].
    pub verge: f64,
    /// Crown crossfall (fall per metre either side of the centre) and plane cross slope
    /// (rise per metre to the right; superelevation). Surface = y - crown·|d|~ + slope·d.
    pub crown: f64,
    pub slope: f64,
    /// Half width of the hatched median around the centre line [m] (0 = none).
    pub median: f64,
    pub flags: u8,
    /// Kerbed pavement beyond the asphalt edge, left / right: its width [m] (0 = none; the
    /// kerb is `terrain::KERB_UP` high, part of the physics surface).
    pub kerb: [f64; 2],
    /// Surface class of the carriageway: `surf::*`.
    pub surf: u8,
}

/// Carriageway surface classes (`RoadSample::surf`).
pub mod surf {
    pub const ASPHALT: u8 = 0;
    /// Stone setts / paving stones / cobbles (OSM `surface=sett|paving_stones|cobblestone|
    /// unhewn_cobblestone`).
    pub const STONE: u8 = 1;
    /// Gravel / compacted earth (OSM `surface=gravel|fine_gravel|compacted|unpaved|dirt`):
    /// the ground cover's gravel to the car.
    pub const GRAVEL: u8 = 2;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum RoadKind {
    /// The scene's route (road 0): one continuous ribbon, station = distance along it.
    Main = 0,
    /// Other public roads joined to the route.
    Side = 1,
    /// Slip roads and junction links (OSM `*_link`).
    Link = 2,
    /// A street of a drivable area (a village's own network).
    Street = 3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Road {
    pub name: String,
    pub kind: RoadKind,
    /// Whether the map has it as a motorway (its kind is then `RoadKind::Main`).
    pub motorway: bool,
    /// The OpenStreetMap ways this ribbon was built from.
    pub osm: Vec<u64>,
    /// Lanes in total and whether the ribbon is one-way (in the direction of increasing s).
    pub lanes: u8,
    pub oneway: bool,
    /// Whether a one-way street has its direction painted on it (the formats before v12 do not say:
    /// each has).
    pub arrows: bool,
    pub samples: Vec<RoadSample>,
}

/// A polyline of (x, y, z) points (y = base height).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line3 {
    pub pts: Vec<[f64; 3]>,
}

/// The kinds of tree by name, as models and files of ours have them, each with its number ([`Tree::kind`]).
pub const TREE_KINDS: [(&str, u8); 10] = [("round", 0), ("umbrella-pine", 1), ("cypress", 2), ("scrub", 3), ("orchard", 4), ("reeds", 5), ("olive", 6), ("citrus", 7), ("palm", 8), ("broom", 9)];

/// The number of a kind of tree.
pub fn tree_kind(name: &str) -> Option<u8> {
    TREE_KINDS.iter().find(|k| k.0 == name).map(|k| k.1)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    /// Base (x, y, z).
    pub p: [f32; 3],
    pub height: f32,
    /// 0 = round shrub / holm oak, 1 = umbrella pine, 2 = cypress, 3 = low bush,
    /// 4 = orchard tree (citrus / olive), 5 = reeds, 6 = olive (grove), 7 = citrus (grove),
    /// 8 = palm, 9 = flowering broom (a low yellow shrub), and two that are no trees and have no name in a file:
    /// 10 = a bay of a double pergola of vines, 11 = one of a single pergola.
    pub kind: u8,
    /// Of a bay ([`BAYS`]) the way its row runs: a metre along it on the level (x, z), its rise
    /// with it (y), from the ground at its two ends. The bay itself stands on the ground at its
    /// middle, where its post is, as any tree does (`join::set_down`). A single pergola's arm is
    /// on the right of that way.
    pub row: Option<[f32; 3]>,
}

/// A bay of a double and of a single pergola: how long it is, how far its row is from the next, how high its canopy
/// goes [m]. Basis: the growers' protocol of Trentino's wine sector (2009). Double: rows 4.5 to 5 m apart, the arms' heel at
/// 0.85 to 0.90 m, their slope 70 to 100 %, 1.5 m left between two rows' arms: at 5 m each reaches 1.75 m out, and with
/// 0.90 m and 70 % its end is at 2.125 m. Single: rows 2.6 to 3.0 m apart, an arm of 2.20 m; its rise of 25 degrees is the
/// trade's common one (20 to 30), its heel at 0.90 m assumed: it reaches 1.99 m out, its end at 1.83 m. A bay
/// has its post in the middle and reaches halfway to the next: from post to post is its length, an estimate.
pub const BAYS: [[f64; 3]; 2] = [[5.0, 5.0, 2.125], [5.0, 3.0, 1.83]];

/// Bridge, culvert or tunnel on a road.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum StructKind {
    /// Deck over a gap: the deck is a level of its own above the real ground.
    Bridge = 0,
    /// Pipe or box under an embankment (drawn: headwalls).
    Culvert = 1,
    /// Bore under a hill: the road inside is a level of its own below the hill.
    Tunnel = 2,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Structure {
    pub kind: StructKind,
    pub road: u32,
    /// Range along the road [m]: bridge abutment faces, tunnel portals, culvert barrel
    /// (centre ± half the crossing).
    pub s: [f64; 2],
    /// Bridge: deck half widths left / right of the centre line (to the outer face of the
    /// parapets); tunnel: bore half widths at the walls; culvert: barrel half length
    /// across the road.
    pub half: [f64; 2],
    /// Bridge: parapet height; tunnel: clear height of the bore; culvert: pipe diameter.
    pub height: f64,
    /// Bridge pier stations [m] (empty: a single span).
    pub piers: Vec<f64>,
    pub name: String,
}

/// A junction: a baked height and paved-area raster that replaces the procedural road
/// composition inside its rectangle (blended back to it over `blend` m at the border).
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub x0: f64,
    pub z0: f64,
    pub cell: f64,
    pub nx: usize,
    pub nz: usize,
    /// Surface height at the nodes (without roughness and kerbs).
    pub h: Vec<f32>,
    /// Signed distance to the paved area's edge at the nodes [m] (negative = paved;
    /// stored in 5 cm steps, clamped to ±6.35 m).
    pub sdf: Vec<f32>,
    pub blend: f64,
    /// Kerb height at the nodes [m] (0 = none): where a kerbed pavement runs, the surface
    /// beyond the paved edge is raised by this (see `terrain`); stored in centimetres.
    pub kerb: Vec<f32>,
    /// The rectangles [x0, x1, z0, z1], on its nodes' lines, that the patch holds within its
    /// own: only there does it take the roads' place, and it blends into them at their union's
    /// edge. Empty: in all of it. (In memory alone: a joined brick's patches are squares.)
    pub within: Vec<[f64; 4]>,
}

impl Patch {
    #[inline]
    pub fn contains(&self, x: f64, z: f64) -> bool {
        x >= self.x0 && z >= self.z0 && x <= self.x0 + self.cell * (self.nx - 1) as f64 && z <= self.z0 + self.cell * (self.nz - 1) as f64
            && (self.within.is_empty() || self.within.iter().any(|r| x >= r[0] && x <= r[1] && z >= r[2] && z <= r[3]))
    }
    /// The raster cell holding (x, z) (clamped to the rectangle) and the point within it:
    /// (column, row, across, along), the last two 0 to 1.
    #[inline]
    pub fn locate(&self, x: f64, z: f64) -> (usize, usize, f64, f64) {
        let fx = ((x - self.x0) / self.cell).clamp(0.0, (self.nx - 1) as f64);
        let fz = ((z - self.z0) / self.cell).clamp(0.0, (self.nz - 1) as f64);
        let i = (fx as usize).min(self.nx - 2);
        let k = (fz as usize).min(self.nz - 2);
        (i, k, fx - i as f64, fz - k as f64)
    }
    /// Bilinear interpolation of a node field at a located point (`locate`).
    #[inline]
    pub fn sample_at(&self, v: &[f32], (i, k, u, w): (usize, usize, f64, f64)) -> f64 {
        let r0 = k * self.nx + i;
        let r1 = r0 + self.nx;
        let (a, b, c, d) = (v[r0] as f64, v[r0 + 1] as f64, v[r1] as f64, v[r1 + 1] as f64);
        let top = a + (b - a) * u;
        let bot = c + (d - c) * u;
        top + (bot - top) * w
    }
    /// Bilinear interpolation of a node field at (x, z) (clamped to the rectangle).
    #[inline]
    pub fn sample(&self, v: &[f32], x: f64, z: f64) -> f64 {
        self.sample_at(v, self.locate(x, z))
    }
    /// Round heights and distances to what the file stores (the baker applies this so its
    /// checks see what the game loads).
    pub fn quantise(&mut self) {
        for v in &mut self.h {
            *v = (((*v as f64 - H_BASE) * 1000.0).round().max(0.0) / 1000.0 + H_BASE) as f32;
        }
        for d in &mut self.sdf {
            *d = ((*d as f64 / SDF_STEP).round().clamp(-127.0, 127.0) * SDF_STEP) as f32;
        }
        for k in &mut self.kerb {
            *k = ((*k as f64 * 100.0).round().clamp(0.0, 255.0) / 100.0) as f32;
        }
    }

    /// Distance inside the rectangle, or inside one of those it holds, from its nearest border
    /// [m] (negative outside).
    #[inline]
    pub fn inset(&self, x: f64, z: f64) -> f64 {
        if !self.within.is_empty() {
            return self.within.iter().map(|r| (x - r[0]).min(r[1] - x).min(z - r[2]).min(r[3] - z)).fold(f64::NEG_INFINITY, f64::max);
        }
        let x1 = self.x0 + self.cell * (self.nx - 1) as f64;
        let z1 = self.z0 + self.cell * (self.nz - 1) as f64;
        (x - self.x0).min(x1 - x).min(z - self.z0).min(z1 - z)
    }
}

/// Traffic island: raised with a kerb (`kerb` > 0, its height) or painted (`kerb` = 0:
/// hatched, flush with the road). `pts` counter-clockwise seen from above, not closed.
#[derive(Clone, Debug, PartialEq)]
pub struct Island {
    pub pts: Vec<[f64; 2]>,
    pub kerb: f64,
}

/// Road paint not tied to a ribbon's own edge / centre lines (junction lane lines, stop
/// and give-way lines, island outlines), draped on the surface.
#[derive(Clone, Debug, PartialEq)]
pub struct Paint {
    pub pts: Vec<[f64; 2]>,
    pub width: f64,
    /// Dash length and period [m] (0, 0 = solid).
    pub dash: [f64; 2],
    /// `paint::*`.
    pub kind: u8,
}

pub mod paint {
    /// A line of `width` along `pts` (dashed if `dash` is set).
    pub const LINE: u8 = 0;
    /// A stop line: a solid bar of `width` along `pts` (across the lane).
    pub const STOP: u8 = 1;
    /// A give-way line: a row of triangles of base `dash[0]` every `dash[1]` along `pts`,
    /// `width` deep, pointing at the drivers who must give way. They travel along the
    /// right-hand normal of the direction of `pts` (`[-v.z, v.x]` for direction `v`, the
    /// same convention as `RoadSample::n` to the road's direction); a stop line's `pts`
    /// are ordered the same way.
    pub const GIVE_WAY: u8 = 2;
    /// Hatching: with `width > 0` a band of that width along `pts`; with `width == 0` the
    /// closed polygon `pts`; diagonal stripes 0.5 m wide every `dash[1]` m (outlined).
    pub const HATCH: u8 = 3;
    /// Zebra crossing: `pts` run across the road (one edge line to the other), bars
    /// `dash[0]` wide every `dash[1]` m along them from `pts[0]`, each `width` deep (along
    /// the road). The surface query reports the bars as `Surface::Paint`.
    pub const ZEBRA: u8 = 4;
    /// A paved square or car park inside a junction patch: the closed polygon `pts`, drawn
    /// in lighter paving where no street's asphalt runs (not paint: the outline only). Asphalt of
    /// ours (`join::KindArea`) has no such outline: it is drawn as a street's.
    pub const SQUARE: u8 = 5;
    /// A paved footway inside a junction patch, drawn like `SQUARE` in the village
    /// pavements' paler grey.
    pub const PAVEMENT: u8 = 6;
    /// A square or car park paved in stone setts inside a junction patch: the closed
    /// polygon `pts`, drawn like `SQUARE` but in the stone setts' grey; where no street's
    /// asphalt runs (`terrain::SQUARE_EDGE`) the surface query reports it as
    /// `Surface::Stone`.
    pub const SETTS: u8 = 7;
}

/// How a house is drawn beyond its shape and colours. The join sets it from the house's tags.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Marks {
    /// A long wall reads as a row of narrow houses, each with a front of its own.
    pub in_rows: bool,
    /// Drawn none, one or two storeys taller.
    pub raised: bool,
    /// Balconies on the walls that face this way (x, z; of length 1).
    pub balconies: Option<[f64; 2]>,
    /// Walls ochre, tan and buff (not bare stone), roof tiles weathered.
    pub ochre: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Building {
    /// Footprint, counter-clockwise seen from above, not closed.
    pub pts: Vec<[f64; 2]>,
    /// Lowest ground under the footprint (foot of the foundation skirt) and the floor
    /// level (highest ground under the footprint) [m].
    pub foot: f64,
    pub floor: f64,
    /// Wall height above the floor (eaves) [m].
    pub height: f64,
    /// `roof::*` and its rise above the eaves [m]; ridge direction (radians, 0 = +X).
    pub roof: u8,
    pub roof_h: f64,
    pub ridge: f64,
    pub wall_rgb: [u8; 3],
    pub roof_rgb: [u8; 3],
    pub marks: Marks,
}

/// The baker's bare-stone wall colours (castles, ruins, historic buildings and the
/// cathedral): the game draws a tall building in one of them as a
/// monument, without a house's rows of windows (`scenery_view::house`).
pub const STONE_WALLS: [[u8; 3]; 3] = [[172, 160, 140], [160, 148, 128], [184, 170, 150]];

pub mod roof {
    pub const FLAT: u8 = 0;
    pub const GABLE: u8 = 1;
    pub const HIP: u8 = 2;
    /// Ruin: no roof, broken wall tops.
    pub const NONE: u8 = 3;
    /// Open shelter: a roof on posts, no walls.
    pub const SHELTER: u8 = 4;
    /// Coastal watchtower: battered stone base, plain walls with a door and a few small
    /// openings, a projecting parapet on corbels with merlons, flat roof.
    pub const TOWER: u8 = 5;
    /// A rock: an irregular peaked low-poly mass (islets, breakwater boulders); `height`
    /// the shoulder, `roof_h` the peak above it.
    pub const ROCK: u8 = 6;
    /// Plain tall stone tower (a castle keep): closed walls, a few small openings high up,
    /// a flat top behind a thin coping.
    pub const KEEP: u8 = 7;
    /// Squat crenellated stone tower (a bastion): straight walls up to `floor + height`
    /// (the crenels' sills), square merlons `roof_h` higher (none where it is 0: a town's
    /// gate, a bell tower), a flat terrace inside the parapet just below the sills.
    pub const BASTION: u8 = 8;
    /// A sharp three-sided pyramid (a steel landmark sculpture) over a triangular footprint,
    /// apex `height` above the floor over the footprint's centroid. Its drawing is
    /// kept, and nothing draws it now.
    pub const PYRAMID: u8 = 9;
    /// A flat sculpture of two upright slabs (rear white, front black) a few metres
    /// apart along the footprint's (a rectangle's) long axis, `height` tall: the riverbed
    /// sculpture. Not drawn now, like `PYRAMID`.
    pub const SCULPTURE: u8 = 10;
    /// A seafront restaurant: a hipped tile roof (`roof_h`), a row of balconied windows
    /// upstairs and big doors below on the footprint's first edge, a lean-to canopy along it.
    pub const RESTAURANT: u8 = 11;
    /// A tall brick tower on a polygonal (octagonal) footprint: a sandstone base storey,
    /// rows of shuttered windows above, a hipped tile roof `roof_h` high rising from all
    /// sides to a point over the centroid, its eaves overhanging. (A game that does not
    /// know it draws it as a flat-roofed house.)
    pub const OCTAGON: u8 = 12;
}

/// A wall: free-standing, retaining (holding up the ground on one side) or a bridge
/// parapet / culvert headwall. `foot` and `top` per point (world Y).
#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub pts: Vec<[f64; 2]>,
    pub foot: Vec<f64>,
    pub top: Vec<f64>,
    pub thick: f64,
    /// `wall::*`.
    pub kind: u8,
    /// Where the terrain was cut down for this wall or one beside it: the ground it holds.
    pub behind: Option<std::sync::Arc<Behind>>,
}

/// The measured ground behind a wall, over the terrain. The terrain's nodes are 2 m apart, so it cannot
/// stand upright at a wall: it is cut to the level before the wall up to a node behind it, and the earth
/// behind the wall ([`crate::backfill`]) gives back what was cut there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Behind {
    /// By node of the terrain's grid (`terrain::MESH_CELL`): how much higher the ground is [m].
    pub up: std::collections::BTreeMap<(i64, i64), f32>,
}

impl Behind {
    /// How much higher the ground is at a place, between the nodes as the terrain is (`SceneTerrain::natural`) [m].
    pub fn at(&self, x: f64, z: f64) -> f64 {
        let (fx, fz) = (x / crate::terrain::MESH_CELL, z / crate::terrain::MESH_CELL);
        let (i, k) = (fx.floor(), fz.floor());
        let (u, v) = (fx - i, fz - k);
        let up = |a: i64, b: i64| self.up.get(&(i as i64 + a, k as i64 + b)).map_or(0.0, |h| *h as f64);
        let (near, far) = (up(0, 0), up(1, 1));
        if u >= v {
            let side = up(1, 0);
            near + u * (side - near) + v * (far - side)
        } else {
            let side = up(0, 1);
            near + v * (side - near) + u * (far - side)
        }
    }
}

pub mod wall {
    pub const FREE: u8 = 0;
    pub const RETAINING: u8 = 1;
    pub const PARAPET: u8 = 2;
    pub const HEADWALL: u8 = 3;
    /// Tunnel bore side wall (drawn by the tunnel; contact only).
    pub const BORE: u8 = 4;
    /// Dry-stone terrace wall on a hillside away from the streets: drawn only (no contact;
    /// the ones near a street are `RETAINING`).
    pub const TERRACE: u8 = 6;
    /// A timber boardwalk's plank deck across a beach (`thick` wide, its top at `top`), or
    /// one of its rail posts: a free wall in every respect but its timber colour.
    pub const BOARDWALK: u8 = 8;
    /// A metal railing (posts and rails, open between them) along `pts` from `foot` to
    /// `top`, e.g. on a retaining wall's top: a free wall in every respect but its look.
    pub const RAILING: u8 = 9;
    /// A rendered and whitewashed wall (a boundary wall): a free wall in every respect but
    /// its white look. (A game that does not know it draws it as a pale free wall.)
    pub const RENDERED: u8 = 10;

    /// Whether a wall of kind `k` holds up the ground behind it (`RETAINING`).
    pub fn holds_ground(k: u8) -> bool {
        k == RETAINING
    }
}

/// Roadside prop at a point, facing `yaw` (radians, game convention: 0 = +X, positive
/// towards -Z; the side traffic sees).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prop {
    pub kind: u8,
    pub p: [f64; 3],
    pub yaw: f64,
    /// Milestone: km; speed limit: km/h; town sign: index into `Scene::places` (the
    /// name on it; negative: no name); no-exit sign: index into `Scene::roads` (its street;
    /// negative: that street is not in this cut of the scene).
    pub value: f32,
}

pub mod prop {
    pub const MILESTONE: u8 = 0;
    pub const STOP: u8 = 1;
    pub const GIVE_WAY: u8 = 2;
    pub const SPEED_LIMIT: u8 = 3;
    pub const CROSSING: u8 = 4;
    /// Town-name sign at the entry to a built-up area (white, black name; Italian
    /// "inizio centro abitato").
    pub const TOWN_IN: u8 = 5;
    /// End of the built-up area (the name struck through in red).
    pub const TOWN_OUT: u8 = 6;
    /// Brown tourist sign with a place's name (`value`: index into `Scene::places`).
    pub const NAME_SIGN: u8 = 7;
    /// Fishing boat (`value`: 0-3 beached on the sand, 4-7 moored afloat; the colour
    /// varies with it); `yaw`: the bow's heading.
    pub const BOAT: u8 = 8;
    /// Street lamp: a tall pole, its curved arm and lamp head reaching out along `yaw`.
    pub const LAMP: u8 = 9;
    /// Cafe parasol: a pole with a round canopy.
    pub const PARASOL: u8 = 10;
    /// No-exit sign at the mouth of a street whose dead end has no room to turn (Italian
    /// "strada senza uscita"); `yaw`: facing the traffic going in; `value`: the street's
    /// index in `Scene::roads` (negative: not in this cut of the scene).
    pub const NO_EXIT: u8 = 11;
    /// A terrace table with four stools round it (a seaside restaurant's); `yaw`: the
    /// table's square turned by it.
    pub const TABLE: u8 = 12;
}

/// Static scenery not reachable by the car (the motorway's viaducts and tunnel portals).
#[derive(Clone, Debug, PartialEq)]
pub struct Scenery {
    /// `scenery::*`.
    pub kind: u8,
    /// Viaduct: deck top centre line (x, y, z); portal: one point (x, y, z) at the foot
    /// of the portal centre, then a second point one metre along the road into the bore.
    pub pts: Vec<[f64; 3]>,
    /// Half width [m].
    pub half: f64,
    /// Portal clear height; viaduct deck depth [m].
    pub height: f64,
    /// A deck's end faces, if not square to its line: per end (first point, last point)
    /// a unit vector (x, z) along the end face (a skewed bridge's deck cut along the
    /// abutment, a parallelogram in plan).
    pub ends: Option<[[f64; 2]; 2]>,
}

pub mod scenery {
    pub const VIADUCT: u8 = 0;
    pub const PORTAL: u8 = 1;
    /// Railway bridge: steel plate girders on masonry abutments (a short span).
    pub const RAIL_GIRDER: u8 = 2;
    /// Railway bridge: a masonry arch viaduct (stone piers and round arches).
    pub const RAIL_ARCH: u8 = 3;
}

/// A named place along the route (town, village, hamlet; from OSM place nodes), for the
/// game's "next town" readout.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    /// OSM `place` value (town, village, hamlet, suburb, ...).
    pub kind: String,
    /// Station on road 0 of the route point nearest to it [m].
    pub s: f64,
    /// Its position (x, z).
    pub p: [f64; 2],
    /// Where `--at` starts a car for it, if not on road 0 at `s`: (x, z, yaw) with yaw as
    /// the car's (`--at x,z,yaw`: its nose along (cos, -sin)). Stored in an optional section after the
    /// roughness, so files without it still read.
    pub start: Option<[f64; 3]>,
}

/// Road surface roughness (generated at load time from the seed; see `rough`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoughSpec {
    pub seed: u64,
    /// ISO 8608 displacement PSD at n0 = 0.1 cycles/m [m^3] (class B: 64e-6).
    pub gd0: f64,
    /// Repaired patches per kilometre of road.
    pub patches_per_km: f64,
}

impl Default for RoughSpec {
    fn default() -> Self {
        RoughSpec { seed: 0x7E55_113, gd0: 32e-6, patches_per_km: 6.0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub name: String,
    pub title: String,
    /// Data attribution lines (shown in the game's help overlay).
    pub attribution: Vec<String>,
    /// Free-form notes (bake summary, limits).
    pub notes: Vec<String>,
    pub zone: u32,
    pub origin_utm: [f64; 2],
    pub origin_latlon: [f64; 2],
    /// Start position (x, z) and yaw [rad] (0 = facing +X, positive turns towards -Z).
    pub start: [f64; 3],
    /// The sea's level [m]; [`NO_SEA`] in a scene with no sea.
    pub sea_level: f64,
    /// Lakes and reservoirs, each with its own level.
    pub waters: Vec<Water>,
    /// Which water body lies where: per cell 0 = none, else 1 + its index in `waters`
    /// (the cell of a point is the one whose node is nearest; the panorama's geometry;
    /// empty when there are no waters). The ground under a water body is its bed, below
    /// its level.
    pub water: Dense,
    pub grid: Grid,
    pub cover: CoverGrid,
    pub roads: Vec<Road>,
    /// Guard rails: (x, road-side base height, z) along the rail, the road on its right (the posts
    /// stand on its left).
    pub rails: Vec<Line3>,
    /// Concrete barriers closing the road ends.
    pub barriers: Vec<Line3>,
    /// Railway track centre lines (x, rail base height, z).
    pub railway: Vec<Line3>,
    /// Minor roads and tracks, drawn only (x, y, z).
    pub minor: Vec<Line3>,
    pub trees: Vec<Tree>,
    pub structures: Vec<Structure>,
    /// (Shared: a brick's scene, its terrain and the pieces kept for the bricks beside it hold
    /// the same ones.)
    pub patches: Vec<std::sync::Arc<Patch>>,
    pub islands: Vec<Island>,
    pub paint: Vec<Paint>,
    pub buildings: Vec<Building>,
    pub walls: Vec<Wall>,
    pub props: Vec<Prop>,
    pub scenery: Vec<Scenery>,
    /// Sorted by station.
    pub places: Vec<Place>,
    /// Far-field heights around everything (not drivable; empty if none).
    pub panorama: Dense,
    pub rough: RoughSpec,
    /// What a scene of the world knows beside its own things.
    pub world: WorldExt,
}

/// What a scene of the world knows beside its own things: where it lies, what it was cut from.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WorldExt {
    /// The world frame the scene's metres are in.
    pub frame: Option<FrameRec>,
    /// The S2 cell this scene is the tile of (None: a whole area).
    pub tile: Option<TileRec>,
    /// Per road of a tile, the whole road it is a piece of (empty: the roads are
    /// whole).
    pub roads: Vec<RoadPiece>,
    /// The children's checksums, row by row (0: no such child).
    pub kids: Vec<u64>,
    /// The parked vehicles a tile's contact needs (their look is in the chunks).
    pub parked: Vec<ParkedRec>,
    /// The level platforms (`join::decks`).
    pub decks: Vec<crate::decks::Deck>,
}

/// A parked vehicle: its kind (its place among the parked kinds of the run that placed it, which follows the
/// cars' folders: never kept in a file), its footprint's centre
/// and its heading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParkedRec {
    pub kind: u16,
    pub c: [f64; 2],
    pub yaw: f64,
}

impl WorldExt {
    pub fn is_empty(&self) -> bool {
        *self == WorldExt::default()
    }
}

/// A world frame (`geo::Tangent` and its `s2frame::S2Frame` numbers).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameRec {
    pub lat0: f64,
    pub lon0: f64,
    pub ne: f64,
    pub nn: f64,
    pub p0: [f64; 3],
    pub ex: [f64; 3],
    pub ez: [f64; 3],
}

/// The cell a tile covers, and what it was cut from.
#[derive(Clone, Debug, PartialEq)]
pub struct TileRec {
    pub face: u8,
    pub level: u8,
    pub i: u32,
    pub j: u32,
    /// How far beyond the cell its content reaches [m].
    pub margin: f64,
}

/// A road of a tile: the piece of a whole road of the area, with what the runtime needs
/// of the whole one to give the piece the same surface (`terrain::SceneTerrain::new`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoadPiece {
    /// The whole road's index in the area.
    pub id: u32,
    /// 1: the piece's first sample is a cut, not the road's end; 2: its last.
    pub cut: u8,
    /// The index of its first sample in the whole road.
    pub first: u32,
    /// The whole road's first and last station [m].
    pub s0: f64,
    pub s1: f64,
    /// The whole road's widest half formation (asphalt plus verge or kerb) [m].
    pub half: f64,
    /// The whole road's first section's length [m].
    pub ds0: f64,
}

impl RoadPiece {
    /// The road's number as the drive log, the telemetry and the control port give it: the
    /// low 24 bits of `id`, which the log's 32-bit floats hold exactly.
    pub fn number(&self) -> u32 {
        self.id & 0xff_ffff
    }
}

pub mod cut {
    pub const FIRST: u8 = 1;
    pub const LAST: u8 = 2;
}

pub use m7_cells::object::fnv1a;

/// A patch's heights are whole centimetres above this base [m].
pub const H_BASE: f64 = -50.0;
/// Its signed distances are whole steps of this [m].
pub const SDF_STEP: f64 = 0.05;

impl Scene {
    /// Whether the scene has a sea (see [`NO_SEA`]).
    pub fn has_sea(&self) -> bool {
        self.sea_level > NO_SEA + 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Land nothing maps has one mix of classes at every height above the beach: no line
    /// round a hill, and none where a scene's land cover ends (Etna's: grey beyond it).
    #[test]
    fn unmapped_land_does_not_change_with_height() {
        for k in 0..2000 {
            let (x, z) = (k as f64 * 37.0, k as f64 * -53.0);
            let low = Cover::unmapped(10.0, 0.3, x, z);
            assert!([Cover::Scrub, Cover::Trees, Cover::Grass].contains(&low));
            assert!([299.0, 301.0, 899.0, 1499.0, 1501.0, 3000.0].iter().all(|h| Cover::unmapped(*h, 0.3, x, z) == low));
            assert_eq!(Cover::unmapped(500.0, 1.2, x, z), Cover::Rock);
            assert_eq!(Cover::unmapped(1.0, 0.3, x, z), Cover::Sand);
        }
    }

    /// A node field read at a located point (`Patch::locate`, then `sample_at`) is what
    /// reading it at (x, z) in one go was, to the bit: inside, on the border and outside
    /// the rectangle, at negative coordinates.
    #[test]
    fn a_located_reading_is_the_reading() {
        let (nx, nz) = (7usize, 5usize);
        let mut x = 0x10CA7Eu64;
        let mut next = || {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (x >> 11) as f64 / (1u64 << 53) as f64
        };
        let field: Vec<f32> = (0..nx * nz).map(|_| (next() * 40.0 - 20.0) as f32).collect();
        let p = Patch { x0: -13.25, z0: 4.5, cell: 0.5, nx, nz, h: field.clone(), sdf: field.clone(), blend: 1.0, kerb: vec![], within: vec![] };
        // (the reading as it was before the point was located apart)
        let whole = |v: &[f32], x: f64, z: f64| {
            let fx = ((x - p.x0) / p.cell).clamp(0.0, (p.nx - 1) as f64);
            let fz = ((z - p.z0) / p.cell).clamp(0.0, (p.nz - 1) as f64);
            let i = (fx as usize).min(p.nx - 2);
            let k = (fz as usize).min(p.nz - 2);
            let (u, w) = (fx - i as f64, fz - k as f64);
            let r0 = k * p.nx + i;
            let r1 = r0 + p.nx;
            let (a, b, c, d) = (v[r0] as f64, v[r0 + 1] as f64, v[r1] as f64, v[r1 + 1] as f64);
            let top = a + (b - a) * u;
            let bot = c + (d - c) * u;
            top + (bot - top) * w
        };
        for k in 0..20_000 {
            let (mut px, mut pz) = (p.x0 - 1.0 + next() * 5.0, p.z0 - 1.0 + next() * 4.0);
            if k % 5 == 0 {
                // (on the nodes and the border)
                (px, pz) = (p.x0 + (next() * 7.0).floor() * p.cell, p.z0 + (next() * 5.0).floor() * p.cell);
            }
            let at = p.locate(px, pz);
            assert!(at.0 <= nx - 2 && at.1 <= nz - 2 && (0.0..=1.0).contains(&at.2) && (0.0..=1.0).contains(&at.3), "{at:?}");
            assert_eq!(p.sample_at(&p.h, at).to_bits(), whole(&p.h, px, pz).to_bits(), "at ({px}, {pz})");
            assert_eq!(p.sample(&p.h, px, pz).to_bits(), whole(&p.h, px, pz).to_bits(), "at ({px}, {pz})");
        }
    }
}
