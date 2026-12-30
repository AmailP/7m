//! The landmarks of `assets/overrides/`, built by `models/build.sh` and in no program: each file is
//! read from disk by the game's own reader (`landmark_models`), as are the files of their places
//! (`m7_scene::placed`).

use crate::landmark_models::{landmark, Drawn, Landmark, LANDMARKS};
use crate::tree_models::TREES;
use m7_scene::overrides::Part;
use std::path::PathBuf;

/// The folder of what was sized on a survey, and that of our own work.
const OPEN: &str = "assets/overrides/open/models";
const OURS: &str = "assets/overrides/ours/models";

/// How far a corner of a solid shape may stand from the nearest drawn one, seen from above [m].
/// (A choice: the tower's leaning foot is drawn 0.42 m outside its shape's corners.)
const APART: f64 = 0.5;

/// A model of one part.
pub(crate) struct Model {
    pub key: &'static str,
    folder: &'static str,
    part: &'static str,
    /// Its triangles near and from far, and how many shapes a car hits.
    counts: [usize; 3],
}

pub(crate) const MODELS: [Model; 9] = [
    model("tusa-castle", OPEN, "castle", [464, 124, 6]),
    model("selichente-tower", OPEN, "tower", [185, 22, 2]),
    model("lampare-restaurant", OPEN, "restaurant", [359, 88, 6]),
    model("open-canopy", OURS, "canopy", [212, 52, 10]),
    model("table", OURS, "set", [62, 18, 5]),
    model("riverbed-sculpture", OPEN, "slabs", [708, 352, 7]),
    model("selichente-yard", OPEN, "yard", [182, 42, 7]),
    model("club-block", OPEN, "houses", [1092, 71, 7]),
    model("steel-pyramid", OPEN, "pyramid", [37, 3, 5]),
];

const fn model(
    key: &'static str,
    folder: &'static str,
    part: &'static str,
    counts: [usize; 3],
) -> Model {
    Model {
        key,
        folder,
        part,
        counts,
    }
}

impl Model {
    /// Its file, from the repository's root.
    pub(crate) fn path(&self) -> String {
        format!("{}/{}.glb", self.folder, self.key)
    }

    fn read(&self) -> Landmark {
        let path = root().join(self.path());
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        landmark(self.key, &bytes).unwrap_or_else(|e| panic!("{e}"))
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_folders_hold_only_the_declared_files() {
    let mut files = Vec::new();
    for folder in [OPEN, OURS] {
        for entry in std::fs::read_dir(root().join(folder)).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            if name != ".DS_Store" {
                files.push(format!("{folder}/{name}"));
            }
        }
    }
    files.sort_unstable();
    let mut declared: Vec<String> = MODELS.iter().map(|m| m.path()).collect();
    declared.extend(LANDMARKS.map(|key| format!("{OPEN}/{key}.glb")));
    declared.extend(TREES.map(|key| format!("{OURS}/{key}.glb")));
    declared.sort_unstable();
    assert_eq!(files, declared);
}

/// Each is one part that reaches into the ground, with its lighter version and its solid shapes, as
/// many as its README says. A shape's corners stand at the part's own, one shape at least stands in
/// the ground, and none reaches over the part.
#[test]
fn each_model_is_read_as_its_readme_says() {
    for m in &MODELS {
        let read = m.read();
        let [part] = &read.parts[..] else {
            panic!("{}: {} parts", m.key, read.parts.len())
        };
        assert_eq!(part.name, m.part, "{}", m.key);
        let count = |d: &Drawn| d.corners.len() / 3;
        let up = |d: &Drawn| {
            let v = || d.corners.iter().map(|c| f64::from(c[1]));
            [v().fold(f64::NAN, f64::min), v().fold(f64::NAN, f64::max)]
        };
        let light = part.lighter.as_ref().unwrap_or_else(|| panic!("{}", m.key));
        let counts = [count(&part.near), count(light), part.solids.len()];
        assert_eq!(counts, m.counts, "{}", m.key);
        let [low, high] = up(&part.near);
        assert!(low <= -2.0, "{}: its foot at {low}", m.key);
        assert!(part.solids.iter().any(|s| s.foot <= -2.0), "{}", m.key);
        for s in &part.solids {
            assert!(s.top <= high + 0.001, "{}: a shape to {}", m.key, s.top);
            for [e, n] in &s.outline {
                let off = |c: &[f32; 3]| (f64::from(c[0]) - e).hypot(f64::from(c[2]) - n);
                let near = part.near.corners.iter().map(off);
                let near = near.fold(f64::INFINITY, f64::min);
                assert!(near <= APART, "{}: a shape's corner {near} m off", m.key);
            }
        }
    }
}

/// A places' file of `assets/overrides/`.
fn read(file: &str) -> m7_scene::placed::File {
    let path = root().join("assets/overrides").join(file);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
    m7_scene::placed::of(&text).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn places(file: &str) -> Vec<m7_scene::placed::Place> {
    read(file).places
}

/// Every places' file of the repository reads, and what it names is in its own part: the model, each
/// node of it, and the files beside it. No part holds a file that is none of these but its list, and
/// the folder nothing but its parts and its licence (`m7_scene::overrides`). What is drawn on the map,
/// `osm/`, has JSON files, which no places' file names: only position links two parts.
#[test]
fn every_places_file_reads_and_names_what_is_there() {
    let overrides = root().join("assets/overrides");
    // (its parts, its licence and its lists, and no name a part may not hold)
    assert_eq!(
        m7_scene::overrides::faults(&overrides),
        Vec::<String>::new()
    );
    let parts = Part::ALL
        .iter()
        .filter(|p| overrides.join(p.name()).is_dir());
    for part in parts.copied() {
        if part == Part::Osm {
            for file in m7_scene::overrides::walk(&overrides, part).unwrap() {
                assert!(file.path.ends_with(".json"), "osm/{}", file.path);
            }
            continue;
        }
        let part = part.name();
        let folder = overrides.join(part);
        let entries = std::fs::read_dir(&folder).unwrap();
        let names = entries.map(|e| e.unwrap().file_name().into_string().unwrap());
        let (texts, others): (Vec<_>, Vec<_>) = names
            .filter(|n| ![".DS_Store", "models", m7_scene::overrides::LIST].contains(&n.as_str()))
            .partition(|n| n.ends_with(".ron"));
        assert!(!texts.is_empty(), "{part}: no places");
        let mut named = Vec::new();
        for name in texts {
            // (the rules for trees by area, which are no place's)
            if name == "trees.ron" && part == Part::Ours.name() {
                let text = std::fs::read_to_string(folder.join(&name)).unwrap();
                m7_scene::tree_rules::of(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
                continue;
            }
            let name = format!("{part}/{name}");
            let file = read(&name);
            for place in &file.places {
                let path = folder.join(format!("models/{}.glb", place.model));
                let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
                let model = landmark(&place.model, &bytes).unwrap_or_else(|e| panic!("{e}"));
                for p in &place.parts {
                    let has = model.parts.iter().any(|q| q.name == p.node);
                    assert!(has, "{name}: {} has no part {:?}", place.model, p.node);
                }
            }
            for sheet in &file.ground {
                let bytes = std::fs::read(folder.join(&sheet.kept_from_far));
                let bytes = bytes.unwrap_or_else(|e| panic!("{name}: {e}"));
                m7_scene::placed::Far::of(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
                named.push(sheet.kept_from_far.clone());
            }
            for trees in &file.trees {
                let text = std::fs::read_to_string(folder.join(&trees.list));
                let text = text.unwrap_or_else(|e| panic!("{name}: {e}"));
                m7_scene::tree_rules::list(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
                named.push(trees.list.clone());
            }
            named.extend(file.faces.iter().map(|f| f.list.clone()));
        }
        let sorted = |mut v: Vec<String>| {
            v.sort_unstable();
            v
        };
        assert_eq!(sorted(others), sorted(named), "{part}: the files named");
    }
}

/// The parts a file places, each with its model's key.
fn placed(file: &str) -> Vec<(String, m7_scene::placed::Part)> {
    let places = places(file).into_iter();
    let parts = places.flat_map(|p| p.parts.into_iter().map(move |q| (p.model.clone(), q)));
    parts.collect()
}

/// How far `at` is from `from`, both in degrees: east and north [m]. (A sphere of the earth's
/// mean radius: good to 0.3 %.)
fn away(at: [f64; 2], from: [f64; 2]) -> [f64; 2] {
    let north = (at[0] - from[0]).to_radians() * 6_371_000.0;
    let east = (at[1] - from[1]).to_radians() * 6_371_000.0 * from[0].to_radians().cos();
    [east, north]
}

/// Grid north (EPSG:25833) from true north at the beach [deg]: the way the models are built.
const GRID: f64 = 359.54;

/// The restaurant's and the canopy's measured places in latitude and longitude [deg].
const RESTAURANT: [f64; 2] = [38.0106736, 14.2507702];
const CANOPY: [f64; 2] = [38.010868, 14.2507317];

/// The restaurant and the canopy stand where they were measured (E 434228.7, N 4207264.1 and
/// E 434225.5, N 4207285.7), and the eight tables under the canopy in two rows of four.
#[test]
fn the_restaurant_and_the_canopy_stand_where_they_were_measured() {
    let restaurant = placed("open/lampare-restaurant.ron");
    let beach = placed("ours/open-canopy-and-tables.ron");
    let measured = [
        ("lampare-restaurant", &restaurant[0], RESTAURANT),
        ("open-canopy", &beach[0], CANOPY),
    ];
    for (key, (model, part), at) in measured {
        assert_eq!(model, key);
        let [e, n] = away(part.at, at);
        assert!(e.hypot(n) < 0.1, "{key}: {e} m east, {n} m north");
        assert_eq!(part.heading_deg, GRID, "{key}");
    }
    assert_eq!((restaurant.len(), beach.len()), (1, 9));
    for (model, part) in restaurant.iter().chain(&beach) {
        let m = MODELS.iter().find(|m| m.key == model).unwrap();
        assert_eq!(part.node, m.part, "{model}");
        assert_eq!(part.seat, m7_scene::placed::Seat::Ground, "{model}");
    }
    // The canopy's long side lies 34 degrees clockwise of the grid's east.
    let turn = (GRID + 34.0 - 360.0).to_radians();
    let across = [-1.5, 1.5];
    let wanted = across.map(|v| [-4.05, -1.35, 1.35, 4.05].map(|u| [u, v]));
    for ((model, part), [u, v]) in beach[1..].iter().zip(wanted.concat()) {
        assert_eq!(model, "table");
        let [e, n] = away(part.at, CANOPY);
        let (sin, cos) = turn.sin_cos();
        let off = (e * cos - n * sin - u).hypot(e * sin + n * cos - v);
        assert!(off < 0.2, "the table at {u}, {v} is {off} m off");
        assert!((part.heading_deg - turn.to_degrees()).abs() < 0.01);
    }
}

/// The single landmarks stand where they were measured (EPSG:25833, east and north: the castle
/// 434178.7, 4207240.7; the tower 430581.2, 4207734.0;
/// the sculpture 436017.3, 4205946.0;
/// the yard beside the tower 430556.0, 4207722.0;
/// the club 414008.0, 4210522.5;
/// the pyramid 436666.3, 4206038.8), each turned with the grid's north at its place.
#[test]
fn the_single_landmarks_stand_where_they_were_measured() {
    let measured = [
        ("open/tusa-castle", [38.0104595, 14.2502029], GRID),
        ("open/selichente-tower", [38.0146358, 14.2091779], 359.51),
        ("open/riverbed-sculpture", [37.9989227, 14.2712606], 359.55),
        ("open/selichente-yard", [38.0145261, 14.2088921], 359.51),
        ("open/club-block", [38.0383441, 14.0200636], 359.40),
        ("open/steel-pyramid", [37.9998047, 14.2786440], 359.56),
    ];
    for (file, at, north) in measured {
        let parts = placed(&format!("{file}.ron"));
        let key = file.split_once('/').unwrap().1;
        let m = MODELS.iter().find(|m| m.key == key).unwrap();
        assert_eq!(parts.len(), 1, "{key}");
        let (model, part) = &parts[0];
        assert_eq!((model.as_str(), part.node.as_str()), (key, m.part));
        let [e, n] = away(part.at, at);
        assert!(e.hypot(n) < 0.1, "{key}: {e} m east, {n} m north");
        assert_eq!(part.heading_deg, north, "{key}");
        assert_eq!(part.seat, m7_scene::placed::Seat::Ground, "{key}");
    }
}

/// The ground a place keeps clear of trees holds every corner of its model's solid shapes, and its
/// area is the one it was drawn with [m2].
#[test]
fn the_outlines_hold_their_models() {
    let files = [
        ("open/tusa-castle.ron", 646.0),
        ("open/selichente-tower.ron", 135.0),
        ("open/lampare-restaurant.ron", 425.0),
        ("ours/open-canopy-and-tables.ron", 84.0),
        ("open/steel-pyramid.ron", 239.5),
        ("open/club-block.ron", 223.6),
        ("open/selichente-yard.ron", 325.5),
        ("open/riverbed-sculpture.ron", 46.2),
    ];
    for (file, area) in files {
        let place = &places(file)[0];
        let at = &place.parts[0];
        let (sin, cos) = at.heading_deg.to_radians().sin_cos();
        // (in the model's own east and north)
        let ring = place.plan.iter().map(|p| away(*p, at.at));
        let ring: Vec<[f64; 2]> = ring
            .map(|[e, n]| [e * cos - n * sin, e * sin + n * cos])
            .collect();
        let sides = || ring.iter().zip(ring.iter().cycle().skip(1));
        let twice: f64 = sides().map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum();
        let is = 0.5 * twice.abs();
        assert!((is / area - 1.0).abs() < 0.02, "{file}: {is} m2");
        let holds = |p: &[f64; 2]| {
            let over = |a: &[f64; 2], b: &[f64; 2]| {
                (a[1] > p[1]) != (b[1] > p[1])
                    && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            };
            sides().filter(|(a, b)| over(a, b)).count() % 2 == 1
        };
        let m = MODELS.iter().find(|m| m.key == place.model).unwrap();
        let model = m.read();
        for s in &model.parts[0].solids {
            for corner in &s.outline {
                assert!(holds(corner), "{file}: {corner:?} is outside its outline");
            }
        }
    }
}
