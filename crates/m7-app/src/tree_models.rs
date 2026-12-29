//! The trees' model files (`models/<kind>.glb` of a set's `overrides/`; ours are built by
//! `models/build.sh` from `models/trees/<kind>/` into `assets/overrides/ours/models/`): what such a
//! file must hold, and the shapes the game draws from it (`road_view::tree`).

use crate::model_contract::{Contract, MaterialIs};
use crate::models::{self, ModelFile, Node};

/// The kinds of tree that have a model file in the repository.
#[cfg(test)]
pub(crate) const TREES: [&str; 10] = [
    "cypress",
    "round",
    "olive",
    "umbrella-pine",
    "orchard",
    "citrus",
    "broom",
    "scrub",
    "reeds",
    "palm",
];

/// The game's kinds of tree by name, each with its number (`m7_scene::format::Tree::kind`).
pub(crate) const KINDS: [(&str, u8); 10] = [
    ("round", 0),
    ("umbrella-pine", 1),
    ("cypress", 2),
    ("scrub", 3),
    ("orchard", 4),
    ("reeds", 5),
    ("olive", 6),
    ("citrus", 7),
    ("palm", 8),
    ("broom", 9),
];

/// The material of a tree's trunk. Its foliage's is `foliage_<key>`, and a tree has no other.
const TRUNK: &str = "trunk";

/// A triangle of a kind's model.
pub(crate) struct Face {
    pub at: [[f32; 3]; 3],
    /// sRGB, as `MeshBuilder::colour`.
    pub colour: [f32; 4],
    /// Whether the colour is shaded from tree to tree (the foliage) or the same in all (the trunk).
    pub shaded: bool,
}

/// A kind's model, 1 m tall, its foot at the origin, in the game's axes.
pub(crate) struct TreeModel {
    pub near: Vec<Face>,
    /// Drawn in its place at the mid detail.
    pub lighter: Vec<Face>,
    /// The foliage's tones (sRGB), of which a tree has the one its key says; none: its faces' own colour.
    pub tones: Vec<[f32; 4]>,
}

/// What a tree's file must hold: its root by the kind's key, the shape drawn near and the lighter one.
pub(crate) fn contract(key: &'static str) -> Contract {
    Contract {
        root: key,
        any_root: false,
        parts: vec!["near", "lighter"],
        may: vec![],
        repeats: vec![],
        also: |_| false,
        materials: |_| Ok(MaterialIs::Fixed),
    }
}

/// The model of the kind `key` in the bytes of `file` (its name, for messages).
pub(crate) fn tree_model(file: &str, bytes: &[u8], key: &'static str) -> Result<TreeModel, String> {
    let f = models::read(file, bytes, &contract(key)).map_err(|e| e.to_string())?;
    let fail = |what: &str| Err(format!("{file}: {what}"));
    // (the contract has both)
    let (Some(near), Some(lighter)) = (f.node("near"), f.node("lighter")) else {
        return fail("no node \"near\" or \"lighter\"");
    };
    if let Some(e) = unread(&f) {
        return fail(&e);
    }
    let says = near.extras.as_ref().and_then(|e| e.get("m7_lighter"));
    if says.and_then(|v| v.as_str()) != Some("lighter") {
        return fail("node \"near\": its m7_lighter does not name \"lighter\"");
    }
    let foliage = format!("foliage_{key}");
    if let Some(m) = f
        .materials
        .iter()
        .find(|m| m.name != foliage && m.name != TRUNK)
    {
        return fail(&format!(
            "material \"{}\": a tree has \"{foliage}\" and may have \"{TRUNK}\"",
            m.name
        ));
    }
    if !f.materials.iter().any(|m| m.name == foliage) {
        return fail(&format!("no material \"{foliage}\""));
    }
    let own = f.materials.iter().find(|m| m.name == foliage);
    let Some(tones) = own.and_then(|m| tones_of(near, m.colour)) else {
        return fail(
            "node \"near\": its m7_tones are not colours of three figures from 0 to 1, the foliage's own first",
        );
    };
    let shape = |n: &Node| -> Vec<Face> {
        let at = |p: &[f32; 3]| n.at.transform_point((*p).into()).to_array();
        let corners = n.mesh.pos.chunks_exact(3).zip(&n.mesh.material);
        let face = |(t, of): (&[[f32; 3]], &usize)| {
            let m = &f.materials[*of];
            Face {
                at: [at(&t[0]), at(&t[1]), at(&t[2])],
                colour: models::srgb(m.colour),
                shaded: m.name == foliage,
            }
        };
        corners.map(face).collect()
    };
    let (near, lighter) = (shape(near), shape(lighter));
    if near.is_empty() || lighter.is_empty() {
        return fail("a shape with no triangles");
    }
    Ok(TreeModel {
        near,
        lighter,
        tones,
    })
}

/// The first property `m7_...`, which is said to the game, where none such is read: `near` has two, and nothing
/// else has any. It would be lost without a word (a misspelt `m7_tones`, and all scrub is of one green).
fn unread(f: &ModelFile) -> Option<String> {
    let nodes = f
        .nodes
        .iter()
        .map(|n| (format!("node \"{}\"", n.name), &n.extras));
    let materials = f
        .materials
        .iter()
        .map(|m| (format!("material \"{}\"", m.name), &m.extras));
    let all = std::iter::once(("the root".to_string(), &f.extras));
    all.chain(nodes).chain(materials).find_map(|(whose, says)| {
        let known: &[&str] = match whose.as_str() {
            "node \"near\"" => &["m7_lighter", "m7_tones"],
            _ => &[],
        };
        let mut keys = says.as_ref()?.as_object()?.keys();
        let key = keys.find(|k| k.starts_with("m7_") && !known.contains(&k.as_str()))?;
        Some(format!("{whose}: its property \"{key}\" is not read"))
    })
}

/// What `near` says in its `m7_tones` of a foliage of this colour (linear, as the file has both): red, green and
/// blue of one tone after the other. No word of it: no tones. None: it is not that.
fn tones_of(near: &Node, foliage: [f32; 4]) -> Option<Vec<[f32; 4]>> {
    let Some(says) = near.extras.as_ref().and_then(|e| e.get("m7_tones")) else {
        return Some(Vec::new());
    };
    let figure = |v: &serde_json::Value| v.as_f64().filter(|v| (0.0..=1.0).contains(v));
    let all: Vec<f64> = says.as_array()?.iter().map(figure).collect::<Option<_>>()?;
    let near_enough = |(a, b): (&f64, &f32)| (*a as f32 - b).abs() < 1e-4;
    if all.len() < 3 || all.len() % 3 != 0 || !all.iter().zip(&foliage[..3]).all(near_enough) {
        return None;
    }
    let tone = |c: &[f64]| models::srgb([c[0] as f32, c[1] as f32, c[2] as f32, 1.0]);
    Some(all.chunks_exact(3).map(tone).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::{Transform, Vec3};

    fn file(key: &'static str) -> ModelFile {
        let name = format!("{key}.glb");
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/overrides/ours/models")
            .join(&name);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        models::read(&name, &bytes, &contract(key)).unwrap_or_else(|e| panic!("{e}"))
    }

    /// The (height, radius) of a node's corners, each pair once, lowest first.
    fn rings(n: &Node) -> Vec<(f32, f32)> {
        let round = |v: f32| (v * 1e4).round() / 1e4;
        let mut all: Vec<(f32, f32)> = n
            .mesh
            .pos
            .iter()
            .map(|p| (round(p[1]), round(p[0].hypot(p[2]))))
            .collect();
        all.sort_by(|a, b| a.partial_cmp(b).unwrap());
        all.dedup();
        all
    }

    /// Of the trees with a trunk: both shapes, the code's in its colours, are a crown that closes and a
    /// trunk that is open at both ends, the upper one inside the crown.
    #[test]
    fn a_round_crown_stands_on_a_trunk_that_ends_inside_it() {
        // (linear, of the code's sRGB; the heights of the crown's middle and the trunk's top; the triangles near
        // and lighter, all and the trunk's)
        let trunk = ([0.132868, 0.073239, 0.033105, 1.0], "trunk");
        let six = [(32, 8), (16, 6)];
        let seven = [(36, 8), (18, 6)];
        let round = [0.054972, 0.132868, 0.027212, 1.0];
        let olive = [0.132868, 0.178868, 0.088982, 1.0];
        let pine = [0.039682, 0.119280, 0.030074, 1.0];
        let orchard = [0.024515, 0.078288, 0.017389, 1.0];
        let citrus = [0.011645, 0.054972, 0.010023, 1.0];
        for (key, foliage, middle, top, tris) in [
            ("round", round, 0.60, 0.40, six),
            ("olive", olive, 0.58, 0.34, six),
            ("umbrella-pine", pine, 0.84, 0.78, seven),
            ("orchard", orchard, 0.62, 0.35, six),
            ("citrus", citrus, 0.55, 0.25, six),
        ] {
            let f = file(key);
            let mut has: Vec<_> = f.materials.iter().map(|m| m.name.as_str()).collect();
            has.sort();
            let leaves = format!("foliage_{key}");
            assert_eq!(has, [leaves.as_str(), trunk.1], "{key}");
            for m in &f.materials {
                let want = if m.name == trunk.1 { trunk.0 } else { foliage };
                assert!(
                    m.colour.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-5),
                    "{key}, {}: {:?}",
                    m.name,
                    m.colour
                );
            }
            for (name, (all, stem)) in ["near", "lighter"].into_iter().zip(tris) {
                let n = f.node(name).unwrap();
                let what = format!("{key}, {name}");
                assert_eq!(
                    (n.parent.as_deref(), n.at),
                    (None, Transform::IDENTITY),
                    "{what}"
                );
                let faces: Vec<([Vec3; 3], Vec3, bool)> = n
                    .mesh
                    .pos
                    .chunks_exact(3)
                    .zip(n.mesh.nor.chunks_exact(3))
                    .zip(&n.mesh.material)
                    .map(|((t, nor), m)| {
                        assert_eq!(nor, &[nor[0]; 3], "{what}: a face is not flat");
                        (
                            [t[0].into(), t[1].into(), t[2].into()],
                            nor[0].into(),
                            f.materials[*m].name == trunk.1,
                        )
                    })
                    .collect();
                let trunks = faces.iter().filter(|f| f.2).count();
                assert_eq!((faces.len(), trunks), (all, stem), "{what}");
                let up = |y: f32| Vec3::Y * y;
                for (t, nor, of_trunk) in &faces {
                    let mid = (t[0] + t[1] + t[2]) / 3.0;
                    let from = if *of_trunk { up(mid.y) } else { up(middle) };
                    assert!(nor.dot(mid - from) > 0.0, "{what}: a face looks inward");
                    assert!(
                        (t[1] - t[0]).cross(t[2] - t[0]).dot(*nor) > 0.0,
                        "{what}: a face is wound inward"
                    );
                }
                let of_trunk = || faces.iter().filter(|f| f.2).flat_map(|f| f.0);
                let ends = |y: f32| of_trunk().filter(|p| (p.y - y).abs() < 1e-5).count();
                assert_eq!(ends(0.0) + ends(top), 3 * stem, "{what}: the trunk's ends");
                for p in of_trunk().filter(|p| p.y > 0.1) {
                    // (a centimetre inside at the least, of a tree of 1 m)
                    let out = faces
                        .iter()
                        .filter(|f| !f.2)
                        .map(|f| f.1.dot(p - f.0[0]))
                        .fold(f32::MIN, f32::max);
                    assert!(
                        out < -0.01,
                        "{what}: the trunk's end is {out} from the crown's skin"
                    );
                }
            }
        }
    }

    /// Of the kinds with leaves: each is there twice in one place, looking either way, since the bricks' pictures are
    /// drawn from their front alone (as the code's leaves are).
    #[test]
    fn each_leaf_is_seen_from_both_sides() {
        for (key, leaves) in [("reeds", 4), ("palm", 21)] {
            let f = file(key);
            for name in ["near", "lighter"] {
                let n = f.node(name).unwrap();
                let all = n.mesh.pos.chunks_exact(3).zip(n.mesh.nor.chunks_exact(3));
                let faces: Vec<([Vec3; 3], Vec3)> = all
                    .zip(&n.mesh.material)
                    .filter(|(_, m)| f.materials[**m].name != "trunk")
                    .map(|((t, nor), _)| ([t[0].into(), t[1].into(), t[2].into()], nor[0].into()))
                    .collect();
                assert_eq!(faces.len(), 2 * leaves, "{key}, {name}");
                for (t, nor) in &faces {
                    let behind = |(u, other): &&([Vec3; 3], Vec3)| {
                        let near = |p: &Vec3| u.iter().any(|q| p.distance(*q) < 1e-6);
                        nor.dot(*other) < -0.999 && t.iter().all(near)
                    };
                    let backs = faces.iter().filter(behind).count();
                    assert_eq!(backs, 1, "{key}, {name}: the other side of {t:?}");
                }
            }
        }
    }

    #[test]
    fn the_cypress_is_the_slender_spindle_and_its_lighter_cone() {
        let f = file("cypress");
        let (near, lighter) = (f.node("near").unwrap(), f.node("lighter").unwrap());
        assert_eq!(
            (near.mesh.pos.len() / 3, lighter.mesh.pos.len() / 3),
            (30, 5)
        );
        assert_eq!(
            rings(near),
            [(0.03, 0.045), (0.3, 0.075), (0.7, 0.05), (1.0, 0.0)]
        );
        assert_eq!(rings(lighter), [(0.08, 0.075), (1.0, 0.0)]);
        let says = near
            .extras
            .as_ref()
            .and_then(|e| e.get("m7_lighter"))
            .and_then(|v| v.as_str());
        assert_eq!(says, Some("lighter"));
        let [foliage] = f.materials.as_slice() else {
            panic!("the cypress must have one material");
        };
        assert_eq!(foliage.name, "foliage_cypress");
        // The procedural cypress's base palette, converted from sRGB to linear.
        for (c, want) in foliage
            .colour
            .into_iter()
            .zip([0.019607, 0.068385, 0.019607, 1.0])
        {
            assert!(
                (c - want).abs() < 1e-6,
                "colour channel {c}, expected {want}"
            );
        }
        for n in [near, lighter] {
            assert_eq!(n.parent, None, "{} must be a child of the root", n.name);
            assert_eq!(
                n.at,
                Transform::IDENTITY,
                "{} must be at the origin",
                n.name
            );
            for (t, nor) in n.mesh.pos.chunks_exact(3).zip(n.mesh.nor.chunks_exact(3)) {
                let (x, z) = (
                    (t[0][0] + t[1][0] + t[2][0]) / 3.0,
                    (t[0][2] + t[1][2] + t[2][2]) / 3.0,
                );
                assert_eq!(nor, &[nor[0]; 3], "{}: a face is not flat", n.name);
                assert!(
                    nor[0][0] * x + nor[0][2] * z > 0.0,
                    "{}: a face looks inward",
                    n.name
                );
            }
        }
    }
}
