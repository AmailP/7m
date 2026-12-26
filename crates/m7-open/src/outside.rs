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
/// tall, and the coarse model beside them, a slope of its own ([`coarse`]).
fn scene(at: &Path, side: usize, east: f64, plus: f64) -> PathBuf {
    scene_of(at, side, east, plus, &|e, m| (7.0 - 0.8 * (e - 101.0).hypot(m - 101.0)).max(0.0))
}

/// The same with this height over the ground at a position from the corner.
fn scene_of(at: &Path, side: usize, east: f64, plus: f64, over: &dyn Fn(f64, f64) -> f64) -> PathBuf {
    let dir = at.join("scene");
    let [e0, n0] = corner();
    let e0 = e0 + east;
    let n = side / 2;
    for (kind, first) in [("dtm", false), ("dsm", true)] {
        std::fs::create_dir_all(dir.join(kind)).unwrap();
        let mut t = format!("ncols {n}\nnrows {n}\nxllcorner {e0}\nyllcorner {n0}\ncellsize 2\nNODATA_value -9999\n");
        for r in 0..n {
            for c in 0..n {
                let (e, m) = (2.0 * c as f64 + 1.0, 2.0 * (n - 1 - r) as f64 + 1.0);
                let hole = (200.0..240.0).contains(&e) && (200.0..240.0).contains(&m);
                let h = slope(e + east, m) + plus + if first { over(e, m) } else { 0.0 };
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
    let post = |n: usize| (38.2 * 3600.0) as i64 - (n / m) as i64;
    let h: Vec<f32> = (0..m * m).map(|n| coarse(post(n), (13.9 * 3600.0) as i64 + (n % m) as i64) as f32 / 100.0).collect();
    let tile = geotiff(m, m, &h, [px, px], [13.9 - 0.5 * px, 38.2 + 0.5 * px]);
    std::fs::write(at.join("coarse/X_N38_00_E014_00_DEM.tif"), tile).unwrap();
    dir
}

fn made(folders: &[&Path]) -> Vec<Object> {
    compile(folders).unwrap().objects
}

/// The coarse model's height [cm] at its post `a` arc seconds north and `b` east.
fn coarse(a: i64, b: i64) -> i32 {
    (100 * (a - 38 * 3600) - 37 * (b - 14 * 3600)) as i32 + 500_000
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
                let u = geo::latlon_to_utm(ll[0], ll[1], ZONE);
                let (e, m) = (u[0] - e0, u[1] - n0);
                let within = |v: f64, a: f64, b: f64| v > a && v < b;
                if within(e, 4.0, 596.0) && within(m, 4.0, 596.0) {
                    if within(e, 203.0, 237.0) && within(m, 203.0, 237.0) {
                        assert_eq!(g.nodes.get(i, k), None, "a height in the hole at {e:.1}, {m:.1}");
                        holes += 1;
                        // The coarse model's posts stand round it.
                        let (a, b) = ((ll[0] * 3600.0).floor() as i64, (ll[1] * 3600.0).floor() as i64);
                        assert!([(0, 0), (1, 0), (0, 1), (1, 1)].iter().all(|d| g.posts.get(b + d.1, -(a + d.0)) == Some(coarse(a + d.0, b + d.1))));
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
    let tops: Vec<_> = ground(&made(&[&dir])).into_iter().flat_map(|(c, g)| g.tops.into_iter().map(move |t| (c, t))).filter(|t| !t.1.low).collect();
    assert_eq!(tops.len(), 1, "{tops:?}");
    let (c, t) = tops[0];
    let ll = geo::Tangent::of_cell(c.parent(geo::FRAME_LEVEL)).local_to_latlon(t.i as f64 * NODE, t.k as f64 * NODE);
    let u = geo::latlon_to_utm(ll[0], ll[1], ZONE);
    let [e0, n0] = corner();
    assert!((u[0] - e0 - 101.0).hypot(u[1] - n0 - 101.0) < 3.0 && (50..=71).contains(&t.dm), "{t:?} at {u:?}");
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
    let dir = scene_of(&folder("deck"), 600, 0.0, 0.0, &over);
    let [e0, n0] = corner();
    let mut n = 0;
    for (c, g) in ground(&made(&[&dir])) {
        let t = geo::Tangent::of_cell(c.parent(geo::FRAME_LEVEL));
        let f = &g.flat;
        for k in f.k0..f.k0 + f.nk as i64 {
            for i in f.i0..f.i0 + f.ni as i64 {
                let ll = t.local_to_latlon(i as f64 * NODE, k as f64 * NODE);
                let u = geo::latlon_to_utm(ll[0], ll[1], ZONE);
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
fn beside(n: &m7_cells::ground::Nodes, m: usize) -> bool {
    let (i, k) = (n.i0 + (m % n.ni) as i64, n.k0 + (m / n.ni) as i64);
    (-2..=2).any(|a| (-2..=2).any(|b| n.get(i + a, k + b).is_none()))
}

#[test]
fn the_far_ground_is_there_all_round() {
    let dir = scene(&folder("far"), 600, 0.0, 0.0);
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
        assert_eq!(f.from, ["Copernicus DEM GLO-30"]);
        let n = &f.nodes;
        for (m, h) in n.v.iter().enumerate().filter(|(_, h)| **h != m7_cells::ground::NONE) {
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
    let (a, b) = (scene(&folder("one"), 400, 0.0, 0.0), scene(&folder("other"), 400, 20_000.0, 0.0));
    let alone = made(&[&a]);
    let beside = made(&[&b, &a]);
    assert!(beside.len() > alone.len());
    for o in &alone {
        assert!(beside.contains(o), "{} {} differs", o.kind.name(), o.cell.token());
    }
}

#[test]
fn a_brick_is_the_same_beside_a_folder_near_it() {
    // The second folder lies 6 km to the east: no brick is shared, and the two are read as one
    // ground. The first has growth right up to its edges, and a tree on its last column.
    let tree = |e: f64, m: f64| 9.0 - 1.2 * (e - 399.0).hypot(m - 199.0);
    let bush = |e: f64, m: f64| tree(e, m).max(1.0 + 6.0 * ((e / 2.0) as i64 % 5 == 4 && (m / 2.0) as i64 % 5 == 4) as i32 as f64 + 0.01 * (e + m) / 40.0);
    let (a, b) = (scene_of(&folder("near-one"), 400, 0.0, 0.0, &bush), scene(&folder("near-other"), 400, 6000.0, 0.0));
    assert_eq!(super::groups(&[&a, &b].map(|d| super::Window::read(d).unwrap())).len(), 1);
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
fn the_coarse_model_is_named_where_its_posts_stand() {
    let lidar = || vec!["LiDAR PAT".to_string()];
    assert_eq!(super::with_coarse(lidar(), &Default::default()), lidar());
    let post = m7_cells::ground::Nodes { i0: 0, k0: 0, ni: 1, nk: 1, v: vec![5] };
    assert_eq!(super::with_coarse(lidar(), &post), [super::COARSE, "LiDAR PAT"]);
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
        let named: std::collections::BTreeSet<Cell> = super::cells_meeting(&f, b, LEVEL, 1000.0).into_iter().collect();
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
    let (a, b) = (scene(&folder("outer"), 600, 0.0, 0.0), scene(&folder("inner"), 400, 0.0, 5.0));
    let w = |d: &Path| super::Window::read(d).unwrap();
    let c5 = Cell::of_latlon(38.03, 14.13, geo::FRAME_LEVEL);
    let m = super::joined(&[(&a, &w(&a)), (&b, &w(&b))], c5).unwrap();
    assert_eq!(m.whose.iter().filter(|w| **w == 1).count(), 0);
    let (alone, both) = (made(&[&a]), made(&[&a, &b]));
    assert!(alone == both, "a folder that gives nothing changes a brick");
    // Its tree, 5 m higher up, is not there twice.
    let trees: usize = ground(&both).iter().map(|(_, g)| g.tops.iter().filter(|t| !t.low).count()).sum();
    assert_eq!(trees, 1);
    // No hole, no post of the coarse model and no word of it.
    for (_, g) in ground(&both) {
        assert_eq!(g.from.iter().any(|n| n == super::COARSE), !g.posts.is_empty());
    }
}

#[test]
fn the_national_lidars_tiles_fill_the_other_folders_hole() {
    // Geographic pixels of 2e-5 degree, each a copy of the nearest node of a 2 m UTM grid, as
    // the national lidar's: the same slope 3 m higher, over 1 km round the first folder.
    let a = scene(&folder("with-hole"), 400, 0.0, 0.0);
    let at = folder("national");
    let b = scene(&at, 400, 0.0, 0.0);
    let ([e0, n0], px, m) = (corner(), 2e-5, 700);
    let [south, west] = geo::utm_to_latlon(e0 - 300.0, n0 - 300.0, ZONE);
    let north = south + m as f64 * px;
    let h: Vec<f32> = (0..m * m)
        .map(|n| {
            let u = geo::latlon_to_utm(north - ((n / m) as f64 + 0.5) * px, west + ((n % m) as f64 + 0.5) * px, ZONE);
            let node = |v: f64| ((v - 1.0) / 2.0).round() * 2.0 + 1.0;
            (slope(node(u[0] - e0), node(u[1] - n0)) + 3.0) as f32
        })
        .collect();
    std::fs::write(b.join("dtm/a.tif"), geotiff(m, m, &h, [px, px], [west, north])).unwrap();
    std::fs::remove_dir_all(b.join("dsm")).unwrap();
    let w = std::fs::read_to_string(b.join("window.json")).unwrap();
    std::fs::write(b.join("window.json"), w.replace("asc-utm", "geotiff-geographic")).unwrap();
    let (lidar, national) = ("LiDAR PAT", "Piano Straordinario di Telerilevamento");
    let mut filled = 0;
    for (c, g) in ground(&made(&[&a, &b])) {
        let f = super::frame_of(c.parent(geo::FRAME_LEVEL));
        let n = &g.nodes;
        let (mut first, mut second) = (0, 0);
        for (m, h) in n.v.iter().enumerate().filter(|(_, h)| **h != m7_cells::ground::NONE) {
            let (i, k) = (n.i0 + (m % n.ni) as i64, n.k0 + (m / n.ni) as i64);
            let ll = m7_cells::s2cell::latlon_of_xyz(f.xyz(i as f64 * 2.0, k as f64 * 2.0));
            let u = geo::latlon_to_utm(ll[0], ll[1], ZONE);
            let over = *h as f64 / 100.0 - slope(u[0] - e0, u[1] - n0);
            assert!(over.abs() < 0.2 || (over - 3.0).abs() < 0.2, "{over} m at {i}, {k}");
            let theirs = over > 1.5;
            let hole = (204.0..236.0).contains(&(u[0] - e0)) && (204.0..236.0).contains(&(u[1] - n0));
            assert!(theirs || !hole, "a height in the hole from the folder that has it");
            filled += hole as usize;
            first += !theirs as usize;
            second += theirs as usize;
        }
        // Whoever gave a height is named, and nobody else.
        assert_eq!((g.from.iter().any(|s| s == lidar), g.from.iter().any(|s| s == national)), (first > 0, second > 0), "{:?}", g.from);
    }
    assert!(filled > 200, "{filled} nodes of the hole filled");
}

#[test]
fn folders_apart_are_read_apart() {
    let at = |name: &str, east: f64| super::Window::read(&scene(&folder(name), 400, east, 0.0)).unwrap();
    let w = [at("g0", 0.0), at("g1", 40_000.0), at("g2", 9_000.0), at("g3", 20_000.0), at("g4", 10_000.0)];
    // (0.1 degree is 8.8 km here: 0 and 9,000 are 8,600 m apart)
    assert_eq!(super::groups(&w), [vec![0, 2, 4], vec![1], vec![3]]);
    // The same northwards, where 0.1 degree is 11.1 km, and in either order.
    for (north, apart) in [(11_000.0, false), (-11_000.0, false), (12_000.0, true), (-12_000.0, true)] {
        let mut w = [at("n0", 0.0), at("n1", 0.0)];
        w[1].bbox[1] += north;
        w[1].bbox[3] += north;
        assert_eq!(super::groups(&w).len(), 1 + apart as usize, "{north}");
    }
}

#[test]
fn the_folder_named_first_has_the_word() {
    // The second lies 200 m further east and says 5 m more.
    let (a, b) = (scene(&folder("first"), 400, 0.0, 0.0), scene(&folder("second"), 400, 200.0, 5.0));
    let one: BTreeMap<Cell, Ground> = ground(&made(&[&a])).into_iter().collect();
    let two: BTreeMap<Cell, Ground> = ground(&made(&[&b])).into_iter().collect();
    let (mut from_a, mut from_b) = (0, 0);
    for (c, g) in ground(&made(&[&a, &b])) {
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
