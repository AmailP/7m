//! The world's two folders of scene bricks, read side by side: `osm/` (the map alone) and
//! `open/` (the open data alone), each with its own index, lists and licence. A cell's
//! records are read from each, checked against that folder's list, and joined in memory
//! (`m7_scene::join`).

use crate::world_store::read_object;
use m7_scene::join::{self, Coarse};
use m7_scene::lattice::Dense;
use m7_scene::s2cell::Cell;
use m7_scene::Scene;
use m7_scene::object::{self, Kind};
use m7_open_format::{Far, Ground, Kind as Open};
use m7_osm_format::{Brick as Map, Kind as Osm};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The objects of one folder in a region: cell and kind to checksum.
type Rows<K> = HashMap<(u64, K), u64>;
/// The last few made of something, the oldest let go first.
type Held<T> = Mutex<Vec<(Cell, Arc<T>)>>;

/// The two folders' objects in one level-5 cell, whose frame they are in.
pub struct Folders {
    root: PathBuf,
    osm: Rows<Osm>,
    open: Rows<Open>,
    maps: Held<Map>,
    coarse: Held<Coarse>,
    panoramas: Held<Dense>,
}

/// How many are kept of each: the cells of a far view (its level-9 cell's sixteen bricks and
/// those round them), and the level-9 cells that meet at a corner, twice.
const COARSE_HELD: usize = 48;
const FAR_HELD: usize = 8;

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

fn held<T>(all: &Held<T>, most: usize, c: Cell, make: impl FnOnce() -> Result<T, String>) -> Result<Arc<T>, String> {
    let find = |v: &Vec<(Cell, Arc<T>)>| v.iter().find(|h| h.0 == c).map(|h| h.1.clone());
    if let Some(t) = find(&all.lock().unwrap()) {
        return Ok(t);
    }
    // (made outside the lock: two threads may make one twice, and one of them is kept)
    let t = Arc::new(make()?);
    let mut v = all.lock().unwrap();
    if let Some(t) = find(&v) {
        return Ok(t);
    }
    v.push((c, t.clone()));
    if v.len() > most {
        v.remove(0);
    }
    Ok(t)
}

impl Folders {
    /// The objects of level-5 cell `c`. A cell the map's folder does not list has a map with
    /// nothing in it.
    pub fn read(root: &Path, c: Cell) -> Result<Folders, String> {
        let osm = if index(root, m7_osm_format::FOLDER)?.contains(&c) { rows(root, c)? } else { Rows::new() };
        Ok(Folders { root: root.into(), osm, open: rows(root, c)?, maps: Mutex::default(), coarse: Mutex::default(), panoramas: Mutex::default() })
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

    fn ground(&self, c: Cell) -> Result<Option<Ground>, String> {
        read(&self.root, &self.open, Open::Ground, c)?.map(|o| Ground::of(&o)).transpose()
    }

    /// Brick `c` joined; None where there is no ground.
    pub fn brick(&self, c: Cell) -> Result<Option<Scene>, String> {
        let Some(ground) = self.ground(c)? else { return Ok(None) };
        let map = read(&self.root, &self.osm, Osm::Map, c)?.map(|o| Map::read(&o)).transpose()?.unwrap_or_default();
        let round = join::leans_on(c, &map).into_iter().filter_map(|n| self.ground(n).transpose()).collect::<Result<Vec<_>, _>>()?;
        let all: Vec<&Ground> = std::iter::once(&ground).chain(&round).collect();
        Ok(Some(join::brick(c, &map, &all)))
    }

    /// The map of level-9 cell `c` seen from far.
    fn far_map(&self, c: Cell) -> Result<Arc<Map>, String> {
        held(&self.maps, FAR_HELD, c, || Ok(read(&self.root, &self.osm, Osm::Far, c)?.map(|o| Map::read(&o)).transpose()?.unwrap_or_default()))
    }

    fn far_ground(&self, c: Cell) -> Result<Option<Far>, String> {
        read(&self.root, &self.open, Open::Far, c)?.map(|o| Far::of(&o)).transpose()
    }

    /// What is seen from far of level-11 cell `c`; None where nothing was measured.
    pub fn coarse(&self, c: Cell) -> Result<Option<Arc<Coarse>>, String> {
        if !self.open.contains_key(&(c.id(), Open::Far)) {
            return Ok(None);
        }
        let map = self.far_map(c.parent(m7_osm_format::FAR_LEVEL))?;
        held(&self.coarse, COARSE_HELD, c, || Ok(join::coarse(&map, &self.far_ground(c)?.unwrap_or_default()))).map(Some)
    }

    /// The panorama of level-9 cell `c`.
    pub fn panorama(&self, c: Cell) -> Result<Option<Arc<Dense>>, String> {
        if !self.open.contains_key(&(c.id(), Open::Far)) {
            return Ok(None);
        }
        held(&self.panoramas, FAR_HELD, c, || Ok(join::panorama(c, &self.far_ground(c)?.unwrap_or_default()))).map(Some)
    }

    /// The header of level-9 cell `c`.
    pub fn header(&self, c: Cell) -> Result<Scene, String> {
        let water = self.panorama(c)?.is_some_and(|p| join::open_water(&p));
        Ok(join::header(c, &*self.far_map(c)?, water))
    }
}
