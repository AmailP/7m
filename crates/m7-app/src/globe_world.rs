//! What the world holds, for the globe (`globe`): the tiles of its scene bricks, which of
//! them are on this disk, the places, where each area starts, and the pictures from above.
//!
//! The world is a folder of scene bricks (`v11/`, `world_bricks`), laid out the same in a
//! baked folder, in a zip, in the bucket and in the cache: the index names the level-5
//! cells, each cell's list names its bricks, and beside each list lie its places and the
//! list of its pictures from above (`topview::TopList`). Following the lists is how
//! anything knows what exists; nothing here looks at a file's name to learn it.
//!
//! It is read through a [`Reader`]: a folder ([`Folder`]), or a source of `world_fetch`
//! ([`Fetched`]: a folder, a zip, or a download with its cache).
//!
//! No geometry is read: a region's places and starts are its headers' and its places
//! lists' (`world_bricks::Bricks::directory`), its tiles the cells of the bricks its lists
//! name. A list that cannot be read is noted (`Listing::unread`).

use m7_scene::s2cell::{self, Cell};
use m7_scene::topview::TopList;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// Where the world's objects are read from. Names are under the folder of the bricks.
pub trait Reader: Send + Sync {
    /// An object whole.
    fn whole(&self, rel: &str) -> Result<Vec<u8>, String>;
    /// Whether an object that is not on this disk can be fetched.
    fn fetches(&self) -> bool;
    /// The folder of the bricks on this disk (or their zip), if any.
    fn home(&self) -> Option<PathBuf>;
    /// What it is, in words.
    fn name(&self) -> String;
    /// Whether a list is the cache's copy, the network not having answered.
    fn out_of_date(&self) -> bool {
        false
    }
}

/// A folder of scene bricks (holding `index.m7i`, `osm/`, `open/`): a bake's.
#[cfg(test)]
pub struct Folder(pub PathBuf);

#[cfg(test)]
impl Folder {
    fn file(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }
}

#[cfg(test)]
impl Reader for Folder {
    fn whole(&self, rel: &str) -> Result<Vec<u8>, String> {
        std::fs::read(self.file(rel)).map_err(|e| format!("{rel}: {e}"))
    }
    fn fetches(&self) -> bool {
        false
    }
    fn home(&self) -> Option<PathBuf> {
        Some(self.0.clone())
    }
    fn name(&self) -> String {
        self.0.display().to_string()
    }
}

/// A source of `world_fetch`: a baked folder, a zip, or a download with its cache.
pub struct Fetched(pub std::sync::Arc<crate::world_fetch::Fetcher>);

impl Reader for Fetched {
    fn whole(&self, rel: &str) -> Result<Vec<u8>, String> {
        self.0.get(rel)
    }
    fn fetches(&self) -> bool {
        matches!(self.0.source(), crate::world_fetch::Source::Http(_))
    }
    fn home(&self) -> Option<PathBuf> {
        Some(self.0.home())
    }
    fn name(&self) -> String {
        use crate::world_fetch::Source;
        match self.0.source() {
            Source::Folder(p) | Source::Zip(p) => p.display().to_string(),
            Source::Http(base) => format!("{base} (cached)"),
        }
    }
    fn out_of_date(&self) -> bool {
        self.0.out_of_date()
    }
}

/// What reads a side of the globe's switch, or why it cannot be read.
pub fn reader_of(side: crate::world_fetch::Side) -> Result<std::sync::Arc<dyn Reader>, String> {
    Ok(std::sync::Arc::new(Fetched(crate::world_fetch::side(side)?)))
}

/// A named place (a town, a village, ...).
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    /// OpenStreetMap's `place` value: city, town, village, suburb, hamlet, ...; or
    /// `city_limit`, a place named by the route's own entry signs.
    pub kind: String,
    /// Latitude and longitude [deg].
    pub latlon: [f64; 2],
    /// The area it is in (`Area::name`).
    pub area: String,
}

/// A baked area: its name and where its car starts (latitude, longitude) [deg].
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub name: String,
    pub start: [f64; 2],
}

/// What the world's bricks hold.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    /// The level-5 cells of the regions read.
    pub dirs: Vec<Cell>,
    /// Every tile of the bricks listed (the cells of level `TILE_LEVEL` in them).
    pub tiles: BTreeSet<Cell>,
    /// The tiles whose bricks are on this disk.
    pub on_disk: BTreeSet<Cell>,
    /// The pictures from above that the cells' lists name (`topview::TopList`), with
    /// their checksums: of tiles, bricks and level-9 cells.
    pub pictures: BTreeMap<Cell, u64>,
    pub places: Vec<Place>,
    pub areas: Vec<Area>,
    /// Whether a tile that is not on this disk can be fetched.
    pub fetches: bool,
    /// Why the bricks, or a list of them, could not be read.
    pub unread: Vec<String>,
}

/// What the bricks `reader` reads hold, of every region: listed from the bricks
/// (`list_bricks`); where there are none to read, `unread` says so.
pub fn list(reader: &dyn Reader) -> Listing {
    let empty = |why: String| Listing { fetches: reader.fetches(), unread: vec![why], ..Default::default() };
    match reader.home().map(|h| crate::world_bricks::regions(&h)) {
        Some(Ok(b)) => list_bricks(reader, &b),
        Some(Err(e)) => empty(e),
        None => empty(format!("{}: no scene bricks", reader.name())),
    }
}

/// The starts and places of region `name`, from its directory `dir`
/// (`world_bricks::Bricks::directory`), each once.
fn add_places(l: &mut Listing, name: &str, dir: &m7_scene::Scene) {
    let Some(f) = m7_scene::world::s2frame(dir) else { return };
    let latlon = |x: f64, z: f64| s2cell::latlon_of_xyz(f.xyz(x, z));
    let same = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
    for p in &dir.places {
        let at = latlon(p.p[0], p.p[1]);
        // (the starts are listed among the places)
        if p.kind == "start" {
            let s = p.start.map_or(at, |s| latlon(s[0], s[1]));
            if !l.areas.iter().any(|a| a.name == p.name && same(a.start, s)) {
                l.areas.push(Area { name: p.name.clone(), start: s });
            }
            continue;
        }
        if !l.places.iter().any(|q| q.name == p.name && same(q.latlon, at)) {
            l.places.push(Place {
                name: p.name.clone(),
                kind: p.kind.clone(),
                latlon: at,
                area: name.to_string(),
            });
        }
    }
}

/// What a folder of scene bricks holds, for the globe: of each of its regions the places and
/// starts (its directory, `world_bricks::Bricks::directory`), and the tiles of its bricks'
/// cells, on this disk unless the folder stands for a download.
fn list_bricks(reader: &dyn Reader, regions: &[std::sync::Arc<crate::world_bricks::Bricks>]) -> Listing {
    let mut l = Listing {
        fetches: reader.fetches(),
        ..Default::default()
    };
    for b in regions {
        let dir = b.directory();
        if let Some(t) = &dir.world.tile {
            l.dirs.push(Cell { face: t.face, level: t.level, i: t.i, j: t.j });
        }
        add_places(&mut l, &b.area, &dir);
        // (a folder without pictures from above is whole: its bricks are shown plain)
        for &c in &b.cells {
            let list = reader.whole(&format!("{}/{}", m7_scene::bricks::OSM, TopList::path(c)));
            let Ok(b) = list else { continue };
            match TopList::from_bytes(&b) {
                Ok(list) if list.cell == c => {
                    if reader.whole(&m7_scene::bricks::List::path(c)).is_ok_and(|b| !list.is_of(&b)) {
                        bevy::log::warn!("{}: pictures of other bricks than these (they are left out)", TopList::path(c));
                    }
                    l.pictures.extend(list.pictures);
                }
                Ok(_) => bevy::log::warn!("{}: another cell's list of pictures, not shown", TopList::path(c)),
                Err(e) => bevy::log::warn!("{}: {e}: no pictures", TopList::path(c)),
            }
        }
    }
    for c in regions.iter().flat_map(|b| b.brick_cells()).filter_map(Cell::from_id) {
        for t in c.children(m7_scene::world::TILE_LEVEL - c.level) {
            l.tiles.insert(t);
            if !l.fetches {
                l.on_disk.insert(t);
            }
        }
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of made-up bricks is listed from its lists: its level-5 cell, the sixteen
    /// tiles of every brick, all on this disk; a folder holding no bricks says so.
    #[test]
    fn a_folder_of_bricks_is_listed_from_its_lists() {
        use crate::world_bricks::tests::{made_up_area, scratch};
        let at = [37.98, 14.23];
        let root = scratch("listed").join(m7_scene::bricks::FOLDER);
        let t = m7_scene::geo::Tangent::cells(at[0], at[1]);
        let q = t.latlon_to_local(at[0], at[1]);
        let (road, h, f) = made_up_area(t, q, 1024.0, false, (q, [1.0, 0.0], 400.0));
        crate::world_bricks::bake_road(&road, &h, &f, &root, None).unwrap();
        let l = list(&Folder(root.clone()));
        assert_eq!(l.unread, Vec::<String>::new());
        assert_eq!(l.dirs, vec![Cell::of_latlon(at[0], at[1], m7_scene::bricks::LIST_LEVEL)]);
        let regions = crate::world_bricks::regions(&root).unwrap();
        let bricks: usize = regions.iter().map(|r| r.brick_cells().len()).sum();
        assert!(bricks > 0 && l.tiles.len() == 16 * bricks, "{} tiles of {bricks} bricks", l.tiles.len());
        assert!(l.tiles.contains(&Cell::of_latlon(at[0], at[1], m7_scene::world::TILE_LEVEL)));
        assert!(l.on_disk == l.tiles && !l.fetches);
        let none = list(&Folder(root.join("nowhere")));
        assert!(none.dirs.is_empty() && none.tiles.is_empty());
        assert!(none.unread.len() == 1 && none.unread[0].contains("no scene bricks"), "{:?}", none.unread);
    }

    /// Two made-up scenes far apart in one folder, each in its own frame: both level-5
    /// cells, the tiles of both, each town once, under its own region and where it lies, and
    /// a start at each.
    #[test]
    fn two_regions_of_a_folder_are_both_listed() {
        let base = crate::world_bricks::tests::scratch("listed-two");
        let (root, at) = crate::globe_jump::tests::two_areas(&base);
        let l = list(&Folder(root.clone()));
        let areas = crate::world_store::areas_of(&root).unwrap();
        std::fs::remove_dir_all(&base).ok();
        assert!(l.unread.is_empty(), "{:?}", l.unread);
        let dirs: std::collections::BTreeSet<Cell> = l.dirs.iter().copied().collect();
        assert_eq!(dirs, at.map(|p| Cell::of_latlon(p[0], p[1], m7_scene::bricks::LIST_LEVEL)).into_iter().collect());
        assert_eq!(l.tiles.len(), areas.iter().map(|a| 16 * a.bricks.len()).sum::<usize>());
        assert_eq!((l.places.len(), l.areas.len()), (2, 2), "{:?} {:?}", l.places, l.areas);
        for (name, p) in ["South Town", "North Town"].into_iter().zip(at) {
            // (a millionth of a degree: 0.1 m)
            let there = |q: [f64; 2]| (q[0] - p[0]).abs() < 1e-6 && (q[1] - p[1]).abs() < 1e-6;
            let town = l.places.iter().find(|t| t.name == name).unwrap();
            assert!(there(town.latlon), "{town:?}");
            assert_eq!(town.area, crate::globe_jump::area_of_place(&areas, p).unwrap().0);
            assert!(there(l.areas.iter().find(|a| a.name == name).unwrap().start), "{:?}", l.areas);
            assert!(l.tiles.contains(&Cell::of_latlon(p[0], p[1], m7_scene::world::TILE_LEVEL)));
        }
        assert_ne!(l.places[0].area, l.places[1].area);
    }
}
