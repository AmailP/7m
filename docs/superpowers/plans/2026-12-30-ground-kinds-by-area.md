# Kinds of ground by area Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An area written in a place's file says what kind of ground lies there, paving included, so that a forecourt the map does not have can be asphalt that a street joins and a start box stands on.

**Architecture:** The form is read already (`m7_scene::placed::Look::ground`, since the colours by area). The game turns a set's areas into a region's metres once and gives them to the join with a brick's records. The join lays each over the map's land after the map's own and treats it as the map's; an area's paving is also one of the plan's paved squares, wherever it lies, and is kept clear of trees. Without such an area every brick is the one of today, to the bit.

**Tech Stack:** Rust (`m7-scene`, `m7-app`). No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-29-ground-look-design.md`, "A kind of ground" and "The proof" (change 4b; the owner said yes to the form on #190). Stage issue #185.

**Branch:** a new one from main (0c56ad88 or later).

## Global Constraints

- **Without an area with `ground`, nothing changes.** Trees, cover, roads, junctions and houses of a set without one are the same to the bit; the recorded tests of AGENTS.md's step 4 hold. `7m --selftest` prints main's lines; `crates/m7-physics/tests/regression.rs` is not touched.
- **No rule is new** (the spec): the kind's colour, grip and soil follow from the kind; what grows follows the join's own rules.
- **It takes nothing away.** A house, a wall or a road of the map on an area stays.
- **Roads are not touched.** A street that runs into an area's paving ends in it as in a car park of the map.
- **No place is named in the running code** (`place_names_tests.rs`). Every figure says its basis; a choice of ours is flagged.
- **Checks** (AGENTS.md, "Running and checking", as #221 left it): targeted tests while working, `m7-app`'s with `--profile quick`, `m7-scene`'s with `--release`, all through `scripts/slot.py`; before the push, on the latest main, the change's targeted tests (with `M7_WORLD` for those that read real bricks) and the fixed list of step 4. No full round. Each commit carries its documents (main's rule on commits).
- **Felt:** it changes what a car drives on, so it has driving tests of its own, and the street drives at Castel di Tusa are run once on the final code and held against main's (there they end: 100 drives in six minutes, five not clean on main).
- **Nothing is pushed.** The coordinator pushes on the user's word. Pictures go to the user before a look is called done.

## What was read for this plan (main 0c56ad88)

- `join::Base::with_houses`: `round::map(c, &maps)` makes the brick's map with its margin; `Plan::new(c, &maps, bricks)` lays out roads, meetings and paved squares; `things::cover` fills 4 m cells from `map.land` in its order, a later piece over an earlier one.
- `meets.rs`, `Plan::new`: a piece of land of kind `PARKING` or `SQUARE` under 250 m wide (`WIDEST`) becomes a `Paved` square (its ring, its surface by `laid::paving` of its `surface` tag, `on_foot`) only where a road's point on the ground lies inside it; its rectangle then joins the junctions' zone. `join/mod.rs` paints it (`paint::SQUARE`, or `SETTS` for stone).
- `things::cover`: `PARKING` and `SQUARE` are paved before the slope is asked; every other kind is rock where the slope is over 48 degrees.
- `things::trees`: a low top is refused on paved cover, a tall one is not. What is given as `Records::clear` has no tree and no house made of what the lidar shows.
- `things.rs` about line 1559: an orchard's rows are made from `map.land`.
- `join::far::coarse` with `things::far_cover`: the cover of the ground from far, from the far maps' land.
- `parking.rs`: vehicles are parked on paved ground cover in built-up ground, along houses' and walls' edges.
- `road_bricks_tests.rs`, `the_start_box_is_on_asphalt`: ignored today, "known issue: sand and grass on the new bricks, whose map has no forecourt there". It is this change's proof on real bricks.
- `overrides.rs`: `unused` names "kinds of ground by area"; `File::without_colours` keeps the entries with a `ground`, so `late` already says of a changed one that it is read at the next start.

**Not read, and the plan rests on it** (the builder's first reading answers these before Task 1):

1. What a `Paved` square does in `meets.rs` and the terrain where no road runs into it: is it drawn and felt as asphalt, at what height, and does anything assume a road?
2. Whether `parking.rs` keeps a challenge's start box free of parked vehicles on a square.
3. Whether a piece of land that reaches over a brick's line can be given whole to both bricks' joins without anything of it being made twice (an orchard's rows; `round::map`'s rule for squares stored whole).
4. Whether `join::coarse` is where both the 64 m and the 256 m ground get their cover.

## The decisions this plan takes

| | Decision | Why |
|---|---|---|
| D1 | The areas go to the join in `Records` (`kinds`), for a brick's own base and for its neighbours' alike. They are read once a run, from text files that are there when a set is opened, so no brick waits for them. | paving shapes junctions and edges, which bricks beside each other must agree on (unlike trees, which only the brick's own scene has) |
| D2 | An area is laid once on the brick's joined map (after `round::map`), behind the map's own land, the areas among themselves largest first. It is not written into each brick's stored map. | a later piece lies on an earlier one; from several bricks' maps it would come in several times |
| D3 | `Sand`, `Grass`, `Scrub`, `Trees`, `Rock`, `Orchard`, `Wetland`, `Gravel` are the map's land of that kind. `Paved(Asphalt)`, `Paved(Stone)`, `Paved(Gravel)` are a car park (`land::PARKING`, not on foot) with the surface `asphalt`, `sett`, `gravel`. | the spec: treated as the map's |
| D4 | An area's paving is one of the plan's paved squares wherever it lies, with or without a road into it, where it is under 250 m wide both ways (`WIDEST`, the join's own figure). A wider one is paved ground cover alone, and the log says so once by the area's name. | the spec's call, agreed on #190; the join's own limit |
| D5 | An area's paving is among what is kept `clear`: no tree, and no house made of what the lidar shows. | the spec: no tree on an area's paving; the means exists |
| D6 | Paving stays paving on steep ground, as a car park of the map does; every other kind is rock over 48 degrees, as the map's is. | no rule is new |
| D7 | The ground from far has the area's kind too, at the nodes of the coarse cover that lie in its outline. A yard smaller than a cell changes nothing there. | near and far agree for an area as large as a hillside |
| D8 | Parked vehicles: as on a car park of the map. If the reading finds that a start box on a square is not kept free of them, the builder reports before building. | a start box is this change's first use |
| D9 | The part is `ours/` or `open/`, by what the outline was drawn on; `osm/` holds no place's file. A changed entry is read at the next start (`late`, as today). | the spec |

## Rulings from the builder's reading (they overrule a task's text where the two differ)

Its answers to the four things not read: a square no road runs into works (its height is the measured ground, it is felt as asphalt, a road within its half width and 6 m pulls it level); a start box is kept free of parked vehicles on a square too (3 m round the box, 1.5 m round its flag); `Records` and "once, after `round::map`" are right; `coarse` with `far_cover` makes the one cover that the 64 m and the 256 m ground both read.

| | Ruling | Task |
|---|---|---|
| R1 | **An area's `Paved(Asphalt)` is drawn dark, in the road's own asphalt colour** (the user's answer, 30 December 2026: "Start building your choice"). A square off its streets is drawn pale today (`SQUARE_PAVING`); the map's car parks and squares stay so, to the bit. The colour is the road's, no figure of its own. Tested both ways. | 2 |
| R2 | `Paved(Gravel)` is refused for now, with a named fault where the set is read ("a gravel yard is not built yet"): of a square's surface only stone has a means today. The spec gets a line saying so. `Paved(Stone)` is setts, as a square of the map. | 2, 4 |
| R3 | An area's paving takes no wall of the map away: a car park of the map cuts the walls in it (`clear.rs`), a square on foot does not. Whether by `land::SQUARE` with its surface always said, or by a word of its own on `Paved`, is the builder's; say what else being "on foot" brings with it (signs, parking) and choose the one that brings nothing unasked. Tested. | 2 |
| R4 | `Plan::new` is given the areas itself, once (it reads the bricks' own maps, not the joined one), and a brick's areas are chosen by the plan's reach (`meets::REACH`, exported), not by the margin. | 1, 2, 4 |
| R5 | Task 3's test: of a yard of 30 m by 20 m the coarse cover's nodes that lie in it are paved (one to four, 16 m apart) and every other node is as before. | 3 |
| R6 | A row of an orchard belongs to the topmost piece of land at its place: an area of `Orchard` over an orchard of the map, or over another such area, has its rows once. Tested. | 1 |
| R7 | An area lies on a paved square of the map too. A square of the map that an area covers wholly is no square of the plan any more (grass over a car park is felt as grass); one covered in part stays, and the documents say so. Tested both ways. | 2 |
| R8 | `the_start_box_is_on_asphalt` is never a silent pass and never a failure for want of the file: it reads the set with the repository's own `assets/overrides` given, as `--overrides` does; where that cannot be, it skips and says why. The box's rule becomes one function that it and the made-up test both call. | 4, 5 |
| R9 | An orchard's rows take their direction from the whole outline and are walked in the brick's part alone (an outline may be very wide). | 1 |
| R10 | A square claims 9 m round it, where the join builds no holding wall beside a road: a test with a yard near a road on a hillside, and what it shows is said. | 2 |
| R11 | What is kept clear reaches 2.5 m past the yard, for listed trees too: said in the documents. Paving whose outline holds open water is refused there (a fault by the area's name), not laid on the bed. | 2, 4 |
| R12 | The forecourt's outline is a plain rectangle of our own choice (`ours/`), generous enough to cover the box and to lie over the street's asphalt beside it; it is not fitted to the street's edge (the map's) nor to the terrace's (the lidar's). The builder's figures for it: the box some 3 m each way; the nearest asphalt 1.5 m off to the south-east; the terrace falls away 7 to 14 m east; the gate's posts 15 m south must stay off asphalt; the restaurant's kept outline 3.2 to 7.7 m west. About 17 m by 16 m, nothing standing in it. | 5 |
| R13 | If the forecourt goes in, `docs/img/coast-run.png` is rendered again, and "not used yet" goes from `architecture.md` and `developing.md`. | 5 |
| R14 | Step 4's list runs once, after the last task. The street drives are the daily round's on main, not a second run here (Task 5's Step 4 goes). | all |

Tests' helpers, from the reading: `grove`, `side_by_side_of`, `on_a_slope` in `tests/join.rs` (3 cm is its figure for a step); `set_of` and `region_trees::tests::put` for a set; a driver through `in_world` as `setts_drive_tests` has it (the landmarks' drives coast in neutral and do not fit); the made street set at a real start, as `a_brick_parks_no_vehicle_at_a_start_in_it` does, since `marks_in` knows the real challenges alone. "The paving goes round a house" is wrong: it runs under it.

## Review Focus

- **A yard over the line between two bricks:** the same cover cells, the same square and the same junction from either brick, and the street joins it level in both. (Task 2.)
- **A yard no street runs into, and one a street runs through.** (Task 2.)
- **A house of the map in the yard stays,** and the paving goes round it as a car park's does. (Task 2.)
- **An area of `Orchard` over a bricks' line has its rows once.** (Task 1.)
- **A start box on the yard passes the rule for start boxes, and no vehicle is parked in it.** (Task 4.)

---

### Task 1: The join lays an area's kind over the map's land

**Files:**
- Modify: `crates/m7-scene/src/join/mod.rs` (`Records`, `Base::with_houses`), every place that builds a `Records` (thirteen on 29 December: ten in `tests/join.rs`, `tests/made/mod.rs`, `tests/paving.rs`, `m7-app`'s `world_folders.rs`)
- Test: `crates/m7-scene/tests/join.rs`

**Interfaces:**
- Produces: `join::KindArea { pub kind: u8 /* land::* */, pub surface: Option<i32> /* says::surface::*, of paving */, pub outline: Vec<[f64; 2]> /* the frame's metres */ }` and `Records::kinds: &'r [KindArea]`, largest first; empty for a set without.

- [ ] **Step 1: Failing tests.** On a made-up brick: with an area of `ROCK` over half a meadow the cover's cells in it are rock and those outside are as before; an area of `SAND` in a wood has no tree in it and the wood's trees outside it are the same to the last one; a smaller area inside a larger has the word; an area of `ORCHARD` over the line between two bricks has rows, and each tree of them once in what the two scenes draw (R of the trees' plan: both scenes hold the trees at the line, the same ones); an area of `GRASS` on ground of 60 degrees is rock; without areas the recorded scene of today, as `without_rules_the_trees_are_those_of_before` holds it.
- [ ] **Step 2: Run** `scripts/slot.py small cargo test --release -p m7-scene --test join` and see them fail.
- [ ] **Step 3: Implement** (D2, D3 for the kinds that are no paving).
- [ ] **Step 4: Run** all of `m7-scene`.
- [ ] **Step 5: Commit**, with the sentence in `docs/developing.md`.

### Task 2: An area's paving is a paved square, clear of trees

**Files:**
- Modify: `crates/m7-scene/src/join/meets.rs` (`Plan::new`), `join/mod.rs` (what is kept clear)
- Test: `crates/m7-scene/tests/join.rs`, `tests/paving.rs`

- [ ] **Step 1: Failing tests.** A yard of `Paved(Asphalt)`, 30 m by 20 m, at the end of a street: its cover's cells are paved, it is one of the plan's squares with the surface asphalt, the terrain's surface in it is asphalt (`Surface::Asphalt` or `Paint`), and along the street's last 20 m into it the ground has no step (heights 0.5 m apart differ by under 3 cm: say the figure the paving tests use for a car park and take that). The same yard with no street near it is a square all the same. A street through it stays a street. A tall top of the lidar in it gives no tree. A house of the map in it stands. `Paved(Stone)` is painted as setts, `Paved(Gravel)` has gravel's surface. One 300 m wide is paved cover and no square. Over the line between two bricks: both plans have the square, both scenes the same cover cells at the line.
- [ ] **Step 2: Run** `--test join` and `--test paving` and see them fail.
- [ ] **Step 3: Implement** (D4, D5, D6).
- [ ] **Step 4: Run** all of `m7-scene`.
- [ ] **Step 5: Commit**, with its documents.

### Task 3: The ground from far has the kind

**Files:**
- Modify: `crates/m7-scene/src/join/far.rs` (`coarse`), `things.rs` (`far_cover`), their callers
- Test: beside `far.rs`'s own

- [ ] **Step 1: Failing test:** an area of `ROCK` 600 m square: the coarse cover's nodes in it are rock, those outside as before; a yard of 30 m changes no node; without areas the cover is the same to the bit.
- [ ] **Step 2 to 4:** run, implement (D7), run all of `m7-scene`.
- [ ] **Step 5: Commit.**

### Task 4: The game gives a set's areas to the join

**Files:**
- Create: `crates/m7-app/src/region_ground.rs` (as `region_trees.rs`: a region's areas in its metres, largest first, those near its level-5 cell alone)
- Modify: `crates/m7-app/src/world_folders.rs` (`base`, `coarse`), `overrides.rs` (`unused` loses "kinds of ground by area"; the log's line for a paving too wide), `main.rs`, `docs/architecture.md`
- Test: those files' tests; `road_course` / `challenges` tests for the start box; a driving test beside `landmark_drive_tests.rs`

**Interfaces:**
- Consumes: `placed::{Look, Ground, Paving}`, `area_look::{near, size, local}` (as `region_trees.rs` uses them), `join::KindArea`.
- Produces: `region_ground::Region::of(home, frame, places)` and `fn kinds(&self, c: Cell) -> Vec<join::KindArea>` (those whose box meets brick `c` grown by the join's reach); `Folders::base` and `Folders::coarse` give them.

- [ ] **Step 1: Failing tests.** A made-up set whose `ours/yard.ron` has a yard of `Paved(Asphalt)` at a street's end: the brick's scene has the square and the set without the file has none; both bricks at a line agree; a scripted car (la Scheggia, as the landmarks' drive tests script her) driven from the street onto the yard at 30 km/h keeps its wheels on the ground and meets asphalt's grip on it (the surface under each wheel; say how the drive tests read it); a start box set on the yard passes the rule that `the_start_box_is_on_asphalt` holds on real bricks, and no parked vehicle stands in it; `unused` names nothing for the file; a changed `ground` is named by `late`.
- [ ] **Step 2: Run** the targeted run of `m7-app` (`--profile quick`) with the filters `region_ground`, `world_folders::`, `overrides::` and the drive test's, and see the new ones fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same, the self-test against main's lines, and AGENTS.md's step 4 list.
- [ ] **Step 5: Commit**, with its documents.

### Task 5: The made-up area's yard, the coast's forecourt as a draft, the documents

**Files:**
- Modify: `tools/made-up-area/` (a yard in its overrides that its street runs into; `expected.json`; `tools/test-made-up-area.sh`)
- Create, as a proposal for the owner (the coordinator asks the user first): a place's file in `assets/overrides/ours/` with the forecourt of the coast run's start as `Paved(Asphalt)`, its outline our own choice round the start box of `assets/challenges/coast.json`, `drawn_from` saying so
- Modify: `crates/m7-app/src/road_bricks_tests.rs` (`the_start_box_is_on_asphalt` loses its `ignore` if it passes with the file), `assets/overrides/ours/files.txt` (by `m7-overrides list`), `docs/design.md`, `docs/developing.md`, `docs/real-roads.md`, `CHANGELOG.md`, the spec's "Not checked"

- [ ] **Step 1: The made-up area** has its yard; its script holds the square with the overrides and none without.
- [ ] **Step 2: The forecourt.** On the coast's bricks (`~/data/7m/bricks/publish-whole-2026-12-29/v12`, read only): what the ground is at the start box today (sand and grass, by the ignored test), an outline that covers the box and reaches the street it leaves by, and `the_start_box_is_on_asphalt` run with `M7_WORLD` and the file: say what it gives. What stands or is parked on the forecourt, and whether the canopy's and the restaurant's places (the owner's landmarks beside it) are touched: they must not be.
- [ ] **Step 3: Pictures for the user**, outside the repository with a `what.md`: the start of the coast run before and after, from the start box and from above, on `high` and `low` (`--screenshot`, `--time 2026-06-21T15:00`, `M7_SNAPSHOT_AT_FRAME=999999`). Look at each. The look is not called done before his answer.
- [ ] **Step 4: The street drives** at Castel di Tusa with `M7_WORLD` and `VILLAGE_NEAR`, on the final code and on main: the same drives clean and not clean, or what differs.
- [ ] **Step 5: Measure** once, in an `alone` slot: the forecourt's brick joined with and without; triangles of `low`'s heaviest view near the start.
- [ ] **Step 6: Documents**, the lists, the folder's tests, commit.

## After the last task

1. Ask the coordinator for the review (`workstreams tell`, wake), with the range of commits and the pictures' folder.
2. Fix what the review finds, with targeted runs.
3. Merge the latest main; AGENTS.md's step 4 on the final code (the change's targeted tests, with `M7_WORLD` for those on real bricks, and the fixed list).
4. Report: the commit, what ran, the measures, what is assumed, what nobody tried, and the pull request's text in a file outside the repository (title on line 1). Push nothing.
