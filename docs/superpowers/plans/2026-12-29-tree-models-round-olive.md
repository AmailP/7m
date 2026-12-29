# The round tree and the olive as model files: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`)
> syntax for tracking.

**Goal:** Kinds 0 (`round`) and 6 (`olive`) are drawn from `assets/overrides/ours/models/{round,olive}.glb`,
as kind 2 is from `cypress.glb`, and look as they do now.

**Architecture:** A tree's file may have two materials, `foliage_<key>` (shaded from tree to tree) and `trunk`
(not shaded); `TreeModel` holds triangles with their colour and whether they are shaded. Two Blender scripts,
over one step for crown and trunk that only trees read (`models/trees/tree.py`), write the code's own shapes 1 m tall. The code's shapes stay for a
set without the folder.

**Tech stack:** Blender 5.3.1 (Python), POSIX sh, Rust (`m7-app`).

**Spec:** `docs/superpowers/specs/2026-12-28-overrides-design.md` ("Models"), stage 3 (issue #184), its last line.

**Base:** `feat/overrides-read-stage-1-cypress-drawn` at 1c7cbfe0; it goes up first, and is merged again if it moves.

**Who carries it out:** this session, task by task. The coordinator (feat/overrides-coordination) reviews this
plan, then the code. The user sees the pictures before the look is called done.

## What was measured, and what follows

All of it read or run on 29 December 2026. The measuring script is in `~/.cache/7m-tree-kinds/crowns.py`, outside
the repository; it calls the survey's own `trees.py`.

**Crown width.** The survey's measure (the circle of the area over 0.6 of the height), over the height, on the castle
rock (LiDAR PAT, 0.5 m, CC BY 4.0). "Own cells" leaves out what is nearer to another top.

| | trees | height, median [m] | survey's measure, quartiles | own cells, quartiles | the code's shape, same measure |
|---|---:|---:|---|---|---:|
| round | 559 | 7.6 | 0.27 / **0.33** / 0.40 | 0.21 / 0.27 / 0.34 | about 0.34 |
| olive | 894 | 5.3 | 0.38 / **0.45** / 0.52 | 0.26 / 0.31 / 0.39 | about 0.38 |

(The survey lists 579 and 931: 57 whose window leaves the box are not in the table. The first measure takes in
neighbours' crowns, so it errs wide; the second cuts crowns that touch, so it errs narrow. The kinds were told
apart by this same width, so the table cannot prove a kind, only say how wide what we call one is. The code's
column is worked out from its rings.)

**So no proportion changes.** The round crown is on the median, the olive's between the two measures. Two things the
lidar shows are left as they are and written in the READMEs: real crowns are narrower at 0.75 of the height (own
cells: 0.19 and 0.22; code: about 0.34 both), and the drawn crown ends at 0.957 (round) and 0.902 (olive) of
the tree's height, so a drawn olive is a tenth lower than its record. The look is the accepted one; raising
the olive is a choice for the user, not made here.

**Triangles.**

| | code near | model near | code lighter | model lighter |
|---|---:|---:|---:|---:|
| round over 2.5 m | 36 | **32** | 18 | **16** |
| round up to 2.5 m | 24 | **32** | 10 | **16** |
| olive | 36 | **32** | 18 | **16** |

(Corrected later the same day: the code's figures over 2.5 m were worked out and wrong. Counted as drawn they are 40 near and 22 lighter,
since each end of its trunk is a fan about a middle point.)

The models leave out the trunk's two caps: one is under the ground, the other inside the crown.

**Nothing makes an olive of kind 6 today.** `m7_scene::join::things::trees` gives kinds 0 to 4 only, so
`olive.glb` is read and tested but no set of bricks draws it until stage 3's rules by area. This is said in the
CHANGELOG and the design text, and Task 4 says how it is pictured all the same.

## What a model cannot copy, and the choice made

1. **The trunk's radius** (`0.03 h + 0.05`, `0.04 h + 0.05`) becomes a share of the height, exact at the survey's median
   height: round `0.03 + 0.05 / 7.6 = 0.0366`, olive `0.04 + 0.05 / 5.3 = 0.0494`. A round tree of 3 m has a trunk of
   0.11 m for 0.14, one of 15 m has 0.55 for 0.50.
2. **Round trees up to 2.5 m: one shape, with its trunk.** The code draws no trunk there, but its crown begins at
   0.243 of the height: at 2 m it hangs 0.39 m over the ground. The model's trunk closes that gap. Only
   the join's filler (`things.rs`, "Something flat stands in the lidar") gives such heights, 1.75 to 2.5 m. No
   second pair of nodes chosen by height: more file, more reader, for few trees. Task 4 pictures one of 2 m both ways.
3. **The shade from tree to tree** keeps each kind's own spread: 0.88 + 0.24 jit for the round tree (and the orchard's, kind 4), 0.9 +
   0.2 jit for the others. It stays in `road_view::tree`, by the kind; a file does not say it.
4. **The trunk turns with the crown**; in code it does not. Not visible on a trunk of four sides.
5. **The olive's trunk goes to 0.34 of the height**, not 0.30: without its cap, the lighter trunk's corners (0.0494) would
   stand at the crown's skin there (about 0.049 at 0.30). The part above 0.30 is inside the crown.

## Global constraints

- No push, pull request or download without the user's word. Commits: `git -c user.email=862998+AmailP@users.noreply.github.com`.
- Runs go through `scripts/slot.py` (`small` targeted and model builds, `full` for `scripts/check.sh`, `alone` for timings);
  `M7_HOME` is a scratch folder; picture runs set `M7_SNAPSHOT_AT_FRAME=999999`.
- `~/data/7m/bricks/busa-v12/v11` and `~/data/7m/busa` are read only.
- No `.glb` that is there today changes by a byte. The cars' and the castle's `built.txt` do change once more, in their line for
  `models/build.sh` alone. It is the last time for a new tree: from here on the script finds the trees by their folders and
  names none, so a tree still to come changes no other model's list (the review's point; Task 2 holds it).
- Nothing copied or traced, no image in a model. Every figure says its basis, and what is by eye says so.
- Not touched: the join, `placed.rs`, `landmark_models.rs`, the code's shapes in `road_view::tree`.
- No new dependency; LF line endings; `cargo fmt` only on code changed.

## Review focus

1. The cypress must draw the same mesh as before the reader changed (Task 1, `the_cypress_is_drawn_as_before`).
2. A file with a material the reader does not know, or with a trunk and no foliage, is refused by name and the tree is
   drawn from code (Task 1).
3. A trunk without caps must not show its open top at either detail (Task 2, `the_trunk_ends_inside_the_crown`).
4. A round tree of 2 m stands on the ground (Task 3's test at 2 m, and Task 4's picture).
5. A folder with one of the three files, or none, draws the others from code (Task 3).
6. A new folder under `models/trees/` changes no other model's `built.txt` (Task 2, `a_tree_is_in_no_other_models_list`).

---

### Task 1: A tree's file with a trunk

**Files:** `crates/m7-app/src/tree_models.rs`, `crates/m7-app/src/road_view.rs`, `crates/m7-app/src/overrides.rs` (tests and
their helpers), `crates/m7-app/src/world_view.rs` and `overrides_watch.rs` only if their tests need the helpers' new form.

**Interfaces, produced:**

```rust
/// A triangle of a tree's model.
pub(crate) struct Face {
    pub at: [[f32; 3]; 3],
    /// sRGB, as `MeshBuilder::colour`.
    pub colour: [f32; 4],
    /// Whether the colour is shaded from tree to tree (foliage) or not (the trunk).
    pub shaded: bool,
}
pub(crate) struct TreeModel { pub near: Vec<Face>, pub lighter: Vec<Face> }
/// The material of a tree's trunk; its foliage's is `foliage_<key>`.
pub(crate) const TRUNK: &str = "trunk";
```

- [ ] **Step 1: Hold today's cypress.** On the unchanged code, add `the_cypress_is_drawn_as_before` to `tree_model_tests`:
  FNV-1a over the bits of `pos`, `nor` and `col` of `drawn(Some(assets), low, 2)` for `low` false and true, against two
  constants recorded from this first run. It passes before and after the change.
- [ ] **Step 2: Failing tests**, in `overrides.rs` and `tree_models.rs`, on the repository's cypress changed through `glb::Scene`:
  - a second material `trunk` given to some triangles: those faces have its colour and `shaded == false`, the rest
    the foliage's and `shaded == true`;
  - refused, with the file's name and this text: a material of any other name (`material "bark"`), a file with `trunk`
    alone (`no material "foliage_cypress"`), another kind's foliage under this root (`material "foliage_round"`).
    They take the place of the case "one material" in `a_model_that_does_not_read_is_left_out_and_said`;
  - `drawn`: two trees with different `k` have the same trunk colour and different foliage colours.
- [ ] **Step 3: Run them, see them fail.**
  `scripts/slot.py small cargo test --release --config profile.release.package.m7-app.codegen-units=16 -p m7-app --bin 7m -- tree_model overrides`
- [ ] **Step 4: Implement.** `tree_model(file, bytes, key)` keeps its signature. It checks the materials' names after
  `models::read` (`Contract::materials` is a plain `fn` and cannot know the key) and takes each triangle's from
  `Triangles::material`. In `road_view::tree` the model's branch sets `b.colour` per face, with the spread of choice 3.
  The tests' helper that renames the cypress to another kind renames its material too.
- [ ] **Step 5: Run them, and `world_view:: overrides_watch::`: all pass. Commit.**

### Task 2: The two models

**Files:**
- Create: `models/trees/tree.py`, `models/trees/{round,olive}/build/001-build.py`, `models/trees/{round,olive}/README.md`
- Written by the build: `models/trees/{round,olive}/built.txt`, `assets/overrides/ours/models/{round,olive}.glb`, every other `built.txt`
- Written by `m7-overrides list`: `assets/overrides/ours/files.txt`
- Modify: `models/build.sh`: `TREES` is every folder `models/trees/<key>/` with a `build/001-build.py`, in the order of the names
  (`known`, the build of all and `--check` follow it); `reads` gives `models/trees/tree.py` for a tree whose script names it.
  Modify `crates/m7-app/src/model_files.rs` (`built_txt_holds_the_files`: that line for those trees), `crates/m7-app/src/tree_models.rs` (`TREES`, tests),
  `crates/m7-app/src/overrides.rs` (`our_own_cypress_is_read` and the counts in `the_given_folder_stands_for_every_set`)

**Interfaces, produced** (`models/trees/tree.py`, read after `helpers.py`; the cypress's script does not use it and does not change):

```python
def crown(part, at, r, flat, sides, rings, material): ...   # the code's `blob`: rings by angle from pole to pole, every other one turned half a side
def trunk(part, top, r, sides, material): ...               # open at both ends, foot at 0
def export(key, near, lighter, want): ...                   # root, nodes, m7_lighter, triangle counts checked, OUT/<key>.glb
```

| | trunk: top, radius | crown: middle, radius, flattening | near | lighter |
|---|---|---|---|---|
| round | 0.40, 0.0366 | 0.60, 0.42, 0.85 | 6 sides, 3 steps; trunk 4 sides | 5 sides, 2 steps; trunk 3 sides |
| olive | 0.34, 0.0494 | 0.58, 0.46, 0.70 | the same | the same |

Colours, sRGB from `road_view::tree`, written linear: `foliage_round` 0.26 0.40 0.18, `foliage_olive` 0.40 0.46 0.33, `trunk`
0.40 0.30 0.20; not metallic, fully rough. Triangles are given one by one, with the code's diagonals, so that Blender
chooses none. Corners are worked out in the game's axes and put into Blender's as (−z, −x, y), what the exporter and
`glb::axes` undo, so a side lies where the code has it.

- [ ] **Step 1: Failing tests** in `tree_models.rs`, for both files: 32 and 16 triangles; the materials' names and linear
  colours; nodes at the root's origin; flat faces that look outward (crown: from its middle; trunk: from the axis);
  `the_trunk_ends_inside_the_crown`: the trunk's top corners are inside every face of the crown, at both details.
  And in `model_files.rs`, `a_tree_is_in_no_other_models_list`: `TREES` is the folders of `models/trees/`; `models/build.sh` holds
  no tree's key; no list of a car or a landmark has a line under `models/trees/`, and a tree's has none there but its own
  folder's and `tree.py`.
- [ ] **Step 2: See them fail** (no file). Same command, filter `tree_model`.
- [ ] **Step 3: Write the scripts and `build.sh`'s line; build twice** (`scripts/slot.py small mise run models round olive`):
  the two `.glb` are the same bytes both times.
- [ ] **Step 4: Build everything** (`scripts/slot.py small mise run models`), then
  `scripts/slot.py small cargo run --release -p m7-scene --bin m7-overrides -- list assets/overrides`.
  `git status` shows no `.glb` modified, only the two new ones, and each older `built.txt` differs in one line.
  Then the check itself: a scratch copy of the olive's folder under another key, built by name, changes no other list; it is removed.
- [ ] **Step 5: READMEs**: nodes, rings, counts, the basis of each figure, the table above with its limits, the trunk's radius at 3 m and 15 m
  against the code's, and that the drawn olive ends at 0.902 of its recorded height.
- [ ] **Step 6: Tests pass** (`tree_model overrides built_txt no_model_file`), and `cargo test -p m7-app --test model_sources`. **Commit**, and tell the
  stream feat/landmarks-points-stage-2-landmarks-in-the-world what changed in `build.sh` (it edits it too; no wake).

### Task 3: Drawn as the code draws them

**Files:** `crates/m7-app/src/road_view.rs` (`tree_model_tests`).

- [ ] **Step 1: Tests**, with the repository's folder:
  - `the_round_tree_and_the_olive_are_the_codes_shape`: at 7.6 m and 5.3 m, at both details, the crown's corners of the model and
    of the code are the same set within 3 mm, the colours the same within 1e-3 for the same `k`, and the trunk's
    corners stand at the code's radius within 3 mm;
  - at 2 m the round tree from the model has a corner at its base's height; from code its lowest is over 0.4 m above it;
  - `every_other_tree_is_the_codes` leaves out the kinds of `TREES`, not kind 2 alone; and with only `cypress.glb` read,
    kinds 0 and 6 are the code's.
- [ ] **Step 2: Run** `tree_model world_view:: overrides`. A difference of shape is a fault of Task 2's scripts and is mended there.
- [ ] **Step 3: The game itself**: build it, `--selftest` before (from 1c7cbfe0) and after: the same lines but for
  wall-clock times. **Commit.**

### Task 4: Pictures, measures, documents

**Files:** `models/README.md`, `docs/design.md`, `docs/developing.md` ("A kind of tree gets a model": one or two materials),
`docs/architecture.md` and `docs/world-publishing.md` (they name the cypress as the only file), `docs/manual.md` only where it
says which trees have a model, `CHANGELOG.md`; `README.md`'s picture only if it no longer shows the game.

- [ ] **Step 1: Pictures at Arco**, with and without `--overrides`, 1600x900, stage 1's views and one close to round trees, on
  `high` and on `low`. The "without" keeps the cypress: a scratch folder with `cypress.glb` alone, so a pair
  differs by this change only.
- [ ] **Step 2: The olive, and a round tree of 2 m.** No set has either to show, so a throwaway build, never committed, reads
  kind 0 as 6 (and, for the second, sets the height to 2 m) at the head of `road_view::tree`; both pictures of a pair come
  from that same build. They are labelled as such.
- [ ] **Step 3: Look at every picture**, put them in `~/.cache/7m-tree-kinds/`, and send them to the user through
  feat/overrides-coordination, with one line that says the olive ends a tenth under its recorded height, as in code. The look is not called done before the user's answer.
- [ ] **Step 4: Measures**: `low_keeps_its_budget_round_real_places` at Arco with and without (it fails either way, over the limit
  before this work: the two counts are reported, and that round trees up to 2.5 m go from 24 to 32 and from 10 to 16); a brick's joining time and memory as in `docs/design.md`'s table, one
  run each, `scripts/slot.py alone`.
- [ ] **Step 5: Documents**, with those figures. **Commit.**
- [ ] **Step 6: The coordinator reviews the code.** Findings are fixed with targeted runs.
- [ ] **Step 7:** Merge stage 1's branch and main as they are then, `scripts/check.sh` once, last line `CHECK PASSED`. Report; no push.

## Review (feat/overrides-coordination, 29 December 2026)

Nothing that must be fixed. Low round trees have one shape with its trunk: agreed. The olive keeps the code's height: agreed, named in
the README and with the pictures. The one point asked for, that a new tree changes no other model's list, is in Task 2.

After the merge of #191, whose `ours/` holds no figure read in open data: the heights at which the trunks are the code's are our
own choice, 7.5 m and 5 m (radii 0.0367 and 0.0500), in the place of the survey's medians, 7.6 m and 5.3 m (0.0366 and 0.0494), which
they are only held against. The figures above are the first ones. For the same reason `build.sh` stays main's but for two lines.
