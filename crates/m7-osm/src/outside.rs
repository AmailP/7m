//! The rule of `osm/`, held from outside: it is made from the files of the ODbL Baker's own
//! input folder, which are the map's, and the rules given for it, and nothing else.

use crate::edits::Edits;
use crate::{write, Sources, TAKES};
use m7_cells::object::{index_of, INDEX, LEVEL, LIST_LEVEL};
use m7_cells::s2cell::{latlon_of_xyz, st_to_uv, uv_xyz, Cell};
use m7_inputs::{sha256, Inputs, LIST};
use m7_osm_format::{frame_of, key, land, middle, step, way, Brick, Kind, Line, List, Object, Road, LICENCE};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A fresh folder of this test run.
fn folder(name: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let p = std::env::temp_dir().join(format!("m7-osm-{}-{n}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// Every file under `dir` by its path from there.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(at: &Path, root: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(at).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, root, out)
            } else {
                out.insert(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// A position inside a level-11 brick, at a share of its sides.
fn at(c: Cell, s: f64, t: f64) -> (f64, f64) {
    let b = c.st_bounds();
    let [lat, lon] = latlon_of_xyz(uv_xyz(c.face, st_to_uv(b[0] + s * (b[1] - b[0])), st_to_uv(b[2] + t * (b[3] - b[2]))));
    ((lat * 1e7).round() / 1e7, (lon * 1e7).round() / 1e7)
}

fn cell(i: i64, j: i64) -> Cell {
    let c = Cell::from_token("13173bc").unwrap();
    Cell { i: (c.i as i64 + i) as u32, j: (c.j as i64 + j) as u32, ..c }
}

fn way(id: u64, tag: (&str, &str), pts: &[(f64, f64)]) -> String {
    let g: Vec<String> = pts.iter().map(|p| format!("{{\"lat\":{:.7},\"lon\":{:.7}}}", p.0, p.1)).collect();
    format!("{{\"type\":\"way\",\"id\":{id},\"tags\":{{\"{}\":\"{}\"}},\"geometry\":[{}]}}", tag.0, tag.1, g.join(","))
}

/// A file of the map: a region's file name, and its content.
type File = (String, Vec<u8>);

/// An extract of the map as its service writes it.
fn map_file(name: &str, date: &str, elements: &[String]) -> File {
    let head = format!("\"osm3s\":{{\"timestamp_osm_base\":\"{date}\",\"copyright\":\"The data is from www.openstreetmap.org.\"}}");
    (name.into(), format!("{{{head},\"elements\":[{}]}}", elements.join(",")).into_bytes())
}

/// The reviewed list and the sources, as the repository has them.
const REVIEWED: &str = include_str!("../../../packaging/inputs/osm.txt");
const DESCRIBED: &str = include_str!("../../../packaging/inputs/osm-sources.ron");

/// The map as a list has it: its source and its licence.
const MAP: [&str; 2] = ["OpenStreetMap", "ODbL 1.0"];

/// The description of these files' source: every folder of them holds the map.
fn described(all: &[File]) -> String {
    let folders: std::collections::BTreeSet<&str> = all.iter().map(|f| f.0.rsplit_once('/').unwrap().0).collect();
    source(MAP, &folders.into_iter().collect::<Vec<_>>())
}

/// The description of a source of this name and licence, its folders holding the map.
fn source([name, licence]: [&str; 2], folders: &[&str]) -> String {
    let folders: Vec<(&str, &str)> = folders.iter().map(|f| ("map", *f)).collect();
    format!("(name: {name:?}, licence: {licence:?}, credit: \"(c) {name} contributors. https://www.openstreetmap.org/copyright\", folders: {folders:?}, says: []),\n")
}

/// An input folder held to these descriptions and this list.
fn held_to(root: &Path, described: &str, reviewed: &str) -> Result<Sources, String> {
    Inputs::held_to(root, &TAKES, &format!("[{described}]"), reviewed).map(|i| Sources(i, Edits::default(), String::new()))
}

/// An input folder of these files, by their paths, each under this source and licence on its list;
/// and the list.
fn laid(all: &[File], source: [&str; 2]) -> (PathBuf, String) {
    let at = folder("in");
    let l: String = all.iter().map(|(p, b)| format!("{p}\t{}\t{}\t{}\t{}\ta test\n", sha256(b), b.len(), source[0], source[1])).collect();
    for (p, b) in all {
        std::fs::create_dir_all(at.join(p).parent().unwrap()).unwrap();
        std::fs::write(at.join(p), b).unwrap();
    }
    std::fs::write(at.join(LIST), &l).unwrap();
    (at, l)
}

/// The input folder of these regions, `r0/`, `r1/` ..., its own list the reviewed one.
fn sources(regions: &[&[File]]) -> Sources {
    let all: Vec<File> = regions.iter().enumerate().flat_map(|(n, r)| r.iter().map(move |f| (format!("r{n}/{}", f.0), f.1.clone()))).collect();
    let (at, l) = laid(&all, MAP);
    held_to(&at, &described(&all), &l).unwrap()
}

/// The coast's files as the repository keeps them.
fn coast() -> Vec<File> {
    ["osm.json", "osm_extra.json"].map(|f| (f.to_string(), std::fs::read(repo().join("data/tusa-cefalu").join(f)).unwrap())).to_vec()
}

/// An object as another folder of ours has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Theirs(u8);
impl m7_cells::object::Kind for Theirs {
    const ALL: &'static [Theirs] = &[];
    const HOME: &'static str = "open";
    fn name(self) -> &'static str {
        "theirs"
    }
    fn code(self) -> u8 {
        self.0
    }
}

fn their_brick(kind: u8) -> Vec<u8> {
    let mut o = m7_cells::object::Object::new(Theirs(kind), Cell::from_token("13173bc").unwrap());
    o.put(b"HGTS", vec![7; 40]);
    o.to_bytes()
}

#[test]
fn nothing_but_the_map_comes_in_whatever_its_name_and_its_line_say() {
    let good = vec![("coast/osm.json".to_string(), map_file("", "", &[]).1)];
    let mut tiff = b"II*\0\x08\0\0\0\x04\0".to_vec();
    for (tag, v) in [(258u16, 32u16), (262, 1), (277, 1), (339, 3)] {
        tiff.extend([tag.to_le_bytes(), 3u16.to_le_bytes(), 1u16.to_le_bytes(), [0; 2], v.to_le_bytes(), [0; 2]].concat());
    }
    let ours = "a file compiled by this project";
    let wrong: [(&str, Vec<u8>, &str); 10] = [
        ("a grid of heights", b"ncols 1000\nnrows 1000\n".to_vec(), "a file of no known form"),
        ("a GeoTIFF of heights", tiff, "a GeoTIFF of heights"),
        ("a brick of open/", their_brick(6), ours),
        ("a brick of the mixed v11 set", their_brick(1), ours),
        ("the heights of the mixed v11 set", their_brick(2), ours),
        ("a brick of osm/ itself", their_brick(5), ours),
        ("a scene file", b"M7SCENE\0\x09\0\0\0".to_vec(), ours),
        ("a photo", b"\xff\xd8\xff\xe0\0\x10JFIF".to_vec(), "a picture"),
        ("our own entries", b"(places: [])".to_vec(), "a file of no known form"),
        ("another service's lines", b"{\"type\":\"FeatureCollection\",\"features\":[]}".to_vec(), "a file of no known form"),
    ];
    for (what, b, says) in wrong {
        for path in ["coast/osm_extra.json", "busa/osm.json"] {
            let mut all = good.clone();
            all.push((path.into(), b.clone()));
            // Beside the files of the list: named, and nothing is baked.
            let (at, l) = laid(&all, MAP);
            let short = format!("{}\n", l.lines().next().unwrap());
            std::fs::write(at.join(LIST), &short).unwrap();
            let e = held_to(&at, &described(&all), &short).err().unwrap();
            assert!(e.contains(&format!("{path}: not on the list ({says})")), "{what}: {e}");
            // On the list as the map's, and on the reviewed one.
            std::fs::write(at.join(LIST), &l).unwrap();
            let e = held_to(&at, &described(&all), &l).err().unwrap();
            assert!(e.contains(&format!("{path}: {says}, where 'OpenStreetMap' gives an extract of the map")), "{what}: {e}");
            assert_eq!(e.matches("\n  ").count(), 1, "{e}");
        }
    }
    // A line that names another source.
    for name in ["LiDAR PAT", "Piano Straordinario di Telerilevamento", "Copernicus DEM GLO-30", "ours"] {
        let (at, l) = laid(&good, [name, "CC BY 4.0"]);
        let e = held_to(&at, &described(&good), &l).err().unwrap();
        assert!(e.contains(&format!("its source is '{name}', which is none of this baker's (OpenStreetMap)")), "{e}");
        // Described as one, under its own licence or under the map's.
        let more = |licence: &str| described(&good) + &source([name, licence], &["more"]);
        let e = held_to(&at, &more("CC BY 4.0"), &l).err().unwrap();
        assert!(e.contains(&format!("{name}: under 'CC BY 4.0', where this baker takes ODbL 1.0")), "{e}");
        let e = held_to(&at, &more("ODbL 1.0"), &l).err().unwrap();
        assert!(e.contains(&format!("'{name}' under 'CC BY 4.0', this baker takes it under 'ODbL 1.0'")), "{e}");
    }
}

#[test]
fn a_file_of_the_map_that_is_not_whole_is_an_error() {
    for (e, says) in [("{\"type\":\"count\",\"id\":0}", "no node, way or relation"), ("{\"type\":\"node\",\"lat\":38.0,\"lon\":14.0}", "without its number")] {
        assert!(sources(&[&[map_file("osm.json", "", &[e.to_string()])]]).map().unwrap_err().contains(says));
    }
    // One in a folder nothing describes.
    let good = vec![("a/b.json".to_string(), map_file("", "", &[]).1)];
    let (at, l) = laid(&good, MAP);
    let e = held_to(&at, &described(&good).replace("\"a\"", "\"c\""), &l).err().unwrap();
    assert!(e.contains("a/b.json: in no folder of 'OpenStreetMap' (c)"), "{e}");
}

#[test]
fn the_reviewed_list_is_the_maps() {
    let own = m7_inputs::described(DESCRIBED, &TAKES).unwrap();
    assert!(own.len() == 1 && [&own[0].name, &own[0].licence] == MAP);
    let rows: Vec<Vec<&str>> = REVIEWED.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect()).collect();
    assert!(!rows.is_empty());
    let folder = |r: &Vec<&str>| r[0].rsplit_once('/').unwrap().0.to_string();
    for r in &rows {
        assert!(r.len() == 6 && r[3..5] == MAP && own[0].folders.iter().any(|f| f.path == folder(r)), "{r:?}");
    }
    assert!(own[0].folders.iter().all(|f| rows.iter().any(|r| folder(r) == f.path)), "a folder without a file");
}

/// What an extract holds, whatever the order of its elements and of their tags and whatever its
/// header says: the service does not give the same bytes twice. The sum is the one that
/// `osm_content` in a scene's `window.json` gives.
fn content(b: &[u8]) -> String {
    use serde_json::Value;
    fn text(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(s.as_bytes());
        out.push(0);
    }
    fn points(out: &mut Vec<u8>, g: &[Value]) {
        for q in g {
            if let (Some(lat), Some(lon)) = (q["lat"].as_f64(), q["lon"].as_f64()) {
                out.push(1);
                out.extend_from_slice(&lat.to_bits().to_le_bytes());
                out.extend_from_slice(&lon.to_bits().to_le_bytes());
            } else {
                out.push(0);
            }
        }
        out.push(2);
    }
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let v: Value = serde_json::from_slice(b).unwrap();
    let mut parts = Vec::new();
    for e in list(&v["elements"]) {
        let (kind, id) = (e["type"].as_str().unwrap_or("").to_string(), e["id"].as_u64().unwrap_or(0));
        let mut b = Vec::new();
        text(&mut b, &kind);
        b.extend_from_slice(&id.to_le_bytes());
        let tags: BTreeMap<String, Value> = e["tags"].as_object().map(|o| o.clone().into_iter().collect()).unwrap_or_default();
        for (k, w) in tags {
            text(&mut b, &k);
            text(&mut b, w.as_str().unwrap_or(""));
        }
        b.push(3);
        points(&mut b, std::slice::from_ref(&e));
        points(&mut b, &list(&e["geometry"]));
        for m in list(&e["members"]) {
            text(&mut b, m["type"].as_str().unwrap_or(""));
            b.extend_from_slice(&m["ref"].as_u64().unwrap_or(0).to_le_bytes());
            text(&mut b, m["role"].as_str().unwrap_or(""));
            points(&mut b, &list(&m["geometry"]));
        }
        parts.push((kind, id, b));
    }
    parts.sort();
    let sum = parts.iter().flat_map(|p| &p.2).fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{sum:016x}")
}

fn window() -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(repo().join("data/busa/window.json")).unwrap()).unwrap()
}

#[test]
fn the_reviewed_files_in_git_are_those_of_the_list() {
    let sum = |p: &str| REVIEWED.lines().map(|l| l.split('\t').collect::<Vec<_>>()).find(|r| r[0] == p).unwrap()[1].to_string();
    for (path, git) in [("coast/osm.json", "tusa-cefalu/osm.json"), ("coast/osm_extra.json", "tusa-cefalu/osm_extra.json"), ("busa/osm_water.json", "busa/osm_water.json")] {
        assert_eq!(sha256(&std::fs::read(repo().join("data").join(git)).unwrap()), sum(path), "{path}");
    }
    let water = std::fs::read(repo().join("data/busa/osm_water.json")).unwrap();
    assert_eq!(content(&water), window()["osm_content"]["osm_water.json"].as_str().unwrap());
}

#[test]
#[ignore = "reads the ODbL Baker's input folder, M7_FOR_OSM: run it before a fetched extract is put on the reviewed list"]
fn the_fetched_extracts_hold_what_was_asked_for() {
    let at = PathBuf::from(std::env::var("M7_FOR_OSM").expect("M7_FOR_OSM: the input folder"));
    for (f, sum) in window()["osm_content"].as_object().unwrap() {
        assert_eq!(content(&std::fs::read(at.join("busa").join(f)).unwrap()), sum.as_str().unwrap(), "busa/{f}");
    }
}

#[test]
fn the_licence_names_the_map_and_no_other_source() {
    assert!(LICENCE.contains("OpenStreetMap contributors") && LICENCE.contains("ODbL"));
    let own = m7_inputs::described(DESCRIBED, &TAKES).unwrap();
    assert_eq!(m7_inputs::licence(LICENCE, &own), LICENCE, "another credit than its description's");
    for other in ["CC BY", "lidar", "Copernicus", "TINITALY", "Regione", "AGEA", "Trento", "photo", "elevation"] {
        assert!(!LICENCE.contains(other), "the text of osm/ names {other}");
    }
    let sites: Vec<&str> = LICENCE.split("https://").skip(1).map(|s| s.split('/').next().unwrap()).collect();
    assert_eq!(sites, ["github.com", "www.openstreetmap.org", "opendatacommons.org"]);
}

#[test]
fn every_public_road_of_the_map_is_driven_once() {
    let s = sources(&[&coast()]);
    let map = s.map().unwrap().0;
    assert!(map.len() > 9000, "{}", map.len());
    let made = bricks(&compile(&s, &[]).unwrap());
    // The metres of road in the bricks, against the map's own lines.
    let (mut have, mut want) = (0.0, 0.0);
    for home in map.frames() {
        let f = frame_of(home);
        have += made.iter().filter(|m| m.0.parent(LIST_LEVEL) == home).flat_map(|m| &m.1.roads).map(|r| long(&r.pts)).sum::<f64>();
        for w in map.near(home, &f).iter().filter(|w| crate::roads::group_of(w).is_some()) {
            let p = w.way().unwrap();
            want += p.windows(2).filter(|w| f.cell(w[0][0], w[0][1], LIST_LEVEL) == home).map(|w| crate::line::dist(w[0], w[1])).sum::<f64>();
        }
    }
    // (the lanes behind a passage are left out)
    assert!(have > 0.99 * want && have < 1.001 * want, "{have:.0} m of road, {want:.0} m in the map");
}

/// The objects of these sources, no rule of theirs about nothing.
fn compile(s: &Sources, bricks: &[Cell]) -> Result<Vec<Object>, String> {
    let (made, idle) = crate::compile(s, bricks)?;
    assert_eq!(idle, Vec::<String>::new());
    Ok(made)
}

/// The bricks of some objects, read.
fn bricks(o: &[Object]) -> BTreeMap<Cell, Brick> {
    o.iter().filter(|o| o.kind == Kind::Map).map(|o| (o.cell, Brick::read(&Object::from_bytes(&o.to_bytes()).unwrap()).unwrap())).collect()
}

#[test]
fn a_brick_is_the_same_whatever_else_is_baked() {
    let s = sources(&[&coast()]);
    let all = compile(&s, &[]).unwrap();
    let c = cell(0, 0);
    let one = compile(&s, &[c]).unwrap();
    assert_eq!(one.len(), 2, "the brick and the far cell over it");
    assert!(one.iter().all(|o| all.contains(o)));
}

/// The bricks of one extract with these elements.
fn baked(elements: &[String]) -> BTreeMap<Cell, Brick> {
    bricks(&compile(&sources(&[&[map_file("osm.json", "", elements)]]), &[]).unwrap())
}

#[test]
fn a_brick_an_area_only_pokes_a_corner_into_has_it() {
    // For each of a brick's corners that lies farthest out along an axis of the frame: a wood
    // whose tip ends 10 m past it, inside the brick, its other corners 5 km back.
    let c = cell(0, 0);
    let f = frame_of(c);
    let e = c.st_bounds();
    let corner = |s: usize, t: usize| f.local_of(uv_xyz(c.face, st_to_uv(e[s]), st_to_uv(e[2 + t])));
    let corners = [corner(0, 0), corner(0, 1), corner(1, 0), corner(1, 1)];
    for (k, way_in) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0)] {
        let tip = corners.into_iter().min_by(|a, b| (way_in * a[k]).total_cmp(&(way_in * b[k]))).unwrap();
        for side in 0..5 {
            let to = |along: f64, across: f64| {
                let mut p = tip;
                p[k] += way_in * along;
                p[1 - k] += across;
                let [lat, lon] = latlon_of_xyz(f.xyz(p[0], p[1]));
                ((lat * 1e7).round() / 1e7, (lon * 1e7).round() / 1e7)
            };
            let (a, b) = (to(-5000.0, -2300.0 - 170.0 * side as f64), to(-5000.0, 2100.0));
            let t = to(10.0, 0.0);
            assert_eq!(Cell::of_latlon(t.0, t.1, LEVEL), c);
            let made = baked(&[way(8, ("natural", "wood"), &[a, t, b, a])]);
            assert!(made.get(&c).is_some_and(|b| b.land.len() == 1), "axis {k}, {way_in}, wood {side}");
        }
    }
}

#[test]
fn a_place_and_a_mast_far_from_all_else_are_there() {
    let node = |id: u64, tags: &str, p: (f64, f64)| format!("{{\"type\":\"node\",\"id\":{id},\"tags\":{{{tags}}},\"lat\":{:.7},\"lon\":{:.7}}}", p.0, p.1);
    let road = way(1, ("highway", "primary"), &[at(cell(0, 0), 0.4, 0.4), at(cell(0, 0), 0.6, 0.6)]);
    let village = node(2, "\"place\":\"village\",\"name\":\"Prova\"", at(cell(5, 0), 0.5, 0.5));
    let mast = node(3, "\"man_made\":\"mast\"", at(cell(0, 5), 0.5, 0.5));
    let made = baked(&[road, village.clone(), mast]);
    assert_eq!(made[&cell(5, 0)].places.len(), 1);
    assert_eq!(made[&cell(0, 5)].things.len(), 1);
    // And alone.
    assert_eq!(baked(&[village])[&cell(5, 0)].places.len(), 1);
}

#[test]
fn an_area_over_two_faces_of_the_cube_is_whole() {
    // A wood across the border of faces 0 and 2, which crosses the Po valley: two level-5 cells
    // at least, each with a frame of its own.
    let (s, w, n, e) = (44.2, 11.0, 44.7, 11.6);
    let made = baked(&[way(8, ("natural", "wood"), &[(s, w), (s, e), (n, e), (n, w), (s, w)])]);
    let mut inside = std::collections::BTreeSet::new();
    for a in 1..200 {
        for b in 1..200 {
            inside.insert(Cell::of_latlon(s + 0.02 + (n - s - 0.04) * a as f64 / 200.0, w + 0.02 + (e - w - 0.04) * b as f64 / 200.0, LEVEL));
        }
    }
    for face in [0, 2] {
        assert!(inside.iter().filter(|c| c.face == face).count() > 20);
    }
    let missing: Vec<String> = inside.iter().filter(|c| !made.get(c).is_some_and(|b| b.land.len() == 1)).map(|c| c.token()).collect();
    assert!(missing.is_empty(), "{} of {} bricks: {missing:?}", missing.len(), inside.len());
}

#[test]
fn a_route_is_lines_and_no_area() {
    let c: Vec<(f64, f64)> = [(0.2, 0.2), (0.8, 0.2), (0.8, 0.8), (0.2, 0.2)].iter().map(|p| at(cell(0, 0), p.0, p.1)).collect();
    let g: Vec<String> = c.iter().map(|p| format!("{{\"lat\":{:.7},\"lon\":{:.7}}}", p.0, p.1)).collect();
    let of = |kind: &str| {
        let member = format!("{{\"type\":\"way\",\"ref\":1,\"role\":\"\",\"geometry\":[{}]}}", g.join(","));
        baked(&[format!("{{\"type\":\"relation\",\"id\":9,\"tags\":{{\"type\":\"{kind}\",\"natural\":\"wood\"}},\"members\":[{member}]}}")])
    };
    assert_eq!(of("multipolygon")[&cell(0, 0)].land.len(), 1);
    assert!(of("route").values().all(|b| b.land.is_empty()));
}

fn long(p: &[[i32; 2]]) -> f64 {
    p.windows(2).map(|w| step(w[0], w[1]) as f64 * 0.001).sum()
}

/// The parts of one line in its order: each begins where the last one ends, and both call that a
/// cut. How many lines they make whole.
fn whole<'a, T: 'a>(parts: impl Iterator<Item = &'a T>, of: impl Fn(&T) -> (u64, [bool; 2], &[[i32; 2]])) -> usize {
    let mut by: BTreeMap<u64, Vec<&T>> = BTreeMap::new();
    parts.for_each(|p| by.entry(of(p).0).or_default().push(p));
    let mut n = 0;
    for (id, v) in by {
        let mut ends: BTreeMap<[i32; 2], [i32; 2]> = BTreeMap::new();
        for (_, cut, pts) in v.iter().map(|p| of(p)) {
            if cut[0] {
                ends.entry(pts[0]).or_default()[0] += 1;
            }
            if cut[1] {
                ends.entry(pts[pts.len() - 1]).or_default()[1] += 1;
            }
        }
        assert!(ends.values().all(|e| e[0] == e[1]), "{id}: a cut with one side, {ends:?}");
        n += usize::from(!ends.is_empty());
    }
    n
}

#[test]
fn everything_is_there_once_and_its_parts_meet() {
    let s = sources(&[&coast()]);
    let made = bricks(&compile(&s, &[]).unwrap());
    let map = s.map().unwrap().0;
    // (the coast lies in one level-5 cell)
    let home = cell(0, 0).parent(LIST_LEVEL);
    let f = frame_of(home);
    let mine: Vec<(&Cell, &Brick)> = made.iter().filter(|m| m.0.parent(LIST_LEVEL) == home).collect();
    let all = map.near(home, &f);
    let holds = |c: &Cell, p: &[i32; 2]| f.cell(p[0] as f64 / 100.0, p[1] as f64 / 100.0, LEVEL) == *c;
    // Small shapes: each in the brick whose cell holds its point.
    let mut houses: Vec<u64> = Vec::new();
    for (c, b) in &mine {
        houses.extend(b.houses.iter().map(|h| h.id));
        assert!(b.houses.iter().all(|h| holds(c, &middle(&h.pts))) && b.things.iter().all(|t| holds(c, &t.at)));
        assert!(b.land.iter().filter(|l| l.kind == land::SQUARE).all(|l| holds(c, &middle(&l.rings.concat()))));
    }
    houses.sort_unstable();
    let mut want: Vec<u64> = all.iter().filter_map(crate::land::house_of).filter(|h| f.cell(middle(&h.pts)[0] as f64 / 100.0, middle(&h.pts)[1] as f64 / 100.0, LIST_LEVEL) == home).map(|h| h.id).collect();
    want.sort_unstable();
    assert!(houses == want && want.len() > 5000, "{} houses, {} in the map", houses.len(), want.len());
    // Lines.
    let mut n = 0;
    let line = |l: &Line| (l.id, l.cut, l.pts.as_slice().to_vec());
    for (what, of) in [("barriers", (|b| &b.barriers) as fn(&Brick) -> &Vec<Line>), ("lines", |b| &b.lines), ("paths", |b| &b.paths)] {
        let parts: Vec<_> = mine.iter().flat_map(|m| of(m.1)).map(line).collect();
        let cut = whole(parts.iter(), |l| (l.0, l.1, &l.2));
        println!("{what}: {cut} cut");
        n += cut;
    }
    assert!(n > 20);
    // Roads: every point of the map in one brick, with its number and its length along the road.
    let mut roads: BTreeMap<u32, Vec<(&Brick, &Road)>> = BTreeMap::new();
    mine.iter().flat_map(|m| m.1.roads.iter().map(move |r| (m.1, r))).for_each(|r| roads.entry(r.1.key).or_default().push(r));
    assert!(whole(roads.values().flatten(), |r| (r.1.key as u64, r.1.cut, &r.1.pts)) > 50);
    for v in roads.values_mut() {
        v.sort_by_key(|r| (r.1.first, r.1.start, r.1.own()));
        let (mut n, mut at, mut last) = (0, 0, None);
        for (b, r) in v.iter().filter(|r| r.1.own() > 0) {
            assert_eq!(r.first, n, "a point left out or there twice");
            let own = &r.pts[usize::from(r.cut[0])..][..r.own()];
            for (k, p) in own.iter().enumerate() {
                at += last.map_or(0, |l| step(l, *p));
                last = Some(*p);
                assert!(k > 0 || r.start == at);
            }
            n += own.len() as u32;
            assert!(r.ways.iter().all(|w| w.from < n && w.id > 0) && r.ways[0].from <= r.first && (r.ways[0].tags.get(key::NAME).is_none() || !b.text(&r.ways[0].tags, key::NAME).is_empty()));
        }
        assert_eq!((n, at), (v[0].1.count, v[0].1.length));
    }
}

#[test]
fn an_area_is_cut_at_the_bricks_sides() {
    let c = cell(0, 0);
    let ring = [at(cell(-1, -1), 0.5, 0.5), at(cell(1, -1), 0.5, 0.5), at(cell(1, 1), 0.5, 0.5), at(cell(-1, 1), 0.5, 0.5), at(cell(-1, -1), 0.5, 0.5)];
    let made = bricks(&compile(&sources(&[&[map_file("osm.json", "", &[way(3, ("natural", "wood"), &ring)])]]), &[]).unwrap());
    assert_eq!(made.len(), 9);
    let f = frame_of(c);
    let area = |r: &[[f64; 2]]| crate::line::area(r).abs();
    let of = |b: &Brick| b.land[0].rings[0].iter().map(|p| p.map(|v| v as f64 / 100.0)).collect::<Vec<[f64; 2]>>();
    // The middle one is the brick's own cell, and all nine are the wood.
    assert!((area(&of(&made[&c])) - area(&f.corners(c))).abs() < 200.0);
    let whole: Vec<[f64; 2]> = ring[..4].iter().map(|p| f.local_of(m7_cells::s2cell::xyz_of_latlon(p.0, p.1))).collect();
    assert!((made.values().map(|b| area(&of(b))).sum::<f64>() - area(&whole)).abs() < 800.0);
}

#[test]
fn a_bridge_is_cut_like_any_road() {
    // (a bridge from the middle of one brick over the next to the middle of the third)
    let (a, z) = (at(cell(0, 0), 0.5, 0.5), at(cell(2, 0), 0.5, 0.5));
    let w = format!("{{\"type\":\"way\",\"id\":5,\"tags\":{{\"highway\":\"primary\",\"bridge\":\"yes\"}},\"geometry\":[{{\"lat\":{:.7},\"lon\":{:.7}}},{{\"lat\":{:.7},\"lon\":{:.7}}}]}}", a.0, a.1, z.0, z.1);
    let made = bricks(&compile(&sources(&[&[map_file("osm.json", "", &[w])]]), &[]).unwrap());
    let parts: Vec<&Road> = [2, 1, 0].iter().map(|i| &made[&cell(*i, 0)].roads[0]).collect();
    assert_eq!(parts.iter().map(|r| (r.first, r.own(), r.cut)).collect::<Vec<_>>(), [(0, 1, [false, true]), (1, 0, [true, true]), (1, 1, [true, false])]);
    assert!(parts.windows(2).all(|w| w[0].pts.last() == w[1].pts.first()) && parts.iter().all(|r| r.ways.len() == 1));
    assert_eq!((parts[0].start, parts[2].start), (0, parts[0].length));
}

#[test]
fn the_folder_named_first_has_the_word() {
    let spot = [at(cell(0, 0), 0.4, 0.4), at(cell(0, 0), 0.4, 0.6)];
    let one = |v: &str| vec![map_file("osm.json", "", &[way(5, ("highway", v), &spot)])];
    let (a, b) = (one("primary"), one("residential"));
    let class = |s: Sources| bricks(&compile(&s, &[]).unwrap())[&cell(0, 0)].roads[0].ways[0].kind;
    assert_eq!(class(sources(&[&a, &b])), way::PRIMARY);
    assert_eq!(class(sources(&[&b, &a])), way::RESIDENTIAL);
}

#[test]
fn the_lists_and_the_index_name_every_object() {
    let out = folder("lists-out");
    let s = sources(&[&[map_file("osm.json", "", &[way(7, ("highway", "primary"), &[at(cell(0, 0), 0.5, 0.4), at(cell(3, 0), 0.5, 0.6)])])]]);
    write(&s, &[], &out).unwrap();
    let got = files(&out);
    let lists = index_of(&got[&format!("osm/{INDEX}")]).unwrap();
    let mut named: Vec<String> = Vec::new();
    for c in &lists {
        assert_eq!(c.level, LIST_LEVEL);
        named.push(List::path(*c));
        named.extend(List::from_bytes(&got[&List::path(*c)]).unwrap().rows.iter().map(|r| r.path()));
    }
    named.extend([format!("osm/{INDEX}"), format!("osm/LICENCE.txt")]);
    named.sort();
    assert_eq!(named, got.keys().cloned().collect::<Vec<_>>());
    assert_eq!(got[&format!("osm/LICENCE.txt")], LICENCE.as_bytes());
    // A set is written whole, under another name until it is: a run that was cut off is no
    // hindrance, and a folder that has a set is refused.
    let after = folder("lists-after");
    std::fs::create_dir_all(after.join("osm.part/11")).unwrap();
    std::fs::write(after.join("osm.part/11/left.m7z"), "x").unwrap();
    write(&s, &[], &after).unwrap();
    assert_eq!(files(&after), got);
    assert!(write(&s, &[], &out).unwrap_err().contains("osm"));
}

#[test]
fn a_file_of_another_folder_is_no_brick_of_this_one() {
    for kind in [1, 2, 6, 7] {
        assert!(Object::from_bytes(&their_brick(kind)).unwrap_err().contains("unknown kind"));
    }
}

#[test]
fn a_position_finer_than_the_maps_is_refused() {
    let e = "{\"type\":\"way\",\"id\":1,\"geometry\":[{\"lat\":38.00000001,\"lon\":14.0},{\"lat\":38.0,\"lon\":14.0}]}".to_string();
    assert!(sources(&[&[map_file("osm.json", "", &[e])]]).map().unwrap_err().contains("38.00000001"));
}

/// The made-up area (tools/made-up-area): a start is in the far cell with its place, and what its rules give
/// is all that differs.
#[test]
fn a_rule_is_in_the_bricks_and_nothing_else_is_changed_by_it() {
    let map: File = ("map.json".into(), include_bytes!("../../../tools/made-up-area/osm/area/map.json").to_vec());
    let bare = sources(&[&[map]]);
    let plain = compile(&bare, &[]).unwrap();
    let Sources(inputs, ..) = bare;
    let told = Sources(inputs, Edits::of(include_str!("../../../tools/made-up-area/lists/osm-edits.json")).unwrap(), String::new());
    let made = compile(&told, &[]).unwrap();
    assert_eq!(plain.len(), made.len());
    let (mut rows, mut starts) = (Vec::new(), Vec::new());
    for (a, b) in plain.iter().zip(&made) {
        let (a, mut b) = (Brick::read(a).unwrap(), Brick::read(b).unwrap());
        assert!(a.starts.is_empty() && a.houses.iter().all(|h| h.tags.get(key::IN_ROWS).is_none()));
        for (h, was) in b.houses.iter_mut().zip(&a.houses) {
            if h.tags.is(key::IN_ROWS, 1) {
                rows.push(h.id);
                h.tags = was.tags.clone();
            }
        }
        starts.extend(std::mem::take(&mut b.starts).into_iter().map(|s| (b.places[s.place as usize].name.clone(), s.bearing)));
        assert_eq!(a, b);
    }
    rows.sort();
    assert_eq!(rows, [900101, 900102, 900106, 900107, 900108]);
    assert_eq!(starts, [("Borgo Inventato".to_string(), 915)]);
}
