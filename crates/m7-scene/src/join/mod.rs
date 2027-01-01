//! The join: a brick of the game from its two folders. The map's shapes (`osm/`) say what is
//! where in plan, the open data (`open/`) how high it is and what stands there; here, and only
//! here, one is laid on the other, in memory. Every function takes the two readers' records
//! as they were read and returns the scene's; none keeps anything, and nothing is written.
//!
//! - [`Base`]: a brick's roads on its ground. Its junctions are made from it in pieces
//!   ([`meets`]): those that reach into other bricks first ([`Base::edge`]), then the brick's
//!   scene, whole ([`Base::scene`]).
//! - [`set_down`]: its finished terrain, its trees set on it.
//! - [`beside`], [`further`] and [`leans_on`]: the bricks round it whose records are read with its own
//!   ([`Records`]), since each folder stores everything once ([`round`]).
//! - [`decks`]: the level platforms of a brick and beside it.
//! - [`without`]: a map without what something of ours stands for, before any of this ([`houses_at`]).
//! - [`coarse`] and [`panorama`]: what is seen of a brick and of a level-9 cell from far.
//!
//! What is done otherwise than by default in some place stands in the bricks: a rule given to a
//! baker puts it there. What of ours stands in a place is given beside them ([`Records::clear`]). No place is
//! named here, and no file but the folders' is read.
//!
//! A brick follows from the folders' files alone, never from which others are loaded. What two
//! bricks both hold near their common edge comes out the same in both, since both have the
//! same shapes and the same ground there; a piece of a junction is made by one of them, its
//! owner, and read by the others.

mod clear;
mod far;
mod gone;
mod held;
mod houses;
mod kinds;
mod laid;
mod land;
mod meets;
mod near;
mod plan;
mod platforms;
mod roads;
mod round;
mod seat;
mod side;
mod signs;
mod things;

pub use houses::{left_open, Source, PLACE};
pub use far::{coarse, header, merged, of_surface, open_water, over_panorama, panorama, waters, Coarse, Lake};
pub use gone::{houses_at, without};
pub use kinds::{on_water, too_wide, KindArea};
pub use land::height_of;
pub use meets::{Square, REACH};
pub use near::MARGIN;
pub use platforms::decks;
pub use round::{Maps, Rim};
pub use things::{Unmapped, HIGHEST};

use crate::format::{Building, FrameRec, Grid, Island, Paint, Patch, Scene, TileRec, Wall, WorldExt, GRID_TILE, NO_SEA};
use crate::lattice::{Dense, Lattice};
use land::Land;
use m7_cells::geo::{Tangent, FRAME_LEVEL};
use m7_cells::s2cell::Cell;
use m7_open_format::Ground;
use m7_osm_format::{key, over, Brick};
use meets::Plan;
use near::Near;
use roads::Roads;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// The frame a cell's places are in, as a scene records it.
pub fn frame(c: Cell) -> FrameRec {
    let t = Tangent::of_cell(c.parent(FRAME_LEVEL));
    let f = m7_cells::s2frame::S2Frame::of(&t);
    FrameRec { lat0: t.lat0, lon0: t.lon0, ne: t.ne, nn: t.nn, p0: f.p0, ex: f.ex, ez: f.ez }
}

/// The terrain of a joined scene, all its ground in it (the coarse too). Sets down what stands on the measured ground where the finished terrain lies lower (beside
/// a road a steep bank is cut back): the trees, lamps and signs on it.
pub fn set_down(s: &mut Scene) -> crate::SceneTerrain {
    let mut terrain = crate::SceneTerrain::bare(s);
    terrain.lay_ground_set(s);
    for t in &mut s.trees {
        // (behind a wall on the earth it holds)
        let (x, z) = (t.p[0] as f64, t.p[2] as f64);
        let ground = terrain.ground_at(x, z);
        t.p[1] = terrain.ground_sets().fill_at(&terrain, x, z).map_or(ground, |y| y.max(ground)) as f32;
    }
    for p in &mut s.props {
        p.p[1] = terrain.height_at(p.p[0], p.p[2]);
    }
    terrain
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
        places: Vec::new(),
        panorama: Dense::default(),
        rough: Default::default(),
        world: WorldExt { frame: Some(frame(c)), ..Default::default() },
    }
}

/// The bridges of a map's lines (the railway's, the tracks') that come near brick `c`, as far as the maps
/// have them: a tunnel's two mouths are drawn each on its own.
fn bridges(c: Cell, maps: &Maps) -> Vec<m7_osm_format::Line> {
    let near = Near::of(c);
    let of = |f: for<'b> fn(&'b Brick) -> &'b Vec<m7_osm_format::Line>| round::joined(maps, f);
    of(|b| &b.lines).into_iter().chain(of(|b| &b.paths)).filter(|l| l.tags.is(key::OVER, over::BRIDGE) && near.meets(&plan::metres(&l.pts))).collect()
}

/// The bricks a bridge or tunnel near brick `c` goes on into, beyond those whose `maps` are at hand: to
/// be read too, until there are none.
pub fn further(c: Cell, maps: &Maps) -> Vec<Cell> {
    let f = m7_osm_format::frame_of(c);
    let mut ends = laid::open_ends(maps, &Near::of(c));
    for l in bridges(c, maps) {
        ends.extend(l.cut[0].then(|| l.pts[0]).into_iter().chain(l.cut[1].then(|| l.pts[l.pts.len() - 1])).map(|p| plan::metres(&[p])[0]));
    }
    // (a cut lies on a cell's side: the cells on both)
    let round = |p: plan::P2| (0..8).map(move |k| (k as f64 * std::f64::consts::FRAC_PI_4).sin_cos()).map(move |(s, t)| [p[0] + 0.05 * t, p[1] + 0.05 * s]);
    let cells: BTreeSet<Cell> = ends.into_iter().flat_map(round).map(|p| f.cell(p[0], p[1], c.level)).collect();
    cells.into_iter().filter(|o| maps.iter().all(|m| m.0 != *o) && o.parent(FRAME_LEVEL) == c.parent(FRAME_LEVEL)).collect()
}

/// The bricks on whose ground a bridge or tunnel of `c` ends that leaves what is read round `c`.
pub fn leans_on(c: Cell, maps: &Maps) -> Vec<Cell> {
    let (f, near) = (m7_open_format::frame_of(c), Near::of(c));
    let roads = laid::led(maps, &near).into_iter().flat_map(|p| plan::split(&p, 25.0));
    let ends = bridges(c, maps).into_iter().flat_map(|l| plan::metres(&[l.pts[0], l.pts[l.pts.len() - 1]]));
    let out: BTreeSet<Cell> = roads.chain(ends).filter(|p| near.distance(*p) > MARGIN - 4.0).map(|p| f.cell(p[0], p[1], c.level)).collect();
    out.into_iter().filter(|o| *o != c && o.parent(FRAME_LEVEL) == c.parent(FRAME_LEVEL)).collect()
}

/// The bricks round `c`, in its frame, whose map its roads and junctions are laid out from.
pub fn beside(c: Cell) -> Vec<Cell> {
    let f = m7_osm_format::frame_of(c);
    let b = crate::world::grow(f.bbox(c), meets::REACH);
    // (a brick is some 4 km wide)
    let steps = |a: f64, b: f64| (0..=8).map(move |i| a + (b - a) * i as f64 / 8.0);
    let out: BTreeSet<Cell> = steps(b[0], b[1]).flat_map(|x| steps(b[2], b[3]).map(move |z| f.cell(x, z, c.level))).collect();
    out.into_iter().filter(|o| *o != c && o.parent(FRAME_LEVEL) == c.parent(FRAME_LEVEL)).collect()
}

/// What is read for a brick: the files' records, whoever else is loaded.
pub struct Records<'r> {
    /// The maps of the brick, of those [`beside`] it and [`further`] on.
    pub maps: &'r Maps<'r>,
    /// The brick's ground, the rims of those beside it, and that of the bricks it [`leans_on`].
    pub ground: &'r Ground,
    pub rims: &'r [&'r Rim],
    pub past: Vec<Arc<Ground>>,
    /// Which bricks there are, of it and those beside it.
    pub bricks: BTreeSet<Cell>,
    /// Outlines something of ours stands on, near the brick: no tree grows there and no house is made of what the
    /// lidar shows there, as on a house of the map.
    pub clear: &'r [Vec<[f64; 2]>],
    /// Areas of ours of a kind of ground, the largest first: of those that lie over each other the last has the word.
    /// The brick's neighbours are to be given the same: all that come within [`REACH`] of a brick.
    pub kinds: &'r [KindArea],
}

/// What of ours says which trees grow in and round a brick, in its frame ([`Base::with_trees`]). Without it they are the
/// tops of the lidar, their kinds by chance.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trees {
    /// The areas, the largest first: of those that have a say in a tree the last has it, whole.
    pub areas: Vec<TreeArea>,
    pub lists: Vec<TreeList>,
}

/// Trees one by one, in the place of the lidar's in an outline (`crate::placed::Trees`).
#[derive(Clone, Debug, PartialEq)]
pub struct TreeList {
    /// Corners in turn [m].
    pub outline: Vec<[f64; 2]>,
    /// Each one's place, its height [m] and its kind.
    pub trees: Vec<([f64; 2], f64, u8)>,
}

/// The shares of the kinds of tree in an outline (`crate::tree_rules::Area`).
#[derive(Clone, Debug, PartialEq)]
pub struct TreeArea {
    /// Kinds and their shares, of 1.
    pub shares: Vec<(u8, f64)>,
    /// Kinds that do not grow higher there than this [m].
    pub to: Vec<(u8, f64)>,
    /// Whether it has a say outside woods too.
    pub any: bool,
    /// Corners in turn [m].
    pub outline: Vec<[f64; 2]>,
}

impl TreeArea {
    /// The shares for a top of this height: of a kind that does not grow so high, none. (To a hair more, as a top's
    /// tenths of a metre make a sum.)
    fn at(&self, height: f64) -> Vec<(u8, f64)> {
        let over = |k: u8| self.to.iter().any(|t| t.0 == k && height > t.1 + 1e-6);
        self.shares.iter().map(|&(k, share)| (k, if over(k) { 0.0 } else { share })).collect()
    }
}

/// The cells within a brick's margin of a square: those that hold a part of its piece.
fn holders(c: Cell, q: Square) -> BTreeSet<Cell> {
    let f = m7_osm_format::frame_of(c);
    let b = crate::world::grow(meets::box_of(q), MARGIN);
    let of = |a: f64, b: f64| [a, 0.5 * (a + b), b];
    of(b[0], b[1]).into_iter().flat_map(|x| of(b[2], b[3]).map(|z| f.cell(x, z, c.level))).collect()
}

/// Where brick `c` knows the ground as it was measured: in it and within [`MARGIN`] of it. Further off its scene has the
/// coarse ground alone.
pub fn known(c: Cell) -> impl Fn([f64; 2]) -> bool {
    let near = Near::of(c);
    move |p| near.holds(p)
}

/// A piece of a junction, made: a square of the frame ([`meets::SIDE`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub square: Square,
    /// None: only paint lies there.
    pub patch: Option<Arc<Patch>>,
    pub islands: Vec<Island>,
    pub paint: Vec<Paint>,
}

/// A brick's roads and junctions on its ground.
pub struct Base {
    c: Cell,
    /// Of the brick and [`MARGIN`] round it.
    map: Brick,
    plan: Plan,
    land: Land,
    roads: Roads,
    houses: Vec<Building>,
    mouths: Vec<things::Mouth>,
    /// The map's walls that stand, and the road points beside them.
    kept: (Vec<Wall>, held::Mapped),
    /// [`Records::clear`], and paving of ours.
    clear: Vec<Vec<[f64; 2]>>,
    /// How many of the last pieces of the map's land are [`Records::kinds`].
    laid: usize,
    trees: Trees,
}

impl Base {
    /// With the houses each place has by the common rule ([`Source::Common`]).
    pub fn new(c: Cell, r: Records) -> Base {
        Base::with_houses(c, r, &|_| Source::Common)
    }

    /// The same where `source` says whose houses a place has, a cell of level [`PLACE`]. Bricks that meet are to be
    /// given the same one: each draws the houses at their line.
    pub fn with_houses(c: Cell, r: Records, source: &dyn Fn(Cell) -> Source) -> Base {
        let near = Near::of(c);
        // (from here on a house is a house, whichever folder it is of)
        let maps = houses::in_use(c, r.maps, r.ground, r.rims, &r.past, source);
        let maps: Vec<(Cell, &Brick)> = maps.iter().map(|m| (m.0, &*m.1)).collect();
        let mut map = round::map(c, &maps);
        kinds::lay(&mut map, r.kinds);
        // (nothing grows on paving of ours, nor is a house made of what the lidar shows there)
        let yards = kinds::paved(r.kinds).filter(|a| near.meets(&[&a.outline[..], &a.outline[..1]].concat())).map(|a| a.outline.clone());
        let clear: Vec<Vec<[f64; 2]>> = r.clear.iter().cloned().chain(yards).collect();
        let mut land = Land::new(c, &map, round::ground(c, r.ground, r.rims), r.past, &r.bricks);
        let plan = Plan::new(c, &maps, r.bricks, r.kinds);
        houses::off_the_paving(&mut map, &plan.roads);
        // (the main roads first: the terrain lets a road's bank lie on those after it)
        let mut laid: Vec<_> = held(&plan.roads, &near);
        laid.sort_by_key(|r| r.class);
        let roads = Roads::new(&laid, things::rail_decks(&map), &land);
        // (measured over the ground before it is cut for them)
        let (mut houses, open): (Vec<Building>, Vec<bool>) = things::buildings(&map, &plan.paved, &land, &roads, &clear).into_iter().unzip();
        // (which walls stand is said on the ground as measured: a house behind one is not seated past it)
        let standing = things::standing(&map, &land, &roads);
        seat::seat(&mut houses, &open, &mut land, &roads, &standing);
        let mouths = things::mouths(&map, &mut land, &roads);
        let town = things::town(&map, plan.houses(), &land);
        let kept = things::walls(&map, &standing, &mut land, &roads, town);
        seat::found(&mut houses, &land);
        Base { c, map, plan, land, roads, houses, mouths, kept, clear, laid: r.kinds.len(), trees: Trees::default() }
    }

    /// With what of ours says which trees grow there. Only the brick's own scene has trees, so whoever asks for its
    /// junctions alone needs none.
    pub fn with_trees(self, trees: Trees) -> Base {
        Base { trees, ..self }
    }

    /// What the lidar shows in a town and the map does not have: a list to read, nothing drawn follows from it.
    pub fn unmapped(&self) -> Vec<Unmapped> {
        things::unmapped(&self.map, &self.plan.paved, &self.land, &self.roads, &self.clear)
    }

    fn made(&self, which: &BTreeSet<Square>) -> Vec<Piece> {
        let one = |p: &meets::Piece| Piece { square: p.square, patch: (!p.within.is_empty()).then(|| self.roads.patch(p, &self.land, |q| self.plan.yard(q)).into()), islands: p.islands.clone(), paint: p.paint.clone() };
        side::each(&self.plan.pieces(which), one)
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

    /// Its own pieces that no other brick holds a part of.
    pub fn inner(&self) -> Vec<Piece> {
        self.made(&self.squares(false))
    }

    /// Of [`Base::edge`], the pieces brick `c` holds a part of.
    pub fn shared(&self, c: Cell) -> Vec<Piece> {
        self.made(&self.squares(true).into_iter().filter(|q| holders(self.c, *q).contains(&c)).collect())
    }

    /// The bricks beside it that make a piece it holds a part of.
    pub fn owners(&self) -> BTreeSet<Cell> {
        let b = m7_osm_format::frame_of(self.c).bbox(self.c);
        let held = self.plan.touched(crate::world::grow(b, MARGIN)).into_iter().filter(|q| holders(self.c, *q).contains(&self.c));
        held.filter_map(|q| self.plan.owner(q)).filter(|o| *o != self.c).collect()
    }

    /// The brick's scene. `inner`: its [`Base::inner`]; `pieces`: its own [`Base::edge`] and that of each of its [`Base::owners`].
    pub fn scene(self, inner: Vec<Piece>, pieces: &[&[Piece]]) -> Scene {
        let (c, map) = (self.c, &self.map);
        let mut s = empty(c);
        let mut held: Vec<&Piece> = pieces.iter().flat_map(|p| p.iter()).filter(|p| holders(c, p.square).contains(&c)).chain(&inner).collect();
        held.sort_by_key(|p| p.square);
        let (plan, land, mut roads, (mapped, holds)) = (self.plan, self.land, self.roads, self.kept);
        let holding = held::walls(&mut roads, &land, &plan, plan.houses(), &holds, things::town(map, plan.houses(), &land), things::on_track(map));
        s.sea_level = if land.sea { 0.0 } else { NO_SEA };
        s.paint = plan.paved.iter().filter_map(|q| Some(Paint { pts: q.ring.clone(), width: 0.0, dash: [0.0; 2], kind: meets::paint_of(q)? })).collect();
        for p in held {
            s.patches.extend(p.patch.clone());
            s.islands.extend(p.islands.iter().cloned());
            s.paint.extend(p.paint.iter().cloned());
        }
        let clear = clear::Clear::new(&roads, &plan, &s.patches);
        s.rails = clear.rails(things::rails_beside(map, &land, &roads, &plan));
        s.buildings = self.houses;
        s.walls = clear.walls(holding, false);
        s.walls.extend(clear.walls(mapped, true));
        s.cover = things::cover(map, &land);
        s.trees = things::trees(&m7_osm_format::frame_of(c), map, &land.ground.tops, &land, &roads, &s.cover, &s.buildings, &s.walls, &self.clear, &self.trees, self.laid);
        s.walls.extend(clear.walls(roads.walls(), false));
        s.walls.extend(clear.walls(things::bollards(map, &land, &roads, &plan), false));
        (s.railway, s.minor, s.scenery) = things::lines(map, &land, &roads, &self.mouths);
        s.walls.extend(clear.walls(things::wings(&s.scenery, &land, &roads), false));
        s.props = things::props(map, &land, &roads);
        let (signs, names) = signs::signs(map, &land, &roads, &plan, &s.walls, things::town(map, plan.houses(), &land));
        s.props.extend(signs);
        s.places = names;
        s.grid.fine = fine(&land);
        s.world.tile = Some(TileRec { face: c.face, level: c.level, i: c.i, j: c.j, margin: MARGIN });
        s.structures = things::culverts(map, &roads, &plan);
        s.world.roads = roads.pieces;
        s.structures.extend(roads.structures);
        s.roads = roads.roads;
        s
    }
}

/// The parts of the roads `near` a brick, with the bridges and tunnels that touch them from end to end
/// and what leads up to those, on their own road or on those that go on where it ends. A road that leaves and
/// comes back stays one road, with its bend: the terrain takes two roads side by side for two, the legs of a
/// hairpin for one.
fn held(roads: &[laid::Laid], near: &Near) -> Vec<laid::Laid> {
    /// So much of the road before a bridge and after it is there too [points]: twice what a
    /// road's height is the mean of, and room.
    const LEAD: usize = 45;
    let mut keep: Vec<Vec<bool>> = roads.iter().map(|r| r.pts.iter().map(|p| near.holds(*p)).collect()).collect();
    let whole = |n: usize| {
        let r: &laid::Laid = &roads[n];
        [(r.ends()[0], r.pts[0]), (r.ends()[1], r.pts[r.pts.len() - 1])].map(|(whole, p)| whole.then(|| roads::end_key(p)))
    };
    let long = |n: usize| roads[n].pts.len() - 1;
    let mut at: HashMap<[i64; 2], Vec<(usize, bool)>> = HashMap::new();
    (0..roads.len()).for_each(|n| whole(n).iter().zip([true, false]).for_each(|(p, first)| p.iter().for_each(|p| at.entry(*p).or_default().push((n, first)))));
    let mut left: Vec<(usize, usize, usize)> = roads.iter().enumerate().flat_map(|(n, r)| r.spans.iter().map(move |s| (n, s.from.max(r.first) - r.first, (s.to - r.first).min(r.pts.len() - 1)))).collect();
    loop {
        let (now, later): (Vec<_>, Vec<_>) = left.into_iter().partition(|(n, a, b)| keep[*n][*a..=*b].contains(&true));
        if now.is_empty() {
            break;
        }
        for (n, a, b) in now {
            keep[n][a.saturating_sub(LEAD)..=(b + LEAD).min(long(n))].fill(true);
            // (what is left of it past the road's own end)
            for (p, far) in whole(n).into_iter().zip([a, long(n) - b]) {
                for (o, first, left) in laid::onward(p, LEAD.saturating_sub(far) as u32, &at, |n| (long(n) as u32, whole(n))) {
                    let (long, left) = (long(o), left as usize);
                    keep[o][if first { 0..=left.min(long) } else { long.saturating_sub(left)..=long }].fill(true);
                }
            }
        }
        left = later;
    }
    let part = |(r, keep): (&laid::Laid, Vec<bool>)| {
        let ends = keep.iter().position(|k| *k).zip(keep.iter().rposition(|k| *k));
        ends.filter(|(a, b)| a < b).map(|(a, b)| r.cut(a, b))
    };
    roads.iter().zip(keep).filter_map(part).collect()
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
