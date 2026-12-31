# Vineyards Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Land the map calls a vineyard is drawn as rows of pergola instead of orchard trees: double on level ground, single on a slope.

**Architecture:** The join gives land tagged `GROWS = VINES` a cover of its own and plants it with bays, two new kinds of tree that know which way their row runs. The game draws a bay from its model in `overrides/ours/models/`, or from the same shape in code. A places' file can call an area a vineyard.

**Tech Stack:** Rust (`m7-scene`, `m7-app`), Blender 5.3.1 for the model. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-31-vineyards-design.md`

**Branch:** `feat/vineyards`, from main 31c4ec18.

> **Changed while building:** Task 3's model files are not there. After the first pictures the contributor chose leaves painted in code (`leaves_view.rs`); the spec has it under "Decisions".
> A field cut by a brick's edge is one field, after the review. An area colours vineyards by the name `orchard`, no word of its own.

## Global Constraints

- Orchards and all other trees stay as they are to the bit. No recorded file changes. `crates/m7-physics/tests/regression.rs` is not touched.
- Double: rows 5.0 m apart, heel 0.90 m, arms 1.75 m out at 70 %, top 2.125 m; at most 28 triangles near, 14 lighter. Single: rows 3.0 m, heel 0.90 m, one arm 1.99 m out at 25 degrees, top 1.83 m; at most 16 and 8. A bay of either is 5.0 m long.
- Single where the plane through the field's ground rises 5 % or more (`const LEVEL_VINES: f64 = 0.05`, our choice).
- Each figure has its basis in the code; estimates are marked. No place is named in running code. The photograph stays out of the repository.
- Every build, test, render and model build goes through `scripts/slot.py small`, with `M7_HOME` a scratch folder. `m7-app`'s tests use `--profile quick`, `m7-scene`'s `--release`.
- Each commit has its tests and documents. Nothing is pushed or uploaded without the contributor's word.

## Review Focus

- A vineyard cut by the line between two bricks: no bay twice, none missing (Task 2).
- A field narrower than a row or shorter than a bay: no bay sticks out over a road or a neighbour; it may stay empty (Task 2).
- A vineyard on a slope: bays follow the ground, no olive crowns among them (Tasks 1 and 2).
- A terraced field: single, though each terrace is level; a field with no ground under it: none, and no panic (Task 2).
- A set without the model file: the same shape from code (Task 3).
- An area of ours called `Vineyard` over an orchard, and the other way round: only the upper one's plants (Task 4).

### Task 1: A ground of its own

**Files:** Modify `crates/m7-scene/src/format.rs`, `placed.rs` (`Tone`), `terrain.rs` (soil), `join/things.rs` (`cover`, `cover_of`, `far_cover`, the two lists of ground without lidar trees); `crates/m7-app/src/feel.rs`, `road_view.rs` (`cover_rgb`). Test `crates/m7-scene/tests/join.rs`, `road_view.rs`.

**Interfaces:** Produces `Cover::Vineyard = 11` (in `Cover::ALL`), `Tone::Vineyard` named `"vineyard"`, `fn cover_of(l: &Land) -> Cover`, `fn vines(l: &Land) -> bool` in `things.rs` (kind `ORCHARD` and `GROWS == VINES`).

- [ ] **Step 1: Failing tests.** `a_vineyard_is_ground_of_its_own`: of two like fields, one tagged `VINES`, the cells of the tagged one are `Cover::Vineyard` near and in `join::coarse`, the other's `Cover::Orchard`; a lidar top in either gives no tree. `a_vineyard_is_an_orchard_to_the_wheel`: `mu`, soil, `Feel` and `cover_rgb` equal the orchard's. `no_olives_among_the_vines`: a made slope of 30 % with a vineyard has no `Call::Olive` over it, and the same slope as an orchard has some.
- [ ] **Step 2: See them fail** for want of `Cover::Vineyard`.
- [ ] **Step 3: Build it.** `hill_cover` needs no line of its own: a kind it does not name is passed over.
- [ ] **Step 4: Pass**, with all of `m7-scene`'s tests and `m7-app`'s `road_view:: feel:: area_look`.
- [ ] **Step 5: Commit** with `docs/developing.md` (the colours' names).

### Task 2: Bays in rows

**Files:** Modify `crates/m7-scene/src/format.rs` (`Tree`, `TREE_KINDS`), `tree_rules.rs` (`NO_SHARE`), `join/things.rs`; every `Tree { .. }` literal gets `row: None`. Test `tests/join.rs`.

**Interfaces:** Produces `Tree::row: Option<[f32; 3]>`, the way of one metre along the row on the level with its rise as y; kinds `("vineyard", 10)` and `("vineyard-single", 11)`; `pub const BAYS: [[f64; 3]; 2] = [[5.0, 5.0, 2.125], [5.0, 3.0, 1.83]]` in `format.rs` (length, rows' distance, height); in `things.rs` `fn fall(land, rings: &[Vec<P2>]) -> Option<P2>`, the slope of the plane that fits the ground's nodes in a field best, as a vector uphill. A single bay's arm is on the right of `row`. `p` is the bay's middle, on the line between the ground at its two ends.

- [ ] **Step 1: Failing tests.** `a_vineyard_has_bays_in_rows`: a field 60 m by 40 m askew: all plants of kind 10, height 2.125, `row` along the longest side within 2.5 degrees, neighbours in a row 5.0 m apart within 1 cm, rows 5.0 m; no kind 4. `a_bay_keeps_to_its_field`: both ends and the middle lie in the field and clear of a road and a house by the orchard's own rule; a field 4 m by 60 m and one 3 m by 3 m do not panic and nothing leaves them. `bays_follow_a_slope`: on ground rising 0.2 along the row `row[1]` is 0.2 within 0.01 and the ends of neighbours meet within 5 cm. `two_bricks_have_one_vineyard`: a field over the line, each bay once, and the same bays as in one brick. `a_slope_has_single_pergolas`: a field at 3 % has kind 10 alone, at 8 % kind 11 alone, rows 3.0 m apart, height 1.83; the arm's side is downhill for a field that falls to each of four sides; terraces of 6 m with steps of 1.2 m between are single.
- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Build it.** The orchard's way of laying rows (longest own side, 5 degrees, the window) becomes one function that both use, with the two distances as its arguments; the orchard's draws of chance keep their order. Bays take no chance at all.
- [ ] **Step 4: Pass**, with `without_rules_the_trees_are_those_of_before` and all of `m7-scene`.
- [ ] **Step 5: Commit** with `docs/design.md` (figures and their source).

### Task 3: How a bay is drawn

**Files:** Create `models/trees/vineyard/` and `models/trees/vineyard-single/` (`build/001-build.py`, `README.md`, `built.txt` each), `assets/overrides/ours/models/vineyard.glb`, `vineyard-single.glb`. Modify `crates/m7-app/src/road_view.rs` (`tree`, `Call::to_words`, `from_words`), `assets/overrides/ours/files.txt`, `packaging/models.txt` if a test asks. Test in `road_view.rs`.

**Interfaces:** Consumes `Tree::row`, `BAYS`. A model is 1 m tall by its bay's height, x along the row, materials `foliage_KIND` and `trunk`. A stored `Call::Tree` has 6 words, and 9 with a row.

- [ ] **Step 1: Failing tests.** `a_bay_lies_along_its_row`: for rows at 0, 35 and 90 degrees and a rise of 0.2, the canopy's ends lie 2.5 m each way along `row`, at the row's rise, and its sides 1.75 m out; a single one's reaches 1.99 m to the right and nothing to the left. `a_bay_is_the_same_from_code_and_model`: corners within 1 mm at either detail; at most 28 and 14 triangles, 16 and 8 for the single one. `a_bay_is_stored_whole`: `from_words(to_words)` gives the same call, and a tree without a row still has 6 words.
- [ ] **Step 2: See them fail.**
- [ ] **Step 3: Build it.** Each arm's canopy is a `leaf` (two-sided). A post in the middle, two arms near only. `tree` takes its turn from `row` where there is one, shears by the rise, and leaves the twist out.
- [ ] **Step 4: Build the model** (`models/build.sh vineyard vineyard-single`), write the lists (`m7-overrides -- list`), and pass with `overrides:: tree_models:: built_txt`.
- [ ] **Step 5: Look at it** at the photograph's place. Commit with `docs/developing.md` (the kinds' list) and `docs/design.md` (the triangles' table).

### Task 4: `Vineyard` in a places' file

**Files:** Modify `crates/m7-scene/src/placed.rs` (`Ground`), `join/kinds.rs` (`KindArea`, `lay`), `join/things.rs` (rows under an area), `crates/m7-app/src/region_ground.rs`. Test `tests/join.rs`, `region_ground.rs`.

**Interfaces:** Produces `Ground::Vineyard`; `KindArea::grows: Option<i32>`, said as `key::GROWS`.

- [ ] **Step 1: Failing tests.** `a_file_can_say_vineyard`: read, and given to the join as `ORCHARD` with `VINES`. `the_upper_area_has_the_plants`: a vineyard of ours over a mapped orchard has bays alone inside its outline and trees alone outside; an orchard of ours over a mapped vineyard the reverse.
- [ ] **Step 2: See them fail. Step 3: Build it. Step 4: Pass**, with `yard_tests::` and `region_ground::`.
- [ ] **Step 5: Commit** with `docs/developing.md`, and there that an older game leaves such a file out.

### Task 5: The Busa, looked at and measured

- [ ] **Step 1: The real bricks.** With the prints of the last change (`zz_prints`, not committed): the coast's bricks are main's; in the Busa trees, ground and the far picture change alone.
- [ ] **Step 2: Measure** before and after, one `alone` slot: joining time and trees of brick 4782114, `low`'s triangles round Arco.
- [ ] **Step 3: Pictures**, before and after, `high` and `low`: the photograph's place, a hillside vineyard, one at 3 to 7 % where the two meet, from above. Look at each. Show the contributor; the look waits for his word.
- [ ] **Step 4:** `docs/manual.md`, `CHANGELOG.md`; README pictures that show a vineyard, rendered again.
- [ ] **Step 5: Review** by somebody who did not write it, then latest main, the fixed list of `docs/submitting-a-pull-request.md`, `m7-cells`' tests, the change's own with `M7_WORLD`. The pull request's text says that `overrides/` is to be uploaded for the model, together with the forecourt's file.
