//! The world as the game reads it from its scene bricks: the folders `osm/` and `open/`, joined
//! cell by cell in memory (`world_folders`, `m7_scene::join`), and the pictures built from them
//! with the drawing's chunk builder.
//!
//! - **Bricks (level 11, `BRICK_LEVEL`)**: a cell's roads, houses and things and its 2 m ground.
//! - **Coarse cells (level 11)**: the 16 m far field, its land cover and the water round a cell,
//!   apart from the bricks, so that the middle view, which reaches 6 km, never reads the 2 m
//!   ground.
//! - **Coarse cells (level 9)**: the panorama, and a header: the sea's level and the places there.
//!
//! Each level-5 cell with ground is a region with a frame of its own (`Bricks`). Nothing in a
//! folder names a larger whole than a brick: each building, tree and road keeps its own number
//! (`world::building_key`, `world::tree_key`), and a brick places its own parked vehicles.
//!
//! The game cuts its level-13 felt tiles out of a brick read whole (`Bricks::full`,
//! `Bricks::tile_scene`: inside the brick the cut of the whole scene), builds their
//! level-15 pictures from them with the split chunk builder (`Bricks::chunks`), and
//! its middle and far views from the coarse cells (`Bricks::distant`). `World` (in
//! `world_store`) and `world_view` ask through `of`.

// (What the tools and the tests alone use is not in the web build.)
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::area_look::AreaLook;
use crate::road_view::{self, CHUNK};
use crate::scene::RoadScene;
use crate::world_bake::{self, CHUNK_LEVEL, FAR_CELL, FAR_LEVEL, MID_CELL, MID_LEVEL};
use m7_scene::bricks;
use m7_scene::lattice::Dense;
use m7_scene::picture::{Kind, MeshObject};
use m7_scene::s2cell::Cell;
use m7_scene::s2frame::S2Frame;
use m7_scene::world::{self, TILE_LEVEL};
use m7_scene::{Scene, SceneTerrain};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// The bricks' S2 level (about 4.5 km): 16 of the game's felt tiles (`world::TILE_LEVEL`)
/// each.
pub const BRICK_LEVEL: u8 = bricks::LEVEL;
/// The name `World` knows a folder of bricks by (the files name no larger whole than a
/// brick).
pub const AREA: &str = "world";

/// A brick's identity for the game's lists of children (its two objects' checksums; never
/// 0, which means none).
fn identity(a: u64, b: u64) -> u64 {
    (a ^ b.rotate_left(17)).max(1)
}

/// The coarse grids round a box (`Bricks::coarse_grids`).
#[derive(Default)]
struct Coarse {
    far: Dense,
    cover: Dense,
    water: Dense,
    waters: Vec<m7_scene::format::Water>,
}

/// How many felt tiles' pictures a run keeps, by geometry (estimate: the felt tiles whose
/// pictures are drawn round the car, about 3 by 3, at both geometries while the setting
/// changes, with room; each is asked for once per level-15 cell).
const CHUNKS_HELD: usize = 32;

/// How many bricks read whole a run keeps (the felt tiles round the car and the chunk
/// workers' come from two to four; estimate).
const FULL_HELD: usize = 6;

/// A brick read whole (`Bricks::full`).
pub struct Full {
    /// Its cut of the scene with its 2 m ground (a joined one with the coarse grids round it).
    pub scene: Arc<Scene>,
    /// A joined brick's terrain, for the drawing to take ([`Bricks::drawn`]).
    terrain: Mutex<Option<Arc<SceneTerrain>>>,
    pub look: crate::scenery_view::Look,
    pub parked: Vec<crate::parking::Parked>,
    /// Its exact ground and fixed obstacles, placed (`lot_brick`), if it carries them.
    pub placed: Option<crate::world_store::Brickwide>,
    /// The parts of landmarks whose foot lies in it (`landmarks`).
    pub landmarks: Vec<Arc<crate::landmarks::Standing>>,
}

/// How many bricks made ready to draw a run keeps (estimate: the brick under
/// the car and its neighbours as the car crosses a corner).
const DRAWN_HELD: usize = 4;

/// A brick made ready to draw (`Bricks::drawn`), with the 250 m squares of the chunk
/// builder built so far: each is built once, from the whole brick, and gives its pieces to
/// the felt tiles it meets as they are asked for.
pub struct Drawn {
    brick: Cell,
    road: RoadScene,
    sh: road_view::Shared,
    look: Arc<crate::scenery_view::Look>,
    /// Per square, level of cells, detail (whether the mid one) and look of the ground (`stamp`): the pieces of the brick's cells not yet taken, and the felt
    /// tiles that took theirs.
    squares: Mutex<HashMap<(i32, i32, u8, bool, u64), Arc<Mutex<Option<(world_bake::Pieces, BTreeSet<Cell>)>>>>>,
}

/// Tells the look a picture's ground was coloured with from another; 0 for none.
pub(crate) fn stamp(look: &Option<Arc<AreaLook>>) -> u64 {
    look.as_ref().map_or(0, |l| l.stamp())
}

impl Drawn {
    /// The 250 m squares of the chunk builder meeting box `bb`, row by row.
    fn squares_in(bb: [f64; 4]) -> impl Iterator<Item = (i32, i32)> {
        let n = |v: f64| (v / CHUNK).floor() as i32;
        (n(bb[2])..=n(bb[3])).flat_map(move |k| (n(bb[0])..=n(bb[1])).map(move |i| (i, k)))
    }

    /// The pieces of square (i, k), cut in cells of `level`: the brick's own cells only.
    fn square(&self, f: &S2Frame, face: u8, (i, k): (i32, i32), level: u8) -> world_bake::Pieces {
        let all = world_bake::chunk_pieces(&self.road, &self.sh, (i, k), f, face, level);
        all.into_iter().filter(|(cell, _)| (Cell { face, level, i: cell.0, j: cell.1 }).parent(BRICK_LEVEL) == self.brick).collect()
    }

    /// Builds those of felt tile `c`'s squares that nobody has built or is building, until
    /// `done`: threads that ask for one tile at the same time share its squares out this
    /// way. (A tile let go and asked for again while its brick is held is built by one:
    /// `pictures`.) `pictures` puts the pieces together in one order, whoever built them.
    fn help(&self, f: &S2Frame, face: u8, c: Cell, low: bool, level: u8, look: u64, done: impl Fn() -> bool) {
        road_view::with_low(low, || {
            for (i, k) in Self::squares_in(f.bbox(c)) {
                if done() {
                    return;
                }
                let slot = self.squares.lock().unwrap().entry((i, k, level, low, look)).or_default().clone();
                let Ok(mut sq) = slot.try_lock() else { continue };
                if sq.is_none() {
                    *sq = Some((self.square(f, face, (i, k), level), BTreeSet::new()));
                }
            }
        })
    }

    /// The pictures of felt tile `c`'s cells of `level` (in this brick): their pieces from
    /// every square meeting it, merged in the bake's order (row by row), skirts added.
    fn pictures(&self, f: &S2Frame, face: u8, c: Cell, low: bool, level: u8, look: u64) -> BTreeMap<(u32, u32), MeshObject> {
        let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
        road_view::with_low(low, || {
            let mine = |cell: &(u32, u32)| (Cell { face, level, i: cell.0, j: cell.1 }).parent(TILE_LEVEL) == c;
            let mut pending: world_bake::Pieces = BTreeMap::new();
            for (i, k) in Self::squares_in(f.bbox(c)) {
                let slot = self.squares.lock().unwrap().entry((i, k, level, low, look)).or_default().clone();
                let mut sq = slot.lock().unwrap();
                if sq.as_ref().is_none_or(|(_, took)| took.contains(&c)) {
                    *sq = Some((self.square(f, face, (i, k), level), BTreeSet::new()));
                }
                let (pieces, took) = sq.as_mut().unwrap();
                took.insert(c);
                let keys: Vec<(u32, u32)> = pieces.keys().filter(|k| mine(k)).copied().collect();
                for key in keys {
                    let co = pieces.remove(&key).unwrap();
                    pending.entry(key).or_default().merge(co);
                }
            }
            let mut out = BTreeMap::new();
            for ((i, j), co) in pending {
                if let Some((o, _)) = world_bake::cell_object(f, Cell { face, level, i, j }, kind, co, &self.road.terrain, &self.sh) {
                    out.insert((i, j), o);
                }
            }
            out
        })
    }
}

// ---- Reading -----------------------------------------------------------------------------

/// Whether `root` is a folder of bricks (its index there), or this run's cache of an
/// address of bricks (`world_fetch`).
pub fn is_bricks(root: &Path) -> bool {
    if crate::world_fetch::is_fetched(root) {
        return root.ends_with(bricks::FOLDER);
    }
    crate::world_folders::are_at(root)
}

/// The bricks of one level-5 cell (a region, with a frame of its own), opened: their frame, and
/// what has been built from them. A folder holds as many as were put in it ([`regions`]).
pub struct Bricks {
    /// The region's name as an area of the world (`world_store::AreaFrame`): [`AREA`] for the
    /// folder's first with a map, the cell's token for the others.
    pub area: String,
    pub cell: Cell,
    pub frame: S2Frame,
    pub face: u8,
    /// The first level-9 header listed (its frame is the region's).
    pub head: Scene,
    /// Where the car is put for its places, those chosen for the game (`metadata/`).
    pub starts: Vec<m7_scene::metadata::Start>,
    /// The lot, where it stands in this region (`metadata/grounds/`).
    pub lot: Option<crate::lot_brick::Standing>,
    full: crate::world_folders::Held<Full>,
    /// The parked cars of every brick read so far (some hundred bytes a car): asked for with its
    /// pictures, and when one of them is pushed.
    cars: Mutex<HashMap<Cell, Arc<Vec<crate::parking::Parked>>>>,
    drawn: Mutex<Vec<(Cell, Arc<OnceLock<Result<Arc<Drawn>, String>>>)>>,
    /// Its look, as last asked for: with the stamp it was made of (`look`).
    area_look: Mutex<(u64, Option<Arc<AreaLook>>)>,
    /// By the cell, the detail, the level they are cut in and the look of their ground (`stamp`).
    chunks: Mutex<Vec<((Cell, bool, u8, u64), Arc<OnceLock<Result<Arc<BTreeMap<(u32, u32), MeshObject>>, String>>>)>>,
    /// The two folders it is joined from.
    pub(crate) two: crate::world_folders::Folders,
    /// Its directory and its seas put together from its headers (`directory_seas`), and
    /// whether every header could be read (else it is put together again when asked).
    dir: Mutex<Option<Made>>,
}

/// A region's directory and seas, as put together from its headers, and whether all
/// were read.
type Made = (Arc<Scene>, Seas, bool);

/// The level-9 cells whose header could be read, each with its sea level
/// (`format::NO_SEA`: none): the sea is the header's own, as its bake gave it, so a region
/// whose bakes differ (an inland area with the lot's platform at sea in its frame) has it
/// where it is, not everywhere.
pub type Seas = Arc<[(Cell, f64)]>;

/// A folder's regions, once read; locked while they are.
type Opened = Arc<Mutex<Option<Arc<[Arc<Bricks>]>>>>;

/// The folders opened this run, each with its regions. The list is never locked while a
/// folder is read: an address that answers slowly holds up only who asks for that address.
static OPEN: Mutex<Vec<(PathBuf, Opened)>> = Mutex::new(Vec::new());

/// The regions of the bricks at `root`, a folder or a zip of them (opened once per run), in
/// the order of their cells.
pub fn regions(root: &Path) -> Result<Arc<[Arc<Bricks>]>, String> {
    if !OPEN.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|b| b.0 == root) {
        // (a file is always opened as a zip of bricks, so that a damaged one says so)
        match crate::world_fetch::zip(root) {
            Some(z) => drop(z?),
            None if is_bricks(root) => {}
            None => return Err(format!("{}: no scene bricks", root.display())),
        }
    }
    open(root)
}

/// The region of the bricks at `root` that cell `c` (level 5 or finer) lies in.
pub fn of(root: &Path, c: Cell) -> Result<Arc<Bricks>, String> {
    let home = c.parent(bricks::LIST_LEVEL);
    let r = regions(root)?;
    r.iter().find(|b| b.cell == home).cloned().ok_or(format!("{}: no bricks round cell {}", root.display(), c.token()))
}

/// The region of the bricks at `root` that is area `name` of the world.
pub fn area(root: &Path, name: &str) -> Option<Arc<Bricks>> {
    regions(root).ok()?.iter().find(|b| b.area == name).cloned()
}

/// The folder of bricks at `root`, opened once per run.
fn open(root: &Path) -> Result<Arc<[Arc<Bricks>]>, String> {
    let slot = {
        let mut v = OPEN.lock().unwrap_or_else(|e| e.into_inner());
        match v.iter().find(|b| b.0 == root) {
            Some(b) => b.1.clone(),
            None => {
                v.push((root.to_path_buf(), Opened::default()));
                v[v.len() - 1].1.clone()
            }
        }
    };
    let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = &*slot {
        return Ok(r.clone());
    }
    let r: Arc<[Arc<Bricks>]> = Bricks::read_regions(root, true)?.into_iter().map(Arc::new).collect();
    crate::about::opened(root, r.iter().find_map(|b| b.lot.as_ref()).map(|l| l.given));
    *slot = Some(r.clone());
    Ok(r)
}

/// Whether an object could not be read because the set does not have it.
pub(crate) fn is_absent(e: &str) -> bool {
    ["HTTP 404", "(os error 2)", "(os error 3)", "not in the zip"].iter().any(|a| e.contains(a))
}

/// What the file `rel` of `metadata/` holds: the starts chosen for the places of a level-5 cell, or the
/// grounds of the game's own there. None where the set has no such file; one that is not right is named in the
/// log and left out: its places have the road nearest them.
pub fn chosen<T>(root: &Path, rel: &str, of: fn(&[u8]) -> Result<Vec<T>, String>) -> Vec<T> {
    match crate::world_store::read_object(root, rel) {
        Ok(b) => of(&b).unwrap_or_else(|e| {
            bevy::log::warn!("{}: {rel} is left out: {e}", root.display());
            Vec::new()
        }),
        Err(e) => {
            if !is_absent(&e) {
                bevy::log::warn!("{}: {rel} is not read: {e}", root.display());
            }
            Vec::new()
        }
    }
}

/// The lot where the file of level-5 cell `c` puts it, on the platform there. A name this game has
/// no ground for (a newer set's) and a ground nothing carries are a line in the log each.
fn lot_of(root: &Path, c: Cell, two: &crate::world_folders::Folders) -> Option<crate::lot_brick::Standing> {
    let rel = m7_scene::metadata::grounds_path(c);
    let mut lot = None;
    for g in chosen(root, &rel, m7_scene::metadata::grounds_of) {
        let is = if g.name == crate::lot_brick::LOT { two.stands(g.at).map(|s| lot = Some(s)) } else { Err("this game has no ground of that name".into()) };
        if let Err(e) = is {
            bevy::log::warn!("{}: {rel}: {} is not shown: {e}", root.display(), g.name);
        }
    }
    lot
}

impl Bricks {
    /// The folder's first region.
    #[cfg(test)]
    pub fn open_uncached(root: &Path) -> Result<Bricks, String> {
        Ok(Bricks::regions_uncached(root)?.remove(0))
    }

    /// The folder's regions, in the index's order.
    #[cfg(test)]
    pub fn regions_uncached(root: &Path) -> Result<Vec<Bricks>, String> {
        Bricks::read_regions(root, false)
    }

    /// The regions; with `some`, a level-5 cell that cannot be read is left out, said in the
    /// log, and the others are there without it.
    fn read_regions(root: &Path, some: bool) -> Result<Vec<Bricks>, String> {
        let mut all = Bricks::read_folders(root, some)?;
        for b in &mut all {
            b.starts = chosen(root, &m7_scene::metadata::starts_path(b.cell), m7_scene::metadata::starts_of);
            b.lot = lot_of(root, b.cell, &b.two);
        }
        // (its cones, its runs and its place for G are one each)
        for b in all.iter_mut().filter(|b| b.lot.is_some()).skip(1) {
            bevy::log::warn!("{}: the lot stands in a second place, in cell {}: it is not shown there", root.display(), b.cell.token());
            b.lot = None;
        }
        Ok(all)
    }

    /// The regions of the two folders at `root`, one per level-5 cell with bricks (each has its frame).
    fn read_folders(root: &Path, some: bool) -> Result<Vec<Bricks>, String> {
        let one = |c: Cell| -> Result<Option<Bricks>, String> {
            let two = crate::world_folders::Folders::read(root, c)?;
            // (far ground alone, seen from a region beside it)
            if two.bricks().is_empty() {
                return Ok(None);
            }
            let first = *two.far_cells().first().ok_or(format!("{}: no level-9 cell listed in cell {}", root.display(), c.token()))?;
            Ok(Some(Bricks {
                area: c.token(),
                cell: c,
                frame: m7_open_format::frame_of(c),
                face: c.face,
                head: two.header(first)?,
                starts: Vec::new(),
                lot: None,
                full: Mutex::default(),
                drawn: Mutex::default(),
                area_look: Mutex::default(),
                cars: Mutex::default(),
                chunks: Mutex::default(),
                dir: Mutex::default(),
                two,
            }))
        };
        let mut out: Vec<Bricks> = Vec::new();
        let mut unread = None;
        for c in crate::world_folders::cells(root)? {
            match one(c) {
                Ok(b) => out.extend(b),
                Err(e) if some => {
                    bevy::log::warn!("{}: the bricks of level-5 cell {} are left out: {e}", root.display(), c.token());
                    unread = Some(e);
                }
                Err(e) => return Err(e),
            }
        }
        // (a region the map says nothing of, a platform at sea, is a place to go to and no folder's start)
        let first = out.iter().position(|b| b.two.has_map()).unwrap_or(0);
        out.get_mut(first).map(|b| b.area = AREA.into()).ok_or(unread.unwrap_or(format!("{}: no level-5 cell listed", root.display())))?;
        Ok(out)
    }

    /// The identity of cell `c`'s objects (both sets), for the lists of children; 0: none.
    /// A felt tile's is its brick's and its own cell's. What the set's overrides say is part of it.
    pub fn identity(&self, c: Cell) -> u64 {
        let over = self.overrides().sum;
        let of = |c: Cell| self.two.sums(c).map_or(0, |(a, b)| if over == 0 { identity(a, b) } else { identity(identity(a, b), over) });
        if c.level != TILE_LEVEL {
            return of(c);
        }
        Some(of(c.parent(BRICK_LEVEL))).filter(|b| *b != 0).map_or(0, |b| identity(b, c.id()))
    }

    /// Whether the set has ground in felt tile `c`, by its lists alone.
    pub fn has_ground(&self, c: Cell) -> bool {
        self.two.sums(c.parent(BRICK_LEVEL)).is_some()
    }

    /// What is put over the set's bricks.
    pub fn overrides(&self) -> Arc<crate::overrides::Overrides> {
        crate::overrides::of(self.two.root())
    }

    /// How the ground looks by area in the region; None where no area of the set concerns it.
    pub fn look(&self) -> Option<Arc<AreaLook>> {
        let areas = self.overrides().look.clone();
        let mut kept = self.area_look.lock().unwrap_or_else(|e| e.into_inner());
        if kept.0 != areas.stamp() {
            let look = AreaLook::of(&areas, &self.frame, self.cell);
            *kept = (areas.stamp(), (!look.is_empty()).then(|| Arc::new(look)));
        }
        kept.1.clone()
    }

    /// Brick `b` read whole: its scene with its 2 m ground, the look of its pictures, its
    /// parked vehicles (the last few read are kept).
    pub fn full(&self, b: Cell) -> Result<Arc<Full>, String> {
        crate::world_folders::held(&self.full, FULL_HELD, b, || self.read_full(b))
    }

    /// Whether brick `b` is put together and kept: `full` has it at once.
    pub fn joined(&self, b: Cell) -> bool {
        self.full.lock().unwrap().iter().any(|h| h.0 == b && h.1.get().is_some())
    }

    fn read_full(&self, b: Cell) -> Result<Full, String> {
        let t0 = bevy::platform::time::Instant::now();
        let mut scene = self.two.brick(b)?.ok_or(format!("no brick {}", b.token()))?;
        // (on the box the near ground is drawn in, `road_view::near_extent`)
        let head = self.head_of_cell(b)?;
        if let Some(g) = world::placed(&scene.grid.fine, &head.grid.fine) {
            scene.grid.fine = g;
        }
        if let Some(c) = world::placed(&scene.cover.cells, &head.cover.cells) {
            scene.cover.cells = c;
        }
        self.lay_coarse(&mut scene, b)?;
        // (every brick it lies on has it, so that none is driven without it)
        let on = |l: &&crate::lot_brick::Standing| {
            let (o, c) = (l.outline(), self.frame.bbox(b));
            o[0] < c[1] && o[1] > c[0] && o[2] < c[3] && o[3] > c[2]
        };
        if let Some(l) = &self.lot {
            l.cover(&mut scene.world.decks);
        }
        let placed = self.lot.as_ref().filter(on).map(|l| (l.home.id(), l.placed()));
        let terrain = m7_scene::join::set_down(&mut scene);
        let standing = self.two.landmarks()?.stood(b, &|p| terrain.ground_at(p[0], p[1]))?;
        for name in crate::landmarks::on_a_road(&standing, &scene) {
            bevy::log::warn!("{name}: stands on a road");
        }
        let look = crate::scenery_view::Look::of(&mut scene);
        let mut parked = crate::parking::place(&scene, &terrain);
        let starts = crate::challenge_list::marks_in(self.cell, &self.frame);
        parked.retain(|p| self.frame.cell(p.c[0], p.c[1], BRICK_LEVEL) == b && starts.iter().all(|s| crate::parking::clear_of_start(p, s)));
        // (nor on a landmark, which the scene does not have: as far from it as from a house)
        let landmarks = self.two.landmarks()?.near(b)?;
        parked.retain(|p| landmarks.iter().flat_map(|l| &l.solids).all(|s| !crate::landmarks::meet(&p.corners(0.25), s)));
        // (the same ones for the contact: `tile_scene` hands each felt tile those in it and near it)
        scene.world.parked = parked.iter().map(crate::parking::Parked::record).collect();
        bevy::log::info!("brick {} joined in {:.0} ms: {} roads, {} houses, {} trees, {} parked", b.token(), t0.elapsed().as_secs_f64() * 1e3, scene.roads.len(), scene.buildings.len(), scene.trees.len(), parked.len());
        self.cars.lock().unwrap().insert(b, Arc::new(parked.clone()));
        Ok(Full { scene: scene.into(), terrain: Mutex::new(Some(Arc::new(terrain))), look, parked, placed, landmarks: standing })
    }

    /// The parked cars of the brick (read before) at `p`.
    pub fn cars_at(&self, p: [f64; 2]) -> Option<Arc<Vec<crate::parking::Parked>>> {
        self.cars.lock().unwrap().get(&self.frame.cell(p[0], p[1], BRICK_LEVEL)).cloned()
    }

    /// The parked cars in cell `c` of a brick read before.
    pub fn cars_in(&self, c: Cell) -> Vec<crate::parking::Parked> {
        let all = self.cars.lock().unwrap().get(&c.parent(BRICK_LEVEL)).cloned();
        all.iter().flat_map(|v| v.iter()).filter(|p| self.frame.cell(p.c[0], p.c[1], c.level) == c).cloned().collect()
    }

    /// Lays the coarse grids round cell `c` in its scene.
    fn lay_coarse(&self, scene: &mut Scene, c: Cell) -> Result<(), String> {
        let (g, gw) = world::tile_boxes(&self.frame, c);
        let k = self.coarse_grids(world::grow(gw, 3.0 * 16.0))?.ok_or("no coarse cell round a brick")?;
        scene.grid.far = world::mask_dense(&k.far, g);
        scene.cover.far = world::mask_dense(&k.cover, g);
        scene.water = world::mask_dense(&k.water, gw);
        scene.waters = k.waters;
        Ok(())
    }

    /// The far field, its land cover and the water cells with their list of waters round box
    /// `b` (the level-11 cells meeting it put together, on the frame's grids); none where
    /// no level-11 cell meets it (a far view beyond every far field).
    fn coarse_grids(&self, b: [f64; 4]) -> Result<Option<Coarse>, String> {
        let all = self.frame.cells_in(b, MID_LEVEL, 1000.0).into_iter().filter_map(|c| self.two.coarse(c).transpose()).collect::<Result<Vec<_>, _>>()?;
        if all.is_empty() {
            return Ok(None);
        }
        let (mut far, mut cover) = (m7_scene::join::merged(all.iter().map(|c| &c.far)), m7_scene::join::merged(all.iter().map(|c| &c.cover)));
        let sea = self.head_of_cell(self.frame.cell(0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3]), FAR_LEVEL))?.sea_level > m7_scene::format::NO_SEA;
        let round = self.panorama([far.x0, far.x0 + far.nx as f64 * far.cell, far.z0, far.z0 + far.nz as f64 * far.cell])?;
        m7_scene::join::over_panorama(&mut far, &mut cover, &round, sea);
        let (waters, water) = m7_scene::join::waters(&all.iter().map(|c| &**c).collect::<Vec<_>>());
        Ok(Some(Coarse { far, cover, water, waters }))
    }

    /// The panorama round box `b` (the level-9 cells meeting it).
    fn panorama(&self, b: [f64; 4]) -> Result<Dense, String> {
        let all = self.frame.cells_in(b, FAR_LEVEL, 4000.0).into_iter().filter_map(|c| self.two.panorama(c).transpose()).collect::<Result<Vec<_>, _>>()?;
        Ok(m7_scene::join::merged(all.iter().map(|d| &**d)))
    }

    /// The scene of felt tile `c`, from its brick and the coarse cells round
    /// it: the brick's cut, its ground (heights plus carving), the far field, its cover and
    /// the water kept round the cell as `world::cut_in` keeps them.
    pub fn tile_scene(&self, c: Cell) -> Result<Scene, String> {
        let full = self.full(c.parent(BRICK_LEVEL))?;
        let mut scene = world::recut(&full.scene, c, world::MARGIN);
        let bb = self.frame.bbox(c);
        let m = world::MARGIN;
        scene.world.parked = full.scene.world.parked.iter().filter(|p| p.c[0] >= bb[0] - m && p.c[0] <= bb[1] + m && p.c[1] >= bb[2] - m && p.c[1] <= bb[3] + m).cloned().collect();
        self.lay_coarse(&mut scene, c)?;
        Ok(scene)
    }

    /// The felt tile of `c` for the game, its chunks listed by identity.
    pub fn tile(&self, c: Cell) -> Result<world::Tile, String> {
        let mut scene = self.tile_scene(c)?;
        let id = self.identity(c);
        scene.world.kids = (0..16u64).flat_map(|k| [identity(id, 2 * k + 1), identity(id, 2 * k + 2)]).collect();
        let terrain = SceneTerrain::new(&scene);
        Ok(world::Tile { cell: c, scene, terrain })
    }

    /// The level-15 pictures of brick `c` at `low` or full geometry, built from its scene
    /// with the split chunk builder: every 250 m square chunk meeting the brick, the pieces
    /// of its own level-15 cells merged in the bake's order (row by row), skirts added.
    /// The last `CHUNKS_HELD` built are kept.
    pub fn chunks(&self, c: Cell, low: bool) -> Result<Arc<BTreeMap<(u32, u32), MeshObject>>, String> {
        self.cells(c, low, CHUNK_LEVEL)
    }

    /// `chunks`, cut in cells of `level`.
    fn cells(&self, c: Cell, low: bool, level: u8) -> Result<Arc<BTreeMap<(u32, u32), MeshObject>>, String> {
        // (asked once: all of the picture is of one look, whatever is read again meanwhile. What was kept under another
        // is let go; the brick made ready to draw has no colour of the ground, and stays)
        let look = self.look();
        let key = (c, low, level, stamp(&look));
        let slot = {
            let mut held = self.chunks.lock().unwrap();
            held.retain(|h| h.0 .3 == key.3);
            match held.iter().find(|(k, _)| *k == key) {
                Some((_, s)) => s.clone(),
                None => {
                    let s: Arc<OnceLock<_>> = Arc::default();
                    held.push((key, s.clone()));
                    if held.len() > CHUNKS_HELD {
                        held.remove(0);
                    }
                    s
                }
            }
        };
        if slot.get().is_none() {
            // (another thread may be at this tile already: its squares are shared out first)
            match self.drawn(c.parent(BRICK_LEVEL)) {
                Ok(d) => self.drawing(&d, c, &look, |s| d.help(&self.frame, self.face, c, low, level, s, || slot.get().is_some())),
                Err(e) => {
                    self.chunks.lock().unwrap().retain(|h| !Arc::ptr_eq(&h.1, &slot));
                    return Err(e);
                }
            }
        }
        let out = slot.get_or_init(|| self.build_cells(c, low, level, &look).map(Arc::new)).clone();
        // (a failure is not kept: asked again, it is tried again)
        if out.is_err() {
            self.chunks.lock().unwrap().retain(|h| !Arc::ptr_eq(&h.1, &slot));
        }
        out
    }

    /// `distant_in` in the set's look, with what is seen from far.
    #[cfg(test)]
    pub fn distant(&self, c: Cell) -> Result<MeshObject, String> {
        self.distant_in(c, &self.look(), self.carried(c)?.as_ref())
    }

    /// Whether nothing is seen from far in middle object `c`, by the set's text files alone, which are read by the time it is
    /// asked (its look comes with them): no model is asked for. False too where one of them did not answer yet.
    pub(crate) fn carries_nothing(&self, c: Cell) -> bool {
        if c.level != MID_LEVEL {
            return true;
        }
        let reach = crate::landmark_models::REACH + world_bake::FINE_ROUND;
        let b = world::grow(self.frame.bbox(c), reach);
        let near = |at: [f64; 2]| {
            let q = self.frame.local_of(m7_scene::s2cell::xyz_of_latlon(at[0], at[1]));
            q[0] >= b[0] && q[0] <= b[1] && q[1] >= b[2] && q[1] <= b[3]
        };
        self.overrides().places.from_far().is_some_and(|all| !all.into_iter().any(near))
    }

    /// What is seen from far in middle object `c` or comes near it: the parts, and which of its patches are on finer cells
    /// round them. It asks for the models. An error where one did not answer yet.
    fn from_far(&self, c: Cell) -> Result<(Vec<Arc<crate::landmarks::Planned>>, std::collections::BTreeSet<u64>), String> {
        let mut fine = std::collections::BTreeSet::new();
        if c.level != MID_LEVEL || self.identity(c) == 0 {
            return Ok((Vec::new(), fine));
        }
        let region = self.two.landmarks()?;
        let mut all = region.from_far(c)?;
        all.retain(|p| {
            let s = crate::placed::triangles(p.part(), &region.told[p.told].at, true);
            let over = |k: usize| s.corners.iter().map(|q| q[k]).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
            let ((x0, x1), (z0, z1)) = (over(0), over(2));
            let round = world::grow([x0, x1, z0, z1], world_bake::FINE_ROUND);
            let meets = |b: [f64; 4]| b[0] <= round[1] && b[1] >= round[0] && b[2] <= round[3] && b[3] >= round[2];
            let near: Vec<u64> = c.children(CHUNK_LEVEL - MID_LEVEL).filter(|k| meets(self.frame.bbox(*k))).map(|k| k.id()).collect();
            fine.extend(&near);
            !near.is_empty()
        });
        Ok((all, fine))
    }

    /// Tells what middle object `c` carries that is seen from far from what another does; 0 where it carries nothing. An error
    /// where a model did not answer yet. (By the parts' numbers in their region and in their models alone: the places and the
    /// models are read once a run, so nothing else of them can change. Once they are read again while the game runs, this has
    /// to take in what each place says and its model's checksum.)
    pub(crate) fn carries(&self, c: Cell) -> Result<u64, String> {
        use std::hash::{Hash, Hasher};
        let (all, _) = self.from_far(c)?;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        all.iter().for_each(|p| (p.told, p.part).hash(&mut h));
        Ok(if all.is_empty() { 0 } else { h.finish().max(1) })
    }

    /// What middle object `c` carries that is seen from far: the parts whose foot is in it, and finer ground round those that
    /// come near it. Its measured heights are read for it.
    pub(crate) fn carried(&self, c: Cell) -> Result<Option<world_bake::Carried>, String> {
        let (all, fine) = self.from_far(c)?;
        if all.is_empty() {
            return Ok(None);
        }
        let Some(ground) = self.two.measured(c)? else { return Ok(None) };
        let region = self.two.landmarks()?;
        let own = all.iter().filter(|p| region.told[p.told].home == c);
        let parts = own.map(|p| {
            // (over open water, which has no height: at the sea's level, as nothing would be drawn of it otherwise)
            let at = region.on(p, &|q| Some(ground.at(q)).filter(|y| !y.is_nan()).unwrap_or(0.0));
            (crate::landmarks::chunk_of(&self.frame, &at).id(), crate::placed::triangles(p.part(), &at, true))
        });
        let parts = parts.collect();
        Ok(Some(world_bake::Carried { ground, fine, parts }))
    }

    #[cfg(test)]
    pub fn build_chunks(&self, c: Cell, low: bool) -> Result<BTreeMap<(u32, u32), MeshObject>, String> {
        self.build_cells(c, low, CHUNK_LEVEL, &self.look())
    }

    /// Runs `draw` as felt tile `c` of the brick `d` is drawn: from the brick's origin
    /// (one for all its tiles, so a square built for one serves its neighbours), with the
    /// brick's look, and its ground in the colours of `look`, whose stamp `draw` is given.
    fn drawing<R>(&self, d: &Drawn, c: Cell, look: &Option<Arc<AreaLook>>, draw: impl FnOnce(u64) -> R) -> R {
        let of = stamp(look);
        d.squares.lock().unwrap().retain(|k, _| k.4 == of);
        let draw = || road_view::with_area_look(look.clone(), || draw(of));
        crate::meshes::with_origin(world_bake::build_origin(&self.frame, c), || crate::scenery_view::with_look(Some(d.look.clone()), draw))
    }

    fn build_cells(&self, c: Cell, low: bool, level: u8, look: &Option<Arc<AreaLook>>) -> Result<BTreeMap<(u32, u32), MeshObject>, String> {
        let d = self.drawn(c.parent(BRICK_LEVEL))?;
        Ok(self.drawing(&d, c, look, |s| d.pictures(&self.frame, self.face, c, low, level, s)))
    }

    /// Brick `b` made ready to draw, in either detail: its scene with the coarse
    /// grids round it, its physics surface, the drawing's shared part (the last few kept).
    fn drawn(&self, b: Cell) -> Result<Arc<Drawn>, String> {
        let slot = {
            let mut held = self.drawn.lock().unwrap();
            if let Some((_, d)) = held.iter().find(|(c, _)| *c == b) {
                d.clone()
            } else {
                let d: Arc<OnceLock<Result<Arc<Drawn>, String>>> = Arc::default();
                held.push((b, d.clone()));
                if held.len() > DRAWN_HELD {
                    held.remove(0);
                }
                d
            }
        };
        let out = slot.get_or_init(|| {
            let full = self.full(b)?;
            let scene = full.scene.clone();
            // (taken, not shared: a brick read stays longer than its drawing)
            let ready = full.terrain.lock().unwrap().take();
            let terrain = ready.unwrap_or_else(|| Arc::new(SceneTerrain::new(&scene)));
            let road = RoadScene { scene, terrain, parked: full.parked.clone() };
            let look = Arc::new(full.look.clone());
            let sh = crate::scenery_view::with_look(Some(look.clone()), || road_view::shared(&road.terrain, &road.scene));
            Ok(Arc::new(Drawn { brick: b, road, sh, look, squares: Mutex::new(HashMap::new()) }))
        })
        .clone();
        if out.is_err() {
            self.drawn.lock().unwrap().retain(|h| !Arc::ptr_eq(&h.1, &slot));
        }
        out
    }

    /// The picture of level-15 cell `c` (an empty object where nothing is drawn).
    pub fn chunk(&self, c: Cell, kind: Kind) -> Result<MeshObject, String> {
        let all = self.chunks(c.parent(TILE_LEVEL), kind == Kind::ChunkLow)?;
        Ok(all.get(&(c.i, c.j)).cloned().unwrap_or_else(|| {
            let bb = self.frame.bbox(c);
            MeshObject { cell: c, kind, reference: [(bb[0] / CHUNK).floor() * CHUNK, 0.0, (bb[2] / CHUNK).floor() * CHUNK], parts: Vec::new(), grids: Vec::new(), calls: Vec::new(), kids: Vec::new() }
        }))
    }

    /// Level-15 cell `c` cut in bricks (`place`): each place of its tree but the whole cell,
    /// with the pictures it is drawn from.
    pub fn cut(&self, c: Cell) -> Result<Vec<(crate::place::Place, Vec<MeshObject>)>, String> {
        let bricks = |low: bool| -> Result<BTreeMap<(u32, u32), Vec<MeshObject>>, String> {
            let all = self.cells(c.parent(TILE_LEVEL), low, CHUNK_LEVEL + crate::place::LEVELS)?;
            let o = c.child(0, 0, crate::place::LEVELS);
            let side = crate::place::SIDE as u32;
            Ok((0..side * side).map(|n| (n % side, n / side)).filter_map(|(i, j)| Some(((i, j), vec![all.get(&(o.i + i, o.j + j))?.clone()]))).collect())
        };
        Ok(crate::place::tree(|levels, i, j| self.frame.bbox(c.child(i, j, levels)), bricks(false)?, bricks(true)?))
    }

    /// The header of the level-9 cell holding `c`.
    fn head_of_cell(&self, c: Cell) -> Result<Scene, String> {
        let nine = if c.level > FAR_LEVEL { c.parent(FAR_LEVEL) } else { c };
        self.two.header(nine)
    }

    /// A coarse scene of distant cell `c` round box `b` for the distant views: its header,
    /// the far field, its cover, the water and the panorama there.
    fn coarse_road(&self, c: Cell, b: [f64; 4]) -> Result<RoadScene, String> {
        let mut scene = self.head_of_cell(c)?;
        // (beyond the far field: the panorama alone)
        let k = self.coarse_grids(b)?.unwrap_or_default();
        // (measured is what the bricks give, not the whole cell its header is for: past their box,
        // or everywhere where there is none, the ground is the panorama's)
        use m7_scene::format::{COVER_TILE, GRID_TILE};
        let ([x, z], [nx, nz]) = if k.far.is_empty() { ([-1.0e7; 2], [2; 2]) } else { ([k.far.x0, k.far.z0], [k.far.nx, k.far.nz].map(|n| (n - 1) * 8 + 1)) };
        scene.grid.fine = m7_scene::lattice::Lattice::new(x, z, 2.0, nx, nz, GRID_TILE);
        scene.cover.cells = m7_scene::lattice::Lattice::new(x, z, 4.0, nx / 2 + 1, nz / 2 + 1, COVER_TILE);
        scene.grid.far = k.far;
        scene.cover.far = k.cover;
        scene.water = k.water;
        scene.waters = k.waters;
        scene.panorama = self.panorama(b)?;
        let terrain = Arc::new(SceneTerrain::new(&scene));
        Ok(RoadScene { scene: scene.into(), terrain, parked: Vec::new() })
    }

    /// The middle (level 11) or far (level 9) view of `c`, built from the coarse cells
    /// (`world_bake::distant_object`): its ground
    /// from the 16 m far field and the panorama, in the colours of `look`, its children listed by identity.
    /// `carried`: what is seen from far in it (`carried`).
    pub(crate) fn distant_in(&self, c: Cell, look: &Option<Arc<AreaLook>>, carried: Option<&world_bake::Carried>) -> Result<MeshObject, String> {
        let (kind, cell, patch, kid) = if c.level == MID_LEVEL { (Kind::Mid, MID_CELL, CHUNK_LEVEL, TILE_LEVEL) } else { (Kind::Far, FAR_CELL, MID_LEVEL, MID_LEVEL) };
        let road = self.coarse_road(c, world::grow(self.frame.bbox(c), 3.0 * cell))?;
        let land = world_bake::Land::new(&road, cell, true);
        let lakes = (kind == Kind::Far).then(|| world_bake::lakes_from(&road, world_bake::build_origin(&self.frame, c)));
        let kids = c.children(kid - c.level).map(|k| self.identity(k)).collect();
        Ok(road_view::with_area_look(look.clone(), || world_bake::distant_object(&land, &self.frame, c, kind, patch, lakes.as_ref(), kids, carried)))
    }

    /// The level-11 cells of the folder's bricks (where its 2 m ground is).
    pub fn brick_cells(&self) -> std::collections::HashSet<u64> {
        self.two.bricks().iter().map(|c| c.id()).collect()
    }

    /// The level-9 cells listed, with their identities (the directory's children).
    pub fn far_cells(&self) -> Vec<(Cell, u64)> {
        self.two.far_cells().into_iter().map(|c| (c, self.identity(c))).collect()
    }

    /// A directory scene for `World`: the places of every level-9 header, each with a
    /// start also listed as a start (kind "start", named by the place: the globe's jump
    /// points), the credits of all, the frame, the first start (by name) as the folder's,
    /// its far cells listed by identity.
    pub fn directory(&self) -> Arc<Scene> {
        self.directory_seas(true).0
    }

    /// The directory, the seas of its headers, and whether every header could be read:
    /// those put together last, unless one could not be read and `again`, when they are
    /// put together anew (its headers read again).
    pub fn directory_seas(&self, again: bool) -> Made {
        let mut dir = self.dir.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = dir.as_ref().filter(|m| m.2 || !again) {
            return m.clone();
        }
        let (d, seas, whole) = self.make_directory();
        let m = (Arc::new(d), seas, whole);
        *dir = Some(m.clone());
        m
    }

    /// The region's directories for `World`, one per level-5 cell its far cells lie in:
    /// `directory` for the cell of its start first, then the same with its cell and its far
    /// cells for each of the others. (The far ground seen over the side of its level-5 cell is
    /// listed there.)
    pub fn directories(&self) -> Vec<Scene> {
        let d = self.directory();
        let ids: HashMap<Cell, u64> = self.far_cells().into_iter().collect();
        let home = d.world.tile.as_ref().map(|t| Cell { face: t.face, level: t.level, i: t.i, j: t.j });
        let mut cells: Vec<Cell> = ids.keys().map(|c| c.parent(world_bake::DIR_LEVEL)).collect();
        cells.sort();
        cells.dedup();
        let mut out = vec![(*d).clone()];
        for c in cells.into_iter().filter(|&c| Some(c) != home) {
            let mut o = (*d).clone();
            o.world.tile = Some(m7_scene::format::TileRec { face: c.face, level: c.level, i: c.i, j: c.j, margin: 0.0 });
            o.world.kids = c.children(FAR_LEVEL - c.level).map(|k| ids.get(&k).copied().unwrap_or(0)).collect();
            out.push(o);
        }
        out
    }

    /// The start at the lot (x, z, yaw): where a region whose headers name no start begins.
    fn first_stop(&self) -> Option<[f64; 3]> {
        let p = self.lot.iter().flat_map(|l| l.places(&self.frame)).find(|p| p.stop)?;
        let to_local = |la: f64, lo: f64| self.frame.local_of(m7_scene::s2cell::xyz_of_latlon(la, lo));
        let q = to_local(p.at[0], p.at[1]);
        let yaw = p.heading_deg.map_or(0.0, |deg| crate::challenge_file::bearing_yaw(&to_local, p.at[0], p.at[1], deg));
        Some([q[0], q[1], yaw])
    }

    /// The directory, the seas, and whether every header could be read.
    fn make_directory(&self) -> (Scene, Seas, bool) {
        let mut whole = true;
        let mut seas = Vec::new();
        let mut d = self.head.clone();
        d.places = Vec::new();
        let mut starts: Vec<m7_scene::format::Place> = Vec::new();
        for (c, _) in self.far_cells() {
            let Ok(h) = self.head_of_cell(c) else {
                whole = false;
                continue;
            };
            seas.push((c, h.sea_level));
            for a in h.attribution {
                if !d.attribution.contains(&a) {
                    d.attribution.push(a);
                }
            }
            for p in h.places {
                if d.places.iter().any(|q| q.name == p.name && q.p == p.p) {
                    continue;
                }
                if p.start.is_some() {
                    starts.push(m7_scene::format::Place { kind: "start".into(), ..p.clone() });
                }
                d.places.push(p);
            }
        }
        starts.sort_by(|a, b| a.name.cmp(&b.name).then(a.p[0].total_cmp(&b.p[0])).then(a.p[1].total_cmp(&b.p[1])));
        d.start = starts.first().and_then(|p| p.start).or_else(|| self.first_stop()).unwrap_or([0.0; 3]);
        d.places.extend(starts);
        let start = d.start;
        // (its sea, the one of the far cell nearest the start: each level-9 header keeps its
        // own, read where it is, `Seas`)
        d.sea_level = seas.iter().map(|&(c, sea)| (crate::world_store::dist_to(&self.frame, c, [start[0], start[1]]), sea)).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(m7_scene::format::NO_SEA, |x| x.1);
        // (where the sky's sun and stars are seen from: the start's latitude and longitude)
        d.origin_latlon = m7_scene::s2cell::latlon_of_xyz(self.frame.xyz(start[0], start[1]));
        let dc = self.frame.cell(start[0], start[1], world_bake::DIR_LEVEL);
        let ids: HashMap<Cell, u64> = self.far_cells().into_iter().collect();
        d.world.tile = Some(m7_scene::format::TileRec { face: dc.face, level: dc.level, i: dc.i, j: dc.j, margin: 0.0 });
        d.world.kids = dc.children(FAR_LEVEL - dc.level).map(|k| ids.get(&k).copied().unwrap_or(0)).collect();
        (d, seas.into(), whole)
    }
}

/// The level-15 pictures of brick `c` drawn from `road` (a brick's scene, or the whole
/// area), as the bake draws them: every square chunk meeting the brick, the pieces of the
/// brick's own cells merged row by row, skirts added.
#[cfg(test)]
pub(crate) fn brick_pictures(road: &RoadScene, sh: &road_view::Shared, f: &S2Frame, face: u8, c: Cell, low: bool) -> BTreeMap<(u32, u32), MeshObject> {
    brick_pictures_at(road, sh, f, face, c, low, CHUNK_LEVEL)
}

/// The same, cut in cells of `level`.
#[cfg(test)]
pub(crate) fn brick_pictures_at(road: &RoadScene, sh: &road_view::Shared, f: &S2Frame, face: u8, c: Cell, low: bool, level: u8) -> BTreeMap<(u32, u32), MeshObject> {
    let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
    // (from the brick's corner, as the bricks build them: `world_bake::build_origin`)
    crate::meshes::with_origin(world_bake::build_origin(f, c), || road_view::with_low(low, || {
        let bb = f.bbox(c);
        let (i0, i1) = ((bb[0] / CHUNK).floor() as i32, (bb[1] / CHUNK).floor() as i32);
        let (k0, k1) = ((bb[2] / CHUNK).floor() as i32, (bb[3] / CHUNK).floor() as i32);
        let mut pending: world_bake::Pieces = BTreeMap::new();
        for k in k0..=k1 {
            for i in i0..=i1 {
                for (cell, co) in world_bake::chunk_pieces(road, sh, (i, k), f, face, level) {
                    if (Cell { face, level, i: cell.0, j: cell.1 }).parent(TILE_LEVEL) == c {
                        pending.entry(cell).or_default().merge(co);
                    }
                }
            }
        }
        let mut out = BTreeMap::new();
        for ((i, j), co) in pending {
            if let Some((o, _)) = world_bake::cell_object(f, Cell { face, level, i, j }, kind, co, &road.terrain, sh) {
                out.insert((i, j), o);
            }
        }
        out
    }))
}

// ---- Checks ------------------------------------------------------------------------------

/// Every file under `root`, by its name under it (with `/`), sorted. The system's own files,
/// whose names begin with a dot, are passed over.
pub(crate) fn files_under(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, under: &str, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let rel = format!("{under}{name}");
            if e.path().is_dir() { walk(&e.path(), &format!("{rel}/"), out) } else { out.push(rel) }
        }
    }
    let mut v = Vec::new();
    walk(root, "", &mut v);
    v.sort();
    v
}

/// `--check-bricks DIR`: what the two folders' indexes name is whole (`world_folders::check_whole`).
pub fn check_whole(dir: &str) -> Result<String, String> {
    if let Some(e) = crate::world_fetch::wrong_version(dir) {
        return Err(e);
    }
    crate::world_folders::check_whole(&crate::world_fetch::version_root(Path::new(dir)))
}

#[cfg(test)]
#[path = "area_look_tests.rs"]
pub(crate) mod area_look_tests;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("m7-bricks-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// Ground of the made-up areas below, the same function of the frame's (x, z) in every
    /// area [m].
    pub(crate) fn made_up_height(x: f64, z: f64) -> f64 {
        120.0 + 0.004 * x + 0.003 * z + 3.0 * (x / 97.0).sin() * (z / 131.0).cos()
    }

    /// A made-up world area of `size` metres square round `at` in the frame of `t` (a
    /// level-5 cell's), laid out (grids from whole
    /// multiples of `world::GRID_ANCHOR`): ground, far field, cover, panorama, with `trees`
    /// one every 500 m of the frame, and a road along the line through `road.0` in
    /// direction `road.1`, `road.2` metres either side of it at most (a sample every 2 m
    /// of the line, where the area holds it).
    pub(crate) fn made_up_area(t: m7_scene::geo::Tangent, at: [f64; 2], size: f64, trees: bool, road: ([f64; 2], [f64; 2], f64)) -> (RoadScene, S2Frame) {
        made_up_area_moved(t, at, size, trees, road, [0.0, 0.0])
    }

    /// `made_up_area` with its ground's shape moved by `by` [m] (the same ground at another
    /// place of the frame).
    pub(crate) fn made_up_area_moved(t: m7_scene::geo::Tangent, at: [f64; 2], size: f64, trees: bool, road: ([f64; 2], [f64; 2], f64), by: [f64; 2]) -> (RoadScene, S2Frame) {
        let made_up_height = |x: f64, z: f64| made_up_height(x - by[0], z - by[1]);
        use m7_scene::format::{CoverGrid, FrameRec, Grid, Road, RoadKind, RoadSample, RoughSpec, Tree, WorldExt};
        let f = S2Frame::of(&t);
        let a = world::GRID_ANCHOR;
        let (x0, z0) = (((at[0] - size / 2.0) / a).floor() * a, ((at[1] - size / 2.0) / a).floor() * a);
        // (whole anchors, at least `size / 2` beyond `at` on every side)
        let size = size + a;
        let hf = |x: f64, z: f64| made_up_height(x, z) as f32;
        let dense = |cell: f64, off: f64, v: &dyn Fn(f64, f64) -> f32| {
            let n = (size / cell) as usize + 1;
            Dense { x0: x0 + off, z0: z0 + off, cell, nx: n, nz: n, h: (0..n * n).map(|k| v(x0 + off + (k % n) as f64 * cell, z0 + off + (k / n) as f64 * cell)).collect() }
        };
        let n = (size / 2.0) as usize + 1;
        let mut grid = Grid::dense(x0, z0, 2.0, n, n, dense(2.0, 0.0, &hf).h);
        grid.far = dense(16.0, 0.0, &hf);
        let n4 = (size / 4.0) as usize;
        let mut cover = CoverGrid::dense(x0, z0, 4.0, n4, n4, vec![3; n4 * n4]);
        cover.far = dense(32.0, 16.0, &|_, _| 3.0);
        let pa = 60.0;
        let (px, pz) = (((x0 - 2000.0) / pa).floor() * pa, ((z0 - 2000.0) / pa).floor() * pa);
        let pn = ((size + 4000.0) / pa) as usize + 2;
        let panorama = Dense { x0: px, z0: pz, cell: pa, nx: pn, nz: pn, h: (0..pn * pn).map(|k| hf(px + (k % pn) as f64 * pa, pz + (k / pn) as f64 * pa)).collect() };
        let mut tr = Vec::new();
        if trees {
            let (i0, i1) = (((x0 + 8.0) / 500.0).ceil() as i64, ((x0 + size - 8.0) / 500.0).floor() as i64);
            let (k0, k1) = (((z0 + 8.0) / 500.0).ceil() as i64, ((z0 + size - 8.0) / 500.0).floor() as i64);
            for k in k0..=k1 {
                for i in i0..=i1 {
                    let (x, z) = (i as f64 * 500.0, k as f64 * 500.0);
                    tr.push(Tree { p: [x as f32, hf(x, z), z as f32], height: 8.0, kind: 0 });
                }
            }
        }
        let (o, d, reach) = road;
        let inside = |p: [f64; 2]| p[0] > x0 + 20.0 && p[0] < x0 + size - 20.0 && p[1] > z0 + 20.0 && p[1] < z0 + size - 20.0;
        let samples: Vec<RoadSample> = (-20_000..20_000)
            .map(|k| (k, [o[0] + 2.0 * k as f64 * d[0], o[1] + 2.0 * k as f64 * d[1]]))
            .filter(|(k, p)| inside(*p) && 2.0 * (*k as f64).abs() <= reach)
            .map(|(k, p)| RoadSample { s: 40_000.0 + 2.0 * k as f64, p, n: [-d[1], d[0]], y: made_up_height(p[0], p[1]), dy: 0.0, hw: [3.5, 3.5], verge: 0.5, crown: 0.0, slope: 0.0, median: 0.0, flags: 0, kerb: [1.5, 1.5], surf: 0 })
            .collect();
        let scene = Scene {
            // (an area is known by its name in the coarse cells it shares; the titles alike)
            name: format!("made-up at {:.0}, {:.0}", at[0], at[1]),
            title: "made-up".into(),
            attribution: Vec::new(),
            notes: Vec::new(),
            zone: 33,
            origin_utm: [0.0, 0.0],
            origin_latlon: [t.lat0, t.lon0],
            start: [at[0], at[1], 0.0],
            sea_level: m7_scene::format::NO_SEA,
            waters: Vec::new(),
            water: Dense::default(),
            grid,
            cover,
            roads: vec![Road { name: "made-up road".into(), kind: RoadKind::Main, osm: Vec::new(), lanes: 2, oneway: false, arrows: true, samples }],
            rails: Vec::new(),
            barriers: Vec::new(),
            railway: Vec::new(),
            minor: Vec::new(),
            trees: tr,
            structures: Vec::new(),
            patches: Vec::new(),
            islands: Vec::new(),
            paint: Vec::new(),
            buildings: Vec::new(),
            walls: Vec::new(),
            props: Vec::new(),
            scenery: Vec::new(),
            // (a place of the map at its point: a start where the road passes near it)
            places: vec![m7_scene::format::Place { name: format!("place at {:.0}, {:.0}", at[0], at[1]), kind: "village".into(), s: 0.0, p: at, start: None }],
            panorama,
            rough: RoughSpec::default(),
            world: WorldExt { frame: Some(FrameRec { lat0: t.lat0, lon0: t.lon0, ne: t.ne, nn: t.nn, p0: f.p0, ex: f.ex, ez: f.ez }), ..Default::default() },
        };
        let terrain = Arc::new(SceneTerrain::new(&scene));
        (RoadScene { scene: scene.into(), terrain, parked: Vec::new() }, f)
    }

    /// A road drawn about 136 km from the frame's centre (the
    /// pictures measured from their corner, `meshes::with_origin`) lands where the same road
    /// does at the centre, vertex for vertex within half a millimetre, and on its felt
    /// ground as closely: drawn in the world's f32 numbers it would be off by up to 4 mm.
    #[test]
    fn drawn_far_from_the_frame_centre_as_at_it() {
        let t = m7_scene::geo::Tangent::cells(37.98, 14.23);
        // (moved by whole 250 m squares, 256 m blocks and 60 m panorama cells)
        let by = [96_000.0, 96_000.0];
        let near = [1000.0, 700.0];
        let far = [near[0] + by[0], near[1] + by[1]];
        let built = |q: [f64; 2], moved: [f64; 2]| {
            let (road, _) = made_up_area_moved(t, q, 1024.0, false, (q, [1.0, 0.0], 1e6), moved);
            let key = ((q[0] / CHUNK).floor() as i32, (q[1] / CHUNK).floor() as i32);
            let o = [key.0 as f64 * CHUNK, key.1 as f64 * CHUNK];
            crate::meshes::with_origin(o, || {
                let sh = road_view::shared(&road.terrain, &road.scene);
                let (x0, z0) = (o[0], o[1]);
                let tiles = road_view::chunk_tiles(&road, &sh, key, road_view::Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]));
                let mut by_layer: BTreeMap<u8, Vec<[f64; 3]>> = BTreeMap::new();
                for ((_, _, layer), b) in tiles.into_layers() {
                    by_layer.entry(layer).or_default().extend(b.pos.iter().map(|p| [p[0] as f64 + o[0] - moved[0], p[1] as f64, p[2] as f64 + o[1] - moved[1]]));
                }
                // (how far the drawn road surface is off the felt one, near the road's line)
                let mut off = 0.0f64;
                for ps in by_layer.values() {
                    for p in ps.iter().filter(|p| (p[2] - (q[1] - moved[1])).abs() < 3.0) {
                        let (x, z) = (p[0] + moved[0], p[2] + moved[1]);
                        off = off.max((p[1] - road.terrain.height_at(x, z)).abs());
                    }
                }
                (by_layer, off)
            })
        };
        let (a, off_a) = built(near, [0.0, 0.0]);
        let (b, off_b) = built(far, by);
        assert!(off_b <= off_a + 5e-4, "drawn road surface off the felt one by {off_b} m far from the centre, {off_a} m at it");
        let mut compared = 0;
        for (layer, pa) in &a {
            let Some(pb) = b.get(layer) else { panic!("layer {layer} drawn at the centre only") };
            assert_eq!(pa.len(), pb.len(), "layer {layer}: {} vertices at the centre, {} far from it", pa.len(), pb.len());
            let worst = pa.iter().zip(pb).map(|(p, q)| (p[0] - q[0]).abs().max((p[2] - q[2]).abs())).fold(0.0, f64::max);
            assert!(worst < 5e-4, "layer {layer}: a vertex {:.2} mm from the centre's", worst * 1000.0);
            compared += pa.len();
        }
        assert!(compared > 1000, "{compared} vertices");
    }

    /// A place far from its level-5 cell's centre, and the frame it lies in.
    fn a_place() -> (m7_scene::geo::Tangent, [f64; 2]) {
        let t = m7_scene::geo::Tangent::cells(37.98, 14.23);
        (t, t.latlon_to_local(37.98, 14.23))
    }

    /// A station is looked for on the routes that have it: beside the end of a shorter
    /// route, it is the longer one's.
    #[test]
    fn a_station_is_on_the_route_that_has_it() {
        use m7_scene::roads::Roads;
        let (ta, qa) = a_place();
        let (mut road, _) = made_up_area(ta, qa, 1024.0, false, (qa, [1.0, 0.0], 40_000.0));
        let first = road.scene.roads[0].samples[0];
        let line = |z: f64, n: usize| (0..n).map(|k| 2.0 * k as f64).map(|s| m7_scene::format::RoadSample { s, p: [qa[0] + s, qa[1] + z], ..first }).collect();
        let short = m7_scene::Road { name: "short".into(), samples: line(300.0, 101), ..road.scene.roads[0].clone() };
        Arc::make_mut(&mut road.scene).roads[0].samples = line(0.0, 201);
        Arc::make_mut(&mut road.scene).roads.push(short);
        road.terrain = Arc::new(SceneTerrain::new(&road.scene));
        let road = Arc::new(road);
        let ids: Vec<u32> = road.routes().iter().map(|r| r.0).collect();
        let by = [qa[0] + 200.0, qa[1] + 300.0];
        assert_eq!(road.route_point(None, 390.0, by), Some((ids[0], [qa[0] + 390.0, qa[1]])));
        assert_eq!(road.route_point(None, 150.0, by).unwrap().0, ids[1], "on both: the nearer");
        assert_eq!(road.route_point(None, 5000.0, by).unwrap().0, ids[1], "on none: the nearest end");
    }

    /// Threads that ask for one felt tile at the same time share the building of it out
    /// (`Drawn::help`): while one is at a square another builds the rest, and the pictures
    /// are those of one thread, in either detail and at the finer cells a chunk near a car is
    /// cut in; asked for again after they were let go, the same again.
    #[test]
    fn a_tile_built_by_several_threads_is_the_one_built_by_one() {
        let root = crate::world_folders::country();
        let (f, q) = (m7_open_format::frame_of(crate::made::cell()), crate::made::middle(crate::made::cell()));
        let c = f.cell(q[0], q[1], TILE_LEVEL);
        for (low, level) in [(false, CHUNK_LEVEL), (true, CHUNK_LEVEL), (true, CHUNK_LEVEL + crate::place::LEVELS)] {
            let one = Bricks::open_uncached(root).unwrap().build_cells(c, low, level, &None).unwrap();
            assert!(!one.is_empty());
            let several = Bricks::open_uncached(root).unwrap();
            let d = several.drawn(c.parent(BRICK_LEVEL)).unwrap();
            let all: Vec<_> = Drawn::squares_in(f.bbox(c)).collect();
            assert!(all.len() > 1);
            let slot = |(i, k): (i32, i32)| d.squares.lock().unwrap().entry((i, k, level, low, 0)).or_default().clone();
            {
                let first = slot(all[0]);
                let at_work = first.lock().unwrap();
                several.drawing(&d, c, &None, |s| d.help(&several.frame, several.face, c, low, level, s, || false));
                assert!(at_work.is_none() && all[1..].iter().all(|&q| slot(q).lock().unwrap().is_some()), "low {low}, level {level}: the others built");
            }
            for again in [false, true] {
                let got: Vec<_> = std::thread::scope(|s| (0..4).map(|_| s.spawn(|| several.cells(c, low, level).unwrap())).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
                for g in got {
                    assert!(*g == one, "low {low}, level {level}, again {again}");
                }
                several.chunks.lock().unwrap().clear();
            }
        }
    }

    /// Whether the segment `a`-`b` crosses the triangle `t`.
    fn crosses(a: [f64; 3], b: [f64; 3], t: [[f64; 3]; 3]) -> bool {
        let sub = |p: [f64; 3], q: [f64; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
        let cross = |p: [f64; 3], q: [f64; 3]| [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
        let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
        let (e, f, d) = (sub(t[1], t[0]), sub(t[2], t[0]), sub(b, a));
        let h = cross(d, f);
        let det = dot(e, h);
        if det.abs() < 1e-12 {
            return false;
        }
        let o = sub(a, t[0]);
        let q = cross(o, e);
        let (u, v, w) = (dot(o, h) / det, dot(d, q) / det, dot(f, q) / det);
        u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&w)
    }

    /// The thing of `layout` nearest to `p`, in words. (A house's sides are 0.1 m thick there, `Layout::road`.)
    pub(crate) fn nearest_thing(layout: &crate::layout::Layout, p: [f64; 2]) -> String {
        use crate::layout::{ObstacleKind, Shape};
        let gap = |o: &crate::layout::Obstacle| match o.shape {
            Shape::Circle { c, r } => (p[0] - c[0]).hypot(p[1] - c[1]) - r,
            Shape::Aabb { c, half } => (0..2).map(|k| ((p[k] - c[k]).abs() - half[k]).max(0.0)).fold(0.0, f64::hypot),
            Shape::Turned { c, half, turn } => { let d = crate::layout::turned_own(c, turn, p); (d[0].abs() - half[0]).max(0.0).hypot((d[1].abs() - half[1]).max(0.0)) },
            Shape::Segment { a, b, r, .. } => {
                let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
                let u = ((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0.0, 1.0);
                (q[0] - u * d[0]).hypot(q[1] - u * d[1]) - r
            }
        };
        let Some(o) = layout.obstacles.iter().min_by(|a, b| gap(a).total_cmp(&gap(b))) else { return "nothing".into() };
        let what = match (o.kind, o.shape) {
            (ObstacleKind::Wall, Shape::Segment { r, .. }) if r == 0.1 => "a house's side".to_string(),
            (kind, _) => format!("{kind:?}"),
        };
        format!("{what}, {:?}", o.shape)
    }

    /// The roadster driven in the right-hand lane, or in the `middle` of the paving, of road `ri` from station `s0` to `s1`, at
    /// up to `kmh`, less where the road bends (0.5 g); against the road's direction when `s1` lies
    /// before `s0`; the obstacles are `layout`'s. It looks 7 m ahead at least, or as far as it goes in 0.9 s
    /// at `kmh`: a slow car keeps to a narrow bend.
    /// Returns the largest contact force [N] with where it was (0: nothing touched), and the
    /// top speed [km/h]; an error: the car did not get to `s1`.
    pub(crate) fn drive_through(t: &Arc<SceneTerrain>, layout: &crate::layout::Layout, ri: usize, s0: f64, s1: f64, kmh: f64, middle: bool) -> Result<(f64, f64, f64), (f64, String)> {
        use crate::controls::shaping::RawInput;
        let mut sim = crate::sim::Sim::new();
        sim.cars[0].car = m7_physics::Car::new(crate::road_eval::road_setup());
        (sim.layout, sim.terrain) = (layout.clone(), t.clone());
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        let way = if s1 < s0 { -1.0 } else { 1.0 };
        let lane = |s: f64| {
            let v = t.samples(ri);
            let q = &v[v.partition_point(|q| q.s < s).min(v.len() - 1)];
            if middle { 0.5 * (q.hw[1] - q.hw[0]) } else { way * crate::scene::lane_offset(q).max(0.0) }
        };
        let (a, yaw, _) = t.road_point(ri, s0, lane(s0));
        let yaw = if way < 0.0 { yaw + std::f64::consts::PI } else { yaw };
        sim.teleport_level(0, a, yaw, t.design_y(ri, s0, lane(s0)));
        let (mut worst, mut top, mut last_shift, mut moved) = ((0.0f64, 0.0), 0.0f64, 0u64, (s0, 0u64));
        // (four minutes, and a second more for every 8 m)
        let last = 240_000 + (125.0 * (s1 - s0).abs()) as u64;
        for tick in 0..last {
            let tl = *sim.cars[0].car.telemetry();
            let cg = sim.cars[0].car.cg_position();
            let f = sim.cars[0].car.chassis_pose().rotation * m7_physics::nalgebra::Vector3::x();
            let (s, d, _) = t.nearest_on(ri, cg.x, cg.z).ok_or((moved.0, "off its road".to_string()))?;
            if way * (s - s1) >= 0.0 {
                return Ok((worst.0, worst.1, top));
            }
            if (s - moved.0).abs() > 1.0 {
                moved = (s, tick);
            } else if tick > moved.1 + 8_000 {
                return Err((s, format!("stuck at s {s:.0}, {:.1} kN", worst.0 / 1e3)));
            }
            let v = tl.speed;
            if (d - lane(s)).abs() > 3.0 {
                return Err((s, format!("left its lane at s {s:.0}, {:.0} km/h", 3.6 * v)));
            }
            top = top.max(3.6 * v);
            let look = (0.9 * v).max((0.25 * kmh).min(7.0));
            let aim = (s + way * look).clamp(t.samples(ri)[0].s, t.samples(ri).last().unwrap().s);
            let (tp, _, _) = t.road_point(ri, aim, lane(aim));
            let fl = f.x.hypot(f.z).max(1e-9);
            let (fh, rel) = ([f.x / fl, f.z / fl], [tp[0] - cg.x, tp[1] - cg.z]);
            let alpha = (rel[0] * -fh[1] + rel[1] * fh[0]).atan2(rel[0] * fh[0] + rel[1] * fh[1]);
            let delta = (2.0 * sim.cars[0].car.params().wheelbase * alpha.sin() / look).atan();
            let full = sim.cars[0].kind.autodrive_full_lock(&sim.cars[0].car);
            // (every 2 m: a street's corner is over in 3)
            let bend = (1..34).map(|k| {
                let q = s + way * 2.0 * k as f64;
                let d = t.road_point(ri, q + 3.0, 0.0).1 - t.road_point(ri, q, 0.0).1;
                ((d + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI).abs() / 3.0
            });
            let e = (kmh / 3.6).min((0.5 * 9.81 / bend.fold(1e-4, f64::max)).sqrt()) - v;
            let raw = RawInput { steer: (delta / full).clamp(-1.0, 1.0), throttle: (0.2 + 0.25 * e).clamp(0.0, 1.0), brake: (-0.25 * e - 0.2).clamp(0.0, 1.0), direct_pedals: true, direct_steer: true, ..Default::default() };
            if tick >= last_shift + 1000 || tick == 0 {
                let top_gear = sim.cars[0].car.params().driveline.ratios.len() as i32;
                let up = tl.gear <= 0 || (tl.rpm > 5500.0 && tl.gear < top_gear);
                if up || (tl.rpm < 1800.0 && tl.gear > 1) {
                    sim.cars[0].queue_shift(up);
                    last_shift = tick;
                }
            }
            sim.tick(&raw);
            let force: f64 = sim.cars[0].contacts_debug().iter().map(|c| c.force.norm()).sum();
            if force > 0.0 && worst.0 == 0.0 {
                let p = sim.cars[0].contacts_debug()[0].point;
                eprintln!("TOUCHED at ({:.2}, {:.2}, {:.2}), {:.0} km/h: {}", p.x, p.y, p.z, 3.6 * v, nearest_thing(layout, [p.x, p.z]));
            }
            if force > worst.0 {
                worst = (force, s);
            }
        }
        Err((moved.0, format!("not at s {s1:.0} after {} s", last / 1000)))
    }

    /// Every main road of the bricks at $M7_BRICKS is driven in the lane at up to 80 km/h, one that
    /// is not one-way both ways, and the roadster touches nothing. $M7_TILES: these bricks alone
    /// (tokens, a comma between them).
    #[test]
    #[ignore = "needs folders or zips of scene bricks in $M7_BRICKS; minutes"]
    fn main_roads_are_driven_both_ways_without_contact() {
        use m7_scene::format::{flags, RoadKind};
        let only = std::env::var("M7_TILES").ok();
        let regions = regions(Path::new(&std::env::var("M7_BRICKS").expect("M7_BRICKS"))).unwrap();
        let mut all: Vec<(&Arc<Bricks>, Cell)> = regions.iter().flat_map(|b| b.brick_cells().into_iter().filter_map(Cell::from_id).map(move |c| (b, c))).collect();
        all.retain(|(_, c)| only.as_ref().is_none_or(|o| o.split(',').any(|t| t == c.token())));
        let (next, wrong, metres) = (std::sync::atomic::AtomicUsize::new(0), std::sync::Mutex::new(Vec::new()), std::sync::Mutex::new(0.0));
        std::thread::scope(|threads| {
            for _ in 0..4 {
                threads.spawn(|| {
                    while let Some(&(b, c)) = all.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let d = b.drawn(c).unwrap();
                        let t = &d.road.terrain;
                        let layout = crate::layout::Layout::road_scene(&d.road);
                        for (ri, r) in d.road.scene.roads.iter().enumerate().filter(|(_, r)| r.kind == RoadKind::Main) {
                            let open: Vec<f64> = r.samples.iter().filter(|q| q.flags & flags::CLOSED == 0).map(|q| q.s).collect();
                            let (Some(a), Some(z)) = (open.first(), open.last()) else { continue };
                            let (a, z) = (a + 5.0, z - 5.0);
                            if z - a < 30.0 {
                                continue;
                            }
                            for (from, to) in [(a, z), (z, a)].into_iter().take(if r.oneway { 1 } else { 2 }) {
                                *metres.lock().unwrap() += z - a;
                                let said = match drive_through(t, &layout, ri, from, to, 80.0, false) {
                                    Ok((f, _, top)) if f == 0.0 => {
                                        eprintln!("DRIVEN {} {}: {from:.0} to {to:.0}, up to {top:.0} km/h", c.token(), r.name);
                                        continue;
                                    }
                                    Ok((f, s, _)) => (s, format!("touched something, {:.1} kN", f / 1e3)),
                                    Err(e) => e,
                                };
                                let p = t.road_point(ri, said.0, 0.0).0;
                                wrong.lock().unwrap().push(format!("{} {} from {from:.0} to {to:.0}: {} at {:.1} {:.1}", c.token(), r.name, said.1, p[0], p[1]));
                            }
                        }
                    }
                });
            }
        });
        let (wrong, metres) = (wrong.into_inner().unwrap(), metres.into_inner().unwrap());
        eprintln!("{} bricks, {:.1} km driven\n{}", all.len(), 1e-3 * metres, wrong.join("\n"));
        assert!(metres > 0.0, "no main road");
        assert!(wrong.is_empty(), "{} drives of main roads go wrong", wrong.len());
    }

    /// What is wrong in the tunnels of one road: lines of sight cut (all pictures and bricks
    /// together), solids in a car's way and how near one comes to a car's middle [m] (`CAR`,
    /// 0.85: just clear), whether a car does not come through untouched, and the stations
    /// between which all of it lies.
    #[derive(Clone, Copy, Debug)]
    struct Fault {
        cut: usize,
        solids: usize,
        nearest: f64,
        undriven: bool,
        s: [f64; 2],
    }

    impl Default for Fault {
        fn default() -> Fault {
            Fault { cut: 0, solids: 0, nearest: 0.85, undriven: false, s: [f64::MAX, f64::MIN] }
        }
    }

    impl Fault {
        fn reach(&mut self, s: f64) -> &mut Fault {
            self.s = [self.s[0].min(s), self.s[1].max(s)];
            self
        }

        /// Whether this is worse than `held`, in any one figure (the nearest solid to a
        /// centimetre, for the frame a wall is stored in; the stations to a metre).
        fn worse_than(&self, held: &Fault) -> bool {
            self.cut > held.cut
                || self.solids > held.solids
                || self.nearest < held.nearest - 0.01
                || (self.undriven && !held.undriven)
                || self.s[0] < held.s[0] - 1.0
                || self.s[1] > held.s[1] + 1.0
        }
    }

    /// A known fault is worse as soon as one of its figures is.
    #[test]
    fn a_known_tunnel_fault_is_held_in_every_figure() {
        let held = Fault { cut: 10, solids: 2, nearest: 0.3, undriven: false, s: [20.0, 30.0] };
        assert!(!held.worse_than(&held));
        assert!(!Fault::default().worse_than(&held), "closed");
        for worse in [
            Fault { cut: 11, ..held },
            Fault { solids: 3, ..held },
            Fault { nearest: 0.28, ..held },
            Fault { undriven: true, ..held },
            Fault { s: [18.0, 30.0], ..held },
            Fault { s: [20.0, 32.0], ..held },
        ] {
            assert!(worse.worse_than(&held), "{worse:?}");
        }
    }

    /// The tunnels known not to be clear: the road's number, its name, its faults on the
    /// bricks of 24 December 2026 and what closes them.
    const KNOWN: [(u32, &str, Fault, &str); 7] = {
        const HOUSE: &str = "the baker opening a house where a road passes under it";
        const fn arch(cut: usize, solids: usize, nearest: f64, s: [f64; 2]) -> Fault {
            Fault { cut, solids, nearest, undriven: true, s }
        }
        [
            (1877583449, "Vicolo Tortuoso", arch(300, 10, -0.06, [29.0, 58.0]), HOUSE),
            (2206721891, "Vicolo Doppio", arch(180, 12, -0.07, [23.0, 35.0]), HOUSE),
            (3495194353, "Vicolo del Portico", arch(378, 13, -0.13, [0.0, 10.0]), HOUSE),
            (4155238312, "Via Ferrera", arch(600, 21, -0.08, [11.0, 35.0]), HOUSE),
            (4173827250, "Vicolo Scuro", arch(174, 14, -0.01, [19.0, 31.0]), HOUSE),
            (532575039, "Via G. Bettinazzi", arch(196, 11, -0.05, [4.0, 12.0]), HOUSE),
            // (a garden wall crossing over the tunnel: beside the bore the ground is dug down to
            // the tunnel's floor, and there the wall's foot goes down with it)
            (3120583064, "the unnamed road, s 8719", Fault { cut: 0, solids: 1, nearest: 0.71, undriven: false, s: [8719.0, 8719.0] }, "the finished ground, which stays above a tunnel's roof"),
        ]
    };

    /// Every road tunnel in the bricks at $M7_BRICKS, streets apart, is open and paved as drawn:
    /// nothing crosses the lines along its lanes from 4 m before a mouth to 4 m inside, and its road
    /// is there, and felt there, over its whole length. (Quick; every tunnel, driven and looked through, is
    /// `every_tunnel_is_clear_to_drive_and_see_through`. The streets' are passages under houses.)
    #[test]
    #[ignore = "needs folders or zips of scene bricks in $M7_BRICKS; two minutes"]
    fn every_tunnel_is_open_and_paved() {
        use m7_scene::format::{flags, StructKind};
        const REACH: f64 = 4.0;
        // (a retaining wall's foot or the cut rock's edge shows within 1.5 m of the lane's edge: 38.033002, 14.026880; 45.887538, 10.837609; 45.856992, 10.833229)
        const KNOWN: [[f64; 2]; 3] = [[-88278.3, -39239.1], [97695.5, -9701.7], [97408.9, -6301.3]];
        let key = |x: f64, z: f64| ((x / CHUNK).floor() as i32, (z / CHUNK).floor() as i32);
        let bucket = |x: f64, z: f64| ((x / 4.0).floor() as i64, (z / 4.0).floor() as i64);
        let (mut mouths, mut points, mut bad) = (0, 0, BTreeSet::new());
        for b in regions(Path::new(&std::env::var("M7_BRICKS").expect("M7_BRICKS"))).unwrap().iter() {
            for c in b.brick_cells().into_iter().filter_map(Cell::from_id) {
                let d = b.drawn(c).unwrap();
                let t = &d.road.terrain;
                let sh = road_view::shared(t, &d.road.scene);
                // (the lines, with the mouth; the places on the road, each with whether it is drawn)
                let (mut lines, mut floor) = (Vec::new(), Vec::new());
                let mut keys = BTreeSet::new();
                for ri in (0..t.road_count()).filter(|&ri| !t.is_street(ri)) {
                    let q = t.samples(ri);
                    for g in t.gaps(ri).iter().filter(|g| g.kind == StructKind::Tunnel) {
                        for m in q.iter().filter(|m| (m.s as i64) % 2 == 0 && m.s > g.s[0] && m.s < g.s[1] && b.frame.cell(m.p[0], m.p[1], BRICK_LEVEL) == c) {
                            for off in [0.5 - m.hw[0], 0.0, m.hw[1] - 0.5] {
                                let p = [m.p[0] + off * m.n[0], m.p[1] + off * m.n[1]];
                                let (y, felt) = (t.design_y(ri, m.s, off), t.level_height(p[0], p[1], t.design_y(ri, m.s, off) + 0.3));
                                if (felt - y).abs() > 0.3 {
                                    bad.insert(format!("{} road {} s {:.0} at {:.1}, {:.1}: felt {:+.1} m off its floor", c.token(), t.piece(ri).id, m.s, p[0], p[1], felt - y));
                                }
                                floor.push((ri, m.s, [p[0], t.design_y(ri, m.s, off), p[1]], false));
                                keys.extend([-3.0, 3.0].into_iter().flat_map(|x| [-3.0, 3.0].map(|z| key(p[0] + x, p[1] + z))));
                            }
                        }
                        for (at, end, into) in [(g.s[0], &q[0], 1.0), (g.s[1], &q[q.len() - 1], -1.0)] {
                            let p = t.road_point(ri, at, 0.0).0;
                            // (not where the road is closed, or goes on in another brick)
                            let last = (at - end.s) * into <= 1.0;
                            if b.frame.cell(p[0], p[1], BRICK_LEVEL) != c || last && end.flags & flags::ATTACHED == 0 {
                                continue;
                            }
                            mouths += 1;
                            if KNOWN.iter().any(|k| (k[0] - p[0]).hypot(k[1] - p[1]) < 2.0) {
                                continue;
                            }
                            let m = q.iter().min_by(|x, y| (x.s - at).abs().total_cmp(&(y.s - at).abs())).unwrap();
                            let on = [m.n[1] * into, -m.n[0] * into];
                            // (over a crest in the road, under the vault)
                            for up in [1.5, 2.6] {
                                for off in (0..=(m.hw[0] + m.hw[1] - 1.4).max(0.0) as usize).map(|k| 0.7 - m.hw[0] + k as f64) {
                                    let e = |a: f64| [p[0] + off * m.n[0] + a * on[0], t.design_y(ri, at, off) + up, p[1] + off * m.n[1] + a * on[1]];
                                    lines.push((e(-REACH), e(REACH), format!("{} at {:.1}, {:.1}: shut at {off:+.1} m, {up} m up", c.token(), p[0], p[1])));
                                }
                            }
                            keys.extend([-10.0, 10.0].into_iter().flat_map(|x| [-10.0, 10.0].map(|z| key(p[0] + x, p[1] + z))));
                        }
                    }
                }
                let mut near: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
                floor.iter().enumerate().for_each(|(i, f)| near.entry(bucket(f.2[0], f.2[2])).or_default().push(i));
                for k in keys {
                    for (_, mesh, _) in road_view::build_chunk(&d.road, &sh, k) {
                        let mesh = mesh.with_duplicated_vertices();
                        let Some(bevy::mesh::VertexAttributeValues::Float32x3(v)) = mesh.attribute(bevy::mesh::Mesh::ATTRIBUTE_POSITION) else { continue };
                        for w in v.chunks(3) {
                            let w: [[f64; 3]; 3] = std::array::from_fn(|i| [k.0 as f64 * CHUNK + w[i][0] as f64, w[i][1] as f64, k.1 as f64 * CHUNK + w[i][2] as f64]);
                            bad.extend(lines.iter().filter(|l| crossed(l.0, l.1, &w)).map(|l| l.2.clone()));
                            let (lo, hi) = (|i: usize| w.iter().map(|p| p[i]).fold(f64::MAX, f64::min), |i: usize| w.iter().map(|p| p[i]).fold(f64::MIN, f64::max));
                            let ((x0, z0), (x1, z1)) = (bucket(lo(0), lo(2)), bucket(hi(0), hi(2)));
                            for i in (x0..=x1).flat_map(|x| (z0..=z1).map(move |z| (x, z))).filter_map(|n| near.get(&n)).flatten() {
                                let f = &mut floor[*i];
                                let at = |up: f64| [f.2[0], f.2[1] + up, f.2[2]];
                                f.3 |= crossed(at(-0.3), at(0.3), &w);
                            }
                        }
                    }
                }
                points += floor.len();
                bad.extend(floor.iter().filter(|f| !f.3).map(|f| format!("{} road {} s {:.0} at {:.1}, {:.1}: no road", c.token(), t.piece(f.0).id, f.1, f.2[0], f.2[2])));
            }
        }
        eprintln!("{mouths} mouths, {points} places on the roads");
        assert!(mouths > 10 && points > 1000, "{mouths} mouths, {points} places");
        assert!(bad.is_empty(), "{} faults:\n{}", bad.len(), bad.into_iter().collect::<Vec<_>>().join("\n"));
    }

    /// Whether the line from `a` to `b` goes through the triangle.
    fn crossed(a: [f64; 3], b: [f64; 3], w: &[[f64; 3]; 3]) -> bool {
        let sub = |p: [f64; 3], q: [f64; 3]| std::array::from_fn::<f64, 3, _>(|i| p[i] - q[i]);
        let cross = |p: [f64; 3], q: [f64; 3]| [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
        let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
        let n = cross(sub(w[1], w[0]), sub(w[2], w[0]));
        let (da, db) = (dot(sub(a, w[0]), n), dot(sub(b, w[0]), n));
        let f = da / (da - db);
        let p = std::array::from_fn(|i| a[i] + f * (b[i] - a[i]));
        da * db < 0.0 && (0..3).all(|i| dot(cross(sub(w[(i + 1) % 3], w[i]), sub(p, w[i])), n) >= 0.0)
    }

    /// Every road tunnel of the bricks at $M7_BRICKS (folders or zips, a comma between them)
    /// is clear from `BEYOND` before one mouth to as far past the other: nothing drawn, in
    /// either detail and at the pieces near a car, stands across the lines a driver looks
    /// along, nothing solid is in the way of a car in any lane, and the roadster drives
    /// through at up to 90 km/h and touches nothing. A road that ends in its
    /// tunnel is closed there on purpose (`structures_view::tunnel`): looked at up to its end.
    /// The ground seen from afar (levels 13 and 9) is not looked at. The places of `KNOWN` are
    /// held to the figures there: worse than that fails.
    #[test]
    #[ignore = "needs folders or zips of scene bricks in $M7_BRICKS; minutes"]
    fn every_tunnel_is_clear_to_drive_and_see_through() {
        use crate::layout::{Layout, Shape};
        use m7_scene::format::{flags, StructKind};
        /// Looked at this far outside the mouths [m].
        const BEYOND: f64 = 8.0;
        /// The lines of sight's pieces [m].
        const STEP: f64 = 2.0;
        /// How high over the road they run [m] (the last under the vault, whose crown is 5 m up).
        const EYES: [f64; 4] = [0.7, 1.5, 2.6, 3.9];
        /// Half a car's width and the heights of its body over the road [m] (the widest
        /// driven car is 1.7 m; the minibus is let through by the sight lines).
        const CAR: f64 = 0.85;
        const BODY: [f64; 2] = [0.25, 1.3];
        /// The buckets the triangles are kept in [m].
        const CELL: f64 = 4.0;
        let roots = std::env::var("M7_BRICKS").expect("M7_BRICKS");
        let (mut tunnels, mut metres) = (BTreeSet::new(), 0.0);
        // (what is wrong with each road of each folder: `Fault`)
        let mut faults: BTreeMap<(String, u32), Fault> = BTreeMap::new();
        let mut roads = BTreeSet::new();
        let (mut seen, mut solid, mut undriven) = (BTreeMap::new(), BTreeMap::new(), BTreeSet::new());
        let regions: Vec<Arc<Bricks>> = roots.split(',').flat_map(|r| regions(Path::new(r)).unwrap().to_vec()).collect();
        for b in regions {
            // (the region)
            let root = b.cell.token();
            let mut bricks: Vec<Cell> = b.brick_cells().into_iter().filter_map(Cell::from_id).collect();
            bricks.sort();
            for c in bricks {
                let d = b.drawn(c).unwrap();
                let t = &d.road.terrain;
                let mut lines = Vec::new();
                for ri in 0..t.road_count() {
                    for g in t.gaps(ri).iter().filter(|g| g.kind == StructKind::Tunnel) {
                        // (stations are the whole road's, of which the brick has a part)
                        let (q, whole) = (t.samples(ri), t.piece(ri));
                        let (first, last) = (&q[0], q.last().unwrap());
                        let dead = |end: &m7_scene::RoadSample, cut: u8| whole.cut & cut == 0 && end.flags & flags::ATTACHED == 0;
                        let s0 = if dead(first, 1) && g.s[0] <= whole.s0 + 1.0 { g.s[0] + 1.0 } else { g.s[0] - BEYOND };
                        let s1 = if dead(last, 2) && g.s[1] >= whole.s1 - 1.0 { g.s[1] - 1.0 } else { g.s[1] + BEYOND };
                        let (s0, s1) = (s0.max(first.s), s1.min(last.s));
                        let name = format!("{} {}", t.piece(ri).id, d.road.scene.structures[g.index].name);
                        let mut any = false;
                        for k in 0..((s1 - s0) / STEP) as usize {
                            let s = s0 + STEP * k as f64;
                            let p = t.road_point(ri, s, 0.0).0;
                            if b.frame.cell(p[0], p[1], BRICK_LEVEL) != c {
                                continue;
                            }
                            any = true;
                            metres += STEP;
                            lines.push((ri, s, g.half, name.clone(), g.index));
                        }
                        if any {
                            tunnels.insert((root.to_string(), name, g.index));
                            roads.insert((root.clone(), t.piece(ri).id));
                        }
                    }
                }
                if lines.is_empty() {
                    continue;
                }
                let hw_at = |ri: usize, s: f64| {
                    let v = t.samples(ri);
                    v[v.partition_point(|q| q.s < s).min(v.len() - 1)].hw
                };
                let at = |ri: usize, s: f64, off: f64, up: f64| {
                    let p = t.road_point(ri, s, off).0;
                    [p[0], t.design_y(ri, s, off) + up, p[1]]
                };
                // What is solid: nothing within half a car of a car's middle, wherever on the
                // road it drives.
                let layout = Layout::road_scene(&d.road);
                for (ri, s, half, name, _) in &lines {
                    let hw = hw_at(*ri, *s);
                    let (l, r) = (-hw[0].min(half[0]) + CAR + 0.1, hw[1].min(half[1]) - CAR - 0.1);
                    let n = ((r - l).max(0.0) / CAR).ceil() as usize;
                    for off in (0..=n).map(|k| if n == 0 { 0.5 * (l + r) } else { l + (r - l) * k as f64 / n as f64 }) {
                        // (every quarter of a metre up to the next line)
                        for p in (0..8).map(|k| at(*ri, *s + 0.25 * k as f64, off, 0.0)) {
                            for o in &layout.obstacles {
                                let (away, y) = match o.shape {
                                    Shape::Segment { a, b, r, y } => {
                                        let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[2] - a[1]]);
                                        let f = ((ab[0] * ap[0] + ab[1] * ap[1]) / (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-12)).clamp(0.0, 1.0);
                                        ((ap[0] - f * ab[0]).hypot(ap[1] - f * ab[1]) - r, y)
                                    }
                                    Shape::Turned { c, half, turn } => ({ let d = crate::layout::turned_own(c, turn, [p[0], p[2]]); (d[0].abs() - half[0]).max(0.0).hypot((d[1].abs() - half[1]).max(0.0)) }, [f64::MIN, f64::MAX]),
                                    Shape::Circle { c, r } => ((p[0] - c[0]).hypot(p[2] - c[1]) - r, [f64::MIN, f64::MAX]),
                                    Shape::Aabb { c, half } => (((p[0] - c[0]).abs() - half[0]).max(0.0).hypot(((p[2] - c[1]).abs() - half[1]).max(0.0)), [f64::MIN, f64::MAX]),
                                };
                                if away < CAR && y[0] < p[1] + BODY[1] && y[1] > p[1] + BODY[0] {
                                    let key = format!("{} {name}: {:?} {:.1?}, brick {}", root.rsplit('/').next().unwrap(), o.kind, o.shape, c.token());
                                    let f = faults.entry((root.clone(), t.piece(*ri).id)).or_default().reach(*s);
                                    f.nearest = f.nearest.min(away);
                                    f.solids += !solid.contains_key(&key) as usize;
                                    let e = solid.entry(key).or_insert((away, *s, off));
                                    if away < e.0 {
                                        *e = (away, *s, off);
                                    }
                                }
                            }
                        }
                    }
                }
                // Driven through, from as far before as the brick has the road (100 m at most).
                let mut runs: BTreeMap<(usize, usize, &str), [f64; 2]> = BTreeMap::new();
                for (ri, s, _, name, st) in &lines {
                    let r = runs.entry((*ri, *st, name)).or_insert([*s, *s]);
                    *r = [r[0].min(*s), r[1].max(*s)];
                }
                for ((ri, _, name), r) in runs {
                    let from = (r[0] - 100.0).max(t.samples(ri)[0].s + 3.0).min(r[0]);
                    // (a road closed off at its end is driven up to 5 m before that)
                    let mut stuck = |s: f64, why: String| {
                        faults.entry((root.clone(), t.piece(ri).id)).or_default().reach(s).undriven = true;
                        undriven.insert(why);
                    };
                    let to = r[1].min(t.samples(ri).iter().rev().find(|q| q.flags & flags::CLOSED == 0).map_or(from, |q| q.s) - 5.0);
                    if to <= from + 1.0 {
                        stuck(r[0], format!("{name} s {:.0} to {:.0}: too little of its road in brick {}", r[0], r[1], c.token()));
                        continue;
                    }
                    match drive_through(t, &layout, ri, from, to, 90.0, false) {
                        Ok((f, s, top)) => {
                            eprintln!("DRIVEN {name}: s {from:.0} to {to:.0}, up to {top:.0} km/h, contact {:.1} kN", f / 1e3);
                            if f > 0.0 {
                                stuck(s, format!("{name}: the car touched something at s {s:.0}, {:.1} kN", f / 1e3));
                            }
                        }
                        Err((s, e)) => {
                            stuck(s, format!("{name}: not driven through from s {from:.0}: {e}"));
                        }
                    }
                }
                // What is drawn: every tile the lines run through or that has a piece of its
                // ground reaching over its edge to them (a piece's strips go whole to the cell
                // of its middle).
                let round = |p: [f64; 2]| [-40.0, 0.0, 40.0].into_iter().flat_map(move |x| [-40.0, 0.0, 40.0].map(|z| [p[0] + x, p[1] + z]));
                let held = b.brick_cells();
                let tiles: BTreeSet<Cell> = lines.iter().flat_map(|l| round(t.road_point(l.0, l.1, 0.0).0)).map(|p| b.frame.cell(p[0], p[1], TILE_LEVEL)).filter(|k| held.contains(&k.parent(BRICK_LEVEL).id())).collect();
                for (low, level) in [(false, CHUNK_LEVEL), (true, CHUNK_LEVEL), (false, CHUNK_LEVEL + crate::place::LEVELS), (true, CHUNK_LEVEL + crate::place::LEVELS)] {
                    let mut near: HashMap<(i32, i32), Vec<([[f64; 3]; 3], u8, bool)>> = HashMap::new();
                    let bucket = |v: f64| (v / CELL).floor() as i32;
                    for &tile in &tiles {
                        for (&(i, j), o) in b.cells(tile, low, level).unwrap().iter() {
                            let mut o = o.clone();
                            world_bake::expand(&mut o, world_bake::build_origin(&b.frame, Cell { face: b.face, level, i, j }));
                            for part in &o.parts {
                                for (n, q) in part.pos.chunks_exact(3).enumerate() {
                                    let q: [[f64; 3]; 3] = std::array::from_fn(|k| std::array::from_fn(|a| o.reference[a] + q[k][a] as f64));
                                    let strip = part.col[3 * n] == m7_scene::picture::quantise_colour(road_view::SKIRT);
                                    let span = |a: usize| (q.iter().map(|v| v[a]).fold(f64::MAX, f64::min), q.iter().map(|v| v[a]).fold(f64::MIN, f64::max));
                                    let (x, z) = (span(0), span(2));
                                    for bi in bucket(x.0)..=bucket(x.1) {
                                        for bk in bucket(z.0)..=bucket(z.1) {
                                            near.entry((bi, bk)).or_default().push((q, part.group, strip));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    for (ri, s, half, name, _) in &lines {
                        let hw = hw_at(*ri, *s);
                        let off = |f: f64| f * if f < 0.0 { half[0].min(hw[0]) } else { half[1].min(hw[1]) };
                        // (along the road, and once across it: a sheet that runs along it)
                        let along = [-0.6, -0.3, 0.0, 0.3, 0.6].map(|f| (off(f), off(f), STEP));
                        for (l, r, on) in along.into_iter().chain([(off(-0.6), off(0.6), 0.0)]) {
                            for up in EYES {
                                let (p, q) = (at(*ri, *s, l, up), at(*ri, *s + on, r, up));
                                let keys: BTreeSet<_> = (0..=8).map(|k| k as f64 / 8.0).map(|u| (bucket(p[0] + u * (q[0] - p[0])), bucket(p[2] + u * (q[2] - p[2])))).collect();
                                for (_, group, strip) in keys.iter().filter_map(|k| near.get(k)).flatten().filter(|h| crosses(p, q, h.0)) {
                                    let e = seen.entry(format!("{} {name}, {} at level {level}, {}", root.rsplit('/').next().unwrap(), if low { "low" } else { "full" }, if *strip { "earth strip".into() } else { format!("group {group}") })).or_insert((0, *s, *s, p));
                                    *e = (e.0 + 1, e.1.min(*s), e.2.max(*s), e.3);
                                    faults.entry((root.clone(), t.piece(*ri).id)).or_default().reach(*s).cut += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        eprintln!("{} tunnels, {metres:.0} m", tunnels.len());
        for (k, (n, s0, s1, p)) in &seen {
            eprintln!("SEEN {k}: {n} lines cut, s {s0:.0} to {s1:.0}, first at ({:.1}, {:.1}, {:.1})", p[0], p[1], p[2]);
        }
        for (k, (away, s, off)) in &solid {
            eprintln!("SOLID {k}: {away:.2} m from a car's middle at s {s:.0}, {off:.1} m off the road's");
        }
        for u in &undriven {
            eprintln!("UNDRIVEN {u}");
        }
        assert!(!tunnels.is_empty(), "no tunnel in {roots}");
        let mut worse = Vec::new();
        for (key, f) in &faults {
            match KNOWN.iter().find(|k| k.0 == key.1) {
                Some(&(_, name, held, closes)) => {
                    eprintln!("KNOWN {name}: {f:.2?} (held to {held:.2?}); closed by {closes}");
                    if f.worse_than(&held) {
                        worse.push(format!("{} {name}, worse: {f:.2?}, held to {held:.2?}", key.0));
                    }
                }
                None => worse.push(format!("{} road {}: {f:.2?}", key.0, key.1)),
            }
        }
        for (_, name, ..) in KNOWN.iter().filter(|k| roads.iter().any(|r| r.1 == k.0) && !faults.keys().any(|f| f.1 == k.0)) {
            eprintln!("CLOSED {name}: nothing wrong there any more, take it off the list");
        }
        assert!(worse.is_empty(), "{}", worse.join("\n"));
    }

    /// A street through a junction's paved patch, in a brick far from the frame's centre,
    /// is drawn once there: the patch's paving, with the street's ribbon left to it (the
    /// patch's rectangle measured from the picture's origin, as its vertices are).
    #[test]
    fn a_street_through_a_junction_patch_is_drawn_once_in_a_brick() {
        let (ta, qa) = a_place();
        let (road0, f) = made_up_area(ta, qa, 1024.0, false, (qa, [1.0, 0.0], 1e6));
        let mut scene = (*road0.scene).clone();
        scene.roads[0].kind = m7_scene::format::RoadKind::Street;
        // (a patch 20 m square round the place, paved all over, at the street's height)
        let (cell, n) = (0.5, 41);
        let (x0, z0) = ((qa[0] / cell).round() * cell - 10.0, (qa[1] / cell).round() * cell - 10.0);
        let h = (0..n * n).map(|k| made_up_height(x0 + (k % n) as f64 * cell, z0 + (k / n) as f64 * cell) as f32).collect();
        scene.patches.push(m7_scene::format::Patch { x0, z0, cell, nx: n, nz: n, h, sdf: vec![-3.0; n * n], blend: 1.0, kerb: vec![0.0; n * n], within: vec![] }.into());
        let terrain = Arc::new(SceneTerrain::new(&scene));
        let road = RoadScene { scene: scene.into(), terrain, parked: Vec::new() };
        let tile = f.cell(qa[0], qa[1], TILE_LEVEL);
        assert_ne!(world_bake::build_origin(&f, tile), [0.0, 0.0], "drawn from the brick's corner");
        let sh = road_view::shared(&road.terrain, &road.scene);
        let pics = brick_pictures(&road, &sh, &f, tile.face, tile, false);
        // (a point on the street inside the patch, off the patch's lattice lines)
        let p = [qa[0] + 0.3, qa[1] + 0.2];
        let y = made_up_height(p[0], p[1]);
        let mut over: Vec<(u8, f64)> = Vec::new();
        for o in pics.values() {
            for part in &o.parts {
                for tri in part.pos.chunks_exact(3) {
                    let q: Vec<[f64; 3]> = tri.iter().map(|v| [v[0] as f64 + o.reference[0], v[1] as f64 + o.reference[1], v[2] as f64 + o.reference[2]]).collect();
                    let side = |a: [f64; 3], b: [f64; 3]| (b[0] - a[0]) * (p[1] - a[2]) - (b[2] - a[2]) * (p[0] - a[0]);
                    let d = [side(q[0], q[1]), side(q[1], q[2]), side(q[2], q[0])];
                    let ym = (q[0][1] + q[1][1] + q[2][1]) / 3.0;
                    if (d.iter().all(|&v| v > 0.0) || d.iter().all(|&v| v < 0.0)) && (ym - y).abs() < 0.3 {
                        over.push((part.group, ym - y));
                    }
                }
            }
        }
        assert_eq!(over.len(), 1, "surfaces over a point of the street in the patch (group, height over the ground): {over:?}");
    }

    /// A chunk's rails in a brick's picture are a draw group of their own, the triangles
    /// `rails_view` makes from the rail lines of the world tile in memory (what it does when one
    /// is bent), each piece in one chunk; and a bend is drawn there.
    #[test]
    fn a_bricks_rails_are_the_ones_its_tile_holds() {
        use crate::rails_view::Ground;
        // (the made-up country has a guard rail wherever the ground falls beside its road)
        let root = crate::world_folders::country();
        let bricks = Bricks::open_uncached(root).unwrap();
        let f = bricks.frame;
        let (mut pieces, mut chunks) = ([0; 2], 0);
        let mut mid = [0.0; 2];
        for c in crate::made::cell().children(TILE_LEVEL - BRICK_LEVEL) {
            let tile = bricks.tile(c).unwrap();
            let layout = crate::layout::Layout::road(&tile.scene);
            if let Some(l) = tile.scene.rails.first() {
                let p = l.pts[l.pts.len() / 2];
                mid = [p[0], p[2]];
            }
            for low in [false, true] {
                for o in bricks.build_chunks(c, low).unwrap().into_values() {
                    let Some(p) = o.parts.iter().find(|p| p.group == road_view::LAYER_RAILS) else { continue };
                    let ground = Ground::cell(&f, o.cell, o.reference);
                    let ps = ground.linked_from(&tile.scene.rails, &layout);
                    let mut changes = crate::changes::Changes::default();
                    let made = |changes: &crate::changes::Changes| {
                        let (m, n, bent) = ground.mesh(&ps, (changes, At::Now));
                        let Some(bevy::mesh::VertexAttributeValues::Float32x3(v)) = m.attribute(bevy::prelude::Mesh::ATTRIBUTE_POSITION) else { panic!("a mesh of rails") };
                        (v.clone(), n, bent)
                    };
                    let (v, n, bent) = made(&changes);
                    // (the same triangles: the brick and its tile list their rails in orders of their own)
                    let set = |v: &[[f32; 3]]| {
                        let mut t: Vec<[u32; 9]> = v.chunks_exact(3).map(|t| std::array::from_fn(|k| t[k / 3][k % 3].to_bits())).collect();
                        t.sort_unstable();
                        t
                    };
                    assert!(set(&v) == set(&p.pos) && bent == 0, "chunk {}", o.cell.token());
                    crate::contact::spread_dent(&layout, &mut changes, crate::rails_view::tests::obstacle(&ps[ps.len() / 2], &layout), 0, 1.0, 1.0, 0);
                    let (_, more, bent) = made(&changes);
                    assert!(more > n && bent > 0, "chunk {}: a bend is drawn", o.cell.token());
                    pieces[low as usize] += ps.len();
                    chunks += 1;
                }
            }
        }
        assert!(pieces[0] == pieces[1] && pieces[0] > 100 && chunks >= 6, "{pieces:?} pieces in {chunks} chunks, near and mid");

        // The same in the game, its tiles read as it drives: a chunk's rails are drawn anew
        // from the tile in memory once one is bent.
        use crate::changes::At;
        use crate::rails_view::{bend_rails, ChunkRails};
        use bevy::prelude::{Assets, Mesh, Mesh3d};
        let world = Arc::new(crate::world_store::World::open(root, None).unwrap());
        let mut sim = crate::sim::Sim::new();
        sim.layout = world.layout();
        sim.terrain = world.terrain.clone();
        sim.scene = crate::scene::SceneId::World;
        sim.world = Some(world.clone());
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        sim.reset_to_start(0);
        assert!(world.read_round(mid, &mut sim.layout), "the rail's tile is read");
        let cell = f.cell(mid[0], mid[1], 15);
        let ground = || Ground::cell(&f, cell, [mid[0], 0.0, mid[1]]);
        let rail = |sim: &crate::sim::Sim| {
            let near = |a: &[f64; 2]| (a[0] - mid[0]).hypot(a[1] - mid[1]);
            let rails = (0u32..).zip(&sim.layout.obstacles).filter(|(_, o)| o.kind == crate::layout::ObstacleKind::Rail);
            rails.filter_map(|(i, o)| if let crate::layout::Shape::Segment { a, .. } = o.shape { Some((i, near(&a))) } else { None }).min_by(|p, q| p.1.total_cmp(&q.1)).filter(|r| r.1 < 2.0)
        };
        let (o, _) = rail(&sim).expect("the rail stands in the layout");
        let mut g = crate::telemetry::drive::world(sim);
        g.init_resource::<Assets<Mesh>>();
        let bend = g.register_system(bend_rails);
        let none = g.resource_mut::<Assets<Mesh>>().add(Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, Default::default()));
        let e = g.spawn((ChunkRails::new(ground()), Mesh3d(none))).id();
        {
            let sim = &mut g.resource_mut::<crate::SimRes>().0;
            crate::contact::spread_dent(&sim.layout, &mut sim.changes, o, 0, 1.0, 1.0, 0);
        }
        let points = |m: &Mesh| m.attribute(Mesh::ATTRIBUTE_POSITION).map(|a| a.as_float3().unwrap().to_vec());
        for _ in 0..5 {
            g.resource_mut::<bevy::prelude::Time>().advance_by(std::time::Duration::from_millis(200));
            g.run_system(bend).unwrap();
        }
        let sim = &g.resource::<crate::SimRes>().0;
        let (want, _, bent) = ground().mesh(&ground().linked_from(&world.tile_of(cell).unwrap().scene.rails, &sim.layout), (&sim.changes, At::Now));
        assert!(bent > 0, "the rail in the chunk is bent");
        let drawn = g.resource::<Assets<Mesh>>().get(&g.get::<Mesh3d>(e).unwrap().0).unwrap();
        assert!(points(drawn).is_some() && points(drawn) == points(&want), "drawn as it is bent");
    }

    /// What is put over a set's bricks is part of what they are; without it they are what they were.
    #[test]
    fn a_bricks_identity_takes_its_overrides_in() {
        let (map, ground) = crate::made::town_records();
        let root = crate::world_folders::set_of("identity", map, ground);
        let c = crate::made::cell();
        let bare = Bricks::open_uncached(&root).unwrap();
        let (a, b) = bare.two.sums(c).unwrap();
        assert_eq!(bare.identity(c), identity(a, b));
        // (another folder, as a set's overrides are read once a run)
        let with = scratch("identity-with");
        std::fs::rename(&root, &with).unwrap();
        m7_scene::overrides::put(&crate::overrides::tests::assets().join("overrides"), &with).unwrap();
        let over = Bricks::open_uncached(&with).unwrap();
        for of in [c, c.child(1, 1, TILE_LEVEL - BRICK_LEVEL), c.parent(FAR_LEVEL)] {
            assert!(over.identity(of) != 0 && over.identity(of) != bare.identity(of), "level {}", of.level);
        }
        assert_eq!(over.identity(c.neighbours()[0].unwrap()), 0, "no brick there");
        std::fs::remove_dir_all(with).unwrap();
    }

    /// A house, a wall and a tree on the line between two bricks keep the seeds of their looks
    /// (`scenery_view::look_key`, `wall_key`, `road_view::tree_calls`) in either brick.
    #[test]
    fn a_thing_on_the_line_between_two_bricks_looks_the_same_in_both() {
        use m7_scene::format::{Building, Tree, Wall};
        let (ta, qa) = a_place();
        let f = S2Frame::of(&ta);
        // (the first brick's edge east of the place)
        let x = f.cell(qa[0], qa[1], BRICK_LEVEL);
        let d = (0..20_000).map(|k| 0.5 * k as f64).find(|d| f.cell(qa[0] + d, qa[1], BRICK_LEVEL) != x).expect("the brick's edge");
        let q = [qa[0] + d, qa[1]];
        let (mut road, f) = made_up_area(ta, q, 1024.0, false, (q, [1.0, 0.0], 1e6));
        let y = f.cell(q[0], q[1], BRICK_LEVEL);
        let s = Arc::make_mut(&mut road.scene);
        for k in 0..12 {
            let (a, b) = (q[0] + 1.7 * k as f64 - 9.0, q[1] + 11.3 * k as f64 - 60.0);
            s.buildings.push(Building { pts: vec![[a - 4.0, b - 3.0], [a + 4.0, b - 3.0], [a + 4.0, b + 3.0], [a - 4.0, b + 3.0]], foot: 0.0, floor: 0.0, height: 6.0, roof: 0, roof_h: 0.0, ridge: 0.0, wall_rgb: [0; 3], roof_rgb: [0; 3], marks: Default::default() });
            s.walls.push(Wall { pts: vec![[a, b + 5.0], [a + 6.0, b + 5.0]], foot: vec![0.0; 2], top: vec![1.0; 2], thick: 0.3, kind: 0, behind: None });
            s.trees.push(Tree { p: [a as f32, 0.0, (b + 4.0) as f32], height: 6.0, kind: 0 });
        }
        let looks = |s: &Scene| {
            let geo = world::georef(s);
            let trees = road_view::tree_calls(&s.trees, &geo, |t| Some(*t)).into_iter().map(|(_, c)| match c {
                road_view::Call::Tree { k, .. } => k as i64,
                _ => unreachable!(),
            });
            let mut v: Vec<(u8, i64)> = trees.map(|k| (0, k)).collect();
            v.extend(s.buildings.iter().map(|b| (1, crate::scenery_view::look_key(&b.pts, &geo) as i64)));
            v.extend(s.walls.iter().map(|w| (2, crate::scenery_view::wall_key(w, &geo))));
            v
        };
        let whole = looks(&road.scene);
        assert_eq!(whole.iter().collect::<BTreeSet<_>>().len(), 36, "each thing a look of its own");
        for c in [x, y] {
            assert_eq!(looks(&in_brick(&road.scene, c)), whole, "brick {}", c.token());
        }
    }

    /// The ground in the middle of a traffic island may rise over its kerbs' plane: the
    /// island's top is drawn where the tyres feel it, and no paving shows through it.
    #[test]
    fn an_islands_top_follows_its_ground() {
        let (ta, qa) = a_place();
        let (cell, n, r) = (0.5, 61, 9.0);
        let (x0, z0) = ((qa[0] / 3.0).round() * 3.0 - 15.0, (qa[1] / 3.0).round() * 3.0 - 15.0);
        let c = [x0 + 15.0, z0 + 15.0];
        let (road0, f) = made_up_area(ta, qa, 1024.0, false, (qa, [1.0, 0.0], 1e6));
        let mut scene = (*road0.scene).clone();
        scene.roads.clear();
        scene.world.roads.clear();
        let from = |x: f64, z: f64| (x - c[0]).hypot(z - c[1]);
        let nodes = || (0..n * n).map(|k| (x0 + (k % n) as f64 * cell, z0 + (k / n) as f64 * cell));
        let h = nodes().map(|(x, z)| (made_up_height(x, z) + 0.6 * (1.0 - from(x, z) / r).max(0.0)) as f32).collect();
        let sdf = nodes().map(|(x, z)| (r - from(x, z)) as f32).collect();
        scene.patches.push(m7_scene::format::Patch { x0, z0, cell, nx: n, nz: n, h, sdf, blend: 1.0, kerb: vec![0.0; n * n], within: vec![[x0, x0 + 30.0, z0, z0 + 30.0]] }.into());
        let pts = (0..48).map(|k| (k as f64 * std::f64::consts::TAU / 48.0).sin_cos()).map(|(a, b)| [c[0] + r * b, c[1] + r * a]).collect();
        scene.islands.push(m7_scene::format::Island { pts, kerb: 0.15 });
        let terrain = Arc::new(SceneTerrain::new(&scene));
        let road = RoadScene { scene: scene.into(), terrain, parked: Vec::new() };
        let tile = f.cell(qa[0], qa[1], TILE_LEVEL);
        let sh = road_view::shared(&road.terrain, &road.scene);
        // The height of a triangle over (x, z), if it lies there.
        let height_in = |t: &[[f64; 3]; 3], p: [f64; 2]| {
            let side = |a: [f64; 3], b: [f64; 3]| (b[0] - a[0]) * (p[1] - a[2]) - (b[2] - a[2]) * (p[0] - a[0]);
            let w = [side(t[1], t[2]), side(t[2], t[0]), side(t[0], t[1])];
            let sum = w[0] + w[1] + w[2];
            (sum.abs() > 1e-9 && w.iter().all(|v| v / sum >= 0.0)).then(|| (0..3).map(|k| w[k] / sum * t[k][1]).sum::<f64>())
        };
        for low in [false, true] {
            let pics = brick_pictures(&road, &sh, &f, tile.face, tile, low);
            for p in [[0.3, 0.2], [2.1, -1.3], [-4.4, 1.9], [3.2, 5.3], [-0.7, -7.1]].map(|d| [c[0] + d[0], c[1] + d[1]]) {
                let felt = road.terrain.height_at_bare(p[0], p[1]);
                let top = pics
                    .values()
                    .flat_map(|o| o.parts.iter().filter(|q| [0, crate::junction_view::LAYER_JUNCTION].contains(&q.group)).map(move |q| (o, q)))
                    .flat_map(|(o, q)| q.pos.chunks(3).map(move |t| [0, 1, 2].map(|k| [0, 1, 2].map(|a| o.reference[a] + t[k][a] as f64))))
                    .filter_map(|t| height_in(&t, p))
                    .fold(f64::NEG_INFINITY, f64::max);
                assert!((top - (felt - 0.03)).abs() < 0.05, "low {low}: drawn {:.3} m over what is felt at {p:?}", top - felt);
            }
        }
    }

    /// A stone street across a junction's paved patch is drawn in stone there, where the
    /// tyres feel stone, right up to the paving's edge, as the ribbon is beyond the patch
    /// (the setts' own draw group, by its stones' plain colour); an
    /// asphalt street's patch is asphalt all over.
    /// Along the lattice and at an angle to it, in full and on `low`, in a brick whose piece
    /// of the street starts at any sample of the whole road.
    #[test]
    fn a_stone_street_keeps_its_stone_through_a_junction_patch() {
        use m7_scene::format::surf;
        let (ta, qa) = a_place();
        let (cell, n) = (0.5, 49);
        let (x0, z0) = ((qa[0] / cell).round() * cell - 12.0, (qa[1] / cell).round() * cell - 12.0);
        let mut failed = Vec::new();
        for (dir, first, low, kind) in [
            ([1.0, 0.0], 0, false, surf::STONE),
            ([0.8, 0.6], 1, false, surf::STONE),
            ([0.8, 0.6], 2, true, surf::STONE),
            ([0.8, 0.6], 0, false, surf::ASPHALT),
        ] {
            let (road0, f) = made_up_area(ta, qa, 1024.0, false, (qa, dir, 1e6));
            let mut scene = (*road0.scene).clone();
            scene.roads[0].kind = m7_scene::format::RoadKind::Street;
            for s in &mut scene.roads[0].samples {
                s.surf = kind;
            }
            // (a piece of a longer street, its first sample the whole street's `first`)
            scene.world.roads = world::whole_pieces(&scene);
            scene.world.roads[0] = m7_scene::format::RoadPiece { id: 7, first, ..scene.world.roads[0] };
            let across = |x: f64, z: f64| (z - qa[1]) * dir[0] - (x - qa[0]) * dir[1];
            let nodes = || (0..n * n).map(|k| (x0 + (k % n) as f64 * cell, z0 + (k / n) as f64 * cell));
            let h = nodes().map(|(x, z)| made_up_height(x, z) as f32).collect();
            // (paved over the street's own 7 m)
            let sdf = nodes().map(|(x, z)| (across(x, z).abs() - 3.5) as f32).collect();
            scene.patches.push(m7_scene::format::Patch { x0, z0, cell, nx: n, nz: n, h, sdf, blend: 1.0, kerb: vec![0.0; n * n], within: vec![] }.into());
            let terrain = Arc::new(SceneTerrain::new(&scene));
            let road = RoadScene { scene: scene.into(), terrain, parked: Vec::new() };
            let tile = f.cell(qa[0], qa[1], TILE_LEVEL);
            let sh = road_view::with_low(low, || road_view::shared(&road.terrain, &road.scene));
            let pics = brick_pictures(&road, &sh, &f, tile.face, tile, low);
            let tris: Vec<([[f64; 3]; 3], [u8; 4])> = pics
                .values()
                .flat_map(|o| o.parts.iter().map(move |p| (o.reference, p)))
                // (the roads' surfaces and the junctions', on `low` drawn with the ground's,
                // and the setts)
                .filter(|(_, p)| p.group == 1 || p.group == road_view::LAYER_SETTS || p.group == if low { 0 } else { crate::junction_view::LAYER_JUNCTION })
                .flat_map(|(at, p)| p.pos.chunks_exact(3).zip(p.col.chunks_exact(3)).map(move |(t, c)| (std::array::from_fn(|k| std::array::from_fn(|a| t[k][a] as f64 + at[a])), c[0])))
                .filter(|(q, _): &([[f64; 3]; 3], _)| (q[0][0] - qa[0]).abs() < 40.0 && (q[0][2] - qa[1]).abs() < 40.0)
                .collect();
            // The top surface's colour at a point, and how many more lie on it.
            let drawn = |p: [f64; 2]| {
                let mut over: Vec<(f64, [u8; 4])> = tris.iter().filter_map(|(q, c)| {
                    let side = |a: [f64; 3], b: [f64; 3]| (b[0] - a[0]) * (p[1] - a[2]) - (b[2] - a[2]) * (p[0] - a[0]);
                    let d = [side(q[1], q[2]), side(q[2], q[0]), side(q[0], q[1])];
                    let y = (0..3).map(|k| d[k] * q[k][1]).sum::<f64>() / d.iter().sum::<f64>();
                    (d.iter().all(|&v| v > 0.0) || d.iter().all(|&v| v < 0.0)).then_some((y, *c))
                }).collect();
                over.sort_by(|a, b| b.0.total_cmp(&a.0));
                (over.first().map(|o| o.1), over.iter().skip(1).filter(|o| over[0].0 - o.0 < 0.002).count())
            };
            let near = |c: [u8; 4]| {
                let of = |k: [f32; 4]| (0..3).map(|j| (k[j] * 255.0 - c[j] as f32).powi(2)).sum::<f32>();
                [("asphalt", road_view::ASPHALT), ("stone", crate::setts_view::PLAIN), ("verge", road_view::VERGE)].into_iter().min_by(|a, b| of(a.1).total_cmp(&of(b.1))).unwrap().0
            };
            let (mut wrong, mut seen, mut looked) = (Vec::new(), BTreeMap::new(), 0);
            // (along the street through the patch and beyond it both ways, on lines across its
            // whole width, 10 cm inside its edges, off the painted ones)
            for k in 0..500 {
                for d in [-3.4, -2.3, -1.1, 0.6, 1.7, 3.4] {
                    let u = -25.0 + 0.1 * k as f64 + 0.03;
                    let p = [qa[0] + u * dir[0] - d * dir[1], qa[1] + u * dir[1] + d * dir[0]];
                    let (Some(c), more) = drawn(p) else { continue };
                    let (felt, hit) = road.terrain.surface(p[0], p[1]);
                    let hit = hit.expect("on the street");
                    // (nor where the surface changes, at a segment's middle)
                    if felt == m7_scene::terrain::Surface::Paint || (0.45..0.55).contains(&hit.t) {
                        continue;
                    }
                    let patch = p[0] > x0 && p[0] < x0 + 24.0 && p[1] > z0 && p[1] < z0 + 24.0;
                    let want = match felt {
                        m7_scene::terrain::Surface::Stone => "stone",
                        _ => "asphalt",
                    };
                    *seen.entry((patch, want)).or_insert(0) += 1;
                    looked += 1;
                    if more > 0 {
                        wrong.push((u, d, patch, "one surface", "several"));
                    }
                    if near(c) != want {
                        wrong.push((u, d, patch, want, near(c)));
                    }
                }
            }
            let name = format!("street along {dir:?} from sample {first}, low {low}, surface {kind}");
            if !wrong.is_empty() {
                failed.push(format!("{name}: {} of {looked} places drawn as another surface than is felt (along, across, in the patch, felt, drawn): {:?}", wrong.len(), &wrong[..wrong.len().min(12)]));
            }
            let want = match (kind, low) {
                (surf::STONE, _) => vec![(false, "stone"), (true, "stone")],
                _ => vec![(false, "asphalt"), (true, "asphalt")],
            };
            if seen.keys().copied().collect::<Vec<_>>() != want {
                failed.push(format!("{name}: looked at {seen:?}"));
            }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// A square paved in setts is stone up to where a street ends, felt and drawn: the
    /// street's lane carried on past its last point takes nothing from it, and on the street
    /// itself its own asphalt stays.
    #[test]
    fn a_stone_square_keeps_its_stone_past_a_streets_end() {
        use m7_scene::terrain::Surface;
        let (ta, qa) = a_place();
        // (a street along x that ends at `qa`, coming from the west)
        let (road0, f) = made_up_area(ta, qa, 1024.0, false, ([qa[0] - 40.0, qa[1]], [1.0, 0.0], 40.0));
        let mut scene = (*road0.scene).clone();
        scene.roads[0].kind = m7_scene::format::RoadKind::Street;
        let end = scene.roads[0].samples.last().unwrap().p;
        assert!((end[0] - qa[0]).abs() < 0.01, "the street ends at {end:?}, not at {qa:?}");
        // (paved all over 24 m square round its end, a square in setts over all of it)
        let (cell, n) = (0.5, 49);
        let (x0, z0) = ((qa[0] / cell).round() * cell - 12.0, (qa[1] / cell).round() * cell - 12.0);
        let h = (0..n * n).map(|k| made_up_height(x0 + (k % n) as f64 * cell, z0 + (k / n) as f64 * cell) as f32).collect();
        scene.patches.push(m7_scene::format::Patch { x0, z0, cell, nx: n, nz: n, h, sdf: vec![-3.0; n * n], blend: 1.0, kerb: vec![0.0; n * n], within: vec![] }.into());
        let (x1, z1) = (x0 + 24.0, z0 + 24.0);
        scene.paint.push(m7_scene::format::Paint { pts: vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]], width: 0.0, dash: [0.0, 0.0], kind: m7_scene::format::paint::SETTS });
        let terrain = Arc::new(SceneTerrain::new(&scene));
        let road = RoadScene { scene: scene.into(), terrain, parked: Vec::new() };
        let tile = f.cell(qa[0], qa[1], TILE_LEVEL);
        let sh = road_view::shared(&road.terrain, &road.scene);
        let pics = brick_pictures(&road, &sh, &f, tile.face, tile, false);
        let drawn = |p: [f64; 2]| {
            pics.values()
                .flat_map(|o| o.parts.iter().filter(|q| q.group == crate::junction_view::LAYER_JUNCTION || q.group == road_view::LAYER_SETTS).map(move |q| (o.reference, q)))
                .flat_map(|(at, q)| q.pos.chunks_exact(3).zip(q.col.chunks_exact(3)).map(move |(t, c)| (t, c[0], at)))
                .find_map(|(t, c, at)| {
                    let q: [[f64; 2]; 3] = std::array::from_fn(|k| [t[k][0] as f64 + at[0], t[k][2] as f64 + at[2]]);
                    let d = [0, 1, 2].map(|k| {
                        let (a, b) = (q[k], q[(k + 1) % 3]);
                        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
                    });
                    (d.iter().all(|&v| v > 0.0) || d.iter().all(|&v| v < 0.0)).then_some(c)
                })
        };
        let nearer_stone = |c: [u8; 4]| {
            let of = |k: [f32; 4]| (0..3).map(|j| (k[j] * 255.0 - c[j] as f32).powi(2)).sum::<f32>();
            of(crate::setts_view::PLAIN) < of(road_view::ASPHALT)
        };
        let mut wrong = Vec::new();
        for i in 0..42 {
            for k in 0..22 {
                let (u, d) = (-10.37 + 0.5 * i as f64, -5.13 + 0.5 * k as f64);
                // (not within a drawn cell of the street's edges)
                if (d.abs() - 3.5).abs() < 0.9 && u < 0.9 || u.abs() < 0.9 {
                    continue;
                }
                let p = [qa[0] + u, qa[1] + d];
                let stone = u > 0.0 || d.abs() > 3.5;
                let felt = road.terrain.surface(p[0], p[1]).0;
                let seen = drawn(p).map(nearer_stone);
                if felt != (if stone { Surface::Stone } else { Surface::Asphalt }) || seen != Some(stone) {
                    wrong.push((u, d, stone, felt, seen));
                }
            }
        }
        assert!(wrong.is_empty(), "{} places wrong (past the street's end, across, stone wanted, felt, drawn as stone): {:?}", wrong.len(), &wrong[..wrong.len().min(12)]);
    }

    /// Asphalt of ours is drawn in the colour of the street that runs into it, a car park of the map in its own paler one,
    /// on both geometries.
    #[test]
    fn our_asphalt_is_drawn_as_a_streets_and_a_car_park_as_ever() {
        use m7_osm_format::{key, land, surface, Brick, Land};
        use m7_scene::join::{self, KindArea, Records};
        let c = crate::made::cell();
        let m = crate::made::middle(c);
        let (a, b) = ([m[0] - 15.0, m[1] - 10.0], [m[0] + 15.0, m[1] + 10.0]);
        let ring = crate::made::ring(a, b);
        let street = crate::made::road([m[0] - 205.0, m[1]], 200);
        let ground = crate::made::ground(c, |_| Some(20.0), |_| 0.0, |_| None);
        let ours = KindArea { kind: land::SQUARE, surface: Some(surface::ASPHALT), outline: ring.iter().map(|p| p.map(|v| v as f64 * 0.01)).collect() };
        let theirs = Land { kind: land::PARKING, tags: crate::made::tags(&[(key::SURFACE, surface::ASPHALT)]), rings: vec![ring] };
        let f = m7_open_format::frame_of(c);
        let tile = f.cell(m[0], m[1], TILE_LEVEL);
        let far = |c: [u8; 4], k: [f32; 4]| (0..3).map(|j| (k[j] * 255.0 - c[j] as f32).powi(2)).sum::<f32>().sqrt();
        for (land, kinds, want, not) in [(vec![], vec![ours], road_view::ASPHALT, crate::junction_view::SQUARE_PAVING), (vec![theirs], vec![], crate::junction_view::SQUARE_PAVING, road_view::ASPHALT)] {
            let map = Brick { roads: vec![street.clone()], land, ..Default::default() };
            let base = join::Base::new(c, Records { maps: &[(c, &map)], ground: &ground, rims: &[], past: Vec::new(), bricks: [c].into(), clear: &[], kinds: &kinds });
            let (edge, inner) = (base.edge(), base.inner());
            let mut scene = base.scene(inner, &[&edge]);
            let terrain = Arc::new(join::set_down(&mut scene));
            let road = RoadScene { scene: scene.into(), terrain, parked: Vec::new() };
            let sh = road_view::shared(&road.terrain, &road.scene);
            for low in [false, true] {
                let pics = brick_pictures(&road, &sh, &f, tile.face, tile, low);
                // (`low` has the paving in the ground's group, whose own triangles lie lower there)
                let group = if low { 0 } else { crate::junction_view::LAYER_JUNCTION };
                let mut n = 0;
                for (o, q) in pics.values().flat_map(|o| o.parts.iter().filter(|q| q.group == group).map(move |q| (o, q))) {
                    for (t, k) in q.pos.chunks_exact(3).zip(q.col.chunks_exact(3)) {
                        let p = [0, 2].map(|d| t.iter().map(|v| v[d] as f64).sum::<f64>() / 3.0 + o.reference[d]);
                        // (off the street's own lane, which runs on some way, and in from the edge)
                        let up = t.iter().all(|v| (v[1] as f64 + o.reference[1] - 20.0).abs() < 0.02);
                        if up && (p[0] - m[0]).abs() < 12.0 && (4.5..8.0).contains(&(p[1] - m[1]).abs()) {
                            assert!(far(k[0], want) < 0.5 * far(k[0], not), "{:?} drawn at {p:?}, low {low}", k[0]);
                            n += 1;
                        }
                    }
                }
                assert!(n > 10, "{n} triangles, low {low}");
            }
        }
    }

    /// What brick `c` holds of a scene: as far round it as a joined brick reaches.
    fn in_brick(whole: &Scene, c: Cell) -> Scene {
        world::cut_in(whole, c, m7_scene::join::MARGIN, m7_scene::join::MARGIN)
    }

    /// The earth behind terrace walls beside the line between two bricks, further
    /// from it than a brick's margin and in a 256 m square that lies in both bricks: each
    /// brick, cut from the scene, draws in its own cells all that the whole scene draws there.
    #[test]
    fn the_earth_behind_walls_is_drawn_whole_at_a_bricks_border() {
        use m7_scene::format::{wall, Wall};
        use m7_scene::ground::Part;
        let (ta, qa) = a_place();
        let f = S2Frame::of(&ta);
        // (the first border east of the place, on one of the lines north of it, that a square
        // lies across with its corner in the west and most of it in the east: the borders
        // stand at a slant to the squares)
        let (q, west, east) = (0..40)
            .find_map(|j| {
                let z = qa[1] - 200.0 * j as f64;
                let cell = |x: f64| f.cell(x, z, BRICK_LEVEL);
                let x = (1..12_000).map(|k| qa[0] + 0.5 * k as f64).find(|&x| cell(x) != cell(x - 0.5))?;
                (20.0..120.0).contains(&x.rem_euclid(CHUNK)).then(|| ([x, z], cell(x - 0.5), cell(x)))
            })
            .expect("a brick's edge");
        let (mut road, _) = made_up_area(ta, q, 1024.0, false, ([q[0], q[1] + 200.0], [1.0, 0.0], 1e6));
        // (a terrace: the ground 1.5 m higher north of a line along x, short walls along the
        // line on both sides of the border)
        let s = Arc::make_mut(&mut road.scene);
        let g = &mut s.grid.fine;
        let step = g.z0 + ((q[1] - g.z0) / g.cell).round() * g.cell;
        for k in 0..g.nz {
            for i in 0..g.nx {
                if g.pos(i, k)[1] >= step {
                    let h = g.get(i, k);
                    g.set(i, k, h + 1.5);
                }
            }
        }
        for j in -30..30 {
            let (x, z) = (q[0] + 8.0 * j as f64 + 1.0, step - 1.0);
            let y = made_up_height(x, z);
            s.walls.push(Wall { pts: vec![[x, z], [x + 3.0, z], [x + 6.0, z]], foot: vec![y - 0.3; 3], top: vec![y + 1.5; 3], thick: 0.5, kind: wall::TERRACE, behind: None });
        }
        road.terrain = Arc::new(SceneTerrain::new(&road.scene));
        let group = crate::stream::layer_group(crate::scenery_view::LAYER_WALLS);
        let (mut faults, mut far) = (Vec::new(), 0);
        for b in [west, east] {
            let cut = in_brick(&road.scene, b);
            let terrain = Arc::new(SceneTerrain::new(&cut));
            let part = RoadScene { scene: cut.into(), terrain, parked: Vec::new() };
            let tiles: BTreeSet<Cell> = (-32..=32).map(|j| f.cell(q[0] + 8.0 * j as f64, step, TILE_LEVEL)).filter(|c| c.parent(BRICK_LEVEL) == b).collect();
            let tris = |r: &RoadScene, c: Cell| {
                let sh = road_view::shared(&r.terrain, &r.scene);
                let mut v: Vec<((u32, u32), [i64; 9])> = brick_pictures(r, &sh, &f, c.face, c, false)
                    .iter()
                    .flat_map(|(k, o)| o.parts.iter().filter(|p| p.group == group).flat_map(move |p| p.pos.chunks_exact(3).map(move |t| (*k, std::array::from_fn(|n| ((t[n / 3][n % 3] as f64 + o.reference[n % 3]) * 100.0).round() as i64)))))
                    .collect();
                v.sort();
                v
            };
            for c in tiles {
                let (whole, own) = (tris(&road, c), tris(&part, c));
                if whole != own {
                    faults.push(format!("tile {} of brick {}: {} triangles in the scene, {} in the brick", c.token(), b.token(), whole.len(), own.len()));
                }
            }
            // (and the case is the one meant: things of this brick, deeper in it than the
            // margin, in a square whose corner lies in the other brick)
            for w in &road.scene.walls {
                let key = [w.pts[0][0], w.pts[0][1]].map(|v| (v / CHUNK).floor() as i32);
                let corner = f.cell(key[0] as f64 * CHUNK, key[1] as f64 * CHUNK, BRICK_LEVEL);
                if f.cell(w.pts[0][0], w.pts[0][1], BRICK_LEVEL) == b && corner != b && world::depth_in(&f, b, w.pts[0][0], w.pts[0][1]) > m7_scene::join::MARGIN + 6.0 {
                    let held = road.terrain.ground_chunk((key[0], key[1])).unwrap().tris();
                    let n = held.iter().filter(|t| t.own && t.part == Part::Fill && (t.p[0][0] - w.pts[0][0]).abs() < 7.0).count();
                    far += n;
                }
            }
        }
        assert!(far > 20, "triangles of the case meant: {far}");
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    /// A region whose far cells lie in one level-5 cell has one directory, its own.
    #[test]
    fn a_one_cell_region_has_its_directory_alone() {
        let b = Bricks::open_uncached(crate::world_folders::country()).unwrap();
        let cells: std::collections::BTreeSet<Cell> = b.far_cells().iter().map(|(c, _)| c.parent(world_bake::DIR_LEVEL)).collect();
        assert_eq!(cells.len(), 1, "the made-up area's far cells in one level-5 cell");
        let dirs = b.directories();
        assert_eq!(dirs.len(), 1);
        assert!(format!("{:?}", dirs[0]) == format!("{:?}", b.directory()), "the region's directory");
    }

    /// The globe lists a folder of scene bricks: its bricks' tiles, on this disk, and its
    /// starts; a jump onto a brick's tile is allowed and one beside the bricks is not; the
    /// folder, or one holding it as `v12/`, is what `--baked-url` takes and reads.
    #[test]
    fn the_globe_lists_and_opens_a_folder_of_bricks() {
        let at = [37.98, 14.23];
        let base = scratch("globe");
        let root = base.join(m7_scene::bricks::FOLDER);
        crate::world_folders::write_areas([crate::world_folders::town_at(at, "Start Town", 100)], &root);
        let l = crate::globe_world::list(&crate::globe_world::Folder(root.clone()));
        let held: Vec<Cell> = Bricks::open_uncached(&root).unwrap().brick_cells().into_iter().filter_map(Cell::from_id).collect();
        assert!(l.unread.is_empty() && !held.is_empty(), "{:?}", l.unread);
        let tiles: Vec<Cell> = held.iter().flat_map(|c| c.children(world::TILE_LEVEL - c.level)).collect();
        assert_eq!(l.tiles.len(), tiles.len());
        assert!(tiles.iter().all(|t| l.tiles.contains(t) && l.on_disk.contains(t)), "every brick's tiles listed and on this disk");
        assert_eq!(l.areas.iter().filter(|a| a.name == "Start Town").count(), 1, "the start listed once: {:?}", l.areas);
        assert!(l.areas.iter().all(|a| a.name != AREA), "no area of the folder's own name: {:?}", l.areas);
        let g = crate::globe::GlobeTiles { cloud: l.tiles.clone(), disk: l.on_disk.clone(), fetches: false };
        let xyz = |lat: f64| m7_scene::s2cell::xyz_of_latlon(lat, at[1]);
        assert_eq!(crate::globe::can_drive_to(&g, xyz(at[0])), Ok(()), "a jump onto a brick");
        assert!(crate::globe::can_drive_to(&g, xyz(at[0] + 0.5)).is_err(), "a jump beside the bricks");
        // (`--baked-url`: the folder itself, or the folder holding it)
        for given in [root.clone(), base.clone()] {
            let v = given.to_string_lossy().to_string();
            assert_eq!(crate::world_fetch::version_root(&given), root, "{v}");
            assert!(crate::world_fetch::wrong_version(&v).is_none(), "{v}");
            let opt = crate::cli::OPTIONS.iter().find(|o| o.name == "--baked-url").unwrap();
            assert_eq!((opt.check)(&v), Ok(()), "{v}");
        }
        // (a folder of any name that holds the two is read as it is)
        let named = base.join("any name");
        std::fs::rename(&root, &named).unwrap();
        check_whole(&named.to_string_lossy()).unwrap();
        std::fs::rename(&named, &root).unwrap();
        // (a folder holding an older version beside them is read in its bricks)
        std::fs::create_dir_all(base.join("v9").join("5")).unwrap();
        assert_eq!(crate::world_fetch::version_root(&base), root);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A deck with skewed ends far from the frame's centre is cut into the bricks it lies
    /// near and no other (its ends' directions are not places).
    #[test]
    fn a_skewed_deck_lands_only_where_it_lies() {
        let (ta, qa) = a_place();
        let (road0, f) = made_up_area(ta, qa, 1024.0, false, (qa, [1.0, 0.0], 1e6));
        let mut whole = (*road0.scene).clone();
        let s = 0.3f64.hypot(0.95);
        whole.scenery.push(m7_scene::format::Scenery { kind: m7_scene::format::scenery::RAIL_GIRDER, pts: vec![[qa[0], 10.0, qa[1]], [qa[0] + 20.0, 10.0, qa[1] + 6.0]], half: 3.0, height: 0.6, ends: Some([[-0.3 / s, -0.95 / s]; 2]) });
        let far = [0.5 * qa[0], 0.5 * qa[1]];
        assert!(qa[0].hypot(qa[1]) > 20_000.0, "the deck {qa:?} near the frame's centre: no test");
        let holds = |c: Cell| in_brick(&whole, c).scenery.iter().any(|o| o.kind == m7_scene::format::scenery::RAIL_GIRDER);
        assert!(holds(f.cell(qa[0], qa[1], BRICK_LEVEL)), "the deck's own brick");
        let between = f.cell(far[0], far[1], BRICK_LEVEL);
        assert!(!holds(between), "brick {} halfway to the frame's centre holds the deck", between.token());
    }

    /// A brick places parked vehicles at the kerbs of its streets, the same ones each time,
    /// and they are in its pictures, in place, at both geometries, far from the frame's
    /// centre (the cars' meshes drawn from the build origin as the rest).
    #[test]
    fn parked_vehicles_placed_by_the_brick_and_drawn_in_place_far_from_the_frame_centre() {
        let b = crate::made::cell();
        let qa = crate::made::middle(b);
        let (map, ground) = crate::parking::tests::village();
        let root = crate::world_folders::set_of("parked-drawn", map, ground);
        let bricks = Bricks::open_uncached(&root).unwrap();
        let f = bricks.frame;
        let parked = bricks.full(b).unwrap().parked.clone();
        assert!(!parked.is_empty(), "no vehicle at the street's kerbs");
        assert!(parked.iter().all(|p| f.cell(p.c[0], p.c[1], BRICK_LEVEL) == b), "a vehicle of another brick");
        let again = Bricks::open_uncached(&root).unwrap().full(b).unwrap().parked.clone();
        assert_eq!(format!("{again:?}"), format!("{parked:?}"), "placed again: other vehicles");
        let car = parked.iter().find(|p| (p.c[0] - qa[0]).abs() < 300.0).unwrap_or(&parked[0]).clone();
        let (kind, c, rot) = (car.kind, car.c, car.rot);
        let tile = f.cell(c[0], c[1], TILE_LEVEL);
        let vm = crate::parking::mesh(kind, car.colour);
        for (low, group, parts) in [(false, crate::stream::layer_group(crate::parking::LAYER_VEHICLES), vec![&vm.body]), (true, crate::stream::layer_group(crate::scenery_view::LAYER_BUILDINGS), vec![&vm.body, &vm.glass])] {
            let drawn: Vec<[f64; 3]> = bricks
                .build_chunks(tile, low)
                .unwrap()
                .values()
                .flat_map(|o| o.parts.iter().filter(|p| p.group == group).flat_map(|p| p.pos.iter().map(|v| [v[0] as f64 + o.reference[0], v[1] as f64, v[2] as f64 + o.reference[2]])).collect::<Vec<_>>())
                .collect();
            let want: Vec<[f64; 3]> = parts.iter().flat_map(|m| m.pos.iter()).map(|p| rot.as_dquat() * bevy::math::Vec3::from(*p).as_dvec3() + bevy::math::DVec3::from(car.pos)).map(|v| v.to_array()).collect();
            assert!(drawn.len() >= want.len(), "{} geometry: {} vertices drawn, the car has {}", if low { "low" } else { "full" }, drawn.len(), want.len());
            let worst = want.iter().step_by(7).map(|w| drawn.iter().map(|d| (d[0] - w[0]).abs().max((d[1] - w[1]).abs()).max((d[2] - w[2]).abs())).fold(f64::INFINITY, f64::min)).fold(0.0, f64::max);
            assert!(worst < 2e-3, "{} geometry: a vertex of the car {:.1} mm from where it stands", if low { "low" } else { "full" }, worst * 1000.0);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Each brick parks its own vehicles from its own cut of the map: none stands in one its neighbour parks
    /// beside their border. On the set of `M7_WORLD` (skipped without it), every brick of it, region by region: a border
    /// between two level-5 cells is not looked at.
    #[test]
    fn no_two_vehicles_stand_in_each_other_across_a_border() {
        if std::env::var_os("M7_WORLD").is_none() {
            eprintln!("no bricks (M7_WORLD): skipped");
            return;
        }
        let root = crate::world_fetch::home().expect("a set of bricks");
        // (two footprints: apart along a side of one of them, or in each other)
        let apart = |a: &[[f64; 2]; 4], b: &[[f64; 2]; 4]| {
            [a, b].iter().any(|q| {
                (0..4).any(|i| {
                    let (p, r) = (q[i], q[(i + 1) % 4]);
                    let n = [r[1] - p[1], p[0] - r[0]];
                    let span = |v: &[[f64; 2]; 4]| v.iter().map(|c| c[0] * n[0] + c[1] * n[1]).fold([f64::INFINITY, f64::NEG_INFINITY], |s, d| [s[0].min(d), s[1].max(d)]);
                    let (x, y) = (span(a), span(b));
                    x[1] < y[0] || y[1] < x[0]
                })
            })
        };
        let (mut n, mut bad) = (0, Vec::new());
        for bricks in Bricks::regions_uncached(&root).unwrap() {
            let mut all: Vec<(Cell, crate::parking::Parked)> = Vec::new();
            for b in bricks.two.bricks() {
                let full = bricks.full(b).unwrap();
                all.extend(full.parked.iter().map(|p| (b, p.clone())));
            }
            n += all.len();
            for (i, (ba, a)) in all.iter().enumerate() {
                for (bb, b) in &all[i + 1..] {
                    if ba != bb && (a.c[0] - b.c[0]).hypot(a.c[1] - b.c[1]) < 15.0 && !apart(&a.corners(0.0), &b.corners(0.0)) {
                        bad.push(format!("{:?} at {:?} ({}) and {:?} at {:?} ({})", a.kind, a.c, ba.token(), b.kind, b.c, bb.token()));
                    }
                }
            }
        }
        assert!(n > 0, "nothing parked in the set");
        assert!(bad.is_empty(), "{} pairs: {bad:#?}", bad.len());
    }
}
