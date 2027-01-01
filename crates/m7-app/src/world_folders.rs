//! The world's two folders of scene bricks, read side by side: `osm/` (the map alone) and
//! `open/` (the open data alone), each with its own index, lists and licence. A cell's
//! records are read from each, checked against that folder's list, and joined in memory
//! (`m7_scene::join`).

use crate::landmarks::Region;
use crate::{region_ground, region_trees};
use crate::lot_brick::{Standing, LOT, NO_PLATFORM};
use crate::world_store::read_object;
use m7_scene::decks::Deck;
use m7_scene::join::{self, Coarse, Rim};
use m7_scene::lattice::Dense;
use m7_scene::metadata;
use m7_scene::overrides;
use m7_scene::s2cell::Cell;
use m7_scene::Scene;
use m7_scene::object::{self, Kind, Named};
use m7_open_format::{Far, Ground, Kind as Open};
use m7_osm_format::{Brick as Map, Kind as Osm};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// The objects of one folder in a region: cell and kind to checksum.
type Rows<K> = HashMap<(u64, K), u64>;
/// The last few made of something, the oldest let go first.
pub type Held<T, K = Cell> = Mutex<Vec<(K, Slot<T>)>>;
/// Lakes by their numbers in the map, each with a box round it.
type LakeBoxes = Vec<(u64, [f64; 4])>;
type Slot<T> = Arc<OnceLock<Result<Arc<T>, String>>>;

/// The two folders' objects in one level-5 cell, whose frame they are in, and the far ground seen
/// from its bricks over its sides.
pub struct Folders {
    root: PathBuf,
    cell: Cell,
    osm: Rows<Osm>,
    open: Rows<Open>,
    maps: Held<Map>,
    /// The bricks' maps as they are read, and those that something of ours stands in the place of a part of.
    bricks: Held<Map>,
    thinned: Held<Map>,
    /// What of ours stands in the region (`landmarks`): worked out when the first brick is joined.
    landmarks: OnceLock<Region>,
    /// What of ours says which trees grow in it, worked out then too.
    trees: OnceLock<region_trees::Region>,
    /// And what kind of ground lies where in it.
    kinds: OnceLock<region_ground::Region>,
    rims: Held<Rim>,
    fars: Held<Far>,
    /// By the brick that makes them and the one they are for (itself: all of them).
    edges: Held<Vec<join::Piece>, [Cell; 2]>,
    coarse: Held<Coarse>,
    /// The levels of lakes by their numbers in the map, and from how many nodes each was read.
    lakes: Held<Option<(f64, usize)>, u64>,
    /// Where the lakes of a level-9 cell lie: asked of cells without ground too, for which no map is kept.
    lake_boxes: Held<LakeBoxes>,
    panoramas: Held<Dense>,
}

/// How many are kept of each: the cells of a far view (its level-9 cell's sixteen bricks and
/// those round them), and the level-9 cells that meet at a corner, twice.
const COARSE_HELD: usize = 48;
const FAR_HELD: usize = 8;
/// The maps, the edges' grounds and the junctions shared with neighbours of the bricks round the
/// car: a brick and the eight beside it, for a few bricks joined at once.
const NEAR_HELD: usize = 32;
/// The lakes and ponds of the bricks seen at once.
const LAKES_HELD: usize = 512;
/// So many nodes of a lake's surface tell its level [16 m nodes]: a quarter of a square kilometre.
const SURFACE: usize = 1000;
/// How far past a region's bricks its far ground is seen [m]: as far as the bakers give it.
const FAR_VIEW: f64 = 32_000.0;

fn index(root: &Path, folder: &str) -> Result<Vec<Cell>, String> {
    object::index_of(&read_object(root, &format!("{folder}/{}", object::INDEX))?)
}

/// Whether both folders are at `root`.
pub fn are_at(root: &Path) -> bool {
    [m7_osm_format::FOLDER, m7_open_format::FOLDER].iter().all(|f| index(root, f).is_ok())
}

/// The level-5 cells that have ground (the open data's): without it nothing is drawn.
pub fn cells(root: &Path) -> Result<Vec<Cell>, String> {
    index(root, m7_open_format::FOLDER).map_err(|e| format!("{}: {e}", root.display()))
}

fn rows<K: Kind>(root: &Path, c: Cell) -> Result<Rows<K>, String> {
    let rel = object::List::<K>::path(c);
    let l = object::List::<K>::from_bytes(&read_object(root, &rel)?).map_err(|e| format!("{rel}: {e}"))?;
    Ok(l.rows.into_iter().map(|r| ((r.id, r.kind), r.sum)).collect())
}

fn read<K: Kind>(root: &Path, rows: &Rows<K>, kind: K, c: Cell) -> Result<Option<object::Object<K>>, String> {
    let Some(&sum) = rows.get(&(c.id(), kind)) else { return Ok(None) };
    let rel = object::path(kind, c, sum);
    let b = read_object(root, &rel)?;
    let o = object::Object::<K>::from_bytes(&b).map_err(|e| format!("{rel}: {e}"))?;
    if object::Object::<K>::checksum(&b) != sum || o.cell != c || o.kind != kind {
        return Err(format!("{rel}: not the object listed"));
    }
    Ok(Some(o))
}

/// What is kept of cell `c`, else made: once, whoever else asks waits for it. A failure is not
/// kept.
pub fn held<T, K: PartialEq + Copy>(all: &Held<T, K>, most: usize, c: K, make: impl FnOnce() -> Result<T, String>) -> Result<Arc<T>, String> {
    let slot = {
        let mut v = all.lock().unwrap();
        match v.iter().find(|h| h.0 == c) {
            Some(h) => h.1.clone(),
            None => {
                let s = Slot::default();
                v.push((c, s.clone()));
                if v.len() > most {
                    v.remove(0);
                }
                s
            }
        }
    };
    let out = slot.get_or_init(|| make().map(Arc::new)).clone();
    if out.is_err() {
        all.lock().unwrap().retain(|h| !Arc::ptr_eq(&h.1, &slot));
    }
    out
}

/// The cells round `c` in its frame.
fn round(c: Cell) -> impl Iterator<Item = Cell> {
    c.neighbours().into_iter().flatten().filter(move |n| n.parent(object::LIST_LEVEL) == c.parent(object::LIST_LEVEL))
}

fn by_cell(maps: &[(Cell, Arc<Map>)]) -> Vec<(Cell, &Map)> {
    maps.iter().map(|m| (m.0, &*m.1)).collect()
}

/// The heights of a brick, as it has them before anything is laid on its ground: the measured ones, and in the holes of the
/// survey the coarser model's (`join::height_of`).
pub(crate) struct Measured(Ground, m7_scene::s2frame::S2Frame);

impl Measured {
    pub fn of(g: Ground, frame: m7_scene::s2frame::S2Frame) -> Measured {
        Measured(g, frame)
    }

    /// The height at a place of the frame [m above the sea], between the four nodes round it; NaN where one has none, which
    /// is open water.
    pub fn at(&self, p: [f64; 2]) -> f64 {
        let q = p.map(|v| v / m7_open_format::NODE);
        let [i, k] = q.map(f64::floor);
        let (s, t) = (q[0] - i, q[1] - k);
        let four = [(0, 0, (1.0 - s) * (1.0 - t)), (1, 0, s * (1.0 - t)), (0, 1, (1.0 - s) * t), (1, 1, s * t)];
        // (a node that has no share need not be there)
        let node = |(a, b, share): (i64, i64, f64)| if share == 0.0 { 0.0 } else { join::height_of(&self.0, &self.1, i as i64 + a, k as i64 + b).map_or(f64::NAN, |v| share * v) };
        four.map(node).iter().sum()
    }
}

impl Folders {
    /// The objects of level-5 cell `c`. A cell the map's folder does not list has a map with
    /// nothing in it.
    pub fn read(root: &Path, c: Cell) -> Result<Folders, String> {
        let osm = if index(root, m7_osm_format::FOLDER)?.contains(&c) { rows(root, c)? } else { Rows::new() };
        let mut open: Rows<Open> = rows(root, c)?;
        let f = m7_open_format::frame_of(c);
        let bricks = open.keys().filter(|k| k.1 == Open::Ground).filter_map(|k| Cell::from_id(k.0));
        let seen: Vec<[f64; 4]> = bricks.map(|b| m7_scene::world::grow(f.bbox(b), FAR_VIEW)).collect();
        let there = index(root, m7_open_format::FOLDER)?;
        for n in c.neighbours().into_iter().flatten().filter(|n| there.contains(n)) {
            let near = |id: u64| Cell::from_id(id).filter(|n| n.level == m7_open_format::FAR_LEVEL).is_some_and(|n| {
                let b = f.bbox(n);
                seen.iter().any(|s| b[0] < s[1] && b[1] > s[0] && b[2] < s[3] && b[3] > s[2])
            });
            match rows(root, n) {
                Ok(r) => open.extend(r.into_iter().filter(|((id, kind), _)| *kind == Open::Far && near(*id))),
                // (the region is driven without the hills beyond)
                Err(e) => bevy::log::warn!("{}: the far ground in level-5 cell {} is left out: {e}", root.display(), n.token()),
            }
        }
        Ok(Folders { root: root.into(), cell: c, osm, open, maps: Mutex::default(), bricks: Mutex::default(), thinned: Mutex::default(), landmarks: OnceLock::new(), trees: OnceLock::new(), kinds: OnceLock::new(), rims: Mutex::default(), fars: Mutex::default(), edges: Mutex::default(), coarse: Mutex::default(), lakes: Mutex::default(), lake_boxes: Mutex::default(), panoramas: Mutex::default() })
    }

    /// The set they are of.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The cells of a kind of the open data's folder.
    fn cells_of(&self, kind: Open) -> BTreeSet<Cell> {
        self.open.keys().filter(|k| k.1 == kind).filter_map(|k| Cell::from_id(k.0)).collect()
    }

    pub fn bricks(&self) -> BTreeSet<Cell> {
        self.cells_of(Open::Ground)
    }

    pub fn far_cells(&self) -> BTreeSet<Cell> {
        self.cells_of(Open::Far).into_iter().filter(|c| c.level == m7_open_format::FAR_LEVEL).collect()
    }

    /// The checksums of a cell's objects, one of each folder (0: that folder has none); None
    /// where there is no ground.
    pub fn sums(&self, c: Cell) -> Option<(u64, u64)> {
        let (osm, open) = if c.level == object::LEVEL { (Osm::Map, Open::Ground) } else { (Osm::Far, Open::Far) };
        Some((self.osm.get(&(c.id(), osm)).copied().unwrap_or(0), *self.open.get(&(c.id(), open))?))
    }

    /// The ground of brick `c`, without the houses in it that a landmark stands in the place of. Every join asks here, as
    /// for the map ([`Folders::map`]).
    fn ground(&self, c: Cell) -> Result<Option<Ground>, String> {
        let mut ground = read(&self.root, &self.open, Open::Ground, c)?.map(|o| Ground::of(&o)).transpose()?;
        if let Some(g) = ground.as_mut().filter(|g| !g.houses.is_empty()) {
            join::left_open(&mut g.houses, c, &self.landmarks()?.shapes(c)?, &*self.raw(c)?, &*self.map(c)?);
        }
        Ok(ground)
    }

    /// The heights of brick `c`; None where it has no ground. Read anew each time.
    pub(crate) fn measured(&self, c: Cell) -> Result<Option<Measured>, String> {
        Ok(self.ground(c)?.map(|g| Measured::of(g, m7_open_format::frame_of(c))))
    }

    /// The level platforms that come near brick `c`, its own and those of the bricks beside it.
    fn decks(&self, c: Cell) -> Result<Vec<Deck>, String> {
        let one = |n: Cell| Ok(read(&self.root, &self.open, Open::Platforms, n)?.map(|o| m7_open_format::platform::of(&o)).transpose()?.map(|p| (n, p)));
        let all = round(c).chain([c]).filter_map(|n| one(n).transpose()).collect::<Result<Vec<_>, String>>()?;
        Ok(join::decks(c, &all))
    }

    /// The lot with its middle at `p` (latitude, longitude), or why nothing carries it there.
    pub fn stands(&self, p: [f64; 2]) -> Result<Standing, String> {
        let c = Cell::of_latlon(p[0], p[1], object::LEVEL);
        let q = m7_open_format::frame_of(self.cell).local_of(m7_scene::s2cell::xyz_of_latlon(p[0], p[1]));
        Standing::on(&self.decks(c)?, c, p, q)
    }

    /// Whether the map says anything of a brick here.
    pub fn has_map(&self) -> bool {
        self.osm.keys().any(|k| k.1 == Osm::Map)
    }

    /// What of ours stands in the region. An error where a text file that says so did not answer yet.
    pub(crate) fn landmarks(&self) -> Result<&Region, String> {
        if self.landmarks.get().is_none() {
            let places = crate::overrides::places(&self.root)?;
            let grounded = |c: Cell| self.open.contains_key(&(c.id(), Open::Ground));
            let _ = self.landmarks.set(Region::of(self.cell, m7_open_format::frame_of(self.cell), places, &grounded));
        }
        Ok(self.landmarks.get().expect("just set"))
    }

    /// What of ours grows in and round brick `c`. Only the brick's own scene has trees, so only `brick` asks.
    fn trees(&self, c: Cell) -> Result<join::Trees, String> {
        if self.trees.get().is_none() {
            let places = crate::overrides::places(&self.root)?;
            let _ = self.trees.set(region_trees::Region::of(self.cell, m7_open_format::frame_of(self.cell), places));
        }
        self.trees.get().expect("just set").trees(c)
    }

    /// The areas of ours of a kind of ground that come within `by` metres of cell `c`.
    fn kinds(&self, c: Cell, by: f64) -> Result<Vec<join::KindArea>, String> {
        let frame = m7_open_format::frame_of(self.cell);
        if self.kinds.get().is_none() {
            let _ = self.kinds.set(region_ground::Region::of(self.cell, frame, &*crate::overrides::places(&self.root)?));
        }
        // (by the maps of the bricks it lies in and of those near it, whose coast may be the nearest)
        let wet = |outline: &[[f64; 2]]| {
            let b = m7_scene::world::grow(crate::landmarks::bounds(outline), join::REACH);
            let maps = frame.cells_in(b, object::LEVEL, 100.0).into_iter().map(|n| Ok((n, self.raw(n)?))).collect::<Result<Vec<_>, String>>()?;
            Ok(join::on_water(&by_cell(&maps), outline))
        };
        self.kinds.get().expect("just set").kinds(c, by, &wet)
    }

    /// The same once a brick has been joined, without reading anything.
    pub(crate) fn known(&self) -> Option<&Region> {
        self.landmarks.get()
    }

    /// The map of brick `c` as everything is laid out from it: without what a landmark stands for. Every join asks
    /// here, for the bricks beside its own too, so a road or a tree by the line between two bricks is the same in both.
    fn map(&self, c: Cell) -> Result<Arc<Map>, String> {
        let gone = self.landmarks()?.gone(c, &|n| self.raw(n))?;
        if gone.is_empty() {
            return self.raw(c);
        }
        held(&self.thinned, NEAR_HELD, c, || Ok(join::without(&*self.raw(c)?, &gone.houses, &gone.walls).0))
    }

    /// The map of brick `c` as the bricks have it.
    pub(crate) fn raw(&self, c: Cell) -> Result<Arc<Map>, String> {
        held(&self.bricks, NEAR_HELD, c, || self.read_map(c))
    }

    /// Reads the map of each brick whose cell meets the box `b` (x0, x1, z0, z1), one after another;
    /// none of them is kept.
    pub fn maps_in(&self, b: [f64; 4], mut each: impl FnMut(&Map)) -> Result<(), String> {
        let f = m7_open_format::frame_of(self.cell);
        let mut cells: Vec<Cell> = self.osm.keys().filter(|k| k.1 == Osm::Map).filter_map(|k| Cell::from_id(k.0)).collect();
        cells.sort();
        for c in cells {
            let o = f.bbox(c);
            if o[0] <= b[1] && o[1] >= b[0] && o[2] <= b[3] && o[3] >= b[2] {
                if let Some(o) = read(&self.root, &self.osm, Osm::Map, c)? {
                    each(&Map::read(&o)?);
                }
            }
        }
        Ok(())
    }

    /// What the bricks beside brick `c` need of its ground; None where it has none.
    fn rim(&self, c: Cell) -> Result<Option<Arc<Rim>>, String> {
        if !self.open.contains_key(&(c.id(), Open::Ground)) {
            return Ok(None);
        }
        held(&self.rims, NEAR_HELD, c, || Ok(self.ground(c)?.map(|g| Rim::of(c, &g)).unwrap_or_default())).map(Some)
    }

    /// Brick `c`'s roads and junctions; None where there is no ground.
    fn base(&self, c: Cell) -> Result<Option<join::Base>, String> {
        let Some(ground) = self.ground(c)? else { return Ok(None) };
        held(&self.rims, NEAR_HELD, c, || Ok(Rim::of(c, &ground)))?;
        // (only the records of the bricks beside it: none of them is built for this)
        let beside = join::beside(c);
        let mut maps: Vec<(Cell, Arc<Map>)> = Vec::new();
        let mut next: Vec<Cell> = std::iter::once(c).chain(beside.iter().copied()).collect();
        while !next.is_empty() {
            for n in next {
                maps.push((n, self.map(n)?));
            }
            next = join::further(c, &by_cell(&maps));
        }
        let maps = by_cell(&maps);
        let rims = beside.iter().filter_map(|n| self.rim(*n).transpose()).collect::<Result<Vec<_>, _>>()?;
        let past = join::leans_on(c, &maps).into_iter().filter_map(|n| self.ground(n).transpose()).map(|g| g.map(Arc::new)).collect::<Result<_, _>>()?;
        let bricks = beside.into_iter().chain([c]).filter(|n| self.open.contains_key(&(n.id(), Open::Ground))).collect();
        let rims: Vec<&Rim> = rims.iter().map(|r| &**r).collect();
        let clear = self.landmarks()?.clear(c)?;
        let kinds = self.kinds(c, join::REACH)?;
        Ok(Some(join::Base::new(c, join::Records { maps: &maps, ground: &ground, rims: &rims, past, bricks, clear: &clear, kinds: &kinds })))
    }

    /// The pieces of junctions brick `c` makes that others hold a part of, those for `on` at least. Where
    /// `c` is being joined itself they are its own, once it has them: its roads are worked out once.
    fn edge(&self, c: Cell, on: Cell) -> Result<Arc<Vec<join::Piece>>, String> {
        let joined = self.edges.lock().unwrap().iter().any(|h| h.0 == [c, c]);
        held(&self.edges, NEAR_HELD, [c, if joined { c } else { on }], || {
            let of = |b: join::Base| if joined { b.edge() } else { b.shared(on) };
            Ok(self.base(c)?.map(of).unwrap_or_default())
        })
    }

    /// Brick `c` joined; None where there is no ground. The junctions at its edges that a
    /// brick beside it makes are made here if that one is not loaded yet, from its files.
    pub fn brick(&self, c: Cell) -> Result<Option<Scene>, String> {
        if !self.open.contains_key(&(c.id(), Open::Ground)) {
            return Ok(None);
        }
        // (asked for side by side: a list and a model that do not answer are waited for once, not one after the other)
        let (trees, models) = (self.trees(c), self.landmarks()?.near(c));
        let trees = match (trees, models) {
            (Ok(t), Ok(_)) => t,
            (t, m) => return Err([t.err(), m.err()].into_iter().flatten().collect::<Vec<_>>().join("; ")),
        };
        // (its own edges first: the bricks beside it wait for them)
        let mut base = None;
        let mine = held(&self.edges, NEAR_HELD, [c, c], || {
            base = self.base(c)?;
            Ok(base.as_ref().map(join::Base::edge).unwrap_or_default())
        })?;
        let Some(base) = (if base.is_some() { base } else { self.base(c)? }) else { return Ok(None) };
        let base = base.with_trees(trees);
        let owners = base.owners();
        // (each of the others is a brick's roads and junctions: side by side, and with its
        // own, where there are threads)
        #[cfg(not(target_arch = "wasm32"))]
        let (inner, beside) = std::thread::scope(|sc| {
            let of: Vec<_> = owners.iter().map(|o| sc.spawn(|| self.edge(*o, c))).collect();
            let inner = base.inner();
            (inner, of.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("a brick beside it could not be joined".into()))).collect::<Vec<_>>())
        });
        #[cfg(target_arch = "wasm32")]
        let (inner, beside) = (base.inner(), owners.iter().map(|o| self.edge(*o, c)).collect::<Vec<_>>());
        let pieces = std::iter::once(Ok(mine)).chain(beside).collect::<Result<Vec<_>, _>>()?;
        let mut scene = base.scene(inner, &pieces.iter().map(|p| p.as_slice()).collect::<Vec<_>>());
        scene.world.decks = self.decks(c)?;
        Ok(Some(scene))
    }

    /// The map of level-9 cell `c` seen from far.
    fn far_map(&self, c: Cell) -> Result<Arc<Map>, String> {
        held(&self.maps, FAR_HELD, c, || self.read_far_map(c))
    }

    /// The same read anew, kept by who asks (the globe's map).
    pub(crate) fn read_far_map(&self, c: Cell) -> Result<Map, String> {
        Ok(read(&self.root, &self.osm, Osm::Far, c)?.map(|o| Map::read(&o)).transpose()?.unwrap_or_default())
    }

    /// The map of brick `c` as the bricks have it, read anew.
    pub(crate) fn read_map(&self, c: Cell) -> Result<Map, String> {
        Ok(read(&self.root, &self.osm, Osm::Map, c)?.map(|o| Map::read(&o)).transpose()?.unwrap_or_default())
    }

    /// The far ground of `c`, read anew.
    pub(crate) fn read_far(&self, c: Cell) -> Result<Far, String> {
        Ok(read(&self.root, &self.open, Open::Far, c)?.map(|o| Far::of(&o)).transpose()?.unwrap_or_default())
    }

    fn far(&self, c: Cell) -> Result<Arc<Far>, String> {
        held(&self.fars, COARSE_HELD, c, || self.read_far(c))
    }

    /// The far ground of `c` and of the cells round it, its own first. (A level-9 cell's is on arc
    /// seconds, the same in every frame; a brick's on its frame's own nodes.)
    fn far_grounds(&self, c: Cell) -> Result<Vec<Arc<Far>>, String> {
        let same = |n: &Cell| c.level == m7_open_format::FAR_LEVEL || n.parent(object::LIST_LEVEL) == c.parent(object::LIST_LEVEL);
        std::iter::once(c).chain(c.neighbours().into_iter().flatten().filter(same)).map(|c| self.far(c)).collect()
    }

    /// The lakes of the map of level-9 cell `c` seen from far: each one's number and the box round its part there.
    fn lakes_in(&self, c: Cell) -> Result<Arc<LakeBoxes>, String> {
        held(&self.lake_boxes, LAKES_HELD, c, || {
            let map = self.far_map(c)?;
            let ids: BTreeSet<u64> = map.waters.iter().map(|w| w.id).collect();
            Ok(ids.into_iter().filter_map(|id| Some((id, join::Lake::of(&[(c, &*map)], id)?.bounds()))).collect())
        })
    }

    /// Whether a lake whose surface was measured may come into level-11 cell `c`.
    fn has_lake(&self, c: Cell) -> Result<bool, String> {
        let b = m7_open_format::frame_of(self.cell).bbox(c);
        let nines: BTreeSet<Cell> = round(c).chain([c]).map(|n| n.parent(m7_osm_format::FAR_LEVEL)).collect();
        for n in nines {
            for (id, o) in self.lakes_in(n)?.iter() {
                if o[0] <= b[1] && o[1] >= b[0] && o[2] <= b[3] && o[3] >= b[2] && join::of_surface(self.lake(*id, vec![n])?) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// What is seen from far of level-11 cell `c`; None where nothing was measured and no such lake lies.
    pub fn coarse(&self, c: Cell) -> Result<Option<Arc<Coarse>>, String> {
        let listed = self.open.contains_key(&(c.id(), Open::Far));
        if !listed && !self.has_lake(c)? {
            return Ok(None);
        }
        held(&self.coarse, COARSE_HELD, c, || {
            let of: BTreeSet<Cell> = round(c).chain([c]).map(|n| n.parent(m7_osm_format::FAR_LEVEL)).collect();
            let maps = of.into_iter().map(|n| Ok((n, self.far_map(n)?))).collect::<Result<Vec<_>, String>>()?;
            let grounds = self.far_grounds(c)?;
            let grounds: Vec<&Far> = grounds.iter().map(|g| &**g).collect();
            // (its nodes go one past the cell)
            let kinds = self.kinds(c, 2.0 * m7_open_format::FAR_NODE)?;
            let mut failed = None;
            let made = join::coarse(c, &by_cell(&maps), grounds[0], &grounds[1..], &self.decks(c)?, &kinds, |id| {
                let nines = maps.iter().filter(|(_, m)| m.waters.iter().any(|w| w.id == id)).map(|m| m.0).collect();
                self.lake(id, nines).map_err(|e| failed = Some(e)).ok().flatten()
            });
            failed.map_or(Ok(made), Err)
        })
        // (a lake's box may come into a cell that the lake itself does not)
        .map(|k| Some(k).filter(|k| listed || !k.far.is_empty()))
    }

    /// The level of the lake `id`, which lies in the level-9 cells `nines` and maybe in more: that of
    /// the first of its bricks to have measured enough of it, else of the one that measured most.
    /// None where none did.
    fn lake(&self, id: u64, nines: Vec<Cell>) -> Result<Option<(f64, usize)>, String> {
        held(&self.lakes, LAKES_HELD, id, || {
            let (mut parts, mut next, mut asked) = (Vec::new(), nines, BTreeSet::new());
            while let Some(c) = next.pop() {
                if !asked.insert(c) {
                    continue;
                }
                let m = self.far_map(c)?;
                if m.waters.iter().any(|w| w.id == id) {
                    parts.push((c, m));
                    next.extend(round(c));
                }
            }
            parts.sort_by_key(|p| p.0);
            let Some(lake) = join::Lake::of(&by_cell(&parts), id) else { return Ok(None) };
            let (f, b) = (m7_open_format::frame_of(self.cell), lake.bounds());
            let on = |c: &Cell| {
                let o = f.bbox(*c);
                o[0] <= b[1] && o[1] >= b[0] && o[2] <= b[3] && o[3] >= b[2]
            };
            let mut most: Option<(f64, usize)> = None;
            for c in self.bricks().into_iter().filter(on) {
                let Some(l) = lake.level(&*self.far(c)?) else { continue };
                if most.is_none_or(|m| l.1 > m.1) {
                    most = Some(l);
                }
                if l.1 >= SURFACE {
                    break;
                }
            }
            Ok(most)
        })
        .map(|l| *l)
    }

    /// The panorama of level-9 cell `c`.
    pub fn panorama(&self, c: Cell) -> Result<Option<Arc<Dense>>, String> {
        if !self.open.contains_key(&(c.id(), Open::Far)) {
            return Ok(None);
        }
        held(&self.panoramas, FAR_HELD, c, || Ok(join::panorama(&m7_open_format::frame_of(self.cell), c, &self.far_grounds(c)?.iter().map(|g| &**g).collect::<Vec<_>>()))).map(Some)
    }

    /// The header of level-9 cell `c`.
    pub fn header(&self, c: Cell) -> Result<Scene, String> {
        let water = self.panorama(c)?.is_some_and(|p| join::open_water(&p));
        Ok(join::header(self.cell, c, &*self.far_map(c)?, water))
    }
}

/// `--check-bricks` of the two folders at `root`: every list and object their indexes name is
/// there, whole, under its own name; each folder has its licence, this version's text and what
/// the baker added for a source that text does not name; no list lies there that its index does
/// not name, and no file of another format. What we chose for the game, `metadata/`, may be beside
/// them, and so may the overrides, `overrides/`; each is right where it is (`metadata::faults`,
/// `overrides::faults`), and the game reads what it takes of the overrides. Any other folder or file is a fault. Every fault is named (of a folder whose index or list
/// does not read, that one). The cells one folder has and the other has not are named too, as no
/// fault: the two are baked apart, the map as far as its extract goes, the ground from far as far
/// as it is seen, and a map with nothing in a cell has no object there.
pub fn check_whole(root: &Path) -> Result<String, String> {
    let mut faults = Vec::new();
    let osm = check_set::<Osm>(root, m7_osm_format::LICENCE, &mut faults);
    let open = check_set::<Open>(root, m7_open_format::LICENCE, &mut faults);
    let cells = index(root, Open::HOME).unwrap_or_default();
    faults.extend(metadata::faults(root, &cells));
    faults.extend(cells.iter().flat_map(|c| in_the_air(root, *c)));
    faults.extend(overrides::faults(&root.join(overrides::FOLDER)));
    faults.extend(crate::overrides::read_set(root).1);
    let ours = |f: &str| {
        // (what is wrong in these three is said above)
        let known = [Osm::HOME, Open::HOME, overrides::FOLDER].iter().any(|s| f.strip_prefix(s).is_some_and(|r| r.starts_with('/')));
        known || f == metadata::LICENCE_FILE || metadata::cell_of(f).is_some()
    };
    faults.extend(crate::world_bricks::files_under(root).into_iter().filter(|f| !ours(f)).map(|f| format!("{f}: not a file of osm/, open/, metadata/ or overrides/")));
    if !faults.is_empty() {
        return Err(format!("{}: {} faults:\n  {}", root.display(), faults.len(), faults.join("\n  ")));
    }
    let of = |s: &Listed| format!("{} objects, {:.1} MB", s.objects, s.bytes as f64 / 1e6);
    let mut said = format!("{}: whole; osm/ {}; open/ {}", root.display(), of(&osm), of(&open));
    for (what, a, b) in [("in open/ and not in osm/", &open, &osm), ("in osm/ and not in open/", &osm, &open)] {
        for level in [object::LEVEL, m7_open_format::FAR_LEVEL] {
            let only: Vec<String> = a.cells.difference(&b.cells).filter(|c| c.level == level).map(|c| c.token()).collect();
            if !only.is_empty() {
                said += &format!("\n  {} cells of level {level} {what}: {}", only.len(), only.join(" "));
            }
        }
    }
    Ok(said)
}

/// The grounds of the game's own that no platform carries where the set puts them, in level-5 cell `c`.
/// (A name this game does not know is a newer game's: it stands on a platform too, how large is its own.)
fn in_the_air(root: &Path, c: Cell) -> Vec<String> {
    let rel = metadata::grounds_path(c);
    let grounds = std::fs::read(root.join(&rel)).ok().and_then(|b| metadata::grounds_of(&b).ok()).unwrap_or_default();
    let one = |g: &metadata::Ground| {
        let of = Folders::read(root, c).and_then(|two| two.stands(g.at));
        of.err().filter(|e| g.name == LOT || e == NO_PLATFORM).map(|e| format!("{rel}: {}: {e}", g.name))
    };
    grounds.iter().filter_map(one).collect()
}

/// What the lists of one folder name: the cells with an object, how many objects, their bytes.
#[derive(Default)]
struct Listed {
    cells: BTreeSet<Cell>,
    objects: usize,
    bytes: usize,
}

/// One of the two folders checked.
fn check_set<K: Kind>(root: &Path, licence: &str, faults: &mut Vec<String>) -> Listed {
    let read = |rel: &str| std::fs::read(root.join(rel)).map_err(|e| format!("{rel}: {e}"));
    let text = format!("{}/LICENCE.txt", K::HOME);
    match read(&text) {
        // (a baker adds an entry for a source the text does not name)
        Ok(b) if b.starts_with(licence.as_bytes()) => {}
        Ok(_) => faults.push(format!("{text}: not this version's text")),
        Err(e) => faults.push(e),
    }
    let names: BTreeSet<String> = match object::listed::<K>(&read) {
        Ok(n) => n.into_iter().collect(),
        Err(e) => {
            faults.push(e);
            return Listed::default();
        }
    };
    let mut out = Listed::default();
    for rel in &names {
        let Some(name) = Named::<K>::of(rel) else {
            faults.push(format!("{rel}: listed, and no file of this folder"));
            continue;
        };
        if let Named::Object(_, c, _) = name {
            out.cells.insert(c);
            out.objects += 1;
        }
        match read(rel) {
            Ok(b) => {
                if matches!(name, Named::Object(..)) {
                    out.bytes += b.len();
                }
                faults.extend(name.check(&b).err().map(|e| format!("{rel}: {e}")));
            }
            Err(e) => faults.push(e),
        }
    }
    if out.objects == 0 {
        faults.push(format!("{}/: no object listed", K::HOME));
    }
    for f in crate::world_bricks::files_under(&root.join(K::HOME)) {
        let rel = format!("{}/{f}", K::HOME);
        match Named::<K>::of(&rel) {
            // (an earlier bake's object may lie there: a pack leaves it out)
            Some(Named::Object(..)) => {}
            Some(_) if names.contains(&rel) => {}
            Some(_) => faults.push(format!("{rel}: not named by {}/{}", K::HOME, object::INDEX)),
            None if rel == text => {}
            None => faults.push(format!("{rel}: not a file of this format")),
        }
    }
    out
}

#[cfg(test)]
pub(crate) use tests::{area, bare, country, flat, made_up, set_of, town, town_at, with_villages, write_areas, VILLAGES};

#[cfg(test)]
mod tests {
    use super::*;

    /// The two folders under `root`, made up: brick 1317274's map and ground, each an object
    /// of one section that says nothing. The objects' names and bytes.
    pub(crate) fn made_up(root: &Path) -> [(String, Vec<u8>); 2] {
        let c = Cell::from_token("1317274").unwrap();
        let mut map = object::Object::new(Osm::Map, c);
        map.put(b"TEST", vec![1, 2, 3]);
        let mut ground = object::Object::new(Open::Ground, c);
        ground.put(b"TEST", vec![4, 5]);
        let of = [(map.path(&map.to_bytes()), map.to_bytes()), (ground.path(&ground.to_bytes()), ground.to_bytes())];
        m7_osm_format::write(vec![map], root).unwrap();
        m7_open_format::write(vec![ground], root).unwrap();
        of
    }

    #[test]
    fn a_whole_pair_of_folders_passes_and_every_fault_is_named() {
        let root = std::env::temp_dir().join(format!("m7-folders-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let [(map, bytes), (ground, _)] = made_up(&root);
        // (whatever the folder is called)
        let check = || crate::world_bricks::check_whole(&root.to_string_lossy());
        check().unwrap();
        // (a licence that names one source more, as a baker writes it for new data)
        let text = root.join("open/LICENCE.txt");
        std::fs::write(&text, format!("{}\nThey also hold data from:\n\n- Another survey\n", m7_open_format::LICENCE)).unwrap();
        check().unwrap();
        // (the open data's object in the map's place, one gone, a list the index does not
        // name, a file of the older format, an older licence: one fault each)
        let other = std::fs::read(root.join(&ground)).unwrap();
        for (rel, put) in [
            (map.as_str(), Some(&other[..])),
            (map.as_str(), None),
            ("open/5/4784.list", Some(&b"a list"[..])),
            ("osm/5/1314.places", Some(&b"[]"[..])),
            ("notes.txt", Some(&b"of another kind"[..])),
            ("osm/LICENCE.txt", Some(&b"an older text"[..])),
        ] {
            let was = std::fs::read(root.join(rel)).ok();
            match put {
                Some(b) => std::fs::write(root.join(rel), b).unwrap(),
                None => std::fs::remove_file(root.join(rel)).unwrap(),
            }
            let e = check().unwrap_err();
            assert!(e.contains("1 faults") && e.contains(rel), "{rel}: {e}");
            match was {
                Some(b) => std::fs::write(root.join(rel), b).unwrap(),
                None => std::fs::remove_file(root.join(rel)).unwrap(),
            }
        }
        // (what we chose for the game: whole with its licence; an older licence, a file that is not
        // right, one of a cell without bricks and one of another kind are a fault each)
        for (rel, right, wrong) in [
            (metadata::LICENCE_FILE, Some(metadata::LICENCE), "an older text"),
            ("metadata/starts/1314.json", Some("{\"starts\": []}"), "{"),
            ("metadata/starts/4784.json", None, "{\"starts\": []}"),
            ("metadata/grounds/1314.json", Some("{\"grounds\": []}"), "{\"grounds\": [{}]}"),
            ("metadata/grounds/4784.json", None, "{\"grounds\": []}"),
            ("metadata/starts/notes.txt", None, "of another kind"),
            ("other/1314.json", None, "{}"),
        ] {
            std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
            std::fs::write(root.join(rel), wrong).unwrap();
            let e = check().unwrap_err();
            assert!(e.contains("1 faults") && e.contains(rel), "{rel}: {e}");
            match right {
                Some(t) => std::fs::write(root.join(rel), t).unwrap(),
                None => std::fs::remove_file(root.join(rel)).unwrap(),
            }
            check().unwrap();
        }
        // (the overrides: whole as they are put there; a file changed, a list that is not theirs, a file
        // the list does not name, one of another kind and one of no part are a fault each)
        let ours = root.join("overrides/ours");
        std::fs::create_dir_all(ours.join("models")).unwrap();
        std::fs::write(root.join("overrides/LICENCE.txt"), m7_scene::overrides::LICENCE).unwrap();
        std::fs::write(ours.join("models/tree.glb"), "a tree").unwrap();
        m7_scene::overrides::write_lists(&root.join("overrides")).unwrap();
        check().unwrap();
        for (rel, named, put) in [
            ("overrides/ours/models/tree.glb", "overrides/ours/files.txt", "a tref"),
            ("overrides/ours/files.txt", "overrides/ours/files.txt", "a list"),
            ("overrides/ours/other.tsv", "overrides/ours/files.txt", "1"),
            ("overrides/ours/notes.txt", "overrides/ours/notes.txt", "of another kind"),
            ("overrides/notes.txt", "overrides/notes.txt", "of no part"),
            ("overrides/LICENCE.txt", "overrides/LICENCE.txt", "an older text"),
        ] {
            let was = std::fs::read(root.join(rel)).ok();
            std::fs::write(root.join(rel), put).unwrap();
            let e = check().unwrap_err();
            assert!(e.contains("1 faults") && e.contains(named), "{rel}: {e}");
            match was {
                Some(b) => std::fs::write(root.join(rel), b).unwrap(),
                None => std::fs::remove_file(root.join(rel)).unwrap(),
            }
        }
        // (a model of a kind of tree that the game cannot read, though the list has it as it is)
        std::fs::write(ours.join("models/cypress.glb"), "no model").unwrap();
        m7_scene::overrides::write_lists(&root.join("overrides")).unwrap();
        let e = check().unwrap_err();
        assert!(e.contains("1 faults") && e.contains("overrides/ours/models/cypress.glb: not a GLB"), "{e}");
        std::fs::remove_file(ours.join("models/cypress.glb")).unwrap();
        m7_scene::overrides::write_lists(&root.join("overrides")).unwrap();
        assert_eq!(std::fs::read(root.join(&map)).unwrap(), bytes);
        assert_eq!(check().unwrap().lines().count(), 1);
        // (a brick of the map without ground is named, and no fault)
        let [here, beside] = ["1317274", "131727c"].map(|t| object::Object::new(Osm::Map, Cell::from_token(t).unwrap()));
        std::fs::remove_dir_all(root.join(Osm::HOME)).unwrap();
        m7_osm_format::write(vec![here, beside], &root).unwrap();
        assert!(check().unwrap().ends_with("\n  1 cells of level 11 in osm/ and not in open/: 131727c"));
        std::fs::remove_dir_all(root).unwrap();
    }
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn what_several_ask_for_at_once_is_made_once() {
        let all: Held<usize> = Mutex::default();
        let made = AtomicUsize::new(0);
        let c = Cell::from_token("13173bc").unwrap();
        let make = || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            Ok(made.fetch_add(1, Ordering::SeqCst))
        };
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| assert_eq!(held(&all, 2, c, make).as_deref(), Ok(&0)));
            }
        });
        assert_eq!(made.load(Ordering::SeqCst), 1);
    }

    /// Two bricks beside each other are loaded at once: the one that needs the other's junctions
    /// waits for them, and does not work out that brick's roads a second time.
    #[test]
    fn a_brick_waits_for_the_junctions_of_one_being_joined() {
        let [a, b] = ["13173bc", "13173b4"].map(|t| Cell::from_token(t).unwrap());
        let f = Folders { root: PathBuf::new(), cell: a.parent(object::LIST_LEVEL), osm: Rows::new(), open: Rows::new(), maps: Mutex::default(), bricks: Mutex::default(), thinned: Mutex::default(), landmarks: OnceLock::new(), trees: OnceLock::new(), kinds: OnceLock::new(), rims: Mutex::default(), fars: Mutex::default(), edges: Mutex::default(), coarse: Mutex::default(), lakes: Mutex::default(), lake_boxes: Mutex::default(), panoramas: Mutex::default() };
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            let own = s.spawn(|| {
                let make = || {
                    tell.send(()).unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    Ok(Vec::new())
                };
                held(&f.edges, NEAR_HELD, [a, a], make).unwrap()
            });
            told.recv().unwrap();
            assert!(Arc::ptr_eq(&f.edge(a, b).unwrap(), &own.join().unwrap()));
        });
        f.edge(b, a).unwrap();
        assert_eq!(f.edges.lock().unwrap().iter().map(|h| h.0).collect::<Vec<_>>(), [[a, a], [b, a]]);
    }

    #[test]
    fn a_failure_is_not_kept_and_the_oldest_goes_first() {
        let all: Held<u32> = Mutex::default();
        let [a, b, c] = ["13173bc", "13173b4", "13173ac"].map(|t| Cell::from_token(t).unwrap());
        assert!(held(&all, 2, a, || Err("no".into())).is_err());
        assert_eq!(held(&all, 2, a, || Ok(1)).as_deref(), Ok(&1));
        for (k, n) in [(b, 2), (c, 3)] {
            held(&all, 2, k, || Ok(n)).unwrap();
        }
        assert_eq!(held(&all, 2, c, || Ok(9)).as_deref(), Ok(&3));
        assert_eq!(held(&all, 2, a, || Ok(9)).as_deref(), Ok(&9));
    }

    /// The survey's flights differ by some centimetres over one lake: every brick on it has it at one
    /// level all the same, whichever is asked first, past a level-9 cell's side too.
    #[test]
    fn a_lake_has_one_level_in_every_brick() {
        let root = std::env::temp_dir().join(format!("7m-lake-level-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = Cell::from_token("4784").unwrap();
        let f = m7_open_format::frame_of(home);
        // (three bricks in a row, the last one in the level-9 cell beside the others')
        let first = home.child(8, 8, object::LEVEL - home.level).parent(m7_open_format::FAR_LEVEL).child(2, 1, 2);
        let mid = |c: Cell| {
            let b = f.bbox(c);
            [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])]
        };
        let row: Vec<Cell> = (0..3).map(|n| Cell { i: first.i + n, ..first }).collect();
        let nines: BTreeSet<Cell> = row.iter().map(|c| c.parent(m7_open_format::FAR_LEVEL)).collect();
        assert_eq!(nines.len(), 2);
        let (p, q) = (mid(row[0]), mid(row[2]));
        let lake = [p[0].min(q[0]) - 600.0, p[0].max(q[0]) + 600.0, p[1].min(q[1]) - 600.0, p[1].max(q[1]) + 600.0];
        let ring = |b: [f64; 4]| [[b[0], b[2]], [b[1], b[2]], [b[1], b[3]], [b[0], b[3]]].map(|p| p.map(|v| (v * 100.0) as i32)).to_vec();
        let map = Map { waters: vec![m7_osm_format::Water { id: 5, tags: Default::default(), rings: vec![ring(lake)] }], ..Default::default() };
        let far = |n: usize| {
            let b = f.bbox(row[n]).map(|v| (v / m7_open_format::FAR_NODE) as i64);
            let level = [6495, 6486, 6473][n];
            Far { nodes: m7_open_format::Nodes::of([b[0], b[2], b[1], b[3]], |_, _| Some(level)), ..Default::default() }.object(row[n])
        };
        m7_open_format::write((0..3).flat_map(|n| [Ground::default().object(row[n]), far(n)]).collect(), &root).unwrap();
        m7_osm_format::write(nines.iter().map(|c| map.clone().object(Osm::Far, *c)).collect(), &root).unwrap();
        for order in [[0, 1, 2], [2, 1, 0]] {
            let two = Folders::read(&root, home).unwrap();
            let lakes = order.map(|n| two.coarse(row[n]).unwrap().unwrap().lakes.clone());
            assert_eq!(lakes, [(); 3].map(|_| lakes[0].clone()));
            assert_eq!(lakes[0].len(), 1);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A lake is water to its shore, at one level, wherever the survey ended: in a brick it measured in part, in a cell
    /// that has no ground at all, and past them both. (Its water stopped in a straight line there, and its bed was drawn as
    /// land.) The land round it is the panorama's as before, and so is a lake of which a survey met the shore alone: that
    /// says nothing of its level.
    #[test]
    fn a_lake_is_whole_past_the_measured_ground() {
        use m7_open_format::{Nodes, FAR_NODE};
        let root = std::env::temp_dir().join(format!("7m-lake-whole-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = Cell::from_token("4784").unwrap();
        let f = m7_open_format::frame_of(home);
        // (three cells in a row in one level-9 cell: measured, measured in its western half, not measured)
        let nine = home.child(8, 8, object::LEVEL - home.level).parent(m7_open_format::FAR_LEVEL);
        let first = nine.child(0, 1, 2);
        let mut row: Vec<Cell> = (0..3).map(|n| Cell { i: first.i + n, ..first }).collect();
        row.sort_by(|a, b| f.bbox(*a)[0].total_cmp(&f.bbox(*b)[0]));
        let b = row.iter().map(|c| f.bbox(*c)).collect::<Vec<_>>();
        let (mid, half) = (0.25 * (b[0][2] + b[0][3] + b[2][2] + b[2][3]), 0.5 * (b[1][0] + b[1][1]));
        let lake = [b[0][1] - 1500.0, b[2][1] - 1000.0, mid - 700.0, mid + 700.0];
        let ring = [[0, 2], [1, 2], [1, 3], [0, 3]].map(|[x, z]| [lake[x], lake[z]].map(|v| (v * 100.0) as i32)).to_vec();
        // (and one that reaches some metres over the measured ground's end)
        let met = [half - 17.0, half + 600.0, mid + 800.0, mid + 830.0];
        let shore = [[0, 2], [1, 2], [1, 3], [0, 3]].map(|[x, z]| [met[x], met[z]].map(|v| (v * 100.0) as i32)).to_vec();
        let water = |id, ring| m7_osm_format::Water { id, tags: Default::default(), rings: vec![ring] };
        let map = Map { waters: vec![water(5, ring), water(6, shore)], ..Default::default() };
        let inside = |x: f64, z: f64, by: f64| x > lake[0] - by && x < lake[1] + by && z > lake[2] - by && z < lake[3] + by;
        let measured = |n: usize, x: f64, z: f64| f.cell(x, z, object::LEVEL) == row[n] && (n == 0 || x < half);
        let far = |n: usize| {
            let all = b[n].map(|v| (v / FAR_NODE) as i64);
            let h = |i: i64, k: i64| {
                let [x, z] = [i, k].map(|v| v as f64 * FAR_NODE);
                measured(n, x, z).then_some(if inside(x, z, 0.0) { 6490 } else { 9000 })
            };
            Far { nodes: Nodes::of([all[0], all[2], all[1], all[3]], h), ..Default::default() }.object(row[n])
        };
        m7_open_format::write((0..2).flat_map(|n| [Ground::default().object(row[n]), far(n)]).chain([far_of(nine, 80)]).collect(), &root).unwrap();
        m7_osm_format::write(vec![map.object(Osm::Far, nine)], &root).unwrap();
        let bricks = crate::world_bricks::Bricks::open_uncached(&root).unwrap();
        // (round the whole lake, and round its unmeasured end alone, where no brick is near)
        for round in [lake, [lake[1] - 800.0, lake[1], lake[2], lake[3]]] {
            let asked = m7_scene::world::grow(round, 300.0);
            let k = bricks.coarse_grids(asked).unwrap().expect("the lake's water");
            let (w, mut wet) = (&k.water, 0);
            assert_eq!((w.x0, w.z0, w.nx, w.nz), (k.far.x0, k.far.z0, k.far.nx, k.far.nz));
            for (m, &of) in w.h.iter().enumerate() {
                let (x, z) = (w.x0 + (m % w.nx) as f64 * w.cell, w.z0 + (m / w.nx) as f64 * w.cell);
                // (the grids go on past the box, with the cells that meet it alone)
                if x < asked[0] || x > asked[1] || z < asked[2] || z > asked[3] {
                    continue;
                }
                if inside(x, z, -1.0) {
                    assert_eq!((k.waters[of as usize - 1].level * 10.0).round(), 649.0);
                    assert!(k.far.h[m] <= 63.95 && k.cover.h[m] == m7_scene::format::Cover::Sea as u8 as f32, "{of}, {} m at {x}, {z}", k.far.h[m]);
                    wet += 1;
                } else if !inside(x, z, 1.0) && (x > half + 40.0 || z < met[2] - 20.0) {
                    let land = if (0..2).any(|n| measured(n, x, z)) { 90.0 } else { 80.0 };
                    assert!(of == 0.0 && (k.far.h[m] - land).abs() < 0.1, "{of}, {} m at {x}, {z}", k.far.h[m]);
                }
            }
            let all = ((round[1].min(lake[1]) - round[0].max(lake[0])) * (lake[3] - lake[2]) / (FAR_NODE * FAR_NODE)) as usize;
            assert!(wet > all * 9 / 10, "{wet} nodes of about {all}");
        }
        // Its surface from far: all of it once, in pieces short enough to lie along the earth's curve.
        let seen = crate::brick_pictures::Pictures::open_uncached(&root).unwrap().distant(nine).unwrap();
        let of = &seen.parts.iter().find(|p| p.group == crate::world_bake::LAKE_GROUP).expect("a lake's surface").pos;
        let (mut area, mut longest) = (0.0, 0f64);
        for t in of.chunks(3) {
            let [p, q, r] = [t[0], t[1], t[2]].map(|v| [v[0] as f64, v[2] as f64]);
            area += 0.5 * ((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])).abs();
            longest = [[p, q], [q, r], [r, p]].iter().flat_map(|[a, b]| [0, 1].map(|d| (a[d] - b[d]).abs())).fold(longest, f64::max);
        }
        let all = (lake[1] - lake[0]) * (lake[3] - lake[2]);
        assert!((area / all - 1.0).abs() < 0.03, "{area:.0} m2 of {all:.0}");
        assert!(longest <= crate::road_view::LAKE_PIECE + 1.0, "a piece {longest:.0} m long");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The same of every lake in the bricks at `M7_BRICKS`.
    #[test]
    #[ignore = "reads the bricks at M7_BRICKS"]
    fn every_lake_has_one_level_in_the_bricks() {
        let root = PathBuf::from(std::env::var_os("M7_BRICKS").expect("M7_BRICKS"));
        for home in cells(&root).unwrap() {
            let two = Folders::read(&root, home).unwrap();
            let mut all: std::collections::BTreeMap<u64, Vec<(String, f64)>> = Default::default();
            for c in two.bricks() {
                for (id, l) in two.coarse(c).unwrap().iter().flat_map(|k| k.lakes.clone()) {
                    all.entry(id).or_default().push((c.token(), l));
                }
            }
            all.retain(|_, v| v.len() > 1);
            println!("{}: {all:?}", home.token());
            let apart: Vec<_> = all.iter().filter(|(_, v)| v.iter().any(|l| l.1 != v[0].1)).collect();
            assert!(apart.is_empty(), "{apart:?}");
        }
    }

    /// The ground from far of brick or level-9 cell `c`, all of it `up` metres high.
    fn far_of(c: Cell, up: i32) -> object::Object<Open> {
        let f = m7_open_format::frame_of(c);
        let (all, h) = if c.level == object::LEVEL {
            let b = f.bbox(c).map(|v| (v / m7_open_format::FAR_NODE) as i64);
            ([b[0], b[2], b[1], b[3]], up * 100)
        } else {
            let ll = f.corners(c).map(|p| m7_scene::s2cell::latlon_of_xyz(f.xyz(p[0], p[1])));
            // (a node every second post, to the south)
            let by = |a: usize, s: f64| ll.map(|l| (s * l[a] * m7_open_format::POSTS / 2.0) as i64);
            let (i, k) = (by(1, 1.0), by(0, -1.0));
            ([*i.iter().min().unwrap() - 2, *k.iter().min().unwrap() - 2, *i.iter().max().unwrap() + 2, *k.iter().max().unwrap() + 2], up * 10)
        };
        Far { nodes: m7_open_format::Nodes::of(all, |_, _| Some(h)), ..Default::default() }.object(c)
    }

    /// The objects of an area, of the two folders.
    pub(crate) type Made = (Vec<object::Object<Osm>>, Vec<object::Object<Open>>);

    /// A made-up area in the brick at `latlon`: flat ground 100 m up, a main road 2.4 km long from
    /// west to east through its middle, and a place of the map beside it.
    pub(crate) fn area(latlon: [f64; 2], name: &str, kind: &str, called: &str) -> Made {
        let c = Cell::of_latlon(latlon[0], latlon[1], object::LEVEL);
        let b = m7_open_format::frame_of(c).bbox(c);
        area_with(c, [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])], 60, 100, ([-800.0, 40.0], name, kind), called)
    }

    /// The same with a town in the middle of its road, both at `latlon` itself: the road reaches
    /// 200 m to each side, and the ground is `up` metres up.
    pub(crate) fn town_at(latlon: [f64; 2], name: &str, up: i32) -> Made {
        let c = Cell::of_latlon(latlon[0], latlon[1], object::LEVEL);
        let p = m7_open_format::frame_of(c).local_of(m7_scene::s2cell::xyz_of_latlon(latlon[0], latlon[1]));
        area_with(c, p, 10, up, ([0.0, 0.0], name, "town"), "Via Lunga")
    }

    /// Brick `c` with flat ground `up` metres up, a road from west to east through `mid`, `half`
    /// lengths of 20 m to each side of it, called `called`, and a place (where from `mid`, its name
    /// and its kind).
    fn area_with(c: Cell, mid: [f64; 2], half: i32, up: i32, (off, name, kind): ([f64; 2], &str, &str), called: &str) -> Made {
        use m7_open_format::{Nodes, NODE};
        use m7_osm_format::{key, step, way, Place, Road, Stretch};
        let nine = c.parent(m7_osm_format::FAR_LEVEL);
        let f = m7_open_format::frame_of(c);
        let b = f.bbox(c);
        let cm = |x: f64, z: f64| [mid[0] + x, mid[1] + z].map(|v| (v * 100.0).round() as i32);
        let pts: Vec<[i32; 2]> = (-half..=half).map(|i| cm(20.0 * i as f64, 0.0)).collect();
        let mut tags = m7_osm_format::Tags::default();
        tags.set(key::NAME, 0);
        tags.set(key::WIDTH, 700);
        let road = Road {
            key: 1,
            count: pts.len() as u32,
            length: pts.windows(2).map(|w| step(w[0], w[1])).sum(),
            ways: vec![Stretch { from: 0, id: 1, kind: way::PRIMARY, tags }],
            pts,
            ..Default::default()
        };
        let places = vec![Place { name: name.into(), kind: kind.into(), at: cm(off[0], off[1]) }];
        let near = Map { texts: vec![called.into()], roads: vec![road], places: places.clone(), ..Default::default() };
        let far = Map { places, ..Default::default() };
        let all = [b[0], b[2], b[1], b[3]].map(|v| (v / NODE) as i64);
        let nodes = Nodes::of([all[0] - 1, all[1] - 1, all[2] + 1, all[3] + 1], |i, k| (f.cell(i as f64 * NODE, k as f64 * NODE, c.level) == c).then_some(100 * up));
        let ground = Ground { nodes, ..Default::default() };
        (vec![near.object(Osm::Map, c), far.object(Osm::Far, nine)], vec![ground.object(c), far_of(c, up), far_of(nine, up)])
    }

    /// Brick `c` with flat ground `up` metres up and nothing on it.
    pub(crate) fn bare(c: Cell, up: i32) -> Made {
        flat(c, up, Map::default())
    }

    /// Brick `c` with flat ground `up` metres up and this map.
    pub(crate) fn flat(c: Cell, up: i32, map: Map) -> Made {
        use m7_open_format::{Nodes, NODE};
        let f = m7_open_format::frame_of(c);
        let all = f.bbox(c).map(|v| (v / NODE) as i64);
        let nodes = Nodes::of([all[0] - 1, all[2] - 1, all[1] + 1, all[3] + 1], |i, k| (f.cell(i as f64 * NODE, k as f64 * NODE, c.level) == c).then_some(100 * up));
        let nine = c.parent(m7_osm_format::FAR_LEVEL);
        (vec![map.object(Osm::Map, c), Map::default().object(Osm::Far, nine)], vec![Ground { nodes, ..Default::default() }.object(c), far_of(c, up), far_of(nine, up)])
    }

    /// Those areas written as one set of two folders at `root`; of a cell two of them have, the
    /// first one's.
    pub(crate) fn write_areas(areas: impl IntoIterator<Item = Made>, root: &Path) {
        let (osm, open): (Vec<_>, Vec<_>) = areas.into_iter().unzip();
        fn once<K: object::Kind>(all: Vec<Vec<object::Object<K>>>) -> Vec<object::Object<K>> {
            let mut seen = BTreeSet::new();
            all.into_iter().flatten().filter(|o| seen.insert(object::path(o.kind, o.cell, 0))).collect()
        }
        m7_osm_format::write(once(osm), root).unwrap();
        m7_open_format::write(once(open), root).unwrap();
    }

    /// The two villages of [`country`].
    pub(crate) const VILLAGES: [&str; 2] = ["Montefinto", "Pianfinta"];

    /// The made-up open country (`made::country`) as a set of two folders, written once a run, with a
    /// village at each end of its main road: a world to be driven in.
    pub(crate) fn country() -> &'static Path {
        static SET: OnceLock<PathBuf> = OnceLock::new();
        SET.get_or_init(|| {
            let (map, ground) = crate::made::country_records();
            set_of("country", with_villages(map), ground)
        })
    }

    /// The map of the made-up open country with a name for its main road and a village at each end of it.
    pub(crate) fn with_villages(mut map: Map) -> Map {
        use m7_osm_format::{key, Place};
        let m = crate::made::middle(crate::made::cell());
        map.texts = vec!["Via Lunga".into()];
        map.roads[0].ways.iter_mut().for_each(|w| w.tags.set(key::NAME, 0));
        map.places = VILLAGES.iter().zip([-800.0, 700.0]).map(|(n, x)| Place { name: n.to_string(), kind: "village".into(), at: [m[0] + x, m[1] + 40.0].map(|v| (v * 100.0).round() as i32) }).collect();
        map
    }

    /// The made-up small town (`made::town`) as a set of two folders, written once a run.
    pub(crate) fn town() -> &'static Path {
        static SET: OnceLock<PathBuf> = OnceLock::new();
        SET.get_or_init(|| {
            let (map, ground) = crate::made::town_records();
            set_of("town", map, ground)
        })
    }

    /// A made-up brick (`made::cell`, its ground from far 30 m up) as a set of two folders.
    pub(crate) fn set_of(name: &str, map: m7_osm_format::Brick, ground: m7_open_format::Ground) -> PathBuf {
        let root = std::env::temp_dir().join(format!("7m-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let c = crate::made::cell();
        let nine = c.parent(m7_osm_format::FAR_LEVEL);
        let far = Map { places: map.places.clone(), ..Default::default() };
        m7_osm_format::write(vec![map.object(Osm::Map, c), far.object(Osm::Far, nine)], &root).unwrap();
        m7_open_format::write(vec![ground.object(c), far_of(c, 30), far_of(nine, 30)], &root).unwrap();
        root
    }

    /// Where the made-up brick's east side is [m] on the row of its middle, and the brick beyond.
    fn east_line() -> (f64, Cell) {
        let (a, m) = (crate::made::cell(), crate::made::middle(crate::made::cell()));
        let f = m7_open_format::frame_of(a);
        let mut x = m[0].round();
        while f.cell(x, m[1], a.level) == a {
            x += 1.0;
        }
        (x, f.cell(x, m[1], a.level))
    }

    /// The made-up brick and the one east of it as a set: their maps, the ground's height by how far a place is to the
    /// east of the line between them (None: a brick without ground), and that of the coarse ground.
    fn two_bricks(name: &str, maps: [Map; 2], h: impl Fn(Cell, f64) -> Option<f64>, coarse: i32) -> PathBuf {
        two_bricks_with(name, maps, h, coarse, Default::default())
    }

    /// The same with these houses of an open map in each.
    fn two_bricks_with(name: &str, maps: [Map; 2], h: impl Fn(Cell, f64) -> Option<f64>, coarse: i32, houses: [Vec<m7_open_format::House>; 2]) -> PathBuf {
        let (a, (x, other)) = (crate::made::cell(), east_line());
        let root = std::env::temp_dir().join(format!("7m-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        m7_osm_format::write([a, other].into_iter().zip(maps).map(|(c, m)| m.object(Osm::Map, c)).collect(), &root).unwrap();
        let ground = |c: Cell| {
            let houses = houses[usize::from(c != a)].clone();
            h(c, 0.0).map(|_| Ground { houses, ..crate::made::ground(c, |p| h(c, p[0] - x), |_| 0.0, |_| None) }.object(c))
        };
        let nine: BTreeSet<Cell> = [a, other].map(|c| c.parent(m7_osm_format::FAR_LEVEL)).into();
        let far = [a, other].into_iter().chain(nine).map(|c| far_of(c, coarse));
        m7_open_format::write([a, other].into_iter().filter_map(ground).chain(far).collect(), &root).unwrap();
        root
    }

    /// A house whose middle is 2 m east of the line between the two bricks, and in each its half of a wall across it.
    fn over_the_line() -> [Map; 2] {
        use m7_osm_format::{barrier, Line};
        let (x, m) = (east_line().0, crate::made::middle(crate::made::cell()));
        let cm = |p: [f64; 2]| [x + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32);
        let line = |pts: [[f64; 2]; 2], cut| Line { id: 8, kind: barrier::WALL, cut, pts: pts.map(cm).to_vec(), ..Default::default() };
        let house = Line { id: 7, pts: [[-2.0, -4.0], [-2.0, 4.0], [6.0, 4.0], [6.0, -4.0]].map(cm).to_vec(), ..Default::default() };
        [Map { barriers: vec![line([[-40.0, 9.0], [0.0, 9.0]], [false, true])], ..Default::default() }, Map { houses: vec![house], barriers: vec![line([[0.0, 9.0], [40.0, 9.0]], [true, false])], ..Default::default() }]
    }

    /// A house over the line between two bricks and a wall that crosses it go in both, where a landmark stands for them:
    /// each brick is laid out from the same map. In the set without it they are there, in both.
    #[test]
    fn what_goes_is_gone_in_both_bricks() {
        use crate::landmarks::tests::{building, put_mill, wall};
        let (a, m, (x, other)) = (crate::made::cell(), crate::made::middle(crate::made::cell()), east_line());
        let at = |p: [f64; 2]| [x + p[0] - m[0], p[1]];
        let [with, without] = ["gone-with", "gone-without"].map(|n| two_bricks(n, over_the_line(), |_, _| Some(100.0), 100));
        put_mill(&with, at([2.0, 0.0]), "Ground", &[building(at([2.0, 0.0])), wall(-2, at([-14.0, 9.0]), at([14.0, 9.0]))]);
        for c in [a, other] {
            let [gone, there] = [&with, &without].map(|r| Folders::read(r, c.parent(object::LIST_LEVEL)).unwrap());
            let houses = |f: &Folders| f.brick(c).unwrap().unwrap().buildings.len();
            assert_eq!((houses(&there), houses(&gone)), (1, 0), "{}", c.token());
            // (in both parts the wall ends where the line's reach does, and no part goes on over the bricks' line)
            let walls = |f: &Folders| f.map(c).unwrap().barriers.iter().map(|b| (b.cut, b.pts.iter().map(|p| (p[0] as f64 * 0.01 - x).abs()).fold(f64::INFINITY, f64::min))).collect::<Vec<_>>();
            assert!(walls(&there).iter().any(|w| w.0 != [false; 2] && w.1 < 0.01));
            let left = walls(&gone);
            assert!(left.len() == 1 && left[0].0 == [false; 2] && (left[0].1 - 14.0).abs() < 1.3, "{left:?}");
        }
        for r in [with, without] {
            std::fs::remove_dir_all(r).unwrap();
        }
    }

    /// The outline of a house 10 m by 8 about a place of the frame.
    fn outline(p: [f64; 2]) -> Vec<[i32; 2]> {
        [[-5.0, -4.0], [-5.0, 4.0], [5.0, 4.0], [5.0, -4.0]].map(|d| [0, 1].map(|k| ((p[k] + d[k]) * 100.0).round() as i32)).to_vec()
    }

    /// Whether a house of the joined brick stands about a place.
    fn stands(s: &Scene, p: [f64; 2]) -> bool {
        let about = |h: &Vec<[f64; 2]>, k: usize| h.iter().any(|q| q[k] < p[k]) && h.iter().any(|q| q[k] > p[k]);
        s.buildings.iter().any(|b| about(&b.pts, 0) && about(&b.pts, 1))
    }

    /// Where the map has no house, one of the open map does not stand in a landmark, in none of the two bricks whose line it
    /// lies over; the one beside it stays. Without the landmark both are there.
    #[test]
    fn no_open_house_stands_in_a_landmark() {
        let (a, m, (x, other)) = (crate::made::cell(), crate::made::middle(crate::made::cell()), east_line());
        let [on, by] = [[x + 2.0, m[1]], [x + 32.0, m[1]]];
        let [with, without] = ["open-with", "open-without"].map(|n| {
            let houses = [on, by].map(|p| m7_open_format::House { up: 60, outline: outline(p) }).to_vec();
            two_bricks_with(n, Default::default(), |_, _| Some(100.0), 100, [Vec::new(), houses])
        });
        crate::landmarks::tests::put_mill(&with, [on[0] - m[0], 0.0], "Ground", &[]);
        for (root, there) in [(&without, true), (&with, false)] {
            let f = Folders::read(root, a.parent(object::LIST_LEVEL)).unwrap();
            let [west, east] = [a, other].map(|c| f.brick(c).unwrap().unwrap());
            assert_eq!([stands(&west, on), stands(&east, on), stands(&east, by)], [there, there, true]);
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    /// Where the only house of the map in a place goes for a landmark, the place stays the map's: no house of the open map
    /// comes in there, neither in the landmark nor beside it. The next place has its open ones all along.
    #[test]
    fn a_place_whose_house_went_for_a_landmark_takes_no_open_ones() {
        use crate::landmarks::tests::{building, put_mill};
        let (a, m) = (crate::made::cell(), crate::made::middle(crate::made::cell()));
        let f = m7_open_format::frame_of(a);
        let place = |p: [f64; 2]| f.cell(p[0], p[1], join::PLACE);
        let by = [[60.0, 0.0], [-60.0, 0.0], [0.0, 60.0], [0.0, -60.0]].map(|d| [m[0] + d[0], m[1] + d[1]]).into_iter().find(|p| place(*p) == place(m)).unwrap();
        let next = [m[0] + 900.0, m[1]];
        assert!(place(next) != place(m) && f.cell(next[0], next[1], a.level) == a);
        let [with, without] = ["emptied-with", "emptied-without"].map(|n| {
            let map = Map { houses: vec![m7_osm_format::Line { id: 7, pts: outline(m), ..Default::default() }], ..Default::default() };
            let houses = [m, by, next].map(|p| m7_open_format::House { up: 60, outline: outline(p) }).to_vec();
            two_bricks_with(n, [map, Map::default()], |_, _| Some(100.0), 100, [houses, Vec::new()])
        });
        put_mill(&with, [0.0, 0.0], "Ground", &[building([0.0, 0.0])]);
        for (root, there) in [(&without, true), (&with, false)] {
            let s = Folders::read(root, a.parent(object::LIST_LEVEL)).unwrap().brick(a).unwrap().unwrap();
            assert_eq!([m, by, next].map(|p| stands(&s, p)), [there, false, true]);
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    /// Where the brick of a landmark's foot has no ground nothing stands there: what it would stand for in the brick beside
    /// it stays.
    #[test]
    fn a_house_stays_for_a_landmark_without_ground() {
        use crate::landmarks::tests::{building, put_mill};
        use m7_osm_format::Line;
        let (a, m, (x, _)) = (crate::made::cell(), crate::made::middle(crate::made::cell()), east_line());
        let at = |p: [f64; 2]| [x + p[0] - m[0], p[1]];
        let cm = |p: [f64; 2]| [x + p[0], m[1] + p[1]].map(|v| (v * 100.0).round() as i32);
        for (name, ground, left) in [("foot-on-ground", true, 0), ("foot-on-none", false, 1)] {
            let house = Line { id: 7, pts: [[-12.0, -4.0], [-12.0, 4.0], [-4.0, 4.0], [-4.0, -4.0]].map(cm).to_vec(), ..Default::default() };
            let maps = [Map { houses: vec![house], ..Default::default() }, Map::default()];
            let root = two_bricks(name, maps, |c, _| (ground || c == a).then_some(100.0), 100);
            put_mill(&root, at([6.0, 0.0]), "Ground", &[building(at([-8.0, 0.0]))]);
            let f = Folders::read(&root, a.parent(object::LIST_LEVEL)).unwrap();
            assert_eq!(f.brick(a).unwrap().unwrap().buildings.len(), left, "{name}");
            assert_eq!(f.landmarks().unwrap().told.len(), usize::from(ground), "{name}");
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    /// A long wall on ground that climbs is hit alike wherever the line between two bricks crosses it, as far as the brick
    /// of its foot knows the ground (64 m past its own): what lies under it there is left out, no more and no less. Past
    /// that a piece that may be under the ground stays.
    #[test]
    fn a_wall_over_the_bricks_line_is_hit_as_one_within() {
        use crate::landmarks::tests::{long_wall, put};
        use crate::layout::Shape;
        let (a, m, (x, _)) = (crate::made::cell(), crate::made::middle(crate::made::cell()), east_line());
        // (how far before the line the foot is; the coarse ground lies 20 m over the measured one)
        let hit = |before: f64| {
            let root = two_bricks(&format!("wall-{before}"), [Map::default(), Map::default()], |_, x| Some(110.0 + 0.05 * x), 135);
            put(&root, [x - before - m[0], 0.0], "Ground", &[], &long_wall());
            let b = crate::world_bricks::Bricks::open_uncached(&root).unwrap();
            let full = b.full(a).unwrap();
            let [w] = &full.landmarks[..] else { panic!("{} landmarks", full.landmarks.len()) };
            let foot = w.at.foot;
            let of = |o: &crate::layout::Obstacle| {
                let Shape::Segment { a, b, y, .. } = o.shape else { panic!() };
                [a[0] - foot[0], a[1] - foot[2], b[0] - foot[0], b[1] - foot[2], y[0] - foot[1], y[1] - foot[1]].map(|v| (v * 20.0).round() as i64)
            };
            let all: Vec<_> = w.obstacles.iter().map(of).collect();
            std::fs::remove_dir_all(root).unwrap();
            all
        };
        let (within, over, far) = (hit(150.0), hit(50.0), hit(1.0));
        println!("{} obstacles within, {} with its end 49 m over the line, {} with 98 m", within.len(), over.len(), far.len());
        assert_eq!(over, within);
        // (what stays there though it lies under the ground is of the last stretch, from 80 m on)
        let more: Vec<_> = far.iter().filter(|o| !within.contains(o)).collect();
        assert!(within.iter().all(|o| far.contains(o)), "a hole: {within:?} {far:?}");
        let out = |x: i64, z: i64| (x as f64).hypot(z as f64) / 20.0;
        assert!(!more.is_empty() && more.iter().all(|o| out(o[0], o[1]).min(out(o[2], o[3])) > 79.0), "{more:?}");
    }

    /// Areas the game has never heard of, in two parts of the earth: the folder alone says what they are
    /// called, which region they are in and where their roads run, and a car is driven there.
    #[test]
    fn a_new_area_is_found_by_name_and_driven_from_its_bricks_alone() {
        use crate::sim::DT;
        use m7_scene::roads::Which;
        let root = std::env::temp_dir().join(format!("7m-new-area-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let areas = [([-33.4, 19.9], "Valfinta", "village", "Via di Valfinta"), ([60.3, 9.1], "Montefinto", "town", "Via di Montefinto")];
        let (osm, open): (Vec<_>, Vec<_>) = areas.iter().map(|a| area(a.0, a.1, a.2, a.3)).unzip();
        m7_osm_format::write(osm.concat(), &root).unwrap();
        m7_open_format::write(open.concat(), &root).unwrap();
        let mut regions = BTreeSet::new();
        for (_, name, _, road) in areas {
            // (as `--at` asks: which region of the folder has it, before any is open)
            let at = name.to_lowercase();
            let region = crate::sim::area_named(&root, &at).unwrap_or_else(|| panic!("no region has {name}"));
            let mut sim = crate::road_bricks_tests::in_world(&root, Some(&region));
            regions.insert(region);
            let mut stops: Vec<String> = crate::scene::stops(sim.world.as_ref().unwrap()).unwrap().into_iter().map(|p| p.name).collect();
            stops.sort();
            assert_eq!(stops, ["Montefinto", "Valfinta"]);
            sim.place(0, &at).unwrap();
            let t0 = std::time::Instant::now();
            while sim.world_place.is_some() || sim.world_hold {
                assert!(t0.elapsed().as_secs() < 60, "{name}: its ground was not read");
                sim.advance(0.0, &Default::default());
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            let here = |sim: &crate::sim::Sim| {
                let p = sim.cars[0].car.cg_position();
                [p.x, p.y, p.z]
            };
            let (from, faults, mut worst, start) = (here(&sim), sim.cars[0].faults, f64::NEG_INFINITY, std::time::Instant::now());
            let mut driver = crate::autodrive::Autodrive::default();
            // (a minute and a half at the 50 km/h the autodriver keeps)
            for tick in 0..(90.0 / DT) as usize {
                let raw = driver.drive(&mut sim).unwrap();
                sim.advance(DT, &raw);
                if tick % 100 == 0 {
                    let p = here(&sim);
                    let on = sim.roads().unwrap().street_at(p[0], p[2], 20.0, Which::Any).unwrap_or_else(|| panic!("{name}: off the road at {p:?}"));
                    assert_eq!(on.road().name, road);
                    worst = worst.max(on.d.abs() - on.at.hw[usize::from(on.d > 0.0)]);
                    assert!((99.5..102.0).contains(&p[1]), "{name}: {:.2} m up", p[1]);
                }
            }
            let to = here(&sim);
            let driven = (to[0] - from[0]).hypot(to[2] - from[2]);
            println!("{name}: {driven:.0} m driven in {:.1} s of ours, 90 s of the game's; {:.2} m inside the road's edge at the nearest", start.elapsed().as_secs_f64(), -worst);
            assert_eq!(sim.cars[0].faults, faults);
            assert!(driven > 800.0 && worst < 0.0, "{name}: {driven:.0} m driven, {worst:.2} m past the road's edge");
        }
        assert_eq!(regions.len(), 2);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A region ends at the side of a level-5 cell, what is seen from it does not: the far ground
    /// over that side is the neighbour's, laid in the region's own frame.
    #[test]
    fn far_ground_is_seen_over_the_side_of_a_level_5_cell() {
        let root = std::env::temp_dir().join(format!("7m-far-over-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = Cell::from_token("4784").unwrap();
        // (a brick in the corner of its level-5 cell, and the level-9 cells beside its own)
        let brick = home.child(0, 0, object::LEVEL - home.level);
        let nine = brick.parent(m7_open_format::FAR_LEVEL);
        let over: Vec<Cell> = nine.neighbours().into_iter().flatten().filter(|n| n.parent(object::LIST_LEVEL) != home).collect();
        assert!(!over.is_empty());
        let away = over[0].parent(object::LIST_LEVEL).children(4).find(|c| over.iter().all(|o| (o.i as i64 - c.i as i64).abs() > 6)).unwrap();
        // (the brick's own ground from far, 100 m up: the hills beyond, at 300 m, are not levelled with it)
        let far = |c| far_of(c, 300);
        let mut open = vec![Ground::default().object(brick), far_of(brick, 100), far(nine), far(away)];
        open.extend(over.iter().map(|c| far(*c)));
        m7_open_format::write(open, &root).unwrap();
        m7_osm_format::write(vec![Map::default().object(Osm::Map, brick)], &root).unwrap();
        let two = Folders::read(&root, home).unwrap();
        let seen = two.far_cells();
        assert!(over.iter().all(|c| seen.contains(c)), "{} of {} cells", seen.len(), over.len() + 1);
        assert!(!seen.contains(&away), "a cell far off");
        let f = m7_open_format::frame_of(home);
        for c in over {
            let b = f.bbox(c);
            let p = [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])];
            assert_eq!(two.panorama(c).unwrap().unwrap().sample(p[0], p[1]), 300.0, "{}", c.token());
            assert_eq!(two.header(c).unwrap().world.frame, two.header(nine).unwrap().world.frame);
        }
        let w = crate::world_store::World::open(&root, None).unwrap();
        let pictures = crate::brick_pictures::of(w.region());
        pictures.read_now([w.directory.start[0], w.directory.start[1]]);
        let fars = pictures.of_level(crate::world_bake::FAR_LEVEL);
        assert_eq!(fars.iter().map(|o| o.cell).collect::<BTreeSet<_>>(), seen);
        let b = m7_scene::world::grow(f.bbox(brick), 1000.0);
        for o in fars {
            let of = o.parts.iter().filter(|p| p.group == 0).flat_map(|p| &p.pos).map(|v| [v[0] as f64 + o.reference[0], v[1] as f64, v[2] as f64 + o.reference[2]]);
            let past: Vec<f64> = of.filter(|v| v[0] < b[0] || v[0] > b[1] || v[2] < b[2] || v[2] > b[3]).map(|v| v[1]).collect();
            assert!(o.parts.iter().flat_map(|p| p.pos.iter().flatten()).all(|v| v.is_finite()), "{}: a corner without a height", o.cell.token());
            // (the rest are the skirts under the edges)
            let up = past.iter().filter(|y| (**y - 300.0).abs() < 0.1).count();
            assert!(up * 10 > past.len() * 8, "{}: {up} of {} corners at 300 m", o.cell.token(), past.len());
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// No place has rules of its own: with every name in the map another one, each brick is joined and looks as before,
    /// but for the names themselves.
    #[cfg(unix)]
    #[test]
    fn a_brick_is_the_same_whatever_its_places_are_called() {
        use crate::world_bricks::Bricks;
        use m7_osm_format::{Brick, Kind, Object};
        let Some((root, regions)) = crate::setts_world_tests::regions() else { return };
        if !are_at(&root) {
            eprintln!("*** SKIPPED: no bricks of two folders in M7_WORLD ***");
            return;
        }
        let files = [11, 9].into_iter().flat_map(|l| std::fs::read_dir(root.join(format!("{}/{l}", m7_osm_format::FOLDER))).unwrap());
        let mut objects: Vec<Object> = files.map(|f| Object::from_bytes(&std::fs::read(f.unwrap().path()).unwrap()).unwrap()).collect();
        let mut maps: Vec<Option<Brick>> = objects.iter().map(|o| (o.kind == Kind::Map).then(|| Brick::read(o).unwrap())).collect();
        // (another name that sorts as the old one does)
        let known = maps.iter().flatten().flat_map(|m| m.texts.iter().chain(m.places.iter().map(|p| &p.name))).cloned();
        let known: Vec<String> = known.collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        let other = |n: &mut String| *n = if n.is_empty() { String::new() } else { format!("{:05}", known.binary_search(n).unwrap()) };
        for (o, m) in objects.iter_mut().zip(&mut maps) {
            if let Some(mut m) = m.take() {
                m.texts.iter_mut().chain(m.places.iter_mut().map(|p| &mut p.name)).for_each(other);
                *o = m.object(Kind::Map, o.cell);
            }
        }
        let to = crate::world_bricks::tests::scratch("other-names");
        std::fs::create_dir_all(&to).unwrap();
        m7_osm_format::write(objects, &to).unwrap();
        // (the other folders as they are; a set has `overrides/` or not)
        for folder in [m7_open_format::FOLDER, m7_scene::overrides::FOLDER] {
            if let Ok(from) = std::fs::canonicalize(root.join(folder)) {
                std::os::unix::fs::symlink(from, to.join(folder)).unwrap();
            }
        }
        let renamed = Bricks::regions_uncached(&to).unwrap();
        assert_eq!(regions.len(), renamed.len());
        // What a brick is made of, its names left out, and the names on its signs.
        let made = |b: &Bricks, c: Cell| {
            let full = b.full(c).unwrap();
            let (s, look) = (&full.scene, crate::scenery_view::Look::of(&full.scene));
            use m7_scene::format::prop::{NAME_SIGN, TOWN_IN, TOWN_OUT};
            let signs = s.props.iter().filter(|p| matches!(p.kind, TOWN_IN | TOWN_OUT | NAME_SIGN) && p.value >= 0.0);
            let names: Vec<String> = signs.filter_map(|p| s.places.get(p.value as usize)).map(|p| p.name.clone()).collect();
            let (mut roads, mut structures) = (s.roads.clone(), s.structures.clone());
            roads.iter_mut().for_each(|r| r.name.clear());
            structures.iter_mut().for_each(|g| g.name.clear());
            let things = (s.buildings.clone(), s.walls.clone(), s.trees.clone(), s.props.clone());
            ((roads, structures), things, look, format!("{:?}", full.parked), names)
        };
        let (mut bricks, mut signs, mut wrong) = (0, 0, Vec::new());
        for (b, r) in regions.iter().zip(&renamed) {
            for c in b.brick_cells().into_iter().filter_map(Cell::from_id) {
                let (x, y) = (made(b, c), made(r, c));
                let same = [x.0 == y.0, x.1 == y.1, x.2 == y.2, x.3 == y.3];
                for (what, _) in ["roads", "houses and what stands about", "look", "parked cars"].iter().zip(same).filter(|w| !w.1) {
                    wrong.push(format!("{}: other {what}", c.token()));
                }
                assert_eq!(x.4.len(), y.4.len());
                signs += x.4.iter().zip(&y.4).filter(|(p, q)| p != q).count();
                bricks += 1;
            }
        }
        let _ = std::fs::remove_dir_all(&to);
        println!("{bricks} bricks, {signs} names on signs changed");
        assert!(bricks > 0 && signs > 0 && wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
