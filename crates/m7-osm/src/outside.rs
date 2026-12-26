//! The rule of `osm/`, held from outside: it is made from the files of the ODbL Baker's own
//! input folder, which are the map's, and nothing else.

use crate::{compile, write, Sources, FILES, REVIEWED, SOURCES};
use m7_cells::object::{index_of, INDEX, LEVEL, LIST_LEVEL};
use m7_cells::s2cell::{latlon_of_xyz, st_to_uv, uv_xyz, Cell};
use m7_inputs::{sha256, Form, Source, LIST};
use m7_osm_format::{frame_of, key, step, way, Brick, Kind, List, Object, LICENCE, MARGIN};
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
fn every_public_road_of_the_map_is_driven_once() {
    let s = sources(&[&coast()]);
    let map = s.map().unwrap();
    assert!(map.len() > 9000, "{}", map.len());
    let made = bricks(&compile(&s, &[]).unwrap());
    // The metres of road inside the bricks' own cells, against the map's own lines.
    let (mut have, mut want) = (0.0, 0.0);
    for home in map.frames() {
        let f = frame_of(home);
        let length = |p: &[[f64; 2]], c: &dyn Fn(Cell) -> bool| p.windows(2).filter(|w| c(f.cell(w[0][0], w[0][1], LEVEL))).map(|w| crate::line::dist(w[0], w[1])).sum::<f64>();
        for (c, b) in made.iter().filter(|m| m.0.parent(LIST_LEVEL) == home) {
            have += b.roads.iter().map(|r| length(&r.pts.iter().map(|p| p.map(|v| v as f64 / 100.0)).collect::<Vec<_>>(), &|at| at == *c)).sum::<f64>();
        }
        for w in map.near(home, &f).iter().filter(|w| crate::roads::group_of(w).is_some()) {
            want += length(w.way().unwrap(), &|at| at.parent(LIST_LEVEL) == home);
        }
    }
    // (the lanes behind a passage are left out)
    assert!(have > 0.99 * want && have < 1.001 * want, "{have:.0} m of road, {want:.0} m in the map");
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

#[test]
fn two_bricks_have_a_shape_alike() {
    let made = bricks(&compile(&sources(&[&coast()]), &[]).unwrap());
    let (mut houses, mut roads) = (BTreeMap::new(), BTreeMap::new());
    let mut twice = [0, 0];
    for b in made.values() {
        for h in &b.houses {
            // (two level-5 cells have a frame each)
            twice[0] += usize::from(houses.insert(h.id, h.clone()).is_some_and(|o| o == *h));
        }
        for r in &b.roads {
            let mut at = r.start;
            for (k, p) in r.pts.iter().enumerate() {
                at += if k > 0 { step(r.pts[k - 1], *p) } else { 0 };
                let n = r.first + k as u32;
                let way = r.ways.iter().rev().find(|w| w.from <= n).unwrap();
                // (a text has its number in its own brick)
                let now = (*p, at, r.count, r.length, way.id, way.tags.get(key::WIDTH), b.text(&way.tags, key::NAME).to_string());
                twice[1] += usize::from(roads.insert((r.key, n), now.clone()).is_some_and(|o| {
                    assert!(o == now || way.from == n || n + 1 == r.first + r.pts.len() as u32, "road {} point {n}", now.6);
                    true
                }));
            }
        }
    }
    assert!(twice[0] > 5 && twice[1] > 200, "{twice:?}");
}

#[test]
fn an_area_lies_in_the_bricks_it_covers_whole() {
    let c = cell(0, 0);
    let ring = [at(cell(-1, -1), 0.5, 0.5), at(cell(1, -1), 0.5, 0.5), at(cell(1, 1), 0.5, 0.5), at(cell(-1, 1), 0.5, 0.5), at(cell(-1, -1), 0.5, 0.5)];
    let made = bricks(&compile(&sources(&[&[map_file("osm.json", "", &[way(3, ("natural", "wood"), &ring)])]]), &[]).unwrap());
    assert_eq!(made.len(), 9);
    let f = frame_of(c);
    let b = f.bbox(c);
    let ring: Vec<[f64; 2]> = made[&c].land[0].rings[0].iter().map(|p| p.map(|v| v as f64 / 100.0)).collect();
    for p in [[b[0], b[2]], [b[1], b[3]], [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])]] {
        assert!(crate::line::inside(&ring, p));
    }
    // (cut off a little outside, not at the wood's own edge kilometres on)
    assert!(ring.iter().all(|p| p[0] > b[0] - MARGIN - 0.1 && p[1] < b[3] + MARGIN + 0.1));
}

#[test]
fn a_bridge_is_there_from_end_to_end() {
    // (a bridge from the middle of one brick to the middle of the next)
    let (a, z) = (at(cell(0, 0), 0.5, 0.5), at(cell(1, 0), 0.5, 0.5));
    let w = format!("{{\"type\":\"way\",\"id\":5,\"tags\":{{\"highway\":\"primary\",\"bridge\":\"yes\"}},\"geometry\":[{{\"lat\":{:.7},\"lon\":{:.7}}},{{\"lat\":{:.7},\"lon\":{:.7}}}]}}", a.0, a.1, z.0, z.1);
    let made = bricks(&compile(&sources(&[&[map_file("osm.json", "", &[w])]]), &[]).unwrap());
    assert_eq!(made.len(), 2);
    for b in made.values() {
        assert_eq!((b.roads.len(), b.roads[0].first, b.roads[0].pts.len()), (1, 0, b.roads[0].count as usize));
    }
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
