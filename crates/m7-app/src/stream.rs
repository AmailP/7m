//! Streaming of a road scene's meshes around the car, and its far field.
//!
//! The scene is cut into `CHUNK` (256 m) squares. Chunks whose square comes within `LOAD`
//! of the car are built on worker threads (all the scene's generators, filtered to the
//! chunk) and spawned at most `SPAWN_PER_FRAME` per frame; chunks beyond `UNLOAD` are
//! dropped (hysteresis between the two radii, so a car driving along a chunk edge does
//! not make them flicker). Requests go out nearest first, measured from a point `LEAD`
//! seconds ahead of the car (so at speed the chunks ahead come before those behind).
//! Vertices are chunk-relative and every entity sits at (chunk corner - render origin),
//! see `origin`.
//!
//! The far field (everything past the loaded chunks, out to the panorama's 32 km reach)
//! is one mesh rebuilt on a worker when the set of loaded chunks changes: 64 m cells
//! within ±5 km of the car, 256 m cells beyond, with the loaded chunks cut out exactly
//! (all cells are aligned to the chunk grid; only inside `road_view::near_extent`, where
//! a chunk's terrain covers its whole square), heights from the scene's terrain where it
//! has some (the lidar) and the baked panorama elsewhere, lowered for the earth's
//! curvature (radius 6371 km / (1 - 0.13) for refraction) seen from the build centre.
//!
//! The seam is watertight by construction: a far cell next to a cut-out chunk takes, along
//! that edge, exactly the chunk terrain's edge vertices (same positions, same height
//! function `road_view::terrain_y`, same f32 rounding), fanned from the cell's centre, so
//! there is no T-junction and no height step; a 20 m skirt hangs under the edge besides.
//! Far vertex colours use the near terrain's palette (`road_view::ground_colour` of the
//! blended land cover), averaged over each vertex's footprint and interpolated across the
//! cells (not one flat colour per cell). A newly built chunk is shown, and an unloaded
//! chunk removed, only together with the far mesh that has the matching hole, so near and
//! far never overlap and never leave a gap (`Plan`).

use crate::meshes::MeshBuilder;
use crate::origin::Rebased;
use crate::place::Place;
use crate::road_view::{self, CHUNK};
use crate::scene::RoadScene;
use crate::world::WorldEntity;
use bevy::prelude::*;
use std::collections::{BTreeSet, HashMap};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Chunks within this distance of the car are loaded [m].
pub const LOAD: f64 = 900.0;
/// ... and dropped beyond this one [m].
pub const UNLOAD: f64 = 1150.0;
/// Requests are ordered by distance from where the car will be this far ahead [s]
/// (capped at `LEAD_MAX` m).
pub const LEAD: f64 = 4.0;
pub const LEAD_MAX: f64 = 400.0;
pub const SPAWN_PER_FRAME: usize = 3;
/// Triangles of chunk meshes spawned (uploaded) per frame at most, beyond the first chunk.
pub const SPAWN_TRIS: usize = 100_000;
pub const MAX_JOBS: usize = 6;
pub const WORKERS: usize = 3;
const INNER: f64 = 5120.0;
const INNER_CELL: f64 = 64.0;
const OUTER: f64 = 32768.0;
const OUTER_CELL: f64 = 256.0;
const EARTH_R: f64 = 6_371_000.0 / (1.0 - 0.13);
/// Skirt under the far field's edges along a cut-out [m].
const SEAM_SKIRT: f32 = 20.0;

pub type Key = (i32, i32);

#[cfg(target_arch = "wasm32")]
#[path = "stream_web.rs"]
pub(crate) mod web;

/// `--bench-off detail`: spawn only the terrain and the road layers (cost ranking).
/// Streaming events for `--bench`'s frame trace (counted up, read and reset by the bench):
/// chunk meshes spawned, their triangles, far meshes swapped in, chunk entities shown.
pub static EVENTS: [std::sync::atomic::AtomicU64; 4] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// Counted up on every spawn or far-mesh swap (the governor leaves those frames out).
pub static ACTIVITY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn event(i: usize, n: u64) {
    EVENTS[i].fetch_add(n, std::sync::atomic::Ordering::Relaxed);
    ACTIVITY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

pub static SKIP_DETAIL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

enum Job {
    Chunk {
        gen: u32,
        key: Key,
        /// In the mid detail (`place::Detail`), or the near one.
        mid: bool,
        road: Arc<RoadScene>,
        sh: Arc<road_view::Shared>,
    },
    /// The chunk cut in bricks (`road_view::cut_places`), for the views near it.
    Cut {
        gen: u32,
        key: Key,
        preset: crate::quality::Preset,
        /// Its bricks built so far: the near ones, then the mid ones.
        made: Vec<road_view::Bricks>,
        road: Arc<RoadScene>,
        sh: Arc<road_view::Shared>,
    },
    Far {
        gen: u32,
        id: u32,
        mid: bool,
        centre: [f64; 2],
        holes: BTreeSet<Key>,
        road: Arc<RoadScene>,
        sh: Arc<road_view::Shared>,
    },
}

enum Done {
    Chunk {
        gen: u32,
        key: Key,
        meshes: Vec<(u8, Mesh, usize)>,
        ms: f64,
    },
    Cut {
        gen: u32,
        key: Key,
        parts: Vec<(Place, u8, Mesh, usize)>,
    },
    Far {
        gen: u32,
        id: u32,
        mesh: Mesh,
        tris: usize,
        ms: f64,
    },
}

impl Job {
    /// The job's work, on a worker thread.
    #[cfg(not(target_arch = "wasm32"))]
    fn run(self) -> Done {
        let mut job = self;
        loop {
            match job.step() {
                Ok(done) => return done,
                Err(rest) => job = rest,
            }
        }
    }

    /// A part of it, and the rest of the job if there is one: cutting a chunk takes three (in
    /// the browser they run between frames).
    fn step(self) -> Result<Done, Job> {
        let t0 = bevy::platform::time::Instant::now();
        let ms = || t0.elapsed().as_secs_f64() * 1e3;
        match self {
            Job::Chunk { gen, key, mid, road, sh } => {
                let meshes = road_view::with_low(mid, || merge_groups(road_view::build_chunk(&road, &sh, key)));
                Ok(Done::Chunk { gen, key, meshes, ms: ms() })
            }
            Job::Cut { gen, key, preset, mut made, road, sh } if made.len() < 2 => {
                made.push(road_view::chunk_bricks(&road, &sh, key, !made.is_empty()));
                Err(Job::Cut { gen, key, preset, made, road, sh })
            }
            Job::Cut { gen, key, preset, mut made, road, .. } => {
                let town = crate::scene::town_look(&road.scene);
                let (mid, near) = (made.pop().unwrap(), made.pop().unwrap());
                let parts = road_view::cut_places(&road, key, near, mid).into_iter().flat_map(|(p, l)| merge_place(&p, l, preset, town).into_iter().map(move |(g, m, n)| (p.clone(), g, m, n))).collect();
                Ok(Done::Cut { gen, key, parts })
            }
            Job::Far { gen, id, mid, centre, holes, road, sh } => {
                let (mesh, tris) = road_view::with_low(mid, || far_mesh(&road, &sh, centre, &holes));
                Ok(Done::Far { gen, id, mesh, tris, ms: ms() })
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// The streaming decisions (no Bevy, no threads: the system below and the tests drive it)

/// A chunk known to the plan: spawned (hidden until `shown`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChunkFlags {
    /// Shown (the far mesh has its hole).
    pub shown: bool,
    /// Beyond UNLOAD: goes with the next far mesh.
    pub leaving: bool,
}

/// A far mesh to build.
#[derive(Clone, Debug, PartialEq)]
pub struct FarJob {
    pub id: u32,
    pub centre: [f64; 2],
    pub holes: BTreeSet<Key>,
}

/// What a finished far mesh changes: it replaces the shown one; `show` chunks become
/// visible, `drop` chunks are despawned.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FarSwap {
    pub centre: [f64; 2],
    pub show: Vec<Key>,
    pub drop: Vec<Key>,
}

/// Bookkeeping of which chunks are wanted, in flight, built, spawned and shown, and of
/// the far mesh's holes. Invariant (checked by the tests): the shown chunks are exactly
/// the holes of the far mesh on screen.
pub struct Plan {
    /// Requested, not back yet.
    pub pending: BTreeSet<Key>,
    /// Built, waiting to be spawned (oldest first).
    pub ready: Vec<Key>,
    pub chunks: HashMap<Key, ChunkFlags>,
    far_pending: Option<FarJob>,
    /// Holes and centre of the far mesh on screen.
    pub far_built: Option<(BTreeSet<Key>, [f64; 2])>,
    far_id: u32,
    /// Load and unload radii [m] (`LOAD`, `UNLOAD` unless the quality says otherwise).
    pub load: f64,
    pub unload: f64,
}

impl Default for Plan {
    fn default() -> Plan {
        Plan {
            pending: BTreeSet::new(),
            ready: Vec::new(),
            chunks: HashMap::new(),
            far_pending: None,
            far_built: None,
            far_id: 0,
            load: LOAD,
            unload: UNLOAD,
        }
    }
}

impl Plan {
    /// A chunk came back from a worker; whether to keep it (it goes to `ready`).
    pub fn chunk_done(&mut self, key: Key, x: f64, z: f64) -> bool {
        self.pending.remove(&key);
        let keep = dist_to(key, x, z) <= self.unload
            && !self.chunks.contains_key(&key)
            && !self.ready.contains(&key);
        if keep {
            self.ready.push(key);
        }
        keep
    }

    /// A far mesh came back; `None` when it is stale (a newer one was requested).
    pub fn far_done(&mut self, id: u32) -> Option<FarSwap> {
        let job = self.far_pending.take()?;
        if job.id != id {
            self.far_pending = Some(job);
            return None;
        }
        let holes = job.holes;
        let drop: Vec<Key> = self
            .chunks
            .iter()
            .filter(|(k, c)| c.leaving && !holes.contains(k))
            .map(|(k, _)| *k)
            .collect();
        for k in &drop {
            self.chunks.remove(k);
        }
        let mut show = Vec::new();
        for (k, c) in self.chunks.iter_mut() {
            if holes.contains(k) && !c.shown {
                c.shown = true;
                show.push(*k);
            }
        }
        show.sort();
        self.far_built = Some((holes, job.centre));
        Some(FarSwap {
            centre: job.centre,
            show,
            drop,
        })
    }

    /// Up to `SPAWN_PER_FRAME` built chunks to spawn now (hidden).
    #[cfg(test)]
    pub fn spawn_batch(&mut self) -> Vec<Key> {
        self.spawn_batch_within(|_| 0, usize::MAX)
    }

    /// Like `spawn_batch`, but only as many (at least one) as stay within `budget` by
    /// `cost` (the triangles one frame uploads).
    pub fn spawn_batch_within(&mut self, cost: impl Fn(&Key) -> usize, budget: usize) -> Vec<Key> {
        let mut n = 0;
        let mut sum = 0usize;
        while n < self.ready.len().min(SPAWN_PER_FRAME) {
            let c = cost(&self.ready[n]);
            if n > 0 && sum.saturating_add(c) > budget {
                break;
            }
            sum = sum.saturating_add(c);
            n += 1;
        }
        let out: Vec<Key> = self.ready.drain(..n).collect();
        for k in &out {
            self.chunks.insert(*k, ChunkFlags::default());
        }
        out
    }

    /// Per frame, with the car at (x, z) moving at `vel` (x, z) [m/s]: mark leaving chunks,
    /// pick new chunk jobs (in order) and maybe a far mesh job.
    pub fn update(
        &mut self,
        grid: [f64; 4],
        x: f64,
        z: f64,
        vel: [f64; 2],
    ) -> (Vec<Key>, Option<FarJob>) {
        for (k, c) in self.chunks.iter_mut() {
            c.leaving = dist_to(*k, x, z) > self.unload;
        }
        let mut jobs = Vec::new();
        let lead = [
            (vel[0] * LEAD).clamp(-LEAD_MAX, LEAD_MAX),
            (vel[1] * LEAD).clamp(-LEAD_MAX, LEAD_MAX),
        ];
        for key in wanted_from(grid, x, z, self.load, [x + lead[0], z + lead[1]]) {
            if self.pending.len() >= MAX_JOBS {
                break;
            }
            if self.chunks.contains_key(&key)
                || self.pending.contains(&key)
                || self.ready.contains(&key)
            {
                continue;
            }
            self.pending.insert(key);
            jobs.push(key);
        }
        // Far mesh: rebuild when the cut-out set differs from the one shown (or the car
        // went far from its centre).
        let mut far = None;
        if self.far_pending.is_none() {
            let holes: BTreeSet<Key> = self
                .chunks
                .iter()
                .filter(|(_, c)| !c.leaving)
                .map(|(k, _)| *k)
                .collect();
            let centre = crate::origin::snapped(x, z);
            let stale = match &self.far_built {
                None => true,
                Some((h, c)) => {
                    *h != holes || (c[0] - centre[0]).abs().max((c[1] - centre[1]).abs()) > 2048.0
                }
            };
            // Wait for the first batch near the car before the first far mesh.
            let first_ok =
                self.far_built.is_some() || (self.pending.is_empty() && self.ready.is_empty());
            if stale && first_ok {
                self.far_id += 1;
                let job = FarJob {
                    id: self.far_id,
                    centre,
                    holes,
                };
                self.far_pending = Some(job.clone());
                far = Some(job);
            }
        }
        (jobs, far)
    }

    /// Nothing waiting: every chunk in range is built and shown with its far mesh.
    pub fn settled(&self) -> bool {
        self.pending.is_empty()
            && self.ready.is_empty()
            && self.far_pending.is_none()
            && self.chunks.values().all(|c| c.shown && !c.leaving)
            && self.far_built.is_some()
    }

    /// The chunks on screen.
    #[cfg(test)]
    pub fn shown(&self) -> BTreeSet<Key> {
        self.chunks
            .iter()
            .filter(|(_, c)| c.shown)
            .map(|(k, _)| *k)
            .collect()
    }
}

// ---------------------------------------------------------------------------------------
// Bevy side

struct Spawned {
    entities: Vec<Entity>,
    tris: usize,
    /// Its bricks, while a car is near.
    cut: Option<Cut>,
}

impl Spawned {
    fn despawn(self, commands: &mut Commands) {
        for e in self.entities.into_iter().chain(self.cut.into_iter().flat_map(|c| c.parts.into_iter().map(|p| p.0))) {
            commands.entity(e).despawn();
        }
    }
}

/// A chunk's bricks and the larger places round them, uploaded a few a frame and shown
/// together: until then the views draw the chunk whole (`choice`).
#[derive(Default)]
pub(crate) struct Cut {
    pub parts: Vec<(Entity, Place)>,
    /// Built, not uploaded yet.
    pub waiting: Vec<(Place, u8, Mesh, usize)>,
    pub shown: bool,
}

impl Cut {
    pub fn of(waiting: Vec<(Place, u8, Mesh, usize)>) -> Cut {
        Cut { waiting, ..default() }
    }

    /// Uploads parts with `spawn` while `budget` triangles last, and shows them all after the
    /// last one.
    pub fn advance(&mut self, commands: &mut Commands, budget: &mut usize, mut spawn: impl FnMut(&mut Commands, u8, Mesh, usize) -> Vec<Entity>) {
        while *budget > 0 {
            let Some((place, group, m, n)) = self.waiting.pop() else { break };
            *budget = budget.saturating_sub(n);
            self.parts.extend(spawn(commands, group, m, n).into_iter().map(|e| (e, place.clone())));
        }
        if self.waiting.is_empty() && !self.shown {
            self.shown = true;
            event(3, self.parts.len() as u64);
            for (e, p) in &self.parts {
                commands.entity(*e).insert((p.clone(), Visibility::Inherited));
            }
        }
    }
}

/// How far beyond the near detail's reach a chunk is cut in bricks [m]: 3 s at 50 m/s, to
/// build and upload them before they are wanted. An assumed figure. Dropped 100 m farther.
pub(crate) const CUT_AHEAD: f64 = 150.0;
pub(crate) const CUT_KEPT: f64 = CUT_AHEAD + 100.0;

#[derive(Default)]
pub struct Stats {
    pub chunks_built: usize,
    pub build_ms_max: f64,
    pub build_ms_sum: f64,
    pub far_ms_max: f64,
    pub far_tris: usize,
    pub frame_ms_max: f64,
    pub frames: u64,
}

#[derive(Resource)]
pub struct Streamer {
    gen: u32,
    road: Option<Arc<RoadScene>>,
    shared: Option<Arc<road_view::Shared>>,
    jobs: Sender<Job>,
    done: Mutex<Receiver<Done>>,
    plan: Plan,
    built: HashMap<Key, Vec<(u8, Mesh, usize)>>,
    spawned: HashMap<Key, Spawned>,
    /// Chunks being cut in bricks, and whether all wanted are.
    cutting: BTreeSet<Key>,
    all_cut: bool,
    /// The level the bricks are cut for, and how often that changed (a job's answer to an
    /// older question is dropped): what shares a mesh follows its ranges and shadow rules.
    cut_for: (crate::quality::Preset, u32),
    far: Option<Entity>,
    mat: Option<Handle<StandardMaterial>>,
    /// The setts' material (`road_view::LAYER_SETTS`), which follows the quality.
    setts: crate::setts_view::Look,
    lamp: Option<Handle<StandardMaterial>>,
    /// Parked vehicles' paint and glass (`parking::LAYER_VEHICLES`, `LAYER_VEHICLE_GLASS`).
    paint: Option<Handle<StandardMaterial>>,
    glass: Option<Handle<StandardMaterial>>,
    /// The shallow-water band: vertex colours with opacity, blended over the sea plane
    /// (its gloss).
    water: Option<Handle<StandardMaterial>>,
    /// The hole detector's back-face materials (`world::hole_check`), by colour.
    back: HashMap<u8, Handle<StandardMaterial>>,
    pub stats: Stats,
    last_log: f64,
}

impl Streamer {
    /// The far field's entity, if one is drawn (`quality::apply` restyles it when the sky
    /// changes: `far_casts`).
    pub fn far_entity(&self) -> Option<Entity> {
        self.far
    }

    /// Whether the streamed scene is drawn with the town work's look (`scene::town_look`).
    pub fn town_look(&self) -> bool {
        self.road
            .as_ref()
            .is_some_and(|r| crate::scene::town_look(&r.scene))
    }

    /// Height a mark laid on the ground at (x, z), height `y` under the tyre, is drawn at:
    /// off the road (on the 2 m lattice, `SceneTerrain::natural`) the drawn terrain there
    /// where it lies lower (`road_view::drawn_surface`: coarse pieces are drawn up to their
    /// bound under the lattice); else `y`.
    pub(crate) fn mark_ground(&self, x: f64, z: f64, y: f64) -> f64 {
        let (Some(road), Some(sh)) = (self.road.as_ref(), self.shared.as_ref()) else {
            return y;
        };
        let t = road.terrain.as_ref();
        if (y - t.natural(x, z)).abs() > 1e-3 {
            return y;
        }
        y.min(road_view::drawn_surface(t, sh, x, z))
    }

    fn new() -> Streamer {
        let (jtx, jrx) = channel::<Job>();
        let (dtx, drx) = channel::<Done>();
        let jrx = Arc::new(Mutex::new(jrx));
        #[cfg(target_arch = "wasm32")]
        web::install(jrx.clone(), dtx.clone());
        #[cfg(not(target_arch = "wasm32"))]
        for _ in 0..WORKERS {
            let jrx = jrx.clone();
            let dtx = dtx.clone();
            std::thread::Builder::new()
                .name("m7-stream".into())
                .spawn(move || loop {
                    let job = { jrx.lock().unwrap().recv() };
                    let Ok(job) = job else { return };
                    if dtx.send(job.run()).is_err() {
                        return;
                    }
                })
                .expect("stream worker");
        }
        Streamer {
            gen: 0,
            road: None,
            shared: None,
            jobs: jtx,
            done: Mutex::new(drx),
            plan: Plan::default(),
            built: HashMap::new(),
            spawned: HashMap::new(),
            cutting: BTreeSet::new(),
            all_cut: false,
            cut_for: (crate::quality::current(), 0),
            far: None,
            mat: None,
            setts: Default::default(),
            lamp: None,
            paint: None,
            glass: None,
            water: None,
            back: HashMap::new(),
            stats: Stats::default(),
            last_log: 0.0,
        }
    }

    /// The entities of a chunk's mesh of draw group `group` (`n` triangles), hidden: one, and
    /// with the hole detector (`M7_HOLE_CHECK`) its back faces' too.
    fn spawn_mesh(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        images: &mut Assets<Image>,
        (key, group, m, n): (Key, u8, Mesh, usize),
        walls: Option<bevy::camera::primitives::Aabb>,
    ) -> Vec<Entity> {
        let o = crate::origin::get();
        let pos = Vec3::new((key.0 as f64 * CHUNK - o[0]) as f32, 0.0, (key.1 as f64 * CHUNK - o[1]) as f32);
        let (preset, town) = (crate::quality::current(), self.town_look());
        // (`M7_HOLE_CHECK=3` keeps every layer its own mesh, `group` is then the layer)
        let layer = group;
        let group = layer_group(layer);
        let mat = match surface(group) {
            Surface::Lamp => self.lamp.clone().unwrap(),
            Surface::Paint => self.paint.clone().unwrap(),
            Surface::Glass => self.glass.clone().unwrap(),
            Surface::Water => self.water.clone().unwrap(),
            Surface::Setts => self.setts.handle(preset, materials, images),
            Surface::Ground => self.mat.clone().unwrap(),
        };
        let shared = match (group, walls, bevy::camera::primitives::MeshAabb::get_aabb(&m)) {
            (road_view::LAYER_MINOR_EARTH, Some(w), Some(own)) => Some(walls_centred(w, own)),
            _ => None,
        };
        let mh = meshes.add(m);
        let mut out = Vec::new();
        let mut spawn = |mat, back: bool| {
            let mut e = commands.spawn((WorldEntity, Rebased, Mesh3d(mh.clone()), MeshMaterial3d(mat), Transform::from_translation(pos), Visibility::Hidden, ChunkGroup(group)));
            style_chunk_entity(&mut e, group, preset, town);
            if back {
                e.insert(bevy::light::NotShadowCaster);
            }
            if let Some(b) = shared {
                e.insert((b, bevy::camera::visibility::NoAutoAabb));
            }
            out.push(e.id());
        };
        if crate::world::hole_check() >= 2 && !two_sided_by_design(group) {
            // (the hole detector: the chunk's back faces drawn in its flag colour, with the
            // same visibility range as the chunk's own mesh: else far trees past their range
            // showed as yellow)
            let key = if crate::world::hole_check() == 3 { layer } else { 255 };
            let back = self.back.entry(key).or_insert_with(|| {
                let c = if key == 255 { crate::world::BACK_FACE } else { crate::world::layer_flag(layer) };
                // (emissive on black: the base colour would be multiplied by the vertex colours)
                materials.add(StandardMaterial {
                    base_color: Color::BLACK,
                    emissive: LinearRgba::rgb(c[0], c[1], c[2]),
                    perceptual_roughness: 1.0,
                    reflectance: 0.0,
                    fog_enabled: false,
                    cull_mode: Some(bevy::render::render_resource::Face::Front),
                    ..default()
                })
            });
            spawn(back.clone(), true);
        }
        spawn(mat, false);
        event(0, 1);
        event(1, n as u64);
        out
    }

    /// Loaded chunks (built and spawned), and the triangles they and the far field hold.
    pub fn loaded(&self) -> (usize, usize, usize) {
        (
            self.spawned.len(),
            self.spawned.values().map(|c| c.tris).sum(),
            self.stats.far_tris,
        )
    }

    /// A streamer of `road` with no chunk shown yet.
    #[cfg(test)]
    pub(crate) fn blind(road: Arc<RoadScene>) -> Self {
        Streamer { road: Some(road), ..Streamer::new() }
    }

    /// Whether the ground at (x, z) is on screen: its chunk is shown, or the scene has none
    /// there (off its grid, or no road scene).
    pub fn there(&self, x: f64, z: f64) -> bool {
        self.road.as_ref().is_none_or(|r| {
            wanted_from(grid_box(r), x, z, 0.0, [x, z])
                .iter()
                .all(|k| self.plan.chunks.get(k).is_some_and(|c| c.shown))
        })
    }

    /// Nothing waiting: every chunk in range is built and shown with its far mesh.
    pub fn settled(&self) -> bool {
        (self.road.is_none() || (self.plan.settled() && self.far.is_some() && self.all_cut)) && crate::world_view::settled()
    }
}

impl Default for Streamer {
    fn default() -> Self {
        Streamer::new()
    }
}

pub struct StreamPlugin;

impl Plugin for StreamPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Streamer>()
            .add_systems(Update, (stream, crate::rails_view::bend_rails).chain().in_set(crate::Stage::View));
    }
}

/// Distance from (x, z) to chunk `k`'s square.
pub fn dist_to(k: Key, x: f64, z: f64) -> f64 {
    let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
    let dx = (x0 - x).max(x - (x0 + CHUNK)).max(0.0);
    let dz = (z0 - z).max(z - (z0 + CHUNK)).max(0.0);
    dx.hypot(dz)
}

/// Chunks within `r` of (x, z) that overlap the scene's terrain grid, ordered by their
/// distance from `from` (then by distance from (x, z)).
pub fn wanted_from(grid: [f64; 4], x: f64, z: f64, r: f64, from: [f64; 2]) -> Vec<Key> {
    let (i0, i1) = (
        ((x - r) / CHUNK).floor() as i32,
        ((x + r) / CHUNK).floor() as i32,
    );
    let (k0, k1) = (
        ((z - r) / CHUNK).floor() as i32,
        ((z + r) / CHUNK).floor() as i32,
    );
    let mut out = Vec::new();
    for k in k0..=k1 {
        for i in i0..=i1 {
            let (cx0, cz0) = (i as f64 * CHUNK, k as f64 * CHUNK);
            if cx0 > grid[1] || cx0 + CHUNK < grid[0] || cz0 > grid[3] || cz0 + CHUNK < grid[2] {
                continue;
            }
            if dist_to((i, k), x, z) <= r {
                out.push((i, k));
            }
        }
    }
    out.sort_by(|a, b| {
        dist_to(*a, from[0], from[1])
            .total_cmp(&dist_to(*b, from[0], from[1]))
            .then(dist_to(*a, x, z).total_cmp(&dist_to(*b, x, z)))
            .then(a.cmp(b))
    });
    out
}

pub fn grid_box(road: &RoadScene) -> [f64; 4] {
    let g = road.terrain.grid();
    [g.x0, g.x_max(), g.z0, g.z_max()]
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stream(
    mut commands: Commands,
    sim: Res<crate::SimRes>,
    time: Res<Time>,
    mut st: ResMut<Streamer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut vis: Query<&mut Visibility>,
    (rewind, place): (Res<crate::telemetry::Rewind>, Option<Res<crate::view_place::ViewPlace>>),
    views: Query<&crate::views::Follows>,
) {
    let _t = crate::bench::timer(crate::bench::Slot::Stream);
    let st = &mut *st;
    // Scene change: forget everything (the world's entities were despawned already).
    // A level whose near detail has a reach has its chunks in the mid one, with bricks near
    // the cars; the others have them in the near one. A change between the two rebuilds every
    // chunk and the far field (their seams must match), like a scene change.
    let near = crate::quality::current().level().near;
    let want_gen = (sim.0.scene_gen & 0x7fff_ffff) | ((near.is_some() as u32) << 31);
    let road = sim.0.road.clone();
    let same = match (&st.road, &road) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b) && st.gen == want_gen,
        (None, None) => true,
        _ => false,
    };
    if !same {
        if st.gen & 0x7fff_ffff == sim.0.scene_gen & 0x7fff_ffff && st.road.is_some() {
            // Same scene, new resolution: the world's entities are still there.
            for (_, c) in st.spawned.drain() {
                c.despawn(&mut commands);
            }
            if let Some(e) = st.far.take() {
                commands.entity(e).despawn();
            }
        }
        st.gen = want_gen;
        st.road = road.clone();
        st.shared = road
            .as_ref()
            .map(|r| Arc::new(road_view::shared(&r.terrain, &r.scene)));
        st.plan = Plan::default();
        st.built.clear();
        st.spawned.clear();
        st.cutting.clear();
        st.cut_for.1 += 1;
        st.far = None;
        st.stats = Stats::default();
        if road.is_some() {
            // (the setts' pattern for this quality, made now rather than in front of the
            // first stone street)
            st.setts.handle(crate::quality::current(), &mut materials, &mut images);
        }
        if st.mat.is_none() {
            // One material for the chunks' terrain and the far field (the same shading
            // either side of the seam).
            st.mat = Some(materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.9,
                ..default()
            }));
            st.lamp = Some(materials.add(StandardMaterial {
                base_color: Color::WHITE,
                unlit: true,
                ..default()
            }));
            // (as `vehicles::spawn_vehicle`)
            st.paint = Some(materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.5,
                ..default()
            }));
            st.glass = Some(materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.12,
                reflectance: 0.7,
                ..default()
            }));
            st.water = Some(materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.25,
                reflectance: 0.3,
                alpha_mode: AlphaMode::Blend,
                ..default()
            }));
        }
    }
    let Some(road) = st.road.clone() else { return };
    let sh = st.shared.clone().unwrap();
    let dt = time.delta_secs_f64() * 1e3;
    if st.stats.frames > 30 {
        st.stats.frame_ms_max = st.stats.frame_ms_max.max(dt);
    }
    st.stats.frames += 1;
    // (One place streamed round, the first car's as shown, live or replayed, or a held one
    // (`view_place`): a view of a car far from it would see the far field only.)
    let ([x, _, z], v) = crate::view_place::at(place.as_deref(), &rewind, &sim.0);
    let gb = grid_box(&road);

    // Results from the workers.
    let done: Vec<Done> = st.done.lock().unwrap().try_iter().collect();
    for d in done {
        match d {
            Done::Chunk {
                gen,
                key,
                meshes: m,
                ms,
            } if gen == st.gen => {
                st.stats.chunks_built += 1;
                st.stats.build_ms_max = st.stats.build_ms_max.max(ms);
                st.stats.build_ms_sum += ms;
                if st.plan.chunk_done(key, x, z) {
                    st.built.insert(key, m);
                }
            }
            Done::Cut { gen, key, parts } if gen == st.cut_for.1 => {
                st.cutting.remove(&key);
                if let Some(c) = st.spawned.get_mut(&key) {
                    c.cut = Some(Cut::of(parts));
                }
            }
            Done::Far {
                gen,
                id,
                mesh,
                tris,
                ms,
            } if gen == st.gen => {
                let Some(swap) = st.plan.far_done(id) else {
                    continue;
                };
                st.stats.far_ms_max = st.stats.far_ms_max.max(ms);
                st.stats.far_tris = tris;
                if let Some(e) = st.far.take() {
                    commands.entity(e).despawn();
                }
                let o = crate::origin::get();
                let e = commands
                    .spawn((
                        WorldEntity,
                        Rebased,
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(st.mat.clone().unwrap()),
                        Transform::from_translation(Vec3::new(
                            (swap.centre[0] - o[0]) as f32,
                            0.0,
                            (swap.centre[1] - o[1]) as f32,
                        )),
                    ))
                    .id();
                if !far_casts(crate::sky::enabled()) {
                    commands.entity(e).insert(bevy::light::NotShadowCaster);
                }
                st.far = Some(e);
                event(2, 1);
                // Show the chunks it was cut for; drop the ones it was built without.
                for k in &swap.drop {
                    if let Some(c) = st.spawned.remove(k) {
                        c.despawn(&mut commands);
                    }
                }
                for k in &swap.show {
                    if let Some(c) = st.spawned.get(k) {
                        for &e in &c.entities {
                            if let Ok(mut v) = vis.get_mut(e) {
                                *v = Visibility::Inherited;
                                event(3, 1);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Spawn a few built chunks (hidden until their far mesh is ready).
    // (At most `SPAWN_TRIS` triangles a frame, at least one chunk: a frame that uploads
    // several village chunks at once misses the display's refresh.)
    let batch = {
        let built = &st.built;
        let cost = |k: &Key| {
            built
                .get(k)
                .map_or(0, |l| l.iter().map(|(_, _, n)| *n).sum())
        };
        st.plan.spawn_batch_within(cost, SPAWN_TRIS)
    };
    let whole = |key: Key| near.map(|_| Place::whole([key.0 as f64 * CHUNK, (key.0 + 1) as f64 * CHUNK, key.1 as f64 * CHUNK, (key.1 + 1) as f64 * CHUNK]));
    for key in batch {
        let list = st.built.remove(&key).unwrap_or_default();
        let mut c = Spawned { entities: Vec::new(), tris: 0, cut: None };
        // (the box of the walls' group, the earth behind walls with it: the strip on that
        // earth is measured for its range from the same centre, `walls_centred`)
        let walls = walls_box(&list);
        for (group, m, n) in list {
            // (the junction surfaces are ground, not detail: without them the road has holes)
            if group > 1 && layer_group(group) != crate::junction_view::LAYER_JUNCTION && SKIP_DETAIL.load(std::sync::atomic::Ordering::Relaxed) {
                continue;
            }
            let es = st.spawn_mesh(&mut commands, &mut meshes, &mut materials, &mut images, (key, group, m, n), walls);
            for e in &es {
                if group == road_view::LAYER_RAILS {
                    // (no place: drawn beside the bricks, whichever the views choose)
                    commands.entity(*e).insert(crate::rails_view::ChunkRails::new(crate::rails_view::Ground::chunk(&road, key)));
                } else if let Some(p) = whole(key) {
                    commands.entity(*e).insert(p);
                }
            }
            c.tris += n;
            c.entities.extend(es);
        }
        st.spawned.insert(key, c);
    }

    // The bricks of the chunks near a car a view follows (none while the detail groups are
    // left out: a brick's meshes hold them with its ground).
    st.all_cut = true;
    if st.cut_for.0 != crate::quality::current() {
        st.cut_for = (crate::quality::current(), st.cut_for.1 + 1);
        st.cutting.clear();
        for (e, _) in st.spawned.values_mut().filter_map(|c| c.cut.take()).flat_map(|c| c.parts) {
            commands.entity(e).despawn();
        }
    }
    if let Some(near) = near.filter(|_| !SKIP_DETAIL.load(std::sync::atomic::Ordering::Relaxed)) {
        let cars: Vec<[f64; 2]> = views.iter().filter_map(|f| crate::choice::followed(&sim.0, &rewind, f.car)).chain([[x, z]]).collect();
        let far = |k: &Key| cars.iter().map(|c| dist_to(*k, c[0], c[1])).fold(f64::INFINITY, f64::min) - near as f64;
        let mut order: Vec<(Key, f64)> = st.spawned.keys().map(|k| (*k, far(k))).collect();
        order.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        // (a quarter of a frame's upload: chunks may come in the same one)
        let mut budget = SPAWN_TRIS / 4;
        for (key, d) in order {
            let mut c = st.spawned.remove(&key).unwrap();
            match &mut c.cut {
                Some(_) if d > CUT_KEPT => {
                    for (e, _) in c.cut.take().unwrap().parts {
                        commands.entity(e).despawn();
                    }
                }
                Some(cut) => cut.advance(&mut commands, &mut budget, |commands, group, m, n| st.spawn_mesh(commands, &mut meshes, &mut materials, &mut images, (key, group, m, n), None)),
                None if d <= CUT_AHEAD && st.plan.chunks.get(&key).is_some_and(|c| c.shown) && st.cutting.len() < WORKERS && st.cutting.insert(key) => {
                    let _ = st.jobs.send(Job::Cut { gen: st.cut_for.1, key, preset: st.cut_for.0, made: Vec::new(), road: road.clone(), sh: sh.clone() });
                }
                None => {}
            }
            st.all_cut &= d > CUT_AHEAD || c.cut.as_ref().is_some_and(|c| c.shown);
            st.spawned.insert(key, c);
        }
    }

    (st.plan.load, st.plan.unload) = crate::quality::current().radii();
    let (jobs, far) = st.plan.update(gb, x, z, [v[0], v[2]]);
    for key in jobs {
        let _ = st.jobs.send(Job::Chunk {
            gen: st.gen,
            key,
            mid: near.is_some(),
            road: road.clone(),
            sh: sh.clone(),
        });
    }
    if let Some(f) = far {
        let _ = st.jobs.send(Job::Far {
            gen: st.gen,
            id: f.id,
            mid: near.is_some(),
            centre: f.centre,
            holes: f.holes,
            road: road.clone(),
            sh: sh.clone(),
        });
    }

    let now = time.elapsed_secs_f64();
    if now - st.last_log > 10.0 {
        st.last_log = now;
        let (nc, tris, far) = st.loaded();
        let at = road.terrain.nearest_on(0, x, z).map_or(f64::NAN, |o| o.0);
        info!(
            "stream: s {at:.0} m, origin {o:?}, {nc} chunks loaded ({tris} triangles) + far field {far} triangles; built {} chunks, {:.1} ms mean / {:.1} ms max; far mesh {:.1} ms max; worst frame {:.1} ms",
            st.stats.chunks_built,
            st.stats.build_ms_sum / st.stats.chunks_built.max(1) as f64,
            st.stats.build_ms_max,
            st.stats.far_ms_max,
            st.stats.frame_ms_max,
            o = crate::origin::get()
        );
    }
}

// ---------------------------------------------------------------------------------------
// Draw groups

/// The draw group of a streamed chunk entity (see `layer_group`).
#[derive(Component, Clone, Copy, Debug)]
pub struct ChunkGroup(pub u8);

/// Chunk layers drawn as one mesh: layers that share the material, the visibility range
/// and whether they cast shadows. The group is named after its first layer.
/// 0: terrain (shadow under the real sky); 7: junction surfaces and paint (no shadow; on
/// `low`, which has no shadows, drawn with the terrain in group 0, no draw of its own);
/// 12: the shallow-water band (alpha-blended over the sea plane, no shadow);
/// 1: road surfaces (shadow on `high`: bridge decks); 2: barriers, railway, structures,
/// scenery; 21: guard rails (drawn and casting as 2; made again when one is bent,
/// `rails_view`); 18: minor roads (no shadow); 19: minor roads on the earth behind
/// walls (no shadow, the walls' range); 3: trees; 4: buildings and walls;
/// 6: props; 11: lights; 15, 16: parked vehicles' bodies and glass (`parking`).
pub fn layer_group(layer: u8) -> u8 {
    use crate::{junction_view as j, road_view as r, scenery_view as sc, structures_view as st};
    match layer {
        0 => 0,
        // (the paving lies on the ground it shades: in a group of its own so that it casts
        // nothing, `chunk_casts`; on `low`, without shadows, merged with the terrain)
        j::LAYER_JUNCTION | j::LAYER_JPAINT if r::low_geometry() => 0,
        j::LAYER_JUNCTION | j::LAYER_JPAINT => j::LAYER_JUNCTION,
        1 => 1,
        2 | st::LAYER_STRUCTURES | st::LAYER_SCENERY => 2,
        sc::LAYER_BUILDINGS | sc::LAYER_WALLS => sc::LAYER_BUILDINGS,
        r::LAYER_THIN if crate::world::hole_check() < 2 => 2,
        // (`r::LAYER_RAILS`: a group of its own, the mesh `rails_view` makes again)
        other => other,
    }
}

/// Draw groups made of open panels on purpose, whose back faces the hole detector does
/// not flag: trees, palms and hillside crowns (3), props and sleepers (6), lamps (11),
/// verge tufts and delineators (13), parked vehicles and their glass (15, 16), the
/// contact wire and level crossing signs (`road_view::LAYER_THIN`), guard rails
/// (`road_view::LAYER_RAILS`).
pub fn two_sided_by_design(group: u8) -> bool {
    matches!(
        group,
        3 | 6 | 11 | 13 | 15 | 16 | crate::road_view::LAYER_THIN | crate::road_view::LAYER_RAILS
    )
}

/// One mesh per draw group (layers in a group are concatenated, triangle order kept);
/// meshes of a chunk live only in the render world (no CPU copy kept).
pub fn merge_groups(list: Vec<(u8, Mesh, usize)>) -> Vec<(u8, Mesh, usize)> {
    let mut out: Vec<(u8, Mesh, usize)> = Vec::new();
    for (layer, m, n) in list {
        let g = if crate::world::hole_check() == 3 {
            layer
        } else {
            layer_group(layer)
        };
        // (an indexed mesh only with indexed ones: `Mesh::merge` keeps the indices only
        // where both have them)
        let indexed = m.indices().is_some();
        match out
            .iter_mut()
            .find(|o| o.0 == g && o.1.indices().is_some() == indexed)
        {
            Some(o) => {
                if o.1.merge(&m).is_ok() {
                    o.2 += n;
                } else {
                    out.push((g, m, n));
                }
            }
            None => out.push((g, m, n)),
        }
    }
    for o in &mut out {
        o.1.asset_usage = bevy::asset::RenderAssetUsages::RENDER_WORLD;
    }
    out
}

/// What a draw group's material is made of (`Streamer`'s, `world_view`'s).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Surface {
    Ground,
    Lamp,
    Paint,
    Glass,
    Water,
    Setts,
}

pub(crate) fn surface(group: u8) -> Surface {
    match group {
        crate::structures_view::LAYER_LIGHTS => Surface::Lamp,
        crate::parking::LAYER_VEHICLES => Surface::Paint,
        crate::parking::LAYER_VEHICLE_GLASS => Surface::Glass,
        road_view::LAYER_WATER => Surface::Water,
        road_view::LAYER_SETTS => Surface::Setts,
        _ => Surface::Ground,
    }
}

/// The meshes of a place in a cut chunk, in as few as its rules allow: draw groups of one
/// material that cast their shadows alike under either sky and are drawn as far (a near brick
/// is never seen from its groups' ranges) are one mesh, named after its first group.
/// The guard rails are left out: a chunk has them once, beside its bricks (`rails_view`), so a
/// bend is made once whatever details the views draw the place in.
pub(crate) fn merge_place(p: &Place, list: Vec<(u8, Mesh, usize)>, preset: crate::quality::Preset, town: bool) -> Vec<(u8, Mesh, usize)> {
    let mid = p.detail == crate::place::Detail::Mid;
    // (as far from a camera as a near brick can be drawn: across it, and behind the car)
    let across = (p.area[1] - p.area[0]).hypot(p.area[3] - p.area[2]);
    let most = preset.level().near.map_or(0.0, |r| r as f64) + crate::choice::HYSTERESIS + across + 20.0;
    let kind = |g: u8| {
        let range = preset.range(g, town).filter(|r| mid || (*r as f64) < most).map(f32::to_bits);
        (surface(g), range, [false, true].map(|sky| chunk_casts(g, preset, sky)))
    };
    let mut out: Vec<(u8, Mesh, usize)> = Vec::new();
    for (g, m, n) in road_view::with_low(mid, || merge_groups(list)) {
        if g == road_view::LAYER_RAILS {
            continue;
        }
        if let Some(o) = out.iter_mut().find(|o| kind(o.0) == kind(g) && crate::world::hole_check() < 3) {
            if o.1.merge(&m).is_ok() {
                // (named after one drawn to any distance, if there is one)
                if preset.range(o.0, town).is_some() && preset.range(g, town).is_none() {
                    o.0 = g;
                }
                o.2 += n;
                continue;
            }
        }
        out.push((g, m, n));
    }
    out
}

/// The box of a chunk's meshes in the walls' group (`scenery_view::LAYER_BUILDINGS`: the
/// walls and the earth behind them; one box over them all when `M7_HOLE_CHECK=3` keeps the
/// layers apart), if it has any.
fn walls_box(list: &[(u8, Mesh, usize)]) -> Option<bevy::camera::primitives::Aabb> {
    use bevy::camera::primitives::{Aabb, MeshAabb};
    list.iter()
        .filter(|(g, _, _)| layer_group(*g) == crate::scenery_view::LAYER_BUILDINGS)
        .filter_map(|(_, m, _)| m.get_aabb())
        .reduce(|a, b| Aabb::from_min_max(a.min().min(b.min()).into(), a.max().max(b.max()).into()))
}

/// The box given to the strip on the earth behind walls (`road_view::LAYER_MINOR_EARTH`):
/// centred where the walls' box is, grown to hold the strip's own box (`own`). A chunk
/// entity's visibility range is measured from its box's centre (`use_aabb`,
/// `style_chunk_entity`), so the strip on the earth and the walls' group of its chunk, with
/// the same range, are drawn and dropped at the same distance; the box still holds the
/// strip for frustum culling.
pub(crate) fn walls_centred(
    walls: bevy::camera::primitives::Aabb,
    own: bevy::camera::primitives::Aabb,
) -> bevy::camera::primitives::Aabb {
    let c = walls.center;
    let half = walls
        .half_extents
        .max((own.min() - c).abs())
        .max((own.max() - c).abs());
    bevy::camera::primitives::Aabb {
        center: c,
        half_extents: half,
    }
}

/// Visibility range and shadow casting of a chunk entity of draw group `group` under
/// `preset`, in a scene drawn with the town work's look (`town`, `scene::town_look`) or
/// without it.
pub fn style_chunk_entity(
    e: &mut EntityCommands,
    group: u8,
    preset: crate::quality::Preset,
    town: bool,
) {
    match preset.range(group, town) {
        Some(r) => {
            // Measured from the centre of the entity's own box (`use_aabb`), not from the
            // chunk's corner; the 180 m added is about half a chunk's diagonal (181 m).
            // Two groups with the same range but boxes centred apart are dropped at
            // different distances: the strip on the earth behind walls is given the walls'
            // box centre (`walls_centred`).
            e.insert(bevy::camera::visibility::VisibilityRange {
                start_margin: 0.0..0.0,
                end_margin: (r + 180.0)..(r + 240.0),
                use_aabb: true,
            });
        }
        None => {
            e.remove::<bevy::camera::visibility::VisibilityRange>();
        }
    }
    let casts = chunk_casts(group, preset, crate::sky::enabled());
    e.insert(crate::choice::Brick { casts });
    if casts != crate::levels::Cast::Never {
        e.remove::<bevy::light::NotShadowCaster>();
    } else {
        e.insert(bevy::light::NotShadowCaster);
    }
}

/// When a chunk entity of draw group `group` casts the sun's shadow: the rule of its kind in
/// the settings file (`levels::Casters`); never on a level without shadows. Why the file's
/// values are what they are:
///
/// Under the painted sky (web, iPad) the sun stands high over the coast all day: the ground
/// (terrain, water) shades nothing a player sees, and the road casts only on `high`, for
/// the bridge decks over the ground below. Under the real sky (`sky.rs`) the December sun
/// stands about 29 degrees up at noon, 11 at 15:30 and 7 at 16:00 (`solar`, on the coast
/// road), so a slope turned away from it, a bank beside the road or a ridge kilometres
/// away puts the road, the car and the trees in its shade: there the terrain and the road
/// cast on every preset that has shadows (and the far field too, `far_casts`). The cascades still end at the preset's
/// shadow distance (`quality::Preset::shadow`), so what stands beyond it is drawn in the
/// sun, but anything toward the sun, at any distance, shades what stands within it (Bevy
/// draws a caster in front of a cascade at the cascade's near plane). Never cast: water,
/// lamps, the verge's tufts and posts (small, many), the masonry faces (the plain wall
/// face 2 cm behind them casts the wall's shadow), the minor roads' strip (12 mm on the
/// terrain or the earth behind a wall, which casts its shadow) and the junction surfaces
/// with their paint (`junction_view`): paving on the ground it shades, whose only casting
/// faces are the kerbs' 15 cm sides, the islands' edges, the cut faces where a retaining
/// wall crosses a patch and the skirt under the verge's outer edge (below the ground). In Cefalù's old town, nearly all paving, they were 4.4 to 5.7 M
/// of the 7.7 to 8.9 M shadow triangles at `high` (three street views, counted offscreen
/// on 2026-12-20); the walls themselves (group 4) still cast.
pub(crate) fn chunk_casts(group: u8, preset: crate::quality::Preset, real_sky: bool) -> crate::levels::Cast {
    use crate::{levels::Cast, parking as p, road_view as r, scenery_view as s};
    let Some(c) = preset.shadow_under(real_sky).map(|s| s.casts) else {
        return Cast::Never;
    };
    match group {
        0 => c.ground,
        1 => c.roads,
        3 => c.trees,
        s::LAYER_BUILDINGS | s::LAYER_WALLS => c.buildings,
        s::LAYER_PROPS => c.props,
        p::LAYER_VEHICLES | p::LAYER_VEHICLE_GLASS => c.parked,
        r::LAYER_WATER
        | r::LAYER_SETTS
        | crate::structures_view::LAYER_LIGHTS
        | r::LAYER_VERGE
        | r::LAYER_MINOR
        | r::LAYER_MINOR_EARTH
        | crate::junction_view::LAYER_JUNCTION
        | s::LAYER_MASONRY => Cast::Never,
        _ => c.structures,
    }
}

/// Whether the far field casts the sun's shadow: under the real sky only, where the hills
/// beyond the loaded chunks hide the low sun from the road (`chunk_casts`).
pub(crate) fn far_casts(real_sky: bool) -> bool {
    real_sky
}

// ---------------------------------------------------------------------------------------
// The far field

/// Base colour of far ground outside the scene's land cover: the class the baker gives land
/// nothing maps (`Cover::unmapped`), its mean over a footprint of half-width `r`.
pub(crate) fn far_base(x: f64, z: f64, y: f32, slope: f32, r: f64) -> [f32; 4] {
    use m7_scene::Cover;
    let here = Cover::unmapped(y as f64, slope as f64, x, z);
    if matches!(here, Cover::Rock | Cover::Sand) {
        return road_view::cover_rgb(here); // (of the height and slope alone)
    }
    let mut acc = [0f32; 4];
    for dk in [-1.0, 0.0, 1.0] {
        for di in [-1.0, 0.0, 1.0] {
            let c = road_view::cover_rgb(Cover::unmapped(y as f64, slope as f64, x + di * r, z + dk * r));
            for j in 0..4 {
                acc[j] += c[j] / 9.0;
            }
        }
    }
    acc
}

/// Push one upward-facing triangle with per-vertex colours.
fn tri_up(b: &mut MeshBuilder, p: [Vec3; 3], c: [[f32; 4]; 3]) {
    let mut n = (p[1] - p[0]).cross(p[2] - p[0]);
    if n.length_squared() < 1e-12 {
        return;
    }
    let (mut p, mut c) = (p, c);
    if n.y < 0.0 {
        p.swap(1, 2);
        c.swap(1, 2);
        n = -n;
    }
    let n = n.normalize();
    for k in 0..3 {
        b.pos.push(p[k].into());
        b.nor.push(n.into());
        b.col.push(c[k]);
    }
}

/// Vertices of the chunk terrain's edge from (x0, z0) over `len` m along +x (`along_x`)
/// or +z, as the chunk meshes build them: each 32 m piece on `side` of the edge (-1:
/// lower x / z, +1: higher) at its own resolution, with the mesh's own arithmetic
/// (piece corner + i * res). Both ends included, in increasing order.
pub(crate) fn seam_points(
    t: &m7_scene::SceneTerrain,
    sh: &road_view::Shared,
    x0: f64,
    z0: f64,
    len: f64,
    along_x: bool,
    side: i32,
) -> Vec<[f64; 2]> {
    let pc = road_view::PIECE;
    let n = (len / pc).round() as i64;
    let mut out = vec![[x0, z0]];
    for j in 0..n {
        let (ax, az) = if along_x {
            (x0 + j as f64 * pc, if side < 0 { z0 - pc } else { z0 })
        } else {
            (if side < 0 { x0 - pc } else { x0 }, z0 + j as f64 * pc)
        };
        let res = road_view::piece_res(t, sh, ax, az);
        let m = (pc / res) as usize;
        for i in 1..=m {
            out.push(if along_x {
                [
                    ax + i as f64 * res,
                    if side < 0 { az + m as f64 * res } else { az },
                ]
            } else {
                [
                    if side < 0 { ax + m as f64 * res } else { ax },
                    az + i as f64 * res,
                ]
            });
        }
    }
    out
}

/// The far-field mesh around `centre` (vertices relative to it) without the `holes`
/// chunks; (mesh, triangles).
pub fn far_mesh(
    road: &RoadScene,
    sh: &road_view::Shared,
    centre: [f64; 2],
    holes: &BTreeSet<Key>,
) -> (Mesh, usize) {
    let mut b = far_builder(road, sh, centre, holes);
    far_landmarks(road, &mut b, centre, holes);
    let tris = b.pos.len() / 3;
    (b.build(), tris)
}

/// Whether the far field cuts out the cell [x0, x0 + c] x [z0, z0 + c]: its chunk is
/// loaded and the chunk's terrain covers the cell whole.
pub fn far_hole(holes: &BTreeSet<Key>, ext: [f64; 4], x0: f64, z0: f64, c: f64) -> bool {
    let k = (
        (((x0 + 0.5 * c) / CHUNK).floor()) as i32,
        (((z0 + 0.5 * c) / CHUNK).floor()) as i32,
    );
    holes.contains(&k) && x0 >= ext[0] && x0 + c <= ext[1] && z0 >= ext[2] && z0 + c <= ext[3]
}

/// World points as the far field's vertices, relative to its centre (a multiple of 256 m):
/// f32 numbers from the scene's middle (`road_view::scene_origin`) less the centre's,
/// exactly what a chunk's mesh does with its corner, so shared vertices land on the same
/// bits.
fn from_centre(road: &RoadScene, centre: [f64; 2]) -> impl Fn(f64, f64, f64) -> Vec3 {
    let o = road_view::scene_origin(road);
    let (ox, oz) = ((centre[0] - o[0]) as f32, (centre[1] - o[1]) as f32);
    move |x, y, z| Vec3::new((x - o[0]) as f32 - ox, y as f32, (z - o[1]) as f32 - oz)
}

/// The far-field triangles (see `far_mesh`).
pub(crate) fn far_builder(
    road: &RoadScene,
    sh: &road_view::Shared,
    centre: [f64; 2],
    holes: &BTreeSet<Key>,
) -> MeshBuilder {
    let t = road.terrain.as_ref();
    let g = t.grid();
    let pano = &road.scene.panorama;
    let cover = &road.scene.cover;
    let ext = road_view::near_extent(g);
    let in_grid = |x: f64, z: f64| x >= g.x0 && x <= g.x_max() && z >= g.z0 && z <= g.z_max();
    let sea = t.sea_level();
    // Land is lowered for the earth's curvature but never below the (flat) sea plane.
    let height = |x: f64, z: f64| -> f64 {
        let h = if in_grid(x, z) || pano.is_empty() {
            g.sample(x, z)
        } else {
            pano.sample(x, z)
        };
        if h < sea + 0.2 {
            return h;
        }
        // (by a lake or reservoir the same with its level: its surface is flat too, its
        // bed stays where it is and its shore never sinks under it)
        let lake = t.water_near(x, z);
        if lake.is_some_and(|l| h < l + 0.2) {
            return h;
        }
        let d2 = (x - centre[0]).powi(2) + (z - centre[1]).powi(2);
        (h - d2 / (2.0 * EARTH_R)).max(sea + 0.5).max(lake.map_or(f64::NEG_INFINITY, |l| l + 0.5))
    };
    // Ground colour at (x, z), the land cover (blended between its 4 m cells) averaged
    // over a footprint of half-width `r`, in the near terrain's palette.
    let colour = |x: f64, z: f64, y: f32, slope: f32, r: f64| -> [f32; 4] {
        let base = if in_grid(x, z) {
            if r <= 0.0 {
                road_view::cover_blend(cover, x, z)
            } else {
                let mut acc = [0f32; 4];
                for dk in [-1.0, 0.0, 1.0] {
                    for di in [-1.0, 0.0, 1.0] {
                        let c = road_view::cover_blend(cover, x + di * r, z + dk * r);
                        for j in 0..4 {
                            acc[j] += c[j] / 9.0;
                        }
                    }
                }
                acc
            }
        } else {
            far_base(x, z, y, slope, r)
        };
        let jit = 0.5
            + 0.5 * (road_view::hash((x / 16.0).round() as i64, (z / 16.0).round() as i64) - 0.5);
        road_view::hillside_detail(
            road_view::ground_colour(base, slope, y, jit),
            base,
            slope,
            x,
            z,
            y,
            f32::NAN,
        )
    };
    let mut b = MeshBuilder::new();
    let v = from_centre(road, centre);
    let cells = |cell: f64, lo: f64, hi: f64, skip_inner: bool, b: &mut MeshBuilder| {
        let n = ((2.0 * hi) / cell) as i64;
        let (x0, z0) = (centre[0] - hi, centre[1] - hi);
        let inner =
            |x: f64, z: f64| skip_inner && (x - centre[0]).abs() < lo && (z - centre[1]).abs() < lo;
        // Per cell: 0 drawn, 1 inside the inner square (drawn by the fine pass), 2 cut out
        // for a chunk.
        let mut st = vec![0u8; (n * n) as usize];
        for k in 0..n {
            for i in 0..n {
                let (cx, cz) = (x0 + i as f64 * cell, z0 + k as f64 * cell);
                st[(k * n + i) as usize] = if inner(cx + 0.5 * cell, cz + 0.5 * cell) {
                    1
                } else if far_hole(holes, ext, cx, cz, cell) {
                    2
                } else {
                    0
                };
            }
        }
        let cs = |i: i64, k: i64| -> u8 {
            if i < 0 || k < 0 || i >= n || k >= n {
                0
            } else {
                st[(k * n + i) as usize]
            }
        };
        // Lattice heights; a node on a cut-out's border takes the chunk terrain's height.
        let w = (n + 1) as usize;
        let hs: Vec<f64> = (0..=n)
            .flat_map(|k| (0..=n).map(move |i| (i, k)))
            .map(|(i, k)| {
                let (x, z) = (x0 + i as f64 * cell, z0 + k as f64 * cell);
                if [(i - 1, k - 1), (i, k - 1), (i - 1, k), (i, k)]
                    .iter()
                    .any(|&(a, c)| cs(a, c) == 2)
                {
                    road_view::drawn_y(t, sh, x, z)
                } else {
                    height(x, z)
                }
            })
            .collect();
        let hn = |i: i64, k: i64| hs[(k.clamp(0, n) as usize) * w + i.clamp(0, n) as usize];
        // Slope (gradient length, as the near terrain's `slope`) at a lattice node.
        let node_slope = |i: i64, k: i64| -> f32 {
            let sx = (hn(i + 1, k) - hn(i - 1, k)) / (2.0 * cell);
            let sz = (hn(i, k + 1) - hn(i, k - 1)) / (2.0 * cell);
            sx.hypot(sz) as f32
        };
        let node_col = |i: i64, k: i64, seam: bool| -> [f32; 4] {
            let (x, z) = (x0 + i as f64 * cell, z0 + k as f64 * cell);
            colour(
                x,
                z,
                hn(i, k) as f32,
                node_slope(i, k),
                if seam { 0.0 } else { cell / 3.0 },
            )
        };
        let on_seam = |i: i64, k: i64| {
            [(i - 1, k - 1), (i, k - 1), (i - 1, k), (i, k)]
                .iter()
                .any(|&(a, c)| cs(a, c) == 2)
        };
        for k in 0..n {
            for i in 0..n {
                if cs(i, k) != 0 {
                    continue;
                }
                let (cx, cz) = (x0 + i as f64 * cell, z0 + k as f64 * cell);
                let (a, bb, c, d) = (hn(i, k), hn(i + 1, k), hn(i + 1, k + 1), hn(i, k + 1));
                let edges_cut =
                    [(i, k - 1), (i + 1, k), (i, k + 1), (i - 1, k)].map(|(a, c)| cs(a, c) == 2);
                if a.max(bb).max(c).max(d) < sea + 0.2 && !edges_cut.contains(&true) {
                    continue;
                }
                let pa = v(cx, a, cz);
                let pb = v(cx + cell, bb, cz);
                let pc = v(cx + cell, c, cz + cell);
                let pd = v(cx, d, cz + cell);
                let mid = (pa + pb + pc + pd) / 4.0;
                let ca = node_col(i, k, on_seam(i, k));
                let cb = node_col(i + 1, k, on_seam(i + 1, k));
                let cc = node_col(i + 1, k + 1, on_seam(i + 1, k + 1));
                let cd = node_col(i, k + 1, on_seam(i, k + 1));
                // Edges: (neighbour, start node, end node).
                let edges = [
                    ((i, k - 1), (pa, ca), (pb, cb)),
                    ((i + 1, k), (pb, cb), (pc, cc)),
                    ((i, k + 1), (pc, cc), (pd, cd)),
                    ((i - 1, k), (pd, cd), (pa, ca)),
                ];
                if !edges_cut.contains(&true) {
                    tri_up(b, [pa, pb, pc], [ca, cb, cc]);
                    tri_up(b, [pa, pc, pd], [ca, cc, cd]);
                } else {
                    // Fan from the centre; edges along a cut-out carry the chunk terrain's
                    // vertices.
                    let slope_mid = (node_slope(i, k)
                        + node_slope(i + 1, k)
                        + node_slope(i + 1, k + 1)
                        + node_slope(i, k + 1))
                        / 4.0;
                    let cm = colour(
                        cx + 0.5 * cell,
                        cz + 0.5 * cell,
                        mid.y,
                        slope_mid,
                        cell / 3.0,
                    );
                    for (e, (_, (p0, c0), (p1, c1))) in edges.iter().enumerate() {
                        if !edges_cut[e] {
                            tri_up(b, [mid, *p0, *p1], [cm, *c0, *c1]);
                            continue;
                        }
                        // Edge 0: z = cz, cut-out below (side -1); 1: x = cx + cell, cut-out
                        // beyond (+1); 2: z = cz + cell (+1); 3: x = cx (-1). The points come
                        // in increasing x / z; edges 2 and 3 run the other way.
                        let (pts, rev) = match e {
                            0 => (seam_points(t, sh, cx, cz, cell, true, -1), false),
                            1 => (seam_points(t, sh, cx + cell, cz, cell, false, 1), false),
                            2 => (seam_points(t, sh, cx, cz + cell, cell, true, 1), true),
                            _ => (seam_points(t, sh, cx, cz, cell, false, -1), true),
                        };
                        let last = pts.len() - 1;
                        let slope = (node_slope(i, k) + node_slope(i + 1, k + 1)) * 0.5;
                        let mut q: Vec<(Vec3, [f32; 4])> = pts
                            .iter()
                            .enumerate()
                            .map(|(j, p)| {
                                if j == 0 || j == last {
                                    // The lattice nodes (already at the terrain height).
                                    if (j == 0) != rev {
                                        (*p0, *c0)
                                    } else {
                                        (*p1, *c1)
                                    }
                                } else {
                                    let y = road_view::drawn_y(t, sh, p[0], p[1]);
                                    (v(p[0], y, p[1]), colour(p[0], p[1], y as f32, slope, 0.0))
                                }
                            })
                            .collect();
                        if rev {
                            q.reverse();
                        }
                        for s in q.windows(2) {
                            tri_up(b, [mid, s[0].0, s[1].0], [cm, s[0].1, s[1].1]);
                        }
                        // Skirt under the seam, facing the cut-out.
                        let down = Vec3::Y * SEAM_SKIRT;
                        for s in q.windows(2) {
                            b.colour = road_view::shade(s[0].1, 0.85);
                            b.quad(
                                s[0].0,
                                s[1].0,
                                s[1].0 - down,
                                s[0].0 - down,
                                Some(mid + Vec3::Y * 50.0),
                            );
                        }
                    }
                }
                // Skirts along edges next to the inner square (resolution change).
                let drop = Vec3::Y * (cell as f32 * 0.4).max(20.0);
                b.colour = road_view::shade(ca, 0.85);
                for (nb, (e0, _), (e1, _)) in edges {
                    if cs(nb.0, nb.1) == 1 {
                        b.quad(e0, e1, e1 - drop, e0 - drop, Some(mid + Vec3::Y * 50.0));
                    }
                }
            }
        }
    };
    // (`low`: the fine cells only within 3 km, 1 km cells beyond.)
    let (inner, outer_cell) = if road_view::low_geometry() {
        (3072.0, 1024.0)
    } else {
        (INNER, OUTER_CELL)
    };
    cells(INNER_CELL, 0.0, inner, false, &mut b);
    cells(outer_cell, inner, OUTER, true, &mut b);
    b
}

/// Landmark pyramids (`roof::PYRAMID`), added to the far-field mesh (not to its terrain,
/// which the seam checks cover): drawn there only, so from every distance and over the
/// chunks too; the faces carried on 15 m below the floor so the coarse far terrain round a
/// summit never shows the foot floating; lowered for the earth's curvature like the land.
fn far_landmarks(road: &RoadScene, b: &mut MeshBuilder, centre: [f64; 2], holes: &BTreeSet<Key>) {
    use m7_scene::format::roof;
    let v = from_centre(road, centre);
    for bd in road.scene.buildings.iter() {
        if bd.roof == roof::PYRAMID && bd.pts.len() == 3 {
            pyramid(b, bd, centre, &v);
        } else if bd.roof == roof::SCULPTURE && bd.pts.len() == 4 {
            sculpture(b, bd, centre, &v);
        }
    }
    far_viaducts(road, b, centre, holes, &v);
}

/// The ground under (x, z) as the far field has it (the terrain grid, else the panorama),
/// not yet lowered for the earth's curvature.
fn far_ground(road: &RoadScene, x: f64, z: f64) -> f64 {
    let g = road.terrain.as_ref().grid();
    let pano = &road.scene.panorama;
    if (x >= g.x0 && x <= g.x_max() && z >= g.z0 && z <= g.z_max()) || pano.is_empty() {
        g.sample(x, z)
    } else {
        pano.sample(x, z)
    }
}

/// The motorway viaducts (`scenery::VIADUCT`) in the far field, where no loaded chunk draws
/// them (the chunks draw the ones over the terrain grid near the car; the ones beyond the
/// grid only ever show here): a plain deck in spans of about 40 m on tall slender piers
/// down to the ground, lowered for the earth's curvature.

fn far_viaducts(road: &RoadScene, b: &mut MeshBuilder, centre: [f64; 2], holes: &BTreeSet<Key>, v: &dyn Fn(f64, f64, f64) -> Vec3) {
    let g = road.terrain.as_ref().grid();
    let ext = road_view::near_extent(g);
    let low = road_view::low_geometry();
    let drop = |x: f64, z: f64| ((x - centre[0]).powi(2) + (z - centre[1]).powi(2)) / (2.0 * EARTH_R);
    for sc in road.scene.scenery.iter().filter(|sc| sc.kind == m7_scene::format::scenery::VIADUCT && sc.pts.len() >= 2) {
        let n = sc.pts.len();
        // Piers at even spans along the deck (`structures_view::pier_span`: about 90 m for
        // the tall valley viaducts; the twin decks, the same length and as many spans, get
        // theirs side by side in pairs).
        let mut acc = vec![0.0; n];
        for k in 1..n {
            acc[k] = acc[k - 1] + (sc.pts[k][0] - sc.pts[k - 1][0]).hypot(sc.pts[k][2] - sc.pts[k - 1][2]);
        }
        let total = acc[n - 1];
        let clear = sc.pts.iter().map(|p| p[1] - far_ground(road, p[0], p[2])).fold(0.0, f64::max);
        let spans = ((total / crate::structures_view::pier_span(clear)).round() as usize).max(1);
        // (each pier at the point nearest its even share; a span of short decks still drawn
        // in pieces of the stored points so the deck follows its curve)
        let mut piers: Vec<usize> = (0..=spans).map(|j| acc.partition_point(|&a| a < total * j as f64 / spans as f64).min(n - 1)).collect();
        piers.dedup();
        let mut idx: Vec<usize> = Vec::new();
        for w in piers.windows(2) {
            let (a, z) = (w[0], w[1]);
            let pieces = ((acc[z] - acc[a]) / 25.0).ceil().max(1.0) as usize;
            for j in 0..pieces {
                idx.push(a + (z - a) * j / pieces);
            }
        }
        idx.push(n - 1);
        idx.dedup();
        let depth = 2.6;
        for w in idx.windows(2) {
            let (p, q) = (sc.pts[w[0]], sc.pts[w[1]]);
            let m = [0.5 * (p[0] + q[0]), 0.5 * (p[2] + q[2])];
            if far_hole(holes, ext, m[0] - 0.5, m[1] - 0.5, 1.0) && far_hole(holes, ext, p[0] - 0.5, p[2] - 0.5, 1.0) && far_hole(holes, ext, q[0] - 0.5, q[2] - 0.5, 1.0) {
                continue;
            }
            let (dx, dz) = (q[0] - p[0], q[2] - p[2]);
            let l = dx.hypot(dz).max(1e-9);
            let nrm = [-dz / l * sc.half, dx / l * sc.half];
            let at = |a: [f64; 3], s: f64, dy: f64| v(a[0] + s * nrm[0], a[1] + dy - drop(a[0], a[2]), a[2] + s * nrm[1]);
            let mid = v(m[0], 0.5 * (p[1] + q[1]) - 0.5 * depth - drop(m[0], m[1]), m[1]);
            b.colour = [0.40, 0.40, 0.41, 1.0];
            b.quad(at(p, -1.0, 0.0), at(q, -1.0, 0.0), at(q, 1.0, 0.0), at(p, 1.0, 0.0), Some(mid));
            b.colour = [0.72, 0.71, 0.67, 1.0];
            for s in [-1.0, 1.0] {
                b.quad(at(p, s, -depth), at(q, s, -depth), at(q, s, 1.0), at(p, s, 1.0), Some(mid));
            }
            if !low {
                b.colour = [0.50, 0.50, 0.48, 1.0];
                b.quad(at(p, -1.0, -depth), at(q, -1.0, -depth), at(q, 1.0, -depth), at(p, 1.0, -depth), Some(mid + Vec3::Y * 10.0));
            }
            // A pier at the span's start (not at the deck's ends: the abutments).
            if w[0] == 0 || !piers.contains(&w[0]) {
                continue;
            }
            let under = p[1] - depth;
            let gy = far_ground(road, p[0], p[2]);
            if under - gy < 4.0 {
                continue;
            }
            let foot = gy - 2.0;
            let yaw = (-dz).atan2(dx);
            let rot = Quat::from_rotation_y(yaw as f32);
            let c = v(p[0], 0.5 * (foot + under) - drop(p[0], p[2]), p[2]);
            // (pale warm concrete; the side normals tipped up so the faces away from the sun
            // read as shaded concrete, not black, at a distance)
            b.colour = crate::structures_view::PIER;
            let k0 = b.nor.len();
            b.cuboid(c, Vec3::new(1.6, (0.5 * (under - foot)) as f32, (0.3 * sc.half).clamp(1.4, 2.6) as f32), rot);
            crate::structures_view::tip_up(&mut b.nor[k0..]);
        }
    }
}

/// The riverbed sculpture (`roof::SCULPTURE`): two flat upright slabs a few metres apart
/// along the footprint's long axis, the rear one white (a big rounded outline), the front
/// one black (three interlocking rounded shapes, the white showing between them) with two
/// white strokes, on a low concrete base; both faces of each slab drawn.
fn sculpture(b: &mut MeshBuilder, bd: &m7_scene::format::Building, centre: [f64; 2], v: &dyn Fn(f64, f64, f64) -> Vec3) {
    let p = &bd.pts;
    let c = [(p[0][0] + p[1][0] + p[2][0] + p[3][0]) / 4.0, (p[0][1] + p[1][1] + p[2][1] + p[3][1]) / 4.0];
    let (e0, e1) = ([p[1][0] - p[0][0], p[1][1] - p[0][1]], [p[2][0] - p[1][0], p[2][1] - p[1][1]]);
    let (along, across) = if e0[0].hypot(e0[1]) >= e1[0].hypot(e1[1]) { (e0, e1) } else { (e1, e0) };
    let la = along[0].hypot(along[1]).max(1e-9);
    let lc = across[0].hypot(across[1]).max(1e-9);
    let u = [along[0] / la, along[1] / la];
    // (w points inland, +z: the black slab, at -w, faces the coast road)
    let w = if across[1] >= 0.0 { [across[0] / lc, across[1] / lc] } else { [-across[0] / lc, -across[1] / lc] };
    let drop = ((c[0] - centre[0]).powi(2) + (c[1] - centre[1]).powi(2)) / (2.0 * EARTH_R);
    let y0 = bd.floor - drop;
    let h = bd.height;
    // (u, v) on a slab `off` metres along `w` from the centre -> world.
    let pt = |a: f64, y: f64, off: f64| v(c[0] + a * u[0] + off * w[0], y0 + y, c[1] + a * u[1] + off * w[1]);
    let both = |b: &mut MeshBuilder, poly: &[(f64, f64)], off: f64| {
        let ctr = poly.iter().fold((0.0, 0.0), |s, q| (s.0 + q.0, s.1 + q.1));
        let ctr = (ctr.0 / poly.len() as f64, ctr.1 / poly.len() as f64);
        for side in [-1.0, 1.0] {
            let behind = pt(ctr.0, ctr.1, off - side);
            for i in 0..poly.len() {
                let (q0, q1) = (poly[i], poly[(i + 1) % poly.len()]);
                b.tri(pt(ctr.0, ctr.1, off), pt(q0.0, q0.1, off), pt(q1.0, q1.1, off), Some(behind));
            }
        }
    };
    let ellipse = |cx: f64, cy: f64, rx: f64, ry: f64, n: usize, sq: f64| -> Vec<(f64, f64)> {
        (0..n)
            .map(|i| {
                let a = i as f64 / n as f64 * std::f64::consts::TAU;
                let (ca, sa) = (a.cos(), a.sin());
                (cx + rx * ca.signum() * ca.abs().powf(sq), cy + ry * sa.signum() * sa.abs().powf(sq))
            })
            .collect()
    };
    let half = 0.5 * la;
    let gap = (0.5 * lc).clamp(0.8, 2.0);
    // Base.
    b.colour = [0.62, 0.61, 0.58, 1.0];
    let base_c = v(c[0], y0 - 0.5, c[1]);
    let yaw = (-u[1]).atan2(u[0]);
    b.cuboid(base_c, Vec3::new((half + 0.5) as f32, 1.0, (gap + 0.8) as f32), Quat::from_rotation_y(yaw as f32));
    // Rear: white rounded outline.
    b.colour = [0.92, 0.92, 0.89, 1.0];
    both(b, &ellipse(0.0, 0.52 * h + 0.5, 0.95 * half, 0.48 * h, 16, 0.7), gap);
    // Front: black interlocking lobes.
    b.colour = [0.07, 0.07, 0.08, 1.0];
    both(b, &ellipse(-0.25 * half, 0.30 * h, 0.55 * half, 0.24 * h, 10, 0.8), -gap);
    both(b, &ellipse(0.22 * half, 0.56 * h, 0.58 * half, 0.22 * h, 10, 0.8), -gap);
    both(b, &ellipse(-0.18 * half, 0.80 * h, 0.42 * half, 0.15 * h, 10, 0.8), -gap);
    // White strokes on the black.
    b.colour = [0.92, 0.92, 0.89, 1.0];
    let stroke = |b: &mut MeshBuilder, a0: (f64, f64), a1: (f64, f64)| {
        let (dx, dy) = (a1.0 - a0.0, a1.1 - a0.1);
        let l = dx.hypot(dy).max(1e-9);
        let (nx, ny) = (-dy / l * 0.35, dx / l * 0.35);
        let poly = [(a0.0 + nx, a0.1 + ny), (a1.0 + nx, a1.1 + ny), (a1.0 - nx, a1.1 - ny), (a0.0 - nx, a0.1 - ny)];
        both(b, &poly, -gap - 0.08);
    };
    stroke(b, (-0.55 * half, 0.22 * h), (0.05 * half, 0.42 * h));
    stroke(b, (-0.05 * half, 0.62 * h), (0.6 * half, 0.5 * h));
}

/// A three-sided pyramid over `bd`'s triangle, apex `height` over its floor above the
/// centroid; weathered steel, a thin dark slit up one edge.
fn pyramid(b: &mut MeshBuilder, bd: &m7_scene::format::Building, centre: [f64; 2], v: &dyn Fn(f64, f64, f64) -> Vec3) {
    let c = [
        (bd.pts[0][0] + bd.pts[1][0] + bd.pts[2][0]) / 3.0,
        (bd.pts[0][1] + bd.pts[1][1] + bd.pts[2][1]) / 3.0,
    ];
    let d2 = (c[0] - centre[0]).powi(2) + (c[1] - centre[1]).powi(2);
    let drop = d2 / (2.0 * EARTH_R);
    let (y0, apex_h) = (bd.floor - drop, bd.height);
    let sink = 15.0;
    // (the footprint's corners pushed out along the faces to `sink` below the floor)
    let k = 1.0 + sink / apex_h;
    let foot: Vec<Vec3> = bd
        .pts
        .iter()
        .map(|p| v(c[0] + k * (p[0] - c[0]), y0 - sink, c[1] + k * (p[1] - c[1])))
        .collect();
    let apex = v(c[0], y0 + apex_h, c[1]);
    let inside = v(c[0], y0 + 0.25 * apex_h, c[1]);
    let steel = [0.40, 0.21, 0.12, 1.0];
    for i in 0..3 {
        let (p, q) = (foot[i], foot[(i + 1) % 3]);
        b.colour = road_view::shade(steel, [1.0, 0.86, 1.12][i]);
        b.tri(p, q, apex, Some(inside));
    }
    // The slit: a dark sliver along the first corner's edge, a hair outside the faces.
    let e = foot[0];
    let out = (e - inside).with_y(0.0).normalize_or_zero() * 0.06;
    let at = |f: f32| e + (apex - e) * f + out;
    let side = (foot[1] - foot[0]).normalize_or_zero() * 0.35;
    b.colour = [0.08, 0.06, 0.05, 1.0];
    let (p0, p1) = (at(0.58), at(0.93));
    b.tri(p0 - side, p0 + side, p1, Some(inside));
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
