//! Headless tests of the streaming: the near / far seam (coverage and heights, along the
//! route, mid-load and after render-origin rebases) and keeping up at 200 km/h with the
//! chunk and far-mesh build times measured on this machine. They need the baked
//! tusa-cefalu scene and are skipped without it.

use super::*;
use crate::road_view::{self, Tiles};
use std::collections::VecDeque;
use std::sync::OnceLock;

fn scene() -> Option<&'static (Arc<RoadScene>, Arc<road_view::Shared>)> {
    static S: OnceLock<Option<(Arc<RoadScene>, Arc<road_view::Shared>)>> = OnceLock::new();
    S.get_or_init(|| {
        let road = crate::scene::road(crate::scene::SceneId::TusaCefalu)
            .ok()
            .or_else(|| {
                let path = std::path::PathBuf::from(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../assets/scenes/tusa-cefalu.m7scene"
                ));
                let scene = m7_scene::Scene::load(&path).ok()?;
                let terrain = Arc::new(m7_scene::SceneTerrain::new(&scene));
                Some(Arc::new(RoadScene {
                    scene,
                    terrain,
                    path,
                }))
            })?;
        let sh = Arc::new(road_view::shared(&road.terrain, &road.scene));
        Some((road, sh))
    })
    .as_ref()
}

fn key_of(x: f64, z: f64) -> Key {
    ((x / CHUNK).floor() as i32, (z / CHUNK).floor() as i32)
}

/// Whether a point at the far field's 64 m cell around (x, z) lies in a cell the far mesh
/// leaves out as sea (all four corners below sea level + 0.2 m).
fn far_sea_cell(road: &RoadScene, x: f64, z: f64) -> bool {
    let g = road.terrain.grid();
    let pano = &road.scene.panorama;
    let sea = road.terrain.sea_level();
    let h = |x: f64, z: f64| {
        if (x >= g.x0 && x <= g.x_max() && z >= g.z0 && z <= g.z_max()) || pano.is_empty() {
            g.sample(x, z)
        } else {
            pano.sample(x, z)
        }
    };
    let (cx, cz) = ((x / 64.0).floor() * 64.0, (z / 64.0).floor() * 64.0);
    [(0.0, 0.0), (64.0, 0.0), (0.0, 64.0), (64.0, 64.0)]
        .iter()
        .all(|(a, b)| h(cx + a, cz + b) < sea + 0.2)
}

/// Upward-facing triangles of a builder (skirts are vertical), in the builder's space.
fn tops(b: &MeshBuilder) -> Vec<[Vec3; 3]> {
    b.pos
        .chunks(3)
        .zip(b.nor.chunks(3))
        .filter(|(_, n)| n[0][1] > 1e-4)
        .map(|(p, _)| [Vec3::from(p[0]), Vec3::from(p[1]), Vec3::from(p[2])])
        .collect()
}

/// Coverage counts of sample points (x0 + (i + fx) step, z0 + (k + fz) step) by the
/// triangles' xz projections (+ `off`); points within 1e-6 of an edge are marked -1
/// (ambiguous, ignored).
struct Raster {
    x0: f64,
    z0: f64,
    step: f64,
    nx: usize,
    nz: usize,
    n: Vec<i32>,
}

const FX: f64 = 0.371;
const FZ: f64 = 0.613;

impl Raster {
    fn new(bb: [f64; 4], step: f64) -> Raster {
        let nx = ((bb[1] - bb[0]) / step).floor() as usize;
        let nz = ((bb[3] - bb[2]) / step).floor() as usize;
        Raster {
            x0: bb[0],
            z0: bb[2],
            step,
            nx,
            nz,
            n: vec![0; nx * nz],
        }
    }
    fn at(&self, i: usize, k: usize) -> [f64; 2] {
        [
            self.x0 + (i as f64 + FX) * self.step,
            self.z0 + (k as f64 + FZ) * self.step,
        ]
    }
    fn add(&mut self, tri: &[Vec3; 3], off: [f64; 2]) {
        let p = tri.map(|v| [v.x as f64 + off[0], v.z as f64 + off[1]]);
        let (xa, xb) = (
            p.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min),
            p.iter().map(|q| q[0]).fold(f64::NEG_INFINITY, f64::max),
        );
        let (za, zb) = (
            p.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min),
            p.iter().map(|q| q[1]).fold(f64::NEG_INFINITY, f64::max),
        );
        let i0 = (((xa - self.x0) / self.step - FX).ceil().max(0.0)) as usize;
        let i1 = (((xb - self.x0) / self.step - FX)
            .floor()
            .min(self.nx as f64 - 1.0)) as i64;
        let k0 = (((za - self.z0) / self.step - FZ).ceil().max(0.0)) as usize;
        let k1 = (((zb - self.z0) / self.step - FZ)
            .floor()
            .min(self.nz as f64 - 1.0)) as i64;
        if i1 < 0 || k1 < 0 {
            return;
        }
        let area =
            (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        if area.abs() < 1e-12 {
            return;
        }
        for k in k0..=(k1 as usize) {
            for i in i0..=(i1 as usize) {
                let q = self.at(i, k);
                let e = |a: [f64; 2], b: [f64; 2]| {
                    ((b[0] - a[0]) * (q[1] - a[1]) - (q[0] - a[0]) * (b[1] - a[1])) / area
                };
                let w = [e(p[0], p[1]), e(p[1], p[2]), e(p[2], p[0])];
                let j = k * self.nx + i;
                if w.iter().all(|&v| v > 1e-9) {
                    if self.n[j] >= 0 {
                        self.n[j] += 1;
                    }
                } else if w.iter().all(|&v| v > -1e-9) {
                    self.n[j] = -1;
                }
            }
        }
    }
}

/// The chunk terrain of every chunk the route passes through tiles the chunk's square
/// (inside the near extent) exactly once, apart from deep seabed and portal cuts, and its
/// edge vertices are exactly the ones the far field copies (`seam_points`, `terrain_y`).
#[test]
fn chunk_terrain_tiles_its_square() {
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    let t = road.terrain.as_ref();
    let ext = road_view::near_extent(t.grid());
    let sea = t.sea_level();
    let mut keys = BTreeSet::new();
    let len = t.road_length(0);
    let mut s = 0.0;
    while s <= len {
        let (p, _, _) = t.road_point(0, s, 0.0);
        keys.insert(key_of(p[0], p[1]));
        s += 50.0;
    }
    let (mut checked, mut seabed, mut portal, mut edge_pts) = (0usize, 0usize, 0usize, 0usize);
    for &key in &keys {
        let (kx, kz) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
        let mut tiles = Tiles::chunk([kx, kx + CHUNK, kz, kz + CHUNK]);
        road_view::terrain_mesh(&mut tiles, t, &road.scene, sh, key, 0);
        let mut b = MeshBuilder::new();
        // (the shallow-water band over the sea is not terrain)
        for (_, m) in tiles
            .into_layers()
            .filter(|((_, _, l), _)| *l != road_view::LAYER_WATER)
        {
            b.pos.extend(m.pos);
            b.nor.extend(m.nor);
        }
        let tris = tops(&b);
        let mut r = Raster::new([kx, kx + CHUNK, kz, kz + CHUNK], 2.0);
        for tri in &tris {
            r.add(tri, [0.0, 0.0]);
        }
        for k in 0..r.nz {
            for i in 0..r.nx {
                let q = r.at(i, k);
                let n = r.n[k * r.nx + i];
                let inside = q[0] >= ext[0] && q[0] <= ext[1] && q[1] >= ext[2] && q[1] <= ext[3];
                if n < 0 {
                    continue;
                }
                checked += 1;
                if !inside {
                    assert_eq!(
                        n, 0,
                        "chunk {key:?}: terrain outside the near extent at {q:?}"
                    );
                    continue;
                }
                if n == 1 {
                    continue;
                }
                assert!(n == 0, "chunk {key:?}: {n} layers of terrain at {q:?}");
                if road_view::terrain_y(t, sh, q[0], q[1]) < sea - 1.0 {
                    seabed += 1;
                } else if road_view::near_portal(sh, q[0], q[1]) {
                    portal += 1;
                } else {
                    panic!("chunk {key:?}: no terrain at {q:?}");
                }
            }
        }
        // Edge vertices: bit-identical to what the far field puts on the seam.
        let verts: HashMap<(u32, u32), u32> = tris
            .iter()
            .flatten()
            .map(|p| ((p.x.to_bits(), p.z.to_bits()), p.y.to_bits()))
            .collect();
        let edges = [
            (kx, kz, true, 1),
            (kx, kz + CHUNK, true, -1),
            (kx, kz, false, 1),
            (kx + CHUNK, kz, false, -1),
        ];
        for (x0, z0, along_x, side) in edges {
            for p in seam_points(&road.terrain, sh, x0, z0, CHUNK, along_x, side) {
                if p[0] < ext[0] || p[0] > ext[1] || p[1] < ext[2] || p[1] > ext[3] {
                    continue;
                }
                let y = road_view::terrain_y(t, sh, p[0], p[1]);
                let v = road_view::v3(p[0], y, p[1]);
                match verts.get(&(v.x.to_bits(), v.z.to_bits())) {
                    Some(&yb) => assert_eq!(
                        yb,
                        v.y.to_bits(),
                        "chunk {key:?}: edge vertex {p:?} height {} vs {}",
                        f32::from_bits(yb),
                        v.y
                    ),
                    None => {
                        // A vertex left out at a portal or the deep seabed only.
                        assert!(
                            y < sea - 1.0 || road_view::near_portal(sh, p[0], p[1]),
                            "chunk {key:?}: no terrain vertex at seam point {p:?}"
                        );
                    }
                }
                edge_pts += 1;
            }
        }
    }
    eprintln!(
        "chunk terrain: {} chunks along the route, {checked} sample points (2 m), each covered once except {seabed} deep seabed and {portal} at tunnel portals; {edge_pts} seam vertices bit-identical",
        keys.len()
    );
}

// ---------------------------------------------------------------------------------------
// The streaming, simulated

/// One far mesh built during a simulated run, for the seam checks.
struct FarCheck {
    s: f64,
    centre: [f64; 2],
    holes: BTreeSet<Key>,
}

#[derive(Default)]
struct RunStats {
    chunk_ms: Vec<f64>,
    far_ms: Vec<f64>,
    /// Smallest (time the chunk was first needed - time it was shown) [s] over the chunks
    /// needed after the start, and the station of the car then.
    worst_margin: f64,
    worst_at: f64,
    misses: usize,
    needed: usize,
    rebases: usize,
    max_queue_wait: f64,
    /// Terrain rebuilds (`road_view::FineRadii`): measured build times [ms].
    terrain_ms: Vec<f64>,
    /// Nearest a piece still drawn coarse came to the car while driving [m] (piece middle),
    /// and the station then.
    coarse_near: f64,
    coarse_at: f64,
}

/// Drive along road 0 at `speed` (forward or back) with 16.7 ms frames: the plan, a FIFO
/// queue served by `WORKERS` workers whose job durations are the real build functions'
/// times, measured as they are called. Checks every frame that the shown chunks are the
/// far mesh's holes and that every rebased translation equals (world - origin) exactly;
/// `far_check` gets every far mesh built (with the route station).
fn run(
    road: &Arc<RoadScene>,
    sh: &Arc<road_view::Shared>,
    speed: f64,
    forward: bool,
    mut far_check: impl FnMut(&FarCheck, &MeshBuilder),
) -> RunStats {
    let t = road.terrain.as_ref();
    let len = t.road_length(0);
    let gb = grid_box(road);
    let dt = 1.0 / 60.0;
    let pos = |s: f64| t.road_point(0, s.clamp(0.0, len), 0.0).0;
    let mut plan = Plan::default();
    // Worker pool: free times; jobs in flight with their finish times.
    let mut free = [0.0f64; WORKERS];
    enum J {
        C(Key),
        F(u32, FarCheck),
        T(Key, u64),
    }
    // Per chunk requested: its coarse pieces and those built at 2 m; terrain rebuilds in
    // flight.
    let mut masks: HashMap<Key, (u64, u64)> = HashMap::new();
    let mut terrain_pending: BTreeSet<Key> = BTreeSet::new();
    let mut flight: VecDeque<(f64, J)> = VecDeque::new();
    let mut st = RunStats {
        worst_margin: f64::INFINITY,
        coarse_near: f64::INFINITY,
        ..Default::default()
    };
    let mut origin = [0.0f64; 2];
    let mut origin_set = false;
    // Render-space translations of the entities, kept the way the game keeps them.
    let mut tr: HashMap<Key, Vec3> = HashMap::new();
    let mut far_tr: Option<([f64; 2], Vec3)> = None;
    let mut shown_at: HashMap<Key, f64> = HashMap::new();
    let mut needed_at: HashMap<Key, f64> = HashMap::new();
    let mut late: HashMap<Key, f64> = HashMap::new();
    // M7_STREAM_SLOW=k scales the modelled build times (a slower machine).
    let slow = std::env::var("M7_STREAM_SLOW")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(1.0);
    let mut s = if forward { 0.0 } else { len };
    let mut now = 0.0;
    let mut driving = false;
    let mut settle_frames = 0;
    let mut first_drive = true;
    let mut t_drive = f64::INFINITY;
    let mut preloaded = 0usize;
    loop {
        let p = pos(s);
        let ahead = pos(if forward { s + 1.0 } else { s - 1.0 });
        let v = if driving {
            [(ahead[0] - p[0]) * speed, (ahead[1] - p[1]) * speed]
        } else {
            [0.0, 0.0]
        };
        // The render origin (as `origin::rebase`, before the view stage).
        if !origin_set
            || (p[0] - origin[0]).abs().max((p[1] - origin[1]).abs()) >= crate::origin::REBASE_AT
        {
            let n = crate::origin::snapped(p[0], p[1]);
            if origin_set && n != origin {
                let d = Vec3::new((origin[0] - n[0]) as f32, 0.0, (origin[1] - n[1]) as f32);
                for v in tr.values_mut() {
                    *v += d;
                }
                if let Some((_, v)) = far_tr.as_mut() {
                    *v += d;
                }
                st.rebases += 1;
            }
            origin = n;
            origin_set = true;
        }
        // Results due by now, in finishing order.
        let mut due: Vec<(f64, J)> = Vec::new();
        let mut rest = VecDeque::new();
        while let Some(j) = flight.pop_front() {
            if j.0 <= now {
                due.push(j);
            } else {
                rest.push_back(j);
            }
        }
        flight = rest;
        due.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, j) in due {
            match j {
                J::C(k) => {
                    plan.chunk_done(k, p[0], p[1]);
                }
                J::T(k, fine) => {
                    terrain_pending.remove(&k);
                    if let Some(m) = masks.get_mut(&k) {
                        m.1 = fine;
                    }
                }
                J::F(id, fc) => {
                    if let Some(sw) = plan.far_done(id) {
                        for k in &sw.drop {
                            masks.remove(k);
                            tr.remove(k);
                            shown_at.remove(k);
                            needed_at.remove(k);
                        }
                        for k in &sw.show {
                            shown_at.insert(*k, now);
                            if let Some(tn) = late.remove(k) {
                                st.worst_margin = st.worst_margin.min(tn - now);
                            }
                        }
                        far_tr = Some((
                            fc.centre,
                            Vec3::new(
                                (fc.centre[0] - origin[0]) as f32,
                                0.0,
                                (fc.centre[1] - origin[1]) as f32,
                            ),
                        ));
                    }
                }
            }
        }
        for k in plan.spawn_batch() {
            tr.insert(
                k,
                Vec3::new(
                    (k.0 as f64 * CHUNK - origin[0]) as f32,
                    0.0,
                    (k.1 as f64 * CHUNK - origin[1]) as f32,
                ),
            );
        }
        let (jobs, far) = plan.update(gb, p[0], p[1], v);
        let mut enqueue = |dur: f64, j: J, flight: &mut VecDeque<(f64, J)>, st: &mut RunStats| {
            let w = (0..WORKERS)
                .min_by(|a, b| free[*a].total_cmp(&free[*b]))
                .unwrap();
            let start = free[w].max(now);
            st.max_queue_wait = st.max_queue_wait.max(start - now);
            free[w] = start + dur;
            flight.push_back((start + dur, j));
        };
        for k in jobs {
            let t0 = std::time::Instant::now();
            let coarse = road_view::coarse_mask(t, sh, k);
            let fine = road_view::fine_mask(k, coarse, p[0], p[1]);
            masks.insert(k, (coarse, fine));
            let m = road_view::build_chunk(road, sh, k, fine);
            let ms = t0.elapsed().as_secs_f64() * 1e3;
            let verts: usize = m.iter().map(|x| x.1.count_vertices()).sum();
            drop(m);
            st.chunk_ms.push(ms);
            // The queue runs on the modelled build time (from the mesh's size), not the
            // measured one, so the result does not depend on the machine's load.
            enqueue(
                chunk_cost_ms(verts) * slow / 1e3,
                J::C(k),
                &mut flight,
                &mut st,
            );
        }
        // Terrain rebuilds as `stream` asks for them (of spawned chunks, nearest first).
        if terrain_pending.len() < MAX_TERRAIN_JOBS {
            let mut stale: Vec<(f64, Key, u64)> = plan
                .chunks
                .keys()
                .filter(|k| !terrain_pending.contains(k))
                .filter_map(|k| masks.get(k).map(|m| (k, m)))
                .filter(|(k, m)| road_view::fine_stale(**k, m.0, m.1, p[0], p[1]))
                .map(|(k, m)| (dist_to(*k, p[0], p[1]), *k, road_view::fine_mask(*k, m.0, p[0], p[1])))
                .collect();
            stale.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for (_, k, fine) in stale {
                if terrain_pending.len() >= MAX_TERRAIN_JOBS {
                    break;
                }
                terrain_pending.insert(k);
                let t0 = std::time::Instant::now();
                let m = road_view::build_terrain(road, sh, k, fine);
                st.terrain_ms.push(t0.elapsed().as_secs_f64() * 1e3);
                let verts: usize = m.iter().map(|x| x.1.count_vertices()).sum();
                enqueue(
                    chunk_cost_ms(verts) * slow / 1e3,
                    J::T(k, fine),
                    &mut flight,
                    &mut st,
                );
            }
        }
        if let Some(f) = far {
            let t0 = std::time::Instant::now();
            let b = far_builder(road, sh, f.centre, &f.holes);
            let ms = t0.elapsed().as_secs_f64() * 1e3;
            st.far_ms.push(ms);
            let fc = FarCheck {
                s,
                centre: f.centre,
                holes: f.holes.clone(),
            };
            far_check(&fc, &b);
            enqueue(
                FAR_COST_MS * slow / 1e3,
                J::F(f.id, fc),
                &mut flight,
                &mut st,
            );
        }
        // Invariants: what is shown is exactly what the far mesh on screen cut out; every
        // translation is (world - origin) to the bit.
        if let Some((holes, _)) = &plan.far_built {
            assert_eq!(
                &plan.shown(),
                holes,
                "shown chunks differ from the far mesh's holes at s {s:.0}"
            );
        }
        for (k, v) in &tr {
            let want = Vec3::new(
                (k.0 as f64 * CHUNK - origin[0]) as f32,
                0.0,
                (k.1 as f64 * CHUNK - origin[1]) as f32,
            );
            assert_eq!(
                v.to_array().map(f32::to_bits),
                want.to_array().map(f32::to_bits),
                "chunk {k:?} after rebase"
            );
        }
        if let Some((c, v)) = &far_tr {
            let want = Vec3::new((c[0] - origin[0]) as f32, 0.0, (c[1] - origin[1]) as f32);
            assert_eq!(
                v.to_array().map(f32::to_bits),
                want.to_array().map(f32::to_bits),
                "far mesh after rebase"
            );
        }
        if !driving {
            settle_frames += 1;
            if plan.settled() {
                driving = true;
                t_drive = now;
                eprintln!(
                    "  settled at the start after {settle_frames} frames ({:.2} s)",
                    settle_frames as f64 * dt
                );
            }
            assert!(settle_frames < 3000, "never settled at the start");
        } else {
            // Needed: the chunk under the car and those under the route up to 300 m ahead.
            let mut need = BTreeSet::new();
            for a in (0..=300).step_by(4) {
                let sa = if forward { s + a as f64 } else { s - a as f64 };
                if !(0.0..=len).contains(&sa) {
                    break;
                }
                let q = pos(sa);
                need.insert(key_of(q[0], q[1]));
            }
            for k in need {
                if needed_at.contains_key(&k) {
                    continue;
                }
                needed_at.insert(k, now);
                if first_drive {
                    // Loaded before the start (the game waits for these).
                    continue;
                }
                st.needed += 1;
                match shown_at.get(&k) {
                    // Shown while standing at the start: no information about the
                    // streaming's speed.
                    Some(&ts) if ts <= t_drive => preloaded += 1,
                    Some(&ts) => {
                        if now - ts < st.worst_margin {
                            st.worst_margin = now - ts;
                            st.worst_at = s;
                        }
                    }
                    None => {
                        st.misses += 1;
                        late.insert(k, now);
                    }
                }
            }
            // The nearest piece of a shown chunk still drawn coarse.
            for (k, c) in &plan.chunks {
                let Some(&(coarse, fine)) = masks.get(k).filter(|_| c.shown) else { continue };
                for i in 0..64 {
                    if coarse >> i & 1 == 1 && fine >> i & 1 == 0 {
                        let m = [
                            k.0 as f64 * CHUNK + ((i % 8) as f64 + 0.5) * road_view::PIECE,
                            k.1 as f64 * CHUNK + ((i / 8) as f64 + 0.5) * road_view::PIECE,
                        ];
                        let d = (m[0] - p[0]).hypot(m[1] - p[1]);
                        if d < st.coarse_near {
                            st.coarse_near = d;
                            st.coarse_at = s;
                        }
                    }
                }
            }
            first_drive = false;
            s += if forward { speed * dt } else { -speed * dt };
            if !(0.0..=len).contains(&s) {
                break;
            }
        }
        now += dt;
    }
    st.needed -= preloaded;
    st
}

/// Modelled chunk build time [ms] from its vertex count: about three times a fit of the
/// measured times on an idle M-series machine (0.66 ms + 0.060 us per vertex; the
/// measured times stay in the report).
fn chunk_cost_ms(verts: usize) -> f64 {
    2.0 + 0.2e-3 * verts as f64
}

/// Modelled far-mesh build time [ms] (measured: 10 ms median, 14 ms max).
const FAR_COST_MS: f64 = 30.0;

fn pct(v: &[f64], q: f64) -> f64 {
    let mut v = v.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * q).round() as usize]
}

/// 200 km/h along the whole route, both ways, with modelled build times (deterministic;
/// `M7_STREAM_SLOW=k` scales them): the chunk
/// under the car and those covering the route 300 m ahead are always shown in time, and
/// the terrain rebuilds around the car (`road_view::FineRadii`) keep every piece within
/// `near` of it at 2 m (to half a piece: distances are to the piece's middle).
#[test]
fn streaming_keeps_up_at_200_kmh() {
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    let speed = 200.0 / 3.6;
    for forward in [true, false] {
        let st = run(road, sh, speed, forward, |_, _| {});
        eprintln!(
            "200 km/h {}: {} chunks built, {:.1} ms median / {:.1} ms p95 / {:.1} ms max; {} terrain rebuilds ({:.1} per km), {:.1} ms median / {:.1} ms max; nearest coarse piece {:.0} m (s {:.0}); {} far meshes, {:.1} ms median / {:.1} ms max; longest queue wait {:.0} ms; {} rebases; {} chunks needed, {} late; worst margin {:.2} s ({:.0} m beyond the 300 m look-ahead, car at s {:.0})",
            if forward { "Tusa -> Cefalu" } else { "Cefalu -> Tusa" },
            st.chunk_ms.len(),
            pct(&st.chunk_ms, 0.5),
            pct(&st.chunk_ms, 0.95),
            pct(&st.chunk_ms, 1.0),
            st.terrain_ms.len(),
            st.terrain_ms.len() as f64 / (road.terrain.road_length(0) / 1000.0),
            pct(&st.terrain_ms, 0.5),
            pct(&st.terrain_ms, 1.0),
            st.coarse_near,
            st.coarse_at,
            st.far_ms.len(),
            pct(&st.far_ms, 0.5),
            pct(&st.far_ms, 1.0),
            st.max_queue_wait * 1e3,
            st.rebases,
            st.needed,
            st.misses,
            st.worst_margin,
            st.worst_margin * speed,
            st.worst_at,
        );
        assert!(st.rebases > 10);
        assert_eq!(st.misses, 0, "chunks not shown in time");
        assert!(st.worst_margin > 0.0);
        assert!(!st.terrain_ms.is_empty(), "no terrain rebuilds");
        let near = road_view::fine_radii().near;
        assert!(
            st.coarse_near > near - 0.5 * road_view::PIECE,
            "a coarse piece {:.0} m from the car at s {:.0}",
            st.coarse_near,
            st.coarse_at
        );
    }
}

/// Check one far mesh against its holes: every ground point (4 m samples) around the loaded
/// chunks is covered by exactly one of a shown chunk's terrain (inside the near extent) or
/// the far mesh (or is sea), and every far vertex on a cut-out's border has the chunk
/// terrain's height, to the bit. Returns (points checked, seam vertices, largest height
/// step of the old seam, a 64 m far edge against the chunk terrain's edge vertices).
fn check_seam(
    road: &RoadScene,
    sh: &road_view::Shared,
    centre: [f64; 2],
    holes: &BTreeSet<Key>,
    b: &MeshBuilder,
) -> (usize, usize, f64) {
    let t = road.terrain.as_ref();
    let g = t.grid();
    let ext = road_view::near_extent(g);
    if holes.is_empty() {
        return (0, 0, 0.0);
    }
    let bb = holes.iter().fold(
        [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, k| {
            let (x, z) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
            [
                b[0].min(x - 256.0),
                b[1].max(x + 512.0),
                b[2].min(z - 256.0),
                b[3].max(z + 512.0),
            ]
        },
    );
    // Holes stay well inside the fine (64 m) part of the far field.
    assert!(
        bb[0] > centre[0] - INNER
            && bb[1] < centre[0] + INNER
            && bb[2] > centre[1] - INNER
            && bb[3] < centre[1] + INNER
    );
    let mut r = Raster::new(bb, 4.0);
    let tris = tops(b);
    for tri in &tris {
        r.add(tri, centre);
    }
    let mut checked = 0;
    for k in 0..r.nz {
        for i in 0..r.nx {
            let n = r.n[k * r.nx + i];
            if n < 0 {
                continue;
            }
            let q = r.at(i, k);
            if !(q[0] >= g.x0 && q[0] <= g.x_max() && q[1] >= g.z0 && q[1] <= g.z_max()) {
                continue;
            }
            let near = holes.contains(&key_of(q[0], q[1]))
                && q[0] >= ext[0]
                && q[0] <= ext[1]
                && q[1] >= ext[2]
                && q[1] <= ext[3];
            let cover = n + near as i32;
            checked += 1;
            if cover == 1 || (cover == 0 && far_sea_cell(road, q[0], q[1])) {
                continue;
            }
            panic!(
                "far centre {centre:?}: point {q:?} covered {cover} times (far {n}, chunk {near})"
            );
        }
    }
    // Seam vertices.
    let on_border = |x: f64, z: f64| -> bool {
        // On the border of a cut-out cell: some 64 m cell touching (x, z) is cut, another
        // is not.
        let cut = |cx: f64, cz: f64| far_hole(holes, ext, cx, cz, 64.0);
        let (fx, fz) = ((x / 64.0).floor() * 64.0, (z / 64.0).floor() * 64.0);
        let on_x = x == fx;
        let on_z = z == fz;
        let mut cells = vec![(fx, fz)];
        if on_x {
            cells.push((fx - 64.0, fz));
        }
        if on_z {
            cells.push((fx, fz - 64.0));
        }
        if on_x && on_z {
            cells.push((fx - 64.0, fz - 64.0));
        }
        let c: Vec<bool> = cells.iter().map(|&(a, b)| cut(a, b)).collect();
        c.contains(&true) && c.contains(&false)
    };
    let ox = centre[0] as f32;
    let oz = centre[1] as f32;
    let mut seam = 0;
    for tri in &tris {
        for p in tri {
            let (x, z) = ((p.x + ox) as f64, (p.z + oz) as f64);
            if !on_border(x, z) {
                continue;
            }
            seam += 1;
            let want = road_view::v3(x, road_view::terrain_y(t, sh, x, z), z);
            assert_eq!(
                p.y.to_bits(),
                want.y.to_bits(),
                "seam vertex at ({x}, {z}): far {} vs chunk {}",
                p.y,
                want.y
            );
            assert_eq!((p.x + ox).to_bits(), want.x.to_bits());
            assert_eq!((p.z + oz).to_bits(), want.z.to_bits());
        }
    }
    // What the old seam had: a straight 64 m far edge on the lidar grid (no curvature
    // lowering counted) against the chunk terrain's edge vertices.
    let mut old = 0.0f64;
    for k in holes {
        let (kx, kz) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
        for (x0, z0, along_x, side) in [
            (kx, kz, true, 1),
            (kx, kz + CHUNK, true, -1),
            (kx, kz, false, 1),
            (kx + CHUNK, kz, false, -1),
        ] {
            for p in seam_points(&road.terrain, sh, x0, z0, CHUNK, along_x, side) {
                let u = if along_x { p[0] } else { p[1] };
                let a = (u / 64.0).floor() * 64.0;
                let f = (u - a) / 64.0;
                let at = |u: f64| {
                    if along_x {
                        g.sample(u, p[1])
                    } else {
                        g.sample(p[0], u)
                    }
                };
                let lin = at(a) + (at(a + 64.0) - at(a)) * f;
                old = old.max((lin - road_view::terrain_y(t, sh, p[0], p[1])).abs());
            }
        }
    }
    (checked, seam, old)
}

/// The near / far seam is watertight along the whole route at 200 km/h (every far mesh
/// built, i.e. every load / unload state shown, checked every 100 m of travel, across
/// render-origin rebases), and for arbitrary cut-out sets every kilometre.
#[test]
fn near_far_seam_is_watertight() {
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    let mut next = 0.0;
    let (mut meshes, mut points, mut seam, mut old) = (0usize, 0usize, 0usize, 0.0f64);
    let st = run(road, sh, 200.0 / 3.6, true, |fc, b| {
        if fc.s < next {
            return;
        }
        next = fc.s + 100.0;
        let (c, sv, o) = check_seam(road, sh, fc.centre, &fc.holes, b);
        meshes += 1;
        points += c;
        seam += sv;
        old = old.max(o);
    });
    assert!(meshes > 200, "{meshes} far meshes checked");
    // Arbitrary hole sets (any half-loaded state): a pseudo-random half of the wanted
    // chunks, every kilometre.
    let t = road.terrain.as_ref();
    let mut s = 500.0;
    let mut odd = 0;
    while s < t.road_length(0) {
        let p = t.road_point(0, s, 0.0).0;
        let holes: BTreeSet<Key> = wanted_from(grid_box(road), p[0], p[1], LOAD, p)
            .into_iter()
            .filter(|k| road_view::hash(k.0 as i64 * 31 + s as i64, k.1 as i64) < 0.5)
            .collect();
        let centre = crate::origin::snapped(p[0], p[1]);
        let b = far_builder(road, sh, centre, &holes);
        let (c, sv, _) = check_seam(road, sh, centre, &holes, &b);
        points += c;
        seam += sv;
        odd += 1;
        s += 1000.0;
    }
    eprintln!(
        "seam: {meshes} far meshes from the 200 km/h run ({} rebases) + {odd} with random cut-out sets; {points} ground points (4 m) each covered exactly once; {seam} seam vertices with the chunk terrain's height to the bit (0 m step); the old 64 m far edge differed by up to {old:.2} m",
        st.rebases
    );
}

/// Near and far colours agree at the seam: the far field's vertex colour on a cut-out's
/// border against the mean colour of the chunk terrain's triangles touching it.
#[test]
fn seam_colours_match() {
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    let t = road.terrain.as_ref();
    let p = t.road_point(0, 16499.0, 0.0).0;
    let key = key_of(p[0], p[1]);
    let holes: BTreeSet<Key> = [key].into_iter().collect();
    let centre = crate::origin::snapped(p[0], p[1]);
    let far = far_builder(road, sh, centre, &holes);
    let (kx, kz) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
    let mut tiles = Tiles::chunk([kx, kx + CHUNK, kz, kz + CHUNK]);
    road_view::terrain_mesh(&mut tiles, t, &road.scene, sh, key, 0);
    let mut near = MeshBuilder::new();
    for (_, m) in tiles
        .into_layers()
        .filter(|((_, _, l), _)| *l != road_view::LAYER_WATER)
    {
        near.pos.extend(m.pos);
        near.nor.extend(m.nor);
        near.col.extend(m.col);
    }
    // Mean colour of the near triangles with a vertex at each point.
    let mut near_at: HashMap<(u32, u32), ([f32; 3], f32)> = HashMap::new();
    for ((p, n), c) in near
        .pos
        .chunks(3)
        .zip(near.nor.chunks(3))
        .zip(near.col.chunks(3))
    {
        if n[0][1] <= 1e-4 {
            continue;
        }
        for v in p {
            let e = near_at
                .entry((v[0].to_bits(), v[2].to_bits()))
                .or_insert(([0.0; 3], 0.0));
            for j in 0..3 {
                e.0[j] += c[0][j];
            }
            e.1 += 1.0;
        }
    }
    let (ox, oz) = (centre[0] as f32, centre[1] as f32);
    let (mut n, mut sum, mut worst) = (0usize, 0.0f32, 0.0f32);
    for ((p, nr), c) in far.pos.iter().zip(&far.nor).zip(&far.col) {
        if nr[1] <= 1e-4 {
            continue;
        }
        let k = ((p[0] + ox).to_bits(), (p[2] + oz).to_bits());
        if let Some((acc, cnt)) = near_at.get(&k) {
            let d = (0..3)
                .map(|j| (acc[j] / cnt - c[j]).abs())
                .fold(0.0, f32::max);
            sum += d;
            worst = worst.max(d);
            n += 1;
        }
    }
    let mean = sum / n.max(1) as f32;
    eprintln!("seam colours at Ponte Arancio: {n} shared vertices, far vs near mean colour differs by {mean:.3} on average, {worst:.3} at most (0..1 per channel)");
    assert!(n > 100);
    assert!(mean < 0.05, "mean colour step {mean}");
}

/// What `low` quality submits in the main pass around a point, from the scene data alone
/// (no window): the chunks within the `low` load radius whose square meets the chase
/// camera's horizontal view (the 62 deg vertical field of view at 16:9 is about 95 deg
/// across; 110 deg is taken), and of those the draw groups within their visibility range.
/// Returns (mesh draws, triangles). The terrain is counted at its full resolution (`low`
/// coarsens it away from the roads by itself), so this errs on the high side.
fn low_view_load(
    road: &RoadScene,
    sh: &road_view::Shared,
    p: [f64; 2],
    dir: [f64; 2],
    cache: &mut HashMap<Key, Vec<(u8, usize)>>,
) -> (usize, usize) {
    let preset = crate::quality::Preset::Low;
    let (load, _) = preset.radii();
    // The chase camera's 60 degrees vertical at 16:9: 45.7 degrees each side.
    let half = 46f64.to_radians();
    let mut draws = 0;
    let mut tris = 0;
    for k in wanted_from(grid_box(road), p[0], p[1], load, p) {
        // In view when a point of the square's edges (every 32 m) is within the wedge (or
        // the camera is inside it).
        let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
        let pts: Vec<[f64; 2]> = (0..8)
            .flat_map(|i| {
                let u = i as f64 * 32.0;
                [
                    [x0 + u, z0],
                    [x0 + CHUNK, z0 + u],
                    [x0 + CHUNK - u, z0 + CHUNK],
                    [x0, z0 + CHUNK - u],
                ]
            })
            .collect();
        let inside = dist_to(k, p[0], p[1]) == 0.0;
        let seen = inside
            || pts.iter().any(|q| {
                let (dx, dz) = (q[0] - p[0], q[1] - p[1]);
                let l = dx.hypot(dz).max(1e-9);
                ((dx * dir[0] + dz * dir[1]) / l).acos() <= half
            });
        if !seen {
            continue;
        }
        let groups = cache.entry(k).or_insert_with(|| {
            let fine = road_view::fine_mask(k, road_view::coarse_mask(&road.terrain, sh, k), p[0], p[1]);
            merge_groups(road_view::build_chunk(road, sh, k, fine))
                .into_iter()
                .map(|(g, _, n)| (g, n))
                .collect()
        });
        for &(g, n) in groups.iter() {
            if let Some(r) = preset.range(g) {
                // The visibility range's far end, measured to the chunk's square.
                if dist_to(k, p[0], p[1]) > (r + 240.0) as f64 {
                    continue;
                }
            }
            draws += 1;
            tris += n;
        }
    }
    // The far field (one draw, about 20 k triangles in view on `low`).
    (draws + 1, tris + FAR_LOW_TRIS)
}

/// The far field's triangles in view on `low` (the bench's "other": far field and car).
const FAR_LOW_TRIS: usize = 20_000;

/// The `low` preset's per-frame budget in the main pass, checked without a window at every
/// named place on the route (the villages and Cefalù included) and every 2 km between,
/// looking both ways along the road. `low` draws no shadows, so the main pass is all. The
/// count is pessimistic: a chunk group counts whole once any of it is in view.
/// `cargo test --release -p m7-app low_quality_budget -- --nocapture` prints the table.
#[test]
fn low_quality_budget() {
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu scene not baked: skipped");
        return;
    };
    road_view::LOW_HERE.with(|c| c.set(true));
    let t = road.terrain.as_ref();
    let ss = t.samples(0);
    let (s0, s1) = (
        ss.first().map_or(0.0, |q| q.s) + 100.0,
        ss.last().map_or(0.0, |q| q.s) - 100.0,
    );
    let mut at: Vec<(String, f64)> = road
        .scene
        .places
        .iter()
        .map(|p| (p.name.clone(), p.s))
        .collect();
    let mut s = s0;
    while s < s1 {
        at.push((format!("km {:.0}", s / 1000.0), s));
        s += 2000.0;
    }
    let mut cache = HashMap::new();
    let mut tri_at: Vec<(String, usize)> = Vec::new();
    let (mut worst_d, mut worst_t) = ((0, String::new()), (0, String::new()));
    for (name, s) in &at {
        let (p, yaw, _) = t.road_point(0, s.clamp(s0, s1), 0.0);
        for flip in [0.0, std::f64::consts::PI] {
            let y = yaw + flip;
            let (d, n) = low_view_load(road, sh, p, [y.cos(), -y.sin()], &mut cache);
            eprintln!(
                "low budget: {name:>22} yaw {:4.0}: {d:3} draws, {:4}k triangles",
                y.to_degrees(),
                n / 1000
            );
            tri_at.push((name.clone(), n));
            if d > worst_d.0 {
                worst_d = (d, name.clone());
            }
            if n > worst_t.0 {
                worst_t = (n, name.clone());
            }
        }
    }
    let over: Vec<&(String, usize)> = tri_at
        .iter()
        .filter(|(_, n)| *n as u64 > crate::bench::BUDGET_TRIS)
        .collect();
    eprintln!(
        "low budget: worst {} draws ({}), {}k triangles ({}); over {}k triangles: {over:?}",
        worst_d.0,
        worst_d.1,
        worst_t.0 / 1000,
        worst_t.1,
        crate::bench::BUDGET_TRIS / 1000
    );
    assert!(
        worst_d.0 as u64 <= crate::bench::BUDGET_DRAWS,
        "draw calls {} at {} over the low budget",
        worst_d.0,
        worst_d.1
    );
    assert!(
        worst_t.0 as u64 <= crate::bench::BUDGET_TRIS,
        "triangles {} at {} over the low budget",
        worst_t.0,
        worst_t.1
    );
}

/// Wherever two terrain pieces of different resolution meet (inside a chunk or across a
/// chunk's border, full and `low` geometry), every vertex of the finer edge either lies on
/// the coarser edge or a skirt covers the gap: the finer piece's skirt reaches under the
/// coarser edge where the finer vertex stands over it, the coarser piece's under the finer
/// vertex where the coarser edge runs over it (`road_view::skirt_depth`; thin cracks of sky
/// on steep hillsides under the 3 m skirts were the cause; `low` only over 0.25 m). Pieces
/// within 384 m of road 0 every 1 km.
#[test]
fn resolution_borders_are_closed() {
    let Some((road, sh)) = scene() else {
        eprintln!("no tusa-cefalu scene: skipped");
        return;
    };
    let t = road.terrain.as_ref();
    let ext = road_view::near_extent(t.grid());
    const P: f64 = road_view::PIECE;
    let mut seen = std::collections::HashSet::new();
    let (mut pairs, mut checked, mut open) =
        (std::collections::BTreeMap::new(), 0usize, Vec::new());
    for low in [false, true] {
        road_view::LOW_HERE.with(|c| c.set(low));
        seen.clear();
        let len = t.road_length(0);
        let mut s = 0.0;
        while s < len {
            let (p, _, _) = t.road_point(0, s, 0.0);
            let (cx, cz) = ((p[0] / P).floor() as i64, (p[1] / P).floor() as i64);
            for dz in -12..12 {
                for dx in -12..12 {
                    let (ix, iz) = (cx + dx, cz + dz);
                    if !seen.insert((ix, iz)) {
                        continue;
                    }
                    let (ax, az) = (ix as f64 * P, iz as f64 * P);
                    if ax < ext[0] || ax + 2.0 * P > ext[1] || az < ext[2] || az + 2.0 * P > ext[3]
                    {
                        continue;
                    }
                    let ra0 = road_view::piece_res(t, sh, ax, az);
                    // (edge 1 of this piece against edge 0 of the one at z + P; edge 3
                    // against edge 2 of the one at x + P; each also at 2 m, as near the
                    // car: `road_view::FineRadii`)
                    for (ka, kb, bx, bz) in [(1usize, 0usize, ax, az + P), (3, 2, ax + P, az)] {
                        let rb0 = road_view::piece_res(t, sh, bx, bz);
                        let mut combos = vec![(ra0, rb0), (2.0, rb0), (ra0, 2.0)];
                        combos.dedup();
                        for (ra, rb) in combos {
                            if ra == rb {
                                continue;
                            }
                            *pairs
                                .entry(((ra.min(rb)) as u32, (ra.max(rb)) as u32, low))
                                .or_insert(0usize) += 1;
                            let (fine, coarse) = if ra < rb {
                                ((ax, az, ra, ka, rb), (bx, bz, rb, kb, ra))
                            } else {
                                ((bx, bz, rb, kb, ra), (ax, az, ra, ka, rb))
                            };
                            let at = |k: usize, x0: f64, z0: f64, u: f64| match k {
                                0 => [x0 + u, z0],
                                1 => [x0 + u, z0 + P],
                                2 => [x0, z0 + u],
                                _ => [x0 + P, z0 + u],
                            };
                            let hy = |q: [f64; 2]| road_view::terrain_y(t, sh, q[0], q[1]);
                            let mut u = 0.0;
                            while u <= P + 1e-9 {
                                let hf = hy(at(fine.3, fine.0, fine.1, u));
                                let c0 = ((u / coarse.2).floor() * coarse.2).min(P - coarse.2);
                                let f = (u - c0) / coarse.2;
                                let hc = hy(at(coarse.3, coarse.0, coarse.1, c0))
                                    + f * (hy(at(coarse.3, coarse.0, coarse.1, c0 + coarse.2))
                                        - hy(at(coarse.3, coarse.0, coarse.1, c0)));
                                let g = hf - hc;
                                checked += 1;
                                let ok = if g > 0.02 {
                                    // (the finer piece's skirt under its segments at u)
                                    let e =
                                        ((u / fine.2).round() as usize).min((P / fine.2) as usize - 1);
                                    road_view::skirt_depth(
                                        t, sh, fine.0, fine.1, fine.2, fine.4, fine.3, e,
                                    ) >= g
                                } else if g < -0.02 && !(low && g > -0.25) {
                                    // (`low` leaves out the coarser piece's skirt where its edge
                                    // runs at most 0.25 m over the finer one's vertices: its
                                    // triangle budget)
                                    let e = ((c0 / coarse.2).round() as usize)
                                        .min((P / coarse.2) as usize - 1);
                                    road_view::skirt_depth(
                                        t, sh, coarse.0, coarse.1, coarse.2, coarse.4, coarse.3, e,
                                    ) >= -g
                                } else {
                                    true
                                };
                                if !ok {
                                    open.push((
                                        low,
                                        at(fine.3, fine.0, fine.1, u),
                                        fine.2,
                                        coarse.2,
                                        g,
                                    ));
                                }
                                u += fine.2;
                            }
                        }
                    }
                }
            }
            s += 1000.0;
        }
    }
    road_view::LOW_HERE.with(|c| c.set(false));
    eprintln!(
        "resolution pairs (fine, coarse, low): {pairs:?}; {checked} border vertices; open {}: {:?}",
        open.len(),
        &open[..open.len().min(8)]
    );
    assert!(checked > 1000, "too few border vertices");
    assert!(
        open.is_empty(),
        "{} border vertices with a gap no skirt covers",
        open.len()
    );
}

/// The fine masks as `stream` keeps them (a chunk's built when it loads, rebuilt at once
/// when stale), every piece coarse, the car driving straight across the chunk grid in 1 m
/// steps (along x, diagonally, along -z), full and `low` geometry: no piece within `near`
/// is ever coarse and none beyond `far` at 2 m, a rebuilt chunk is not stale, and the
/// rebuilds stay few (each brings a batch of rows, not one piece).
#[test]
fn fine_masks_follow_the_car() {
    for low in [false, true] {
        road_view::LOW_HERE.with(|c| c.set(low));
        let r = road_view::fine_radii();
        for dir in [[1.0, 0.0], [0.6, 0.8], [0.0, -1.0]] {
            let mut masks: HashMap<Key, u64> = HashMap::new();
            let (len, mut u, mut rebuilds) = (3000.0, 0.0, 0usize);
            while u < len {
                let (x, z) = (100.0 + dir[0] * u, -50.0 + dir[1] * u);
                let world = [-1e9, 1e9, -1e9, 1e9];
                for k in wanted_from(world, x, z, r.far + CHUNK, [x, z]) {
                    let fine = masks
                        .entry(k)
                        .or_insert_with(|| road_view::fine_mask(k, u64::MAX, x, z));
                    if road_view::fine_stale(k, u64::MAX, *fine, x, z) {
                        *fine = road_view::fine_mask(k, u64::MAX, x, z);
                        rebuilds += 1;
                        assert!(!road_view::fine_stale(k, u64::MAX, *fine, x, z));
                    }
                    for i in 0..64 {
                        let m = road_view::piece_mid(k, i);
                        let d = (m[0] - x).hypot(m[1] - z);
                        if *fine >> i & 1 == 1 {
                            assert!(d <= r.far, "{k:?} piece {i} fine at {d:.0} m");
                        } else {
                            assert!(d >= r.near, "{k:?} piece {i} coarse at {d:.0} m");
                        }
                    }
                }
                u += 1.0;
            }
            let per_km = rebuilds as f64 / (len / 1000.0);
            eprintln!(
                "fine masks ({}), heading {dir:?}: {per_km:.1} terrain rebuilds per km",
                if low { "low" } else { "full" }
            );
            assert!(per_km < 80.0, "{per_km:.1} terrain rebuilds per km");
        }
    }
    road_view::LOW_HERE.with(|c| c.set(false));
}

/// Around the car off the road the drawn terrain is the ground the physics has: inside
/// every terrain triangle of the pieces well within `near` of car positions 120 m either
/// side of road 0 every 1.5 km, on natural ground (no road's embankment or cut at the
/// point or the triangle's corners, no deck, junction or tunnel portal, no corner the mesh
/// pulls under a retaining wall's top: `terrain_y`), the triangle's height equals
/// `SceneTerrain::ground_at` to 1 cm. Prints the gap the same pieces have at their
/// distance-from-road resolution for comparison, and the gap on ground a road shaped
/// (embankments are not planar over a 2 m triangle; not checked).
#[test]
fn fine_terrain_is_the_physics_ground() {
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    let t = road.terrain.as_ref();
    let near = road_view::fine_radii().near;
    let sea = t.sea_level();
    let len = t.road_length(0);
    let plain = |x: f64, z: f64| (t.ground_at(x, z) - t.natural(x, z)).abs() < 1e-6;
    // (points, worst gap, gaps over 0.3 m): fine on natural ground, by distance from the
    // roads on natural ground, fine on shaped ground
    let mut stats = [(0usize, 0.0f64, 0usize); 3];
    let mut worst_at = [[0.0f64; 2]; 3];
    let mut s = 500.0;
    while s < len {
        for side in [-1.0, 1.0] {
            let (c, _, _) = t.road_point(0, s, side * 120.0);
            for k in wanted_from(grid_box(road), c[0], c[1], near, c) {
                let coarse = road_view::coarse_mask(t, sh, k);
                let fine = road_view::fine_mask(k, coarse, c[0], c[1]);
                for (j, mask) in [fine, 0].into_iter().enumerate() {
                    let (kx, kz) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
                    let mut tiles = Tiles::chunk([kx, kx + CHUNK, kz, kz + CHUNK]);
                    road_view::terrain_mesh(&mut tiles, t, &road.scene, sh, k, mask);
                    for ((_, _, l), b) in tiles.into_layers() {
                        if l != 0 {
                            continue;
                        }
                        for tri in tops(&b) {
                            // (corners the mesh pulls under a wall's top, a formation's edge
                            // or over a bore on purpose)
                            if tri.iter().any(|v| {
                                (v.y as f64 - t.ground_at(v.x as f64, v.z as f64)).abs() > 1e-3
                            }) {
                                continue;
                            }
                            let corners_plain =
                                tri.iter().all(|v| plain(v.x as f64, v.z as f64));
                            for w in [[1.0 / 3.0; 3], [0.6, 0.2, 0.2], [0.2, 0.6, 0.2], [0.2, 0.2, 0.6]] {
                                let q = tri[0] * w[0] as f32 + tri[1] * w[1] as f32 + tri[2] * w[2] as f32;
                                let (x, z) = (q.x as f64, q.z as f64);
                                if (x - c[0]).hypot(z - c[1]) > near - road_view::PIECE
                                    || t.level_at(x, z).is_some()
                                    || t.patch_sdf(x, z).is_some()
                                    || road_view::near_portal(sh, x, z)
                                {
                                    continue;
                                }
                                let g = t.ground_at(x, z);
                                if g < sea - 3.0 {
                                    continue;
                                }
                                let natural = corners_plain && plain(x, z);
                                let i = match (j, natural) {
                                    (0, true) => 0,
                                    (1, true) => 1,
                                    (0, false) => 2,
                                    _ => continue,
                                };
                                let e = (q.y as f64 - g).abs();
                                let st = &mut stats[i];
                                st.0 += 1;
                                if e > st.1 {
                                    st.1 = e;
                                    worst_at[i] = [x, z];
                                }
                                if e > 0.3 {
                                    st.2 += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        s += 1500.0;
    }
    for (i, name) in [
        "natural ground, 2 m near the car",
        "natural ground, by distance from the roads",
        "ground shaped by a road, 2 m near the car",
    ]
    .iter()
    .enumerate()
    {
        let (n, w, big) = stats[i];
        eprintln!(
            "drawn terrain vs physics ground, {name}: {n} points, worst {w:.3} m at ({:.0}, {:.0}), {:.3}% over 0.3 m",
            worst_at[i][0],
            worst_at[i][1],
            100.0 * big as f64 / n.max(1) as f64
        );
    }
    assert!(stats[0].0 > 10_000, "too few points checked");
    assert!(
        stats[0].1 < 0.01,
        "drawn terrain {:.3} m off the physics ground at {:?}",
        stats[0].1,
        worst_at[0]
    );
}
