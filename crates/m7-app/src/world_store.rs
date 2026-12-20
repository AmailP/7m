//! The world scene in the game: its baked objects read from a folder
//! (docs/superpowers/specs/2026-12-19-world-scene-design.md, 8). Step 5's first version: a
//! local folder only (no download, no cache yet).
//!
//! The folder holds `f1/` as `7m --bake-world` writes it. Opening it reads the directories
//! (level 5: the frame, the start, the places, the credits) and the far objects they list,
//! then, blocking, the mid objects round the start and the felt tiles within
//! `TILE_WANT` of it. While driving, `pump` (called by `Sim::advance` every frame, also
//! headless) takes what the loader threads finished, asks for the tiles and mids coming
//! into reach and lets go of those far behind. The physics is `WorldTerrain` over the
//! tiles in memory; the simulation holds while the ground round the car is not there
//! (`ready_near`).
//!
//! Contact: each tile read adds its obstacles (walls, buildings, rails, barriers, parked
//! vehicles) to the scene's layout, once (the same wall is whole in several tiles: equal
//! obstacles are added once). The list only grows while the scene is driven, so the
//! obstacles keep their indexes (a bent rail is known by its index). *Flagged: a long drive
//! keeps every obstacle it passed.*

use crate::layout::{Layout, Obstacle, ObstacleGrid, Shape};
use m7_scene::meshfile::{Kind, MeshObject};
use m7_scene::s2cell::Cell;
use m7_scene::s2frame::S2Frame;
use m7_scene::world::{Tile, WorldTerrain, TILE_LEVEL};
use m7_scene::Scene;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock};

/// Felt tiles are read within this distance of the car [m] (a tile is about a kilometre:
/// at 200 km/h that is 20 s of driving ahead) and let go beyond `TILE_DROP`.
pub const TILE_WANT: f64 = 2000.0;
pub const TILE_DROP: f64 = 2600.0;
/// Mid objects are read within this distance of the car [m] (the far field's fine ring
/// today is 5,120 m) and let go beyond `MID_DROP`.
pub const MID_WANT: f64 = 6000.0;
pub const MID_DROP: f64 = 8000.0;
/// The simulation runs while every tile within this distance of the car is there [m]: the
/// car's length and contact reach, rounded up.
pub const HOLD_REACH: f64 = 60.0;
/// The loader threads.
const WORKERS: usize = 2;

/// The folder holding the `f1/` this run's world is read from (`world_fetch::home`): a
/// baked folder (`$M7_WORLD`, else `assets/world` here or by the program), else the cache
/// of the download (`$M7_WORLD` as an http(s) base, else the bucket of
/// `packaging/world.txt`).
pub fn folder() -> Option<PathBuf> {
    crate::world_fetch::home()
}

enum Job {
    Mid(Cell, u64),
    Tile(Cell, u64),
}

/// A tile read, with its obstacles and their bits (made on the loader thread).
type TileRead = (Arc<Tile>, Vec<(Vec<u64>, Obstacle)>);

enum Done {
    Mid(Cell, Result<Arc<MeshObject>, String>),
    Tile(Cell, Result<TileRead, String>),
}

/// What is known and asked for.
#[derive(Default)]
struct Index {
    /// Mid objects and tiles asked for.
    mid_pending: HashSet<(u32, u32)>,
    tile_pending: HashSet<(u32, u32)>,
    /// Objects that failed to read, with why (not asked for again).
    failed: HashMap<(u8, u32, u32), String>,
    /// Obstacles added so far (their bits), so a wall whole in several tiles is added once.
    obstacles: HashSet<Vec<u64>>,
    /// Where the car was at the last look round.
    last: Option<[f64; 2]>,
}

pub struct World {
    /// The `f1` folder.
    pub root: PathBuf,
    /// The directory the start is in: frame, start, places, credits, waters.
    pub directory: Scene,
    pub frame: S2Frame,
    pub face: u8,
    pub terrain: Arc<WorldTerrain>,
    /// The far objects of every directory (a few dozen; each lists its mids).
    pub fars: Vec<Arc<MeshObject>>,
    /// The mid objects in memory (the view draws them; each lists its tiles).
    pub mids: RwLock<HashMap<(u32, u32), Arc<MeshObject>>>,
    index: Mutex<Index>,
    jobs: Mutex<Sender<Job>>,
    done: Mutex<Receiver<Done>>,
}

/// An object's bytes by its path under `f1/` (`5/<token>.m7t`, `13/<token>.<sum>.m7t`,
/// `15/<token>.<sum>.full.m7m`, ...). Every read of the world's objects goes through here.
/// `root` is the `f1` folder: the cache of this run's download, and the object is fetched
/// when it is not there yet (`world_fetch::get`: checked, kept); or a baked folder, read as
/// it is.
pub fn read_object(root: &Path, rel: &str) -> Result<Vec<u8>, String> {
    if root.parent().is_some_and(crate::world_fetch::is_fetched) {
        return crate::world_fetch::get(rel);
    }
    std::fs::read(root.join(rel)).map_err(|e| format!("{rel}: {e}"))
}

fn read_mid(root: &Path, c: Cell, sum: u64) -> Result<Arc<MeshObject>, String> {
    let rel = format!("{}/{}.{sum:016x}.mid.m7m", c.level, c.token());
    let b = read_object(root, &rel)?;
    let o = MeshObject::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?;
    if o.cell != c || o.kind != Kind::Mid || MeshObject::checksum(&b) != sum {
        return Err(format!("{rel}: not the object listed"));
    }
    Ok(Arc::new(o))
}

fn read_tile(root: &Path, c: Cell, sum: u64) -> Result<Arc<Tile>, String> {
    let rel = format!("{}/{}.{sum:016x}.m7t", c.level, c.token());
    let b = read_object(root, &rel)?;
    let t = Tile::read(&b, sum).map_err(|e| format!("{rel}: {e}"))?;
    if t.cell != c {
        return Err(format!("{rel}: not the object listed"));
    }
    Ok(Arc::new(t))
}

/// An obstacle's bits (equal obstacles from two tiles are one).
fn bits(o: &Obstacle) -> Vec<u64> {
    let mut v = vec![o.kind as u64];
    match o.shape {
        Shape::Circle { c, r } => v.extend([0, c[0].to_bits(), c[1].to_bits(), r.to_bits()]),
        Shape::Aabb { c, half } => v.extend([1, c[0].to_bits(), c[1].to_bits(), half[0].to_bits(), half[1].to_bits()]),
        Shape::Segment { a, b, r, y } => v.extend([2, a[0].to_bits(), a[1].to_bits(), b[0].to_bits(), b[1].to_bits(), r.to_bits(), y[0].to_bits(), y[1].to_bits()]),
    }
    v
}

/// A tile's obstacles: its walls, buildings, rails and barriers (`Layout::road`) and its
/// parked vehicles.
fn tile_obstacles(t: &Tile) -> Vec<Obstacle> {
    let mut v = Layout::road(&t.scene).obstacles;
    for p in &t.scene.world.parked {
        if let Some(&k) = crate::vehicles::VehicleKind::ALL.get(p.kind as usize) {
            v.push(crate::vehicles::obstacle(k, p.c, p.yaw));
        }
    }
    v
}

impl World {
    /// Open the world in `folder` (holding `f1/`), with the ground round its start read.
    pub fn open(folder: &Path) -> Result<World, String> {
        let t0 = std::time::Instant::now();
        let root = folder.join("f1");
        let dir_level = crate::world_bake::DIR_LEVEL;
        let mut dirs = Vec::new();
        // The directories: listed in a baked folder; of a download, which cannot be listed,
        // found by name from the places known to be in the world (`world_fetch`).
        let objects: Vec<(String, Vec<u8>)> = if crate::world_fetch::is_fetched(folder) {
            crate::world_fetch::directories()?.into_iter().map(|(c, b)| (crate::world_fetch::directory_name(c), b)).collect()
        } else {
            let rd = std::fs::read_dir(root.join(dir_level.to_string())).map_err(|e| format!("{}: {e}", root.display()))?;
            let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(".m7t")).collect();
            names.sort();
            names.into_iter().map(|n| read_object(&root, &format!("{dir_level}/{n}")).map(|b| (n, b))).collect::<Result<_, _>>()?
        };
        for (n, b) in objects {
            let s = Scene::from_bytes(&m7_scene::world::object_scene_file(&b).map_err(|e| format!("{n}: {e}"))?).map_err(|e| format!("{n}: {e}"))?;
            dirs.push(s);
        }
        let first = dirs.first().ok_or(format!("{}: no directory", root.display()))?;
        let frame = m7_scene::world::s2frame(first).ok_or("world directory: no frame")?;
        // The directory holding the start.
        let start = first.start;
        let face = frame.cell(start[0], start[1], dir_level).face;
        let home = frame.cell(start[0], start[1], dir_level);
        let directory = dirs.iter().find(|d| d.world.tile.as_ref().is_some_and(|t| (t.i, t.j) == (home.i, home.j))).unwrap_or(first).clone();
        // Every far object the directories list.
        let mut fars = Vec::new();
        for d in &dirs {
            let t = d.world.tile.as_ref().ok_or("world directory: no cell")?;
            let dc = Cell { face: t.face, level: t.level, i: t.i, j: t.j };
            let listed: Vec<(Cell, u64)> = dc.children(crate::world_bake::FAR_LEVEL - dc.level).zip(&d.world.kids).filter(|x| *x.1 != 0).map(|(c, &s)| (c, s)).collect();
            // (side by side: from a download they are a few megabytes the first time)
            let root = &root;
            let read: Vec<Result<MeshObject, String>> = std::thread::scope(|sc| {
                let asks: Vec<_> = listed
                    .iter()
                    .map(|&(fc, sum)| {
                        sc.spawn(move || {
                            let rel = format!("{}/{}.{sum:016x}.far.m7m", fc.level, fc.token());
                            let b = read_object(root, &rel)?;
                            let o = MeshObject::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?;
                            if o.cell != fc || MeshObject::checksum(&b) != sum {
                                return Err(format!("{rel}: not the object listed"));
                            }
                            Ok(o)
                        })
                    })
                    .collect();
                asks.into_iter().map(|h| h.join().unwrap()).collect()
            });
            for o in read {
                fars.push(Arc::new(o?));
            }
        }
        let (jtx, jrx) = channel::<Job>();
        let (dtx, drx) = channel::<Done>();
        let jrx = Arc::new(Mutex::new(jrx));
        for _ in 0..WORKERS {
            let (jrx, dtx, root) = (jrx.clone(), dtx.clone(), root.clone());
            std::thread::spawn(move || loop {
                let job = match jrx.lock().unwrap().recv() {
                    Ok(j) => j,
                    Err(_) => return,
                };
                let d = match job {
                    Job::Mid(c, s) => Done::Mid(c, read_mid(&root, c, s)),
                    Job::Tile(c, s) => Done::Tile(c, read_tile(&root, c, s).map(|t| {
                        let o = tile_obstacles(&t).into_iter().map(|o| (bits(&o), o)).collect();
                        (t, o)
                    })),
                };
                if dtx.send(d).is_err() {
                    return;
                }
            });
        }
        let w = World {
            root,
            directory,
            frame,
            face,
            terrain: Arc::new(WorldTerrain::new(frame)),
            fars,
            mids: RwLock::new(HashMap::new()),
            index: Mutex::new(Index::default()),
            jobs: Mutex::new(jtx),
            done: Mutex::new(drx),
        };
        // The ground round the start, read now (in parallel).
        let s = [start[0], start[1]];
        let mids: Vec<(Cell, u64)> = w.wanted_mids(s);
        let root = &w.root;
        let got: Vec<_> = std::thread::scope(|sc| mids.iter().map(|&(c, sum)| sc.spawn(move || (c, read_mid(root, c, sum)))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
        for (c, r) in got {
            w.mids.write().unwrap().insert((c.i, c.j), r?);
        }
        let tiles = w.wanted_tiles(s);
        let got: Vec<_> = std::thread::scope(|sc| tiles.iter().map(|&(c, sum)| sc.spawn(move || (c, read_tile(root, c, sum)))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
        for (_, r) in got {
            w.terrain.insert(r?);
        }
        bevy::log::info!(
            "world {}: {} directories, {} far objects, {} mid and {} tiles round the start read in {:.2} s",
            w.root.display(),
            dirs.len(),
            w.fars.len(),
            w.mids.read().unwrap().len(),
            w.terrain.loaded().len(),
            t0.elapsed().as_secs_f64()
        );
        Ok(w)
    }

    /// The mid cells within `MID_WANT` of `p` that a far object lists, with their checksums.
    fn wanted_mids(&self, p: [f64; 2]) -> Vec<(Cell, u64)> {
        let lvl = crate::world_bake::MID_LEVEL;
        let mut out = Vec::new();
        for far in &self.fars {
            for (mc, &sum) in far.cell.children(lvl - far.cell.level).zip(&far.kids) {
                if sum != 0 && dist_to(&self.frame, mc, p) <= MID_WANT {
                    out.push((mc, sum));
                }
            }
        }
        out
    }

    /// The tile cells within `TILE_WANT` of `p` that a mid object in memory lists, with
    /// their checksums.
    fn wanted_tiles(&self, p: [f64; 2]) -> Vec<(Cell, u64)> {
        let mids = self.mids.read().unwrap();
        let mut out = Vec::new();
        for c in self.terrain.cells_near(p[0], p[1], TILE_WANT) {
            let m = c.parent(crate::world_bake::MID_LEVEL);
            let Some(mid) = mids.get(&(m.i, m.j)) else { continue };
            if let Some(&sum) = mid.kids.get(child_index(m, c)).filter(|&&s| s != 0) {
                out.push((c, sum));
            }
        }
        out
    }

    /// The obstacles (with their bits) not yet in `layout`, added; the grid rebuilt.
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
        if n > 0 || layout.grid.is_none() {
            layout.grid = Some(ObstacleGrid::build(&layout.obstacles));
        }
        n
    }

    /// The layout of the world at the start: its obstacles so far and its start.
    pub fn layout(&self) -> Layout {
        self.index.lock().unwrap().obstacles.clear();
        let mut l = Layout::default();
        let obstacles = self.terrain.loaded().into_iter().filter_map(|c| self.tile(c)).flat_map(|t| tile_obstacles(&t)).map(|o| (bits(&o), o)).collect();
        self.add_obstacles(&mut l, obstacles);
        let s = self.directory.start;
        l.spawn = ([s[0], s[1]], s[2]);
        l
    }

    /// Every frame: take what the loaders finished, ask for what came into reach, let go of
    /// what is far behind. Adds new tiles' obstacles to `layout`. Returns whether the tiles
    /// in memory changed.
    pub fn pump(&self, p: [f64; 2], layout: &mut Layout) -> bool {
        let mut new_obstacles = Vec::new();
        let mut changed = false;
        let done: Vec<Done> = self.done.lock().unwrap().try_iter().collect();
        {
            let mut idx = self.index.lock().unwrap();
            for d in done {
                match d {
                    Done::Mid(c, r) => {
                        idx.mid_pending.remove(&(c.i, c.j));
                        match r {
                            Ok(o) => {
                                self.mids.write().unwrap().insert((c.i, c.j), o);
                            }
                            Err(e) => {
                                bevy::log::warn!("world: {e}");
                                idx.failed.insert((c.level, c.i, c.j), e);
                            }
                        }
                    }
                    Done::Tile(c, r) => {
                        idx.tile_pending.remove(&(c.i, c.j));
                        match r {
                            Ok((t, o)) => {
                                self.terrain.insert(t);
                                new_obstacles.extend(o);
                                changed = true;
                            }
                            Err(e) => {
                                bevy::log::warn!("world: {e}");
                                idx.failed.insert((c.level, c.i, c.j), e);
                            }
                        }
                    }
                }
            }
        }
        if changed {
            let t0 = std::time::Instant::now();
            let n = self.add_obstacles(layout, new_obstacles);
            bevy::log::info!("world: {} tiles in memory; {n} obstacles added ({} in all) in {:.1} ms", self.terrain.loaded().len(), layout.obstacles.len(), t0.elapsed().as_secs_f64() * 1e3);
        }
        // A look round every 25 m.
        let moved = {
            let idx = self.index.lock().unwrap();
            idx.last.is_none_or(|q| (q[0] - p[0]).hypot(q[1] - p[1]) > 25.0)
        };
        if moved || changed {
            self.look_round(p);
        }
        changed
    }

    fn look_round(&self, p: [f64; 2]) {
        let jobs = self.jobs.lock().unwrap();
        let mids = self.wanted_mids(p);
        let tiles = self.wanted_tiles(p);
        let mut idx = self.index.lock().unwrap();
        idx.last = Some(p);
        {
            let have = self.mids.read().unwrap();
            let mut near: Vec<&(Cell, u64)> = mids.iter().filter(|(c, _)| !have.contains_key(&(c.i, c.j))).collect();
            near.sort_by(|a, b| dist_to(&self.frame, a.0, p).total_cmp(&dist_to(&self.frame, b.0, p)));
            for &&(c, s) in &near {
                if !idx.mid_pending.contains(&(c.i, c.j)) && !idx.failed.contains_key(&(c.level, c.i, c.j)) {
                    idx.mid_pending.insert((c.i, c.j));
                    let _ = jobs.send(Job::Mid(c, s));
                }
            }
        }
        let mut near: Vec<&(Cell, u64)> = tiles.iter().filter(|(c, _)| !self.terrain.has(*c)).collect();
        near.sort_by(|a, b| dist_to(&self.frame, a.0, p).total_cmp(&dist_to(&self.frame, b.0, p)));
        for &&(c, s) in &near {
            if !idx.tile_pending.contains(&(c.i, c.j)) && !idx.failed.contains_key(&(c.level, c.i, c.j)) {
                idx.tile_pending.insert((c.i, c.j));
                let _ = jobs.send(Job::Tile(c, s));
            }
        }
        // Let go of what is far behind.
        for c in self.terrain.loaded() {
            if dist_to(&self.frame, c, p) > TILE_DROP {
                self.terrain.remove(c);
            }
        }
        self.mids.write().unwrap().retain(|&(i, j), _| dist_to(&self.frame, Cell { face: self.face, level: crate::world_bake::MID_LEVEL, i, j }, p) <= MID_DROP);
    }

    /// Whether the ground round `p` is there: every tile within `HOLD_REACH` is in memory,
    /// or known not to exist (its mid object is in memory and lists none).
    pub fn ready_near(&self, p: [f64; 2]) -> bool {
        let mids = self.mids.read().unwrap();
        self.terrain.cells_near(p[0], p[1], HOLD_REACH).into_iter().all(|c| {
            if self.terrain.has(c) {
                return true;
            }
            let m = c.parent(crate::world_bake::MID_LEVEL);
            match mids.get(&(m.i, m.j)) {
                Some(mid) => mid.kids.get(child_index(m, c)).is_none_or(|&s| s == 0),
                // (no mid there: either beyond the world, or not read yet; a far object
                // lists the mids that exist)
                None => !self.fars.iter().any(|f| f.cell.contains(m) && f.kids.get(child_index(f.cell, m)).is_some_and(|&s| s != 0)),
            }
        })
    }

    /// The checksums of tile `t`'s chunks at `kind`, by chunk cell (the tile in memory).
    pub fn chunks_of(&self, t: &Tile, kind: Kind) -> Vec<(Cell, u64)> {
        let lvl = crate::world_bake::CHUNK_LEVEL;
        let j = if kind == Kind::ChunkFull { 1 } else { 0 };
        t.cell.children(lvl - t.cell.level).enumerate().filter_map(|(k, c)| t.scene.world.kids.get(2 * k + j).filter(|&&s| s != 0).map(|&s| (c, s))).collect()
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

/// The world, opened once (later calls return the same result).
pub fn world() -> Result<Arc<World>, String> {
    static W: std::sync::OnceLock<Result<Arc<World>, String>> = std::sync::OnceLock::new();
    W.get_or_init(|| {
        let f = folder().ok_or("no world: set M7_WORLD to a baked folder (7m --bake-world) or to an http(s) base, or put a baked world in assets/world")?;
        World::open(&f).map(Arc::new)
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// The world in `$M7_WORLD` and the area it was baked from (`$M7_SCENES/world-busa.m7scene`),
    /// if both are at hand.
    fn world_and_area() -> Option<(World, m7_scene::SceneTerrain)> {
        let dir = std::env::var_os("M7_WORLD")?;
        let w = World::open(Path::new(&dir)).ok()?;
        let area = m7_scene::Scene::load(&Path::new(&std::env::var_os("M7_SCENES")?).join("world-busa.m7scene")).ok()?;
        Some((w, m7_scene::SceneTerrain::new(&area)))
    }

    /// Driven through by the store as the game does (`pump` every 20 m, the tiles read on
    /// its threads), the world's ground is the area's: at every point along a 6 km line
    /// across the Busa where the store says the ground is there, the height and the ground
    /// felt equal the whole area's, to the bit. Before the ground is there, it says so.
    #[test]
    fn the_store_gives_the_area_s_ground() {
        use m7_physics::Terrain;
        let Some((w, area)) = world_and_area() else {
            eprintln!("M7_WORLD or world-busa.m7scene not at hand: skipped");
            return;
        };
        let mut layout = w.layout();
        let start = w.directory.start;
        let (mut checked, mut waited) = (0, 0);
        let mut obstacles = layout.obstacles.len();
        let mut worst: f64 = 0.0;
        for k in 0..300 {
            let p = [start[0] + 20.0 * k as f64, start[1] - 12.0 * k as f64];
            let t = std::time::Instant::now();
            w.pump(p, &mut layout);
            worst = worst.max(t.elapsed().as_secs_f64());
            // (time for the threads, as frames give it; at most 2 s a step)
            let t0 = std::time::Instant::now();
            while !w.ready_near(p) && t0.elapsed().as_secs_f64() < 2.0 {
                waited += 1;
                std::thread::sleep(std::time::Duration::from_millis(5));
                let t = std::time::Instant::now();
                w.pump(p, &mut layout);
                worst = worst.max(t.elapsed().as_secs_f64());
            }
            assert!(w.ready_near(p), "the ground at {p:?} not read in 2 s");
            for (dx, dz) in [(0.0, 0.0), (7.3, -3.1), (-11.0, 5.5), (25.0, 25.0)] {
                let (x, z) = (p[0] + dx, p[1] + dz);
                if w.terrain.tile_at(x, z).is_none() {
                    continue;
                }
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
        eprintln!("{checked} points the same; {waited} waits of 5 ms; {} tiles in memory at the end, {obstacles} obstacles; slowest pump {:.1} ms", w.terrain.loaded().len(), worst * 1e3);
        assert!(checked > 600, "{checked}");
        // Far from where it was, the first tiles are let go.
        assert!(!w.terrain.has(w.frame.cell(start[0], start[1], TILE_LEVEL)));
    }
}
