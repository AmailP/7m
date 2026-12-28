//! The landmarks built by `models/build.sh`. These tests read repository assets from disk;
//! no landmark bytes or reader for their placements are part of the game.

use crate::glb::axes;
use crate::model_contract::{Contract, MaterialIs};
use crate::models::{self, ModelFile, Node};
use std::path::PathBuf;

pub(crate) const LANDMARKS: [&str; 1] = ["arco-castle"];

const PARTS: [&str; 5] = ["keep", "summit_tower", "ring_wall", "long_wall", "palace"];
const MATERIALS: [&str; 6] = [
    "opening",
    "rock",
    "solid",
    "stone",
    "stone_pale",
    "stone_worn",
];

/// How far a drawn corner may stand outside its solid shape, seen from above [m]. (A choice:
/// the windows' frames and dark panes stand up to 6 cm proud of a wall.)
const PROUD: f64 = 0.3;

/// The part whose shape a car hits this node is: `solid_<part>` or `solid_<part>_<n>`.
fn solid_of(name: &str) -> Option<&'static str> {
    let rest = name.strip_prefix("solid_")?;
    let number = |n: &str| n.parse::<u32>().is_ok_and(|v| v > 0 && v.to_string() == n);
    PARTS.into_iter().find(|p| {
        rest.strip_prefix(p)
            .is_some_and(|n| n.is_empty() || n.strip_prefix('_').is_some_and(number))
    })
}

fn contract(key: &'static str) -> Contract {
    Contract {
        root: key,
        parts: PARTS.to_vec(),
        may: vec![],
        repeats: vec![],
        also: |n| solid_of(n).is_some(),
        materials: |m| {
            if MATERIALS.contains(&m) {
                Ok(MaterialIs::Fixed)
            } else {
                Err(format!("unknown castle material {m:?}"))
            }
        },
    }
}

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/landmarks")
}

/// The castle's file. The shared reader refuses images and textures, an unknown node or a
/// root with a mesh.
fn castle() -> ModelFile {
    let key = "arco-castle";
    let name = format!("{key}.glb");
    let path = folder().join(&name);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    models::read(&name, &bytes, &contract(key)).unwrap_or_else(|e| panic!("{e}"))
}

/// A node's corners about its own foot, in the file's axes: east, up, south.
fn corners(n: &Node) -> Vec<[f64; 3]> {
    let wide = |p: [f32; 3]| axes::vector(p).map(f64::from);
    n.mesh.pos.iter().copied().map(wide).collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

/// Twice the area to the left of o-a-b.
fn turn(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// A solid shape: its outline seen from above, its foot and its top.
struct Prism {
    outline: Vec<[f64; 2]>,
    foot: f64,
    top: f64,
}

impl Prism {
    /// The node as an upright convex prism; the error says what else it is.
    fn of(n: &Node) -> Result<Prism, String> {
        let all = corners(n);
        let foot = all.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        let top = all.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        if top.is_nan() || top - foot < 0.1 {
            return Err(format!("from {foot} to {top}"));
        }
        let at = |y: f64| -> Vec<[f64; 2]> {
            let level = all.iter().filter(|p| near(p[1], y));
            level.map(|p| [p[0], p[2]]).collect()
        };
        let (low, high) = (at(foot), at(top));
        if low.len() + high.len() != all.len() {
            return Err("a corner between its foot and its top".into());
        }
        let over = |a: &[[f64; 2]], b: &[[f64; 2]]| {
            a.iter()
                .all(|p| b.iter().any(|q| near(p[0], q[0]) && near(p[1], q[1])))
        };
        if !(over(&low, &high) && over(&high, &low)) {
            return Err("its top is not over its foot".into());
        }
        // The hull of its top's corners, and the area of the triangles that lie in its top.
        let mut p = high;
        p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        let mut outline: Vec<[f64; 2]> = Vec::new();
        for pass in 0..2 {
            let start = outline.len();
            for &q in &p {
                while outline.len() >= start + 2
                    && turn(outline[outline.len() - 2], outline[outline.len() - 1], q) <= 1e-6
                {
                    outline.pop();
                }
                outline.push(q);
            }
            outline.pop();
            if pass == 0 {
                p.reverse();
            }
        }
        let hull: f64 = (1..outline.len().max(2) - 1)
            .map(|i| turn(outline[0], outline[i], outline[i + 1]))
            .sum();
        let lid: f64 = (all.chunks_exact(3))
            .filter(|t| t.iter().all(|p| near(p[1], top)))
            .map(|t| turn([t[0][0], t[0][2]], [t[1][0], t[1][2]], [t[2][0], t[2][2]]).abs())
            .sum();
        if (hull - lid).abs() > 0.01 {
            return Err(format!("not convex: a top of {lid} in a hull of {hull}"));
        }
        Ok(Prism { outline, foot, top })
    }

    /// How far a place seen from above is outside the outline [m] (0 inside).
    fn outside(&self, p: [f64; 2]) -> f64 {
        let k = self.outline.len();
        let edges = || (0..k).map(|i| (self.outline[i], self.outline[(i + 1) % k]));
        if edges().all(|(a, b)| turn(a, b, p) >= 0.0) {
            return 0.0;
        }
        edges()
            .map(|(a, b)| {
                let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
                let along = (q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]);
                let s = along.clamp(0.0, 1.0);
                (q[0] - s * d[0]).hypot(q[1] - s * d[1])
            })
            .fold(f64::INFINITY, f64::min)
    }
}

#[test]
fn repository_landmarks_are_only_the_declared_glbs() {
    let folder = folder();
    let mut files: Vec<_> = std::fs::read_dir(&folder)
        .unwrap_or_else(|e| panic!("{}: {e}", folder.display()))
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != ".DS_Store")
        .collect();
    files.sort_unstable();
    assert_eq!(files, LANDMARKS.map(|key| format!("{key}.glb")));
}

#[test]
fn a_solid_is_named_by_its_part() {
    assert_eq!(solid_of("solid_keep"), Some("keep"));
    assert_eq!(solid_of("solid_ring_wall_12"), Some("ring_wall"));
    for name in [
        "keep",
        "solid_",
        "solid_moat",
        "solid_keep_",
        "solid_keep_0",
        "solid_keep_01",
        "solid_keep_a",
        "solid_keeper",
    ] {
        assert_eq!(solid_of(name), None, "{name}");
    }
}

#[test]
fn the_castle_has_five_ground_seated_parts_and_no_rock_sheet() {
    let castle = castle();
    let drawn = castle.nodes.iter().filter(|n| solid_of(&n.name).is_none());
    assert_eq!(drawn.count(), 5);
    let mut materials: Vec<_> = castle.materials.iter().map(|m| m.name.as_str()).collect();
    materials.sort_unstable();
    assert_eq!(materials, MATERIALS);

    // Preview offsets from the keep, derived from the five DTM feet in the model README.
    // Comparing to 1 mm catches a changed export without mistaking float noise for a survey change.
    for (name, count, offset) in [
        ("keep", 500, [0.0, 0.0, 0.0]),
        ("summit_tower", 104, [56.9, 52.9, -100.1]),
        ("ring_wall", 332, [53.4, 52.5, -102.9]),
        ("long_wall", 196, [-0.2, 11.1, -40.15]),
        ("palace", 372, [41.1, 11.2, 6.8]),
    ] {
        let node = castle.node(name).unwrap();
        assert!(node.parent.is_none(), "{name} is not a child of the root");
        assert_eq!(node.mesh.pos.len(), 3 * count, "{name} corners");
        assert_eq!(node.at.rotation, bevy::math::Quat::IDENTITY, "{name}");
        // The shared reader uses the cars' axes. Check the landmark in its exported axes.
        let at = axes::vector(node.at.translation.to_array()).map(f64::from);
        for (got, want) in at.into_iter().zip(offset) {
            assert!(near(got, want), "{name}: {got} should be {want}");
        }
    }
    // Highest masonry, relative to each part's own ground, not its preview offset.
    for (name, height) in [("ring_wall", 287.7 - 283.8), ("palace", 252.0 - 242.5)] {
        let all = corners(castle.node(name).unwrap());
        let highest = all.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        assert!(
            near(highest, height),
            "{name}: {highest} should be {height}"
        );
    }
    let palace = corners(castle.node("palace").unwrap());
    // The room's level top still sits at 247.0 m, 4.5 m above its part's seat.
    for (x, z) in [(-4.6, 0.2), (0.3, 4.9), (5.0, 0.2), (-0.8, -5.3)] {
        let corner = |p: &[f64; 3]| near(p[0], x) && near(p[1], 4.5) && near(p[2], z);
        assert!(
            palace.iter().any(corner),
            "palace room corner at ({x}, {z})"
        );
    }
}

/// What a car hits: upright convex prisms, standing with their part, that hold all of its
/// drawn masonry.
#[test]
fn every_part_is_solid_where_its_masonry_stands() {
    let castle = castle();
    let material = |n: &Node, i: usize| castle.materials[n.mesh.material[i]].name.as_str();
    for part in PARTS {
        let drawn = castle.node(part).unwrap();
        let mut solids = Vec::new();
        for n in (castle.nodes.iter()).filter(|n| solid_of(&n.name) == Some(part)) {
            assert!(n.parent.is_none(), "{} is not a child of the root", n.name);
            assert_eq!(n.at, drawn.at, "{} stands apart from its part", n.name);
            let own = (0..n.mesh.material.len()).all(|i| material(n, i) == "solid");
            assert!(own, "{} has a material of the drawn parts", n.name);
            solids.push(Prism::of(n).unwrap_or_else(|e| panic!("{}: {e}", n.name)));
        }
        println!("{part}: {} solid shapes", solids.len());
        assert!(!solids.is_empty(), "{part} has nothing a car can hit");
        for (i, t) in corners(drawn).chunks_exact(3).enumerate() {
            let of = material(drawn, i);
            assert_ne!(of, "solid", "{part} draws its solid shape");
            if of == "rock" {
                continue; // (a skirt: under the ground)
            }
            for p in t {
                let held = solids.iter().any(|s| {
                    s.outside([p[0], p[2]]) <= PROUD
                        && p[1] >= s.foot - 0.001
                        && p[1] <= s.top + 0.001
                });
                assert!(held, "{part}: the masonry at {p:?} is in no solid shape");
            }
        }
    }
}

/// The draft of the castle's place (`models/landmarks/arco-castle/place/`) can be read, and
/// names this model and its parts.
#[test]
fn the_castles_draft_places_the_models_parts() {
    let text = include_str!("../../../models/landmarks/arco-castle/place/arco-castle.ron");
    let draft: serde_json::Value = ron::from_str(text).unwrap_or_else(|e| panic!("{e}"));
    let places = draft["places"].as_array().unwrap();
    assert_eq!(places.len(), 1);
    assert_eq!(places[0]["model"], "arco-castle");
    let parts = places[0]["parts"].as_array().unwrap();
    let nodes: Vec<_> = parts.iter().map(|p| p["node"].as_str().unwrap()).collect();
    assert_eq!(nodes, PARTS);
}
