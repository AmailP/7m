//! The landmarks built by `models/build.sh`. These tests read repository assets from disk;
//! no landmark bytes or reader for their placements are part of the game.

use crate::glb::axes;
use crate::model_contract::{Contract, MaterialIs};
use crate::models;
use std::path::PathBuf;

pub(crate) const LANDMARKS: [&str; 1] = ["arco-castle"];

const PARTS: [&str; 5] = ["keep", "summit_tower", "ring_wall", "long_wall", "palace"];
const MATERIALS: [&str; 5] = ["opening", "rock", "stone", "stone_pale", "stone_worn"];

fn contract(key: &'static str) -> Contract {
    Contract {
        root: key,
        parts: PARTS.to_vec(),
        may: vec![],
        repeats: vec![],
        also: |_| false,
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
fn the_castle_has_five_ground_seated_parts_and_no_rock_sheet() {
    let key = "arco-castle";
    let name = format!("{key}.glb");
    let path = folder().join(&name);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    // The shared reader refuses images and textures, an unknown node or a root with a mesh.
    let castle = models::read(&name, &bytes, &contract(key)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(castle.nodes.len(), 5);
    let mut materials: Vec<_> = castle.materials.iter().map(|m| m.name.as_str()).collect();
    materials.sort_unstable();
    assert_eq!(materials, MATERIALS);

    // Preview offsets from the keep, derived from the five DTM feet in the model README.
    // Comparing to 1 mm catches a changed export without mistaking float noise for a survey change.
    let close = |got: f32, want: f32, at: &str| {
        assert!((got - want).abs() <= 0.001, "{at}: {got} should be {want}");
    };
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
        for (got, want) in axes::vector(node.at.translation.to_array())
            .into_iter()
            .zip(offset)
        {
            close(got, want, name);
        }
    }
    // Highest masonry, relative to each part's own ground, not its preview offset.
    for (name, height) in [("ring_wall", 287.7 - 283.8), ("palace", 252.0 - 242.5)] {
        let vertices = &castle.node(name).unwrap().mesh.pos;
        let highest = vertices
            .iter()
            .map(|p| p[1])
            .max_by(f32::total_cmp)
            .unwrap();
        close(highest, height, name);
    }
    let palace = castle.node("palace").unwrap();
    // The room's level top still sits at 247.0 m, 4.5 m above its part's seat.
    for (x, z) in [(-4.6, 0.2), (0.3, 4.9), (5.0, 0.2), (-0.8, -5.3)] {
        assert!(
            palace
                .mesh
                .pos
                .iter()
                .copied()
                .map(axes::vector)
                .any(|p| (p[0] - x).abs() <= 0.001
                    && (p[1] - 4.5).abs() <= 0.001
                    && (p[2] - z).abs() <= 0.001),
            "palace room corner at ({x}, {z})"
        );
    }
}
