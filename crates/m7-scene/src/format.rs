//! The baked scene: everything the game needs, in one versioned little-endian binary file
//! (`*.m7scene`). Plain data; the runtime queries live in `terrain`.
//!
//! Layout: magic `M7SCENE\0`, `u32` format version, then the sections in a fixed order
//! (see `Scene::write`), then an FNV-1a 64 checksum of everything before it. Version 10 is
//! version 9 followed by tagged extensions (the world scene's records, [`WorldExt`]); a
//! scene without any is written as version 9, byte for byte as before. Strings are
//! `u32` length + UTF-8. Writing is deterministic: the same `Scene` gives the same bytes.

use crate::lattice::{Dense, Lattice};

pub const MAGIC: &[u8; 8] = b"M7SCENE\0";
pub const VERSION: u32 = 10;
/// The version a scene without world records is written as.
pub const PLAIN_VERSION: u32 = 9;

/// `Scene::drawing` of a scene baked with the Cefalù town work's drawing rules (format v9
/// and later): the game draws it with the town's look (`m7-app`'s `scene::town_look`).
/// Files of v8 and before read as 0, the drawing of before the town work.
pub const DRAWING_TOWN: u32 = 1;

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
}

impl Cover {
    pub const ALL: [Cover; 11] = [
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
            // dry asphalt, taken as 0.55. Assumed: the peak scales as the sliding value
            // does (the measurements are slides). Dry white clover slid at 0.21 (0.32 of
            // asphalt): a clover verge is slipperier, not modelled. It was 0.45 without a
            // source.
            Cover::Grass => 0.55,
            Cover::Scrub => 0.45,
            Cover::Trees => 0.45,
            Cover::Rock => 0.7,
            Cover::Paved => 0.9,
            Cover::Ballast => 0.55,
            Cover::Orchard => 0.5,
            Cover::Wetland => 0.3,
            Cover::Gravel => 0.5,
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

    /// Round the heights to what the file stores (the baker applies this so its checks see
    /// what the game loads).
    pub fn quantise(&mut self) {
        self.fine.map_values(|v| if v.is_nan() { v } else { quant_h(v) });
        for v in &mut self.far.h {
            *v = quant_h(*v);
        }
    }
}

/// Nodes per tile edge of the terrain lattice (128 x 2 m = 256 m).
pub const GRID_TILE: usize = 128;
/// Cells per tile edge of the cover lattice (64 x 4 m = 256 m).
pub const COVER_TILE: usize = 64;

fn quant_h(v: f32) -> f32 {
    let q = ((v as f64 - H_BASE) * 100.0).round().max(0.0);
    (q / 100.0 + H_BASE) as f32
}

/// The level written as `Scene::sea_level` by a scene with no sea (below any ground the
/// file can hold): nothing lies under it and no sea is drawn.
pub const NO_SEA: f64 = -1000.0;

/// A lake or reservoir: a body of standing water with its own level (format v8).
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    /// Base (x, y, z).
    pub p: [f32; 3],
    pub height: f32,
    /// 0 = round shrub / holm oak, 1 = umbrella pine, 2 = cypress, 3 = low bush,
    /// 4 = orchard tree (citrus / olive), 5 = reeds, 6 = olive (grove), 7 = citrus (grove),
    /// 8 = palm, 9 = flowering broom (a low yellow shrub).
    pub kind: u8,
}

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
    /// in lighter paving where no street's asphalt runs (not paint: the outline only).
    pub const SQUARE: u8 = 5;
    /// A paved footway inside a junction patch, drawn like `SQUARE` in the village
    /// pavements' paler grey.
    pub const PAVEMENT: u8 = 6;
    /// A square or car park paved in stone setts inside a junction patch: the closed
    /// polygon `pts`, drawn like `SQUARE` but in the stone setts' grey; where no street's
    /// asphalt runs (`terrain::SQUARE_EDGE`) the surface query reports it as
    /// `Surface::Stone`. Format v7 (an older game would take it for a paint line, so v7
    /// files are refused there).
    pub const SETTS: u8 = 7;
}

/// How a house is drawn beyond its shape and colours. The join sets it from the house's tags; a scene file
/// does not hold it.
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
    /// apex `height` above the floor over the footprint's centroid. Drawn in the far field
    /// only (seen from kilometres away), not in the streamed chunks.
    pub const PYRAMID: u8 = 9;
    /// A flat sculpture of two upright slabs (rear white, front black) a few metres
    /// apart along the footprint's (a rectangle's) long axis, `height` tall: the riverbed
    /// sculpture. Drawn in the far field only, like `PYRAMID`.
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
}

pub mod wall {
    pub const FREE: u8 = 0;
    pub const RETAINING: u8 = 1;
    pub const PARAPET: u8 = 2;
    pub const HEADWALL: u8 = 3;
    /// Tunnel bore side wall (drawn by the tunnel; contact only).
    pub const BORE: u8 = 4;
    /// Kerbed pavement (sidewalk) beside the asphalt: a slab `thick` wide centred on `pts`,
    /// its top at `top`, kerb faces down to `foot`. Drawn only (no contact: the car's
    /// pieces ride above a kerb, and the wheels follow the terrain, which has no kerb).
    pub const KERB: u8 = 5;
    /// Dry-stone terrace wall on a hillside away from the streets: drawn only (no contact;
    /// the ones near a street are `RETAINING`).
    pub const TERRACE: u8 = 6;
    /// A railway bridge's abutment or wing wall along a road under the deck: a retaining
    /// wall in every respect (contact, the ground held behind it), drawn in the railway's
    /// red-brown masonry. (A game that does not know it draws it as a free wall.)
    pub const RAIL: u8 = 7;
    /// A timber boardwalk's plank deck across a beach (`thick` wide, its top at `top`), or
    /// one of its rail posts: a free wall in every respect but its timber colour.
    pub const BOARDWALK: u8 = 8;
    /// A metal railing (posts and rails, open between them) along `pts` from `foot` to
    /// `top`, e.g. on a retaining wall's top: a free wall in every respect but its look.
    pub const RAILING: u8 = 9;
    /// A rendered and whitewashed wall (a boundary wall): a free wall in every respect but
    /// its white look. (A game that does not know it draws it as a pale free wall.)
    pub const RENDERED: u8 = 10;

    /// Whether a wall of kind `k` holds up the ground behind it (`RETAINING`, `RAIL`).
    pub fn holds_ground(k: u8) -> bool {
        k == RETAINING || k == RAIL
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
    /// name on it; negative: no name); no-exit sign: index into `Scene::roads` (its street).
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
    /// index in `Scene::roads`.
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
    /// abutment, a parallelogram in plan). Format v5; `None` in older files.
    pub ends: Option<[[f64; 2]; 2]>,
}

pub mod scenery {
    pub const VIADUCT: u8 = 0;
    pub const PORTAL: u8 = 1;
    /// Railway bridge: steel plate girders on masonry abutments (a short span).
    pub const RAIL_GIRDER: u8 = 2;
    /// Railway bridge: a masonry arch viaduct (stone piers and round arches).
    pub const RAIL_ARCH: u8 = 3;
    /// Railway deck over a village street: a concrete slab with masonry parapets on the
    /// abutment walls along the street (`wall::RAIL`), its ends along the street
    /// (`Scenery::ends`); one deck under a double track. Format v5.
    pub const RAIL_DECK: u8 = 4;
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
    /// The drawing rules the scene was baked for (format v9; 0 in older files): the game
    /// draws a scene of [`DRAWING_TOWN`] or more with the town work's look, an older one as
    /// before it, so a scene pack already in players' hands keeps its look whatever the
    /// game's version. Written by the scene's baker.
    pub drawing: u32,
    /// Lakes and reservoirs, each with its own level (format v8; none in older files).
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
    /// Road bridges side by side made one structure:
    /// indices into `structures`, two or more per group. Format v6; empty in older files.
    pub bridge_groups: Vec<Vec<u32>>,
    /// Sorted by station.
    pub places: Vec<Place>,
    /// Far-field heights around everything (not drivable; empty if none).
    pub panorama: Dense,
    pub rough: RoughSpec,
    /// The world scene's records (format v10; empty in every other scene).
    pub world: WorldExt,
}

/// The world scene's records, written as tagged extensions of format v10
/// (docs/superpowers/specs/2026-12-19-world-scene-design.md, 9.1). Empty in every scene
/// before the world scene.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WorldExt {
    /// `FRAM`: the world frame the scene's metres are in.
    pub frame: Option<FrameRec>,
    /// `TILE`: the S2 cell this scene is the tile of (None: a whole area).
    pub tile: Option<TileRec>,
    /// `ROAD`: per road of a tile, the whole road it is a piece of (empty: the roads are
    /// whole).
    pub roads: Vec<RoadPiece>,
    /// `KIDS`: the children's checksums, row by row (0: no such child).
    pub kids: Vec<u64>,
    /// `PARK`: the parked vehicles a tile's contact needs (the game places them in the
    /// single-file scenes at load; a world tile carries them, their look is in the chunks).
    pub parked: Vec<ParkedRec>,
    /// The level platforms (of a joined brick, `join::decks`; no file of this format has them).
    pub decks: Vec<crate::decks::Deck>,
}

/// A parked vehicle: its kind (the game's `VehicleKind::ALL` index), its footprint's centre
/// and its heading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParkedRec {
    pub kind: u8,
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
    /// The area's name.
    pub area: String,
    /// How far beyond the cell its content reaches [m].
    pub margin: f64,
    /// The whole area's checksum (its file's FNV-1a 64).
    pub bake: u64,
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

struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn str(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.0.extend_from_slice(s.as_bytes());
    }
    fn strs(&mut self, v: &[String]) {
        self.u32(v.len() as u32);
        for s in v {
            self.str(s);
        }
    }
    fn pts2(&mut self, v: &[[f64; 2]]) {
        self.u32(v.len() as u32);
        for p in v {
            self.f64(p[0]);
            self.f64(p[1]);
        }
    }
    fn f64s(&mut self, v: &[f64]) {
        self.u32(v.len() as u32);
        for x in v {
            self.f64(*x);
        }
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    /// A sparse lattice: geometry, then the present tiles sorted by (tile z, tile x), each
    /// its position and `tile`² values through `q`.
    fn lattice(&mut self, l: &Lattice, q: impl Fn(f32) -> u16) {
        for v in [l.x0, l.z0, l.cell] {
            self.f64(v);
        }
        for v in [l.nx, l.nz, l.tile] {
            self.u32(v as u32);
        }
        let mut tiles: Vec<(usize, usize)> = l.tiles().collect();
        tiles.sort_by_key(|&(i, k)| (k, i));
        self.u32(tiles.len() as u32);
        for (ti, tk) in tiles {
            self.u32(ti as u32);
            self.u32(tk as u32);
            for &v in l.tile_values(ti, tk).unwrap() {
                self.u16(q(v));
            }
        }
    }
    /// A sparse lattice of heights (format v8): as `lattice`, each tile with a base in
    /// centimetres above `H_BASE` (its lowest node) before its values, the values u16
    /// centimetres above that base (u16::MAX = none; a tile with more than 655.34 m of
    /// relief is cut off at that).
    fn lattice_h(&mut self, l: &Lattice) {
        for v in [l.x0, l.z0, l.cell] {
            self.f64(v);
        }
        for v in [l.nx, l.nz, l.tile] {
            self.u32(v as u32);
        }
        let mut tiles: Vec<(usize, usize)> = l.tiles().collect();
        tiles.sort_by_key(|&(i, k)| (k, i));
        self.u32(tiles.len() as u32);
        let cm = |v: f32| ((v as f64 - H_BASE) * 100.0).round().max(0.0) as u32;
        for (ti, tk) in tiles {
            self.u32(ti as u32);
            self.u32(tk as u32);
            let vals = l.tile_values(ti, tk).unwrap();
            let base = vals.iter().filter(|v| !v.is_nan()).map(|&v| cm(v)).min().unwrap_or(0);
            self.u32(base);
            for &v in vals {
                self.u16(if v.is_nan() { u16::MAX } else { (cm(v) - base).min(65534) as u16 });
            }
        }
    }
    fn dense(&mut self, d: &Dense, q: impl Fn(f32) -> u16) {
        for v in [d.x0, d.z0, d.cell] {
            self.f64(v);
        }
        self.u32(d.nx as u32);
        self.u32(d.nz as u32);
        for &v in &d.h {
            self.u16(q(v));
        }
    }
    fn dense32(&mut self, d: &Dense, q: impl Fn(f32) -> u32) {
        for v in [d.x0, d.z0, d.cell] {
            self.f64(v);
        }
        self.u32(d.nx as u32);
        self.u32(d.nz as u32);
        for &v in &d.h {
            self.u32(q(v));
        }
    }
    fn lines(&mut self, v: &[Line3]) {
        self.u32(v.len() as u32);
        for l in v {
            self.u32(l.pts.len() as u32);
            for p in &l.pts {
                for c in p {
                    self.f64(*c);
                }
            }
        }
    }
}

struct R<'a> {
    b: &'a [u8],
    at: usize,
}

impl R<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let s = self.b.get(self.at..self.at + n).ok_or("scene file truncated")?;
        self.at += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f64(&mut self) -> Result<f64, String> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn count(&mut self, max: usize) -> Result<usize, String> {
        let n = self.u32()? as usize;
        if n > max {
            return Err(format!("scene file: implausible count {n}"));
        }
        Ok(n)
    }
    fn str(&mut self) -> Result<String, String> {
        let n = self.count(1 << 20)?;
        String::from_utf8(self.take(n)?.to_vec()).map_err(|_| "scene file: bad string".to_string())
    }
    fn strs(&mut self) -> Result<Vec<String>, String> {
        // (a town's bake notes run to tens of thousands of lines: one per building and wall)
        let n = self.count(1 << 20)?;
        (0..n).map(|_| self.str()).collect()
    }
    fn pts2(&mut self) -> Result<Vec<[f64; 2]>, String> {
        let n = self.count(1 << 22)?;
        (0..n).map(|_| Ok([self.f64()?, self.f64()?])).collect()
    }
    fn f64s(&mut self) -> Result<Vec<f64>, String> {
        let n = self.count(1 << 22)?;
        (0..n).map(|_| self.f64()).collect()
    }
    fn u16s(&mut self, n: usize) -> Result<Vec<u16>, String> {
        Ok(self.take(n * 2)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect())
    }
    fn lattice(&mut self, q: impl Fn(u16) -> f32) -> Result<Lattice, String> {
        let (x0, z0, cell) = (self.f64()?, self.f64()?, self.f64()?);
        let (nx, nz, tile) = (self.count(1 << 20)?, self.count(1 << 20)?, self.count(4096)?);
        if tile < 2 || nx == 0 || nz == 0 {
            return Err("scene file: bad lattice".into());
        }
        let mut l = Lattice::new(x0, z0, cell, nx, nz, tile);
        let n = self.count(1 << 20)?;
        for _ in 0..n {
            let (ti, tk) = (self.u32()? as usize, self.u32()? as usize);
            if ti >= l.tx || tk >= l.tz || l.has_tile(ti, tk) {
                return Err("scene file: bad lattice tile".into());
            }
            l.add_tile(ti, tk);
            let v = self.u16s(tile * tile)?;
            for (o, q16) in l.tile_values_mut(ti, tk).unwrap().iter_mut().zip(v) {
                *o = q(q16);
            }
        }
        Ok(l)
    }
    /// The heights lattice of format v8 (see `W::lattice_h`).
    fn lattice_h(&mut self) -> Result<Lattice, String> {
        let (x0, z0, cell) = (self.f64()?, self.f64()?, self.f64()?);
        let (nx, nz, tile) = (self.count(1 << 20)?, self.count(1 << 20)?, self.count(4096)?);
        if tile < 2 || nx == 0 || nz == 0 {
            return Err("scene file: bad lattice".into());
        }
        let mut l = Lattice::new(x0, z0, cell, nx, nz, tile);
        let n = self.count(1 << 20)?;
        for _ in 0..n {
            let (ti, tk) = (self.u32()? as usize, self.u32()? as usize);
            if ti >= l.tx || tk >= l.tz || l.has_tile(ti, tk) {
                return Err("scene file: bad lattice tile".into());
            }
            l.add_tile(ti, tk);
            let base = self.u32()? as f64;
            let v = self.u16s(tile * tile)?;
            for (o, q16) in l.tile_values_mut(ti, tk).unwrap().iter_mut().zip(v) {
                *o = if q16 == u16::MAX { f32::NAN } else { ((base + q16 as f64) / 100.0 + H_BASE) as f32 };
            }
        }
        Ok(l)
    }
    fn dense(&mut self, q: impl Fn(u16) -> f32) -> Result<Dense, String> {
        let (x0, z0, cell) = (self.f64()?, self.f64()?, self.f64()?);
        let (nx, nz) = (self.count(1 << 16)?, self.count(1 << 16)?);
        if nx.saturating_mul(nz) > 1 << 28 {
            return Err("scene file: far grid too big".into());
        }
        let h = self.u16s(nx * nz)?.into_iter().map(q).collect();
        Ok(Dense { x0, z0, cell, nx, nz, h })
    }
    fn dense32(&mut self, q: impl Fn(u32) -> f32) -> Result<Dense, String> {
        let (x0, z0, cell) = (self.f64()?, self.f64()?, self.f64()?);
        let (nx, nz) = (self.count(1 << 16)?, self.count(1 << 16)?);
        if nx.saturating_mul(nz) > 1 << 28 {
            return Err("scene file: far grid too big".into());
        }
        let h = self.take(nx * nz * 4)?.chunks_exact(4).map(|c| q(u32::from_le_bytes([c[0], c[1], c[2], c[3]]))).collect();
        Ok(Dense { x0, z0, cell, nx, nz, h })
    }
    fn lines(&mut self) -> Result<Vec<Line3>, String> {
        let n = self.count(1 << 20)?;
        let mut v = Vec::with_capacity(n);
        for _ in 0..n {
            let m = self.count(1 << 22)?;
            let mut pts = Vec::with_capacity(m);
            for _ in 0..m {
                pts.push([self.f64()?, self.f64()?, self.f64()?]);
            }
            v.push(Line3 { pts });
        }
        Ok(v)
    }
}

/// Heights are stored as u16 centimetres above this base [m].
pub const H_BASE: f64 = -50.0;
/// Patch signed distances are stored in steps of this [m].
pub const SDF_STEP: f64 = 0.05;

impl Scene {
    pub fn to_bytes(&self) -> Vec<u8> {
        self.to_bytes_as(if self.world.is_empty() { PLAIN_VERSION } else { VERSION })
    }

    /// Whether the scene has a sea (see [`NO_SEA`]).
    pub fn has_sea(&self) -> bool {
        self.sea_level > NO_SEA + 1.0
    }

    /// The file in format `version`: this one (v10, with the world records), v9 (none), v8
    /// (no drawing rules) or v7 (also heights to 605 m only, no waters), the older ones kept
    /// to check that such files are still read.
    fn to_bytes_as(&self, version: u32) -> Vec<u8> {
        assert!((7..=VERSION).contains(&version));
        assert!(version == VERSION || self.world.is_empty(), "world records need format v{VERSION}");
        let v8 = version >= 8;
        let mut w = W(Vec::with_capacity(4 << 20));
        w.0.extend_from_slice(MAGIC);
        w.u32(version);
        w.str(&self.name);
        w.str(&self.title);
        w.strs(&self.attribution);
        w.strs(&self.notes);
        w.u32(self.zone);
        for v in self.origin_utm.iter().chain(&self.origin_latlon).chain(&self.start) {
            w.f64(*v);
        }
        w.f64(self.sea_level);
        if version >= 9 {
            w.u32(self.drawing);
        }
        if v8 {
            w.u32(self.waters.len() as u32);
            for wt in &self.waters {
                w.str(&wt.name);
                w.f64(wt.level);
            }
            w.dense(&self.water, |v| v as u16);
            // Height grid: centimetres above H_BASE; per tile a base (u32) and u16 offsets
            // from it (u16::MAX = none), so a tile holds 655 m of relief at any height. The
            // far grid: u32 centimetres.
            w.lattice_h(&self.grid.fine);
            w.dense32(&self.grid.far, |v| ((v as f64 - H_BASE) * 100.0).round().max(0.0) as u32);
        } else {
            // Up to v7: u16 centimetres above H_BASE (range -50 .. 605 m; u16::MAX = none).
            w.lattice(&self.grid.fine, |v| if v.is_nan() { u16::MAX } else { ((v as f64 - H_BASE) * 100.0).round().clamp(0.0, 65534.0) as u16 });
            w.dense(&self.grid.far, |v| ((v as f64 - H_BASE) * 100.0).round().clamp(0.0, 65534.0) as u16);
        }
        // Cover: class numbers (u16::MAX = none).
        w.lattice(&self.cover.cells, |v| if v.is_nan() { u16::MAX } else { v as u16 });
        w.dense(&self.cover.far, |v| v as u16);
        w.u32(self.roads.len() as u32);
        for r in &self.roads {
            w.str(&r.name);
            w.u8(r.kind as u8);
            w.u32(r.osm.len() as u32);
            for id in &r.osm {
                w.0.extend_from_slice(&id.to_le_bytes());
            }
            w.u8(r.lanes);
            w.u8(r.oneway as u8);
            w.u32(r.samples.len() as u32);
            for s in &r.samples {
                for v in [s.s, s.p[0], s.p[1], s.n[0], s.n[1], s.y, s.dy] {
                    w.f64(v);
                }
                for v in [s.hw[0], s.hw[1], s.verge, s.crown, s.slope, s.median, s.kerb[0], s.kerb[1]] {
                    w.f32(v as f32);
                }
                w.u8(s.flags);
                w.u8(s.surf);
            }
        }
        w.lines(&self.rails);
        w.lines(&self.barriers);
        w.lines(&self.railway);
        w.lines(&self.minor);
        w.u32(self.trees.len() as u32);
        for t in &self.trees {
            for v in t.p {
                w.f32(v);
            }
            w.f32(t.height);
            w.u8(t.kind);
        }
        w.u32(self.structures.len() as u32);
        for st in &self.structures {
            w.u8(st.kind as u8);
            w.u32(st.road);
            for v in [st.s[0], st.s[1], st.half[0], st.half[1], st.height] {
                w.f64(v);
            }
            w.f64s(&st.piers);
            w.str(&st.name);
        }
        w.u32(self.patches.len() as u32);
        for p in &self.patches {
            for v in [p.x0, p.z0, p.cell, p.blend] {
                w.f64(v);
            }
            w.u32(p.nx as u32);
            w.u32(p.nz as u32);
            for &h in &p.h {
                let q = ((h as f64 - H_BASE) * 1000.0).round().clamp(0.0, u32::MAX as f64) as u32;
                w.u32(q);
            }
            for &d in &p.sdf {
                w.u8(((d as f64 / SDF_STEP).round().clamp(-127.0, 127.0) as i8) as u8);
            }
            // Kerbs: all zero (most patches) as one byte 0, else 1 and a byte per node (cm).
            if p.kerb.iter().all(|&k| k == 0.0) {
                w.u8(0);
            } else {
                w.u8(1);
                for &k in &p.kerb {
                    w.u8((k as f64 * 100.0).round().clamp(0.0, 255.0) as u8);
                }
            }
        }
        w.u32(self.islands.len() as u32);
        for i in &self.islands {
            w.pts2(&i.pts);
            w.f64(i.kerb);
        }
        w.u32(self.paint.len() as u32);
        for p in &self.paint {
            w.pts2(&p.pts);
            for v in [p.width, p.dash[0], p.dash[1]] {
                w.f64(v);
            }
            w.u8(p.kind);
        }
        w.u32(self.buildings.len() as u32);
        for b in &self.buildings {
            w.pts2(&b.pts);
            for v in [b.foot, b.floor, b.height, b.roof_h, b.ridge] {
                w.f64(v);
            }
            w.u8(b.roof);
            w.0.extend_from_slice(&b.wall_rgb);
            w.0.extend_from_slice(&b.roof_rgb);
        }
        w.u32(self.walls.len() as u32);
        for wl in &self.walls {
            w.pts2(&wl.pts);
            w.f64s(&wl.foot);
            w.f64s(&wl.top);
            w.f64(wl.thick);
            w.u8(wl.kind);
        }
        w.u32(self.props.len() as u32);
        for p in &self.props {
            w.u8(p.kind);
            for v in [p.p[0], p.p[1], p.p[2], p.yaw] {
                w.f64(v);
            }
            w.f32(p.value);
        }
        w.u32(self.scenery.len() as u32);
        for sc in &self.scenery {
            w.u8(sc.kind);
            w.u32(sc.pts.len() as u32);
            for p in &sc.pts {
                for c in p {
                    w.f64(*c);
                }
            }
            w.f64(sc.half);
            w.f64(sc.height);
            match sc.ends {
                Some(e) => {
                    w.u8(1);
                    for v in [e[0][0], e[0][1], e[1][0], e[1][1]] {
                        w.f64(v);
                    }
                }
                None => w.u8(0),
            }
        }
        // Panorama: u16 decimetres above H_BASE (to 6.5 km).
        w.dense(&self.panorama, |v| ((v as f64 - H_BASE) * 10.0).round().clamp(0.0, 65535.0) as u16);
        w.u32(self.places.len() as u32);
        for pl in &self.places {
            w.str(&pl.name);
            w.str(&pl.kind);
            for v in [pl.s, pl.p[0], pl.p[1]] {
                w.f64(v);
            }
        }
        w.0.extend_from_slice(&self.rough.seed.to_le_bytes());
        w.f64(self.rough.gd0);
        w.f64(self.rough.patches_per_km);
        w.u32(self.bridge_groups.len() as u32);
        for g in &self.bridge_groups {
            w.u32(g.len() as u32);
            for &k in g {
                w.u32(k);
            }
        }
        // Optional: the places' start poses (only written when one has one; from v10 a byte
        // says whether they follow).
        let poses = self.places.iter().any(|p| p.start.is_some());
        if version >= 10 {
            w.u8(poses as u8);
        }
        if poses {
            for pl in &self.places {
                match pl.start {
                    Some(v) => {
                        w.0.push(1);
                        for x in v {
                            w.f64(x);
                        }
                    }
                    None => w.0.push(0),
                }
            }
        }
        if version >= 10 {
            self.write_world(&mut w);
        }
        let h = fnv1a(&w.0);
        w.0.extend_from_slice(&h.to_le_bytes());
        w.0
    }

    /// The world records as tagged extensions: `u32` count, then each a 4-byte tag, its
    /// `u32` length and its payload.
    fn write_world(&self, w: &mut W) {
        let x = &self.world;
        let mut ext: Vec<(&[u8; 4], W)> = Vec::new();
        if let Some(f) = &x.frame {
            let mut p = W(Vec::new());
            p.u8(1);
            for v in [f.lat0, f.lon0, f.ne, f.nn].iter().chain(&f.p0).chain(&f.ex).chain(&f.ez) {
                p.f64(*v);
            }
            ext.push((b"FRAM", p));
        }
        if let Some(t) = &x.tile {
            let mut p = W(Vec::new());
            p.u8(t.face);
            p.u8(t.level);
            p.u32(t.i);
            p.u32(t.j);
            p.str(&t.area);
            p.f64(t.margin);
            p.0.extend_from_slice(&t.bake.to_le_bytes());
            ext.push((b"TILE", p));
        }
        if !x.roads.is_empty() {
            let mut p = W(Vec::new());
            p.u32(x.roads.len() as u32);
            for r in &x.roads {
                p.u32(r.id);
                p.u8(r.cut);
                p.u32(r.first);
                for v in [r.s0, r.s1, r.half, r.ds0] {
                    p.f64(v);
                }
            }
            ext.push((b"ROAD", p));
        }
        if !x.parked.is_empty() {
            let mut p = W(Vec::new());
            p.u32(x.parked.len() as u32);
            for v in &x.parked {
                p.u8(v.kind);
                for f in [v.c[0], v.c[1], v.yaw] {
                    p.f64(f);
                }
            }
            ext.push((b"PARK", p));
        }
        if !x.kids.is_empty() {
            let mut p = W(Vec::new());
            p.u32(x.kids.len() as u32);
            for k in &x.kids {
                p.0.extend_from_slice(&k.to_le_bytes());
            }
            ext.push((b"KIDS", p));
        }
        w.u32(ext.len() as u32);
        for (tag, p) in ext {
            w.0.extend_from_slice(tag);
            w.u32(p.0.len() as u32);
            w.0.extend_from_slice(&p.0);
        }
    }

    /// The world records (see `write_world`); a tag this build does not know is skipped.
    fn read_world(r: &mut R) -> Result<WorldExt, String> {
        let mut x = WorldExt::default();
        let n = r.count(1 << 10)?;
        for _ in 0..n {
            let tag: [u8; 4] = r.take(4)?.try_into().unwrap();
            let len = r.count(1 << 30)?;
            let body = r.take(len)?;
            let mut p = R { b: body, at: 0 };
            let u64v = |p: &mut R| -> Result<u64, String> { Ok(u64::from_le_bytes(p.take(8)?.try_into().unwrap())) };
            match &tag {
                b"FRAM" => {
                    if p.u8()? != 1 {
                        return Err("scene file: unknown world frame kind".into());
                    }
                    let mut v = [0.0; 13];
                    for e in v.iter_mut() {
                        *e = p.f64()?;
                    }
                    x.frame = Some(FrameRec { lat0: v[0], lon0: v[1], ne: v[2], nn: v[3], p0: [v[4], v[5], v[6]], ex: [v[7], v[8], v[9]], ez: [v[10], v[11], v[12]] });
                }
                b"TILE" => {
                    let (face, level, i, j) = (p.u8()?, p.u8()?, p.u32()?, p.u32()?);
                    let area = p.str()?;
                    let margin = p.f64()?;
                    let bake = u64v(&mut p)?;
                    x.tile = Some(TileRec { face, level, i, j, area, margin, bake });
                }
                b"ROAD" => {
                    let m = p.count(100_000)?;
                    for _ in 0..m {
                        let (id, cut, first) = (p.u32()?, p.u8()?, p.u32()?);
                        let (s0, s1, half, ds0) = (p.f64()?, p.f64()?, p.f64()?, p.f64()?);
                        x.roads.push(RoadPiece { id, cut, first, s0, s1, half, ds0 });
                    }
                }
                b"PARK" => {
                    let m = p.count(1 << 20)?;
                    for _ in 0..m {
                        let kind = p.u8()?;
                        let (cx, cz, yaw) = (p.f64()?, p.f64()?, p.f64()?);
                        x.parked.push(ParkedRec { kind, c: [cx, cz], yaw });
                    }
                }
                b"KIDS" => {
                    let m = p.count(1 << 16)?;
                    for _ in 0..m {
                        x.kids.push(u64v(&mut p)?);
                    }
                }
                _ => continue,
            }
            if p.at != body.len() {
                return Err(format!("scene file: extension {} has trailing data", String::from_utf8_lossy(&tag)));
            }
        }
        Ok(x)
    }

    pub fn from_bytes(b: &[u8]) -> Result<Scene, String> {
        if b.len() < 20 || &b[..8] != MAGIC {
            return Err("not a 7m scene file".into());
        }
        let (body, tail) = b.split_at(b.len() - 8);
        if fnv1a(body) != u64::from_le_bytes(tail.try_into().unwrap()) {
            return Err("scene file checksum mismatch (damaged or truncated)".into());
        }
        let mut r = R { b: body, at: 8 };
        let version = r.u32()?;
        // v3 (no pavements, surface classes or patch kerbs), v4 (no skewed deck ends), v5 (no
        // bridge groups), v6 (no `paint::SETTS`; the same layout), v7 (no waters, heights to
        // 605 m), v8 (no drawing rules: read as 0, the drawing of before the town work) and v9
        // (no world records) are still read.
        if !(3..=VERSION).contains(&version) {
            return Err(format!("scene file format v{version}, this build reads v3 to v{VERSION}: scripts/fetch-scenes.sh fetches the scene pack"));
        }
        let v4 = version >= 4;
        let v5 = version >= 5;
        let name = r.str()?;
        let title = r.str()?;
        let attribution = r.strs()?;
        let notes = r.strs()?;
        let zone = r.u32()?;
        let mut f = [0.0; 7];
        for v in f.iter_mut() {
            *v = r.f64()?;
        }
        let sea_level = r.f64()?;
        let drawing = if version >= 9 { r.u32()? } else { 0 };
        let v8 = version >= 8;
        let (mut waters, mut water) = (Vec::new(), Dense::default());
        if v8 {
            let n = r.count(1 << 16)?;
            for _ in 0..n {
                waters.push(Water { name: r.str()?, level: r.f64()? });
            }
            water = r.dense(|q| q as f32)?;
            if water.h.iter().any(|&id| id as usize > waters.len()) {
                return Err("scene file: a water cell names no water".into());
            }
        }
        let hq = |q: u16| if q == u16::MAX { f32::NAN } else { (q as f64 / 100.0 + H_BASE) as f32 };
        let fine = if v8 { r.lattice_h()? } else { r.lattice(hq)? };
        if fine.nx < 2 || fine.nz < 2 {
            return Err("scene file: grid too small".into());
        }
        let far = if v8 { r.dense32(|q| (q as f64 / 100.0 + H_BASE) as f32)? } else { r.dense(hq)? };
        let grid = Grid { fine, far };
        let cq = |q: u16| if q == u16::MAX { f32::NAN } else { q as f32 };
        let cells = r.lattice(cq)?;
        let cfar = r.dense(|q| q as f32)?;
        let cover = CoverGrid { cells, far: cfar };
        let nroads = r.count(100_000)?;
        let mut roads = Vec::with_capacity(nroads);
        for _ in 0..nroads {
            let name = r.str()?;
            let kind = match r.u8()? {
                1 => RoadKind::Side,
                2 => RoadKind::Link,
                3 => RoadKind::Street,
                _ => RoadKind::Main,
            };
            let no = r.count(1 << 16)?;
            let mut osm = Vec::with_capacity(no);
            for _ in 0..no {
                osm.push(u64::from_le_bytes(r.take(8)?.try_into().unwrap()));
            }
            let lanes = r.u8()?;
            let oneway = r.u8()? != 0;
            let n = r.count(1 << 22)?;
            let mut samples = Vec::with_capacity(n);
            for _ in 0..n {
                let mut a = [0.0; 7];
                for v in a.iter_mut() {
                    *v = r.f64()?;
                }
                let mut b6 = [0.0; 8];
                for v in b6.iter_mut().take(if v4 { 8 } else { 6 }) {
                    *v = r.f32()? as f64;
                }
                let flags = r.u8()?;
                let surf = if v4 { r.u8()? } else { 0 };
                samples.push(RoadSample {
                    s: a[0],
                    p: [a[1], a[2]],
                    n: [a[3], a[4]],
                    y: a[5],
                    dy: a[6],
                    hw: [b6[0], b6[1]],
                    verge: b6[2],
                    crown: b6[3],
                    slope: b6[4],
                    median: b6[5],
                    flags,
                    kerb: [b6[6], b6[7]],
                    surf,
                });
            }
            if samples.len() < 2 {
                return Err("scene file: road with fewer than 2 samples".into());
            }
            roads.push(Road { name, kind, osm, lanes, oneway, arrows: true, samples });
        }
        let rails = r.lines()?;
        let barriers = r.lines()?;
        let railway = r.lines()?;
        let minor = r.lines()?;
        let nt = r.count(1 << 22)?;
        let mut trees = Vec::with_capacity(nt);
        for _ in 0..nt {
            let p = [r.f32()?, r.f32()?, r.f32()?];
            let height = r.f32()?;
            let kind = r.u8()?;
            trees.push(Tree { p, height, kind });
        }
        let n = r.count(1 << 20)?;
        let mut structures = Vec::with_capacity(n);
        for _ in 0..n {
            let kind = match r.u8()? {
                0 => StructKind::Bridge,
                1 => StructKind::Culvert,
                2 => StructKind::Tunnel,
                k => return Err(format!("scene file: unknown structure kind {k}")),
            };
            let road = r.u32()?;
            let v = [r.f64()?, r.f64()?, r.f64()?, r.f64()?, r.f64()?];
            let piers = r.f64s()?;
            let name = r.str()?;
            structures.push(Structure { kind, road, s: [v[0], v[1]], half: [v[2], v[3]], height: v[4], piers, name });
        }
        let n = r.count(10_000)?;
        let mut patches = Vec::with_capacity(n);
        for _ in 0..n {
            let (x0, z0, cell, blend) = (r.f64()?, r.f64()?, r.f64()?, r.f64()?);
            let (nx, nz) = (r.count(1 << 14)?, r.count(1 << 14)?);
            if nx < 2 || nz < 2 {
                return Err("scene file: patch too small".into());
            }
            let raw = r.take(nx * nz * 4)?;
            let h = raw.chunks_exact(4).map(|c| (u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64 / 1000.0 + H_BASE) as f32).collect();
            let sdf = r.take(nx * nz)?.iter().map(|&b| (b as i8 as f64 * SDF_STEP) as f32).collect();
            let kerb = if !v4 || r.u8()? == 0 { vec![0.0; nx * nz] } else { r.take(nx * nz)?.iter().map(|&b| b as f32 / 100.0).collect() };
            patches.push(Patch { x0, z0, cell, nx, nz, h, sdf, blend, kerb, within: Vec::new() }.into());
        }
        let n = r.count(1 << 20)?;
        let mut islands = Vec::with_capacity(n);
        for _ in 0..n {
            let pts = r.pts2()?;
            let kerb = r.f64()?;
            islands.push(Island { pts, kerb });
        }
        let n = r.count(1 << 22)?;
        let mut paint = Vec::with_capacity(n);
        for _ in 0..n {
            let pts = r.pts2()?;
            let (width, d0, d1) = (r.f64()?, r.f64()?, r.f64()?);
            let kind = r.u8()?;
            paint.push(Paint { pts, width, dash: [d0, d1], kind });
        }
        let n = r.count(1 << 20)?;
        let mut buildings = Vec::with_capacity(n);
        for _ in 0..n {
            let pts = r.pts2()?;
            let v = [r.f64()?, r.f64()?, r.f64()?, r.f64()?, r.f64()?];
            let roof = r.u8()?;
            let c = r.take(6)?;
            buildings.push(Building {
                pts,
                foot: v[0],
                floor: v[1],
                height: v[2],
                roof_h: v[3],
                ridge: v[4],
                roof,
                wall_rgb: [c[0], c[1], c[2]],
                roof_rgb: [c[3], c[4], c[5]],
                marks: Marks::default(),
            });
        }
        let n = r.count(1 << 20)?;
        let mut walls = Vec::with_capacity(n);
        for _ in 0..n {
            let pts = r.pts2()?;
            let foot = r.f64s()?;
            let top = r.f64s()?;
            if foot.len() != pts.len() || top.len() != pts.len() {
                return Err("scene file: wall heights do not match its points".into());
            }
            let thick = r.f64()?;
            let kind = r.u8()?;
            walls.push(Wall { pts, foot, top, thick, kind });
        }
        let n = r.count(1 << 22)?;
        let mut props = Vec::with_capacity(n);
        for _ in 0..n {
            let kind = r.u8()?;
            let v = [r.f64()?, r.f64()?, r.f64()?, r.f64()?];
            let value = r.f32()?;
            props.push(Prop { kind, p: [v[0], v[1], v[2]], yaw: v[3], value });
        }
        let n = r.count(1 << 20)?;
        let mut scenery = Vec::with_capacity(n);
        for _ in 0..n {
            let kind = r.u8()?;
            let m = r.count(1 << 22)?;
            let mut pts = Vec::with_capacity(m);
            for _ in 0..m {
                pts.push([r.f64()?, r.f64()?, r.f64()?]);
            }
            let half = r.f64()?;
            let height = r.f64()?;
            let ends = if v5 && r.u8()? == 1 { Some([[r.f64()?, r.f64()?], [r.f64()?, r.f64()?]]) } else { None };
            scenery.push(Scenery { kind, pts, half, height, ends });
        }
        let panorama = r.dense(|q| (q as f64 / 10.0 + H_BASE) as f32)?;
        let n = r.count(1 << 16)?;
        let mut places = Vec::with_capacity(n);
        for _ in 0..n {
            let (name, kind) = (r.str()?, r.str()?);
            let (s, x, z) = (r.f64()?, r.f64()?, r.f64()?);
            places.push(Place { name, kind, s, p: [x, z], start: None });
        }
        let seed = u64::from_le_bytes(r.take(8)?.try_into().unwrap());
        let rough = RoughSpec { seed, gd0: r.f64()?, patches_per_km: r.f64()? };
        let mut bridge_groups = Vec::new();
        if version >= 6 {
            let n = r.count(1 << 16)?;
            for _ in 0..n {
                let m = r.count(1 << 10)?;
                let mut g = Vec::with_capacity(m);
                for _ in 0..m {
                    g.push(r.u32()?);
                }
                bridge_groups.push(g);
            }
        }
        let poses = if version >= 10 { r.u8()? == 1 } else { r.at < body.len() };
        if poses {
            for pl in places.iter_mut() {
                if r.take(1)?[0] == 1 {
                    pl.start = Some([r.f64()?, r.f64()?, r.f64()?]);
                }
            }
        }
        let world = if version >= 10 { Scene::read_world(&mut r)? } else { WorldExt::default() };
        if r.at != body.len() {
            return Err("scene file: trailing data".into());
        }
        Ok(Scene {
            name,
            title,
            attribution,
            notes,
            zone,
            origin_utm: [f[0], f[1]],
            origin_latlon: [f[2], f[3]],
            start: [f[4], f[5], f[6]],
            sea_level,
            drawing,
            waters,
            water,
            grid,
            cover,
            roads,
            rails,
            barriers,
            railway,
            minor,
            trees,
            structures,
            patches,
            islands,
            paint,
            buildings,
            walls,
            props,
            scenery,
            bridge_groups,
            places,
            panorama,
            rough,
            world,
        })
    }

    pub fn load(path: &std::path::Path) -> Result<Scene, String> {
        let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Scene::from_bytes(&b).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Heights as they come back from the file (u16 centimetres); the baker applies this
    /// before using its own grid so that bake-time checks see what the game sees.
    pub fn quantise_heights(h: &mut [f32]) {
        for v in h {
            *v = quant_h(*v);
        }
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

    fn sample() -> Scene {
        let h = vec![1.234f32, -3.0, 100.0, 7.5];
        Scene {
            name: "t".into(),
            title: "Test".into(),
            attribution: vec!["a".into()],
            notes: vec![],
            zone: 33,
            origin_utm: [1.0, 2.0],
            origin_latlon: [3.0, 4.0],
            start: [5.0, 6.0, 0.5],
            sea_level: 0.0,
            drawing: DRAWING_TOWN,
            waters: vec![Water { name: "pond".into(), level: 65.25 }],
            water: Dense { x0: -100.0, z0: -50.0, cell: 60.0, nx: 2, nz: 2, h: vec![0.0, 1.0, 1.0, 0.0] },
            grid: {
                let mut g = Grid::dense(-1.0, -1.0, 2.0, 2, 2, h);
                g.far = Dense { x0: -10.0, z0: -10.0, cell: 16.0, nx: 2, nz: 3, h: vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0] };
                g.quantise();
                g
            },
            cover: CoverGrid::dense(0.0, 0.0, 4.0, 1, 1, vec![3]),
            roads: vec![Road {
                name: "r".into(),
                kind: RoadKind::Main,
                osm: vec![1, 2],
                lanes: 2,
                oneway: false,
                arrows: true,
                samples: vec![RoadSample { hw: [4.0, 4.0], kerb: [1.5, 0.0], surf: surf::STONE, ..Default::default() }, RoadSample { s: 1.0, ..Default::default() }],
            }],
            rails: vec![Line3 { pts: vec![[1.0, 2.0, 3.0]] }],
            barriers: vec![],
            railway: vec![],
            minor: vec![],
            trees: vec![Tree { p: [1.0, 2.0, 3.0], height: 4.0, kind: 1 }],
            structures: vec![Structure { kind: StructKind::Tunnel, road: 0, s: [1.0, 2.0], half: [4.0, 4.5], height: 5.0, piers: vec![1.5], name: "t".into() }],
            patches: vec![{
                let mut p = Patch { x0: 0.0, z0: 0.0, cell: 0.5, nx: 2, nz: 2, h: vec![1.0, 2.0, 3.0, 4.25], sdf: vec![-1.0, 0.5, 6.35, -6.35], blend: 3.0, kerb: vec![0.0, 0.12, 0.0, 0.0], within: vec![] };
                p.quantise();
                p.into()
            }],
            islands: vec![Island { pts: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], kerb: 0.15 }],
            paint: vec![
                Paint { pts: vec![[0.0, 0.0], [1.0, 0.0]], width: 0.5, dash: [1.0, 2.0], kind: paint::STOP },
                Paint { pts: vec![[0.0, 0.0], [4.0, 0.0], [4.0, 3.0]], width: 0.0, dash: [0.0, 0.0], kind: paint::SETTS },
            ],
            buildings: vec![Building { pts: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], foot: 1.0, floor: 2.0, height: 3.0, roof: roof::GABLE, roof_h: 1.0, ridge: 0.3, wall_rgb: [1, 2, 3], roof_rgb: [4, 5, 6], marks: Marks::default() }],
            walls: vec![Wall { pts: vec![[0.0, 0.0], [1.0, 0.0]], foot: vec![0.0, 0.1], top: vec![1.0, 1.1], thick: 0.3, kind: wall::RETAINING }],
            props: vec![Prop { kind: prop::MILESTONE, p: [1.0, 2.0, 3.0], yaw: 0.5, value: 165.0 }],
            scenery: vec![
                Scenery { kind: scenery::PORTAL, pts: vec![[1.0, 2.0, 3.0], [2.0, 2.0, 3.0]], half: 5.0, height: 6.0, ends: None },
                Scenery { kind: scenery::RAIL_GIRDER, pts: vec![[1.0, 2.0, 3.0], [9.0, 2.0, 3.0]], half: 3.0, height: 1.3, ends: Some([[0.6, 0.8], [0.0, 1.0]]) },
            ],
            bridge_groups: vec![vec![0, 2], vec![5, 6, 7]],
            places: vec![Place { name: "Here".into(), kind: "village".into(), s: 12.5, p: [1.0, 2.0], start: None }, Place { name: "There".into(), kind: "camping".into(), s: 20.0, p: [3.0, 4.0], start: Some([5.0, 6.0, 0.5]) }],
            panorama: Dense { x0: -100.0, z0: -50.0, cell: 60.0, nx: 2, nz: 2, h: vec![0.0, 1000.5, 1500.0, -3.0] },
            rough: RoughSpec::default(),
            world: WorldExt::default(),
        }
    }

    #[test]
    fn world_records_round_trip() {
        let mut s = sample();
        // (no start poses: the plain file then ends with the places, and v10 goes on from there)
        s.places.iter_mut().for_each(|p| p.start = None);
        let plain = s.to_bytes();
        s.world = WorldExt {
            frame: Some(FrameRec { lat0: 45.885, lon0: 10.842, ne: 6389169.7, nn: 6368372.7, p0: [0.68, 0.13, 0.72], ex: [1e-7, 2e-7, 0.0], ez: [3e-8, -4e-8, 5e-8] }),
            tile: Some(TileRec { face: 2, level: 13, i: 147, j: 3097, area: "busa".into(), margin: 128.0, bake: 0xfeed }),
            roads: vec![RoadPiece { id: 7, cut: cut::FIRST, first: 120, s0: -3.0, s1: 9876.5, half: 6.25, ds0: 2.0 }],
            kids: vec![1, 0, 3],
            parked: vec![ParkedRec { kind: 2, c: [10.5, -3.25], yaw: 1.5 }],
            decks: Vec::new(),
        };
        let b = s.to_bytes();
        assert_eq!(u32::from_le_bytes(b[8..12].try_into().unwrap()), 10);
        assert_eq!(Scene::from_bytes(&b).unwrap(), s);
        // The v9 part is the plain file's, the places' pose byte and the extensions follow.
        assert_eq!(&b[12..plain.len() - 8], &plain[12..plain.len() - 8]);
        // With start poses too.
        let mut posed = s.clone();
        posed.places[0].start = Some([1.0, 2.0, 3.0]);
        assert_eq!(Scene::from_bytes(&posed.to_bytes()).unwrap(), posed);
        // An unknown extension is skipped.
        let mut w = W(b[..b.len() - 8].to_vec());
        let at = w.0.len();
        let n = u32::from_le_bytes(w.0[plain.len() - 8 + 1..plain.len() - 8 + 5].try_into().unwrap());
        w.0[plain.len() - 8 + 1..plain.len() - 8 + 5].copy_from_slice(&(n + 1).to_le_bytes());
        w.0.extend_from_slice(b"XTRA");
        w.u32(2);
        w.0.extend_from_slice(&[9, 9]);
        assert!(w.0.len() > at);
        let h = fnv1a(&w.0);
        w.0.extend_from_slice(&h.to_le_bytes());
        assert_eq!(Scene::from_bytes(&w.0).unwrap(), s);
    }

    #[test]
    fn round_trip_and_checksum() {
        let s = sample();
        let b = s.to_bytes();
        assert_eq!(Scene::from_bytes(&b).unwrap(), s);
        let mut bad = b.clone();
        bad[30] ^= 1;
        assert!(Scene::from_bytes(&bad).is_err());
        assert!(Scene::from_bytes(&b[..b.len() - 3]).is_err());
    }

    /// Format v8 holds ground at any height to the centimetre (a base per tile); v7 held
    /// nothing above 605.34 m.
    #[test]
    fn heights_above_605_m_round_trip() {
        let mut s = sample();
        s.grid = {
            let mut g = Grid::dense(-1.0, -1.0, 2.0, 2, 2, vec![1577.93, 1210.0, 64.93, -3.0]);
            g.far = Dense { x0: -10.0, z0: -10.0, cell: 16.0, nx: 2, nz: 2, h: vec![2218.0, 65.0, 700.5, -49.0] };
            g.quantise();
            g
        };
        // (the lattice's one tile spans 1581 m: more than a tile holds, its top is cut off
        // 655.34 m over its lowest node; the coarse grid is not)
        let back = Scene::from_bytes(&s.to_bytes()).unwrap();
        assert_eq!(back.grid.far, s.grid.far);
        assert_eq!(back.grid.fine.get(0, 1), 64.93);
        assert_eq!(back.grid.fine.get(1, 1), -3.0);
        assert!((back.grid.fine.get(0, 0) as f64 - (-3.0 + 655.34)).abs() < 1e-3, "{}", back.grid.fine.get(0, 0));
        // With a node at 950 m as the lowest, the same tile holds the summit.
        s.grid = Grid::dense(-1.0, -1.0, 2.0, 2, 2, vec![1577.93, 1210.0, 950.0, 1000.01]);
        s.grid.quantise();
        assert_eq!(Scene::from_bytes(&s.to_bytes()).unwrap().grid, s.grid);
        let old = Scene::from_bytes(&Scene { waters: Vec::new(), water: Dense::default(), drawing: 0, ..s.clone() }.to_bytes_as(7)).unwrap();
        assert!((old.grid.fine.get(0, 0) as f64 - 605.34).abs() < 1e-3);
    }

    #[test]
    fn versions_read_and_refused() {
        let s = sample();
        let b = s.to_bytes();
        // (a scene without world records is written as v9, as before v10)
        assert_eq!(u32::from_le_bytes(b[8..12].try_into().unwrap()), PLAIN_VERSION);
        assert_eq!((PLAIN_VERSION, VERSION), (9, 10));
        // (the version re-stamped, the checksum made again)
        let stamp = |v: u32| {
            let mut c = b[..b.len() - 8].to_vec();
            c[8..12].copy_from_slice(&v.to_le_bytes());
            let h = fnv1a(&c);
            c.extend_from_slice(&h.to_le_bytes());
            c
        };
        // A v8 file (no drawing rules) is still read, as the drawing of before the town work
        // (0); so is a v7 file (heights to 605 m, no waters), and a v6 one, which has the
        // same layout (it only lacks `paint::SETTS`).
        let b8 = s.to_bytes_as(8);
        assert_eq!(u32::from_le_bytes(b8[8..12].try_into().unwrap()), 8);
        assert_eq!(b8.len() + 4, b.len());
        assert_eq!(Scene::from_bytes(&b8).unwrap(), Scene { drawing: 0, ..s.clone() });
        let old = Scene { waters: Vec::new(), water: Dense::default(), drawing: 0, ..s.clone() };
        let b7 = old.to_bytes_as(7);
        assert_eq!(Scene::from_bytes(&b7).unwrap(), old);
        let mut b6 = b7[..b7.len() - 8].to_vec();
        b6[8..12].copy_from_slice(&6u32.to_le_bytes());
        let h = fnv1a(&b6);
        b6.extend_from_slice(&h.to_le_bytes());
        assert_eq!(Scene::from_bytes(&b6).unwrap(), old);
        // A newer one is refused, with a message.
        let e = Scene::from_bytes(&stamp(VERSION + 1)).unwrap_err();
        assert!(e.contains("fetch-scenes.sh"), "{e}");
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
