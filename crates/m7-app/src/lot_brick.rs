//! A brick's exact ground and fixed obstacles, and the platform's brick that carries the
//! lot at sea (`docs/superpowers/specs/2026-12-24-lot-on-bricks-design.md`, "What the
//! baker makes", stage 4).
//!
//! Two sections any brick's object in the map's set may carry, each with its placement
//! (an offset added to its own metres to give the frame's, a lift added to its heights):
//! - `SHAP`, its exact pieces of ground: per piece its placement, its outline in its own
//!   metres, the look of its ground between its shapes (`Between`), the name of what the
//!   game puts on it besides its ground (a props list and a drawing: `LOT`, the lot's; empty
//!   for none), and its shapes: a
//!   ground of raised features (the physics' `Feature`s) over a flat base, and the places
//!   (node lattices and height fields with their soils, `training::Area`), which answer
//!   before the ground inside their bounds. The places and the ground of one outline are
//!   one piece: a flat region spans them.
//! - `OBST`, its fixed obstacles in their written order (the contact model keys its memory
//!   by index): kind and shape with every figure, a segment's height range raised by the
//!   lift.
//!
//! Cones are loose props, not the brick's: a challenge's come with its challenge, and the
//! lot's own with the lot's props list (`props`), both from the lot's record in its own
//! metres, placed by the placement of the piece named `LOT` (`world_store`), the piece the
//! lot is drawn on (`world::sync_lot_on_bricks`) and whose ground feels and sounds as the
//! lot's (`Sim::lot_here`). Stage 4a has one platform, so one piece of that name; a second
//! would get its own props and drawing only once the names say which.
//!
//! Numbers are written as in the lot's record (`lot_record`, whose parts' writers these
//! use): an f64 as its bits, so every figure reads back to the same bits. The game reads
//! them as a brick is read (`world_bricks::Bricks::full`), puts the pieces into the world's
//! physics (`m7_scene::world::Exact`) and appends the obstacles once (`world_store`).
//!
//! The platform's brick (`7m --bake-lot`, `bake`): brick 477d1ac in its level-5 cell's
//! frame, the sea all round, and the lot as today's builders make it turned into those
//! sections (its parked cars' boxes among the obstacles, in their places in the list), its
//! deck's middle at the brick's middle.
//!
//! The parked cars' boxes are fixed obstacles of `OBST`, not records of the bricks' `PARK`:
//! a `PARK` record becomes a capsule sized from its kind (`vehicles::obstacle`), not the
//! lot's box (half 0.92 m across, 2.12 m along). La Berta's (the van) would be 6 cm
//! narrower and 2 cm longer, la Paciosa's (the saloon) 7 cm narrower and 1.5 cm longer,
//! la Lepre's (the sports saloon) 12.5 cm narrower and 19 cm shorter, the box's corners
//! 0.39 to 0.55 m outside the capsule; the box's turn would be taken from the yaw where the
//! lot's box ignores it; they would come with the tiles' obstacles, ahead of the lot's
//! block, so every index after them would move; and the cars would be drawn twice (by the
//! bricks' view and the lot's drawing). A `PARK` kind holding an exact box comes with the
//! picture step.
//!
//! The lot's picture is still drawn from the program's own record
//! (`world::sync_lot_on_bricks`); the brick holds its physics.

// (The writers and the platform are the baker's, `7m --bake-lot`, which the web build has
// not: there only the readers are used.)
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::layout::{Obstacle, Shape};
use crate::lot_record::{self as rec, R, W};
use crate::training::{Area, LotTerrain};
use m7_physics::{Composite, Feature};
use std::sync::Arc;

/// The sections' tags.
pub const SHAP: [u8; 4] = *b"SHAP";
pub const OBST: [u8; 4] = *b"OBST";

/// The version of the `SHAP` section's layout, its first byte: a brick whose pieces are
/// written in a layout this game does not know is refused with its version named (the
/// brick's ground falls back to its tiles).
pub const SHAP_VERSION: u8 = 1;

/// Where a section's own metres lie in the frame: x and z plus `offset`, heights plus
/// `lift`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub offset: [f64; 2],
    pub lift: f64,
}

impl Placement {
    pub fn to_frame(&self, p: [f64; 2]) -> [f64; 2] {
        [p[0] + self.offset[0], p[1] + self.offset[1]]
    }
    /// A box (x0, x1, z0, z1) of its own metres in the frame's.
    pub fn box_to_frame(&self, b: [f64; 4]) -> [f64; 4] {
        [
            b[0] + self.offset[0],
            b[1] + self.offset[0],
            b[2] + self.offset[1],
            b[3] + self.offset[1],
        ]
    }
}

/// What a piece's ground shows between its shapes: the bare deck (the default), or
/// today's grass and trees. Nothing felt: between the places the lot's ground is the same
/// plain ground under either (its grass and trees are drawn only; `world::sync_lot_on_bricks`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Between {
    #[default]
    Bare,
    Garden,
}

/// An exact piece of ground (see the module's words).
#[derive(Clone, Debug)]
pub struct Piece {
    pub at: Placement,
    /// Its outline in its own metres (x0, x1, z0, z1): it answers inside it.
    pub outline: [f64; 4],
    pub between: Between,
    /// What the game puts on it by name (`LOT`), empty for nothing.
    pub name: String,
    /// The ground: its flat base's height and its raised features.
    pub base: f64,
    pub features: Vec<Feature>,
    /// The places, in the order they are asked.
    pub places: Vec<Area>,
}

impl Piece {
    /// Its terrain in its own metres: the places first, then the ground.
    pub fn terrain(&self) -> LotTerrain {
        LotTerrain {
            lot: Composite::new(self.base, &self.features),
            areas: self.places.clone(),
        }
    }
}

/// The name of the piece that carries the lot: its props, its drawing, its feel.
pub const LOT: &str = "lot";

/// A loose cone placed in the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConeSpot {
    pub at: [f64; 2],
    /// The box it is kept in (x0, x1, z0, z1).
    pub bounds: [f64; 4],
    /// Out from the start (else only while a run has it out).
    pub out: bool,
}

/// The lot's props, its own cones and its challenges' (`Layout::parking_lot`'s cones, the
/// lot's first and out, then the challenges' in the table's order, so the courses' offsets
/// in the list hold), each kept in its spot's place: placed by `at` into the frame.
pub fn props(at: Placement) -> Vec<ConeSpot> {
    let lot = crate::layout::Layout::parking_lot();
    lot.cones
        .iter()
        .enumerate()
        .map(|(i, &c)| ConeSpot {
            at: at.to_frame(c),
            bounds: at.box_to_frame(crate::layout::place_bounds(c)),
            out: i < lot.lot_cones,
        })
        .collect()
}

/// What a brick carries of these sections, read and placed in the frame.
pub struct Placed {
    /// The exact pieces, each with its terrain built once.
    pub pieces: Vec<(Piece, Arc<LotTerrain>)>,
    /// The obstacles, in their written order, in the frame's metres.
    pub obstacles: Vec<Obstacle>,
}

impl Placed {
    /// The exact pieces for the world's physics, known by `key` (and their place in the
    /// list after it).
    pub fn exact(&self, key: u64) -> Vec<m7_scene::world::Exact> {
        self.pieces
            .iter()
            .enumerate()
            .map(|(k, (p, t))| m7_scene::world::Exact {
                key: key.wrapping_add(k as u64),
                name: p.name.clone(),
                frame_box: p.at.box_to_frame(p.outline),
                offset: p.at.offset,
                lift: p.at.lift,
                terrain: t.clone(),
            })
            .collect()
    }
}

fn w_at(w: &mut W, a: Placement) {
    w.p(a.offset);
    w.f(a.lift);
}

fn r_at(r: &mut R) -> Result<Placement, String> {
    Ok(Placement {
        offset: r.p()?,
        lift: r.f()?,
    })
}

/// A `SHAP` section of `pieces`.
pub fn shap_bytes(pieces: &[Piece]) -> Vec<u8> {
    let mut w = W::default();
    w.u8(SHAP_VERSION);
    w.n(pieces.len());
    for p in pieces {
        w_at(&mut w, p.at);
        for b in p.outline {
            w.f(b);
        }
        w.u8(match p.between {
            Between::Bare => 0,
            Between::Garden => 1,
        });
        w.s(&p.name);
        w.f(p.base);
        w.n(p.features.len());
        for f in &p.features {
            rec::w_feature(&mut w, f);
        }
        w.n(p.places.len());
        for a in &p.places {
            rec::w_area(&mut w, a);
        }
    }
    w.0
}

/// The pieces of a `SHAP` section.
pub fn shap_of(b: &[u8]) -> Result<Vec<Piece>, String> {
    let mut r = R::new(b, "SHAP");
    let v = r.u8()?;
    if v != SHAP_VERSION {
        return r.err(format!(
            "pieces written in layout version {v}, this game reads {SHAP_VERSION} \
             (a brick from another version of the baker)"
        ));
    }
    let n = r.count(41)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let at = r_at(&mut r)?;
        let outline = [r.f()?, r.f()?, r.f()?, r.f()?];
        if !(outline[1] > outline[0] && outline[3] > outline[2]) {
            return r.err(format!("an outline {outline:?}"));
        }
        let between = match r.u8()? {
            0 => Between::Bare,
            1 => Between::Garden,
            t => return r.err(format!("between {t}")),
        };
        let name = r.s()?;
        let base = r.f()?;
        let nf = r.count(1)?;
        let features = (0..nf)
            .map(|_| rec::r_feature(&mut r))
            .collect::<Result<Vec<_>, _>>()?;
        let na = r.count(1)?;
        let places = (0..na)
            .map(|_| rec::r_area(&mut r))
            .collect::<Result<Vec<_>, _>>()?;
        out.push(Piece {
            at,
            outline,
            between,
            name,
            base,
            features,
            places,
        });
    }
    r.done()?;
    Ok(out)
}

/// An `OBST` section: `obstacles` in their order, in the metres `at` places.
pub fn obst_bytes(at: Placement, obstacles: &[Obstacle]) -> Vec<u8> {
    let mut w = W::default();
    w_at(&mut w, at);
    w.n(obstacles.len());
    for o in obstacles {
        w.u8(rec::obstacle_kind_tag(o.kind));
        rec::w_shape(&mut w, &o.shape);
    }
    w.0
}

/// An `OBST` section's placement and obstacles, in its own metres.
pub fn obst_of(b: &[u8]) -> Result<(Placement, Vec<Obstacle>), String> {
    let mut r = R::new(b, "OBST");
    let at = r_at(&mut r)?;
    let n = r.count(2)?;
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        let t = r.u8()?;
        let kind = rec::obstacle_kind(&r, t)?;
        v.push(Obstacle {
            shape: rec::r_shape(&mut r)?,
            kind,
        });
    }
    r.done()?;
    Ok((at, v))
}

/// An obstacle of its own metres placed in the frame (a segment's height range lifted).
pub fn placed_obstacle(at: Placement, o: &Obstacle) -> Obstacle {
    let shape = match o.shape {
        Shape::Circle { c, r } => Shape::Circle {
            c: at.to_frame(c),
            r,
        },
        Shape::Aabb { c, half } => Shape::Aabb {
            c: at.to_frame(c),
            half,
        },
        Shape::Segment { a, b, r, y } => Shape::Segment {
            a: at.to_frame(a),
            b: at.to_frame(b),
            r,
            y: [y[0] + at.lift, y[1] + at.lift],
        },
    };
    Obstacle {
        shape,
        kind: o.kind,
    }
}

/// The sections of a brick's object (`get` gives a section's bytes by tag), read and placed;
/// None when it carries none of them.
pub fn read(get: impl Fn(&[u8; 4]) -> Option<Vec<u8>>) -> Result<Option<Placed>, String> {
    let (s, o) = (get(&SHAP), get(&OBST));
    if s.is_none() && o.is_none() {
        return Ok(None);
    }
    let pieces = match s {
        Some(b) => shap_of(&b)?
            .into_iter()
            .map(|p| {
                let t = Arc::new(p.terrain());
                (p, t)
            })
            .collect(),
        None => Vec::new(),
    };
    let obstacles = match o {
        Some(b) => {
            let (at, v) = obst_of(&b)?;
            v.iter().map(|o| placed_obstacle(at, o)).collect()
        }
        None => Vec::new(),
    };
    Ok(Some(Placed { pieces, obstacles }))
}

// ---------------------------------------------------------------------------------------
// The platform's brick.

/// Where the platform stands: brick 477d1ac of the northern Adriatic (the finished-ground
/// design note, "Places, G and the lot") [deg].
pub const BRICK_AT: [f64; 2] = [44.6992, 13.2202];
/// The deck's middle in the lot's metres: the places reach x -275 to 520 and z -165 to 245.
pub const DECK_CENTRE: [f64; 2] = [122.5, 40.0];
/// The deck's size [m]: 7.5 m beyond the outermost places along x, 5 m along z (design
/// note, decided 24 December 2026).
pub const DECK_SIZE: [f64; 2] = [810.0, 420.0];
/// The deck's top above the sea [m] (decided, finished-ground note).
pub const DECK_HEIGHT: f64 = 90.0;
/// The sea's level round the platform [m].
pub const SEA_LEVEL: f64 = 0.0;
/// The seabed under it [m]: ESTIMATE, the northern Adriatic's open water is about 40 m deep
/// there (charted depths of the basin's middle, by kind); only the picture through the
/// water and a fall off the deck read it.
pub const SEABED: f64 = -40.0;
/// How deep the deck's sides and underside are drawn below its top [m]: ESTIMATE, a plain
/// box until the girders of stage 4c (a drawing choice, nothing felt).
pub const DECK_DEPTH: f32 = 4.0;

/// The platform's brick.
pub fn brick() -> m7_scene::s2cell::Cell {
    m7_scene::s2cell::Cell::of_latlon(BRICK_AT[0], BRICK_AT[1], crate::world_bricks::BRICK_LEVEL)
}

/// The bricks' frame there (its level-5 cell's).
pub fn frame() -> m7_scene::s2frame::S2Frame {
    m7_scene::s2frame::S2Frame::of(&m7_scene::geo::Tangent::cells(BRICK_AT[0], BRICK_AT[1]))
}

/// The deck in the lot's metres (x0, x1, z0, z1).
pub fn deck() -> [f64; 4] {
    let (c, s) = (DECK_CENTRE, DECK_SIZE);
    [
        c[0] - 0.5 * s[0],
        c[0] + 0.5 * s[0],
        c[1] - 0.5 * s[1],
        c[1] + 0.5 * s[1],
    ]
}

/// The frame the platform's brick is baked in, into version folder `root`: the frame the
/// folder already has for its level-5 cell (a region of the folder holds bricks in that
/// cell, as the Busa's does in the real pack), else the cell's own (`frame`). Bricks of one
/// level-5 cell share one frame; heights are above the geoid in every frame (its `y`, the
/// earth's curve not baked), so the deck is as level in a frame whose origin lies further
/// off. With it the name its headers give the region: `lot` for a region of its own, that
/// region's own in another's (so the region keeps the name it is known by).
#[cfg(test)]
pub fn frame_for(root: &std::path::Path) -> Result<(m7_scene::s2frame::S2Frame, String), String> {
    let own = (frame(), LOT.to_string());
    if !crate::world_bricks::is_bricks(root) {
        return Ok(own);
    }
    let cell = brick().parent(m7_scene::bricks::LIST_LEVEL);
    let regions = crate::world_bricks::Bricks::regions_uncached(root)?;
    Ok(regions
        .iter()
        .find(|r| r.cells.contains(&cell))
        .map_or(own, |r| (r.frame, r.head.name.clone())))
}

/// Where the lot's metres lie in the frame: the brick's middle (the mean of its corners),
/// to the whole metre, at the deck's middle; lifted by the deck's height (in its own
/// cell's frame: the tests'; a bake places it in its folder's frame, `bake_in`).
#[cfg(test)]
pub fn placement() -> Placement {
    placement_in(&frame())
}

/// The region of a world of bricks that has the lot on it, its brick in memory or not: the
/// one of the place its bake lists (`LOT`; the brick alone may be bare ground or sea).
pub fn region(w: &crate::world_store::World) -> Option<String> {
    let lot = crate::scene::baked_place(w, LOT).filter(|p| p.brick == brick())?;
    w.area_of(lot.brick).map(|a| a.name.clone())
}

/// `placement` in frame `f`.
pub fn placement_in(f: &m7_scene::s2frame::S2Frame) -> Placement {
    let k = f.corners(brick());
    let mid = |a: usize| (0.25 * (k[0][a] + k[1][a] + k[2][a] + k[3][a])).round();
    Placement {
        offset: [mid(0) - DECK_CENTRE[0], mid(1) - DECK_CENTRE[1]],
        lift: DECK_HEIGHT,
    }
}

/// The lot as today's builders make it, in the two sections (tag and bytes), placed at
/// `at`: its ground (the deck's outline, the raised features, the places) and its fixed
/// obstacles, the parked cars' boxes among them. (Its cones are props: `props`.)
pub fn sections(at: Placement, between: Between) -> Vec<([u8; 4], Vec<u8>)> {
    let lot = crate::layout::Layout::built_lot();
    let t = lot.terrain_built();
    let piece = Piece {
        at,
        outline: deck(),
        between,
        name: LOT.into(),
        base: 0.0,
        features: lot.ground.iter().map(|g| g.feature).collect(),
        places: t.areas,
    };
    vec![
        (SHAP, shap_bytes(&[piece])),
        (OBST, obst_bytes(at, &lot.obstacles)),
    ]
}

/// The lot's named places in the frame: `lot` at its spawn (G stops there), then the named
/// starts (`--at gravel`; G passes them by), each with its own start. (The bricks' headers
/// list as starts only the places near a road, and the sea has none: the folder's start
/// is then its first G stop, `world_bricks::first_stop`, here `lot`; `--at` and G take each
/// place's own start from the places list.)
pub fn places(at: Placement) -> Vec<m7_scene::format::Place> {
    let lot = crate::layout::Layout::built_lot();
    let place = |name: &str, kind: &str, p: [f64; 2], yaw: f64| {
        let q = at.to_frame(p);
        m7_scene::format::Place {
            name: name.into(),
            kind: kind.into(),
            s: 0.0,
            p: q,
            start: Some([q[0], q[1], yaw]),
        }
    };
    std::iter::once(place("lot", "lot", lot.spawn.0, lot.spawn.1))
        .chain(
            lot.starts
                .iter()
                .map(|(n, p, yaw)| place(n, "lot-start", *p, *yaw)),
        )
        .collect()
}

/// The sea round the platform as a scene the bricks are baked from, in frame `f`, with
/// the ground as measured (the same: nothing carved): sea level `SEA_LEVEL` over a flat
/// seabed `SEABED` and cover `Sea` on the far field's and the panorama's grids round
/// `brick`, no 2 m ground (a lattice without tiles over the brick: the far field answers),
/// no roads; `places` its places.
#[cfg(not(target_arch = "wasm32"))]
fn sea(
    f: &m7_scene::s2frame::S2Frame,
    brick: m7_scene::s2cell::Cell,
    places: Vec<m7_scene::format::Place>,
) -> (crate::scene::RoadScene, m7_scene::Scene) {
    use m7_scene::format::{CoverGrid, FrameRec, Grid, RoughSpec, WorldExt};
    use m7_scene::lattice::Dense;
    use m7_scene::lattice::Lattice;
    use m7_scene::world;
    let a = world::GRID_ANCHOR;
    let snap = |b: [f64; 4]| {
        [
            (b[0] / a).floor() * a,
            (b[1] / a).ceil() * a,
            (b[2] / a).floor() * a,
            (b[3] / a).ceil() * a,
        ]
    };
    let dense = |b: [f64; 4], cell: f64, v: f32| {
        let (nx, nz) = (
            ((b[1] - b[0]) / cell) as usize + 1,
            ((b[3] - b[2]) / cell) as usize + 1,
        );
        Dense {
            x0: b[0],
            z0: b[2],
            cell,
            nx,
            nz,
            h: vec![v; nx * nz],
        }
    };
    // (the fine ground's box: the brick and its ground's margin; the far field over the
    // coarse cells' reach round it; the panorama over its level-9 cell and the margin there)
    let fine = snap(world::grow(
        f.bbox(brick),
        crate::world_bricks::BRICK_GROUND_MARGIN,
    ));
    let far = snap(world::grow(
        f.bbox(brick),
        world::WATER_MARGIN + crate::world_bricks::COARSE_MARGIN + 2.0 * a,
    ));
    let pano = snap(world::grow(
        f.bbox(brick.parent(crate::world_bake::FAR_LEVEL)),
        crate::world_bricks::PANO_MARGIN + 2.0 * a,
    ));
    let n = |b: [f64; 4], cell: f64| {
        (
            ((b[1] - b[0]) / cell) as usize + 1,
            ((b[3] - b[2]) / cell) as usize + 1,
        )
    };
    let (fx, fz) = n(fine, 2.0);
    let mut grid = Grid {
        fine: Lattice::new(fine[0], fine[2], 2.0, fx, fz, m7_scene::format::GRID_TILE),
        far: Dense::default(),
    };
    grid.far = dense(far, 16.0, SEABED as f32);
    let (cx, cz) = n(fine, 4.0);
    let mut cover = CoverGrid {
        cells: Lattice::new(fine[0], fine[2], 4.0, cx, cz, m7_scene::format::COVER_TILE),
        far: Dense::default(),
    };
    cover.far = dense(
        [far[0] + 16.0, far[1] - 16.0, far[2] + 16.0, far[3] - 16.0],
        32.0,
        m7_scene::format::Cover::Sea as u8 as f32,
    );
    let panorama = dense(pano, 60.0, SEABED as f32);
    let water = Dense {
        h: vec![0.0; panorama.h.len()],
        ..panorama.clone()
    };
    // (the tangent `f` is of: a level-5 cell's frame, `world_bake::in_cell_frame`)
    let t = m7_scene::geo::Tangent::of_cell(m7_scene::s2cell::Cell::of_xyz(
        f.p0,
        m7_scene::geo::FRAME_LEVEL,
    ));
    debug_assert!(m7_scene::s2frame::S2Frame::of(&t) == *f);
    let scene = m7_scene::Scene {
        name: "lot".into(),
        title: "The lot at sea".into(),
        attribution: Vec::new(),
        notes: vec![format!("the sea at {SEA_LEVEL} m over a seabed at {SEABED} m (ESTIMATE); the lot on a deck {DECK_HEIGHT} m above it")],
        drawing: m7_scene::format::DRAWING_TOWN,
        zone: 33,
        origin_utm: [0.0, 0.0],
        origin_latlon: [t.lat0, t.lon0],
        start: [0.0; 3],
        sea_level: SEA_LEVEL,
        waters: Vec::new(),
        water,
        grid,
        cover,
        roads: Vec::new(),
        rails: Vec::new(),
        barriers: Vec::new(),
        railway: Vec::new(),
        minor: Vec::new(),
        trees: Vec::new(),
        structures: Vec::new(),
        patches: Vec::new(),
        islands: Vec::new(),
        paint: Vec::new(),
        buildings: Vec::new(),
        walls: Vec::new(),
        props: Vec::new(),
        scenery: Vec::new(),
        bridge_groups: Vec::new(),
        places,
        panorama,
        rough: RoughSpec::default(),
        world: WorldExt { frame: Some(FrameRec { lat0: t.lat0, lon0: t.lon0, ne: t.ne, nn: t.nn, p0: f.p0, ex: f.ex, ez: f.ez }), ..Default::default() },
    };
    let scene = m7_scene::Scene::from_bytes(&scene.to_bytes()).expect("a scene written reads back");
    let mut heights = world::bare_scene(&scene, "lot.heights");
    heights.grid = scene.grid.clone();
    heights.panorama = scene.panorama.clone();
    let heights =
        m7_scene::Scene::from_bytes(&heights.to_bytes()).expect("a scene written reads back");
    let terrain = Arc::new(m7_scene::SceneTerrain::new(&scene));
    (
        crate::scene::RoadScene {
            scene: scene.into(),
            terrain,
            path: std::path::PathBuf::new(),
            file: Default::default(),
        },
        heights,
    )
}

/// `7m --bake-lot --bake-out DIR`: the platform's brick into `DIR/v11/`, a pack of its own
/// with a region named `lot`. Its content is this program's alone. A folder that holds
/// anything already is refused: writing there could write its bricks of the map again.
#[cfg(not(target_arch = "wasm32"))]
pub fn bake(out: &str) -> Result<String, String> {
    let root = std::path::Path::new(out).join(m7_scene::bricks::FOLDER);
    if std::fs::read_dir(&root).is_ok_and(|mut d| d.next().is_some()) {
        return Err(format!("{}: holds files already: the lot's platform is written into a folder of its own", root.display()));
    }
    bake_in(&root, &frame(), LOT.to_string())
}

/// The platform into a folder that may hold (made-up) bricks, as the packs in use have it:
/// in the frame the folder has for its level-5 cell (`frame_for`).
#[cfg(test)]
fn bake_beside(out: &str) -> Result<String, String> {
    let root = std::path::Path::new(out).join(m7_scene::bricks::FOLDER);
    let (f, name) = frame_for(&root)?;
    bake_in(&root, &f, name)
}

/// `bake` into version folder `root`, in frame `f`, its headers naming the region `name`.
#[cfg(not(target_arch = "wasm32"))]
pub fn bake_in(
    root: &std::path::Path,
    f: &m7_scene::s2frame::S2Frame,
    name: String,
) -> Result<String, String> {
    let (b, at) = (brick(), placement_in(f));
    let (road, heights) = sea(f, b, places(at));
    let extra = crate::world_bricks::Extra {
        sections: sections(at, Between::default())
            .into_iter()
            .map(|(t, s)| (b, t, s))
            .collect(),
        name: Some(name),
    };
    let said = crate::world_bricks::bake_road_with(&road, &heights, f, root, Some(&[b]), &extra)?;
    Ok(format!(
        "the lot's platform, brick {} (offset {:?}, lift {DECK_HEIGHT} m):\n{said}",
        b.token(),
        at.offset
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::layout::Layout;
    use crate::lot_guard_tests as g;
    use m7_physics::Terrain;
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    #[test]
    fn lot_brick_is_where_the_design_says() {
        assert_eq!(brick().token(), "477d1ac");
        let at = placement();
        // (whole metres at the deck's middle)
        let mid = [at.offset[0] + DECK_CENTRE[0], at.offset[1] + DECK_CENTRE[1]];
        assert!(mid.iter().all(|v| v.fract() == 0.0), "{mid:?}");
        let d = at.box_to_frame(deck());
        assert_eq!(
            d,
            [
                at.offset[0] - 282.5,
                at.offset[0] + 527.5,
                at.offset[1] - 170.0,
                at.offset[1] + 250.0
            ]
        );
        // (the deck wholly in its brick)
        let f = frame();
        for p in [[d[0], d[2]], [d[1], d[2]], [d[0], d[3]], [d[1], d[3]]] {
            assert_eq!(
                f.cell(p[0], p[1], crate::world_bricks::BRICK_LEVEL),
                brick()
            );
        }
    }

    /// Today's lot by the guards' fixed values and hashes (`lot_guard_tests::not_todays`).
    fn golden(part: &str, have: g::Hash) {
        assert_eq!(g::not_todays(part, &have), None);
    }

    /// The sections read back to the same bytes, and their ground is today's lot to the
    /// bit (the guards' fixed hashes of the places and of the 0.5 m grid over the deck),
    /// their obstacles today's in their order; the props are today's cones in their order.
    #[test]
    fn lot_brick_sections_are_the_builders() {
        let at = placement();
        let s = sections(at, Between::Garden);
        let get = |t: &[u8; 4]| s.iter().find(|x| x.0 == *t).map(|x| x.1.clone());
        let pieces = shap_of(&get(&SHAP).unwrap()).unwrap();
        assert_eq!(shap_bytes(&pieces), get(&SHAP).unwrap());
        // (another layout version: refused, by its number)
        let mut other = get(&SHAP).unwrap();
        other[0] = SHAP_VERSION + 1;
        let e = shap_of(&other).unwrap_err();
        assert!(e.contains("layout version 2"), "{e}");
        let (a, obs) = obst_of(&get(&OBST).unwrap()).unwrap();
        assert_eq!((a, obst_bytes(a, &obs)), (at, get(&OBST).unwrap()));
        assert_eq!(s.len(), 2);
        let lot = Layout::parking_lot();
        let p = &pieces[0];
        assert_eq!(
            (
                pieces.len(),
                p.at,
                p.outline,
                p.between,
                p.base,
                p.name.as_str()
            ),
            (1, at, deck(), Between::Garden, 0.0, LOT)
        );
        assert_eq!(
            shap_of(&get(&SHAP).unwrap()).unwrap()[0].between,
            Between::Garden
        );
        assert_eq!(Between::default(), Between::Bare);
        let t = p.terrain();
        golden("places", g::places(&t));
        golden("ground", g::ground(&t));
        let l = Layout {
            obstacles: obs,
            ..Default::default()
        };
        golden("obstacles", g::obstacles(&l));
        // The props: the lot's cones, in its order, placed, the lot's 23 out.
        let none = Placement {
            offset: [0.0, 0.0],
            lift: 0.0,
        };
        let cones = props(none);
        let l = Layout {
            cones: cones.iter().map(|c| c.at).collect(),
            lot_cones: lot.lot_cones,
            slalom_cones: lot.slalom_cones,
            ..Default::default()
        };
        golden("cones", g::cones(&l));
        assert!(cones
            .iter()
            .enumerate()
            .all(|(i, c)| c.out == (i < lot.lot_cones)
                && c.bounds == crate::layout::place_bounds(c.at)));
        assert!(props(at)
            .iter()
            .zip(&cones)
            .all(|(p, c)| p.at == at.to_frame(c.at)
                && p.bounds == at.box_to_frame(c.bounds)
                && p.out == c.out));
        // (damaged: an error, never a panic)
        for t in [SHAP, OBST] {
            let b = get(&t).unwrap();
            for cut in [0, 7, b.len() / 2, b.len() - 1] {
                let r = if t == SHAP {
                    shap_of(&b[..cut]).err()
                } else {
                    obst_of(&b[..cut]).err()
                };
                assert!(r.is_some(), "{} cut at {cut}", String::from_utf8_lossy(&t));
            }
        }
    }

    /// The platform's pack, baked once for the tests (`7m --bake-lot`'s own path) into a
    /// folder of its own: its version folder.
    pub(crate) fn baked() -> &'static Path {
        static DIR: OnceLock<PathBuf> = OnceLock::new();
        DIR.get_or_init(|| {
            let d = std::env::temp_dir().join(format!("m7-lot-brick-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            let t0 = std::time::Instant::now();
            let said = bake(d.to_str().unwrap()).expect("the lot's brick baked");
            println!("{said}\nbaked in {:.1} s", t0.elapsed().as_secs_f64());
            d.join(m7_scene::bricks::FOLDER)
        })
    }

    #[test]
    fn the_platform_is_not_written_into_a_folder_of_bricks() {
        let d = crate::world_bricks::tests::scratch("lot-alone");
        let root = d.join(m7_scene::bricks::FOLDER);
        std::fs::create_dir_all(&root).unwrap();
        made_up_beside_the_deck(&root);
        let index = || std::fs::read(root.join(m7_scene::bricks::INDEX)).unwrap();
        let before = index();
        assert!(bake(d.to_str().unwrap()).unwrap_err().contains("a folder of its own"));
        assert_eq!(index(), before);
        // (nor where the index is lost)
        std::fs::remove_file(root.join(m7_scene::bricks::INDEX)).unwrap();
        assert!(bake(d.to_str().unwrap()).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The frame of level-5 cell 4784, which the real pack's Busa region has for the bricks
    /// it holds in the lot's cell 477c: the frame the lot joins there (`frame_for`).
    pub(crate) fn joined_frame() -> m7_scene::s2frame::S2Frame {
        let c = m7_scene::s2cell::Cell::from_token("4784").unwrap();
        m7_scene::s2frame::S2Frame::of(&m7_scene::geo::Tangent::of_cell(c))
    }

    /// The platform baked once in `joined_frame` (`bake_in`), into a folder of its own: its
    /// version folder.
    pub(crate) fn joined() -> &'static Path {
        static DIR: OnceLock<PathBuf> = OnceLock::new();
        DIR.get_or_init(|| {
            let d = std::env::temp_dir().join(format!("m7-lot-joined-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            let root = d.join(m7_scene::bricks::FOLDER);
            let said = bake_in(&root, &joined_frame(), LOT.into()).expect("the lot's brick baked");
            println!("{said}");
            root
        })
    }

    /// The deck in the frame it joins in the real pack (`joined_frame`) against its own: how
    /// far it lies from that frame's origin, and its ground the same to the bit at every
    /// point of a 0.5 m grid (heights above the geoid in either frame: level, no curve),
    /// and so its corners and middle at the deck's height.
    #[test]
    fn lot_brick_in_a_joined_frame_is_the_same_deck() {
        let (a, b) = (placement(), placement_in(&joined_frame()));
        let far = |p: Placement| {
            let m = p.to_frame(DECK_CENTRE);
            m[0].hypot(m[1])
        };
        let ulp = |v: f64| f64::from_bits(v.abs().to_bits() + 1) - v.abs();
        let mb = b.to_frame(DECK_CENTRE);
        println!(
            "deck's middle {:.0} m from its own frame's origin, {:.0} m from the joined frame's \
             (offset {:?}); an f64 step there {:.1e} m",
            far(a),
            far(b),
            b.offset,
            ulp(mb[0]).max(ulp(mb[1]))
        );
        assert!(far(b) > far(a), "the joined frame's origin further off");
        let open = |root: &Path| crate::world_store::World::open(root, None).unwrap();
        let (wa, wb) = (open(baked()), open(joined()));
        let h = |w: &crate::world_store::World, at: Placement, p: [f64; 2]| {
            let q = at.to_frame(p);
            w.terrain.height(q[0], q[1])
        };
        let d = deck();
        let inset = 1.0;
        for p in [
            [d[0] + inset, d[2] + inset],
            [d[1] - inset, d[2] + inset],
            [d[0] + inset, d[3] - inset],
            [d[1] - inset, d[3] - inset],
            DECK_CENTRE,
        ] {
            let (ha, hb) = (h(&wa, a, p), h(&wb, b, p));
            println!("deck at {p:?}: {ha:.6} m in its own frame, {hb:.6} m joined");
            assert_eq!(ha.to_bits(), hb.to_bits(), "{p:?}");
        }
        let (mut n, mut lo, mut hi) = (0, f64::INFINITY, f64::NEG_INFINITY);
        let mut z = d[2];
        while z <= d[3] {
            let mut x = d[0];
            while x <= d[1] {
                let (ha, hb) = (h(&wa, a, [x, z]), h(&wb, b, [x, z]));
                assert_eq!(ha.to_bits(), hb.to_bits(), "at {x}, {z}");
                lo = lo.min(hb);
                hi = hi.max(hb);
                n += 1;
                x += 0.5;
            }
            z += 0.5;
        }
        println!("{n} points of the deck the same to the bit; heights {lo:.3} to {hi:.3} m");
    }

    /// What the ground shows between the places is not felt: with `between` at either
    /// value the piece's ground and places are the lot's to the bit, and the obstacles
    /// written are the same.
    #[test]
    fn lot_brick_between_is_not_felt() {
        let at = placement();
        for between in [Between::Bare, Between::Garden] {
            let s = sections(at, between);
            let get = |t: &[u8; 4]| s.iter().find(|x| x.0 == *t).map(|x| x.1.clone()).unwrap();
            let p = shap_of(&get(&SHAP)).unwrap().remove(0);
            assert_eq!(p.between, between);
            let t = p.terrain();
            golden("places", g::places(&t));
            golden("ground", g::ground(&t));
            let (_, obs) = obst_of(&get(&OBST)).unwrap();
            let l = Layout {
                obstacles: obs,
                ..Default::default()
            };
            golden("obstacles", g::obstacles(&l));
        }
    }

    /// The brick written carries the builders' sections, byte for byte.
    #[test]
    fn lot_brick_bake_writes_the_builders_sections() {
        let b = crate::world_bricks::Bricks::open_uncached(baked()).unwrap();
        assert_eq!(b.area, "lot");
        let o = b
            .object(m7_scene::bricks::Kind::Brick, brick())
            .unwrap()
            .expect("the platform's brick");
        for (t, s) in sections(placement(), Between::default()) {
            assert!(
                o.get(&t).is_some_and(|x| x == &s[..]),
                "{}",
                String::from_utf8_lossy(&t)
            );
        }
    }

    /// The world scene on the platform's pack: ground to the bit on a 0.5 m grid over the
    /// deck against the lot's at the same point in its own metres (raised by the deck),
    /// the sea's beyond it; the lot's obstacles once, in one block, in their order (a pump
    /// again adds none); its cones, the lot's out.
    #[test]
    fn lot_brick_world_gives_the_lot() {
        let w = crate::world_store::World::open(baked(), None).unwrap();
        assert_eq!(w.area, "lot");
        let at = placement();
        let lot = Layout::parking_lot();
        let t = lot.terrain();
        let d = deck();
        let (step, lift) = (0.5, DECK_HEIGHT);
        let (nx, nz) = (
            ((d[1] - d[0]) / step) as usize,
            ((d[3] - d[2]) / step) as usize,
        );
        let mut wrong = Vec::new();
        for k in 0..=nz {
            for i in 0..=nx {
                let q = [d[0] + i as f64 * step, d[2] + k as f64 * step];
                let p = at.to_frame(q);
                let own = [p[0] - at.offset[0], p[1] - at.offset[1]];
                let wt = &*w.terrain;
                let mut same = wt.height(p[0], p[1]).to_bits()
                    == (t.height(own[0], own[1]) + lift).to_bits()
                    && wt.mu_scale(p[0], p[1]).to_bits() == t.mu_scale(own[0], own[1]).to_bits();
                for y in [0.0, 0.5, -0.5, 10.0] {
                    same &= wt.height_near(p[0], p[1], y + lift).to_bits()
                        == (t.height_near(own[0], own[1], y) + lift).to_bits();
                    same &= wt.mu_near(p[0], p[1], y + lift).to_bits()
                        == t.mu_near(own[0], own[1], y).to_bits();
                    same &= format!("{:?}", wt.ground_near(p[0], p[1], y + lift))
                        == format!("{:?}", t.ground_near(own[0], own[1], y));
                }
                if i < nx && k < nz {
                    let e = at.to_frame([q[0] + step, q[1] + step]);
                    let o2 = [e[0] - at.offset[0], e[1] - at.offset[1]];
                    same &= wt.flat_region(p[0], e[0], p[1], e[1])
                        == t.flat_region(own[0], o2[0], own[1], o2[1])
                            .map(|h| h + lift);
                }
                if !same && wrong.len() < 10 {
                    wrong.push(q);
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "the brick's ground differs from the lot's at {wrong:?}"
        );
        // (off the deck: the seabed, no flat region over the edge)
        let e = at.to_frame([d[1] + 20.0, 40.0]);
        let h = w.terrain.height(e[0], e[1]);
        println!("off the deck: ground at {h} m");
        assert!((h - SEABED).abs() < 1e-9, "{h}");
        let c = at.to_frame([d[1] - 1.0, 40.0]);
        assert_eq!(
            w.terrain.flat_region(c[0], c[0] + 2.0, c[1], c[1] + 1.0),
            None
        );
        // Obstacles: one block, in order, placed.
        let mut layout = w.layout();
        let want: Vec<_> = lot
            .obstacles
            .iter()
            .map(|o| crate::world_store::bits(&placed_obstacle(at, o)))
            .collect();
        let got: Vec<_> = layout
            .obstacles
            .iter()
            .map(crate::world_store::bits)
            .collect();
        let first = got
            .iter()
            .position(|b| *b == want[0])
            .expect("the lot's first obstacle");
        assert_eq!(&got[first..first + want.len()], &want[..]);
        let n = layout.obstacles.len();
        for _ in 0..20 {
            w.pump(at.to_frame(lot.spawn.0), &mut layout);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(layout.obstacles.len(), n, "a pump again adds no obstacles");
        // Cones: the lot's 23 and the yard's 33, the lot's out, each kept in its place.
        assert_eq!(layout.cones.len(), lot.cones.len());
        assert_eq!(lot.cones.len(), 56);
        for (i, &c) in lot.cones.iter().enumerate() {
            assert_eq!(layout.cones[i], at.to_frame(c));
            assert_eq!(
                layout.placed_cones[i],
                (at.box_to_frame(crate::layout::place_bounds(c)), i < 23)
            );
        }
        assert_eq!(lot.lot_cones, 23);
    }

    /// A simulation in the world `w`, the car at its start.
    fn world_sim(w: &Arc<crate::world_store::World>) -> crate::sim::Sim {
        let mut sim = crate::sim::Sim::new();
        sim.layout = w.layout();
        sim.terrain = w.terrain.clone();
        sim.scene = crate::scene::SceneId::World;
        sim.world = Some(w.clone());
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        sim
    }

    /// Steps until the car is put where it was sent (the ground there read).
    fn settle(sim: &mut crate::sim::Sim) {
        let raw = crate::controls::shaping::RawInput::default();
        let t0 = std::time::Instant::now();
        while sim.world_place.is_some() && t0.elapsed().as_secs_f64() < 5.0 {
            sim.advance(1.0 / 60.0, &raw);
        }
        assert!(sim.world_place.is_none(), "not put in 5 s");
    }

    /// The car's (x, y, z).
    fn car_at(sim: &crate::sim::Sim) -> [f64; 3] {
        let c = sim.cars[0].car.chassis_pose().translation;
        [c.x, c.y, c.z]
    }

    /// The car put on the seabed beside the deck, then back to the start
    /// (`Function::BackToStart`, `Sim::reset_to_start`): back at `want` (the frame's x, z)
    /// on the deck.
    fn seabed_and_back(sim: &mut crate::sim::Sim, want: [f64; 2], what: &str) {
        seabed_and_back_at(sim, placement(), want, what)
    }

    /// `seabed_and_back` beside the deck placed at `at`.
    fn seabed_and_back_at(sim: &mut crate::sim::Sim, at: Placement, want: [f64; 2], what: &str) {
        let off = at.to_frame([deck()[1] + 30.0, 40.0]);
        sim.teleport(0, off, 0.0);
        settle(sim);
        let raw = crate::controls::shaping::RawInput::default();
        for _ in 0..60 {
            sim.advance(1.0 / 60.0, &raw);
        }
        let low = car_at(sim);
        assert!(low[1] < SEA_LEVEL, "{what}: not on the seabed: {low:?}, {:?}", sim.world_said);
        sim.reset_to_start(0);
        settle(sim);
        let c = car_at(sim);
        let d = (c[0] - want[0]).hypot(c[2] - want[1]);
        println!(
            "{what}: from the seabed at {:.1} m back to the start {d:.4} m off, at {:.2} m",
            low[1], c[1]
        );
        assert!(
            d < 1e-3 && c[1] > DECK_HEIGHT - 1.0,
            "{what}: back at {c:?}, {d} m from {want:?}"
        );
    }

    /// The places list: `lot` at the spawn (a stop of G's) and the 50 named starts (not
    /// stops); `--at` each start on the bricks puts the car within 1 mm of the lot's start
    /// placed in the frame.
    #[test]
    fn lot_brick_places_and_starts() {
        let w = Arc::new(crate::world_store::World::open(baked(), None).unwrap());
        let list = crate::scene::places(&w).expect("the places listed");
        let lot = Layout::parking_lot();
        assert_eq!(lot.starts.len(), 50);
        let named = |n: &str| list.iter().find(|p| p.name == n).cloned();
        let home = named("lot").expect("lot listed");
        assert!(home.stop && home.kind == "lot");
        for (n, _, _) in &lot.starts {
            let p = named(n).unwrap_or_else(|| panic!("{n} not listed"));
            assert!(!p.stop && p.kind == "lot-start", "{n}");
        }
        let stops = crate::scene::stops(&w).unwrap();
        assert!(
            stops.iter().any(|p| p.name == "lot")
                && stops
                    .iter()
                    .all(|p| p.name == "lot" || p.kind == "challenge")
        );
        let at = placement();
        let mut sim = world_sim(&w);
        let mut far = Vec::new();
        for (n, p, yaw) in
            std::iter::once(&("lot".to_string(), lot.spawn.0, lot.spawn.1)).chain(&lot.starts)
        {
            sim.set_start(0, n)
                .unwrap_or_else(|e| panic!("--at {n}: {e}"));
            let raw = crate::controls::shaping::RawInput::default();
            let t0 = std::time::Instant::now();
            while sim.world_place.is_some() && t0.elapsed().as_secs_f64() < 5.0 {
                sim.advance(1.0 / 60.0, &raw);
            }
            let q = at.to_frame(*p);
            let pose = sim.cars[0].car.chassis_pose();
            let c = pose.translation;
            let f = pose.rotation * m7_physics::nalgebra::Vector3::x();
            let d = (c.x - q[0]).hypot(c.z - q[1]);
            let dy = ((-f.z).atan2(f.x) - yaw + std::f64::consts::PI)
                .rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI;
            if d > 1e-3 || dy.abs() > 1e-3 {
                far.push(format!("{n}: {d:.4} m, {dy:.5} rad"));
            }
        }
        assert!(far.is_empty(), "{far:?}");
        // Back to the start from the seabed, after `--at`.
        sim.set_start(0, "gravel").unwrap();
        settle(&mut sim);
        let gravel = lot.starts.iter().find(|s| s.0 == "gravel").unwrap();
        seabed_and_back(&mut sim, at.to_frame(gravel.1), "after --at gravel");
        // The feel and sound on the deck (`Sim::lot_here`): the lot's at the same point in
        // its own metres, at every start and on a 5 m grid over the deck.
        let lot_sim = crate::sim::Sim::new();
        let d = deck();
        let mut points: Vec<[f64; 2]> = lot.starts.iter().map(|s| s.1).collect();
        for k in 0..=((d[3] - d[2]) / 5.0) as usize {
            for i in 0..=((d[1] - d[0]) / 5.0) as usize {
                points.push([d[0] + 5.0 * i as f64, d[2] + 5.0 * k as f64]);
            }
        }
        let mut differ = Vec::new();
        let mut kinds = std::collections::BTreeSet::new();
        for q in points {
            let p = at.to_frame(q);
            // (the point back in the lot's metres, as the deck's ground takes it)
            let own = sim.lot_here(p[0], p[1]).expect("on the lot's piece");
            assert!(
                (own[0] - q[0]).abs() < 1e-9 && (own[1] - q[1]).abs() < 1e-9,
                "{q:?}: {own:?}"
            );
            let (a, b) = (
                crate::feel::at(&sim, p[0], p[1], DECK_HEIGHT),
                crate::feel::at(&lot_sim, own[0], own[1], 0.0),
            );
            kinds.insert(format!("{b:?}"));
            if format!("{a:?}") != format!("{b:?}") && differ.len() < 10 {
                differ.push(format!("{q:?}: {a:?} on the deck, {b:?} in the lot"));
            }
        }
        println!("feels met on the deck: {kinds:?}");
        assert!(differ.is_empty(), "{differ:?}");
        assert!(kinds.len() > 2, "{kinds:?}");
    }

    /// G in a folder of a made-up area and the lot: the made-up area keeps its name, the lot
    /// is its own (`lot`), and G reaches the lot from the made-up place.
    #[test]
    fn a_region_with_the_lot_s_brick_but_no_lot_is_not_the_lot_s() {
        let d = crate::world_bricks::tests::scratch("lot-bare");
        let root = d.join(m7_scene::bricks::FOLDER);
        let t = m7_scene::geo::Tangent::of_cell(brick().parent(m7_scene::geo::FRAME_LEVEL));
        let at = placement().to_frame(DECK_CENTRE);
        let road = (at, [1.0, 0.0], 600.0);
        let (road, heights, f) =
            crate::world_bricks::tests::made_up_area(t, at, 1500.0, false, road);
        crate::world_bricks::bake_road(&road, &heights, &f, &root, None).unwrap();
        let w = crate::world_store::World::open(&root, None).unwrap();
        assert!(w.area_of(brick()).is_some(), "the brick is there");
        assert_eq!(region(&w), None);
        let w = crate::world_store::World::open(baked(), None).unwrap();
        assert_eq!(region(&w), Some(w.area.clone()), "the lot's own pack");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A place refused after its region was opened: the car's old place means nothing in the
    /// new metres, so it goes to that region's start. The reset key while the car waits for
    /// ground does nothing, until the wait has gone on for `world_give_up`: then it takes
    /// the car back to where it stood, or to the region's start where that was left.
    #[test]
    fn a_car_between_two_regions_ends_at_the_new_one_s_start() {
        let d = crate::world_bricks::tests::scratch("lot-refused");
        let root = d.join(m7_scene::bricks::FOLDER);
        let t = m7_scene::geo::Tangent::cells(45.885, 10.842);
        let road = ([0.0, 0.0], [1.0, 0.0], 600.0);
        let (road, heights, f) =
            crate::world_bricks::tests::made_up_area(t, [0.0, 0.0], 1500.0, false, road);
        crate::world_bricks::bake_road(&road, &heights, &f, &root, None).unwrap();
        let alone = crate::world_bricks::Bricks::open_uncached(&root).unwrap().area;
        bake_beside(d.to_str().unwrap()).unwrap();
        let w = Arc::new(crate::world_store::World::open(&root, Some(&alone)).unwrap());
        assert_eq!(region(&w).as_deref(), Some(LOT), "asked from another region");
        let sent = || {
            let mut sim = world_sim(&w);
            sim.reset_to_start(0);
            settle(&mut sim);
            sim.set_world_area(LOT).unwrap();
            sim
        };
        let at_start = |sim: &crate::sim::Sim, what: &str| {
            let (p, s) = (car_at(sim), sim.layout.spawn.0);
            assert!((p[0] - s[0]).hypot(p[2] - s[1]) < 3.0, "{what}: at {p:?}, not {s:?}");
        };
        // No brick there.
        let mut sim = sent();
        let far = placement().to_frame([60_000.0, 0.0]);
        assert!(sim.put_in_box(0, far, 0.0).is_err());
        settle(&mut sim);
        at_start(&sim, "refused at once");
        // The reset key while it waits.
        let mut sim = sent();
        let deck = placement().to_frame(DECK_CENTRE);
        sim.world_place = None;
        let since = bevy::platform::time::Instant::now();
        let goal = crate::sim::Goal::At { p: deck, yaw: Some(0.0), put: crate::cli::Where::Free };
        sim.world_left = true;
        sim.world_place = Some(("deck".into(), goal, since));
        sim.reset_in_place(0);
        assert_eq!(sim.world_place.as_ref().map(|w| w.0.as_str()), Some("deck"));
        sim.world_give_up = -1.0;
        sim.reset_in_place(0);
        assert!(sim.world_place.as_ref().is_none_or(|w| w.0 != "deck"), "still waiting");
        settle(&mut sim);
        at_start(&sim, "given up");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn lot_brick_g_reaches_the_lot_beside_an_area() {
        let d = crate::world_bricks::tests::scratch("lot-beside");
        let root = d.join(m7_scene::bricks::FOLDER);
        let t = m7_scene::geo::Tangent::cells(45.885, 10.842);
        let (road, heights, f) = crate::world_bricks::tests::made_up_area(
            t,
            [0.0, 0.0],
            1500.0,
            false,
            ([0.0, 0.0], [1.0, 0.0], 600.0),
        );
        crate::world_bricks::bake_road(&road, &heights, &f, &root, None).unwrap();
        let alone = crate::world_bricks::Bricks::open_uncached(&root)
            .unwrap()
            .area;
        bake_beside(d.to_str().unwrap()).unwrap();
        let regions = crate::world_bricks::Bricks::regions_uncached(&root).unwrap();
        let names: Vec<&str> = regions.iter().map(|b| b.area.as_str()).collect();
        assert!(
            names.contains(&alone.as_str()) && names.contains(&"lot") && names.len() == 2,
            "{names:?} (alone: {alone})"
        );
        let w = Arc::new(crate::world_store::World::open(&root, Some(&alone)).unwrap());
        let mut sim = world_sim(&w);
        sim.reset_to_start(0);
        let mut seen = Vec::new();
        for _ in 0..4 {
            match crate::globe_jump::next_place(&mut sim) {
                Some(Ok(n)) => seen.push(n),
                other => panic!("G: {other:?}"),
            }
            if seen.last().is_some_and(|n| n == "lot") {
                break;
            }
        }
        assert!(seen.iter().any(|n| n == "lot"), "G went to {seen:?}");
        assert_eq!(sim.world.as_ref().unwrap().area, "lot");
        // Back to the start from the seabed, after arriving by G (its place the car's start).
        settle(&mut sim);
        assert!(sim.cars[0].start_at.is_some());
        let lot = Layout::parking_lot();
        seabed_and_back(
            &mut sim,
            placement().to_frame(lot.spawn.0),
            "after G to lot",
        );
        // (kept with M7_KEEP_LOT_BESIDE set: a folder for a picture run with G)
        if std::env::var_os("M7_KEEP_LOT_BESIDE").is_some() {
            println!("kept: {}", root.display());
        } else {
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    /// A made-up area baked into version folder `root` as the real pack's Busa lies beside
    /// the lot: in cell 4784, 2 km from where the line from its middle to the deck enters
    /// 477c, its start in 4784 and its far field reaching into 477c, so the region has a
    /// directory for each and the deck is read through the second. Its place is a start,
    /// named as a map's places are (the region's start, the first by name, stays its own,
    /// as the Busa's does beside the lot's lower-case starts). Returns its start.
    fn made_up_beside_the_deck(root: &Path) -> [f64; 2] {
        let c = m7_scene::s2cell::Cell::from_token("4784").unwrap();
        let t = m7_scene::geo::Tangent::of_cell(c);
        let jf = joined_frame();
        let at = placement_in(&jf);
        let list = brick().parent(m7_scene::bricks::LIST_LEVEL);
        let deck_mid = at.to_frame(DECK_CENTRE);
        let along = |k: f64| [deck_mid[0] * k, deck_mid[1] * k];
        let lev = m7_scene::bricks::LIST_LEVEL;
        let (mut a0, mut a1) = (0.0, 1.0);
        for _ in 0..60 {
            let m = 0.5 * (a0 + a1);
            let q = along(m);
            if jf.cell(q[0], q[1], lev) == c {
                a0 = m;
            } else {
                a1 = m;
            }
        }
        let near = along(a0 - 2000.0 / deck_mid[0].hypot(deck_mid[1]));
        assert_eq!(jf.cell(near[0], near[1], lev), c);
        let q = along(a1);
        assert_eq!(
            jf.cell(q[0], q[1], lev),
            list,
            "the line goes from 4784 into 477c"
        );
        let (mut road, heights, f) = crate::world_bricks::tests::made_up_area(
            t,
            near,
            1500.0,
            false,
            (near, [1.0, 0.0], 600.0),
        );
        assert_eq!(f, jf);
        let place = &mut Arc::make_mut(&mut road.scene).places[0];
        place.name = "Made-up Town".into();
        place.start = Some([near[0], near[1], 0.0]);
        crate::world_bricks::bake_road(&road, &heights, &f, root, None).unwrap();
        near
    }

    /// The real pack's case: a made-up area in the frame of another level-5 cell (4784's,
    /// as the Busa's) holds bricks in the lot's cell 477c. The lot then joins that area's
    /// frame (`frame_for`): one region, its name kept, the lot among its places, and G
    /// from the made-up place reaches the deck; back to the start from the seabed there.
    #[test]
    fn lot_brick_g_reaches_the_lot_in_an_area_s_frame() {
        let d = crate::world_bricks::tests::scratch("lot-joined");
        let root = d.join(m7_scene::bricks::FOLDER);
        let c = m7_scene::s2cell::Cell::from_token("4784").unwrap();
        let jf = joined_frame();
        let at = placement_in(&jf);
        let list = brick().parent(m7_scene::bricks::LIST_LEVEL);
        made_up_beside_the_deck(&root);
        let first = crate::world_bricks::Bricks::open_uncached(&root).unwrap();
        assert!(
            first.cells.contains(&c) && first.cells.contains(&list),
            "the made-up area in 4784 and 477c: {:?}",
            first.cells.iter().map(|c| c.token()).collect::<Vec<_>>()
        );
        let alone = first.area.clone();
        // (its frame, and the name its headers give it: none, so the folder's first region
        // is the area `world`)
        assert_eq!(frame_for(&root).unwrap(), (jf, String::new()));
        bake_beside(d.to_str().unwrap()).unwrap();
        let regions = crate::world_bricks::Bricks::regions_uncached(&root).unwrap();
        let names: Vec<&str> = regions.iter().map(|b| b.area.as_str()).collect();
        assert_eq!(names, [alone.as_str()], "one region, its name kept");
        assert!(regions[0].cells.contains(&list));
        let dirs = regions[0].directories();
        let cells: Vec<String> = dirs
            .iter()
            .filter_map(|d| d.world.tile.as_ref())
            .map(|t| {
                m7_scene::s2cell::Cell {
                    face: t.face,
                    level: t.level,
                    i: t.i,
                    j: t.j,
                }
                .token()
            })
            .collect();
        assert_eq!(
            cells,
            ["4784", "477c"],
            "a directory for each level-5 cell, the start's first"
        );
        let lot_places = regions[0]
            .places
            .iter()
            .flat_map(|(_, l)| l.places(&[]))
            .filter(|p| p.name == LOT)
            .count();
        assert_eq!(lot_places, 1, "the lot among the region's places");
        let w = Arc::new(crate::world_store::World::open(&root, Some(&alone)).unwrap());
        let mut sim = world_sim(&w);
        sim.reset_to_start(0);
        let mut seen = Vec::new();
        for _ in 0..4 {
            match crate::globe_jump::next_place(&mut sim) {
                Some(Ok(n)) => seen.push(n),
                other => panic!("G: {other:?}"),
            }
            if seen.last().is_some_and(|n| n == LOT) {
                break;
            }
        }
        assert_eq!(
            seen.last().map(String::as_str),
            Some(LOT),
            "G went to {seen:?}"
        );
        assert_eq!(sim.world.as_ref().unwrap().area, alone);
        settle(&mut sim);
        let lot = Layout::parking_lot();
        let spawn = at.to_frame(lot.spawn.0);
        let c = car_at(&sim);
        assert!(
            (c[0] - spawn[0]).hypot(c[2] - spawn[1]) < 1e-3 && c[1] > DECK_HEIGHT - 1.0,
            "G put the car at {c:?}, the lot's spawn at {spawn:?}"
        );
        assert!(sim.lot_here(c[0], c[2]).is_some(), "on the deck's piece");
        assert_eq!(
            sim.route_readout(0),
            None,
            "no route readout of the region's roads"
        );
        seabed_and_back_at(&mut sim, at, spawn, "joined, after G to lot");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The sea is each far cell's own: the made-up area (inland, no sea) beside the deck at
    /// sea, with and without the lot baked into its folder, has the same sea everywhere on
    /// its ground (none, nor within the sea surface's reach) and the same directory's sea;
    /// the deck has its sea at `SEA_LEVEL`.
    #[test]
    fn lot_brick_keeps_its_sea_to_itself() {
        let (da, db) = (
            crate::world_bricks::tests::scratch("lot-sea-without"),
            crate::world_bricks::tests::scratch("lot-sea-with"),
        );
        let (ra, rb) = (
            da.join(m7_scene::bricks::FOLDER),
            db.join(m7_scene::bricks::FOLDER),
        );
        let near = made_up_beside_the_deck(&ra);
        std::fs::create_dir_all(&rb).unwrap();
        crate::world_bricks::tests::copy_dir(&ra, &rb);
        bake_beside(db.to_str().unwrap()).unwrap();
        let without = crate::world_store::World::open(&ra, None).unwrap();
        let with = crate::world_store::World::open(&rb, None).unwrap();
        assert_eq!(without.area, with.area, "one region, its name kept");
        assert_eq!(
            without.directory.sea_level.to_bits(),
            with.directory.sea_level.to_bits(),
            "the directory's sea"
        );
        assert!(!with.directory.has_sea(), "the area is inland");
        let deck = placement_in(&joined_frame()).to_frame(DECK_CENTRE);
        let apart = (deck[0] - near[0]).hypot(deck[1] - near[1]);
        assert!(
            apart > crate::world_view::SEA_REACH,
            "the deck {apart:.0} m from the area: within the sea surface's reach"
        );
        let mut n = 0;
        for i in -3..=3 {
            for k in -3..=3 {
                let p = [near[0] + 500.0 * i as f64, near[1] + 500.0 * k as f64];
                for reach in [0.0, crate::world_view::SEA_REACH] {
                    assert_eq!(
                        without.sea_within(p, reach),
                        with.sea_within(p, reach),
                        "the sea within {reach} m of {p:?}"
                    );
                    assert_eq!(with.sea_within(p, reach), None, "{p:?}, {reach} m");
                    n += 1;
                }
            }
        }
        assert_eq!(
            with.sea_within(deck, 0.0),
            Some(SEA_LEVEL),
            "the deck's sea"
        );
        assert_eq!(without.sea_within(deck, 0.0), None);
        println!("the sea the same at {n} points and reaches of the area");
        // (`--at` on the area's ground is not refused as out at sea; off the deck it is)
        let with = Arc::new(with);
        let mut sim = world_sim(&with);
        assert_eq!(
            placed(&mut sim, &format!("{},{},0,free", near[0], near[1])),
            Ok(())
        );
        out_at_sea(
            &mut sim,
            placement_in(&joined_frame()),
            "joined into the area",
        );
        let _ = (std::fs::remove_dir_all(&da), std::fs::remove_dir_all(&db));
    }

    /// `--at` (`Sim::place`) car 0 at `at`: Ok once it is put down there, else why not.
    fn placed(sim: &mut crate::sim::Sim, at: &str) -> Result<(), String> {
        sim.place(0, at)?;
        settle(sim);
        match sim.world_said.take() {
            Some((e, _)) => Err(e),
            None => Ok(()),
        }
    }

    /// `--at` a point of the seabed 30 m off the deck placed at `at` is refused: out at
    /// sea, the seabed's depth down.
    fn out_at_sea(sim: &mut crate::sim::Sim, at: Placement, what: &str) {
        let off = at.to_frame([deck()[1] + 30.0, 40.0]);
        let e = placed(sim, &format!("{},{},0,free", off[0], off[1]))
            .expect_err(&format!("{what}: put down on the seabed"));
        let down = format!("out at sea, {:.0} m down", SEA_LEVEL - SEABED);
        assert!(e.contains(&down), "{what}: {e}");
    }

    /// The "out at sea" refusal on scene bricks, the platform baked alone and in the frame
    /// it joins.
    #[test]
    fn lot_brick_out_at_sea_is_refused() {
        for (root, at, what) in [
            (baked(), placement(), "alone"),
            (joined(), placement_in(&joined_frame()), "joined"),
        ] {
            let w = Arc::new(crate::world_store::World::open(root, None).unwrap());
            out_at_sea(&mut world_sim(&w), at, what);
        }
    }

    /// A dive from the globe to the deck's place (its latitude and longitude, as the globe
    /// gives it), from the made-up area it joins: the area found for the place is that
    /// region (the frame its level-5 cell has in the folder), the place comes out in its
    /// metres where the deck is, and once the ground round it is read the car is put down
    /// on the deck.
    #[test]
    fn lot_brick_a_globe_dive_lands_on_the_deck() {
        let d = crate::world_bricks::tests::scratch("lot-dive");
        let root = d.join(m7_scene::bricks::FOLDER);
        made_up_beside_the_deck(&root);
        bake_beside(d.to_str().unwrap()).unwrap();
        let w = Arc::new(crate::world_store::World::open(&root, None).unwrap());
        let at = placement_in(&joined_frame());
        let lot = Layout::parking_lot();
        let spawn = at.to_frame(lot.spawn.0);
        let latlon = m7_scene::s2cell::latlon_of_xyz(w.frame.xyz(spawn[0], spawn[1]));
        let (area, p) =
            crate::globe_jump::area_for(&w.areas, latlon).expect("an area for the deck");
        assert_eq!(area, w.area, "the deck is the region's");
        assert!(
            (p[0] - spawn[0]).hypot(p[1] - spawn[1]) < 0.01,
            "{p:?} for the deck's {spawn:?}"
        );
        let mut sim = world_sim(&w);
        sim.reset_to_start(0);
        settle(&mut sim);
        let p = crate::globe_jump::start(&mut sim, &root, latlon).expect("the dive asked for");
        let w = sim.world.clone().unwrap();
        // (the globe's own gate, Enter, and its list of the tiles on this disk)
        let l = crate::globe_world::list(&crate::globe_world::Folder(root.clone()));
        let g = crate::globe::GlobeTiles {
            cloud: l.tiles.clone(),
            disk: l.on_disk.clone(),
            fetches: false,
        };
        assert_eq!(
            crate::globe::can_drive_to(&g, w.frame.xyz(spawn[0], spawn[1])),
            Ok(()),
            "Enter on the deck"
        );
        let there = l.on_disk;
        let t0 = std::time::Instant::now();
        while !crate::globe_jump::ground_is_there(&w, &there, p) {
            w.pump(p, &mut sim.layout);
            assert!(
                t0.elapsed().as_secs_f64() < 30.0,
                "the deck's ground was not read"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // (as `globe_jump::land` puts it down: on a road within reach, else on the place)
        let q = match crate::globe_jump::landing(&w, p, None) {
            Some((q, yaw, level, _)) => {
                sim.teleport_level(0, q, yaw, level);
                q
            }
            None => {
                sim.set_start(0, &format!("{:.3},{:.3},0,free", p[0], p[1]))
                    .unwrap();
                p
            }
        };
        settle(&mut sim);
        let c = car_at(&sim);
        assert!(
            sim.lot_here(c[0], c[2]).is_some() && c[1] > DECK_HEIGHT - 1.0,
            "the dive put the car at {c:?} (asked {q:?}), not on the deck"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
