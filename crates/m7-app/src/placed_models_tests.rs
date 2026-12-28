//! The landmarks of `assets/overrides/`, built by `models/build.sh` and in no program: each file is
//! read from disk by the game's own reader (`landmark_models`), as are the drafts of their places.

use crate::landmark_models::{landmark, Drawn, Landmark};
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

pub(crate) const MODELS: [Model; 5] = [
    model("tusa-castle", OPEN, "castle", [464, 124, 6]),
    model("selichente-tower", OPEN, "tower", [185, 22, 2]),
    model("lampare-restaurant", OPEN, "restaurant", [359, 88, 6]),
    model("open-canopy", OURS, "canopy", [212, 52, 10]),
    model("table", OURS, "set", [62, 18, 5]),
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
    let mut declared = MODELS.map(|m| m.path());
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

/// The parts a draft (`models/landmarks/<key>/place/`) places, each with its model's key.
fn draft(file: &str) -> Vec<(String, m7_scene::placed::Part)> {
    let path = root().join("models/landmarks").join(file);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
    let read = m7_scene::placed::of(&text).unwrap_or_else(|e| panic!("{file}: {e}"));
    let places = read.places.into_iter();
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
fn the_drafts_place_the_models_parts() {
    let restaurant = draft("lampare-restaurant/place/lampare-restaurant.ron");
    let beach = draft("open-canopy/place/open-canopy-and-tables.ron");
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
