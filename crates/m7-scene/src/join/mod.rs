//! The join: a brick of the game from its two folders. The map's shapes (`osm/`) say what is
//! where in plan, the open data (`open/`) how high it is and what stands there; here, and only
//! here, one is laid on the other, in memory. Every function takes the two readers' records
//! as they were read and returns the scene's; none keeps anything, and nothing is written.
//!
//! - [`brick`]: a brick's scene, whole.
//! - [`set_down`]: its trees and terraces set on the finished terrain.
//! - [`leans_on`]: the neighbours whose ground a brick's long bridges end on.
//! - [`coarse`] and [`panorama`]: what is seen of a brick and of a level-9 cell from far.
//!
//! A brick is joined from its own two records (and those neighbours' ground) alone. What two
//! bricks both hold near their common edge comes out the same in both, since both have the
//! same shapes and the same ground there.

mod far;
mod land;
mod plan;
mod roads;
mod things;

pub use far::{coarse, header, merged, open_water, over_panorama, panorama, waters, Coarse};

use crate::format::{wall, FrameRec, Grid, Island, Paint, Scene, TileRec, Wall, WorldExt, DRAWING_TOWN, GRID_TILE, NO_SEA};
use crate::lattice::{Dense, Lattice};
use land::Land;
use m7_cells::geo::{Tangent, FRAME_LEVEL};
use m7_cells::s2cell::Cell;
use m7_open_format::Ground;
use m7_osm_format::{surface, Brick};
use roads::Roads;

/// How far beyond its cell a joined brick reaches [m]: as far as both folders do.
pub const MARGIN: f64 = if m7_osm_format::MARGIN < m7_open_format::MARGIN { m7_osm_format::MARGIN } else { m7_open_format::MARGIN };

/// The frame a cell's places are in, as a scene records it.
pub fn frame(c: Cell) -> FrameRec {
    let t = Tangent::of_cell(c.parent(FRAME_LEVEL));
    let f = m7_cells::s2frame::S2Frame::of(&t);
    FrameRec { lat0: t.lat0, lon0: t.lon0, ne: t.ne, nn: t.nn, p0: f.p0, ex: f.ex, ez: f.ez }
}

/// Sets down what stands on the measured ground where the finished terrain lies lower (beside
/// a road a steep bank is cut back): the trees on it, and a terrace's wall that would hang
/// more than half a metre over it left out there. `terrain` is the scene's own.
pub fn set_down(s: &mut Scene, terrain: &crate::SceneTerrain) {
    for t in &mut s.trees {
        t.p[1] = terrain.ground_at(t.p[0] as f64, t.p[2] as f64) as f32;
    }
    let (terraces, others) = std::mem::take(&mut s.walls).into_iter().partition(|w| w.kind == wall::TERRACE);
    s.walls = others;
    for w in terraces as Vec<Wall> {
        let stands: Vec<usize> = (0..w.pts.len()).filter(|&i| w.foot[i] - terrain.ground_at(w.pts[i][0], w.pts[i][1]) < 0.5).collect();
        for run in stands.chunk_by(|a, b| *b == a + 1).filter(|r| r.len() >= 2) {
            let of = |v: &[f64]| run.iter().map(|&i| v[i]).collect();
            s.walls.push(Wall { pts: run.iter().map(|&i| w.pts[i]).collect(), foot: of(&w.foot), top: of(&w.top), ..w });
        }
    }
}

/// An empty scene in the frame of `c`.
fn empty(c: Cell) -> Scene {
    let bare = Lattice::new(0.0, 0.0, 1.0, 2, 2, 2);
    Scene {
        name: String::new(),
        title: String::new(),
        attribution: Vec::new(),
        notes: Vec::new(),
        zone: 0,
        origin_utm: [0.0; 2],
        origin_latlon: [0.0; 2],
        start: [0.0; 3],
        sea_level: NO_SEA,
        drawing: DRAWING_TOWN,
        waters: Vec::new(),
        water: Dense::default(),
        grid: Grid { fine: bare.clone(), far: Dense::default() },
        cover: crate::format::CoverGrid { cells: bare, far: Dense::default() },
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
        places: Vec::new(),
        panorama: Dense::default(),
        rough: Default::default(),
        world: WorldExt { frame: Some(frame(c)), ..Default::default() },
    }
}

/// The bricks (of `c`'s level) on whose ground a bridge or tunnel of `c` ends that leaves
/// `c`'s own ground.
pub fn leans_on(c: Cell, map: &Brick) -> Vec<Cell> {
    let (f, near) = (m7_open_format::frame_of(c), m7_open_format::Near::of(c));
    let mut out: Vec<Cell> = Vec::new();
    for r in map.roads.iter().filter(|r| !r.spans.is_empty()) {
        out.extend(r.pts.iter().map(|p| p.map(|v| v as f64 * 0.001)).filter(|p| near.distance(*p) > m7_open_format::MARGIN - 4.0).map(|p| f.cell(p[0], p[1], c.level)));
    }
    out.sort();
    out.dedup();
    out.retain(|o| *o != c);
    out
}

/// Brick `c` from its map and its ground: `grounds` holds its own first, then those of
/// [`leans_on`] that there are.
pub fn brick(c: Cell, map: &Brick, grounds: &[&Ground]) -> Scene {
    let own = grounds[0];
    let edge = crate::world::grow(m7_open_format::frame_of(c).bbox(c), MARGIN);
    let land = Land::new(c, map, grounds);
    let roads = Roads::new(map, &land);
    let mut s = empty(c);
    s.sea_level = if land.sea { 0.0 } else { NO_SEA };
    for j in &map.junctions {
        if let Some((patch, walks)) = roads.patch(j, &land, edge) {
            s.patches.push(patch);
            s.paint.extend(walks);
        }
    }
    s.paint.extend(map.squares.iter().map(|q| Paint { pts: plan::metres(&q.pts), width: 0.0, dash: [0.0; 2], kind: if q.surface == surface::STONE { crate::format::paint::SETTS } else { crate::format::paint::SQUARE } }));
    s.paint.extend(map.paint.iter().map(|p| Paint { pts: plan::metres(&p.pts), width: p.width as f64 * 0.01, dash: p.dash.map(|v| v as f64 * 0.01), kind: p.kind }));
    s.islands = map.islands.iter().map(|i| Island { pts: plan::metres(&i.pts), kerb: i.kerb as f64 * 0.01 }).collect();
    s.rails = roads.rails(&land, &map.junctions);
    s.buildings = things::buildings(map, &land, &roads);
    s.walls = things::walls(map, &own.steps, &land, &roads);
    s.cover = things::cover(map, &land);
    s.trees = things::trees(map, &own.tops, &land, &roads, &s.cover, &s.buildings, &s.walls);
    s.walls.extend(roads.walls());
    (s.railway, s.minor, s.scenery) = things::lines(map, &land);
    s.props = things::props(map, &land, &roads);
    s.grid.fine = fine(&land);
    s.world.tile = Some(TileRec { face: c.face, level: c.level, i: c.i, j: c.j, area: String::new(), margin: MARGIN, bake: 0 });
    s.world.roads = roads.pieces;
    s.structures = roads.structures;
    s.roads = roads.roads;
    s
}

/// The ground as the scene's sparse 2 m grid, its blocks on the frame's.
fn fine(land: &Land) -> Lattice {
    let (w, block) = (land.win, GRID_TILE as i64);
    let (i0, k0) = (w.i0.div_euclid(block) * block, w.k0.div_euclid(block) * block);
    let up = |v: i64| ((v + block - 1).div_euclid(block) * block) as usize;
    let (ni, nk) = (up(w.i0 + w.ni as i64 - i0), up(w.k0 + w.nk as i64 - k0));
    let mut l = Lattice::new(i0 as f64 * w.cell, k0 as f64 * w.cell, w.cell, ni, nk, GRID_TILE);
    for (n, h) in land.h.iter().enumerate().filter(|(_, h)| h.is_finite()) {
        let (i, k) = w.node(n);
        let (i, k) = ((i - i0) as usize, (k - k0) as usize);
        let t = (i / GRID_TILE, k / GRID_TILE);
        if !l.has_tile(t.0, t.1) {
            l.add_tile(t.0, t.1);
        }
        l.set(i, k, *h);
    }
    l
}
