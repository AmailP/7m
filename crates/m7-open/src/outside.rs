//! The rule of `open/`, held from outside: it is made from elevation files and nothing
//! else, and says what they say. A made-up slope by the coast at 38.03 N, 14.13 E.

use crate::tiff::tests::geotiff;
use crate::{compile, geo, write, LICENCE};
use m7_cells::ground::{frame_of, Far, Ground, FAR_LEVEL, FAR_NODE, NODE};
use m7_cells::object::{index_of, Kind, List, Object, INDEX, LEVEL};
use m7_cells::s2cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const ZONE: u32 = 33;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn folder(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("m7-open-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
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
    geo::latlon_to_utm(38.026, 14.130, ZONE).map(f64::round)
}

/// A data folder `at/scene`, `side` metres of terrain from the corner moved east by
/// `east`: a 2 m ASCII grid with a hole of 40 m in it, a surface model with one tree 7 m
/// tall, and the coarse model at 100 m everywhere beside them.
fn scene(at: &Path, side: usize, east: f64, plus: f64) -> PathBuf {
    let dir = at.join("scene");
    let [e0, n0] = corner();
    let e0 = e0 + east;
    let n = side / 2;
    for (kind, tree) in [("dtm", false), ("dsm", true)] {
        std::fs::create_dir_all(dir.join(kind)).unwrap();
        let mut t = format!("ncols {n}\nnrows {n}\nxllcorner {e0}\nyllcorner {n0}\ncellsize 2\nNODATA_value -9999\n");
        for r in 0..n {
            for c in 0..n {
                let (e, m) = (2.0 * c as f64 + 1.0, 2.0 * (n - 1 - r) as f64 + 1.0);
                let hole = (200.0..240.0).contains(&e) && (200.0..240.0).contains(&m);
                let near = (e - 101.0).hypot(m - 101.0);
                let h = slope(e + east, m) + plus + if tree { (7.0 - 0.8 * near).max(0.0) } else { 0.0 };
                t += &if hole { "-9999 ".to_string() } else { format!("{h:.3} ") };
            }
            t.push('\n');
        }
        std::fs::write(dir.join(kind).join("a.asc"), t).unwrap();
    }
    let s = side as f64;
    std::fs::write(
        dir.join("window.json"),
        format!(r#"{{"crs":"EPSG:25833","bbox":[{e0},{n0},{},{}],"terrain":{{"cell":2.0,"format":"asc-utm","dtm":"dtm","dsm":"dsm"}},"panorama":"../coarse"}}"#, e0 + s, n0 + s),
    )
    .unwrap();
    // Posts on whole arc seconds from 38.2 N, 13.9 E, 0.3 degree each way (its pixels' corner
    // lies half a pixel out).
    std::fs::create_dir_all(at.join("coarse")).unwrap();
    let (px, m) = (1.0 / 3600.0, 1080);
    let tile = geotiff(m, m, &vec![100.0; m * m], [px, px], [13.9 - 0.5 * px, 38.2 + 0.5 * px]);
    std::fs::write(at.join("coarse/X_N38_00_E014_00_DEM.tif"), tile).unwrap();
    dir
}

fn ground(o: &[Object]) -> Vec<(Cell, Ground)> {
    o.iter().filter(|o| o.kind == Kind::Ground).map(|o| (o.cell, Ground::of(&Object::from_bytes(&o.to_bytes()).unwrap()).unwrap())).collect()
}

#[test]
fn the_folder_is_the_same_from_the_elevation_files_alone() {
    let (full, bare) = (folder("full"), folder("bare"));
    let (a, b) = (scene(&full, 600, 0.0, 0.0), scene(&bare, 600, 0.0, 0.0));
    // Beside the first, the map, photos and entries of ours.
    let tracked = repo().join("data/tusa-cefalu");
    for f in ["osm.json", "osm_extra.json", "ortho.json"] {
        std::fs::copy(tracked.join(f), a.join(f)).unwrap();
    }
    for f in ["ortho/e1.jpg", "dem_2m.tif", "ours.ron"] {
        std::fs::create_dir_all(a.join(f).parent().unwrap()).unwrap();
        std::fs::write(a.join(f), "x").unwrap();
    }
    let (x, y) = (folder("out-full"), folder("out-bare"));
    write(&[&a], &x).unwrap();
    write(&[&b], &y).unwrap();
    let (x, y) = (files(&x), files(&y));
    assert!(x.keys().all(|n| n.starts_with("open/")), "{:?}", x.keys());
    assert_eq!(x.keys().collect::<Vec<_>>(), y.keys().collect::<Vec<_>>());
    assert!(x == y);
    // The lists and the index name every object.
    let mut named = vec![format!("open/{INDEX}"), "open/LICENCE.txt".to_string()];
    for c in index_of(&x[&format!("open/{INDEX}")]).unwrap() {
        named.push(List::path_in("open", c));
        named.extend(List::from_bytes(&x[&List::path_in("open", c)]).unwrap().rows.iter().map(|r| r.path()));
    }
    named.sort();
    assert_eq!(named, x.keys().cloned().collect::<Vec<_>>());
    // A folder that has the set is refused.
    let again = folder("again");
    std::fs::create_dir_all(again.join("open")).unwrap();
    assert!(write(&[&b], &again).unwrap_err().contains("is there already"));
}

#[test]
fn the_heights_are_the_files_and_a_hole_is_a_hole() {
    let dir = scene(&folder("heights"), 600, 0.0, 0.0);
    let all = compile(&[&dir]).unwrap();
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
                let u = geo::latlon_to_utm(ll[0], ll[1], ZONE);
                let (e, m) = (u[0] - e0, u[1] - n0);
                let within = |v: f64, a: f64, b: f64| v > a && v < b;
                if within(e, 4.0, 596.0) && within(m, 4.0, 596.0) {
                    if within(e, 203.0, 237.0) && within(m, 203.0, 237.0) {
                        assert_eq!(g.nodes.get(i, k), None, "a height in the hole at {e:.1}, {m:.1}");
                        holes += 1;
                        // The coarse model's posts stand round it.
                        let (a, b) = ((ll[0] * 3600.0).floor() as i64, (ll[1] * 3600.0).floor() as i64);
                        assert!([(0, 0), (1, 0), (0, 1), (1, 1)].iter().all(|d| g.posts.get(b + d.1, -(a + d.0)) == Some(10_000)));
                    } else if let Some(h) = g.nodes.get(i, k) {
                        // (the mean of the source nodes in the node's square: within 1.42 m)
                        assert!((h as f64 / 100.0 - slope(e, m)).abs() < 0.0584 * 1.42 + 0.01, "{h} at {e:.1}, {m:.1}");
                        n += 1;
                    }
                }
            }
        }
        assert_eq!(g.from, ["Copernicus DEM GLO-30", "LiDAR PAT"]);
    }
    // (600 m by 600 m every 2 m, less the hole; a square now and then holds no source node)
    assert!((84_000..88_500).contains(&n), "{n} nodes");
    assert!((250..330).contains(&holes), "{holes} nodes in the hole");
}

#[test]
fn a_tree_is_one_top() {
    let dir = scene(&folder("tree"), 600, 0.0, 0.0);
    let tops: Vec<_> = ground(&compile(&[&dir]).unwrap()).into_iter().flat_map(|(c, g)| g.tops.into_iter().map(move |t| (c, t))).filter(|t| !t.1.low).collect();
    assert_eq!(tops.len(), 1, "{tops:?}");
    let (c, t) = tops[0];
    let ll = geo::Tangent::of_cell(c.parent(geo::FRAME_LEVEL)).local_to_latlon(t.i as f64 * NODE, t.k as f64 * NODE);
    let u = geo::latlon_to_utm(ll[0], ll[1], ZONE);
    let [e0, n0] = corner();
    assert!((u[0] - e0 - 101.0).hypot(u[1] - n0 - 101.0) < 3.0 && (50..=71).contains(&t.dm), "{t:?} at {u:?}");
}

#[test]
fn the_far_ground_is_there_all_round() {
    let dir = scene(&folder("far"), 600, 0.0, 0.0);
    let all = compile(&[&dir]).unwrap();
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
        assert_eq!(f.from, ["Copernicus DEM GLO-30"]);
        assert!(f.nodes.v.iter().all(|h| [1000, m7_cells::ground::NONE].contains(h)), "{}", c.token());
    }
}

#[test]
fn a_brick_is_the_same_whatever_else_is_baked() {
    // A second folder 20 km to the east shares no brick with the first.
    let (a, b) = (scene(&folder("one"), 400, 0.0, 0.0), scene(&folder("other"), 400, 20_000.0, 0.0));
    let alone = compile(&[&a]).unwrap();
    let beside = compile(&[&b, &a]).unwrap();
    assert!(beside.len() > alone.len());
    for o in &alone {
        assert!(beside.contains(o), "{} {} differs", o.kind.name(), o.cell.token());
    }
}

#[test]
fn the_folder_named_first_has_the_word() {
    // The second lies 200 m further east and says 5 m more.
    let (a, b) = (scene(&folder("first"), 400, 0.0, 0.0), scene(&folder("second"), 400, 200.0, 5.0));
    let one: BTreeMap<Cell, Ground> = ground(&compile(&[&a]).unwrap()).into_iter().collect();
    let two: BTreeMap<Cell, Ground> = ground(&compile(&[&b]).unwrap()).into_iter().collect();
    let (mut from_a, mut from_b) = (0, 0);
    for (c, g) in ground(&compile(&[&a, &b]).unwrap()) {
        let n = &g.nodes;
        for k in n.k0..n.k0 + n.nk as i64 {
            for i in n.i0..n.i0 + n.ni as i64 {
                let first = one.get(&c).and_then(|g| g.nodes.get(i, k));
                assert_eq!(n.get(i, k), first.or_else(|| two.get(&c).and_then(|g| g.nodes.get(i, k))));
                from_a += first.is_some() as usize;
                from_b += (first.is_none() && n.get(i, k).is_some()) as usize;
            }
        }
    }
    assert!(from_a > 30_000 && from_b > 15_000, "{from_a} {from_b}");
}

#[test]
fn the_crate_depends_on_no_reader_of_the_map() {
    let at = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(!at.join("build.rs").exists(), "a build script can read anything");
    let t = std::fs::read_to_string(at.join("Cargo.toml")).unwrap();
    assert_eq!(t.lines().filter(|l| l.starts_with('[') && l.contains("dependencies")).count(), 1);
    let deps: Vec<&str> = t.split("[dependencies]").nth(1).unwrap().lines().filter(|l| l.contains('=') && !l.starts_with('#')).collect();
    assert_eq!(deps, ["m7-cells = { path = \"../m7-cells\" }", "serde_json = \"1\"", "miniz_oxide = \"0.8\""]);
}

#[test]
fn each_reader_is_named_here() {
    // The licence, the window, and one file of code for each kind of elevation file; the code
    // before each file's tests.
    let mut found = Vec::new();
    for (name, b) in files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src")) {
        let t = String::from_utf8(b).unwrap();
        assert!(!["osm", "ortho.", "ortho/", "dem_2m"].iter().any(|w| t.contains(w)) || name == "outside.rs", "{name} names another source's file");
        for l in t.split("#[cfg(test)]\nmod tests").next().unwrap().lines().map(str::trim).filter(|l| !l.starts_with("//")) {
            if name != "outside.rs" && ["include_", "include!", "fs::read(", "read_to", "File::", "OpenOptions", "#[path", "env!", "env::var"].iter().any(|w| l.contains(w)) {
                found.push(format!("{name}: {l}"));
            }
        }
    }
    let mut by: Vec<&str> = found.iter().map(|f| f.split(':').next().unwrap()).collect();
    by.dedup();
    assert_eq!(by, ["ascgrid.rs", "copernicus.rs", "lib.rs", "lidar.rs", "mosaic.rs", "utmdem.rs"], "{found:#?}");
    assert!(found.iter().filter(|f| f.starts_with("lib.rs")).all(|f| f.contains("LICENCE-open.txt")));
}

#[test]
fn no_other_crate_makes_objects_of_the_ground() {
    for c in std::fs::read_dir(repo().join("crates")).unwrap().map(|c| c.unwrap().path()) {
        let name = c.file_name().unwrap().to_string_lossy().to_string();
        if !c.join("src").exists() || name == "m7-open" || name == "m7-cells" {
            continue;
        }
        for (f, b) in files(&c.join("src")) {
            let t = String::from_utf8_lossy(&b);
            // (the picture objects have a kind Far of their own)
            assert!(!t.contains("Kind::Ground") && !t.contains("ground::Far"), "{name}/src/{f}: the ground's objects are written by m7-open");
        }
    }
}

#[test]
fn the_licence_names_every_source_and_not_the_map() {
    for s in ["Piano Straordinario di Telerilevamento", "LiDAR PAT", "TINITALY 1.1", super::COARSE] {
        assert!(LICENCE.contains(&format!("- {s}")), "{s}");
    }
    for other in ["OpenStreetMap", "ODbL", "Regione", "AGEA", "photo"] {
        assert!(!LICENCE.contains(other), "the text of open/ names {other}");
    }
}
