//! What is put over a set's bricks when they are drawn, read from the source files of its folder
//! `overrides/` (`m7_scene::overrides`; docs/superpowers/specs/2026-12-28-overrides-design.md). In
//! this stage: the models of the kinds of tree, `models/<kind>.glb`. A file that does not read is
//! left out and named in the log, and what it is for is drawn as the code draws it.

use crate::tree_models::{tree_model, TreeModel, KINDS};
use crate::world_store::{overrides_files, read_override};
use m7_scene::overrides::{checksum, rel, Listed, Part};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What a set's overrides say, in memory.
#[derive(Default)]
pub(crate) struct Overrides {
    /// The models of the kinds of tree, by the kind (`m7_scene::format::Tree::kind`).
    pub trees: BTreeMap<u8, Arc<TreeModel>>,
    /// Of the files that were taken in, their names and their bytes; 0 where there is none.
    pub sum: u64,
}

/// The kind of tree the file `path` of a part is the model of, with its key.
fn kind_of(path: &str) -> Option<(&'static str, u8)> {
    let key = path.strip_prefix("models/")?.strip_suffix(".glb")?;
    KINDS.into_iter().find(|k| k.0 == key)
}

/// Read from what `files` lists; every fault as a line, and what has one is left out. A file nothing
/// here is made of (another model, a place's file) is not asked for.
pub(crate) fn read(files: &[(Part, Listed)], get: &dyn Fn(Part, &Listed) -> Result<Vec<u8>, String>) -> (Overrides, Vec<String>) {
    let (mut out, mut faults, mut taken) = (Overrides::default(), Vec::new(), String::new());
    for (part, file) in files {
        let Some((key, kind)) = kind_of(&file.path) else { continue };
        let name = rel(*part, &file.path);
        if out.trees.contains_key(&kind) {
            faults.push(format!("{name}: a second model of {key}"));
            continue;
        }
        let made = get(*part, file).and_then(|b| Ok((checksum(&b), tree_model(&name, &b, key)?)));
        match made {
            Ok((sum, model)) => {
                taken += &format!("{name} {sum:016x}\n");
                out.trees.insert(kind, Arc::new(model));
            }
            Err(e) => faults.push(e),
        }
    }
    if !taken.is_empty() {
        out.sum = checksum(taken.as_bytes()).max(1);
    }
    (out, faults)
}

/// The overrides of the set at `root` read now, and their faults.
pub(crate) fn read_set(root: &Path) -> (Overrides, Vec<String>) {
    match overrides_files(root) {
        Ok(files) => read(&files, &|part, file| read_override(root, part, file)),
        Err(e) => (Overrides::default(), vec![e]),
    }
}

/// A set's overrides, once read; locked while they are.
type Slot = Arc<Mutex<Option<Arc<Overrides>>>>;

fn slot(root: &Path) -> Slot {
    static SETS: Mutex<Vec<(PathBuf, Slot)>> = Mutex::new(Vec::new());
    let mut sets = SETS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = sets.iter().find(|s| s.0 == root) {
        return s.1.clone();
    }
    let s = Slot::default();
    sets.push((root.into(), s.clone()));
    s
}

/// The overrides of the set at `root`, read once and kept, their faults said in the log once.
pub(crate) fn of(root: &Path) -> Arc<Overrides> {
    let slot = slot(root);
    let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    slot.get_or_insert_with(|| {
        let (made, faults) = read_set(root);
        for f in faults {
            bevy::log::warn!("{}: {f}: left out", root.display());
        }
        Arc::new(made)
    })
    .clone()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::glb;

    /// The repository's folder `assets/`, whose `overrides/` a set takes: a root as a set's is.
    pub(crate) fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    const CYPRESS: &str = "models/cypress.glb";

    /// The repository's cypress, changed.
    pub(crate) fn cypress(change: impl FnOnce(&mut glb::Scene)) -> Vec<u8> {
        let mut s = glb::read(&std::fs::read(assets().join("overrides/ours").join(CYPRESS)).unwrap());
        change(&mut s);
        glb::write(&s)
    }

    /// The made-up open country as a set of its own, with a round tree every 24 m round its middle: the
    /// lidar's tops there, on ground the map calls no wood.
    pub(crate) fn wooded(name: &str) -> PathBuf {
        let (map, mut ground) = crate::made::country_records();
        let node = crate::made::middle(crate::made::cell()).map(|v| (v / m7_open_format::NODE) as i64);
        ground.tops = (-20..=20).flat_map(|k| (-20..=20).map(move |i| m7_open_format::Top { k: node[1] + 12 * k, i: node[0] + 12 * i, dm: 60, low: false })).collect();
        crate::world_folders::set_of(name, map, ground)
    }

    /// Puts the cypress's shape into the set at `root` as the model of its round trees, in this colour
    /// (linear).
    pub(crate) fn round_model(root: &Path, colour: [f32; 4]) {
        let to = root.join("overrides/ours/models");
        std::fs::create_dir_all(&to).unwrap();
        let model = cypress(|s| {
            s.nodes.iter_mut().filter(|n| n.name == "cypress").for_each(|n| n.name = "round".into());
            s.materials[0].colour = colour;
        });
        std::fs::write(to.join("round.glb"), model).unwrap();
    }

    /// What is read of files of these parts, paths and bytes, and the faults.
    fn read_of(files: &[(Part, &str, Vec<u8>)]) -> (Overrides, Vec<String>) {
        let listed: Vec<(Part, Listed)> = files.iter().map(|f| (f.0, Listed { path: f.1.into(), bytes: 0, sum: 0 })).collect();
        read(&listed, &|part, l| files.iter().find(|f| f.0 == part && f.1 == l.path).map(|f| f.2.clone()).ok_or("not there".into()))
    }

    #[test]
    fn our_own_cypress_is_read() {
        let o = of(&assets());
        assert_eq!(o.trees.keys().collect::<Vec<_>>(), [&2]);
        let t = &o.trees[&2];
        assert_eq!((t.near.len(), t.lighter.len()), (30, 5));
        // (the code's own dark green, before a tree's shade)
        for (c, want) in t.colour.into_iter().zip([0.15, 0.29, 0.15, 1.0]) {
            assert!((c - want).abs() < 1e-4, "{:?}", t.colour);
        }
        assert_ne!(o.sum, 0);
        assert!(Arc::ptr_eq(&o, &of(&assets())), "read twice");
    }

    #[test]
    fn a_model_that_does_not_read_is_left_out_and_said() {
        let good = cypress(|_| {});
        for (bytes, what) in [
            (b"no model".to_vec(), "not a GLB"),
            (good[..good.len() / 2].to_vec(), "not a GLB"),
            (cypress(|s| s.nodes.retain(|n| n.name != "lighter")), "no node \"lighter\""),
            (cypress(|s| s.nodes.iter_mut().filter(|n| n.name == "near").for_each(|n| n.extras = None)), "m7_lighter"),
            (cypress(|s| s.nodes.iter_mut().filter(|n| n.name == "near").for_each(|n| n.extras = Some(serde_json::json!({ "m7_lighter": "near" })))), "m7_lighter"),
            (cypress(|s| s.nodes.iter_mut().filter(|n| n.name == "near").for_each(|n| n.mesh = None)), "no triangles"),
            (cypress(|s| s.materials.push(s.materials[0].clone())), "one material"),
        ] {
            let (o, faults) = read_of(&[(Part::Ours, CYPRESS, bytes)]);
            assert!(o.trees.is_empty() && o.sum == 0, "{what}");
            assert!(faults.len() == 1 && faults[0].starts_with("overrides/ours/models/cypress.glb: ") && faults[0].contains(what), "{what}: {faults:?}");
        }
        // (one that cannot be fetched, and a second model of one kind: the first by name stays)
        let (o, faults) = read(&[(Part::Ours, Listed { path: CYPRESS.into(), bytes: 0, sum: 0 })], &|_, _| Err("overrides/ours/models/cypress.glb: gone".into()));
        assert!(o.trees.is_empty() && faults == ["overrides/ours/models/cypress.glb: gone"], "{faults:?}");
        let (o, faults) = read_of(&[(Part::Open, CYPRESS, good.clone()), (Part::Ours, CYPRESS, good)]);
        assert!(o.trees.len() == 1 && faults.len() == 1 && faults[0].contains("a second model of cypress"), "{faults:?}");
    }

    #[test]
    fn a_set_without_overrides_has_none() {
        let dir = crate::world_bricks::tests::scratch("no-overrides");
        std::fs::create_dir_all(&dir).unwrap();
        let o = of(&dir);
        assert!(o.trees.is_empty() && o.sum == 0);
        let (o, faults) = read_of(&[]);
        assert!(o.trees.is_empty() && o.sum == 0 && faults.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// What a later stage reads, or a newer set has, is passed over: not even asked for.
    #[test]
    fn another_models_file_is_no_fault() {
        let files = ["models/tower.glb", "models/cypress/near.glb", "cypress.glb", "trees.ron", "arco-castle.trees.tsv"];
        let listed: Vec<(Part, Listed)> = files.iter().map(|f| (Part::Open, Listed { path: f.to_string(), bytes: 0, sum: 0 })).collect();
        let (o, faults) = read(&listed, &|_, l| panic!("{} is asked for", l.path));
        assert!(o.trees.is_empty() && o.sum == 0 && faults.is_empty(), "{faults:?}");
    }

    #[test]
    fn the_sum_says_what_is_read() {
        let one = |bytes: Vec<u8>| read_of(&[(Part::Ours, CYPRESS, bytes)]).0.sum;
        let (a, b) = (one(cypress(|_| {})), one(cypress(|s| s.materials[0].colour[0] += 0.1)));
        assert_ne!(a, b);
        assert_eq!(a, one(cypress(|_| {})));
        let pine = |s: &mut glb::Scene| s.nodes.iter_mut().filter(|n| n.name == "cypress").for_each(|n| n.name = "umbrella-pine".into());
        let (two, faults) = read_of(&[(Part::Ours, CYPRESS, cypress(|_| {})), (Part::Ours, "models/umbrella-pine.glb", cypress(pine))]);
        assert_eq!((two.trees.keys().copied().collect::<Vec<_>>(), faults), (vec![1, 2], Vec::new()));
        assert!(two.sum != a && two.sum != b);
    }
}
