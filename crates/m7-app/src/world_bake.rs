//! `7m --bake-world WORLD-AREA.m7scene OUT_DIR`: the world scene's picture, made at bake
//! time (docs/superpowers/specs/2026-12-19-world-scene-design.md, 7).
//!
//! The game's own chunk builder (`road_view::chunk_tiles`) runs over the whole area, square
//! chunk by square chunk, twice: at `low` geometry and at full. In its split mode
//! (`road_view::Tiles::split`) everything drawn goes whole to the S2 cell of level
//! `CHUNK_LEVEL` holding its anchor (the point the game already keeps it by), and the
//! ground's own triangles (the terrain mesh and the shallow-water band) are clipped to the
//! cells they cross. A skirt hangs `SKIRT_DEPTH` under every edge of a cell's ground, for
//! the seam with a coarser object shown beside it. A cell is written as a picture object
//! (`m7_scene::meshfile`) as soon as every square chunk under it is built.
//!
//! What the picture holds is what the game draws of the `busa`-like scene the area is,
//! partitioned: no triangle is left out or made twice (`tests` below), the ground's
//! triangles split along the cells' edges at the same points from both sides.

use crate::meshes::MeshBuilder;
use crate::road_view::{self, Split, Tiles, CHUNK};
use crate::scene::RoadScene;
use m7_scene::meshfile::{self, Kind, MeshObject, Part};
use m7_scene::s2cell::Cell;
use m7_scene::s2frame::S2Frame;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// The chunks' S2 level (267 x 230 m at the Busa).
pub const CHUNK_LEVEL: u8 = 15;
/// Depth of the skirt under a cell's ground edge [m] (as the far field's today,
/// `stream::SEAM_SKIRT`).
pub const SKIRT_DEPTH: f64 = 20.0;

/// A vertex while clipping: x, y, z and the sRGB colour.
type V = [f64; 7];

/// A cell's outline in the frame and its orientation.
#[derive(Clone)]
struct Outline {
    k: [[f64; 2]; 4],
    sign: f64,
}

impl Outline {
    fn new(f: &S2Frame, c: Cell) -> Outline {
        let k = f.corners(c);
        let a = (0..4).map(|e| k[e][0] * k[(e + 1) % 4][1] - k[(e + 1) % 4][0] * k[e][1]).sum::<f64>();
        Outline { k, sign: a.signum() }
    }
    /// Edge `e` as a line through its two corners taken in a fixed order (the smaller first),
    /// so two cells sharing it compute the same numbers; with the side its inside is on.
    fn edge(&self, e: usize) -> ([f64; 2], [f64; 2], f64) {
        let (a, b) = (self.k[e], self.k[(e + 1) % 4]);
        let flip = (b[0], b[1]) < (a[0], a[1]);
        let (p, q) = if flip { (b, a) } else { (a, b) };
        // (inside: left of a -> b for a counter-clockwise outline, i.e. sign * cross >= 0)
        (p, q, if flip { -self.sign } else { self.sign })
    }
}

fn side(p: [f64; 2], q: [f64; 2], x: f64, z: f64) -> f64 {
    (q[0] - p[0]) * (z - p[1]) - (q[1] - p[1]) * (x - p[0])
}

/// The polygon `poly` clipped to the cell (Sutherland-Hodgman, one edge at a time). Where
/// a segment crosses an edge the crossing is computed from the segment's ends taken in a
/// fixed order, so the cell beyond the edge finds the same point.
fn clip(poly: &[V], o: &Outline) -> Vec<V> {
    let mut cur = poly.to_vec();
    for e in 0..4 {
        if cur.is_empty() {
            break;
        }
        let (p, q, s) = o.edge(e);
        let d = |v: &V| s * side(p, q, v[0], v[2]);
        let mut out = Vec::with_capacity(cur.len() + 2);
        for i in 0..cur.len() {
            let (a, b) = (cur[i], cur[(i + 1) % cur.len()]);
            let (da, db) = (d(&a), d(&b));
            if da >= 0.0 {
                out.push(a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                let (u, w) = if (a[0], a[2]) <= (b[0], b[2]) { (a, b) } else { (b, a) };
                let (du, dw) = (side(p, q, u[0], u[2]), side(p, q, w[0], w[2]));
                let t = du / (du - dw);
                out.push(std::array::from_fn(|k| u[k] + (w[k] - u[k]) * t));
            }
        }
        cur = out;
    }
    cur
}

/// Plan area of a polygon (absolute).
fn area(poly: &[V]) -> f64 {
    let n = poly.len();
    (0..n).map(|i| poly[i][0] * poly[(i + 1) % n][2] - poly[(i + 1) % n][0] * poly[i][2]).sum::<f64>().abs() * 0.5
}

fn push_tri(b: &mut MeshBuilder, t: [V; 3], nor: [f32; 3]) {
    for v in t {
        b.pos.push([v[0] as f32, v[1] as f32, v[2] as f32]);
        b.nor.push(nor);
        b.col.push([v[3] as f32, v[4] as f32, v[5] as f32, v[6] as f32]);
    }
}

/// What one square chunk gives: per (cell, layer) its triangles.
type Pieces = Vec<((u32, u32, u8), MeshBuilder)>;

/// Build square chunk `key` in split mode and clip its ground to the cells.
fn chunk_pieces(road: &RoadScene, sh: &road_view::Shared, key: (i32, i32), f: &S2Frame, face: u8) -> Pieces {
    let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
    let mut tiles = road_view::chunk_tiles(road, sh, key, Tiles::split([x0, x0 + CHUNK, z0, z0 + CHUNK], Split { frame: *f, face, level: CHUNK_LEVEL }));
    let ground = tiles.take_ground();
    let mut out: BTreeMap<(u32, u32, u8), MeshBuilder> = BTreeMap::new();
    for ((i, j, layer), b) in tiles.into_layers() {
        if !b.pos.is_empty() {
            out.insert((i as u32, j as u32, layer), b);
        }
    }
    let mut outlines: BTreeMap<(u32, u32), Outline> = BTreeMap::new();
    for (layer, b) in ground {
        for t in 0..b.pos.len() / 3 {
            let v: [V; 3] = std::array::from_fn(|k| {
                let (p, c) = (b.pos[3 * t + k], b.col[3 * t + k]);
                [p[0] as f64, p[1] as f64, p[2] as f64, c[0] as f64, c[1] as f64, c[2] as f64, c[3] as f64]
            });
            let nor = b.nor[3 * t];
            let cells: Vec<Cell> = v.iter().map(|q| f.cell(q[0], q[2], CHUNK_LEVEL)).collect();
            if cells[1] == cells[0] && cells[2] == cells[0] {
                push_tri(out.entry((cells[0].i, cells[0].j, layer)).or_insert_with(MeshBuilder::new), v, nor);
                continue;
            }
            // Across an edge: clipped to every cell it may reach (its corners' cells and
            // their neighbours), a fan in each.
            let mut cand: Vec<Cell> = cells.iter().flat_map(|c| std::iter::once(Some(*c)).chain(c.neighbours())).flatten().collect();
            cand.sort();
            cand.dedup();
            for c in cand {
                let o = outlines.entry((c.i, c.j)).or_insert_with(|| Outline::new(f, c));
                let poly = clip(&v, o);
                if poly.len() < 3 || area(&poly) < 1e-9 {
                    continue;
                }
                let b = out.entry((c.i, c.j, layer)).or_insert_with(MeshBuilder::new);
                for k in 1..poly.len() - 1 {
                    push_tri(b, [poly[0], poly[k], poly[k + 1]], nor);
                }
            }
        }
    }
    out.into_iter().collect()
}

/// The skirt under a cell's ground: along each stretch of its outline where the ground's
/// triangles have an edge on it, `SKIRT_DEPTH` down, facing out.
fn skirts(ground: &MeshBuilder, o: &Outline, b: &mut MeshBuilder) {
    let n = ground.pos.len() / 3;
    for t in 0..n {
        for k in 0..3 {
            let (a, c) = (ground.pos[3 * t + k], ground.pos[3 * t + (k + 1) % 3]);
            for e in 0..4 {
                let (p, q, _) = o.edge(e);
                let len = (q[0] - p[0]).hypot(q[1] - p[1]);
                let on = |v: [f32; 3]| (side(p, q, v[0] as f64, v[2] as f64) / len).abs() < 1e-3;
                if on(a) && on(c) && (a[0] - c[0]).hypot(a[2] - c[2]) > 1e-4 {
                    use bevy::math::Vec3;
                    let (va, vc) = (Vec3::from(a), Vec3::from(c));
                    let down = Vec3::new(0.0, SKIRT_DEPTH as f32, 0.0);
                    let (va2, vc2) = (va - down, vc - down);
                    // (facing away from the cell's middle)
                    let mid = Vec3::new(0.5 * (o.k[0][0] + o.k[2][0]) as f32, 0.0, 0.5 * (o.k[0][1] + o.k[2][1]) as f32);
                    let out = (va + vc) * 0.5 - mid;
                    let mut nrm = (vc - va).cross(vc2 - va).normalize_or_zero();
                    let tris = if nrm.dot(Vec3::new(out.x, 0.0, out.z)) >= 0.0 {
                        [[va, vc, vc2], [va, vc2, va2]]
                    } else {
                        nrm = -nrm;
                        [[va, vc2, vc], [va, va2, vc2]]
                    };
                    for p in tris.into_iter().flatten() {
                        b.pos.push(p.into());
                        b.nor.push(nrm.into());
                        b.col.push(road_view::SKIRT);
                    }
                    break;
                }
            }
        }
    }
}

/// A cell's picture object from its layers' triangles (world coordinates).
fn object(f: &S2Frame, cell: Cell, kind: Kind, layers: BTreeMap<u8, MeshBuilder>) -> MeshObject {
    let bb = f.bbox(cell);
    let reference = [(bb[0] / CHUNK).floor() * CHUNK, 0.0, (bb[2] / CHUNK).floor() * CHUNK];
    let off = [reference[0] as f32, reference[2] as f32];
    let mut groups: Vec<Part> = Vec::new();
    for (layer, b) in layers {
        let g = crate::stream::layer_group(layer);
        let part = match groups.iter_mut().position(|p| p.group == g) {
            Some(i) => &mut groups[i],
            None => {
                groups.push(Part { group: g, ..Default::default() });
                groups.last_mut().unwrap()
            }
        };
        for t in 0..b.pos.len() / 3 {
            for k in 0..3 {
                let p = b.pos[3 * t + k];
                part.pos.push([p[0] - off[0], p[1], p[2] - off[1]]);
                part.col.push(meshfile::quantise_colour(b.col[3 * t + k]));
            }
            part.nor.push(meshfile::quantise_normal(b.nor[3 * t]));
        }
    }
    MeshObject { cell, kind, reference, parts: groups }
}

/// What a bake wrote, per kind.
#[derive(Default)]
pub struct Report {
    pub sizes: Vec<usize>,
    pub triangles: usize,
    pub seconds: f64,
}

/// The chunks of a whole area at one geometry, written under `out/f1/15/`.
fn bake_kind(road: &RoadScene, f: &S2Frame, face: u8, kind: Kind, out: &std::path::Path) -> Result<Report, String> {
    let t0 = std::time::Instant::now();
    road_view::LOW_GEOMETRY.store(kind == Kind::ChunkLow, Ordering::Relaxed);
    let sh = road_view::shared(&road.terrain, &road.scene);
    let g = crate::stream::grid_box(road);
    let (i0, i1) = ((g[0] / CHUNK).floor() as i32, (g[1] / CHUNK).floor() as i32);
    let (k0, k1) = ((g[2] / CHUNK).floor() as i32, (g[3] / CHUNK).floor() as i32);
    let dir = out.join("f1").join(CHUNK_LEVEL.to_string());
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut pending: BTreeMap<(u32, u32), BTreeMap<u8, MeshBuilder>> = BTreeMap::new();
    let mut rep = Report::default();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    let write = |cell: Cell, mut layers: BTreeMap<u8, MeshBuilder>, rep: &mut Report| -> Result<(), String> {
        // (the skirt under the cell's ground, in the ground's layer)
        if let Some(gb) = layers.get(&0) {
            let mut sk = MeshBuilder::new();
            skirts(gb, &Outline::new(f, cell), &mut sk);
            let g0 = layers.get_mut(&0).unwrap();
            g0.pos.extend(sk.pos);
            g0.nor.extend(sk.nor);
            g0.col.extend(sk.col);
        }
        let o = object(f, cell, kind, layers);
        // (a cell with nothing drawn in it is not written: its parent lists no such child)
        if o.triangles() == 0 {
            return Ok(());
        }
        rep.triangles += o.triangles();
        let bytes = o.to_bytes();
        let path = out.join("f1").join(o.path(&bytes));
        std::fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        rep.sizes.push(bytes.len());
        Ok(())
    };
    for k in k0..=k1 {
        let next = AtomicUsize::new(0);
        let keys: Vec<(i32, i32)> = (i0..=i1).map(|i| (i, k)).collect();
        let results = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&key) = keys.get(n) else { break };
                    let p = chunk_pieces(road, &sh, key, f, face);
                    results.lock().unwrap().push((key, p));
                });
            }
        });
        let mut results = results.into_inner().unwrap();
        // (merged in a fixed order: the bytes do not depend on the threads)
        results.sort_by_key(|r| r.0);
        for (_, pieces) in results {
            for ((i, j, layer), b) in pieces {
                let dst = pending.entry((i, j)).or_default().entry(layer).or_insert_with(MeshBuilder::new);
                dst.pos.extend(b.pos);
                dst.nor.extend(b.nor);
                dst.col.extend(b.col);
            }
        }
        // Cells all of whose square chunks are built.
        let done: Vec<(u32, u32)> = pending.keys().copied().filter(|&(i, j)| k == k1 || (f.bbox(Cell { face, level: CHUNK_LEVEL, i, j })[3] / CHUNK).floor() as i32 <= k).collect();
        for (i, j) in done {
            let layers = pending.remove(&(i, j)).unwrap();
            write(Cell { face, level: CHUNK_LEVEL, i, j }, layers, &mut rep)?;
        }
    }
    road_view::LOW_GEOMETRY.store(false, Ordering::Relaxed);
    rep.seconds = t0.elapsed().as_secs_f64();
    rep.sizes.sort();
    Ok(rep)
}

/// A whole world area read as the game reads a road scene.
pub fn load_area(file: &std::path::Path) -> Result<(RoadScene, S2Frame, u8), String> {
    let scene = m7_scene::Scene::load(file)?;
    if scene.world.tile.is_some() {
        return Err(format!("{}: a tile, not a whole world area", file.display()));
    }
    let f = m7_scene::world::s2frame(&scene).ok_or(format!("{}: not a world area (bake one with m7-bake --world)", file.display()))?;
    let face = f.cell(0.0, 0.0, CHUNK_LEVEL).face;
    let terrain = Arc::new(m7_scene::SceneTerrain::new(&scene));
    Ok((RoadScene { scene, terrain, path: file.to_path_buf() }, f, face))
}

/// `--bake-world`: the chunks of a world area at both geometries.
pub fn run(file: &str, out: &str) -> Result<(), String> {
    let (road, f, face) = load_area(std::path::Path::new(file))?;
    let out = std::path::Path::new(out);
    for kind in [Kind::ChunkLow, Kind::ChunkFull] {
        let r = bake_kind(&road, &f, face, kind, out)?;
        let mb = |v: usize| v as f64 / 1e6;
        println!(
            "{} chunks at {} geometry in {:.1} s: {:.1} million triangles; objects {:.3} / {:.3} / {:.3} MB (smallest / median / largest), {:.1} MB in all",
            r.sizes.len(),
            kind.name(),
            r.seconds,
            r.triangles as f64 / 1e6,
            mb(r.sizes[0]),
            mb(r.sizes[r.sizes.len() / 2]),
            mb(r.sizes[r.sizes.len() - 1]),
            mb(r.sizes.iter().sum())
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The baked world area, if at hand (`$M7_SCENES/world-busa.m7scene`).
    fn busa_area() -> Option<&'static (RoadScene, S2Frame, u8)> {
        static A: std::sync::OnceLock<Option<(RoadScene, S2Frame, u8)>> = std::sync::OnceLock::new();
        A.get_or_init(|| {
            let dir = std::env::var("M7_SCENES").ok()?;
            load_area(&std::path::Path::new(&dir).join("world-busa.m7scene")).ok()
        })
        .as_ref()
    }

    #[test]
    fn clipping_is_the_same_from_both_sides() {
        // Two cells sharing an edge; a triangle across it: the parts' areas add up to the
        // triangle's, and the points on the edge are the same bits from both sides.
        let f = S2Frame::of(&m7_scene::geo::Tangent::new(45.885, 10.842));
        let a = f.cell(0.0, 0.0, CHUNK_LEVEL);
        let b = a.neighbours()[4].unwrap();
        let (oa, ob) = (Outline::new(&f, a), Outline::new(&f, b));
        let k = f.corners(a);
        // (the shared edge is a's (s1) side: corners 1 and 2)
        let m = [0.5 * (k[1][0] + k[2][0]), 0.5 * (k[1][1] + k[2][1])];
        let tri: [V; 3] = [[m[0] - 30.0, 5.0, m[1] - 7.0, 1.0, 0.0, 0.0, 1.0], [m[0] + 25.0, 9.0, m[1] + 3.0, 0.0, 1.0, 0.0, 1.0], [m[0] - 10.0, 2.0, m[1] + 20.0, 0.0, 0.0, 1.0, 1.0]];
        let (pa, pb) = (clip(&tri, &oa), clip(&tri, &ob));
        assert!(pa.len() >= 3 && pb.len() >= 3);
        assert!((area(&pa) + area(&pb) - area(&tri)).abs() < 1e-9 * area(&tri), "{} + {} vs {}", area(&pa), area(&pb), area(&tri));
        // (the points each side made: on the shared edge)
        let made = |p: &Vec<V>| {
            let mut v: Vec<[u64; 3]> = p.iter().filter(|q| !tri.iter().any(|t| t[0] == q[0] && t[2] == q[2])).map(|q| [q[0].to_bits(), q[1].to_bits(), q[2].to_bits()]).collect();
            v.sort();
            v
        };
        let (ea, eb) = (made(&pa), made(&pb));
        assert_eq!(ea, eb);
        assert_eq!(ea.len(), 2);
    }

    #[test]
    fn the_picture_is_the_game_s_partitioned() {
        // For square chunks of the Busa area, at both geometries: every triangle the game
        // builds for the chunk is in the split build, once (the ground's before clipping),
        // and the clipped ground covers what the game's did (plan area) with every piece
        // inside its cell.
        let Some((road, f, face)) = busa_area() else {
            eprintln!("world-busa.m7scene not in $M7_SCENES: skipped");
            return;
        };
        let key = |p: [f32; 3], c: [f32; 4]| (p.map(f32::to_bits), c.map(f32::to_bits));
        for low in [true, false] {
            road_view::LOW_GEOMETRY.store(low, Ordering::Relaxed);
            let sh = road_view::shared(&road.terrain, &road.scene);
            let (mut tris, mut ground_area) = (0usize, 0.0f64);
            for n in 0..24i32 {
                let k = (-8 + (n % 6) * 3, -9 + (n / 6) * 5);
                let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
                let game = road_view::chunk_tiles(road, &sh, k, Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]));
                let mut want: Vec<_> = game.into_layers().flat_map(|((_, _, l), b)| (0..b.pos.len()).map(move |v| (l, key(b.pos[v], b.col[v]))).collect::<Vec<_>>()).collect();
                let mut split = road_view::chunk_tiles(road, &sh, k, Tiles::split([x0, x0 + CHUNK, z0, z0 + CHUNK], Split { frame: *f, face: *face, level: CHUNK_LEVEL }));
                let ground = split.take_ground();
                let mut got: Vec<_> = split.into_layers().flat_map(|((_, _, l), b)| (0..b.pos.len()).map(move |v| (l, key(b.pos[v], b.col[v]))).collect::<Vec<_>>()).collect();
                got.extend(ground.iter().flat_map(|(&l, b)| (0..b.pos.len()).map(move |v| (l, key(b.pos[v], b.col[v])))));
                want.sort();
                got.sort();
                assert_eq!(want.len(), got.len(), "chunk {k:?}");
                assert!(want == got, "chunk {k:?}: the split build's triangles are not the game's");
                tris += want.len() / 3;
                // The ground clipped: same plan area, every piece inside its cell.
                let a0: f64 = ground.values().map(|b| (0..b.pos.len() / 3).map(|t| area(&std::array::from_fn::<V, 3, _>(|q| { let p = b.pos[3 * t + q]; [p[0] as f64, 0.0, p[2] as f64, 0.0, 0.0, 0.0, 0.0] }))).sum::<f64>()).sum();
                let pieces = chunk_pieces(road, &sh, k, f, *face);
                let mut a1 = 0.0;
                for ((i, j, l), b) in &pieces {
                    if !ground.contains_key(l) || (*l != 0 && *l != road_view::LAYER_WATER) {
                        continue;
                    }
                    let c = Cell { face: *face, level: CHUNK_LEVEL, i: *i, j: *j };
                    for t in 0..b.pos.len() / 3 {
                        let tri: [V; 3] = std::array::from_fn(|q| { let p = b.pos[3 * t + q]; [p[0] as f64, 0.0, p[2] as f64, 0.0, 0.0, 0.0, 0.0] });
                        // (skirts and walls of layer 0 are vertical: no plan area)
                        a1 += area(&tri);
                        let cen = [(tri[0][0] + tri[1][0] + tri[2][0]) / 3.0, (tri[0][2] + tri[1][2] + tri[2][2]) / 3.0];
                        if area(&tri) > 1e-3 {
                            assert_eq!(f.cell(cen[0], cen[1], CHUNK_LEVEL), c, "a ground piece outside its cell");
                        }
                    }
                }
                // (layer 0 holds the pieces' own skirts too: vertical, no plan area; the
                // f32 rounding of clipped points leaves a trace)
                assert!((a1 - a0).abs() < 1e-6 * a0.max(1.0) + 0.05, "chunk {k:?}: ground {a0} m2 clipped to {a1} m2");
                ground_area += a0;
            }
            eprintln!("{} geometry: {tris} triangles of 24 chunks the same; {:.2} km2 of ground clipped to cells", if low { "low" } else { "full" }, ground_area / 1e6);
        }
        road_view::LOW_GEOMETRY.store(false, Ordering::Relaxed);
    }
}
