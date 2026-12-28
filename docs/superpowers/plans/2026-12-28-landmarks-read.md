# Stage 2, first part: a place file read, a landmark's model ready to draw and to hit

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`)
> syntax for tracking.

**Goal:** The game's code can read a place's file and a landmark's model, and turn a placed part
into the triangles it draws and the obstacles a car hits. Nothing calls it yet.

**Architecture:** Three pieces in files of their own, none of which the join, `road_view.rs`,
`world_bricks.rs` or the fetcher knows: `m7_scene::placed` reads a place's `.ron` and the far
ground's `.json` (plain data, no Bevy); `m7-app`'s `landmark_models` reads a model into parts with
their solid shapes; `m7-app`'s `placed` turns a part at a place into a mesh and into obstacles of
the kind the game's layout already has. The second part of the stage wires them into the join and
the world, after the owner's coming fixes and after stage 1.

**Tech stack:** Rust (`m7-scene`, `m7-app`), Python for the made-up area (`make.py`).

**Spec:** `docs/superpowers/specs/2026-12-28-overrides-design.md`, on main ("What the game does with
it", "Models", "The ground": ground kept from far, "Arco's castle, as the example", stage 2).

**Base and branch:** `feat/landmark-model-arco` (the castle's model with its solid shapes, main
0cdae5b7 merged in); a branch `feat/landmarks-read` stacked on it. Commits carry
`git -c user.email=862998+AmailP@users.noreply.github.com`.

## Global constraints

- Not touched, so that nothing collides with stage 1 (`feat/overrides-read`) and the owner's
  coming fixes: `crates/m7-scene/src/join/`, `road_view.rs`, `world_bricks.rs`, `world_fetch.rs`,
  `world_store.rs`, `world_folders.rs`, `world_view.rs`, `scripts/`, `models/build.sh`.
  `crates/m7-scene/src/lib.rs` and `crates/m7-app/src/main.rs` get their `mod` lines alone.
- Nothing is called from the running game: `7m --selftest` prints the same lines (save before
  Task 1, diff after the last). `cargo build --release --workspace` gives no warnings: what
  nothing calls yet carries `#[allow(dead_code)]` with a line saying which change will call it.
- One new dependency, of `m7-scene`: `ron = "0.12"`, the version `m7-inputs` and `m7-open` have,
  for the place file the note writes in RON. No other.
- The licence wall is not opened: no walled crate changes.
- No file of a place is compiled into a program; tests read theirs from disk.
- No place is named in running code (`place_names_tests.rs`): Arco's files are read by tests.
- The castle's drawn parts and its file do not change by a byte.
- One build or test run at a time across agents (`pgrep -fl 'cargo|blender'`). `M7_HOME` is a
  scratch folder for every run.
- Nothing is pushed and no pull request is opened without the user's word.

## Review focus

1. A heading: the model's north is `heading_deg` east of true north, and the frame's −z is not
   true north either. A part must land where its survey has it, to centimetres (Task 3).
2. A place file with a field the reader does not know, a node twice, a place off the earth: an
   error that names the file's entry; nothing half read (Task 1).
3. A solid shape named for a part the model does not have, or one that is no upright convex
   prism: the model is refused with that node's name (Task 2).
4. An obstacle's height range is in the world's metres above the sea, over the part's own ground,
   not over zero (Task 3).
5. A far sheet whose rows are not all as long as it says: refused (Task 1).

---

### Task 1: A place's file and the far ground's sheet, read

**Files:**
- Create: `crates/m7-scene/src/placed.rs`
- Modify: `crates/m7-scene/src/lib.rs`, `crates/m7-scene/Cargo.toml`,
  `models/landmarks/arco-castle/place/arco-castle.ron` (its `ground` entry loses `outline`)

**Interfaces:**
- Produces, in `m7_scene::placed`:

```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seat { Ground, Height(f64) }          // on the game's ground; or metres above the sea
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown { Near, Always }                 // with its brick; or from far too
#[derive(Clone, Debug, PartialEq)]
pub struct Part { pub node: String, pub at: [f64; 2], pub heading_deg: f64, pub seat: Seat, pub shown: Shown }
#[derive(Clone, Debug, PartialEq)]
pub struct Place { pub label: String, pub model: String, pub parts: Vec<Part>, pub plan: Vec<[f64; 2]> }
#[derive(Clone, Debug, PartialEq)]
pub struct Trees { pub label: String, pub list: String, pub outline: Vec<[f64; 2]> }
#[derive(Clone, Debug, PartialEq)]
pub struct Kept { pub label: String, pub kept_from_far: String }
#[derive(Clone, Debug, PartialEq)]
pub struct Faces { pub label: String, pub list: String }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct File { pub drawn_from: String, pub places: Vec<Place>, pub trees: Vec<Trees>,
                  pub ground: Vec<Kept>, pub faces: Vec<Faces> }
/// What a place's file says, or every fault in it, each with the entry it is in.
pub fn of(text: &str) -> Result<File, String>;

/// Ground kept from far: a grid of heights [m above the sea] between four corners.
#[derive(Clone, Debug, PartialEq)]
pub struct Far { pub drawn_from: String, pub cell_m: f64, pub columns: usize, pub rows: usize,
                 pub corners: [[f64; 2]; 4],      // south-west, south-east, north-east, north-west
                 pub heights: Vec<f32> }          // row by row from the south, each from the west
impl Far {
    pub fn of(text: &[u8]) -> Result<Far, String>;
    /// Latitude and longitude of a node: its share of the way between the corners.
    pub fn place(&self, column: usize, row: usize) -> [f64; 2];
    pub fn height(&self, column: usize, row: usize) -> f32;
    /// Its corners in turn: the outline of the ground it keeps.
    pub fn outline(&self) -> [[f64; 2]; 4];
}
```

- The file's form is the note's ("Arco's castle, as the example"), with one change: a `ground`
  entry has no `outline`, since the sheet's own corners are it (one place for one fact). Every
  section may be left out; `shown` is `Near` and `seat` is `Ground` where left out; `plan` is
  empty where left out.
- Faults, all found before any is returned: an unknown field; no `drawn_from`; a file that says
  nothing; a place without parts; a node twice in one place; a `model` that is no key (lower-case
  letters, digits and `-`, beginning with a letter); a point off the earth; a `heading_deg`
  outside 0 up to 360; an outline with fewer than three corners, crossing itself or without area
  (`m7_cells::outline::fault`, as `open-rules.ron` is held); a `list` or `kept_from_far` that is
  no plain file name ending in `.tsv` or `.json`.
- `Far::of` takes the draft's form (`models/landmarks/arco-castle/place/arco-castle.far.json`):
  `about` is for the reader and is not kept; the cut is the one the draft says, and another is
  refused; rows of other lengths than `columns`, or other than `rows` of them, are refused.

- [x] **Step 1: Write the failing tests** (module `tests` at the file's end):
  `arcos_draft_reads` (the draft `.ron` from disk: one place of five parts, the keep at
  (45.921747, 10.887958) with heading 1.36, `Ground`, `Always`; one list of trees with eight
  corners; one sheet kept; one list of faces); `every_fault_is_named` (each of the faults above,
  on a text of its own, and two at once both named); `what_is_left_out_has_its_default`;
  `arcos_far_sheet_reads` (32 by 58, its four corners, `place(0, 0)` its south-west corner and
  `place(31, 57)` its north-east, `height(0, 0)` 170.5); `a_far_sheet_out_of_shape_is_refused`.
- [x] **Step 2: Run to see them fail.** `cargo test --release -p m7-scene placed::`
- [x] **Step 3: Write the module**; add `ron` to `m7-scene` with a line saying why; take
  `outline` out of the draft's `ground` entry.
- [x] **Step 4: Run.** `cargo test --release -p m7-scene placed::` and
  `cargo test --release -p m7-cells` (the wall reads `Cargo.lock`). Expected: PASS.
- [x] **Step 5: Commit** "A place's file and the far ground's sheet are read".

### Task 2: A landmark's model, read into parts and solid shapes

**Files:**
- Modify: `crates/m7-app/src/landmark_models.rs` (no longer for the tests alone),
  `crates/m7-app/src/main.rs`

**Interfaces:**
- Consumes: `models::read`, `model_contract::Contract`.
- Produces:

```rust
/// A shape a car hits: an upright convex prism about its part's foot. The outline is seen from
/// above, counter-clockwise, as (east, north) [m]; foot and top are over the part's zero [m].
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Solid { pub outline: Vec<[f64; 2]>, pub foot: f64, pub top: f64 }
/// A part: its triangles about its own foot as (east, up, north) [m], each corner with its
/// colour (sRGB, as `MeshBuilder::colour`), and the shapes a car hits of it.
pub(crate) struct LandmarkPart { pub name: String, pub corners: Vec<[f32; 3]>,
                                 pub colours: Vec<[f32; 4]>, pub solids: Vec<Solid> }
pub(crate) struct Landmark { pub key: String, pub parts: Vec<LandmarkPart> }
/// The model `bytes` of the landmark `key`, or everything wrong with it.
pub(crate) fn landmark(key: &str, bytes: &[u8]) -> Result<Landmark, String>;
```

- Any model is taken, by what it is: the root named by the key; every node that is no solid is a
  part; `solid_<part>` and `solid_<part>_<n>` are the part's shapes. Refused, each with the
  node's name: a solid of a part that is not there; a solid that is no upright convex prism (the
  test's own `Prism::of` is the rule: it moves into the code); a part without triangles; images
  (the reader's). A part without a solid is no fault here: whether it may take something away
  is the join's to say.
- The axes are said once, here: the file's +X east, +Y up, −Z north.

- [x] **Step 1: Write the failing tests**: `arcos_castle_is_five_parts_with_their_shapes` (the
  counts 6, 10, 20, 12, 13; 1,504 triangles; every corner of a part's masonry within 0.3 m of
  one of its shapes, as the present test has it); `a_solid_of_no_part_is_refused`,
  `a_solid_that_is_no_prism_is_refused` (models put together by the test). The present tests
  stay green.
- [x] **Step 2: Run to see them fail.** `cargo test --release -p m7-app -- landmark_models::`
- [x] **Step 3: Write it.**
- [x] **Step 4: Run.** PASS, with `built_txt` and `--test model_sources`.
- [x] **Step 5: Commit** "A landmark's model is read into its parts and the shapes a car hits".

### Task 3: A part at a place: its triangles and its obstacles

**Files:**
- Create: `crates/m7-app/src/placed.rs`
- Modify: `crates/m7-app/src/main.rs`

**Interfaces:**
- Consumes: Task 1's `Part`, Task 2's `LandmarkPart`; `layout::{Obstacle, ObstacleKind, Shape}`;
  the frame (`m7_scene::s2frame::S2Frame`, as `world_bricks` holds it for a region).
- Produces:

```rust
/// Where a part stands in a region's frame: its foot [m], and the turn about Y that takes the
/// model's north to where the part's heading points there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stand { pub foot: [f64; 3], pub turn: f64 }
/// `ground`: the height of the game's ground at a place of the frame [m above the sea].
pub(crate) fn stand(frame: &S2Frame, part: &m7_scene::placed::Part,
                    ground: &dyn Fn([f64; 2]) -> f64) -> Stand;
/// The part's corners in the frame, three a triangle, with their colours.
pub(crate) fn triangles(part: &LandmarkPart, at: &Stand) -> (Vec<[f64; 3]>, Vec<[f32; 4]>);
/// What a car hits of it: each side of each shape, as a building's sides are taken
/// (`Layout::road`): a `Shape::Segment` of `r` 0.1 between the shape's foot and top there.
pub(crate) fn obstacles(part: &LandmarkPart, at: &Stand) -> Vec<Obstacle>;
```

- True north in the frame at a place is found from the frame itself (two places on one
  meridian), not taken for −z. `Seat::Ground` stands the part's zero on `ground` at its place;
  `Seat::Height(h)` on `h`.
- The obstacles are of `ObstacleKind::Wall`. Their height range is the world's.

- [x] **Step 1: Write the failing tests**, in the Busa's frame (the frame of level-5 cell 4784,
  made by the test as `world_folders`' tests make a frame; no brick is read):
  `grid_north_lies_0_415_degrees_east_of_the_frames_minus_z_at_arco` (the trial's figure, within
  0.01°, for a heading of 1.36); `the_long_walls_far_end_lands_where_it_was_surveyed` (the wall
  runs 76 m from its foot; its far end's surveyed place, by the model's README turned into
  latitude and longitude with `survey/lidar.py`, is written into the test; within 5 cm);
  `a_part_on_the_ground_takes_its_height_and_one_at_a_height_its_own`;
  `a_shapes_sides_are_its_obstacles` (a square shape of 2 m at a stand turned by 90°, on ground
  at 250 m: four segments, their ends where the turn puts them, their range 250 + foot to
  250 + top); `the_castles_obstacles_close_its_walls` (for the ring wall: every drawn corner
  seen from above lies within 0.4 m of an obstacle's segment or inside a shape).
- [x] **Step 2: Run to see them fail.** `cargo test --release -p m7-app -- placed::`
- [x] **Step 3: Write it.**
- [x] **Step 4: Run.** PASS.
- [x] **Step 5: Commit** "A part at a place: the triangles it draws, the obstacles a car hits".

### Task 4: The made-up area's landmark

**Files:**
- Modify: `tools/made-up-area/make.py`, `tools/made-up-area/README.md`
- Create (written by `make.py`): `tools/made-up-area/overrides/open/tower.ron`,
  `tools/made-up-area/overrides/open/models/tower.glb`,
  `tools/made-up-area/overrides/osm/tower.json`

- A plain tower: a square of 4 m, 9 m tall, twelve triangles, one material, with one solid shape
  `solid_tower`; a root `tower`. `make.py` puts the binary glTF together itself (no Blender in
  that script), twice the same bytes.
- `tower.ron`: one place, one part, on the ground, with a heading that is not 0, in the place of
  one of the village's houses (say which in the README, by what the house is). `tower.json`, in
  the form of the note's example: a point in that house's outline, `"7m:replaced": "building"`.
- The folder has no `files.txt` and no licence yet: those come with stage 1's program, and the
  second part of this stage puts the folder into the baked set. `expected.json` does not change
  yet.

- [x] **Step 1: Write the failing tests**: in `m7-scene`'s `placed` tests, `the_made_up_tower
  _reads` (the `.ron` from disk); in `m7-app`'s `landmark_models` tests, `the_made_up_tower_is_a
  _part_with_its_shape` (12 triangles, one shape of 4 by 4 m from 0 to 9 m).
- [x] **Step 2: Run to see them fail.**
- [x] **Step 3: Write `make.py`'s part and run it**; a second run changes no file
  (`git status --short tools/made-up-area`).
- [x] **Step 4: Run** the two tests, and `tools/test-made-up-area.sh`, which must pass as it does
  today (the baked sets do not have the folder yet).
- [x] **Step 5: Commit** "The made-up area has a landmark of its own".

### Task 5: The documents

**Files:**
- Modify: `docs/architecture.md` (the two modules and the reader in `m7-scene`, as code nothing
  calls yet), `docs/developing.md` (the place file's form and the far sheet's, with the draft's
  path), `models/landmarks/arco-castle/README.md` (the `ground` entry), `CHANGELOG.md`
- Modify: `docs/superpowers/specs/2026-12-28-overrides-design.md`: the example's `ground` entry
  without its `outline`, and one line under "The ground" saying the sheet's corners are the
  outline; the far sheet's form (corners, columns, rows, the cut) where the note says it is to
  be settled.

- [x] **Step 1: Write them.**
- [x] **Step 2: Run** `cargo test --release -p m7-cells` and
  `cargo test --release -p m7-app -- place_names`.
- [x] **Step 3: Commit** "Docs: a place's file, the far sheet, a landmark's model as the game
  reads them".

## After the tasks

A separate reviewer reads the change (ask the stream `feat/overrides`); its findings are fixed with
targeted runs. Then, with the latest main merged, the project's full list runs once.

## Not in this plan (the stage's second part)

Reading these files from a set's `overrides/`; taking the map's buildings and walls away in the
join; seating the parts on the joined ground and drawing them with the bricks; their obstacles in
the world's layout; the parts and the kept ground in the far view; the watch for a changed file;
the measures and the pictures. They wait for stage 1 (`feat/overrides-read`) and for the owner's
fixes to the join on main.

---

# Third part: the owner's two points on the castle (28 December 2026)

baol merged the castle's model (#176) with two points for its next change. The user's word: both in
this pull request.

### Task 6: The ruined wall between keep and palace

**What the lidar has**, read again for this (first-return surface and terrain model, 0.5 m):

- The tall wall's top lies on a line from E 646419.2 N 5087065.5 to E 646423.3 N 5087071.5 (a line
  fitted through the highest cells of each row: E 419.16 at N 65.5, E 423.47 at N 71.5). 7.3 m, not
  8.9. Tops: 247.0 at the corner, down to 245.5 at 1.2 m, 247.5 from 1.8 to 6.1 m, falling to its end.
- The short wall climbs from E 646416.7 N 5087067.2 to that corner, 3.0 m: 239, 242 at 1 m, 244 at
  1.5, 247. The one built stood on bare ground (nothing over 1 m there).
- So the owner's reading holds. Checked apart from it in the contributor's photograph from the
  south (IMG_5856): from there the tall wall would show 4.46 m wide on his figures, and 6.9 m on
  the old ones; the picture has 4.45 m.
- The same photograph shows two openings, one over the other, in the tall wall 1.4 m from the
  corner, at about 241.9 and 237.9 m; the model had three in the short wall.

- [x] `CORNER` becomes one line round the corner, mitred there (`CORNER_WEST` goes); tops as above,
  thickness 1.0 m as before, base 2 m under the lowest ground beside it (227.0 m); the two openings
  in the tall wall. `models/build.sh arco-castle`: its `.glb` and `built.txt` alone change.
- [x] `survey/trees.py` keeps trees off the new line; the list written again if a row moves.
- [x] The map's part, outside the repository: its line at the ruin held against the new wall.

### Task 7: A lighter version of each part

**From where:** the far view, beyond the chunks round the car: from 350 m on `low` (1280 x 720), 700
on `medium` (1920 x 1080), 900 on `high` (`loaded`, `assets/quality.json`). At the game's lens (60
degrees upright, assumed) a pixel there is 0.56, 0.75 and, on 1440 lines, 0.72 m. What is smaller
than 0.5 m is left out, and a line may move by as much.

- A thin wall (under 1 m) is one sheet along its middle, seen from both sides; traced points are
  dropped where the line through the rest keeps within 0.5 m; a step of 1 m or less becomes a slope;
  no face looks down; an opening is one pane; a merlon is two panes without its fork, as high as
  the forked one is in the mean. The rock-coloured skirts stay where they are over 0.5 m tall.
- Nodes `lighter_<part>` at the part's place, named by `m7_lighter` on the part. No solid shape.
- Aim: under a fifth of the 1,504 triangles (300).

**Interfaces** (`landmark_models`, `placed`):

```rust
/// Triangles about a part's foot, three corners each, with their colours.
pub(crate) struct Drawn { pub corners: Vec<[f32; 3]>, pub colours: Vec<[f32; 4]> }
pub(crate) struct LandmarkPart { pub name: String, pub near: Drawn, pub lighter: Option<Drawn>, pub solids: Vec<Solid> }
impl LandmarkPart { /// What is drawn of it: from far its lighter version, where it has one.
    pub fn drawn(&self, far: bool) -> &Drawn; }
pub(crate) fn triangles(part: &LandmarkPart, at: &Stand, far: bool) -> (Vec<[f64; 3]>, Vec<[f32; 4]>);
```

- [x] Tests first. The castle: five parts, each with a lighter one, under 300 triangles in all,
  within the near one's bounds and reaching them to 1 m; the lighter node is no part. Refused with
  the node's name: `m7_lighter` that is no name, names no node, a solid, itself, another part's
  lighter one, or one that has a lighter one itself; a lighter node turned, apart from its part,
  without triangles, or with a shape named for it. `triangles` far and near, and near where a part
  has no lighter one.
- [x] The build; then near and lighter side by side in Blender from 350, 700 and 900 m all round and
  from the photographs' distances (510, 850, 1,630 m), looked at and measured before it is done.

### Task 8: The note and the documents

- [x] The note: `solid_<part>_<n>` in the answer to the page's third question; in "Models", that a
  landmark's part names its lighter node as a tree's `near` does. The castle's README, the models'
  README, `docs/developing.md`, `docs/architecture.md`, `CHANGELOG.md`.

Then the targeted runs, a review of these commits, the full round on the final code with main merged,
and the pull request's text.
