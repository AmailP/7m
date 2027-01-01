//! The pictures of a region of the scene bricks (`world_bricks::Bricks`), built from them and kept while they are shown.
//!
//! - **Near** (level 15): a felt tile's pictures, cut out of its brick made ready to draw with the split chunk builder
//!   (`Pictures::chunks`).
//! - **From far**: the middle (level 11) and the far (level 9) views, from the coarse cells (`Pictures::distant_in`). They are
//!   read by threads of their own, the nearest first, round the places that `Pictures::tend` is told every frame.
//!
//! Only the drawing asks here: `world_view`, which shows them, and `globe_ahead`, which has them read before a jump. The world
//! that is driven (`world_store::World`) knows nothing of them, and no ground waits for a picture.

use crate::area_look::AreaLook;
use crate::road_view::{self, CHUNK};
use crate::scene::RoadScene;
use crate::world_bricks::CHUNK_LEVEL;
use crate::world_bake::{self, FAR_CELL, MID_CELL, MID_LEVEL};
use crate::world_bricks::{Bricks, BRICK_LEVEL};
use crate::world_store::{dist_to, retry_wait, RETRY_EVERY};
use bevy::platform::time::Instant;
use m7_scene::picture::{Kind, MeshObject};
use m7_scene::s2cell::Cell;
use m7_scene::s2frame::S2Frame;
use m7_scene::world::{self, TILE_LEVEL};
use m7_scene::SceneTerrain;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};

/// Middle objects are read within this distance of the car [m] (the view shows them within `world_view::MID_SHOW`) and let
/// go beyond `MID_DROP`.
pub const MID_WANT: f64 = 6000.0;
pub const MID_DROP: f64 = 8000.0;
/// The threads that read what is seen from far, while the game runs.
pub const READERS: usize = 2;

/// How many felt tiles' pictures a run keeps, by geometry (estimate: the felt tiles whose
/// pictures are drawn round the car, about 3 by 3, at both geometries while the setting
/// changes, with room; each is asked for once per level-15 cell).
const CHUNKS_HELD: usize = 32;

/// How many bricks made ready to draw a run keeps (estimate: the brick under
/// the car and its neighbours as the car crosses a corner).
const DRAWN_HELD: usize = 4;

/// A brick made ready to draw (`Pictures::drawn`), with the 250 m squares of the chunk
/// builder built so far: each is built once, from the whole brick, and gives its pieces to
/// the felt tiles it meets as they are asked for.
pub struct Drawn {
    brick: Cell,
    pub road: RoadScene,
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

/// A mid or far object in memory.
#[derive(Clone)]
pub struct Distant {
    pub object: Arc<MeshObject>,
    /// The look its ground was coloured with (`stamp`).
    look: u64,
    /// What it carries that is seen from far (`Pictures::carries`); None while that has not been asked, where the set's text files
    /// say that something may be (`carries_nothing`). No object waits for it:
    /// a model may be long in coming.
    carries: Option<u64>,
    /// The overrides it is known to be of (`overrides::generation`, taken before they were asked): where that has moved,
    /// whether its look still is the set's is to be found out (`Pictures::renew`).
    of: u32,
}

enum Found {
    Another(Distant),
    /// The look it has and what it carries, still the set's, and the overrides they were looked for in.
    Same(u64, u64, u32),
}

/// What is asked for of what is seen from far.
#[derive(Default)]
struct Asked {
    /// Still to be read, the nearest first: written anew at every look round.
    queue: VecDeque<Cell>,
    /// Being read, and by how many threads.
    busy: HashSet<Cell>,
    readers: usize,
    /// What could not be read: how many times, and when it is asked for again (`Pictures::now`).
    failed: HashMap<Cell, (u32, f64)>,
    /// The places at the last look round.
    last: Vec<[f64; 2]>,
    /// A place read ahead, beside those `tend` is told.
    ahead: Option<[f64; 2]>,
    /// Not before then is what is there looked at again: a part of it could not be read.
    renew_from: f64,
}

/// Whether two places are one for the look round [m].
fn near(q: [f64; 2], p: [f64; 2]) -> bool {
    (q[0] - p[0]).hypot(q[1] - p[1]) <= 25.0
}

/// The pictures of a region, and the region itself, whose words they are asked for by.
pub struct Pictures {
    region: Arc<Bricks>,
    drawn: Mutex<Vec<(Cell, Arc<OnceLock<Result<Arc<Drawn>, String>>>)>>,
    /// By the cell, the detail, the level they are cut in and the look of their ground (`stamp`).
    chunks: Mutex<Vec<((Cell, bool, u8, u64), Arc<OnceLock<Result<Arc<BTreeMap<(u32, u32), MeshObject>>, String>>>)>>,
    /// The middle and the far objects in memory.
    far: RwLock<BTreeMap<Cell, Distant>>,
    asked: Mutex<Asked>,
    /// Whether a renewal is at work (`renew`).
    at_work: AtomicBool,
    opened: Instant,
    /// (a test's: each view from far breaks off as it is made)
    #[cfg(test)]
    breaks: AtomicBool,
}

impl std::ops::Deref for Pictures {
    type Target = Bricks;
    fn deref(&self) -> &Bricks {
        &self.region
    }
}

/// The stores in use. (In the tests, those of the test's own thread: a store reads round the places of one view.)
#[cfg(not(test))]
static HELD: Mutex<Vec<Weak<Pictures>>> = Mutex::new(Vec::new());
#[cfg(test)]
thread_local! {
    static HELD: Mutex<Vec<Weak<Pictures>>> = const { Mutex::new(Vec::new()) };
}

/// The pictures of `region`: the same for all who ask while one of them holds them.
pub fn of(region: &Arc<Bricks>) -> Arc<Pictures> {
    let find = |held: &Mutex<Vec<Weak<Pictures>>>| {
        let mut held = held.lock().unwrap_or_else(|e| e.into_inner());
        held.retain(|p| p.strong_count() > 0);
        if let Some(p) = held.iter().filter_map(Weak::upgrade).find(|p| p.is_of(region)) {
            return p;
        }
        let p = Arc::new(Pictures::new(region.clone()));
        held.push(Arc::downgrade(&p));
        p
    };
    #[cfg(test)]
    return HELD.with(find);
    #[cfg(not(test))]
    find(&HELD)
}

impl Pictures {
    fn new(region: Arc<Bricks>) -> Pictures {
        Pictures {
            region,
            drawn: Mutex::default(),
            chunks: Mutex::default(),
            far: RwLock::default(),
            asked: Mutex::default(),
            at_work: AtomicBool::new(false),
            opened: Instant::now(),
            #[cfg(test)]
            breaks: AtomicBool::new(false),
        }
    }

    /// Those of the folder's first region.
    #[cfg(test)]
    pub fn open_uncached(root: &std::path::Path) -> Result<Pictures, String> {
        Ok(Pictures::new(Arc::new(Bricks::open_uncached(root)?)))
    }

    /// Those of the folder's regions, in the index's order.
    #[cfg(test)]
    pub fn regions_uncached(root: &std::path::Path) -> Result<Vec<Pictures>, String> {
        Ok(Bricks::regions_uncached(root)?.into_iter().map(|b| Pictures::new(Arc::new(b))).collect())
    }

    /// Whether these are the pictures of `region`.
    pub fn is_of(&self, region: &Arc<Bricks>) -> bool {
        Arc::ptr_eq(&self.region, region)
    }

    // ---- Near ----------------------------------------------------------------------------

    /// The level-15 pictures of brick `c` at `low` or full geometry, built from its scene
    /// with the split chunk builder: every 250 m square chunk meeting the brick, the pieces
    /// of its own level-15 cells merged in the bake's order (row by row), skirts added.
    /// The last `CHUNKS_HELD` built are kept.
    pub fn chunks(&self, c: Cell, low: bool) -> Result<Arc<BTreeMap<(u32, u32), MeshObject>>, String> {
        self.cells(c, low, CHUNK_LEVEL)
    }

    /// `chunks`, cut in cells of `level`.
    pub(crate) fn cells(&self, c: Cell, low: bool, level: u8) -> Result<Arc<BTreeMap<(u32, u32), MeshObject>>, String> {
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

    pub(crate) fn build_cells(&self, c: Cell, low: bool, level: u8, look: &Option<Arc<AreaLook>>) -> Result<BTreeMap<(u32, u32), MeshObject>, String> {
        let d = self.drawn(c.parent(BRICK_LEVEL))?;
        Ok(self.drawing(&d, c, look, |s| d.pictures(&self.frame, self.face, c, low, level, s)))
    }

    /// Brick `b` made ready to draw, in either detail: its scene with the coarse
    /// grids round it, its physics surface, the drawing's shared part (the last few kept).
    pub(crate) fn drawn(&self, b: Cell) -> Result<Arc<Drawn>, String> {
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
            let look = Arc::new(crate::scenery_view::Look::of(&road.scene));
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
    // ---- From far ------------------------------------------------------------------------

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

    /// The objects of `level` (the middle or the far) in memory.
    pub fn of_level(&self, level: u8) -> Vec<Arc<MeshObject>> {
        self.far.read().unwrap().iter().filter(|(c, _)| c.level == level).map(|(_, d)| d.object.clone()).collect()
    }

    /// What the view reaches from `p`: every far object, and the middle ones within `MID_WANT`. (By the set's lists alone:
    /// the overrides are not asked, as an address may be slow to answer and a frame waits here.)
    fn wanted(&self, p: [f64; 2]) -> Vec<Cell> {
        let r = MID_WANT;
        let mids = self.frame.cells_in([p[0] - r, p[0] + r, p[1] - r, p[1] + r], MID_LEVEL, 1000.0).into_iter();
        let mids = mids.filter(|c| dist_to(&self.frame, *c, p) <= r && self.has_ground(*c));
        self.two.far_cells().into_iter().chain(mids).collect()
    }

    /// Whether all the view reaches from `p` was asked for, and is in memory or could not be read.
    pub fn there(&self, p: [f64; 2]) -> bool {
        let asked = self.asked.lock().unwrap();
        asked.last.iter().any(|q| near(*q, p)) && asked.queue.is_empty() && asked.busy.is_empty()
    }

    /// What the view reaches from `p` too is read and kept from now on; None: no more.
    pub fn keep_round(&self, p: Option<[f64; 2]>) {
        self.asked.lock().unwrap().ahead = p;
    }

    /// Reads all the view reaches from `p` that is not there yet, side by side, and waits for it: once, as a view takes the
    /// region up, so that its first picture is whole. One that could not be read ends the wait, as an address that does not
    /// answer would hold the game up for each of them: the rest comes as the car drives.
    pub fn read_now(self: &Arc<Self>, p: [f64; 2]) {
        let t0 = Instant::now();
        self.tend(&[p], std::thread::available_parallelism().map_or(1, |n| n.get()));
        while !self.there(p) && self.asked.lock().unwrap().failed.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        bevy::log::info!("world: {} middle and far objects read in {:.2} s", self.far.read().unwrap().len(), t0.elapsed().as_secs_f64());
    }

    /// Every frame: has what is seen from far read round `places` by `readers` threads at most, lets go of what is far
    /// behind, and looks again at what changed (`renew`).
    pub fn tend(self: &Arc<Self>, places: &[[f64; 2]], readers: usize) {
        let now = self.now();
        let mut asked = self.asked.lock().unwrap();
        let mut ps: Vec<[f64; 2]> = Vec::new();
        for &p in places {
            if !ps.iter().any(|q| near(*q, p)) {
                ps.push(p);
            }
        }
        // (the place to come always by itself: it is waited for where it is, `there`, and the one near it may have moved)
        ps.extend(asked.ahead);
        let renew = now >= asked.renew_from && !self.at_work.load(Ordering::Acquire);
        // (a look round where a place moved, and when one that could not be read is due)
        let moved = asked.last.len() != ps.len() || asked.last.iter().zip(&ps).any(|(q, p)| !near(*q, *p));
        if moved || asked.failed.values().any(|f| f.1 <= now) {
            self.look_round(&mut asked, &ps, now);
            while asked.readers < readers.min(asked.queue.len()) {
                asked.readers += 1;
                let store = Arc::downgrade(self);
                std::thread::spawn(move || while store.upgrade().is_some_and(|s| s.read_next()) {});
            }
            asked.last.clone_from(&ps);
        }
        drop(asked);
        if renew {
            self.renew(&ps);
        }
    }

    fn look_round(&self, asked: &mut Asked, ps: &[[f64; 2]], now: f64) {
        let dist = |c: Cell| ps.iter().map(|&p| dist_to(&self.frame, c, p)).fold(f64::INFINITY, f64::min);
        let mut far = self.far.write().unwrap();
        far.retain(|c, _| c.level != MID_LEVEL || dist(*c) <= MID_DROP);
        let wanted: BTreeSet<Cell> = ps.iter().flat_map(|&p| self.wanted(p)).collect();
        // (one asked for again and no longer wanted is forgotten: asked for anew when it is)
        asked.failed.retain(|c, f| f.1 > now && f.1.is_finite() || wanted.contains(c) || asked.busy.contains(c));
        let due = |c: &Cell| asked.queue.contains(c) || asked.failed.get(c).is_none_or(|f| f.1 <= now);
        let missing = wanted.into_iter().filter(|c| !far.contains_key(c) && !asked.busy.contains(c) && due(c));
        let mut queue: Vec<Cell> = missing.collect();
        queue.sort_by(|a, b| dist(*a).total_cmp(&dist(*b)));
        // (asked for: not due again until it has failed again)
        for c in &queue {
            if let Some(f) = asked.failed.get_mut(c) {
                f.1 = f64::INFINITY;
            }
        }
        asked.queue = queue.into();
    }

    /// Reads the next one asked for; false: none is left, and the thread ends.
    fn read_next(&self) -> bool {
        let c = {
            let mut asked = self.asked.lock().unwrap();
            let Some(c) = asked.queue.pop_front() else {
                asked.readers -= 1;
                return false;
            };
            asked.busy.insert(c);
            c
        };
        // (one that breaks off counts as one that could not be read: a view waits until none is being read)
        let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            #[cfg(test)]
            assert!(!self.breaks.load(Ordering::Relaxed), "broken off (scripted)");
            read_distant(self, c)
        }));
        let read = read.unwrap_or_else(|_| Err(format!("the ground from far of cell {} could not be made", c.token())));
        let mut asked = self.asked.lock().unwrap();
        asked.busy.remove(&c);
        match read {
            Ok(o) => {
                asked.failed.remove(&c);
                self.keep(c, o);
            }
            Err(why) => {
                let tries = asked.failed.get(&c).map_or(0, |f| f.0) + 1;
                let wait = retry_wait(tries);
                bevy::log::warn!("world: {why} (try {tries}; asked for again in {wait:.0} s)");
                asked.failed.insert(c, (tries, self.now() + wait));
            }
        }
        true
    }

    /// Seconds since the store was made.
    fn now(&self) -> f64 {
        self.opened.elapsed().as_secs_f64()
    }

    /// Keeps a middle or far object. One that was begun under overrides older than those of the one there is dropped; where
    /// none is there it is kept all the same, and renewed after (`renew`).
    fn keep(&self, c: Cell, o: Distant) {
        let mut far = self.far.write().unwrap();
        if far.get(&c).is_none_or(|d| d.of <= o.of) {
            far.insert(c, o);
        }
    }

    /// Those that may be of overrides that are no longer the set's, or lack what is seen from far in them, with the look and
    /// what they carry.
    fn outdated(&self) -> Vec<(Cell, (u64, Option<u64>))> {
        let now = crate::overrides::generation();
        let far = self.far.read().unwrap();
        far.iter().filter(|(_, d)| d.of != now || d.carries.is_none()).map(|(c, d)| (*c, (d.look, d.carries))).collect()
    }

    /// Whether some of the distant ground in memory is to be looked at again.
    pub fn renewing(&self) -> bool {
        !self.outdated().is_empty()
    }

    /// A new middle object that may have something in it to be seen from far, and after the overrides changed every one in
    /// memory, is looked at again, the nearest first, by a thread of their own, so that no other waits for them; those that
    /// have another look by now, or something in them that is seen from far, are built anew, and each takes the place of the
    /// one there. Here nothing is asked but whether the overrides moved: to ask them can take as long as an address takes to
    /// answer. (Not reached in the browser, where no thread can be started: no world opens there; `browser_tests` lists it.)
    fn renew(self: &Arc<Self>, ps: &[[f64; 2]]) {
        let mut all = self.outdated();
        if all.is_empty() {
            return;
        }
        let dist = |c: Cell| ps.iter().map(|&p| dist_to(&self.frame, c, p)).fold(f64::INFINITY, f64::min);
        all.sort_by(|a, b| b.0.level.cmp(&a.0.level).then(dist(a.0).total_cmp(&dist(b.0))));
        self.at_work.store(true, Ordering::Release);
        let store = Arc::downgrade(self);
        std::thread::spawn(move || {
            // (however it ends)
            struct Ends(Weak<Pictures>);
            impl Drop for Ends {
                fn drop(&mut self) {
                    self.0.upgrade().inspect(|s| s.at_work.store(false, Ordering::Release));
                }
            }
            let ends = Ends(store);
            for (c, had) in all {
                // (the region was left)
                let Some(s) = ends.0.upgrade() else { return };
                match look_at_again(&s, c, had) {
                    Ok(found) => s.put_again(c, found),
                    // (its address does not answer: the others would not come either)
                    Err(e) => {
                        bevy::log::warn!("world: {e}: the ground from far of cell {} stays as it is for now", c.token());
                        s.asked.lock().unwrap().renew_from = s.now() + RETRY_EVERY;
                        return;
                    }
                }
            }
        });
    }

    /// What was found of cell `c`'s object, put to the one there, if it still is.
    fn put_again(&self, c: Cell, found: Found) {
        let mut far = self.far.write().unwrap();
        match (far.get_mut(&c), found) {
            (Some(d), Found::Another(o)) if d.of <= o.of => *d = o,
            (Some(d), Found::Same(look, carries, of)) if (d.look, d.carries.unwrap_or(0)) == (look, carries) => (d.carries, d.of) = (Some(carries), of),
            _ => {}
        }
    }
}

/// The mid or far object of cell `c`, built from its coarse cells, without what is seen from far in it (`look_at_again`).
fn read_distant(b: &Pictures, c: Cell) -> Result<Distant, String> {
    let of = crate::overrides::generation();
    let look = b.look();
    let carries = b.carries_nothing(c).then_some(0);
    Ok(Distant { object: Arc::new(b.distant_in(c, &look, None)?), look: stamp(&look), carries, of })
}

/// The object of cell `c` again, unless the set's look and what is seen from far in it still are what it `had`. (One that
/// nobody has asked for that yet has nothing.)
fn look_at_again(b: &Pictures, c: Cell, had: (u64, Option<u64>)) -> Result<Found, String> {
    let of = crate::overrides::generation();
    let (look, carries) = (b.look(), b.carries(c)?);
    let of_look = stamp(&look);
    if (of_look, carries) == (had.0, had.1.unwrap_or(0)) {
        return Ok(Found::Same(of_look, carries, of));
    }
    let object = Arc::new(b.distant_in(c, &look, b.carried(c)?.as_ref())?);
    Ok(Found::Another(Distant { object, look: of_look, carries: Some(carries), of }))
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

#[cfg(test)]
#[path = "area_look_tests.rs"]
pub(crate) mod area_look_tests;

#[cfg(test)]
#[path = "rock_faces_tests.rs"]
mod rock_faces_tests;

#[cfg(test)]
mod tests {
    use super::area_look_tests::{all_of, put};
    use super::*;
    use crate::world_bake::FAR_LEVEL;
    use std::path::PathBuf;

    /// How long a test waits for a reading on a busy machine before it fails [s].
    const WAIT_S: u64 = 60;

    /// How many corners of the distant ground of `o` are in a shade of the channel `k` alone, and how many of the rest are no
    /// skirt's.
    fn shades(o: &MeshObject, k: usize) -> [usize; 2] {
        let skirt = m7_scene::picture::quantise_colour(crate::road_view::SKIRT);
        o.parts.iter().filter(|p| p.group == 0).flat_map(|p| &p.col).filter(|c| **c != skirt).fold([0; 2], |[n, m], c| {
            let is = (0..3).all(|j| if j == k { c[j] >= 236 } else { c[j] == 0 });
            [n + is as usize, m + !is as usize]
        })
    }

    /// The made-up country with an area over all of it, in this colour: its pictures, read round its start.
    fn coloured(name: &str, rgb: &str) -> (PathBuf, Arc<Pictures>, [f64; 2]) {
        let root = crate::landmarks::tests::country_with_mill(name, [-760.0, 90.0], "Ground", &[]);
        put(&root, "all.ron", &all_of(rgb));
        let b = Arc::new(Pictures::open_uncached(&root).unwrap());
        let s = b.directory().start;
        b.read_now([s[0], s[1]]);
        (root, b, [s[0], s[1]])
    }

    /// All in memory, by their cells.
    fn now(b: &Pictures) -> Vec<(Cell, Arc<MeshObject>)> {
        b.far.read().unwrap().iter().map(|(c, d)| (*c, d.object.clone())).collect()
    }

    /// Frames with the car at `p` until `done`.
    fn settle(b: &Arc<Pictures>, p: [f64; 2], done: &dyn Fn() -> bool) {
        let t0 = Instant::now();
        loop {
            b.tend(&[p], READERS);
            if done() {
                return;
            }
            assert!(t0.elapsed().as_secs() < WAIT_S, "not done");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// The middle and the far ground have an area's colour as the near ground has. (The area ends inside the far cells.)
    #[test]
    fn the_distant_ground_has_the_areas_colour() {
        let (root, b, _) = coloured("look-far", "FF0000");
        let mids = b.of_level(MID_LEVEL);
        assert!(!mids.is_empty());
        for o in &mids {
            let [red, other] = shades(o, 0);
            assert!(red > 1000 && other == 0, "{}: {red} and {other}", o.cell.token());
        }
        let fars: Vec<_> = b.of_level(FAR_LEVEL).iter().map(|o| shades(o, 0)).collect();
        assert!(fars.iter().any(|n| n[0] > 100 && n[1] > 100), "{fars:?}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A changed colour renews the distant ground in its place: no middle or far view goes before the new one is there.
    /// What changes nothing of the ground's colours builds nothing again.
    #[test]
    fn a_changed_colour_renews_the_distant_ground_in_place() {
        let (root, b, p) = coloured("look-far-changed", "FF0000");
        settle(&b, p, &|| b.there(p) && !b.renewing());
        let before = now(&b);
        crate::overrides::tests::round_model(&root, [0.8, 0.0, 0.8, 1.0]);
        assert_eq!(crate::overrides::look_again(&root), Ok(true));
        settle(&b, p, &|| !b.renewing());
        assert!(now(&b).iter().zip(&before).all(|(a, b)| Arc::ptr_eq(&a.1, &b.1)), "a tree's model alone changed");
        put(&root, "all.ron", &all_of("0000FF"));
        assert_eq!(crate::overrides::look_again(&root), Ok(true));
        settle(&b, p, &|| {
            assert!(b.there(p) && now(&b).iter().map(|o| o.0).eq(before.iter().map(|o| o.0)));
            !b.renewing()
        });
        for (o, old) in now(&b).iter().zip(&before) {
            let ([blue, _], [red, _], [was, _]) = (shades(&o.1, 2), shades(&o.1, 0), shades(&old.1, 0));
            assert!(!Arc::ptr_eq(&o.1, &old.1) && red == 0 && blue == was, "{}", o.0.token());
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A middle view begun under the look before, that arrives late: dropped where a newer one is, kept where none is
    /// and renewed after.
    #[test]
    fn a_mid_begun_under_the_look_before_is_dropped() {
        let (root, b, p) = coloured("look-far-late", "FF0000");
        let cell = b.of_level(MID_LEVEL)[0].cell;
        let late = read_distant(&b, cell).unwrap();
        put(&root, "all.ron", &all_of("0000FF"));
        assert_eq!(crate::overrides::look_again(&root), Ok(true));
        let new = read_distant(&b, cell).unwrap();
        b.keep(cell, new.clone());
        b.keep(cell, late.clone());
        let there = || b.far.read().unwrap()[&cell].object.clone();
        assert!(Arc::ptr_eq(&there(), &new.object));
        b.far.write().unwrap().remove(&cell);
        b.keep(cell, late.clone());
        assert!(Arc::ptr_eq(&there(), &late.object));
        settle(&b, p, &|| shades(&there(), 2)[0] > 0);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A jump: what is seen from far is read round the place gone to, the nearest first, what was asked for round the
    /// place left is asked for no more, and what lies far behind is let go of. The far views stay.
    #[test]
    fn a_jump_reads_what_is_seen_from_there() {
        let b = Arc::new(Pictures::open_uncached(crate::world_folders::country()).unwrap());
        let s = b.directory().start;
        let home = [s[0], s[1]];
        let away = [home[0] + MID_DROP + MID_WANT + 10_000.0, home[1]];
        assert!(now(&b).is_empty() && !b.there(home), "nothing asked for yet");
        // (asked for, and nobody to read it)
        b.tend(&[home], 0);
        let queue = |b: &Pictures| b.asked.lock().unwrap().queue.clone();
        let far = |c: &Cell| dist_to(&b.frame, *c, home);
        let first = queue(&b);
        assert!(first.iter().any(|c| c.level == MID_LEVEL) && first.iter().any(|c| c.level == FAR_LEVEL));
        assert!(first.iter().zip(first.iter().skip(1)).all(|(a, b)| far(a) <= far(b)), "not the nearest first");
        assert!(!b.there(home));
        b.tend(&[away], 0);
        assert!(queue(&b).iter().all(|c| c.level == FAR_LEVEL), "what is seen from the place left is still asked for");
        b.read_now(home);
        let (mids, fars) = (b.of_level(MID_LEVEL).len(), b.of_level(FAR_LEVEL).len());
        assert_eq!((mids + fars, b.there(home)), (first.len(), true));
        assert!(!b.there(away), "not asked for from there");
        b.tend(&[away], READERS);
        assert_eq!((b.of_level(MID_LEVEL).len(), b.of_level(FAR_LEVEL).len()), (0, fars));
        // Back again, with the other place kept: read anew.
        b.keep_round(Some(home));
        settle(&b, away, &|| b.there(home) && b.there(away));
        assert_eq!(b.of_level(MID_LEVEL).len(), mids);
    }

    /// A place chosen just ahead of a car that moved a little since the last look round is there in the end: both are near
    /// the car, and too far from where it was then.
    #[test]
    fn a_place_just_ahead_of_the_car_is_waited_for_to_the_end() {
        let b = Arc::new(Pictures::open_uncached(crate::world_folders::country()).unwrap());
        let s = b.directory().start;
        let at = |east: f64| [s[0] + east, s[1]];
        b.read_now(at(0.0));
        b.keep_round(Some(at(35.0)));
        settle(&b, at(20.0), &|| b.there(at(35.0)));
    }

    /// The same store for all who ask for a region's pictures while one of them holds it, another for another region;
    /// left by all, its threads let go of it too.
    #[test]
    fn a_regions_pictures_are_held_once() {
        let open = || Arc::new(Bricks::open_uncached(crate::world_folders::country()).unwrap());
        let (a, other) = (open(), open());
        let (one, two) = (of(&a), of(&a));
        assert!(Arc::ptr_eq(&one, &two) && !Arc::ptr_eq(&one, &of(&other)));
        let s = a.directory().start;
        one.tend(&[[s[0], s[1]]], READERS);
        let left = Arc::downgrade(&one);
        drop((one, two));
        let t0 = Instant::now();
        while left.strong_count() > 0 {
            assert!(t0.elapsed().as_secs() < WAIT_S, "never let go of");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(now(&of(&a)).is_empty());
    }

    /// What cannot be read is waited for no longer, and read when it is due again; what is there stays.
    #[test]
    fn what_could_not_be_read_is_asked_for_again() {
        let (root, b, p) = coloured("far-again", "FF0000");
        let cell = b.of_level(MID_LEVEL)[0].cell;
        b.far.write().unwrap().remove(&cell);
        let due = b.now() + 0.2;
        b.asked.lock().unwrap().failed.insert(cell, (1, due));
        b.tend(&[p], READERS);
        assert!(b.there(p), "waited for");
        settle(&b, p, &|| b.far.read().unwrap().contains_key(&cell));
        assert!(b.now() >= due && b.asked.lock().unwrap().failed.is_empty());
        // (asked for again, it is not due while it waits to be read, however often a look round comes; one no longer wanted
        // is forgotten. The readers of before are to end first, or one takes it)
        settle(&b, p, &|| b.asked.lock().unwrap().readers == 0);
        b.far.write().unwrap().remove(&cell);
        b.asked.lock().unwrap().failed.insert(cell, (1, 0.0));
        for east in [0.0, 100.0] {
            b.tend(&[[p[0] + east, p[1]]], 0);
            let asked = b.asked.lock().unwrap();
            assert!(asked.queue.contains(&cell) && asked.failed[&cell] == (1, f64::INFINITY), "{east}");
        }
        b.tend(&[[p[0] + 100_000.0, p[1]]], 0);
        assert!(!b.asked.lock().unwrap().failed.contains_key(&cell));
        settle(&b, p, &|| b.far.read().unwrap().contains_key(&cell));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The files that what is seen from far is made of are away once the region is open: the wait for its first picture
    /// ends all the same, and all of it comes once they are back.
    #[test]
    fn what_cannot_be_read_holds_no_picture_up() {
        let (root, b, p) = coloured("far-away", "FF0000");
        let all = now(&b).len();
        let b = Arc::new(Pictures::new(Arc::new(Bricks::open_uncached(&root).unwrap())));
        let (here, away) = (root.join(m7_open_format::FOLDER), root.join("away"));
        std::fs::rename(&here, &away).unwrap();
        b.read_now(p);
        let failed = |b: &Pictures| b.asked.lock().unwrap().failed.len();
        assert!(failed(&b) > 0);
        settle(&b, p, &|| b.there(p));
        assert!(now(&b).len() + failed(&b) == all, "{} there, {} failed of {all}", now(&b).len(), failed(&b));
        std::fs::rename(&away, &here).unwrap();
        settle(&b, p, &|| now(&b).len() == all);
        assert_eq!(failed(&b), 0);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A view from far whose making breaks off is one that could not be read: nothing waits for it, and the threads go on.
    #[test]
    fn a_view_that_breaks_off_is_asked_for_again() {
        let b = Arc::new(Pictures::open_uncached(crate::world_folders::country()).unwrap());
        let s = b.directory().start;
        let p = [s[0], s[1]];
        b.breaks.store(true, Ordering::Relaxed);
        b.read_now(p);
        settle(&b, p, &|| b.there(p));
        assert!(now(&b).is_empty() && !b.asked.lock().unwrap().failed.is_empty());
        b.breaks.store(false, Ordering::Relaxed);
        settle(&b, p, &|| b.asked.lock().unwrap().failed.is_empty());
        assert_eq!(now(&b).len(), b.wanted(p).len());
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
            let one = Pictures::open_uncached(root).unwrap().build_cells(c, low, level, &None).unwrap();
            assert!(!one.is_empty());
            let several = Pictures::open_uncached(root).unwrap();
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
}
