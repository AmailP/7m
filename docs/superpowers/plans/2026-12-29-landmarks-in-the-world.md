# Stage 2, second part: landmarks in the world

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`)
> syntax for tracking.

**Goal:** A landmark that a set's `overrides/` places stands in the world: drawn, hit by a car, in
the place of what the map has there, seen from far, and read again when its file changes. Arco's
castle is the first.

**Architecture:** `m7-scene` gets the reader of the map's part and takes what it names out of the
map's records before the join sees them. `m7-app`'s `overrides` reads places and models; a new
`landmarks` module works out, for one region, where each part stands in plan and what goes for it;
the join is given those outlines to keep clear; the brick that holds a part's foot seats it; the
world adds its obstacles; a view of its own draws it.

**Tech stack:** Rust (`m7-scene`, `m7-app`), bash and Python for the tools. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-28-overrides-design.md` ("What the game does with it",
"Models", "Ground kept from far", "Arco's castle, as the example", stage 2), and the owner's
comments on pull requests #180 and #181.

**Base:** main b4247e2d (#177, #181) **and stage 1, which is not on main**: `feat/overrides-read`
(b5358b0d when this was read, its last task open). The work starts by merging that branch here and
goes up for review after it is on main. Names below that stage 1 brings: `m7_scene::overrides`,
`m7-app`'s `overrides.rs` and `overrides_watch.rs`, `road_view::with_overrides`,
`world_view::drawn_out`, `Bricks::overrides`.

## Three changes

| | What a player sees | Where it works |
|---|---|---|
| **A**, tasks 1 to 8 | the landmark within the reach of the chunks (350 m on `low`, 700, 900 on `high`), solid; the map's thing gone | the join, the store, a new view |
| **A2**, task 9 | a place changed while the game runs is seen and felt at once | the caches of the bricks, the store, the watch |
| **B**, tasks 10 to 12 | the landmark and its crag to 5 km | the middle view's ground, the seat of a part whose brick is not joined |

Each is a pull request with its own full round, in this order; B does not need A2.

- **Near before far:** they touch different code, and A loses nothing without B. No house is drawn
  beyond the chunks today, so a landmark that is not either is no step back. The far part turned out
  smaller than feared, but it needs pictures judged by eye.
- **A2 alone** (the reviewer's word): it is the riskiest piece, as it takes ground, pictures and
  obstacles away under a driven car. **A is whole without it**: a changed file of a place, of its
  model or of `osm/` is not taken in while the game runs. The log says once that it changed and is
  read at the next start. A tree's model keeps stage 1's live reading. (Task 2 has the guard and its
  test.)

## When something is read

Nothing is asked of a set before a brick needs it, as over an address each file is a request:

- **When a region is opened: the text files alone**, those of places and of `osm/`. They say where
  each part's foot and each selector lies.
- **A part reaches at most 100 m from its foot**, its triangles and its shapes, seen from above, or
  its model is refused (`REACH`, my call: the long wall reaches 76.4 m, the castle's other parts 4.8 to
  22.6). So the bricks a place can reach are known without its model.
- **When a brick is first joined that a place can reach, its model is read** and its selectors are
  looked for in the raw maps that the join reads anyway. Both are kept for the run.
- **The brick waits for the model**, as it waits for a neighbour's junctions. The other way, joining at
  once and again when the model is there, would join twice, change the ground under a car and need
  A2's taking away. A model that does not answer fails the brick's join, and is asked for again after
  the store's pauses, as any object of the brick; one that is not there, or has a fault, is left out
  for the run and said, and the map's thing stays.

## What came out otherwise in change A

- Arco's files were moved by #191, in the owner's layout: a model lies in the `models/` of the part its place's file is in, and
  the `.ron` keeps its `trees`, `ground` and `faces`, which the log says are not used yet. So the table under "What happens to
  the drafts" was not carried out, and nothing in `models/build.sh` changed.
- A shape is one line up to 40 cm thick, not 20: eight tables cost a step 372 µs, and 104 so.
- A model that does not answer is waited for 10 s, not 20.
- Arco's ring and keep need no `plan`: only low bushes stand in them.
- The help card shows the credits of `overrides/` (finding 8).
- Finding 2 was not enough: a house could go for a landmark near by when its own had failed. The nearest one is asked now, those
  that failed too (the owner's review of #201).
- A piece whose ground is not known stays, and a landmark whose foot has no ground takes nothing away (the review).

## Findings: where the note cannot be built as written, or says too little

Read in the code, nothing run. The first five need the user's and the owner's eye.

1. **A landmark cannot go into the brick's pictures.** `m7_scene::picture::Part` has one normal a
   triangle and `world_view` draws a group with one culled material. The smooth bends and two-sided
   surfaces that #181 carries would be lost there. Proposed: one view of its own for every
   placement, an entity a part. The note's "drawn with the brick" then means: shown in the frame in
   which the chunk under its foot is shown.
2. **"All or nothing" needs a link the note forbids to write.** A file of `osm/` may name nothing of
   `open/`, so only position says which landmark a house goes for. Proposed: a selector counts when it
   lies within **20 m** (my call) of the solid shapes of parts that were read and placed: a building's
   point, and **every point of a wall's line**, looked at each 0.5 m. By a line's nearest point, a long
   one that touches a landmark at one end would take walls far from it. Measured on the drafts: Arco's
   four points lie 1.5 to 7.2 m off, the farthest points of its eight lines 1.7 to 14.6 m (the ring's
   east half, as the map draws that summit some 13 m east); the made-up tower's point lies inside its
   shape. A selector that is too far is said, and what it names stays.
   **The way not taken, for the owner:** two files of one name (`osm/arco-castle.json` with
   `open/arco-castle.ron`). It needs no figure and no measure, and nothing can be too far. But it links
   the two parts by a name, where the rule is that position is the only link, and it says only which
   place a house goes for, not which part of it.
3. **Trees would grow on the castle.** The lidar sees its walls as things that stand there. Today
   the map's houses and walls clear them; take those away and nothing does, for the note counts on
   Arco's tree list, which is stage 3. Proposed: the solid shapes' outlines, and a place's `plan`,
   are kept clear as a house's outline is. The same holds in an area that makes houses from the
   lidar: it would build a new house where the map's was taken away.
4. **A changed file must take obstacles away, and the world never does.** Its list only grows,
   because contacts in progress are kept by index. Task 9 (A2) withdraws an obstacle and leaves its index.
5. **From far, `seat: Ground` asks for ground that is not there.** The sheet kept from far lies under
   the true ground on purpose, so it cannot seat a part, and joining a brick 5 km away for one height
   is out of the question. Change B reads the brick's measured heights alone.
6. **A brick's identity redraws nothing.** As far as I found, the game only asks whether it is 0. So
   what a changed file reaches is let go by name (Task 9), as stage 1 lets the chunks go.
7. **A part may reach further than a brick's margin** (64 m): the long wall is 76 m. So one brick, the
   one that holds the foot, seats a part, and nobody else works its height out.
8. **The help card does not show the credits of `overrides/`** (`about::LICENCES` names `osm/` and
   `open/`). For Arco nothing is missing: the set's `open/LICENCE.txt` credits the same survey. A
   landmark from another survey would need it. Left open, for the owner.

## What happens to the drafts (proposal)

`assets/overrides/` gets only what the game acts on, so that a set promises nothing it does not do:

| From | To | When |
|---|---|---|
| `places` of `models/landmarks/arco-castle/place/arco-castle.ron` | `assets/overrides/open/arco-castle.ron` | A |
| `~/data/7m/busa/photo-notes/place/arco-castle.json` | `assets/overrides/osm/arco-castle.json`, without its lines `draft` and `licence` | A |
| `assets/models/landmarks/arco-castle.glb` | `assets/overrides/open/models/arco-castle.glb`, the same bytes (its walls were read in a survey) | A |
| its `ground`, and `arco-castle.far.json` | `assets/overrides/open/` | B |
| its `trees` (stage 3) and `faces` (stage 5), with the lists of `survey/` | stay in the draft, which then holds these alone | later |

A place's file that has a section the game does not act on yet is taken; the log says once which
section is not used.

## Out of this plan

The coast's landmarks (the owner's models are on their way), trees by area and the rock's list
(stage 3), the look of the ground (4), heights in an outline and faces (5), the browser, a landmark
on the small map.

## Global constraints

- No brick, baker or format crate changes; the licence walls (`m7-cells/tests/walls.rs`) stay shut.
- **A set without `overrides/`, and one whose overrides place nothing, gives the same scene, the same
  pictures and the same obstacles as before**, and `7m --selftest` prints the same lines (save the
  output before Task 1). La Scheggia's regression is not touched.
- Nothing joined is written. No file of a place is compiled in, and no place is named in running code
  (`place_names_tests.rs`).
- `models.rs` and `model_contract.rs` belong to the cars and stay as they are.
- The castle's GLB keeps its bytes.
- Opening a region reads no model and no map for a landmark.
- No join on the main thread: seats are worked out on the loader threads.
- 60 frames a second on `low` is the floor.
- Every figure marked "my call" is flagged in the code with its reason.
- One cargo, rustc or Blender at a time over all streams, told by the program's name. Builds use this
  worktree's own `target/`. `M7_HOME` is a scratch folder, `M7_SNAPSHOT_AT_FRAME=999999`.
- Commits with `git -c user.email=862998+AmailP@users.noreply.github.com`. Nothing is pushed, and no
  visible window (`--bench`) is opened, without the user's word.
- Each task ends with its targeted runs and a commit; the full list runs once a change, after review.

## Review focus

1. A model or a place's file with a fault, or a model that does not answer: the map's house stays and
   the log says why, or the brick is asked for again; never a hole (Tasks 2, 3).
2. A house or a wall near the line between two bricks: gone in both, and the junctions they share are
   the same from either side (Task 3).
3. A car that reaches the end of a long wall before the brick of its foot is read: the simulation
   waits, it does not drive through (Task 5).
4. A file changed while the game runs, in A: what is joined later agrees with what was joined before
   (Task 2). In A2: no index of an obstacle moves, nothing is hit where nothing stands (Task 9).
5. A landmark placed on a road: drawn and hit as told, and said in the log (Task 4).

---

## Change A: near

### Task 1: The owner's points on the readers

**Files:** `crates/m7-app/src/placed.rs`, `crates/m7-app/src/landmark_models.rs`,
`models/README.md`.

**Interfaces:** `placed::obstacles` as it is. `landmark_models::unread(json: &serde_json::Value,
bad: &mut Vec<String>)` replaces the look at root, nodes and materials.

- **The open end of a thin wall** (his point 1): where `along` runs a line to a joint, the heights
  that no shape going on from there has get an obstacle of their own: a point (`a == b`) with the
  line's reach, half a thickness in from the end. `contact.rs` need not change: it drops the end of a
  line that goes on straight only for `a != b`.
- **A property on a mesh** (his point 2): every object of the file's JSON is walked, and a key
  `m7_...` under any `extras` is refused with the kind and name of what holds it. Read is
  `m7_lighter` on a node below the root, alone. The JSON comes from `gltf::Glb::from_slice`.
- **The two-sided triangles** (his small one): Task 6 draws them once, with a two-sided material. The
  limit then counts right; the comments on `Drawn::double_sided` and `MODEL_TRIANGLES` say so.

- [ ] Tests, seen to fail: `a_thin_walls_open_end_is_hit` (a low stretch 0 to 1 m before a tall one 0
  to 3: a point from 1 to 3 at the joint; same heights: none; a tall one before a low one: at its own
  end); `a_property_that_is_not_read_is_refused` gains a mesh, a primitive and the scene.
- [ ] A car is driven at that end: over the low stretch, at the tall one's end, it is stopped (with
  the scripted car of Task 5's test, on a plane; seen to pass through before).
- [ ] The code; `cargo test --release -p m7-app --bin 7m -- placed:: landmark_models::`; commit.

### Task 2: What a set's overrides say, read when it is needed

**Files:** create `crates/m7-scene/src/taken.rs` (with its `mod` line in `lib.rs`); modify
`crates/m7-app/src/overrides.rs`, `landmark_models.rs` (`REACH`).

**Interfaces:**

```rust
// m7_scene::taken: the map's part, `overrides/osm/<place>.json`
pub enum What { Building([f64; 2]), Wall { line: Vec<[f64; 2]>, within: f64 } }   // degrees; [m]
pub struct Taken { pub note: String, pub what: What }
pub fn of(text: &str) -> Result<Vec<Taken>, String>;       // every fault with its element's id

// m7-app's landmark_models
pub(crate) const REACH: f64 = 100.0;                       // of a part from its foot, from above [m]

// m7-app's overrides
pub struct Overrides { pub trees: .., pub sum: u64 /* the trees' alone, as in stage 1 */, taken: ..,
                       pub places: Arc<Places> }
pub struct Places {
    pub files: BTreeMap<String, (Part, m7_scene::placed::File)>,     // by the file's name in the set
    pub taken: BTreeMap<String, Vec<Taken>>,
    /* and where models come from, and those read */
}
impl Places {
    /// Read the first time it is asked for, and kept. Ok(None): it is not there or has a fault, said
    /// once. Err: it did not answer; not kept.
    pub fn model(&self, part: Part, key: &str) -> Result<Option<Arc<Landmark>>, String>;
}
```

- `of` takes the form of `osm-edits.json`: `version`, `generator`, `drawn_from` (always there),
  `elements`. A node with `7m:replaced = building`; a way with `7m:replaced = wall`, `7m:within`
  (above 0, at most 10 m, my call) and at least two points. `note` may be there. Any other key, tag
  or value is a fault.
- A place's file is a `.ron` at the top of `open/` or `ours/`, but for `trees.ron` (stage 3's). Its
  model is `models/<key>.glb` **of the same part**, as no file names one of another. A key that is a
  kind of tree is a fault. A model no place names is never read.
- A part whose node the model does not have is left out with a line; the others stand.
- `--check-bricks` reads every model, as it checks the whole set.
- **The guard (A without A2):** `look_again` hands the same `Arc<Places>` on, whatever changed, so all
  that is joined in a run comes from one reading. `changed` files that are no tree's model are named
  once: "changed: read at the next start". A model that no brick has asked for yet is read as it lies
  then, for nothing that is joined has any of it.

- [ ] Tests, seen to fail: `taken::tests::every_fault_is_named`, `the_made_up_part_reads` (the
  tower's file, one building); in `landmark_models`: `a_part_that_reaches_too_far_is_refused` (a
  corner, and a shape, at 101 m), and the castle's reach printed. In `overrides`:
  `opening_reads_no_model` (a reader that counts what is asked: the text files alone),
  `a_model_is_read_once_and_one_that_does_not_answer_is_asked_again`,
  `a_model_of_another_part_is_not_taken`, and the guard:
  `a_changed_place_is_said_once_and_not_taken_in` (the `.ron`, the model and the `osm/` file changed
  under a run: the same `Places`; a tree's model changed beside them is taken in).
- [ ] The code; `cargo test --release -p m7-scene --lib taken::`, `-p m7-app --bin 7m -- overrides::
  overrides_watch:: landmark_models::`; commit.

### Task 3: What goes, before the join

**Files:** create `crates/m7-app/src/landmarks.rs`; modify `m7-scene`'s `taken.rs`,
`join/mod.rs`, `join/things.rs`; `m7-app`'s `world_folders.rs`, `world_bricks.rs`; the tests that make
a `Records` (`m7-scene/tests/join.rs`, `made/mod.rs`, `paving.rs`), which get `clear: &[]`.

**Interfaces:**

```rust
// m7-app's landmarks: what the text files say of one region, in its frame, in plan (no ground asked)
pub struct Told { pub name: String, pub part: m7_scene::placed::Part, pub model: (Part, String),
                  pub at: Stand /* foot at height 0 */, pub home: Cell /* level 11 */ }
pub struct Planned { pub told: Told, pub model: Arc<Landmark>, pub index: usize,
                     pub solids: Vec<Vec<[f64; 2]>> }
pub struct Region { pub told: Vec<Told>, /* the selectors and the plans in the frame, the places */ }
impl Region {
    pub fn of(f: &S2Frame, p: Arc<Places>) -> Region;                       // reads nothing
    pub fn near(&self, c: Cell) -> Result<Vec<Arc<Planned>>, String>;       // whose reach meets brick c and its margin
    /// What goes of the map of brick c. `raw`: the map of a brick as it is read.
    pub fn gone(&self, c: Cell, raw: &dyn Fn(Cell) -> Result<Arc<Brick>, String>) -> Result<Gone, String>;
}
pub struct Gone { pub houses: BTreeSet<u64>, pub walls: Vec<(Vec<[f64; 2]>, f64)> }
// m7_scene::taken
pub fn houses_at(p: [f64; 2], maps: &Maps) -> Vec<u64>;
pub fn without(map: &Brick, houses: &BTreeSet<u64>, walls: &[(Vec<[f64; 2]>, f64)]) -> (Brick, Vec<f64>);
// m7_scene::join::Records gains
pub clear: &'r [Vec<[f64; 2]>],
```

- **Where:** `Folders::map(c)` returns the map with what goes already gone (`Folders::raw(c)` is the
  record as read). Every join asks there, the neighbours' edges too, so roads, seats and trees never
  see it, in either brick. The far view's map has no houses or walls.
- **What is read for it:** `gone(c)` looks only at the selectors within 100 m of the brick. A house is
  stored in the brick that holds its middle, so it is looked for in the bricks within 100 m of the
  point (one, but near a side), which the join has as raw maps already: it reads those 516 m
  round (`meets::REACH`). The one map more is that of a house by the far side of a neighbour. The
  models asked for are those of the parts that can come within 20 m of the selector.
- **A building:** the one whose outline holds the point. None or two: nothing goes, and the log says
  which.
- **A wall:** `barrier::WALL` and `TOWN_WALL`; retaining and terrace walls stay. A stretch goes where
  it lies within `within` of the line and runs within 30 degrees of it (my call). What is left
  shorter than 6 m goes too (the trial's figure), but not a piece that ends at the cell's side: it
  may go on beyond. An end that was cut away is no cut any more (`Line::cut`). A line that takes
  nothing is said.
- **All or nothing:** a selector counts as finding 2 has it.
- **What is kept clear:** the solid outlines of `near(c)` and the places' `plan`s. `Records::clear`
  stands beside the houses' outlines in `things::blocks` (no house from the lidar there) and in
  `things::trees` (none on it, 3 m round it). Parked vehicles whose footprint, grown by 0.25 m, meets
  one are taken out in `Bricks::read_full`.

- [ ] Tests, seen to fail. In `taken`: a house by its point, two that overlap, none; a wall that runs
  along the line, one that crosses it, a stub, one cut at a cell's side, a retaining one. In
  `m7-scene/tests/join.rs`: `what_is_kept_clear_has_no_tree_and_no_house_of_the_lidar`; with nothing
  to keep clear the scene is the same. In `landmarks`: `a_house_goes_only_for_a_landmark_that_stands`
  (model right; model with a fault; part without a solid shape; point 21 m away);
  `a_line_counts_by_its_farthest_point` (60 m long, one end at the landmark: nothing goes);
  `a_brick_out_of_reach_asks_for_nothing` (models and raw maps counted). In `world_folders`, on a
  made-up set: `what_goes_is_gone_in_both_bricks` (a house and a wall at the line between two;
  `Base::shared` and `Base::edge` agree); `a_brick_waits_for_its_model` (one that does not answer the
  first time: the join fails, the second is whole).
- [ ] The code; those tests and `cargo test --release -p m7-scene`; commit.

### Task 4: A part on the joined ground

**Files:** `landmarks.rs`, `placed.rs`, `world_bricks.rs`.

**Interfaces:** `pub struct Standing { pub planned: Planned, pub at: Stand, pub obstacles:
Vec<Obstacle> }`; `Full::landmarks: Vec<Arc<Standing>>`, those whose foot lies in the brick;
`placed::over_ground(hit: Vec<Obstacle>, ground: &dyn Fn([f64; 2]) -> f64) -> Vec<Obstacle>`.

- `read_full` seats them after `join::set_down`, on `SceneTerrain::ground_at`, as a tree stands.
- `over_ground` drops a piece whose top is under the lowest ground along it, looked at every 0.5 m
  and 0.5 m to either side (my call). The count that is left is printed for each part.
- A solid shape over a road's paving (a road's sample within its half width of the outline, at a
  height the shape has) is a line in the log. The part stands as told.

- [ ] Tests, seen to fail: `a_part_is_seated_by_the_brick_of_its_foot` (made-up country, a foot on a
  slope; the brick beside has none), `pieces_under_the_ground_are_dropped` (a slope that hides one
  piece of a side and half hides another: the second stays), `a_landmark_on_a_road_is_said`.
- [ ] The code; tests; commit.

### Task 5: Felt

**Files:** `world_store.rs`, `placed.rs` (tests), a new test module `landmark_drive_tests.rs`.

**Interfaces:** `TileRead` carries its brick's `Vec<Arc<Standing>>`; `World::landmarks(&self) ->
Vec<Arc<Standing>>`, those read so far; `World::ready_within(p, reach)` also asks for the tile of each
foot within `reach` + 100 m of the car (`landmark_models::REACH`; review focus 3). The text files give
the feet, so no model has to be there to know that one is missing. Tiles are read 2 km ahead, so this
holds a car only where the reading is late anyway.

- Obstacles go in through `add_obstacles`, once for a landmark, whichever of its brick's tiles comes
  first.

- [ ] Tests, seen to fail: `a_landmarks_obstacles_are_added_once` (two tiles of one brick);
  `the_world_waits_for_a_wall_that_may_reach_in` (a foot 150 m off, its tile not read: not ready at a
  reach of 60; one 170 m off: ready).
- [ ] **The two walls** (owed from #181), with the castle's own shapes: at every joint of the long
  wall and of the ring, a car is set beside the stretch before it at 10 m/s and 5 degrees into the
  wall, on ground that follows the shapes' feet (the long wall climbs some 40 m in 76, so a car is
  pushed along it, not driven). Held against the same scrape along one plain line: it ends on its own
  side of the wall, and loses no more than 1.5 times the speed (my call: a regression band, with the
  printed figure and its date beside it). A joint that catches is a finding for `contact.rs`, reported
  before it is touched, as la Scheggia's trace depends on that file.
- [ ] **The step's cost** (owed): an ignored test that prints the time of a step beside the ring with
  the castle's obstacles and without them, the mean of 10,000, and how many obstacles the grid lists
  there. The figure goes into the pull request.
- [ ] The code; tests; commit.

### Task 6: Drawn

**Files:** create `crates/m7-app/src/landmarks_view.rs`; modify `main.rs`, `world_view.rs`,
`world_low_tests.rs`.

**Interfaces:** `WorldView::chunk_shown(&self, c: Cell) -> bool`; `landmarks_view::LandmarksPlugin`,
one system after `world_view::show`; component `LandmarkEntity { name: String }`.

- A part is one entity a side rule (one-sided triangles; two-sided ones with `double_sided` and no
  culling), `Rebased`, at its foot, its mesh in metres from the foot with the file's normals. Meshes
  are made once for a model's part and shared.
- It is there while the chunk (level 15) under its foot is shown, and casts the sun's shadow by the
  rule for buildings (`stream::chunk_casts`). Roughness is the ground material's 0.9.
- Until change B, `Always` is drawn as `Near`.
- **`low`'s budget sees it.** `world_low_tests::most` counts chunks and distant ground alone, so it gets
  the landmarks: each part's near triangles, by its box, where the chunk under its foot is in reach.
  `low` casts no shadow, so they count once there. `--bench` counts every mesh the view shows and in the
  shadow already, the landmarks in its group "everything else".

- [ ] Tests, seen to fail: `a_landmark_is_drawn_with_its_brick` (made-up set with the tower: its
  triangles, normals turned, colour as the brick's ground converts it; gone when the chunk is let go;
  gone when the scene changes); `two_parts_of_a_model_share_no_height` (seats differ, mesh shared);
  `low_counts_the_landmarks` (the made-up tower: 12 triangles more from where it is seen).
- [ ] The code; a picture of the made-up tower looked at; commit.

### Task 7: Arco's files, and the made-up area

**Files:** `models/build.sh`, `models/landmarks/arco-castle/part.txt` (new), every `built.txt` (they
hold the script's checksum), `model_files.rs` (`built_txt_holds_the_files`), `assets/overrides/` (table
above, its `files.txt` lists by `m7-overrides list`, `LICENCE.txt`), `README.md`, `models/LICENCE.md`,
`SCENE-LICENCE.md`, the tests that read the old paths (`landmark_models.rs`, `m7-scene`'s `placed.rs`,
`survey/test_survey.py`), `tools/test-made-up-area.sh`, `tools/made-up-area/{make.py,expected.json}`.

- **Which part a landmark lies in is its own to say**, not its family's: a model made by eye alone lies
  in `ours/`, one whose sizes were read in a survey in `open/`. `models/landmarks/<key>/part.txt` holds
  the one word, `open` for Arco's castle. `out_of` reads it and writes to
  `assets/overrides/<part>/models/<key>.glb`; anything but `open` or `ours` stops the build. It is one
  of the model's sources in `built.txt`, and `built_txt_holds_the_files` holds the `out` line to it. A
  test holds each place's file to lie in its model's part.
- **A new landmark edits no script:** `build.sh` finds the landmarks by their `part.txt`, and what a
  build reads beside its scripts is named in the folder too (`reads.txt`; Arco's: `rock.json`). A list
  in the script would change every model's `built.txt` for each landmark, and more are coming.
- **Licence, in a set.** `osm/` is covered by the text as it stands (OpenStreetMap, ODbL). `open/` gets
  its first credit under that text: LiDAR PAT 2014 / 2018, Provincia Autonoma di Trento, Servizio
  Geologico, CC BY 4.0, with what was made of it: walls measured, places read. A test holds each source
  credited there to `SCENE-LICENCE.md`.
- **Licence, in the repository.** The README licenses everything under MIT or Apache 2.0 but for the
  bricks' data, and names no file drawn on the map. So its licence paragraph gets a sentence:
  `assets/overrides/` has terms by part, `osm/` under the ODbL, in its `LICENCE.txt`; `models/LICENCE.md`
  names the castle's new place. **Found on the way:** `packaging/inputs/osm-edits.json`, drawn on the map
  too, is covered by no notice either; the same sentence can name it, if the owner agrees.
- **The made-up set** gets its own `overrides/` put over it. `expected.json` gains `landmark`: the
  tower's place, the house that is gone (900109), its 9 m.
- The build of all models needs Blender and runs once. The castle's GLB is compared byte for byte, and
  so is every other model's.

- [ ] Tests, seen to fail: `a_landmark_stands_in_the_made_up_village` (ignored; run by the script on
  the baked sets): with overrides no house 900109, the tower drawn, a car stopped by it, no tree and
  no parked car on it; the plain set has the house. `--check-bricks` passes on both. An ignored test
  for any set (`M7_WORLD`): `every_selector_of_a_set_finds_its_thing`.
- [ ] The files; `tools/test-made-up-area.sh`; `built_txt`, `place_names`, `landmark_models::`;
  commit.

### Task 8: Arco, looked at and measured; the documents

- **The set:** `~/data/7m/bricks/busa-v12/v11`, never written to: the files come from
  `--overrides assets/overrides`. Checked so far, by listing alone: both folders and their indexes are
  there, in the current format although the folder is called `v11` (the game reads two folders
  whatever holds them); the castle's brick 478213c has its map and its ground; the licence credits the
  Province; it has no `metadata/` and no `overrides/`. **Not checked:** that main's game opens it, and
  that the selectors find their houses and walls in it. The first step runs `--check-bricks` and
  `every_selector_of_a_set_finds_its_thing`. If a selector misses, the map's part is drawn again on
  the map, not widened.
- **Pictures**, offscreen, `low` and `high`, before and after, each looked at: from 510 m (photograph
  5856), from 850 m (5839, at the edge of `high`'s reach), and near by: the keep from uphill, the ring
  with the long wall, the palace, from the air. From 1.6 km (5831) nothing shows until change B.
- **To decide from them:** whether trees inside the ring and the keep need a `plan` in Arco's file.
- **Measures**, with and without overrides: triangles, and the castle's share of what `low` draws at the
  most (`low_keeps_its_budget_round_real_places`, with `LOW_NEAR` a place whose 500 m come within reach
  of the castle; it adds 1,476 at the most, against a limit of 450,000), with the shadow on `medium` and
  `high`; what is read when the region opens (the text files alone); a brick's joining time (the log's
  line), and the model's reading in it; the memory at its highest (`/usr/bin/time -l` on the same
  shots); the step's cost from Task 5. **Frame rate on `low` at Arco**: `--bench` opens a window on the user's screen, so it
  waits for the user's word.
- **Documents:** `docs/architecture.md` (the new modules and path), `docs/developing.md` (places,
  selectors, the 20 m, that a changed place is read at the next start), `docs/design.md` (Arco),
  `docs/manual.md` if it names what stands there, `models/README.md`, the castle's README, the note
  (built so far, when a thing is read, findings 1 to 3), `CHANGELOG.md`, one picture for `docs/img/` and `README.md`.

- [ ] Set checked; pictures; measures; documents; review; then the full round, main merged.

---

## Change A2: a place edited while it is driven

### Task 9: A changed file, read again

**Files:** `overrides.rs`, `overrides_watch.rs`, `landmarks.rs`, `world_folders.rs`,
`world_bricks.rs`, `world_store.rs`, `world_view.rs`, `layout.rs`.

**Interfaces:**

```rust
pub struct Changed { pub trees: bool, pub files: BTreeSet<String> }
pub fn look_again(root: &Path) -> Result<Changed, String>;        // overrides; was Result<bool, _>
impl Bricks { pub fn take_again(&self) -> BTreeSet<Cell>; }       // the bricks reached, by the old files and the new; their caches let go
impl World  { pub fn read_again(&self, bricks: &BTreeSet<Cell>); }
impl WorldView { pub fn let_go(&mut self, commands: &mut Commands, bricks: &BTreeSet<Cell>); }
impl Layout { pub fn withdraw(&mut self, i: u32); }               // out of the grid; its index stays
```

- A tree's model still counts `generation` up and redraws every chunk. A place, its model or a file of
  `osm/` lets go of the bricks it reaches alone: their joined scenes, drawings, edges and maps.
- A felt tile in memory stays under the car until the new one is read. An answer asked for before the
  change is thrown away (a round's number goes with each job).
- `Index::obstacles` keeps, for each obstacle, its index and who gave it (tiles, landmarks). One that
  nobody gives any more is withdrawn.
- **What a file reaches**: the bricks that hold a foot, a plan or a selector of it, and the eight round
  each (my call: a neighbour's junctions are laid out from the same map). Known from the text alone.
- A model that a place's new text names is read before the bricks are joined again, as in A.
- Task 2's guard goes, with its test and its line in the log.

- [ ] Tests, seen to fail: `a_withdrawn_obstacle_is_hit_no_more_and_no_index_moves`;
  `a_moved_landmark_moves_while_the_game_runs`, as stage 1's watch test is made: the tower's `at`
  changes by 20 m under a driven car; the new one is drawn and hit, the old place is free, the house
  that is no longer named is back, the bricks out of reach keep the pictures they had; then the file
  breaks, and what stands stays.
- [ ] The code; tests; `overrides_watch::` of stage 1 green; commit.
- [ ] By hand, once: Arco's file edited with `--overrides assets/overrides` while driving there; the time
  from saving to seeing. Documents; review; the full round, main merged.

---

## Change B: from far

Rewritten on 29 December 2026, after the ground's colours (#206) changed how the distant ground is kept, and after the
user chose the ground by pictures. The tasks 10 to 12 this plan had before stand in its history.

**What is built.** A part that its place's file calls `shown: Always` is seen as far as the middle view reaches, 5,120 m, on
ground fine enough to carry it.

**How the middle view works, as read.** A middle object is one brick (level 11) of ground on a 64 m lattice, kept as patches by
chunk (level 15). `world_view` leaves out a patch whose chunk is shown and lowers the rest for the earth's curve. Since #206 an
object in memory (`world_store::Distant`) knows what it was made with, and a thread of its own (`World::renew`) makes it again
and puts it in the place of the one there.

**Decided**

- **The parts go into the patches.** A landmark is drawn near exactly when the chunk under its foot is shown, and the patch of that
  chunk is left out exactly then. So the lighter triangles in that patch are drawn once at every distance, with no entity and no
  draw of their own. A patch holds one normal a triangle and one culled material: no lighter version has a surface seen
  from both sides, and Arco's smooth ones (70 triangles) are shaded flat.
- **The ground is the brick's own, on 8 m cells** in every patch within 64 m of such a part, one cell of the coarse ground (the user's choice of 29 December,
  from pictures at 510, 850, 1,600 and 2,900 m, beside the surveyed sheet and 16 m cells). The heights are the measured ones of the
  brick, so a place needs no file and no survey. `kept_from_far` is read and checked as before, and not built.
- **Ground and parts are one step**: on the 64 m ground alone the castle hangs in the air by tens of metres.
- **The loaders wait for none of it.** A middle object lists its tiles, so one that waited for a model would hold back the near ground.
  Each is made as today, and looked at again by the renewal's thread. A model that never answers costs nothing: the object of before stays.
- **Nothing else changes.** Without a part `Always` every distant object is the same to the bit. No obstacle is added.

**Measured on the throwaway build** (Arco's middle object, M5 Max): 36,770 triangles today, 50,122 so (44,892 with 30 m round the parts, which
left a cone of smeared crag at its foot); the mesh made again on the main
thread in 0.9 ms (median) both ways; 20 to 40 ms to make, and 57 to 71 ms to read the brick's heights, on another thread.

### Task 10: The brick's measured heights, and a patch on finer cells

**Files:** `world_folders.rs`, `world_bake.rs`.

**Interfaces:** `Folders::measured(&self, c: Cell) -> Result<Option<Measured>, String>`; `Measured::at(x, z) -> f64`, between four nodes,
NaN where one is missing. `Land` gains `fine: Option<&Measured>`, asked before the far field.

- A patch on finer cells has its skirts reach below the coarse ground beside it, so no gap shows between the two.
- **Its border is softened.** In the pictures from 2.9 km a straight edge shows where the fine patches end. Towards a coarse patch the last
  28 m go over into the coarse lattice's heights and colours (our choice). If that spoils a crag that is cut there, it is reported and shown.

- [ ] Tests, seen to fail: `measured_is_the_bricks_own_height`; `a_fine_patch_leaves_no_gap_beside_a_coarse_one`, on a made-up cliff;
  `distant_ground_without_a_far_part_is_as_before`, to the bit.

### Task 11: The parts in their patches

**Files:** `landmarks.rs`, `placed.rs`, `world_bricks.rs`, `world_store.rs`.

**Interfaces:** `Region::from_far(&self, b: Cell) -> Result<Vec<Arc<Planned>>, String>`, the parts `Always` whose foot lies in brick `b`;
`Bricks::far_of(&self, c: Cell) -> Result<FarOf, String>`, their triangles by chunk, the patches that get finer cells, and a stamp;
`Bricks::distant_in(c, look, &FarOf)`; `Distant` gains `far: Option<u64>`, None while nobody has asked.

- A part with `seat: Ground` stands on `measured` until its brick is joined. Arco's stand as near by to 2 cm, but for the long wall, 14 cm
  lower. A difference of more than 10 cm is said in the log when the brick is joined.
- `World::renew` also takes the objects whose `far` is None. `Found::Same` answers for a look and a stamp that have not moved.
- `shown: Always` leaves the list of what is not used yet.

- [ ] Tests, seen to fail: `a_part_is_drawn_once_at_every_distance` (near, far, never both, none beyond the middle view);
  `a_part_called_near_is_not_in_the_distant_ground`; `the_near_ground_does_not_wait_for_a_far_part` (a model that does not answer: the
  tiles come, the object stays, and has the part once it answers); `low_counts_the_landmarks`, from far too; the made-up area's tower `Always`.

### Task 12: The near parts under one chunk as one mesh

**File:** `landmarks_view.rs`. A step of its own: it answers the 151 mesh draws of 150 that change A brought to `low`.

- The parts whose feet lie in one chunk are one entity, and one more where something of them is seen from both sides.
- **Measured before and after**, or dropped and said: mesh draws on `low` at Arco, the slowest frame (`--bench`, on the user's word), the
  shadows by picture.

- [ ] Tests, seen to fail: `parts_under_one_chunk_are_one_mesh`; the parts come and go with their chunk as before.

### Task 13: Looked at and measured; the documents

- Pictures at 510, 850, 1,600 and 2,900 m on `low`, `medium` and `high`; a drive from 5 km to the gate in steps, to see the change from
  far to near. No wall may hang.
- With and without: triangles at `low`'s most, the slowest frame on that drive, memory, the time until the castle is there.
- The coast, on its published bricks (`~/data/7m/bricks/online-coast-2026-12-29`, read only): the castle and Torre Selichente called `Always` in a
  copy of the folder, looked at. In the repository `shown` stays the owner's to write; the pull request suggests the two.
- **Found on the real bricks:** `a_brick_is_the_same_whatever_its_places_are_called` compares a set with a renamed copy that has no
  overrides, so the castle's brick differs. The copy takes them along.
- The documents: `architecture.md`, `developing.md`, `design.md`, `manual.md`, `models/README.md` and the castle's, the overrides note (as
  built, and that `kept_from_far` is not needed so far), `CHANGELOG.md`, a picture.

- [ ] Pictures; measures; documents; review by a second reader; then the full round, main merged.

## Put off: change A2, a place edited while it is driven

The user put it off on 29 December 2026. What Task 9 above says of its aim stands. What the code has changed since:

- `overrides::late` and `look_again` are the colours' too now; a place is taken in where `made.places = before.places` stands.
- `WorldView::let_go` is not needed: a chunk shown stays until its successor is there. But `Shown.of` is one number for the whole world; a
  brick needs a stamp of its own, or every chunk is read again.
- `Folders::landmarks` has to be replaceable, and the caches of joined bricks need the stamp in their key.
- `Layout::withdraw` can lean on `Layout::moved` (#205).
- A parked car that was pushed holds its obstacle's number. Proposed: it stays where it is, and one that is no longer parked goes with its drawing.

## Not found out, and said so

- That `contact.rs` carries a car over the joints of these shapes (Task 5 finds out).
- What the castle's obstacles cost a step; any frame rate, loading time or memory of this.
- Whether the map's selectors match the records of the set at hand.
- Whether the lidar's tops inside the ring and the keep become trees that look wrong.
- What the globe and the small map show where a house went: not read.
