//! What the world holds, for the globe (`globe`): the tiles its directories reach, which of
//! them are on this disk, the places, where each area starts, and the pictures from above.
//!
//! The world is laid out the same in a baked folder, in the bucket and in the cache
//! (docs/superpowers/specs/2026-12-19-world-scene-design.md, 10.4; written by
//! `7m --bake-world`): `f1/5/<token>.m7t` are the directories, each listing its far
//! objects, which list their mids, which list their tiles. Following the lists is how
//! anything knows what exists; nothing here looks at a file's name to learn it.
//!
//! It is read through a [`Reader`]: a folder ([`Folder`]), or this run's source ([`Run`]:
//! `world_fetch`, a folder or a download with its cache).
//!
//! No geometry is read. A directory is a small scene file (the frame, the start, the
//! places); of a far or mid object only its end is read, where its children are listed
//! ([`children_at_end`]): from a file its last bytes, from a server a range request. So an
//! area's tiles are listed from a few kilobytes. (Of a download the far objects are
//! fetched whole all the same: the game reads every one when it opens the world, and they
//! are then in the cache.)
//!
//! A tile is on this disk when its object is in the folder or the cache. A far or mid
//! object that cannot be read is noted (`Listing::unread`): what lies under it is not
//! known.

use crate::world_bake::{DIR_LEVEL, FAR_LEVEL, MID_LEVEL};
use m7_scene::s2cell::{self, Cell};
use m7_scene::topview::TopList;
use m7_scene::world::TILE_LEVEL;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// Where the world's objects are read from. Names are under `f1/`.
pub trait Reader: Send + Sync {
    /// The directories that exist, with their objects' bytes.
    fn directories(&self) -> Result<Vec<(Cell, Vec<u8>)>, String>;
    /// An object whole.
    fn whole(&self, rel: &str) -> Result<Vec<u8>, String>;
    /// The last `n` bytes of an object.
    fn tail(&self, rel: &str, n: usize) -> Result<Vec<u8>, String>;
    /// Whether the object is on this disk.
    fn has(&self, rel: &str) -> bool;
    /// Whether an object that is not on this disk can be fetched.
    fn fetches(&self) -> bool;
    /// The folder holding the `f1/` on this disk, if any.
    fn home(&self) -> Option<PathBuf>;
    /// What it is, in words.
    fn name(&self) -> String;
}

/// A folder holding `f1/`: a bake's.
pub struct Folder(pub PathBuf);

impl Folder {
    fn file(&self, rel: &str) -> PathBuf {
        self.0.join("f1").join(rel)
    }
}

impl Reader for Folder {
    fn directories(&self) -> Result<Vec<(Cell, Vec<u8>)>, String> {
        let dir = self.file(&DIR_LEVEL.to_string());
        let mut out = Vec::new();
        for e in std::fs::read_dir(&dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .flatten()
        {
            let name = e.file_name().to_string_lossy().to_string();
            let cell = name
                .strip_suffix(".m7t")
                .and_then(Cell::from_token)
                .filter(|c| c.level == DIR_LEVEL);
            if let Some(c) = cell {
                out.push((
                    c,
                    std::fs::read(e.path()).map_err(|e| format!("{name}: {e}"))?,
                ));
            }
        }
        out.sort_by_key(|d| d.0);
        Ok(out)
    }
    fn whole(&self, rel: &str) -> Result<Vec<u8>, String> {
        std::fs::read(self.file(rel)).map_err(|e| format!("{rel}: {e}"))
    }
    fn tail(&self, rel: &str, n: usize) -> Result<Vec<u8>, String> {
        use std::io::{Read, Seek, SeekFrom};
        let err = |e: std::io::Error| format!("{rel}: {e}");
        let mut f = std::fs::File::open(self.file(rel)).map_err(err)?;
        let n = (n as u64).min(f.metadata().map_err(err)?.len());
        let mut b = vec![0u8; n as usize];
        f.seek(SeekFrom::End(-(n as i64)))
            .and_then(|_| f.read_exact(&mut b))
            .map_err(err)?;
        Ok(b)
    }
    fn has(&self, rel: &str) -> bool {
        self.file(rel).is_file()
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

/// This run's source (`world_fetch`): a baked folder, or a download with its cache.
pub struct Run;

impl Reader for Run {
    fn directories(&self) -> Result<Vec<(Cell, Vec<u8>)>, String> {
        crate::world_fetch::directories()
    }
    fn whole(&self, rel: &str) -> Result<Vec<u8>, String> {
        crate::world_fetch::get(rel)
    }
    fn tail(&self, rel: &str, n: usize) -> Result<Vec<u8>, String> {
        // A far object of a download is fetched whole: the game reads every one when it
        // opens the world, and from the cache that does not wait.
        if self.fetches() && rel.starts_with(&format!("{FAR_LEVEL}/")) && !self.has(rel) {
            let b = crate::world_fetch::get(rel)?;
            return Ok(b[b.len().saturating_sub(n)..].to_vec());
        }
        crate::world_fetch::tail(rel, n)
    }
    fn has(&self, rel: &str) -> bool {
        crate::world_fetch::has(rel)
    }
    fn fetches(&self) -> bool {
        matches!(
            crate::world_fetch::source(),
            Some(crate::world_fetch::Source::Http(_))
        )
    }
    fn home(&self) -> Option<PathBuf> {
        crate::world_fetch::home()
    }
    fn name(&self) -> String {
        match crate::world_fetch::source() {
            Some(crate::world_fetch::Source::Folder(p)) => p.display().to_string(),
            Some(crate::world_fetch::Source::Http(base)) => format!("{base} (cached)"),
            None => "no world".into(),
        }
    }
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

/// What the world's directories reach.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    /// The directories read (their cells).
    pub dirs: Vec<Cell>,
    /// Every tile listed, with the checksum its mid object names it by.
    pub tiles: BTreeMap<Cell, u64>,
    /// The mid and far objects read, with the checksums their parents name them by.
    pub mids: BTreeMap<Cell, u64>,
    pub fars: BTreeMap<Cell, u64>,
    /// The tiles whose objects are on this disk.
    pub on_disk: BTreeSet<Cell>,
    /// The pictures from above that the directories' lists name (`topview::TopList`), with
    /// their checksums: of tiles, mid and far cells.
    pub pictures: BTreeMap<Cell, u64>,
    pub places: Vec<Place>,
    pub areas: Vec<Area>,
    /// Whether a tile that is not on this disk can be fetched.
    pub fetches: bool,
    /// Objects listed but not read (not there, or not what they should be), each with the
    /// reason; or why no directory was read.
    pub unread: Vec<String>,
}

/// A tile's name under `f1/`.
pub fn tile_name(c: Cell, sum: u64) -> String {
    format!("{}/{}.{sum:016x}.m7t", c.level, c.token())
}

/// The children a far or mid object lists, read from its end without the rest: `u32` their
/// count, a `u64` checksum each, then the object's own checksum (`m7_scene::meshfile`).
/// `n`: how many it must list. Nothing else of the object is checked, since that takes
/// the whole of it.
pub fn children_at_end(reader: &dyn Reader, rel: &str, n: usize) -> Result<Vec<u64>, String> {
    let want = 4 + 8 * n + 8;
    let b = reader.tail(rel, want)?;
    if b.len() != want || u32::from_le_bytes(b[..4].try_into().unwrap()) as usize != n {
        return Err(format!("{rel}: does not end in a list of {n} children"));
    }
    Ok(b[4..4 + 8 * n]
        .chunks_exact(8)
        .map(|c| u64::from_le_bytes(c.try_into().unwrap()))
        .collect())
}

/// A directory: the scene file inside its object.
fn directory(object: &[u8], cell: Cell) -> Result<m7_scene::Scene, String> {
    let file = m7_scene::world::object_scene_file(object)?;
    let scene = m7_scene::Scene::from_bytes(&file)?;
    match &scene.world.tile {
        Some(t) if (t.face, t.level, t.i, t.j) == (cell.face, cell.level, cell.i, cell.j) => {
            Ok(scene)
        }
        _ => Err("not the directory of its name's cell".into()),
    }
}

/// `jobs` done side by side, at most eight at once, in their order.
fn side_by_side<T: Send + Sync, R: Send>(jobs: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let mut out = Vec::with_capacity(jobs.len());
    for batch in jobs.chunks(8) {
        std::thread::scope(|sc| {
            let asks: Vec<_> = batch.iter().map(|j| sc.spawn(|| f(j))).collect();
            out.extend(asks.into_iter().map(|h| h.join().unwrap()));
        });
    }
    out
}

/// What the directories reach, down to the tiles.
pub fn list(reader: &dyn Reader) -> Listing {
    let mut l = Listing {
        fetches: reader.fetches(),
        ..Default::default()
    };
    let objects = match reader.directories() {
        Ok(o) => o,
        Err(e) => {
            l.unread.push(e);
            return l;
        }
    };
    // How many children a cell lists `levels` down.
    let count = |levels: u8| 1usize << (2 * levels);
    let mut fars: Vec<(Cell, u64)> = Vec::new();
    for (d, object) in objects {
        let name = crate::world_fetch::directory_name(d);
        let dir = match directory(&object, d) {
            Ok(s) => s,
            Err(e) => {
                l.unread.push(format!("{name}: {e}"));
                continue;
            }
        };
        l.dirs.push(d);
        // The area's start and places: every directory of an area repeats them.
        if let Some(f) = m7_scene::world::s2frame(&dir) {
            let latlon = |x: f64, z: f64| s2cell::latlon_of_xyz(f.xyz(x, z));
            let same =
                |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
            let tile = dir.world.tile.as_ref();
            let name = tile.map(|t| t.area.clone()).unwrap_or_default();
            let area = Area {
                name: name.clone(),
                start: latlon(dir.start[0], dir.start[1]),
            };
            if !l
                .areas
                .iter()
                .any(|a| a.name == area.name && same(a.start, area.start))
            {
                l.areas.push(area);
            }
            for p in &dir.places {
                let at = latlon(p.p[0], p.p[1]);
                if !l
                    .places
                    .iter()
                    .any(|q| q.name == p.name && same(q.latlon, at))
                {
                    l.places.push(Place {
                        name: p.name.clone(),
                        kind: p.kind.clone(),
                        latlon: at,
                        area: name.clone(),
                    });
                }
            }
        }
        // The pictures of its cells, if it has a list of them.
        if let Ok(list) = reader
            .whole(&TopList::path(d))
            .and_then(|b| TopList::from_bytes(&b))
        {
            if list.cell == d {
                l.pictures.extend(list.pictures);
            }
        }
        let listed = d.children(FAR_LEVEL - d.level).zip(&dir.world.kids);
        fars.extend(listed.filter(|x| *x.1 != 0).map(|(c, &s)| (c, s)));
    }
    // The far objects' lists of mids, then the mids' of tiles: side by side (of a
    // download each is a request).
    let far_rel = |&(c, s): &(Cell, u64)| format!("{}/{}.{s:016x}.far.m7m", c.level, c.token());
    let mid_rel = |&(c, s): &(Cell, u64)| format!("{}/{}.{s:016x}.mid.m7m", c.level, c.token());
    let read = side_by_side(&fars, |f| {
        children_at_end(reader, &far_rel(f), count(MID_LEVEL - FAR_LEVEL))
    });
    let mut mids: Vec<(Cell, u64)> = Vec::new();
    for (&(fc, fs), kids) in fars.iter().zip(read) {
        match kids {
            Ok(kids) => {
                l.fars.insert(fc, fs);
                let listed = fc.children(MID_LEVEL - fc.level).zip(kids);
                mids.extend(listed.filter(|x| x.1 != 0));
            }
            Err(e) => l.unread.push(e),
        }
    }
    let read = side_by_side(&mids, |m| {
        children_at_end(reader, &mid_rel(m), count(TILE_LEVEL - MID_LEVEL))
    });
    for (&(mc, ms), kids) in mids.iter().zip(read) {
        match kids {
            Ok(kids) => {
                l.mids.insert(mc, ms);
                let listed = mc.children(TILE_LEVEL - mc.level).zip(kids);
                for (tc, ts) in listed.filter(|x| x.1 != 0) {
                    l.tiles.insert(tc, ts);
                    if reader.has(&tile_name(tc, ts)) {
                        l.on_disk.insert(tc);
                    }
                }
            }
            Err(e) => l.unread.push(e),
        }
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use m7_scene::format::{CoverGrid, FrameRec, Grid, Scene, TileRec, WorldExt};
    use m7_scene::meshfile::{Kind, MeshObject, Part};
    use std::path::Path;

    /// A directory's scene, shaped as `world_bake::directory` makes it.
    fn directory_scene(d: Cell, kids: Vec<u64>, places: Vec<m7_scene::format::Place>) -> Scene {
        let t = m7_scene::geo::Tangent::new(45.885, 10.842);
        let f = m7_scene::s2frame::S2Frame::of(&t);
        let empty = m7_scene::lattice::Lattice::new(0.0, 0.0, 1.0, 2, 2, 2);
        Scene {
            name: "world".into(),
            title: "World".into(),
            attribution: Vec::new(),
            notes: Vec::new(),
            zone: 32,
            origin_utm: [0.0, 0.0],
            origin_latlon: [45.885, 10.842],
            start: [200.0, -100.0, 0.5],
            sea_level: m7_scene::format::NO_SEA,
            waters: Vec::new(),
            water: Default::default(),
            grid: Grid {
                fine: empty.clone(),
                far: Default::default(),
            },
            cover: CoverGrid {
                cells: empty,
                far: Default::default(),
            },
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
            places,
            panorama: Default::default(),
            rough: Default::default(),
            world: WorldExt {
                frame: Some(FrameRec {
                    lat0: t.lat0,
                    lon0: t.lon0,
                    ne: t.ne,
                    nn: t.nn,
                    p0: f.p0,
                    ex: f.ex,
                    ez: f.ez,
                }),
                tile: Some(TileRec {
                    face: d.face,
                    level: d.level,
                    i: d.i,
                    j: d.j,
                    area: "busa".into(),
                    margin: 0.0,
                    bake: 1,
                }),
                kids,
                ..Default::default()
            },
        }
    }

    /// A far or mid object with a triangle in it and these children.
    fn picture(cell: Cell, kind: Kind, kids: Vec<u64>) -> Vec<u8> {
        MeshObject {
            cell,
            kind,
            reference: [1.0, 2.0, 3.0],
            parts: vec![Part {
                group: 0,
                pos: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
                nor: vec![[0, 32767, 0]],
                col: vec![[9, 9, 9, 255]; 3],
                ranges: vec![(0, 1, 77)],
            }],
            grids: Vec::new(),
            calls: Vec::new(),
            kids,
        }
        .to_bytes()
    }

    /// The children list of `parent` `levels` down, with these children's checksums.
    fn kids(parent: Cell, levels: u8, sums: &[(Cell, u64)]) -> Vec<u64> {
        parent
            .children(levels)
            .map(|c| sums.iter().find(|s| s.0 == c).map_or(0, |s| s.1))
            .collect()
    }

    fn put(base: &Path, rel: &str, bytes: &[u8]) {
        let p = base.join("f1").join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    #[test]
    fn the_children_at_the_end_are_the_object_s() {
        let dir = std::env::temp_dir().join(format!("m7-globe-kids-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let c = Cell::of_latlon(45.885, 10.842, 11);
        let list: Vec<u64> = (0..16)
            .map(|k| if k % 3 == 0 { 0 } else { 0x1000 + k })
            .collect();
        let bytes = picture(c, Kind::Mid, list.clone());
        let reader = Folder(dir.clone());
        put(&dir, "11/mid.m7m", &bytes);
        // As the whole object's reader has them; another count, a cut file and an object
        // that is not there are refused.
        assert_eq!(MeshObject::from_bytes(&bytes).unwrap().kids, list);
        assert_eq!(children_at_end(&reader, "11/mid.m7m", 16), Ok(list));
        assert!(children_at_end(&reader, "11/mid.m7m", 4).is_err());
        put(&dir, "11/mid.m7m", &bytes[..40]);
        assert!(children_at_end(&reader, "11/mid.m7m", 16).is_err());
        assert!(children_at_end(&reader, "11/nowhere.m7m", 16).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_folder_is_listed_through_its_directories() {
        let dir = std::env::temp_dir().join(format!("m7-globe-list-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        // One directory, two far objects listed (one not in the folder), one mid, three
        // tiles listed, two of them in the folder; and a tile's file nothing lists.
        let tile = Cell::of_latlon(45.885, 10.842, TILE_LEVEL);
        let (mid, far, d) = (
            tile.parent(MID_LEVEL),
            tile.parent(FAR_LEVEL),
            tile.parent(DIR_LEVEL),
        );
        let others: Vec<Cell> = mid.children(2).filter(|c| *c != tile).take(2).collect();
        let tiles = [(tile, 0xa1), (others[0], 0xa2), (others[1], 0xa3)];
        let mid_bytes = picture(mid, Kind::Mid, kids(mid, 2, &tiles));
        let mid_sum = MeshObject::checksum(&mid_bytes);
        let far_bytes = picture(far, Kind::Far, kids(far, 2, &[(mid, mid_sum)]));
        let far_sum = MeshObject::checksum(&far_bytes);
        let gone = d.children(4).find(|c| *c != far).unwrap();
        let place = |name: &str, kind: &str, p: [f64; 2]| m7_scene::format::Place {
            name: name.into(),
            kind: kind.into(),
            s: 0.0,
            p,
            start: None,
        };
        let scene = directory_scene(
            d,
            kids(d, 4, &[(far, far_sum), (gone, 0xdead)]),
            vec![
                place("Riva", "town", [0.0, 0.0]),
                place("Arco", "town", [1000.0, -5000.0]),
            ],
        );
        put(
            &dir,
            &format!("5/{}.m7t", d.token()),
            &m7_scene::world::object_bytes(&scene.to_bytes()),
        );
        put(
            &dir,
            &format!("9/{}.{far_sum:016x}.far.m7m", far.token()),
            &far_bytes,
        );
        put(
            &dir,
            &format!("11/{}.{mid_sum:016x}.mid.m7m", mid.token()),
            &mid_bytes,
        );
        put(&dir, &format!("13/{}.{:016x}.m7t", tile.token(), 0xa1), b"");
        put(
            &dir,
            &format!("13/{}.{:016x}.m7t", others[0].token(), 0xa2),
            b"",
        );
        // (the third listed tile under another checksum: not the one listed)
        put(
            &dir,
            &format!("13/{}.{:016x}.m7t", others[1].token(), 0xbad),
            b"",
        );
        let stray = mid
            .children(2)
            .find(|c| !tiles.iter().any(|t| t.0 == *c))
            .unwrap();
        put(
            &dir,
            &format!("13/{}.{:016x}.m7t", stray.token(), 0xa4),
            b"",
        );
        put(&dir, "5/notes.txt", b"");
        // Pictures of the tile and of its mid cell, listed beside the directory; a list
        // under another directory's name is not taken.
        let pictures = TopList {
            cell: d,
            pictures: vec![(mid, 0x70), (tile, 0x71)],
        };
        put(&dir, &TopList::path(d), &pictures.to_bytes());

        let l = list(&Folder(dir.clone()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(l.dirs, [d]);
        assert!(!l.fetches);
        assert_eq!(l.pictures, pictures.pictures.iter().copied().collect());
        assert_eq!(l.tiles, tiles.into_iter().collect());
        assert_eq!(l.mids, [(mid, mid_sum)].into_iter().collect());
        assert_eq!(l.fars, [(far, far_sum)].into_iter().collect());
        assert!(l.places.iter().all(|p| p.area == "busa"));
        assert_eq!(l.on_disk, [tile, others[0]].into_iter().collect());
        assert_eq!(l.unread.len(), 1, "{:?}", l.unread);
        assert!(l.unread[0].starts_with(&format!("9/{}.", gone.token())));
        // The start and the places, at their latitude and longitude: Riva on the frame's
        // point, Arco a kilometre east and five north of it, the start 200 m east and
        // 100 m north.
        assert_eq!(l.areas.len(), 1);
        assert_eq!(l.areas[0].name, "busa");
        let near = |a: [f64; 2], lat: f64, lon: f64| {
            (a[0] - lat).abs() < 1e-6 && (a[1] - lon).abs() < 1e-6
        };
        assert!(
            near(l.places[0].latlon, 45.885, 10.842),
            "{:?}",
            l.places[0]
        );
        let m = 1.0 / 111_195.0; // a metre of latitude in degrees, near enough
        assert!((l.places[1].latlon[0] - (45.885 + 5000.0 * m)).abs() < 1e-4);
        assert!(l.places[1].latlon[1] > 10.842 && l.places[1].latlon[1] < 10.86);
        assert!((l.areas[0].start[0] - (45.885 + 100.0 * m)).abs() < 1e-5);
        assert!(l.areas[0].start[1] > 10.842);
        assert_eq!(
            (l.places[0].name.as_str(), l.places[1].kind.as_str()),
            ("Riva", "town")
        );
        // A folder with no directory lists nothing, and says why.
        let none = list(&Folder(dir.join("nowhere")));
        assert!(none.dirs.is_empty() && none.tiles.is_empty() && none.unread.len() == 1);
    }

    #[test]
    fn two_directories_of_one_area_give_its_places_once() {
        let dir = std::env::temp_dir().join(format!("m7-globe-two-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let a = Cell::of_latlon(45.885, 10.842, DIR_LEVEL);
        let b = a.neighbours().into_iter().flatten().next().unwrap();
        let place = m7_scene::format::Place {
            name: "Riva".into(),
            kind: "town".into(),
            s: 0.0,
            p: [0.0, 0.0],
            start: None,
        };
        for d in [a, b] {
            let scene = directory_scene(d, vec![0; 256], vec![place.clone()]);
            put(
                &dir,
                &format!("5/{}.m7t", d.token()),
                &m7_scene::world::object_bytes(&scene.to_bytes()),
            );
        }
        // A directory under another cell's name is not read.
        let scene = directory_scene(a, vec![0; 256], Vec::new());
        let wrong = a.neighbours().into_iter().flatten().nth(1).unwrap();
        put(
            &dir,
            &format!("5/{}.m7t", wrong.token()),
            &m7_scene::world::object_bytes(&scene.to_bytes()),
        );
        let l = list(&Folder(dir.clone()));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(
            (l.dirs.len(), l.places.len(), l.areas.len(), l.unread.len()),
            (2, 1, 1, 1)
        );
        assert!(l.tiles.is_empty());
    }
}
