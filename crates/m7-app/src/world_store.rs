//! The world scene in the game: its scene bricks (`world_bricks`) read from a folder, a zip
//! or the cache of a download.
//!
//! The folder is a version folder (`v12/`), holding one area (`world_bricks`: a region, the
//! bricks of a level-5 cell, which share a frame) or several. A World is one area
//! of it, on that area's own frame: opening it puts the area's directory together (the
//! frame, the start, the places, the credits) and builds the far objects it lists, then,
//! blocking, the mid objects round the start and the felt tiles within `TILE_WANT` of it.
//! While driving, `pump` (called by `Sim::advance` every frame, also headless) takes what
//! the loader threads finished, asks for the tiles and mids coming into reach (and the
//! tiles of a mid just built) and lets go of those far behind. The loaders read the nearest
//! first, each a brick of its own, and one is kept for a car put elsewhere meanwhile (`Work::pick`). The physics is
//! `WorldTerrain` over the tiles in memory; the simulation holds while the ground round the
//! car is not there (`ready_near`).
//!
//! An object that could not be read (the network down, a damaged answer) is asked for
//! again after a pause that grows (`RETRY_WAITS`, then every `RETRY_EVERY`), so a hold
//! ends when the network comes back; while one near the car is missing, `hold_note` says
//! so for the screen.
//!
//! Contact: each tile read adds its obstacles (walls, buildings, rails, barriers, parked
//! vehicles) to the scene's layout, once (the same wall is whole in several tiles: equal
//! obstacles are added once). The list only grows while the scene is driven, so the
//! obstacles keep their indexes (the contacts in progress are kept by them). A landmark's come with the brick that
//! holds its foot (`landmarks`), once, whichever of the brick's tiles is read first. *Flagged: a long drive
//! keeps every obstacle it passed.*

use crate::landmarks::Standing;
use crate::layout::{Layout, Obstacle, ObstacleGrid, Shape};
use crate::world_bricks::Bricks;
use m7_scene::overrides::{self, Listed, Part};
use m7_scene::picture::{Kind, MeshObject};
use m7_scene::s2cell::Cell;
use m7_scene::s2frame::S2Frame;
use m7_scene::world::{Tile, WorldTerrain, TILE_LEVEL};
use m7_scene::Scene;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, RwLock};

/// Felt tiles are read within this distance of the car [m] (a tile is about a kilometre:
/// at 200 km/h that is 20 s of driving ahead) and let go beyond `TILE_DROP`.
pub const TILE_WANT: f64 = m7_scene::roads::AROUND;
pub const TILE_DROP: f64 = 2600.0;
/// Mid objects are read within this distance of the car [m] (the far field's fine ring
/// today is 5,120 m) and let go beyond `MID_DROP`.
pub const MID_WANT: f64 = 6000.0;
pub const MID_DROP: f64 = 8000.0;
/// The simulation runs while every tile within this distance of the car is there [m]: the
/// car's length and contact reach, rounded up.
pub const HOLD_REACH: f64 = 60.0;
/// The loader threads: two for the ground round the car, as a brick put together keeps one busy for seconds, and one more for
/// ground nearer than what those two are at (`Work::pick`).
const WORKERS: usize = 3;
/// Pauses before an object that could not be read is asked for again [s]: after the first
/// failure, the second, ...; then every `RETRY_EVERY`.
pub const RETRY_WAITS: [f64; 4] = [2.0, 5.0, 10.0, 30.0];
pub const RETRY_EVERY: f64 = 30.0;

/// The pause after `tries` failures of one object [s].
pub fn retry_wait(tries: u32) -> f64 {
    RETRY_WAITS.get(tries.saturating_sub(1) as usize).copied().unwrap_or(RETRY_EVERY)
}

/// The version folder this run's world is read from (`world_fetch::home`): a baked folder
/// (`--baked-url` or `$M7_WORLD`, else `assets/world` here or by the program), or the cache
/// of the download from an address given.
pub fn folder() -> Option<PathBuf> {
    crate::world_fetch::home()
}

enum Job {
    Mid(Cell),
    Tile(Cell),
}

impl Job {
    fn cell(&self) -> Cell {
        let (Job::Mid(c) | Job::Tile(c)) = *self;
        c
    }
}

/// What the loaders are to read, and what they are at.
#[derive(Default)]
struct Work {
    waiting: Vec<Job>,
    begun: Vec<Cell>,
    /// The places the ground is kept round (the car's), as of the last look round.
    round: Vec<[f64; 2]>,
    /// The world is gone: the loaders end.
    over: bool,
}

impl Work {
    /// The next job for a free loader: the nearest to the car, but for a tile whose brick another loader is putting together
    /// (it would only wait for it; `joined`: the brick is there). What is begun is read to its end, and the car may be put
    /// elsewhere meanwhile: so the last free loader begins only what is nearer than all that the others are at.
    fn pick(&mut self, frame: &S2Frame, joined: impl Fn(Cell) -> bool) -> Option<Job> {
        let brick = |c: Cell| (c.level == TILE_LEVEL).then(|| c.parent(crate::world_bricks::BRICK_LEVEL));
        let taken: Vec<Cell> = self.begun.iter().filter_map(|c| brick(*c)).filter(|b| !joined(*b)).collect();
        let dist = |c: Cell| self.round.iter().map(|&p| dist_to(frame, c, p)).fold(f64::INFINITY, f64::min);
        let free = self.waiting.iter().map(Job::cell).enumerate().filter(|(_, c)| brick(*c).is_none_or(|b| !taken.contains(&b)));
        let (k, d) = free.map(|(k, c)| (k, dist(c))).min_by(|a, b| a.1.total_cmp(&b.1))?;
        if self.begun.len() + 1 >= WORKERS && self.begun.iter().any(|c| dist(*c) <= d) {
            return None;
        }
        let job = self.waiting.remove(k);
        self.begun.push(job.cell());
        Some(job)
    }
}

/// A tile read, with its obstacles and their bits (made on the loader thread), its
/// brick's exact ground and fixed obstacles (`lot_brick`) when it carries them, and its brick's landmarks.
type TileRead = (Arc<Tile>, Vec<(Vec<u64>, Obstacle)>, Option<Brickwide>, Vec<Arc<Standing>>);

/// A brick's exact ground and fixed obstacles, by its cell's id.
pub type Brickwide = (u64, Arc<crate::lot_brick::Placed>);

/// A mid or far object in memory.
#[derive(Clone)]
pub struct Distant {
    pub object: Arc<MeshObject>,
    /// The look its ground was coloured with (`world_bricks::stamp`).
    look: u64,
    /// What it carries that is seen from far (`Bricks::carries`); None while that has not been asked, where the set's text files
    /// say that something may be (`carries_nothing`). No object waits for it:
    /// the near ground is known by the middle objects, and a model may be long in coming.
    carries: Option<u64>,
    /// The overrides it is known to be of (`overrides::generation`, taken before they were asked): where that has moved,
    /// whether its look still is the set's is to be found out (`World::renew`).
    of: u32,
}

enum Done {
    Mid(Cell, Result<Distant, String>),
    /// A mid or far object that was in memory, looked at again after the overrides changed: built anew, or found to
    /// have the set's look still.
    Renewed(Cell, Result<Found, String>),
    Tile(Cell, Result<TileRead, String>),
}

enum Found {
    Another(Distant),
    /// The look it has and what it carries, still the set's, and the overrides they were looked for in.
    Same(u64, u64, u32),
}

/// What is known and asked for.
#[derive(Default)]
struct Index {
    /// Mid objects and tiles asked for.
    mid_pending: HashSet<(u32, u32)>,
    tile_pending: HashSet<(u32, u32)>,
    /// Objects that could not be read: why, how many times, and when to ask again.
    failed: HashMap<(u8, u32, u32), Failed>,
    /// Obstacles added so far (their bits), so a wall whole in several tiles is added once.
    obstacles: HashSet<Vec<u64>>,
    /// The bricks whose landmarks' obstacles are in the layout.
    landmarks_added: HashSet<u64>,
    /// The bricks whose own obstacles (`lot_brick`) are in the layout.
    placed_added: HashSet<u64>,
    /// The names of the pieces whose props are in the layout (`lot_brick::LOT`): each
    /// name's once.
    props_on: HashSet<String>,
    /// The places kept at the last look round (the car's).
    last: Vec<[f64; 2]>,
    /// A place whose ground is read and kept beside the car's (`World::keep_round`).
    ahead: Option<[f64; 2]>,
    /// Not before then is the distant ground looked at again: a part of it could not be read [s since the world was
    /// opened].
    renew_from: f64,
}

/// An object that could not be read.
struct Failed {
    why: String,
    tries: u32,
    /// When it is asked for again [s since the world was opened].
    next: f64,
}

/// An area of the folder and its frame.
#[derive(Clone, Debug)]
pub struct AreaFrame {
    pub name: String,
    pub frame: S2Frame,
    /// The level-11 cells its bricks are of.
    pub bricks: Arc<HashSet<u64>>,
}

impl AreaFrame {
    /// The place `xyz` (a direction) in the frame's metres, if a brick of the area lies there
    /// (anywhere in its level-5 cells).
    pub fn holds(&self, xyz: [f64; 3]) -> Option<[f64; 2]> {
        let o = self.frame.xyz(0.0, 0.0);
        // (on the frame's side of the earth: the frame's plane meets the line through the
        // other side too)
        if xyz[0] * o[0] + xyz[1] * o[1] + xyz[2] * o[2] <= 0.0 {
            return None;
        }
        let p = self.frame.local_of(xyz);
        let held = self.bricks.contains(&self.frame.cell(p[0], p[1], crate::world_bricks::BRICK_LEVEL).id());
        (held && p.iter().all(|v| v.is_finite())).then_some(p)
    }
}

/// A region's seas as a `World` keeps them: each level-9 cell's whose header was read
/// (`world_bricks::Seas`), from the directory put together when the world was opened;
/// when a header could not be read, put together again every `RETRY_EVERY`.
struct SeaCells {
    region: Arc<Bricks>,
    cells: HashMap<u64, f64>,
    whole: bool,
    /// When they are put together again [s since the world was opened].
    next: f64,
}

impl SeaCells {
    fn take(&mut self, (_, seas, whole): (Arc<Scene>, crate::world_bricks::Seas, bool), now: f64) {
        self.cells = seas.iter().map(|(c, sea)| (c.id(), *sea)).collect();
        (self.whole, self.next) = (whole, now + RETRY_EVERY);
    }
}

pub struct World {
    /// The version folder.
    pub root: PathBuf,
    /// The area this is (a region of the folder's bricks, on its frame).
    pub area: String,
    /// Every area of the folder, with its frame (a jump to a place of another area opens
    /// that one: `globe_jump`).
    pub areas: Vec<AreaFrame>,
    /// The area's directory the start is in: frame, start, places, credits, waters.
    pub directory: Scene,
    pub frame: S2Frame,
    pub face: u8,
    /// The sea of each level-9 cell's header (`sea_within`).
    seas: Mutex<SeaCells>,
    pub terrain: Arc<WorldTerrain>,
    /// The far objects of every directory (a few dozen; each lists its mids).
    pub fars: RwLock<Vec<Distant>>,
    /// The mid objects in memory (the view draws them; each lists its tiles).
    pub mids: RwLock<HashMap<(u32, u32), Distant>>,
    index: Mutex<Index>,
    jobs: Mutex<Sender<Job>>,
    done: Mutex<Receiver<Done>>,
    /// What a renewal gives its answers to (`renew`), and whether one is at work.
    answers: Mutex<Sender<Done>>,
    at_work: Arc<AtomicBool>,
    /// Objects asked for and no longer wanted before a loader came to them (level, i, j).
    dropped: Arc<Mutex<HashSet<(u8, u32, u32)>>>,
    /// What the loaders choose from, and what wakes them.
    work: Arc<(Mutex<Work>, Condvar)>,
    /// When it was opened (the clock of the retries).
    opened: std::time::Instant,
    /// The pause after a number of failures [s] (`retry_wait`; the tests' shorter).
    retry: fn(u32) -> f64,
    /// The bricks read that carry their own ground and fixed obstacles (`lot_brick`): kept
    /// once read (their pieces are in `terrain`; their obstacles, and the props placed on
    /// their pieces, stay in the layout, so their indexes hold).
    placed: Mutex<std::collections::BTreeMap<u64, Arc<crate::lot_brick::Placed>>>,
    /// The region it is of.
    region: Arc<Bricks>,
    /// The landmarks of the bricks read, by the brick: kept once read, as their obstacles stay in the layout.
    landmarks: Mutex<std::collections::BTreeMap<u64, Vec<Arc<Standing>>>>,
}

/// A part per felt tile in memory; the places and the routes' outlines are
/// the folder's directory's.
impl m7_scene::roads::Roads for World {
    fn part_at(&self, x: f64, z: f64) -> Option<Arc<dyn m7_scene::roads::Part>> {
        self.terrain.tile_at(x, z).map(|t| t as Arc<dyn m7_scene::roads::Part>)
    }
    fn parts_near(&self, x: f64, z: f64, reach: f64) -> Vec<Arc<dyn m7_scene::roads::Part>> {
        let near = self.terrain.tiles_near(x, z, reach);
        near.into_iter().map(|t| t as Arc<dyn m7_scene::roads::Part>).collect()
    }
    fn georef(&self) -> m7_scene::geo::Georef {
        m7_scene::geo::Georef::World(self.frame)
    }
    fn places(&self) -> &[m7_scene::format::Place] {
        &self.directory.places
    }
    fn routes(&self) -> Vec<(u32, &[m7_scene::RoadSample])> {
        let d = &self.directory;
        d.world.roads.iter().zip(&d.roads).map(|(p, r)| (p.id, &r.samples[..])).collect()
    }
}

/// An object's bytes by its path under the version folder (`osm/11/<token>.<sum>.brick.m7z`,
/// `osm/5/<token>.list`, ...). Every read of the world's objects goes through here.
/// `root` is the version folder: the cache of a download, and the object is fetched from
/// that download's address when it is not there yet (`world_fetch::fetched_at`: checked,
/// kept); or a baked folder, read as it is; or a zip of scene bricks.
pub fn read_object(root: &Path, rel: &str) -> Result<Vec<u8>, String> {
    if let Some(z) = crate::world_fetch::zip(root) {
        return z?.read(rel);
    }
    if let Some(f) = crate::world_fetch::fetched_at(root) {
        return f.get(rel);
    }
    std::fs::read(root.join(rel)).map_err(|e| format!("{rel}: {e}"))
}

/// The files of the set's `overrides/`, each with its part, in the order of their names: a folder's as
/// they lie there, a zip's by its own names, an address's by each part's `files.txt`. None where the set
/// has no such folder. A file's size and checksum are its list's; both are 0 where only reading the file
/// tells them (a folder, a zip). A file of another kind in a folder is passed over (`--check-bricks`
/// names it).
pub fn overrides_files(root: &Path) -> Result<Vec<(Part, Listed)>, String> {
    let mut out = if let Some(z) = crate::world_fetch::zip(root) {
        known_of(z?.names())
    } else if let Some(f) = crate::world_fetch::fetched_at(root) {
        let mut all = Vec::new();
        for part in Part::ALL {
            let rel = overrides::list_rel(part);
            match f.get(&rel) {
                Ok(b) => all.extend(overrides::list_of(&b).map_err(|e| format!("{rel}: {e}"))?.into_iter().map(|l| (part, l))),
                Err(e) if crate::world_bricks::is_absent(&e) => {}
                Err(e) => return Err(e),
            }
        }
        all
    } else {
        overrides_in(&root.join(overrides::FOLDER))
    };
    out.sort_by(|a, b| (a.0, &a.1.path).cmp(&(b.0, &b.1.path)));
    Ok(out)
}

/// Those of a folder `overrides/` on this disk, `dir`, whatever it is called, in the order of their names.
pub fn overrides_in(dir: &Path) -> Vec<(Part, Listed)> {
    let names: Vec<String> = crate::world_bricks::files_under(dir).into_iter().map(|f| format!("{}/{f}", overrides::FOLDER)).collect();
    let mut out = known_of(names.iter().map(String::as_str));
    out.sort_by(|a, b| (a.0, &a.1.path).cmp(&(b.0, &b.1.path)));
    out
}

/// The files of overrides among these names of a set's.
fn known_of<'a>(names: impl Iterator<Item = &'a str>) -> Vec<(Part, Listed)> {
    names.filter_map(overrides::known).map(|(part, path)| (part, Listed { path, bytes: 0, sum: 0 })).collect()
}

/// One of them, whole: from an address, held to its list's size and checksum (`Fetcher::get`).
pub fn read_override(root: &Path, part: Part, file: &Listed) -> Result<Vec<u8>, String> {
    let rel = overrides::rel(part, &file.path);
    if overrides::known(&rel).is_none() {
        return Err(format!("{rel}: no name of a file of {}/", overrides::FOLDER));
    }
    read_object(root, &rel)
}

/// The mid or far object of cell `c`, built from its coarse cells, without what is seen from far in it (`look_at_again`).
fn read_distant(b: &Bricks, c: Cell) -> Result<Distant, String> {
    let of = crate::overrides::generation();
    let look = b.look();
    let carries = b.carries_nothing(c).then_some(0);
    Ok(Distant { object: Arc::new(b.distant_in(c, &look, None)?), look: crate::world_bricks::stamp(&look), carries, of })
}

/// The object of cell `c` again, unless the set's look and what is seen from far in it still are what it `had`. (One that
/// nobody has asked for that yet has nothing.)
fn look_at_again(b: &Bricks, c: Cell, had: (u64, Option<u64>)) -> Result<Found, String> {
    let of = crate::overrides::generation();
    let (look, carries) = (b.look(), b.carries(c)?);
    let stamp = crate::world_bricks::stamp(&look);
    if (stamp, carries) == (had.0, had.1.unwrap_or(0)) {
        return Ok(Found::Same(stamp, carries, of));
    }
    let object = Arc::new(b.distant_in(c, &look, b.carried(c)?.as_ref())?);
    Ok(Found::Another(Distant { object, look: stamp, carries: Some(carries), of }))
}

/// Tile `c`, with its brick's exact ground and fixed obstacles (`lot_brick`) when it
/// carries them, from the same reading of the brick (an error in them is logged, and the
/// tile kept; said once per brick, not for each of its tiles).
fn read_tile(b: &Bricks, c: Cell) -> Result<(Arc<Tile>, Option<Brickwide>, Vec<Arc<Standing>>), String> {
    let t = b.tile(c)?;
    let brick = c.parent(crate::world_bricks::BRICK_LEVEL);
    let (mut placed, mut landmarks) = (None, Vec::new());
    match b.full(brick) {
        Ok(f) => (placed, landmarks) = (f.placed.clone(), f.landmarks.clone()),
        Err(e) => {
            static SAID: Mutex<std::collections::BTreeSet<u64>> = Mutex::new(std::collections::BTreeSet::new());
            if SAID.lock().unwrap().insert(brick.id()) {
                bevy::log::warn!("brick {}: its exact ground and obstacles not read: {e}", brick.token());
            }
        }
    }
    if let Some(&k) = ROUGHNESS.get() {
        t.terrain.set_roughness(k);
    }
    Ok((Arc::new(t), placed, landmarks))
}

/// An obstacle's bits (equal obstacles from two tiles are one).
pub(crate) fn bits(o: &Obstacle) -> Vec<u64> {
    let mut v = vec![o.kind as u64];
    match o.shape {
        Shape::Circle { c, r } => v.extend([0, c[0].to_bits(), c[1].to_bits(), r.to_bits()]),
        Shape::Aabb { c, half } => v.extend([1, c[0].to_bits(), c[1].to_bits(), half[0].to_bits(), half[1].to_bits()]),
        Shape::Turned { c, half, turn } => v.extend([3, c[0].to_bits(), c[1].to_bits(), half[0].to_bits(), half[1].to_bits(), turn.to_bits()]),
        Shape::Segment { a, b, r, y } => v.extend([2, a[0].to_bits(), a[1].to_bits(), b[0].to_bits(), b[1].to_bits(), r.to_bits(), y[0].to_bits(), y[1].to_bits()]),
    }
    v
}

/// The obstacles appended to `layout`, put in its grid.
fn index(layout: &mut Layout) {
    match &mut layout.grid {
        Some(g) => g.add(&layout.obstacles),
        None => layout.grid = Some(ObstacleGrid::build(&layout.obstacles)),
    }
}

/// A tile's obstacles: its walls, buildings, rails and barriers (`Layout::road`) and its
/// parked vehicles.
fn tile_obstacles(t: &Tile) -> Vec<Obstacle> {
    let mut v = Layout::road(&t.scene).obstacles;
    for p in &t.scene.world.parked {
        if let Some(k) = crate::vehicles::VehicleKind::read().nth(p.kind.into()) {
            v.push(crate::vehicles::obstacle(k, p.c, p.yaw));
        }
    }
    v
}

impl Drop for World {
    fn drop(&mut self) {
        self.work.0.lock().unwrap_or_else(|e| e.into_inner()).over = true;
        self.work.1.notify_all();
    }
}

impl World {
    /// The area whose bricks hold cell `brick` (level 11).
    pub fn area_of(&self, brick: Cell) -> Option<&AreaFrame> {
        area_of(&self.areas, brick)
    }

    /// The far ground in memory, by its level-9 cells.
    #[cfg(test)]
    pub fn far_objects(&self) -> Vec<Arc<MeshObject>> {
        self.fars.read().unwrap().iter().map(|d| d.object.clone()).collect()
    }

    /// Open area `area` of the world in `folder` (a version folder; None: `default_area`),
    /// with the ground round its start read.
    pub fn open(folder: &Path, area: Option<&str>) -> Result<World, String> {
        World::open_round(folder, area, None, retry_wait)
    }

    /// The area of `folder` that holds the place `latlon` [deg], the ground round that place
    /// read first instead of its start's.
    pub fn open_for(folder: &Path, latlon: [f64; 2]) -> Result<World, String> {
        let (area, p) = crate::globe_jump::area_of_place(&areas_of(folder)?, latlon)?;
        World::open_round(folder, Some(&area), Some(p), retry_wait)
    }

    /// Area `area`, the ground round `round` (None: its start) read; what could not be read
    /// is asked for again after `retry(failures)` seconds.
    fn open_round(folder: &Path, area: Option<&str>, round: Option<[f64; 2]>, retry: fn(u32) -> f64) -> Result<World, String> {
        let t0 = std::time::Instant::now();
        let root = folder.to_path_buf();
        let dir_level = crate::world_bake::DIR_LEVEL;
        let (all, areas) = directories_of(folder)?;
        let area = match area {
            Some(a) => areas.iter().find(|x| x.name == a).ok_or(format!("{}: no area {a} (there: {})", root.display(), areas.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ")))?.name.clone(),
            None => default_area(&areas).ok_or(format!("{}: no directory", root.display()))?,
        };
        let dirs: Vec<Scene> = all.into_iter().filter(|(n, _)| *n == area).map(|d| d.1).collect();
        let first = dirs.first().ok_or(format!("{}: no directory", root.display()))?;
        let frame = m7_scene::world::s2frame(first).ok_or("world directory: no frame")?;
        // The directory holding the start.
        let start = first.start;
        let face = frame.cell(start[0], start[1], dir_level).face;
        let home = frame.cell(start[0], start[1], dir_level);
        let directory = dirs.iter().find(|d| d.world.tile.as_ref().is_some_and(|t| (t.i, t.j) == (home.i, home.j))).unwrap_or(first).clone();
        // (all is read through the region: the far ground it lists over the side of its level-5 cell
        // is laid in its frame)
        let region = crate::world_bricks::area(&root, &area).ok_or(format!("{}: no area {area}", root.display()))?;
        // Every far object the directories list.
        let mut fars = Vec::new();
        for d in &dirs {
            let t = d.world.tile.as_ref().ok_or("world directory: no cell")?;
            let dc = Cell { face: t.face, level: t.level, i: t.i, j: t.j };
            let listed = dc.children(crate::world_bake::FAR_LEVEL - dc.level).zip(&d.world.kids).filter(|x| *x.1 != 0).map(|x| x.0);
            // (side by side: from a download they are a few megabytes the first time)
            let b = &region;
            let read: Vec<_> = std::thread::scope(|sc| {
                let asks: Vec<_> = listed.map(|c| sc.spawn(move || read_distant(b, c))).collect();
                asks.into_iter().map(|h| h.join().unwrap()).collect()
            });
            for o in read {
                fars.push(o?);
            }
        }
        // (the seas of the directory just put together, not read again)
        let made = region.directory_seas(false);
        let mut seas = SeaCells { region: region.clone(), cells: HashMap::new(), whole: false, next: 0.0 };
        seas.take(made, 0.0);
        let (jtx, jrx) = channel::<Job>();
        let (dtx, drx) = channel::<Done>();
        let answers = Mutex::new(dtx.clone());
        let dropped: Arc<Mutex<HashSet<(u8, u32, u32)>>> = Arc::default();
        let work: Arc<(Mutex<Work>, Condvar)> = Arc::default();
        let asked = Arc::new(Mutex::new(jrx));
        for _ in 0..WORKERS {
            let (work, dtx, b, dropped, asked) = (work.clone(), dtx.clone(), region.clone(), dropped.clone(), asked.clone());
            std::thread::spawn(move || loop {
                let mut w = work.0.lock().unwrap();
                let job = loop {
                    if w.over {
                        return;
                    }
                    w.waiting.extend(asked.lock().unwrap().try_iter());
                    let mut left = dropped.lock().unwrap();
                    w.waiting.retain(|j| !left.remove(&(j.cell().level, j.cell().i, j.cell().j)));
                    drop(left);
                    if let Some(job) = w.pick(&frame, |c| b.joined(c)) {
                        break job;
                    }
                    w = work.1.wait(w).unwrap();
                };
                drop(w);
                let c = job.cell();
                let d = match job {
                    Job::Mid(c) => Done::Mid(c, read_distant(&b, c)),
                    Job::Tile(c) => Done::Tile(c, read_tile(&b, c).map(|(t, b, l)| {
                        let o = tile_obstacles(&t).into_iter().map(|o| (bits(&o), o)).collect();
                        (t, o, b, l)
                    })),
                };
                work.0.lock().unwrap().begun.retain(|b| *b != c);
                work.1.notify_all();
                if dtx.send(d).is_err() {
                    return;
                }
            });
        }
        let w = World {
            root,
            area,
            areas,
            directory,
            frame,
            face,
            seas: Mutex::new(seas),
            terrain: Arc::new(WorldTerrain::new(frame)),
            fars: RwLock::new(fars),
            mids: RwLock::new(HashMap::new()),
            index: Mutex::new(Index::default()),
            jobs: Mutex::new(jtx),
            done: Mutex::new(drx),
            answers,
            at_work: Arc::default(),
            dropped,
            work,
            opened: std::time::Instant::now(),
            retry,
            placed: Mutex::new(Default::default()),
            region: region.clone(),
            landmarks: Mutex::default(),
        };
        // The ground round the start (or the place asked for), read now (in parallel).
        let s = round.unwrap_or([start[0], start[1]]);
        let mids = w.wanted_mids(s);
        let b = &region;
        let got: Vec<_> = std::thread::scope(|sc| mids.iter().map(|&c| sc.spawn(move || (c, read_distant(b, c)))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
        // (round a place asked for, what could not be read is asked for again as in driving)
        let again = |c: Cell, why: String| match round {
            Some(_) => {
                w.failed(&mut w.index.lock().unwrap(), c, why, w.now());
                Ok(())
            }
            None => Err(why),
        };
        for (c, r) in got {
            match r {
                Ok(o) => w.keep_distant(c, o),
                Err(e) => again(c, e)?,
            }
        }
        let tiles = w.wanted_tiles(s);
        let got: Vec<_> = std::thread::scope(|sc| tiles.iter().map(|&c| sc.spawn(move || (c, read_tile(b, c)))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
        for (c, r) in got {
            match r {
                Ok((t, b, l)) => {
                    w.keep_landmarks(c, l);
                    w.terrain.insert(t);
                    b.into_iter().for_each(|b| w.keep_placed(b));
                }
                Err(e) => again(c, e)?,
            }
        }
        bevy::log::info!(
            "world {} ({}): {} directories, {} far objects, {} mid and {} tiles round {} read in {:.2} s",
            w.root.display(),
            w.area,
            dirs.len(),
            w.fars.read().unwrap().len(),
            w.mids.read().unwrap().len(),
            w.terrain.loaded().len(),
            if round.is_some() { "the place" } else { "the start" },
            t0.elapsed().as_secs_f64()
        );
        Ok(w)
    }

    /// The seas of the region's level-9 cells (put together again first when a header
    /// could not be read and it is time to try again).
    fn sea_cells(&self) -> std::sync::MutexGuard<'_, SeaCells> {
        let mut s = self.seas.lock().unwrap_or_else(|e| e.into_inner());
        let now = self.now();
        if !s.whole && now >= s.next {
            let made = s.region.directory_seas(true);
            s.take(made, now);
        }
        s
    }

    /// The sea level within `reach` of `p` [m]: the highest of the seas of the level-9
    /// cells there (each header's own), None where none has one.
    pub fn sea_within(&self, p: [f64; 2], reach: f64) -> Option<f64> {
        let s = self.sea_cells();
        let sea = |(&id, &level): (&u64, &f64)| Cell::from_id(id).filter(|c| level > m7_scene::format::NO_SEA + 1.0 && dist_to(&self.frame, *c, p) <= reach).map(|_| level);
        s.cells.iter().filter_map(sea).max_by(f64::total_cmp)
    }

    /// The mid cells within `MID_WANT` of `p` that a far object lists.
    fn wanted_mids(&self, p: [f64; 2]) -> Vec<Cell> {
        let lvl = crate::world_bake::MID_LEVEL;
        let mut out = Vec::new();
        for far in self.fars.read().unwrap().iter().map(|d| &d.object) {
            for (mc, &sum) in far.cell.children(lvl - far.cell.level).zip(&far.kids) {
                if sum != 0 && dist_to(&self.frame, mc, p) <= MID_WANT {
                    out.push(mc);
                }
            }
        }
        out
    }

    /// The tile cells within `TILE_WANT` of `p` that a mid object in memory lists.
    fn wanted_tiles(&self, p: [f64; 2]) -> Vec<Cell> {
        let mids = self.mids.read().unwrap();
        let mut out = Vec::new();
        for c in self.terrain.cells_near(p[0], p[1], TILE_WANT) {
            let m = c.parent(crate::world_bake::MID_LEVEL);
            let Some(mid) = mids.get(&(m.i, m.j)) else { continue };
            if mid.object.kids.get(child_index(m, c)).is_some_and(|&s| s != 0) {
                out.push(c);
            }
        }
        out
    }

    /// The obstacles (with their bits) not yet in `layout`, added, to its grid too.
    /// Returns how many were added.
    fn add_obstacles(&self, layout: &mut Layout, obstacles: Vec<(Vec<u64>, Obstacle)>) -> usize {
        let mut idx = self.index.lock().unwrap();
        let mut n = 0;
        for (b, o) in obstacles {
            if idx.obstacles.insert(b) {
                layout.obstacles.push(o);
                n += 1;
            }
        }
        index(layout);
        n
    }

    /// The lot's exact piece the props `lp` were put by (its brick's piece named
    /// `lot_brick::LOT`), with its terrain: what `world::sync_lot_on_bricks` draws the lot
    /// on and the runs drive it by, the same placement as the props'.
    pub fn lot_piece(
        &self,
        lp: &crate::layout::LotProps,
    ) -> Option<(crate::lot_brick::Piece, Arc<crate::training::LotTerrain>)> {
        let kept = self.placed.lock().unwrap();
        kept.get(&lp.brick)?
            .pieces
            .iter()
            .find(|(p, _)| p.name == crate::lot_brick::LOT)
            .cloned()
    }

    /// A brick's own ground and fixed obstacles, read: kept, and its exact pieces put in the
    /// physics (once).
    fn keep_placed(&self, (id, p): Brickwide) {
        let mut kept = self.placed.lock().unwrap();
        if kept.contains_key(&id) {
            return;
        }
        for e in p.exact(id) {
            self.terrain.set_exact(e);
        }
        kept.insert(id, p);
    }

    /// The landmarks of the brick that tile `c` is of, read with it: kept (once).
    fn keep_landmarks(&self, c: Cell, l: Vec<Arc<Standing>>) {
        if !l.is_empty() {
            self.landmarks.lock().unwrap().entry(c.parent(crate::world_bricks::BRICK_LEVEL).id()).or_insert(l);
        }
    }

    /// The parts of landmarks read so far, each on its ground.
    pub(crate) fn landmarks(&self) -> Vec<Arc<Standing>> {
        self.landmarks.lock().unwrap().values().flatten().cloned().collect()
    }

    /// The obstacles of the landmarks kept that are not yet in `layout`, each brick's once.
    fn add_landmarks(&self, layout: &mut Layout) -> usize {
        let new: Vec<(Vec<u64>, Obstacle)> = {
            let (kept, mut idx) = (self.landmarks.lock().unwrap(), self.index.lock().unwrap());
            let of = kept.iter().filter(|b| idx.landmarks_added.insert(*b.0)).flat_map(|b| b.1);
            of.flat_map(|l| &l.obstacles).map(|o| (bits(o), *o)).collect()
        };
        if new.is_empty() { 0 } else { self.add_obstacles(layout, new) }
    }

    /// The obstacles of the bricks kept (`keep_placed`) not yet in `layout`, appended: each
    /// brick's once, in one block in their written order (kept out of the tiles' matching
    /// by bits: a brick's own are its own), then the props of each of its pieces named
    /// `lot_brick::LOT` (the lot's cones and its challenges'), placed by that piece's
    /// placement, once for the name (stage 4a has one platform).
    fn add_placed(&self, layout: &mut Layout) -> usize {
        let kept = self.placed.lock().unwrap();
        let mut idx = self.index.lock().unwrap();
        let mut n = 0;
        for (&id, p) in kept.iter() {
            if !idx.placed_added.insert(id) {
                continue;
            }
            layout.obstacles.extend_from_slice(&p.obstacles);
            n += p.obstacles.len();
            for (piece, _) in &p.pieces {
                if piece.name != crate::lot_brick::LOT || !idx.props_on.insert(piece.name.clone()) {
                    continue;
                }
                // (the cones before these have their places by the rule of their own)
                let rest = (
                    [
                        f64::NEG_INFINITY,
                        f64::INFINITY,
                        f64::NEG_INFINITY,
                        f64::INFINITY,
                    ],
                    false,
                );
                let before = layout.cones.len();
                layout.placed_cones.resize(before, rest);
                let props = crate::lot_brick::props(piece.at);
                layout.lot_props = Some(crate::layout::LotProps {
                    brick: id,
                    at: piece.at,
                    first: before,
                    own: Layout::parking_lot().lot_cones,
                });
                for c in props {
                    layout.placed_cones.push((c.bounds, c.out));
                    layout.cones.push(c.at);
                }
            }
        }
        index(layout);
        n
    }

    /// The layout of the world at the start: its obstacles so far and its start.
    pub fn layout(&self) -> Layout {
        {
            let mut idx = self.index.lock().unwrap();
            idx.obstacles.clear();
            idx.placed_added.clear();
            idx.landmarks_added.clear();
            idx.props_on.clear();
        }
        let mut l = Layout::default();
        let obstacles = self.terrain.loaded().into_iter().filter_map(|c| self.tile(c)).flat_map(|t| tile_obstacles(&t)).map(|o| (bits(&o), o)).collect();
        self.add_obstacles(&mut l, obstacles);
        self.add_placed(&mut l);
        self.add_landmarks(&mut l);
        let s = self.directory.start;
        // (a start that is a place's own point, which is all a header of `osm/` gives, is taken to the
        // road, as G and `--at` take that place: the ground round it is in memory by now)
        let of = self.directory.places.iter().filter(|p| p.start == Some(s));
        let bare = of.clone().any(|p| s == [p.p[0], p.p[1], 0.0]);
        let on = || bare.then(|| crate::globe_jump::start_road(self, [s[0], s[1]], None)).flatten().map(|(q, yaw, ..)| (q, yaw));
        // (where a start was chosen for that place, exactly there)
        l.spawn = of.clone().find_map(|p| crate::scene::chosen_start(self, p)).or_else(on).unwrap_or(([s[0], s[1]], s[2]));
        l
    }

    /// Every frame: take what the loaders finished, ask for what came into reach, let go of
    /// what is far behind. Adds new tiles' obstacles to `layout`. Returns whether the tiles
    /// in memory changed.
    pub fn pump(&self, p: [f64; 2], layout: &mut Layout) -> bool {
        self.pump_round(&[p], layout)
    }

    /// `pump` with the ground kept round several places (a replayed car and the live one).
    pub fn pump_round(&self, ps: &[[f64; 2]], layout: &mut Layout) -> bool {
        let ahead = self.index.lock().unwrap().ahead;
        let ps: Vec<[f64; 2]> = ps.iter().copied().chain(ahead).collect();
        let ps = &ps[..];
        let mut new_obstacles = Vec::new();
        let mut new_placed = Vec::new();
        let mut changed = false;
        // (a mid object read lists tiles not known before: they are asked for at once, or a
        // car standing still where no mid was in memory would wait for them for ever)
        let mut mid_read = false;
        // (asked before its answers are taken: when it has ended, all of them are there)
        let at_work = self.at_work.load(Ordering::Acquire);
        let done: Vec<Done> = self.done.lock().unwrap().try_iter().collect();
        let now = self.now();
        let retry_due;
        {
            let mut idx = self.index.lock().unwrap();
            for d in done {
                match d {
                    Done::Mid(c, r) => {
                        self.dropped.lock().unwrap().remove(&(c.level, c.i, c.j));
                        idx.mid_pending.remove(&(c.i, c.j));
                        match r {
                            Ok(o) => {
                                self.keep_distant(c, o);
                                idx.failed.remove(&(c.level, c.i, c.j));
                                mid_read = true;
                            }
                            Err(e) => self.failed(&mut idx, c, e, now),
                        }
                    }
                    Done::Renewed(c, Ok(Found::Another(o))) => self.put_again(c, |d| {
                        if d.of <= o.of {
                            *d = o;
                        }
                    }),
                    Done::Renewed(c, Ok(Found::Same(look, carries, of))) => self.put_again(c, |d| {
                        if (d.look, d.carries.unwrap_or(0)) == (look, carries) {
                            (d.carries, d.of) = (Some(carries), of);
                        }
                    }),
                    Done::Renewed(c, Err(e)) => {
                        bevy::log::warn!("world: {e}: the ground from far of cell {} stays as it is for now", c.token());
                        idx.renew_from = now + RETRY_EVERY;
                    }
                    Done::Tile(c, r) => {
                        self.dropped.lock().unwrap().remove(&(c.level, c.i, c.j));
                        idx.tile_pending.remove(&(c.i, c.j));
                        match r {
                            Ok((t, o, b, l)) => {
                                self.keep_landmarks(c, l);
                                self.terrain.insert(t);
                                idx.failed.remove(&(c.level, c.i, c.j));
                                new_obstacles.extend(o);
                                new_placed.extend(b);
                                changed = true;
                            }
                            Err(e) => self.failed(&mut idx, c, e, now),
                        }
                    }
                }
            }
            // (an object that could not be read, due to be asked for again: the car may be
            // standing still, held by it)
            retry_due = idx.failed.values().any(|f| f.next <= now);
        }
        if !at_work {
            self.renew(ps, now);
        }
        if changed {
            let t0 = std::time::Instant::now();
            for b in new_placed {
                self.keep_placed(b);
            }
            let n = self.add_obstacles(layout, new_obstacles) + self.add_placed(layout) + self.add_landmarks(layout);
            bevy::log::info!("world: {} tiles in memory; {n} obstacles added ({} in all) in {:.1} ms", self.terrain.loaded().len(), layout.obstacles.len(), t0.elapsed().as_secs_f64() * 1e3);
        }
        // A look round every 25 m.
        let moved = {
            let idx = self.index.lock().unwrap();
            idx.last.len() != ps.len() || idx.last.iter().zip(ps).any(|(q, p)| (q[0] - p[0]).hypot(q[1] - p[1]) > 25.0)
        };
        if moved || changed || mid_read || retry_due {
            self.look_round(ps);
        }
        changed
    }

    /// Keeps a mid or far object. One that was begun under overrides older than those of the one there is dropped; where
    /// none is there it is kept all the same, since its tiles must be known, and is renewed after (`renew`).
    fn keep_distant(&self, c: Cell, o: Distant) {
        let mut mids = self.mids.write().unwrap();
        match mids.get_mut(&(c.i, c.j)) {
            Some(d) if d.of > o.of => {}
            Some(d) => *d = o,
            None => _ = mids.insert((c.i, c.j), o),
        }
    }

    /// Changes the mid or far object of cell `c` in its place, if it still is in memory.
    fn put_again(&self, c: Cell, change: impl FnOnce(&mut Distant)) {
        if c.level == crate::world_bake::MID_LEVEL {
            self.mids.write().unwrap().get_mut(&(c.i, c.j)).map(change);
        } else {
            self.fars.write().unwrap().iter_mut().find(|d| d.object.cell == c).map(change);
        }
    }

    /// Whether some of the distant ground in memory may be of overrides that are no longer the set's, or lack what is seen
    /// from far in it.
    pub fn renewing(&self) -> bool {
        let now = crate::overrides::generation();
        let old = |d: &Distant| d.of != now || d.carries.is_none();
        self.mids.read().unwrap().values().any(old) || self.fars.read().unwrap().iter().any(old)
    }

    /// A new mid object that may have something in it to be seen from far, and after the overrides changed every mid and far
    /// object in memory, is looked at again, the nearest
    /// first, by a thread of their own, so that no tile waits for them; those that have another look by now, or something in
    /// them that is seen from far, are built anew, and each takes
    /// the place of the one there when it comes (`pump_round`). Here nothing is asked but whether the overrides moved: to
    /// ask them can take as long as an address takes to answer. (Not reached in the browser, where no thread can be started:
    /// no world opens there; `browser_tests` lists it.)
    fn renew(&self, ps: &[[f64; 2]], now: f64) {
        let moved = crate::overrides::generation();
        let old = |d: &Distant| (d.of != moved || d.carries.is_none()).then_some((d.object.cell, (d.look, d.carries)));
        let mut all: Vec<(Cell, (u64, Option<u64>))> = self.mids.read().unwrap().values().filter_map(old).collect();
        all.extend(self.fars.read().unwrap().iter().filter_map(old));
        if all.is_empty() || now < self.index.lock().unwrap().renew_from {
            return;
        }
        let dist = |c: Cell| ps.iter().map(|&p| dist_to(&self.frame, c, p)).fold(f64::INFINITY, f64::min);
        all.sort_by(|a, b| b.0.level.cmp(&a.0.level).then(dist(a.0).total_cmp(&dist(b.0))));
        self.at_work.store(true, Ordering::Release);
        let (tx, b, at_work) = (self.answers.lock().unwrap().clone(), self.region.clone(), self.at_work.clone());
        std::thread::spawn(move || {
            // (however it ends)
            struct Ends(Arc<AtomicBool>);
            impl Drop for Ends {
                fn drop(&mut self) {
                    self.0.store(false, Ordering::Release);
                }
            }
            let _ends = Ends(at_work);
            for (c, had) in all {
                let found = look_at_again(&b, c, had);
                let failed = found.is_err();
                // (the world was left, or its address does not answer: the others would not come either)
                if tx.send(Done::Renewed(c, found)).is_err() || failed {
                    return;
                }
            }
        });
    }

    /// The ground round `p` too is read and kept from now on, wherever the car is; None: the
    /// car's alone again.
    pub fn keep_round(&self, p: Option<[f64; 2]>) {
        self.index.lock().unwrap().ahead = p;
    }

    /// Whether every mid object the view reaches from `p` is in memory, or could not be read.
    pub fn mids_near(&self, p: [f64; 2]) -> bool {
        let wanted = self.wanted_mids(p);
        let (idx, have) = (self.index.lock().unwrap(), self.mids.read().unwrap());
        wanted.iter().all(|c| have.contains_key(&(c.i, c.j)) || idx.failed.contains_key(&(c.level, c.i, c.j)))
    }

    /// Why the ground within `reach` of `p` cannot be had: an object there that could not be
    /// read `tries` times.
    pub fn lost(&self, p: [f64; 2], reach: f64, tries: u32) -> Option<String> {
        let idx = self.index.lock().unwrap();
        let there = |&(level, i, j): &(u8, u32, u32)| dist_to(&self.frame, Cell { face: self.face, level, i, j }, p) <= reach;
        idx.failed.iter().find(|(c, f)| f.tries >= tries && there(c)).map(|(_, f)| f.why.clone())
    }

    /// What could not be read is asked for again at once, its tries counted anew.
    pub fn try_again(&self) {
        let mut idx = self.index.lock().unwrap();
        idx.failed.clear();
        idx.last.clear();
    }

    /// Why no car can be put on the ground at `p` (its bricks read): there is none, or it is
    /// under the sea.
    pub fn no_ground(&self, p: [f64; 2]) -> Option<String> {
        if self.terrain.tile_at(p[0], p[1]).is_none() {
            return Some("there is none in the world's bricks (out at sea or beyond the area)".into());
        }
        // (the seabed: a brick, under the sea's surface)
        let h = m7_physics::Terrain::height(&*self.terrain, p[0], p[1]);
        let sea = self.sea_within(p, 0.0).filter(|&sea| h < sea)?;
        Some(format!("it is out at sea, {:.0} m down", sea - h))
    }

    /// Seconds since the world was opened.
    fn now(&self) -> f64 {
        self.opened.elapsed().as_secs_f64()
    }

    /// Object `c` could not be read: asked for again after a pause that grows.
    fn failed(&self, idx: &mut Index, c: Cell, why: String, now: f64) {
        let tries = idx.failed.get(&(c.level, c.i, c.j)).map_or(0, |f| f.tries) + 1;
        let wait = (self.retry)(tries);
        bevy::log::warn!("world: {why} (try {tries}; asked for again in {wait:.0} s)");
        idx.failed.insert((c.level, c.i, c.j), Failed { why, tries, next: now + wait });
    }

    /// While the ground within `reach` of `p` is not there because an object in that reach
    /// could not be read: what, and when it is asked for again (for the screen).
    pub fn hold_note(&self, p: [f64; 2], reach: f64) -> Option<String> {
        let now = self.now();
        let idx = self.index.lock().unwrap();
        let near = idx.failed.iter().filter(|((level, i, j), _)| dist_to(&self.frame, Cell { face: self.face, level: *level, i: *i, j: *j }, p) <= reach);
        let f = near.min_by(|a, b| a.1.next.total_cmp(&b.1.next))?.1;
        let left = f.next - now;
        Some(match left.is_finite() && left > 0.5 {
            true => format!("the ground could not all be read ({}): trying again in {left:.0} s", f.why),
            false => format!("the ground could not all be read ({}): trying again", f.why),
        })
    }

    fn look_round(&self, ps: &[[f64; 2]]) {
        let jobs = self.jobs.lock().unwrap();
        // (each place's own, an object two of them want once)
        let all = |of: &dyn Fn([f64; 2]) -> Vec<Cell>| {
            let mut seen = HashSet::new();
            ps.iter().flat_map(|&p| of(p)).filter(|c| seen.insert((c.i, c.j))).collect::<Vec<_>>()
        };
        let mids = all(&|p| self.wanted_mids(p));
        let tiles = all(&|p| self.wanted_tiles(p));
        let dist = |c: Cell| ps.iter().map(|&p| dist_to(&self.frame, c, p)).fold(f64::INFINITY, f64::min);
        let now = self.now();
        let mut idx = self.index.lock().unwrap();
        idx.last = ps.to_vec();
        // (what was asked for and lies far from every place kept now is dropped before a
        // loader comes to it; wanted again in time, it is still asked for)
        let mut dropped = self.dropped.lock().unwrap();
        let idx = &mut *idx;
        let mut still = |level: u8, far: f64, &(i, j): &(u32, u32)| {
            let near = dist(Cell { face: self.face, level, i, j }) <= far;
            if !near {
                dropped.insert((level, i, j));
                // (one that had failed before: no longer in flight, due at once)
                if let Some(f) = idx.failed.get_mut(&(level, i, j)) {
                    f.next = now;
                }
            }
            near
        };
        idx.mid_pending.retain(|k| still(crate::world_bake::MID_LEVEL, MID_DROP, k));
        idx.tile_pending.retain(|k| still(TILE_LEVEL, TILE_DROP, k));
        // (an object due again and no longer wanted: forgotten, asked for anew when it is)
        idx.failed.retain(|&(level, i, j), f| f.next > now || mids.iter().chain(&tiles).any(|c| (c.level, c.i, c.j) == (level, i, j)));
        {
            let have = self.mids.read().unwrap();
            let mut near: Vec<&Cell> = mids.iter().filter(|c| !have.contains_key(&(c.i, c.j))).collect();
            near.sort_by(|a, b| dist(**a).total_cmp(&dist(**b)));
            for &&c in &near {
                if !idx.mid_pending.contains(&(c.i, c.j)) && idx.failed.get(&(c.level, c.i, c.j)).is_none_or(|f| f.next <= now) {
                    idx.mid_pending.insert((c.i, c.j));
                    // (in flight: not due again until it has failed again)
                    if let Some(f) = idx.failed.get_mut(&(c.level, c.i, c.j)) {
                        f.next = f64::INFINITY;
                    }
                    if !dropped.remove(&(c.level, c.i, c.j)) {
                        let _ = jobs.send(Job::Mid(c));
                    }
                }
            }
        }
        let mut near: Vec<&Cell> = tiles.iter().filter(|c| !self.terrain.has(**c)).collect();
        near.sort_by(|a, b| dist(**a).total_cmp(&dist(**b)));
        for &&c in &near {
            if !idx.tile_pending.contains(&(c.i, c.j)) && idx.failed.get(&(c.level, c.i, c.j)).is_none_or(|f| f.next <= now) {
                idx.tile_pending.insert((c.i, c.j));
                // (in flight: not due again until it has failed again)
                if let Some(f) = idx.failed.get_mut(&(c.level, c.i, c.j)) {
                    f.next = f64::INFINITY;
                }
                if !dropped.remove(&(c.level, c.i, c.j)) {
                    let _ = jobs.send(Job::Tile(c));
                }
            }
        }
        // Let go of what is far behind.
        for c in self.terrain.loaded() {
            if dist(c) > TILE_DROP {
                self.terrain.remove(c);
            }
        }
        self.mids.write().unwrap().retain(|&(i, j), _| dist(Cell { face: self.face, level: crate::world_bake::MID_LEVEL, i, j }) <= MID_DROP);
        // (once all of it is asked for and dropped, so that a loader sees the new place with its ground; the loaders take the
        // two locks in the other order)
        drop(dropped);
        self.work.0.lock().unwrap().round = ps.to_vec();
        self.work.1.notify_all();
    }

    /// Whether the ground round `p` is there: every tile within `HOLD_REACH` is in memory,
    /// or known not to exist (its mid object is in memory and lists none).
    pub fn ready_near(&self, p: [f64; 2]) -> bool {
        self.ready_within(p, HOLD_REACH)
    }

    /// Whether every tile within `reach` of `p` is in memory or known not to exist (as
    /// `ready_near`; the store asks for the tiles within `TILE_WANT`). And the tile under the foot of each landmark that
    /// may reach in from further off: a wall comes with the brick that seats it.
    pub fn ready_within(&self, p: [f64; 2], reach: f64) -> bool {
        let mids = self.mids.read().unwrap();
        let feet = self.region.two.known().into_iter().flat_map(|r| &r.told).map(|t| t.foot());
        let feet = feet.filter(|f| (f[0] - p[0]).hypot(f[1] - p[1]) <= reach + crate::landmark_models::REACH);
        let under = feet.map(|f| self.frame.cell(f[0], f[1], TILE_LEVEL));
        self.terrain.cells_near(p[0], p[1], reach).into_iter().chain(under).all(|c| {
            if self.terrain.has(c) {
                return true;
            }
            let m = c.parent(crate::world_bake::MID_LEVEL);
            match mids.get(&(m.i, m.j)) {
                Some(mid) => mid.object.kids.get(child_index(m, c)).is_none_or(|&s| s == 0),
                // (no mid there: either beyond the world, or not read yet; a far object
                // lists the mids that exist)
                None => !self.fars.read().unwrap().iter().map(|d| &d.object).any(|f| f.cell.contains(m) && f.kids.get(child_index(f.cell, m)).is_some_and(|&s| s != 0)),
            }
        })
    }

    /// Reads the ground within a road's reach of `p` and waits for it (a tool's or a test's:
    /// the game goes on meanwhile). Whether it could be had.
    pub fn read_round(&self, p: [f64; 2], layout: &mut Layout) -> bool {
        let t0 = std::time::Instant::now();
        while !self.ready_within(p, crate::globe_jump::ROAD_REACH) {
            self.pump(p, layout);
            if t0.elapsed().as_secs_f64() > crate::globe_jump::GIVE_UP {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        true
    }

    /// Tile `t`'s chunks with a picture at `kind`.
    pub fn chunks_of(&self, t: &Tile, kind: Kind) -> Vec<Cell> {
        let lvl = crate::world_bake::CHUNK_LEVEL;
        let j = if kind == Kind::ChunkFull { 1 } else { 0 };
        t.cell.children(lvl - t.cell.level).enumerate().filter(|(k, _)| t.scene.world.kids.get(2 * k + j).is_some_and(|&s| s != 0)).map(|(_, c)| c).collect()
    }

    /// The tile of cell `c` (level `TILE_LEVEL`), if in memory.
    pub fn tile(&self, c: Cell) -> Option<Arc<Tile>> {
        // (the mean of its corners is inside it: a cell is convex)
        let k = self.frame.corners(c);
        let m = [0.25 * (k[0][0] + k[1][0] + k[2][0] + k[3][0]), 0.25 * (k[0][1] + k[1][1] + k[2][1] + k[3][1])];
        self.terrain.tile_at(m[0], m[1]).filter(|t| t.cell == c)
    }

    /// The tile holding chunk cell `c`, if in memory.
    pub fn tile_of(&self, c: Cell) -> Option<Arc<Tile>> {
        self.tile(c.parent(TILE_LEVEL))
    }
}

/// Index of `c` among `parent`'s descendants of its level, row by row.
fn child_index(parent: Cell, c: Cell) -> usize {
    let d = c.level - parent.level;
    let (di, dj) = (c.i - (parent.i << d), c.j - (parent.j << d));
    (dj as usize) << d | di as usize
}

/// Distance from `p` to cell `c`'s bounding box in the frame [m].
pub fn dist_to(f: &S2Frame, c: Cell, p: [f64; 2]) -> f64 {
    let b = f.bbox(c);
    let dx = (b[0] - p[0]).max(p[0] - b[1]).max(0.0);
    let dz = (b[2] - p[1]).max(p[1] - b[3]).max(0.0);
    dx.hypot(dz)
}

/// The area of `areas` whose bricks hold cell `brick` (level 11).
pub fn area_of(areas: &[AreaFrame], brick: Cell) -> Option<&AreaFrame> {
    areas.iter().find(|a| a.bricks.contains(&brick.id()))
}

/// The area a world opens in when none is asked for: the folder's own ([`crate::world_bricks::AREA`]),
/// else its first. (The lot's platform is a place G goes to, not a folder's start: it is the
/// default only alone.)
pub fn default_area(areas: &[AreaFrame]) -> Option<String> {
    let first = areas.iter().find(|a| a.name == crate::world_bricks::AREA).or(areas.iter().find(|a| a.name != crate::lot_brick::LOT)).or(areas.first());
    first.map(|a| a.name.clone())
}

/// A folder's directories (area, scene) and its areas with their frames: a region of its
/// bricks each (`world_bricks::regions`), in the order of their cells.
fn directories_of(folder: &Path) -> Result<(Vec<(String, Scene)>, Vec<AreaFrame>), String> {
    let r = crate::world_bricks::regions(folder)?;
    let areas = r.iter().map(|b| AreaFrame { name: b.area.clone(), frame: b.frame, bricks: Arc::new(b.brick_cells()) }).collect();
    Ok((r.iter().flat_map(|b| b.directories().into_iter().map(|d| (b.area.clone(), d))).collect(), areas))
}

/// Every area of the world folder `root`, with its frame, without opening one (the open
/// world's list, when that is of the same folder).
pub fn areas_of(root: &Path) -> Result<Vec<AreaFrame>, String> {
    if let Some(open) = opened(root) {
        return Ok(open.areas.clone());
    }
    Ok(directories_of(root)?.1)
}

/// `--road-roughness`: the scale of the roads' roughness, given to every tile as it is read.
pub static ROUGHNESS: std::sync::OnceLock<f64> = std::sync::OnceLock::new();

/// The world opened last.
#[cfg(not(test))]
static OPEN: Mutex<Option<Arc<World>>> = Mutex::new(None);

// (In the tests, the one the test's own thread opened: a world reads round one car and gives a brick's obstacles and the
// lot's props to one layout, so tests side by side do not share one.)
#[cfg(test)]
thread_local! {
    static OPEN: Mutex<Option<Arc<World>>> = const { Mutex::new(None) };
}

/// `f` with the world opened last.
fn with_open<T>(f: impl FnOnce(&mut Option<Arc<World>>) -> T) -> T {
    let f = |open: &Mutex<Option<Arc<World>>>| f(&mut open.lock().unwrap_or_else(|e| e.into_inner()));
    #[cfg(test)]
    return OPEN.with(f);
    #[cfg(not(test))]
    f(&OPEN)
}

/// Whether a world has been opened this run.
pub fn is_open() -> bool {
    with_open(|w| w.is_some())
}

/// The world open last, whatever folder it is of; before any, the default area of this
/// run's own.
pub fn world() -> Result<Arc<World>, String> {
    if let Some(open) = with_open(|w| w.clone()) {
        return Ok(open);
    }
    let f = folder().ok_or_else(crate::world_fetch::no_world)?;
    open_at(&f, None)
}

/// The world open last, if it is of the folder `root`.
pub fn opened(root: &Path) -> Option<Arc<World>> {
    with_open(|w| w.clone()).filter(|w| w.root == root)
}

/// `w`, opened beside the open world, is the one open from now on (`open_at` finds it).
pub fn take_in(w: Arc<World>) {
    with_open(|open| *open = Some(w));
}

/// Area `area` (None: the default one) of the world folder `root`. The last opened is kept:
/// asked again for the same folder and area, the same; else opened anew, and the one before
/// let go once nothing holds it. An open world reads from its own `root` for as long as it
/// is held, whatever is opened after it.
pub fn open_at(root: &Path, area: Option<&str>) -> Result<Arc<World>, String> {
    with_open(|w| {
        if let Some(open) = w.as_ref().filter(|o| o.root == root && area.is_some_and(|a| a == o.area)) {
            return Ok(open.clone());
        }
        let opened = Arc::new(World::open(root, area)?);
        *w = Some(opened.clone());
        Ok(opened)
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// How long a test waits for ground on a busy machine before it fails [s].
    const WAIT_S: u64 = 60;

    #[test]
    fn child_indexes_are_row_by_row() {
        let p = Cell { face: 2, level: 11, i: 36, j: 774 };
        assert_eq!(child_index(p, p.child(1, 0, 2)), 1);
        assert_eq!(child_index(p, p.child(0, 1, 2)), 4);
        assert_eq!(child_index(p, p.child(3, 3, 2)), 15);
        for (k, c) in p.children(2).enumerate() {
            assert_eq!(child_index(p, c), k);
        }
    }

    /// A landmark's obstacles come with the first tile of its brick, once, however many of its tiles are read; and they
    /// are at the landmark.
    #[test]
    fn a_landmarks_obstacles_are_added_once() {
        let root = crate::landmarks::tests::country_with_mill("mill-felt", [150.0, 90.0], "Ground", &[]);
        let w = World::open(&root, None).unwrap();
        let m = crate::made::middle(crate::made::cell());
        let foot = [m[0] + 150.0, m[1] + 90.0];
        let mut l = w.layout();
        assert!(w.read_round(foot, &mut l));
        let round = |l: &Layout| l.obstacles.iter().filter(|o| matches!(o.shape, Shape::Segment { a, .. } if (a[0] - foot[0]).hypot(a[1] - foot[1]) < 4.0)).count();
        assert_eq!((w.landmarks().len(), round(&l)), (1, 4));
        assert!(w.terrain.loaded().len() > 1);
        // (every tile there is let go and read again)
        for c in w.terrain.loaded() {
            w.terrain.remove(c);
        }
        w.index.lock().unwrap().last.clear();
        assert!(w.read_round(foot, &mut l));
        assert_eq!((w.landmarks().len(), round(&l)), (1, 4));
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The ground near a landmark that may reach in is not there before the tile under its foot is: a car would drive
    /// through the wall's far end.
    #[test]
    fn the_world_waits_for_a_wall_that_may_reach_in() {
        let root = crate::landmarks::tests::country_with_mill("mill-far", [150.0, 90.0], "Ground", &[]);
        let w = World::open(&root, None).unwrap();
        let m = crate::made::middle(crate::made::cell());
        let foot = [m[0] + 150.0, m[1] + 90.0];
        assert!(w.read_round(foot, &mut w.layout()));
        let under = w.frame.cell(foot[0], foot[1], TILE_LEVEL);
        w.terrain.remove(under);
        // Places whose own tiles are all there, by how far they are from the foot.
        let ready = |far: f64| {
            let p = |k: i32| (k as f64 * 0.1).sin_cos();
            let p = (0..63).map(|k| [foot[0] + far * p(k).1, foot[1] + far * p(k).0]);
            let p = p.filter(|p| w.terrain.cells_near(p[0], p[1], HOLD_REACH).iter().all(|c| w.terrain.has(*c)));
            p.map(|p| w.ready_near(p)).collect::<Vec<_>>()
        };
        // (as far as the tile's edge is off, else none has its own tiles)
        let b = w.frame.bbox(under);
        let edge = [foot[0] - b[0], b[1] - foot[0], foot[1] - b[2], b[3] - foot[1]].into_iter().fold(f64::INFINITY, f64::min);
        println!("the tile's edge is {edge:.0} m from the foot");
        let (near, far) = (ready(150.0), ready(170.0));
        assert!(!near.is_empty() && !far.is_empty(), "{} and {} places, the edge {edge:.0} m off", near.len(), far.len());
        assert!(near.iter().all(|r| !r) && far.iter().all(|r| *r), "{near:?} {far:?}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The overrides of a set on this disk: the files that lie in a folder, whatever its lists say, and
    /// those of a zip of it, the same.
    #[test]
    fn the_overrides_of_a_folder_and_of_a_zip_are_its_files() {
        use m7_scene::overrides::{Listed, Part};
        let dir = crate::world_bricks::tests::scratch("overrides-of");
        let root = dir.join("v12");
        crate::world_folders::made_up(&root);
        let packed = |name: &str| {
            m7_scene::brick_zip::pack(&root, &dir.join(name)).unwrap();
            dir.join(name)
        };
        for set in [root.clone(), packed("bare.zip")] {
            assert_eq!(overrides_files(&set).unwrap(), []);
        }
        for (rel, text) in [("ours/models/tree.glb", "a tree"), ("ours/files.txt", "a list of another day"), ("open/tower.ron", "()"), ("open/tower.ron~", "an editor's"), ("open/.tower.ron.swp", "an editor's"), ("notes.txt", "of no part"), ("LICENCE.txt", "a licence")] {
            let at = root.join("overrides").join(rel);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }
        for set in [root.clone(), packed("with.zip")] {
            let files = overrides_files(&set).unwrap();
            assert_eq!(files.iter().map(|(p, f)| (*p, f.path.as_str())).collect::<Vec<_>>(), [(Part::Open, "tower.ron"), (Part::Ours, "models/tree.glb")]);
            assert_eq!(read_override(&set, Part::Ours, &files[1].1).unwrap(), b"a tree");
            // (a name made by hand that climbs out of its part, to a file that is there)
            let out = Listed { path: "../open/tower.ron".into(), ..files[1].1.clone() };
            assert!(read_override(&set, Part::Ours, &out).is_err());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A made-up brick (`world_folders::country`) read from its folder and from a zip of it: every object the
    /// same bytes, and the same world opened, ground, obstacles and pictures.
    #[test]
    fn a_zip_of_bricks_opens_as_its_folder() {
        let dir = std::env::temp_dir().join(format!("m7-store-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (root, file) = (crate::world_folders::country(), dir.join("pack.zip"));
        let home = crate::made::cell();
        m7_scene::brick_zip::pack(root, &file).unwrap();

        let mut folders = vec![root.to_path_buf()];
        let mut n = 0;
        while let Some(d) = folders.pop() {
            for e in std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()) {
                if e.is_dir() {
                    folders.push(e);
                } else {
                    let rel = e.strip_prefix(root).unwrap().to_str().unwrap();
                    assert!(read_object(&file, rel).unwrap() == std::fs::read(&e).unwrap(), "{rel}");
                    n += 1;
                }
            }
        }
        assert!(n >= 7, "{n} files");
        let (a, b) = (World::open(root, None).unwrap(), World::open(&file, None).unwrap());
        assert!(!a.areas[0].bricks.is_empty() && a.areas[0].bricks == b.areas[0].bricks);
        let tiles = |w: &World| w.terrain.loaded().into_iter().map(|c| (c.i, c.j)).collect::<std::collections::BTreeSet<_>>();
        assert!(!tiles(&a).is_empty());
        assert_eq!(tiles(&a), tiles(&b));
        let obstacles = |w: &World| w.layout().obstacles.iter().map(bits).collect::<HashSet<_>>();
        assert!(obstacles(&a) == obstacles(&b));
        let height = |w: &World| m7_physics::Terrain::height(&*w.terrain, crate::made::middle(home)[0], crate::made::middle(home)[1]).to_bits();
        assert_eq!(height(&a), height(&b));
        let scene = |root: &Path| crate::world_bricks::of(root, home).unwrap().full(home).unwrap().scene.clone();
        assert!(format!("{:?}", scene(root)) == format!("{:?}", scene(&file)));
        // (cut short: refused in words, not taken for a folder)
        let short = dir.join("short.zip");
        std::fs::write(&short, &std::fs::read(&file).unwrap()[..1000]).unwrap();
        let e = World::open(&short, None).err().unwrap();
        assert!(e.matches("short.zip").count() == 1 && e.contains("cut short"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An area whose bricks are those within 16 km of its frame's point `at` (latitude,
    /// longitude [deg]).
    pub(crate) fn area_round(name: &str, at: [f64; 2]) -> AreaFrame {
        let frame = S2Frame::of(&m7_scene::geo::Tangent::new(at[0], at[1]));
        let steps = || (-16..=16).map(|k| 1000.0 * k as f64);
        let within = steps().flat_map(|x| steps().map(move |z| [x, z])).filter(|p| p[0].hypot(p[1]) <= 16_000.0);
        let bricks = within.map(|p| frame.cell(p[0], p[1], crate::world_bricks::BRICK_LEVEL).id()).collect();
        AreaFrame { name: name.into(), frame, bricks: Arc::new(bricks) }
    }

    /// Two made-up towns 19 km apart in one frame, a road through each, in one folder of bricks
    /// (once a run; the tests only read it).
    struct Far {
        root: PathBuf,
        /// The start, the first town.
        home: [f64; 2],
        /// The second town, 300 m inside its brick, beside the edge to `beside`.
        there: [f64; 2],
        /// The felt tiles at `home` and `there`.
        tiles: [Cell; 2],
        /// The brick over that edge.
        beside: Cell,
    }

    fn far_world() -> &'static Far {
        static FAR: std::sync::OnceLock<Far> = std::sync::OnceLock::new();
        FAR.get_or_init(|| {
            use crate::world_bake::FAR_LEVEL;
            use crate::world_bricks::BRICK_LEVEL;
            use crate::world_folders::{bare, town_at, write_areas};
            let root = crate::world_bricks::tests::scratch("far-world");
            let start = [37.98, 14.23];
            let f = m7_open_format::frame_of(Cell::of_latlon(start[0], start[1], BRICK_LEVEL));
            let home = f.local_of(m7_scene::s2cell::xyz_of_latlon(start[0], start[1]));
            // (the middle of an edge of the brick there, then 300 m towards its middle)
            let brick = f.cell(home[0] - 19_000.0, home[1] - 2_000.0, BRICK_LEVEL);
            let k = f.corners(brick);
            let mid = |a: [f64; 2], b: [f64; 2]| [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
            let (edge, middle) = (mid(k[0], k[1]), mid(mid(k[0], k[1]), mid(k[2], k[3])));
            let l = (middle[0] - edge[0]).hypot(middle[1] - edge[1]);
            let along = |d: f64| [edge[0] + (middle[0] - edge[0]) * d / l, edge[1] + (middle[1] - edge[1]) * d / l];
            let (there, over) = (along(300.0), along(-50.0));
            let tiles = [home, there].map(|p| f.cell(p[0], p[1], TILE_LEVEL));
            assert_ne!(tiles[0].parent(FAR_LEVEL), tiles[1].parent(FAR_LEVEL));
            let beside = f.cell(over[0], over[1], BRICK_LEVEL);
            assert_ne!(beside, brick);
            let far = m7_scene::s2cell::latlon_of_xyz(f.xyz(there[0], there[1]));
            write_areas([town_at(start, "A home", 100), town_at(far, "B far end", 100), bare(beside, 100)], &root);
            Far { root, home, there, tiles, beside }
        })
    }

    /// What is asked of the loaders of `w` from now on passes `answer` first: an error it
    /// gives is the object's answer, else the loaders read it. (It may also keep it waiting.)
    fn scripted(w: &World, answer: impl Fn(&Job) -> Option<String> + Send + 'static) {
        let ((jtx, jrx), (dtx, drx)) = (channel::<Job>(), channel::<Done>());
        let loaders = std::mem::replace(&mut *w.jobs.lock().unwrap(), jtx);
        let read = std::mem::replace(&mut *w.done.lock().unwrap(), drx);
        let (tx, work) = (dtx.clone(), w.work.clone());
        std::thread::spawn(move || read.into_iter().all(|d| tx.send(d).is_ok()));
        std::thread::spawn(move || {
            for job in jrx {
                let _ = match (answer(&job), job) {
                    (None, job) => loaders.send(job).is_ok(),
                    (Some(why), Job::Mid(c)) => dtx.send(Done::Mid(c, Err(why))).is_ok(),
                    (Some(why), Job::Tile(c)) => dtx.send(Done::Tile(c, Err(why))).is_ok(),
                };
                drop(work.0.lock().unwrap());
                work.1.notify_all();
            }
        });
    }

    /// Whether the car's centre of mass at `y` is that of a car standing on `w`'s ground at `p`.
    fn stands(w: &World, p: [f64; 2], y: f64) -> bool {
        let h = m7_physics::Terrain::height(&*w.terrain, p[0], p[1]);
        // (the made-up ground is 100 m up: to 0.3 m, on and beside the roads)
        assert!((h - 100.0).abs() < 0.3, "ground at {h} m");
        y > h && y < h + 2.0
    }

    /// How many corners of the distant ground of `o` are in a shade of the channel `k` alone, and how many of the rest are no
    /// skirt's.
    fn shades(o: &MeshObject, k: usize) -> [usize; 2] {
        let skirt = m7_scene::picture::quantise_colour(crate::road_view::SKIRT);
        o.parts.iter().filter(|p| p.group == 0).flat_map(|p| &p.col).filter(|c| **c != skirt).fold([0; 2], |[n, m], c| {
            let is = (0..3).all(|j| if j == k { c[j] >= 236 } else { c[j] == 0 });
            [n + is as usize, m + !is as usize]
        })
    }

    /// The made-up country with an area over all of it, in this colour, driven at its first village.
    fn coloured(name: &str, rgb: &str) -> (std::path::PathBuf, World, [f64; 2]) {
        use crate::world_bricks::area_look_tests::{all_of, put};
        let root = crate::landmarks::tests::country_with_mill(name, [-760.0, 90.0], "Ground", &[]);
        put(&root, "all.ron", &all_of(rgb));
        let w = World::open(&root, None).unwrap();
        let p = [w.directory.start[0], w.directory.start[1]];
        (root, w, p)
    }

    /// The middle and the far ground have an area's colour as the near ground has. (The area ends inside the far cells.)
    #[test]
    fn the_distant_ground_has_the_areas_colour() {
        let (root, w, _) = coloured("look-far", "FF0000");
        let mids: Vec<_> = w.mids.read().unwrap().values().map(|d| d.object.clone()).collect();
        assert!(!mids.is_empty() && !w.fars.read().unwrap().is_empty());
        for o in &mids {
            let [red, other] = shades(o, 0);
            assert!(red > 1000 && other == 0, "{}: {red} and {other}", o.cell.token());
        }
        let fars: Vec<_> = w.far_objects().iter().map(|o| shades(o, 0)).collect();
        assert!(fars.iter().any(|n| n[0] > 100 && n[1] > 100), "{fars:?}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A changed colour renews the distant ground in its place: no middle or far view goes before the new one is there, the
    /// ground round the car is ready all the while, and the tiles stay.
    #[test]
    fn a_changed_colour_renews_the_distant_ground_in_place() {
        use crate::world_bricks::area_look_tests::{all_of, put};
        let (root, w, p) = coloured("look-far-changed", "FF0000");
        let mut layout = w.layout();
        let now = |w: &World| -> Vec<(Cell, Arc<MeshObject>)> {
            let mut all: Vec<_> = w.mids.read().unwrap().values().map(|d| d.object.clone()).chain(w.far_objects()).map(|o| (o.cell, o)).collect();
            all.sort_by_key(|o| o.0);
            all
        };
        let settle = |w: &World, layout: &mut Layout, done: &dyn Fn(&World) -> bool| {
            let t0 = std::time::Instant::now();
            loop {
                w.pump(p, layout);
                if done(w) {
                    return;
                }
                assert!(t0.elapsed().as_secs() < WAIT_S, "not done");
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        };
        settle(&w, &mut layout, &|w| w.mids_near(p) && w.wanted_tiles(p).iter().all(|c| w.terrain.has(*c)) && !w.renewing());
        let (before, tiles) = (now(&w), w.wanted_tiles(p));
        let held: Vec<_> = tiles.iter().map(|c| w.tile(*c).unwrap()).collect();
        // (what changes nothing of the ground's colours builds nothing again)
        crate::overrides::tests::round_model(&root, [0.8, 0.0, 0.8, 1.0]);
        assert_eq!(crate::overrides::look_again(&root), Ok(true));
        settle(&w, &mut layout, &|w| !w.renewing());
        assert!(now(&w).iter().zip(&before).all(|(a, b)| Arc::ptr_eq(&a.1, &b.1)), "a tree's model alone changed");
        put(&root, "all.ron", &all_of("0000FF"));
        assert_eq!(crate::overrides::look_again(&root), Ok(true));
        settle(&w, &mut layout, &|w| {
            let all = now(w);
            assert!(w.ready_near(p) && w.wanted_tiles(p) == tiles && all.iter().map(|o| o.0).eq(before.iter().map(|o| o.0)));
            !w.renewing()
        });
        for (o, old) in now(&w).iter().zip(&before) {
            let ([blue, _], [red, _], [was, _]) = (shades(&o.1, 2), shades(&o.1, 0), shades(&old.1, 0));
            assert!(!Arc::ptr_eq(&o.1, &old.1) && red == 0 && blue == was, "{}", o.0.token());
        }
        assert!(tiles.iter().zip(&held).all(|(c, t)| Arc::ptr_eq(&w.tile(*c).unwrap(), t)), "a tile was read again");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A middle view begun under the look before, that arrives late: dropped where a newer one is, kept where none is
    /// (its tiles must be known) and renewed after.
    #[test]
    fn a_mid_begun_under_the_look_before_is_dropped() {
        use crate::world_bricks::area_look_tests::{all_of, put};
        let (root, w, p) = coloured("look-far-late", "FF0000");
        let cell = w.wanted_mids(p)[0];
        let key = (cell.i, cell.j);
        let late = read_distant(&w.region, cell).unwrap();
        put(&root, "all.ron", &all_of("0000FF"));
        assert_eq!(crate::overrides::look_again(&root), Ok(true));
        let new = read_distant(&w.region, cell).unwrap();
        w.keep_distant(cell, new.clone());
        w.keep_distant(cell, late.clone());
        let there = || w.mids.read().unwrap().get(&key).map(|d| d.object.clone());
        assert!(Arc::ptr_eq(&there().unwrap(), &new.object));
        w.mids.write().unwrap().remove(&key);
        w.keep_distant(cell, late.clone());
        assert!(Arc::ptr_eq(&there().unwrap(), &late.object));
        let (mut layout, t0) = (w.layout(), std::time::Instant::now());
        while shades(&there().unwrap(), 2)[0] == 0 {
            assert!(t0.elapsed().as_secs() < WAIT_S, "not renewed");
            w.pump(p, &mut layout);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    /// The far world opened at its start, then asked for the ground at the other end,
    /// beyond `MID_WANT` of the start (`--at` far from the start, or a jump): no mid there
    /// is in memory at the first look round, so the tiles must be asked for when the mid
    /// arrives, though the car stands still.
    #[test]
    fn a_far_jump_reads_the_ground_there() {
        let far = far_world();
        let w = World::open(&far.root, None).unwrap();
        assert!(w.far_objects().len() >= 2, "{}", w.far_objects().len());
        assert!(w.terrain.has(far.tiles[0]) && !w.terrain.has(far.tiles[1]));
        assert!(w.wanted_tiles(far.there).is_empty(), "a mid object there is in memory");
        let mut layout = w.layout();
        // (the car stands at the far end)
        let t0 = std::time::Instant::now();
        while !w.ready_near(far.there) && t0.elapsed().as_secs() < WAIT_S {
            w.pump(far.there, &mut layout);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let (ready, has) = (w.ready_near(far.there), w.terrain.has(far.tiles[1]));
        assert!(ready && has, "ground at the far end: ready {ready}, tile in memory {has}");
    }

    /// The ground asked for at a place left at once is dropped before a loader comes to it, and
    /// is had all the same when it is wanted again; a place kept beside the car's stays, the
    /// car's too.
    #[test]
    fn ground_wanted_no_more_is_dropped() {
        let &Far { ref root, home, there, tiles, .. } = far_world();
        let w = World::open(root, None).unwrap();
        // (what is asked for once the world is open waits at the gate)
        let gate = Arc::new(Mutex::new(()));
        let (held, g) = (gate.clone(), gate.lock().unwrap());
        scripted(&w, move |_| {
            drop(held.lock().unwrap());
            None
        });
        let mut layout = w.layout();
        let pending = |w: &World| {
            let idx = w.index.lock().unwrap();
            idx.mid_pending.len() + idx.tile_pending.len()
        };
        w.pump(there, &mut layout);
        assert!(pending(&w) > 0);
        w.pump(home, &mut layout);
        let far_mid = tiles[1].parent(crate::world_bake::MID_LEVEL);
        assert!(!w.index.lock().unwrap().mid_pending.contains(&(far_mid.i, far_mid.j)), "still asked for");
        // Wanted again, kept beside the car's.
        w.keep_round(Some(there));
        w.pump(home, &mut layout);
        drop(g);
        let t0 = std::time::Instant::now();
        while !(w.ready_near(home) && w.ready_near(there)) {
            assert!(t0.elapsed().as_secs() < WAIT_S, "never read");
            w.pump(home, &mut layout);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(w.terrain.has(tiles[0]) && w.terrain.has(tiles[1]));
        w.keep_round(None);
        w.pump(home, &mut layout);
        assert!(!w.terrain.has(tiles[1]), "let go of with the place");
    }

    /// The loaders take the nearest ground first, each a brick that no other is putting together, and the last free one only what
    /// is nearer than all that the others are at: with the car put back home, the ground there, while the far bricks are still
    /// put together.
    #[test]
    fn a_loader_is_kept_for_a_car_put_elsewhere() {
        let &Far { ref root, home, there, .. } = far_world();
        let f = World::open(root, None).unwrap().frame;
        let brick = |c: Cell| c.parent(crate::world_bricks::BRICK_LEVEL);
        // (the tiles round each, the furthest first, as jobs and by how far they are)
        let round = |p: [f64; 2]| {
            let mut all = f.cells_in([p[0] - TILE_DROP, p[0] + TILE_DROP, p[1] - TILE_DROP, p[1] + TILE_DROP], TILE_LEVEL, 100.0);
            all.sort_by(|a, b| dist_to(&f, *b, p).total_cmp(&dist_to(&f, *a, p)));
            let far: Vec<f64> = all.iter().rev().map(|c| dist_to(&f, *c, p)).collect();
            (all.into_iter().map(Job::Tile).collect::<Vec<_>>(), far)
        };
        let ((waiting, away), (back, near)) = (round(there), round(home));
        let mut w = Work { waiting, round: vec![there], ..Default::default() };
        let pick = |w: &mut Work, joined: &dyn Fn(Cell) -> bool| w.pick(&f, joined).map(|j| j.cell());
        let first = pick(&mut w, &|_| false).unwrap();
        assert_eq!(dist_to(&f, first, there), away[0]);
        let second = pick(&mut w, &|_| false).expect("one brick at a time");
        assert_ne!(brick(first), brick(second), "a loader waits for another's brick");
        assert!(pick(&mut w, &|_| false).is_none(), "the last free loader begins ground further off");
        // (put back home, while the two are being read)
        (w.round, w.waiting) = (vec![home], back);
        for d in &near[..4] {
            let c = pick(&mut w, &|b| b != brick(first) && b != brick(second)).expect("the ground at home waits for the far ground");
            assert_eq!(dist_to(&f, c, home), *d);
            w.begun.retain(|b| *b != c);
        }
        // (two tiles of one brick, once it is put together, are read side by side)
        let mut w = Work { waiting: round(home).0, round: vec![home], ..Default::default() };
        let two = [0, 1].map(|_| pick(&mut w, &|_| true).unwrap());
        assert_eq!((brick(two[0]), dist_to(&f, two[1], home)), (brick(two[1]), near[1]));
    }

    /// With two loaders held for good, the last one reads the ground of the place the car is put at; and the world gone, the
    /// loaders end.
    #[test]
    fn the_kept_loader_reads_where_the_car_is_put() {
        let &Far { ref root, home, there, .. } = far_world();
        let w = World::open(root, None).unwrap();
        let mut layout = w.layout();
        w.pump(home, &mut layout);
        let far = w.frame.cells_in([there[0] - 1500.0, there[0] + 1500.0, there[1] - 1500.0, there[1] + 1500.0], TILE_LEVEL, 100.0);
        w.work.0.lock().unwrap().begun.extend(&far[..2]);
        let until = |done: &dyn Fn() -> bool, what: &str| {
            let t0 = std::time::Instant::now();
            while !done() {
                assert!(t0.elapsed().as_secs() < WAIT_S, "{what}");
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        let layout = std::cell::RefCell::new(layout);
        let read = |p: [f64; 2]| {
            w.pump(p, &mut layout.borrow_mut());
            w.ready_near(p)
        };
        // (the ground read as the world was opened is let go of, and so asked for again)
        w.terrain.loaded().into_iter().for_each(|c| w.terrain.remove(c));
        w.index.lock().unwrap().last.clear();
        until(&|| read(home), "the ground at home waits for the far ground");
        // (with nothing left to read: a loader whose answer nobody takes ends by itself)
        let nothing_asked = || {
            read(home);
            let idx = w.index.lock().unwrap();
            idx.mid_pending.is_empty() && idx.tile_pending.is_empty()
        };
        until(&nothing_asked, "still reading");
        let work = Arc::downgrade(&w.work);
        drop(w);
        until(&|| work.strong_count() == 0, "a loader goes on with no world");
    }

    /// Ground that could not be read, was due again and queued, and was then left, is asked
    /// for anew when it is wanted again.
    #[test]
    fn ground_that_failed_and_was_left_is_asked_for_again() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        let &Far { ref root, home, there, tiles, .. } = far_world();
        // (what a read does: 0 reads, 1 fails, 2 waits at the gate first)
        let (does, at_gate, gate) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(Mutex::new(())));
        let (d, a, g) = (does.clone(), at_gate.clone(), gate.clone());
        let w = World::open_round(root, None, None, |_| 0.05).unwrap();
        scripted(&w, move |_| match d.load(SeqCst) {
            1 => Some("away".into()),
            2 => {
                a.fetch_add(1, SeqCst);
                drop(g.lock().unwrap());
                None
            }
            _ => None,
        });
        let mut layout = w.layout();
        let mid = tiles[1].parent(crate::world_bake::MID_LEVEL);
        let key = (mid.level, mid.i, mid.j);
        let until = |at: [f64; 2], layout: &mut Layout, done: &dyn Fn(&Index) -> bool| {
            let t0 = std::time::Instant::now();
            while !done(&w.index.lock().unwrap()) {
                assert!(t0.elapsed().as_secs() < WAIT_S, "never so");
                w.pump(at, layout);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        does.store(1, SeqCst);
        until(there, &mut layout, &|idx| idx.failed.get(&key).is_some_and(|f| f.next.is_finite()));
        // The way to the loaders held up by something else: what is due again stays in the queue.
        let held = gate.lock().unwrap();
        does.store(2, SeqCst);
        w.jobs.lock().unwrap().send(Job::Mid(tiles[0].parent(crate::world_bake::MID_LEVEL))).unwrap();
        while at_gate.load(SeqCst) == 0 {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        until(there, &mut layout, &|idx| idx.mid_pending.contains(&(mid.i, mid.j)));
        w.pump(home, &mut layout);
        assert!(!w.index.lock().unwrap().mid_pending.contains(&(mid.i, mid.j)), "left, and still asked for");
        does.store(0, SeqCst);
        drop(held);
        until(there, &mut layout, &|_| w.terrain.has(tiles[1]));
    }

    /// The pauses before an object is asked for again grow, then stay at `RETRY_EVERY`.
    #[test]
    fn retries_wait_longer_then_every_thirty_seconds() {
        assert_eq!((1..=7).map(retry_wait).collect::<Vec<_>>(), [2.0, 5.0, 10.0, 30.0, 30.0, 30.0, 30.0]);
    }

    /// A download that fails (the network down) holds the car while the ground is
    /// missing, says so for the screen, and is asked for again: after the
    /// far end's mid and tile have failed three times each, the ground there is read and
    /// the hold ends, the car standing still all along (the pauses shortened here).
    #[test]
    fn a_failed_download_is_asked_for_again() {
        let &Far { ref root, there: p, tiles, .. } = far_world();
        let w = World::open_round(root, None, None, |_| 0.02).unwrap();
        let fails: Arc<Mutex<HashMap<Cell, u32>>> = Arc::default();
        let log = fails.clone();
        let far_end = [tiles[1], tiles[1].parent(crate::world_bake::MID_LEVEL)];
        scripted(&w, move |job| {
            let (Job::Mid(c) | Job::Tile(c)) = job;
            let mut log = log.lock().unwrap();
            let n = log.entry(*c).or_insert(0);
            (far_end.contains(c) && *n < 3).then(|| {
                *n += 1;
                format!("{}: no answer (scripted)", c.token())
            })
        });
        let mut layout = w.layout();
        let (mut noted, t0) = (None, std::time::Instant::now());
        while !w.ready_near(p) && t0.elapsed().as_secs() < WAIT_S {
            w.pump(p, &mut layout);
            noted = noted.or(w.hold_note(p, HOLD_REACH));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let (ready, has) = (w.ready_near(p), w.terrain.has(tiles[1]));
        let tries: Vec<(Cell, u32)> = fails.lock().unwrap().iter().filter(|e| *e.1 > 0).map(|(k, v)| (*k, *v)).collect();
        assert!(ready && has, "ground at the far end after the failures: ready {ready}, tile in memory {has}; failures {tries:?}");
        assert_eq!(tries.len(), 2, "the mid and the tile failed: {tries:?}");
        assert!(tries.iter().all(|t| t.1 == 3), "{tries:?}");
        let noted = noted.expect("a note for the screen while the ground was missing");
        assert!(noted.contains("could not all be read") && noted.contains("no answer (scripted)"), "{noted}");
        assert!(w.hold_note(p, HOLD_REACH).is_none(), "no note once read");
    }

    /// `--at X,Z` in the world scene, far from the start (beyond the ground read round it):
    /// the car is not put down on ground that is not there yet (it would fall, the ground
    /// coming in 10 km above it); the simulation holds, the ground there is read, and the
    /// car is put on it, then rests there.
    #[test]
    fn at_in_the_world_waits_for_the_ground_there() {
        let &Far { root: ref dir, there, tiles, .. } = far_world();
        let w = Arc::new(World::open(dir, None).unwrap());
        let mut sim = world_sim(&w);
        let at = format!("{},{},90,free", there[0], there[1]);
        let what = sim.set_start(0, &at).unwrap();
        assert!(what.contains("once the ground"), "{what}");
        assert!(!w.terrain.has(tiles[1]));
        let raw = crate::controls::shaping::RawInput::default();
        let t0 = std::time::Instant::now();
        let mut held = 0;
        while (sim.world_place.is_some() || sim.world_hold) && t0.elapsed().as_secs() < WAIT_S {
            held += 1;
            let n = sim.advance(1.0 / 60.0, &raw);
            assert!(n == 0 || sim.world_place.is_none(), "{n} steps while the ground is missing");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(sim.world_place.is_none() && !sim.world_hold, "still waiting after {WAIT_S} s");
        let cg = sim.cars[0].car.cg_position();
        assert!((cg.x - there[0]).hypot(cg.z - there[1]) < 1.0, "the car at ({:.1}, {:.1}), not at {there:?}", cg.x, cg.z);
        assert!(stands(&w, [cg.x, cg.z], cg.y), "the car's centre of mass {:.2} m up", cg.y);
        // (one second on: it rests on that ground)
        for _ in 0..60 {
            sim.advance(1.0 / 60.0, &raw);
        }
        let y = sim.cars[0].car.cg_position().y;
        assert!((y - cg.y).abs() < 0.2, "after a second {y:.2} m, from {:.2} m ({held} frames held)", cg.y);
        // The restart key: the same place (its ground now in memory), at once.
        sim.reset_to_start(0);
        assert!(sim.world_place.is_none());
        let q = sim.cars[0].car.cg_position();
        assert!((q.x - there[0]).hypot(q.z - there[1]) < 1.0);
    }

    /// A simulation in the world scene `w`, the car at its start.
    fn world_sim(w: &Arc<World>) -> crate::sim::Sim {
        let mut sim = crate::sim::Sim::new();
        sim.layout = w.layout();
        sim.terrain = w.terrain.clone();
        sim.scene = crate::scene::SceneId::World;
        sim.world = Some(w.clone());
        sim.cars[0].car.set_terrain(sim.terrain.clone());
        sim.reset_to_start(0);
        sim
    }

    /// Frames as the game gives them while a place asked for waits for its ground (at
    /// most `WAIT_S`); returns the notes shown meanwhile.
    fn wait_for_place(sim: &mut crate::sim::Sim) -> Vec<String> {
        let raw = crate::controls::shaping::RawInput::default();
        let (mut notes, t0) = (Vec::new(), std::time::Instant::now());
        while (sim.world_place.is_some() || sim.world_hold) && t0.elapsed().as_secs() < WAIT_S {
            sim.advance(1.0 / 60.0, &raw);
            notes.extend(sim.world_note.clone());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        notes
    }

    /// A recording in the world scene with a far reset in it, replayed: the bricks round
    /// the car shown are read on either side, and round the live car again on resume.
    #[test]
    fn a_replay_across_a_far_reset_reads_its_bricks() {
        use crate::telemetry::{drive, Act, Rewind};
        let &Far { root: ref dir, there, .. } = far_world();
        let w = Arc::new(World::open(dir, None).unwrap());
        let mut sim = world_sim(&w);
        sim.set_start(0, &format!("{},{},90,free", there[0], there[1])).unwrap();
        wait_for_place(&mut sim);
        let mut g = drive::world(sim);
        let raw = crate::controls::shaping::RawInput::default();
        let was = drive::go(&mut g, &raw, 30);
        {
            let sim = &mut g.resource_mut::<crate::SimRes>().0;
            sim.cars[0].start_at = None;
            sim.reset_to_start(0);
            wait_for_place(sim);
        }
        let now = drive::go(&mut g, &raw, 30);
        g.resource_mut::<crate::UiFlags>().paused = true;
        drive::frame(&mut g, &raw);
        let mut failed = Vec::new();
        for (name, s) in [("before the reset", &was[5]), ("after it", &now[5]), ("before it again", &was[9])] {
            g.resource_mut::<Rewind>().apply(Act::Seek(s.t));
            let p = [s.world[0], s.world[2]];
            let t0 = std::time::Instant::now();
            loop {
                drive::frame(&mut g, &raw);
                if w.ready_near(p) || t0.elapsed().as_secs_f64() > 3.0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            if !w.ready_near(p) {
                failed.push(name);
            }
        }
        // The live car's own stay read all the while: another car takes its place now.
        let live = [now.last().unwrap().world[0], now.last().unwrap().world[2]];
        assert!(w.ready_near(live), "the live car's ground was let go of");
        g.resource_mut::<crate::SimRes>().0.change_car_in_place(0, crate::cars::CarKind::Piera);
        drive::frame(&mut g, &raw);
        let (p, _) = g.resource::<Rewind>().place(&g.resource::<crate::SimRes>().0);
        assert!((p[0] - live[0]).hypot(p[2] - live[1]) < 3.0, "the new car at {p:?}, not {live:?}");
        // (from the far side)
        g.resource_mut::<crate::UiFlags>().paused = false;
        let t0 = std::time::Instant::now();
        while g.resource::<Rewind>().active && t0.elapsed().as_secs() < WAIT_S {
            drive::frame(&mut g, &raw);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let on = drive::go(&mut g, &raw, 10);
        assert!(was.len() > 20 && now.len() > 20, "{} and {} frames", was.len(), now.len());
        assert!(failed.is_empty(), "no ground {failed:?}");
        let (a, b) = (now.last().unwrap().world, on.last().expect("driving again").world);
        assert!((a[0] - b[0]).hypot(a[2] - b[2]) < 1.0, "resumed at {b:?}, stopped at {a:?}");
    }

    /// `--at` a place with no bricks round it (beyond the area), or on the seabed under the
    /// area's sea: refused, the car left where it was, not put on no ground (10 km down)
    /// or under water, on the spot or on a road.
    #[test]
    fn at_in_the_world_where_there_is_no_ground_is_refused() {
        let &Far { root: ref dir, home, .. } = far_world();
        let w = Arc::new(World::open(dir, None).unwrap());
        let mut sim = world_sim(&w);
        let before = sim.cars[0].car.cg_position();
        let mut said = Vec::new();
        // (between the two towns, no brick)
        let sea = format!("{:.0},{:.0}", home[0] - 9000.0, home[1] - 1000.0);
        for at in [format!("{sea},0,free"), sea] {
            let e = match sim.place(0, &at) {
                // (refused at once, or once what is round it is known)
                Err(e) => e,
                Ok(what) => {
                    assert!(what.contains("once the ground"), "{at}: {what}");
                    wait_for_place(&mut sim);
                    sim.world_said.take().map(|s| s.0).unwrap_or_else(|| panic!("{at}: put down, nothing said"))
                }
            };
            said.push(e);
        }
        let q = sim.cars[0].car.cg_position();
        // The seabed: a brick, under the sea (put 3 m over the ground at the start).
        let wet = World::open(dir, None).unwrap();
        let h = m7_physics::Terrain::height(&*wet.terrain, home[0], home[1]);
        wet.seas.lock().unwrap().cells.values_mut().for_each(|sea| *sea = h + 3.0);
        let mut wet_sim = world_sim(&Arc::new(wet));
        let e = match wet_sim.place(0, &format!("{},{},0,free", home[0], home[1])) {
            Err(e) => e,
            Ok(what) => {
                wait_for_place(&mut wet_sim);
                wet_sim.world_said.take().map(|s| s.0).unwrap_or_else(|| panic!("put on the seabed: {what}"))
            }
        };
        assert!(e.contains("out at sea, 3 m down"), "{e}");
        assert!(said.iter().all(|e| e.contains("no ground")), "{said:?}");
        assert!(said[1].contains("no road"), "{said:?}");
        assert!((q.x - before.x).hypot(q.z - before.z) < 1.0 && (q.y - before.y).abs() < 1.0, "the car moved from {before:?} to {q:?}");
    }

    /// `--at` a road's way from a place: the bricks within the road's reach are waited
    /// for, saying why when one could not be read (there, not only under the car); one
    /// that never comes is given up on after a while, and the car is put down on what
    /// round the place itself was read.
    #[test]
    fn at_in_the_world_gives_up_on_a_brick_that_never_comes() {
        let &Far { ref root, there: p, beside, .. } = far_world();
        let w = Arc::new(World::open_round(root, None, None, |_| 0.02).unwrap());
        scripted(&w, move |job| matches!(job, Job::Tile(c) if beside.contains(*c)).then(|| "no answer (scripted)".into()));
        // (the broken brick is beyond the car's own reach and within the road's)
        let gap = beside.children(TILE_LEVEL - beside.level).map(|c| dist_to(&w.frame, c, p)).fold(f64::INFINITY, f64::min);
        assert!(gap > HOLD_REACH && gap < crate::globe_jump::ROAD_REACH, "{gap}");
        let mut sim = world_sim(&w);
        sim.world_give_up = 0.5;
        let what = sim.set_start(0, &format!("{},{}", p[0], p[1])).unwrap();
        assert!(what.contains("once the ground"), "{what}");
        let notes = wait_for_place(&mut sim);
        let q = sim.cars[0].car.cg_position();
        assert!(sim.world_place.is_none() && !sim.world_hold, "still waiting after {WAIT_S} s");
        assert!(notes.iter().any(|n| n.contains("no answer (scripted)")), "no note of the broken brick: {notes:?}");
        // (in the lane of the road through the place)
        assert!((q.x - p[0]).hypot(q.z - p[1]) < 3.0 && stands(&w, [q.x, q.z], q.y), "the car at {q:?}, not on the ground at {p:?}");
    }

    /// A place still waiting for its ground is dropped when the car is put elsewhere (a
    /// named start, the restart key, a jump): it does not take the car away later. (The
    /// start's ground was let go of while the far end's was asked for: the car waits for
    /// it there, not under it.)
    #[test]
    fn a_waiting_place_is_dropped_by_another_move() {
        let &Far { root: ref dir, home, there, .. } = far_world();
        let w = Arc::new(World::open(dir, None).unwrap());
        let mut sim = world_sim(&w);
        sim.layout.starts.push(("home".into(), home, 0.0));
        let what = sim
            .place(0, &format!("{},{},0,free", there[0], there[1]))
            .unwrap();
        assert!(what.contains("once the ground"), "{what}");
        assert_eq!(sim.place(0, "home").unwrap(), "home");
        assert!(sim.world_place.as_ref().is_none_or(|w| w.0.starts_with(&format!("{:.3},{:.3},", home[0], home[1]))), "{:?}", sim.world_place);
        let raw = crate::controls::shaping::RawInput::default();
        // (long enough for the far end's ground to be read, were it still asked for)
        for _ in 0..120 {
            sim.advance(1.0 / 60.0, &raw);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let q = sim.cars[0].car.cg_position();
        assert!((q.x - home[0]).hypot(q.z - home[1]) < 2.0 && stands(&w, [q.x, q.z], q.y), "the car at {q:?}, not at the named start on its ground");
    }

    /// The reset key on ground that is not read yet: the reset counts (`resets_in_place`) when the car is put down,
    /// beside its `resets`; one dropped by a return to the start while the car waits never does, so a race does not
    /// take the return for a reset and put the car back on its course.
    #[test]
    fn a_reset_counts_when_the_car_is_put_down() {
        let &Far { root: ref dir, home, there, .. } = far_world();
        for back in [false, true] {
            let w = Arc::new(World::open(dir, None).unwrap());
            let mut sim = world_sim(&w);
            wait_for_place(&mut sim);
            let pose = m7_physics::nalgebra::Vector3::new(there[0], 0.0, there[1]);
            sim.cars[0].car.set_pose(pose, m7_physics::nalgebra::UnitQuaternion::identity());
            let counts = |s: &crate::sim::Sim| (s.cars[0].resets, s.cars[0].resets_in_place);
            let before = counts(&sim);
            sim.reset_in_place(0);
            assert!(sim.world_place.is_some(), "the ground there was read already");
            assert_eq!(counts(&sim), before, "counted while it waits");
            if back {
                sim.reset_to_start(0);
            }
            wait_for_place(&mut sim);
            assert!(sim.world_place.is_none(), "still waiting after {WAIT_S} s");
            let q = sim.cars[0].car.cg_position();
            let goal = if back { home } else { there };
            assert!((q.x - goal[0]).hypot(q.z - goal[1]) < 5.0, "the car at {q:?}, not at {goal:?}");
            assert_eq!(counts(&sim), (before.0 + 1, before.1 + u32::from(!back)), "back to the start: {back}");
        }
    }

    /// Two areas in one folder, each in its own level-5 cell's frame. Each opens on its own
    /// frame, with its own far objects and the ground round its own start; the default is the
    /// folder's first; both frames are known to each (a jump between them opens the other:
    /// `globe_jump::area_for`).
    #[test]
    fn each_area_of_a_folder_opens_on_its_own_frame() {
        let base = crate::world_bricks::tests::scratch("areas");
        let (root, at) = crate::globe_jump::tests::two_areas(&base);
        let areas = areas_of(&root).unwrap();
        assert_eq!(areas.len(), 2);
        assert_eq!(World::open(&root, None).unwrap().area, areas[0].name);
        for latlon in at {
            let f = m7_open_format::frame_of(Cell::of_latlon(latlon[0], latlon[1], crate::world_bricks::BRICK_LEVEL));
            let q = f.local_of(m7_scene::s2cell::xyz_of_latlon(latlon[0], latlon[1]));
            let (area, p) = crate::globe_jump::area_of_place(&areas, latlon).unwrap();
            assert!((p[0] - q[0]).hypot(p[1] - q[1]) < 0.01, "{p:?}, {q:?}");
            let w = World::open(&root, Some(&area)).unwrap();
            assert_eq!(w.area, area);
            // Its own frame: its start is in its own tile.
            assert_eq!((w.frame.p0, w.frame.ex, w.frame.ez), (f.p0, f.ex, f.ez));
            let s = w.directory.start;
            // (in a lane of the road through the town)
            assert!((s[0] - q[0]).hypot(s[1] - q[1]) < 5.0, "{s:?}, {q:?}");
            let tile = f.cell(s[0], s[1], TILE_LEVEL);
            let own = crate::world_bricks::area(&root, &area).unwrap();
            let sorted = |mut v: Vec<Cell>| {
                v.sort();
                v
            };
            assert_eq!(sorted(w.far_objects().iter().map(|o| o.cell).collect()), sorted(own.far_cells().into_iter().map(|c| c.0).collect()));
            assert_eq!(w.tile(tile).expect("the tile at its start, in memory").cell, tile);
            // (the tiles of its bricks alone, none beyond the reach; a tile whose corner alone
            // comes within it may be left out: the game looks for them every 200 m)
            let bricks = own.brick_cells();
            let (loaded, of_a_brick) = (w.terrain.loaded(), |c: Cell| bricks.contains(&c.parent(crate::world_bricks::BRICK_LEVEL).id()));
            assert!(loaded.iter().all(|&c| of_a_brick(c) && dist_to(&f, c, [s[0], s[1]]) <= TILE_WANT), "{loaded:?}");
            let steps = || (-40..=40).map(|k| 50.0 * k as f64);
            let round = steps().flat_map(|x| steps().map(move |z| [x, z])).filter(|p| p[0].hypot(p[1]) <= TILE_WANT - 200.0);
            for c in round.map(|p| f.cell(s[0] + p[0], s[1] + p[1], TILE_LEVEL)).filter(|&c| of_a_brick(c)) {
                assert!(loaded.contains(&c), "{c} is not read");
            }
            assert_eq!(w.areas.iter().map(|a| &a.name).collect::<Vec<_>>(), areas.iter().map(|a| &a.name).collect::<Vec<_>>());
        }
        assert!(World::open(&root, Some("nowhere")).err().is_some_and(|e| e.contains("no area nowhere")));
        std::fs::remove_dir_all(&base).ok();
    }

    /// Driven through by the store as the game does (`pump` every 20 m, the tiles read on
    /// its threads), the bricks' ground is that of the country they hold, joined whole: at every
    /// point along a 3 km line where the store says the ground is there, the height and the
    /// ground felt equal the whole country's, to the bit. Before the ground is there, it says
    /// so.
    #[test]
    fn the_store_gives_the_area_s_ground() {
        use m7_physics::Terrain;
        let road = crate::scene::RoadScene::made(crate::made::country());
        let q = crate::made::middle(crate::made::cell());
        let d = [0.995, -0.1];
        let (w, area) = (World::open(crate::world_folders::country(), None).unwrap(), &road.terrain);
        let mut layout = w.layout();
        let from = [q[0] - 1500.0 * d[0], q[1] - 1500.0 * d[1]];
        let (mut checked, mut waited) = (0, 0);
        let mut obstacles = layout.obstacles.len();
        for k in 0..=150 {
            let p = [from[0] + 20.0 * k as f64 * d[0], from[1] + 20.0 * k as f64 * d[1]];
            w.pump(p, &mut layout);
            // (time for the threads, as frames give it; at most `WAIT_S` a step)
            let t0 = std::time::Instant::now();
            while !w.ready_near(p) && t0.elapsed().as_secs() < WAIT_S {
                waited += 1;
                std::thread::sleep(std::time::Duration::from_millis(5));
                w.pump(p, &mut layout);
            }
            assert!(w.ready_near(p), "the ground at {p:?} not read in {WAIT_S} s");
            for (dx, dz) in [(0.0, 0.0), (7.3, -3.1), (-11.0, 5.5), (25.0, 25.0)] {
                let (x, z) = (p[0] + dx, p[1] + dz);
                for y in [1.0e4, area.height(x, z) - 2.0] {
                    assert_eq!(w.terrain.height_near(x, z, y).to_bits(), area.height_near(x, z, y).to_bits(), "at ({x}, {z}), y {y}");
                    assert_eq!(format!("{:?}", w.terrain.ground_near(x, z, y)), format!("{:?}", area.ground_near(x, z, y)));
                }
                checked += 1;
            }
            // (the obstacles only grow)
            assert!(layout.obstacles.len() >= obstacles);
            obstacles = layout.obstacles.len();
        }
        println!("{checked} points the same; {waited} waits of 5 ms; {} tiles in memory at the end", w.terrain.loaded().len());
        // Far from where it was, the first tiles are let go.
        w.pump([from[0] + TILE_DROP + 2000.0, from[1]], &mut layout);
        assert!(!w.terrain.has(w.frame.cell(from[0], from[1], TILE_LEVEL)));
    }
}
