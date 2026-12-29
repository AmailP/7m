# The umbrella pine as a model file: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`)
> syntax for tracking.

**Goal:** Kind 1 (`umbrella-pine`) is drawn from `assets/overrides/ours/models/umbrella-pine.glb` and looks as it does now.

**Architecture:** As the round tree and the olive (`2026-12-29-tree-models-round-olive.md`, whose choices hold here): one
Blender script over `models/trees/tree.py` writes the code's own shape 1 m tall. The reader, the drawing and
`models/build.sh` take a new kind as they are. The code's shape stays for a set without the folder.

**Tech stack:** Blender 5.3.1 (Python), Rust (`m7-app`, tests alone).

**Spec:** `docs/superpowers/specs/2026-12-28-overrides-design.md` ("Models"), stage 3 (issue #184).

**Base:** `feat/tree-kinds-stage-3-round-olive` at d0576bfe (pull request #196, open). This goes up after it, with main merged.

**Who carries it out:** this session, task by task. The coordinator (feat/overrides-coordination) reviews this
plan, then the code. The user sees the pictures before the look is called done.

## The shape

From `road_view::tree`, kind 1, in shares of the height; read in the code; the code's triangles counted as drawn (the first figures, 40 and 20, were worked out and wrong).

| | |
|---|---|
| crown | a ball of radius 0.38 about 0.84, flattened to 0.35: from 0.707 to 0.973 |
| trunk | to 0.78, as in code: its top is about 0.06 inside the crown near and 0.05 in the lighter one, so it needs no lid |
| trunk's radius | `0.04 + 0.06 / 12 = 0.045` |
| near | crown 7 sides, 3 steps; trunk 4 sides: 28 + 8 = **36** triangles (code 44) |
| lighter | crown 6 sides, 2 steps; trunk 3 sides: 12 + 6 = **18** (code 24) |
| colours, sRGB | `foliage_umbrella-pine` 0.22 0.38 0.19 (linear 0.039682 0.119280 0.030074); `trunk` as in `tree.py` |

**12 m is our choice**, a round height inside the join's range for this kind (over 9 m, at most 22 m: `join::things::trees`).
The radius there is the code's, 0.54 m; a tree of 9.1 m has 0.41 m for 0.42 and one of 22 m has 0.99 m for 0.94.

**By eye, and said so.** Arco's survey does not tell pines apart, so there is no measured width to hold this against, and none
is given. A contributor's photograph of Arco (IMG_5839) shows a tree by the road that looks like an umbrella pine (species
not checked): a bare trunk under a crown that is domed and much deeper for its width than the drawn one. The foot of
its trunk is hidden, so it gives no shares of the height. The accepted look is kept; a deeper crown is the user's to choose, and
the message with the pictures says so in one line.

## Global constraints

- No push, pull request or download without the user's word. Commits: `git -c user.email=862998+AmailP@users.noreply.github.com`.
- Runs go through `scripts/slot.py`; `M7_HOME` is a scratch folder; picture runs set `M7_SNAPSHOT_AT_FRAME=999999`.
- `~/data/7m/bricks/busa-v12/v11` is read only. `~/.cache/7m-tree-kinds/` is not written: own copies go to `~/.cache/7m-umbrella-pine/`.
- `models/build.sh`, `models/trees/tree.py`, every other model's `built.txt` and every other `.glb` do not change by a byte.
- Not touched: the join, `road_view::tree`, the reader in `tree_models.rs` but for the list `TREES`.
- Nothing in `ours/` is a figure read in open data. Every figure says its basis.
- LF line endings; `cargo fmt` only on code changed.

## Review focus

1. The trunk's open top must not show at either detail (Task 1, `a_round_crown_stands_on_a_trunk_that_ends_inside_it`).
2. A folder without this file must draw the pine from code (Task 1, `every_other_tree_is_the_codes`, its folder with the cypress alone).
3. The other three kinds must not change: the cypress's hash and the shapes' tests as they are (Task 1, whole `tree_model` filter).
4. The shade from tree to tree must be this kind's, 0.9 to 1.1, not the round tree's (Task 1, `only_the_foliage_is_shaded_from_tree_to_tree`).
5. A tall pine's trunk, 5 cm thicker at 22 m than in code, must not look wrong near the road (Task 2's pictures).

---

### Task 1: The model, held to the code's shape

**Files:**
- Create: `models/trees/umbrella-pine/build/001-build.py`, `models/trees/umbrella-pine/README.md`
- Written by the build: `models/trees/umbrella-pine/built.txt`, `assets/overrides/ours/models/umbrella-pine.glb`
- Written by `m7-overrides list`: `assets/overrides/ours/files.txt`
- Modify: `crates/m7-app/src/tree_models.rs` (`TREES`, tests), `road_view.rs` (`tree_model_tests`), `overrides.rs` (tests)

- [x] **Step 1: Failing tests.** `TREES` becomes `["cypress", "round", "olive", "umbrella-pine"]`, and:
  - `a_round_crown_stands_on_a_trunk_that_ends_inside_it`: each row also carries its triangles, `[(near, trunk's), (lighter, trunk's)]`:
    `[(32, 8), (16, 6)]` for the two there, and a row `umbrella-pine`, middle 0.84, top 0.78, `[(36, 8), (18, 6)]`, the linear colour above;
  - `the_round_tree_and_the_olive_are_the_codes_shape` becomes `each_tree_with_a_trunk_is_the_codes_shape`, with a row for kind 1 at 12 m, and every row holds the code's
    triangles too: 40 and 22 for the two there, 44 and 24 for the pine;
  - `only_the_foliage_is_shaded_from_tree_to_tree`: a row `(1, "umbrella-pine", 0.9, 1.1)`;
  - `every_other_tree_is_the_codes`: the kinds left out are those of `TREES`, by `KINDS`, not numbers; the folder with the cypress alone is
    tried with 0, 1 and 6;
  - `our_own_cypress_is_read`: the kinds `[&0, &1, &2, &6]`; `the_given_folder_stands_for_every_set`: `TREES.len()`.
- [x] **Step 2: See them fail** for want of the file:
  `scripts/slot.py small cargo test --release --config profile.release.package.m7-app.codegen-units=16 -p m7-app --bin 7m -- tree_model overrides model_files placed_models`
- [x] **Step 3: The script**, as `round/build/001-build.py` with the figures above (`STEM = dict(top=.78, r=.04 + .06 / 12)`,
  `export(KEY, tree(7, 3, 4), tree(6, 2, 3), want=(36, 18))`). Build twice, `scripts/slot.py small mise run models umbrella-pine`: the same bytes.
- [x] **Step 4: The list**: `scripts/slot.py small cargo run --release -p m7-scene --bin m7-overrides -- list assets/overrides`. `git status`
  shows no other `.glb` and no other `built.txt`.
- [x] **Step 5: The README**, in the olive's order: nodes, shares of the height, the basis of each figure as said above, the trunk's
  radius at 9.1 m and 22 m, that the crown ends at 0.973 of the recorded height, one line on the turn.
- [x] **Step 6: The tests of Step 2 pass**, and `world_view:: overrides_watch::`, and `-p m7-app --test model_sources`. **Commit.**

### Task 2: Pictures, measures, documents

**Files:** `models/README.md` (two tables), `models/LICENCE.md`, `SCENE-LICENCE.md`, `docs/design.md`, `docs/developing.md`,
`docs/architecture.md`, `docs/world-publishing.md`, `CHANGELOG.md`. Not `docs/manual.md`: a player sees no difference it speaks of.

- [x] **Step 1: Pictures at Arco**, 1600x900, on `high` and on `low` (there with `--screenshot`, not `--shots`), with and without: stage 1's
  views near, road and lane, and one close to a tall pine. "Without" is a scratch folder with the three models that are there, so a pair
  differs by the pine alone. The README's `docs/img/arco-cypress.png` has a pine's crown in a corner: it is rendered again only if
  it no longer shows the game.
- [x] **Step 2: Look at every picture**, then send them to the user through feat/overrides-coordination, with the line on the crown's depth.
  The look is not called done before the user's answer.
- [x] **Step 3: Triangles**: `low_keeps_its_budget_round_real_places` with `LOW_NEAR=Arco`, with and without (it fails either way): both counts.
  **No timing**: a brick's joining reads the overrides for one checksum alone, and the last two rounds measured nothing outside the
  runs' own spread for the same kind of file. If the reviewer wants it, `measure.sh`'s pairs in an `alone` slot.
- [x] **Step 4: Documents**, with those figures: four kinds where they say three, and the pine beside the round tree and the olive. The code's triangles
  for those two are corrected on the way (36 and 18 were worked out and wrong; counted, 40 and 22): design.md, the round tree's README, the last plan. **Commit.**
- [x] **Step 5: The coordinator reviews the code.** Findings are fixed with targeted runs.
- [x] **Step 6:** Merge main once #196 is in it (until then, #196's head as it is), then `scripts/check.sh` once, last line `CHECK PASSED`, and its self-test's lines
  against main's, built apart: the same but for wall-clock times. The pull request's text in `~/.cache/7m-umbrella-pine/pull-request.md`. Report; no push.

## Review (feat/overrides-coordination, 29 December 2026)

The plan: agreed, with the trunk exact at 12 m and no timings. Documents name the photograph by what it shows, not by its file.
The code, up to b47041c1: nothing to fix.
The look: the user saw the pairs and accepted them; the flat crown stays.
