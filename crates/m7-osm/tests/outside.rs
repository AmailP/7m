//! The rule of `osm/`, held from outside: it is made from the map's files and nothing else.

use m7_cells::object::{List, Object, INDEX, LEVEL, LIST_LEVEL, OSM};
use m7_cells::s2cell::{latlon_of_xyz, st_to_uv, uv_xyz, Cell};
use m7_osm::{bricks_of, compile, open, read_brick, write, Element, Features, FILES, LICENCE};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A fresh folder of this test run.
fn folder(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("m7-osm-{}-{name}", std::process::id()));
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

fn map_file(dir: &Path, name: &str, date: &str, elements: &[String]) {
    std::fs::write(dir.join(name), format!("{{\"osm3s\":{{\"timestamp_osm_base\":\"{date}\"}},\"elements\":[{}]}}", elements.join(","))).unwrap();
}

#[test]
fn the_folder_is_the_same_from_the_maps_files_alone() {
    // The coast's data folder as the repository keeps it, with other sources beside the map ...
    let full = folder("sources").join("coast");
    std::fs::create_dir(&full).unwrap();
    let tracked = repo().join("data/tusa-cefalu");
    for f in ["osm.json", "osm_extra.json", "window.json", "ortho.json"] {
        std::fs::copy(tracked.join(f), full.join(f)).unwrap();
    }
    for d in ["dtm", "mase/dtm", "pat", "ortho", "../panorama/copernicus"] {
        std::fs::create_dir_all(full.join(d)).unwrap();
        std::fs::write(full.join(d).join("heights.asc"), "ncols 1\n12.5").unwrap();
    }
    // ... and a folder with the map's files alone.
    let bare = folder("bare");
    for f in FILES.iter().filter(|f| tracked.join(f).exists()) {
        std::fs::copy(tracked.join(f), bare.join(f)).unwrap();
    }
    let (a, b) = (folder("out-full"), folder("out-bare"));
    write(&[&full], &a).unwrap();
    write(&[&bare], &b).unwrap();
    let (a, b) = (files(&a), files(&b));
    assert!(a.len() > 20, "{} files", a.len());
    assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
    for (name, bytes) in &a {
        assert!(name.starts_with("osm/"), "{name}: outside osm/");
        assert!(*bytes == b[name], "{name} differs");
    }
}

#[test]
fn the_crates_depend_on_no_reader_but_the_maps() {
    for c in ["m7-osm", "m7-cells"] {
        assert!(!repo().join("crates").join(c).join("build.rs").exists(), "{c}: a build script can read anything");
    }
    let deps = |c: &str| -> Vec<String> {
        let t = std::fs::read_to_string(repo().join("crates").join(c).join("Cargo.toml")).unwrap();
        let mut out = Vec::new();
        let mut on = false;
        for l in t.lines().map(str::trim) {
            if l.starts_with('[') {
                on = l.contains("dependencies");
                assert!(!l.contains("dependencies."), "{c}: write a dependency in the table, where this test reads it: {l}");
            } else if on && l.contains('=') && !l.starts_with('#') {
                out.push(l.to_string());
            }
        }
        out
    };
    assert_eq!(deps("m7-osm"), ["m7-cells = { path = \"../m7-cells\" }", "serde_json = \"1\""]);
    assert_eq!(deps("m7-cells"), ["miniz_oxide = \"0.8\""]);
}

#[test]
fn one_line_of_the_two_crates_reads_a_file() {
    // What opens or takes in a file, wherever it stands in the two crates' code.
    let mut found = Vec::new();
    for c in ["m7-osm", "m7-cells"] {
        for (name, b) in files(&repo().join("crates").join(c).join("src")) {
            for l in String::from_utf8(b).unwrap().lines().map(str::trim).filter(|l| !l.starts_with("//")) {
                if ["include_", "include!", "read(", "read_to", "read_dir", "File::", "OpenOptions", "#[path", "env!", "env::var"].iter().any(|w| l.contains(w)) {
                    found.push(format!("{c}/{name}: {l}"));
                }
            }
        }
    }
    assert_eq!(found.len(), 3, "{found:#?}");
    assert!(found[0].contains("LICENCE-osm.txt"), "{}", found[0]);
    assert!(found[1].contains("std::fs::read(&p)"), "{}", found[1]);
    assert!(found[2].contains("s2_reference.txt"), "{}", found[2]);
}

#[test]
fn no_other_crate_makes_objects_of_the_map() {
    for c in std::fs::read_dir(repo().join("crates")).unwrap().map(|c| c.unwrap().path()) {
        let name = c.file_name().unwrap().to_string_lossy().to_string();
        if !c.join("src").exists() || name == "m7-osm" || name == "m7-cells" {
            continue;
        }
        for (f, b) in files(&c.join("src")) {
            assert!(!String::from_utf8_lossy(&b).contains("Kind::Map"), "{name}/src/{f}: the map's objects are written by m7-osm");
        }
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
    let dir = repo().join("data/tusa-cefalu");
    let map = open(&[&dir]).unwrap();
    assert!(map.elements.len() > 9000, "{}", map.elements.len());
    let objects = compile(&[&dir]).unwrap();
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
    let map = open(&[&dir]).unwrap();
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
    let dir = folder("line");
    map_file(&dir, "osm.json", "2026-01-01T00:00:00Z", &[way(7, ("highway", "primary"), &[at(cell(0, 0), 0.5, 0.4), at(cell(3, 0), 0.5, 0.6)])]);
    let map = open(&[&dir]).unwrap();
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
    let dir = folder("area");
    map_file(&dir, "osm.json", "2026-01-01T00:00:00Z", &[way(8, ("natural", "wood"), &ring(cell(0, 0), cell(4, 4), 0.5))]);
    let map = open(&[&dir]).unwrap();
    assert_eq!(bricks_of(&map.elements[0]).into_iter().collect::<Vec<_>>(), all(0..5, None));
    // A lake of the same outline with an island that takes the brick in its middle whole.
    let line = |role: &str, p: &[(f64, f64)]| {
        let g: Vec<String> = p.iter().map(|p| format!("{{\"lat\":{:.7},\"lon\":{:.7}}}", p.0, p.1)).collect();
        format!("{{\"type\":\"way\",\"ref\":1,\"role\":\"{role}\",\"geometry\":[{}]}}", g.join(","))
    };
    let around = [at(cell(1, 1), 0.9, 0.9), at(cell(3, 1), 0.1, 0.9), at(cell(3, 3), 0.1, 0.1), at(cell(1, 3), 0.9, 0.1), at(cell(1, 1), 0.9, 0.9)];
    let lake = ring(cell(0, 0), cell(4, 4), 0.5);
    let rel = format!("{{\"type\":\"relation\",\"id\":9,\"tags\":{{\"natural\":\"water\"}},\"members\":[{},{},{}]}}", line("outer", &lake[..3]), line("outer", &lake[2..]), line("inner", &around));
    map_file(&dir, "osm.json", "2026-01-01T00:00:00Z", &[]);
    map_file(&dir, "osm_water.json", "2026-01-01T00:00:00Z", &[rel]);
    let map = open(&[&dir]).unwrap();
    assert!(map.elements[0].water && map.elements[0].lines.len() == 3);
    assert_eq!(bricks_of(&map.elements[0]).into_iter().collect::<Vec<_>>(), all(0..5, Some(cell(2, 2))));
    // With its island alone it has no inside.
    let rel = format!("{{\"type\":\"relation\",\"id\":9,\"tags\":{{\"natural\":\"water\"}},\"members\":[{}]}}", line("inner", &lake));
    map_file(&dir, "osm_water.json", "2026-01-01T00:00:00Z", &[rel]);
    let rim: Vec<Cell> = all(0..5, None).into_iter().filter(|c| !(1..4).flat_map(|i| (1..4).map(move |j| (i, j))).any(|(i, j)| *c == cell(i, j))).collect();
    assert_eq!(bricks_of(&open(&[&dir]).unwrap().elements[0]).into_iter().collect::<Vec<_>>(), rim);
    // The same lake with one side of its outline missing has no inside: its lines alone.
    let rel = format!("{{\"type\":\"relation\",\"id\":9,\"tags\":{{\"natural\":\"water\"}},\"members\":[{}]}}", line("outer", &lake[..3]));
    map_file(&dir, "osm_water.json", "2026-01-01T00:00:00Z", &[rel]);
    let mut lines = std::collections::BTreeSet::new();
    for n in 0..5 {
        lines.extend([cell(n, 0), cell(4, n)]);
    }
    assert_eq!(bricks_of(&open(&[&dir]).unwrap().elements[0]), lines);
}

#[test]
fn an_area_over_two_faces_of_the_cube_is_whole() {
    // A wood across the border of faces 0 and 2, which crosses the Po valley.
    let (s, w, n, e) = (44.2, 11.0, 44.7, 11.6);
    let dir = folder("faces");
    map_file(&dir, "osm.json", "", &[way(8, ("natural", "wood"), &[(s, w), (s, e), (n, e), (n, w), (s, w)])]);
    let got = bricks_of(&open(&[&dir]).unwrap().elements[0]);
    // Every brick with a point well inside it is there, on both faces.
    let mut inside = std::collections::BTreeSet::new();
    for a in 1..200 {
        for b in 1..200 {
            inside.insert(Cell::of_xyz(m7_cells::s2cell::xyz_of_latlon(s + 0.02 + (n - s - 0.04) * a as f64 / 200.0, w + 0.02 + (e - w - 0.04) * b as f64 / 200.0), LEVEL));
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
    let dir = folder("route");
    let line = |a: (f64, f64), b: (f64, f64)| format!("{{\"type\":\"way\",\"ref\":1,\"role\":\"\",\"geometry\":[{{\"lat\":{:.7},\"lon\":{:.7}}},{{\"lat\":{:.7},\"lon\":{:.7}}}]}}", a.0, a.1, b.0, b.1);
    let (l, r) = (line(at(cell(0, 0), 0.5, 0.1), at(cell(0, 0), 0.5, 0.9)), line(at(cell(2, 0), 0.5, 0.1), at(cell(2, 0), 0.5, 0.9)));
    map_file(&dir, "osm.json", "", &[format!("{{\"type\":\"relation\",\"id\":9,\"tags\":{{\"type\":\"route\"}},\"members\":[{l},{r}]}}")]);
    let got = bricks_of(&open(&[&dir]).unwrap().elements[0]);
    assert_eq!(got.into_iter().collect::<Vec<_>>(), [cell(0, 0), cell(2, 0)]);
}

#[test]
fn a_brick_is_the_same_whatever_else_is_baked() {
    let road = |id, i| way(id, ("highway", "service"), &[at(cell(i, 0), 0.2, 0.2), at(cell(i, 0), 0.8, 0.8)]);
    let (one, two) = (folder("alone"), folder("beside"));
    map_file(&one, "osm.json", "2026-01-01T00:00:00Z", &[road(1, 0)]);
    map_file(&two, "osm.json", "2026-01-01T00:00:00Z", &[road(2, 5), road(1, 0)]);
    let of = |d: &Path| compile(&[d]).unwrap().into_iter().find(|o| o.cell == cell(0, 0)).unwrap().to_bytes();
    assert_eq!(of(&one), of(&two));
}

#[test]
fn the_folder_named_first_has_the_word() {
    let road = |name: &str| way(1, ("name", name), &[at(cell(0, 0), 0.2, 0.2), at(cell(0, 0), 0.8, 0.8)]);
    // Whatever time their files were fetched at: the header's time is the request's.
    for (first, second) in [("2026-01-01T00:00:00Z", "2026-02-01T00:00:00Z"), ("2026-02-01T00:00:00Z", "2026-01-01T00:00:00Z")] {
        let (a, b) = (folder("first"), folder("second"));
        map_file(&a, "osm.json", first, &[road("a")]);
        map_file(&b, "osm.json", second, &[road("b")]);
        let map = open(&[&a, &b]).unwrap();
        assert_eq!(map.elements.len(), 1);
        assert_eq!(map.elements[0].tag("name"), Some("a"));
    }
}

#[test]
fn the_lists_and_the_index_name_every_object() {
    let dir = folder("lists-in");
    let out = folder("lists-out");
    map_file(&dir, "osm.json", "2026-01-01T00:00:00Z", &[way(7, ("highway", "primary"), &[at(cell(0, 0), 0.5, 0.4), at(cell(3, 0), 0.5, 0.6)])]);
    write(&[&dir], &out).unwrap();
    let got = files(&out);
    let lists = m7_cells::object::index_of(&got[&format!("{OSM}/{INDEX}")]).unwrap();
    let mut named: Vec<String> = Vec::new();
    for c in &lists {
        assert_eq!(c.level, LIST_LEVEL);
        named.push(List::path(*c));
        named.extend(List::from_bytes(&got[&List::path(*c)]).unwrap().rows.iter().map(|r| r.path()));
    }
    named.extend([format!("{OSM}/{INDEX}"), format!("{OSM}/LICENCE.txt")]);
    named.sort();
    assert_eq!(named, got.keys().cloned().collect::<Vec<_>>());
    assert_eq!(got[&format!("{OSM}/LICENCE.txt")], LICENCE.as_bytes());
    // A set is written whole, under another name until it is: a run that was cut off is no
    // hindrance, and a folder that has a set is refused.
    let after = folder("lists-after");
    std::fs::create_dir_all(after.join("osm.part/11")).unwrap();
    std::fs::write(after.join("osm.part/11/left.m7z"), "x").unwrap();
    write(&[&dir], &after).unwrap();
    assert_eq!(files(&after), got);
    assert!(write(&[&dir], &out).unwrap_err().contains("osm"));
}

#[test]
fn a_damaged_brick_is_an_error() {
    let dir = folder("damage");
    map_file(&dir, "osm.json", "2026-01-01T00:00:00Z", &[way(7, ("highway", "primary"), &[at(cell(0, 0), 0.5, 0.4), at(cell(0, 0), 0.5, 0.6)])]);
    let whole = compile(&[&dir]).unwrap().remove(0);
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
    let mut other = whole.clone();
    other.kind = m7_cells::object::Kind::Heights;
    assert!(read_brick(&other).is_err());
}

#[test]
fn a_position_finer_than_the_maps_is_refused() {
    let dir = folder("finer");
    std::fs::write(dir.join("osm.json"), "{\"elements\":[{\"type\":\"way\",\"id\":1,\"geometry\":[{\"lat\":38.00000001,\"lon\":14.0},{\"lat\":38.0,\"lon\":14.0}]}]}").unwrap();
    assert!(open(&[&dir]).unwrap_err().contains("38.00000001"));
}
