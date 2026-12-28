//! The trees' model files (`assets/overrides/ours/models/<key>.glb`, built by `models/build.sh` from
//! `models/trees/<key>/`): what such a file must hold. The game does not draw them yet
//! (the overrides design note, https://github.com/baol/7m/pull/174).

use crate::model_contract::{Contract, MaterialIs};

/// The kinds of tree that have a model file.
pub(crate) const TREES: [&str; 1] = ["cypress"];

/// A tree's file in the repository: in the folder a set of scene bricks gets as its `overrides/`.
#[cfg(test)]
pub(crate) fn path(key: &str) -> String {
    format!("assets/overrides/ours/models/{key}.glb")
}

/// What a tree's file must hold: its root by the kind's key, the shape drawn near and the lighter one.
pub(crate) fn contract(key: &'static str) -> Contract {
    Contract {
        root: key,
        parts: vec!["near", "lighter"],
        may: vec![],
        repeats: vec![],
        also: |_| false,
        materials: |_| Ok(MaterialIs::Fixed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{self, ModelFile, Node};
    use bevy::prelude::Transform;

    fn file(key: &'static str) -> ModelFile {
        let name = path(key);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let bytes = std::fs::read(root.join(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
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
