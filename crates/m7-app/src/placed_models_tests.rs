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

/// The drafts of the places (`models/landmarks/<key>/place/`) read, and name these models' parts.
#[test]
fn the_drafts_place_the_models_parts() {
    let drafts = [
        (
            "lampare-restaurant/place/lampare-restaurant.ron",
            vec!["lampare-restaurant"],
        ),
        (
            "open-canopy/place/open-canopy-and-tables.ron",
            [vec!["open-canopy"], vec!["table"; 8]].concat(),
        ),
    ];
    for (file, wanted) in drafts {
        let path = root().join("models/landmarks").join(file);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
        let draft = m7_scene::placed::of(&text).unwrap_or_else(|e| panic!("{file}: {e}"));
        let models: Vec<_> = draft.places.iter().map(|p| p.model.as_str()).collect();
        assert_eq!(models, wanted, "{file}");
        for p in &draft.places {
            let m = MODELS.iter().find(|m| m.key == p.model).unwrap();
            let nodes: Vec<_> = p.parts.iter().map(|p| p.node.as_str()).collect();
            assert_eq!(nodes, [m.part], "{file}");
        }
    }
}
