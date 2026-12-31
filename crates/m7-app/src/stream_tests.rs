//! What the scene of a chunk is built with, on made-up places: its terrain covers its square once and
//! is nowhere over the ground felt, what stands on it reaches it, the railway, the kerbs, the earth
//! behind walls, the tracks and the setts are drawn where they are felt, and bricks in two details
//! leave no hole.

use super::*;
use crate::made;
use crate::place::Place;
use crate::road_view::{self, Tiles, CHUNK};
use crate::scene::RoadScene;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, OnceLock};

type Key = (i32, i32);
type Made = (RoadScene, road_view::Shared);

/// A made-up place, ready to be built.
fn of(place: &(m7_scene::Scene, Arc<m7_scene::SceneTerrain>)) -> Made {
    let road = RoadScene::made(place);
    let sh = road_view::shared(&road.terrain, &road.scene);
    (road, sh)
}

/// The hilly coast (`made::coast`).
fn coast() -> &'static Made {
    static S: OnceLock<Made> = OnceLock::new();
    S.get_or_init(|| of(made::coast()))
}

/// The small town (`made::town`).
fn town() -> &'static Made {
    static S: OnceLock<Made> = OnceLock::new();
    S.get_or_init(|| of(made::town()))
}

/// The open country (`made::country`).
fn country() -> &'static Made {
    static S: OnceLock<Made> = OnceLock::new();
    S.get_or_init(|| of(made::country()))
}

fn key_of(x: f64, z: f64) -> Key {
    ((x / CHUNK).floor() as i32, (z / CHUNK).floor() as i32)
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
/// edge vertices stand at the one height both chunks beside the edge give them (`drawn_y`).
#[test]
fn chunk_terrain_tiles_its_square() {
    let (road, sh) = coast();
    let t = road.terrain.as_ref();
    let ext = road_view::near_extent(t.grid());
    let sea = t.sea_level();
    let mut keys = BTreeSet::new();
    for ri in 0..t.road_count() {
        let mut s = 0.0;
        while s <= t.road_length(ri) {
            let (p, _, _) = t.road_point(ri, s, 0.0);
            keys.insert(key_of(p[0], p[1]));
            s += 50.0;
        }
    }
    // (and down to the sea)
    let m = made::middle(made::cell());
    keys.extend((0..5).map(|k| key_of(m[0], m[1] + CHUNK * k as f64)));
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
        // Edge vertices: at the one height the chunk beside gives them too (`drawn_y`).
        for p in tris.iter().flatten() {
            let (x, z) = (p.x as f64, p.z as f64);
            if ![kx, kx + CHUNK].contains(&x) && ![kz, kz + CHUNK].contains(&z) || x != x.round() || z != z.round() || road_view::near_portal(sh, x, z) {
                continue;
            }
            assert_eq!(p.y.to_bits(), road_view::v3(x, road_view::drawn_y(t, sh, x, z), z).y.to_bits(), "chunk {key:?}: edge vertex {p:?}");
            edge_pts += 1;
        }
    }
    eprintln!(
        "chunk terrain: {} chunks along the route, {checked} sample points (2 m), each covered once except {seabed} deep seabed and {portal} at tunnel portals; {edge_pts} edge vertices at their one height",
        keys.len()
    );
    assert!(checked > 100_000 && edge_pts > 1000, "{checked}, {edge_pts}");
}

/// Ground beside a lake is drawn where it is felt, whatever the lake's level; left out is only the lake's own bed,
/// with its surface over it. A lake behind a bank; on the bank's other side a hollow 6 m under its level, with a
/// pond in it that the far view does not have; behind that a second lake, 8 m lower than the first and near
/// enough to take its level for its own. The surfaces are built as the game does, from a far view's scene.
#[test]
fn ground_beside_a_lake_is_drawn() {
    use m7_scene::{format::Water, lattice::Dense, lattice::Lattice, Cover};
    let m = made::middle(made::cell());
    let (high, hollow, pond, lower) = ([-180.0, -20.0, -80.0, 80.0], [20.0, 90.0, -80.0, 80.0], [40.0, 70.0, -50.0, -10.0], [100.0, 230.0, -80.0, 80.0]);
    // (the pond lies a metre lower than the hollow, whose floor stays dry)
    let basin = [pond[0] - 6.0, pond[1] + 6.0, pond[2] - 6.0, pond[3] + 6.0];
    let within = |p: [f64; 2], b: [f64; 4]| (b[0]..=b[1]).contains(&(p[0] - m[0])) && (b[2]..=b[3]).contains(&(p[1] - m[1]));
    let height = |p: [f64; 2]| Some(if within(p, high) { 20.0 } else if within(p, basin) { 13.0 } else if within(p, hollow) { 14.0 } else if within(p, lower) { 12.0 } else { 22.0 });
    let water = |id: u64, b: [f64; 4]| m7_osm_format::Water { id, tags: Default::default(), rings: vec![made::ring([m[0] + b[0], m[1] + b[2]], [m[0] + b[1], m[1] + b[3]])] };
    let map = m7_osm_format::Brick { roads: vec![made::road([m[0] - 200.0, m[1] + 120.0], 400)], waters: vec![water(5, high), water(6, lower), water(7, pond)], ..Default::default() };
    let mut s = made::joined(&map, &made::ground(made::cell(), height, |_| 0.0, |_| None));
    // (the lakes' levels and cells, which come from the far view: 16 m nodes, no small pond)
    let (o, n) = ([((m[0] - 640.0) / 16.0).round() * 16.0, ((m[1] - 640.0) / 16.0).round() * 16.0], 81);
    let dense = |v: &dyn Fn([f64; 2]) -> f32| Dense { x0: o[0], z0: o[1], cell: 16.0, nx: n, nz: n, h: (0..n * n).map(|j| v([o[0] + 16.0 * (j % n) as f64, o[1] + 16.0 * (j / n) as f64])).collect() };
    s.waters = vec![Water { name: "high".into(), level: 20.0 }, Water { name: "lower".into(), level: 12.0 }];
    s.water = dense(&|p| if within(p, high) { 1.0 } else if within(p, lower) { 2.0 } else { 0.0 });
    let mut far = s.clone();
    far.grid.fine = Lattice::new(o[0], o[1], 2.0, 8 * (n - 1) + 1, 8 * (n - 1) + 1, m7_scene::format::GRID_TILE);
    far.cover.cells = Lattice::new(o[0], o[1], 4.0, 4 * (n - 1) + 1, 4 * (n - 1) + 1, m7_scene::format::COVER_TILE);
    far.grid.far = dense(&|_| 0.0);
    far.cover.far = dense(&|p| if within(p, high) || within(p, lower) { Cover::Sea } else { Cover::Scrub } as u8 as f32);
    let ft = Arc::new(m7_scene::SceneTerrain::new(&far));
    let mut quads = MeshBuilder::new();
    assert!(road_view::lake_quads(&of(&(far, ft)).0, &mut quads) > 10);
    let surface = |p: [f64; 2]| {
        let over = |q: &&[[f32; 3]]| (0..2).all(|a| q.iter().any(|v| v[2 * a] as f64 <= p[a]) && q.iter().any(|v| v[2 * a] as f64 >= p[a]));
        quads.pos.chunks(6).find(over).map(|q| q[0][1] as f64)
    };
    let t = Arc::new(m7_scene::SceneTerrain::new(&s));
    let (road, sh) = of(&(s, t));
    let t = &road.terrain;
    for low in [false, true] {
        road_view::LOW_HERE.with(|c| c.set(low));
        // (points: of the hollow, of the pond, of the lower lake, and of the high one's bed left out)
        let (mut dry, mut small, mut second, mut bed, mut bad) = (0, 0, 0, 0, Vec::new());
        let (a, b) = (key_of(m[0] - 200.0, m[1] - 100.0), key_of(m[0] + 240.0, m[1] + 100.0));
        for key in (a.0..=b.0).flat_map(|i| (a.1..=b.1).map(move |k| (i, k))) {
            let (kx, kz) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
            let mut tiles = Tiles::chunk([kx, kx + CHUNK, kz, kz + CHUNK]);
            road_view::terrain_mesh(&mut tiles, t, &road.scene, &sh, key);
            let mut r = Raster::new([kx, kx + CHUNK, kz, kz + CHUNK], 2.0);
            for (_, m) in tiles.into_layers().filter(|((_, _, l), _)| *l != road_view::LAYER_WATER) {
                tops(&m).iter().for_each(|tri| r.add(tri, [0.0, 0.0]));
            }
            for (p, n) in (0..r.nz).flat_map(|k| (0..r.nx).map(move |i| (i, k))).map(|(i, k)| (r.at(i, k), r.n[k * r.nx + i])).filter(|q| q.1 >= 0) {
                dry += (within(p, hollow) && road.scene.cover.at(p[0], p[1]) != Cover::Sea && t.height_at_bare(p[0], p[1]) < 15.0) as usize;
                small += within(p, pond) as usize;
                second += within(p, lower) as usize;
                if n == 0 && within(p, high) && surface(p) == Some(20.0) {
                    bed += 1;
                } else if n == 0 && [high, hollow, lower].iter().any(|&b| within(p, b)) {
                    bad.push(([p[0] - m[0], p[1] - m[1]], t.height_at_bare(p[0], p[1]), surface(p)));
                }
            }
        }
        road_view::LOW_HERE.with(|c| c.set(false));
        eprintln!("low {low}: {dry} points of the hollow, {small} of the pond, {second} of the lower lake, left out {bed}");
        assert!(dry > 1500 && small > 200 && second > 1500, "{dry} points of the hollow, {small} of the pond, {second} of the lower lake");
        assert!(bed > 500, "{bed} points of the high lake's bed left out");
        assert!(bad.is_empty(), "low {low}: {} points are neither drawn nor under the lake's surface (place, height, surface): {:?}", bad.len(), &bad[..bad.len().min(4)]);
    }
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
    let (road, sh) = coast();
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
/// borders included: at every 2 m lattice node under every terrain triangle of the
/// coast's chunks, on natural ground (the node and the triangle's corners on no embankment, cut, deck,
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
/// `drawn_platforms_decks_and_earth_are_the_sets`, and that the set's earth is the walls' own,
/// `the_earths_triangles_are_the_walls_own` (`m7-scene`'s `tests/ground.rs`). It is kept as a check
/// of the drawing's f32 vertices against the felt ground.
#[test]
fn drawn_ground_is_never_over_the_physics_ground() {
    let (road, sh) = coast();
    let t = road.terrain.as_ref();
    let sea = t.sea_level();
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
        // (every chunk within 750 m of the middle, from the hills to the sea)
        let m = made::middle(made::cell());
        let at = |i: i32, k: i32| [m[0] + i as f64 * CHUNK, m[1] + k as f64 * CHUNK];
        let keys: BTreeSet<Key> = (-3..=3).flat_map(|i| (-3..=3).map(move |k| at(i, k))).filter(|p| p[0] > ext[0] && p[0] < ext[1] && p[1] > ext[2] && p[1] < ext[3]).map(|p| key_of(p[0], p[1])).collect();
        let per = (CHUNK / P) as usize;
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
            // `drawn_platforms_decks_and_earth_are_the_sets`): never over the ground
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
                if [wall::BORE, wall::RAILING].contains(&w.kind)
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
                    &m7_scene::world::georef(&road.scene),
                    t,
                    &below,
                    false,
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
        assert!(earth.0 > 400, "{} points of earth behind walls", earth.0);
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
    for (road, sh) in [town(), country()] {
        railway_is_felt(road, sh);
    }
}

fn railway_is_felt(road: &RoadScene, sh: &road_view::Shared) {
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
        assert!(n > 300, "{n} triangles");
        assert!(worst.0 <= 0.001, "drawn {:+.4} m over the felt top", worst.0);
        // (measured: 82.2 % in the town, 83.0 % in the country, full and low alike. The rest is all under the
        // model's ground, `model`: the bed's shoulders in a cutting, at a platform and under a crossing's road, of
        // which these short lines have more for their length than a railway in open country)
        assert!(on + other > 0.8 * all, "{:.0} of {all:.0} m2 felt", on + other);
    }
    road_view::LOW_HERE.with(|c| c.set(false));
}

/// What a chunk's mesh holds of the platforms, the rail decks' tops and
/// the earth behind walls is its ground set's triangles (`road_view::ground_set`): every
/// triangle of the set's chunk drawn from it (`own`, `Part::Platform` in layer 2, `Part::Deck` in the structures' layer, the fills behind the
/// decks' ends (`Part::DeckEnd`) in layer 2 in the ballast's colour, `Part::Fill` in the
/// walls' layer, shaded per wall segment) is in that layer,
/// the same corners (as the mesh stores them, relative to the chunk's corner) in its face's
/// colour, once. (Nothing else draws them: `structures_view::station` leaves the platform and `rail_bridge` the deck's top to the set,
/// `scenery_view::wall_backfill` only closes the earth's ends. Other walls share the sides'
/// colour, so the layers are not searched for strays by colour.)
#[test]
fn drawn_platforms_decks_and_earth_are_the_sets() {
    let (n, earth) = [town(), coast()].map(|(road, sh)| parts_are_the_sets(road, sh)).into_iter().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    assert!(n > 10_000 && earth > 250, "{n}, {earth}");
}

/// Of a place: the triangles checked, and those of them that are earth.
fn parts_are_the_sets(road: &RoadScene, sh: &road_view::Shared) -> (usize, usize) {
    use m7_scene::ground::Part;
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
    let mut earth = 0usize;
    let _from = crate::meshes::origin_from(road_view::scene_origin(road));
    for key in g.keys() {
        let Some(ch) = t.ground_chunk(key) else { continue };
        let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
        let mut want: HashMap<(u8, Key3), [f32; 4]> = HashMap::new();
        for (j, tri) in ch.tris().iter().enumerate().filter(|(_, g)| g.own) {
            let (layer, col) = match tri.part {
                Part::Fill => {
                    let (wi, i) = ch.fill_source(j).expect("a fill triangle's wall");
                    earth += 1;
                    (
                        crate::scenery_view::LAYER_WALLS,
                        crate::scenery_view::earth_colour(crate::scenery_view::wall_key(&road.scene.walls[wi], &geo), i),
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
            // (one triangle from two sources is refused, not counted)
            assert!(want.insert((layer, norm(v)), linear(col)).is_none(), "chunk {key:?}: a triangle twice in the set: {:?}", tri.p);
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
        for (k, col) in &want {
            let drawn = got.get(k).map_or(&[][..], |v| &v[..]);
            assert!(drawn.len() == 1 && close(&drawn[0], col), "chunk {key:?}: a triangle of the set drawn in {drawn:?}, not once in {col:?}");
            n += 1;
        }
    }
    println!("{n} platform, deck and earth triangles ({earth} of the earth) in {chunks} chunks drawn as the set has them; {tiny} under the mesh's smallest triangle, not drawn");
    // (each of under 0.05 mm2: a crumb of a cut the picture leaves out unseen)
    assert!(tiny <= 2, "{tiny} triangles under the mesh's smallest");
    (n, earth)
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

/// `road_view::build_chunk`'s meshes as plain triangle lists (the indexed ones, the minor
/// roads', with their corners written out per triangle).
fn chunk_lists(road: &RoadScene, sh: &road_view::Shared, key: Key) -> Vec<(u8, Mesh, usize)> {
    road_view::build_chunk(road, sh, key)
        .into_iter()
        .map(|(layer, mesh, n)| (layer, mesh.with_duplicated_vertices(), n))
        .collect()
}

/// A track's segment is drawn where it keeps 3 m off the roads' ground, measured every metre along it:
/// `road_view::minor_drawn` against that rule written out, segment by segment.
#[test]
fn minor_roads_are_drawn_off_the_roads() {
    let road = &coast().0;
    let t = road.terrain.as_ref();
    let clear = |a: [f64; 2], b: [f64; 2]| {
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let k = len.ceil() as usize;
        len >= 1e-6 && (0..=k).map(|i| i as f64 / k as f64).all(|f| t.formation_gap(a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])) >= 3.0)
    };
    let (mut all, mut drawn) = (0usize, 0usize);
    for w in road.scene.minor.iter().flat_map(|l| l.pts.windows(2)) {
        let (a, b) = ([w[0][0], w[0][2]], [w[1][0], w[1][2]]);
        let d = road_view::minor_drawn(t, a, b);
        assert_eq!(d, clear(a, b), "segment {a:?} {b:?}");
        all += 1;
        drawn += d as usize;
    }
    println!("{} tracks, {all} segments, {drawn} drawn", road.scene.minor.len());
    assert!(drawn > 500 && all - drawn > 5, "{drawn} of {all}");
}

/// The highest of the drawn earth behind walls (`road_view::MinorEarth`) over (x, z), within
/// `eps` [m] of a triangle's edges in plan, if any.
fn minor_earth_top(e: &road_view::MinorEarth, x: f64, z: f64, eps: f64) -> Option<f64> {
    e.near(x, z)
        .filter(|q| q.contains([x, z], eps))
        .map(|q| q.y([x, z]))
        .reduce(f64::max)
}

/// Whether (x, z) at height `y` is inside the stone of one of `walls` that hold ground: between its two faces,
/// under its top and no lower than its faces reach into the ground (0.3 m under its foot).
fn in_a_walls_stone(walls: &[m7_scene::format::Wall], x: f64, y: f64, z: f64) -> bool {
    walls.iter().filter(|w| w.kind == m7_scene::format::wall::RETAINING).any(|w| {
        (1..w.pts.len()).any(|i| {
            let (a, b) = (w.pts[i - 1], w.pts[i]);
            let (d, p) = ([b[0] - a[0], b[1] - a[1]], [x - a[0], z - a[1]]);
            let l = d[0].hypot(d[1]).max(1e-9);
            let f = (p[0] * d[0] + p[1] * d[1]) / (l * l);
            let off = (p[0] * d[1] - p[1] * d[0]).abs() / l;
            let at = |h: &[f64]| h[i - 1] + f * (h[i] - h[i - 1]);
            (0.0..=1.0).contains(&f) && off < 0.5 * w.thick && (at(&w.foot) - 0.3..at(&w.top)).contains(&y)
        })
    })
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

/// Tracks' strips, cut and counted: at roughness 0, every triangle of
/// the strip (`minor_strip`) lies within one triangle of the model's 2 m ground lattice
/// (its cell's diagonal from the low corner to the high one, as `SceneTerrain::natural`
/// and the terrain mesh), within 1 nm; the mesh as drawn (`minor_road`) has as many
/// triangles as the strip, within those degenerate in f32; the lift is 2 cm at most. Also
/// counted, bounded and reported: the drawn strip's corners more than 2 cm over the felt
/// ground (`level_height` at their own height, roughness 0), less the lift, or further under it than
/// the terrain may be drawn (`GROUND_BOUND`), with the ten worst places. The corners
/// are sorted, the kinds adding up to the whole: the strip on the terrain under the drawn
/// earth (hidden by it; left out), inside a wall's stone (`in_a_walls_stone`; hidden by it, left out), on the drawn earth's outline (`minor_on_outline`; left
/// out), under felt earth inside the drawn earth (none: the strip lies on the earth where
/// it is the top drawn ground), under felt earth the picture does not draw (the wall's top
/// band), on the drawn earth over the felt ground, and the rest. Where the strip lies is
/// checked against the meshes as built (`minor_roads_on_the_terrain_as_built`).
#[test]
fn minor_roads_lie_on_the_ground() {
    use m7_scene::terrain::MESH_CELL;
    const LIFT: f64 = road_view::PAINT_LIFT;
    assert!(LIFT > 0.0 && LIFT <= 0.02);
    let road = &coast().0;
    let name = "the coast";
    // (a terrain of its own: the shared one keeps its roughness)
    let t = m7_scene::SceneTerrain::new(&road.scene);
    t.set_roughness(0.0);
    {
        let _from = crate::meshes::origin_from(road_view::scene_origin(road));
        let sh = road_view::shared(&t, &road.scene);
        let (mut verts, mut tris, mut lost, mut hang) = (0usize, 0usize, 0usize, 0usize);
        // (the corners on the terrain hidden under the drawn earth and those inside a wall's stone, left
        // out; the corners seen, and those of them off the felt ground)
        let (mut hidden, mut stone, mut seen, mut off) = (0usize, 0usize, 0usize, 0usize);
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
                    // (a track close behind a wall reaches into it with its buried strip: the wall hides it)
                    if in_a_walls_stone(&road.scene.walls, v[0], y, v[2]) {
                        stone += 1;
                        continue;
                    }
                    seen += 1;
                    let d = y - t.level_height(v[0], v[2], y);
                    // (the terrain may be drawn that far under the ground felt)
                    if (-road_view::GROUND_BOUND - 1e-3..=0.02).contains(&d) {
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
            "{name}: {verts} corners, {hidden} of them on the terrain under the drawn earth (hidden, left out), {stone} inside a wall's stone (hidden, left out); of the {seen} seen, {off} off the felt ground: {outline} on the drawn earth's outline (left out), {inside} under the felt earth inside the drawn earth, {wall_top} under felt earth not drawn (the wall's top band), {over_felt} on the drawn earth over the felt ground, {other} others"
        );
        assert_eq!(
            outline + inside + wall_top + over_felt + other,
            off,
            "{name}"
        );
        assert_eq!(hidden + stone + seen, verts, "{name}");
        // (1.1 % in the made-up coast)
        assert!(stone * 100 <= verts * 2, "{name}: {stone} of {verts} corners inside a wall's stone");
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
        // (a bound over the figure measured, not a fit)
        assert!(
            counted * 1000 <= seen * 10,
            "{name}: {counted} of {seen} off the felt ground"
        );
    }
}

/// Minor roads lie on the ground as drawn, against the meshes as built: on
/// `high` and on `low`, in every chunk where a minor road's segment starts, each triangle
/// of the strip on the terrain (`road_view::LAYER_MINOR`) lies on the highest terrain
/// triangle under its centroid (layer 0 of that chunk or its neighbour, the triangle's own
/// vertices and plane), and each triangle of the strip on the earth behind walls
/// (`road_view::LAYER_MINOR_EARTH`) on the highest drawn ground under its centroid, which
/// is the earth's (the triangles `road_view::ground_set` draws, by its own rule,
/// `MinorEarth`; drawn in f32 within the chunk, taken here in f64, a difference far under
/// the 1 mm held): its corners at that plane plus the lift within 1 mm and the f32 rounding
/// of their places on its slope; and no triangle of the strip lies where no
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
    {
        let (name, road) = ("the coast", &coast().0);
        let t = road.terrain.as_ref();
        let o = road_view::scene_origin(road);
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
            let mut stray: Vec<(f64, [f64; 3])> = Vec::new();
            let mut cache: HashMap<Key, Arc<(Cells, Strip)>> = HashMap::new();
            for &key in &keys {
                cache.retain(|k, _| k.0 >= key.0 - 1);
                let mut get = |k: Key| {
                    cache
                        .entry(k)
                        .or_insert_with(|| Arc::new(terrain(road, &sh, t, k)))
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
                    // (but a sliver)
                    if earth_layer && !earth && !sliver {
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
                        stray.push((d, v));
                    }
                }
            }
            eprintln!("{name} low={low}: {tris} strip triangles in {} chunks, {corners} corners on the terrain as built, the worst within 1 mm (and the f32 rounding of their places on the slope) {worst:.5} m in height, {:.5} m square to the plane at worst ({:+.5} m in height at ({:.1}, {:.2}, {:.1})); {none} triangles over no terrain; {slivers} slivers held to a triangle beside; {} corners off it; {on_earth} strip triangles on the earth behind walls, {not_top} of them where the earth is not the top", keys.len(), worst_perp.0, worst_perp.1, worst_perp.2[0], worst_perp.2[1], worst_perp.2[2], stray.len());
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
            let floor = 250;
            assert!(
                on_earth >= floor,
                "{name} low={low}: {on_earth} strip triangles on the earth behind walls, under {floor}"
            );
            assert_eq!(
                not_top, 0,
                "{name} low={low}: strip on the earth where it is not the top"
            );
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

/// The town's crossing of two streets in setts, and its square.
fn sett_views() -> [[f64; 2]; 2] {
    let m = made::middle(made::cell());
    [[m[0] + 60.0, m[1] + 160.0], [m[0] + 42.0, m[1] + 191.0]]
}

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
        assert_eq!(p.range(road_view::LAYER_SETTS), p.range(1), "{p:?}");
    }
}

/// The stones drawn are the stones felt: every sett triangle's middle lies, by its pattern
/// coordinates, at the place the terrain gives the point on its paving
/// (`SceneTerrain::sett_place`), and hardly a triangle of the road's or the junctions' own
/// layers is left on ground the terrain has as stone.
#[test]
fn setts_triangles_carry_their_place() {
    let (road, sh) = town();
    let t = road.terrain.as_ref();
    let tile = m7_scene::setts::TILE;
    for low in [false, true] {
        road_view::LOW_HERE.with(|c| c.set(low));
        for [x, z] in sett_views() {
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
    let (road, sh) = town();
    let t = road.terrain.as_ref();
    let [x, z] = sett_views()[1];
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
    let (road, sh) = town();
    let t = road.terrain.as_ref();
    use m7_scene::format::surf;
    let mut seen = 0;
    'roads: for ri in 0..t.road_count() {
        let ss = t.samples(ri);
        for i in 3..ss.len().saturating_sub(4) {
            let turn = (ss[i].surf == surf::STONE) != (ss[i + 1].surf == surf::STONE);
            let clear = (i - 3..=i + 2).all(|k| t.patch_sdf(ss[k].p[0], ss[k].p[1]).is_none() && t.owner_road(ss[k].p[0], ss[k].p[1]) == Some(ri));
            if !turn || !clear {
                continue;
            }
            // The stations where the terrain has stone under the centre line, round the turn.
            let felt = |s: f64| {
                let (p, _, _) = t.road_point(ri, s, 0.0);
                t.surface(p[0], p[1]).0 == m7_scene::Surface::Stone
            };
            let stone_first = felt(ss[i - 2].s);
            assert_ne!(stone_first, felt(ss[i + 2].s), "road {ri} at sample {i}");
            let edge = (0..=500).map(|k| ss[i - 2].s + (ss[i + 2].s - ss[i - 2].s) * k as f64 / 500.0).find(|&s| felt(s) != stone_first).unwrap();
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

/// The upward faces of a made-up place's tiles round `at` (metres from its middle), by draw group and by the
/// cell of `level` that draws them.
type Faces = Vec<(u8, (u32, u32), [[f64; 3]; 3])>;
fn faces(place: &'static Made, at: [f64; 2], low: bool, level: u8) -> (m7_scene::s2frame::S2Frame, u8, Faces) {
    let (road, sh) = place;
    let f = m7_scene::world::s2frame(&road.scene).expect("the frame of a made-up place");
    let m = made::middle(made::cell());
    let tile = f.cell(m[0] + at[0], m[1] + at[1], m7_scene::world::TILE_LEVEL);
    let mut out = Vec::new();
    for (k, mut o) in crate::brick_pictures::brick_pictures_at(road, sh, &f, tile.face, tile, low, level) {
        assert_eq!(crate::world_bake::expand(&mut o, crate::world_bake::build_origin(&f, tile)), 0);
        for p in &o.parts {
            for t in p.pos.chunks_exact(3) {
                let q: [[f64; 3]; 3] = std::array::from_fn(|n| std::array::from_fn(|a| t[n][a] as f64 + o.reference[a]));
                let up = (q[1][0] - q[0][0]) * (q[2][2] - q[0][2]) - (q[1][2] - q[0][2]) * (q[2][0] - q[0][0]);
                if up.abs() > 1e-3 {
                    out.push((p.group, k, q));
                }
            }
        }
    }
    (f, tile.face, out)
}

/// The places the bricks are looked at, in metres from their middles: roads, junctions, a railway, a bridge.
fn tiles() -> [(&'static Made, [f64; 2]); 3] {
    [(coast(), [0.0, 0.0]), (town(), [60.0, 160.0]), (country(), [-240.0, 0.0])]
}

/// Round a car on `low` stands what `high` draws: a chunk's near bricks hold its triangles, each once;
/// of the ground and the shallow water, whose triangles are clipped to the cells, the same area. But for the beds of steep rock, which
/// `low` leaves out: its ground is held to that of the next smaller cells, which has none either.
#[test]
fn the_near_bricks_are_the_near_chunk() {
    let mut n = 0;
    for (place, at) in tiles() {
        let all = |level: u8| {
            let mut by: std::collections::BTreeMap<u8, (f64, Vec<[i64; 9]>)> = std::collections::BTreeMap::new();
            for (g, _, q) in faces(place, at, false, level).2 {
                let e = by.entry(g).or_default();
                e.0 += 0.5 * ((q[1][0] - q[0][0]) * (q[2][2] - q[0][2]) - (q[1][2] - q[0][2]) * (q[2][0] - q[0][0])).abs();
                e.1.push(std::array::from_fn(|i| (q[i / 3][i % 3] * 1000.0).round() as i64));
            }
            by.values_mut().for_each(|e| e.1.sort_unstable());
            by
        };
        let [mut whole, mut plain, bricks] = [0, 1, crate::place::LEVELS].map(|l| all(crate::world_bricks::CHUNK_LEVEL + l));
        whole.insert(0, plain.remove(&0).expect("ground"));
        for (g, (area, tris)) in &whole {
            let b = &bricks[g];
            let same = if [0, road_view::LAYER_WATER].contains(g) { (area - b.0).abs() < 1.0 } else { *tris == b.1 };
            assert!(same, "round {at:?}, group {g}: {} triangles of {area:.1} m2, in bricks {} of {:.1}", tris.len(), b.1.len(), b.0);
            n += tris.len();
        }
        assert!(whole.keys().eq(bricks.keys()));
    }
    assert!(n > 100_000, "{n}");
}

/// Bricks in different details side by side leave no hole in the ground, the roads or the
/// paving: with every other brick near and the rest mid, and the other way round, every spot
/// within 6 m of a border that is covered in both details is covered.
#[test]
fn bricks_in_two_details_leave_no_hole() {
    let level = crate::world_bricks::CHUNK_LEVEL + crate::place::LEVELS;
    let (mut spots, mut holes) = (0, Vec::new());
    for (place, at) in tiles() {
        type Tri = ((u32, u32), [[f64; 3]; 3]);
        let square = |x: f64, z: f64| ((x / 4.0).floor() as i32, (z / 4.0).floor() as i32);
        // (the triangles of the ground, the roads and the paving over each 4 m square, with their brick)
        let index = |low: bool| {
            let (f, face, all) = faces(place, at, low, level);
            let mut by: HashMap<(i32, i32), Vec<Tri>> = HashMap::new();
            for (_, k, t) in all.into_iter().filter(|t| [0, 1, crate::junction_view::LAYER_JUNCTION, road_view::LAYER_SETTS].contains(&t.0)) {
                let e = |a: usize| (t.iter().map(|p| p[a]).fold(f64::MAX, f64::min), t.iter().map(|p| p[a]).fold(f64::MIN, f64::max));
                let (from, to) = (square(e(0).0, e(2).0), square(e(0).1, e(2).1));
                for c in (from.0..=to.0).flat_map(|a| (from.1..=to.1).map(move |b| (a, b))) {
                    by.entry(c).or_default().push((k, t));
                }
            }
            (f, face, by)
        };
        let ((f, face, near), (_, _, mid)) = (index(false), index(true));
        let covered = |by: &HashMap<(i32, i32), Vec<Tri>>, x: f64, z: f64, want: &dyn Fn((u32, u32)) -> bool| {
            by.get(&square(x, z)).is_some_and(|l| {
                l.iter().any(|(k, t)| {
                    let s = |a: [f64; 3], b: [f64; 3]| (b[0] - a[0]) * (z - a[2]) - (b[2] - a[2]) * (x - a[0]);
                    let d = [s(t[0], t[1]), s(t[1], t[2]), s(t[2], t[0])];
                    want(*k) && (d.iter().all(|v| *v >= -1e-3) || d.iter().all(|v| *v <= 1e-3))
                })
            })
        };
        for q in near.keys() {
            for n in 0..4 {
                let (x, z) = (4.0 * q.0 as f64 + 0.37 + 2.0 * (n % 2) as f64, 4.0 * q.1 as f64 + 0.73 + 2.0 * (n / 2) as f64);
                let c = f.cell(x, z, level);
                let by_a_border = [[-6.0, 0.0], [6.0, 0.0], [0.0, -6.0], [0.0, 6.0]].iter().any(|d| f.cell(x + d[0], z + d[1], level) != c);
                if c.face != face || !by_a_border || !covered(&near, x, z, &|_| true) || !covered(&mid, x, z, &|_| true) {
                    continue;
                }
                spots += 1;
                for odd in [0, 1] {
                    if !covered(&near, x, z, &|k| (k.0 + k.1) & 1 == odd) && !covered(&mid, x, z, &|k| (k.0 + k.1) & 1 != odd) {
                        holes.push((at, x, z, odd));
                    }
                }
            }
        }
    }
    println!("bricks: {spots} spots by the borders, {} holes", holes.len());
    assert!(spots > 10_000, "{spots}");
    assert!(holes.is_empty(), "{} holes, the first: {:?}", holes.len(), &holes[..holes.len().min(20)]);
}
