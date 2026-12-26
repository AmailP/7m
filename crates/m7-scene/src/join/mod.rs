//! The join: a brick of the game from its two folders. The map's shapes (`osm/`) say what is
//! where in plan, the open data (`open/`) how high it is and what stands there; here, and only
//! here, one is laid on the other, in memory. Every function takes the two readers' records
//! as they were read and returns the scene's; none keeps anything, and nothing is written.
//!
//! - [`Base`]: a brick's roads on its ground. Its junctions are made from it in pieces
//!   ([`meets`]): those that reach into other bricks first ([`Base::edge`]), then the brick's
//!   scene, whole ([`Base::scene`]).
//! - [`set_down`]: its trees and terraces set on the finished terrain.
//! - [`beside`] and [`leans_on`]: the neighbours whose map is read for its roads and junctions,
//!   and those whose ground its long bridges end on.
//! - [`coarse`] and [`panorama`]: what is seen of a brick and of a level-9 cell from far.
//!
//! A brick follows from the folders' files alone, never from which others are loaded. What two
//! bricks both hold near their common edge comes out the same in both, since both have the
//! same shapes and the same ground there; a piece of a junction is made by one of them, its
//! owner, and read by the others.

mod far;
mod laid;
mod land;
mod meets;
mod plan;
mod roads;
mod things;

pub use far::{coarse, header, merged, open_water, over_panorama, panorama, waters, Coarse};
pub use meets::Square;

use crate::format::{paint, wall, FrameRec, Grid, Island, Paint, Patch, Scene, TileRec, Wall, WorldExt, DRAWING_TOWN, GRID_TILE, NO_SEA};
use crate::lattice::{Dense, Lattice};
use land::Land;
use m7_cells::geo::{Tangent, FRAME_LEVEL};
use m7_cells::s2cell::Cell;
use m7_open_format::Ground;
use m7_osm_format::{key, over, Brick};
use meets::Plan;
use roads::Roads;
use std::collections::BTreeSet;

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
    let mut out = BTreeSet::new();
    for r in &map.roads {
        for (k, w) in r.ways.iter().enumerate().filter(|(_, w)| matches!(w.tags.get(key::OVER), Some(over::BRIDGE | over::TUNNEL))) {
            let at = |n: u32| (n.saturating_sub(r.first) as usize).min(r.pts.len() - 1);
            let (a, b) = (at(w.from), r.ways.get(k + 1).map_or(r.pts.len() - 1, |w| at(w.from)));
            // (with what leads up to it: a road goes on past a bridge for longer than a step)
            let pts = plan::split(&plan::metres(&r.pts[a.saturating_sub(4)..(b + 5).min(r.pts.len())]), 25.0);
            out.extend(pts.into_iter().filter(|p| near.distance(*p) > m7_open_format::MARGIN - 4.0).map(|p| f.cell(p[0], p[1], c.level)));
        }
    }
    out.remove(&c);
    out.into_iter().collect()
}

/// The bricks beside `c`, in its frame, whose map its roads and junctions are laid out from.
pub fn beside(c: Cell) -> Vec<Cell> {
    let f = m7_osm_format::frame_of(c);
    let b = crate::world::grow(f.bbox(c), meets::REACH);
    // (a brick is some 4 km wide)
    let steps = |a: f64, b: f64| (0..=8).map(move |i| a + (b - a) * i as f64 / 8.0);
    let out: BTreeSet<Cell> = steps(b[0], b[1]).flat_map(|x| steps(b[2], b[3]).map(move |z| f.cell(x, z, c.level))).collect();
    out.into_iter().filter(|o| *o != c && o.parent(FRAME_LEVEL) == c.parent(FRAME_LEVEL)).collect()
}

/// The cells within a brick's margin of a square: those that hold a part of its piece.
fn holders(c: Cell, q: Square) -> BTreeSet<Cell> {
    let f = m7_osm_format::frame_of(c);
    let b = crate::world::grow(meets::box_of(q), MARGIN);
    let of = |a: f64, b: f64| [a, 0.5 * (a + b), b];
    of(b[0], b[1]).into_iter().flat_map(|x| of(b[2], b[3]).map(|z| f.cell(x, z, c.level))).collect()
}

/// A piece of a junction, made: a square of the frame ([`meets::SIDE`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub square: Square,
    /// None: only paint lies there.
    pub patch: Option<Patch>,
    pub islands: Vec<Island>,
    pub paint: Vec<Paint>,
}

/// A brick's roads and junctions on its ground.
pub struct Base<'a> {
    c: Cell,
    map: &'a Brick,
    own: &'a Ground,
    plan: Plan,
    land: Land<'a>,
    roads: Roads,
}

impl<'a> Base<'a> {
    /// `maps`: the brick's own first, then those of [`beside`]; `grounds`: its own first, then
    /// those of [`leans_on`]; both as far as there are any. `bricks`: which bricks there are, of
    /// `c` and those beside it.
    pub fn new(c: Cell, maps: &[&'a Brick], grounds: &'a [&'a Ground], bricks: BTreeSet<Cell>) -> Base<'a> {
        let plan = Plan::new(c, maps, bricks);
        let land = Land::new(c, maps[0], grounds);
        let edge = crate::world::grow(m7_open_format::frame_of(c).bbox(c), MARGIN);
        let roads = Roads::new(&plan.roads.iter().flat_map(|r| held(r, edge)).collect::<Vec<_>>(), &land);
        Base { c, map: maps[0], own: grounds[0], plan, land, roads }
    }

    fn made(&self, which: &BTreeSet<Square>) -> Vec<Piece> {
        let one = |p: meets::Piece| Piece { square: p.square, patch: (!p.within.is_empty()).then(|| self.roads.patch(&p, &self.land)), islands: p.islands, paint: p.paint };
        self.plan.pieces(which).into_iter().map(one).collect()
    }

    /// Its own squares, those that reach into other bricks (`edge`) or the others.
    fn squares(&self, edge: bool) -> BTreeSet<Square> {
        let b = m7_osm_format::frame_of(self.c).bbox(self.c);
        self.plan.touched(crate::world::grow(b, meets::SIDE)).into_iter().filter(|q| self.plan.owner(*q) == Some(self.c) && edge == (holders(self.c, *q).len() > 1)).collect()
    }

    /// Its own pieces that other bricks hold a part of.
    pub fn edge(&self) -> Vec<Piece> {
        self.made(&self.squares(true))
    }

    /// The bricks beside it that make a piece it holds a part of.
    pub fn owners(&self) -> BTreeSet<Cell> {
        let b = m7_osm_format::frame_of(self.c).bbox(self.c);
        let held = self.plan.touched(crate::world::grow(b, MARGIN)).into_iter().filter(|q| holders(self.c, *q).contains(&self.c));
        held.filter_map(|q| self.plan.owner(q)).filter(|o| *o != self.c).collect()
    }

    /// The brick's scene. `pieces`: its own [`Base::edge`] and that of each of its [`Base::owners`].
    pub fn scene(self, pieces: &[&[Piece]]) -> Scene {
        let (c, map) = (self.c, self.map);
        let mut s = empty(c);
        let inner = self.made(&self.squares(false));
        let mut held: Vec<&Piece> = pieces.iter().flat_map(|p| p.iter()).filter(|p| holders(c, p.square).contains(&c)).chain(&inner).collect();
        held.sort_by_key(|p| p.square);
        let (plan, land, roads) = (self.plan, self.land, self.roads);
        s.sea_level = if land.sea { 0.0 } else { NO_SEA };
        s.paint = plan.paved.iter().map(|q| Paint { pts: q.ring.clone(), width: 0.0, dash: [0.0; 2], kind: if meets::in_setts(q) { paint::SETTS } else { paint::SQUARE } }).collect();
        for p in held {
            s.patches.extend(p.patch.clone());
            s.islands.extend(p.islands.iter().cloned());
            s.paint.extend(p.paint.iter().cloned());
        }
        s.rails = roads.rails(&land, &plan);
        s.buildings = things::buildings(map, &plan.paved, &land, &roads);
        s.walls = things::walls(map, &self.own.steps, &land, &roads);
        s.cover = things::cover(map, &land);
        s.trees = things::trees(map, &self.own.tops, &land, &roads, &s.cover, &s.buildings, &s.walls);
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
}

/// The parts of a road in a box, with the bridges and tunnels that touch them from end to end
/// and what leads up to those.
fn held(r: &laid::Laid, b: [f64; 4]) -> Vec<laid::Laid> {
    /// So much of the road before a bridge and after it is there too [points]: twice what a
    /// road's height is the mean of, and room.
    const LEAD: usize = 45;
    let n = r.pts.len();
    let mut keep: Vec<bool> = r.pts.iter().map(|p| laid::meet(plan::bounds([p]), b)).collect();
    loop {
        let mut grew = false;
        for s in &r.spans {
            let (from, to) = (s.from.max(r.first) - r.first, (s.to - r.first).min(n - 1));
            if keep[from..=to].contains(&true) {
                let part = &mut keep[from.saturating_sub(LEAD)..=(to + LEAD).min(n - 1)];
                grew |= part.contains(&false);
                part.fill(true);
            }
        }
        if !grew {
            break;
        }
    }
    let some: Vec<usize> = (0..n).filter(|i| keep[*i]).collect();
    some.chunk_by(|a, b| *b == a + 1).filter(|p| p.len() >= 2).map(|p| r.cut(p[0], p[p.len() - 1])).collect()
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
