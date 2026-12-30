# Trees by area, and trees one by one Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An area written in `overrides/ours/trees.ron` says which kinds of tree grow there and in what shares, and a place's file gives the trees of an outline one by one from a list, so that the kinds no set draws today (olive, citrus, palm, broom, reeds) can stand in the world.

**Architecture:** Two small readers in `m7-scene` (the rules, a list). The join asks them where it gives a top its kind and where it finds its tops (`join::things::trees`), through `join::Records`, as it is told what is kept clear today. The game reads the rules with a set's places and a list when a brick it reaches is first joined, as a landmark's model is. Without rules and lists every tree is the one of today, to the bit.

**Tech Stack:** Rust (`m7-scene`, `m7-app`), `ron`/`serde` as `placed.rs` uses them. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-28-overrides-design.md`, "Tree rules" (stage 3; issue #184). The kinds' models are on main or in #210; this is the rest of the stage.

**Branch:** a new one from main, once the merge train (#206 with #209 and #210) is merged: it works in `overrides.rs` and `world_folders.rs` beside what those bring. Until then the plan is reviewed by its builder, read only.

## Global Constraints

- **Without rules and lists, nothing changes.** A set without `trees.ron` and without a `trees` section gives the same trees, kinds, places and heights to the bit. `7m --selftest` prints main's lines; `crates/m7-physics/tests/regression.rs` is not touched.
- **The default stays in code** (the owner's answer): in woods 12 % cypress, of the tops over 9 m 45 % umbrella pine, the rest round; low tops scrub; rows in orchards.
- **A tree has one kind in every brick and every run:** the draw is the one of today, by the top's own node.
- **No place is named in the running code** (`place_names_tests.rs`).
- **Nothing in `ours/` is a figure read in open data;** a list read in a lidar lies in `open/` with its credit (Arco's is there).
- **Every figure says where it comes from;** a choice of ours is flagged as one.
- **Checks:** targeted runs through `scripts/slot.py` (AGENTS.md, "Running and checking"; the quick profile for `m7-app`); one full round after the review, with the latest main. The slow street drives with `M7_WORLD` and `VILLAGE_NEAR` are owed, since the join changes: say what they gave.
- **Nothing is pushed.** The coordinator pushes on the user's word. Pictures go to the user before a look is called done.

## The decisions this plan takes (the spec leaves them open)

| | Decision | Why |
|---|---|---|
| D1 | The kinds' names and numbers are one table in `m7-scene` (`format::TREE_KINDS`, the ten of `tree_models::KINDS`, which becomes its re-export). | the readers and the join need the names; the game must not have a second table |
| D2 | A share is a number from 0 to 100, in percent; an area's shares sum to 100 at the most. `scrub` and `orchard` take no share (a fault): low tops and orchard rows stay as they are. Any other kind may. | the spec; scrub and rows are not drawn by chance |
| D3 | `on: Woods` (the default) reaches the tops that are not low where the ground's kind is trees; `on: Any` reaches every top that is not low, whatever the ground's kind. | the spec's call |
| D4 | The kind of a top an area reaches: the area's shares, and for the rest the default's odds for that top (they depend on its height) among the kinds the area does not name, made to sum to the rest. One draw decides, the one of today (`r`), with the kinds in the order of their numbers, the area's first. | "the rest keep the default's proportions among themselves" |
| D5 | Where areas lie over each other the smaller has the word, whole: no mixing and no fade. Order as the ground's look has it (size, then file's place). | the spec; one order for every brick |
| D6 | Inside a list's outline no tree comes from the lidar (neither from a top nor from the growth the second loop finds); orchard rows, which are the map's, stay. Each tree of the list stands at its place with its height (held to 0.8 to 22 m, as a top's is) and its kind, where a tall top could stand (`clear(p, 1.5)`): not on a road, a house, a wall, water, or what is kept clear for a landmark. | the spec: "the outline whose lidar tops it takes the place of" |
| D7 | A listed tree belongs to the brick whose cell holds its place, so it stands once. One that lies outside its list's outline is left out, and the list says how many in one line of the log. | bricks agree |
| D8 | `trees.ron` is read with the set's places' files, when the set is opened. A list is read when a brick its outline reaches is first joined; the brick waits for it as for a landmark's model, with the same patience, and where it never comes the lidar's tops stay there and the log says so once. | a list is some tens of kilobytes and most are never driven near |
| D9 | A list is text, tab-separated: lines beginning `#` are comments, the first other line is the header `lat lon height kind`, then one tree a line. At most 20,000 trees a list (our choice: Arco's rock has 1,602). Every fault is named with its line. | Arco's list is the model |
| D10 | A changed `trees.ron` or list is read at the next start and said once (`overrides::late`), as a place is, until places can be edited while driving. | the join's result is kept by the bricks |
| D11 | A kind the game does not know, in the rules or a list, is a fault of its file. A kind the set has no model for is drawn by the code's shape. | the spec |
| D12 | An area or a list none of whose corners lies in a region's level-5 cell or beside it is left out of that region, as a landmark is. | `landmarks::Region::of` |

## Rulings from the builder's reading (they overrule a task's text where the two differ)

| | Ruling | Task |
|---|---|---|
| R1 | A listed tree is in every brick's scene that holds its place within the join's margin, as a top is: a brick has its neighbours' tops within 64 m, a chunk draws only what lies in its own box, and parking reads the neighbours' trees from the brick's own scene. D7's "stands once" is about what is drawn. The test: both scenes have the tree, with the same place, height and kind. | 3 |
| R2 | In D4 the area's own kinds come first, by their numbers; the default's part keeps the code's order (in a wood over 9 m: pine 0.45, round 0.43, cypress 0.12; up to 9 m: round 0.88, cypress 0.12; elsewhere round 1). | 2 |
| R3 | Where no kind of the default is left for the rest (an area that names round on grass, or round and cypress in a low wood), the area's shares are made to sum to 1; an area with no share at all leaves the default. | 2 |
| R4 | `reeds` and `broom` take no share either, like scrub and orchard: a share reaches tops of 3 to 22 m, and these are no trees. They come from lists. `palm` and `citrus` may have one; before a rule with a palm goes into the repository the user sees what a palm of 22 m is. | 1, 5 |
| R5 | The growth of the second loop is worked out with today's trees, those a list takes away among them, and these are dropped after: else new growth appears outside the outline, along its edge. The test: outside the outline the trees are the same to the last one. | 3 |
| R6 | Growth is no top: under a rule it stays round. D3 means tops, and the tests are held to tops. | 2 |
| R7 | The trees are given to the brick's own scene, not to `Records`: `Base::with_trees(self, join::Trees) -> Base`, called in `Folders::brick`. `Folders::base` is built for the neighbours too, for their junctions alone, and would read and wait for a neighbour's list. The thirteen places that build a `Records` stay as they are. | 2, 3, 4 |
| R8 | A brick asks for its lists before its landmarks' models, so that the two do not wait one after the other; say in the report how long a brick waits when both never answer. | 4 |
| R9 | `--check-bricks` reads the rules and every list (`Places::check`), so a fault in a list is found when the set is checked and not when a car comes near. | 4 |
| R10 | A list takes the place of the tops that are not low. Low tops, the scrub, stay as they are in its outline: the survey lists crowns, not bushes (Arco's are 2.5 to 27.5 m). Count both in Task 5, Step 2, and show the rock with its bushes to the user. | 3, 5 |
| R11 | A checksum of trees recorded on a Mac is gated as `near::EXACT_HERE` gates the game's; kinds and counts are held everywhere. | 2 |
| R12 | D12 keeps an area or a list also when it holds the middle of the region's level-5 cell or of one beside it (an outline as large as a country has no corner near). The documents say that an outline's side is straight in the region's metres. | 4 |
| R13 | Main's rule on commits: each task's documents go into its own commit; Task 5 keeps the measures, Arco and the pictures. | all |
| R14 | Two lists whose outlines lie over each other are a fault of the later one by its file's name, said when the set is opened; it is left out. | 4 |
| R15 | An area is asked at the place the tree stands (after its shift), not at the node. | 2 |
| R16 | A listed tree's height is held to 0.8 to 22 m as a top's is: Arco's tallest cypresses, 27.5 m, stand at 22. Said in the documents. | 3 |

A list is tab-separated text because it is a long table (main's rule on formats).

## Review Focus

- **A tree on the line between two bricks** stands once, and an area's rule gives a top the same kind from either brick. (Task 2, Task 3.)
- **Shares that sum to 100**, and a kind the default gives only to tall tops (the pine) when it is the only one left for the rest of a low wood: the rest then is round, never nothing. (Task 2.)
- **A list that never answers:** the brick is joined all the same after the patience, with the lidar's trees. (Task 4.)
- **A top that gives no tree today** (on a road, by a house, on what is kept clear) gives none under a rule, and a listed tree there is left out. (Task 3.)
- **A set with rules and no model for a kind they name** draws that kind in code. (Task 4.)

---

### Task 1: The names of the kinds, the rules and a list, read and checked

**Files:**
- Modify: `crates/m7-scene/src/format.rs` (`TREE_KINDS`), `crates/m7-app/src/tree_models.rs` (`KINDS` re-exported)
- Create: `crates/m7-scene/src/tree_rules.rs`; modify `crates/m7-scene/src/lib.rs`

**Interfaces:**
- Produces:
  - `format::TREE_KINDS: [(&str, u8); 10]` and `format::tree_kind(name: &str) -> Option<u8>`.
  - `tree_rules::Rules { pub areas: Vec<Area> }`, `Area { pub label: String, pub shares: Vec<(u8, f64)> /* kind, share of 1, by the kind's number */, pub on: On, pub outline: Vec<[f64; 2]> }`, `enum On { Woods, Any }`; `pub fn of(text: &str) -> Result<Rules, String>` (every fault named, nothing taken of a file with one).
  - `tree_rules::Listed { pub at: [f64; 2], pub height: f64, pub kind: u8 }`; `pub fn list(text: &str) -> Result<Vec<Listed>, String>` (D9).
  - `tree_rules::LIST_MOST: usize = 20_000`.

- [ ] **Step 1: Write the failing tests** in `tree_rules.rs`: the spec's example reads (two areas; `cypress` 1 and 30 as shares 0.01 and 0.30; `on` is `Woods` where left out); `on: Any` reads; each of these is a fault that names the area's label: a kind that is none (`"oak"`), `scrub`, `orchard`, a share of -1, of 101, shares of 60 and 50, no `kinds`, an outline of two corners, one that crosses itself, an unknown field, no `drawn_from`. A list: Arco's own file (`assets/overrides/open/arco-castle.trees.tsv`) reads as 1,602 trees, 931 olives, 92 cypresses, 579 round; faults named with their line: a missing column, a height that is no number, a place off the earth, a kind that is none, a header that is not the four names, 20,001 trees.
- [ ] **Step 2: Run** `scripts/slot.py small cargo test --release -p m7-scene tree_rules::` and see them fail.
- [ ] **Step 3: Implement.** The outline's check is `placed.rs`'s for a plan.
- [ ] **Step 4: Run** it again, and `m7-app`'s `tree_model` tests (the table moved).
- [ ] **Step 5: Commit.**

### Task 2: The join gives a top its kind by the area it lies in

**Files:**
- Modify: `crates/m7-scene/src/join/mod.rs` (`Records`, `Base`), `crates/m7-scene/src/join/things.rs` (`trees`), every place that builds `Records` (search: the app's `world_folders.rs`, the tests' helpers in `crates/m7-scene/tests/`)
- Test: `crates/m7-scene/tests/join.rs`

**Interfaces:**
- Consumes: `tree_rules::{Area, On}`.
- Produces:
  - `join::Trees<'r> { pub areas: &'r [join::TreeArea], pub lists: &'r [join::TreeList] }` in `Records` (`pub trees: Trees<'r>`), both empty for a set without.
  - `join::TreeArea { pub shares: Vec<(u8, f64)>, pub any: bool, pub outline: Vec<[f64; 2]> /* the frame's metres */ }`, given largest first (D5: the last that holds a place has the word).
  - `join::TreeList` (Task 3).
  - `pub fn kind_of(default: &[(u8, f64)], shares: &[(u8, f64)], r: f64) -> u8` in `things.rs`: D4, as a function of its own so that it is tested alone. `default` is the code's odds for this top, summing to 1.

- [ ] **Step 1: Write the failing tests.**
  - `kind_of`: no shares gives the default's pick for `r` at 0.0, 0.44, 0.46, 0.87, 0.89 with the tall wood's odds (pine 0.45, round 0.43, cypress 0.12, in the order the code tests them today, so that the picks are today's); `cypress` 0.30 gives cypress for `r` under 0.30 and above it pine and round in 45 to 43; shares of 1.0 never ask the default; `olive` 0.4 and `cypress` 0.2 give each its part by the kinds' numbers; over 1,000 values of `r` the counts are the shares within 3 %.
  - In `tests/join.rs`, on a made-up brick with a wood of tall tops: without rules the trees are those recorded before this change (their kinds, places and heights, as a checksum taken on main first); with an area over half the wood of `olive` 1.0, every tall tree in it is kind 6 and none outside it; a low top in it is scrub still; a top on grass in it is round under `Woods` and olive under `Any`; a smaller area inside it has the word; a top on the bricks' line has one kind from both.
- [ ] **Step 2: Run** `scripts/slot.py small cargo test --release -p m7-scene --test join` and see the new ones fail.
- [ ] **Step 3: Implement.** Where no area holds a top, the code of today runs as it stands (the same comparisons in the same order): that is what keeps the bits.
- [ ] **Step 4: Run** it again, then all of `m7-scene`.
- [ ] **Step 5: Commit.**

### Task 3: Trees one by one in an outline

**Files:**
- Modify: `crates/m7-scene/src/join/things.rs` (`trees`), `join/mod.rs`
- Test: `crates/m7-scene/tests/join.rs`

**Interfaces:**
- Produces: `join::TreeList { pub outline: Vec<[f64; 2]>, pub trees: Vec<([f64; 2], f32, u8)> /* place in the frame's metres, height, kind */ }`.

- [ ] **Step 1: Write the failing tests:** in an outline with a list of three trees, the made-up wood's lidar trees are gone inside it and there outside it; the three stand at their places on the ground's height, with their heights (30 m held to 22, 0.3 to 0.8) and kinds; one on a road, one in a house's outline and one in what is kept clear do not stand; the growth of the second loop gives nothing inside the outline; an orchard's rows inside it stay; a listed tree on the line between two bricks stands in one of them and not the other; one outside the outline is left out.
- [ ] **Step 2: Run** and see them fail.
- [ ] **Step 3: Implement** (D6, D7).
- [ ] **Step 4: Run**, then all of `m7-scene`.
- [ ] **Step 5: Commit.**

### Task 4: The game reads them and gives them to the join

**Files:**
- Modify: `crates/m7-app/src/overrides.rs` (`Places`: the rules; a list read when asked; `late`; the log's line of what is not used yet loses `trees`), `crates/m7-app/src/landmarks.rs` or a module beside it for what a region has of trees, `crates/m7-app/src/world_folders.rs` (`base`)
- Test: the tests of those files; `crates/m7-app/src/placed_models_tests.rs` (the repository's own files)

**Interfaces:**
- Consumes: Tasks 1 to 3.
- Produces:
  - `Places::rules: tree_rules::Rules` (from `ours/trees.ron`; a fault in it is said with the places' and the file is left out).
  - `Places::list(&self, part: Part, name: &str) -> Result<Option<Arc<Vec<Listed>>>, String>`: as `Places::model` (read once, kept; an error while it may still answer; `Ok(None)` and one line when it is not there, has a fault, or never came).
  - What a region has, in its frame (D12): its areas, largest first, and its lists with their outlines; `fn trees_for(&self, c: Cell) -> Result<(Vec<join::TreeArea>, Vec<join::TreeList>), String>`: those that reach brick `c` or its margin, the lists read.
  - `Folders::base` gives them to `join::Records`.

- [ ] **Step 1: Write the failing tests:** a made-up set with `ours/trees.ron` (an area of `olive` 1.0 on `Any`) has olives in the brick's scene and none in the same set without the file; a set with a place's `trees` and its list has the listed trees and no lidar tree in the outline, in both bricks at a line; opening the set reads no list; a brick out of an outline's reach asks for none; a list that does not answer holds the brick for the patience and then the lidar's trees stand, said once; a changed `trees.ron` or list is named by `late` and not taken in; a set with rules for `olive` and no `olive.glb` draws the code's olive (triangles' count of the code's shape); the repository's own folder reads with no fault, Arco's list among it.
- [ ] **Step 2: Run** the targeted run of `m7-app` with the filters `overrides::`, `landmarks::`, `world_folders::`, `placed_models` and see the new ones fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same, then `world_low_tests::`, `overrides_watch::`, the self-test against main's lines.
- [ ] **Step 5: Commit.**

### Task 5: The made-up area, Arco, the measures and the documents

**Files:**
- Modify: `tools/made-up-area/` (a rule and a list in its overrides; `expected.json`; `tools/test-made-up-area.sh`)
- Create: `assets/overrides/ours/trees.ron` only if the user takes a rule for the Busa (below)
- Modify: `assets/overrides/*/files.txt` (written by `m7-overrides list`), `docs/design.md`, `docs/developing.md`, `docs/architecture.md`, `docs/real-roads.md` or `docs/building-a-town.md`, `models/landmarks/arco-castle/README.md` (its list is used now), `CHANGELOG.md`, the spec where this change settles what it left open

- [ ] **Step 1: The made-up area** has a rule and a list; its script holds that the kinds are there with the overrides and not without.
- [ ] **Step 2: Arco's castle rock.** Its list of 1,602 trees is on main and is used from now on: 931 of them olives, the first a set draws. Count the lidar's trees in that outline today, by kind, beside the list's.
- [ ] **Step 3: A rule for the Busa, as a proposal.** By eye from the user's photographs and the map, one or two areas where olives or cypresses plainly grow and the game has round trees today, each with its outline and its shares as our choice. Pictures with and without. If the user does not take it, no `trees.ron` goes into the repository, and the pull request says that the rules are read and what a file would look like.
- [ ] **Step 4: Pictures for the user**, outside the repository, with a `what.md`: the castle rock from the lane and from the river, before and after, on `high` and `low` (`--screenshot`, `--time 2026-06-21T15:00`); the proposal's areas likewise. Look at every one. The look is not called done before his answer.
- [ ] **Step 5: Measure**, one run each in an `alone` slot, at Arco with and without: a brick joined (mean; the castle's brick apart), peak memory, `low`'s triangles in the heaviest view and in the castle's. Say the binary's build settings. Then the street drives (`M7_WORLD`, `VILLAGE_NEAR`) with a limit of time said beforehand, and what they gave.
- [ ] **Step 6: Documents**, the lists, the folder's tests, commit.

## After the last task

1. Ask the coordinator for the review (`workstreams tell`, wake), with the range of commits and the pictures' folder.
2. Fix what the review finds, with targeted runs.
3. Merge the latest main, then `scripts/check.sh` once; the self-test's lines against a build of that main.
4. Report: the commit, the round, the measures, what is assumed, what nobody tried, and the pull request's text in a file outside the repository (title on line 1). Push nothing.
