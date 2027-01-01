//! The world scene's picture: its baked objects shown round the car
//! (docs/superpowers/specs/2026-12-19-world-scene-design.md, 7.4, 8.5). Nothing is built
//! here: chunks are read (worker threads) and handed to the graphics card as they are.
//!
//! - **Chunks** (S2 level 15, about 250 m) within the quality preset's load radius, at its
//!   geometry (`low` or full); let go beyond its unload radius. A chunk's records (its grid
//!   ground, trees, shrubs, masonry) are drawn on the reading thread by the game's own
//!   functions (`world_bake::expand`). Their triangles are
//!   positioned relative to a reference point near their middle, in height too (`centre`), placed by
//!   the floating origin.
//! - **Mid objects** (level 11) within `MID_SHOW` of the car: their ground patches (one per
//!   chunk cell) except those under a chunk shown.
//! - **Far objects** (level 9): their patches (one per mid cell) except those under a mid
//!   shown, and their lakes.
//! - **The sea**: a surface at the sea level of the far cells within its reach (each
//!   level-9 header's own, `World::sea_within`; none, none drawn), over the seabed the chunks and patches draw,
//!   `SEA_REACH` round the car: flat within the chunks' reach, as the chunks, and lowered
//!   for the curvature beyond it, as the patches are.
//!
//! Mid and far meshes are rebuilt from the objects in memory when what covers them changes
//! or the car has moved `REBUILD_MOVED`, their vertices lowered for the earth's curvature
//! seen from the car. A chunk is
//! shown in the same frame as the mid mesh without its patch, so near and distant ground
//! never overlap nor leave a gap; the skirts under every edge close the steps between
//! resolutions.

use crate::brick_pictures::{self, Pictures};
use crate::origin::Rebased;
use crate::place::Place;
use crate::pushed_view::{holds, Holds};
use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::mesh::PrimitiveTopology;
use bevy::platform::time::Instant;
use bevy::prelude::*;
use m7_scene::picture::{Kind, MeshObject};
use m7_scene::s2cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Mid objects are shown within this distance of the car [m] (the far field's fine ring).
pub const MID_SHOW: f64 = 5120.0;
/// Mid and far meshes are lowered again for the curvature when the car has moved this far
/// [m].
const REBUILD_MOVED: f64 = 400.0;
/// Earth's radius with refraction.
pub(crate) const EARTH_R: f64 = 6_371_000.0 / (1.0 - 0.13);
/// Chunk triangles handed to the graphics card in a frame at most (beyond the first chunk).
const SPAWN_TRIS: usize = 100_000;
const WORKERS: usize = 3;
/// The sea surface reaches this far round the car [m] (as a road scene's sea plane, 60 km),
/// in squares of `SEA_CELL` (lowered for the curvature at their corners: between them the
/// surface is off the curve by at most `SEA_CELL`² / (8 R), 7 cm).
pub(crate) const SEA_REACH: f64 = 60_000.0;
const SEA_CELL: f64 = 2_000.0;

/// Whether nothing is waiting: every chunk in range is shown (screenshots wait for it).
static SETTLED: AtomicBool = AtomicBool::new(true);

pub fn settled() -> bool {
    SETTLED.load(Ordering::Relaxed)
}

/// Whether ground in range is missing that nothing waits for: a chunk given up (`given_up`), a tile that could
/// not be read so far.
static LACKING: AtomicBool = AtomicBool::new(false);

pub fn lacking() -> bool {
    LACKING.load(Ordering::Relaxed)
}

/// sRGB u8 to linear, as `MeshBuilder::build` converts the palette's colours.
fn lut() -> &'static [f32; 256] {
    static L: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    L.get_or_init(|| std::array::from_fn(|v| Color::srgb(v as f32 / 255.0, 0.0, 0.0).to_linear().red))
}

/// A mesh of a part's triangles (those of the patches `keep` takes, or all), vertices
/// lowered by `lower` (world x, z of a vertex -> metres down). Positions relative to the
/// object's reference point.
/// (The mesh's bounding box goes with it: a mesh kept only on the graphics card has none
/// computed, and the visibility ranges measure to it, `stream::style_chunk_entity`.)
fn mesh_of(o: &MeshObject, part: usize, keep: &dyn Fn(u64) -> bool, lower: Option<&dyn Fn(f64, f64) -> f64>) -> Option<(Mesh, usize, Aabb)> {
    let p = &o.parts[part];
    let l = lut();
    let ranges: Vec<(u32, u32)> = if p.ranges.is_empty() { vec![(0, p.nor.len() as u32)] } else { p.ranges.iter().filter(|r| keep(r.2)).map(|r| (r.0, r.1)).collect() };
    let n: usize = ranges.iter().map(|r| r.1 as usize).sum();
    if n == 0 {
        return None;
    }
    let (mut pos, mut nor, mut col) = (Vec::with_capacity(3 * n), Vec::with_capacity(3 * n), Vec::with_capacity(3 * n));
    let mut uv: Vec<[f32; 2]> = Vec::new();
    for (a, c) in ranges {
        if !p.uv.is_empty() {
            uv.extend(&p.uv[3 * a as usize..3 * (a + c) as usize]);
        }
        for t in a as usize..(a + c) as usize {
            let nv = p.nor[t].map(|v| v as f32 / 32767.0);
            for k in 0..3 {
                let mut v = p.pos[3 * t + k];
                if let Some(f) = lower {
                    v[1] -= f(o.reference[0] + v[0] as f64, o.reference[2] + v[2] as f64) as f32;
                }
                pos.push(v);
                nor.push(nv);
                let c = p.col[3 * t + k];
                col.push([l[c[0] as usize], l[c[1] as usize], l[c[2] as usize], c[3] as f32 / 255.0]);
            }
        }
    }
    let (lo, hi) = pos.iter().fold((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)), |(lo, hi), v| (lo.min(Vec3::from(*v)), hi.max(Vec3::from(*v))));
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col);
    if !uv.is_empty() {
        m.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    }
    Some((m, n, Aabb::from_min_max(lo, hi)))
}

/// The 64 m step nearest the middle of `lo` and `hi`: where a chunk's reference point stands.
fn step_at(lo: f64, hi: f64) -> f64 {
    (0.5 * (lo + hi) / 64.0).round() * 64.0
}

/// Move a chunk's reference point to the 64 m point nearest the middle of its triangles, in
/// height too, its positions by the same amount (to some hundredths of a millimetre: a multiple of 64 m off
/// numbers under a few kilometres). The engine culls a mesh by how far its box is, but fades
/// it by how far the place is where its entity stands
/// (`stream::style_chunk_entity` allows for half a square chunk's diagonal from its middle). A
/// baked chunk's reference is its cell's bounding box's corner snapped to 256 m, up to
/// 450 m from parts of the chunk, which put the verge's grass out of its range, and at sea
/// level, which put the houses of a village 1,400 m up out of theirs.
fn centre(o: &mut MeshObject) {
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for p in o.parts.iter().flat_map(|p| p.pos.iter()) {
        lo = std::array::from_fn(|a| lo[a].min(p[a]));
        hi = std::array::from_fn(|a| hi[a].max(p[a]));
    }
    if !lo[0].is_finite() {
        return;
    }
    let off: [f64; 3] = std::array::from_fn(|a| step_at(lo[a] as f64, hi[a] as f64));
    for p in o.parts.iter_mut().flat_map(|p| p.pos.iter_mut()) {
        (0..3).for_each(|a| p[a] -= off[a] as f32);
    }
    (0..3).for_each(|a| o.reference[a] += off[a]);
}

struct Mats {
    ground: Handle<StandardMaterial>,
    lamp: Handle<StandardMaterial>,
    paint: Handle<StandardMaterial>,
    glass: Handle<StandardMaterial>,
    water: Handle<StandardMaterial>,
    lake: Handle<StandardMaterial>,
    /// The scenes' one material of the setts (`setts_view::Look`).
    setts: Handle<StandardMaterial>,
    leaves: Handle<StandardMaterial>,
}

impl Mats {
    fn new(m: &mut Assets<StandardMaterial>, setts: Handle<StandardMaterial>, images: &mut Assets<Image>) -> Mats {
        Mats {
            ground: m.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.9, ..default() }),
            lamp: m.add(StandardMaterial { base_color: Color::WHITE, unlit: true, ..default() }),
            paint: m.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.5, ..default() }),
            glass: m.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.12, reflectance: 0.7, ..default() }),
            water: m.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.25, reflectance: 0.3, alpha_mode: AlphaMode::Blend, ..default() }),
            lake: m.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.25, reflectance: 0.3, ..default() }),
            setts,
            leaves: m.add(crate::leaves_view::material(images)),
        }
    }
    fn of(&self, group: u8) -> Handle<StandardMaterial> {
        use crate::stream::Surface;
        match crate::stream::surface(group) {
            _ if group == crate::world_bake::LAKE_GROUP => self.lake.clone(),
            Surface::Lamp => self.lamp.clone(),
            Surface::Paint => self.paint.clone(),
            Surface::Glass => self.glass.clone(),
            Surface::Water => self.water.clone(),
            Surface::Setts => self.setts.clone(),
            Surface::Leaves => self.leaves.clone(),
            Surface::Ground => self.ground.clone(),
        }
    }
}

/// An entity of the world's picture. Not a `world::WorldEntity`: the world view keeps its
/// own and lets them go itself (the world's rebuild in the first frames would take them
/// from under it).
#[derive(Component)]
pub struct ViewEntity;

type ChunkKey = (u32, u32);
/// A chunk read: its cell, the round it was asked in (`WorldView::round`), reference point
/// and meshes by group, each with the parked cars in it.
type Read = (Cell, u32, [f64; 3], Result<Vec<(u8, Mesh, usize, Aabb, Holds)>, String>);
/// What is asked of a reader: a chunk's picture (the region's, chunk, kind, the origin its
/// picture is drawn from, the round), or a chunk cut in bricks.
enum Ask {
    Whole(Arc<Pictures>, Cell, Kind, [f64; 2], u32),
    Cut(Arc<Pictures>, Cell, [f64; 2], CutFor),
}
/// The level bricks are cut for, and how often that changed.
pub(crate) type CutFor = (crate::quality::Preset, u32);
/// A chunk cut in bricks: its cell, the question it answers, reference point and parts.
pub(crate) type CutRead = (Cell, u32, [f64; 3], Result<Vec<(Place, u8, Mesh, usize)>, String>);

/// The bricks of chunk `c` (`Pictures::cut`) as meshes round one reference point.
pub(crate) fn cut_read(b: &Pictures, c: Cell, origin: [f64; 2], (preset, gen): CutFor) -> CutRead {
    let mut at = [0.0; 3];
    let parts = b.cut(c).map(|mut places| {
        places.iter_mut().flat_map(|p| &mut p.1).for_each(|o| _ = drawn_out(b, o, origin));
        if let Some(o) = places.iter().flat_map(|p| &p.1).next() {
            // (stood at the chunk's middle, in height too, as a whole one: `centre`)
            let bb = b.frame.bbox(c);
            let heights = places.iter().flat_map(|p| &p.1).flat_map(|o| o.parts.iter().flat_map(|p| &p.pos).map(|v| o.reference[1] + v[1] as f64));
            let (lo, hi) = heights.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| (lo.min(y), hi.max(y)));
            let mid = |r: f64, lo: f64, hi: f64| r + step_at(lo - r, hi - r);
            at = [mid(o.reference[0], bb[0], bb[1]), if lo <= hi { step_at(lo, hi) } else { 0.0 }, mid(o.reference[2], bb[2], bb[3])];
        }
        let mut out = Vec::new();
        for (place, pictures) in places {
            let mut one: BTreeMap<u8, m7_scene::picture::Part> = BTreeMap::new();
            for o in pictures {
                let off = [0, 1, 2].map(|a| (o.reference[a] - at[a]) as f32);
                for p in o.parts {
                    let to = one.entry(p.group).or_default();
                    to.pos.extend(p.pos.into_iter().map(|v| [v[0] + off[0], v[1] + off[1], v[2] + off[2]]));
                    to.nor.extend(p.nor);
                    to.col.extend(p.col);
                    to.uv.extend(p.uv);
                }
            }
            let o = MeshObject { cell: c, kind: Kind::ChunkFull, reference: at, parts: one.into_iter().map(|(group, p)| m7_scene::picture::Part { group, ..p }).collect(), grids: Vec::new(), calls: Vec::new(), kids: Vec::new() };
            let list = (0..o.parts.len()).filter_map(|k| mesh_of(&o, k, &|_| true, None).map(|(m, n, _)| (o.parts[k].group, m, n))).collect();
            out.extend(crate::stream::merge_place(&place, list, preset).into_iter().map(|(g, m, n)| (place.clone(), g, m, n)));
        }
        out
    });
    (c, gen, at, parts)
}

/// The records of a brick's picture drawn (`world_bake::expand`), its trees with the models its set has.
fn drawn_out(b: &Pictures, o: &mut MeshObject, origin: [f64; 2]) -> usize {
    crate::road_view::with_overrides(Some(b.overrides()), || crate::world_bake::expand(o, origin))
}

/// The geometry a level's chunks are shown at: the mid one where its near detail has a reach.
fn kind_of(preset: crate::quality::Preset) -> Kind {
    if preset.level().near.is_some() { Kind::ChunkLow } else { Kind::ChunkFull }
}

/// Tile `t`'s chunks with a picture at `kind`.
fn chunks_of(t: &m7_scene::world::Tile, kind: Kind) -> Vec<Cell> {
    let j = if kind == Kind::ChunkFull { 1 } else { 0 };
    let all = t.cell.children(crate::world_bricks::CHUNK_LEVEL - t.cell.level).enumerate();
    all.filter(|(k, _)| t.scene.world.kids.get(2 * k + j).is_some_and(|&s| s != 0)).map(|(_, c)| c).collect()
}

/// The chunks within `load` of `p` that the tiles in memory list, nearest first.
fn wanted(w: &crate::world_store::World, kind: Kind, p: [f64; 2], load: f64) -> Vec<Cell> {
    let far = |c: Cell| crate::world_store::dist_to(&w.frame, c, p);
    let tiles = w.terrain.cells_near(p[0], p[1], load + 200.0).into_iter().filter_map(|c| w.tile(c));
    let mut v: Vec<Cell> = tiles.flat_map(|t| chunks_of(&t, kind)).filter(|c| far(*c) <= load).collect();
    v.sort_by(|a, b| far(*a).total_cmp(&far(*b)));
    v
}

/// The chunks round a place read before the car is there: what the readers will ask for is
/// then kept by the pictures. Let go, the reading stops.
pub struct ReadAhead(Arc<Reading>);

struct Reading {
    pictures: Arc<Pictures>,
    kind: Kind,
    /// The chunks, and after them those to be cut (`Ask::Cut`).
    jobs: Vec<(Cell, bool)>,
    next: AtomicUsize,
    done: AtomicUsize,
    stop: AtomicBool,
    failed: Mutex<Option<String>>,
}

impl Reading {
    fn work(&self) {
        while let Some(&(c, cut)) = self.jobs.get(self.next.fetch_add(1, Ordering::Relaxed)) {
            if self.stop.load(Ordering::Relaxed) {
                return;
            }
            if cut {
                // (one that cannot be cut is shown whole)
                _ = self.pictures.cut(c);
            } else if let Err(e) = self.pictures.chunk(c, self.kind) {
                self.failed.lock().unwrap().get_or_insert(e);
            }
            self.done.fetch_add(1, Ordering::Release);
        }
    }
}

impl ReadAhead {
    /// What `show` will want of `pictures` with the car at `p` in `w`, its tiles in memory.
    pub fn start(w: &crate::world_store::World, pictures: Arc<Pictures>, p: [f64; 2]) -> ReadAhead {
        let preset = crate::quality::current();
        let kind = kind_of(preset);
        let whole = wanted(w, kind, p, preset.radii().0);
        let reach = preset.level().near.map(|n| n as f64 + crate::stream::CUT_AHEAD);
        let cuts = whole.iter().filter(|c| reach.is_some_and(|r| crate::world_store::dist_to(&w.frame, **c, p) <= r));
        let jobs = whole.iter().map(|&c| (c, false)).chain(cuts.map(|&c| (c, true))).collect();
        let r = Arc::new(Reading { pictures, kind, jobs, next: AtomicUsize::new(0), done: AtomicUsize::new(0), stop: AtomicBool::new(false), failed: Mutex::new(None) });
        // (the game holds still under the globe: half the machine reads)
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        for _ in 0..(cores / 2).max(WORKERS) {
            let r = r.clone();
            std::thread::spawn(move || r.work());
        }
        ReadAhead(r)
    }

    /// Whether all is read, or why a chunk could not be.
    pub fn done(&self) -> Result<bool, String> {
        match self.0.failed.lock().unwrap().clone() {
            Some(e) => Err(e),
            None => Ok(self.0.done.load(Ordering::Acquire) == self.0.jobs.len()),
        }
    }
}

impl Drop for ReadAhead {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::Relaxed);
    }
}

/// A whole chunk's picture as meshes by group round one reference point (`rel`: its name); `b`: the
/// bricks it is of.
pub(crate) fn whole_read(b: &Pictures, mut o: MeshObject, origin: [f64; 2], rel: &str) -> ([f64; 3], Vec<(u8, Mesh, usize, Aabb)>) {
    // (its records drawn by the game's own functions: the grid ground, trees, shrubs, masonry)
    let unknown = drawn_out(b, &mut o, origin);
    if unknown > 0 {
        warn!("world: {rel}: {unknown} drawing calls of a kind this build does not know, left out");
    }
    centre(&mut o);
    (o.reference, (0..o.parts.len()).filter_map(|k| mesh_of(&o, k, &|_| true, None).map(|(m, n, b)| (o.parts[k].group, m, n, b))).collect())
}

/// The threads that read chunks: started when a world is first shown, so a run without one
/// (the lot, a road scene, every run in the browser) starts none.
struct Readers {
    jobs: Sender<Ask>,
    done: Mutex<Receiver<Read>>,
    cuts: Mutex<Receiver<(CutRead, Vec<Holds>)>>,
    /// Since when they have been there (the clock of `WorldView::failed`).
    started: Instant,
}

/// A chunk shown: its entities, their triangles, and the overrides it was read under (`overrides::generation`): one
/// read under others stays until it is read again.
struct Shown {
    entities: Vec<Entity>,
    tris: usize,
    of: u32,
}

/// A chunk's bricks (`stream::Cut`), with their reference point.
type Bricks = (crate::stream::Cut, [f64; 3]);

/// The bricks of a chunk near a car: those there, and those read after the overrides changed, which take their place
/// once all of them are uploaded.
#[derive(Default)]
struct NearCut {
    shown: Option<Bricks>,
    next: Option<Bricks>,
    /// The question last asked for it (`CutFor`), and whether its answer is still to come.
    asked: u32,
    waits: bool,
}

impl NearCut {
    /// Takes an answer. Bricks that are not all uploaded yet are shown by nobody: their successors do not wait for them.
    fn take(&mut self, bricks: Bricks, commands: &mut Commands) {
        self.waits = false;
        let whole = self.shown.as_ref().is_some_and(|b| b.0.shown);
        let slot = if whole { &mut self.next } else { &mut self.shown };
        let_go(slot.replace(bricks), commands);
    }

    /// Uploads what is to be; when the successors are all there, those before them go in the same frame.
    fn advance(&mut self, commands: &mut Commands, budget: &mut usize, mut spawn: impl FnMut(&mut Commands, [f64; 3], u8, Mesh) -> Vec<Entity>) {
        let Some((cut, at)) = self.next.as_mut().or(self.shown.as_mut()) else { return };
        let at = *at;
        cut.advance(commands, budget, |commands, group, m, _| spawn(commands, at, group, m));
        if self.next.as_ref().is_some_and(|b| b.0.shown) {
            let before = std::mem::replace(&mut self.shown, self.next.take());
            let_go(before, commands);
        }
    }

    /// Whether what is shown is what the question `asked` was answered with.
    fn done(&self, asked: u32) -> bool {
        self.asked == asked && !self.waits && self.next.is_none() && self.shown.as_ref().is_some_and(|b| b.0.shown)
    }
}

fn let_go(bricks: Option<Bricks>, commands: &mut Commands) {
    for (e, _) in bricks.into_iter().flat_map(|b| b.0.parts) {
        commands.entity(e).despawn();
    }
}

/// A mid object shown.
struct MidShown {
    entity: Entity,
    /// The one it was made of: another in the world's memory is another ground.
    of: Arc<MeshObject>,
    /// The chunks it was built without, and where the car was.
    under: BTreeSet<ChunkKey>,
    car: [f64; 2],
}

/// A far object shown, as a mid one: `under`, the mids it was built without.
struct FarShown {
    ground: Option<Entity>,
    lakes: Option<Entity>,
    of: Arc<MeshObject>,
    under: BTreeSet<ChunkKey>,
    car: [f64; 2],
}

/// Whether what was built of `was`, without what lay over it then, with the car at `car`, is to be built again.
fn outdated(o: &Arc<MeshObject>, was: &Arc<MeshObject>, under: [&BTreeSet<ChunkKey>; 2], car: [f64; 2], p: [f64; 2]) -> bool {
    !Arc::ptr_eq(o, was) || under[0] != under[1] || (car[0] - p[0]).hypot(car[1] - p[1]) > REBUILD_MOVED
}

#[derive(Resource, Default)]
pub struct WorldView {
    /// The pictures of the region shown last (kept while another scene is, the lot's say: the way back is short).
    pictures: Option<Arc<Pictures>>,
    /// The scene, whether its chunks are of the mid geometry, and what is put over its bricks
    /// (`overrides::generation`).
    gen: Option<(u32, bool, u32)>,
    mats: Option<Mats>,
    readers: Option<Readers>,
    chunks: HashMap<ChunkKey, Shown>,
    /// The bricks of those near a car.
    cuts: HashMap<ChunkKey, NearCut>,
    cut_for: Option<CutFor>,
    cuts_asked: u32,
    /// Those that could not be cut, as `failed`.
    uncut: HashMap<ChunkKey, (u32, f64)>,
    pending: HashSet<ChunkKey>,
    /// Counts the times everything asked for was dropped (another scene, another geometry, other
    /// overrides):
    /// an answer from an earlier round is not used.
    round: u32,
    ready: Vec<Read>,
    /// Chunks that could not be read: how often, and when they are asked for again (the
    /// store's pauses, `world_store::retry_wait`).
    failed: HashMap<ChunkKey, (u32, f64)>,
    mids: HashMap<ChunkKey, MidShown>,
    fars: HashMap<ChunkKey, FarShown>,
    /// The sea surface, where the car was when it was built, and the chunks' reach it was
    /// built for.
    sea: Option<(Entity, [f64; 2], f64)>,
    last_log: f64,
}

impl Readers {
    fn start() -> Readers {
        let (jtx, jrx) = channel::<Ask>();
        let (dtx, drx) = channel::<Read>();
        let (ctx, crx) = channel::<(CutRead, Vec<Holds>)>();
        let jrx = Arc::new(Mutex::new(jrx));
        for _ in 0..WORKERS {
            let (jrx, dtx, ctx) = (jrx.clone(), dtx.clone(), ctx.clone());
            std::thread::spawn(move || loop {
                let ask = jrx.lock().unwrap().recv();
                let (b, c, kind, origin, round) = match ask {
                    Ok(Ask::Whole(b, c, kind, origin, round)) => (b, c, kind, origin, round),
                    Ok(Ask::Cut(b, c, origin, of)) => {
                        let read = cut_read(&b, c, origin, of);
                        let cars = b.cars_in(c);
                        let holds = read.3.iter().flatten().map(|p| holds(&p.2, read.2, &cars)).collect();
                        if ctx.send((read, holds)).is_err() {
                            return;
                        }
                        continue;
                    }
                    Err(_) => return,
                };
                let read = b.chunk(c, kind).map(|o| {
                    let (at, list) = whole_read(&b, o, origin, &c.token());
                    let cars = b.cars_in(c);
                    let with = |(g, m, n, bb): (u8, Mesh, usize, Aabb)| {
                        let h = holds(&m, at, &cars);
                        (g, m, n, bb, h)
                    };
                    (at, list.into_iter().map(with).collect())
                });
                let d = match read {
                    Ok((at, list)) => (c, round, at, Ok(list)),
                    Err(e) => (c, round, [0.0; 3], Err(e)),
                };
                if dtx.send(d).is_err() {
                    return;
                }
            });
        }
        Readers { jobs: jtx, done: Mutex::new(drx), cuts: Mutex::new(crx), started: Instant::now() }
    }
}

/// Whether what failed (how often, when it is asked for again) has had all its tries.
fn tried_out(f: &(u32, f64)) -> bool {
    f.0 as usize > crate::world_store::RETRY_WAITS.len()
}

impl WorldView {
    /// How many chunks are shown.
    pub fn shown(&self) -> usize {
        self.chunks.len()
    }

    /// Whether nothing is asked for or waits to be shown.
    #[cfg(test)]
    pub(crate) fn all_shown(&self) -> bool {
        !self.chunks.is_empty() && self.pending.is_empty() && self.ready.is_empty()
    }

    /// Whether some of what is seen from far is still to be looked at again.
    #[cfg(test)]
    pub(crate) fn renewing(&self) -> bool {
        self.pictures.as_ref().is_some_and(|p| p.renewing())
    }

    /// Whether chunk `c` is shown.
    pub fn chunk_shown(&self, c: Cell) -> bool {
        self.chunks.contains_key(&(c.i, c.j))
    }

    /// A chunk that could not be read and has had all its tries again (`RETRY_WAITS`): it
    /// is still asked for now and then, but nothing waits for it any more.
    fn given_up(&self, k: &ChunkKey) -> bool {
        self.failed.get(k).is_some_and(tried_out)
    }

    /// A chunk shown, or given up (`given_up`): settled, nothing to wait for.
    fn settled_chunk(&self, k: &ChunkKey) -> bool {
        self.chunks.contains_key(k) || self.given_up(k)
    }

    /// Whether the ground at `p` (world x, z) is settled: its brick's chunk is shown or
    /// given up (as the world's settled check has it), or the brick lists none there.
    pub fn there(&self, w: &crate::world_store::World, p: [f64; 2]) -> bool {
        let kind = match self.gen {
            Some((_, true, _)) => Kind::ChunkLow,
            Some(_) => Kind::ChunkFull,
            None => return false,
        };
        let Some(t) = w.terrain.tile_at(p[0], p[1]) else {
            return true;
        };
        chunks_of(&t, kind)
            .into_iter()
            .filter(|c| crate::world_store::dist_to(&w.frame, *c, p) <= 0.0)
            .all(|c| self.settled_chunk(&(c.i, c.j)))
    }
}

pub struct WorldViewPlugin;

impl Plugin for WorldViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldView>().add_systems(Update, show.in_set(crate::Stage::View));
    }
}

fn at(reference: [f64; 3]) -> Transform {
    let o = crate::origin::get();
    Transform::from_translation(Vec3::new((reference[0] - o[0]) as f32, reference[1] as f32, (reference[2] - o[1]) as f32))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn show(mut commands: Commands, sim: Res<crate::SimRes>, time: Res<Time>, mut wv: ResMut<WorldView>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>, mut look: ResMut<crate::setts_view::Look>, ours: Query<Entity, With<ViewEntity>>, (rewind, place, ahead): (Res<crate::replay::Rewind>, Option<Res<crate::view_place::ViewPlace>>, Option<ResMut<crate::globe_ahead::Ahead>>), views: Query<&crate::views::Follows>) {
    let _t = crate::bench::timer(crate::bench::Slot::Stream);
    let wv = &mut *wv;
    let Some(w) = sim.0.world.clone().filter(|_| wv.gen.is_none_or(|g| g.0 == sim.0.scene_gen)) else {
        // Another scene (or the world again, anew): everything of ours goes.
        if wv.gen.is_some() {
            for e in &ours {
                commands.entity(e).despawn();
            }
            wv.gen = None;
            wv.chunks.clear();
            wv.cuts.clear();
            wv.mids.clear();
            wv.fars.clear();
            wv.sea = None;
            wv.round += 1;
            wv.pending.clear();
            wv.ready.clear();
            wv.failed.clear();
        }
        SETTLED.store(sim.0.world.is_none(), Ordering::Relaxed);
        LACKING.store(false, Ordering::Relaxed);
        return;
    };
    let preset = crate::quality::current();
    let near = preset.level().near;
    let kind = kind_of(preset);
    let gen = (sim.0.scene_gen, kind == Kind::ChunkLow, crate::overrides::generation());
    if wv.gen != Some(gen) {
        if wv.gen.is_some_and(|g| g.0 == gen.0 && g.1 == gen.1) {
            // (the same scene at the same geometry with other overrides: all that is shown stays, and is
            // asked for again)
            wv.cuts_asked += 1;
            wv.cut_for = wv.cut_for.map(|f| (f.0, wv.cuts_asked));
            wv.uncut.clear();
        } else {
            // (at another geometry: the chunks go, the rest stays)
            for e in wv.chunks.drain().flat_map(|c| c.1.entities) {
                commands.entity(e).despawn();
            }
            wv.cut_for = None;
        }
        wv.round += 1;
        wv.pending.clear();
        wv.ready.clear();
        wv.failed.clear();
        wv.gen = Some(gen);
        info!("world view: chunks at {} geometry", kind.name());
    }
    // (the pattern follows the quality in force; its handle stays the same)
    let setts = look.handle(preset, &mut materials, &mut images);
    if wv.mats.is_none() {
        wv.mats = Some(Mats::new(&mut materials, setts, &mut images));
    }
    let mats = wv.mats.as_ref().unwrap();
    let edges = crate::leaves_view::edges(preset);
    if materials.get(&mats.leaves).is_some_and(|m| m.alpha_mode != edges) {
        materials.get_mut(&mats.leaves).unwrap().alpha_mode = edges;
    }
    // (Loaded round one place, the first car's as shown or a held one.)
    let ([x, _, z], _) = crate::view_place::at(place.as_deref(), &rewind, &sim.0);
    let p = [x, z];
    let (load, unload) = preset.radii();
    // (as a region is taken up, what is seen from far is waited for: its first picture is whole)
    let pictures = wv.pictures.take().filter(|b| b.is_of(w.region())).unwrap_or_else(|| {
        let b = brick_pictures::of(w.region());
        b.read_now(p);
        b
    });
    ahead.into_iter().for_each(|mut a| a.taken_over(&pictures));
    pictures.tend(&[p, sim.0.ground_place()], brick_pictures::READERS);
    wv.pictures = Some(pictures.clone());
    let lvl = crate::world_bricks::CHUNK_LEVEL;
    let readers = wv.readers.get_or_insert_with(Readers::start);
    let clock = readers.started.elapsed().as_secs_f64();

    // Chunks read: those of this round are kept.
    let done: Vec<Read> = readers.done.lock().unwrap().try_iter().collect();
    for d in done.into_iter().filter(|d| d.1 == wv.round) {
        let key = (d.0.i, d.0.j);
        wv.pending.remove(&key);
        match &d.3 {
            Ok(_) => {
                wv.failed.remove(&key);
                wv.ready.push(d)
            }
            Err(e) => {
                // (asked for again after a pause that grows, as the store's objects)
                let tries = wv.failed.get(&key).map_or(0, |f| f.0) + 1;
                let wait = crate::world_store::retry_wait(tries);
                warn!("world: {e} (try {tries}; asked for again in {wait:.0} s)");
                wv.failed.insert(key, (tries, clock + wait));
            }
        }
    }
    // The chunks wanted: in reach, listed by their tile (in memory).
    let wanted = wanted(&w, kind, p, load);
    // (those shown a little beyond it too, where they were read under other overrides)
    let earlier = |c: &Shown| c.of != gen.2;
    let cell_of = |k: &ChunkKey| Cell { face: w.face, level: lvl, i: k.0, j: k.1 };
    let mut beyond: Vec<Cell> = wv.chunks.iter().filter(|c| earlier(c.1)).map(|c| cell_of(c.0)).filter(|c| crate::world_store::dist_to(&w.frame, *c, p) > load).collect();
    beyond.sort();
    // (A few at a time: a car that jumps is not kept waiting for the ground
    // it has left.)
    for &c in wanted.iter().chain(&beyond) {
        if wv.pending.len() >= crate::stream::MAX_JOBS {
            break;
        }
        let key = (c.i, c.j);
        if wv.chunks.get(&key).is_none_or(earlier) && !wv.pending.contains(&key) && wv.failed.get(&key).is_none_or(|f| f.1 <= clock) && !wv.ready.iter().any(|r| (r.0.i, r.0.j) == key) {
            wv.pending.insert(key);
            let _ = readers.jobs.send(Ask::Whole(pictures.clone(), c, kind, crate::world_bake::build_origin(&w.frame, c), wv.round));
        }
    }
    // Shown: a few read chunks (nearest first), at most `SPAWN_TRIS` triangles a frame.
    wv.ready.sort_by(|a, b| crate::world_store::dist_to(&w.frame, a.0, p).total_cmp(&crate::world_store::dist_to(&w.frame, b.0, p)));
    let mut budget = 0usize;
    while !wv.ready.is_empty() {
        let n: usize = wv.ready[0].3.as_ref().map_or(0, |l| l.iter().map(|x| x.2).sum());
        if budget > 0 && budget + n > SPAWN_TRIS {
            break;
        }
        let (c, _, r, list) = wv.ready.remove(0);
        budget += n;
        if crate::world_store::dist_to(&w.frame, c, p) > unload {
            continue;
        }
        let mut es = Vec::new();
        for (group, m, _, bb, cars) in list.unwrap_or_default() {
            let mut e = commands.spawn((ViewEntity, Rebased, Mesh3d(meshes.add(m)), MeshMaterial3d(mats.of(group)), at(r), bb, crate::stream::ChunkGroup(group)));
            crate::stream::style_chunk_entity(&mut e, group, preset);
            if !cars.0.is_empty() {
                e.insert(cars);
            }
            if group == crate::road_view::LAYER_RAILS {
                // (beside the bricks)
                e.insert(crate::rails_view::ChunkRails::new(crate::rails_view::Ground::cell(&w.frame, c, r)));
            } else if near.is_some() {
                e.insert(Place::whole(w.frame.bbox(c)));
            }
            es.push(e.id());
        }
        // (the one it takes the place of goes in the same frame)
        let before = wv.chunks.insert((c.i, c.j), Shown { entities: es, tris: n, of: gen.2 });
        for e in before.into_iter().flat_map(|b| b.entities) {
            commands.entity(e).despawn();
        }
    }
    // Let go of chunks beyond the unload radius.
    let gone: Vec<ChunkKey> = wv.chunks.keys().copied().filter(|&(i, j)| crate::world_store::dist_to(&w.frame, Cell { face: w.face, level: lvl, i, j }, p) > unload).collect();
    for k in gone {
        if let Some(c) = wv.cuts.remove(&k) {
            let_go(c.shown, &mut commands);
            let_go(c.next, &mut commands);
        }
        for e in wv.chunks.remove(&k).unwrap().entities {
            commands.entity(e).despawn();
        }
    }
    // The bricks of the chunks near a car a view follows.
    let cut_for = match wv.cut_for {
        Some(f) if f.0 == preset => f,
        _ => {
            // (the bricks of another level: what shares a mesh follows its rules)
            wv.cuts_asked += 1;
            for (_, c) in wv.cuts.drain() {
                let_go(c.shown, &mut commands);
                let_go(c.next, &mut commands);
            }
            wv.uncut.clear();
            *wv.cut_for.insert((preset, wv.cuts_asked))
        }
    };
    for ((c, _, at, parts), holds) in readers.cuts.lock().unwrap().try_iter().filter(|r| r.0 .1 == cut_for.1) {
        let key = (c.i, c.j);
        match (parts, wv.cuts.get_mut(&key)) {
            (Ok(parts), Some(cut)) if cut.waits => {
                wv.uncut.remove(&key);
                cut.take((crate::stream::Cut { holds, ..crate::stream::Cut::of(parts) }, at), &mut commands);
            }
            (Err(e), _) => {
                let tries = wv.uncut.get(&key).map_or(0, |f| f.0) + 1;
                let wait = crate::world_store::retry_wait(tries);
                warn!("world: {e}: not cut in bricks (try {tries}; again in {wait:.0} s)");
                wv.uncut.insert(key, (tries, clock + wait));
                // (those there stay, and are asked for again as one that has none is)
                match wv.cuts.get_mut(&key) {
                    Some(c) if c.shown.is_some() => (c.waits, c.asked) = (false, 0),
                    _ => _ = wv.cuts.remove(&key),
                }
            }
            _ => {}
        }
    }
    let mut all_cut = true;
    if let Some(near) = near {
        let cars: Vec<[f64; 2]> = views.iter().filter_map(|f| crate::choice::followed(&sim.0, &rewind, f.car)).chain([p]).collect();
        let mut budget = SPAWN_TRIS / 4;
        let mut asked = wv.cuts.values().filter(|c| c.waits && c.asked == cut_for.1).count();
        let far = |key: &ChunkKey| cars.iter().map(|p| crate::world_store::dist_to(&w.frame, cell_of(key), *p)).fold(f64::INFINITY, f64::min) - near as f64;
        let mut order: Vec<(ChunkKey, f64)> = wv.chunks.keys().map(|k| (*k, far(k))).collect();
        order.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        for (key, d) in order {
            let (c, key) = (cell_of(&key), &key);
            let there = wv.cuts.get(key).is_some_and(|c| c.shown.is_some());
            if there && d > crate::stream::CUT_KEPT {
                let c = wv.cuts.remove(key).unwrap();
                let_go(c.shown, &mut commands);
                let_go(c.next, &mut commands);
                continue;
            }
            // (not asked for yet; or asked for under other overrides, then those there stay meanwhile)
            let ask = wv.cuts.get(key).map_or(d <= crate::stream::CUT_AHEAD, |c| c.asked != cut_for.1);
            if ask && asked < WORKERS && wv.uncut.get(key).is_none_or(|f| clock >= f.1) {
                asked += 1;
                let cut = wv.cuts.entry(*key).or_default();
                (cut.asked, cut.waits) = (cut_for.1, true);
                let _ = readers.jobs.send(Ask::Cut(pictures.clone(), c, crate::world_bake::build_origin(&w.frame, c), cut_for));
            }
            if let Some(cut) = wv.cuts.get_mut(key) {
                cut.advance(&mut commands, &mut budget, |commands, r, group, m| {
                    let mut e = commands.spawn((ViewEntity, Rebased, Mesh3d(meshes.add(m)), MeshMaterial3d(mats.of(group)), at(r), crate::stream::ChunkGroup(group), Visibility::Hidden));
                    crate::stream::style_chunk_entity(&mut e, group, preset);
                    vec![e.id()]
                });
            }
            all_cut &= d > crate::stream::CUT_AHEAD || wv.cuts.get(key).is_some_and(|c| c.done(cut_for.1)) || wv.uncut.get(key).is_some_and(tried_out);
        }
    }

    // Mid objects: shown within `MID_SHOW`, without the patches under a chunk shown.
    let lower = |x: f64, z: f64| ((x - p[0]).powi(2) + (z - p[1]).powi(2)) / (2.0 * EARTH_R);
    let mut shown_mids = BTreeSet::new();
    for o in &pictures.of_level(crate::world_bake::MID_LEVEL) {
        let key = (o.cell.i, o.cell.j);
        if crate::world_store::dist_to(&w.frame, o.cell, p) > MID_SHOW {
            continue;
        }
        shown_mids.insert(key);
        let under: BTreeSet<ChunkKey> = wv.chunks.keys().copied().filter(|&(i, j)| o.cell.contains(Cell { face: w.face, level: lvl, i, j })).collect();
        if !wv.mids.get(&key).is_none_or(|m| outdated(o, &m.of, [&m.under, &under], m.car, p)) {
            continue;
        }
        let keep = |id: u64| Cell::from_id(id).is_none_or(|c| !under.contains(&(c.i, c.j)));
        let mesh = mesh_of(o, 0, &keep, Some(&lower)).map(|(m, _, bb)| (meshes.add(m), bb));
        let e = match (wv.mids.get(&key).map(|m| m.entity), mesh) {
            (Some(e), Some((mh, bb))) => {
                commands.entity(e).insert((Mesh3d(mh), bb, Visibility::Inherited));
                e
            }
            (Some(e), None) => {
                commands.entity(e).insert(Visibility::Hidden);
                e
            }
            (None, Some((mh, bb))) => commands.spawn((ViewEntity, Rebased, Mesh3d(mh), bb, MeshMaterial3d(mats.ground.clone()), at(o.reference), bevy::light::NotShadowCaster)).id(),
            (None, None) => commands.spawn((ViewEntity, Rebased, MeshMaterial3d(mats.ground.clone()), at(o.reference), Visibility::Hidden, bevy::light::NotShadowCaster)).id(),
        };
        wv.mids.insert(key, MidShown { entity: e, of: o.clone(), under, car: p });
    }
    let old: Vec<ChunkKey> = wv.mids.keys().copied().filter(|k| !shown_mids.contains(k)).collect();
    for k in old {
        commands.entity(wv.mids.remove(&k).unwrap().entity).despawn();
    }

    // Far objects: their patches except those under a mid shown; their lakes.
    let mid_lvl = crate::world_bake::MID_LEVEL;
    for o in &pictures.of_level(crate::world_bake::FAR_LEVEL) {
        let key = (o.cell.i, o.cell.j);
        let under: BTreeSet<ChunkKey> = wv.mids.keys().copied().filter(|&(i, j)| o.cell.contains(Cell { face: w.face, level: mid_lvl, i, j })).collect();
        if !wv.fars.get(&key).is_none_or(|f| outdated(o, &f.of, [&f.under, &under], f.car, p)) {
            continue;
        }
        let keep = |id: u64| Cell::from_id(id).is_none_or(|c| !under.contains(&(c.i, c.j)));
        let (old_g, old_l) = wv.fars.get(&key).map_or((None, None), |f| (f.ground, f.lakes));
        let g = mesh_of(o, 0, &keep, Some(&lower));
        let ge = match (g, old_g) {
            (Some((m, _, bb)), Some(e)) => {
                commands.entity(e).insert((Mesh3d(meshes.add(m)), bb, Visibility::Inherited));
                Some(e)
            }
            (Some((m, _, bb)), None) => Some(commands.spawn((ViewEntity, Rebased, Mesh3d(meshes.add(m)), bb, MeshMaterial3d(mats.ground.clone()), at(o.reference), bevy::light::NotShadowCaster)).id()),
            (None, Some(e)) => {
                commands.entity(e).insert(Visibility::Hidden);
                Some(e)
            }
            (None, None) => None,
        };
        let lakes = o.parts.iter().position(|q| q.group == crate::world_bake::LAKE_GROUP);
        let le = match (lakes.and_then(|k| mesh_of(o, k, &|_| true, Some(&lower))), old_l) {
            (Some((m, _, bb)), Some(e)) => {
                commands.entity(e).insert((Mesh3d(meshes.add(m)), bb));
                Some(e)
            }
            (Some((m, _, bb)), None) => Some(commands.spawn((ViewEntity, Rebased, Mesh3d(meshes.add(m)), bb, MeshMaterial3d(mats.lake.clone()), at(o.reference), bevy::light::NotShadowCaster)).id()),
            (None, e) => e,
        };
        wv.fars.insert(key, FarShown { ground: ge, lakes: le, of: o.clone(), under, car: p });
    }

    // The sea round the car, at the highest level of the far cells within its reach that
    // have one (each far cell's own: none, and there is no sea surface, as round an inland
    // area with the lot's platform at sea far off in its frame). Within the chunks' reach
    // it is flat, as the chunks are (they are not lowered), so the waterline on them is
    // where the bake put it; beyond, it is lowered as the patches are, less that reach's
    // own drop (`load`² / 2R: 6 cm at the farthest reach, `high`'s 900 m), so the surface
    // has no step: on the patches' shores the sea stands that much higher than baked, too
    // little to see.
    let sea_lower = |x: f64, z: f64| (((x - p[0]).powi(2) + (z - p[1]).powi(2) - load * load) / (2.0 * EARTH_R)).max(0.0);
    let rebuild = wv.sea.is_none_or(|(_, q, r)| (q[0] - p[0]).hypot(q[1] - p[1]) > REBUILD_MOVED || r != load);
    let sea = if rebuild { w.sea_within(p, SEA_REACH) } else { None };
    if rebuild && sea.is_none() {
        if let Some((e, _, _)) = wv.sea.take() {
            commands.entity(e).despawn();
        }
    }
    if let Some(sl) = sea {
        let c = [(p[0] / SEA_CELL).round() * SEA_CELL, (p[1] / SEA_CELL).round() * SEA_CELL];
        let mut b = crate::meshes::MeshBuilder::new();
        b.colour = crate::road_view::SEA;
        let n = (SEA_REACH / SEA_CELL) as i32;
        let v = |i: i32, k: i32| {
            let (x, z) = (i as f64 * SEA_CELL, k as f64 * SEA_CELL);
            Vec3::new(x as f32, (sl - sea_lower(c[0] + x, c[1] + z)) as f32, z as f32)
        };
        let up = Some(Vec3::new(0.0, (sl - 1.0e4) as f32, 0.0));
        for k in -n..n {
            for i in -n..n {
                b.quad(v(i, k), v(i + 1, k), v(i + 1, k + 1), v(i, k + 1), up);
            }
        }
        let (lo, hi) = b.pos.iter().fold((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)), |(lo, hi), v| (lo.min(Vec3::from(*v)), hi.max(Vec3::from(*v))));
        let bb = Aabb::from_min_max(lo, hi);
        let m = meshes.add(b.build());
        let e = match wv.sea {
            Some((e, _, _)) => {
                commands.entity(e).insert((Mesh3d(m), bb, at([c[0], 0.0, c[1]])));
                e
            }
            None => commands.spawn((ViewEntity, Rebased, Mesh3d(m), bb, MeshMaterial3d(mats.lake.clone()), at([c[0], 0.0, c[1]]), bevy::light::NotShadowCaster)).id(),
        };
        wv.sea = Some((e, p, load));
    }

    // (a chunk that could not be read is waited for while it is still being tried again at
    // the growing pauses, then no longer: it is asked for every `RETRY_EVERY` meanwhile)
    // (and one read under other overrides while it is read again, near and far)
    let waits = |k: ChunkKey| !wv.settled_chunk(&k) || wv.chunks.get(&k).is_some_and(earlier) && !wv.given_up(&k);
    let waiting = wanted.iter().any(|c| waits((c.i, c.j))) || !pictures.there(p) || pictures.renewing() || sim.0.world_hold || !all_cut || !w.ready_near(p);
    SETTLED.store(!waiting, Ordering::Relaxed);
    let gone = |c: &Cell| !wv.chunks.contains_key(&(c.i, c.j)) && wv.given_up(&(c.i, c.j));
    let lacking = wanted.iter().any(gone) || w.lost(p, load, 1).is_some();
    LACKING.store(lacking, Ordering::Relaxed);
    let now = time.elapsed_secs_f64();
    if now - wv.last_log > 10.0 {
        wv.last_log = now;
        info!(
            "world view: {} chunks shown ({} triangles), {} waiting; {} mid and {} far objects; {} tiles in memory",
            wv.chunks.len(),
            wv.chunks.values().map(|c| c.tris).sum::<usize>(),
            wv.pending.len() + wv.ready.len(),
            wv.mids.len(),
            wv.fars.len(),
            w.terrain.loaded().len()
        );
    }
}

#[cfg(test)]
#[path = "world_low_tests.rs"]
mod low_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// The setts' group of a brick's picture is drawn with the scenes' one material of the
    /// setts, the pattern on it, and still is when the quality changes.
    #[test]
    fn the_setts_group_has_the_setts_material() {
        use crate::quality::Preset;
        let (mut materials, mut images) = (Assets::<StandardMaterial>::default(), Assets::<Image>::default());
        let mut look = crate::setts_view::Look::default();
        let made = look.handle(Preset::Low, &mut materials, &mut images);
        let mats = Mats::new(&mut materials, made, &mut images);
        for preset in [Preset::Low, Preset::High] {
            let now = look.handle(preset, &mut materials, &mut images);
            assert_eq!(mats.of(crate::road_view::LAYER_SETTS), now, "{preset:?}");
            assert!(materials.get(&now).unwrap().base_color_texture.is_some());
        }
        assert_eq!(mats.of(0), mats.ground);
    }

    /// A chunk cut in bricks stands at its own middle, as a whole one does: the engine
    /// measures how far a mesh has faded out from where its entity stands, and from a corner
    /// 450 m away houses beside the car were drawn half gone.
    #[test]
    fn a_cut_chunk_stands_at_its_middle() {
        let b = Pictures::open_uncached(crate::world_folders::country()).unwrap();
        let (f, qa) = (m7_open_format::frame_of(crate::made::cell()), crate::made::middle(crate::made::cell()));
        for (dx, dz) in [(0.0, 0.0), (150.0, 0.0), (0.0, 150.0), (-150.0, -150.0)] {
            let c = f.cell(qa[0] + dx, qa[1] + dz, crate::world_bricks::CHUNK_LEVEL);
            let bb = f.bbox(c);
            let (_, _, at, parts) = cut_read(&b, c, crate::world_bake::build_origin(&f, c), (crate::quality::Preset::Low, 0));
            let parts = parts.unwrap();
            assert!(!parts.is_empty());
            for (a, lo, hi) in [(at[0], bb[0], bb[1]), (at[2], bb[2], bb[3])] {
                assert!((a - 0.5 * (lo + hi)).abs() <= 32.0, "{a} in {lo} to {hi}");
            }
            // (its triangles are where they were: inside the chunk, but for what leans over)
            use bevy::camera::primitives::MeshAabb;
            for (_, _, m, _) in &parts {
                let Some(b) = m.get_aabb() else { continue };
                let (x, z) = (at[0] + b.center.x as f64, at[2] + b.center.z as f64);
                assert!(x > bb[0] - 20.0 && x < bb[1] + 20.0 && z > bb[2] - 20.0 && z < bb[3] + 20.0, "{x} {z} in {bb:?}");
            }
        }
    }

    /// Houses and trees high above the sea are drawn as far as those by the shore: the engine fades a mesh by how far the
    /// camera is from where its entity stands, so a chunk stands near its own ground. Stood at sea level, the houses of a
    /// village 1,400 m up were all gone and only their shadows were left. Whole and in bricks, and what is drawn is where
    /// it was, its guard rails also when they are made again (`rails_view`).
    #[test]
    fn a_high_chunk_fades_from_its_own_ground() {
        use crate::quality::Preset;
        use m7_open_format::{Nodes, Top, NODE, NONE};
        use m7_osm_format::Line;
        const UP: i32 = 1600;
        let m = crate::made::middle(crate::made::cell());
        let set = |name: &str, up: i32| {
            let (mut map, mut ground) = crate::made::country_records();
            let raise = |n: &mut Nodes| n.v.iter_mut().filter(|v| **v != NONE).for_each(|v| *v += 100 * up);
            [&mut ground.nodes, &mut ground.posts, &mut ground.flat].into_iter().for_each(raise);
            let node = m.map(|v| (v / NODE) as i64);
            ground.tops = (-3..=3).map(|i| Top { k: node[1] + 15, i: node[0] + 12 * i, dm: 60, low: false }).collect();
            map.houses = vec![Line { id: 7, pts: [[20.0, -34.0], [20.0, -24.0], [32.0, -24.0], [32.0, -34.0]].map(|d| [0, 1].map(|k| ((m[k] + d[k]) * 100.0).round() as i32)).to_vec(), ..Default::default() }];
            crate::world_folders::set_of(name, map, ground)
        };
        let corners = |m: &Mesh| match m.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) => p.clone(),
            _ => panic!("a mesh without corners"),
        };
        let mut groups = BTreeSet::new();
        let mut rails = 0;
        for (name, up) in [("low-chunks", 0), ("high-chunks", UP)] {
            let root = set(name, up);
            let b = Pictures::open_uncached(&root).unwrap();
            let f = b.frame;
            let full = b.full(crate::made::cell()).unwrap();
            let layout = crate::layout::Layout::road(&full.scene);
            for dx in [-700.0, 0.0, 340.0, 700.0] {
                let c = f.cell(m[0] + dx, m[1], crate::world_bricks::CHUNK_LEVEL);
                let origin = crate::world_bake::build_origin(&f, c);
                // (no farther from its entity than the fade allows for, by a camera 60 m over it)
                let mut fades = |at: [f64; 3], group: u8, p: &[[f32; 3]]| {
                    let (lo, hi) = p.iter().fold((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)), |(lo, hi), v| (lo.min(Vec3::from(*v)), hi.max(Vec3::from(*v))));
                    let far = (0.5 * (lo + hi) + Vec3::Y * 60.0).length();
                    for r in [Preset::Low, Preset::Medium, Preset::High].iter().filter_map(|q| q.range(group)) {
                        groups.insert(group);
                        assert!(far < r + 180.0, "{name}: group {group}, drawn to {r} m, is {far:.0} m from {at:?}");
                    }
                };
                for kind in [Kind::ChunkFull, Kind::ChunkLow] {
                    let mut was = b.chunk(c, kind).unwrap();
                    drawn_out(&b, &mut was, origin);
                    let (at, whole) = whole_read(&b, b.chunk(c, kind).unwrap(), origin, "");
                    assert_eq!(whole.len(), was.parts.len());
                    for ((group, mesh, ..), old) in whole.iter().zip(&was.parts) {
                        let p = corners(mesh);
                        fades(at, *group, &p);
                        assert_eq!(p.len(), old.pos.len());
                        for (p, q) in p.iter().zip(&old.pos) {
                            let y = was.reference[1] + q[1] as f64;
                            assert!((at[1] + p[1] as f64 - y).abs() < 1e-4, "{name}: drawn at {}, not {y}", at[1] + p[1] as f64);
                        }
                        if *group == crate::road_view::LAYER_RAILS {
                            let of = crate::rails_view::Ground::cell(&f, c, at);
                            let changes = crate::changes::Changes::default();
                            let again = of.mesh(&of.linked_from(&full.scene.rails, &layout), (&changes, crate::changes::At::Now)).0;
                            let most = |p: &[[f32; 3]]| p.iter().map(|v| v[1]).fold(f32::NEG_INFINITY, f32::max);
                            assert!((most(&corners(&again)) - most(&p)).abs() < 1e-3, "{name}: the rails made again are as high");
                            rails += 1;
                        }
                    }
                }
                let (_, _, at, parts) = cut_read(&b, c, origin, (Preset::Low, 0));
                assert_eq!(super::at(at).translation.y as f64, at[1], "its entity stands there");
                // (the heights of all its corners but the rails', which it leaves out, in order: its meshes are merged)
                let mut cut: Vec<f64> = Vec::new();
                for (_, group, mesh, _) in &parts.unwrap() {
                    let p = corners(mesh);
                    fades(at, *group, &p);
                    cut.extend(p.iter().map(|v| at[1] + v[1] as f64));
                }
                let mut was: Vec<f64> = Vec::new();
                for mut o in b.cut(c).unwrap().into_iter().flat_map(|p| p.1) {
                    drawn_out(&b, &mut o, origin);
                    let others = o.parts.iter().filter(|p| p.group != crate::road_view::LAYER_RAILS);
                    was.extend(others.flat_map(|p| &p.pos).map(|v| o.reference[1] + v[1] as f64));
                }
                [&mut cut, &mut was].into_iter().for_each(|v| v.sort_by(f64::total_cmp));
                assert!(cut.len() == was.len() && cut.iter().zip(&was).all(|(a, b)| (a - b).abs() < 1e-4), "{name}: in bricks as high as its pictures");
            }
            std::fs::remove_dir_all(root).unwrap();
        }
        let of = [3, crate::scenery_view::LAYER_BUILDINGS];
        assert!(of.iter().all(|g| groups.contains(g)) && rails > 0, "trees and houses in {groups:?}, {rails} meshes of rails");
    }

    /// The trees of a brick are drawn from the models its set has, in a whole chunk and in one cut in
    /// bricks, at either detail; those of the same bricks without overrides from code.
    #[test]
    fn a_bricks_trees_are_drawn_from_its_sets_models() {
        use crate::overrides::tests::{round_model, wooded};
        let sets = ["models-with", "models-without"].map(wooded);
        // (a colour nothing else has: no green in it, whatever the shade)
        round_model(&sets[0], [0.8, 0.0, 0.8, 1.0]);
        let [with, without] = sets.each_ref().map(|s| Pictures::open_uncached(s).unwrap());
        let ours = |m: &Mesh| match m.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(bevy::mesh::VertexAttributeValues::Float32x4(c)) => c.iter().filter(|c| c[0] > 0.3 && c[1] == 0.0 && c[0] == c[2]).count() / 3,
            _ => panic!("a mesh without colours"),
        };
        let f = with.frame;
        let q = crate::made::middle(crate::made::cell());
        let c = f.cell(q[0], q[1], crate::world_bricks::CHUNK_LEVEL);
        let origin = crate::world_bake::build_origin(&f, c);
        for (kind, each) in [(Kind::ChunkFull, 30), (Kind::ChunkLow, 5)] {
            let o = with.chunk(c, kind).unwrap();
            let trees = o.calls.iter().filter(|c| matches!(crate::road_view::Call::from_words(c.kind, &c.words), Some(crate::road_view::Call::Tree { tr, .. }) if tr.kind == 0)).count();
            assert!(trees > 0, "no round tree in the chunk");
            let count = |b: &Pictures| whole_read(b, b.chunk(c, kind).unwrap(), origin, "").1.iter().map(|m| ours(&m.1)).sum::<usize>();
            assert_eq!((count(&with), count(&without)), (each * trees, 0), "{}", kind.name());
        }
        let cut = |b: &Pictures| cut_read(b, c, origin, (crate::quality::Preset::Low, 0)).3.unwrap().iter().map(|p| ours(&p.2)).sum::<usize>();
        assert!(cut(&with) > 0 && cut(&without) == 0);
        sets.iter().for_each(|s| std::fs::remove_dir_all(s).unwrap());
    }

    /// A chunk that failed every try again is settled, as for the world's settled check
    /// so for the ground a paused game waits for (`there`): one being tried still is not.
    #[test]
    fn a_chunk_given_up_is_waited_for_no_longer() {
        let mut wv = WorldView::default();
        let (shown, trying, lost) = ((1, 1), (2, 2), (3, 3));
        wv.chunks.insert(shown, Shown { entities: Vec::new(), tris: 0, of: 0 });
        let tries = crate::world_store::RETRY_WAITS.len() as u32;
        wv.failed.insert(trying, (tries, 0.0));
        wv.failed.insert(lost, (tries + 1, 0.0));
        assert!(wv.settled_chunk(&shown));
        assert!(!wv.settled_chunk(&trying), "still tried again");
        assert!(wv.settled_chunk(&lost), "given up");
        assert!(!wv.settled_chunk(&(4, 4)), "never asked");
    }

    /// What the views of the bricks and of their landmarks need to be shown.
    fn seen(w: &mut World, sim: crate::sim::Sim) {
        w.insert_resource(crate::SimRes(sim));
        w.init_resource::<Time>();
        w.init_resource::<Time<Real>>();
        w.init_resource::<WorldView>();
        w.init_resource::<crate::landmarks_view::LandmarksView>();
        w.init_resource::<Assets<Mesh>>();
        w.init_resource::<Assets<StandardMaterial>>();
        w.init_resource::<Assets<Image>>();
        w.init_resource::<crate::setts_view::Look>();
        w.init_resource::<crate::replay::Rewind>();
    }

    /// How long a saved colour takes to show, near and far: printed, on a quiet machine, at Arco in a set of bricks at
    /// `M7_LOOK_SET` whose folder `overrides/` may be written to (`ours/busa.ron` is changed and put back).
    #[test]
    #[ignore = "a timing: reads and changes a set of bricks: M7_LOOK_SET"]
    fn how_long_a_saved_colour_takes() {
        use crate::quality::Preset;
        let root = std::path::PathBuf::from(std::env::var("M7_LOOK_SET").expect("M7_LOOK_SET"));
        let file = root.join("overrides/ours/busa.ron");
        let first = std::fs::read_to_string(&file).unwrap();
        for (preset, rgb) in [(Preset::Low, "BEBCB5"), (Preset::High, "BEBCB6")] {
            let _back = crate::quality::here(preset);
            let mut w = World::new();
            let mut sim = crate::road_bricks_tests::in_world(&root, None);
            sim.place(0, "arco").unwrap();
            crate::lot_brick::tests::settle(&mut sim);
            let world = sim.world.clone().unwrap();
            let p = sim.ground_place();
            let mut layout = world.layout();
            seen(&mut w, sim);
            let mut frame = |w: &mut World| {
                world.pump(p, &mut layout);
                w.run_system_cached(show).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(2));
            };
            // The seconds until each of these is so: the chunk under the car, those within 200 m, all near ones with their
            // bricks, and what is seen from far.
            let mut until = |w: &mut World, t0: Instant| -> [f64; 4] {
                let mut at = [f64::NAN; 4];
                while at.iter().any(|t| t.is_nan()) {
                    assert!(t0.elapsed().as_secs() < 600);
                    frame(w);
                    let wv = w.resource::<WorldView>();
                    let now = wv.gen.map_or(0, |g| g.2);
                    let within = |r: f64| wv.chunks.iter().filter(|c| crate::world_store::dist_to(&world.frame, Cell { face: world.face, level: crate::world_bricks::CHUNK_LEVEL, i: c.0 .0, j: c.0 .1 }, p) <= r).all(|c| c.1.of == now);
                    let idle = wv.pending.is_empty() && wv.ready.is_empty() && wv.cuts.values().all(|c| c.done(wv.cuts_asked));
                    let is = [within(0.0), within(200.0), within(1e4) && idle, !wv.renewing()];
                    for (t, _) in at.iter_mut().zip(is).filter(|(t, is)| *is && t.is_nan()) {
                        *t = t0.elapsed().as_secs_f64();
                    }
                }
                at
            };
            until(&mut w, Instant::now());
            // (the first frames have nothing to wait for: until all that is wanted is there)
            while !settled() {
                until(&mut w, Instant::now());
            }
            std::fs::write(&file, first.replace("BEBCB4", rgb)).unwrap();
            let t0 = Instant::now();
            assert_eq!(crate::overrides::look_again(&root), Ok(true));
            let read = t0.elapsed().as_secs_f64();
            let [under, round, near, far] = until(&mut w, t0);
            println!("{preset:?}: read again in {:.1} ms; the ground under the car after {under:.1} s, within 200 m after {round:.1} s, all of the near ground ({} chunks) after {near:.1} s, the far view after {far:.1} s", read * 1e3, w.resource::<WorldView>().shown());
        }
        std::fs::write(&file, first).unwrap();
    }

    /// A landmark seen from far is drawn once wherever the car is: in the middle view's ground while its chunk is not shown, on
    /// its own while it is, and never both or neither, also while the car comes to it.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_landmark_is_drawn_once_at_every_distance() {
        use bevy::mesh::VertexAttributeValues;
        const WAIT_S: u64 = 120;
        let _back = crate::quality::here(crate::quality::Preset::Low);
        let d = [760.0, 160.0];
        let root = crate::landmarks::tests::country_with_mill("once", d, "Ground, shown: Always", &[]);
        let mut w = World::new();
        let mut sim = crate::road_bricks_tests::in_world(&root, None);
        let village = |k: usize| crate::world_folders::VILLAGES[k].to_lowercase();
        sim.place(0, &village(0)).unwrap();
        crate::lot_brick::tests::settle(&mut sim);
        let world = sim.world.clone().unwrap();
        let mut layout = world.layout();
        let m = crate::made::middle(crate::made::cell());
        let foot = [m[0] + d[0], m[1] + d[1]];
        seen(&mut w, sim);
        let frame = |w: &mut World, layout: &mut crate::layout::Layout| {
            let p = w.resource::<crate::SimRes>().0.ground_place();
            world.pump(p, layout);
            w.run_system_cached(show).unwrap();
            w.run_system_cached(crate::landmarks_view::show).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        // How often it is drawn on its own, and in the ground: its top, 9 m over its foot, the earth's curve taken off.
        let drawn = |w: &mut World| -> [usize; 2] {
            let own = w.query_filtered::<Entity, With<crate::landmarks_view::LandmarkEntity>>().iter(w).count();
            let mids: Vec<(Entity, [f64; 3])> = w.resource::<WorldView>().mids.values().map(|m| (m.entity, m.of.reference)).collect();
            let tops = |(e, r): &(Entity, [f64; 3])| {
                let Some(VertexAttributeValues::Float32x3(p)) = w.get::<Mesh3d>(*e).and_then(|m| w.resource::<Assets<Mesh>>().get(&m.0)).and_then(|m| m.attribute(Mesh::ATTRIBUTE_POSITION)) else { return 0 };
                p.iter().filter(|p| (p[0] as f64 + r[0] - foot[0]).hypot(p[2] as f64 + r[2] - foot[1]) < 3.0 && p[1] > 38.0).count()
            };
            [own, usize::from(mids.iter().map(tops).sum::<usize>() > 0)]
        };
        let t0 = Instant::now();
        while drawn(&mut w) != [0, 1] {
            frame(&mut w, &mut layout);
            assert!(t0.elapsed().as_secs() < WAIT_S, "not seen from far: {:?}", drawn(&mut w));
        }
        assert!(!w.resource::<WorldView>().renewing());
        w.resource_mut::<crate::SimRes>().0.place(0, &village(1)).unwrap();
        let (t0, mut frames) = (Instant::now(), 0);
        loop {
            frame(&mut w, &mut layout);
            frames += 1;
            let n = drawn(&mut w);
            assert_eq!(n[0] + n[1], 1, "{n:?} in frame {frames}");
            if n == [1, 0] {
                break;
            }
            w.resource_mut::<crate::SimRes>().0.advance(0.0, &Default::default());
            assert!(t0.elapsed().as_secs() < WAIT_S, "not near");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Another colour saved while the car stands still: the near ground, whole and in bricks, the middle and the far view have
    /// it, and in no frame between is anything gone that was shown: each is replaced when the new one is there. A landmark,
    /// which is shown with its chunk, stays too, the same one. And what takes another's place says which parked cars it
    /// holds, as that did: one that was pushed away is taken out of it by that (`pushed_view`).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_saved_colour_shows_near_and_far_with_the_car_standing_still() {
        use crate::overrides_watch::{watch, Watch};
        use crate::brick_pictures::area_look_tests::{all_of, put};
        use bevy::mesh::VertexAttributeValues;
        const WAIT_S: u64 = 120;
        // (`low`, whose chunks near the car are cut in bricks)
        let _back = crate::quality::here(crate::quality::Preset::Low);
        let (map, ground) = crate::parking::tests::village();
        let mut map = crate::world_folders::with_villages(map);
        // (the first place in the streets where cars are parked, the landmark beside them)
        let m = crate::made::middle(crate::made::cell());
        map.places[0].at = [m[0] - 260.0, m[1]].map(|v| (v * 100.0).round() as i32);
        let root = crate::world_folders::set_of("look-shown", map, ground);
        crate::landmarks::tests::put_mill(&root, [-340.0, 40.0], "Ground", &[]);
        put(&root, "all.ron", &all_of("FF0000"));
        let mut w = World::new();
        let mut sim = crate::road_bricks_tests::in_world(&root, None);
        sim.place(0, &crate::world_folders::VILLAGES[0].to_lowercase()).unwrap();
        crate::lot_brick::tests::settle(&mut sim);
        let world = sim.world.clone().unwrap();
        let p = sim.ground_place();
        let mut layout = world.layout();
        seen(&mut w, sim);
        w.init_resource::<Watch>();
        let mut frame = |w: &mut World| {
            world.pump(p, &mut layout);
            w.run_system_cached(show).unwrap();
            w.run_system_cached(crate::landmarks_view::show).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        // Whether all is shown that is to be, and nothing more is being built.
        let all_there = |w: &World| {
            let wv = w.resource::<WorldView>();
            let now = wv.gen.map_or(0, |g| g.2);
            let near = !wv.cuts.is_empty() && wv.cuts.values().all(|c| c.done(wv.cuts_asked));
            near && wv.pending.is_empty() && wv.ready.is_empty() && wv.chunks.values().all(|c| c.of == now)
        };
        let until = |w: &mut World, frame: &mut dyn FnMut(&mut World), what: &str, done: &dyn Fn(&mut World) -> bool| {
            let t0 = std::time::Instant::now();
            loop {
                frame(w);
                if done(w) {
                    return;
                }
                assert!(t0.elapsed().as_secs() < WAIT_S, "{what}");
            }
        };
        // (corners in a shade of red alone, and of blue alone, of an entity that is shown)
        let tones = |w: &World, e: Entity| -> [usize; 2] {
            let Some(m) = w.get::<Mesh3d>(e) else { return [0; 2] };
            let mesh = w.resource::<Assets<Mesh>>().get(&m.0).expect("its mesh");
            let Some(VertexAttributeValues::Float32x4(c)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else { return [0; 2] };
            [0, 2].map(|k| c.iter().filter(|c| c[k] > 0.8 && (0..3).all(|j| j == k || c[j] == 0.0)).count())
        };
        // Everything shown, by what it is: its entities.
        let shown = |w: &World| -> BTreeMap<String, Vec<Entity>> {
            let wv = w.resource::<WorldView>();
            let mut out = BTreeMap::new();
            for (k, c) in &wv.chunks {
                out.insert(format!("chunk {k:?}"), c.entities.clone());
            }
            for (k, c) in &wv.cuts {
                if let Some((cut, _)) = c.shown.as_ref().filter(|c| c.0.shown) {
                    out.insert(format!("bricks of {k:?}"), cut.parts.iter().map(|p| p.0).collect());
                }
            }
            for (k, m) in &wv.mids {
                out.insert(format!("mid {k:?}"), vec![m.entity]);
            }
            for (k, f) in &wv.fars {
                out.insert(format!("far {k:?}"), f.ground.into_iter().chain(f.lakes).collect());
            }
            out
        };
        // The parked cars in each of them.
        let cars = |w: &World| -> BTreeMap<String, Vec<String>> {
            let of = |es: &[Entity]| {
                let mut all: Vec<String> = es.iter().filter_map(|e| w.get::<Holds>(*e)).flat_map(|h| &h.0).map(|h| format!("{h:?}")).collect();
                all.sort();
                all
            };
            shown(w).iter().map(|(k, es)| (k.clone(), of(es))).filter(|c| !c.1.is_empty()).collect()
        };
        let mills = |w: &mut World| w.query_filtered::<Entity, With<crate::landmarks_view::LandmarkEntity>>().iter(w).collect::<Vec<_>>();
        until(&mut w, &mut frame, "the first colour is not all shown", &|w| all_there(w));
        let (before, mill, parked) = (shown(&w), mills(&mut w), cars(&w));
        assert!(["chunk", "bricks"].iter().all(|k| parked.keys().any(|n| n.starts_with(k))), "{:?}", parked.keys());
        assert_eq!(mill.len(), 1);
        assert!(["chunk", "bricks", "mid", "far"].iter().all(|k| before.keys().any(|n| n.starts_with(k))), "{:?}", before.keys());
        let entities = |w: &mut World| w.query_filtered::<Entity, With<ViewEntity>>().iter(w).count();
        let count = entities(&mut w);
        let total = |w: &World| shown(w).values().flatten().map(|e| tones(w, *e)).fold([0; 2], |s, n| [s[0] + n[0], s[1] + n[1]]);
        let [red, blue] = total(&w);
        assert!(red > 10_000 && blue == 0, "{red} and {blue}");

        put(&root, "all.ron", &all_of("0000FF"));
        w.resource_mut::<Time<Real>>().update_with_duration(std::time::Duration::from_millis(1100));
        let old = crate::overrides::generation();
        w.run_system_cached(watch).unwrap();
        assert!(crate::overrides::generation() > old, "the watch did not take it in");
        let mut frames = 0;
        let t0 = Instant::now();
        loop {
            frame(&mut w);
            frames += 1;
            let now = shown(&w);
            for (what, es) in &before {
                let there = now.get(what).unwrap_or_else(|| panic!("{what} is gone in frame {frames}"));
                assert_eq!(there.is_empty(), es.is_empty(), "{what} in frame {frames}");
                assert!(there.iter().all(|e| w.get::<Mesh3d>(*e).is_some()), "{what} has nothing to show in frame {frames}");
            }
            assert_eq!(mills(&mut w), mill, "the landmark in frame {frames}");
            if all_there(&w) && !w.resource::<WorldView>().renewing() && total(&w)[0] == 0 {
                break;
            }
            assert!(t0.elapsed().as_secs() < WAIT_S, "the second colour is not all shown: {:?}", total(&w));
        }
        println!("{frames} frames, {:.2} s", t0.elapsed().as_secs_f64());
        // (but for the corners with so little of another colour that it rounds to none beside the one and to a step beside
        // the other: `area_look_tests::one_colour_for_another_changes_nothing_else` holds every one)
        let blue = total(&w)[1];
        assert!(blue.abs_diff(red) * 1000 < red, "{red} and {blue}");
        assert_eq!(entities(&mut w), count, "entities left over");
        assert!(cars(&w) == parked, "other parked cars than before in what took the place");
        std::fs::remove_dir_all(root).unwrap();
    }
}
