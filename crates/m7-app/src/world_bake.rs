//! The world scene's picture, cell by cell
//! (docs/superpowers/specs/2026-12-19-world-scene-design.md, 7): what the game builds of a
//! scene brick as it reads it (`world_bricks`), and the bricks' writer of its coarse cells.
//!
//! The game's own chunk builder (`road_view::chunk_tiles`) runs square chunk by square
//! chunk. In its split mode (`road_view::Tiles::split`) everything drawn goes whole to the
//! S2 cell of level `CHUNK_LEVEL` holding its anchor (the point the game already keeps it
//! by), and the ground's own triangles (the terrain mesh and the shallow-water band) are
//! clipped to the cells they cross (`chunk_pieces`). A skirt hangs `SKIRT_DEPTH` under every
//! edge of a cell's ground, for the seam with a coarser object shown beside it. A cell is a
//! picture object (`m7_scene::meshfile`, `cell_object`); the distant view's cells are
//! patches of ground on a coarser lattice (`distant_object`).
//!
//! What the picture holds is what the game draws of the scene, partitioned: no triangle is
//! left out or made twice (`tests` below), the ground's triangles split along the cells'
//! edges at the same points from both sides.

use crate::meshes::MeshBuilder;
use crate::road_view::{self, Call, GridPiece, Split, Tiles, CHUNK};
use crate::scene::RoadScene;
use m7_scene::meshfile::{self, Kind, MeshObject, Part};
use m7_scene::s2cell::Cell;
use m7_scene::s2frame::S2Frame;
use std::collections::BTreeMap;
#[cfg(test)]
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
        let [x, z] = crate::meshes::to_f32(v[0], v[2]);
        b.pos.push([x, v[1] as f32, z]);
        b.nor.push(nor);
        b.col.push([v[3] as f32, v[4] as f32, v[5] as f32, v[6] as f32]);
    }
}

/// What one square chunk gives a cell: its triangles by layer, its terrain pieces' grid
/// triangles wholly inside it (`GridPiece`, each with only those) and its drawing calls
/// (`Call`, with their layer).
#[derive(Default)]
pub(crate) struct CellOut {
    layers: BTreeMap<u8, MeshBuilder>,
    grids: Vec<GridPiece>,
    calls: Vec<(u8, Call)>,
}

impl CellOut {
    pub(crate) fn merge(&mut self, o: CellOut) {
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

pub(crate) type Pieces = BTreeMap<(u32, u32), CellOut>;

/// A triangle (world corners and sRGB colours) clipped to the cells of `level` it crosses (its
/// corners' cells and their neighbours), a fan in each, into `layer`.
fn clip_into(out: &mut Pieces, outlines: &mut BTreeMap<(u32, u32), Outline>, f: &S2Frame, level: u8, layer: u8, v: [V; 3], nor: [f32; 3]) {
    let cells: Vec<Cell> = v.iter().map(|q| f.cell(q[0], q[2], level)).collect();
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
            [crate::meshes::wx(p[0]), p[1] as f64, crate::meshes::wz(p[2]), c[0] as f64, c[1] as f64, c[2] as f64, c[3] as f64]
        });
        (v, b.nor[3 * t])
    })
}

/// Build square chunk `key` in split mode: what goes to each cell of `level`, the ground clipped to
/// the cells (a terrain piece's grid triangles wholly inside one cell kept as its record).
pub(crate) fn chunk_pieces(road: &RoadScene, sh: &road_view::Shared, key: (i32, i32), f: &S2Frame, face: u8, level: u8) -> Pieces {
    let (x0, z0) = (key.0 as f64 * CHUNK, key.1 as f64 * CHUNK);
    let mut tiles = road_view::chunk_tiles(road, sh, key, Tiles::split([x0, x0 + CHUNK, z0, z0 + CHUNK], Split { frame: *f, face, level }));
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
            clip_into(&mut out, &mut outlines, f, level, layer, v, nor);
        }
    }
    // Grid triangles: wholly in one cell, kept in that cell's copy of the piece; across an
    // edge, drawn and clipped as the rest of the ground.
    for g in grids {
        let mut by_cell: BTreeMap<(u32, u32), Vec<(u32, [f32; 4])>> = BTreeMap::new();
        let mut one = MeshBuilder::new();
        for &(idx, col) in &g.tris {
            let cs = g.corners(idx).map(|p| f.cell(crate::meshes::wx(p.x), crate::meshes::wz(p.z), level));
            if cs[1] == cs[0] && cs[2] == cs[0] {
                by_cell.entry((cs[0].i, cs[0].j)).or_default().push((idx, col));
                continue;
            }
            one.pos.clear();
            one.nor.clear();
            one.col.clear();
            g.draw_one(&mut one, idx, col);
            for (v, nor) in tris_of(&one) {
                clip_into(&mut out, &mut outlines, f, level, 0, v, nor);
            }
        }
        // (the skirts go whole with the piece's middle, as the terrain mesh anchors them)
        let mid = f.cell(g.ax + 0.5 * road_view::PIECE, g.az + 0.5 * road_view::PIECE, level);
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
/// triangles have an edge on it, `SKIRT_DEPTH` down, facing out; from the ground beside it where
/// `beside` an edge that is lower; `foot` is how far down it may reach under an edge
/// (`road_view::strip_foot`: a tunnel's roof).
fn skirts(ground: &MeshBuilder, o: &Outline, beside: impl Fn(bevy::math::Vec3, bevy::math::Vec3) -> f32, foot: impl Fn(bevy::math::Vec3, bevy::math::Vec3) -> f32, b: &mut MeshBuilder) {
    let n = ground.pos.len() / 3;
    for t in 0..n {
        for k in 0..3 {
            let (a, c) = (ground.pos[3 * t + k], ground.pos[3 * t + (k + 1) % 3]);
            for e in 0..4 {
                let (p, q, _) = o.edge(e);
                let len = (q[0] - p[0]).hypot(q[1] - p[1]);
                let on = |v: [f32; 3]| (side(p, q, crate::meshes::wx(v[0]), crate::meshes::wz(v[2])) / len).abs() < 1e-3;
                if on(a) && on(c) && (a[0] - c[0]).hypot(a[2] - c[2]) > 1e-4 {
                    use bevy::math::Vec3;
                    let (va, vc) = (Vec3::from(a), Vec3::from(c));
                    let foot = foot(va, vc);
                    if foot >= va.y.max(vc.y) {
                        break;
                    }
                    let low = beside(va, vc);
                    let down = |v: Vec3| Vec3::new(v.x, (v.y.min(low) - SKIRT_DEPTH as f32).max(foot.min(v.y)), v.z);
                    let (va2, vc2) = (down(va), down(vc));
                    // (facing away from the cell's middle)
                    let mid = crate::meshes::to_f32(0.5 * (o.k[0][0] + o.k[2][0]), 0.5 * (o.k[0][1] + o.k[2][1]));
                    let mid = Vec3::new(mid[0], 0.0, mid[1]);
                    let out = (va + vc) * 0.5 - mid;
                    // (an end at the foot has no depth: the other end's then)
                    let low = if vc2 != vc { vc2 } else { va2 };
                    let mut nrm = (vc - va).cross(low - va).normalize_or_zero();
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
    let off = crate::meshes::to_f32(reference[0], reference[2]);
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
pub fn expand(o: &mut MeshObject, origin: [f64; 2]) -> usize {
    let low = o.kind == Kind::ChunkLow;
    let mut unknown = 0;
    let grids = std::mem::take(&mut o.grids);
    let calls = std::mem::take(&mut o.calls);
    // (drawn from the origin its object was built from, `build_origin`: the same bits)
    crate::meshes::with_origin(origin, || road_view::with_low(low, || {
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
    }));
    unknown
}

/// Whether `f` is a level-5 cell's frame, the scene bricks' own.
pub fn in_cell_frame(f: &S2Frame) -> bool {
    S2Frame::of(&m7_scene::geo::Tangent::of_cell(Cell::of_xyz(f.p0, m7_scene::geo::FRAME_LEVEL))) == *f
}

/// Where the pictures of cell `c` are built from (`meshes::with_origin`). In a level-5
/// cell's frame, up to about 200 km from its centre, the corner of its brick on the 250 m
/// squares (of `c` itself above the bricks' level): every f32 number of the picture is
/// measured from within a few km, under half a millimetre a step wherever the brick lies,
/// and a cell's picture is the same whichever area or brick builds it. In any other frame
/// (a made-up scene of the tests), the frame's origin.
pub fn build_origin(f: &S2Frame, c: Cell) -> [f64; 2] {
    if !in_cell_frame(f) {
        return [0.0, 0.0];
    }
    let b = if c.level > crate::world_bricks::BRICK_LEVEL { c.parent(crate::world_bricks::BRICK_LEVEL) } else { c };
    let bb = f.bbox(b);
    [(bb[0] / CHUNK).floor() * CHUNK, (bb[2] / CHUNK).floor() * CHUNK]
}

/// A level-15 cell's object from what its square chunks gave it, with the skirt under its
/// ground (in the ground's layer: along the stretches of its outline where the ground's
/// triangles, clipped there, have an edge), and the triangles it stores; None when nothing
/// is drawn in it.
pub(crate) fn cell_object(f: &S2Frame, cell: Cell, kind: Kind, mut c: CellOut, t: &m7_scene::SceneTerrain, sh: &road_view::Shared) -> Option<(MeshObject, usize)> {
    if let Some(gb) = c.layers.get(&0) {
        let mut sk = MeshBuilder::new();
        skirts(gb, &Outline::new(f, cell), |_, _| f32::INFINITY, |a, c| road_view::strip_foot(t, sh, a, c), &mut sk);
        let g0 = c.layers.get_mut(&0).unwrap();
        g0.pos.extend(sk.pos);
        g0.nor.extend(sk.nor);
        g0.col.extend(sk.col);
    }
    let o = object(f, cell, kind, c);
    let stored = o.triangles() + o.grids.iter().map(|g| g.tris.len() + 2 * g.skirts.len()).sum::<usize>();
    (stored > 0 || !o.calls.is_empty()).then_some((o, stored))
}

#[cfg(test)]
/// A whole baked scene read as the game reads a road scene, with
/// its frame.
pub fn load_area(file: &std::path::Path) -> Result<(RoadScene, S2Frame, u8), String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let scene = m7_scene::Scene::from_bytes(&bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    let id = crate::scene::FileId::of_bytes(&bytes);
    drop(bytes);
    if scene.world.tile.is_some() {
        return Err(format!("{}: a tile, not a whole scene", file.display()));
    }
    let f = m7_scene::world::s2frame(&scene).ok_or(format!("{}: no frame in it", file.display()))?;
    let face = f.cell(0.0, 0.0, CHUNK_LEVEL).face;
    let terrain = Arc::new(m7_scene::SceneTerrain::new(&scene));
    Ok((RoadScene { scene: scene.into(), terrain, path: file.to_path_buf(), file: id }, f, face))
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
pub(crate) struct Land<'a> {
    pub(crate) road: &'a RoadScene,
    pub(crate) cell: f64,
    /// Whether the ground may have gaps: the coarse cells of scene bricks, baked over one
    /// another by several bakes (`world_bricks::coarse_over`), have no far field where no
    /// bake had one, and the panorama is drawn there. A whole area's has none.
    pub(crate) gaps: bool,
}

impl Land<'_> {
    fn height(&self, x: f64, z: f64) -> f64 {
        let t = self.road.terrain.as_ref();
        let g = t.grid();
        let pano = &self.road.scene.panorama;
        let in_grid = x >= g.x0 && x <= g.x_max() && z >= g.z0 && z <= g.z_max();
        if !self.gaps {
            return if in_grid || pano.is_empty() { g.sample(x, z) } else { pano.sample(x, z) };
        }
        // (between two areas' ground, where the far field has no data: the panorama, as
        // beyond them)
        let y = if in_grid || pano.is_empty() { g.sample(x, z) } else { f64::NAN };
        if y.is_nan() && !pano.is_empty() {
            pano.sample(x, z)
        } else {
            y
        }
    }
    /// (x, y, z) and the sRGB colour of node (i, k).
    fn node(&self, i: i64, k: i64) -> V {
        let c = self.cell;
        let (x, z) = (i as f64 * c, k as f64 * c);
        let y = self.height(x, z);
        let sx = (self.height(x + c, z) - self.height(x - c, z)) / (2.0 * c);
        let sz = (self.height(x, z + c) - self.height(x, z - c)) / (2.0 * c);
        // (at the rim of what is known, taken as level)
        let slope = if self.gaps && (sx + sz).is_nan() { 0.0 } else { sx.hypot(sz) as f32 };
        let g = self.road.terrain.grid();
        let cover = &self.road.scene.cover;
        let base = if x >= g.x0 && x <= g.x_max() && z >= g.z0 && z <= g.z_max() && !(self.gaps && g.sample(x, z).is_nan()) {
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
            crate::stream::far_base(x, z, y as f32, slope, c / 3.0)
        };
        let jit = 0.5 + 0.5 * (road_view::hash((x / 16.0).round() as i64, (z / 16.0).round() as i64) - 0.5);
        let col = road_view::hillside_detail(road_view::ground_colour(base, slope, y as f32, jit), base, slope, x, z, y as f32, f32::NAN);
        [x, y, z, col[0] as f64, col[1] as f64, col[2] as f64, col[3] as f64]
    }

    /// The lowest ground along an edge between two nodes, a quarter of the lattice's step to either
    /// side of it included: the ground beside the edge, drawn from nodes of its own, falls down a cliff
    /// that this lattice steps over.
    fn lowest(&self, a: bevy::math::Vec3, c: bevy::math::Vec3) -> f32 {
        let at = |v: bevy::math::Vec3| [crate::meshes::wx(v.x), crate::meshes::wz(v.z)];
        let (p, q, r) = (at(a), at(c), 0.25 * self.cell);
        let n = ((q[0] - p[0]).hypot(q[1] - p[1]) / r).ceil();
        let along = (0..=n as usize).map(|j| [0, 1].map(|k| p[k] + (q[k] - p[k]) * j as f64 / n));
        let round = [[0.0, 0.0], [r, 0.0], [-r, 0.0], [0.0, r], [0.0, -r]];
        along.flat_map(|p| round.map(|d| self.height(p[0] + d[0], p[1] + d[1]) as f32)).fold(f32::INFINITY, f32::min)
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
                // (no ground where nothing is known of it)
                if q.iter().any(|v| v[1].is_nan()) || has_sea && q.iter().all(|v| v[1] < sea + 0.2) {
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
        // (seen from afar only: it knows no tunnels)
        skirts(&ground, &o, |a, c| self.lowest(a, c), |_, _| f32::NEG_INFINITY, &mut sk);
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
    let p = t.map(|v| {
        let [x, z] = crate::meshes::to_f32(v[0], v[2]);
        bevy::math::Vec3::new(x, v[1] as f32, z)
    });
    let n = (p[1] - p[0]).cross(p[2] - p[0]);
    let (t, n) = if n.y < 0.0 { ([t[0], t[2], t[1]], -n) } else { (t, n) };
    push_tri(b, t, n.normalize_or_zero().into());
}

/// Triangles in world coordinates as a part of an object with reference point `r`.
fn part_of(b: &MeshBuilder, r: [f64; 3], part: &mut Part) {
    let off = crate::meshes::to_f32(r[0], r[2]);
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

/// The lakes' surfaces of `road` (`road_view::lake_quads`, in the sea's colour), built from
/// `origin` (`meshes::with_origin`).
pub(crate) fn lakes_from(road: &RoadScene, origin: [f64; 2]) -> MeshBuilder {
    crate::meshes::with_origin(origin, || {
        let mut b = MeshBuilder::new();
        b.colour = road_view::SEA;
        road_view::lake_quads(road, &mut b);
        b
    })
}

/// A distant object of cell `c` (mid or far): a patch of `land`'s ground per child of
/// `patch_level`, and for a far object the lakes' surfaces in it (`lakes`, built from the
/// cell's build origin, `build_origin`); `kids`, its children's checksums.
pub(crate) fn distant_object(land: &Land, f: &S2Frame, c: Cell, kind: Kind, patch_level: u8, lakes: Option<&MeshBuilder>, kids: Vec<u64>) -> MeshObject {
    crate::meshes::with_origin(build_origin(f, c), || distant_object_here(land, f, c, kind, patch_level, lakes, kids))
}

#[cfg(test)]
/// The water of brick `road` over cell `c` seen from above, as an object: its lakes'
/// surfaces (`lakes_from`) and, where the scene has a sea, the sea's level under the whole
/// cell (the land above it covers it, as in the game). From the brick alone.
pub(crate) fn waters_of(road: &RoadScene, f: &S2Frame, c: Cell) -> MeshObject {
    let (origin, r) = (build_origin(f, c), reference_of(f, c));
    let mut b = lakes_from(road, origin);
    crate::meshes::with_origin(origin, || {
        if road.scene.has_sea() {
            let (bb, y) = (f.bbox(c), road.scene.sea_level);
            let v = |x: f64, z: f64| road_view::v3(x, y, z);
            b.colour = road_view::SEA;
            b.quad(v(bb[0], bb[2]), v(bb[1], bb[2]), v(bb[1], bb[3]), v(bb[0], bb[3]), Some(road_view::v3(bb[0], y - 1.0e4, bb[2])));
        }
        let mut p = Part { group: LAKE_GROUP, ..Default::default() };
        part_of(&b, r, &mut p);
        MeshObject { cell: c, kind: Kind::Far, reference: r, parts: vec![p], grids: Vec::new(), calls: Vec::new(), kids: Vec::new() }
    })
}

#[cfg(test)]
/// The coarse ground of `road` over cell `c`, as the middle view draws it (`Land`): what is
/// seen where a brick has no fine ground.
pub(crate) fn coarse_ground_of(road: &RoadScene, f: &S2Frame, c: Cell) -> MeshObject {
    let land = Land { road, cell: MID_CELL, gaps: true };
    distant_object(&land, f, c, Kind::Mid, c.level, None, Vec::new())
}

fn distant_object_here(land: &Land, f: &S2Frame, c: Cell, kind: Kind, patch_level: u8, lakes: Option<&MeshBuilder>, kids: Vec<u64>) -> MeshObject {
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
                [crate::meshes::wx(p[0]), p[1] as f64, crate::meshes::wz(p[2]), q[0] as f64, q[1] as f64, q[2] as f64, q[3] as f64]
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
    MeshObject { cell: c, kind, reference: r, parts, grids: Vec::new(), calls: Vec::new(), kids }
}

/// The parents of `cells` at `level`, sorted.
pub(crate) fn parents(cells: impl Iterator<Item = Cell>, level: u8) -> Vec<Cell> {
    let mut v: Vec<Cell> = cells.map(|c| c.parent(level)).collect();
    v.sort();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meshes::{wx, wz};

    /// The baked Busa, if at hand (`$M7_SCENES/busa.m7scene`).
    fn busa_area() -> Option<&'static (RoadScene, S2Frame, u8)> {
        static A: std::sync::OnceLock<Option<(RoadScene, S2Frame, u8)>> = std::sync::OnceLock::new();
        A.get_or_init(|| {
            let dir = std::env::var("M7_SCENES").ok()?;
            load_area(&std::path::Path::new(&dir).join("busa.m7scene")).ok()
        })
        .as_ref()
    }

    /// The middle of the scene's 2 m ground [m] and the square chunk holding it: the tests
    /// below look round it (the scene lies far from its frame's origin).
    fn middle(road: &RoadScene) -> ([f64; 2], (i32, i32)) {
        let g = road.terrain.grid();
        let m = [0.5 * (g.x0 + g.x_max()), 0.5 * (g.z0 + g.z_max())];
        (m, ((m[0] / CHUNK).floor() as i32, (m[1] / CHUNK).floor() as i32))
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
        MeshBuilder { pos: b.pos.clone(), nor: b.nor.clone(), col: b.col.clone(), colour: b.colour, ..Default::default() }
    }

    /// Plan area of a builder's triangles.
    fn plan(b: &MeshBuilder) -> f64 {
        (0..b.pos.len() / 3).map(|t| area(&std::array::from_fn::<V, 3, _>(|q| { let p = b.pos[3 * t + q]; [p[0] as f64, 0.0, p[2] as f64, 0.0, 0.0, 0.0, 0.0] }))).sum()
    }

    #[test]
    fn the_picture_is_the_game_s_partitioned() {
        // For square chunks of the Busa area, at both geometries: every triangle the game
        // builds for the chunk is in the split build, once (the ground's before clipping,
        // the records drawn). At the low one a road's and a square's pieces across a border are
        // drawn in their finest (`Tiles::apart`), and the two builds have different borders,
        // the square's and the cells': here both are given both (`Tiles::with_borders`). And
        // the clipped ground covers what the game's did (plan area) with every piece inside
        // its cell.
        let Some((road, f, face)) = busa_area() else {
            eprintln!("busa.m7scene not in $M7_SCENES: skipped");
            return;
        };
        let key = |p: [f32; 3], c: [f32; 4]| (p.map(f32::to_bits), c.map(f32::to_bits));
        let (m, mid) = middle(road);
        // (measured from a brick's corner, as the game's pictures are: `build_origin`)
        let _back = crate::meshes::origin_from(build_origin(f, f.cell(m[0], m[1], CHUNK_LEVEL)));
        for low in [true, false] {
            // (this thread only: other tests share the process)
            road_view::LOW_HERE.with(|c| c.set(low));
            let sh = road_view::shared(&road.terrain, &road.scene);
            let (mut tris, mut ground_area, mut records) = (0usize, 0.0f64, (0usize, 0usize));
            for n in 0..24i32 {
                let k = (mid.0 - 8 + (n % 6) * 3, mid.1 - 9 + (n / 6) * 5);
                let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
                let game = road_view::chunk_tiles(road, &sh, k, Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]).with_borders(f, CHUNK_LEVEL));
                let want: Vec<_> = game.into_layers().flat_map(|((_, _, l), b)| (0..b.pos.len()).map(move |v| (l, key(b.pos[v], b.col[v]))).collect::<Vec<_>>()).collect();
                let mut split = road_view::chunk_tiles(road, &sh, k, Tiles::split([x0, x0 + CHUNK, z0, z0 + CHUNK], Split { frame: *f, face: *face, level: CHUNK_LEVEL }).with_borders(f, CHUNK_LEVEL));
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
                tris += want.len() / 3;
                // (triangle by triangle: its layer and its corners' places and colours, bit for bit)
                let sorted = |v: &[(u8, ([u32; 3], [u32; 4]))]| {
                    let mut t: Vec<_> = v.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
                    t.sort();
                    t
                };
                assert_eq!(want.len(), got.len(), "chunk {k:?}, low {low}");
                assert!(sorted(&want) == sorted(&got), "chunk {k:?}, low {low}: the split build's triangles are not the game's");
                // The ground clipped: same plan area, every piece inside its cell.
                let a0: f64 = ground.values().map(plan).sum();
                assert!(gb_area <= a0);
                let pieces = chunk_pieces(road, &sh, k, f, *face, CHUNK_LEVEL);
                let mut a1 = 0.0;
                for ((i, j), co) in &pieces {
                    let c = Cell { face: *face, level: CHUNK_LEVEL, i: *i, j: *j };
                    let mut check = |b: &MeshBuilder| {
                        for t in 0..b.pos.len() / 3 {
                            let tri: [V; 3] = std::array::from_fn(|q| { let p = b.pos[3 * t + q]; [wx(p[0]), 0.0, wz(p[2]), 0.0, 0.0, 0.0, 0.0] });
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

    /// The pieces drawn finer because they lie across a border (`Tiles::apart`) leave no hole
    /// and lie on nothing drawn already. For the same chunks at the low geometry, with the
    /// cells' borders and without: only roads' and squares' surfaces change, none of the new
    /// pieces is there twice, and over every point of what changed lie as many surfaces as
    /// with the coarse pieces or with the full geometry's (the two outlines differ by a
    /// chord on a bend and by part of a lattice cell at a square's edge: a point only one of
    /// them covers may go either way, and the open ground past them is left out).
    #[test]
    fn finer_pieces_at_a_border_cover_the_same_ground() {
        const STEP: f64 = 0.25; // between the points looked at [m]: half a square's lattice cell
        const EDGE: f64 = 0.005; // a point so near a triangle's edge is left out [m]
        const BIN: f64 = 4.0;
        let Some((road, f, _)) = busa_area() else {
            eprintln!("busa.m7scene not in $M7_SCENES: skipped");
            return;
        };
        let surfaces = [1, crate::junction_view::LAYER_JUNCTION, road_view::LAYER_SETTS];
        type Tri = (u8, [[u32; 3]; 3], [[u32; 4]; 3]);
        let tris = |t: Tiles| {
            let mut v: Vec<Tri> = Vec::new();
            for ((_, _, l), b) in t.into_layers() {
                v.extend((0..b.pos.len() / 3).map(|t| (l, std::array::from_fn(|q| b.pos[3 * t + q].map(f32::to_bits)), std::array::from_fn(|q| b.col[3 * t + q].map(f32::to_bits)))));
            }
            v.sort();
            v
        };
        // (a road's skirt is no surface: it goes down under the ground, left out beside another
        // road's formation)
        let skirt = road_view::FORMATION_SKIRT.map(f32::to_bits);
        // (a triangle's corners in plan, the scene's metres)
        let flat = |t: &Tri| t.1.map(|p| [wx(f32::from_bits(p[0])), wz(f32::from_bits(p[2]))]);
        let bin = |x: f64, z: f64| ((x / BIN).floor() as i64, (z / BIN).floor() as i64);
        let bbox = |t: &[[f64; 2]; 3]| {
            let (lo, hi) = (|k: usize| t.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min), |k: usize| t.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max));
            [lo(0), hi(0), lo(1), hi(1)]
        };
        let binned = |v: &[Tri]| {
            let mut m: BTreeMap<(i64, i64), Vec<[[f64; 2]; 3]>> = BTreeMap::new();
            for t in v.iter().filter(|t| surfaces.contains(&t.0) && t.2[0] != skirt).map(flat) {
                let b = bbox(&t);
                let (p, q) = (bin(b[0], b[2]), bin(b[1], b[3]));
                for i in p.0..=q.0 {
                    for j in p.1..=q.1 {
                        m.entry((i, j)).or_default().push(t);
                    }
                }
            }
            m
        };
        // How deep in the triangle the point lies [m]; negative outside. A triangle seen from
        // its edge (a kerb's face) has no inside.
        let depth = |t: &[[f64; 2]; 3], p: [f64; 2]| {
            let twice = (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0]);
            if twice.abs() < 1e-6 {
                return f64::NEG_INFINITY;
            }
            (0..3)
                .map(|e| {
                    let (a, b) = (t[e], t[(e + 1) % 3]);
                    let d = [b[0] - a[0], b[1] - a[1]];
                    twice.signum() * (d[0] * (p[1] - a[1]) - d[1] * (p[0] - a[0])) / d[0].hypot(d[1])
                })
                .fold(f64::INFINITY, f64::min)
        };
        // How many surfaces lie over the point; none told when it is on the edge of one.
        let over = |m: &BTreeMap<(i64, i64), Vec<[[f64; 2]; 3]>>, p: [f64; 2]| {
            let mut n = 0;
            for t in m.get(&bin(p[0], p[1])).into_iter().flatten() {
                match depth(t, p) {
                    d if d.abs() < EDGE => return None,
                    d => n += (d > 0.0) as usize,
                }
            }
            Some(n)
        };
        let (m, mid) = middle(road);
        let _back = crate::meshes::origin_from(build_origin(f, f.cell(m[0], m[1], CHUNK_LEVEL)));
        let shared = [true, false].map(|low| {
            road_view::LOW_HERE.with(|c| c.set(low));
            road_view::shared(&road.terrain, &road.scene)
        });
        let (mut changed, mut looked, mut open) = (BTreeMap::<u8, usize>::new(), 0, 0);
        let (mut twice, mut wrong) = (Vec::new(), Vec::new());
        for n in 0..24i32 {
            let k = (mid.0 - 8 + (n % 6) * 3, mid.1 - 9 + (n / 6) * 5);
            let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
            let build = |low: bool, borders: bool| {
                road_view::LOW_HERE.with(|c| c.set(low));
                let t = Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]);
                tris(road_view::chunk_tiles(road, &shared[!low as usize], k, if borders { t.with_borders(f, CHUNK_LEVEL) } else { t }))
            };
            let (coarse, finer, full) = (build(true, false), build(true, true), build(false, false));
            let only = |x: &[Tri], y: &[Tri]| x.iter().filter(|t| y.binary_search(t).is_err()).copied().collect::<Vec<Tri>>();
            let (gone, new) = (only(&coarse, &finer), only(&finer, &coarse));
            twice.extend(new.windows(2).filter(|w| w[0] == w[1]).map(|w| (k, w[0].0, flat(&w[0]))));
            let maps = [&coarse, &finer, &full].map(|v| binned(v));
            let mut seen = std::collections::BTreeSet::new();
            for t in gone.iter().chain(&new) {
                *changed.entry(t.0).or_default() += 1;
                let b = bbox(&flat(t));
                for i in (b[0] / STEP).floor() as i64..=(b[1] / STEP).ceil() as i64 {
                    for j in (b[2] / STEP).floor() as i64..=(b[3] / STEP).ceil() as i64 {
                        // (off the lattice's own lines)
                        let p = [(i as f64 + 0.37) * STEP, (j as f64 + 0.41) * STEP];
                        if depth(&flat(t), p) <= 0.0 || !seen.insert((i, j)) {
                            continue;
                        }
                        let [Some(c), Some(g), Some(u)] = [0, 1, 2].map(|q| over(&maps[q], p)) else { continue };
                        // (open ground, past the last verge: the outlines end about there)
                        if matches!(road.terrain.surface(p[0], p[1]).0, m7_scene::terrain::Surface::Ground(_)) {
                            open += 1;
                            continue;
                        }
                        looked += 1;
                        if g < c.min(u) || g > c.max(u) {
                            wrong.push((k, p, c, g, u));
                        }
                    }
                }
            }
        }
        road_view::LOW_HERE.with(|c| c.set(false));
        eprintln!("drawn finer across the borders: {changed:?} triangles by layer, {looked} points looked at, {open} on open ground left out, {} wrong, {} twice", wrong.len(), twice.len());
        // (each of the three is drawn finer somewhere, and nothing else changes)
        assert!(changed.len() == surfaces.len() && changed.keys().all(|l| surfaces.contains(l)), "{changed:?}");
        assert!(twice.is_empty(), "drawn twice: {:?}", &twice[..twice.len().min(10)]);
        assert!(wrong.is_empty(), "(chunk, point, surfaces: coarse, finer, full): {:?}", &wrong[..wrong.len().min(20)]);
    }

    #[test]
    fn objects_draw_what_the_bake_had() {
        // Cells of square chunks of the Busa, at both geometries: the object written with
        // its records, read back and drawn (`expand`, as the game reads it) holds the same
        // triangles as the object with every record drawn at bake time, to the bit.
        let Some((road, f, face)) = busa_area() else {
            eprintln!("busa.m7scene not in $M7_SCENES: skipped");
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
        let (m, mid) = middle(road);
        let origin = build_origin(f, f.cell(m[0], m[1], CHUNK_LEVEL));
        let _back = crate::meshes::origin_from(origin);
        for low in [true, false] {
            road_view::LOW_HERE.with(|c| c.set(low));
            let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
            let sh = road_view::shared(&road.terrain, &road.scene);
            let (mut cells, mut tris, mut bytes) = (0, 0, (0usize, 0usize));
            for n in 0..6i32 {
                let k = (mid.0 - 5 + n * 2, mid.1 - 3 + n);
                for ((i, j), co) in chunk_pieces(road, &sh, k, f, *face, CHUNK_LEVEL) {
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
                    assert_eq!(expand(&mut back, origin), 0);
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
            eprintln!("busa.m7scene not in $M7_SCENES: skipped");
            return;
        };
        let (m, _) = middle(road);
        for (cell, level) in [(MID_CELL, CHUNK_LEVEL), (FAR_CELL, MID_LEVEL)] {
            let land = Land { road, cell, gaps: false };
            let a = f.cell(m[0] + 150.0, m[1] - 80.0, level);
            let b = a.neighbours()[4].unwrap();
            // (both from one origin, so that equal points are equal bits)
            let _back = crate::meshes::origin_from(build_origin(f, a));
            let edge_points = |c: Cell| {
                let mut m = MeshBuilder::new();
                land.patch(f, c, &mut m);
                let flat: Vec<[V; 3]> = (0..m.pos.len() / 3)
                    .map(|t| std::array::from_fn(|q| { let p = m.pos[3 * t + q]; [wx(p[0]), p[1] as f64, wz(p[2]), 0.0, 0.0, 0.0, 0.0] }))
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

    /// At a cliff between two nodes of a distant ground its edge stands over the ground beside it, which
    /// is drawn there from its own nodes: the skirt under it reaches that ground, so no sky shows between.
    #[test]
    fn a_distant_edge_reaches_the_foot_of_a_cliff() {
        let (t, at) = (m7_scene::geo::Tangent::cells(37.98, 14.23), [1000.0, 700.0]);
        let (mut road, _, f) = crate::world_bricks::tests::made_up_area(t, at, 1200.0, false, (at, [1.0, 0.0], 100.0));
        // (150 m down in 16 m, 20 m past a node)
        let edge = (at[0] / MID_CELL).round() * MID_CELL + 20.0;
        let cliff = |x: f64| 300.0 - 150.0 * ((x - edge) / 16.0).clamp(0.0, 1.0);
        let scene = Arc::get_mut(&mut road.scene).unwrap();
        let g = &mut scene.grid;
        let far = &mut g.far;
        for n in 0..far.h.len() {
            far.h[n] = cliff(far.x0 + (n % far.nx) as f64 * far.cell) as f32;
        }
        let (x0, z0, nx, nz) = (g.fine.x0, g.fine.z0, g.fine.nx, g.fine.nz);
        g.fine = m7_scene::lattice::Lattice::new(x0, z0, 2.0, nx, nz, m7_scene::format::GRID_TILE);
        road.terrain = Arc::new(m7_scene::SceneTerrain::new(&road.scene));
        let land = Land { road: &road, cell: MID_CELL, gaps: true };
        let c = f.cell(edge, at[1], CHUNK_LEVEL);
        let mut b = MeshBuilder::new();
        crate::meshes::with_origin(build_origin(&f, c), || {
            land.patch(&f, c, &mut b);
            let mut short = 0;
            for t in b.pos.chunks_exact(3).zip(b.nor.chunks_exact(3)).filter(|(_, n)| n[0][1].abs() < 1e-3 && n[0] != [0.0; 3]).map(|(p, _)| p) {
                // (each of a skirt's two triangles reaches from its edge to its foot)
                let top = t.iter().map(|p| p[1]).fold(f32::MIN, f32::max) as f64;
                let foot = t.iter().map(|p| p[1]).fold(f32::MAX, f32::min) as f64;
                for p in t {
                    let x = crate::meshes::wx(p[0]);
                    short += usize::from(top - SKIRT_DEPTH > cliff(x));
                    assert!(foot < cliff(x), "at {x:.1} (the cliff at {edge:.1}): the skirt ends at {foot:.1}, the ground is at {:.1}", cliff(x));
                }
                let (lo, hi) = t.iter().map(|p| crate::meshes::wx(p[0])).fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
                for j in 0..=8 {
                    let x = lo + (hi - lo) * j as f64 / 8.0;
                    assert!(foot < cliff(x), "at {x:.1} (the cliff at {edge:.1}): the skirt ends at {foot:.1}, the ground is at {:.1}", cliff(x));
                }
            }
            assert!(short > 0, "no edge here is further over the ground than a skirt is deep");
        });
    }

    #[test]
    fn parents_are_named_once() {
        let c = Cell { face: 2, level: 11, i: 36, j: 774 };
        assert_eq!(parents([c.child(1, 0, 2), c.child(3, 3, 2), c].into_iter(), 11), vec![c]);
    }

}
