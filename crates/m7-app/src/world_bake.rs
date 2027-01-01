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
//! picture object (`m7_scene::picture`, `cell_object`); the distant view's cells are
//! patches of ground on a coarser lattice (`distant_object`).
//!
//! What the picture holds is what the game draws of the scene, partitioned: no triangle is
//! left out or made twice (`tests` below), the ground's triangles split along the cells'
//! edges at the same points from both sides.

use crate::meshes::MeshBuilder;
use crate::road_view::{self, Call, GridPiece, Split, Tiles, CHUNK};
use crate::scene::RoadScene;
use m7_scene::picture::{self, Kind, MeshObject, Part};
use m7_scene::s2cell::Cell;
use m7_scene::s2frame::S2Frame;
use std::collections::BTreeMap;
#[cfg(test)]
use std::sync::Arc;

/// Depth of the skirt under a cell's ground edge [m].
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
            dst.append(b);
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
/// (`road_view::strip_foot`: a tunnel's roof), `back` how far into the ground it hangs at a point (`rock_faces::behind`).
fn skirts(ground: &MeshBuilder, o: &Outline, beside: impl Fn(bevy::math::Vec3, bevy::math::Vec3) -> f32, foot: impl Fn(bevy::math::Vec3, bevy::math::Vec3) -> f32, back: impl Fn(bevy::math::Vec3) -> bevy::math::Vec3, b: &mut MeshBuilder) {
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
                    let (ba, bc) = (back(va), back(vc));
                    let (va2, vc2) = (down(va + ba), down(vc + bc));
                    // (set back, it is joined to the edge: beside ground that has another, seen from far, a slot would open there)
                    let lid = (ba, bc) != (Vec3::ZERO, Vec3::ZERO);
                    let edge = (va, vc);
                    let (va, vc) = (va + ba, vc + bc);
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
                    if lid {
                        // (facing out of the cell too)
                        let from = (edge.0 + edge.1) * 0.5 - Vec3::new(out.x, 0.0, out.z).normalize_or_zero();
                        b.colour = road_view::SKIRT;
                        b.tri(edge.0, edge.1, vc, Some(from));
                        b.tri(edge.0, vc, va, Some(from));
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
        .map(|g| picture::GridRec { ax: g.ax, az: g.az, res: g.res, n: g.n as u8, hs: g.hs.clone(), tris: g.tris.iter().map(|&(i, col)| (i as u16, picture::quantise_colour(col))).collect(), skirts: g.skirts.iter().map(|&(e, d)| (e as u16, d)).collect() })
        .collect();
    let calls = c
        .calls
        .iter()
        .map(|(layer, call)| {
            let (kind, words) = call.to_words();
            picture::CallRec { group: crate::stream::layer_group(*layer), kind, words }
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
    part.uv.extend(&b.uv);
    for t in 0..b.pos.len() / 3 {
        for k in 0..3 {
            let p = b.pos[3 * t + k];
            part.pos.push([p[0] - off[0], p[1], p[2] - off[1]]);
            part.col.push(picture::quantise_colour(b.col[3 * t + k]));
        }
        part.nor.push(picture::quantise_normal(b.nor[3 * t]));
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
        for (g, mut b) in by_group {
            if let Some(l) = b.leaves.take() {
                add_part(&mut o.parts, crate::leaves_view::LAYER_LEAVES, &l, o.reference);
            }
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
        // (where the ground is drawn in rows, `Tiles::rows`, a skirt right under its edge would stand before those pushed in)
        let rows = kind == Kind::ChunkFull && cell.level <= crate::world_bricks::CHUNK_LEVEL;
        let back = |v| if rows { crate::rock_faces::behind(t, sh, v) } else { bevy::math::Vec3::ZERO };
        skirts(gb, &Outline::new(f, cell), |_, _| f32::INFINITY, |a, c| road_view::strip_foot(t, sh, a, c), back, &mut sk);
        let g0 = c.layers.get_mut(&0).unwrap();
        g0.pos.extend(sk.pos);
        g0.nor.extend(sk.nor);
        g0.col.extend(sk.col);
    }
    let o = object(f, cell, kind, c);
    let stored = o.triangles() + o.grids.iter().map(|g| g.tris.len() + 2 * g.skirts.len()).sum::<usize>();
    (stored > 0 || !o.calls.is_empty()).then_some((o, stored))
}

/// The mid objects' S2 level (about 4 km), their ground's lattice [m] (the far field's
/// fine ring today: 64 m cells to 5,120 m round the car).
pub const MID_LEVEL: u8 = 11;
pub const MID_CELL: f64 = 64.0;
/// The far objects' S2 level (about 17 km) and their ground's lattice [m] (the far field's
/// outer ring today: 256 m cells to 32 km); made wherever the area's panorama reaches.
pub const FAR_LEVEL: u8 = 9;
pub const FAR_CELL: f64 = 256.0;
/// Draw group of the lakes' surfaces in a far object (the sea's material; not a chunk
/// layer).
pub const LAKE_GROUP: u8 = 40;

/// The ground of the distant view on a lattice of `cell` m anchored on whole multiples of
/// it in the frame: heights and colours, before the lowering for the
/// earth's curvature, which the game does as it shows an object: the area's ground where it has some, its panorama
/// elsewhere; the land cover's colours averaged over a third of a cell, the far palette
/// beyond the cover. A node is the same bits whichever object asks for it.
pub(crate) struct Land<'a> {
    pub(crate) road: &'a RoadScene,
    pub(crate) cell: f64,
    /// Whether the ground may have gaps: scene bricks have no far field where the set
    /// ends, and the panorama is drawn there. A whole area's has none.
    pub(crate) gaps: bool,
    /// For a patch on finer cells: its heights, and the coarse ground it goes over into.
    fine: Option<&'a Fine<'a>>,
}

/// The cells of the middle view's ground under what is seen from far [m]. (Chosen from pictures of a castle on a crag, beside
/// 16 m cells and a sheet of its own: on 64 m the crag is a hill, and the castle hangs in the air.)
pub(crate) const FINE_CELL: f64 = 8.0;
/// How far round such a part the patches are on finer cells [m]: one cell of the coarse ground, which smears a crag that far.
/// (With 30 m a coarse patch beside the crag drew what it smeared as a cone at its foot.)
pub(crate) const FINE_ROUND: f64 = MID_CELL;
/// Within this of a patch on coarse cells a finer one goes over into the coarse ground [m]: less than `FINE_ROUND`, so that
/// no part stands on the way there.
const SOFT: f64 = 28.0;
const _: () = assert!(SOFT < FINE_ROUND && SOFT > 1.5 * FINE_CELL);

/// What a middle object carries that is seen from far (`Landmark`s, `world_bricks`).
pub(crate) struct Carried {
    pub ground: crate::world_folders::Measured,
    /// The patches on finer cells, by their cells' ids.
    pub fine: std::collections::BTreeSet<u64>,
    /// The parts, each in the patch of its chunk (`landmarks::chunk_of`).
    pub parts: Vec<(u64, crate::placed::Surface)>,
}

/// The ground of a patch on finer cells.
struct Fine<'a> {
    coarse: &'a Land<'a>,
    measured: &'a crate::world_folders::Measured,
    /// The outlines of the patches beside it on coarse cells.
    beside: Vec<[[f64; 2]; 4]>,
    /// The coarse lattice's nodes asked for so far.
    nodes: std::cell::RefCell<std::collections::HashMap<(i64, i64), V>>,
}

impl<'a> Fine<'a> {
    fn of(coarse: &'a Land<'a>, all: &'a Carried, f: &S2Frame, c: Cell) -> Fine<'a> {
        let beside = c.neighbours().into_iter().flatten().filter(|n| !all.fine.contains(&n.id())).map(|n| f.corners(n)).collect();
        Fine { coarse, measured: &all.ground, beside, nodes: Default::default() }
    }

    /// How much of a place is the finer ground's: none beside a coarse patch, up to a cell's diagonal from it (so that the
    /// nodes of every cell the border cuts lie on the coarse ground), and all of it from `SOFT` on.
    fn share(&self, x: f64, z: f64) -> f64 {
        let d = self.beside.iter().map(|k| crate::landmarks::off([x, z], k)).fold(f64::INFINITY, f64::min);
        let from = FINE_CELL * std::f64::consts::SQRT_2;
        ((d - from) / (SOFT - from)).clamp(0.0, 1.0)
    }

    /// The coarse ground as it is drawn: on its lattice's triangles (`Land::patch`).
    fn drawn(&self, x: f64, z: f64) -> V {
        let (u, w) = (x / self.coarse.cell, z / self.coarse.cell);
        let (i, k) = (u.floor(), w.floor());
        let (s, t) = (u - i, w - k);
        let node = |a: i64, b: i64| {
            let n = (i as i64 + a, k as i64 + b);
            *self.nodes.borrow_mut().entry(n).or_insert_with(|| self.coarse.node(n.0, n.1))
        };
        let (a, c, b) = (node(0, 0), node(1, 1), if s >= t { node(1, 0) } else { node(0, 1) });
        let (far, by) = (s.min(t), (s - t).abs());
        std::array::from_fn(|j| a[j] + (b[j] - a[j]) * by + (c[j] - a[j]) * far)
    }

    fn height(&self, x: f64, z: f64) -> f64 {
        let share = self.share(x, z);
        let own = || Some(self.measured.at([x, z])).filter(|y| !y.is_nan()).unwrap_or_else(|| self.coarse.height(x, z));
        match share {
            1.0 => own(),
            0.0 => self.drawn(x, z)[1],
            _ => share * own() + (1.0 - share) * self.drawn(x, z)[1],
        }
    }

    /// The colours of `v`, a node of the finer ground, with their share of the coarse ground's.
    fn blended(&self, v: V) -> V {
        let share = self.share(v[0], v[2]);
        if share == 1.0 {
            return v;
        }
        let c = self.drawn(v[0], v[2]);
        std::array::from_fn(|j| if j < 3 { v[j] } else { share * v[j] + (1.0 - share) * c[j] })
    }
}

/// The normal of a triangle in a picture, which has one: the mean of its corners', or its face's where they point so far
/// apart that their mean says nothing or lies behind the face.
fn one_normal(tri: &[[f64; 3]], corners: &[[f32; 3]]) -> bevy::math::Vec3 {
    use bevy::math::{DVec3, Vec3};
    let p = |k: usize| DVec3::from(tri[k]);
    let face = (p(1) - p(0)).cross(p(2) - p(0)).normalize_or_zero().as_vec3();
    let mean = corners.iter().map(|n| Vec3::from(*n)).sum::<Vec3>() / 3.0;
    if mean.length() > 0.5 && mean.dot(face) > 0.0 { mean.normalize() } else { face }
}

impl Carried {
    /// The patch of cell `c`: its ground on finer cells where it is one of those, and the parts that come and go with it.
    fn patch(&self, land: &Land, f: &S2Frame, c: Cell, b: &mut MeshBuilder) {
        if self.fine.contains(&c.id()) {
            let fine = Fine::of(land, self, f, c);
            Land { road: land.road, cell: FINE_CELL, gaps: land.gaps, fine: Some(&fine) }.patch(f, c, b);
        } else {
            land.patch(f, c, b);
        }
        for s in self.parts.iter().filter(|p| p.0 == c.id()).map(|p| &p.1) {
            for (t, tri) in s.corners.chunks_exact(3).enumerate() {
                let n = one_normal(tri, &s.normals[3 * t..3 * t + 3]);
                for (k, p) in tri.iter().enumerate() {
                    let [x, z] = crate::meshes::to_f32(p[0], p[2]);
                    b.pos.push([x, p[1] as f32, z]);
                    b.nor.push(n.into());
                    b.col.push(s.colours[3 * t + k]);
                }
            }
        }
    }
}

impl<'a> Land<'a> {
    pub(crate) fn new(road: &'a RoadScene, cell: f64, gaps: bool) -> Land<'a> {
        Land { road, cell, gaps, fine: None }
    }

    fn height(&self, x: f64, z: f64) -> f64 {
        if let Some(f) = self.fine {
            return f.height(x, z);
        }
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
        // (the areas at the node itself, for all its footprint)
        let tint = road_view::tint_at([x, z]);
        let (base, shown) = if x >= g.x0 && x <= g.x_max() && z >= g.z0 && z <= g.z_max() && !(self.gaps && g.sample(x, z).is_nan()) {
            let r = c / 3.0;
            let (mut acc, mut seen) = ([0f32; 4], [0f32; 4]);
            for dk in [-1.0, 0.0, 1.0] {
                for di in [-1.0, 0.0, 1.0] {
                    let (q, s) = road_view::blends(cover, x + di * r, z + dk * r, &tint);
                    for j in 0..4 {
                        acc[j] += q[j] / 9.0;
                        seen[j] += s[j] / 9.0;
                    }
                }
            }
            (acc, seen)
        } else {
            crate::stream::far_base(x, z, y as f32, slope, c / 3.0, &tint)
        };
        let jit = 0.5 + 0.5 * (crate::blend::hash((x / 16.0).round() as i64, (z / 16.0).round() as i64) - 0.5);
        let col = road_view::hillside_detail(road_view::ground_colour(base, shown, &tint, slope, y as f32, jit), base, slope, x, z, y as f32, f32::NAN);
        let v = [x, y, z, col[0] as f64, col[1] as f64, col[2] as f64, col[3] as f64];
        self.fine.map_or(v, |f| f.blended(v))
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
        skirts(&ground, &o, |a, c| self.lowest(a, c), |_, _| f32::NEG_INFINITY, |_| bevy::math::Vec3::ZERO, &mut sk);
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
            part.col.push(picture::quantise_colour(b.col[3 * t + k]));
        }
        part.nor.push(picture::quantise_normal(b.nor[3 * t]));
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
/// cell's build origin, `build_origin`); `kids`, its children's checksums; `carried`, what is seen from far in a middle object.
#[allow(clippy::too_many_arguments)]
pub(crate) fn distant_object(land: &Land, f: &S2Frame, c: Cell, kind: Kind, patch_level: u8, lakes: Option<&MeshBuilder>, kids: Vec<u64>, carried: Option<&Carried>) -> MeshObject {
    crate::meshes::with_origin(build_origin(f, c), || distant_object_here(land, f, c, kind, patch_level, lakes, kids, carried))
}

#[allow(clippy::too_many_arguments)]
fn distant_object_here(land: &Land, f: &S2Frame, c: Cell, kind: Kind, patch_level: u8, lakes: Option<&MeshBuilder>, kids: Vec<u64>, carried: Option<&Carried>) -> MeshObject {
    let r = reference_of(f, c);
    let mut ground = Part { group: 0, ..Default::default() };
    for child in c.children(patch_level - c.level) {
        let mut b = MeshBuilder::new();
        match carried {
            Some(all) => all.patch(land, f, child, &mut b),
            None => land.patch(f, child, &mut b),
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world_bricks::CHUNK_LEVEL;
    use crate::meshes::{wx, wz};

    /// The made-up town (`made::town`: streets in setts and in asphalt, a square, crossings, a wall), its frame
    /// and face.
    fn town() -> (RoadScene, S2Frame, u8) {
        let of = crate::made::town();
        (RoadScene::made(of), m7_scene::world::s2frame(&of.0).unwrap(), crate::made::cell().face)
    }

    /// The middle of the town [m]: the tests below look round it (it lies far from its frame's origin).
    fn middle() -> [f64; 2] {
        crate::made::middle(crate::made::cell())
    }

    /// The square chunks over the town's streets.
    fn chunks() -> impl Iterator<Item = (i32, i32)> {
        let k = |v: f64| (v / CHUNK).floor() as i32;
        let m = middle();
        (k(m[1] - 200.0)..=k(m[1] + 360.0)).flat_map(move |j| (k(m[0] - 100.0)..=k(m[0] + 300.0)).map(move |i| (i, j)))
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
        // For the square chunks of a made-up town, at both geometries: every triangle the game
        // builds for the chunk is in the split build, once (the ground's before clipping,
        // the records drawn). At the low one a road's and a square's pieces across a border are
        // drawn in their finest (`Tiles::apart`), and the two builds have different borders,
        // the square's and the cells': here both are given both (`Tiles::with_borders`). And
        // the clipped ground covers what the game's did (plan area) with every piece inside
        // its cell.
        let (road, f, face) = town();
        let (road, f) = (&road, &f);
        let key = |p: [f32; 3], c: [f32; 4]| (p.map(f32::to_bits), c.map(f32::to_bits));
        let m = middle();
        // (measured from a brick's corner, as the game's pictures are: `build_origin`)
        let _back = crate::meshes::origin_from(build_origin(f, f.cell(m[0], m[1], CHUNK_LEVEL)));
        for low in [true, false] {
            // (this thread only: other tests share the process)
            road_view::LOW_HERE.with(|c| c.set(low));
            let sh = road_view::shared(&road.terrain, &road.scene);
            let (mut tris, mut ground_area, mut records) = (0usize, 0.0f64, (0usize, 0usize));
            for k in chunks() {
                let (x0, z0) = (k.0 as f64 * CHUNK, k.1 as f64 * CHUNK);
                let game = road_view::chunk_tiles(road, &sh, k, Tiles::chunk([x0, x0 + CHUNK, z0, z0 + CHUNK]).with_borders(f, CHUNK_LEVEL));
                let want: Vec<_> = game.into_layers().flat_map(|((_, _, l), b)| (0..b.pos.len()).map(move |v| (l, key(b.pos[v], b.col[v]))).collect::<Vec<_>>()).collect();
                let mut split = road_view::chunk_tiles(road, &sh, k, Tiles::split([x0, x0 + CHUNK, z0, z0 + CHUNK], Split { frame: *f, face: face, level: CHUNK_LEVEL }).with_borders(f, CHUNK_LEVEL));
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
                let pieces = chunk_pieces(road, &sh, k, f, face, CHUNK_LEVEL);
                let mut a1 = 0.0;
                for ((i, j), co) in &pieces {
                    let c = Cell { face: face, level: CHUNK_LEVEL, i: *i, j: *j };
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
                "{} geometry: {tris} triangles the same ({} as grid records, {} drawing calls); {:.2} km2 of ground clipped to cells",
                if low { "low" } else { "full" },
                records.0,
                records.1,
                ground_area / 1e6
            );
        }
        road_view::LOW_HERE.with(|c| c.set(false));
    }

    /// The pieces drawn finer because they lie across a border (`Tiles::apart`) leave no hole
    /// and lie on nothing drawn already. For the same town at the low geometry, with the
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
        let (road, f, _) = town();
        let (road, f) = (&road, &f);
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
        let m = middle();
        let _back = crate::meshes::origin_from(build_origin(f, f.cell(m[0], m[1], CHUNK_LEVEL)));
        let shared = [true, false].map(|low| {
            road_view::LOW_HERE.with(|c| c.set(low));
            road_view::shared(&road.terrain, &road.scene)
        });
        let (mut changed, mut looked, mut open) = (BTreeMap::<u8, usize>::new(), 0, 0);
        let (mut twice, mut wrong) = (Vec::new(), Vec::new());
        for k in chunks() {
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
                        if matches!(road.terrain.surface(p[0], p[1]).0, m7_scene::terrain::Surface::Ground(_) | m7_scene::terrain::Surface::Packed) {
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
    fn an_objects_records_draw_its_triangles() {
        // Cells of a made-up town's square chunks, at both geometries: an object's records
        // drawn (`expand`, as the game does) are the same triangles as the object with every record drawn
        // as it was built, to the bit.
        let (road, f, face) = town();
        let (road, f) = (&road, &f);
        let tri_keys = |o: &MeshObject| {
            let mut v: Vec<(u8, [u32; 9], [i16; 3], [[u8; 4]; 3])> = o
                .parts
                .iter()
                .flat_map(|p| (0..p.nor.len()).map(move |t| (p.group, std::array::from_fn(|q| p.pos[3 * t + q / 3][q % 3].to_bits()), p.nor[t], [p.col[3 * t], p.col[3 * t + 1], p.col[3 * t + 2]])))
                .collect();
            v.sort();
            v
        };
        let m = middle();
        let origin = build_origin(f, f.cell(m[0], m[1], CHUNK_LEVEL));
        let _back = crate::meshes::origin_from(origin);
        for low in [true, false] {
            road_view::LOW_HERE.with(|c| c.set(low));
            let kind = if low { Kind::ChunkLow } else { Kind::ChunkFull };
            let sh = road_view::shared(&road.terrain, &road.scene);
            let (mut cells, mut tris) = (0, 0);
            for k in chunks() {
                for ((i, j), co) in chunk_pieces(road, &sh, k, f, face, CHUNK_LEVEL) {
                    let cell = Cell { face: face, level: CHUNK_LEVEL, i, j };
                    // (every record drawn as it is built)
                    let mut raw = CellOut { layers: co.layers.iter().map(|(l, b)| (*l, copy(b))).collect(), ..Default::default() };
                    for g in &co.grids {
                        g.draw(raw.layers.entry(0).or_insert_with(MeshBuilder::new));
                    }
                    for (l, c) in &co.calls {
                        c.draw(raw.layers.entry(*l).or_insert_with(MeshBuilder::new));
                    }
                    let want = object(f, cell, kind, raw);
                    let mut o = object(f, cell, kind, co);
                    assert_eq!(expand(&mut o, origin), 0);
                    let (a, c) = (tri_keys(&want), tri_keys(&o));
                    assert_eq!(a.len(), c.len(), "cell {cell}");
                    assert!(a == c, "cell {cell}: drawn from its records, not its triangles");
                    cells += 1;
                    tris += a.len();
                }
            }
            eprintln!("{} geometry: {cells} cells, {tris} triangles the same", kind.name());
        }
        road_view::LOW_HERE.with(|c| c.set(false));
    }

    #[test]
    fn distant_patches_cover_their_cells_and_meet() {
        // Mid patches (64 m lattice) of chunk cells and far patches (256 m) of mid cells of
        // a made-up place (no sea: every cell is covered): the ground's plan area is the cell's,
        // and two neighbours have the same points on their shared edge, to the bit.
        let (road, f, _) = town();
        let (road, f) = (&road, &f);
        let m = middle();
        for (cell, level) in [(MID_CELL, CHUNK_LEVEL), (FAR_CELL, MID_LEVEL)] {
            let land = Land::new(road, cell, false);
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

    #[test]
    fn a_triangle_whose_normals_part_has_its_faces() {
        let tri = [[70_000.0, 5.0, 0.0], [70_000.0, 5.0, 2.0], [70_002.0, 5.0, 0.0]];
        let up = [0.0, 1.0, 0.0];
        let near = |n: [[f32; 3]; 3], want: [f32; 3]| (one_normal(&tri, &n) - bevy::math::Vec3::from(want)).length() < 1e-3;
        assert!(near([up; 3], up) && near([[0.6, 0.8, 0.0], [0.6, 0.8, 0.0], [0.6, 0.8, 0.0]], [0.6, 0.8, 0.0]));
        // (that add up to nothing, and that lie behind the face)
        assert!(near([[1.0, 0.0, 0.0], [-0.5, 0.0, 0.866], [-0.5, 0.0, -0.866]], up) && near([[0.0, -1.0, 0.0]; 3], up));
    }

    /// Beside a patch on coarse cells the nodes of a finer one lie on the coarse ground as it is drawn, on its lattice's
    /// triangles, also where that folds; away from it they are the measured heights.
    #[test]
    fn a_finer_patch_meets_the_coarse_ground_on_its_folds() {
        let (t, at) = (m7_scene::geo::Tangent::cells(37.98, 14.23), [1000.0, 700.0]);
        let (mut road, f) = crate::world_bricks::tests::made_up_area(t, at, 1200.0, false, (at, [1.0, 0.0], 100.0));
        // (a coarse field that rises and falls from node to node both ways; the measured ground lies 30 m over it)
        let hilly = |x: f64, z: f64| 200.0 + 25.0 * (x / 70.0).sin() + 18.0 * (z / 55.0).cos();
        let scene = Arc::get_mut(&mut road.scene).unwrap();
        let g = &mut scene.grid;
        let far = &mut g.far;
        for n in 0..far.h.len() {
            far.h[n] = hilly(far.x0 + (n % far.nx) as f64 * far.cell, far.z0 + (n / far.nx) as f64 * far.cell) as f32;
        }
        let (x0, z0, nx, nz) = (g.fine.x0, g.fine.z0, g.fine.nx, g.fine.nz);
        g.fine = m7_scene::lattice::Lattice::new(x0, z0, 2.0, nx, nz, m7_scene::format::GRID_TILE);
        road.terrain = Arc::new(m7_scene::SceneTerrain::new(&road.scene));
        let c = f.cell(at[0], at[1], CHUNK_LEVEL);
        let bb = f.bbox(c).map(|v| (v / 2.0) as i64);
        let nodes = m7_open_format::Nodes::of([bb[0] - 20, bb[2] - 20, bb[1] + 20, bb[3] + 20], |i, k| Some(((hilly(i as f64 * 2.0, k as f64 * 2.0) + 30.0) * 100.0).round() as i32));
        let all = Carried { ground: crate::world_folders::Measured::of(m7_open_format::Ground { nodes, ..Default::default() }, f), fine: [c.id()].into(), parts: Vec::new() };
        let land = Land::new(&road, MID_CELL, true);
        let (mut coarse, mut finer) = (MeshBuilder::new(), MeshBuilder::new());
        let tris = |b: &MeshBuilder| -> Vec<[[f64; 3]; 3]> { b.pos.chunks_exact(3).map(|t| [0, 1, 2].map(|k| [wx(t[k][0]), t[k][1] as f64, wz(t[k][2])])).collect() };
        let _back = crate::meshes::origin_from(build_origin(&f, c));
        land.patch(&f, c, &mut coarse);
        all.patch(&land, &f, c, &mut finer);
        let (coarse, finer) = (tris(&coarse), tris(&finer));
        let beside: Vec<_> = c.neighbours().into_iter().flatten().map(|n| f.corners(n)).collect();
        let (mut on, mut own, mut off_line) = (0, 0, 0.0f64);
        for p in finer.iter().flatten() {
            let q = [p[0], p[2]];
            // (the lattice's nodes; a skirt's foot lies under one)
            if q.iter().any(|v| (v / FINE_CELL).fract() != 0.0) {
                continue;
            }
            let d = beside.iter().map(|k| crate::landmarks::off(q, k)).fold(f64::INFINITY, f64::min);
            if d <= FINE_CELL {
                let Some(want) = crate::landmarks::tests::drawn_at(&coarse, q) else { continue };
                assert!((p[1] - want).abs() < 0.01, "{:.3} m from the coarse ground, {d:.1} m from its patch", p[1] - want);
                off_line = off_line.max((want - hilly(q[0], q[1])).abs());
                on += 1;
            } else if d > SOFT {
                assert!((p[1] - hilly(q[0], q[1]) - 30.0).abs() < 0.01, "{:.2}", p[1] - hilly(q[0], q[1]));
                own += 1;
            }
        }
        println!("{on} corners on the coarse ground, which is drawn up to {off_line:.1} m off its field there; {own} on the measured heights");
        assert!(on > 200 && own > 1000 && off_line > 1.0);
    }

    /// At a cliff between two nodes of a distant ground its edge stands over the ground beside it, which
    /// is drawn there from its own nodes: the skirt under it reaches that ground, so no sky shows between.
    #[test]
    fn a_distant_edge_reaches_the_foot_of_a_cliff() {
        let (t, at) = (m7_scene::geo::Tangent::cells(37.98, 14.23), [1000.0, 700.0]);
        let (mut road, f) = crate::world_bricks::tests::made_up_area(t, at, 1200.0, false, (at, [1.0, 0.0], 100.0));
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
        let land = Land::new(&road, MID_CELL, true);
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
}
