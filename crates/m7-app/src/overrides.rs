//! What is put over a set's bricks when they are drawn, read from the source files of its folder
//! `overrides/` (`m7_scene::overrides`; docs/superpowers/specs/2026-12-28-overrides-design.md). In
//! this stage: the models of the kinds of tree, `models/<kind>.glb`. A file that does not read is
//! left out and named in the log, and what it is for is drawn as the code draws it. A folder on this disk
//! is read again when a file of it changes (`overrides_watch`), and one given for the run
//! (`--overrides DIR`) stands for every set's own.

use crate::tree_models::{tree_model, TreeModel, KINDS};
use crate::world_store::{overrides_files, overrides_in, read_override};
use m7_scene::overrides::{checksum, rel, Listed, Part, FOLDER};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// What a set's overrides say, in memory.
#[derive(Default)]
pub(crate) struct Overrides {
    /// The models of the kinds of tree, by the kind (`m7_scene::format::Tree::kind`).
    pub trees: BTreeMap<u8, Arc<TreeModel>>,
    /// Of the files that were taken in, their names and their bytes; 0 where there is none.
    pub sum: u64,
    /// The file each kind's model was read from: its name and its checksum.
    taken: BTreeMap<u8, String>,
}

/// The kind of tree the file `path` of a part is the model of, with its key.
fn kind_of(path: &str) -> Option<(&'static str, u8)> {
    let key = path.strip_prefix("models/")?.strip_suffix(".glb")?;
    KINDS.into_iter().find(|k| k.0 == key)
}

/// Read from what `files` lists; every fault as a line, and what has one is left out. A file nothing
/// here is made of (another model, a place's file) is not asked for.
#[cfg(test)]
pub(crate) fn read(
    files: &[(Part, Listed)],
    get: &dyn Fn(Part, &Listed) -> Result<Vec<u8>, String>,
) -> (Overrides, Vec<String>) {
    read_over(files, get, &Overrides::default())
}

/// `read`, where what `before` has of a kind stands for a file of it that has a fault now.
fn read_over(
    files: &[(Part, Listed)],
    get: &dyn Fn(Part, &Listed) -> Result<Vec<u8>, String>,
    before: &Overrides,
) -> (Overrides, Vec<String>) {
    let (mut out, mut faults) = (Overrides::default(), Vec::new());
    for (part, file) in files {
        let Some((key, kind)) = kind_of(&file.path) else {
            continue;
        };
        let name = rel(*part, &file.path);
        if out.trees.contains_key(&kind) {
            faults.push(format!("{name}: a second model of {key}"));
            continue;
        }
        match get(*part, file).and_then(|b| Ok((checksum(&b), tree_model(&name, &b, key)?))) {
            Ok((sum, model)) => {
                out.trees.insert(kind, Arc::new(model));
                out.taken.insert(kind, format!("{name} {sum:016x}\n"));
            }
            Err(e) => {
                faults.push(e);
                if let (Some(m), Some(t)) = (before.trees.get(&kind), before.taken.get(&kind)) {
                    out.trees.insert(kind, m.clone());
                    out.taken.insert(kind, t.clone());
                }
            }
        }
    }
    if !out.taken.is_empty() {
        let all: String = out.taken.values().map(String::as_str).collect();
        out.sum = checksum(all.as_bytes()).max(1);
    }
    (out, faults)
}

/// The set's own overrides, read now, and their faults (`--check-bricks`).
pub(crate) fn read_set(root: &Path) -> (Overrides, Vec<String>) {
    read_for(None, root)
}

/// What the set at `root` is drawn with, read now: of the folder `given`, else of its own.
fn read_for(given: Option<&Path>, root: &Path) -> (Overrides, Vec<String>) {
    read_for_over(given, root, &Overrides::default())
}

fn read_for_over(
    given: Option<&Path>,
    root: &Path,
    before: &Overrides,
) -> (Overrides, Vec<String>) {
    if let Some(dir) = given {
        let get = |part: Part, file: &Listed| {
            let at = dir.join(part.name()).join(&file.path);
            std::fs::read(&at).map_err(|e| format!("{}: {e}", rel(part, &file.path)))
        };
        return read_over(&overrides_in(dir), &get, before);
    }
    match overrides_files(root) {
        Ok(files) => read_over(
            &files,
            &|part, file| read_override(root, part, file),
            before,
        ),
        Err(e) => (Overrides::default(), vec![e]),
    }
}

// ---- The folder given for a run ----------------------------------------------------------

/// The folder read in the place of every set's own: `--overrides DIR`, else `M7_OVERRIDES`.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (the option is for the desktop)
pub fn given(args: &[String]) -> Option<PathBuf> {
    let dir = crate::cli::value(args, "--overrides").or_else(|| std::env::var("M7_OVERRIDES").ok());
    dir.filter(|d| !d.is_empty()).map(PathBuf::from)
}

/// This run's (`install`).
static GIVEN: OnceLock<PathBuf> = OnceLock::new();

/// Whether `dir` can be given: a folder that holds one of the three parts at least.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (the option is for the desktop)
fn usable(dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Err(format!("--overrides {}: no such folder", dir.display()));
    }
    if !Part::ALL.iter().any(|p| dir.join(p.name()).is_dir()) {
        return Err(format!("--overrides {}: none of osm/, open/ and ours/ is in it (the repository's folder is assets/overrides)", dir.display()));
    }
    Ok(())
}

/// Takes the folder given for this run, if one is, before any brick is drawn.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (the option is for the desktop)
pub fn install(given: Option<PathBuf>) -> Result<(), String> {
    let Some(dir) = given else { return Ok(()) };
    usable(&dir)?;
    // (printed, as the models' lines are: there is no log yet)
    println!(
        "overrides: {} in the place of the bricks' own",
        dir.display()
    );
    GIVEN
        .set(dir)
        .map_err(|_| "--overrides: given twice".to_string())
}

/// The folder on this disk whose files the set at `root` is read from, if it is one: the given one, or
/// `overrides/` of a set that is a folder, there or not yet. None for a zip and an address.
pub fn folder_of(root: &Path) -> Option<PathBuf> {
    folder_for(GIVEN.get().map(PathBuf::as_path), root)
}

fn folder_for(given: Option<&Path>, root: &Path) -> Option<PathBuf> {
    let own =
        || (root.is_dir() && !crate::world_fetch::is_fetched(root)).then(|| root.join(FOLDER));
    given.map(Path::to_path_buf).or_else(own)
}

// ---- What was read -----------------------------------------------------------------------

/// A folder's files, as a change shows: their names, sizes and modification times.
type Stamps = Vec<(String, u64, Option<SystemTime>)>;

fn stamps(root: &Path) -> Stamps {
    let Some(dir) = folder_of(root) else {
        return Vec::new();
    };
    let one = |(part, file): (Part, Listed)| {
        let m = std::fs::metadata(dir.join(part.name()).join(&file.path)).ok();
        (
            rel(part, &file.path),
            m.as_ref().map_or(0, |m| m.len()),
            m.and_then(|m| m.modified().ok()),
        )
    };
    overrides_in(&dir).into_iter().map(one).collect()
}

/// A set's overrides once read, with its folder's files as they were just before.
struct Kept {
    seen: Stamps,
    made: Arc<Overrides>,
}

/// Locked while they are read.
type Slot = Arc<Mutex<Option<Kept>>>;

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
    let kept = slot.get_or_insert_with(|| {
        let seen = stamps(root);
        let (made, faults) = read_for(GIVEN.get().map(PathBuf::as_path), root);
        for f in faults {
            bevy::log::warn!("{}: {f}: left out", root.display());
        }
        Kept {
            seen,
            made: Arc::new(made),
        }
    });
    kept.made.clone()
}

/// Whether the folder the set's overrides were read from has changed since (never before they are read
/// first).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (the watch is native)
pub fn changed(root: &Path) -> bool {
    let slot = slot(root);
    let slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    slot.as_ref().is_some_and(|k| k.seen != stamps(root))
}

/// Reads the folder again. `Ok(true)`: what it says changed and was taken in; `Ok(false)`: the same;
/// `Err`: a file does not read, and what was read of it before stays (the others are taken in all the
/// same: `generation` says whether anything was).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // (the watch is native)
pub fn look_again(root: &Path) -> Result<bool, String> {
    let slot = slot(root);
    let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    // (the files as they are before the reading: one that is still being written is seen again)
    let seen = stamps(root);
    let before = slot.as_ref().map(|k| k.made.clone()).unwrap_or_default();
    let (made, faults) = read_for_over(GIVEN.get().map(PathBuf::as_path), root, &before);
    let other = made.sum != before.sum;
    *slot = Some(Kept {
        seen,
        made: if other { Arc::new(made) } else { before },
    });
    if other {
        GENERATION.fetch_add(1, Ordering::Release);
    }
    if faults.is_empty() {
        Ok(other)
    } else {
        Err(faults.join("; "))
    }
}

static GENERATION: AtomicU32 = AtomicU32::new(0);

/// Counts the times the overrides of any set were taken in anew.
pub fn generation() -> u32 {
    GENERATION.load(Ordering::Acquire)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::glb;
    use bevy::prelude::{Color, ColorToComponents};

    /// The repository's folder `assets/`, whose `overrides/` a set takes: a root as a set's is.
    pub(crate) fn assets() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    const CYPRESS: &str = "models/cypress.glb";

    /// The repository's cypress, changed.
    pub(crate) fn cypress(change: impl FnOnce(&mut glb::Scene)) -> Vec<u8> {
        let mut s =
            glb::read(&std::fs::read(assets().join("overrides/ours").join(CYPRESS)).unwrap());
        change(&mut s);
        glb::write(&s)
    }

    /// Makes the cypress `s` the model of the kind `key`: its root's name and its foliage's.
    fn rename(s: &mut glb::Scene, key: &str) {
        s.nodes
            .iter_mut()
            .filter(|n| n.name == "cypress")
            .for_each(|n| n.name = key.into());
        s.materials[0].name = format!("foliage_{key}");
    }

    /// What `trunked` colours the foliage and the trunk (sRGB): the code's cypress, its trunks.
    pub(crate) const FOLIAGE: [f32; 4] = [0.15, 0.29, 0.15, 1.0];
    const TRUNK: [f32; 4] = [0.40, 0.30, 0.20, 1.0];

    /// The cypress's shape as the model of the kind `key`, the first triangle of either node a trunk's.
    pub(crate) fn trunked(key: &str) -> Vec<u8> {
        cypress(|s| {
            rename(s, key);
            let mut trunk = s.materials[0].clone();
            trunk.name = "trunk".into();
            trunk.colour = Color::srgba(TRUNK[0], TRUNK[1], TRUNK[2], TRUNK[3])
                .to_linear()
                .to_f32_array();
            s.materials.push(trunk);
            for m in &mut s.meshes {
                let p = &mut m.primitives[0];
                let rest = glb::Primitive {
                    material: 0,
                    pos: p.pos.split_off(3),
                    nor: p.nor.split_off(3),
                    col: None,
                };
                p.material = 1;
                m.primitives.push(rest);
            }
        })
    }

    /// A set's overrides that have one model, of this kind.
    pub(crate) fn one_of(kind: u8, model: Vec<u8>) -> Overrides {
        let key = KINDS.iter().find(|k| k.1 == kind).unwrap().0;
        let (o, faults) = read_of(&[(Part::Ours, &format!("models/{key}.glb"), model)]);
        assert!(faults.is_empty(), "{faults:?}");
        o
    }

    /// The made-up open country as a set of its own, with its villages, and a round tree every 24 m from
    /// the western one to past the middle: the lidar's tops there, on ground the map calls no wood.
    pub(crate) fn wooded(name: &str) -> PathBuf {
        let (map, mut ground) = crate::made::country_records();
        let node =
            crate::made::middle(crate::made::cell()).map(|v| (v / m7_open_format::NODE) as i64);
        ground.tops = (-20..=20)
            .flat_map(|k| {
                (-40..=20).map(move |i| m7_open_format::Top {
                    k: node[1] + 12 * k,
                    i: node[0] + 12 * i,
                    dm: 60,
                    low: false,
                })
            })
            .collect();
        let map = crate::world_folders::with_villages(map);
        crate::world_folders::set_of(name, map, ground)
    }

    /// Puts the cypress's shape into the set at `root` as the model of its round trees, in this colour
    /// (linear).
    pub(crate) fn round_model(root: &Path, colour: [f32; 4]) {
        let to = root.join("overrides/ours/models");
        std::fs::create_dir_all(&to).unwrap();
        let model = cypress(|s| {
            rename(s, "round");
            s.materials[0].colour = colour;
        });
        std::fs::write(to.join("round.glb"), model).unwrap();
    }

    /// What is read of files of these parts, paths and bytes, and the faults.
    fn read_of(files: &[(Part, &str, Vec<u8>)]) -> (Overrides, Vec<String>) {
        let listed: Vec<(Part, Listed)> = files
            .iter()
            .map(|f| {
                (
                    f.0,
                    Listed {
                        path: f.1.into(),
                        bytes: 0,
                        sum: 0,
                    },
                )
            })
            .collect();
        read(&listed, &|part, l| {
            files
                .iter()
                .find(|f| f.0 == part && f.1 == l.path)
                .map(|f| f.2.clone())
                .ok_or("not there".into())
        })
    }

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    #[test]
    fn a_trunk_has_a_colour_of_its_own() {
        let o = one_of(2, trunked("cypress"));
        for shape in [&o.trees[&2].near, &o.trees[&2].lighter] {
            for (n, f) in shape.iter().enumerate() {
                let want = if n == 0 { TRUNK } else { FOLIAGE };
                assert!(
                    f.shaded == (n > 0) && close(f.colour, want),
                    "{n}: {:?}",
                    f.colour
                );
            }
        }
    }

    #[test]
    fn our_own_cypress_is_read() {
        let o = of(&assets());
        assert_eq!(o.trees.keys().collect::<Vec<_>>(), [&0, &1, &2, &6]);
        let t = &o.trees[&2];
        assert_eq!((t.near.len(), t.lighter.len()), (30, 5));
        // (the code's own dark green, before a tree's shade)
        for f in t.near.iter().chain(&t.lighter) {
            assert!(f.shaded && close(f.colour, FOLIAGE), "{:?}", f.colour);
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
            (
                cypress(|s| s.nodes.retain(|n| n.name != "lighter")),
                "no node \"lighter\"",
            ),
            (
                cypress(|s| {
                    s.nodes
                        .iter_mut()
                        .filter(|n| n.name == "near")
                        .for_each(|n| n.extras = None)
                }),
                "m7_lighter",
            ),
            (
                cypress(|s| {
                    s.nodes
                        .iter_mut()
                        .filter(|n| n.name == "near")
                        .for_each(|n| n.extras = Some(serde_json::json!({ "m7_lighter": "near" })))
                }),
                "m7_lighter",
            ),
            (
                cypress(|s| {
                    s.nodes
                        .iter_mut()
                        .filter(|n| n.name == "near")
                        .for_each(|n| n.mesh = None)
                }),
                "no triangles",
            ),
            (
                cypress(|s| s.materials[0].name = "bark".into()),
                "material \"bark\"",
            ),
            (
                cypress(|s| s.materials[0].name = "foliage_round".into()),
                "material \"foliage_round\"",
            ),
            (
                cypress(|s| s.materials[0].name = "trunk".into()),
                "no material \"foliage_cypress\"",
            ),
        ] {
            let (o, faults) = read_of(&[(Part::Ours, CYPRESS, bytes)]);
            assert!(o.trees.is_empty() && o.sum == 0, "{what}");
            assert!(
                faults.len() == 1
                    && faults[0].starts_with("overrides/ours/models/cypress.glb: ")
                    && faults[0].contains(what),
                "{what}: {faults:?}"
            );
        }
        // (one that cannot be fetched, and a second model of one kind: the first by name stays)
        let (o, faults) = read(
            &[(
                Part::Ours,
                Listed {
                    path: CYPRESS.into(),
                    bytes: 0,
                    sum: 0,
                },
            )],
            &|_, _| Err("overrides/ours/models/cypress.glb: gone".into()),
        );
        assert!(
            o.trees.is_empty() && faults == ["overrides/ours/models/cypress.glb: gone"],
            "{faults:?}"
        );
        let (o, faults) = read_of(&[
            (Part::Open, CYPRESS, good.clone()),
            (Part::Ours, CYPRESS, good),
        ]);
        assert!(
            o.trees.len() == 1
                && faults.len() == 1
                && faults[0].contains("a second model of cypress"),
            "{faults:?}"
        );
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
        let files = [
            "models/tower.glb",
            "models/cypress/near.glb",
            "cypress.glb",
            "trees.ron",
            "arco-castle.trees.tsv",
        ];
        let listed: Vec<(Part, Listed)> = files
            .iter()
            .map(|f| {
                (
                    Part::Open,
                    Listed {
                        path: f.to_string(),
                        bytes: 0,
                        sum: 0,
                    },
                )
            })
            .collect();
        let (o, faults) = read(&listed, &|_, l| panic!("{} is asked for", l.path));
        assert!(
            o.trees.is_empty() && o.sum == 0 && faults.is_empty(),
            "{faults:?}"
        );
    }

    #[test]
    fn the_sum_says_what_is_read() {
        let one = |bytes: Vec<u8>| read_of(&[(Part::Ours, CYPRESS, bytes)]).0.sum;
        let (a, b) = (
            one(cypress(|_| {})),
            one(cypress(|s| s.materials[0].colour[0] += 0.1)),
        );
        assert_ne!(a, b);
        assert_eq!(a, one(cypress(|_| {})));
        let pine = |s: &mut glb::Scene| rename(s, "umbrella-pine");
        let (two, faults) = read_of(&[
            (Part::Ours, CYPRESS, cypress(|_| {})),
            (Part::Ours, "models/umbrella-pine.glb", cypress(pine)),
        ]);
        assert_eq!(
            (two.trees.keys().copied().collect::<Vec<_>>(), faults),
            (vec![1, 2], Vec::new())
        );
        assert!(two.sum != a && two.sum != b);
    }

    /// The colours of the kinds that have a model, by the kind.
    fn colours(o: &Overrides) -> Vec<(u8, [f32; 4])> {
        o.trees.iter().map(|t| (*t.0, t.1.near[0].colour)).collect()
    }

    #[test]
    fn a_changed_file_is_taken_in_and_a_broken_one_is_not() {
        let root = crate::world_bricks::tests::scratch("look-again");
        let models = root.join("overrides/ours/models");
        std::fs::create_dir_all(&models).unwrap();
        let good = cypress(|_| {});
        let file = models.join("cypress.glb");
        std::fs::write(&file, &good).unwrap();
        let first = of(&root);
        assert!(first.trees.len() == 1 && !changed(&root));
        assert_eq!(look_again(&root), Ok(false));
        assert!(Arc::ptr_eq(&of(&root), &first));
        // (the generation is every set's: other tests may count it up too)
        let next = |what: &dyn Fn()| {
            what();
            assert!(changed(&root), "not seen");
            let before = generation();
            let said = look_again(&root);
            assert!(!changed(&root), "seen twice");
            (said, generation() > before)
        };
        // Another model in its place.
        let dark = cypress(|s| s.materials[0].colour = [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(
            next(&|| std::fs::write(&file, &dark).unwrap()),
            (Ok(true), true)
        );
        assert_eq!(colours(&of(&root)), [(2, [0.0, 0.0, 0.0, 1.0])]);
        // Bytes that are no model, and a file half written: what was read stays.
        for bad in [&b"no model"[..], &good[..good.len() / 2]] {
            let (said, _) = next(&|| std::fs::write(&file, bad).unwrap());
            assert!(said
                .unwrap_err()
                .contains("overrides/ours/models/cypress.glb"));
            assert_eq!(colours(&of(&root)), [(2, [0.0, 0.0, 0.0, 1.0])]);
        }
        // Beside a broken file another is taken in all the same.
        let palm = cypress(|s| rename(s, "palm"));
        let (said, more) = next(&|| std::fs::write(models.join("palm.glb"), &palm).unwrap());
        assert!(said.is_err() && more);
        assert_eq!(of(&root).trees.keys().collect::<Vec<_>>(), [&2, &8]);
        // Whole again; and the folder gone, which leaves the trees to the code.
        assert_eq!(
            next(&|| std::fs::write(&file, &good).unwrap()),
            (Ok(true), true)
        );
        assert_eq!(colours(&of(&root))[0], colours(&first)[0]);
        assert_eq!(
            next(&|| std::fs::remove_dir_all(root.join("overrides")).unwrap()),
            (Ok(true), true)
        );
        assert!(of(&root).trees.is_empty() && of(&root).sum == 0);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_given_folder_stands_for_every_set() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(given(&args(&["--overrides", "mine"])), Some("mine".into()));
        let dir = crate::world_bricks::tests::scratch("given");
        let root = dir.join("v12");
        crate::world_folders::made_up(&root);
        let pack = dir.join("pack.zip");
        m7_scene::brick_zip::pack(&root, &pack).unwrap();
        assert_eq!(folder_for(None, &root), Some(root.join("overrides")));
        assert_eq!(folder_for(None, &pack), None);
        let mine = assets().join("overrides");
        for set in [&root, &pack] {
            assert_eq!(folder_for(Some(&mine), set), Some(mine.clone()));
            let trees = read_for(Some(&mine), set).0.trees.len();
            assert_eq!(trees, crate::tree_models::TREES.len());
            assert!(read_for(None, set).0.trees.is_empty());
        }
        assert!(usable(&mine).is_ok());
        for no in [dir.join("none"), pack] {
            assert!(
                usable(&no).unwrap_err().contains("--overrides"),
                "{}",
                no.display()
            );
        }
        // (the folder that holds it, or one of its parts, given in its place)
        assert!(usable(&assets())
            .unwrap_err()
            .contains("osm/, open/ and ours/"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
