//! The world scene's picture: its baked objects shown round the car
//! (docs/superpowers/specs/2026-12-19-world-scene-design.md, 7.4, 8.5). Nothing is built
//! here: chunks are read (worker threads) and handed to the graphics card as they are.
//!
//! - **Chunks** (S2 level 15, about 250 m) within the quality preset's load radius, at its
//!   geometry (`low` or full); let go beyond its unload radius. A chunk's records (its grid
//!   ground, trees, shrubs, masonry) are drawn on the reading thread by the game's own
//!   functions (`world_bake::expand`). Their triangles are
//!   positioned relative to a reference point on the 256 m grid, placed by the floating
//!   origin as the streamed chunks are.
//! - **Mid objects** (level 11) within `MID_SHOW` of the car: their ground patches (one per
//!   chunk cell) except those under a chunk shown.
//! - **Far objects** (level 9): their patches (one per mid cell) except those under a mid
//!   shown, and their lakes.
//!
//! Mid and far meshes are rebuilt from the objects in memory when what covers them changes
//! or the car has moved `REBUILD_MOVED`, their vertices lowered for the earth's curvature
//! seen from the car (as the far field's are today, `stream::far_builder`). A chunk is
//! shown in the same frame as the mid mesh without its patch, so near and distant ground
//! never overlap nor leave a gap; the skirts under every edge close the steps between
//! resolutions.

use crate::origin::Rebased;
use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use m7_scene::meshfile::{Kind, MeshObject};
use m7_scene::s2cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Mid objects are shown within this distance of the car [m] (the far field's fine ring).
pub const MID_SHOW: f64 = 5120.0;
/// Mid and far meshes are lowered again for the curvature when the car has moved this far
/// [m].
const REBUILD_MOVED: f64 = 400.0;
/// Earth's radius with refraction, as the far field's (`stream::EARTH_R`).
const EARTH_R: f64 = 6_371_000.0 / (1.0 - 0.13);
/// Chunk triangles handed to the graphics card in a frame at most (beyond the first chunk),
/// as the streamed chunks' (`stream::SPAWN_TRIS`).
const SPAWN_TRIS: usize = 100_000;
const WORKERS: usize = 3;

/// Whether nothing is waiting: every chunk in range is shown (screenshots wait for it).
static SETTLED: AtomicBool = AtomicBool::new(true);

pub fn settled() -> bool {
    SETTLED.load(Ordering::Relaxed)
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
    for (a, c) in ranges {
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
    let m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col);
    Some((m, n, Aabb::from_min_max(lo, hi)))
}

/// Move a chunk's reference point to the 64 m point nearest the middle of its triangles,
/// its positions by the same amount (exact: a multiple of 64 m off numbers under a few
/// hundred metres). The visibility ranges are measured from where an entity stands
/// (`stream::style_chunk_entity` allows for a square chunk's diagonal from its corner); a
/// baked chunk's reference is its cell's bounding box's corner snapped to 256 m, up to
/// 450 m from parts of the chunk, which put the verge's grass out of its range.
fn centre(o: &mut MeshObject) {
    let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    for p in o.parts.iter().flat_map(|p| p.pos.iter()) {
        lo = [lo[0].min(p[0]), lo[1].min(p[2])];
        hi = [hi[0].max(p[0]), hi[1].max(p[2])];
    }
    if !lo[0].is_finite() {
        return;
    }
    let off = [(0.5 * (lo[0] + hi[0]) / 64.0).round() * 64.0, (0.5 * (lo[1] + hi[1]) / 64.0).round() * 64.0];
    for p in o.parts.iter_mut().flat_map(|p| p.pos.iter_mut()) {
        p[0] -= off[0];
        p[2] -= off[1];
    }
    o.reference[0] += off[0] as f64;
    o.reference[2] += off[1] as f64;
}

struct Mats {
    ground: Handle<StandardMaterial>,
    lamp: Handle<StandardMaterial>,
    paint: Handle<StandardMaterial>,
    glass: Handle<StandardMaterial>,
    water: Handle<StandardMaterial>,
    lake: Handle<StandardMaterial>,
}

impl Mats {
    /// As the streamed chunks' (`stream::stream`) and the lakes' (`road_view::spawn_road`).
    fn new(m: &mut Assets<StandardMaterial>) -> Mats {
        Mats {
            ground: m.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.9, ..default() }),
            lamp: m.add(StandardMaterial { base_color: Color::WHITE, unlit: true, ..default() }),
            paint: m.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.5, ..default() }),
            glass: m.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.12, reflectance: 0.7, ..default() }),
            water: m.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.25, reflectance: 0.3, alpha_mode: AlphaMode::Blend, ..default() }),
            lake: m.add(StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.25, reflectance: 0.3, ..default() }),
        }
    }
    fn of(&self, group: u8) -> Handle<StandardMaterial> {
        match group {
            crate::structures_view::LAYER_LIGHTS => self.lamp.clone(),
            crate::parking::LAYER_VEHICLES => self.paint.clone(),
            crate::parking::LAYER_VEHICLE_GLASS => self.glass.clone(),
            crate::road_view::LAYER_WATER => self.water.clone(),
            crate::world_bake::LAKE_GROUP => self.lake.clone(),
            _ => self.ground.clone(),
        }
    }
}

/// An entity of the world's picture. Not a `world::WorldEntity`: the world view keeps its
/// own and lets them go itself (the world's rebuild in the first frames would take them
/// from under it).
#[derive(Component)]
pub struct ViewEntity;

type ChunkKey = (u32, u32);
/// A chunk read: its cell, geometry, reference point and meshes by group.
type Read = (Cell, Kind, [f64; 3], Result<Vec<(u8, Mesh, usize, Aabb)>, String>);

#[derive(Resource)]
pub struct WorldView {
    gen: Option<(u32, bool)>,
    mats: Option<Mats>,
    jobs: Sender<(Arc<std::path::PathBuf>, Cell, Kind, u64)>,
    done: Mutex<Receiver<Read>>,
    /// Chunks shown: their entities and triangles.
    chunks: HashMap<ChunkKey, (Vec<Entity>, usize)>,
    pending: HashSet<ChunkKey>,
    ready: Vec<Read>,
    failed: HashSet<ChunkKey>,
    /// Mid objects shown: entity, the chunks it was built without, where the car was.
    mids: HashMap<ChunkKey, (Entity, BTreeSet<ChunkKey>, [f64; 2])>,
    /// Far objects shown: ground and lakes entities, the mids it was built without, where
    /// the car was.
    fars: HashMap<ChunkKey, (Option<Entity>, Option<Entity>, BTreeSet<ChunkKey>, [f64; 2])>,
    last_log: f64,
}

impl Default for WorldView {
    fn default() -> Self {
        let (jtx, jrx) = channel::<(Arc<std::path::PathBuf>, Cell, Kind, u64)>();
        let (dtx, drx) = channel::<Read>();
        let jrx = Arc::new(Mutex::new(jrx));
        for _ in 0..WORKERS {
            let (jrx, dtx) = (jrx.clone(), dtx.clone());
            std::thread::spawn(move || loop {
                let Ok((root, c, kind, sum)) = jrx.lock().unwrap().recv() else { return };
                let rel = format!("{}/{}.{sum:016x}.{}.m7m", c.level, c.token(), kind.name());
                let r = crate::world_store::read_object(&root, &rel).and_then(|b| {
                    let o = MeshObject::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?;
                    if o.cell != c || o.kind != kind || MeshObject::checksum(&b) != sum {
                        return Err(format!("{rel}: not the object listed"));
                    }
                    Ok(o)
                });
                let d = match r {
                    Ok(mut o) => {
                        // (its records drawn by the game's own functions: the grid ground,
                        // trees, shrubs, masonry)
                        let unknown = crate::world_bake::expand(&mut o);
                        if unknown > 0 {
                            warn!("world: {rel}: {unknown} drawing calls of a kind this build does not know, left out");
                        }
                        centre(&mut o);
                        (c, kind, o.reference, Ok((0..o.parts.len()).filter_map(|k| mesh_of(&o, k, &|_| true, None).map(|(m, n, b)| (o.parts[k].group, m, n, b))).collect()))
                    }
                    Err(e) => (c, kind, [0.0; 3], Err(e)),
                };
                if dtx.send(d).is_err() {
                    return;
                }
            });
        }
        WorldView { gen: None, mats: None, jobs: jtx, done: Mutex::new(drx), chunks: HashMap::new(), pending: HashSet::new(), ready: Vec::new(), failed: HashSet::new(), mids: HashMap::new(), fars: HashMap::new(), last_log: 0.0 }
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
    Transform::from_translation(Vec3::new((reference[0] - o[0]) as f32, 0.0, (reference[2] - o[1]) as f32))
}

#[allow(clippy::too_many_arguments)]
fn show(mut commands: Commands, sim: Res<crate::SimRes>, time: Res<Time>, mut wv: ResMut<WorldView>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, ours: Query<Entity, With<ViewEntity>>) {
    let wv = &mut *wv;
    let Some(w) = sim.0.world.clone().filter(|_| wv.gen.is_none_or(|g| g.0 == sim.0.scene_gen)) else {
        // Another scene (or the world again, anew): everything of ours goes.
        if wv.gen.is_some() {
            for e in &ours {
                commands.entity(e).despawn();
            }
            wv.gen = None;
            wv.chunks.clear();
            wv.mids.clear();
            wv.fars.clear();
            wv.pending.clear();
            wv.ready.clear();
            wv.failed.clear();
        }
        SETTLED.store(sim.0.world.is_none(), Ordering::Relaxed);
        return;
    };
    let preset = crate::quality::current();
    let kind = if preset.coarse_terrain() { Kind::ChunkLow } else { Kind::ChunkFull };
    let gen = (sim.0.scene_gen, kind == Kind::ChunkLow);
    if wv.gen != Some(gen) {
        if wv.gen.is_some_and(|g| g.0 == gen.0) {
            // (the same scene at another geometry: the chunks go, the rest stays)
            for (_, (es, _)) in wv.chunks.drain() {
                for e in es {
                    commands.entity(e).despawn();
                }
            }
        }
        wv.pending.clear();
        wv.ready.clear();
        wv.failed.clear();
        wv.gen = Some(gen);
        info!("world view: chunks at {} geometry", kind.name());
        if wv.mats.is_none() {
            wv.mats = Some(Mats::new(&mut materials));
        }
    }
    let mats = wv.mats.as_ref().unwrap();
    let car = sim.0.car.chassis_pose().translation.vector;
    let p = [car.x, car.z];
    let (load, unload) = preset.radii();
    let root = Arc::new(w.root.clone());
    let lvl = crate::world_bake::CHUNK_LEVEL;

    // Chunks read: kept while still wanted at this geometry.
    let done: Vec<Read> = wv.done.lock().unwrap().try_iter().collect();
    for d in done {
        let key = (d.0.i, d.0.j);
        wv.pending.remove(&key);
        if d.1 != kind {
            continue;
        }
        match &d.3 {
            Ok(_) => wv.ready.push(d),
            Err(e) => {
                warn!("world: {e}");
                wv.failed.insert(key);
            }
        }
    }
    // The chunks wanted: in reach, listed by their tile (in memory).
    let wanted: Vec<(Cell, u64)> = {
        let mut v = Vec::new();
        let tiles = w.terrain.cells_near(p[0], p[1], load + 200.0);
        for tc in tiles {
            let Some(t) = w.tile(tc) else { continue };
            for (c, sum) in w.chunks_of(&t, kind) {
                if crate::world_store::dist_to(&w.frame, c, p) <= load {
                    v.push((c, sum));
                }
            }
        }
        v.sort_by(|a, b| crate::world_store::dist_to(&w.frame, a.0, p).total_cmp(&crate::world_store::dist_to(&w.frame, b.0, p)));
        v
    };
    for &(c, sum) in &wanted {
        let key = (c.i, c.j);
        if !wv.chunks.contains_key(&key) && !wv.pending.contains(&key) && !wv.failed.contains(&key) && !wv.ready.iter().any(|r| (r.0.i, r.0.j) == key) {
            wv.pending.insert(key);
            let _ = wv.jobs.send((root.clone(), c, kind, sum));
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
        for (group, m, _, bb) in list.unwrap_or_default() {
            let mut e = commands.spawn((ViewEntity, Rebased, Mesh3d(meshes.add(m)), MeshMaterial3d(mats.of(group)), at(r), bb, crate::stream::ChunkGroup(group)));
            crate::stream::style_chunk_entity(&mut e, group, preset);
            es.push(e.id());
        }
        wv.chunks.insert((c.i, c.j), (es, n));
    }
    // Let go of chunks beyond the unload radius.
    let gone: Vec<ChunkKey> = wv.chunks.keys().copied().filter(|&(i, j)| crate::world_store::dist_to(&w.frame, Cell { face: w.face, level: lvl, i, j }, p) > unload).collect();
    for k in gone {
        for e in wv.chunks.remove(&k).unwrap().0 {
            commands.entity(e).despawn();
        }
    }

    // Mid objects: shown within `MID_SHOW`, without the patches under a chunk shown.
    let lower = |x: f64, z: f64| ((x - p[0]).powi(2) + (z - p[1]).powi(2)) / (2.0 * EARTH_R);
    let mids: Vec<Arc<MeshObject>> = w.mids.read().unwrap().values().cloned().collect();
    let mut shown_mids = BTreeSet::new();
    for o in &mids {
        let key = (o.cell.i, o.cell.j);
        if crate::world_store::dist_to(&w.frame, o.cell, p) > MID_SHOW {
            continue;
        }
        shown_mids.insert(key);
        let under: BTreeSet<ChunkKey> = wv.chunks.keys().copied().filter(|&(i, j)| o.cell.contains(Cell { face: w.face, level: lvl, i, j })).collect();
        let stale = match wv.mids.get(&key) {
            None => true,
            Some((_, u, q)) => *u != under || (q[0] - p[0]).hypot(q[1] - p[1]) > REBUILD_MOVED,
        };
        if !stale {
            continue;
        }
        let keep = |id: u64| Cell::from_id(id).is_none_or(|c| !under.contains(&(c.i, c.j)));
        let mesh = mesh_of(o, 0, &keep, Some(&lower)).map(|(m, _, bb)| (meshes.add(m), bb));
        let e = match (wv.mids.get(&key).map(|m| m.0), mesh) {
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
        wv.mids.insert(key, (e, under, p));
    }
    let old: Vec<ChunkKey> = wv.mids.keys().copied().filter(|k| !shown_mids.contains(k)).collect();
    for k in old {
        let (e, _, _) = wv.mids.remove(&k).unwrap();
        commands.entity(e).despawn();
    }

    // Far objects: their patches except those under a mid shown; their lakes.
    let mid_lvl = crate::world_bake::MID_LEVEL;
    for o in &w.fars {
        let key = (o.cell.i, o.cell.j);
        let under: BTreeSet<ChunkKey> = wv.mids.keys().copied().filter(|&(i, j)| o.cell.contains(Cell { face: w.face, level: mid_lvl, i, j })).collect();
        let stale = match wv.fars.get(&key) {
            None => true,
            Some((_, _, u, q)) => *u != under || (q[0] - p[0]).hypot(q[1] - p[1]) > REBUILD_MOVED,
        };
        if !stale {
            continue;
        }
        let keep = |id: u64| Cell::from_id(id).is_none_or(|c| !under.contains(&(c.i, c.j)));
        let (old_g, old_l) = wv.fars.get(&key).map_or((None, None), |f| (f.0, f.1));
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
        wv.fars.insert(key, (ge, le, under, p));
    }

    let waiting = wanted.iter().any(|(c, _)| !wv.chunks.contains_key(&(c.i, c.j)) && !wv.failed.contains(&(c.i, c.j))) || sim.0.world_hold;
    SETTLED.store(!waiting, Ordering::Relaxed);
    let now = time.elapsed_secs_f64();
    if now - wv.last_log > 10.0 {
        wv.last_log = now;
        info!(
            "world view: {} chunks shown ({} triangles), {} waiting; {} mid and {} far objects; {} tiles in memory",
            wv.chunks.len(),
            wv.chunks.values().map(|c| c.1).sum::<usize>(),
            wv.pending.len() + wv.ready.len(),
            wv.mids.len(),
            wv.fars.len(),
            w.terrain.loaded().len()
        );
    }
}
