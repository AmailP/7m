//! The world scene's felt tiles: a whole area baked in a world frame, cut into S2 cells
//! (docs/superpowers/specs/2026-12-19-world-scene-design.md, 6), and the objects they are
//! stored in.
//!
//! A tile is a scene of the existing format holding what the physics needs inside its
//! cell, so that its own `SceneTerrain` answers every point of the cell exactly as the
//! whole area's does ([`compare`]):
//!
//! - **Roads** are cut into pieces: one per road and tile, from the first to the last of
//!   its samples within the cell grown by the margin, one sample more at each end, and
//!   grown to hold every structure it carries whole (and, through bridge groups, the
//!   other members' roads too). The whole road's figures go with it (`RoadPiece`).
//! - **Things with an extent** (rails, barriers, walls, islands, paint, scenery, junction
//!   surfaces, buildings, railway and minor lines) are whole in every tile whose grown
//!   cell they meet; **points** (trees, props) in every tile whose grown cell holds them.
//! - **The ground**: the 2 m lattice's blocks meeting the grown cell, in the whole area's
//!   geometry (node numbering, block size); the coarse grids (far ground, far cover, water)
//!   keep the whole area's geometry too, their values kept where they can matter and 0
//!   elsewhere (deflate makes the rest small). Their origin is not moved: a moved origin
//!   changes bilinear interpolation in the last bits.
//! - The list of waters is the whole area's (a few dozen names and levels).
//!
//! Places and the panorama are not in tiles (the far objects carry them, a later step).

use crate::format::{cut, FrameRec, Grid, RoadPiece, Scene, TileRec, WorldExt};
use crate::lattice::Dense;
use crate::lattice::Lattice;
use crate::s2cell::Cell;
use crate::s2frame::S2Frame;
use crate::terrain::SceneTerrain;

/// The tiles' S2 level (about 1 km).
pub const TILE_LEVEL: u8 = 13;
/// How far beyond its cell a tile's content reaches [m]. A starting figure: it covers the
/// reach of what the physics derives along a road (the embankment's cap beside the railway
/// eases out over about 80 m, the curvature window is 30 m, the wall weights 22 m), and
/// is checked by [`compare`].
pub const MARGIN: f64 = 128.0;
/// The ground's and the cover's nodes are kept this far beyond the cell [m]: the surface
/// at a point reads the nodes round it (the roads' own heights come from their samples,
/// the junction surfaces' from their rasters), so a few metres do (checked by
/// [`compare`]).
pub const GROUND_MARGIN: f64 = 8.0;
/// The water raster reaches further: the shore band is `terrain::WATER_SHORE` (240 m)
/// wide [m].
pub const WATER_MARGIN: f64 = 480.0;

/// The world frame of a scene that has one.
pub fn s2frame(s: &Scene) -> Option<S2Frame> {
    s.world.frame.map(|f: FrameRec| S2Frame { p0: f.p0, ex: f.ex, ez: f.ez })
}

/// The tile cells of a whole area: every cell of `TILE_LEVEL` meeting a block of its fine
/// ground, sorted.
pub fn tile_cells(whole: &Scene) -> Vec<Cell> {
    let f = s2frame(whole).expect("a world area");
    let g = &whole.grid.fine;
    let mut out = std::collections::BTreeSet::new();
    for (ti, tk) in g.tiles() {
        let (is, ks) = g.tile_nodes(ti, tk);
        let a = g.pos(is.start, ks.start);
        let b = g.pos(is.end - 1, ks.end - 1);
        // (sampled every 100 m: a tile's sides are 900 m or more)
        out.extend(f.cells_in([a[0], b[0], a[1], b[1]], TILE_LEVEL, 100.0));
    }
    out.into_iter().collect()
}

/// A cell's outline in the frame (a convex quadrilateral: its edges are great circles,
/// straight in the frame) and the distance of things from it.
struct Outline {
    k: [[f64; 2]; 4],
}

impl Outline {
    /// Distance of a point from the outline's inside (0 inside).
    fn dist(&self, x: f64, z: f64) -> f64 {
        let k = &self.k;
        let side = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]) * (z - a[1]) - (b[1] - a[1]) * (x - a[0]);
        let s: Vec<f64> = (0..4).map(|e| side(k[e], k[(e + 1) % 4])).collect();
        if s.iter().all(|&v| v >= 0.0) || s.iter().all(|&v| v <= 0.0) {
            return 0.0;
        }
        (0..4)
            .map(|e| {
                let (a, b) = (k[e], k[(e + 1) % 4]);
                let d = [b[0] - a[0], b[1] - a[1]];
                let t = (((x - a[0]) * d[0] + (z - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
                (x - a[0] - t * d[0]).hypot(z - a[1] - t * d[1])
            })
            .fold(f64::INFINITY, f64::min)
    }
    /// Whether a point is within `m` of the cell.
    fn near(&self, x: f64, z: f64, m: f64) -> bool {
        self.dist(x, z) <= m
    }
    /// Whether a box [x0, x1, z0, z1] may come within `m` of the cell (its centre within
    /// `m` plus its half diagonal: never false where it does).
    fn meets_box(&self, b: [f64; 4], m: f64) -> bool {
        let half = 0.5 * (b[1] - b[0]).hypot(b[3] - b[2]);
        self.near(0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3]), m + half)
    }
    /// Whether a set of points' bounding box may come within `m` of the cell.
    fn meets(&self, pts: impl Iterator<Item = [f64; 2]>, m: f64) -> bool {
        let mut bb = [f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY];
        let mut any = false;
        for p in pts {
            any = true;
            bb = [bb[0].min(p[0]), bb[1].max(p[0]), bb[2].min(p[1]), bb[3].max(p[1])];
        }
        any && self.meets_box(bb, m)
    }
}

/// Nodes per block of a tile's ground (32 m at 2 m) and cover (32 m at 4 m): finer than the
/// whole area's 256 m blocks, so a tile carries less beyond its margin. A node's value and
/// the lattice's geometry are the whole area's: only the blocks are cut finer.
const GROUND_BLOCK: usize = 16;
const COVER_BLOCK: usize = 8;

fn grow(b: [f64; 4], m: f64) -> [f64; 4] {
    [b[0] - m, b[1] + m, b[2] - m, b[3] + m]
}

fn inside(b: &[f64; 4], x: f64, z: f64) -> bool {
    x >= b[0] && x <= b[1] && z >= b[2] && z <= b[3]
}


/// A coarse grid in its own geometry, its values kept at the nodes within `b` (grown by a
/// cell and a half, the bilinear neighbourhood) and 0 elsewhere.
fn mask_dense(d: &Dense, b: [f64; 4]) -> Dense {
    if d.is_empty() {
        return d.clone();
    }
    let b = grow(b, 1.5 * d.cell);
    let mut h = vec![0.0f32; d.h.len()];
    for k in 0..d.nz {
        for i in 0..d.nx {
            if inside(&b, d.x0 + i as f64 * d.cell, d.z0 + k as f64 * d.cell) {
                h[k * d.nx + i] = d.h[k * d.nx + i];
            }
        }
    }
    Dense { h, ..d.clone() }
}

/// A lattice in its own geometry (origin, cell, node numbering) cut into blocks of `block`
/// nodes, with only the blocks that come within `m` of the cell and hold data in it.
fn cut_lattice(l: &Lattice, o: &Outline, m: f64, block: usize) -> Lattice {
    let mut out = Lattice::new(l.x0, l.z0, l.cell, l.nx, l.nz, block);
    for tk in 0..out.tz {
        for ti in 0..out.tx {
            let (is, ks) = out.tile_nodes(ti, tk);
            let (a, c) = (l.pos(is.start, ks.start), l.pos(is.end - 1, ks.end - 1));
            // (a node's cell reaches one node further)
            if !o.meets_box([a[0] - l.cell, c[0] + l.cell, a[1] - l.cell, c[1] + l.cell], m) {
                continue;
            }
            if !ks.clone().any(|k| is.clone().any(|i| l.present(i, k))) {
                continue;
            }
            out.add_tile(ti, tk);
            for k in ks.clone() {
                for i in is.clone() {
                    out.set(i, k, l.get(i, k));
                }
            }
        }
    }
    out
}

/// The sample range [lo, hi] of road `ri` covering stations [s0, s1], one sample more at
/// each end.
fn range_of(whole: &Scene, ri: usize, s0: f64, s1: f64) -> (usize, usize) {
    let ss = &whole.roads[ri].samples;
    let (a, b) = (s0.min(s1), s0.max(s1));
    let lo = ss.partition_point(|q| q.s < a).saturating_sub(1);
    let hi = (ss.partition_point(|q| q.s <= b)).min(ss.len() - 1);
    (lo, hi.max(lo))
}

/// The tile of `cell`: what of `whole` its physics needs (see the module text). `bake` is
/// the whole area's checksum, `area` its name.
pub fn cut(whole: &Scene, cell: Cell, area: &str, bake: u64) -> Scene {
    let f = s2frame(whole).expect("a world area");
    let cb = f.bbox(cell);
    let o = Outline { k: f.corners(cell) };
    let m = MARGIN;
    let g = grow(cb, MARGIN);
    let gw = grow(cb, WATER_MARGIN);
    // Roads: the sample range of each road within the margin of the cell.
    let mut ranges: std::collections::BTreeMap<usize, (usize, usize)> = std::collections::BTreeMap::new();
    for (ri, r) in whole.roads.iter().enumerate() {
        let ins: Vec<usize> = r.samples.iter().enumerate().filter(|(_, q)| o.near(q.p[0], q.p[1], m)).map(|(k, _)| k).collect();
        if let (Some(&a), Some(&b)) = (ins.first(), ins.last()) {
            ranges.insert(ri, (a.saturating_sub(1), (b + 1).min(r.samples.len() - 1)));
        }
    }
    // Structures whole, and through bridge groups the other members (and their roads):
    // until nothing grows.
    let group_of: std::collections::HashMap<usize, usize> = whole.bridge_groups.iter().enumerate().flat_map(|(gi, g)| g.iter().map(move |&k| (k as usize, gi))).collect();
    let mut keep_st = vec![false; whole.structures.len()];
    loop {
        let mut grew = false;
        for (k, st) in whole.structures.iter().enumerate() {
            let ri = st.road as usize;
            let Some(&(lo, hi)) = ranges.get(&ri) else { continue };
            let ss = &whole.roads[ri].samples;
            let (a, b) = (st.s[0].min(st.s[1]), st.s[0].max(st.s[1]));
            if !keep_st[k] && b >= ss[lo].s && a <= ss[hi].s {
                keep_st[k] = true;
                grew = true;
            }
            if keep_st[k] {
                let (l2, h2) = range_of(whole, ri, a, b);
                if l2 < lo || h2 > hi {
                    ranges.insert(ri, (lo.min(l2), hi.max(h2)));
                    grew = true;
                }
                for &m in group_of.get(&k).map(|&gi| &whole.bridge_groups[gi]).into_iter().flatten() {
                    let m = m as usize;
                    if !keep_st[m] {
                        keep_st[m] = true;
                        grew = true;
                    }
                    let o = &whole.structures[m];
                    let r2 = range_of(whole, o.road as usize, o.s[0], o.s[1]);
                    let e = ranges.entry(o.road as usize).or_insert(r2);
                    let merged = (e.0.min(r2.0), e.1.max(r2.1));
                    if merged != *e {
                        *e = merged;
                        grew = true;
                    }
                }
            }
        }
        if !grew {
            break;
        }
    }
    let form = |q: &crate::format::RoadSample| (q.hw[0] + q.verge.max(q.kerb[0])).max(q.hw[1] + q.verge.max(q.kerb[1]));
    let mut road_map = std::collections::HashMap::new();
    let mut roads = Vec::new();
    let mut pieces = Vec::new();
    for (&ri, &(lo, hi)) in &ranges {
        let r = &whole.roads[ri];
        let ss = &r.samples;
        road_map.insert(ri, roads.len());
        roads.push(crate::format::Road { samples: ss[lo..=hi].to_vec(), ..r.clone() });
        pieces.push(RoadPiece {
            id: ri as u32,
            cut: if lo > 0 { cut::FIRST } else { 0 } | if hi + 1 < ss.len() { cut::LAST } else { 0 },
            first: lo as u32,
            s0: ss[0].s,
            s1: ss[ss.len() - 1].s,
            half: ss.iter().map(form).fold(0.0, f64::max),
            ds0: if ss.len() > 1 { ss[1].s - ss[0].s } else { 1.0 },
        });
    }
    let mut st_map = std::collections::HashMap::new();
    let mut structures = Vec::new();
    for (k, st) in whole.structures.iter().enumerate() {
        if keep_st[k] {
            st_map.insert(k, structures.len());
            structures.push(crate::format::Structure { road: road_map[&(st.road as usize)] as u32, ..st.clone() });
        }
    }
    let bridge_groups = whole.bridge_groups.iter().filter(|gr| gr.iter().all(|k| st_map.contains_key(&(*k as usize)))).map(|gr| gr.iter().map(|k| st_map[&(*k as usize)] as u32).collect()).collect();
    let lines = |v: &[crate::format::Line3]| v.iter().filter(|l| o.meets(l.pts.iter().map(|p| [p[0], p[2]]), m)).cloned().collect::<Vec<_>>();
    Scene {
        name: format!("{area}:{}", cell.token()),
        title: whole.title.clone(),
        attribution: whole.attribution.clone(),
        notes: Vec::new(),
        zone: whole.zone,
        origin_utm: whole.origin_utm,
        origin_latlon: whole.origin_latlon,
        start: whole.start,
        sea_level: whole.sea_level,
        waters: whole.waters.clone(),
        water: mask_dense(&whole.water, gw),
        grid: Grid { fine: cut_lattice(&whole.grid.fine, &o, GROUND_MARGIN, GROUND_BLOCK), far: mask_dense(&whole.grid.far, g) },
        cover: crate::format::CoverGrid { cells: cut_lattice(&whole.cover.cells, &o, GROUND_MARGIN, COVER_BLOCK), far: mask_dense(&whole.cover.far, g) },
        roads,
        rails: lines(&whole.rails),
        barriers: lines(&whole.barriers),
        railway: lines(&whole.railway),
        minor: lines(&whole.minor),
        trees: whole.trees.iter().filter(|t| o.near(t.p[0] as f64, t.p[2] as f64, m)).cloned().collect(),
        structures,
        patches: whole.patches.iter().filter(|p| o.meets([[p.x0, p.z0], [p.x0 + p.cell * (p.nx - 1) as f64, p.z0 + p.cell * (p.nz - 1) as f64]].into_iter(), m)).cloned().collect(),
        islands: whole.islands.iter().filter(|i| o.meets(i.pts.iter().copied(), m)).cloned().collect(),
        paint: whole.paint.iter().filter(|p| o.meets(p.pts.iter().copied(), m)).cloned().collect(),
        buildings: whole.buildings.iter().filter(|b| o.meets(b.pts.iter().copied(), m)).cloned().collect(),
        walls: whole.walls.iter().filter(|w| o.meets(w.pts.iter().copied(), m)).cloned().collect(),
        props: whole.props.iter().filter(|p| o.near(p.p[0], p.p[2], m)).cloned().collect(),
        scenery: whole.scenery.iter().filter(|s| o.meets(s.pts.iter().map(|p| [p[0], p[2]]).chain(s.ends.into_iter().flatten()), m)).cloned().collect(),
        bridge_groups,
        places: Vec::new(),
        panorama: Dense::default(),
        rough: whole.rough,
        world: WorldExt {
            frame: whole.world.frame,
            tile: Some(TileRec { face: cell.face, level: cell.level, i: cell.i, j: cell.j, area: area.to_string(), margin: MARGIN, bake }),
            roads: pieces,
            kids: Vec::new(),
            parked: Vec::new(),
        },
    }
}

/// An object's bytes: `M7TILE\0\0`, `u32` 1, `u64` the scene file's length, then the scene
/// file zlib-deflated.
pub fn object_bytes(scene_file: &[u8]) -> Vec<u8> {
    let mut out = b"M7TILE\0\0".to_vec();
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&(scene_file.len() as u64).to_le_bytes());
    out.extend_from_slice(&miniz_oxide::deflate::compress_to_vec_zlib(scene_file, 9));
    out
}

/// The scene file inside an object.
pub fn object_scene_file(object: &[u8]) -> Result<Vec<u8>, String> {
    if object.len() < 20 || &object[..8] != b"M7TILE\0\0" {
        return Err("not a 7m world object".into());
    }
    let v = u32::from_le_bytes(object[8..12].try_into().unwrap());
    if v != 1 {
        return Err(format!("world object version {v}, this build reads 1"));
    }
    let n = u64::from_le_bytes(object[12..20].try_into().unwrap()) as usize;
    let b = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&object[20..], n).map_err(|e| format!("world object: {e:?}"))?;
    if b.len() != n {
        return Err("world object: truncated".into());
    }
    Ok(b)
}

/// The checksum of a scene file (its trailer, the FNV-1a 64 of the rest).
pub fn file_checksum(scene_file: &[u8]) -> u64 {
    u64::from_le_bytes(scene_file[scene_file.len() - 8..].try_into().unwrap())
}

/// An object's path under the format generation's folder: `<level>/<token>.<checksum>.m7t`.
pub fn object_path(cell: Cell, scene_file: &[u8]) -> String {
    format!("{}/{}.{:016x}.m7t", cell.level, cell.token(), file_checksum(scene_file))
}

/// What differed between a tile's surface and the whole area's, at the points checked.
#[derive(Debug, Default)]
pub struct Comparison {
    pub points: usize,
    pub differ: usize,
    /// The first few differences, described.
    pub first: Vec<String>,
}

/// Compare a tile's surface with the whole area's at points of the tile's cell: a grid
/// every `step` m over the cell and points every `edge_step` m along its edges (each point
/// taken by the cell the partition gives it). At each: the top height, the level and the
/// ground (friction, soil) felt at four heights, the land cover, and the roads located
/// there (by the whole road, segment, parameter, station, offset and distance beyond).
/// Bit for bit.
pub fn compare(whole: &SceneTerrain, tile_scene: &Scene, tile: &SceneTerrain, cell: Cell, step: f64, edge_step: f64) -> Comparison {
    use m7_physics::Terrain;
    let f = s2frame(tile_scene).expect("a world tile");
    let pieces = &tile_scene.world.roads;
    let mut pts = Vec::new();
    let bb = f.bbox(cell);
    let nx = ((bb[1] - bb[0]) / step).ceil() as usize;
    let nz = ((bb[3] - bb[2]) / step).ceil() as usize;
    for k in 0..=nz {
        for i in 0..=nx {
            pts.push([bb[0] + i as f64 * step, bb[2] + k as f64 * step]);
        }
    }
    let c = f.corners(cell);
    for e in 0..4 {
        let (a, b) = (c[e], c[(e + 1) % 4]);
        let n = ((a[0] - b[0]).hypot(a[1] - b[1]) / edge_step).ceil() as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            pts.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    let mut out = Comparison::default();
    for p in pts {
        let [x, z] = p;
        if f.cell(x, z, cell.level) != cell {
            continue;
        }
        out.points += 1;
        let mut what = Vec::new();
        let (h0, h1) = (whole.height(x, z), tile.height(x, z));
        if h0.to_bits() != h1.to_bits() {
            what.push(format!("height {h0} / {h1}"));
        }
        for y in [h0 + 0.3, whole.natural(x, z) + 0.3, h0 - 3.0, -1.0e4] {
            let (a, b) = (whole.height_near(x, z, y), tile.height_near(x, z, y));
            if a.to_bits() != b.to_bits() {
                what.push(format!("height near {y:.2}: {a} / {b}"));
            }
            let (a, b) = (whole.ground_near(x, z, y), tile.ground_near(x, z, y));
            if format!("{a:?}") != format!("{b:?}") {
                what.push(format!("ground near {y:.2}: {a:?} / {b:?}"));
            }
        }
        let (a, b) = (whole.cover_at(x, z), tile.cover_at(x, z));
        if a != b {
            what.push(format!("cover {a:?} / {b:?}"));
        }
        let key = |h: &crate::terrain::Hit, map: &dyn Fn(usize, usize) -> (usize, usize)| {
            let (r, s) = map(h.road, h.seg);
            (r, s, h.t.to_bits(), h.s.to_bits(), h.d.to_bits(), h.beyond.to_bits())
        };
        let mut ha: Vec<_> = whole.hits(x, z).iter().flatten().map(|h| key(h, &|r, s| (r, s))).collect();
        let mut hb: Vec<_> = tile.hits(x, z).iter().flatten().map(|h| key(h, &|r, s| (pieces[r].id as usize, s + pieces[r].first as usize))).collect();
        ha.sort();
        hb.sort();
        if ha != hb {
            what.push(format!("hits {ha:?} / {hb:?}"));
        }
        if !what.is_empty() {
            out.differ += 1;
            if out.first.len() < 12 {
                out.first.push(format!("({x:.3}, {z:.3}): {}", what.join("; ")));
            }
        }
    }
    out
}

/// A felt tile read for the game: its scene and the physics surface over it.
pub struct Tile {
    pub cell: Cell,
    pub scene: Scene,
    pub terrain: SceneTerrain,
}

impl Tile {
    /// A tile from its object's bytes, checked against the checksum its parent lists.
    pub fn read(object: &[u8], want: u64) -> Result<Tile, String> {
        let file = object_scene_file(object)?;
        if file_checksum(&file) != want {
            return Err("world tile: not the object listed".into());
        }
        let scene = Scene::from_bytes(&file)?;
        let t = scene.world.tile.as_ref().ok_or("world tile: no cell")?;
        let cell = Cell { face: t.face, level: t.level, i: t.i, j: t.j };
        let terrain = SceneTerrain::new(&scene);
        Ok(Tile { cell, scene, terrain })
    }
}

/// The world scene's physics surface: a point is answered by the tile whose cell holds it
/// (the frame's partition, `S2Frame::cell`), as the whole area would answer it
/// (`compare`). Tiles come and go whole. Where no tile is loaded the ground is far below:
/// the game holds the simulation before the car gets there (`ready_near`).
pub struct WorldTerrain {
    pub frame: S2Frame,
    tiles: std::sync::RwLock<std::collections::HashMap<(u32, u32), std::sync::Arc<Tile>>>,
}

/// The height reported where no tile is loaded [m].
pub const NO_GROUND: f64 = -10_000.0;

impl WorldTerrain {
    pub fn new(frame: S2Frame) -> WorldTerrain {
        WorldTerrain { frame, tiles: Default::default() }
    }

    pub fn insert(&self, t: std::sync::Arc<Tile>) {
        self.tiles.write().unwrap().insert((t.cell.i, t.cell.j), t);
    }

    pub fn remove(&self, c: Cell) {
        self.tiles.write().unwrap().remove(&(c.i, c.j));
    }

    pub fn has(&self, c: Cell) -> bool {
        self.tiles.read().unwrap().contains_key(&(c.i, c.j))
    }

    pub fn loaded(&self) -> Vec<Cell> {
        self.tiles.read().unwrap().values().map(|t| t.cell).collect()
    }

    /// The tile holding (x, z), if loaded.
    #[inline]
    pub fn tile_at(&self, x: f64, z: f64) -> Option<std::sync::Arc<Tile>> {
        let c = self.frame.cell(x, z, TILE_LEVEL);
        self.tiles.read().unwrap().get(&(c.i, c.j)).cloned()
    }

    /// The tile cells within `r` of (x, z) (their bounding boxes).
    pub fn cells_near(&self, x: f64, z: f64, r: f64) -> Vec<Cell> {
        self.frame.cells_in([x - r, x + r, z - r, z + r], TILE_LEVEL, 200.0).into_iter().filter(|&c| {
            let b = self.frame.bbox(c);
            let dx = (b[0] - x).max(x - b[1]).max(0.0);
            let dz = (b[2] - z).max(z - b[3]).max(0.0);
            dx.hypot(dz) <= r
        }).collect()
    }
}

impl m7_physics::Terrain for WorldTerrain {
    fn height(&self, x: f64, z: f64) -> f64 {
        self.tile_at(x, z).map_or(NO_GROUND, |t| t.terrain.height(x, z))
    }
    fn mu_scale(&self, x: f64, z: f64) -> f64 {
        self.tile_at(x, z).map_or(1.0, |t| t.terrain.mu_scale(x, z))
    }
    fn height_near(&self, x: f64, z: f64, y: f64) -> f64 {
        self.tile_at(x, z).map_or(NO_GROUND, |t| t.terrain.height_near(x, z, y))
    }
    fn mu_near(&self, x: f64, z: f64, y: f64) -> f64 {
        self.tile_at(x, z).map_or(1.0, |t| t.terrain.mu_near(x, z, y))
    }
    fn ground_near(&self, x: f64, z: f64, y: f64) -> m7_physics::Ground {
        self.tile_at(x, z).map_or(m7_physics::Ground::rigid(1.0), |t| t.terrain.ground_near(x, z, y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outline_distances() {
        // A square turned by 30 degrees: inside, beside an edge, off a corner.
        let (s, c) = 30f64.to_radians().sin_cos();
        let k = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]].map(|p: [f64; 2]| [c * p[0] - s * p[1], s * p[0] + c * p[1]]);
        let o = Outline { k };
        let at = |x: f64, z: f64| [c * x - s * z, s * x + c * z];
        let p = at(5.0, 5.0);
        assert_eq!(o.dist(p[0], p[1]), 0.0);
        let p = at(5.0, -3.0);
        assert!((o.dist(p[0], p[1]) - 3.0).abs() < 1e-9);
        let p = at(13.0, 14.0);
        assert!((o.dist(p[0], p[1]) - 5.0).abs() < 1e-9);
        assert!(o.near(p[0], p[1], 5.0 + 1e-9) && !o.near(p[0], p[1], 4.9));
        // A box overlapping the square meets it; one 50 m off does not, a margin of 50 m
        // brings it in.
        assert!(o.meets_box([4.0, 6.0, 4.0, 6.0], 0.0));
        assert!(!o.meets_box([60.0, 62.0, 0.0, 2.0], 0.0));
        assert!(o.meets_box([60.0, 62.0, 0.0, 2.0], 60.0));
    }

    #[test]
    fn objects_round_trip() {
        let file = b"M7SCENE\0 not really a scene, but bytes with a trailer 12345678".to_vec();
        let o = object_bytes(&file);
        assert_eq!(object_scene_file(&o).unwrap(), file);
        assert!(object_scene_file(&o[..o.len() - 4]).is_err());
        assert!(object_scene_file(b"M7SCENE\0............").is_err());
        let c = Cell { face: 2, level: 13, i: 147, j: 3097 };
        assert_eq!(object_path(c, &file), format!("13/47821724.{:016x}.m7t", u64::from_le_bytes(*b"12345678")));
    }
}
