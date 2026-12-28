//! Headless tests of the streaming: the near / far seam (coverage and heights, along the
//! route, mid-load and after render-origin rebases) and keeping up at 200 km/h with
//! modelled chunk and far-mesh build times. They need the baked tusa-cefalu scene and are
//! skipped without it.

use super::*;
use crate::place::Place;
use crate::road_view::{self, Tiles};
use std::collections::VecDeque;
use std::sync::OnceLock;

fn scene() -> Option<&'static (Arc<RoadScene>, Arc<road_view::Shared>)> {
    static S: OnceLock<Option<(Arc<RoadScene>, Arc<road_view::Shared>)>> = OnceLock::new();
    let s = S.get_or_init(|| {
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
                    scene: scene.into(),
                    terrain,
                    path,
                    file: Default::default(),
                }))
            })?;
        let sh = Arc::new(road_view::shared(&road.terrain, &road.scene));
        Some((road, sh))
    })
    .as_ref();
    if s.is_none() {
        // (every test that needs the scene says so)
        eprintln!(
            "*** SKIPPED {}: tusa-cefalu.m7scene not found, nothing checked ***",
            std::thread::current().name().unwrap_or("a scene check")
        );
    }
    s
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

/// The highest of the triangles' surfaces over a point (xz), bucketed in 4 m cells from
/// `o` (the terrain mesh as built).
struct MeshHeight {
    o: [f64; 2],
    cells: HashMap<(i64, i64), Vec<[[f64; 3]; 3]>>,
}

impl MeshHeight {
    fn new(tris: &[[Vec3; 3]], o: [f64; 2]) -> MeshHeight {
        let mut cells: HashMap<(i64, i64), Vec<[[f64; 3]; 3]>> = HashMap::new();
        for tri in tris {
            let q = tri.map(|v| [v.x as f64, v.y as f64, v.z as f64]);
            let (xa, xb) = (
                q.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min),
                q.iter().map(|v| v[0]).fold(f64::NEG_INFINITY, f64::max),
            );
            let (za, zb) = (
                q.iter().map(|v| v[2]).fold(f64::INFINITY, f64::min),
                q.iter().map(|v| v[2]).fold(f64::NEG_INFINITY, f64::max),
            );
            for i in ((xa - o[0]) / 4.0).floor() as i64..=((xb - o[0]) / 4.0).floor() as i64 {
                for k in ((za - o[1]) / 4.0).floor() as i64..=((zb - o[1]) / 4.0).floor() as i64 {
                    cells.entry((i, k)).or_default().push(q);
                }
            }
        }
        MeshHeight { o, cells }
    }

    fn at(&self, x: f64, z: f64) -> Option<f64> {
        let key = (
            ((x - self.o[0]) / 4.0).floor() as i64,
            ((z - self.o[1]) / 4.0).floor() as i64,
        );
        let mut best: Option<f64> = None;
        for q in self.cells.get(&key)? {
            let d = (q[1][0] - q[0][0]) * (q[2][2] - q[0][2])
                - (q[2][0] - q[0][0]) * (q[1][2] - q[0][2]);
            if d.abs() < 1e-9 {
                continue;
            }
            let w1 =
                ((x - q[0][0]) * (q[2][2] - q[0][2]) - (q[2][0] - q[0][0]) * (z - q[0][2])) / d;
            let w2 =
                ((q[1][0] - q[0][0]) * (z - q[0][2]) - (x - q[0][0]) * (q[1][2] - q[0][2])) / d;
            let w0 = 1.0 - w1 - w2;
            if w0 > -1e-6 && w1 > -1e-6 && w2 > -1e-6 {
                let y = w0 * q[0][1] + w1 * q[1][1] + w2 * q[2][1];
                best = Some(best.map_or(y, |b: f64| b.max(y)));
            }
        }
        best
    }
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
        road_view::terrain_mesh(&mut tiles, t, &road.scene, sh, key);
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
                let y = road_view::drawn_y(t, sh, p[0], p[1]);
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
}

/// Drive along road 0 at `speed` (forward or back) with 16.7 ms frames: the plan, a FIFO
/// queue served by `WORKERS` workers whose job durations are modelled (`chunk_cost_ms`,
/// `FAR_COST_MS`); the real build functions' times are measured for the report. Checks every
/// frame that the shown chunks are the far mesh's holes and that every rebased translation
/// equals (world - origin) exactly; `far_check` gets every far mesh built (with the route
/// station).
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
    }
    let mut flight: VecDeque<(f64, J)> = VecDeque::new();
    let mut st = RunStats {
        worst_margin: f64::INFINITY,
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
                J::F(id, fc) => {
                    if let Some(sw) = plan.far_done(id) {
                        for k in &sw.drop {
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
            let m = road_view::build_chunk(road, sh, k);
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

/// 200 km/h along the whole route, from its end back to its start, with modelled build times
/// (deterministic; `M7_STREAM_SLOW=k` scales them): the chunk under the car and those covering
/// the route 300 m ahead are always shown in time. The way out is held to the same in
/// `near_far_seam_is_watertight`, which drives it to check the seam.
#[test]
fn streaming_keeps_up_at_200_kmh() {
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    kept_up(&run(road, sh, SPEED_200, false, |_, _| {}), false, sh);
}

/// [m/s]
const SPEED_200: f64 = 200.0 / 3.6;

/// What `streaming_keeps_up_at_200_kmh` asks of a drive at that speed, one way.
fn kept_up(st: &RunStats, forward: bool, sh: &road_view::Shared) {
    eprintln!(
        "200 km/h {}: {} chunks built, {:.1} ms median / {:.1} ms p95 / {:.1} ms max; {} far meshes, {:.1} ms median / {:.1} ms max; longest queue wait {:.0} ms; {} rebases; {} chunks needed, {} late; worst margin {:.2} s ({:.0} m beyond the 300 m look-ahead, car at s {:.0})",
        if forward { "Tusa -> Cefalu" } else { "Cefalu -> Tusa" },
        st.chunk_ms.len(),
        pct(&st.chunk_ms, 0.5),
        pct(&st.chunk_ms, 0.95),
        pct(&st.chunk_ms, 1.0),
        st.far_ms.len(),
        pct(&st.far_ms, 0.5),
        pct(&st.far_ms, 1.0),
        st.max_queue_wait * 1e3,
        st.rebases,
        st.needed,
        st.misses,
        st.worst_margin,
        st.worst_margin * SPEED_200,
        st.worst_at,
    );
    // (the terrain pieces' memos are bounded: `road_view::MEMO_GEN`)
    let (entries, bytes) = road_view::memo_size(sh);
    eprintln!(
        "  LOD memos after it: {entries} entries, about {:.1} MB",
        bytes as f64 / 1e6
    );
    assert!(st.rebases > 10);
    assert_eq!(st.misses, 0, "chunks not shown in time");
    assert!(st.worst_margin > 0.0);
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
            let want = road_view::v3(x, road_view::drawn_y(t, sh, x, z), z);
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
                old = old.max((lin - road_view::drawn_y(t, sh, p[0], p[1])).abs());
            }
        }
    }
    (checked, seam, old)
}

/// The near / far seam is watertight along the whole route at 200 km/h (every far mesh
/// built, i.e. every load / unload state shown, checked every 100 m of travel, across
/// render-origin rebases), and for arbitrary cut-out sets every kilometre. The drive is also
/// held to `kept_up`: the way out of `streaming_keeps_up_at_200_kmh`.
#[test]
fn near_far_seam_is_watertight() {
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    let mut next = 0.0;
    let (mut meshes, mut points, mut seam, mut old) = (0usize, 0usize, 0usize, 0.0f64);
    let st = run(road, sh, SPEED_200, true, |fc, b| {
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
    kept_up(&st, true, sh);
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
    road_view::terrain_mesh(&mut tiles, t, &road.scene, sh, key);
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

/// A chunk draw group as the renderer culls it: (draw group, triangles, its bounding box
/// on the ground in world coordinates: x0, z0, x1, z1).
type GroupBox = (u8, usize, [f64; 4]);
/// A chunk on `low`: drawn whole, and its bricks if it is ever near.
type ChunkBoxes = (Vec<GroupBox>, Vec<(Place, GroupBox)>);

/// The meshes of chunk `k` with their bounding boxes (what Bevy's frustum culling and the
/// visibility ranges, `use_aabb`, are measured against).
fn boxes(k: Key, list: Vec<(u8, Mesh, usize)>) -> Vec<GroupBox> {
    let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
    list.into_iter()
        .filter_map(|(g, m, n)| {
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(pos)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else {
                return None;
            };
            let r = pos.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |r, v| {
                let (x, z) = (x0 + v[0] as f64, z0 + v[2] as f64);
                [r[0].min(x), r[1].min(z), r[2].max(x), r[3].max(z)]
            });
            // (A mesh without vertices has no box and is not drawn.)
            (!pos.is_empty()).then_some((g, n, r))
        })
        .collect()
}

/// Builds what is not in `cache` yet of the chunks `keys` on all cores, the ones in `cut` with
/// their bricks.
fn build_boxes(road: &RoadScene, sh: &road_view::Shared, keys: Vec<Key>, cut: &BTreeSet<Key>, cache: &mut HashMap<Key, ChunkBoxes>) {
    let town = crate::scene::town_look(&road.scene);
    let keys: Vec<Key> = keys.into_iter().filter(|k| cache.get(k).is_none_or(|c| c.1.is_empty() && cut.contains(k))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = Mutex::new(Vec::new());
    std::thread::scope(|sc| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&k) = keys.get(i) else { break };
                let whole = boxes(k, road_view::with_low(true, || merge_groups(road_view::build_chunk(road, sh, k))));
                let mut bricks = Vec::new();
                if cut.contains(&k) {
                    for (p, l) in road_view::cut_places(road, k, road_view::chunk_bricks(road, sh, k, false), road_view::chunk_bricks(road, sh, k, true)) {
                        bricks.extend(boxes(k, merge_place(&p, l, crate::quality::Preset::Low, town)).into_iter().map(|b| (p.clone(), b)));
                    }
                }
                out.lock().unwrap().push((k, (whole, bricks)));
            });
        }
    });
    cache.extend(out.into_inner().unwrap());
}

/// Whether the box `r` (x0, z0, x1, z1) meets the camera's horizontal view: the wedge of
/// half-angle `half` from `cam` along `dir` (unit). Exact for a box and an unbounded
/// wedge: the camera inside the box, a corner inside the wedge, or an edge ray through
/// the box.
fn wedge_meets(cam: [f64; 2], dir: [f64; 2], half: f64, r: [f64; 4]) -> bool {
    if (r[0]..=r[2]).contains(&cam[0]) && (r[1]..=r[3]).contains(&cam[1]) {
        return true;
    }
    let cos_half = half.cos();
    let corners = [[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]];
    if corners.iter().any(|q| {
        let (dx, dz) = (q[0] - cam[0], q[1] - cam[1]);
        (dx * dir[0] + dz * dir[1]) >= cos_half * dx.hypot(dz)
    }) {
        return true;
    }
    [half, -half].iter().any(|&a| {
        let d = [
            dir[0] * a.cos() - dir[1] * a.sin(),
            dir[0] * a.sin() + dir[1] * a.cos(),
        ];
        // Slab test of the ray cam + t d (t >= 0) against the box.
        let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
        for j in 0..2 {
            let (lo, hi) = (r[j], r[j + 2]);
            if d[j].abs() < 1e-12 {
                if cam[j] < lo || cam[j] > hi {
                    return false;
                }
            } else {
                let (a, b) = ((lo - cam[j]) / d[j], (hi - cam[j]) / d[j]);
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
        }
        t0 <= t1
    })
}

/// One position of a `low` drive: road position s [m], mesh draws and triangles of the
/// chunks in the main pass, and the triangles by draw group.
struct LowView {
    s: f64,
    draws: usize,
    tris: usize,
    by: [usize; 32],
}

/// What `low` quality draws in the main pass on a drive along road `ri` (every 2 m, one
/// way), counted the way `--bench` counts it, from the scene data alone (no window):
/// - the chunks loaded: those within the `low` load radius at the start, then every chunk
///   entering the load radius, dropped beyond the unload radius (`Plan`'s hysteresis,
///   with instant builds: never fewer than the game has);
/// - the chase camera, `chase_back` behind the car (the longest of the cars), looking
///   along the road; its horizontal view from the 62 degree vertical field of view at
///   16:9 (`camera.rs`, the `low` view's 1280x720): atan(tan 31 deg x 16/9) = 46.9 deg
///   each side, against each draw group's mesh bounding box (the frustum culling);
/// - the visibility ranges as the game sets them (`stream::style_chunk_entity`: drawn
///   up to `range + 240 m` from the camera to the box's centre), measured on the ground
///   (never longer than the 3D distance, so never fewer groups than the game draws).
///
/// Errs high: no frustum top or bottom, no far plane, chunks built at once.
fn low_drive(
    road: &RoadScene,
    sh: &road_view::Shared,
    ri: usize,
    forward: bool,
    cache: &mut HashMap<Key, ChunkBoxes>,
) -> Vec<LowView> {
    let preset = crate::quality::Preset::Low;
    let (load, unload) = preset.radii();
    let t = road.terrain.as_ref();
    let grid = grid_box(road);
    let len = t.road_length(ri);
    let back = crate::cars::CarKind::ALL
        .iter()
        .map(|c| c.camera().chase_back as f64)
        .fold(0.0, f64::max);
    let half = (31f64.to_radians().tan() * 16.0 / 9.0).atan();
    // The loaded chunks along the drive (first pass), then their groups (built once).
    let step = 2.0;
    let mut loaded: BTreeSet<Key> = BTreeSet::new();
    let mut at: Vec<(f64, [f64; 2], [f64; 2], [f64; 2], Vec<Key>)> = Vec::new();
    let mut s = if forward { 0.0 } else { len };
    while (0.0..=len).contains(&s) {
        let (p, yaw, _) = t.road_point(ri, s, 0.0);
        let y = if forward {
            yaw
        } else {
            yaw + std::f64::consts::PI
        };
        let dir = [y.cos(), -y.sin()];
        loaded.extend(wanted_from(grid, p[0], p[1], load, p));
        loaded.retain(|k| dist_to(*k, p[0], p[1]) <= unload);
        let cam = [p[0] - dir[0] * back, p[1] - dir[1] * back];
        at.push((s, p, cam, dir, loaded.iter().copied().collect()));
        s += if forward { step } else { -step };
    }
    let all: BTreeSet<Key> = at.iter().flat_map(|a| a.4.iter().copied()).collect();
    // (a brick is taken as near to the far side of the hysteresis)
    let reach = preset.level().near.expect("near detail with a reach") + crate::choice::HYSTERESIS as f32;
    let cut: BTreeSet<Key> = at.iter().flat_map(|a| a.4.iter().filter(|k| dist_to(**k, a.1[0], a.1[1]) <= crate::place::OPEN.max(reach as f64))).copied().collect();
    build_boxes(road, sh, all.into_iter().collect(), &cut, cache);
    at.into_iter()
        .map(|(s, p, cam, dir, keys)| {
            let mut v = LowView {
                s,
                draws: 0,
                tris: 0,
                by: [0; 32],
            };
            for k in keys {
                let (whole, bricks) = &cache[&k];
                let places = bricks.iter().map(|b| &b.0);
                let chosen = crate::place::Chosen::default().next(places, |a, _| crate::choice::near(a, p, Some(reach), false), |a| crate::choice::distance(a, p) <= crate::place::OPEN);
                let whole_place = Place::whole([k.0 as f64 * CHUNK, (k.0 + 1) as f64 * CHUNK, k.1 as f64 * CHUNK, (k.1 + 1) as f64 * CHUNK]);
                // (the rails stand beside the bricks, once a chunk)
                let whole = whole.iter().filter(|g| g.0 == road_view::LAYER_RAILS || chosen.shows(&whole_place));
                let shown = whole.chain(bricks.iter().filter(|(b, _)| chosen.shows(b)).map(|b| &b.1));
                for &(g, n, r) in shown {
                    if let Some(range) = preset.range(g, crate::scene::town_look(&road.scene)) {
                        let c = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
                        if (c[0] - cam[0]).hypot(c[1] - cam[1]) > (range + 240.0) as f64 {
                            continue;
                        }
                    }
                    if !wedge_meets(cam, dir, half, r) {
                        continue;
                    }
                    v.draws += 1;
                    v.tris += n;
                    v.by[(g as usize).min(31)] += n;
                }
            }
            v
        })
        .collect()
}

/// Everything else the bench counts in the main pass on `low` (its "other": the far
/// field, the car, smoke and marks): 23 k at the worst frame of both bench runs of
/// 2026-12-16 at Castel di Tusa, on main and on 6962626 (measured; the far field alone was
/// 19.6-20.3 k triangles by the streaming log). The far field's and the car's draws are
/// left out of the draw count (far below its budget).
const OTHER_LOW_TRIS: usize = 23_000;

/// The sea lies under the horizon from everywhere on the scene: its sheet reaches 40 km or
/// more past the scene's ground each way (a scene's place in its frame may be 200 km from
/// the frame's centre, where the sheet lay before: the coast road had the bed of the sea).
#[test]
fn the_sea_reaches_the_horizon_all_round() {
    let Some((road, _)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    let from = road_view::scene_origin(road);
    let (mesh, _) = crate::meshes::with_origin(from, || road_view::sea_mesh(road));
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        panic!("the sea has no corners");
    };
    let g = road.terrain.grid();
    for (axis, o, lo, hi) in [(0, from[0], g.x0, g.x_max()), (2, from[1], g.z0, g.z_max())] {
        let a = p.iter().map(|v| v[axis] as f64 + o).fold(f64::INFINITY, f64::min);
        let b = p.iter().map(|v| v[axis] as f64 + o).fold(f64::NEG_INFINITY, f64::max);
        assert!(a < lo - 40_000.0 && b > hi + 40_000.0, "axis {axis}: the sea from {a:.0} to {b:.0}, the ground from {lo:.0} to {hi:.0}");
    }
}

/// The stretch of road 0 the `low` bench drives, from the scene's start at Castel di Tusa
/// west towards Cefalù [m] (decreasing station): the bench's autodrive passed s 26 443,
/// 26 310 and 26 181 at 10, 20 and 30 s (bench runs of 2026-12-16), from about 26 570 at
/// the start; widened to 26 100-26 700.
const BENCH_DRIVE: std::ops::Range<f64> = 26_100.0..26_700.0;

/// Holds a scene's main road to `low`'s limit (`bench::BUDGET_TRIS_LIMIT`), given its views
/// driven with rising stations and with falling ones: no view over it.
fn hold_low_limit(t: &m7_scene::SceneTerrain, drives: [&[LowView]; 2]) {
    let limit = crate::bench::BUDGET_TRIS_LIMIT as usize;
    let mut faults: Vec<String> = Vec::new();
    let over = drives.iter().flat_map(|d| d.iter()).filter(|v| v.tris + OTHER_LOW_TRIS > crate::bench::BUDGET_TRIS_TARGET as usize).count();
    eprintln!("low budget: {over} of {} views over the target", drives[0].len() + drives[1].len());
    for (way, views) in ["rising", "falling"].into_iter().zip(drives) {
        if let Some(v) = views.iter().max_by_key(|v| v.tris) {
            eprintln!("low budget: worst {} triangles at s {:.0}, stations {way}; most draws {}", v.tris + OTHER_LOW_TRIS, v.s, views.iter().map(|v| v.draws).max().unwrap());
        }
        for v in views {
            let (n, (p, _, _)) = (v.tris + OTHER_LOW_TRIS, t.road_point(0, v.s, 0.0));
            if n > limit {
                faults.push(format!("{n} triangles at s {:.0}, stations {way} ({:.0}, {:.0})", v.s, p[0], p[1]));
            }
        }
    }
    assert!(faults.is_empty(), "low's limit of {limit} triangles, {} faults: {faults:#?}", faults.len());
}

/// The `low` preset's per-frame budget in the main pass (`low` draws no shadows), counted
/// without a window the way `--bench` counts it (`low_drive`) on a drive along the whole
/// route both ways, every 2 m. Checked against the bench at Castel di Tusa: on 6962626 the
/// bench's worst frame had 303.2 k (terrain, group 0, 162 k; road 33 k; group 2 22 k;
/// trees 20 k; buildings 35 k; other 23 k) and this count 302.4 k on the same stretch,
/// every group within 1 k.
///
/// Asserted on the whole route both ways against the limit (`bench::BUDGET_TRIS_LIMIT`,
/// 450 k), with the ranges and the junction grid of the scene's look (`scene::town_look`).
/// Road 0 is numbered from Cefalù's end (west, s 0) to Castel di Tusa's (east), in scene
/// pack 3 and in the bakes with Cefalù's town alike (Cefalù's place at s 3 673, Castel di
/// Tusa's at 26 543 in both). The released pack (`scenes-3`), drawn as before the town
/// work: 350.0 k at worst, at Castel di Tusa (s 27 026 driving towards Cefalù; logged
/// before 2026-12-19 as "towards Tusa", the labels then swapped), margin 10 k; over the
/// target at km 26-27 and by 2 k at km 3. With the town work's `low` (3 m junction grid,
/// buildings to 200 m), the full bake of 2026-12-17 with Cefalù's streets: 343 k, in
/// Cefalù's old town (s 3 140 driving towards Tusa; logged as "towards Cefalù"); without
/// it 441 k, over the limit. The town bake of 2026-12-19 (19e3a35; the minor roads' strips
/// cut along the 2 m lattice since): 382 k at s 3 122, and 373.6 k with the strips drawn to
/// 200 m (`quality::Preset::range`). With the parked cars' real bodies on `low` (scene pack
/// 4, 2026-12-19): 448.1 k at Castel di Tusa (s 27 026 driving towards Cefalù), margin
/// 1.9 k; over the 400 k target at km 26-27 both ways (by up to 48 k) and at km 3-4 (by
/// 11-13 k).
/// Scene pack 6: 459.7 k by Cefalù with the ground precise everywhere; with near and mid
/// bricks (`place`, 2026-12-24) 442.6 k at worst, by Cefalù (s 3 809), and at most 86 draws.
/// The target (`BUDGET_TRIS_TARGET`, 400 k) is reported, not asserted: every kilometre
/// over it is printed with its margin. The bench's drive (`BENCH_DRIVE`) is
/// printed on its own, to compare with `--bench`. `cargo test --release -p m7-app
/// low_quality_budget -- --nocapture` prints the worst of every kilometre.
#[test]
fn low_quality_budget() {
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu scene not baked: skipped");
        return;
    };
    road_view::LOW_HERE.with(|c| c.set(true));
    let target = crate::bench::BUDGET_TRIS_TARGET as usize;
    let limit = crate::bench::BUDGET_TRIS_LIMIT as usize;
    let mut over_target: Vec<String> = Vec::new();
    let mut cache = HashMap::new();
    let mut worst: Option<(usize, String)> = None;
    let mut worst_d = (0, String::new());
    let mut drives: Vec<Vec<LowView>> = Vec::new();
    for forward in [true, false] {
        // (road 0 runs from Cefalù's end, west, to Castel di Tusa's, east: forward is towards
        // Tusa; the two labels stood the other way round before 2026-12-19, so the figures
        // logged before then name the opposite direction)
        let way = if forward {
            "towards Tusa"
        } else {
            "towards Cefalu"
        };
        let views = low_drive(road, sh, 0, forward, &mut cache);
        let mut km: std::collections::BTreeMap<i64, &LowView> = Default::default();
        for v in &views {
            let e = km.entry((v.s / 1000.0) as i64).or_insert(v);
            if v.tris > e.tris {
                *e = v;
            }
            if v.draws > worst_d.0 {
                worst_d = (v.draws, format!("s {:.0} {way}", v.s));
            }
        }
        for (k, v) in &km {
            let n = v.tris + OTHER_LOW_TRIS;
            let note = if n > limit {
                " OVER the limit".to_string()
            } else if n > target {
                format!(" over the target by {:.1}k", (n - target) as f64 / 1000.0)
            } else {
                String::new()
            };
            eprintln!(
                "low budget {way}: km {k:2} worst at s {:5.0}: {:3} draws, {:3}k triangles{note}",
                v.s,
                v.draws,
                n / 1000,
            );
            if n > target {
                over_target.push(format!("km {k} {way} (s {:.0}){note}", v.s));
            }
        }
        let by = |v: &LowView| {
            v.by.iter()
                .enumerate()
                .filter(|(_, n)| **n >= 500)
                .map(|(g, n)| format!("g{g} {}", (n + 500) / 1000))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let v = views.iter().max_by_key(|v| v.tris).unwrap();
        if worst.as_ref().is_none_or(|w| v.tris + OTHER_LOW_TRIS > w.0) {
            worst = Some((v.tris + OTHER_LOW_TRIS, format!("s {:.0} {way}", v.s)));
        }
        eprintln!(
            "low budget {way}: worst {}k triangles at s {:.0} (by group, k: {}, other {})",
            (v.tris + OTHER_LOW_TRIS) / 1000,
            v.s,
            by(v),
            OTHER_LOW_TRIS / 1000
        );
        if !forward {
            let b = views
                .iter()
                .filter(|v| BENCH_DRIVE.contains(&v.s))
                .max_by_key(|v| v.tris)
                .unwrap();
            eprintln!(
                "low budget on the bench's drive: worst {:.1}k triangles at s {:.0} (by group, k: {}, other {})",
                (b.tris + OTHER_LOW_TRIS) as f64 / 1000.0,
                b.s,
                by(b),
                OTHER_LOW_TRIS / 1000
            );
        }
        drives.push(views);
    }
    eprintln!(
        "low budget: worst {} draws ({}), budget {}",
        worst_d.0,
        worst_d.1,
        crate::bench::BUDGET_DRAWS
    );
    assert!(
        worst_d.0 as u64 <= crate::bench::BUDGET_DRAWS,
        "draw calls {} at {} over the low budget",
        worst_d.0,
        worst_d.1
    );
    let (w, at) = worst.unwrap();
    eprintln!(
        "low budget: worst {:.1}k triangles ({at}), limit {}k, margin {:.1}k; target {}k, over it at {} km: {over_target:?}",
        w as f64 / 1000.0,
        limit / 1000,
        (limit as f64 - w as f64) / 1000.0,
        target / 1000,
        over_target.len()
    );
    hold_low_limit(&road.terrain, [&drives[0], &drives[1]]);
}

/// The Busa's main road (road 0) held to `low`'s limit and draw calls on the whole route both ways, every
/// 2 m, as the coast road's is (`low_quality_budget`, `hold_low_limit`). Scene pack 6
/// (2026-12-24): 439.7 k at worst, at s 538, with near and mid bricks (`place`); 463.7 k with the ground precise everywhere, 556.2 k in pack 5.
#[test]
fn low_quality_budget_busa() {
    let id = crate::scene::SceneId::Busa;
    let Ok(road) = crate::scene::road(id) else {
        eprintln!("busa scene not baked: skipped");
        return;
    };
    road_view::LOW_HERE.with(|c| c.set(true));
    let sh = road_view::shared(road.terrain.as_ref(), &road.scene);
    let mut cache = HashMap::new();
    let drives = [true, false].map(|forward| low_drive(&road, &sh, 0, forward, &mut cache));
    let draws = drives.iter().flatten().map(|v| v.draws).max().unwrap();
    assert!(draws as u64 <= crate::bench::BUDGET_DRAWS, "{draws} draw calls, over the low budget");
    hold_low_limit(&road.terrain, [&drives[0], &drives[1]]);
}

/// `low` with every rail of each road scene bent 1 m deep, counted as `low_quality_budget`
/// counts, each chunk's rails in the box they were built with: no view of the main road is
/// over the limit.
#[test]
fn low_with_every_rail_bent() {
    road_view::LOW_HERE.with(|c| c.set(true));
    let limit = crate::bench::BUDGET_TRIS_LIMIT as usize;
    for (name, id) in [("tusa-cefalu", crate::scene::SceneId::TusaCefalu), ("busa", crate::scene::SceneId::Busa)] {
        let Ok(road) = crate::scene::road(id) else {
            eprintln!("{name} scene not baked: skipped");
            continue;
        };
        let sh = road_view::shared(road.terrain.as_ref(), &road.scene);
        let layout = crate::layout::Layout::road_scene(&road);
        let mut changes = crate::changes::Changes::default();
        for (o, _) in (0u32..).zip(&layout.obstacles).filter(|(_, ob)| ob.kind == crate::layout::ObstacleKind::Rail) {
            crate::contact::spread_dent(&layout, &mut changes, o, 0, 1.0, 1.0, 0);
        }
        let mut cache = HashMap::new();
        let was = [true, false].map(|forward| low_drive(&road, &sh, 0, forward, &mut cache));
        // (the chunks' rail groups with the bent mesh's triangles)
        for (key, (groups, _)) in &mut cache {
            let Some(g) = groups.iter_mut().find(|g| g.0 == road_view::LAYER_RAILS) else { continue };
            let ground = crate::rails_view::Ground::chunk(&road, *key);
            g.1 = ground.mesh(&ground.linked_from(&road.scene.rails, &layout), (&changes, crate::changes::At::Now)).1;
        }
        let now = [true, false].map(|forward| low_drive(&road, &sh, 0, forward, &mut cache));
        let more = was.iter().flatten().zip(now.iter().flatten()).map(|(a, b)| b.tris - a.tris).max().unwrap();
        let worst = |v: &[Vec<LowView>; 2]| v.iter().flatten().map(|v| v.tris + OTHER_LOW_TRIS).max().unwrap();
        eprintln!("low, {name}, every rail bent: worst view {} triangles, {} with the rails straight; at most {more} more in a view", worst(&now), worst(&was));
        assert!(more > 0 && worst(&now) <= limit, "{name}: {} triangles", worst(&now));
    }
}

/// Every stretch where `low` draws more than its limit, counted as `low_quality_budget` counts
/// (`low_drive`: every 2 m, both ways, the same views and parts), in both road scenes: the main
/// road (road 0, which `low_quality_budget` and `low_quality_budget_busa` hold to the limit) and
/// every other street, which no test does. A stretch is the views over the limit no more than 10 m apart, one way.
/// Asserts nothing; written to `M7_LOW_REPORT`:
/// `M7_LOW_REPORT=FILE cargo test --release -p m7-app low_over_limit_report -- --ignored`.
#[test]
#[ignore = "a report, about 15 s; needs M7_LOW_REPORT"]
fn low_over_limit_report() {
    use std::fmt::Write;
    let path = std::env::var("M7_LOW_REPORT").expect("M7_LOW_REPORT: the file to write");
    road_view::LOW_HERE.with(|c| c.set(true));
    let limit = crate::bench::BUDGET_TRIS_LIMIT as usize;
    let mut out = format!("Views on `low` over the limit of {limit} triangles, every 2 m, both ways. Places: metres of the scene (x, z).\n");
    for (name, id) in [("tusa-cefalu", crate::scene::SceneId::TusaCefalu), ("busa", crate::scene::SceneId::Busa)] {
        let road = crate::scene::road(id).unwrap();
        let t = road.terrain.as_ref();
        let sh = road_view::shared(t, &road.scene);
        let mut cache = HashMap::new();
        // (main road, streets): views counted, views over, stretches (worst, line)
        let mut parts = [(0usize, 0usize, Vec::<(usize, String)>::new()), (0, 0, Vec::new())];
        for ri in 0..t.road_count() {
            let part = &mut parts[(ri > 0) as usize];
            for forward in [true, false] {
                let views = low_drive(&road, &sh, ri, forward, &mut cache);
                part.0 += views.len();
                let over: Vec<&LowView> = views.iter().filter(|v| v.tris + OTHER_LOW_TRIS > limit).collect();
                part.1 += over.len();
                for run in over.chunk_by(|a, b| (a.s - b.s).abs() <= 10.0) {
                    let (a, z) = (run[0], run[run.len() - 1]);
                    let w = run.iter().max_by_key(|v| v.tris).unwrap();
                    let (p, yaw, _) = t.road_point(ri, w.s, 0.0);
                    // (north is -z: the compass point the car faces)
                    let y = if forward { yaw } else { yaw + std::f64::consts::PI };
                    let deg = y.cos().atan2(y.sin()).to_degrees().rem_euclid(360.0);
                    let to = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"][((deg + 22.5) / 45.0) as usize % 8];
                    let n = w.tris + OTHER_LOW_TRIS;
                    part.2.push((n, format!("{n} worst | {} views | road {ri} s {:.0} to {:.0} | worst at s {:.0}, ({:.0}, {:.0}), facing {to}", run.len(), a.s, z.s, w.s, p[0], p[1])));
                }
            }
        }
        for (what, (n, over, mut runs)) in ["main road (road 0)", "every other street"].into_iter().zip(parts) {
            runs.sort_by_key(|r| std::cmp::Reverse(r.0));
            writeln!(out, "\n== {name}, {what}: {over} of {n} views over the limit, in {} stretches", runs.len()).unwrap();
            for (_, l) in &runs {
                writeln!(out, "{l}").unwrap();
            }
        }
    }
    std::fs::write(&path, &out).unwrap();
    println!("{out}");
}

/// Wherever two terrain pieces of different resolution meet (inside a chunk or across a
/// chunk's border, full and `low` geometry), every vertex of the finer edge either lies on
/// the coarser edge or a skirt covers the gap: the finer piece's skirt reaches under the
/// coarser edge where the finer vertex stands over it, the coarser piece's under the finer
/// vertex where the coarser edge runs over it (`road_view::skirt_depth`; thin cracks of sky
/// on steep hillsides under the 3 m skirts were the cause; `low` only over 0.25 m). Pieces
/// within 384 m of road 0 every 1 km. The heights are the drawn ones (`road_view::drawn_y`):
/// pieces lowered by different drops meet at their shared vertices' largest drop, and the
/// test sees such borders, at the same and at different resolutions.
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
    // (borders between pieces lowered by different drops, `road_view::Lod`, full and `low`)
    let mut offset = [0usize; 2];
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
                    let la = road_view::piece_lod(t, sh, ax, az);
                    let ra = la.res;
                    // (edge 1 of this piece against edge 0 of the one at z + P; edge 3
                    // against edge 2 of the one at x + P)
                    for (ka, kb, bx, bz) in [(1usize, 0usize, ax, az + P), (3, 2, ax + P, az)] {
                        let lb = road_view::piece_lod(t, sh, bx, bz);
                        let rb = lb.res;
                        if la.max_drop() != lb.max_drop() {
                            offset[low as usize] += 1;
                        }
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
                        let hy = |q: [f64; 2]| road_view::drawn_y(t, sh, q[0], q[1]);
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
            s += 1000.0;
        }
    }
    road_view::LOW_HERE.with(|c| c.set(false));
    eprintln!(
        "resolution pairs (fine, coarse, low): {pairs:?}; {checked} border vertices; borders between different drops (full, low) {offset:?}; open {}: {:?}",
        open.len(),
        &open[..open.len().min(8)]
    );
    assert!(checked > 1000, "too few border vertices");
    assert!(
        offset.iter().all(|&n| n > 100),
        "too few borders between different drops"
    );
    assert!(
        open.is_empty(),
        "{} border vertices with a gap no skirt covers",
        open.len()
    );
}

/// Off the road the drawn terrain never stands over the ground the tyres feel
/// (`SceneTerrain::natural`, the 2 m lattice) and runs at most its piece's bound under it
/// (`road_view::piece_rule`: `GROUND_BOUND`; on `low` `LOW_ROAD_BOUND` or `LOW_BOUND`),
/// borders included: at every 2 m lattice node under every terrain triangle of up to 64
/// chunks with coarse pieces (0-750 m either side of road 0) and of one chunk at the
/// road every 3 km, on
/// natural ground (the node and the triangle's corners on no embankment, cut, deck,
/// junction or tunnel portal and not pulled under a formation's edge or a wall's top by
/// `terrain_y`). The difference of the two surfaces is planar over each 2 m triangle, so
/// the nodes are where it is largest. Also, at every node under every lattice-aligned
/// triangle, natural or not: dry land is drawn over the sea (the shallow water is drawn
/// from the same triangles). In the pieces a road runs by no vertex drops more than their
/// bound (no ledge beside a road). Scenery as drawn against the terrain mesh as built: on
/// natural ground, trees as `build_chunk` places them stand as far over it as over the
/// lattice, and the ground under tufts beyond a road's ground strip is the mesh; anywhere
/// the mesh is, every foot that reached under the surface of the 2 m lattice of terrain
/// heights (props' foot vertices, shelter posts; walls' foot columns from `wall_mesh` on
/// natural ground) reaches under the mesh, and nothing of a prop above its foot moves.
/// The earth drawn behind walls that hold ground (the ground set's `Part::Fill`, drawn by
/// `road_view::ground_set` in its own chunk, every geometry setting) never stands over the ground the physics feels
/// (`height_near` at the strip's own height): at every upward-facing triangle's centroid
/// and corners. Since the earth joined the set this part is nearly circular: the earth
/// drawn is the set's own triangles, the ones felt, so it checks the drawing against what
/// it is drawn from; that the drawn triangles are the set's, bit for bit, is
/// `drawn_kerbs_platforms_decks_and_earth_are_the_sets`, and that the set's earth is the walls' own,
/// `the_earths_triangles_are_the_walls_own` (`m7-scene`'s `tests/ground.rs`). It is kept as a check
/// of the drawing's f32 vertices against the felt ground. (The other surfaces a car can
/// stand on are surveyed, with what still stands over the felt ground, by
/// `drawn_against_felt_survey`.)
#[test]
fn drawn_ground_is_never_over_the_physics_ground() {
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    let t = road.terrain.as_ref();
    let sea = t.sea_level();
    let len = t.road_length(0);
    let ext = road_view::near_extent(t.grid());
    const P: f64 = road_view::PIECE;
    let plain = |x: f64, z: f64| {
        let g = t.ground_at(x, z);
        (g - t.natural(x, z)).abs() < 1e-6
            && (road_view::terrain_y(t, sh, x, z) - g).abs() < 1e-6
            && t.level_at(x, z).is_none()
            && t.patch_sdf(x, z).is_none()
            && !road_view::near_portal(sh, x, z)
            && g > sea - 3.0
    };
    let corner = |x: f64, z: f64| ((x / P).floor() * P, (z / P).floor() * P);
    // (natural ground at (x, z) and at the corners of its cell of the piece's mesh)
    let cell_plain = |x: f64, z: f64| {
        let (ax, az) = corner(x, z);
        let res = road_view::piece_res(t, sh, ax, az);
        let (x0, z0) = (
            ax + ((x - ax) / res).floor() * res,
            az + ((z - az) / res).floor() * res,
        );
        plain(x, z)
            && [(0.0, 0.0), (res, 0.0), (0.0, res), (res, res)]
                .iter()
                .all(|&(dx, dz)| plain(x0 + dx, z0 + dz))
    };
    for low in [false, true] {
        road_view::LOW_HERE.with(|c| c.set(low));
        // (chunks 0 to 750 m either side of road 0 every 1 km, those with at least 8 of
        // their 64 pieces coarser than 2 m, up to 64; and every 3 km one at the road)
        let mut keys = BTreeSet::new();
        let mut cand = BTreeSet::new();
        let mut s = 500.0;
        while s < len {
            for side in [-750.0, -500.0, -250.0, 0.0, 250.0, 500.0, 750.0] {
                let (c, _, _) = t.road_point(0, s, side);
                if c[0] > ext[0] && c[0] < ext[1] && c[1] > ext[2] && c[1] < ext[3] {
                    if side == 0.0 && (s - 500.0) % 3000.0 == 0.0 {
                        keys.insert(key_of(c[0], c[1]));
                    } else {
                        cand.insert(key_of(c[0], c[1]));
                    }
                }
            }
            s += 1000.0;
        }
        let per = (CHUNK / P) as usize;
        let mut coarse_keys = 0;
        for k in cand {
            let (kx, kz) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
            let nc = (0..per * per)
                .filter(|j| {
                    let (ax, az) = (kx + (j % per) as f64 * P, kz + (j / per) as f64 * P);
                    road_view::piece_res(t, sh, ax, az) > 2.0
                })
                .count();
            if nc >= 8 && coarse_keys < 64 && !keys.contains(&k) {
                keys.insert(k);
                coarse_keys += 1;
            }
        }
        // (the coast the second review found drawn under the sea on `low`)
        keys.insert(key_of(-89754.2, -39333.6));
        // (and chunks with shelters)
        keys.extend(
            road.scene
                .buildings
                .iter()
                .filter(|b| b.roof == m7_scene::format::roof::SHELTER)
                .map(|b| key_of(b.pts[0][0], b.pts[0][1]))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .take(6),
        );
        // (nodes checked, of them under coarse triangles, most over, most under its bound
        // as a share of it, most under at all)
        let (mut n, mut coarse, mut over, mut share, mut under) =
            (0usize, 0usize, 0.0f64, 0.0f64, 0.0f64);
        let mut dry = 0usize;
        let mut road_drop = 0.0f64;
        // Scenery against the terrain mesh as built: (checked, on coarse cells or lowered
        // ground, worst miss) for trees, tufts' ground, wall foot columns, prop feet and
        // shelter posts.
        let mut sc = [(0usize, 0usize, f64::NEG_INFINITY); 5];
        // (props' lowest vertex off the roads' ribbons and shelter posts over the mesh by
        // more than 1 cm whatever the lattice, as built before as well: count, worst; not
        // asserted)
        let mut float = [(0usize, 0.0f64); 2];
        // (the earth behind walls: points checked, the most over the felt ground, points
        // skipped by an edge, the largest tolerance used)
        let mut earth = (0usize, f64::NEG_INFINITY);
        let mut earth_skip = (0usize, 0.0f64);
        let names = [
            "trees",
            "tuft ground points",
            "wall foot columns",
            "prop foot vertices",
            "shelter posts",
        ];
        for &key in &keys {
            let (kx, kz) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
            let in_chunk = |x: f64, z: f64| x >= kx && x < kx + CHUNK && z >= kz && z < kz + CHUNK;
            let mut tiles = Tiles::chunk([kx, kx + CHUNK, kz, kz + CHUNK]);
            road_view::terrain_mesh(&mut tiles, t, &road.scene, sh, key);
            let ground = road_view::ChunkGround::new(t, sh, key);
            let mut all = MeshBuilder::new();
            for ((_, _, l), m) in tiles.into_layers() {
                if l == 0 {
                    all.pos.extend(m.pos);
                    all.nor.extend(m.nor);
                }
            }
            let tris = tops(&all);
            let mesh = MeshHeight::new(&tris, [kx, kz]);
            for tri in &tris {
                let q = tri.map(|v| [v.x as f64, v.y as f64, v.z as f64]);
                // (only the lattice's own triangles: not those cut at a wall's line)
                if q.iter()
                    .any(|v| v[0] != v[0].round() || v[2] != v[2].round())
                {
                    continue;
                }
                let all_plain = q.iter().all(|v| plain(v[0], v[2]));
                let c = [
                    (q[0][0] + q[1][0] + q[2][0]) / 3.0,
                    (q[0][2] + q[1][2] + q[2][2]) / 3.0,
                ];
                let (ax, az) = corner(c[0], c[1]);
                let res = ground.lod(ax, az).map_or(2.0, |l| l.res);
                let bound = road_view::piece_rule(sh, ax, az).1;
                let bb = [
                    q.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min),
                    q.iter().map(|v| v[0]).fold(f64::NEG_INFINITY, f64::max),
                    q.iter().map(|v| v[2]).fold(f64::INFINITY, f64::min),
                    q.iter().map(|v| v[2]).fold(f64::NEG_INFINITY, f64::max),
                ];
                let d = (q[1][0] - q[0][0]) * (q[2][2] - q[0][2])
                    - (q[2][0] - q[0][0]) * (q[1][2] - q[0][2]);
                let mut x = bb[0];
                while x <= bb[1] + 1e-9 {
                    let mut z = bb[2];
                    while z <= bb[3] + 1e-9 {
                        // (barycentric weights of the node; on the edges included)
                        let w1 = ((x - q[0][0]) * (q[2][2] - q[0][2])
                            - (q[2][0] - q[0][0]) * (z - q[0][2]))
                            / d;
                        let w2 = ((q[1][0] - q[0][0]) * (z - q[0][2])
                            - (x - q[0][0]) * (q[1][2] - q[0][2]))
                            / d;
                        let w0 = 1.0 - w1 - w2;
                        if w0 > -1e-9 && w1 > -1e-9 && w2 > -1e-9 {
                            let y = w0 * q[0][1] + w1 * q[1][1] + w2 * q[2][1];
                            // Dry land stays dry, at every node.
                            if road_view::terrain_y(t, sh, x, z) >= sea {
                                dry += 1;
                                assert!(
                                    y >= sea as f32 as f64 - 1e-3,
                                    "low {low}: dry land at ({x}, {z}) drawn {:.3} m under the sea (piece at {res} m)",
                                    sea - y
                                );
                            }
                            if all_plain && plain(x, z) {
                                let e = y - t.natural(x, z);
                                n += 1;
                                coarse += (res > 2.0) as usize;
                                over = over.max(e);
                                under = under.max(-e);
                                share = share.max(-e / bound);
                                assert!(
                                    e < 1e-3,
                                    "low {low}: drawn terrain {e:.3} m over the ground at ({x}, {z}) (piece at {res} m)"
                                );
                                assert!(
                                    -e < bound + 1e-3,
                                    "low {low}: drawn terrain {:.3} m under the ground at ({x}, {z}) (piece at {res} m, bound {bound})",
                                    -e
                                );
                            }
                        }
                        z += 2.0;
                    }
                    x += 2.0;
                }
            }
            // No ledge beside a road: the pieces a road runs by (2 m by the rule) drop no
            // vertex more than their bound.
            for pk in 0..per {
                for pi in 0..per {
                    let (ax, az) = (kx + pi as f64 * P, kz + pk as f64 * P);
                    let (rule, bound) = road_view::piece_rule(sh, ax, az);
                    if rule > 2.0 {
                        continue;
                    }
                    for k in 0..=16 {
                        for i in 0..=16 {
                            let dr =
                                ground.node_drop(t, sh, ax + i as f64 * 2.0, az + k as f64 * 2.0);
                            road_drop = road_drop.max(dr);
                            assert!(
                                dr <= bound + 1e-9,
                                "low {low}: a vertex beside a road at ({}, {}) dropped {dr:.3} m",
                                ax + i as f64 * 2.0,
                                az + k as f64 * 2.0
                            );
                        }
                    }
                }
            }
            // The earth behind walls as drawn (the chunk's own `Part::Fill` triangles, at the
            // mesh's f32 corners: drawn as the set has them,
            // `drawn_kerbs_platforms_decks_and_earth_are_the_sets`): never over the ground
            // felt there.
            {
                use m7_physics::Terrain;
                // (measured from where the scene's meshes are)
                let _from = crate::meshes::origin_from(road_view::scene_origin(road));
                let drawn: Vec<[Vec3; 3]> = t
                    .ground_chunk(key_of(kx, kz))
                    .map(|c| {
                        c.tris()
                            .iter()
                            .filter(|g| g.own && g.part == m7_scene::ground::Part::Fill)
                            .map(|g| g.p.map(|q| road_view::v3(q[0], q[1], q[2])))
                            .collect()
                    })
                    .unwrap_or_default();
                {
                    for tri in drawn {
                        let q = tri.map(|v| [crate::meshes::wx(v.x), v.y as f64, crate::meshes::wz(v.z)]);
                        let c = [
                            (q[0][0] + q[1][0] + q[2][0]) / 3.0,
                            (q[0][1] + q[1][1] + q[2][1]) / 3.0,
                            (q[0][2] + q[1][2] + q[2][2]) / 3.0,
                        ];
                        // (a point closer to the triangle's edge in plan than twice the f32
                        // rounding of its vertices is skipped, only in a sliver (the points
                        // are taken further in, below): the drawn vertices are f32 from the
                        // scene's middle (`road_view::scene_origin`), one step 0.98 mm
                        // between 8 and 16 km from it, so rounded by up to 0.5 mm an axis,
                        // about 0.7 mm in plan; the scene lies within 14 km of it (a scene
                        // brick's are measured from the brick's corner). In a
                        // sliver such a point may fall off the felt triangle: at a terrace
                        // wall's sharp corner in Cefalù, x -10566.5 z -616.2, a sliver
                        // 0.4 mm wide 1 cm from its corner, over the ground beyond the
                        // wall's end)
                        let edge = |p: &[f64; 3]| {
                            (0..3)
                                .map(|j| {
                                    let (a, b) = (q[j], q[(j + 1) % 3]);
                                    let (ex, ez) = (b[0] - a[0], b[2] - a[2]);
                                    let l = ex.hypot(ez).max(1e-12);
                                    ((p[0] - a[0]) * ez - (p[2] - a[2]) * ex).abs() / l
                                })
                                .fold(f64::INFINITY, f64::min)
                        };
                        // (the centroid, and a point 1 cm from each corner towards it, or
                        // further in where that point would lie within 2.5 mm of an edge:
                        // the distance to the two edges through the corner grows along the
                        // way in to the centroid's)
                        let ec = edge(&c);
                        let mut pts = vec![c];
                        for v in q {
                            let d = (c[0] - v[0]).hypot(c[2] - v[2]);
                            let k = (0.01 / d.max(1e-12)).max(2.5e-3 / ec.max(1e-12));
                            if d > 0.02 && k < 1.0 {
                                pts.push([
                                    v[0] + k * (c[0] - v[0]),
                                    v[1] + k * (c[1] - v[1]),
                                    v[2] + k * (c[2] - v[2]),
                                ]);
                            }
                        }
                        let slope = {
                            let (u, v) = (
                                [q[1][0] - q[0][0], q[1][1] - q[0][1], q[1][2] - q[0][2]],
                                [q[2][0] - q[0][0], q[2][1] - q[0][1], q[2][2] - q[0][2]],
                            );
                            let n = [
                                u[1] * v[2] - u[2] * v[1],
                                u[2] * v[0] - u[0] * v[2],
                                u[0] * v[1] - u[1] * v[0],
                            ];
                            n[0].hypot(n[2]) / n[1].abs().max(1e-12)
                        };
                        // (at most 5 cm: a strip drawn off its felt surface stood 0.8-1.9 m
                        // over it, `backfill`'s module notes)
                        let tol = (5e-3 + 1e-3 * slope).min(0.05);
                        earth_skip.1 = earth_skip.1.max(tol);
                        let n = pts.len();
                        let pts: Vec<[f64; 3]> =
                            pts.into_iter().filter(|p| edge(p) >= 2e-3).collect();
                        earth_skip.0 += n - pts.len();
                        for p in pts {
                            let over = p[1] - t.height_near(p[0], p[2], p[1] + 0.05);
                            earth.0 += 1;
                            earth.1 = earth.1.max(over);
                            // (5 mm: the vertices' plan rounding, under 1 mm, on strips up
                            // to about 2:1 steep; on a steeper triangle 1 mm in plan times
                            // its slope: a sliver 1 cm wide at a terrace wall's corner in
                            // Cefalù, x -9193.5 z -1021.0, drawn 6 mm over)
                            assert!(
                                over < tol,
                                "low {low}: earth behind a wall drawn {over:.3} m over the felt ground at ({:.2}, {:.2}, {:.2})",
                                p[0],
                                p[1],
                                p[2]
                            );
                        }
                    }
                }
            }
            let res_at = |x: f64, z: f64| {
                let (ax, az) = corner(x, z);
                ground.lod(ax, az).map_or(2.0, |l| l.res)
            };
            // Trees as `build_chunk` places them: as far over the terrain mesh as over the
            // lattice (raised out of the ground as there).
            for tr in &road.scene.trees {
                let (x, z) = (tr.p[0] as f64, tr.p[2] as f64);
                if !in_chunk(x, z) || !cell_plain(x, z) {
                    continue;
                }
                let Some(placed) = road_view::place_tree(t, sh, &ground, tr) else {
                    continue;
                };
                // (on the border of two pieces, each with its own triangles there, the mesh
                // has two heights)
                let on_border = |v: f64| (v - (v / P).round() * P).abs() < 1e-3;
                if on_border(x) || on_border(z) {
                    continue;
                }
                let Some(m) = mesh.at(x, z) else { continue };
                let g = t.ground_at(x, z);
                let raised = if g > tr.p[1] as f64 + 0.3 {
                    g
                } else {
                    tr.p[1] as f64
                };
                let off = (placed.p[1] as f64 - m) - (raised - t.natural(x, z));
                let e = &mut sc[0];
                e.0 += 1;
                e.1 += (res_at(x, z) > 2.0) as usize;
                e.2 = e.2.max(off.abs());
                assert!(
                    off.abs() < 5e-3,
                    "low {low}: tree at ({x}, {z}) {off:.3} m off the terrain mesh against the lattice"
                );
            }
            // Tufts' and shrubs' ground beyond a road's ground strip (`verge_detail`; not on
            // `low`): the terrain mesh.
            if !low {
                for ri in 0..t.road_count() {
                    for q in t.samples(ri) {
                        for sg in [-1.0, 1.0] {
                            let side = (sg > 0.0) as usize;
                            let edge = q.hw[side] + q.verge;
                            for out in [0.9, 1.9, 2.9] {
                                let dd = edge + road_view::STRIP + out;
                                let p = [q.p[0] + sg * dd * q.n[0], q.p[1] + sg * dd * q.n[1]];
                                if !in_chunk(p[0], p[1]) || !cell_plain(p[0], p[1]) {
                                    continue;
                                }
                                let Some(m) = mesh.at(p[0], p[1]) else {
                                    continue;
                                };
                                let y = road_view::verge_ground_y(
                                    t,
                                    sh,
                                    &ground,
                                    ri,
                                    q.s,
                                    sg * dd,
                                    edge,
                                    p,
                                );
                                let e = &mut sc[1];
                                e.0 += 1;
                                e.1 += (ground.below(t, sh, p[0], p[1]) > 1e-3) as usize;
                                e.2 = e.2.max((y - m).abs());
                                assert!(
                                    (y - m).abs() < 5e-3,
                                    "tuft ground at {p:?} {:.3} m off the terrain mesh",
                                    y - m
                                );
                            }
                        }
                    }
                }
            }
            let below = |x: f64, z: f64| ground.below(t, sh, x, z);
            // (the surface of the 2 m lattice of terrain heights, `terrain_y`)
            let lattice = |x: f64, z: f64| {
                let (x0, z0) = ((x / 2.0).floor() * 2.0, (z / 2.0).floor() * 2.0);
                let (u, v) = ((x - x0) / 2.0, (z - z0) / 2.0);
                let h = |a: f64, b: f64| road_view::terrain_y(t, sh, x0 + a, z0 + b);
                if u >= v {
                    h(0.0, 0.0) + (h(2.0, 0.0) - h(0.0, 0.0)) * u + (h(2.0, 2.0) - h(2.0, 0.0)) * v
                } else {
                    h(0.0, 0.0) + (h(2.0, 2.0) - h(0.0, 2.0)) * u + (h(0.0, 2.0) - h(0.0, 0.0)) * v
                }
            };
            // Walls as drawn: each foot column (its vertices' lowest at a point) that
            // reached under the lattice reaches under the terrain mesh.
            for w in &road.scene.walls {
                use m7_scene::format::wall;
                if [wall::BORE, wall::KERB, wall::RAILING].contains(&w.kind)
                    || w.pts.len() < 2
                    || !w.pts.iter().any(|p| in_chunk(p[0], p[1]))
                {
                    continue;
                }
                // (each column's lowest vertex: the wall drawn with `sink`)
                let columns = |sink: &dyn Fn(f64, f64) -> f64| {
                    let mut wt =
                        Tiles::chunk([kx - 64.0, kx + CHUNK + 64.0, kz - 64.0, kz + CHUNK + 64.0]);
                    crate::scenery_view::wall_mesh(
                        &mut wt,
                        t,
                        w,
                        &m7_scene::world::georef(&road.scene),
                        sink,
                        crate::scene::town_look(&road.scene),
                    );
                    let mut lowest: HashMap<(i64, i64), (f64, f64)> = HashMap::new();
                    for (_, m) in wt.into_layers() {
                        for v in m.pos {
                            let k = (
                                (v[0] as f64 * 100.0).round() as i64,
                                (v[2] as f64 * 100.0).round() as i64,
                            );
                            let e = lowest.entry(k).or_insert((0.0, f64::INFINITY));
                            e.1 = e.1.min(v[1] as f64);
                        }
                    }
                    lowest
                };
                let lowest = columns(&below);
                let mut flat: HashMap<(i64, i64), f64> = columns(&|_, _| 0.0)
                    .into_iter()
                    .map(|(k, v)| (k, v.1))
                    .collect();
                for ((kx2, kz2), (_, y)) in lowest {
                    let (x, z) = (kx2 as f64 / 100.0, kz2 as f64 / 100.0);
                    // (on natural ground: beside a wall the terrain is cut at its line and
                    // drawn at each side's level, the wall's own test)
                    if !in_chunk(x, z) || !cell_plain(x, z) {
                        continue;
                    }
                    let Some(m) = mesh.at(x, z) else { continue };
                    // (the same column unlowered: in the lattice?)
                    let Some(y0) = flat.remove(&(kx2, kz2)) else {
                        continue;
                    };
                    if y0 >= lattice(x, z) {
                        continue;
                    }
                    let e = &mut sc[2];
                    e.0 += 1;
                    e.1 += (y0 - y > 1e-3) as usize;
                    e.2 = e.2.max(y - m);
                    assert!(
                        y < m + 2e-3,
                        "low {low}: wall foot at ({x}, {z}) {:.3} m over the terrain mesh",
                        y - m
                    );
                }
            }
            // Props as drawn: where a foot vertex reached under the lattice it reaches
            // under the terrain mesh; nothing above the foot moves.
            for p in &road.scene.props {
                if !in_chunk(p.p[0], p.p[2]) || p.kind == m7_scene::format::prop::BOAT {
                    continue;
                }
                let d = below(p.p[0], p.p[2]);
                let mut b0 = MeshBuilder::new();
                crate::scenery_view::placed_prop(&mut b0, p, None, 0.0, sea);
                let mut b1 = MeshBuilder::new();
                crate::scenery_view::placed_prop(&mut b1, p, None, d, sea);
                assert_eq!(b0.pos.len(), b1.pos.len());
                // (off the roads' ribbons: on one it stands on the verge as drawn)
                let on_ribbon = t
                    .hits(p.p[0], p.p[2])
                    .into_iter()
                    .flatten()
                    .next()
                    .is_some();
                if let Some(v) = b1
                    .pos
                    .iter()
                    .min_by(|a, b| a[1].total_cmp(&b[1]))
                    .filter(|_| !on_ribbon)
                {
                    if let Some(m) = mesh.at(v[0] as f64, v[2] as f64) {
                        let o = v[1] as f64 - m;
                        if o > 0.01 {
                            float[0] = (float[0].0 + 1, float[0].1.max(o));
                        }
                    }
                }
                for (v0, v1) in b0.pos.iter().zip(&b1.pos) {
                    if v0[1] as f64 > p.p[1] + 1e-3 {
                        assert_eq!(v0, v1, "low {low}: prop {} at {:?} moved", p.kind, p.p);
                        continue;
                    }
                    let (x, z) = (v1[0] as f64, v1[2] as f64);
                    if (v0[1] as f64) >= lattice(x, z) {
                        continue;
                    }
                    let Some(m) = mesh.at(x, z) else { continue };
                    let e = &mut sc[3];
                    e.0 += 1;
                    e.1 += (d > 1e-3) as usize;
                    e.2 = e.2.max(v1[1] as f64 - m);
                    assert!(
                        (v1[1] as f64) < m + 2e-3,
                        "low {low}: prop {} at {:?}: foot {:.3} m over the terrain mesh",
                        p.kind,
                        p.p,
                        v1[1] as f64 - m
                    );
                }
            }
            // Shelter posts as drawn: a foot that reached under the lattice reaches under
            // the terrain mesh.
            for b in &road.scene.buildings {
                if b.roof != m7_scene::format::roof::SHELTER
                    || !b.pts.iter().any(|p| in_chunk(p[0], p[1]))
                {
                    continue;
                }
                let mut b1 = MeshBuilder::new();
                // (a shelter: no monument)
                crate::scenery_view::building_mesh(
                    &mut b1,
                    b,
                    None,
                    &m7_scene::world::georef(&road.scene),
                    t,
                    &below,
                    crate::scenery_view::Monuments::Off,
                );
                for p in m7_scene::shapes::shelter_posts(b) {
                    if !in_chunk(p[0], p[1]) {
                        continue;
                    }
                    let foot = b1
                        .pos
                        .iter()
                        .filter(|v| (v[0] as f64 - p[0]).hypot(v[2] as f64 - p[1]) < 0.2)
                        .map(|v| v[1] as f64)
                        .fold(f64::INFINITY, f64::min);
                    let Some(m) = mesh.at(p[0], p[1]) else {
                        continue;
                    };
                    if foot - m > 0.01 {
                        float[1] = (float[1].0 + 1, float[1].1.max(foot - m));
                    }
                    if t.height_at(p[0], p[1]) - 0.2 >= lattice(p[0], p[1]) {
                        continue;
                    }
                    let e = &mut sc[4];
                    e.0 += 1;
                    e.1 += (below(p[0], p[1]) > 1e-3) as usize;
                    e.2 = e.2.max(foot - m);
                    assert!(
                        foot < m + 2e-3,
                        "low {low}: shelter post at {p:?}: foot {:.3} m over the terrain mesh",
                        foot - m
                    );
                }
            }
        }
        eprintln!(
            "drawn ground (low {low}): {} chunks, {n} nodes of the 2 m lattice on natural ground ({coarse} under triangles coarser than 2 m): at most {over:.4} m over, {under:.3} m under ({:.0} % of the piece's bound at most); {dry} dry nodes dry; vertices beside roads dropped {road_drop:.3} m at most",
            keys.len(),
            share * 100.0
        );
        for (k, (c, l, w)) in sc.iter().enumerate() {
            eprintln!(
                "  {}: {c} checked ({l} on coarse or lowered ground), {} {:.4} m",
                names[k],
                if k < 2 { "most off" } else { "highest over" },
                w
            );
        }
        eprintln!(
            "  over the mesh by more than 1 cm whatever the lattice (not checked): {} props' lowest vertex off the roads (up to {:.3} m), {} shelter posts (up to {:.3} m)",
            float[0].0, float[0].1, float[1].0, float[1].1
        );
        eprintln!(
            "  earth behind walls: {} points checked, at most {:.4} m over the felt ground ({} skipped by an edge, tolerance up to {:.4} m)",
            earth.0, earth.1, earth_skip.0, earth_skip.1
        );
        assert!(earth.0 > 1000, "{} points of earth behind walls", earth.0);
        // (full geometry draws few pieces coarser than 2 m, and few trees stand on them)
        assert!(coarse > 30_000, "{coarse} nodes under coarse triangles");
        assert!(
            sc[0].0 > 1000 && (!low || sc[0].1 > 100),
            "{:?} trees",
            sc[0]
        );
        assert!(sc[2].0 > 500, "{:?} wall columns", sc[2]);
        assert!(
            sc[3].0 > 10 && sc[4].0 > 10,
            "{:?} props, {:?} shelter posts",
            sc[3],
            sc[4]
        );
        assert!(low || sc[1].0 > 50, "{:?} tuft ground points", sc[1]);
    }
    road_view::LOW_HERE.with(|c| c.set(false));
}

/// The railway's bed is drawn where it is felt (`m7_scene::ground`): in every chunk the
/// ground set holds, built as the game builds it, full and `low`, every upward-facing
/// triangle (normal 60 degrees or less off the vertical) of the railway's layers (2 and 6)
/// in the bed's colours (ballast, sleepers, rails; not the masts and wires over it) whose
/// centroid lies within 2.7 m of a track's line stands, at its centroid, within 1 mm
/// of the level felt there (`level_height` at its own height: not a road deck or the hill
/// over a covered stretch) or under it where something else is felt over it (the
/// model's ground in a cutting, at a platform or a crossing's road; the ballast under its
/// own sleepers and rails, another line's bed at a turnout; counted and printed by area
/// in plan). Never over it.
#[test]
fn drawn_railway_is_felt() {
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    let t = road.terrain.as_ref();
    let mut track = SegGrid::new();
    for l in &road.scene.railway {
        for g in l.pts.windows(2) {
            track.add([g[0][0], g[0][2]], [g[1][0], g[1][2]], 0.0, false, 3.0);
        }
    }
    let keys = t.ground_sets().keys();
    let bed: Vec<[f32; 4]> = [road_view::BALLAST_RGB, road_view::SLEEPER_RGB, road_view::RAIL_RGB]
        .iter()
        .map(|c| {
            let l = bevy::color::Color::srgba(c[0], c[1], c[2], c[3]).to_linear();
            [l.red, l.green, l.blue, l.alpha]
        })
        .collect();
    let is_bed = |c: &[f32; 4]| bed.iter().any(|b| (0..4).all(|i| (b[i] - c[i]).abs() < 1e-6));
    for low in [false, true] {
        road_view::LOW_HERE.with(|c| c.set(low));
        // (triangles checked; their area in plan [m2]: all, felt within 1 mm, under the
        // model's ground, under another bed; the worst over the felt top and where)
        let mut n = 0usize;
        let (mut all, mut on, mut model, mut other) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let mut worst = (f64::NEG_INFINITY, [0.0; 3]);
        for &key in &keys {
            let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
            for (layer, mesh, _) in chunk_lists(road, sh, key) {
                if !matches!(layer, 2 | 6) {
                    continue;
                }
                let (
                    Some(bevy::mesh::VertexAttributeValues::Float32x3(p)),
                    Some(bevy::mesh::VertexAttributeValues::Float32x4(col)),
                ) = (
                    mesh.attribute(bevy::mesh::Mesh::ATTRIBUTE_POSITION),
                    mesh.attribute(bevy::mesh::Mesh::ATTRIBUTE_COLOR),
                )
                else {
                    continue;
                };
                for (c, cc) in p.chunks(3).zip(col.chunks(3)) {
                    if !is_bed(&cc[0]) {
                        continue;
                    }
                    let v = |q: [f32; 3]| [q[0] as f64 + x0, q[1] as f64, q[2] as f64 + z0];
                    let q = [v(c[0]), v(c[1]), v(c[2])];
                    let e1 = [q[1][0] - q[0][0], q[1][1] - q[0][1], q[1][2] - q[0][2]];
                    let e2 = [q[2][0] - q[0][0], q[2][1] - q[0][1], q[2][2] - q[0][2]];
                    let nm = [
                        e1[1] * e2[2] - e1[2] * e2[1],
                        e1[2] * e2[0] - e1[0] * e2[2],
                        e1[0] * e2[1] - e1[1] * e2[0],
                    ];
                    let nl = (nm[0] * nm[0] + nm[1] * nm[1] + nm[2] * nm[2]).sqrt();
                    if nl < 1e-9 || nm[1] / nl < 0.5 {
                        continue;
                    }
                    let m = [0, 1, 2].map(|i| (q[0][i] + q[1][i] + q[2][i]) / 3.0);
                    if track.near(m[0], m[2]).is_none_or(|d| d.0 > 2.7) {
                        continue;
                    }
                    n += 1;
                    let area = 0.5 * nm[1].abs();
                    all += area;
                    let d = m[1] - t.level_height(m[0], m[2], m[1]);
                    if d > worst.0 {
                        worst = (d, m);
                    }
                    if d.abs() <= 0.001 {
                        on += area;
                    } else if d < 0.0 && t.level_height_model(m[0], m[2], m[1]) > m[1] + 0.001 {
                        model += area;
                    } else if d < 0.0 {
                        other += area;
                    }
                }
            }
        }
        eprintln!(
            "{}: {n} drawn railway triangles within 2.7 m of a track, {all:.0} m2: {on:.0} m2 felt within 1 mm, {model:.0} m2 under the model's ground, {other:.0} m2 under the bed's own sleepers and rails or another line's bed; the most over the felt top {:+.4} m at ({:.1}, {:.2}, {:.1})",
            if low { "low" } else { "full" },
            worst.0,
            worst.1[0],
            worst.1[1],
            worst.1[2]
        );
        assert!(n > 100_000, "{n} triangles");
        assert!(worst.0 <= 0.001, "drawn {:+.4} m over the felt top", worst.0);
        // (regression band: on the scene as baked, 85 % of the area is felt or under the
        // set's own higher parts, 15 % under the model's ground: the shoulders under a
        // crossing's road, platforms, cuttings, two thirds of it by under 10 cm, a third at
        // Cefalù's station. It was 12 % while the scene's 2 m grid lay off the lattice the
        // ground is drawn on, which wore the lidar's bumps down)
        assert!(on + other > 0.83 * all, "{:.0} of {all:.0} m2 felt", on + other);
    }
    road_view::LOW_HERE.with(|c| c.set(false));
}

/// What a chunk's mesh holds of the kerbed pavements, the platforms, the rail decks' tops and
/// the earth behind walls is its ground set's triangles (`road_view::ground_set`): every
/// triangle of the set's chunk drawn from it (`own`, `Part::Kerb` in the walls' layer,
/// `Part::Platform` in layer 2, `Part::Deck` in the structures' layer, the fills behind the
/// decks' ends (`Part::DeckEnd`) in layer 2 in the ballast's colour, `Part::Fill` in the
/// walls' layer, shaded per wall segment) is in that layer,
/// the same corners (as the mesh stores them, relative to the chunk's corner) in its face's
/// colour, once each. Where two sources give the same triangle (on tusa-cefalu of scene pack
/// 3, walls 713 and 714, two retaining walls whose lines overlap along two segments at
/// (-70244, -36512), each with its own earth: 4 triangles, as on main;
/// more on pack 6's bake, whose walls there were cut again; each earth of two different walls
/// within 3 m of that point), it is drawn once per source, each in its source's colour. One
/// kerb's crumb, named below, has triangles twice in itself: they are drawn twice, in one
/// colour. (Nothing else draws them: `scenery_view` leaves `wall::KERB`,
/// `structures_view::station` the platform and `rail_bridge` the deck's top to the set,
/// `scenery_view::wall_backfill` only closes the earth's ends. Other walls share the sides'
/// colour, so the layers are not searched for strays by colour.)
#[test]
fn drawn_kerbs_platforms_decks_and_earth_are_the_sets() {
    use m7_scene::ground::Part;
    let Some((road, sh)) = scene() else {
        return;
    };
    let t = road.terrain.as_ref();
    let g = t.ground_sets();
    let geo = m7_scene::world::georef(&road.scene);
    road_view::LOW_HERE.with(|c| c.set(false));
    // (a triangle as the mesh stores it: corners relative to the chunk's corner, in f32,
    // sorted; its colour as the mesh stores it, linear)
    type Key3 = [[u32; 3]; 3];
    let norm = |mut v: [[f32; 3]; 3]| -> Key3 {
        v.sort_by(|a, b| {
            a.iter()
                .zip(b)
                .map(|(x, y)| x.total_cmp(y))
                .find(|o| o.is_ne())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        v.map(|q| q.map(f32::to_bits))
    };
    let linear = |c: [f32; 4]| {
        let l = bevy::color::Color::srgba(c[0], c[1], c[2], c[3]).to_linear();
        [l.red, l.green, l.blue, l.alpha]
    };
    let close = |a: &[f32; 4], b: &[f32; 4]| (0..4).all(|i| (a[i] - b[i]).abs() < 1e-6);
    let (mut n, mut tiny, mut chunks) = (0usize, 0usize, 0usize);
    let (mut earth, mut twice) = (0usize, 0usize);
    let _from = crate::meshes::origin_from(road_view::scene_origin(road));
    for key in g.keys() {
        let Some(ch) = t.ground_chunk(key) else { continue };
        let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
        let mut want: HashMap<(u8, Key3), Vec<[f32; 4]>> = HashMap::new();
        // (each triangle's source: the wall of an earth triangle, None for the other parts;
        // its corners in the world)
        let mut whence: HashMap<(u8, Key3), Vec<(Option<usize>, [[f64; 3]; 3])>> = HashMap::new();
        for (j, tri) in ch.tris().iter().enumerate().filter(|(_, g)| g.own) {
            let mut wall = None;
            let (layer, col) = match tri.part {
                Part::Fill => {
                    let (wi, i) = ch.fill_source(j).expect("a fill triangle's wall");
                    earth += 1;
                    wall = Some(wi);
                    (
                        crate::scenery_view::LAYER_WALLS,
                        crate::scenery_view::earth_colour(crate::scenery_view::wall_key(&road.scene.walls[wi], &geo), i),
                    )
                }
                Part::Kerb(f) => {
                    let (wi, i) = ch.kerb_source(j).expect("a kerb triangle's segment");
                    let w = &g.kerbs()[wi];
                    // (the segment named is the triangle's: its corners in its outline)
                    let hull = m7_scene::ground::kerb_hull(w, i);
                    assert!(
                        tri.p.iter().all(|q| (0..hull.len()).all(|h| {
                            let (a, b) = (hull[h], hull[(h + 1) % hull.len()]);
                            (b[0] - a[0]) * (q[2] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]) >= -1e-9
                        })),
                        "a kerb triangle outside the outline of the segment it is said to be of"
                    );
                    (
                        crate::scenery_view::LAYER_WALLS,
                        crate::scenery_view::kerb_colour(f, crate::scenery_view::wall_key(w, &geo), i),
                    )
                }
                Part::Platform(f) => (2, crate::structures_view::platform_colour(f)),
                Part::Deck { arch } => (
                    crate::structures_view::LAYER_SCENERY,
                    crate::structures_view::deck_colour(arch),
                ),
                Part::Level { asphalt } => (crate::structures_view::LAYER_SCENERY, crate::structures_view::level_colour(asphalt)),
                Part::DeckEnd { .. } => (2, road_view::BALLAST_RGB),
                _ => continue,
            };
            let w = tri.p.map(|q| road_view::v3(q[0], q[1], q[2]));
            if (w[1] - w[0]).cross(w[2] - w[0]).length_squared() < 1e-14 {
                tiny += 1;
                continue;
            }
            let off = crate::meshes::to_f32(x0, z0);
            let v = w.map(|q| [q.x - off[0], q.y, q.z - off[1]]);
            want.entry((layer, norm(v))).or_default().push(linear(col));
            whence
                .entry((layer, norm(v)))
                .or_default()
                .push((wall, tri.p));
        }
        if want.is_empty() {
            continue;
        }
        chunks += 1;
        let mut got: HashMap<(u8, Key3), Vec<[f32; 4]>> = HashMap::new();
        for (layer, mesh, _) in chunk_lists(road, sh, key) {
            let (
                Some(bevy::mesh::VertexAttributeValues::Float32x3(p)),
                Some(bevy::mesh::VertexAttributeValues::Float32x4(col)),
            ) = (
                mesh.attribute(bevy::mesh::Mesh::ATTRIBUTE_POSITION),
                mesh.attribute(bevy::mesh::Mesh::ATTRIBUTE_COLOR),
            )
            else {
                continue;
            };
            for (c, cc) in p.chunks(3).zip(col.chunks(3)) {
                let k = (layer, norm([c[0], c[1], c[2]]));
                if want.contains_key(&k) {
                    got.entry(k).or_default().push(cc[0]);
                }
            }
        }
        for (k, cols) in &want {
            let drawn = got.get(k).map_or(&[][..], |v| &v[..]);
            // (as many times as the set has it, each source's colour once)
            let mut left: Vec<[f32; 4]> = drawn.to_vec();
            let all_found = cols.iter().all(|c| {
                left.iter()
                    .position(|d| close(d, c))
                    .map(|i| left.swap_remove(i))
                    .is_some()
            });
            assert!(
                drawn.len() == cols.len() && all_found,
                "chunk {key:?}: a triangle of the set drawn {} times (colours {drawn:?}), not {} ({cols:?})",
                drawn.len(),
                cols.len()
            );
            n += cols.len();
            if cols.len() > 1 {
                twice += 1;
                // (the known pair only: earth, from two different walls, at (-70244, -36512))
                let from = &whence[k];
                let walls: Vec<Option<usize>> = from.iter().map(|f| f.0).collect();
                // (and a crumb of a pavement, 8 cm across, that its own cut leaves twice)
                if from.iter().all(|f| f.0.is_none() && f.1.iter().all(|q| (q[0] + 76473.8).hypot(q[2] + 37505.5) < 0.2)) {
                    continue;
                }
                assert!(
                    walls.iter().all(Option::is_some)
                        && (1..walls.len()).all(|a| (0..a).all(|b| walls[a] != walls[b])),
                    "chunk {key:?}: a triangle drawn {} times, not earth of as many walls: {walls:?}",
                    cols.len()
                );
                assert!(
                    from.iter()
                        .all(|f| f.1.iter().all(|q| {
                            (q[0] + 70243.7).abs() < 3.0 && (q[2] + 36511.5).abs() < 3.0
                        })),
                    "chunk {key:?}: a triangle drawn {} times away from (-70244, -36512): {:?}",
                    cols.len(),
                    from[0].1
                );
            }
        }
    }
    eprintln!("{n} kerb, platform, deck and earth triangles ({earth} of the earth) in {chunks} chunks drawn as the set has them ({twice} the same from two sources, drawn once for each); {tiny} under the mesh's smallest triangle, not drawn");
    assert!(n > 20_000 && earth > 50_000, "{n}, {earth}");
    // (30 and 2 measured. Ten of the 30 and one of the 2 came with the rule that a place in a bend tighter
    // than its road is wide is measured from the leg nearer to it. They are all in the crumb of one kerb,
    // 8 cm by 4, at the inner corner of the hairpin of Via Dante Alighieri (38.018453, 14.161495): the
    // pavement's corner that stood a metre into the lane there, across its edge line, is gone, and the cut
    // that takes it off goes through the crumb. The two of each pair are one kerb's own, of one colour, and
    // cover 7 cm2 together)
    assert!(twice <= 30, "{twice} triangles the same from two sources");
    // (each of under 0.05 mm2: a crumb of a cut the picture leaves out unseen)
    assert!(tiny <= 2, "{tiny} triangles under the mesh's smallest");
}

/// Line segments (xz) in 16 m cells, each with a radius and a flag: the nearest one to a
/// point, for the surveys (walls' lines, the railway's centre lines).
struct SegGrid {
    cells: HashMap<(i32, i32), Vec<([f64; 2], [f64; 2], f64, bool)>>,
}

impl SegGrid {
    fn new() -> SegGrid {
        SegGrid {
            cells: HashMap::new(),
        }
    }

    fn add(&mut self, a: [f64; 2], b: [f64; 2], r: f64, flag: bool, reach: f64) {
        let f = |v: f64| (v / 16.0).floor() as i32;
        for i in f(a[0].min(b[0]) - reach)..=f(a[0].max(b[0]) + reach) {
            for k in f(a[1].min(b[1]) - reach)..=f(a[1].max(b[1]) + reach) {
                self.cells.entry((i, k)).or_default().push((a, b, r, flag));
            }
        }
    }

    /// (distance, radius, flag) of the nearest segment registered around the point.
    fn near(&self, x: f64, z: f64) -> Option<(f64, f64, bool)> {
        let c = self
            .cells
            .get(&((x / 16.0).floor() as i32, (z / 16.0).floor() as i32))?;
        let mut best: Option<(f64, f64, bool)> = None;
        for &(a, b, r, flag) in c {
            let d = [b[0] - a[0], b[1] - a[1]];
            let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
            let u = (((x - a[0]) * d[0] + (z - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
            let dist = (x - a[0] - u * d[0]).hypot(z - a[1] - u * d[1]);
            if best.is_none_or(|q| dist < q.0) {
                best = Some((dist, r, flag));
            }
        }
        best
    }
}

/// One triangle as a height function over xz: y = y0 + w1 dy1 + w2 dy2 with the two
/// barycentric weights linear in (x - x0, z - z0).
#[derive(Clone, Copy)]
struct TriEq {
    x0: f64,
    z0: f64,
    y0: f64,
    a1: f64,
    b1: f64,
    a2: f64,
    b2: f64,
    dy1: f64,
    dy2: f64,
}

/// Upward-facing triangles over one chunk in 1 m cells (the lists flat, one after
/// another): the highest surface at or under a height at a point. The survey's picture of
/// "what is drawn", and the measured stand-in for wheels that ask the drawn geometry.
struct TriGrid {
    x0: f64,
    z0: f64,
    n: usize,
    start: Vec<u32>,
    ids: Vec<u32>,
    tri: Vec<TriEq>,
    layer: Vec<u8>,
}

impl TriGrid {
    fn new(x0: f64, z0: f64, tris: &[(u8, [[f64; 3]; 3])]) -> TriGrid {
        let n = CHUNK as usize;
        let span = |q: &[[f64; 3]; 3]| {
            let lo = |c: usize, o: f64| {
                ((q.iter().map(|v| v[c]).fold(f64::INFINITY, f64::min) - o).floor() as i64)
                    .clamp(0, n as i64 - 1) as usize
            };
            let hi = |c: usize, o: f64| {
                ((q.iter().map(|v| v[c]).fold(f64::NEG_INFINITY, f64::max) - o).floor() as i64)
                    .clamp(0, n as i64 - 1) as usize
            };
            (lo(0, x0), hi(0, x0), lo(2, z0), hi(2, z0))
        };
        let inside = |q: &[[f64; 3]; 3]| {
            q.iter()
                .any(|v| v[0] >= x0 - 64.0 && v[0] <= x0 + CHUNK + 64.0)
                && q.iter().map(|v| v[0]).fold(f64::NEG_INFINITY, f64::max) >= x0
                && q.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min) <= x0 + CHUNK
                && q.iter().map(|v| v[2]).fold(f64::NEG_INFINITY, f64::max) >= z0
                && q.iter().map(|v| v[2]).fold(f64::INFINITY, f64::min) <= z0 + CHUNK
        };
        let mut tri = Vec::new();
        let mut layer = Vec::new();
        let mut spans = Vec::new();
        for (l, q) in tris {
            if !inside(q) {
                continue;
            }
            let (e1x, e1z) = (q[1][0] - q[0][0], q[1][2] - q[0][2]);
            let (e2x, e2z) = (q[2][0] - q[0][0], q[2][2] - q[0][2]);
            let d = e1x * e2z - e2x * e1z;
            if d.abs() < 1e-9 {
                continue;
            }
            tri.push(TriEq {
                x0: q[0][0],
                z0: q[0][2],
                y0: q[0][1],
                a1: e2z / d,
                b1: -e2x / d,
                a2: -e1z / d,
                b2: e1x / d,
                dy1: q[1][1] - q[0][1],
                dy2: q[2][1] - q[0][1],
            });
            layer.push(*l);
            spans.push(span(q));
        }
        let mut count = vec![0u32; n * n + 1];
        for s in &spans {
            for i in s.0..=s.1 {
                for k in s.2..=s.3 {
                    count[k * n + i + 1] += 1;
                }
            }
        }
        for c in 1..count.len() {
            count[c] += count[c - 1];
        }
        let start = count.clone();
        let mut fill = count;
        let mut ids = vec![0u32; *start.last().unwrap() as usize];
        for (t, s) in spans.iter().enumerate() {
            for i in s.0..=s.1 {
                for k in s.2..=s.3 {
                    ids[fill[k * n + i] as usize] = t as u32;
                    fill[k * n + i] += 1;
                }
            }
        }
        TriGrid {
            x0,
            z0,
            n,
            start,
            ids,
            tri,
            layer,
        }
    }

    fn bytes(&self) -> usize {
        self.start.len() * 4
            + self.ids.len() * 4
            + self.tri.len() * std::mem::size_of::<TriEq>()
            + self.layer.len()
    }

    /// The highest surface at or under `ymax` at the point, and its layer.
    #[inline]
    fn top(&self, x: f64, z: f64, ymax: f64) -> Option<(f64, u8)> {
        let i = ((x - self.x0) as usize).min(self.n - 1);
        let k = ((z - self.z0) as usize).min(self.n - 1);
        let c = k * self.n + i;
        let mut best = f64::NEG_INFINITY;
        let mut bl = 0u8;
        for &t in &self.ids[self.start[c] as usize..self.start[c + 1] as usize] {
            let q = &self.tri[t as usize];
            let (dx, dz) = (x - q.x0, z - q.z0);
            let w1 = q.a1 * dx + q.b1 * dz;
            let w2 = q.a2 * dx + q.b2 * dz;
            if w1 >= -1e-7 && w2 >= -1e-7 && w1 + w2 <= 1.0 + 1e-7 {
                let y = q.y0 + w1 * q.dy1 + w2 * q.dy2;
                if y > best && y <= ymax {
                    best = y;
                    bl = self.layer[t as usize];
                }
            }
        }
        (best > f64::NEG_INFINITY).then_some((best, bl))
    }
}

/// THE MEASUREMENT FOR THE DRAWN / FELT DESIGN (a survey, printed; nothing asserted).
/// Every chunk along road 0 (both sides, 60 m out), full geometry: on a 0.5 m raster, the
/// top drawn surface a car could stand on (upward faces, 60 degrees or less off the
/// vertical, of terrain, ribbons, junctions, walls and the earth behind them, railway,
/// minor roads, structures; the triangles of the chunk and its eight neighbours) against
/// the top level the physics feels there (`height_at`). By kind of the top drawn surface:
/// how many points agree within 2 cm, how many stand over the felt ground (the car sinks
/// into what is drawn) and under it (the car floats over what is drawn), and the worst of
/// each with its place. With `M7_SURVEY_OUT` set, a CSV of every 32 m cell holding a
/// disagreement over 5 cm. Also timed, on the same points: `height_near` against a lookup
/// in the drawn triangles (1 m cells), the cost of that index and its size.
/// `cargo test --release -p m7-app -- --ignored drawn_against_felt_survey --nocapture`.
#[test]
#[ignore]
fn drawn_against_felt_survey() {
    use m7_physics::Terrain;
    use m7_scene::format::wall;
    use std::time::{Duration, Instant};
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    let t = road.terrain.as_ref();
    let len = t.road_length(0);
    let mut keys = BTreeSet::new();
    let mut s = 0.0;
    while s <= len {
        for d in [-60.0, -30.0, 0.0, 30.0, 60.0] {
            let (c, _, _) = t.road_point(0, s, d);
            keys.insert(key_of(c[0], c[1]));
        }
        s += 20.0;
    }
    if let Ok(v) = std::env::var("M7_SURVEY_CHUNKS") {
        let n: usize = v.parse().unwrap();
        let step = (keys.len() / n.max(1)).max(1);
        keys = keys.iter().copied().step_by(step).collect();
    }
    let mut walls = SegGrid::new();
    for w in road.scene.walls.iter().filter(|w| w.pts.len() >= 2) {
        let r = 1.25 * 0.5 * w.thick + 0.01;
        for g in w.pts.windows(2) {
            walls.add(g[0], g[1], r, w.kind == wall::KERB, r + 0.1);
        }
    }
    let mut wide = SegGrid::new();
    for w in road.scene.walls.iter().filter(|w| w.pts.len() >= 2) {
        for g in w.pts.windows(2) {
            wide.add(g[0], g[1], 0.0, false, 3.0);
        }
    }
    let mut track = SegGrid::new();
    for l in &road.scene.railway {
        for g in l.pts.windows(2) {
            track.add([g[0][0], g[0][2]], [g[1][0], g[1][2]], 0.0, false, 9.0);
        }
    }
    // (the rows split: platforms by the station buildings, the road ends' barriers, the
    // railway's bridge decks and the viaducts the track runs on)
    let stations: Vec<[f64; 2]> = road
        .scene
        .buildings
        .iter()
        .filter(|b| crate::structures_view::is_station(b))
        .map(|b| crate::structures_view::centre(&b.pts))
        .collect();
    let mut barriers = SegGrid::new();
    for l in &road.scene.barriers {
        for g in l.pts.windows(2) {
            barriers.add([g[0][0], g[0][2]], [g[1][0], g[1][2]], 0.0, false, 3.0);
        }
    }
    let decks = m7_scene::ground::rail_decks(&road.scene);
    // (viaducts of the `VIADUCT` kind every point of whose axis is within 3 m of a track:
    // the railway's; their half widths)
    let mut rail_viaducts = SegGrid::new();
    for v in road
        .scene
        .scenery
        .iter()
        .filter(|v| v.kind == m7_scene::format::scenery::VIADUCT && v.pts.len() >= 2)
    {
        if v.pts.iter().all(|q| track.near(q[0], q[2]).is_some_and(|n| n.0 <= 3.0)) {
            for g in v.pts.windows(2) {
                rail_viaducts.add([g[0][0], g[0][2]], [g[1][0], g[1][2]], v.half + 1.0, false, v.half + 1.0);
            }
        }
    }
    const LAYERS: [u8; 13] = [0, 1, 2, 5, 6, 7, 8, 9, 10, 14, 17, road_view::LAYER_MINOR, road_view::LAYER_RAILS];
    // The upward faces of one chunk, in the world.
    let faces = |key: Key| -> Vec<(u8, [[f64; 3]; 3])> {
        let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
        let mut out = Vec::new();
        for (layer, mesh, _) in chunk_lists(road, sh, key) {
            if !LAYERS.contains(&layer) {
                continue;
            }
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) =
                mesh.attribute(bevy::mesh::Mesh::ATTRIBUTE_POSITION)
            else {
                continue;
            };
            for c in p.chunks(3) {
                let v = |q: [f32; 3]| [q[0] as f64 + x0, q[1] as f64, q[2] as f64 + z0];
                let q = [v(c[0]), v(c[1]), v(c[2])];
                let e1 = [q[1][0] - q[0][0], q[1][1] - q[0][1], q[1][2] - q[0][2]];
                let e2 = [q[2][0] - q[0][0], q[2][1] - q[0][1], q[2][2] - q[0][2]];
                let n = [
                    e1[1] * e2[2] - e1[2] * e2[1],
                    e1[2] * e2[0] - e1[0] * e2[2],
                    e1[0] * e2[1] - e1[1] * e2[0],
                ];
                let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if nl < 1e-9 || n[1] / nl < 0.5 {
                    continue;
                }
                // (details, thin things and guard rails away from the track)
                if matches!(layer, 6 | 17 | road_view::LAYER_RAILS) {
                    let m = [
                        (q[0][0] + q[1][0] + q[2][0]) / 3.0,
                        (q[0][2] + q[1][2] + q[2][2]) / 3.0,
                    ];
                    if track.near(m[0], m[1]).is_none_or(|n| n.0 > 8.0) {
                        continue;
                    }
                }
                out.push((layer, q));
            }
        }
        out
    };
    #[derive(Clone)]
    struct Tally {
        n: usize,
        bins: [usize; 7],
        up: (f64, [f64; 3]),
        down: (f64, [f64; 3]),
    }
    let mut tally: std::collections::BTreeMap<&'static str, Tally> = Default::default();
    let mut cells: std::collections::BTreeMap<(&'static str, i32, i32), (usize, f64, f64)> =
        Default::default();
    let mut bare = (0usize, 0usize, Vec::<[f64; 3]>::new());
    let mut cache: HashMap<Key, Arc<Vec<(u8, [[f64; 3]; 3])>>> = HashMap::new();
    let (mut t_build, mut t_index) = (Duration::ZERO, Duration::ZERO);
    let (mut n_tri, mut n_bytes, mut n_ids) = (0usize, 0usize, 0usize);
    // [on paving, elsewhere] x [felt lookup, drawn lookup]
    let mut timing = [[Duration::ZERO; 2]; 2];
    let mut timed = [0usize; 2];
    let mut built = 0usize;
    for &key in &keys {
        cache.retain(|k, _| k.0 >= key.0 - 1);
        let mut tris = Vec::new();
        for di in -1..=1 {
            for dk in -1..=1 {
                let k = (key.0 + di, key.1 + dk);
                let f = cache.entry(k).or_insert_with(|| {
                    let t0 = Instant::now();
                    let f = Arc::new(faces(k));
                    t_build += t0.elapsed();
                    built += 1;
                    f
                });
                tris.extend(f.iter().copied());
            }
        }
        let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
        let t0 = Instant::now();
        let grid = TriGrid::new(x0, z0, &tris);
        t_index += t0.elapsed();
        drop(tris);
        n_tri += grid.tri.len();
        n_bytes += grid.bytes();
        n_ids += grid.ids.len();
        let mut pts: [Vec<[f64; 3]>; 2] = [Vec::new(), Vec::new()];
        let m = (CHUNK / 0.5) as usize;
        for k in 0..m {
            for i in 0..m {
                let (x, z) = (x0 + (i as f64 + FX) * 0.5, z0 + (k as f64 + FZ) * 0.5);
                let felt = t.level_height(x, z, f64::INFINITY);
                let Some((y, layer)) = grid.top(x, z, f64::INFINITY) else {
                    bare.0 += 1;
                    if felt > t.sea_level() + 0.03 {
                        bare.1 += 1;
                        if bare.2.len() < 12 && bare.1 % 997 == 1 {
                            bare.2.push([x, felt, z]);
                        }
                    }
                    continue;
                };
                let rail = || track.near(x, z).map_or(f64::INFINITY, |n| n.0);
                let kind: &'static str = match layer {
                    0 if (y - felt).abs() <= 0.05 => "terrain",
                    // (a disagreement on the terrain: what is nearby, first match)
                    0 if (felt - t.height_at_bare(x, z)).abs() > 0.02 => {
                        "terrain: earth behind a wall felt, not drawn on top"
                    }
                    0 if rail() <= 6.0 => "terrain: within 6 m of the track",
                    0 if wide.near(x, z).is_some_and(|n| n.0 <= 2.5) => {
                        "terrain: within 2.5 m of a wall"
                    }
                    0 if !matches!(t.surface(x, z).0, m7_scene::terrain::Surface::Ground(_)) => {
                        "terrain: felt as road, verge or pavement, drawn as terrain"
                    }
                    0 if t.formation_gap(x, z) <= 2.0 => "terrain: within 2 m of a road's edge",
                    0 if (felt - t.ground_at(x, z)).abs() > 0.02 => {
                        "terrain: under a deck or over a tunnel"
                    }
                    0 if t.formation_gap(x, z).is_finite() => {
                        "terrain: a road's cutting or embankment (2 m and more from its edge)"
                    }
                    0 if (felt - t.natural(x, z)).abs() > 0.02 => {
                        "terrain: open ground, felt differs from the lattice"
                    }
                    0 => "terrain: open ground, felt is the lattice",
                    1 => "roads (asphalt, verges, pavements, paint)",
                    7 | 8 => "junctions (paving, islands, paint)",
                    5 | 14 => match walls.near(x, z).filter(|n| n.0 <= n.1) {
                        Some((_, _, true)) => "kerbs' tops",
                        Some((_, _, false)) => "walls' tops",
                        None => "earth behind walls",
                    },
                    2 | 6 | 17 | road_view::LAYER_MINOR => match rail() {
                        d if d <= 1.5 => "railway: ballast top, sleepers, rails",
                        d if d <= 2.7 => "railway: ballast shoulders",
                        d if d <= 8.0 => {
                            if stations.iter().any(|c| (c[0] - x).hypot(c[1] - z) <= 90.0) {
                                "beside the track: platforms (by a station)"
                            } else {
                                "beside the track: caps and the rest"
                            }
                        }
                        _ if barriers.near(x, z).is_some_and(|n| n.0 <= 1.5) => {
                            "road ends' barriers"
                        }
                        _ => "minor roads (and the rest of layers 2, 6, 17 off the track)",
                    },
                    9 => "road bridges, tunnels, culverts",
                    _ if m7_scene::ground::on_rail_deck(&decks, x, z) => {
                        "railway bridge decks (girder, arch, street decks)"
                    }
                    _ if rail_viaducts.near(x, z).is_some_and(|n| n.0 <= n.1) => {
                        "railway viaducts (the track on them)"
                    }
                    _ => "road viaducts, arches' masonry and the rest (scenery)",
                };
                let d = y - felt;
                let e = tally.entry(kind).or_insert(Tally {
                    n: 0,
                    bins: [0; 7],
                    up: (f64::NEG_INFINITY, [0.0; 3]),
                    down: (f64::INFINITY, [0.0; 3]),
                });
                e.n += 1;
                let b = match d {
                    d if d < -0.5 => 0,
                    d if d < -0.1 => 1,
                    d if d < -0.02 => 2,
                    d if d <= 0.02 => 3,
                    d if d <= 0.1 => 4,
                    d if d <= 0.5 => 5,
                    _ => 6,
                };
                e.bins[b] += 1;
                if d > e.up.0 {
                    e.up = (d, [x, y, z]);
                }
                if d < e.down.0 {
                    e.down = (d, [x, y, z]);
                }
                if d.abs() > 0.05 {
                    let c = cells
                        .entry((kind, (x / 32.0).floor() as i32, (z / 32.0).floor() as i32))
                        .or_insert((0, f64::NEG_INFINITY, f64::INFINITY));
                    c.0 += 1;
                    c.1 = c.1.max(d);
                    c.2 = c.2.min(d);
                }
                if (i + k) % 3 == 0 {
                    pts[!matches!(layer, 1 | 7 | 8) as usize].push([x, felt, z]);
                }
            }
        }
        for (w, pts) in pts.iter().enumerate() {
            let t0 = Instant::now();
            let mut acc = 0.0;
            for p in pts {
                acc += t.height_near(p[0], p[2], p[1] + 0.3);
            }
            std::hint::black_box(acc);
            timing[w][0] += t0.elapsed();
            let t0 = Instant::now();
            let mut acc = 0.0;
            for p in pts {
                acc += grid.top(p[0], p[2], p[1] + 0.3).map_or(0.0, |q| q.0);
            }
            std::hint::black_box(acc);
            timing[w][1] += t0.elapsed();
            timed[w] += pts.len();
        }
    }
    eprintln!(
        "{} chunks along road 0 ({len:.0} m), 0.5 m raster; each point is 0.25 m2",
        keys.len()
    );
    eprintln!("top drawn surface minus felt ground, by kind of the drawn surface:");
    eprintln!("  kind | points | under -50 cm | -50..-10 | -10..-2 | within 2 cm | 2..10 | 10..50 | over 50 cm | worst over (at) | worst under (at)");
    for (k, e) in &tally {
        eprintln!(
            "  {k} | {} | {} | {} | {} | {} | {} | {} | {} | {:+.3} ({:.1}, {:.2}, {:.1}) | {:+.3} ({:.1}, {:.2}, {:.1})",
            e.n, e.bins[0], e.bins[1], e.bins[2], e.bins[3], e.bins[4], e.bins[5], e.bins[6],
            e.up.0, e.up.1[0], e.up.1[1], e.up.1[2],
            e.down.0, e.down.1[0], e.down.1[1], e.down.1[2]
        );
    }
    eprintln!(
        "  nothing drawn over the point: {} points, {} of them with felt ground over the sea; some: {:?}",
        bare.0, bare.1, bare.2
    );
    let nk = keys.len() as f64;
    eprintln!(
        "cost: {built} chunks' meshes built in {:.1} s ({:.0} ms each); the index of drawn triangles {:.1} ms per chunk, {:.0} triangles, {:.1} per 1 m cell, {:.2} MB per chunk",
        t_build.as_secs_f64(),
        t_build.as_secs_f64() * 1e3 / built as f64,
        t_index.as_secs_f64() * 1e3 / nk,
        n_tri as f64 / nk,
        n_ids as f64 / nk / (CHUNK * CHUNK),
        n_bytes as f64 / nk / 1e6
    );
    for (w, name) in ["on paving", "elsewhere"].iter().enumerate() {
        eprintln!(
            "lookup {name}: {} points; felt model {:.0} ns, drawn triangles {:.0} ns per lookup",
            timed[w],
            timing[w][0].as_secs_f64() * 1e9 / timed[w].max(1) as f64,
            timing[w][1].as_secs_f64() * 1e9 / timed[w].max(1) as f64
        );
    }
    if let Ok(path) = std::env::var("M7_SURVEY_OUT") {
        let mut out = String::from("kind,x,z,points,max,min\n");
        for ((k, i, j), c) in &cells {
            out += &format!(
                "\"{k}\",{},{},{},{:.3},{:.3}\n",
                *i as f64 * 32.0 + 16.0,
                *j as f64 * 32.0 + 16.0,
                c.0,
                c.1,
                c.2
            );
        }
        std::fs::write(&path, out).unwrap();
        eprintln!(
            "cells with a disagreement over 5 cm: {} ({path})",
            cells.len()
        );
    }
}

/// THROWAWAY TRIAL for the drawn / felt design: a ground that answers heights from the
/// drawn triangles of the 3 x 3 chunks around a place (`TriGrid`, the level under the
/// asking point's height + 0.6 m), and the surface either from the scene's model or as
/// plain rigid ground (what a class carried by the triangle would cost: nothing).
struct MeshGround {
    scene: Arc<m7_scene::SceneTerrain>,
    k0: Key,
    grids: Vec<TriGrid>,
    surface: bool,
}

impl MeshGround {
    #[inline]
    fn grid(&self, x: f64, z: f64) -> Option<&TriGrid> {
        let k = key_of(x, z);
        let (i, j) = (k.0 - self.k0.0 + 1, k.1 - self.k0.1 + 1);
        ((0..3).contains(&i) && (0..3).contains(&j)).then(|| &self.grids[(j * 3 + i) as usize])
    }
}

impl m7_physics::Terrain for MeshGround {
    fn height(&self, x: f64, z: f64) -> f64 {
        self.height_near(x, z, f64::INFINITY)
    }
    fn height_near(&self, x: f64, z: f64, y: f64) -> f64 {
        match self.grid(x, z).and_then(|g| g.top(x, z, y + 0.6)) {
            Some(q) => q.0,
            None => self.scene.height_near(x, z, y),
        }
    }
    fn ground_near(&self, x: f64, z: f64, y: f64) -> m7_physics::Ground {
        if self.surface {
            self.scene.ground_near(x, z, y)
        } else {
            m7_physics::Ground::rigid(1.0)
        }
    }
}

/// THROWAWAY TRIAL: the roadster's step cost at five places along the route on the scene's
/// ground model, on the drawn triangles with the model's surface lookup, and on the drawn
/// triangles alone; with the ride each gives (RMS of the body's vertical acceleration).
/// `cargo test --release -p m7-app -- --ignored step_cost_on_drawn_triangles --nocapture`.
#[test]
#[ignore]
fn step_cost_on_drawn_triangles() {
    use m7_physics::nalgebra::Vector3;
    use m7_physics::{Car, CarParams, Controls, Terrain};
    let Some((road, sh)) = scene() else {
        eprintln!("tusa-cefalu not baked: skipped");
        return;
    };
    let t = &road.terrain;
    let faces = |key: Key| -> Vec<(u8, [[f64; 3]; 3])> {
        let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
        let mut out = Vec::new();
        for (layer, mesh, _) in chunk_lists(road, sh, key) {
            if ![0u8, 1, 5, 7, 8, 9].contains(&layer) {
                continue;
            }
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) =
                mesh.attribute(bevy::mesh::Mesh::ATTRIBUTE_POSITION)
            else {
                continue;
            };
            for c in p.chunks(3) {
                let v = |q: [f32; 3]| [q[0] as f64 + x0, q[1] as f64, q[2] as f64 + z0];
                let q = [v(c[0]), v(c[1]), v(c[2])];
                let n = (q[1][2] - q[0][2]) * (q[2][0] - q[0][0])
                    - (q[1][0] - q[0][0]) * (q[2][2] - q[0][2]);
                let e1 = [q[1][0] - q[0][0], q[1][1] - q[0][1], q[1][2] - q[0][2]];
                let e2 = [q[2][0] - q[0][0], q[2][1] - q[0][1], q[2][2] - q[0][2]];
                let nx = e1[1] * e2[2] - e1[2] * e2[1];
                let nz = e1[0] * e2[1] - e1[1] * e2[0];
                let nl = (nx * nx + n * n + nz * nz).sqrt();
                if nl > 1e-9 && n / nl >= 0.5 {
                    out.push((layer, q));
                }
            }
        }
        out
    };
    eprintln!("place | ground model: us/step, ride RMS m/s2, m driven | drawn triangles + model's surface | drawn triangles alone");
    for s in [1472.0, 3700.0, 14541.0, 17260.0, 26543.0] {
        let (p, yaw, _) = t.road_point(0, s, 1.7);
        let k0 = key_of(p[0], p[1]);
        let mut all: HashMap<Key, Vec<(u8, [[f64; 3]; 3])>> = HashMap::new();
        for i in -2..=2 {
            for j in -2..=2 {
                all.insert((k0.0 + i, k0.1 + j), faces((k0.0 + i, k0.1 + j)));
            }
        }
        let mut grids = Vec::new();
        for j in -1..=1 {
            for i in -1..=1 {
                let mut tris = Vec::new();
                for a in -1..=1 {
                    for b in -1..=1 {
                        tris.extend(all[&(k0.0 + i + a, k0.1 + j + b)].iter().copied());
                    }
                }
                grids.push(TriGrid::new(
                    (k0.0 + i) as f64 * CHUNK,
                    (k0.1 + j) as f64 * CHUNK,
                    &tris,
                ));
            }
        }
        let grids = std::cell::RefCell::new(Some(grids));
        let run = |terrain: Arc<dyn Terrain>| {
            let mut best = (f64::INFINITY, 0.0, 0.0);
            for _ in 0..3 {
                let mut car = Car::new(CarParams::scheggia());
                car.set_terrain(terrain.clone());
                car.reset(Vector3::new(p[0], 0.05, p[1]), yaw);
                let (mut vy, mut sum, mut n) = (0.0, 0.0, 0usize);
                let start = car.cg_position();
                let t0 = std::time::Instant::now();
                for i in 0..10_000 {
                    let thr = if car.telemetry().speed < 8.0 {
                        0.4
                    } else {
                        0.1
                    };
                    car.step(
                        0.001,
                        &Controls {
                            throttle: thr,
                            steer: 0.02 * (i as f64 * 1e-3).sin(),
                            ..Default::default()
                        },
                    );
                    let v = car.velocity().y;
                    if i > 2000 {
                        sum += ((v - vy) / 0.001).powi(2);
                        n += 1;
                    }
                    vy = v;
                }
                let us = t0.elapsed().as_secs_f64() * 1e6 / 10_000.0;
                let c = car.cg_position();
                if us < best.0 {
                    best = (
                        us,
                        (sum / n as f64).sqrt(),
                        (c.x - start.x).hypot(c.z - start.z),
                    );
                }
            }
            best
        };
        let a = run(t.clone());
        let g = grids.borrow_mut().take().unwrap();
        let mesh = Arc::new(MeshGround {
            scene: t.clone(),
            k0,
            grids: g,
            surface: true,
        });
        let b = run(mesh.clone());
        let mesh = Arc::new(MeshGround {
            scene: t.clone(),
            k0,
            grids: Arc::try_unwrap(mesh).ok().unwrap().grids,
            surface: false,
        });
        let c = run(mesh);
        eprintln!(
            "s {s:.0} | {:.0} us, {:.2}, {:.0} m | {:.0} us, {:.2}, {:.0} m | {:.0} us, {:.2}, {:.0} m",
            a.0, a.1, a.2, b.0, b.1, b.2, c.0, c.1, c.2
        );
    }
}

/// Who casts the sun's shadow: under the painted sky as before (the ground never, the road
/// on `high`); under the real sky the terrain, the road and the far field on every preset;
/// water, lamps, the verge, the masonry faces, the minor roads' strip and the junction
/// surfaces with their paint never (the strip, on the terrain and on the earth behind
/// walls, and the junction surfaces in groups of their own: `layer_group`; the junction
/// surfaces drawn with the terrain on `low`, which has no shadows); trees, buildings and
/// the rest always.
#[test]
fn chunk_shadow_casters() {
    use crate::junction_view::{LAYER_JPAINT, LAYER_JUNCTION};
    for low in [false, true] {
        road_view::LOW_HERE.with(|c| c.set(low));
        for l in [LAYER_JUNCTION, LAYER_JPAINT] {
            let want = if low { 0 } else { LAYER_JUNCTION };
            assert_eq!(crate::stream::layer_group(l), want, "layer {l}, low {low}");
        }
        assert_eq!(crate::stream::layer_group(0), 0, "low {low}");
    }
    road_view::LOW_HERE.with(|c| c.set(false));
    assert_eq!(
        crate::stream::layer_group(road_view::LAYER_MINOR),
        road_view::LAYER_MINOR
    );
    assert_eq!(
        crate::stream::layer_group(road_view::LAYER_MINOR_EARTH),
        road_view::LAYER_MINOR_EARTH
    );
    use crate::{levels::Cast, quality::Preset};
    assert!(!far_casts(false));
    assert!(far_casts(true));
    for p in Preset::ALL {
        // (`low` has no shadow map, so nothing of it casts)
        let on = p != Preset::Low;
        let casts = |g, sky| match chunk_casts(g, p, sky) {
            Cast::Never => false,
            c => {
                assert_eq!(c, Cast::Always, "{g} {p:?}");
                true
            }
        };
        assert!(!casts(0, false), "{p:?}");
        assert_eq!(casts(0, true), on, "{p:?}");
        assert_eq!(casts(1, false), p == Preset::High, "{p:?}");
        assert_eq!(casts(1, true), on, "{p:?}");
        for sky in [false, true] {
            for g in [
                road_view::LAYER_WATER,
                crate::structures_view::LAYER_LIGHTS,
                road_view::LAYER_VERGE,
                road_view::LAYER_MINOR,
                road_view::LAYER_MINOR_EARTH,
                LAYER_JUNCTION,
                crate::scenery_view::LAYER_MASONRY,
            ] {
                assert!(!casts(g, sky), "{g} {p:?}");
            }
            for g in [2, 3, crate::scenery_view::LAYER_BUILDINGS, 6] {
                assert_eq!(casts(g, sky), on, "{g} {p:?}");
            }
        }
    }
}

/// The strip on the earth behind walls is measured for its range from its chunk's walls'
/// box centre (`stream::walls_centred`), and its box still holds the strip and the walls.
#[test]
fn minor_earth_box_centred_on_the_walls() {
    use bevy::camera::primitives::Aabb;
    let walls = Aabb::from_min_max(Vec3::new(0.0, 10.0, 0.0), Vec3::new(256.0, 60.0, 256.0));
    // (a strip at one edge of the chunk, reaching 3 m past it)
    let own = Aabb::from_min_max(Vec3::new(200.0, 30.0, 240.0), Vec3::new(259.0, 75.0, 259.0));
    let b = crate::stream::walls_centred(walls, own);
    assert_eq!(b.center, walls.center);
    for (x, y) in [(walls.min(), b.min()), (own.min(), b.min())] {
        assert!(y.cmple(x).all(), "{x} {y}");
    }
    for (x, y) in [(walls.max(), b.max()), (own.max(), b.max())] {
        assert!(y.cmpge(x).all(), "{x} {y}");
    }
}

/// `road_view::build_chunk`'s meshes as plain triangle lists (the indexed ones, the minor
/// roads', with their corners written out per triangle).
fn chunk_lists(road: &RoadScene, sh: &road_view::Shared, key: Key) -> Vec<(u8, Mesh, usize)> {
    road_view::build_chunk(road, sh, key)
        .into_iter()
        .map(|(layer, mesh, n)| (layer, mesh.with_duplicated_vertices(), n))
        .collect()
}

/// The two road scenes with minor roads, as loaded (`M7_SCENES` or `assets/scenes`), each
/// with a terrain of its own at roughness 0 (the shared one is left as it is).
fn minor_scenes() -> Vec<(&'static str, Arc<RoadScene>, m7_scene::SceneTerrain)> {
    let mut out = Vec::new();
    for (name, id) in [
        ("tusa-cefalu", crate::scene::SceneId::TusaCefalu),
        ("busa", crate::scene::SceneId::Busa),
    ] {
        match crate::scene::road(id) {
            Ok(road) => {
                let t = m7_scene::SceneTerrain::new(&road.scene);
                t.set_roughness(0.0);
                out.push((name, road, t));
            }
            Err(e) => eprintln!("*** SKIPPED on {name}: {e}, nothing checked there ***"),
        }
    }
    out
}

/// The bakes whose figures the minor-road tests record, by scene and the file's own
/// checksum (its last 8 bytes): both scenes as baked in the scene bricks' metres
/// (2026-12-22, for scene pack 6). The packs before it lie in other metres, where the
/// places these tests name are not.
const MINOR_BAKES: [(&str, u64); 2] = [
    ("tusa-cefalu", 0xbda7_f4f5_bec7_7804),
    ("busa", 0x57bd_7a9b_0c0e_94c5),
];

/// The checksum of the scene file at `path` (the one the game read, `RoadScene::path`).
fn minor_bake(path: &std::path::Path) -> u64 {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).expect("the scene file");
    let mut b = [0u8; 8];
    f.seek(SeekFrom::End(-8))
        .and_then(|_| f.read_exact(&mut b))
        .expect("its checksum");
    u64::from_le_bytes(b)
}

/// The row of a record (by scene, then bake: `MINOR_BAKES`) for scene `name` as read; a
/// bake without one fails, naming its checksum.
fn minor_record<T: Copy>(name: &str, path: &std::path::Path, table: &[(&str, u64, T)]) -> T {
    let b = minor_bake(path);
    assert!(MINOR_BAKES.contains(&(name, b)), "{name}: an unknown bake {b:#018x}");
    table
        .iter()
        .find(|r| r.0 == name && r.1 == b)
        .unwrap_or_else(|| panic!("{name}: no figure recorded for the bake {b:#018x}"))
        .2
}

/// The minor-road segments drawn and all of them, by bake (`MINOR_BAKES`): counted by
/// `minor_drawn`, the rule kept from before the strip was laid flush (recorded, a
/// regression figure).
const MINOR_SEGMENTS_DRAWN: [(&str, u64, (usize, usize)); 2] = [
    ("tusa-cefalu", MINOR_BAKES[0].1, (28_316, 27_077)),
    ("busa", MINOR_BAKES[1].1, (40_497, 39_334)),
];

/// The rule that skips a minor road's segment by the scene's roads keeps exactly the
/// segments it kept before the strip was laid flush: `road_view::minor_drawn` against the
/// old code's own test (written out here), segment by segment, on both scenes; and their
/// count (of all segments) against the recorded one.
#[test]
fn minor_roads_drawn_where_they_were() {
    let mut counts = Vec::new();
    for (name, road, t) in minor_scenes() {
        // (the old `minor_road`'s test, as it was)
        let old = |a: [f64; 2], b: [f64; 2]| -> bool {
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            if len < 1e-6 {
                return false;
            }
            let k = len.ceil() as usize;
            !(0..=k).any(|i| {
                let f = i as f64 / k as f64;
                t.formation_gap(a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])) < 3.0
            })
        };
        let (mut all, mut drawn) = (0usize, 0usize);
        for l in &road.scene.minor {
            for w in l.pts.windows(2) {
                let (a, b) = ([w[0][0], w[0][2]], [w[1][0], w[1][2]]);
                let d = road_view::minor_drawn(&t, a, b);
                assert_eq!(d, old(a, b), "{name}: segment {a:?} {b:?}");
                all += 1;
                drawn += d as usize;
            }
        }
        eprintln!(
            "{name}: {} minor roads, {all} segments, {drawn} drawn",
            road.scene.minor.len()
        );
        counts.push((name, road.path.clone(), all, drawn));
    }
    for (name, path, all, drawn) in counts {
        assert_eq!((all, drawn), minor_record(name, &path, &MINOR_SEGMENTS_DRAWN), "{name}");
    }
}

/// The highest of the drawn earth behind walls (`road_view::MinorEarth`) over (x, z), within
/// `eps` [m] of a triangle's edges in plan, if any.
fn minor_earth_top(e: &road_view::MinorEarth, x: f64, z: f64, eps: f64) -> Option<f64> {
    e.near(x, z)
        .filter(|q| q.contains([x, z], eps))
        .map(|q| q.y([x, z]))
        .reduce(f64::max)
}

/// Whether the strip's corner at (x, z), `y` (less the lift), is on the outline of the drawn
/// earth behind walls: within 2 mm in plan of an edge of an earth triangle at most 2 cm under
/// it or over it, beyond which (2, 3.5 and 5 mm out, square to the edge) there is no earth,
/// or only earth lower than that triangle's plane by more than 1 mm: a step down. An edge
/// two earth triangles share is not an outline (beyond it, the neighbour meets the plane at
/// the edge, and 5 mm out stays within 1 mm of it unless the fold between them is steeper
/// than 1 in 5). (2 mm: the cut's corners lie on the edge, placed in f32, within a fraction
/// of a millimetre of it; 5 mm: past that, the strip is on one side or the other; 2 cm: the
/// test's own "off the felt ground". Chosen for the test, flagged.)
fn minor_on_outline(e: &road_view::MinorEarth, x: f64, z: f64, y: f64) -> bool {
    e.near(x, z).any(|q| {
        if q.y([x, z]) < y - 0.02 {
            return false;
        }
        q.edges().iter().any(|&(u, w, n)| {
            let (dx, dz) = (w[0] - u[0], w[1] - u[1]);
            let s = (((x - u[0]) * dx + (z - u[1]) * dz) / (dx * dx + dz * dz)).clamp(0.0, 1.0);
            if (x - u[0] - s * dx).hypot(z - u[1] - s * dz) > 0.002 {
                return false;
            }
            [0.002, 0.0035, 0.005].iter().all(|&o| {
                let p = [x + n[0] * o, z + n[1] * o];
                minor_earth_top(e, p[0], p[1], 0.0).is_none_or(|top| top < q.y(p) - 0.001)
            })
        })
    })
}

/// The most corners of the minor roads' strips seen more than 2 cm off the felt ground and
/// not on the drawn earth's outline, per mille of the corners seen, by bake
/// (`minor_roads_lie_on_the_ground`; a bound over the figure measured, not a fit). Measured
/// on 2026-12-22: tusa-cefalu 15 991 of 1 954 234 (8.2), busa 27 084 of 2 902 872 (9.3; it
/// was 7.1 while its 2 m grid lay off the lattice the ground is drawn on, which wore the
/// steps of the lidar down). Left out of the count: the strip on the terrain where the
/// earth is drawn over it (hidden under it, the strip on the earth above it), and corners
/// on the drawn earth's outline (`minor_on_outline`), where the strip's cut follows the
/// earth's edge and the felt rule takes the earth or the ground beside it by a hair. What
/// is left: corners under felt earth the picture does not draw (the wall's top band, drawn
/// by the wall: 4 022 and 11 795), and the terrain's own gap along minor roads (a portal, a
/// bank, earth felt and not drawn), stage 3's.
const MINOR_OFF_FELT: [(&str, u64, usize); 2] = [
    ("tusa-cefalu", MINOR_BAKES[0].1, 9),
    ("busa", MINOR_BAKES[1].1, 10),
];

/// Minor roads' strips, cut and counted: on both scenes at roughness 0, every triangle of
/// the strip (`minor_strip`) lies within one triangle of the model's 2 m ground lattice
/// (its cell's diagonal from the low corner to the high one, as `SceneTerrain::natural`
/// and the terrain mesh), within 1 nm; the mesh as drawn (`minor_road`) has as many
/// triangles as the strip, within those degenerate in f32; the lift is 2 cm at most. Also
/// counted, bounded and reported: the drawn strip's corners more than 2 cm off the felt
/// ground (`level_height` at their own height, roughness 0) less the lift, the terrain's
/// own gap along minor roads (stage 3's to close), with the ten worst places. The corners
/// are sorted, the kinds adding up to the whole: the strip on the terrain under the drawn
/// earth (hidden by it; left out), on the drawn earth's outline (`minor_on_outline`; left
/// out), under felt earth inside the drawn earth (none: the strip lies on the earth where
/// it is the top drawn ground), under felt earth the picture does not draw (the wall's top
/// band), on the drawn earth over the felt ground, and the rest. Where the strip lies is
/// checked against the meshes as built (`minor_roads_on_the_terrain_as_built`).
#[test]
fn minor_roads_lie_on_the_ground() {
    use m7_scene::terrain::MESH_CELL;
    const LIFT: f64 = road_view::PAINT_LIFT;
    assert!(LIFT > 0.0 && LIFT <= 0.02);
    for (name, road, t) in minor_scenes() {
        let _from = crate::meshes::origin_from(road_view::scene_origin(&road));
        let sh = road_view::shared(&t, &road.scene);
        let (mut verts, mut tris, mut lost, mut hang) = (0usize, 0usize, 0usize, 0usize);
        // (the corners on the terrain hidden under the drawn earth, left out; the corners
        // seen, and those of them off the felt ground)
        let (mut hidden, mut seen, mut off) = (0usize, 0usize, 0usize);
        // (the corners off it, by kind: on the drawn earth's outline; under the felt earth,
        // inside the drawn earth or where the earth felt is not drawn (the wall's top
        // band); on the drawn earth over the felt ground; the rest)
        let (mut outline, mut inside, mut wall_top) = (0usize, 0usize, 0usize);
        let (mut over_felt, mut other) = (0usize, 0usize);
        // (the worst corner off the felt ground and not on the outline in each 10 m cell:
        // d, x, z)
        let mut cells: HashMap<(i64, i64), (f64, f64, f64)> = HashMap::new();
        for l in &road.scene.minor {
            let a = l.pts[0];
            let ground = road_view::ChunkGround::new(&t, &sh, key_of(a[0], a[2]));
            let bb = road_view::bbox2(l.pts.iter().map(|p| [p[0], p[2]]));
            let r = road_view::MINOR_REACH;
            let earth =
                road_view::MinorEarth::over(&t, [bb[0] - r, bb[1] + r, bb[2] - r, bb[3] + r]);
            let mut tiles = Tiles::default();
            road_view::minor_road(&mut tiles, &t, &sh, &ground, &earth, &l.pts);
            let mut drawn = 0usize;
            for ((_, _, layer), b) in tiles.into_layers() {
                let on_earth = layer == road_view::LAYER_MINOR_EARTH;
                for p in &b.pos {
                    let v = [crate::meshes::wx(p[0]), p[1] as f64, crate::meshes::wz(p[2])];
                    let y = v[1] - LIFT;
                    let top = minor_earth_top(&earth, v[0], v[2], 0.0);
                    // (the strip on the terrain where the earth is drawn over it: under the
                    // strip on the earth, hidden by the earth)
                    if !on_earth && top.is_some_and(|e| e > y + 1e-4) {
                        hidden += 1;
                        continue;
                    }
                    seen += 1;
                    let d = y - t.level_height(v[0], v[2], y);
                    if d.abs() <= 0.02 {
                        continue;
                    }
                    off += 1;
                    if minor_on_outline(&earth, v[0], v[2], y) {
                        outline += 1;
                        continue;
                    }
                    match t.ground_sets().fill_at(&t, v[0], v[2]) {
                        Some(f) if d < 0.0 && f > y + 0.02 => {
                            if top.is_some_and(|e| e >= f - 0.005) {
                                inside += 1;
                                if inside <= 10 {
                                    eprintln!(
                                        "{name}: inside the earth: ({:.4}, {:.4}, {:.4}) layer {layer}, felt earth {f:.4}, drawn {top:?}",
                                        v[0], v[1], v[2]
                                    );
                                }
                            } else {
                                wall_top += 1
                            }
                        }
                        _ if on_earth && d > 0.0 => over_felt += 1,
                        _ => other += 1,
                    }
                    let c = ((v[0] / 10.0).floor() as i64, (v[2] / 10.0).floor() as i64);
                    let e = cells.entry(c).or_insert((0.0, v[0], v[2]));
                    if d.abs() > e.0.abs() {
                        *e = (d, v[0], v[2]);
                    }
                }
                verts += b.pos.len();
                drawn += b.pos.len() / 3;
            }
            let mut strip = 0usize;
            for w in l.pts.windows(2) {
                let (a, b) = ([w[0][0], w[0][2]], [w[1][0], w[1][2]]);
                if !road_view::minor_drawn(&t, a, b) {
                    continue;
                }
                // (the cut as `minor_road` makes it: its heights and the earth behind
                // walls cut it where the earth is over the terrain)
                let height = |x, z, at| road_view::minor_ground(&t, &sh, &ground, x, z, at);
                road_view::minor_strip(a, b, &height, &earth, &mut |q, _, on_earth| {
                    if !on_earth && road_view::minor_hangs(&t, &sh, &ground, &q) {
                        hang += 1;
                        return;
                    }
                    strip += 1;
                    let m = [
                        (q[0][0] + q[1][0] + q[2][0]) / 3.0,
                        (q[0][2] + q[1][2] + q[2][2]) / 3.0,
                    ];
                    let (cx, cz) = (
                        (m[0] / MESH_CELL).floor() * MESH_CELL,
                        (m[1] / MESH_CELL).floor() * MESH_CELL,
                    );
                    let upper = (m[0] - cx) >= (m[1] - cz);
                    for v in q {
                        let (u, w) = (v[0] - cx, v[2] - cz);
                        let inside = u >= -1e-9
                            && w >= -1e-9
                            && u <= MESH_CELL + 1e-9
                            && w <= MESH_CELL + 1e-9
                            && if upper {
                                u - w >= -1e-9
                            } else {
                                w - u >= -1e-9
                            };
                        assert!(inside, "{name}: piece {q:?} leaves the lattice triangle at ({cx}, {cz}) {upper}");
                    }
                });
            }
            // (`MeshBuilder::tri`'s rule drops a triangle degenerate in its f32 corners)
            assert!(drawn <= strip, "{name}: line at {:?}", l.pts[0]);
            lost += strip - drawn;
            tris += strip;
        }
        eprintln!("{name}: {tris} triangles ({lost} of them degenerate in f32, not drawn), {verts} vertices; {hang} pieces at a tunnel's mouth, not drawn");
        let mut worst_cells: Vec<_> = cells.values().copied().collect();
        worst_cells.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
        eprintln!(
            "{name}: {verts} corners, {hidden} of them on the terrain under the drawn earth (hidden, left out); of the {seen} seen, {off} more than 2 cm off the felt ground: {outline} on the drawn earth's outline (left out), {inside} under the felt earth inside the drawn earth, {wall_top} under felt earth not drawn (the wall's top band), {over_felt} on the drawn earth over the felt ground, {other} others"
        );
        assert_eq!(
            outline + inside + wall_top + over_felt + other,
            off,
            "{name}"
        );
        assert_eq!(hidden + seen, verts, "{name}");
        let counted = off - outline;
        eprintln!(
            "{name}: {counted} of {seen} corners seen ({:.2} %) off the felt ground and not on the earth's outline, in {} ten-metre cells; the worst:",
            counted as f64 * 100.0 / seen.max(1) as f64,
            cells.len()
        );
        for (d, x, z) in worst_cells.iter().take(10) {
            eprintln!("  {d:+.3} m at ({x:.1}, {z:.1})");
        }
        // (the strip lies on the earth wherever the earth is the top drawn ground)
        assert_eq!(
            inside, 0,
            "{name}: corners under the drawn earth, inside it"
        );
        assert!(lost * 10_000 <= tris, "{name}: {lost} of {tris} lost");
        assert!(tris > 0, "{name}");
        // (MINOR_OFF_FELT: a bound over the figure measured, not a fit)
        let bound = minor_record(name, &road.path, &MINOR_OFF_FELT);
        assert!(
            counted * 1000 <= seen * bound,
            "{name}: {counted} of {seen} off the felt ground"
        );
    }
}

/// The fewest triangles of the strip on the earth behind walls (`road_view::LAYER_MINOR_EARTH`)
/// as built, by bake (`MINOR_BAKES`), on `high` and `low` alike
/// (`minor_roads_on_the_terrain_as_built`): a floor about 5 % under the fewer of the two
/// measured on 2026-12-22 (a regression floor, not a fit: a strip that goes missing on the
/// earth fails it). Measured: tusa-cefalu 31 490 (`low` 31 453), busa 65 558 (`low` 64 957).
const MINOR_ON_EARTH: [(&str, u64, usize); 2] = [
    ("tusa-cefalu", MINOR_BAKES[0].1, 29_900),
    ("busa", MINOR_BAKES[1].1, 61_700),
];

/// Where the strip lies against the terrain mesh as built is not exact, on the bakes of
/// `MINOR_BAKES`: the places
/// where a village street's retaining wall cuts the terrain's triangles along its line
/// (`wall_cut_tri`) under a strip, which lies on the uncut triangle. Scene, setting
/// (`low`), place (x, z), radius [m], corners more than 1 mm off, the worst offset [m]
/// (recorded, regression figures). The counts are held within `WALL_CUT_SLACK`: they
/// were recorded on macOS arm64 and the test also runs on Linux, where a corner placed
/// within f32's rounding of the 1 mm line may fall the other way; a new place off the
/// terrain still fails, as a stray corner. The strip on the terrain is held to the terrain
/// alone (where the earth is over it, it lies hidden under the earth), so these are the
/// figures from before the strip lay on the earth behind walls too.
const WALL_CUT_SLACK: usize = 2;
const MINOR_WALL_CUTS: &[(&str, bool, [f64; 2], f64, usize, f64)] = &[
    ("tusa-cefalu", false, [-70282.7, -36530.5], 9.0, 116, 1.7120),
    ("tusa-cefalu", true, [-70282.7, -36530.5], 9.0, 116, 1.7120),
    ("busa", false, [97769.9, -9867.1], 4.0, 10, -0.0942),
    ("busa", false, [97923.0, -9735.9], 7.0, 18, -0.2428),
    ("busa", false, [97993.8, -9708.4], 14.0, 230, -0.9893),
    ("busa", false, [101857.5, -13616.0], 12.0, 58, -0.3756),
    ("busa", true, [97769.9, -9867.1], 4.0, 10, -0.0942),
    ("busa", true, [97923.0, -9735.9], 7.0, 18, -0.2428),
    ("busa", true, [97993.8, -9708.4], 14.0, 230, -0.9893),
    ("busa", true, [101857.5, -13616.0], 12.0, 58, -0.3756),
];

/// Minor roads lie on the ground as drawn, against the meshes as built: on both scenes, on
/// `high` and on `low`, in every chunk where a minor road's segment starts, each triangle
/// of the strip on the terrain (`road_view::LAYER_MINOR`) lies on the highest terrain
/// triangle under its centroid (layer 0 of that chunk or its neighbour, the triangle's own
/// vertices and plane), and each triangle of the strip on the earth behind walls
/// (`road_view::LAYER_MINOR_EARTH`) on the highest drawn ground under its centroid, which
/// is the earth's (the triangles `road_view::ground_set` draws, by its own rule,
/// `MinorEarth`; drawn in f32 within the chunk, taken here in f64, a difference far under
/// the 1 mm held): its corners at that plane plus the lift within 1 mm and the f32 rounding
/// of their places on its slope, except at the recorded wall cuts (`MINOR_WALL_CUTS`:
/// their counts and worst offsets as recorded); and no triangle of the strip lies where no
/// terrain is drawn. A sliver alone (under 1 mm wide or 1 mm2) is held, where it misses
/// the triangle found, to the one of its kind within 1 mm of its centroid it fits best.
/// Counted and printed: the strip's triangles on the earth, those slivers, and the worst
/// corner held square to its plane.
#[test]
fn minor_roads_on_the_terrain_as_built() {
    const LIFT: f64 = road_view::PAINT_LIFT;
    let grey = {
        let l = Color::srgba(0.47, 0.46, 0.45, 1.0).to_linear();
        [l.red, l.green, l.blue]
    };
    // (a chunk's upward terrain triangles and the earth's reaching it, in the world, by
    // 2 m cell, each with whether it is the earth's; its strip's triangles, each with
    // whether it is on the earth: `LAYER_MINOR_EARTH`)
    type Cells = HashMap<(i64, i64), Vec<([[f64; 3]; 3], bool)>>;
    type Strip = Vec<([[f64; 3]; 3], bool)>;
    use m7_scene::SceneTerrain;
    let terrain =
        |road: &RoadScene, sh: &road_view::Shared, t: &SceneTerrain, k: Key| -> (Cells, Strip) {
            let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
            let (mut cells, mut strip): (Cells, Strip) = (HashMap::new(), Vec::new());
            let mut add = |q: [[f64; 3]; 3], earth: bool| {
                let lo = |j: usize| {
                    (q.iter().map(|v| v[j]).fold(f64::INFINITY, f64::min) / 2.0).floor() as i64
                };
                let hi = |j: usize| {
                    (q.iter().map(|v| v[j]).fold(f64::NEG_INFINITY, f64::max) / 2.0).floor() as i64
                };
                for i in lo(0)..=hi(0) {
                    for k in lo(2)..=hi(2) {
                        cells.entry((i, k)).or_default().push((q, earth));
                    }
                }
            };
            // (the earth as drawn, by the rule `ground_set` draws it with: `MinorEarth`)
            let earth = road_view::MinorEarth::over(t, [x0, x0 + CHUNK, z0, z0 + CHUNK]);
            for e in &earth.tris {
                add(e.tri, true);
            }
            let strip_layer =
                |l: u8| l == road_view::LAYER_MINOR || l == road_view::LAYER_MINOR_EARTH;
            for (layer, mesh, _) in chunk_lists(road, sh, k) {
                if layer != 0 && !strip_layer(layer) {
                    continue;
                }
                let (
                    Some(bevy::mesh::VertexAttributeValues::Float32x3(p)),
                    Some(bevy::mesh::VertexAttributeValues::Float32x4(col)),
                ) = (
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION),
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR),
                )
                else {
                    continue;
                };
                for (c, cc) in p.chunks(3).zip(col.chunks(3)) {
                    let q = [c[0], c[1], c[2]]
                        .map(|v| [v[0] as f64 + x0, v[1] as f64, v[2] as f64 + z0]);
                    if strip_layer(layer) {
                        if (0..3).all(|j| (cc[0][j] - grey[j]).abs() < 1e-4) {
                            strip.push((q, layer == road_view::LAYER_MINOR_EARTH));
                        }
                        continue;
                    }
                    let up = (q[1][2] - q[0][2]) * (q[2][0] - q[0][0])
                        - (q[1][0] - q[0][0]) * (q[2][2] - q[0][2]);
                    if up.abs() < 1e-9 {
                        continue;
                    }
                    add(q, false);
                }
            }
            (cells, strip)
        };
    // (the triangles of `cells` over (x, z), the highest first)
    let under_all = |cells: &Cells, x: f64, z: f64| -> Vec<([[f64; 3]; 3], bool)> {
        let mut found: Vec<(([[f64; 3]; 3], bool), f64)> = Vec::new();
        let Some(list) = cells.get(&((x / 2.0).floor() as i64, (z / 2.0).floor() as i64)) else {
            return Vec::new();
        };
        for &(q, earth) in list {
            let (ax, az, bx, bz, cx, cz) = (q[0][0], q[0][2], q[1][0], q[1][2], q[2][0], q[2][2]);
            let det = (bz - cz) * (ax - cx) + (cx - bx) * (az - cz);
            let l1 = ((bz - cz) * (x - cx) + (cx - bx) * (z - cz)) / det;
            let l2 = ((cz - az) * (x - cx) + (ax - cx) * (z - cz)) / det;
            let l3 = 1.0 - l1 - l2;
            if l1 >= -1e-9 && l2 >= -1e-9 && l3 >= -1e-9 {
                found.push(((q, earth), l1 * q[0][1] + l2 * q[1][1] + l3 * q[2][1]));
            }
        }
        found.sort_by(|a, b| b.1.total_cmp(&a.1));
        found.into_iter().map(|f| f.0).collect()
    };
    let plane = |q: &[[f64; 3]; 3], x: f64, z: f64| {
        let (ax, az, bx, bz, cx, cz) = (q[0][0], q[0][2], q[1][0], q[1][2], q[2][0], q[2][2]);
        let det = (bz - cz) * (ax - cx) + (cx - bx) * (az - cz);
        let l1 = ((bz - cz) * (x - cx) + (cx - bx) * (z - cz)) / det;
        let l2 = ((cz - az) * (x - cx) + (ax - cx) * (z - cz)) / det;
        l1 * q[0][1] + l2 * q[1][1] + (1.0 - l1 - l2) * q[2][1]
    };
    // (the corners are f32 from the scene's middle, `road_view::scene_origin`: placed within
    // half a step of f32 of where they stand in plan, up to 0.5 mm at 10 km, which on the
    // triangle's slope moves the height it is held to)
    let half = |c: f64| 0.5 * ((c.abs() as f32).next_up() - c.abs() as f32) as f64;
    let slope = |q: &[[f64; 3]; 3], x: f64, z: f64| {
        (plane(q, x + 1.0, z) - plane(q, x, z)).abs()
            + (plane(q, x, z + 1.0) - plane(q, x, z)).abs()
    };
    // (the triangles of `cells` within `r` of (x, z) in plan)
    let near_all = |cells: &Cells, x: f64, z: f64, r: f64| -> Vec<([[f64; 3]; 3], bool)> {
        let Some(list) = cells.get(&((x / 2.0).floor() as i64, (z / 2.0).floor() as i64)) else {
            return Vec::new();
        };
        list.iter()
            .copied()
            .filter(|(q, _)| {
                let inside = (0..3).all(|j| {
                    let (u, w) = (q[j], q[(j + 1) % 3]);
                    let o = q[(j + 2) % 3];
                    let side = |px: f64, pz: f64| {
                        (w[0] - u[0]) * (pz - u[2]) - (w[2] - u[2]) * (px - u[0])
                    };
                    side(x, z) * side(o[0], o[2]) >= 0.0
                });
                inside
                    || (0..3).any(|j| {
                        let (u, w) = (q[j], q[(j + 1) % 3]);
                        let (dx, dz) = (w[0] - u[0], w[2] - u[2]);
                        let t = (((x - u[0]) * dx + (z - u[2]) * dz) / (dx * dx + dz * dz))
                            .clamp(0.0, 1.0);
                        (x - u[0] - t * dx).hypot(z - u[2] - t * dz) <= r
                    })
            })
            .collect()
    };
    for (name, id) in [
        ("tusa-cefalu", crate::scene::SceneId::TusaCefalu),
        ("busa", crate::scene::SceneId::Busa),
    ] {
        let road = match crate::scene::road(id) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("*** SKIPPED on {name}: {e}, nothing checked there ***");
                continue;
            }
        };
        let t = road.terrain.as_ref();
        let o = road_view::scene_origin(&road);
        let mut keys: BTreeSet<Key> = BTreeSet::new();
        for l in &road.scene.minor {
            for w in l.pts.windows(2) {
                let (a, b) = ([w[0][0], w[0][2]], [w[1][0], w[1][2]]);
                if road_view::minor_drawn(t, a, b) {
                    keys.insert(key_of(a[0], a[1]));
                }
            }
        }
        for low in [false, true] {
            road_view::LOW_HERE.with(|c| c.set(low));
            // (a Shared of its own per setting: its pieces are measured for one)
            let sh = road_view::shared(&road.terrain, &road.scene);
            let (mut tris, mut corners, mut none, mut worst) = (0usize, 0usize, 0usize, 0.0f64);
            // (the worst of those square to the plane: distance, height, corner)
            let mut worst_perp = (0.0f64, 0.0f64, [0.0f64; 3]);
            let (mut slivers, mut on_earth, mut not_top) = (0usize, 0usize, 0usize);
            let mut cuts: Vec<(usize, f64)> = MINOR_WALL_CUTS.iter().map(|_| (0, 0.0)).collect();
            let mut stray: Vec<(f64, [f64; 3])> = Vec::new();
            let mut cache: HashMap<Key, Arc<(Cells, Strip)>> = HashMap::new();
            for &key in &keys {
                cache.retain(|k, _| k.0 >= key.0 - 1);
                let mut get = |k: Key| {
                    cache
                        .entry(k)
                        .or_insert_with(|| Arc::new(terrain(&road, &sh, t, k)))
                        .clone()
                };
                let own = get(key);
                for &(s, earth_layer) in &own.1 {
                    tris += 1;
                    on_earth += earth_layer as usize;
                    let m = [
                        (s[0][0] + s[1][0] + s[2][0]) / 3.0,
                        (s[0][2] + s[1][2] + s[2][2]) / 3.0,
                    ];
                    let cells = get(key_of(m[0], m[1]));
                    // (what it is held to: the strip on the terrain to the terrain alone,
                    // the strip on the earth to the highest drawn ground, the earth's)
                    let all: Vec<_> = under_all(&cells.0, m[0], m[1])
                        .into_iter()
                        .filter(|e| earth_layer || !e.1)
                        .collect();
                    let Some(&first) = all.first() else {
                        none += 1;
                        continue;
                    };
                    // (by how much its corners miss a triangle's plane past what is held
                    // below: 1 mm and the f32 rounding of their places on its slope)
                    let excess = |q: &[[f64; 3]; 3]| {
                        s.iter()
                            .map(|v| {
                                (v[1] - LIFT - plane(q, v[0], v[2])).abs()
                                    - 1e-3
                                    - slope(q, v[0], v[2]) * (half(v[0] - o[0]) + half(v[2] - o[1]))
                            })
                            .fold(f64::NEG_INFINITY, f64::max)
                    };
                    // A sliver (under 1 mm wide in plan, or under 1 mm2: a part the lattice
                    // or an earth edge cut off) may have its centroid within f32's rounding
                    // on the other side of a border it lies along: a terrain piece's (the
                    // highest triangle there the neighbour's) or an earth edge (the ground
                    // beside the earth, or the earth beside the ground). Where its corners
                    // miss the triangle found, a sliver alone is held to the triangle of its
                    // own kind within 1 mm of its centroid in plan it fits best (counted).
                    // (So on `low` at (-69051, -36368), on the border of an 8 m piece and a 4 m
                    // one: two corners 4.9 cm under the 4 m piece's triangle, on the 8 m
                    // one's.)
                    let area = ((s[1][0] - s[0][0]) * (s[2][2] - s[0][2])
                        - (s[2][0] - s[0][0]) * (s[1][2] - s[0][2]))
                        .abs()
                        / 2.0;
                    let longest = (0..3)
                        .map(|j| (s[(j + 1) % 3][0] - s[j][0]).hypot(s[(j + 1) % 3][2] - s[j][2]))
                        .fold(0.0, f64::max);
                    let sliver = area < 1e-6 || 2.0 * area < 1e-3 * longest;
                    let (q, earth) = if sliver && excess(&first.0) > 0.0 {
                        // (along a chunk's border, the next chunk's triangles too)
                        let round: BTreeSet<Key> = [(-1e-3, -1e-3), (-1e-3, 1e-3), (1e-3, -1e-3), (1e-3, 1e-3)]
                            .iter()
                            .map(|&(dx, dz)| key_of(m[0] + dx, m[1] + dz))
                            .collect();
                        let round: Vec<_> = round.into_iter().map(&mut get).collect();
                        match round
                            .iter()
                            .flat_map(|c| near_all(&c.0, m[0], m[1], 1e-3))
                            .filter(|e| e.1 == earth_layer)
                            .min_by(|a, b| excess(&a.0).total_cmp(&excess(&b.0)))
                        {
                            Some(n) if excess(&n.0) < excess(&first.0) => {
                                slivers += 1;
                                n
                            }
                            _ => first,
                        }
                    } else {
                        first
                    };
                    // (the strip on the earth where the earth is not the top drawn ground:
                    // its corners are held to the top, and fail there)
                    // (but a sliver, and at a recorded wall cut, where the earth's edge runs 1-6 cm under
                    // the terrain's)
                    let at_cut = MINOR_WALL_CUTS.iter().any(|c| c.0 == name && c.1 == low && (m[0] - c.2[0]).hypot(m[1] - c.2[1]) <= c.3);
                    if earth_layer && !earth && !at_cut && !sliver {
                        not_top += 1;
                        eprintln!("  strip on the earth where the ground is the top: {s:?}, the ground {q:?}");
                    }
                    for v in s {
                        corners += 1;
                        let d = v[1] - LIFT - plane(&q, v[0], v[2]);
                        if d.abs() <= 1e-3 + slope(&q, v[0], v[2]) * (half(v[0] - o[0]) + half(v[2] - o[1])) {
                            worst = worst.max(d.abs());
                            // (square to the plane: what the depth test sees)
                            let (gx, gz) = (
                                plane(&q, v[0] + 1.0, v[2]) - plane(&q, v[0], v[2]),
                                plane(&q, v[0], v[2] + 1.0) - plane(&q, v[0], v[2]),
                            );
                            let p = d.abs() / (1.0 + gx * gx + gz * gz).sqrt();
                            if p > worst_perp.0 {
                                worst_perp = (p, d, v);
                            }
                            continue;
                        }
                        match MINOR_WALL_CUTS.iter().position(|c| {
                            c.0 == name && c.1 == low && (v[0] - c.2[0]).hypot(v[2] - c.2[1]) <= c.3
                        }) {
                            Some(i) => {
                                cuts[i].0 += 1;
                                if d.abs() > cuts[i].1.abs() {
                                    cuts[i].1 = d;
                                }
                            }
                            None => stray.push((d, v)),
                        }
                    }
                }
            }
            eprintln!("{name} low={low}: {tris} strip triangles in {} chunks, {corners} corners on the terrain as built, the worst within 1 mm (and the f32 rounding of their places on the slope) {worst:.5} m in height, {:.5} m square to the plane at worst ({:+.5} m in height at ({:.1}, {:.2}, {:.1})); {none} triangles over no terrain; {slivers} slivers held to a triangle beside; {} corners off it elsewhere than at the recorded wall cuts; {on_earth} strip triangles on the earth behind walls, {not_top} of them where the earth is not the top", keys.len(), worst_perp.0, worst_perp.1, worst_perp.2[0], worst_perp.2[1], worst_perp.2[2], stray.len());
            // (by 20 m cell: corners, the worst and where)
            let mut by: std::collections::BTreeMap<(i64, i64), (usize, f64, [f64; 3])> =
                Default::default();
            for (d, v) in &stray {
                let e = by
                    .entry(((v[0] / 20.0).floor() as i64, (v[2] / 20.0).floor() as i64))
                    .or_insert((0, 0.0, *v));
                e.0 += 1;
                if d.abs() > e.1.abs() {
                    (e.1, e.2) = (*d, *v);
                }
            }
            for (n, d, v) in by.values() {
                eprintln!(
                    "  {n} corners, the worst {d:+.4} m at ({:.1}, {:.2}, {:.1})",
                    v[0], v[1], v[2]
                );
            }
            for (c, got) in MINOR_WALL_CUTS.iter().zip(&cuts) {
                if c.0 == name && c.1 == low {
                    eprintln!(
                        "  wall cut at ({}, {}): {} corners, worst {:+.4} m",
                        c.2[0], c.2[1], got.0, got.1
                    );
                }
            }
            road_view::LOW_HERE.with(|c| c.set(false));
            assert!(tris > 0 && corners > 0, "{name}");
            assert_eq!(none, 0, "{name} low={low}: strip triangles over no terrain");
            assert!(
                stray.is_empty(),
                "{name} low={low}: {} corners off the terrain as built",
                stray.len()
            );
            // (the strip on the earth behind walls is there, and only where the earth is
            // the top drawn ground)
            let floor = minor_record(name, &road.path, &MINOR_ON_EARTH);
            assert!(
                on_earth >= floor,
                "{name} low={low}: {on_earth} strip triangles on the earth behind walls, under {floor}"
            );
            assert_eq!(
                not_top, 0,
                "{name} low={low}: strip on the earth where it is not the top"
            );
            for (c, got) in MINOR_WALL_CUTS.iter().zip(&cuts) {
                if c.0 == name && c.1 == low {
                    assert!(
                        got.0.abs_diff(c.4) <= WALL_CUT_SLACK,
                        "{name} low={low}: wall cut at {:?}: {} corners",
                        c.2,
                        got.0
                    );
                    assert!(
                        (got.1 - c.5).abs() <= 1e-3,
                        "{name} low={low}: wall cut at {:?}: worst {}",
                        c.2,
                        got.1
                    );
                }
            }
        }
    }
}

/// The triangles laid in setts of the chunks round (x, z), built about `origin`: each
/// corner's position (world) and pattern coordinates; and the other layers' triangles
/// (layer, corners).
type SettTri = [([f64; 3], [f32; 2]); 3];
fn setts_round(road: &RoadScene, sh: &road_view::Shared, x: f64, z: f64, origin: [f64; 2]) -> (Vec<SettTri>, Vec<(u8, [[f64; 3]; 3])>) {
    let (mut setts, mut rest) = (Vec::new(), Vec::new());
    let k0 = key_of(x, z);
    crate::meshes::with_origin(origin, || {
        for dk in -1..=1 {
            for di in -1..=1 {
                let key = (k0.0 + di, k0.1 + dk);
                let (kx, kz) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
                let tiles = road_view::chunk_tiles(road, sh, key, Tiles::chunk([kx, kx + CHUNK, kz, kz + CHUNK]));
                for ((_, _, layer), b) in tiles.into_layers() {
                    let w = |p: [f32; 3]| [crate::meshes::wx(p[0]), p[1] as f64, crate::meshes::wz(p[2])];
                    for tri in 0..b.pos.len() / 3 {
                        if layer == road_view::LAYER_SETTS {
                            assert_eq!(b.uv.len(), b.pos.len(), "every sett triangle has its coordinates");
                            setts.push(std::array::from_fn(|c| (w(b.pos[3 * tri + c]), b.uv[3 * tri + c])));
                        } else {
                            assert!(b.uv.is_empty());
                            rest.push((layer, std::array::from_fn(|c| w(b.pos[3 * tri + c]))));
                        }
                    }
                }
            }
        }
    });
    (setts, rest)
}

/// Castel di Tusa's three-way of stone streets and Cefalù's Via Vittorio Emanuele (scene
/// pack 6's metres).
const SETT_VIEWS: [[f64; 2]; 2] = [[-68725.5, -36485.4], [-88863.7, -39873.3]];

/// The setts are a draw group of their own on every preset, drawn as far as the road is,
/// and cast no shadow (they lie on the ground they would shade).
#[test]
fn setts_draw_group() {
    use crate::quality::Preset;
    for low in [false, true] {
        road_view::LOW_HERE.with(|c| c.set(low));
        assert_eq!(crate::stream::layer_group(road_view::LAYER_SETTS), road_view::LAYER_SETTS, "low {low}");
    }
    road_view::LOW_HERE.with(|c| c.set(false));
    for p in Preset::ALL {
        for sky in [false, true] {
            assert_eq!(chunk_casts(road_view::LAYER_SETTS, p, sky), crate::levels::Cast::Never, "{p:?}");
        }
        for town in [false, true] {
            assert_eq!(p.range(road_view::LAYER_SETTS, town), p.range(1, town), "{p:?}");
        }
    }
}

/// The stones drawn are the stones felt: every sett triangle's middle lies, by its pattern
/// coordinates, at the place the terrain gives the point on its paving
/// (`SceneTerrain::sett_place`), and hardly a triangle of the road's or the junctions' own
/// layers is left on ground the terrain has as stone.
#[test]
fn setts_triangles_carry_their_place() {
    let Some((road, sh)) = scene() else { return };
    let t = road.terrain.as_ref();
    let tile = m7_scene::setts::TILE;
    for low in [false, true] {
        road_view::LOW_HERE.with(|c| c.set(low));
        for [x, z] in SETT_VIEWS {
            let (setts, rest) = setts_round(road, sh, x, z, road_view::scene_origin(road));
            // (a corner's place is exact; between the corners the pattern runs straight
            // where a street bends: within 30 mm on the 0.5 m and 1 m triangles, 0.25 m
            // on `low`'s, up to 3 m long)
            let tol = if low { 0.25 } else { 0.03 };
            let (mut on, mut off, mut under, mut worst, mut far) = (0usize, 0usize, 0usize, 0.0f64, 0usize);
            for tri in &setts {
                let m: [f64; 3] = std::array::from_fn(|i| (tri[0].0[i] + tri[1].0[i] + tri[2].0[i]) / 3.0);
                let uv: [f64; 2] = std::array::from_fn(|i| (tri[0].1[i] + tri[1].1[i] + tri[2].1[i]) as f64 / 3.0);
                let Some(at) = t.sett_place(m[0], m[2], m[1] + 0.3) else {
                    // (a junction's paving runs on under its raised islands, whose tops
                    // are drawn over it)
                    if t.surface(m[0], m[2]).0 == m7_scene::Surface::Island && m[1] < t.height_at(m[0], m[2]) - 0.03 {
                        under += 1;
                    } else {
                        off += 1;
                    }
                    continue;
                };
                on += 1;
                // (the same stone: apart by whole tiles)
                let e = (0..2).map(|i| ((uv[i] * tile[i] - at[i] + 0.5 * tile[i]).rem_euclid(tile[i]) - 0.5 * tile[i]).abs()).fold(0.0, f64::max);
                worst = worst.max(e);
                if e > tol {
                    far += 1;
                }
            }
            let stone_left = rest
                .iter()
                .filter(|(l, _)| matches!(*l, 1 | crate::junction_view::LAYER_JUNCTION))
                .filter(|(_, c)| {
                    let m: [f64; 3] = std::array::from_fn(|i| (c[0][i] + c[1][i] + c[2][i]) / 3.0);
                    let up = (c[1][0] - c[0][0]) * (c[2][2] - c[0][2]) - (c[1][2] - c[0][2]) * (c[2][0] - c[0][0]);
                    up.abs() > 0.02 && t.sett_place(m[0], m[2], m[1] + 0.3).is_some() && t.surface_near_model(m[0], m[2], m[1] + 0.3).0 == m7_scene::Surface::Stone
                })
                .count();
            println!("setts round ({x}, {z}), low {low}: {} triangles, {on} on stone the terrain has (worst {:.1} mm off its place, {far} over {:.0} mm), {off} where it has none and {under} under raised islands; {stone_left} plain triangles left on stone", setts.len(), worst * 1e3, tol * 1e3);
            assert!(on > if low { 100 } else { 500 }, "{on}");
            assert!(far * 100 <= on * if low { 3 } else { 1 }, "{far} of {on} sett triangles off their place");
            // (drawn in stone where the terrain has a verge or a pavement inside a junction:
            // the junction's paving as it was drawn before the setts)
            // (`low`'s triangles, up to 3 m long, lie across the paving's edge more often)
            assert!(off * if low { 5 } else { 10 } <= on, "{off} sett triangles where the terrain has no stone, of {}", setts.len());
            // (asphalt drawn in a junction the terrain has as stone: 7 % of Cefalù's on `low`
            // in scene pack 6, whose junction cells are 2 m)
            assert!(stone_left * if low { 10 } else { 50 } <= on, "{stone_left} plain triangles on stone");
        }
    }
    road_view::LOW_HERE.with(|c| c.set(false));
}

/// Review focus 3: built about another origin (the world's own zero, 90 km away, where an
/// f32 position holds 8 mm) the sett triangles still lie at their places: the pattern's
/// coordinates are worked out in f64 and keep what the positions keep.
#[test]
fn setts_far_from_the_origin() {
    let Some((road, sh)) = scene() else { return };
    let t = road.terrain.as_ref();
    let [x, z] = SETT_VIEWS[1];
    let tile = m7_scene::setts::TILE;
    let mut counts = Vec::new();
    for origin in [road_view::scene_origin(road), [0.0, 0.0]] {
        let (setts, _) = setts_round(road, sh, x, z, origin);
        let (mut on, mut far) = (0usize, 0usize);
        for tri in &setts {
            let m: [f64; 3] = std::array::from_fn(|i| (tri[0].0[i] + tri[1].0[i] + tri[2].0[i]) / 3.0);
            let uv: [f64; 2] = std::array::from_fn(|i| (tri[0].1[i] + tri[1].1[i] + tri[2].1[i]) as f64 / 3.0);
            let Some(at) = t.sett_place(m[0], m[2], m[1] + 0.3) else { continue };
            on += 1;
            let e = (0..2).map(|i| ((uv[i] * tile[i] - at[i] + 0.5 * tile[i]).rem_euclid(tile[i]) - 0.5 * tile[i]).abs()).fold(0.0, f64::max);
            // (30 mm as near the origin, and the position's own 8 mm)
            far += (e > 0.04) as usize;
        }
        println!("{} sett triangles about {origin:?}: {on} on stone, {far} over 40 mm off their place", setts.len());
        assert!(on > 500 && far * 100 <= on, "{far} of {on}");
        counts.push(on);
    }
    assert!(counts[0].abs_diff(counts[1]) * 50 <= counts[0], "{counts:?}");
}

/// Review focus 4: where a road turns from stone to asphalt the picture and the tyres
/// change at the same place, within a sample (two on `low`, whose quads join two).
#[test]
fn stone_to_asphalt_at_the_same_place() {
    let Some((road, sh)) = scene() else { return };
    let t = road.terrain.as_ref();
    use m7_scene::format::surf;
    let mut seen = 0;
    'roads: for ri in 0..t.road_count() {
        let ss = t.samples(ri);
        for i in 3..ss.len().saturating_sub(4) {
            let turn = (ss[i].surf == surf::STONE) != (ss[i + 1].surf == surf::STONE);
            let clear = (i - 3..=i + 4).all(|k| t.patch_sdf(ss[k].p[0], ss[k].p[1]).is_none() && t.owner_road(ss[k].p[0], ss[k].p[1]) == Some(ri));
            if !turn || !clear {
                continue;
            }
            // The stations where the terrain has stone under the centre line, round the turn.
            let felt = |s: f64| {
                let (p, _, _) = t.road_point(ri, s, 0.0);
                t.surface(p[0], p[1]).0 == m7_scene::Surface::Stone
            };
            let stone_first = felt(ss[i - 2].s);
            assert_ne!(stone_first, felt(ss[i + 3].s), "road {ri} at sample {i}");
            let edge = (0..=500).map(|k| ss[i - 2].s + (ss[i + 3].s - ss[i - 2].s) * k as f64 / 500.0).find(|&s| felt(s) != stone_first).unwrap();
            for low in [false, true] {
                road_view::LOW_HERE.with(|c| c.set(low));
                let (setts, _) = setts_round(road, sh, ss[i].p[0], ss[i].p[1], road_view::scene_origin(road));
                // The sett triangles of this road near the turn: how far along they reach.
                let mut reach = if stone_first { f64::NEG_INFINITY } else { f64::INFINITY };
                for tri in &setts {
                    for c in tri {
                        let Some(h) = t.locate(ri, c.0[0], c.0[2]) else { continue };
                        if h.d.abs() > 1.0 || (h.s - edge).abs() > 6.0 || h.beyond > 0.0 {
                            continue;
                        }
                        reach = if stone_first { reach.max(h.s) } else { reach.min(h.s) };
                    }
                }
                println!("road {ri} sample {i}, low {low}: the tyres' stone ends at s {edge:.2}, the picture's at {reach:.2}");
                assert!((reach - edge).abs() <= if low { 2.0 } else { 1.0 }, "road {ri}: picture {reach}, felt {edge}");
            }
            road_view::LOW_HERE.with(|c| c.set(false));
            seen += 1;
            if seen >= 4 {
                break 'roads;
            }
        }
    }
    assert!(seen >= 1, "no road turns from stone to asphalt between junctions");
}

/// A recording with a reset in it that took the car far away (back to the start of the
/// coast road from Cefalù's end), replayed: the ground is there round the car shown, on
/// either side of the reset, back and forth.
#[test]
fn a_replay_across_a_far_reset_has_its_ground() {
    use crate::telemetry::{drive, Act, Rewind};
    use bevy::ecs::system::RunSystemOnce;
    let mut sim = crate::sim::Sim::new();
    if let Err(e) = sim.set_scene(crate::scene::SceneId::TusaCefalu) {
        eprintln!("*** SKIPPED a_replay_across_a_far_reset_has_its_ground: {e} ***");
        return;
    }
    let (start, _) = sim.layout.spawn;
    let far = {
        let places = crate::scene::place_names(crate::scene::SceneId::TusaCefalu).unwrap();
        // (the place farthest from the start)
        let mut best = (0.0, String::new());
        for p in places {
            if sim.place(0, &p).is_ok() {
                let q = sim.cars[0].car.cg_position();
                let d = (q.x - start[0]).hypot(q.z - start[1]);
                if d > best.0 {
                    best = (d, p);
                }
            }
        }
        best
    };
    assert!(far.0 > 5000.0, "{far:?}");
    sim.place(0, &far.1).unwrap();
    let mut w = drive::world(sim);
    w.init_resource::<Streamer>();
    w.init_resource::<crate::setts_view::Look>();
    w.init_resource::<Assets<Mesh>>();
    w.init_resource::<Assets<StandardMaterial>>();
    w.init_resource::<Assets<Image>>();
    let raw = crate::controls::shaping::RawInput::default();
    // Frames until the scene round the car shown is loaded; whether the chunk under it is.
    let settle = |w: &mut World| {
        let t0 = std::time::Instant::now();
        loop {
            drive::frame(w, &raw);
            w.run_system_once(stream).unwrap();
            if w.resource::<Streamer>().plan.settled() || t0.elapsed().as_secs() > 60 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let p = {
            let v = w.resource::<Rewind>().shown().expect("a car shown").world;
            [v[0], v[2]]
        };
        (p, w.resource::<Streamer>().plan.shown().contains(&key_of(p[0], p[1])))
    };
    let was = drive::go(&mut w, &raw, 30);
    crate::input::back_to_start(&mut w.resource_mut::<crate::SimRes>().0);
    let now = drive::go(&mut w, &raw, 30);
    w.resource_mut::<crate::UiFlags>().paused = true;
    let mut failed = Vec::new();
    for (name, s) in [
        ("after the reset", now.last().unwrap()),
        ("before it", was.last().unwrap()),
        ("after it again", now.first().unwrap()),
        ("before it again", was.first().unwrap()),
    ] {
        // (the pause first: entering a replay puts the cursor at its end)
        drive::frame(&mut w, &raw);
        w.resource_mut::<Rewind>().apply(Act::Seek(s.t));
        let (p, there) = settle(&mut w);
        if (p[0] - s.world[0]).hypot(p[1] - s.world[2]) > 1e-9 || !there {
            failed.push(format!("{name}: the car shown at {p:?}, the ground under it there: {there}"));
        }
    }
    assert!(failed.is_empty(), "{:.0} m apart ({}):\n{}", far.0, far.1, failed.join("\n"));

    // One drawn frame, its streaming with it.
    let step = |w: &mut World| {
        drive::frame(w, &raw);
        w.run_system_once(stream).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    // Played across the reset: the play waits at the far side for its ground, then goes on.
    {
        let mut rw = w.resource_mut::<Rewind>();
        rw.apply(Act::Seek(was.last().unwrap().t - 0.1));
        rw.apply(Act::Toggle);
        // (the frames here are run faster than their time: the wait has no end of its own)
        rw.give_up = f64::INFINITY;
    }
    let started = std::time::Instant::now();
    let late = || started.elapsed().as_secs() > 60;
    let end = now.last().unwrap().t;
    let (mut waited, mut blind) = (0, 0);
    while !late() {
        let (t, playing, missing) = {
            let rw = w.resource::<Rewind>();
            (rw.head.t, rw.head.playing, rw.ground_missing)
        };
        if !playing {
            break;
        }
        step(&mut w);
        let rw = w.resource::<Rewind>();
        waited += rw.ground_missing as usize;
        blind += (missing && rw.head.t != t) as usize;
    }
    assert_eq!(w.resource::<Rewind>().head.t, end, "played to the end");
    assert!(waited > 0 && blind == 0, "{waited} frames waited, {blind} moved over no ground");

    // Back to the live car from the far side: paused until its ground is there, no longer.
    w.resource_mut::<Rewind>().apply(Act::Seek(was[0].t));
    settle(&mut w);
    let ticks = w.resource::<crate::SimRes>().0.ticks;
    w.resource_mut::<crate::UiFlags>().paused = false;
    let mut held = 0;
    while w.resource::<Rewind>().active && !late() {
        step(&mut w);
        held += 1;
    }
    let (sim, rw) = (&w.resource::<crate::SimRes>().0, w.resource::<Rewind>());
    let (p, _) = rw.place(sim);
    assert!(held > 1 && !rw.active && !w.resource::<crate::UiFlags>().paused, "{held} frames");
    assert!(w.resource::<Streamer>().there(p[0], p[2]));
    // (The frame the resume was asked in ran before the wait began.)
    assert!(sim.ticks - ticks <= 17, "{} ticks driven over no ground", sim.ticks - ticks);
}

/// A bent rail beside the car is drawn bent, where it is bent, on every quality level, once.
/// To and from `low` the chunks are made anew (`stream`); the rail's bend is the world's. No
/// brick draws a rail.
#[test]
fn a_bent_rail_stays_bent_when_the_level_changes() {
    use crate::quality::Preset;
    use crate::rails_view::{bend_rails, ChunkRails, Ground};
    use crate::telemetry::drive;
    let mut sim = crate::sim::Sim::new();
    if let Err(e) = sim.set_scene(crate::scene::SceneId::TusaCefalu) {
        eprintln!("*** SKIPPED a_bent_rail_stays_bent_when_the_level_changes: {e} ***");
        return;
    }
    // The rail piece nearest to the start, and the chunk that draws it.
    let start = sim.layout.spawn.0;
    let (o, a) = (0u32..)
        .zip(&sim.layout.obstacles)
        .filter(|(_, ob)| ob.kind == crate::layout::ObstacleKind::Rail)
        .filter_map(|(i, ob)| match ob.shape {
            crate::layout::Shape::Segment { a, .. } => Some((i, a)),
            _ => None,
        })
        .min_by(|p, q| (p.1[0] - start[0]).hypot(p.1[1] - start[1]).total_cmp(&(q.1[0] - start[0]).hypot(q.1[1] - start[1])))
        .unwrap();
    let key = key_of(a[0], a[1]);
    let road = sim.road.clone().unwrap();
    sim.teleport(0, a, 0.0);
    crate::contact::spread_dent(&sim.layout, &mut sim.changes, o, 0, 1.0, 1.0, 0);
    let ground = Ground::chunk(&road, key);
    let (want, _, bent) = ground.mesh(&ground.linked_from(&road.scene.rails, &sim.layout), (&sim.changes, crate::changes::At::Now));
    let points = |m: &Mesh| m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap().to_vec();
    assert!(bent > 5);
    let mut w = drive::world(sim);
    w.init_resource::<Streamer>();
    w.init_resource::<crate::setts_view::Look>();
    w.init_resource::<Assets<Mesh>>();
    w.init_resource::<Assets<StandardMaterial>>();
    w.init_resource::<Assets<Image>>();
    let (streamed, bend) = (w.register_system(stream), w.register_system(bend_rails));
    let mut was = Vec::new();
    for level in [Preset::Low, Preset::High, Preset::Medium, Preset::Low] {
        let _level = crate::quality::here(level);
        let t0 = std::time::Instant::now();
        let mut after = 0;
        while after < 60 && t0.elapsed().as_secs() < 120 {
            w.resource_mut::<Time>().advance_by(std::time::Duration::from_millis(20));
            w.run_system(streamed).unwrap();
            w.run_system(bend).unwrap();
            // (the chunks' rails are made again one a frame)
            after += w.resource::<Streamer>().settled() as usize;
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(after, 60, "{level:?}: the scene is there");
        let st = w.resource::<Streamer>();
        let group = |e: &Entity| w.get::<ChunkGroup>(*e).unwrap().0;
        let c = &st.spawned[&key];
        assert_eq!(c.cut.is_some(), level.level().near.is_some(), "{level:?}: bricks where near has a reach");
        assert!(c.cut.iter().flat_map(|c| &c.parts).all(|(e, _)| group(e) != road_view::LAYER_RAILS), "{level:?}: no rail in a brick");
        let rails: Vec<Entity> = c.entities.iter().copied().filter(|e| group(e) == road_view::LAYER_RAILS).collect();
        let [e] = rails[..] else { panic!("{level:?}: {} meshes of rails", rails.len()) };
        assert!(w.get::<ChunkRails>(e).is_some() && w.get::<Place>(e).is_none(), "{level:?}: beside the bricks, in any detail");
        let m = w.resource::<Assets<Mesh>>().get(&w.get::<Mesh3d>(e).unwrap().0).unwrap();
        assert!(points(m) == points(&want), "{level:?}: drawn as it is bent");
        was.push(e);
    }
    assert!(was[0] != was[1] && was[2] != was[3], "the chunks were made anew");
}

/// Both road scenes with chunks along their main road, one every `every` metres.
fn chunks_along(every: f64) -> Vec<(Arc<RoadScene>, road_view::Shared, BTreeSet<Key>)> {
    [crate::scene::SceneId::TusaCefalu, crate::scene::SceneId::Busa]
        .into_iter()
        .filter_map(|id| {
            let road = crate::scene::road(id).ok()?;
            let sh = road_view::shared(&road.terrain, &road.scene);
            let t = road.terrain.as_ref();
            let n = (t.road_length(0) / every) as usize;
            // (the place each scene draws the most at first)
            let first = if id == crate::scene::SceneId::Busa { 704.0 } else { 3486.0 };
            let keys = (0..n).map(|i| i as f64 * every).chain([first]).map(|s| t.road_point(0, s, 0.0).0).map(|p| key_of(p[0], p[1])).collect();
            Some((road, sh, keys))
        })
        .collect()
}

/// A chunk's triangles by layer and brick, built whole (one brick) or cut.
fn bricks_of(road: &RoadScene, sh: &road_view::Shared, k: Key, low: bool, cut: usize) -> Vec<((i32, i32, u8), Vec<[[f32; 3]; 3]>)> {
    let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
    let tiles = Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]).cut(cut);
    crate::meshes::with_origin([x0, z0], || road_view::with_low(low, || road_view::chunk_tiles(road, sh, k, tiles)))
        .into_layers()
        .map(|(l, b)| (l, b.pos.chunks(3).map(|c| [c[0], c[1], c[2]]).collect()))
        .collect()
}

/// The bricks of a chunk go to the graphics card a few a frame, and none is shown before all
/// are there.
#[test]
fn a_cut_chunk_is_shown_whole_until_its_last_brick_is_there() {
    let mut w = World::new();
    let place = |x: f64| Place::whole([x, x + 64.0, 0.0, 64.0]);
    let mesh = || crate::meshes::MeshBuilder::new().build();
    let mut cut = Cut::of((0..3).map(|k| (place(64.0 * k as f64), 0, mesh(), 100)).collect());
    for frame in 1..=3 {
        let mut budget = 100;
        cut.advance(&mut w.commands(), &mut budget, |c, _, _, _| vec![c.spawn(Visibility::Hidden).id()]);
        w.flush();
        let there = w.query::<(&Place, &Visibility)>().iter(&w).filter(|q| *q.1 == Visibility::Inherited).count();
        assert_eq!((cut.parts.len(), there, cut.shown), if frame < 3 { (frame, 0, false) } else { (3, 3, true) });
    }
}

/// Every job of the browser's queue comes in parts that end in what a worker makes of it: a
/// chunk is cut in three. Printed: their times. Needs the baked scene (skipped without it).
#[test]
fn a_chunk_is_cut_in_three_parts() {
    let Ok(road) = crate::scene::road(crate::scene::SceneId::TusaCefalu) else {
        eprintln!("no tusa-cefalu scene: skipped");
        return;
    };
    let sh = Arc::new(road_view::shared(&road.terrain, &road.scene));
    let (p, _, _) = road.terrain.road_point(0, 3809.0, 0.0);
    let key = ((p[0] / CHUNK).floor() as i32, (p[1] / CHUNK).floor() as i32);
    let mut job = Job::Cut { gen: 1, key, preset: crate::quality::Preset::Low, made: Vec::new(), road, sh };
    let mut ms = Vec::new();
    loop {
        let t = std::time::Instant::now();
        let r = job.step();
        ms.push(t.elapsed().as_secs_f64() * 1e3);
        match r {
            Ok(Done::Cut { parts, .. }) => {
                assert!(!parts.is_empty());
                break;
            }
            Ok(_) => panic!("another job's answer"),
            Err(rest) => job = rest,
        }
    }
    eprintln!("a chunk by Cefalu cut in {ms:.0?} ms");
    assert_eq!(ms.len(), 3);
}

/// Round a car on `low` stands what `high` draws: a chunk's near bricks hold its triangles,
/// each once, bit for bit.
#[test]
fn the_near_bricks_are_the_near_chunk() {
    let mut n = 0;
    for (road, sh, keys) in chunks_along(3000.0) {
        for k in keys {
            let all = |cut: usize| {
                let mut out: std::collections::BTreeMap<u8, Vec<[u32; 9]>> = Default::default();
                for ((_, _, l), t) in bricks_of(&road, &sh, k, false, cut) {
                    out.entry(l).or_default().extend(t.iter().map(|t| std::array::from_fn(|i| t[i / 3][i % 3].to_bits())));
                }
                out.values_mut().for_each(|t| t.sort_unstable());
                out
            };
            let (whole, bricks) = (all(1), all(crate::place::SIDE));
            assert!(whole == bricks, "chunk {k:?}: the near bricks differ from the chunk");
            n += whole.values().map(Vec::len).sum::<usize>();
        }
    }
    eprintln!("bricks: {n} near triangles the same");
}

/// Bricks in different details side by side leave no hole in the ground, the roads or the
/// paving: with every other brick of a chunk near and the rest mid, and the other way round,
/// every spot within 6 m of a border that the chunk covers in both details is covered.
#[test]
fn bricks_in_two_details_leave_no_hole() {
    use crate::junction_view::{LAYER_JPAINT, LAYER_JUNCTION};
    const SIDE: f32 = CHUNK as f32 / crate::place::SIDE as f32;
    let (mut spots, mut holes) = (0, Vec::new());
    for (road, sh, keys) in chunks_along(3000.0) {
        for k in keys {
            type Tri = (i32, i32, [[f32; 3]; 3]);
            // The triangles facing up near each 4 m square, with their brick.
            let index = |low: bool| {
                let mut at: HashMap<(i32, i32), Vec<Tri>> = HashMap::new();
                for ((i, j, l), tris) in bricks_of(&road, &sh, k, low, crate::place::SIDE) {
                    if !matches!(l, 0 | 1 | LAYER_JUNCTION | LAYER_JPAINT | road_view::LAYER_SETTS) {
                        continue;
                    }
                    for t in tris {
                        let e = |a: usize| ((t.iter().map(|p| p[a]).fold(f32::MAX, f32::min) / 4.0).floor() as i32, (t.iter().map(|p| p[a]).fold(f32::MIN, f32::max) / 4.0).floor() as i32);
                        let (x, z) = (e(0), e(2));
                        for c in (x.0..=x.1).flat_map(|a| (z.0..=z.1).map(move |b| (a, b))) {
                            at.entry(c).or_default().push((i, j, t));
                        }
                    }
                }
                at
            };
            let (near, mid) = (index(false), index(true));
            let covered = |at: &HashMap<(i32, i32), Vec<Tri>>, x: f32, z: f32, want: &dyn Fn(i32, i32) -> bool| {
                at.get(&((x / 4.0).floor() as i32, (z / 4.0).floor() as i32)).is_some_and(|l| {
                    l.iter().any(|(i, j, t)| {
                        let s = |a: [f32; 3], b: [f32; 3]| (b[0] - a[0]) * (z - a[2]) - (b[2] - a[2]) * (x - a[0]);
                        let d = [s(t[0], t[1]), s(t[1], t[2]), s(t[2], t[0])];
                        want(*i, *j) && (d.iter().all(|v| *v >= -1e-3) || d.iter().all(|v| *v <= 1e-3)) && d.iter().any(|v| v.abs() > 1e-2)
                    })
                })
            };
            for n in 0..256 * (crate::place::SIDE - 1) * 24 {
                let (along, line, off) = ((n % 256) as f32 + 0.37, (n / 256 % (crate::place::SIDE - 1) + 1) as f32, (n / 256 / (crate::place::SIDE - 1)) as f32 * 0.5 - 5.77);
                for (x, z) in [(along, line * SIDE + off), (line * SIDE + off, along)] {
                    if !covered(&near, x, z, &|_, _| true) || !covered(&mid, x, z, &|_, _| true) {
                        continue;
                    }
                    spots += 1;
                    for odd in [0, 1] {
                        if !covered(&near, x, z, &|i, j| (i + j) & 1 == odd) && !covered(&mid, x, z, &|i, j| (i + j) & 1 != odd) {
                            holes.push((k, x, z, odd));
                        }
                    }
                }
            }
        }
    }
    eprintln!("bricks: {spots} spots by the borders, {} holes", holes.len());
    assert!(holes.is_empty(), "{} holes, the first: {:?}", holes.len(), &holes[..holes.len().min(20)]);
}
