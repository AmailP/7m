//! The rule of `open/`, held from outside: it is made from the files of the CC Baker's own
//! input folder and the rules given for them, nothing else, and says what they say. A made-up slope by the coast at
//! 38.03 N, 14.13 E.

use crate::{geo, write, Region, Sources, FRAME_LEVEL, TAKES};
use m7_cells::cut::Cutter;
use m7_cells::object::{index_of, INDEX, LEVEL};
use m7_cells::s2cell::{latlon_of_xyz, Cell};
use m7_cells::s2frame::S2Frame;
use m7_inputs::{sha256, Form, Inputs, LIST};
use m7_open_format::{frame_of, Area, Far, Ground, House, Kind, List, Nodes, Object, Platform, FAR_LEVEL, FAR_NODE, LICENCE, NODE, NONE, POSTS};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const ZONE: u32 = 33;
/// The zone the first lidar's files are in, one off from the slope's own.
const OFF_ZONE: u32 = 32;

/// The reviewed list and the sources, as the repository has them.
const REVIEWED: &str = include_str!("../../../packaging/inputs/open.txt");
const DESCRIBED: &str = include_str!("../../../packaging/inputs/open-sources.ron");

/// What a made-up source's heights are.
pub const SEA: (&str, &str) = ("heights", "metres above the sea");

/// A made-up source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Made {
    pub name: &'static str,
    pub licence: &'static str,
    /// What else its description says.
    says: &'static [(&'static str, &'static str)],
}
/// A lidar whose pixels are its own cells.
pub const OWN: Made = Made { name: "First lidar", licence: "CC BY 4.0", says: &[SEA] };
/// A lidar whose pixels are copies of a metric grid's.
pub const COPIED: Made = Made { name: "Second lidar", licence: "CC BY 4.0", says: &[SEA, ("copied_cells_m", "2"), ("copied_cells_on", "UTM")] };
/// An open technical map whose houses have two codes.
const DRAWN: Made = Made { name: "A technical map", licence: "CC BY 4.0", says: &[("codes_of_houses", "H1 H2")] };
const COARSE: Made = Made { name: "A coarse model", licence: "Copernicus DEM licence", says: &[SEA] };

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A folder of this test's own.
pub fn folder(name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let p = std::env::temp_dir().join(format!("m7-open-{}-{n}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// A GeoTIFF of one strip of 32-bit numbers: `w` x `h` pixels `data` (the first row north),
/// pixel size `px` (x, y), the north-west corner of the first pixel at `corner`, -9999 for none,
/// in the coordinates of this EPSG code: degrees for 4326, else a map.
pub fn geotiff(w: usize, h: usize, data: &[f32], px: [f64; 2], corner: [f64; 2], epsg: u16) -> Vec<u8> {
    assert_eq!(data.len(), w * h);
    let mut out: Vec<u8> = b"II*\0\0\0\0\0".to_vec();
    out.extend(data.iter().flat_map(|v| v.to_le_bytes()));
    let mut list = |v: Vec<u8>| {
        let at = out.len() as u32;
        out.extend(v);
        at.to_le_bytes()
    };
    let doubles = |v: &[f64]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let (size, tie) = (list(doubles(&[px[0], px[1], 0.0])), list(doubles(&[0.0, 0.0, 0.0, corner[0], corner[1], 0.0])));
    let (model, key) = if epsg == 4326 { (2, 2048) } else { (1, 3072) };
    let keys = list([1u16, 1, 0, 3, 1024, 0, 1, model, 1025, 0, 1, 1, key, 0, 1, epsg].iter().flat_map(|v| v.to_le_bytes()).collect());
    let none = list(b"-9999\0".to_vec());
    let long = |v: usize| (v as u32).to_le_bytes();
    let entries: [(u16, u16, usize, [u8; 4]); 15] = [
        (256, 4, 1, long(w)),
        (257, 4, 1, long(h)),
        (258, 3, 1, long(32)),
        (259, 3, 1, long(1)),
        (262, 3, 1, long(1)),
        (273, 4, 1, long(8)),
        (277, 3, 1, long(1)),
        (278, 4, 1, long(h)),
        (279, 4, 1, long(w * h * 4)),
        (317, 3, 1, long(1)),
        (339, 3, 1, long(3)),
        (33550, 12, 3, size),
        (33922, 12, 6, tie),
        (34735, 3, 16, keys),
        (42113, 2, 6, none),
    ];
    let dir = out.len() as u32;
    out[4..8].copy_from_slice(&dir.to_le_bytes());
    out.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, n, v) in entries {
        out.extend([&tag.to_le_bytes()[..], &kind.to_le_bytes(), &long(n), &v].concat());
    }
    out.extend([0; 4]);
    out
}

/// Such a file of 3 x 2 pixels with these entries (tag, kind, how many, their bytes) in place of
/// its own or beside them; without those of kind 0.
pub fn tagged(more: &[(u16, u16, usize, Vec<u8>)]) -> Vec<u8> {
    let mut b = geotiff(3, 2, &[1.0; 6], [2.0, 1.0], [10.0, 20.0], 25832);
    let dir = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
    let mut entries: Vec<Vec<u8>> = b[dir + 2..b.len() - 4].chunks(12).map(|c| c.to_vec()).collect();
    b.truncate(dir);
    for (tag, kind, n, bytes) in more {
        entries.retain(|e| e[..2] != tag.to_le_bytes());
        if *kind == 0 {
            continue;
        }
        let mut value = bytes.clone();
        if value.len() > 4 {
            value = (b.len() as u32).to_le_bytes().to_vec();
            b.extend(bytes);
        }
        value.resize(4, 0);
        entries.push([&tag.to_le_bytes()[..], &kind.to_le_bytes(), &(*n as u32).to_le_bytes(), &value].concat());
    }
    entries.sort_by_key(|e| u16::from_le_bytes([e[0], e[1]]));
    let dir = b.len() as u32;
    b[4..8].copy_from_slice(&dir.to_le_bytes());
    b.extend((entries.len() as u16).to_le_bytes());
    b.extend(entries.concat());
    b.extend([0; 4]);
    b
}

/// One of the files `tests/data/make.py` has GDAL write.
pub fn file(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name).with_extension("tif")).unwrap()
}

/// A file of an input folder: its path, its content, the source its line names.
pub type File = (String, Vec<u8>, Made);

/// The list of these files.
fn list(all: &[File]) -> String {
    all.iter().map(|(p, b, s)| format!("{p}\t{}\t{}\t{}\t{}\ta test\n", sha256(b), b.len(), s.name, s.licence)).collect()
}

/// The description of these files' sources: a folder is what its last part says, or the coarse
/// model's.
fn described(all: &[File]) -> String {
    let mut by: BTreeMap<&str, (Made, std::collections::BTreeSet<&str>)> = BTreeMap::new();
    for (p, _, s) in all {
        by.entry(s.name).or_insert((*s, Default::default())).1.insert(p.rsplit_once('/').unwrap().0);
    }
    let role = |f: &str| ["ground", "surface", "outlines", "surveyed"].into_iter().find(|r| f.ends_with(&format!("/{r}"))).unwrap_or("coarse");
    by.values().map(|(s, folders)| s.described(&folders.iter().map(|f| (role(f), *f)).collect::<Vec<_>>(), s.says)).collect()
}

impl Made {
    /// Its description, with these folders and words.
    pub fn described(&self, folders: &[(&str, &str)], says: &[(&str, &str)]) -> String {
        format!("(name: {:?}, licence: {:?}, credit: \"{}: CC BY 4.0\", folders: {folders:?}, says: {says:?}),\n", self.name, self.licence, self.name)
    }
}

/// An input folder held to these descriptions and this list.
fn held_to(root: &Path, described: &str, reviewed: &str) -> Result<Sources, String> {
    Sources::of(Inputs::held_to(root, &TAKES, &format!("[{described}]"), reviewed)?, crate::rules::Rules::default(), String::new())
}

/// An input folder of these files, and its list.
fn laid(all: &[File]) -> (PathBuf, String) {
    let (at, l) = (folder("in"), list(all));
    for (p, b, _) in all {
        std::fs::create_dir_all(at.join(p).parent().unwrap()).unwrap();
        std::fs::write(at.join(p), b).unwrap();
    }
    std::fs::write(at.join(LIST), &l).unwrap();
    (at, l)
}

/// The input folder of these files, its own list the reviewed one.
pub fn sources(all: &[File]) -> Sources {
    described_as(all, &described(all))
}

/// The same, its sources so described.
pub fn described_as(all: &[File], text: &str) -> Sources {
    let (at, l) = laid(all);
    held_to(&at, text, &l).unwrap()
}

fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(at) = todo.pop() {
        for e in std::fs::read_dir(at).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                todo.push(p)
            } else {
                out.insert(p.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(&p).unwrap());
            }
        }
    }
    out
}

/// The slope's height [m] at a UTM position from the window's corner.
fn slope(e: f64, n: f64) -> f64 {
    80.0 + 0.05 * e - 0.03 * n
}

/// The window's south-west corner (whole metres).
fn corner() -> [f64; 2] {
    geo::latlon_to_utm(38.026, 14.130, OFF_ZONE).map(f64::round)
}

/// A region's files, paths from its folder: `side` metres of terrain from the corner moved east by
/// `east`: a 2 m grid with a hole of 60 m in it and one of 10 m, which the surface
/// model does not have, and a surface model with one tree 7 m tall.
fn scene(side: usize, east: f64, plus: f64) -> Vec<File> {
    scene_of(side, east, plus, &|e, m| (7.0 - 0.8 * (e - 101.0).hypot(m - 101.0)).max(0.0))
}

/// The same with this height over the ground at a position from the corner.
fn scene_of(side: usize, east: f64, plus: f64, over: &dyn Fn(f64, f64) -> f64) -> Vec<File> {
    scene_on(side, east, &|e, m| slope(e + east, m) + plus, over)
}

/// The same on this ground.
fn scene_on(side: usize, east: f64, ground: &dyn Fn(f64, f64) -> f64, over: &dyn Fn(f64, f64) -> f64) -> Vec<File> {
    let [e0, n0] = corner();
    let e0 = e0 + east;
    let n = side / 2;
    let mut out = Vec::new();
    for (kind, first) in [("ground", false), ("surface", true)] {
        let mut t = Vec::new();
        for r in 0..n {
            for c in 0..n {
                let (e, m) = (2.0 * c as f64 + 1.0, 2.0 * (n - 1 - r) as f64 + 1.0);
                let hole = ((200.0..260.0).contains(&e) && (200.0..260.0).contains(&m)) || (!first && (400.0..410.0).contains(&e) && (400.0..410.0).contains(&m));
                let h = ground(e, m) + if first { over(e, m) } else { 0.0 };
                t.push(if hole { -9999.0 } else { h as f32 });
            }
        }
        out.push((format!("{kind}/a.tif"), geotiff(n, n, &t, [2.0, 2.0], [e0, n0 + side as f64], 25832), OWN));
    }
    out
}

/// The coarse model beside them, a slope of its own ([`coarse`]): posts on whole arc seconds
/// from 38.2 N, 13.9 E, 0.3 degree each way (its pixels' corner lies half a pixel out).
fn coarse_tile() -> File {
    let (px, m) = (1.0 / 3600.0, 1080);
    let post = |n: usize| (38.2 * 3600.0) as i64 - (n / m) as i64;
    let h: Vec<f32> = (0..m * m).map(|n| coarse(post(n), (13.9 * 3600.0) as i64 + (n % m) as i64) as f32 / 100.0).collect();
    ("far/a.tif".into(), geotiff(m, m, &h, [px, px], [13.9 - 0.5 * px, 38.2 + 0.5 * px], 4326), COARSE)
}

/// The files of these regions, `r0/`, `r1/` ..., and the coarse model.
fn together(scenes: &[&Vec<File>]) -> Vec<File> {
    let one = |(n, s): (usize, &&Vec<File>)| s.iter().map(move |f| (format!("r{n}/{}", f.0), f.1.clone(), f.2)).collect::<Vec<_>>();
    scenes.iter().enumerate().flat_map(one).chain([coarse_tile()]).collect()
}

fn made(scenes: &[&Vec<File>]) -> Vec<Object> {
    super::compile(&sources(&together(scenes)), &[]).unwrap().objects
}

/// The coarse model's height [cm] at its post `a` arc seconds north and `b` east.
fn coarse(a: i64, b: i64) -> i32 {
    (100 * (a - 38 * 3600) - 37 * (b - 14 * 3600)) as i32 + 500_000
}

fn ground(o: &[Object]) -> Vec<(Cell, Ground)> {
    o.iter().filter(|o| o.kind == Kind::Ground).map(|o| (o.cell, Ground::of(&Object::from_bytes(&o.to_bytes()).unwrap()).unwrap())).collect()
}

#[test]
fn the_lists_name_every_object_and_a_set_is_written_whole() {
    let (s, x) = (sources(&together(&[&scene(600, 0.0, 0.0)])), folder("out"));
    write(&s, &[], &x).unwrap();
    let x = files(&x);
    let mut named = vec![format!("open/{INDEX}"), "open/LICENCE.txt".to_string()];
    for c in index_of(&x[&format!("open/{INDEX}")]).unwrap() {
        named.push(List::path(c));
        named.extend(List::from_bytes(&x[&List::path(c)]).unwrap().rows.iter().map(|r| r.path()));
    }
    named.sort();
    assert_eq!(named, x.keys().cloned().collect::<Vec<_>>());
    // A folder that has the set is refused.
    let again = folder("again");
    std::fs::create_dir_all(again.join("open")).unwrap();
    assert!(write(&s, &[], &again).err().unwrap().contains("is there already"));
}

/// An object as another folder of ours has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Theirs(u8);
impl m7_cells::object::Kind for Theirs {
    const ALL: &'static [Theirs] = &[];
    const HOME: &'static str = "osm";
    fn name(self) -> &'static str {
        "theirs"
    }
    fn code(self) -> u8 {
        self.0
    }
}

#[test]
fn nothing_of_the_map_comes_in_whatever_its_name_and_its_line_say() {
    let good = together(&[&scene(100, 0.0, 0.0)]);
    let brick = |kind: u8| {
        let mut o = m7_cells::object::Object::new(Theirs(kind), Cell::from_token("13173bc").unwrap());
        o.put(b"SCEN", vec![7; 40]);
        o.to_bytes()
    };
    let map = std::fs::read(repo().join("data/tusa-cefalu/osm.json")).unwrap();
    let (ours, bare) = ("a file compiled by this project", String::from_utf8_lossy(&map).replace("openstreetmap", "").replace("osm3s", ""));
    let wrong: [(&str, Vec<u8>, &str); 9] = [
        ("an extract of the map", map, "an extract of the map"),
        ("the same without its header's words", bare.into_bytes(), "a file of no known form"),
        ("a brick of osm/", brick(5), ours),
        ("a brick of the mixed v11 set", brick(1), ours),
        ("the heights of the mixed v11 set", brick(2), ours),
        ("a brick of open/ itself", brick(6), ours),
        ("a scene file", b"M7SCENE\0\x09\0\0\0".to_vec(), ours),
        ("a photo", b"\xff\xd8\xff\xe0\0\x10JFIF".to_vec(), "a picture"),
        ("a line of the map as text", b"14.02,38.01\n14.03,38.02\n".to_vec(), "a file of no known form"),
    ];
    for (what, b, says) in wrong {
        for (path, source) in [("r0/ground/b.tif", OWN), ("r1/ground/b.tif", COPIED), ("far/b.tif", COARSE)] {
            let mut all = good.clone();
            all.push((path.into(), b.clone(), source));
            let text = described(&all);
            // Beside the files of the list: named, and nothing is baked.
            let (at, _) = laid(&all);
            let l = list(&good);
            std::fs::write(at.join(LIST), &l).unwrap();
            let e = held_to(&at, &text, &l).err().unwrap();
            assert!(e.contains(&format!("{path}: not on the list ({says})")), "{what}: {e}");
            // On the list under a source of ours, and on the reviewed one.
            let (at, l) = laid(&all);
            let e = held_to(&at, &text, &l).err().unwrap();
            assert!(e.contains(&format!("{path}: {says}, where '{}' gives", source.name)), "{what}: {e}");
            // On the list as what it is.
            all.last_mut().unwrap().2 = MAP;
            let (at, l) = laid(&all);
            let e = held_to(&at, &text, &l).err().unwrap();
            assert!(e.contains(&format!("{path}: its source is 'OpenStreetMap', which is none of this baker's")), "{what}: {e}");
            assert_eq!(e.matches("\n  ").count(), 1, "{e}");
        }
    }
    // Described as a source of this baker, under its own licence, and as heights under another's.
    let (at, l) = laid(&good);
    let map = |role: &str| MAP.described(&[(role, "r9/ground")], &[]);
    let e = held_to(&at, &format!("{}{}", described(&good), map("ground")), &l).err().unwrap();
    assert!(e.contains("OpenStreetMap: under 'ODbL 1.0', where this baker takes CC BY 4.0, Copernicus DEM licence"), "{e}");
    let e = held_to(&at, &format!("{}{}", described(&good), map("map")), &l).err().unwrap();
    assert!(e.contains("OpenStreetMap: map: not a kind of folder this baker knows"), "{e}");
}

/// The other baker's source, as it would stand on a list.
const MAP: Made = Made { name: "OpenStreetMap", licence: "ODbL 1.0", says: &[] };

#[test]
fn a_region_is_one_lidars_ground_and_surface() {
    let s = scene(100, 0.0, 0.0);
    let fault = |all: Vec<File>| super::compile(&sources(&all), &[]).err().unwrap();
    let with = |f: File| together(&[&s]).into_iter().chain([f]).collect::<Vec<_>>();
    let tile = coarse_tile();
    let deep = |f: &str| ("r0/ground/deep/a.tif".to_string(), s[0].1.clone(), if f.is_empty() { OWN } else { COPIED });
    // A folder nothing describes.
    let (at, l) = laid(&with(deep("")));
    let e = held_to(&at, &described(&with(s[0].clone())).replace("(\"ground\", \"ground\")", ""), &l).err().unwrap();
    assert!(e.contains("r0/ground/deep/a.tif: in no folder of 'First lidar'"), "{e}");
    assert!(fault(with(("r0/b/ground/a.tif".into(), s[0].1.clone(), COPIED))).contains("a region is one lidar's, 'Second lidar' beside 'First lidar'"));
    assert!(fault(with(("near/a.tif".into(), tile.1.clone(), OWN))).contains("a second coarse model"));
    // Metres are no arc seconds, nor are posts half a second off.
    assert!(fault(with(("far/b.tif".into(), s[0].1.clone(), COARSE))).contains("far/b.tif: posts that do not lie on whole arc seconds"));
    let px = 1.0 / 3600.0;
    assert!(fault(with(("far/b.tif".into(), geotiff(4, 4, &[1.0; 16], [px, px], [14.0, 38.0], 4326), COARSE))).contains("posts that do not lie on whole arc seconds"));
    assert!(fault(vec![("r0/surface/a.tif".into(), s[1].1.clone(), OWN)]).contains("no terrain model"));
    assert!(fault(vec![tile]).contains("0 regions"));
    // Copies that lie too far apart to have copied most of the cells.
    let far = 4.0 / 111_320.0;
    assert!(fault(vec![("r0/ground/a.tif".into(), geotiff(4, 4, &[1.0; 16], [far, far], [14.0, 38.0], 4326), COPIED)]).contains("r0/ground/a.tif: pixels of 3.1"));
    // Pixels that are copies of no grid.
    let e = fault(s.iter().map(|f| (format!("r0/{}", f.0), f.1.clone(), COPIED)).collect());
    assert!(e.contains("not rows of degrees"), "{e}");
}

#[test]
fn a_file_in_a_wrong_place_is_named() {
    let s = scene(100, 0.0, 0.0);
    let fault = |folder: &str, px: f64, at: [f64; 2]| {
        let odd = (format!("r0/{folder}/odd.tif"), geotiff(4, 4, &[1.0; 16], [px, px], at, 25833), OWN);
        super::compile(&sources(&together(&[&s]).into_iter().chain([odd]).collect::<Vec<_>>()), &[]).err().unwrap()
    };
    // 300 km off on the same parallel: shorter than a region may be and hardly wide, only its grid is
    // too large. (The grid is the ground files' own; a surface beyond them is not read.)
    let from = geo::utm_to_latlon(500_000.0, 4_207_500.0, 33);
    let e = fault("ground", 1.0, geo::latlon_to_utm(from[0], from[1] + 3.42, 33));
    assert!(e.contains("r0: a grid of") && e.contains("r0/ground/odd.tif lies farthest from the others"), "{e}");
    // Farther along it than a region may be long: a surface too.
    let e = fault("surface", 1.0, geo::latlon_to_utm(from[0], from[1] + 7.0, 33));
    assert!(e.contains("r0: a grid of") && e.contains("r0/surface/odd.tif lies farthest from the others"), "{e}");
    for folder in ["ground", "surface"] {
        let e = fault(folder, 1.0, [300_000.0, 2_000_000.0]);
        assert!(e.contains("r0: a grid of") && e.contains(&format!("r0/{folder}/odd.tif lies farthest from the others")), "{e}");
        // Off in one direction alone: hardly any area, but long, or lying askew in the frame.
        for at in [[892_500.0, 4_207_500.0], [500_000.0, 4_900_000.0], [1_800_000.0, 4_207_500.0]] {
            let e = fault(folder, 1.0, at);
            assert!(e.contains("r0: a grid of") && e.contains(&format!("r0/{folder}/odd.tif lies farthest from the others")), "{at:?}: {e}");
        }
        let e = fault(folder, 500_000.0, [300_000.0, 4_200_000.0]);
        assert!(e.contains(&format!("r0/{folder}/odd.tif: ")), "{e}");
        let e = fault(folder, 5.0, [300_000.0, 4_200_000.0]);
        assert!(e.contains(&format!("r0/{folder}/odd.tif: pixels of 5.0")), "{e}");
    }
}

#[test]
fn regions_that_make_too_large_a_grid_together_are_named() {
    let step = |n: usize| (format!("r{n}/ground/a.tif"), geotiff(4, 4, &[1.0; 16], [1.0, 1.0], [500_000.0 + 7_000.0 * n as f64, 4_200_000.0 + 9_000.0 * n as f64], 25833), OWN);
    let e = super::compile(&sources(&(0..6).map(step).collect::<Vec<_>>()), &[]).err().unwrap();
    assert!(e.starts_with("r0, r1, r2, r3, r4, r5: together a grid of "), "{e}");
}

#[test]
fn a_source_in_another_map_bakes_with_no_code_of_its_own() {
    // The same slope in Lambert's equal-area map of Europe, which nothing here names: pixels of 1 m.
    let there = crate::system::System::of(3035).unwrap();
    let ([e0, n0], m) = (corner(), 500);
    // (its corner on that map, found by going there and back)
    let want = geo::utm_to_latlon(e0, n0, OFF_ZONE);
    let mut at = [4_600_000.0, 1_700_000.0];
    for _ in 0..30 {
        let ll = there.latlon(at[0], at[1]);
        at = [at[0] + (want[1] - ll[1]) * 87_600.0, at[1] + (want[0] - ll[0]) * 111_000.0];
    }
    let at = at.map(f64::round);
    let h: Vec<f32> = (0..m * m)
        .map(|n| {
            let ll = there.latlon(at[0] + (n % m) as f64 + 0.5, at[1] + m as f64 - (n / m) as f64 - 0.5);
            let u = geo::latlon_to_utm(ll[0], ll[1], OFF_ZONE);
            slope(u[0] - e0, u[1] - n0) as f32
        })
        .collect();
    let new = Made { name: "Another lidar", ..OWN };
    let all = ground(&made(&[&vec![("ground/a.tif".to_string(), geotiff(m, m, &h, [1.0, 1.0], [at[0], at[1] + m as f64], 3035), new)]]));
    let mut n = 0;
    for (c, g) in all {
        assert!(g.from.contains(&"Another lidar".to_string()));
        let t = geo::Tangent::of_cell(c.parent(geo::FRAME_LEVEL));
        for (m, h) in g.nodes.v.iter().enumerate().filter(|(_, h)| **h != NONE) {
            let ll = t.local_to_latlon((g.nodes.i0 + (m % g.nodes.ni) as i64) as f64 * NODE, (g.nodes.k0 + (m / g.nodes.ni) as i64) as f64 * NODE);
            let u = geo::latlon_to_utm(ll[0], ll[1], OFF_ZONE);
            // (the mean of the pixels round a node lies within 0.71 m of it, more on the outline)
            assert!((*h as f64 / 100.0 - slope(u[0] - e0, u[1] - n0)).abs() < 0.0584 * 1.42 + 0.01);
            n += 1;
        }
    }
    assert!((61_000..64_500).contains(&n), "{n} nodes");
}

#[test]
fn the_reviewed_list_is_of_the_sources_described() {
    let own = m7_inputs::described(DESCRIBED, &TAKES).unwrap();
    let rows: Vec<Vec<&str>> = REVIEWED.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect()).collect();
    assert!(!rows.is_empty());
    let mut used = std::collections::BTreeSet::new();
    for r in rows {
        let folder = r[0].rsplit_once('/').unwrap().0;
        assert!(r.len() == 6 && own.iter().any(|s| s.name == r[3] && s.licence == r[4] && s.folders.iter().any(|f| f.path == folder)) && !r[5].is_empty(), "{r:?}");
        used.insert(folder);
    }
    // No folder is described that the list has no file of.
    assert!(own.iter().flat_map(|s| &s.folders).all(|f| used.contains(f.path.as_str())));
    // Heights and outlines and nothing else, whatever source is added, under licences that ask for the credit.
    let form = |role| match role {
        "outlines" => Form::Outlines,
        "surveyed" => Form::Shapes,
        _ => Form::HeightTiff,
    };
    assert!(TAKES.roles.iter().all(|r| r.1 == form(r.0)));
    assert_eq!(TAKES.licences, ["CC BY 4.0", "Copernicus DEM licence"]);
}

#[test]
fn the_heights_are_the_files_and_a_wide_hole_is_a_hole() {
    let dir = scene(600, 0.0, 0.0);
    let all = made(&[&dir]);
    let [e0, n0] = corner();
    let (mut n, mut holes) = (0, 0);
    for (c, g) in ground(&all) {
        let (f, t) = (frame_of(c), geo::Tangent::of_cell(c.parent(geo::FRAME_LEVEL)));
        let b = f.bbox(c).map(|v| (v / NODE) as i64);
        for k in b[2]..=b[3] {
            for i in b[0]..=b[1] {
                let (x, z) = (i as f64 * NODE, k as f64 * NODE);
                if f.cell(x, z, LEVEL) != c {
                    continue;
                }
                let ll = t.local_to_latlon(x, z);
                let u = geo::latlon_to_utm(ll[0], ll[1], OFF_ZONE);
                let (e, m) = (u[0] - e0, u[1] - n0);
                let within = |v: f64, a: f64, b: f64| v > a && v < b;
                if within(e, 4.0, 596.0) && within(m, 4.0, 596.0) {
                    if within(e, 203.0, 257.0) && within(m, 203.0, 257.0) {
                        assert_eq!(g.nodes.get(i, k), None, "a height in the hole at {e:.1}, {m:.1}");
                        holes += 1;
                        // The coarse model's posts stand round it.
                        let (a, b) = ((ll[0] * 3600.0).floor() as i64, (ll[1] * 3600.0).floor() as i64);
                        assert!([(0, 0), (1, 0), (0, 1), (1, 1)].iter().all(|d| g.posts.get(b + d.1, -(a + d.0)) == Some(coarse(a + d.0, b + d.1))));
                    } else if !(within(e, 197.0, 263.0) && within(m, 197.0, 263.0)) {
                        // Every other node has one, in the small hole and on the lines of nodes that no
                        // source node fell on too (the mean of the source nodes in the node's square: within 1.42 m).
                        let h = g.nodes.get(i, k).unwrap_or_else(|| panic!("no height at {e:.1}, {m:.1}"));
                        assert!((h as f64 / 100.0 - slope(e, m)).abs() < 0.0584 * 1.42 + 0.01, "{h} at {e:.1}, {m:.1}");
                        n += 1;
                    }
                }
            }
        }
        assert_eq!(g.from, ["A coarse model", "First lidar"]);
    }
    // (592 m by 592 m every 2 m, less the hole and its rim)
    assert!((86_000..87_000).contains(&n), "{n} nodes");
    assert!((690..760).contains(&holes), "{holes} nodes in the hole");
}

#[test]
fn a_tree_is_one_top() {
    let dir = scene(600, 0.0, 0.0);
    let tops: Vec<_> = ground(&made(&[&dir])).into_iter().flat_map(|(c, g)| g.tops.into_iter().map(move |t| (c, t))).filter(|t| !t.1.low).collect();
    assert_eq!(tops.len(), 1, "{tops:?}");
    let (c, t) = tops[0];
    let ll = geo::Tangent::of_cell(c.parent(geo::FRAME_LEVEL)).local_to_latlon(t.i as f64 * NODE, t.k as f64 * NODE);
    let u = geo::latlon_to_utm(ll[0], ll[1], OFF_ZONE);
    let [e0, n0] = corner();
    assert!((u[0] - e0 - 101.0).hypot(u[1] - n0 - 101.0) < 3.0 && (50..=71).contains(&t.dm), "{t:?} at {u:?}");
}

#[test]
fn everything_is_in_one_brick_and_a_cut_step_goes_on() {
    // A wall 2 m high along the whole scene, which more than one brick has a part of.
    let wall = |e: f64, m: f64| slope(e, m) + if m > 300.0 { 2.0 } else { 0.0 };
    let [e0, n0] = corner();
    let cell = |e: f64| {
        let ll = geo::utm_to_latlon(e0 + e, n0 + 300.0, OFF_ZONE);
        Cell::of_latlon(ll[0], ll[1], LEVEL)
    };
    let east = (0..100).map(|n| 100.0 * n as f64).find(|e| cell(e + 250.0) != cell(e + 350.0)).unwrap();
    let all = made(&[&scene_on(600, east, &wall, &|_, _| 5.0)]);
    let far: Vec<(Cell, Far)> = all.iter().filter(|o| o.kind == Kind::Far && o.cell.level == LEVEL).map(|o| (o.cell, Far::of(o).unwrap())).collect();
    let all = ground(&all);
    assert!(all.len() > 1, "a scene in one brick alone");
    let nodes = |n: &Nodes| n.v.iter().enumerate().filter(|(_, h)| **h != NONE).map(|(m, _)| (n.i0 + (m % n.ni) as i64, n.k0 + (m / n.ni) as i64)).collect::<Vec<_>>();
    // Each node and each post in the brick whose cell holds it, so in one alone.
    for (c, g) in &all {
        for n in [&g.nodes, &g.stands, &g.flat] {
            assert!(!n.is_empty() && nodes(n).iter().all(|n| f_in(*c, n.0, n.1)));
        }
        assert!(!g.posts.is_empty() && nodes(&g.posts).iter().all(|p| Cell::of_latlon(-p.1 as f64 / 3600.0, p.0 as f64 / 3600.0, LEVEL) == *c));
        assert!(g.tops.iter().all(|t| f_in(*c, t.i, t.k)));
    }
    for (c, g) in &far {
        assert!(!g.nodes.is_empty() && nodes(&g.nodes).iter().all(|n| f_in(*c, n.0 * 8, n.1 * 8)));
    }
    // No line of nodes is left out where two bricks meet: 592 m by 592 m every 2 m, less the hole.
    let n: usize = all.iter().map(|g| nodes(&g.1.nodes).len()).sum();
    assert!((86_000..90_500).contains(&n), "{n} nodes");
    // The wall's parts: each goes on where the last one ends, at the same foot and top.
    let steps: Vec<_> = all.iter().flat_map(|g| &g.1.steps).filter(|s| s.pts.len() > 1).collect();
    let ends = |s: &m7_open_format::Step| [0, s.pts.len() - 1].map(|n| (s.pts[n], s.foot[n], s.top[n]));
    let met = steps.iter().flat_map(|a| steps.iter().map(move |b| (a, b))).filter(|(a, b)| ends(a)[1] == ends(b)[0]).count();
    assert!(met >= 1, "{steps:?}");
    let long: f64 = steps.iter().flat_map(|s| s.pts.windows(2)).map(|w| ((w[1][0] - w[0][0]) as f64).hypot((w[1][1] - w[0][1]) as f64) / 100.0).sum();
    assert!((480.0..600.0).contains(&long), "{long} m");
    // (2 m less what the slope falls the other way over 6 m, 0.18 m)
    assert!(steps.iter().all(|s| s.foot.iter().zip(&s.top).all(|(f, t)| (165..=200).contains(&(t - f)))), "{steps:?}");
}

#[test]
fn what_stands_in_a_small_hole_is_there() {
    // A house 6 m high all over the small hole of the ground.
    let on = |e: f64, m: f64| (396.0..414.0).contains(&e) && (396.0..414.0).contains(&m);
    let [e0, n0] = corner();
    let mut n = 0;
    for (c, g) in ground(&made(&[&scene_of(600, 0.0, 0.0, &|e, m| if on(e, m) { 6.0 } else { 0.0 })])) {
        let t = geo::Tangent::of_cell(c.parent(geo::FRAME_LEVEL));
        for (m, h) in g.stands.v.iter().enumerate().filter(|(_, h)| **h != NONE) {
            let (i, k) = (g.stands.i0 + (m % g.stands.ni) as i64, g.stands.k0 + (m / g.stands.ni) as i64);
            let ll = t.local_to_latlon(i as f64 * NODE, k as f64 * NODE);
            let u = geo::latlon_to_utm(ll[0], ll[1], OFF_ZONE);
            assert!((394.0..416.0).contains(&(u[0] - e0)) && (394.0..416.0).contains(&(u[1] - n0)) && (10..=25).contains(h), "{h}");
            n += (f_in(c, i, k) && *h >= 23) as usize;
        }
    }
    assert!((70..=90).contains(&n), "{n} nodes");
}

/// Whether a node lies in the brick's own cell.
fn f_in(c: Cell, i: i64, k: i64) -> bool {
    frame_of(c).cell(i as f64 * NODE, k as f64 * NODE, LEVEL) == c
}

#[test]
fn a_deck_is_flat_nodes_and_a_tree_is_none() {
    // A level deck 60 m by 12 m, 5 m over the slope at its middle, a tree beside it, and a
    // kerb 1 m high.
    let level = slope(330.0, 306.0) + 5.0;
    let on = |e: f64, m: f64| (300.0..360.0).contains(&e) && (300.0..312.0).contains(&m);
    let over = |e: f64, m: f64| {
        if on(e, m) {
            level - slope(e, m)
        } else if (300.0..360.0).contains(&e) && (340.0..352.0).contains(&m) {
            1.0
        } else {
            (7.0 - 0.8 * (e - 101.0).hypot(m - 101.0)).max(0.0)
        }
    };
    let dir = scene_of(600, 0.0, 0.0, &over);
    let [e0, n0] = corner();
    let mut n = 0;
    for (c, g) in ground(&made(&[&dir])) {
        let t = geo::Tangent::of_cell(c.parent(geo::FRAME_LEVEL));
        let f = &g.flat;
        for k in f.k0..f.k0 + f.nk as i64 {
            for i in f.i0..f.i0 + f.ni as i64 {
                let ll = t.local_to_latlon(i as f64 * NODE, k as f64 * NODE);
                let u = geo::latlon_to_utm(ll[0], ll[1], OFF_ZONE);
                let (e, m) = (u[0] - e0, u[1] - n0);
                let Some(h) = f.get(i, k) else {
                    assert!(!((302.0..358.0).contains(&e) && (302.0..310.0).contains(&m)), "nothing on the deck at {e:.1}, {m:.1}");
                    continue;
                };
                assert!((298.0..362.0).contains(&e) && (298.0..314.0).contains(&m), "a flat node at {e:.1}, {m:.1}");
                assert!((h as f64 / 100.0 - level).abs() < 0.011, "{h} at {e:.1}, {m:.1}");
                n += 1;
            }
        }
    }
    assert!((130..230).contains(&n), "{n} nodes");
}

/// Whether a value lies on the rim of what a window has: a cell's grid has one more all round.
fn beside(n: &Nodes, m: usize) -> bool {
    let (i, k) = (n.i0 + (m % n.ni) as i64, n.k0 + (m / n.ni) as i64);
    (-2..=2).any(|a| (-2..=2).any(|b| n.get(i + a, k + b).is_none()))
}

#[test]
fn the_far_ground_is_there_all_round() {
    let dir = scene(600, 0.0, 0.0);
    let all = made(&[&dir]);
    let far = |level: u8| all.iter().filter(move |o| o.kind == Kind::Far && o.cell.level == level).map(|o| (o.cell, Far::of(o).unwrap())).collect::<Vec<_>>();
    // Every brick with ground has its far one, on every eighth node.
    let near: BTreeMap<Cell, Ground> = ground(&all).into_iter().collect();
    assert_eq!(far(LEVEL).iter().map(|f| f.0).collect::<Vec<_>>(), near.keys().copied().collect::<Vec<_>>());
    let every = (FAR_NODE / NODE) as i64;
    for (c, f) in far(LEVEL) {
        let n = &f.nodes;
        let mut same = 0;
        for k in n.k0..n.k0 + n.nk as i64 {
            for i in n.i0..n.i0 + n.ni as i64 {
                if frame_of(c).cell(i as f64 * FAR_NODE, k as f64 * FAR_NODE, LEVEL) == c {
                    assert_eq!(n.get(i, k), near[&c].nodes.get(i * every, k * every));
                    same += 1;
                }
            }
        }
        assert!(same > 0 || n.is_empty());
    }
    // The coarse cells hold the coarse model alone, in decimetres.
    let wide = far(FAR_LEVEL);
    assert!(!wide.is_empty());
    for (c, f) in wide {
        assert_eq!(f.from, ["A coarse model"]);
        let n = &f.nodes;
        for (m, h) in n.v.iter().enumerate().filter(|(_, h)| **h != NONE) {
            // The mean of two by two posts, which lies in the cell.
            let (i, k) = (n.i0 + (m % n.ni) as i64, n.k0 + (m / n.ni) as i64);
            let four: i32 = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|d| coarse(-2 * k + d.0, 2 * i + d.1)).sum();
            assert!((h * 10 - four / 4).abs() <= 6, "{h} at mean {i}, {k}");
            let at = Cell::of_latlon((-2 * k) as f64 / 3600.0, (2 * i) as f64 / 3600.0, FAR_LEVEL);
            assert!(at == c || beside(n, m), "a mean of another cell in {}", c.token());
        }
    }
}

#[test]
fn a_brick_is_the_same_whatever_else_is_baked() {
    // A second folder 20 km to the east shares no brick with the first.
    let (a, b) = (scene(400, 0.0, 0.0), scene(400, 20_000.0, 0.0));
    let alone = made(&[&a]);
    let beside = made(&[&b, &a]);
    assert!(beside.len() > alone.len());
    for o in &alone {
        assert!(beside.contains(o), "{:?} {} differs", o.kind, o.cell.token());
    }
}

#[test]
fn a_brick_asked_for_is_the_same_as_in_the_whole() {
    let s = sources(&together(&[&scene(400, 0.0, 0.0), &scene(400, 6000.0, 0.0), &scene(400, 20_000.0, 0.0)]));
    let whole = super::compile(&s, &[]).unwrap().objects;
    let bricks: Vec<Cell> = ground(&whole).into_iter().map(|g| g.0).collect();
    assert!(bricks.len() >= 3);
    for c in &bricks {
        let one = super::compile(&s, &[*c]).unwrap();
        assert_eq!(ground(&one.objects).iter().map(|g| g.0).collect::<Vec<_>>(), [*c]);
        assert!(one.empty.is_empty() && one.objects.iter().all(|o| whole.contains(o)), "{}", c.token());
        // Its ground from far, and the coarse cells round it.
        assert!(one.objects.iter().filter(|o| o.kind == Kind::Far).count() > 1);
    }
    // One with nothing measured in it is said.
    let sea = Cell::of_latlon(38.15, 14.13, LEVEL);
    let none = super::compile(&s, &[sea]).unwrap();
    assert!(none.objects.is_empty() && none.empty == [sea]);
}

#[test]
fn a_brick_is_the_same_beside_a_folder_near_it() {
    // The second folder lies 6 km to the east: no brick is shared, and the two are read as one
    // ground. The first has growth right up to its edges, and a tree on its last column.
    let tree = |e: f64, m: f64| 9.0 - 1.2 * (e - 399.0).hypot(m - 199.0);
    let bush = |e: f64, m: f64| tree(e, m).max(1.0 + 6.0 * ((e / 2.0) as i64 % 5 == 4 && (m / 2.0) as i64 % 5 == 4) as i32 as f64 + 0.01 * (e + m) / 40.0);
    let (a, b) = (scene_of(400, 0.0, 0.0, &bush), scene(400, 6000.0, 0.0));
    assert_eq!(super::groups(&sources(&together(&[&a, &b])).regions().unwrap()).len(), 1);
    let (alone, both) = (made(&[&a]), made(&[&a, &b]));
    let bricks = |o: &[Object]| ground(o).len();
    assert_eq!(bricks(&both), bricks(&alone) + bricks(&made(&[&b])));
    for (c, g) in ground(&alone) {
        let other = ground(&both).into_iter().find(|o| o.0 == c).unwrap().1;
        assert_eq!(g.tops.len(), other.tops.len(), "tops of {}", c.token());
        assert!(g == other, "{}", c.token());
    }
    let tall: usize = ground(&alone).iter().map(|(_, g)| g.tops.iter().filter(|t| !t.low).count()).sum();
    assert_eq!(tall, 1, "the tree on the edge");
}

#[test]
fn a_brick_with_a_corner_in_the_window_is_there() {
    // Windows of 9 km, a node every 2 m along the edges, 1.3 km apart: the bricks
    // that hold a node of an edge are named.
    let t = geo::Tangent::of_cell(Cell::of_latlon(38.03, 14.13, geo::FRAME_LEVEL));
    let f = m7_cells::s2frame::S2Frame::of(&t);
    let at = t.latlon_to_local(38.03, 14.13);
    let mut clipped = 0;
    for n in 0..60 {
        let (x, z) = (at[0] + 1300.0 * (n % 8) as f64, at[1] + 1300.0 * (n / 8) as f64);
        let b = [x, x + 9000.0, z, z + 9000.0];
        let named: std::collections::BTreeSet<Cell> = f.cells_meeting(b, LEVEL, 1000.0).into_iter().collect();
        let edge = (0..=4500).flat_map(|m| {
            let m = 2.0 * m as f64;
            [[x + m, z], [x + m, z + 9000.0], [x, z + m], [x + 9000.0, z + m]]
        });
        let held: std::collections::BTreeSet<Cell> = edge.map(|p| f.cell(p[0], p[1], LEVEL)).collect();
        assert!(held.is_subset(&named), "window {n}");
        clipped += f.cells_in(b, LEVEL, 1000.0).iter().filter(|c| held.contains(c)).count().abs_diff(held.len());
    }
    // (some of them are missed by walking the box alone)
    assert!(clipped > 0);
}

#[test]
fn a_brick_names_the_sources_it_has() {
    // The second folder lies inside the first, whose hole it has too: it gives nothing.
    let (a, b) = (scene(600, 0.0, 0.0), scene(400, 0.0, 5.0));
    let s = sources(&together(&[&a, &b]));
    let r = s.regions().unwrap();
    let c5 = Cell::of_latlon(38.03, 14.13, geo::FRAME_LEVEL);
    let [one, two] = [&[&r[0]][..], &[&r[0], &r[1]]].map(|r| super::joined(r, c5, &s.coarse(&[]).unwrap(), &s.1.surveyed).unwrap());
    let bits = |d: &crate::lidar::Dem| d.h.iter().map(|h| h.to_bits()).collect::<Vec<_>>();
    assert!(bits(&one.dtm) == bits(&two.dtm) && bits(&one.dsm) == bits(&two.dsm) && one.whose == two.whose);
    let (alone, both) = (made(&[&a]), made(&[&a, &b]));
    assert!(alone == both, "a folder that gives nothing changes a brick");
    // Its tree, 5 m higher up, is not there twice.
    let trees: usize = ground(&both).iter().map(|(_, g)| g.tops.iter().filter(|t| !t.low).count()).sum();
    assert_eq!(trees, 1);
    // No hole, no post of the coarse model and no word of it.
    for (_, g) in ground(&both) {
        assert_eq!(g.from.iter().any(|n| n == COARSE.name), !g.posts.is_empty());
    }
}

#[test]
fn pixels_that_are_copies_fill_the_other_folders_hole() {
    // Geographic pixels of 2e-5 degree, each a copy of the nearest node of a 2 m UTM grid, as
    // some surveys are given out: the same slope 3 m higher, over 1 km round the first folder.
    let a = scene(400, 0.0, 0.0);
    let ([e0, n0], px, m) = (corner(), 2e-5, 700);
    let [south, west] = geo::utm_to_latlon(e0 - 300.0, n0 - 300.0, OFF_ZONE);
    let north = south + m as f64 * px;
    let h: Vec<f32> = (0..m * m)
        .map(|n| {
            let (lat, lon) = (north - ((n / m) as f64 + 0.5) * px, west + ((n % m) as f64 + 0.5) * px);
            let u = geo::latlon_to_utm(lat, lon, ZONE).map(|v| ((v - 1.0) / 2.0).round() * 2.0 + 1.0);
            let ll = geo::utm_to_latlon(u[0], u[1], ZONE);
            let p = geo::latlon_to_utm(ll[0], ll[1], OFF_ZONE);
            (slope(p[0] - e0, p[1] - n0) + 3.0) as f32
        })
        .collect();
    let b = vec![("ground/a.tif".to_string(), geotiff(m, m, &h, [px, px], [west, north], 4326), COPIED)];
    let (lidar, national) = (OWN.name, COPIED.name);
    let (mut filled, mut between) = (0, 0);
    for (c, g) in ground(&made(&[&a, &b])) {
        let f = super::frame_of(c.parent(geo::FRAME_LEVEL));
        let n = &g.nodes;
        let (mut first, mut second) = (0, 0);
        for (m, h) in n.v.iter().enumerate().filter(|(_, h)| **h != NONE) {
            let (i, k) = (n.i0 + (m % n.ni) as i64, n.k0 + (m / n.ni) as i64);
            let ll = m7_cells::s2cell::latlon_of_xyz(f.xyz(i as f64 * 2.0, k as f64 * 2.0));
            let u = geo::latlon_to_utm(ll[0], ll[1], OFF_ZONE);
            let over = *h as f64 / 100.0 - slope(u[0] - e0, u[1] - n0);
            // (a node that neither gave is closed from both, where they meet)
            assert!((-0.2..3.2).contains(&over), "{over} m at {i}, {k}");
            between += (over.abs() > 0.2 && (over - 3.0).abs() > 0.2) as usize;
            let theirs = over > 1.5;
            let hole = (204.0..256.0).contains(&(u[0] - e0)) && (204.0..256.0).contains(&(u[1] - n0));
            assert!(theirs || !hole, "a height in the hole from the folder that has it");
            filled += hole as usize;
            first += !theirs as usize;
            second += theirs as usize;
        }
        // Whoever gave a height is named, and nobody else.
        assert_eq!((g.from.iter().any(|s| s == lidar), g.from.iter().any(|s| s == national)), (first > 0, second > 0), "{:?}", g.from);
    }
    assert!(filled > 600 && between < 60, "{filled} nodes of the hole filled, {between} between");
}

#[test]
fn regions_apart_are_read_apart() {
    let at = |east: f64| scene(400, east, 0.0);
    let all = [at(0.0), at(40_000.0), at(9_000.0), at(20_000.0), at(10_000.0)];
    let s = sources(&together(&all.iter().collect::<Vec<_>>()));
    // (0.1 degree is 8.8 km here: 0 and 9,000 are 8,600 m apart)
    assert_eq!(super::groups(&s.regions().unwrap()), [vec![0, 2, 4], vec![1], vec![3]]);
    // The same northwards, where 0.1 degree is 11.1 km, and in either order.
    let s = sources(&together(&[&at(0.0), &at(0.0)]));
    for (north, apart) in [(11_000.0, false), (-11_000.0, false), (12_000.0, true), (-12_000.0, true)] {
        let mut w: Vec<Region> = s.regions().unwrap();
        w[1].bbox[1] += north;
        w[1].bbox[3] += north;
        assert_eq!(super::groups(&w).len(), 1 + apart as usize, "{north}");
    }
}

#[test]
fn the_folder_named_first_has_the_word() {
    // The second lies 200 m further east and says 5 m more.
    let (a, b) = (scene(400, 0.0, 0.0), scene(400, 200.0, 5.0));
    let one: BTreeMap<Cell, Ground> = ground(&made(&[&a])).into_iter().collect();
    let two: BTreeMap<Cell, Ground> = ground(&made(&[&b])).into_iter().collect();
    let (mut from_a, mut from_b, mut closed) = (0, 0, 0);
    for (c, g) in ground(&made(&[&a, &b])) {
        let n = &g.nodes;
        for k in n.k0..n.k0 + n.nk as i64 {
            for i in n.i0..n.i0 + n.ni as i64 {
                let first = one.get(&c).and_then(|g| g.nodes.get(i, k));
                let says = first.or_else(|| two.get(&c).and_then(|g| g.nodes.get(i, k)));
                assert_eq!(n.get(i, k).is_some(), says.is_some());
                // (a node that the first alone would close has the second's word here)
                closed += (n.get(i, k) != says) as usize;
                from_a += first.is_some() as usize;
                from_b += (first.is_none() && n.get(i, k).is_some()) as usize;
            }
        }
    }
    assert!(from_a > 30_000 && from_b > 15_000 && closed < 300, "{from_a} {from_b} {closed}");
}

#[test]
fn every_reviewed_file_is_a_publishers_by_its_name() {
    // The manifest was written when the files were fetched from their publishers. They were put
    // into another form since, so their sums are others; each still has the name of the file it was
    // made from, under the same source.
    let manifest = std::fs::read_to_string(repo().join("tools/data-manifest.txt")).unwrap();
    let stem = |p: &str| p.rsplit('/').next().unwrap().rsplit_once('.').unwrap().0.to_string();
    let known: std::collections::BTreeSet<(String, &str)> = (manifest.lines().filter(|l| !l.starts_with('#')))
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter_map(|f| Some((stem(f[0]), ["PST lidar", "LiDAR PAT", "Copernicus", "SITR"].into_iter().find(|w| f[6].contains(w))?)))
        .collect();
    let mut paths = std::collections::BTreeSet::new();
    for l in REVIEWED.lines().filter(|l| !l.starts_with('#')) {
        let r: Vec<&str> = l.split('\t').collect();
        let says = match r[3] {
            "Piano Straordinario di Telerilevamento" => "PST lidar",
            "LiDAR PAT" => "LiDAR PAT",
            "Copernicus DEM GLO-30" => "Copernicus",
            "Carta Tecnica Regionale 1:10.000, 2012-2013" => "SITR",
            other => panic!("{other}: say here what the manifest calls it"),
        };
        // (a text drawn from an archive names it in its origin)
        let from = if r[0].ends_with(".txt") { r[5].split(", ").find(|w| w.ends_with(".zip")).unwrap() } else { r[0] };
        assert!(known.contains(&(stem(from), says)), "{l}: not in tools/data-manifest.txt");
        assert!(paths.insert(r[0]), "{}: twice", r[0]);
    }
}

#[test]
fn the_licence_names_every_source_and_not_the_open_map() {
    let own = m7_inputs::described(DESCRIBED, &TAKES).unwrap();
    for s in &own {
        assert!(LICENCE.contains(&format!("- {}", s.name)), "{}", s.name);
    }
    assert_eq!(m7_inputs::licence(LICENCE, &own), LICENCE, "another credit than a source's description has");
    assert_eq!(LICENCE.lines().filter(|l| l.starts_with("- ")).count(), own.len(), "a credit for a source it does not have");
    for other in ["OpenStreetMap", "ODbL", "AGEA", "photo"] {
        assert!(!LICENCE.contains(other), "the text of open/ names {other}");
    }
}

/// An area of the rules is in each brick it reaches into, cut at the line between them, and nothing else of a
/// brick changes; one that is about nothing is said.
#[test]
fn an_area_of_the_rules_is_in_the_bricks_it_lies_in() {
    use crate::rules::Rules;
    let s = sources(&together(&[&scene(400, 0.0, 0.0)]));
    let plain = super::compile(&s, &[]).unwrap();
    assert!(plain.idle.is_empty() && ground(&plain.objects).iter().all(|g| g.1.areas.is_empty()));
    // A box of 100 m round the middle of a side of the first brick that has measured ground on both sides, and
    // one far off.
    let grounds: BTreeMap<Cell, Ground> = ground(&plain.objects).into_iter().collect();
    let has = |f: &S2Frame, p: [f64; 2]| grounds.get(&f.cell(p[0], p[1], LEVEL)).and_then(|g| g.nodes.get((p[0] / NODE).round() as i64, (p[1] / NODE).round() as i64)).is_some();
    let c = *grounds.keys().next().unwrap();
    let f = frame_of(c);
    let g = &grounds[&c].nodes;
    let node = |n: usize| [(g.i0 + (n % g.ni) as i64) as f64 * NODE, (g.k0 + (n / g.ni) as i64) as f64 * NODE];
    let box_of = |p: [f64; 2]| [[-50.0, -50.0], [50.0, -50.0], [50.0, 50.0], [-50.0, 50.0]].map(|d| [p[0] + d[0], p[1] + d[1]]);
    let all_there = |p: [f64; 2]| box_of(p).iter().all(|q| has(&f, *q));
    let inner = (0..g.v.len()).map(node).find(|p| all_there(*p) && box_of(*p).iter().all(|q| f.cell(q[0], q[1], LEVEL) == c)).expect("a place in one brick");
    let corners = |p: [f64; 2]| box_of(p).map(|q| latlon_of_xyz(f.xyz(q[0], q[1]))).map(|q| format!("({:.7}, {:.7})", q[0], q[1])).join(", ");
    let text = |outlines: &[String]| format!("(drawn_from: \"a test\", areas: [{}], platforms: [])", outlines.iter().enumerate().map(|(n, o)| format!("(label: \"area {n}\", houses_from_lidar: true, outline: [{o}])")).collect::<Vec<_>>().join(", "));
    let Sources(inputs, ..) = s;
    let told = Sources(inputs, Rules::of(&text(&[corners(inner), "(0.0, 0.0), (0.0, 1.0), (1.0, 1.0)".into()])).unwrap(), String::new());
    let made = super::compile(&told, &[]).unwrap();
    assert!(made.idle.iter().any(|l| l.starts_with("area 1: no measured ground")) && !made.idle.iter().any(|l| l.starts_with("area 0: no measured")), "{:?}", made.idle);
    for (cell, mut g) in ground(&made.objects) {
        let areas = std::mem::take(&mut g.areas);
        assert_eq!(g, grounds[&cell]);
        assert_eq!(areas.len(), (cell == c) as usize, "{}", cell.token());
        for a in areas {
            let want = box_of(inner).map(|p| p.map(|v| (v * 100.0).round() as i32));
            assert!(a.outline.len() == 4 && a.outline.iter().all(|p| want.iter().any(|q| (p[0] - q[0]).abs() <= 2 && (p[1] - q[1]).abs() <= 2)), "{a:?}");
        }
    }
}

/// An outline over the line between two cells is cut there: the parts have no more than the line in common,
/// and together the area of the whole.
#[test]
fn an_area_is_cut_at_the_line_between_two_bricks() {
    let c = Cell::from_token("13173bc").unwrap();
    let f = frame_of(c);
    let k = f.corners(c);
    let m = [0, 1].map(|d| 0.5 * (k[0][d] + k[1][d]));
    let whole = [[-80.0, -60.0], [70.0, -90.0], [90.0, 50.0], [-40.0, 80.0]].map(|d| [m[0] + d[0], m[1] + d[1]]);
    let outline = whole.map(|p| latlon_of_xyz(f.xyz(p[0], p[1])).map(|v| (v * 1e7).round() as i32)).to_vec();
    let a = crate::rules::Area { label: String::new(), outline, houses_from_lidar: true };
    let size = |r: &[[f64; 2]]| 0.5 * (0..r.len()).map(|n| r[n][0] * r[(n + 1) % r.len()][1] - r[(n + 1) % r.len()][0] * r[n][1]).sum::<f64>().abs();
    let round = c.neighbours().into_iter().flatten().chain([c]);
    let parts: Vec<Area> = round.filter_map(|c| crate::cut_area(&a, &f, &Cutter::new(&f, c))).collect();
    let sizes: Vec<f64> = parts.iter().map(|p| size(&p.outline.iter().map(|q| [q[0] as f64 / 100.0 - m[0], q[1] as f64 / 100.0 - m[1]]).collect::<Vec<_>>())).collect();
    let all = size(&whole.map(|p| [p[0] - m[0], p[1] - m[1]]));
    assert!(sizes.len() == 2 && sizes.iter().all(|s| *s > 1000.0) && (sizes.iter().sum::<f64>() - all).abs() < 10.0, "{sizes:?} of {all}");
    // On the other side of the earth there is none of it.
    let far = crate::rules::Area { outline: a.outline.iter().map(|p| [-p[0], p[1] - 1_800_000_000]).collect(), ..a };
    assert!(crate::cut_area(&far, &f, &Cutter::new(&f, c)).is_none());
}

/// A platform of the rules stands in each brick it lies in, cut at the line between them, where nothing was
/// measured too; and no other object changes.
#[test]
fn a_platform_stands_where_the_rules_say() {
    use crate::rules::Rules;
    use m7_open_format::platform::{self, Surface};
    let s = sources(&together(&[&scene(400, 0.0, 0.0)]));
    let plain = super::compile(&s, &[]).unwrap();
    // Over the middle of a side of a brick far from the made-up ground, and in one brick beside it.
    let c = Cell::of_latlon(-33.0, 20.0, LEVEL);
    assert!(plain.objects.iter().all(|o| o.cell.parent(FRAME_LEVEL) != c.parent(FRAME_LEVEL)));
    let f = frame_of(c);
    let k = f.corners(c);
    let on = [0, 1].map(|d| 0.5 * (k[0][d] + k[1][d]));
    let within = [0, 1].map(|d| 0.25 * (k[0][d] + k[1][d] + k[2][d] + k[3][d]));
    let corners = |m: [f64; 2]| [[-80.0, -60.0], [70.0, -60.0], [70.0, 60.0], [-80.0, 60.0]].map(|d| latlon_of_xyz(f.xyz(m[0] + d[0], m[1] + d[1]))).map(|q| format!("({:.7}, {:.7})", q[0], q[1])).join(", ");
    let deck = |n: usize, m| format!("(label: \"deck {n}\", top_m: {n}0.0, thick_m: 4.0, surface: \"concrete\", outline: [{}])", corners(m));
    let Sources(inputs, ..) = s;
    let told = Sources(inputs, Rules::of(&format!("(drawn_from: \"a test\", areas: [], platforms: [{}, {}])", deck(1, on), deck(2, within))).unwrap(), String::new());
    let made = super::compile(&told, &[]).unwrap();
    assert!(made.idle.is_empty(), "{:?}", made.idle);
    let (with, rest): (Vec<_>, Vec<_>) = made.objects.into_iter().partition(|o| o.cell.parent(FRAME_LEVEL) == c.parent(FRAME_LEVEL));
    assert_eq!(rest, plain.objects);
    let of: BTreeMap<Cell, Vec<Platform>> = with.iter().filter(|o| o.kind == Kind::Platforms).map(|o| (o.cell, platform::of(o).unwrap())).collect();
    assert_eq!((of.len(), of[&c].len()), (2, 2));
    assert!(of.values().flatten().all(|p| p.thick == 400 && p.surface == Surface::Concrete));
    assert_eq!(of[&c].iter().map(|p| p.top).collect::<Vec<_>>(), [1000, 2000]);
    let size = |p: &Platform| 0.5 * (0..p.outline.len()).map(|n| (p.outline[n], p.outline[(n + 1) % p.outline.len()])).map(|(a, b)| [a, b].map(|q| [0, 1].map(|d| q[d] as f64 / 100.0 - within[d]))).map(|[a, b]| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs();
    let first: f64 = of.values().map(|v| size(&v[0])).sum();
    assert!((first - 18_000.0).abs() < 5.0 && (size(&of[&c][1]) - 18_000.0).abs() < 5.0, "{first}");
    // Its bricks have a ground with nothing measured, and the far cell they lie in is there.
    for c in of.keys() {
        let there = |kind, c: Cell| with.iter().any(|o| o.kind == kind && o.cell == c);
        assert!(there(Kind::Ground, *c) && there(Kind::Far, *c) && there(Kind::Far, c.parent(FAR_LEVEL)), "{}", c.token());
    }
    assert!(ground(&with).iter().all(|g| g.1 == Ground::default()));
    // One brick alone is the same bytes; a run without any of them says so.
    let alone = super::compile(&told, &[c]).unwrap();
    assert!(alone.empty.is_empty() && alone.objects.iter().all(|o| with.contains(o)) && alone.objects.len() == 4, "{}", alone.objects.len());
    let idle = super::compile(&told, &[plain.objects[0].cell]).unwrap().idle;
    assert_eq!(idle, ["deck 1: in none of the bricks baked here", "deck 2: in none of the bricks baked here"]);
}

/// A file of outlines in the slope's own zone: each its code and a box from the window's corner [m].
fn outlines(all: &[(&str, [f64; 4])]) -> File {
    let [e0, n0] = corner();
    let place = |e: f64, n: f64| {
        let ll = geo::utm_to_latlon(e0 + e, n0 + n, OFF_ZONE);
        let u = geo::latlon_to_utm(ll[0], ll[1], ZONE);
        format!("{:.2} {:.2}", u[0], u[1])
    };
    let line = |(code, b): &(&str, [f64; 4])| format!("{code}\t{},{},{},{}\n", place(b[0], b[1]), place(b[2], b[1]), place(b[2], b[3]), place(b[0], b[3]));
    ("r0/outlines/a.txt".into(), format!("# outlines, UTM zone {ZONE}\n{}", all.iter().map(line).collect::<String>()).into_bytes(), DRAWN)
}

/// Houses are the outlines whose code says so, whole, each in one brick, as high as the middle of what stands in it;
/// one with nothing in it is left out, one where nothing was measured is there without a height. Nothing else changes.
#[test]
fn houses_are_the_outlines_with_something_in_them() {
    let within = |b: [f64; 4], e: f64, n: f64| (b[0]..b[2]).contains(&e) && (b[1]..b[3]).contains(&n);
    let (two, bare, unknown, other) = ([100.0, 100.0, 130.0, 120.0], [40.0, 40.0, 60.0, 60.0], [215.0, 215.0, 245.0, 245.0], [300.0, 100.0, 320.0, 120.0]);
    // (6 m tall, and 12 on a third of it)
    let over = |e: f64, n: f64| if within(two, e, n) { if e < 110.0 { 12.0 } else { 6.0 } } else if within(other, e, n) { 8.0 } else { 0.0 };
    let dir = scene_of(600, 0.0, 0.0, &over);
    let plain = together(&[&dir]);
    // (and a slip of the drawing, 0.6 m²)
    let slip = [112.0, 105.0, 112.8, 105.8];
    let file = outlines(&[("H1", two), ("H2", bare), ("H1", unknown), ("T9", other), ("H1", slip)]);
    let with = [plain.clone(), vec![file]].concat();
    let (a, b) = (super::compile(&sources(&plain), &[]).unwrap(), super::compile(&sources(&with), &[]).unwrap());
    assert_eq!((a.houses, b.houses), ([0, 0], [2, 1]));
    let mut all = Vec::new();
    for ((c, a), (_, mut b)) in ground(&a.objects).into_iter().zip(ground(&b.objects)) {
        let houses = std::mem::take(&mut b.houses);
        assert_eq!(b.from.iter().any(|f| f == DRAWN.name), !houses.is_empty());
        b.from.retain(|f| f != DRAWN.name);
        assert_eq!(a, b, "{}", c.token());
        all.extend(houses.into_iter().map(|h| (c, h)));
    }
    all.sort_by_key(|h| h.1.up);
    let [(_, none), (c, high)] = &all[..] else { panic!("{all:?}") };
    assert_eq!(none.up, 0);
    assert!((58..=62).contains(&high.up), "{} dm", high.up);
    // Its corners where the file has them, counter-clockwise seen from above.
    let f = frame_of(*c);
    let [e0, n0] = corner();
    let at = |e: f64, n: f64| {
        let ll = geo::utm_to_latlon(e0 + e, n0 + n, OFF_ZONE);
        f.local_of(m7_cells::s2cell::xyz_of_latlon(ll[0], ll[1])).map(|v| v * 100.0)
    };
    for p in [[100.0, 100.0], [130.0, 100.0], [130.0, 120.0], [100.0, 120.0]].map(|p| at(p[0], p[1])) {
        assert!(high.outline.iter().any(|q| (q[0] as f64 - p[0]).hypot(q[1] as f64 - p[1]) < 3.0), "{p:?} of {high:?}");
    }
    let turn = |h: &House| (0..4).map(|i| (h.outline[i], h.outline[(i + 1) % 4])).map(|(a, b)| a[0] as i64 * b[1] as i64 - b[0] as i64 * a[1] as i64).sum::<i64>();
    assert!(all.iter().all(|h| h.1.outline.len() == 4 && turn(&h.1) < 0));
}

#[test]
fn outlines_that_are_not_understood_stop_the_bake() {
    let good = together(&[&scene(100, 0.0, 0.0)]);
    let of = |text: &str, source: Made| {
        let all = [good.clone(), vec![("r0/outlines/a.txt".into(), text.as_bytes().to_vec(), source)]].concat();
        super::compile(&sources(&all), &[]).err().unwrap()
    };
    assert!(of("# outlines, UTM zone 33 north\n", DRAWN).contains("line 1: no UTM zone"));
    assert!(of("# outlines, UTM zone 61\n", DRAWN).contains("line 1: no UTM zone"));
    assert!(of("# outlines, UTM zone 33\nH1 1 2,3 4\n", DRAWN).contains("line 2: no code"));
    assert!(of("# outlines, UTM zone 33\nT9\tanything\nH1\t1 2,3 x\n", DRAWN).contains("line 3: a corner"));
    assert!(of("# outlines, UTM zone 33\nH1\t1 2,3 NaN\n", DRAWN).contains("line 2: a corner"));
    assert!(of("# outlines, UTM zone 33\n", Made { says: &[], ..DRAWN }).contains("does not say which codes"));
    // (in a region of their own no ground is there for them)
    let mut alone = outlines(&[("H1", [10.0, 10.0, 20.0, 20.0])]);
    alone.0 = "elsewhere/outlines/a.txt".into();
    let stops = super::compile(&sources(&[good.clone(), vec![alone]].concat()), &[]).err();
    assert!(stops.is_some_and(|e| e.contains("elsewhere/outlines/a.txt: outlines of houses in a region without ground")));
}

/// A surveyed map: contours, a spot height, a road, a bridge and a house, by codes of its own.
const SURVEYED: Made = Made {
    name: "A surveyed map",
    licence: "CC BY 4.0",
    says: &[SEA, ("system", "25832"), ("nodata", "0"), ("codes_in", "code"), ("contours", "H1 H2"), ("spots", "S"), ("built", "R W"), ("streams", "T"), ("houses", "B"), ("bridges", "D")],
};

/// The files of shapes (their code, and corners from the corner of the slope's window), each of one kind.
fn map(region: &str, all: &[(i32, &str, Vec<[f64; 3]>)]) -> Vec<File> {
    let [e0, n0] = corner();
    let mut out = Vec::new();
    for kind in [11, 13, 15] {
        let mine: Vec<_> = all.iter().filter(|s| s.0 == kind).collect();
        let at: Vec<Vec<[f64; 3]>> = mine.iter().map(|s| s.2.iter().map(|p| [e0 + p[0], n0 + p[1], p[2]]).collect()).collect();
        if !mine.is_empty() {
            out.push((format!("{region}/surveyed/{kind}.shp"), crate::shapes::tests::shp(kind, &at), SURVEYED));
            out.push((format!("{region}/surveyed/{kind}.dbf"), crate::shapes::tests::dbf(&mine.iter().map(|s| s.1).collect::<Vec<_>>()), SURVEYED));
        }
    }
    out
}

/// A coarse model that lies 10 m over the slope (within what land can be, far from it).
fn slope_tile() -> File {
    slope_tile_of(1080)
}

/// The same, as many posts wide.
fn slope_tile_of(wide: usize) -> File {
    let (px, m, c) = (1.0 / 3600.0, wide, corner());
    let at = |n: usize| geo::latlon_to_utm(38.2 - (n / m) as f64 * px, 13.9 + (n % m) as f64 * px, OFF_ZONE);
    let h: Vec<f32> = (0..m * 1080).map(at).map(|u| (slope(u[0] - c[0], u[1] - c[1]) + 10.0).clamp(-400.0, 8000.0) as f32).collect();
    ("far/a.tif".into(), geotiff(m, 1080, &h, [px, px], [13.9 - 0.5 * px, 38.2 + 0.5 * px], 4326), COARSE)
}

/// Contours at every metre of the slope moved by `plus`, straight from its west edge to `long` east of it.
fn contours(long: f64, up: [i32; 2], plus: f64) -> Vec<(i32, &'static str, Vec<[f64; 3]>)> {
    let line = |h: i32| {
        // (80 + 0.05 e - 0.03 n + plus = h)
        let n = |e: f64| (80.0 + 0.05 * e + plus - h as f64) / 0.03;
        (13, if h % 50 == 0 { "H2" } else { "H1" }, (0..=20).map(|k| long * k as f64 / 20.0).map(|e| [e, n(e), h as f64]).collect())
    };
    (up[0]..=up[1]).map(line).collect()
}

/// The bake of these files, with these rules, if any.
fn with(all: &[File], rules: &str) -> Result<super::Compiled, String> {
    let mut s = sources(all);
    s.1 = crate::rules::Rules::of(&format!("(drawn_from: \"a test\", areas: [], platforms: [], {rules})"))?;
    super::compile(&s, &[])
}

/// The height of every node of a bake, by its frame and number.
fn nodes_of(o: &[Object]) -> BTreeMap<(Cell, i64, i64), f64> {
    let mut out = BTreeMap::new();
    for (c, g) in ground(o) {
        for (n, h) in g.nodes.v.iter().enumerate().filter(|(_, h)| **h != NONE) {
            out.insert((c.parent(FRAME_LEVEL), g.nodes.i0 + (n % g.nodes.ni) as i64, g.nodes.k0 + (n / g.nodes.ni) as i64), *h as f64 / 100.0);
        }
    }
    out
}

/// Where a node lies from the window's corner [m].
fn from_corner(n: &(Cell, i64, i64)) -> [f64; 2] {
    let ll = geo::Tangent::of_cell(n.0).local_to_latlon(n.1 as f64 * NODE, n.2 as f64 * NODE);
    let (u, c) = (geo::latlon_to_utm(ll[0], ll[1], OFF_ZONE), corner());
    [u[0] - c[0], u[1] - c[1]]
}

#[test]
fn a_map_makes_ground_on_its_contours() {
    // (all of the move, so that the ground is the map's own slope; the coarse model lies elsewhere)
    let all: Vec<File> = map("m", &contours(900.0, [70, 90], 0.0)).into_iter().chain([coarse_tile()]).collect();
    let made = with(&all, "surveyed: (open_share: 1.0)").unwrap().objects;
    let mut many = 0;
    for (n, h) in nodes_of(&made) {
        let [e, m] = from_corner(&n);
        if (20.0..880.0).contains(&e) && (71.0..89.0).contains(&slope(e, m)) {
            assert!((h - slope(e, m)).abs() < 0.6, "{h} for {} at {e} {m}", slope(e, m));
            many += 1;
        }
    }
    assert!(many > 100_000, "{many}");
    // Both that it is made of are named, by each brick and by the licence.
    assert!(ground(&made).iter().all(|(_, g)| g.from == [COARSE.name, SURVEYED.name] && g.tops.is_empty()));
    let out = folder("map");
    write(&sources(&all), &[], &out).unwrap();
    let text = std::fs::read_to_string(out.join("open/LICENCE.txt")).unwrap();
    assert!(text.contains(SURVEYED.name) && text.contains("do not incur"), "{text}");
}

/// On ground made from a map nothing says how high a house is: its outline is there without a height, and a map that
/// gives both the ground and the outlines is named once.
#[test]
fn a_house_on_made_ground_is_there_without_a_height() {
    let both = Made { says: Box::leak([SURVEYED.says, DRAWN.says].concat().into_boxed_slice()), ..SURVEYED };
    // (on the slope at 82 m, among the contours; the outlines lie in the map's own region)
    let mut drawn = outlines(&[("H1", [400.0, 600.0, 412.0, 610.0])]);
    drawn.0 = "m/outlines/a.txt".into();
    let mut all: Vec<File> = map("m", &contours(900.0, [70, 90], 0.0)).into_iter().chain([drawn]).collect();
    all.iter_mut().for_each(|f| f.2 = both);
    all.push(coarse_tile());
    let made = with(&all, "surveyed: (open_share: 1.0)").unwrap();
    assert_eq!(made.houses, [1, 0]);
    let g = ground(&made.objects);
    assert_eq!(g.iter().flat_map(|(_, g)| &g.houses).map(|h| h.up).collect::<Vec<_>>(), [0]);
    assert!(g.iter().all(|(_, g)| g.from == [COARSE.name, both.name]), "{:?}", g.iter().map(|(_, g)| &g.from).collect::<Vec<_>>());
}

#[test]
fn a_slip_and_a_bridge_are_left_out_and_away_from_the_map_there_is_no_ground() {
    let road = |code, n: f64, h: &dyn Fn(f64) -> f64| (13, code, (0..=9).map(|k| 100.0 * k as f64).map(|e| [e, n, h(e)]).collect::<Vec<_>>());
    let good = contours(900.0, [70, 110], 0.0);
    // A road 40 m up, a spot of 0 (no height), a spot on a bridge that is 5 m up.
    let slips = [road("R", 100.0, &|e| slope(e, 100.0) + 40.0), (11, "S", vec![[500.0, 300.0, 0.0]]), (11, "S", vec![[300.0, 300.0, slope(300.0, 300.0) + 5.0]]), road("D", 300.0, &|_| 0.0)];
    let bake = |more: &[(i32, &'static str, Vec<[f64; 3]>)], rules: &str| {
        let all: Vec<File> = map("m", &[&good[..], more].concat()).into_iter().chain([slope_tile()]).collect();
        nodes_of(&with(&all, rules).unwrap().objects)
    };
    let all = "surveyed: (open_share: 1.0)";
    let (bare, slipped) = (bake(&[], all), bake(&slips, all));
    assert!(bare == slipped);
    // Let in by the rules, they move the ground.
    let let_in = bake(&slips, "surveyed: (open_share: 1.0, wrong_m: 900.0, bridge_m: 0.0)");
    assert!(let_in.iter().any(|(n, h)| bare.get(n).is_some_and(|b| h - b > 30.0)));
    // Past 90 m of the last contour there is none, and the rule moves that line.
    let far = |all: &BTreeMap<(Cell, i64, i64), f64>| all.keys().map(from_corner).map(|p| -p[0]).fold(0.0, f64::max);
    assert!((86.0..92.0).contains(&far(&bare)), "{}", far(&bare));
    assert!((46.0..52.0).contains(&far(&bake(&[], "surveyed: (gone_m: 50.0)"))));
    // Off what was built half the move, on it the whole.
    let half = bake(&[], "surveyed: ()");
    let built = bake(&[road("R", 200.0, &|e| slope(e, 200.0))], "surveyed: ()");
    let on = |all: &BTreeMap<_, f64>, e: f64, m: f64| all.iter().map(|(n, h)| (from_corner(n), h)).min_by(|a, b| (a.0[0] - e).hypot(a.0[1] - m).total_cmp(&(b.0[0] - e).hypot(b.0[1] - m))).map(|b| *b.1).unwrap();
    let (whole, half, near) = (on(&bare, 450.0, 200.0), on(&half, 450.0, 200.0), on(&built, 450.0, 200.0));
    assert!((near - whole).abs() < 0.3 && (4.0..6.0).contains(&(half - whole)), "{whole} {half} {near}");
}

#[test]
fn measured_ground_keeps_every_bit_beside_a_map() {
    let lidar = scene(600, 0.0, 0.0);
    let mut before = together(&[&lidar]);
    *before.last_mut().unwrap() = slope_tile();
    // The map lies 3 m over the lidar and goes on past it, named first or last.
    let survey = map("m", &contours(1400.0, [60, 150], 3.0));
    let (last, first) = ([before.clone(), survey.clone()].concat(), [survey, before.clone()].concat());
    let (a, b) = (super::compile(&sources(&before), &[]).unwrap().objects, super::compile(&sources(&last), &[]).unwrap().objects);
    assert_eq!(b.iter().map(|o| o.to_bytes()).collect::<Vec<_>>(), super::compile(&sources(&first), &[]).unwrap().objects.iter().map(|o| o.to_bytes()).collect::<Vec<_>>());
    let (was, is) = (nodes_of(&a), nodes_of(&b));
    assert!(was.iter().all(|(n, h)| is[n] == *h) && is.len() > was.len() + 50_000, "{} {}", was.len(), is.len());
    let (was_g, is_g): (BTreeMap<_, _>, BTreeMap<_, _>) = (ground(&a).into_iter().collect(), ground(&b).into_iter().collect());
    for (c, g) in &was_g {
        let h = &is_g[c];
        assert_eq!((&g.tops, &g.stands, &g.flat), (&h.tops, &h.stands, &h.flat));
        assert!(g.steps.iter().all(|s| h.steps.contains(s)));
    }
    // At its edge the made ground meets it: the 3 m are gone there, and back past 60 m.
    let (mut at_edge, mut past) = (Vec::new(), Vec::new());
    for (n, h) in is.iter().filter(|(n, _)| !was.contains_key(n)) {
        let [e, m] = from_corner(n);
        if (100.0..500.0).contains(&m) {
            let over = h - slope(e, m);
            match e {
                600.0..603.0 => at_edge.push(over.abs()),
                665.0..700.0 => past.push(over.abs()),
                _ => {}
            }
        }
    }
    let worst = at_edge.iter().fold(0.0, |a: f64, b| a.max(*b));
    assert!(at_edge.len() > 100 && worst < 0.5, "{} {worst}", at_edge.len());
    assert!(past.len() > 1000 && past.iter().sum::<f64>() / past.len() as f64 > 1.0);
}

#[test]
fn a_brick_the_made_ground_does_not_reach_is_as_without_the_map() {
    // (two lidars 9 km apart, a map beside the first)
    let far = scene(600, 9000.0, 0.0);
    let before = together(&[&scene(600, 0.0, 0.0), &far]);
    let after = [before.clone(), map("m", &contours(1400.0, [60, 150], 3.0))].concat();
    let of = |all: &[File]| super::compile(&sources(all), &[]).unwrap().objects.into_iter().map(|o| ((o.cell, o.kind), o.to_bytes())).collect::<BTreeMap<_, _>>();
    let (a, b) = (of(&before), of(&after));
    let same = a.iter().filter(|(k, o)| b[*k] == **o).map(|(k, _)| k.0).collect::<std::collections::BTreeSet<_>>();
    let reached: Vec<Cell> = ground(&super::compile(&sources(&after), &[]).unwrap().objects).into_iter().filter(|(_, g)| g.from.iter().any(|n| n == SURVEYED.name)).map(|g| g.0).collect();
    assert!(!reached.is_empty());
    for (c, _) in ground(&super::compile(&sources(&before), &[]).unwrap().objects) {
        assert_eq!(same.contains(&c), !reached.contains(&c), "{c:?}");
    }
    // And every brick asked for alone is the one of the whole.
    for c in reached {
        let one = super::compile(&sources(&after), &[c]).unwrap().objects;
        assert!(one.iter().filter(|o| o.cell == c).all(|o| b[&(c, o.kind)] == o.to_bytes()));
    }
}

#[test]
fn no_ground_is_made_on_the_coarse_models_sea() {
    // A coarse model that lies at 0 but for the posts north of a line through the map.
    let sea = |row: usize| if row < 620 { 10.0 } else { 0.0 };
    let h: Vec<f32> = (0..1080 * 1080).map(|n| sea(n / 1080)).collect();
    let px = 1.0 / 3600.0;
    let flat: File = ("far/a.tif".into(), geotiff(1080, 1080, &h, [px, px], [13.9 - 0.5 * px, 38.2 + 0.5 * px], 4326), COARSE);
    let all: Vec<File> = map("m", &contours(900.0, [70, 90], 0.0)).into_iter().chain([flat]).collect();
    let line = 38.2 - 620.0 * px;
    let made = nodes_of(&with(&all, "surveyed: (open_share: 1.0)").unwrap().objects);
    assert!(made.len() > 10_000);
    for n in made.keys() {
        assert!(geo::Tangent::of_cell(n.0).local_to_latlon(n.1 as f64 * NODE, n.2 as f64 * NODE)[0] >= line - 1e-9);
    }
}

#[test]
fn a_map_that_does_not_say_what_it_is_stops_the_bake() {
    let all: Vec<File> = map("m", &contours(900.0, [70, 90], 0.0)).into_iter().chain([coarse_tile()]).collect();
    let good = described(&all);
    let bake = |all: &[File], text: &str| super::compile(&described_as(all, text), &[]).err().unwrap_or_default();
    assert_eq!(bake(&all, &good), "");
    for (was, is, what) in [
        ("(\"system\", \"25832\"), ", "", "does not say system"),
        ("(\"nodata\", \"0\"), ", "", "does not say nodata"),
        ("(\"codes_in\", \"code\"), ", "", "does not say codes_in"),
        ("\"code\"", "\"kind\"", "no field 'kind'"),
        ("(\"contours\", \"H1 H2\"), ", "", "which codes are contours"),
        ("H1 H2", "X", "no contour with a height"),
        ("\"S\"", "\"S H1\"", "code H1 is said to be two things"),
        ("metres above the sea", "feet above the sea", "feet above the sea"),
        ("(\"nodata\", \"0\")", "(\"nodata\", \"0\"), (\"scale\", \"0.1\")", "scale: a surveyed map's heights are taken as they are"),
    ] {
        // (the map's own words alone: the coarse model says some of them too)
        let (a, b) = good.split_at(good.find(SURVEYED.name).unwrap() - 8);
        assert!(b.contains(was), "{was}");
        let e = bake(&all, &format!("{a}{}", b.replace(was, is)));
        assert!(e.contains(what), "{what}: {e}");
    }
    let without = |end: &str| all.iter().filter(|f| !f.0.ends_with(end)).cloned().collect::<Vec<_>>();
    assert!(bake(&without(".dbf"), &good).contains("no table (m/surveyed/13.dbf)"));
    assert!(bake(&without(".shp"), &good).contains("neither shapes"));
    // A height no land has is one the description leaves out, or one in another unit; of a house none is read.
    let with_one = |s: (i32, &'static str, Vec<[f64; 3]>)| [map("m", &[&contours(900.0, [70, 90], 0.0)[..], &[s]].concat()), vec![coarse_tile()]].concat();
    let e = bake(&with_one((11, "S", vec![[450.0, 300.0, -9999.0]])), &good);
    assert!(e.contains("m/surveyed/11.shp") && e.contains("-9999"), "{e}");
    assert_eq!(bake(&with_one((11, "B", vec![[450.0, 300.0, -9999.0]])), &good), "");
    // A corner in a wrong place: the file is named.
    let track = (15, "R", vec![[450.0, 300.0, 90.0], [460.0, 300.0, 90.0], [460.0, 310.0, 90.0], [450.0, 300.0, 90.0]]);
    let off = [&contours(900.0, [70, 90], 0.0)[..], &[track, (11, "S", vec![[450_000.0, 300.0, 90.0]])]].concat();
    let e = bake(&[map("m", &off), vec![coarse_tile()]].concat(), &good);
    assert!(e.contains("more than is in memory at once; m/surveyed/11.shp lies farthest"), "{e}");
    // A region is a lidar's or a map's.
    let both: Vec<File> = [together(&[&scene(100, 0.0, 0.0)]), map("r0", &contours(900.0, [70, 90], 0.0))].concat();
    assert!(bake(&both, &described(&both)).contains("a region of its own"));
}

/// The most that two nodes side by side differ [m], among those these hold for (from the corner).
fn rough(all: &BTreeMap<(Cell, i64, i64), f64>, of: impl Fn([f64; 2]) -> bool) -> f64 {
    let mine = all.iter().filter(|(n, _)| of(from_corner(n)));
    mine.flat_map(|(n, h)| [(1, 0), (0, 1)].map(|d| all.get(&(n.0, n.1 + d.0, n.2 + d.1)).map_or(0.0, |o| (o - h).abs()))).fold(0.0, f64::max)
}

const ANOTHER: Made = Made { name: "Another map", ..SURVEYED };

/// The files of a map as another's.
fn another(files: Vec<File>) -> Vec<File> {
    files.into_iter().map(|f| (f.0, f.1, ANOTHER)).collect()
}

#[test]
fn maps_that_meet_make_one_ground_in_any_order() {
    // One map cut into two at 500 m, and the whole.
    let part = |a: f64, b: f64| {
        let line = |(k, c, p): (i32, &'static str, Vec<[f64; 3]>)| {
            let on = |q: &[f64; 3]| [a + q[0] * (b - a) / 1000.0, 0.0, q[2]];
            (k, c, p.iter().map(on).map(|q| [q[0], (80.0 + 0.05 * q[0] - q[2]) / 0.03, q[2]]).collect())
        };
        contours(1000.0, [70, 110], 0.0).into_iter().map(line).collect::<Vec<_>>()
    };
    let bake = |all: Vec<File>| super::compile(&sources(&all), &[]).unwrap().objects;
    let (west, east) = (map("a", &part(0.0, 500.0)), map("b", &part(500.0, 1000.0)));
    let one = nodes_of(&bake([map("a", &part(0.0, 1000.0)), vec![slope_tile()]].concat()));
    let two = bake([west.clone(), another(east.clone()), vec![slope_tile()]].concat());
    let swapped = bake([another(east), west, vec![slope_tile()]].concat());
    assert!(two.iter().map(|o| o.to_bytes()).eq(swapped.iter().map(|o| o.to_bytes())));
    assert!(ground(&two).iter().all(|(_, g)| g.from.iter().any(|n| n == ANOTHER.name) && g.from.iter().any(|n| n == SURVEYED.name)));
    let two = nodes_of(&two);
    assert!(rough(&two, |p| (100.0..900.0).contains(&p[0]) && (100.0..500.0).contains(&p[1])) < 0.3);
    let off = one.iter().filter_map(|(n, h)| Some((h - two.get(n)?).abs())).fold(0.0, f64::max);
    // (the places its heights are read at along a line are others where the line is cut)
    assert!(one.len().abs_diff(two.len()) < 100 && off < 0.2, "{} {} {off}", one.len(), two.len());
}

#[test]
fn a_wall_of_a_map_is_a_step_and_names_what_it_is_of() {
    // Two lines 2 m apart, one 2.5 m under the other, along the slope.
    let wall = [0.0, 2.0].map(|d| (13, "W", (0..=40).map(|k| 200.0 + 10.0 * k as f64).map(|e| [e, 300.0 + d, slope(e, 300.0) + 1.25 * d]).collect::<Vec<_>>()));
    let all = [&contours(900.0, [70, 110], 0.0)[..], &wall].concat();
    let steps = |all: &[File]| ground(&super::compile(&sources(all), &[]).unwrap().objects).iter().map(|(_, g)| g.steps.len()).sum::<usize>();
    let files = [map("m", &all), vec![slope_tile()]].concat();
    assert!(steps(&files) > 0);
    assert_eq!(steps(&[map("m", &contours(900.0, [70, 110], 0.0)), vec![slope_tile()]].concat()), 0);
    let s = sources(&files);
    let r = s.regions().unwrap();
    let c5 = Cell::of_latlon(38.03, 14.13, geo::FRAME_LEVEL);
    let m = super::joined(&[&r[0]], c5, &s.coarse(&[&r[0]]).unwrap(), &s.1.surveyed).unwrap();
    let g = &m.made[0];
    let found = crate::steps::steps(&g.dem, (m.i0 + g.i as i64, m.k0 + g.k as i64));
    assert!(!found.is_empty() && found.iter().all(|s| m.of_step(s, Some(0)) == 0b11 && m.of_step(s, None) == 0));
}

#[test]
fn between_two_lidars_the_made_ground_goes_from_the_one_to_the_other() {
    // They lie 100 m apart, the second 5 m higher and of another source.
    let (a, b) = (scene(600, 0.0, 0.0), scene(600, 700.0, 5.0));
    let mut all = together(&[&a, &b]);
    let theirs = if a[0].2 == OWN { COPIED } else { OWN };
    all.iter_mut().filter(|f| f.0.starts_with("r1/")).for_each(|f| f.2 = Made { says: a[0].2.says, ..theirs });
    *all.last_mut().unwrap() = slope_tile();
    all.extend(map("m", &contours(1400.0, [60, 150], 0.0)));
    let s = sources(&all);
    let made = nodes_of(&super::compile(&s, &[]).unwrap().objects);
    let gap = |p: [f64; 2]| (598.0..702.0).contains(&p[0]) && (100.0..500.0).contains(&p[1]);
    let worst = rough(&made, gap);
    assert!(made.keys().filter(|n| gap(from_corner(n))).count() > 9000 && worst < 0.6, "{worst}");
    // Both are named for it, the map and the coarse model too; far from both lidars they are not.
    let r = s.regions().unwrap();
    let regions: Vec<&Region> = r.iter().collect();
    let c5 = Cell::of_latlon(38.03, 14.13, geo::FRAME_LEVEL);
    let m = super::joined(&regions, c5, &s.coarse(&regions).unwrap(), &s.1.surveyed).unwrap();
    let at = |e: f64, n: f64| {
        let ll = geo::utm_to_latlon(corner()[0] + e, corner()[1] + n, OFF_ZONE);
        let p = geo::Tangent::of_cell(c5).latlon_to_local(ll[0], ll[1]);
        s.names(m.from(m.at((p[0] / NODE).round() as i64, (p[1] / NODE).round() as i64).unwrap()))
    };
    assert_eq!(at(650.0, 300.0).len(), 4, "{:?}", at(650.0, 300.0));
    assert_eq!(at(650.0, 900.0), [COARSE.name, SURVEYED.name]);
    // No post of the coarse model stands where ground was made.
    let g = ground(&super::compile(&s, &[]).unwrap().objects);
    let filled = |all: &[(Cell, Ground)]| {
        let posts = all.iter().flat_map(|(_, g)| g.posts.v.iter().enumerate().filter(|(_, h)| **h != NONE).map(|(n, _)| (g.posts.i0 + (n % g.posts.ni) as i64, g.posts.k0 + (n / g.posts.ni) as i64)));
        let place = posts.map(|(i, k)| geo::latlon_to_utm(-k as f64 / POSTS, i as f64 / POSTS, OFF_ZONE));
        place.filter(|u| (610.0..690.0).contains(&(u[0] - corner()[0])) && (150.0..450.0).contains(&(u[1] - corner()[1]))).count()
    };
    let without: Vec<File> = all.iter().filter(|f| !f.0.starts_with("m/")).cloned().collect();
    assert_eq!(filled(&g), 0);
    assert!(filled(&ground(&super::compile(&sources(&without), &[]).unwrap().objects)) > 0);
}

#[test]
fn a_house_and_a_deck_count_as_far_as_they_reach() {
    let square = |code, e: f64, n: f64, by: f64| (15, code, [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]].map(|p| [e + (p[0] - 0.5) * by, n + (p[1] - 0.5) * by, 0.0]).to_vec());
    let good = contours(900.0, [70, 110], 0.0);
    let bake = |more: &[(i32, &'static str, Vec<[f64; 3]>)]| nodes_of(&super::compile(&sources(&[map("m", &[&good[..], more].concat()), vec![slope_tile()]].concat()), &[]).unwrap().objects);
    let over = |all: &BTreeMap<(Cell, i64, i64), f64>, e: f64, n: f64| all.iter().map(|(k, h)| (from_corner(k), h)).filter(|(p, _)| (p[0] - e).hypot(p[1] - n) < 3.0).map(|(p, h)| h - slope(p[0], p[1])).fold(0.0, f64::max);
    // On open ground half of the 10 m stay, in the middle of a house 300 m wide none.
    let (open, house) = (bake(&[]), bake(&[square("B", 450.0, 300.0, 300.0)]));
    assert!((4.0..6.0).contains(&over(&open, 450.0, 300.0)) && over(&house, 450.0, 300.0) < 0.5);
    // A stream 8 m up moves the ground as open ground is moved.
    let stream = (13, "T", (0..=20).map(|k| 350.0 + 10.0 * k as f64).map(|e| [e, 300.0, slope(e, 300.0) + 8.0]).collect::<Vec<_>>());
    assert!((8.0..9.5).contains(&over(&bake(&[stream]), 450.0, 300.0)));
    // A road 8 m up, down the middle of a deck 40 m wide.
    let road = (13, "R", (0..=4).map(|k| 440.0 + 5.0 * k as f64).map(|e| [e, 300.0, slope(e, 300.0) + 8.0]).collect::<Vec<_>>());
    assert!(over(&bake(std::slice::from_ref(&road)), 450.0, 300.0) > 6.0);
    assert!(over(&bake(&[road, square("D", 450.0, 300.0, 40.0)]), 450.0, 300.0) < 6.0);
}

/// A code of the description that no shape has is named, by one map's files or another's.
#[test]
fn a_code_that_no_shape_has_is_named() {
    let road = (13, "R", vec![[100.0, 300.0, slope(100.0, 300.0)], [200.0, 300.0, slope(200.0, 300.0)]]);
    let good = contours(900.0, [70, 90], 0.0);
    let unused = |all: Vec<File>| super::compile(&sources(&[all, vec![slope_tile()]].concat()), &[]).unwrap().unused;
    let of = |codes: &[&str]| codes.iter().map(|c| format!("'{}': no shape has the code {c}", SURVEYED.name)).collect::<Vec<_>>();
    assert_eq!(unused(map("m", &good)), of(&["H2 (contours)", "S (spots)", "R (built)", "W (built)", "T (streams)", "B (houses)", "D (bridges)"]));
    // (H2 is every 50th metre's; two regions of one source are asked together)
    let east = contours(900.0, [91, 105], 0.0).into_iter().map(|(k, c, p)| (k, c, p.iter().map(|q| [q[0] + 950.0, q[1], q[2]]).collect())).collect::<Vec<_>>();
    assert_eq!(unused([map("m", &[&good[..], &[road]].concat()), map("n", &east)].concat()), of(&["S (spots)", "W (built)", "T (streams)", "B (houses)", "D (bridges)"]));
}

#[test]
fn a_corner_far_off_costs_nothing_and_a_map_without_the_coarse_model_is_refused() {
    let good = contours(900.0, [70, 90], 0.0);
    let far = (13, "B", vec![[450.0, 300.0, 0.0], [9.0e6, 300.0, 0.0], [450.0, 350.0, 0.0]]);
    let all = [map("m", &[&good[..], &[far]].concat()), vec![slope_tile()]].concat();
    assert!(!super::compile(&sources(&all), &[]).unwrap().objects.is_empty());
    let e = super::compile(&sources(&map("m", &good)), &[]).err().unwrap();
    assert!(e.contains("m: a surveyed map, and no land of the coarse model"), "{e}");
    // Beside one that has it too: a coarse tile that ends within the first map, 700 m in.
    let east = good.iter().map(|(k, c, p)| (*k, *c, p.iter().map(|q| [q[0] + 950.0, q[1], q[2]]).collect())).collect::<Vec<_>>();
    let all = [map("a", &good), another(map("b", &east)), vec![slope_tile_of(858)]].concat();
    let e = super::compile(&sources(&all), &[]).err().unwrap();
    assert!(e.starts_with("b: a surveyed map, and no land"), "{e}");
}
