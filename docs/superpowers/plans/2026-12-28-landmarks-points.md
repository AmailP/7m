# The owner's points on the landmark readers (pull request #180)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`)
> syntax for tracking.

**Goal:** What the readers of #180 lose or let through without a word is carried or refused, and a
landmark's obstacles are no more, and no wider, than its walls.

**Architecture:** All in the three files of #180. `landmark_models` carries what a surface says and
refuses what the game could not draw as built; the game's `placed` works out from a part's shapes
the lines a car hits; `m7_scene::placed` holds a height and a node's name to what they can be.
Nothing calls them yet, as before.

**Tech stack:** Rust (`m7-app`, `m7-scene`). No new dependency, no change of a model.

**Spec:** the owner's comment on #180 (its three points and its small ones are the tasks below) and
`docs/superpowers/specs/2026-12-28-overrides-design.md`, "Models".

**Base and branch:** `feat/landmarks-points`, from main 5b3a8782. Commits carry
`git -c user.email=862998+AmailP@users.noreply.github.com`.

## Global constraints

- Touched: `crates/m7-app/src/landmark_models.rs`, `crates/m7-app/src/placed.rs`,
  `crates/m7-scene/src/placed.rs`, the docs, the overrides note, the castle's README. Nothing else;
  above all not `join/`, `road_view.rs`, `world_*.rs`, `models.rs`, `model_contract.rs`,
  `tree_models.rs`, `scripts/`, `models/build.sh`.
- Every limit has its reason beside it and is flagged as my call.
- No place is named in running code (`place_names_tests.rs`).
- rustfmt (edition 2021) on `m7-app`'s two files alone; `m7-scene` keeps its long lines.
- One cargo, rustc or Blender at a time over all streams; after a run of `m7-app` the slot stays
  free for three minutes.
- Nothing is pushed. Each task ends with targeted runs; the full list runs once, after the review.

**Fast tests** (`M7_HOME` a scratch folder, `M7_SNAPSHOT_AT_FRAME=999999`):

```sh
cargo test --release --config profile.release.package.m7-app.codegen-units=16 -p m7-app --bin 7m -- landmark_models:: placed::
cargo test --release -p m7-scene placed::
```

## Review focus

1. Two stretches of a wall with different feet and tops: over the heights only one has, their
   shared side is outside and must stop a car (Task 3).
2. A side that lies in the outer face of an overlapping shape, not inside it: it stays (Task 3).
3. A thin wall in several stretches: its lines meet end to end, or a corner of a car catches
   between them (Task 3).
4. A part drawn from both sides beside one that is not, in one node with two materials: each
   triangle keeps its own (Task 1).
5. A misspelt property on a shape, on the root or on a material, not on a part alone (Task 2).

---

### Task 1: What a surface says is carried

**Files:** `landmark_models.rs`, `placed.rs` (`m7-app`), tests in both.

**Interfaces:** `Drawn` gains `normals: Vec<[f32; 3]>` (one a corner, (east, up, north), as the file
has them) and `double_sided: Vec<bool>` (one a triangle). `placed::triangles(part, at, far)` returns
`Mesh { corners: Vec<[f64; 3]>, normals: Vec<[f32; 3]>, colours: Vec<[f32; 4]>, double_sided: Vec<bool> }`.

- [ ] Tests, seen to fail: `a_surface_keeps_its_normals_and_its_two_sides` (a node of two materials,
  one double-sided, with a normal that is not its face's: near and lighter both keep them, in the
  part's axes); `the_castles_bends_stay_smooth` (the ring wall has corners whose normal is not their
  triangle's, near and lighter; every normal is 1 long; nothing is double-sided); in `placed`, a
  quarter turn takes a normal to the east to +Z and leaves one up, and the two sides go along.
- [ ] The code. The comments say what the drawing owes to each: the normal lights the corner and is
  not made anew from the triangle; a double-sided triangle is seen from behind too, lit there by the
  normal turned round; every other from its front alone. And what is still not carried: roughness.
- [ ] Fast tests green; commit.

### Task 2: What the model reader refuses

**Files:** `landmark_models.rs`.

**Interfaces:** `const PART_TRIANGLES: usize = 3000`, `const MODEL_TRIANGLES: usize = 6000`.

- **3,000 triangles for a part**, near: what the project holds a driven car to
  (`models::DRIVEN_BUDGET`), which is seen from nearer. The castle's largest has 500.
- **6,000 for a model's parts together**, near: drawn twice on `low`, in the picture and in the
  shadow, 12,000, which goes into the 18,575 the lot leaves of `bench::BUDGET_TRIS_TARGET`. Four
  castles.
- **A lighter version has fewer triangles than its part**; so both limits hold from far too.
- **A node without a name** (nothing, or blanks alone) is refused.
- **A property `m7_...` that is not read** is refused by its name: any but `m7_lighter` on a node
  below the root, any at all on the root or a material.

- [ ] Tests, seen to fail: `a_model_too_heavy_is_refused` (3,000 taken, 3,001 refused; two parts of
  3,000 taken, with one triangle more in a third refused; the message has the count and the limit);
  `a_lighter_version_is_lighter` (as many triangles as its part: refused);
  `a_node_without_a_name_is_refused`; `a_property_that_is_not_read_is_refused` (`m7_ligther` on a
  part, on a shape, on the root, on a material; `note` is let be).
- [ ] The code; the older tests' `low()` becomes lighter than `cube()`.
- [ ] Fast tests green; commit.

### Task 3: A wall's obstacles are its outside

**Files:** `placed.rs` (`m7-app`), `landmark_models.rs` (`Solid::holds`).

**Interfaces:** `Solid::holds(&self, p: [f64; 2], by: f64) -> bool` (p inside the outline or within
`by` of each of its sides' lines); `obstacles(part, at)` as before.

- **A side inside another shape of the part is no obstacle, over the heights that shape has.** It is
  inside where its two ends are in the other's outline (to a millimetre) and the place 1 cm outward
  of its middle is too. What is left of its height, under the other's foot or over its top, stays:
  up to two pieces a side.
- **A shape less than 0.2 m thick is one line along its middle, as thick as it is**, as the game
  takes a wall (`Layout::road`, half its thickness to either side) and a shelter's post (a point).
  Its ends are drawn in by that half, so it is as long as drawn, but where the next stretch goes on
  from it: there the line runs to the joint. Such a shape hides no side of another.
- **A thicker one is still hit 0.1 m outside its drawn faces**, as every building is.
- **What the step costs in the world is still owed**, by stage 2's second part: said in the code,
  the note and `docs/developing.md`.

- [ ] Tests, seen to fail: `a_side_two_shapes_share_is_no_obstacle` (same heights: 6 of 8 left);
  `where_one_stretch_stands_higher_its_side_stays` (feet −1 and 0, tops 3 and 5: the shared side
  is left from −1 to 0 and from 3 to 5); `a_side_in_anothers_outer_face_stays`;
  `a_thin_shape_is_as_wide_as_it_is_drawn` (post 0.1 by 0.1 a point of reach 0.05; plate 0.1 by 2 m;
  0.2 by 0.2 m still four sides); `a_thin_walls_stretches_meet`; and
  `the_castles_obstacles_leave_no_way_in`: along every side of every shape of the castle, every
  0.25 m of its length and at every height between two feet or tops, a place 5 cm outward is inside
  another shape at that height or in the reach of an obstacle. It holds for the code of today; it is
  seen to fail with the shared sides dropped over their whole height. The count for each part is
  printed, then written into the test.
- [ ] The code; fast tests green; commit.

### Task 4: The place's file, the wall's bound, and what the documents say

**Files:** `m7-scene`'s `placed.rs`; the wall's test in `m7-app`'s `placed.rs`;
`docs/developing.md`, `docs/architecture.md`, `models/README.md`, the castle's README, the overrides
note, `CHANGELOG.md`.

- **A seat's height lies between −500 and 9,000 m** (my call): the lowest dry land is a shore some
  430 m under the sea and sinks by about a metre a year, the highest top is 8,849 m; both rounded
  outward.
- **A part without a node's name** is refused in the place's file too.

- [ ] Rows in `every_fault_is_named`, seen to fail: `Height(43150)`, `Height(-501)`, `node: ""`;
  `Height(-500)` and `Height(9000)` are taken. The code.
- [ ] The wall's test prints what it reaches; its bound becomes 0.02 m if that leaves room, else
  what it can hold with the reason.
- [ ] The documents: the shape under 10 cm refused; the limits; what is carried; the obstacles and
  the cost still owed; the note's opening with what is built today.
- [ ] Both fast runs and `place_names` green; commit; the review asked of `feat/overrides`.

After the review: main merged, the full list once, the self-test's output held to the saved one.
