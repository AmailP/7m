//! The rule of `osm/`, held from outside: it is made from the files of the ODbL Baker's own
//! input folder, which are the map's, and nothing else.

use crate::{compile, write, Sources, FILES, REVIEWED, SOURCES};
use m7_cells::object::{index_of, INDEX, LEVEL, LIST_LEVEL};
use m7_cells::s2cell::{latlon_of_xyz, st_to_uv, uv_xyz, xyz_of_latlon, Cell};
use m7_inputs::{sha256, Form, Source, LIST};
use m7_osm_format::{bricks_of, read_brick, Element, Features, List, Object, LICENCE};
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

/// An input folder of these files, by their paths, each under this source on its list; and the list.
fn laid(all: &[File], source: Source) -> (PathBuf, String) {
    let at = folder("in");
    let l: String = all.iter().map(|(p, b)| format!("{p}\t{}\t{}\t{}\t{}\ta test\n", sha256(b), b.len(), source.name, source.licence)).collect();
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
    let (at, l) = laid(&all, SOURCES[0]);
    Sources::held_to(&at, &l).unwrap()
}

/// The map of one region of these files.
fn map_of(files: &[File]) -> Features {
    sources(&[files]).map().unwrap()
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
    let mut tiff = b"II*\0\x08\0\0\0\x03\0".to_vec();
    for (tag, v) in [(258u16, 32u16), (277, 1), (339, 3)] {
        tiff.extend([tag.to_le_bytes(), 3u16.to_le_bytes(), 1u16.to_le_bytes(), [0; 2], v.to_le_bytes(), [0; 2]].concat());
    }
    let ours = "a file compiled by this project";
    let wrong: [(&str, Vec<u8>, &str); 10] = [
        ("a grid of heights", b"ncols 1000\nnrows 1000\n".to_vec(), "an ASCII grid of heights"),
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
            let (at, l) = laid(&all, SOURCES[0]);
            let short = format!("{}\n", l.lines().next().unwrap());
            std::fs::write(at.join(LIST), &short).unwrap();
            let e = Sources::held_to(&at, &short).err().unwrap();
            assert!(e.contains(&format!("{path}: not on the list ({says})")), "{what}: {e}");
            // On the list as the map's, and on the reviewed one.
            std::fs::write(at.join(LIST), &l).unwrap();
            let e = Sources::held_to(&at, &l).err().unwrap();
            assert!(e.contains(&format!("{path}: {says}, where 'OpenStreetMap' gives an extract of the map")), "{what}: {e}");
            assert_eq!(e.matches("\n  ").count(), 1, "{e}");
        }
    }
    // A line that names another source.
    for name in ["LiDAR PAT", "Piano Straordinario di Telerilevamento", "Copernicus DEM GLO-30", "ours"] {
        let (at, l) = laid(&good, Source { name, licence: "CC BY 4.0", form: Form::MapExtract });
        let e = Sources::held_to(&at, &l).err().unwrap();
        assert!(e.contains(&format!("its source is '{name}', which is none of this baker's (OpenStreetMap)")), "{e}");
    }
}

#[test]
fn a_file_of_the_map_the_baker_does_not_know_is_an_error() {
    let odd = map_file("other.json", "", &[]);
    assert!(sources(&[&[map_file("osm.json", "", &[]), odd]]).map().unwrap_err().contains("r0/other.json: a region's files are osm.json"));
    let deep = map_file("deep/osm.json", "", &[]);
    assert!(sources(&[&[deep]]).map().unwrap_err().contains("a region's files are"));
    for (e, says) in [("{\"type\":\"count\",\"id\":0}", "no node, way or relation"), ("{\"type\":\"node\",\"lat\":38.0,\"lon\":14.0}", "without its number")] {
        assert!(sources(&[&[map_file("osm.json", "", &[e.to_string()])]]).map().unwrap_err().contains(says));
    }
}

#[test]
fn the_reviewed_list_is_the_maps() {
    let rows: Vec<Vec<&str>> = REVIEWED.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect()).collect();
    assert!(!rows.is_empty());
    for r in rows {
        assert!(r.len() == 6 && r[3] == "OpenStreetMap" && r[4] == "ODbL 1.0" && FILES.contains(&r[0].split('/').nth(1).unwrap()), "{r:?}");
    }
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
    for other in ["CC BY", "lidar", "Copernicus", "TINITALY", "Regione", "AGEA", "Trento", "photo", "elevation"] {
        assert!(!LICENCE.contains(other), "the text of osm/ names {other}");
    }
    let sites: Vec<&str> = LICENCE.split("https://").skip(1).map(|s| s.split('/').next().unwrap()).collect();
    assert_eq!(sites, ["github.com", "www.openstreetmap.org", "opendatacommons.org"]);
}

#[test]
fn the_bricks_read_back_as_the_map() {
    let s = sources(&[&coast()]);
    let map = s.map().unwrap();
    assert!(map.elements.len() > 9000, "{}", map.elements.len());
    let objects = compile(&s, &[]).unwrap();
    let mut back: Vec<Element> = Vec::new();
    for o in &objects {
        let o = Object::from_bytes(&o.to_bytes()).unwrap();
        assert_eq!(o.cell.level, LEVEL);
        back.extend(read_brick(&o).unwrap());
    }
    assert_eq!(Features::of(back), map);
}

#[test]
fn a_position_reads_back_to_the_last_bit() {
    let dir = repo().join("data/tusa-cefalu");
    let map = map_of(&coast());
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("osm.json")).unwrap()).unwrap();
    let mut n = 0;
    for e in v["elements"].as_array().unwrap() {
        let id = e["id"].as_u64().unwrap();
        let w = map.elements.iter().find(|w| w.id == id && !w.water).unwrap();
        for (q, p) in e["geometry"].as_array().unwrap().iter().zip(&w.lines[0].pts) {
            assert_eq!([q["lat"].as_f64().unwrap().to_bits(), q["lon"].as_f64().unwrap().to_bits()], p.latlon().map(f64::to_bits));
            n += 1;
        }
        if n > 20_000 {
            break;
        }
    }
    assert!(n > 20_000);
}

#[test]
fn a_line_is_in_every_brick_it_crosses() {
    // Two points, three bricks apart: the ones between hold no point of it.
    let map = map_of(&[map_file("osm.json", "2026-01-01T00:00:00Z", &[way(7, ("highway", "primary"), &[at(cell(0, 0), 0.5, 0.4), at(cell(3, 0), 0.5, 0.6)])])]);
    let got: Vec<Cell> = bricks_of(&map.elements[0]).into_iter().collect();
    assert_eq!(got, [cell(0, 0), cell(1, 0), cell(2, 0), cell(3, 0)]);
}

#[test]
fn an_area_is_in_the_bricks_it_covers_whole() {
    let ring = |a: Cell, b: Cell, s: f64| [at(a, s, s), at(Cell { j: a.j, ..b }, 1.0 - s, s), at(b, 1.0 - s, 1.0 - s), at(Cell { i: a.i, ..b }, s, 1.0 - s), at(a, s, s)];
    let all = |i: std::ops::Range<i64>, but: Option<Cell>| -> Vec<Cell> {
        let mut v: Vec<Cell> = i.clone().flat_map(|a| i.clone().map(move |b| cell(a, b))).filter(|c| Some(*c) != but).collect();
        v.sort();
        v
    };
    // A wood over five bricks by five, its edge in the outer ones.
    let map = map_of(&[map_file("osm.json", "2026-01-01T00:00:00Z", &[way(8, ("natural", "wood"), &ring(cell(0, 0), cell(4, 4), 0.5))])]);
    assert_eq!(bricks_of(&map.elements[0]).into_iter().collect::<Vec<_>>(), all(0..5, None));
    // A lake of the same outline with an island that takes the brick in its middle whole.
    let line = |role: &str, p: &[(f64, f64)]| {
        let g: Vec<String> = p.iter().map(|p| format!("{{\"lat\":{:.7},\"lon\":{:.7}}}", p.0, p.1)).collect();
        format!("{{\"type\":\"way\",\"ref\":1,\"role\":\"{role}\",\"geometry\":[{}]}}", g.join(","))
    };
    let around = [at(cell(1, 1), 0.9, 0.9), at(cell(3, 1), 0.1, 0.9), at(cell(3, 3), 0.1, 0.1), at(cell(1, 3), 0.9, 0.1), at(cell(1, 1), 0.9, 0.9)];
    let lake = ring(cell(0, 0), cell(4, 4), 0.5);
    let rel = format!("{{\"type\":\"relation\",\"id\":9,\"tags\":{{\"natural\":\"water\"}},\"members\":[{},{},{}]}}", line("outer", &lake[..3]), line("outer", &lake[2..]), line("inner", &around));
    let lakes = |rel: String| map_of(&[map_file("osm.json", "", &[]), map_file("osm_water.json", "", &[rel])]);
    let map = lakes(rel);
    assert!(map.elements[0].water && map.elements[0].lines.len() == 3);
    assert_eq!(bricks_of(&map.elements[0]).into_iter().collect::<Vec<_>>(), all(0..5, Some(cell(2, 2))));
    // With its island alone it has no inside.
    let rel = format!("{{\"type\":\"relation\",\"id\":9,\"tags\":{{\"natural\":\"water\"}},\"members\":[{}]}}", line("inner", &lake));
    let rim: Vec<Cell> = all(0..5, None).into_iter().filter(|c| !(1..4).flat_map(|i| (1..4).map(move |j| (i, j))).any(|(i, j)| *c == cell(i, j))).collect();
    assert_eq!(bricks_of(&lakes(rel).elements[0]).into_iter().collect::<Vec<_>>(), rim);
    // The same lake with one side of its outline missing has no inside: its lines alone.
    let rel = format!("{{\"type\":\"relation\",\"id\":9,\"tags\":{{\"natural\":\"water\"}},\"members\":[{}]}}", line("outer", &lake[..3]));
    let mut lines = std::collections::BTreeSet::new();
    for n in 0..5 {
        lines.extend([cell(n, 0), cell(4, n)]);
    }
    assert_eq!(bricks_of(&lakes(rel).elements[0]), lines);
}

#[test]
fn an_area_over_two_faces_of_the_cube_is_whole() {
    // A wood across the border of faces 0 and 2, which crosses the Po valley.
    let (s, w, n, e) = (44.2, 11.0, 44.7, 11.6);
    let got = bricks_of(&map_of(&[map_file("osm.json", "", &[way(8, ("natural", "wood"), &[(s, w), (s, e), (n, e), (n, w), (s, w)])])]).elements[0]);
    // Every brick with a point well inside it is there, on both faces.
    let mut inside = std::collections::BTreeSet::new();
    for a in 1..200 {
        for b in 1..200 {
            inside.insert(Cell::of_xyz(xyz_of_latlon(s + 0.02 + (n - s - 0.04) * a as f64 / 200.0, w + 0.02 + (e - w - 0.04) * b as f64 / 200.0), LEVEL));
        }
    }
    for face in [0, 2] {
        assert!(inside.iter().filter(|c| c.face == face).count() > 20);
    }
    let missing: Vec<&Cell> = inside.difference(&got).collect();
    assert!(missing.is_empty(), "{} of {} bricks missing", missing.len(), inside.len());
    assert!(got.len() < inside.len() * 2, "{} bricks for {}", got.len(), inside.len());
}

#[test]
fn a_route_is_lines_and_no_area() {
    let line = |a: (f64, f64), b: (f64, f64)| format!("{{\"type\":\"way\",\"ref\":1,\"role\":\"\",\"geometry\":[{{\"lat\":{:.7},\"lon\":{:.7}}},{{\"lat\":{:.7},\"lon\":{:.7}}}]}}", a.0, a.1, b.0, b.1);
    let (l, r) = (line(at(cell(0, 0), 0.5, 0.1), at(cell(0, 0), 0.5, 0.9)), line(at(cell(2, 0), 0.5, 0.1), at(cell(2, 0), 0.5, 0.9)));
    let got = bricks_of(&map_of(&[map_file("osm.json", "", &[format!("{{\"type\":\"relation\",\"id\":9,\"tags\":{{\"type\":\"route\"}},\"members\":[{l},{r}]}}")])]).elements[0]);
    assert_eq!(got.into_iter().collect::<Vec<_>>(), [cell(0, 0), cell(2, 0)]);
}

#[test]
fn a_brick_is_the_same_whatever_else_is_baked() {
    let road = |id, i| way(id, ("highway", "service"), &[at(cell(i, 0), 0.2, 0.2), at(cell(i, 0), 0.8, 0.8)]);
    let one = sources(&[&[map_file("osm.json", "", &[road(1, 0)])]]);
    let two = sources(&[&[map_file("osm.json", "", &[road(2, 5), road(1, 0)])]]);
    let of = |s: &Sources, b: &[Cell]| compile(s, b).unwrap().into_iter().find(|o| o.cell == cell(0, 0)).unwrap().to_bytes();
    assert_eq!(of(&one, &[]), of(&two, &[]));
    // Asked for alone, it is there alone and the same.
    assert_eq!(of(&two, &[]), of(&two, &[cell(0, 0)]));
    assert_eq!(compile(&two, &[cell(0, 0), cell(9, 9)]).unwrap().len(), 1);
}

#[test]
fn the_folder_named_first_has_the_word() {
    let road = |name: &str| way(1, ("name", name), &[at(cell(0, 0), 0.2, 0.2), at(cell(0, 0), 0.8, 0.8)]);
    // Whatever time their files were fetched at: the header's time is the request's.
    for (first, second) in [("2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z"), ("2026-02-01T00:00:00Z", "2026-01-01T00:00:00Z")] {
        let map = sources(&[&[map_file("osm.json", first, &[road("a")])], &[map_file("osm.json", second, &[road("b")])]]).map().unwrap();
        assert_eq!(map.elements.len(), 1);
        assert_eq!(map.elements[0].tag("name"), Some("a"));
    }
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
fn a_damaged_brick_is_an_error() {
    let whole = compile(&sources(&[&[map_file("osm.json", "", &[way(7, ("highway", "primary"), &[at(cell(0, 0), 0.5, 0.4), at(cell(0, 0), 0.5, 0.6)])])]]), &[]).unwrap().remove(0);
    assert!(read_brick(&whole).is_ok());
    for s in 0..whole.sections.len() {
        for n in 0..whole.sections[s].1.len() {
            let mut cut = whole.clone();
            cut.sections[s].1.truncate(n);
            assert!(read_brick(&cut).is_err(), "section {s} cut to {n} bytes");
        }
        let mut gone = whole.clone();
        gone.sections.remove(s);
        assert!(read_brick(&gone).is_err(), "section {s} missing");
    }
    // A file of another folder is no brick of this one.
    for kind in [1, 2, 6, 7] {
        assert!(Object::from_bytes(&their_brick(kind)).unwrap_err().contains("unknown kind"));
    }
}

#[test]
fn a_position_finer_than_the_maps_is_refused() {
    let e = "{\"type\":\"way\",\"id\":1,\"geometry\":[{\"lat\":38.00000001,\"lon\":14.0},{\"lat\":38.0,\"lon\":14.0}]}".to_string();
    assert!(sources(&[&[map_file("osm.json", "", &[e])]]).map().unwrap_err().contains("38.00000001"));
}
