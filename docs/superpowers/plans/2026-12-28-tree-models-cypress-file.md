# The cypress as a model file: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`)
> syntax for tracking.

**Goal:** The slender cypress is a `.glb` built by a Blender script in the repository, held to its
sources and to its shape by tests. The game does not draw it yet.

**Architecture:** `models/build.sh` learns a second family beside the cars, the trees
(`models/trees/<key>/`), and builds `assets/models/trees/<key>.glb` with a `built.txt`, as it does
for a car. A test-only module of the game reads the file with the cars' own reader and holds it to
the shape. Nothing is compiled into the game and nothing is drawn from the file: that is the next
part of stage 1, which waits for pull request #173.

**Tech stack:** Blender 5.3.1 (Python), POSIX sh, Rust (`m7-app`, tests only).

**Spec:** `docs/superpowers/specs/2026-12-28-overrides-design.md` ("Models", "The cypress", stage 1).
This plan is the part of stage 1 that does not touch the scene bricks' reading.

**Base and branch:** `origin/main` (22c6d047 or later), a branch `feat/tree-model-cypress` in its
own worktree. Commits carry `git -c user.email=862998+AmailP@users.noreply.github.com`.

## Global constraints

- `cargo build --release --workspace` gives no warnings.
- No new dependency. Scripts and lists keep LF line endings. `cargo fmt` only on code changed.
- No image in a model: plain surfaces. No `.blend` is tracked. No tracked file under `models/` or
  `assets/models/` names a folder of a machine (`crates/m7-app/tests/model_sources.rs`).
- Every figure says its basis in the script and in the model's README; what is assumed is flagged.
- The project's own words: no maker's or product's name. Place names are welcome.
- The cars' files in `assets/models/` do not change by a byte. La Scheggia's regression and the
  self-test are not touched by this plan and are not re-recorded.
- One build or test run at a time, also beside other agents. `M7_HOME` is a scratch folder and
  `M7_SCENES=$PWD/assets/scenes` for every cargo test.
- Nothing is pushed and no pull request is opened without the user's word.
- The tree is built 1 m tall and holds two shapes. Near: six sides, rings at 0.03, 0.30 and 0.70 of
  the height with radii of 0.045, 0.075 and 0.050, a point at 1.0; 30 triangles. Lighter: five
  sides, one ring at 0.08 with a radius of 0.075, a point at 1.0; 5 triangles.

## Review focus

1. `models/build.sh` is an `in` line of every car's `built.txt`: changing it makes every car's list
   stale. All cars are built again and their `.glb` must come out the same bytes (Task 1, steps 7
   and 8).
2. A name that is neither a car nor a tree: exit 2 and a line that lists both (Task 1, step 9).
3. `models/build.sh --check` also builds and compares the tree (Task 1, step 9).
4. The tree's file is the same bytes when built twice (Task 1, step 6).
5. A tree script changed without a new build, or a `.glb` changed by hand, fails
   `built_txt_holds_the_files` (Task 1, step 1 puts the tree into that test).

---

### Task 1: The cypress built by `models/build.sh`

**Files:**
- Create: `models/trees/cypress/build/001-build.py`
- Create (written by the build): `models/trees/cypress/built.txt`, `assets/models/trees/cypress.glb`
- Create: `crates/m7-app/src/tree_models.rs`
- Modify: `crates/m7-app/src/main.rs` (one line: `#[cfg(test)] mod tree_models;`, beside `mod models;`)
- Modify: `crates/m7-app/src/model_files.rs` (the test `built_txt_holds_the_files`)
- Modify: `models/build.sh`
- Modify (written by the build): every `models/cars/<car>/built.txt`

**Interfaces:**
- Consumes: `crate::models::read(file: &str, bytes: &[u8], contract: &Contract) -> Result<ModelFile,
  ModelError>`; `ModelFile::node(&self, name) -> Option<&Node>`; `Node { mesh: Triangles { pos, nor,
  .. }, extras, .. }` (corners in the game's axes, Y up); `model_contract::{Contract, MaterialIs}`.
- Produces: `tree_models::TREES: [&str; 1]` (`["cypress"]`) and `tree_models::contract(key: &'static
  str) -> Contract`, for the part of stage 1 that draws the file. The file's form: a root empty
  named by the key, two mesh nodes below it, `near` and `lighter`, at the root's place; the custom
  property `m7_lighter = "lighter"` on `near`; one material, `foliage_cypress`.

- [ ] **Step 1: Write the failing tests**

`crates/m7-app/src/tree_models.rs`:

```rust
//! The trees' model files (`assets/models/trees/<key>.glb`, built by `models/build.sh` from
//! `models/trees/<key>/`): what such a file must hold. The game does not draw them yet
//! (docs/superpowers/specs/2026-12-28-overrides-design.md).

use crate::model_contract::{Contract, MaterialIs};

/// The kinds of tree that have a model file.
pub(crate) const TREES: [&str; 1] = ["cypress"];

/// What a tree's file must hold: its root by the kind's key, the shape drawn near and the lighter one.
pub(crate) fn contract(key: &'static str) -> Contract {
    Contract { root: key, parts: vec!["near", "lighter"], may: vec![], repeats: vec![], also: |_| false, materials: |_| Ok(MaterialIs::Fixed) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{self, ModelFile, Node};

    fn file(key: &'static str) -> ModelFile {
        let name = format!("trees/{key}.glb");
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models").join(&name);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        models::read(&name, &bytes, &contract(key)).unwrap_or_else(|e| panic!("{e}"))
    }

    /// The (height, radius) of a node's corners, each pair once, lowest first.
    fn rings(n: &Node) -> Vec<(f32, f32)> {
        let round = |v: f32| (v * 1e4).round() / 1e4;
        let mut all: Vec<(f32, f32)> = n.mesh.pos.iter().map(|p| (round(p[1]), round(p[0].hypot(p[2])))).collect();
        all.sort_by(|a, b| a.partial_cmp(b).unwrap());
        all.dedup();
        all
    }

    #[test]
    fn the_cypress_is_the_slender_spindle_and_its_lighter_cone() {
        let f = file("cypress");
        let (near, lighter) = (f.node("near").unwrap(), f.node("lighter").unwrap());
        assert_eq!((near.mesh.pos.len() / 3, lighter.mesh.pos.len() / 3), (30, 5));
        assert_eq!(rings(near), [(0.03, 0.045), (0.3, 0.075), (0.7, 0.05), (1.0, 0.0)]);
        assert_eq!(rings(lighter), [(0.08, 0.075), (1.0, 0.0)]);
        let says = near.extras.as_ref().and_then(|e| e.get("m7_lighter")).and_then(|v| v.as_str());
        assert_eq!(says, Some("lighter"));
        assert_eq!(f.materials.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["foliage_cypress"]);
        for n in [near, lighter] {
            for (t, nor) in n.mesh.pos.chunks_exact(3).zip(n.mesh.nor.chunks_exact(3)) {
                let (x, z) = ((t[0][0] + t[1][0] + t[2][0]) / 3.0, (t[0][2] + t[1][2] + t[2][2]) / 3.0);
                assert!(nor[0][0] * x + nor[0][2] * z > 0.0, "{}: a face looks inward", n.name);
            }
        }
    }
}
```

In `built_txt_holds_the_files` (`model_files.rs`), each entry of the list becomes the model's
folder and its file: the cars' `(format!("models/cars/{key}"), format!("cars/{key}.glb"))`, the
parked kinds' likewise, and chained after them
`crate::tree_models::TREES.map(|k| (format!("models/trees/{k}"), format!("trees/{k}.glb")))`. The
list is then `{folder}/built.txt` and the scripts those of `{folder}/build`. Nothing else in the
test changes.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --release -p m7-app -- tree_models:: built_txt`
Expected: both fail, the first with `assets/models/trees/cypress.glb: No such file`, the second
with `models/trees/cypress/built.txt: begins ""`.

- [ ] **Step 3: `models/build.sh` knows the trees**

- `TREES="cypress"`, and `ALL` stays the cars. A run without a name, and `--check`, take
  `$ALL $TREES`.
- `dir_of NAME` prints `models/cars/NAME` or `models/trees/NAME`; `sources`, `build` (`K=`) and
  `keep` (where `built.txt` goes) use it.
- `out_of cypress` is `trees/cypress.glb`. `reads cypress` prints nothing: a tree has no starting
  file.
- `known` takes a car or a tree; otherwise `build.sh: no model 'NAME' (the cars: ...; the trees:
  ...)` and exit 2.
- `build cypress`: `b --python $K/build/001-build.py -- - $T -`, then
  `cp $T/cypress.glb $T/game.glb`.
- The header's comment says cars and trees. `--open` stays the cars'.

- [ ] **Step 4: Write `models/trees/cypress/build/001-build.py`**

- It begins as a car's script does: a header comment with what it is, how it is run, and where
  every figure comes from (below); then `exec` of `models/shared/helpers.py`, found from the
  script's own place. Arguments after `--`: `- OUT -`.
- Axes: Z up, metres, the tree's foot at the origin, 1 m tall.
- `PROFILE_NEAR = ((.03, .045), (.30, .075), (.70, .050))`, `SIDES_NEAR = 6`;
  `PROFILE_LIGHTER = ((.08, .075),)`, `SIDES_LIGHTER = 5`; `TIP = 1.0`.
- `crown(profile, sides) -> Part`: for each side `i`, the angle `2 * pi * i / sides` from +X; a
  quad between each two rings one over the other; a triangle from the top ring to the tip. No face
  under the lowest ring. Faces are flat (not smooth) and look outward.
- `NEW_MATS["foliage_cypress"] = ((.15, .29, .15), 0.0, 1.0)`: the colour of kind 2 in
  `road_view::tree`, as that code has it. Before writing it, read how `tree` hands that colour to
  the mesh (`shade`, the builder's `colour`): if it is not linear, convert it and say so in the
  comment.
- `main()`: a root empty `cypress`; `to_obj("near", crown(...), tri=True)` and
  `to_obj("lighter", ...)` as its children at its place (not `finish`, which dissolves and cuts
  the faces anew); `near["m7_lighter"] = "lighter"`; it stops with a message unless `near` has 30
  triangles and `lighter` 5 (`tris_of`); it writes `OUT/cypress.glb` with
  `bpy.ops.export_scene.gltf(filepath=..., export_format="GLB", export_extras=True)`.
- The figures' basis, for the header: the widths are those of the closed pull request #172: seven
  cypresses on Arco's castle rock, measured by eye in a photograph of ours (24 December 2026,
  about 850 m away), 16 to 19 m tall and 0.12 to 0.21 of their height across, about 0.15 in the
  middle; held against the Province of Trento's lidar (0.5 m, CC BY 4.0), where 52 likely tops
  have a median crown radius of 0.076 of their height at 0.6 of it. The foot, the shoulder and the
  level of the widest ring are estimates by eye. The photograph is not in the repository.

- [ ] **Step 5: Build the tree**

Run: `models/build.sh cypress`
Expected: `built cypress in target/models/cypress`, then `kept assets/models/trees/cypress.glb and
models/trees/cypress/built.txt`.

- [ ] **Step 6: It is the same bytes twice**

Run: `shasum -a 256 assets/models/trees/cypress.glb; models/build.sh cypress; shasum -a 256
assets/models/trees/cypress.glb`
Expected: the same checksum twice.

- [ ] **Step 7: Build the cars again, as `build.sh` is one of their sources**

Run: `models/build.sh`
Expected: `built` and `kept` for every car and for the cypress; about a minute and a half.

- [ ] **Step 8: No car's file changed**

Run: `git status --short assets/models models`
Expected: `assets/models/trees/` and `models/trees/` new; each `models/cars/<car>/built.txt`
modified, in its `models/build.sh` line alone (`git diff models/cars` shows one changed line a
file); no `.glb` of a car listed. If a car's `.glb` differs, stop and report: do not commit it.

- [ ] **Step 9: The script's own answers**

Run: `models/build.sh nosuch; echo $?` Expected: the line naming the cars and the trees, then `2`.
Run: `models/build.sh --check` Expected: a `same` line for every file, among them
`same  assets/models/trees/cypress.glb`, and exit 0.

- [ ] **Step 10: The tests pass**

Run: `cargo test --release -p m7-app -- tree_models:: built_txt` and
`cargo test --release -p m7-app --test model_sources`
Expected: all pass. If `models::read` refuses the file for a rule that is a car's alone, stop and
report what it says: the reader is not loosened in this plan.

- [ ] **Step 11: Commit**

```bash
git add models/build.sh models/trees models/cars/*/built.txt assets/models/trees \
  crates/m7-app/src/tree_models.rs crates/m7-app/src/main.rs crates/m7-app/src/model_files.rs
git -c user.email=862998+AmailP@users.noreply.github.com commit -m "The slender cypress as a model file, built by models/build.sh"
```

### Task 2: The documents

**Files:**
- Create: `models/trees/cypress/README.md`
- Modify: `models/README.md`, `models/LICENCE.md`, `docs/developing.md`, `CHANGELOG.md`

**Interfaces:**
- Consumes: the file's form and the figures of Task 1.
- Produces: nothing for another task.

- [ ] **Step 1: `models/trees/cypress/README.md`**

What the model is; the two shapes with their figures and triangle counts; where every figure comes
from (Task 1, step 4, last point) and what is an estimate; how it is built (`models/build.sh
cypress`); that the game does not draw it yet and which note says how it will.

- [ ] **Step 2: `models/README.md`**

A section "The trees" after the cars' table: one row, the cypress, with its folder; in "Building a
car", that `models/build.sh` builds the trees too, that a tree has no starting file, and the form
of a tree's file (root by the key, `near`, `lighter`, `m7_lighter`).

- [ ] **Step 3: `models/LICENCE.md`, `docs/developing.md`, `CHANGELOG.md`**

The licence's first paragraph names the trees beside the cars. In `docs/developing.md`, beside
"Car models as GLB files": two sentences on `assets/models/trees/` (built, tracked, not read by the
game yet) with the link to the design note. In `CHANGELOG.md` under "Unreleased": one line.

- [ ] **Step 4: The docs hold to the tests**

Run: `cargo test --release -p m7-app --test model_sources`
Expected: pass (no machine's folder named in the new files).

- [ ] **Step 5: Commit**

```bash
git add models/trees/cypress/README.md models/README.md models/LICENCE.md docs/developing.md CHANGELOG.md
git -c user.email=862998+AmailP@users.noreply.github.com commit -m "Docs: the trees' model files"
```

## After the tasks

A separate reviewer reads the change; its findings are fixed with the targeted runs above. Then,
with the latest main merged, the project's full list runs once (`AGENTS.md`, "Running and
checking"). No picture changes: the game looks as before.

## Not in this plan

The library and the catalogue, the open side's command, `overrides/` in a set and in the game's
reader, and drawing the cypress from its file: the rest of stage 1, planned on pull request #173
once it is merged.
