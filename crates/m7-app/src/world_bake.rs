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
use crate::road_view::{self, Call, GridPiece, Split, Tiles, CHUNK};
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

/// What one square chunk gives a cell: its triangles by layer, its terrain pieces' grid
/// triangles wholly inside it (`GridPiece`, each with only those) and its drawing calls
/// (`Call`, with their layer).
#[derive(Default)]
struct CellOut {
    layers: BTreeMap<u8, MeshBuilder>,
    grids: Vec<GridPiece>,
    calls: Vec<(u8, Call)>,
}

impl CellOut {
    fn merge(&mut self, o: CellOut) {
        for (layer, b) in o.layers {
            let dst = self.layers.entry(layer).or_insert_with(MeshBuilder::new);
            dst.pos.extend(b.pos);
            dst.nor.extend(b.nor);
            dst.col.extend(b.col);
        }
        self.grids.extend(o.grids);
        self.calls.extend(o.calls);
    }
}

type Pieces = BTreeMap<(u32, u32), CellOut>;

/// A triangle (world corners and sRGB colours) clipped to the cells it crosses (its
/// corners' cells and their neighbours), a fan in each, into `layer`.
fn clip_into(out: &mut Pieces, outlines: &mut BTreeMap<(u32, u32), Outline>, f: &S2Frame, layer: u8, v: [V; 3], nor: [f32; 3]) {
    let cells: Vec<Cell> = v.iter().map(|q| f.cell(q[0], q[2], CHUNK_LEVEL)).collect();
    if cells[1] == cells[0] && cells[2] == cells[0] {
        push_tri(out.entry((cells[0].i, cells[0].j)).or_default().layers.entry(layer).or_insert_with(MeshBuilder::new), v, nor);
        return;
    }
    let mut cand: Vec<Cell> = cells.iter().flat_map(|c| std::iter::once(Some(*c)).chain(c.neighbours())).flatten().collect();
    cand.sort();
    cand.dedup();
    for c in cand {
        let o = outlines.entry((c.i, c.j)).or_insert_with(|| Outline::new(f, c));
        let poly = clip(&v, o);
        if poly.len() < 3 || area(&poly) < 1e-9 {
            continue;
        }
        let b = out.entry((c.i, c.j)).or_default().layers.entry(layer).or_insert_with(MeshBuilder::new);
        for k in 1..poly.len() - 1 {
            push_tri(b, [poly[0], poly[k], poly[k + 1]], nor);
        }
    }
}

/// The triangles of a builder as clipping vertices (world, sRGB colours) and normals.
fn tris_of(b: &MeshBuilder) -> impl Iterator<Item = ([V; 3], [f32; 3])> + '_ {
    (0..b.pos.len() / 3).map(move |t| {
        let v: [V; 3] = std::array::from_fn(|k| {
            let (p, c) = (b.pos[3 * t + k], b.col[3 * t + k]);
            [p[0] as f64, p[1] as f64, p[2] as f64, c[0] as f64, c[1] as f64, c[2] as f64, c[3] as f64]
        });
        (v, b.nor[3 * t])
    })
}

/// Build square chunk `key` in split mode: what goes to each cell, the ground clipped to
/// the cells (a terrain piece's grid triangles wholly inside one cell kept as its record).
fn chunk_pieces(road: &RoadScene, sh: &road_view::Shared, key: (i32, i32), f: &S2Frame, face: u8) -> Pieces {
    let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
    let mut tiles = road_view::chunk_tiles(road, sh, key, Tiles::split([x0, x0 + CHUNK, z0, z0 + CHUNK], Split { frame: *f, face, level: CHUNK_LEVEL }));
    let ground = tiles.take_ground();
    let grids = tiles.take_grids();
    let calls = tiles.take_calls();
    let mut out: Pieces = BTreeMap::new();
    for ((i, j, layer), b) in tiles.into_layers() {
        if !b.pos.is_empty() {
            out.entry((i as u32, j as u32)).or_default().layers.insert(layer, b);
        }
    }
    for ((i, j, layer), cs) in calls {
        out.entry((i as u32, j as u32)).or_default().calls.extend(cs.into_iter().map(|c| (layer, c)));
    }
    let mut outlines: BTreeMap<(u32, u32), Outline> = BTreeMap::new();
    for (layer, b) in ground {
        for (v, nor) in tris_of(&b) {
            clip_into(&mut out, &mut outlines, f, layer, v, nor);
        }
    }
    // Grid triangles: wholly in one cell, kept in that cell's copy of the piece; across an
    // edge, drawn and clipped as the rest of the ground.
    for g in grids {
        let mut by_cell: BTreeMap<(u32, u32), Vec<(u32, [f32; 4])>> = BTreeMap::new();
        let mut one = MeshBuilder::new();
        for &(idx, col) in &g.tris {
            let cs = g.corners(idx).map(|p| f.cell(p.x as f64, p.z as f64, CHUNK_LEVEL));
            if cs[1] == cs[0] && cs[2] == cs[0] {
                by_cell.entry((cs[0].i, cs[0].j)).or_default().push((idx, col));
                continue;
            }
            one.pos.clear();
            one.nor.clear();
            one.col.clear();
            g.draw_one(&mut one, idx, col);
            for (v, nor) in tris_of(&one) {
                clip_into(&mut out, &mut outlines, f, 0, v, nor);
            }
        }
        // (the skirts go whole with the piece's middle, as the terrain mesh anchors them)
        let mid = f.cell(g.ax + 0.5 * road_view::PIECE, g.az + 0.5 * road_view::PIECE, CHUNK_LEVEL);
        let mid = (mid.i, mid.j);
        if !g.skirts.is_empty() {
            by_cell.entry(mid).or_default();
        }
        for (cell, tris) in by_cell {
            let skirts = if cell == mid { g.skirts.clone() } else { Vec::new() };
            out.entry(cell).or_default().grids.push(GridPiece { tris, skirts, ..g.clone() });
        }
    }
    out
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
fn object(f: &S2Frame, cell: Cell, kind: Kind, c: CellOut) -> MeshObject {
    let bb = f.bbox(cell);
    let reference = [(bb[0] / CHUNK).floor() * CHUNK, 0.0, (bb[2] / CHUNK).floor() * CHUNK];
    let mut parts: Vec<Part> = Vec::new();
    for (layer, b) in c.layers {
        add_part(&mut parts, crate::stream::layer_group(layer), &b, reference);
    }
    let grids = c
        .grids
        .iter()
        .map(|g| meshfile::GridRec { ax: g.ax, az: g.az, res: g.res, n: g.n as u8, hs: g.hs.clone(), tris: g.tris.iter().map(|&(i, col)| (i as u16, meshfile::quantise_colour(col))).collect(), skirts: g.skirts.iter().map(|&(e, d)| (e as u16, d)).collect() })
        .collect();
    let calls = c
        .calls
        .iter()
        .map(|(layer, call)| {
            let (kind, words) = call.to_words();
            meshfile::CallRec { group: crate::stream::layer_group(*layer), kind, words }
        })
        .collect();
    MeshObject { cell, kind, reference, parts, grids, calls, kids: Vec::new() }
}

/// A builder's triangles (world) added to the part of draw group `group` (positions
/// relative to the object's reference point; normals and colours as stored).
fn add_part(parts: &mut Vec<Part>, group: u8, b: &MeshBuilder, reference: [f64; 3]) {
    let off = [reference[0] as f32, reference[2] as f32];
    let part = match parts.iter().position(|p| p.group == group) {
        Some(i) => &mut parts[i],
        None => {
            parts.push(Part { group, ..Default::default() });
            parts.last_mut().unwrap()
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

/// A chunk object's records drawn into its parts, at its own geometry (`low` for a `low`
/// chunk): the triangles the bake would have stored, the same bits (positions, normals,
/// colours as stored). The game does this as it reads a chunk; nothing is measured or
/// placed, the records' own functions are run. Records it does not know are left out
/// (returned: how many).
pub fn expand(o: &mut MeshObject) -> usize {
    let low = o.kind == Kind::ChunkLow;
    let mut unknown = 0;
    let grids = std::mem::take(&mut o.grids);
    let calls = std::mem::take(&mut o.calls);
    road_view::with_low(low, || {
        if !grids.is_empty() {
            let mut b = MeshBuilder::new();
            for g in &grids {
                let gp = GridPiece { ax: g.ax, az: g.az, res: g.res, n: g.n as usize, hs: g.hs.clone(), tris: Vec::new(), skirts: g.skirts.iter().map(|&(e, d)| (e as u32, d)).collect() };
                for &(idx, col) in &g.tris {
                    gp.draw_one(&mut b, idx as u32, col.map(|v| v as f32 / 255.0));
                }
                gp.draw_skirts(&mut b);
            }
            add_part(&mut o.parts, 0, &b, o.reference);
        }
        let mut by_group: BTreeMap<u8, MeshBuilder> = BTreeMap::new();
        for c in &calls {
            match Call::from_words(c.kind, &c.words) {
                Some(call) => call.draw(by_group.entry(c.group).or_insert_with(MeshBuilder::new)),
                None => unknown += 1,
            }
        }
        for (g, b) in by_group {
            add_part(&mut o.parts, g, &b, o.reference);
        }
    });
    unknown
}

/// What a bake wrote, per kind.
#[derive(Default)]
pub struct Report {
    pub sizes: Vec<usize>,
    pub triangles: usize,
    /// Drawing calls stored (trees, shrubs, masonry faces).
    pub calls: usize,
    pub seconds: f64,
    /// Each object's cell (i, j) and checksum.
    pub sums: BTreeMap<(u32, u32), u64>,
}

impl Report {
    fn line(&self, what: &str) -> String {
        let mb = |v: usize| v as f64 / 1e6;
        let n = self.sizes.len();
        if n == 0 {
            return format!("no {what}");
        }
        format!(
            "{n} {what} in {:.1} s: {:.2} million triangles and {} drawing calls stored; objects {:.3} / {:.3} / {:.3} MB (smallest / median / largest), {:.1} MB in all",
            self.seconds,
            self.triangles as f64 / 1e6,
            self.calls,
            mb(self.sizes[0]),
            mb(self.sizes[n / 2]),
            mb(self.sizes[n - 1]),
            mb(self.sizes.iter().sum())
        )
    }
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
    let mut pending: Pieces = BTreeMap::new();
    let mut rep = Report::default();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    let write = |cell: Cell, mut c: CellOut, rep: &mut Report| -> Result<(), String> {
        // (the skirt under the cell's ground, in the ground's layer: along the stretches of
        // its outline where the ground's triangles, clipped there, have an edge)
        if let Some(gb) = c.layers.get(&0) {
            let mut sk = MeshBuilder::new();
            skirts(gb, &Outline::new(f, cell), &mut sk);
            let g0 = c.layers.get_mut(&0).unwrap();
            g0.pos.extend(sk.pos);
            g0.nor.extend(sk.nor);
            g0.col.extend(sk.col);
        }
        let o = object(f, cell, kind, c);
        let stored = o.triangles() + o.grids.iter().map(|g| g.tris.len() + 2 * g.skirts.len()).sum::<usize>();
        // (a cell with nothing drawn in it is not written: its parent lists no such child; a
        // cell under a lake may hold only its pieces' skirts)
        if stored == 0 && o.calls.is_empty() {
            return Ok(());
        }
        rep.triangles += stored;
        rep.calls += o.calls.len();
        let bytes = o.to_bytes();
        let path = out.join("f1").join(o.path(&bytes));
        std::fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        rep.sizes.push(bytes.len());
        rep.sums.insert((cell.i, cell.j), MeshObject::checksum(&bytes));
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
            for (cell, c) in pieces {
                pending.entry(cell).or_default().merge(c);
            }
        }
        // Cells all of whose square chunks are built.
        let done: Vec<(u32, u32)> = pending.keys().copied().filter(|&(i, j)| k == k1 || (f.bbox(Cell { face, level: CHUNK_LEVEL, i, j })[3] / CHUNK).floor() as i32 <= k).collect();
        for (i, j) in done {
            let c = pending.remove(&(i, j)).unwrap();
            write(Cell { face, level: CHUNK_LEVEL, i, j }, c, &mut rep)?;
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

/// The mid objects' S2 level (about 4 km), their ground's lattice [m] and how far beyond
/// the area's fine ground they are made [m] (the far field's fine ring today: 64 m cells
/// to 5,120 m round the car; the car stays on the area).
pub const MID_LEVEL: u8 = 11;
pub const MID_CELL: f64 = 64.0;
pub const MID_REACH: f64 = 6000.0;
/// The far objects' S2 level (about 17 km) and their ground's lattice [m] (the far field's
/// outer ring today: 256 m cells to 32 km); made wherever the area's panorama reaches.
pub const FAR_LEVEL: u8 = 9;
pub const FAR_CELL: f64 = 256.0;
/// The directory's S2 level (about 270 km): the one object with a fixed name.
pub const DIR_LEVEL: u8 = 5;
/// Draw group of the lakes' surfaces in a far object (the sea's material; not a chunk
/// layer).
pub const LAKE_GROUP: u8 = 40;

/// The ground of the distant view on a lattice of `cell` m anchored on whole multiples of
/// it in the frame: heights and colours by the far field's rules today
/// (`stream::far_builder`, before its lowering for the earth's curvature, which the game
/// does as it shows an object): the area's ground where it has some, its panorama
/// elsewhere; the land cover's colours averaged over a third of a cell, the far palette
/// beyond the cover. A node is the same bits whichever object asks for it.
struct Land<'a> {
    road: &'a RoadScene,
    cell: f64,
}

impl Land<'_> {
    fn height(&self, x: f64, z: f64) -> f64 {
        let t = self.road.terrain.as_ref();
        let g = t.grid();
        let pano = &self.road.scene.panorama;
        let in_grid = x >= g.x0 && x <= g.x_max() && z >= g.z0 && z <= g.z_max();
        if in_grid || pano.is_empty() {
            g.sample(x, z)
        } else {
            pano.sample(x, z)
        }
    }
    /// (x, y, z) and the sRGB colour of node (i, k).
    fn node(&self, i: i64, k: i64) -> V {
        let c = self.cell;
        let (x, z) = (i as f64 * c, k as f64 * c);
        let y = self.height(x, z);
        let sx = (self.height(x + c, z) - self.height(x - c, z)) / (2.0 * c);
        let sz = (self.height(x, z + c) - self.height(x, z - c)) / (2.0 * c);
        let slope = sx.hypot(sz) as f32;
        let g = self.road.terrain.grid();
        let cover = &self.road.scene.cover;
        let base = if x >= g.x0 && x <= g.x_max() && z >= g.z0 && z <= g.z_max() {
            let r = c / 3.0;
            let mut acc = [0f32; 4];
            for dk in [-1.0, 0.0, 1.0] {
                for di in [-1.0, 0.0, 1.0] {
                    let q = road_view::cover_blend(cover, x + di * r, z + dk * r);
                    for j in 0..4 {
                        acc[j] += q[j] / 9.0;
                    }
                }
            }
            acc
        } else {
            crate::stream::far_base(y as f32)
        };
        let jit = 0.5 + 0.5 * (road_view::hash((x / 16.0).round() as i64, (z / 16.0).round() as i64) - 0.5);
        let col = road_view::hillside_detail(road_view::ground_colour(base, slope, y as f32, jit), base, slope, x, z, y as f32, f32::NAN);
        [x, y, z, col[0] as f64, col[1] as f64, col[2] as f64, col[3] as f64]
    }

    /// The ground of cell `c`: the lattice's triangles clipped to its outline, with the
    /// skirt under its edges.
    fn patch(&self, f: &S2Frame, c: Cell, b: &mut MeshBuilder) {
        let o = Outline::new(f, c);
        let bb = f.bbox(c);
        let cl = self.cell;
        let (i0, i1) = ((bb[0] / cl).floor() as i64, (bb[1] / cl).ceil() as i64);
        let (k0, k1) = ((bb[2] / cl).floor() as i64, (bb[3] / cl).ceil() as i64);
        let w = (i1 - i0 + 1) as usize;
        let nodes: Vec<V> = (k0..=k1).flat_map(|k| (i0..=i1).map(move |i| (i, k))).map(|(i, k)| self.node(i, k)).collect();
        let at = |i: i64, k: i64| nodes[(k - k0) as usize * w + (i - i0) as usize];
        let sea = self.road.terrain.sea_level();
        let has_sea = self.road.terrain.has_sea();
        let mut ground = MeshBuilder::new();
        for k in k0..k1 {
            for i in i0..i1 {
                let q = [at(i, k), at(i + 1, k), at(i + 1, k + 1), at(i, k + 1)];
                if has_sea && q.iter().all(|v| v[1] < sea + 0.2) {
                    continue;
                }
                for tri in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                    let poly = clip(&tri, &o);
                    if poly.len() < 3 || area(&poly) < 1e-9 {
                        continue;
                    }
                    for j in 1..poly.len() - 1 {
                        push_up(&mut ground, [poly[0], poly[j], poly[j + 1]]);
                    }
                }
            }
        }
        let mut sk = MeshBuilder::new();
        skirts(&ground, &o, &mut sk);
        b.pos.extend(ground.pos);
        b.nor.extend(ground.nor);
        b.col.extend(ground.col);
        b.pos.extend(sk.pos);
        b.nor.extend(sk.nor);
        b.col.extend(sk.col);
    }
}

/// A triangle with its face's normal, wound to face up.
fn push_up(b: &mut MeshBuilder, t: [V; 3]) {
    let p = t.map(|v| bevy::math::Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32));
    let n = (p[1] - p[0]).cross(p[2] - p[0]);
    let (t, n) = if n.y < 0.0 { ([t[0], t[2], t[1]], -n) } else { (t, n) };
    push_tri(b, t, n.normalize_or_zero().into());
}

/// Triangles in world coordinates as a part of an object with reference point `r`.
fn part_of(b: &MeshBuilder, r: [f64; 3], part: &mut Part) {
    let off = [r[0] as f32, r[2] as f32];
    for t in 0..b.pos.len() / 3 {
        for k in 0..3 {
            let p = b.pos[3 * t + k];
            part.pos.push([p[0] - off[0], p[1], p[2] - off[1]]);
            part.col.push(meshfile::quantise_colour(b.col[3 * t + k]));
        }
        part.nor.push(meshfile::quantise_normal(b.nor[3 * t]));
    }
}

fn reference_of(f: &S2Frame, c: Cell) -> [f64; 3] {
    let bb = f.bbox(c);
    [(bb[0] / CHUNK).floor() * CHUNK, 0.0, (bb[2] / CHUNK).floor() * CHUNK]
}

/// The children's checksums of `c`, `levels` down, row by row (0: none).
fn kids_of(c: Cell, levels: u8, sums: &BTreeMap<(u32, u32), u64>) -> Vec<u64> {
    c.children(levels).map(|k| sums.get(&(k.i, k.j)).copied().unwrap_or(0)).collect()
}

fn write(out: &std::path::Path, rel: &str, bytes: &[u8]) -> Result<(), String> {
    let path = out.join("f1").join(rel);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// The distant view's objects of `level` (mid or far): a patch of ground per child of
/// `patch_level`, its children's checksums from `kid_sums` (`kid_level`), and for a far
/// object the lakes' surfaces.
#[allow(clippy::too_many_arguments)]
fn bake_distant(road: &RoadScene, f: &S2Frame, cells: &[Cell], kind: Kind, cell: f64, patch_level: u8, kid_level: u8, kid_sums: &BTreeMap<(u32, u32), u64>, lakes: Option<&MeshBuilder>, out: &std::path::Path) -> Result<Report, String> {
    let t0 = std::time::Instant::now();
    let land = Land { road, cell };
    let next = AtomicUsize::new(0);
    let done = std::sync::Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let n = next.fetch_add(1, Ordering::Relaxed);
                let Some(&c) = cells.get(n) else { break };
                let r = reference_of(f, c);
                let mut ground = Part { group: 0, ..Default::default() };
                for child in c.children(patch_level - c.level) {
                    let mut b = MeshBuilder::new();
                    land.patch(f, child, &mut b);
                    let first = ground.nor.len() as u32;
                    part_of(&b, r, &mut ground);
                    ground.ranges.push((first, ground.nor.len() as u32 - first, child.id()));
                }
                let mut parts = vec![ground];
                if let Some(lk) = lakes {
                    let o = Outline::new(f, c);
                    let mut b = MeshBuilder::new();
                    for t in 0..lk.pos.len() / 3 {
                        let v: [V; 3] = std::array::from_fn(|k| {
                            let (p, q) = (lk.pos[3 * t + k], lk.col[3 * t + k]);
                            [p[0] as f64, p[1] as f64, p[2] as f64, q[0] as f64, q[1] as f64, q[2] as f64, q[3] as f64]
                        });
                        let bb = [v.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min), v.iter().map(|q| q[0]).fold(f64::NEG_INFINITY, f64::max), v.iter().map(|q| q[2]).fold(f64::INFINITY, f64::min), v.iter().map(|q| q[2]).fold(f64::NEG_INFINITY, f64::max)];
                        let cb = f.bbox(c);
                        if bb[1] < cb[0] || bb[0] > cb[1] || bb[3] < cb[2] || bb[2] > cb[3] {
                            continue;
                        }
                        let poly = clip(&v, &o);
                        if poly.len() < 3 || area(&poly) < 1e-9 {
                            continue;
                        }
                        for j in 1..poly.len() - 1 {
                            push_up(&mut b, [poly[0], poly[j], poly[j + 1]]);
                        }
                    }
                    if !b.pos.is_empty() {
                        let mut p = Part { group: LAKE_GROUP, ..Default::default() };
                        part_of(&b, r, &mut p);
                        parts.push(p);
                    }
                }
                let o = MeshObject { cell: c, kind, reference: r, parts, grids: Vec::new(), calls: Vec::new(), kids: kids_of(c, kid_level - c.level, kid_sums) };
                let bytes = o.to_bytes();
                let res = write(out, &o.path(&bytes), &bytes).map(|_| (c, o.triangles(), bytes.len(), MeshObject::checksum(&bytes)));
                done.lock().unwrap().push(res);
            });
        }
    });
    let mut rep = Report::default();
    for r in done.into_inner().unwrap() {
        let (c, tris, size, sum) = r?;
        rep.triangles += tris;
        rep.sizes.push(size);
        rep.sums.insert((c.i, c.j), sum);
    }
    rep.sizes.sort();
    rep.seconds = t0.elapsed().as_secs_f64();
    Ok(rep)
}

/// The parents of `cells` at `level`, sorted.
fn parents(cells: impl Iterator<Item = Cell>, level: u8) -> Vec<Cell> {
    let mut v: Vec<Cell> = cells.map(|c| c.parent(level)).collect();
    v.sort();
    v.dedup();
    v
}

fn cells_of(sums: &BTreeMap<(u32, u32), u64>, face: u8, level: u8) -> impl Iterator<Item = Cell> + '_ {
    sums.keys().map(move |&(i, j)| Cell { face, level, i, j })
}

/// `--bake-world`: everything of a world area, children before parents (design, 10.3):
/// the chunks at both geometries, the felt tiles listing their chunks, the mid objects
/// listing their tiles, the far objects listing their mids, the directory listing its far
/// objects; then the folder checked (`check_folder`). `out` must hold no `f1` yet.
pub fn run(file: &str, out: &str) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    let out = std::path::Path::new(out);
    if out.join("f1").exists() {
        return Err(format!("{} already holds a world (f1): bake into an empty folder", out.display()));
    }
    let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
    let (road, f, face) = load_area(std::path::Path::new(file))?;
    let whole = &road.scene;
    let area_name = whole.name.strip_prefix("world-").unwrap_or(&whole.name).to_string();
    let landmarks = whole.buildings.iter().filter(|b| b.roof == m7_scene::format::roof::PYRAMID || b.roof == m7_scene::format::roof::SCULPTURE).count() + whole.scenery.iter().filter(|s| s.kind == m7_scene::format::scenery::VIADUCT).count();
    if landmarks > 0 {
        println!("NOTE: {landmarks} far landmarks and viaducts are not baked into the distant view yet (the far field draws them today)");
    }
    // Chunks.
    let low = bake_kind(&road, &f, face, Kind::ChunkLow, out)?;
    println!("{}", low.line("chunks at low geometry"));
    let full = bake_kind(&road, &f, face, Kind::ChunkFull, out)?;
    println!("{}", full.line("chunks at full geometry"));
    // Felt tiles: the area's tile cells and every parent of a chunk; each lists its 16
    // chunks, low and full.
    let t1 = std::time::Instant::now();
    let mut tiles: Vec<Cell> = m7_scene::world::tile_cells(whole);
    tiles.extend(parents(cells_of(&low.sums, face, CHUNK_LEVEL).chain(cells_of(&full.sums, face, CHUNK_LEVEL)), m7_scene::world::TILE_LEVEL));
    tiles.sort();
    tiles.dedup();
    let sum = m7_scene::world::file_checksum(&bytes);
    // (the parked vehicles, placed as the game places them in a road scene, for the tiles'
    // contact: their look is in the chunks, `parking::draw`)
    let parked = crate::parking::for_road(&road);
    let mut trep = Report::default();
    for &c in &tiles {
        let mut tile = m7_scene::world::cut(whole, c, &area_name, sum);
        let bb = f.bbox(c);
        let m = m7_scene::world::MARGIN;
        tile.world.parked = parked
            .iter()
            .filter(|p| p.c[0] >= bb[0] - m && p.c[0] <= bb[1] + m && p.c[1] >= bb[2] - m && p.c[1] <= bb[3] + m)
            .map(|p| m7_scene::format::ParkedRec { kind: crate::vehicles::VehicleKind::ALL.iter().position(|k| *k == p.kind).unwrap_or(0) as u8, c: p.c, yaw: p.yaw })
            .collect();
        tile.world.kids = c.children(CHUNK_LEVEL - c.level).flat_map(|k| [low.sums.get(&(k.i, k.j)).copied().unwrap_or(0), full.sums.get(&(k.i, k.j)).copied().unwrap_or(0)]).collect();
        let file = tile.to_bytes();
        let object = m7_scene::world::object_bytes(&file);
        write(out, &m7_scene::world::object_path(c, &file), &object)?;
        trep.sizes.push(object.len());
        trep.sums.insert((c.i, c.j), m7_scene::world::file_checksum(&file));
    }
    trep.sizes.sort();
    trep.seconds = t1.elapsed().as_secs_f64();
    println!("{} ({} parked vehicles)", trep.line("felt tiles"), parked.len());
    // Mid objects: round the area's fine ground, and every parent of a tile.
    let g = road.terrain.grid();
    let gb = [g.x0 - MID_REACH, g.x_max() + MID_REACH, g.z0 - MID_REACH, g.z_max() + MID_REACH];
    let mut mids = f.cells_in(gb, MID_LEVEL, 1000.0);
    mids.extend(parents(tiles.iter().copied(), MID_LEVEL));
    mids.sort();
    mids.dedup();
    let mrep = bake_distant(&road, &f, &mids, Kind::Mid, MID_CELL, CHUNK_LEVEL, m7_scene::world::TILE_LEVEL, &trep.sums, None, out)?;
    println!("{}", mrep.line("mid objects"));
    // Far objects: wherever the panorama reaches, and every parent of a mid; the lakes'
    // surfaces in them.
    let pano = &whole.panorama;
    let pb = if pano.is_empty() { [gb[0] - 26_000.0, gb[1] + 26_000.0, gb[2] - 26_000.0, gb[3] + 26_000.0] } else { [pano.x0, pano.x0 + pano.cell * (pano.nx - 1) as f64, pano.z0, pano.z0 + pano.cell * (pano.nz - 1) as f64] };
    let mut fars = f.cells_in(pb, FAR_LEVEL, 4000.0);
    fars.extend(parents(mids.iter().copied(), FAR_LEVEL));
    fars.sort();
    fars.dedup();
    // (in the sea's colour, as `road_view::spawn_road` draws them)
    let mut lakes = MeshBuilder::new();
    lakes.colour = road_view::SEA;
    road_view::lake_quads(&road, &mut lakes);
    let frep = bake_distant(&road, &f, &fars, Kind::Far, FAR_CELL, MID_LEVEL, MID_LEVEL, &mrep.sums, Some(&lakes), out)?;
    println!("{}", frep.line("far objects"));
    // The directory: what the game reads first.
    for d in parents(fars.iter().copied(), DIR_LEVEL) {
        let dir = directory(whole, d, &area_name, sum, kids_of(d, FAR_LEVEL - d.level, &frep.sums));
        let file = dir.to_bytes();
        write(out, &format!("{}/{}.m7t", d.level, d.token()), &m7_scene::world::object_bytes(&file))?;
        println!("directory {d}: {} far objects listed", dir.world.kids.iter().filter(|&&k| k != 0).count());
    }
    // The globe's map: every tile's picture from above, and the cells' above them.
    println!("{}", crate::globe_top::run(&out.to_string_lossy())?);
    let c = check_folder(out)?;
    println!("checked: {c}; all in {:.0} s", t0.elapsed().as_secs_f64());
    Ok(())
}

/// The directory of level-5 cell `d`: a scene file holding the frame, the area's start,
/// places, credits, waters and sea level, and its far objects' checksums.
fn directory(whole: &m7_scene::Scene, d: Cell, area: &str, bake: u64, kids: Vec<u64>) -> m7_scene::Scene {
    use m7_scene::format::*;
    let empty = m7_scene::lattice::Lattice::new(0.0, 0.0, 1.0, 2, 2, 2);
    Scene {
        name: "world".into(),
        title: "World".into(),
        attribution: whole.attribution.clone(),
        notes: Vec::new(),
        zone: whole.zone,
        origin_utm: whole.origin_utm,
        origin_latlon: whole.origin_latlon,
        start: whole.start,
        sea_level: whole.sea_level,
        waters: whole.waters.clone(),
        water: Default::default(),
        grid: Grid { fine: empty.clone(), far: Default::default() },
        cover: CoverGrid { cells: empty, far: Default::default() },
        roads: Vec::new(),
        rails: Vec::new(),
        barriers: Vec::new(),
        railway: Vec::new(),
        minor: Vec::new(),
        trees: Vec::new(),
        structures: Vec::new(),
        patches: Vec::new(),
        islands: Vec::new(),
        paint: Vec::new(),
        buildings: Vec::new(),
        walls: Vec::new(),
        props: Vec::new(),
        scenery: Vec::new(),
        bridge_groups: Vec::new(),
        places: whole.places.clone(),
        panorama: Default::default(),
        rough: whole.rough,
        world: WorldExt { frame: whole.world.frame, tile: Some(TileRec { face: d.face, level: d.level, i: d.i, j: d.j, area: area.to_string(), margin: 0.0, bake }), roads: Vec::new(), kids, parked: Vec::new() },
    }
}

/// Every object a folder's directories reach, down to the chunks: each under the checksum
/// its parent lists, of its cell and kind; and no object there that none lists. Returns
/// what was counted.
pub fn check_folder(out: &std::path::Path) -> Result<String, String> {
    use m7_scene::world;
    let base = out.join("f1");
    let mut seen = std::collections::BTreeSet::new();
    let read = |rel: &str| std::fs::read(base.join(rel)).map_err(|e| format!("{rel}: listed but not there ({e})"));
    let mesh = |rel: &str, c: Cell, kind: Kind, sum: u64| -> Result<MeshObject, String> {
        let b = read(rel)?;
        let o = MeshObject::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?;
        if o.cell != c || o.kind != kind || MeshObject::checksum(&b) != sum {
            return Err(format!("{rel}: not the object listed"));
        }
        Ok(o)
    };
    let scene = |rel: &str, c: Cell, sum: Option<u64>| -> Result<m7_scene::Scene, String> {
        let file = world::object_scene_file(&read(rel)?).map_err(|e| format!("{rel}: {e}"))?;
        let s = m7_scene::Scene::from_bytes(&file).map_err(|e| format!("{rel}: {e}"))?;
        let t = s.world.tile.as_ref().ok_or(format!("{rel}: no cell"))?;
        if (t.face, t.level, t.i, t.j) != (c.face, c.level, c.i, c.j) || sum.is_some_and(|v| v != world::file_checksum(&file)) {
            return Err(format!("{rel}: not the object listed"));
        }
        Ok(s)
    };
    let mut counts = [0usize; 6];
    let dirs = std::fs::read_dir(base.join(DIR_LEVEL.to_string())).map_err(|e| format!("{}: {e}", base.display()))?;
    let mut lists: Vec<String> = Vec::new();
    for e in dirs.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        // (a directory's list of its cells' pictures from above: checked below)
        if name.ends_with(".top.m7l") {
            lists.push(name);
            continue;
        }
        let d = Cell::from_token(name.trim_end_matches(".m7t")).filter(|c| c.level == DIR_LEVEL).ok_or(format!("{name}: not a directory's name"))?;
        let rel = format!("{DIR_LEVEL}/{name}");
        let dir = scene(&rel, d, None)?;
        seen.insert(rel);
        counts[0] += 1;
        for (fc, &fs) in d.children(FAR_LEVEL - d.level).zip(&dir.world.kids).filter(|x| *x.1 != 0) {
            let rel = format!("{}/{}.{fs:016x}.far.m7m", fc.level, fc.token());
            let far = mesh(&rel, fc, Kind::Far, fs)?;
            seen.insert(rel);
            counts[1] += 1;
            for (mc, &ms) in fc.children(MID_LEVEL - fc.level).zip(&far.kids).filter(|x| *x.1 != 0) {
                let rel = format!("{}/{}.{ms:016x}.mid.m7m", mc.level, mc.token());
                let mid = mesh(&rel, mc, Kind::Mid, ms)?;
                seen.insert(rel);
                counts[2] += 1;
                for (tc, &ts) in mc.children(world::TILE_LEVEL - mc.level).zip(&mid.kids).filter(|x| *x.1 != 0) {
                    let rel = format!("{}/{}.{ts:016x}.m7t", tc.level, tc.token());
                    let tile = scene(&rel, tc, Some(ts))?;
                    seen.insert(rel);
                    counts[3] += 1;
                    for (k, cc) in tc.children(CHUNK_LEVEL - tc.level).enumerate() {
                        for (j, kind) in [(0, Kind::ChunkLow), (1, Kind::ChunkFull)] {
                            let cs = tile.world.kids.get(2 * k + j).copied().unwrap_or(0);
                            if cs == 0 {
                                continue;
                            }
                            let rel = format!("{}/{}.{cs:016x}.{}.m7m", cc.level, cc.token(), kind.name());
                            mesh(&rel, cc, kind, cs)?;
                            seen.insert(rel);
                            counts[4 + j] += 1;
                        }
                    }
                }
            }
        }
    }
    // The pictures from above (`m7_scene::topview`): each list beside a directory read, and
    // every picture it names there, of its cell and under its checksum.
    let mut pictures = 0usize;
    for name in lists {
        use m7_scene::topview::{TopList, TopPicture};
        let rel = format!("{DIR_LEVEL}/{name}");
        let list = TopList::from_bytes(&read(&rel)?).map_err(|e| format!("{rel}: {e}"))?;
        if TopList::path(list.cell) != rel || !seen.contains(&format!("{DIR_LEVEL}/{}.m7t", list.cell.token())) {
            return Err(format!("{rel}: not the list of a directory here"));
        }
        for (c, sum) in list.pictures {
            let rel = TopPicture::path(c, sum);
            let b = read(&rel)?;
            let p = TopPicture::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?;
            if p.cell != c || TopPicture::checksum(&b) != sum {
                return Err(format!("{rel}: not the picture listed"));
            }
            seen.insert(rel);
            pictures += 1;
        }
    }
    // Nothing unlisted.
    for level in [FAR_LEVEL, MID_LEVEL, world::TILE_LEVEL, CHUNK_LEVEL] {
        for e in std::fs::read_dir(base.join(level.to_string())).into_iter().flatten().flatten() {
            let rel = format!("{level}/{}", e.file_name().to_string_lossy());
            if !seen.contains(&rel) {
                return Err(format!("{rel}: there, but no parent lists it"));
            }
        }
    }
    Ok(format!("{} directories, {} far, {} mid, {} tiles, {} chunks at low and {} at full geometry, {pictures} pictures from above, each where its parent lists it, nothing unlisted", counts[0], counts[1], counts[2], counts[3], counts[4], counts[5]))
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

    /// A builder's copy.
    fn copy(b: &MeshBuilder) -> MeshBuilder {
        MeshBuilder { pos: b.pos.clone(), nor: b.nor.clone(), col: b.col.clone(), colour: b.colour }
    }

    /// Plan area of a builder's triangles.
    fn plan(b: &MeshBuilder) -> f64 {
        (0..b.pos.len() / 3).map(|t| area(&std::array::from_fn::<V, 3, _>(|q| { let p = b.pos[3 * t + q]; [p[0] as f64, 0.0, p[2] as f64, 0.0, 0.0, 0.0, 0.0] }))).sum()
    }

    #[test]
    fn the_picture_is_the_game_s_partitioned() {
        // For square chunks of the Busa area, at both geometries: every triangle the game
        // builds for the chunk is in the split build, once (the ground's before clipping,
        // the records drawn), and the clipped ground covers what the game's did (plan area)
        // with every piece inside its cell.
        let Some((road, f, face)) = busa_area() else {
            eprintln!("world-busa.m7scene not in $M7_SCENES: skipped");
            return;
        };
        let key = |p: [f32; 3], c: [f32; 4]| (p.map(f32::to_bits), c.map(f32::to_bits));
        for low in [true, false] {
            // (this thread only: other tests share the process)
            road_view::LOW_HERE.with(|c| c.set(low));
            let sh = road_view::shared(&road.terrain, &road.scene);
            let (mut tris, mut ground_area, mut records) = (0usize, 0.0f64, (0usize, 0usize));
            for n in 0..24i32 {
                let k = (-8 + (n % 6) * 3, -9 + (n / 6) * 5);
                let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
                let game = road_view::chunk_tiles(road, &sh, k, Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]));
                let mut want: Vec<_> = game.into_layers().flat_map(|((_, _, l), b)| (0..b.pos.len()).map(move |v| (l, key(b.pos[v], b.col[v]))).collect::<Vec<_>>()).collect();
                let mut split = road_view::chunk_tiles(road, &sh, k, Tiles::split([x0, x0 + CHUNK, z0, z0 + CHUNK], Split { frame: *f, face: *face, level: CHUNK_LEVEL }));
                let mut ground = split.take_ground();
                let grids = split.take_grids();
                let calls = split.take_calls();
                records.0 += grids.iter().map(|g| g.tris.len()).sum::<usize>();
                records.1 += calls.values().map(|v| v.len()).sum::<usize>();
                // (the records drawn: grid triangles into the ground, calls into their layer)
                let mut gb = MeshBuilder::new();
                for g in &grids {
                    g.draw(&mut gb);
                }
                let gb_area = plan(&gb);
                let g0 = ground.entry(0).or_insert_with(MeshBuilder::new);
                g0.pos.extend(gb.pos);
                g0.nor.extend(gb.nor);
                g0.col.extend(gb.col);
                let mut drawn: BTreeMap<u8, MeshBuilder> = BTreeMap::new();
                for ((_, _, layer), cs) in &calls {
                    for c in cs {
                        c.draw(drawn.entry(*layer).or_insert_with(MeshBuilder::new));
                    }
                }
                let mut got: Vec<_> = split.into_layers().flat_map(|((_, _, l), b)| (0..b.pos.len()).map(move |v| (l, key(b.pos[v], b.col[v]))).collect::<Vec<_>>()).collect();
                got.extend(ground.iter().chain(drawn.iter()).flat_map(|(&l, b)| (0..b.pos.len()).map(move |v| (l, key(b.pos[v], b.col[v])))));
                want.sort();
                got.sort();
                assert_eq!(want.len(), got.len(), "chunk {k:?}");
                assert!(want == got, "chunk {k:?}: the split build's triangles are not the game's");
                tris += want.len() / 3;
                // The ground clipped: same plan area, every piece inside its cell.
                let a0: f64 = ground.values().map(plan).sum();
                assert!(gb_area <= a0);
                let pieces = chunk_pieces(road, &sh, k, f, *face);
                let mut a1 = 0.0;
                for ((i, j), co) in &pieces {
                    let c = Cell { face: *face, level: CHUNK_LEVEL, i: *i, j: *j };
                    let mut check = |b: &MeshBuilder| {
                        for t in 0..b.pos.len() / 3 {
                            let tri: [V; 3] = std::array::from_fn(|q| { let p = b.pos[3 * t + q]; [p[0] as f64, 0.0, p[2] as f64, 0.0, 0.0, 0.0, 0.0] });
                            // (skirts and walls of layer 0 are vertical: no plan area)
                            a1 += area(&tri);
                            let cen = [(tri[0][0] + tri[1][0] + tri[2][0]) / 3.0, (tri[0][2] + tri[1][2] + tri[2][2]) / 3.0];
                            if area(&tri) > 1e-3 {
                                assert_eq!(f.cell(cen[0], cen[1], CHUNK_LEVEL), c, "a ground piece outside its cell");
                            }
                        }
                    };
                    for (l, b) in &co.layers {
                        if ground.contains_key(l) && (*l == 0 || *l == road_view::LAYER_WATER) {
                            check(b);
                        }
                    }
                    let mut gb = MeshBuilder::new();
                    for g in &co.grids {
                        g.draw(&mut gb);
                    }
                    check(&gb);
                }
                // (layer 0 holds the pieces' own skirts too: vertical, no plan area; the
                // f32 rounding of clipped points leaves a trace)
                assert!((a1 - a0).abs() < 1e-6 * a0.max(1.0) + 0.05, "chunk {k:?}: ground {a0} m2 clipped to {a1} m2");
                ground_area += a0;
            }
            eprintln!(
                "{} geometry: {tris} triangles of 24 chunks the same ({} as grid records, {} drawing calls); {:.2} km2 of ground clipped to cells",
                if low { "low" } else { "full" },
                records.0,
                records.1,
                ground_area / 1e6
            );
        }
        road_view::LOW_HERE.with(|c| c.set(false));
    }

    #[test]
    fn objects_draw_what_the_bake_had() {
        // Cells of square chunks of the Busa, at both geometries: the object written with
        // its records, read back and drawn (`expand`, as the game reads it) holds the same
        // triangles as the object with every record drawn at bake time, to the bit.
        let Some((road, f, face)) = busa_area() else {
            eprintln!("world-busa.m7scene not in $M7_SCENES: skipped");
            return;
        };
        let tri_keys = |o: &MeshObject| {
            let mut v: Vec<(u8, [u32; 9], [i16; 3], [[u8; 4]; 3])> = o
                .parts
                .iter()
                .flat_map(|p| (0..p.nor.len()).map(move |t| (p.group, std::array::from_fn(|q| p.pos[3 * t + q / 3][q % 3].to_bits()), p.nor[t], [p.col[3 * t], p.col[3 * t + 1], p.col[3 * t + 2]])))
                .collect();
            v.sort();
            v
        };
        for low in [true, false] {
            road_view::LOW_HERE.with(|c| c.set(low));
            let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
            let sh = road_view::shared(&road.terrain, &road.scene);
            let (mut cells, mut tris, mut bytes) = (0, 0, (0usize, 0usize));
            for n in 0..6i32 {
                let k = (-5 + n * 2, -3 + n);
                for ((i, j), co) in chunk_pieces(road, &sh, k, f, *face) {
                    let cell = Cell { face: *face, level: CHUNK_LEVEL, i, j };
                    // (every record drawn now, as the bake stored them before)
                    let mut raw = CellOut { layers: co.layers.iter().map(|(l, b)| (*l, copy(b))).collect(), ..Default::default() };
                    for g in &co.grids {
                        g.draw(raw.layers.entry(0).or_insert_with(MeshBuilder::new));
                    }
                    for (l, c) in &co.calls {
                        c.draw(raw.layers.entry(*l).or_insert_with(MeshBuilder::new));
                    }
                    let want = object(f, cell, kind, raw);
                    let o = object(f, cell, kind, co);
                    let b = o.to_bytes();
                    let mut back = MeshObject::from_bytes(&b).unwrap();
                    assert_eq!(back, o);
                    assert_eq!(expand(&mut back), 0);
                    let (a, c) = (tri_keys(&want), tri_keys(&back));
                    assert_eq!(a.len(), c.len(), "cell {cell}");
                    assert!(a == c, "cell {cell}: drawn from its records, not the triangles the bake had");
                    cells += 1;
                    tris += a.len();
                    bytes.0 += want.to_bytes().len();
                    bytes.1 += b.len();
                }
            }
            eprintln!("{} geometry: {cells} cells, {tris} triangles the same; objects {:.2} MB with records, {:.2} MB as triangles", kind.name(), bytes.1 as f64 / 1e6, bytes.0 as f64 / 1e6);
        }
        road_view::LOW_HERE.with(|c| c.set(false));
    }

    #[test]
    fn distant_patches_cover_their_cells_and_meet() {
        // Mid patches (64 m lattice) of chunk cells and far patches (256 m) of mid cells on
        // the Busa (no sea: every cell is covered): the ground's plan area is the cell's,
        // and two neighbours have the same points on their shared edge, to the bit.
        let Some((road, f, _)) = busa_area() else {
            eprintln!("world-busa.m7scene not in $M7_SCENES: skipped");
            return;
        };
        for (cell, level) in [(MID_CELL, CHUNK_LEVEL), (FAR_CELL, MID_LEVEL)] {
            let land = Land { road, cell };
            let a = f.cell(150.0, -80.0, level);
            let b = a.neighbours()[4].unwrap();
            let edge_points = |c: Cell| {
                let mut m = MeshBuilder::new();
                land.patch(f, c, &mut m);
                let flat: Vec<[V; 3]> = (0..m.pos.len() / 3)
                    .map(|t| std::array::from_fn(|q| { let p = m.pos[3 * t + q]; [p[0] as f64, p[1] as f64, p[2] as f64, 0.0, 0.0, 0.0, 0.0] }))
                    .filter(|t: &[V; 3]| area(t) > 1e-6)
                    .collect();
                let k = f.corners(c);
                let poly: Vec<V> = k.iter().map(|p| [p[0], 0.0, p[1], 0.0, 0.0, 0.0, 0.0]).collect();
                let got: f64 = flat.iter().map(|t| area(t)).sum();
                assert!((got - area(&poly)).abs() < 1e-6 * area(&poly) + 0.05, "{c}: ground {got} m2, cell {} m2", area(&poly));
                // (the points on a's (s1) edge, which is b's (s0) edge)
                let (p, q) = if c == a { (k[1], k[2]) } else { (k[0], k[3]) };
                let len = (q[0] - p[0]).hypot(q[1] - p[1]);
                let mut on: Vec<[u32; 3]> = flat.iter().flatten().filter(|v| (side(p, q, v[0], v[2]) / len).abs() < 1e-3).map(|v| [(v[0] as f32).to_bits(), (v[1] as f32).to_bits(), (v[2] as f32).to_bits()]).collect();
                on.sort();
                on.dedup();
                on
            };
            let (ea, eb) = (edge_points(a), edge_points(b));
            assert!(ea.len() >= 3, "{}", ea.len());
            assert_eq!(ea, eb, "lattice {cell} m: the two patches part along their edge");
        }
    }

    #[test]
    fn children_are_listed_row_by_row() {
        let c = Cell { face: 2, level: 11, i: 36, j: 774 };
        let mut sums = BTreeMap::new();
        sums.insert((36 * 4 + 1, 774 * 4), 7u64);
        sums.insert((36 * 4, 774 * 4 + 2), 9u64);
        let k = kids_of(c, 2, &sums);
        assert_eq!(k.len(), 16);
        assert_eq!((k[1], k[8]), (7, 9));
        assert_eq!(k.iter().filter(|&&v| v != 0).count(), 2);
        assert_eq!(parents([c.child(1, 0, 2), c.child(3, 3, 2), c].into_iter(), 11), vec![c]);
    }

    /// What reading a chunk costs the game, per chunk of a baked world (`$M7_WORLD`): the
    /// object read from its bytes and its records drawn (`expand`), as `world_view`'s
    /// readers do, on one thread. Printed, not checked: run it on the machine in question.
    #[test]
    #[ignore]
    fn chunk_read_cost() {
        let Some(dir) = std::env::var_os("M7_WORLD") else {
            eprintln!("M7_WORLD not set: skipped");
            return;
        };
        let d = std::path::Path::new(&dir).join("f1").join(CHUNK_LEVEL.to_string());
        for kind in ["low", "full"] {
            let mut ms = Vec::new();
            let mut tris = Vec::new();
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if !name.ends_with(&format!(".{kind}.m7m")) {
                    continue;
                }
                let b = std::fs::read(e.path()).unwrap();
                let t0 = std::time::Instant::now();
                let mut o = MeshObject::from_bytes(&b).unwrap();
                expand(&mut o);
                ms.push(t0.elapsed().as_secs_f64() * 1e3);
                tris.push(o.triangles());
            }
            ms.sort_by(f64::total_cmp);
            tris.sort();
            let n = ms.len();
            eprintln!(
                "{kind}: {n} chunks; read and drawn in {:.2} / {:.2} / {:.2} ms (median / 95th centile / largest), {:.0} s in all; {} / {} triangles (median / largest)",
                ms[n / 2],
                ms[n * 95 / 100],
                ms[n - 1],
                ms.iter().sum::<f64>() / 1e3,
                tris[n / 2],
                tris[n - 1]
            );
        }
    }
}
