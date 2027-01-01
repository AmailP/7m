# The look of rock faces Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Carried out in the session that wrote it (the contributor said "go build the rock faces"; no subagent tool there).

**Goal:** Steep ground is drawn in beds, ledges and tones, by settings an area may give, so that the cliff over Linfano and Arco's castle rock look as in the pictures the contributor approved.

**Architecture:** `m7_scene::placed` reads an area's settings (`Beds`). A new module of the game, `rock_faces`, holds the formula alone: heights of lines, push and tones, from a place and its settings. `road_view::terrain_mesh_on` asks it for each steep triangle; `world_bake` cuts the result into chunks and hangs their skirts.

**Tech Stack:** Rust; no new dependency.

**Spec:** `docs/superpowers/specs/2026-12-31-rock-faces-design.md`

## Global Constraints

- **Drawing only.** Nothing of the ground, the join, trees, landmarks or parking changes. `tests/regression.rs` is not touched; `7m --selftest` prints the lines of 1a3e7a0a, but for times.
- **Where no ground is over 60 degrees nothing changes, to the bit**: `without_a_look_the_ground_is_as_it_was` keeps its recorded sums.
- **`low` is as it was, to the bit**, its near bricks too.
- **Every figure says its basis**; all of these are by eye, from two photographs named by what they show. No photograph enters the repository. No place is named in the code.
- **Tests first**; every run through `scripts/slot.py`, with `M7_HOME` a scratch folder.
- **Nothing is pushed** without the contributor's word.

## Decisions

| | Decision | Why |
|---|---|---|
| D1 | Settings: `thick_m` 18, `slant_deg` 0, `falls_to_deg` 0, `jagged_m` 1, `lift_m` 0 where left out | the spec's table of settings |
| D2 | Bounds: `thick_m` 0 (all beds nearly alike in height) or 6 to 18 (beds uneven, at any value), from a bed's mean height to three times that; `slant_deg` 0 to 60; `falls_to_deg` 0 up to 360; `jagged_m` 0 to 5; `lift_m` -500 to 500 | our choices. A thick bed over 12 rows would leave the other eleven beds no height; the line order holds for any jitter, since knots stand three times its size apart |
| D3 | A triangle has the settings of the place of its middle | one triangle, one order of lines |
| D4 | Rows are drawn when the geometry is the full one and the picture is cut no finer than `CHUNK_LEVEL` | the finer cut is `low`'s near bricks alone |
| D5 | The skirt of a pushed edge begins 1.5 m into the rock | the deepest a row goes in is 0.6 m x 1.2 = 0.72 m, and out as much: more than both together |
| D6 | ~~A clipped piece is dropped by its area in space, not in plan, where it comes from a row~~ Left out while building: nothing was missing in Task 4's test, and it would have changed ground that is no rock | |

## Review Focus

- **Two bricks share an edge of a cliff.** The points on it are the same from both. (Not from two regions: the beds go by each region's own metres.) (Task 2, Task 4)
- **A line far moved by jitter**: every row a triangle needs is looked up; no index out of range for any height, also under the sea and at 9,000 m. (Task 2)
- **An outline across steep rock**: no hole along the seam, and one line in the log for the area. (Task 5)
- **A settings file saved while the game runs**, and one saved with a typo. (Task 1)
- **A cliff cut by a road or a tunnel's mouth**: no gap beside the road's mesh. (Task 3)

### Task 1: An area says its beds

**Files:** `crates/m7-scene/src/placed.rs`, `crates/m7-app/src/area_look.rs`, `docs/developing.md`

**Interfaces:** produces `placed::Beds { thick_m, slant_deg, falls_to_deg, jagged_m, lift_m: f64 }` (`Copy`, `Default` as D1), `placed::Rock::Layered(Beds)`, `Look::rock: Option<Rock>`, and `AreaLook::rock_at(&self, p: [f64; 2]) -> Option<usize>`, the number of the area whose rock a place has.

- [ ] Tests in `placed.rs`: `beds_are_read` (left-out fields have D1's values; an entry of a rock alone is taken); `every_fault_of_beds_is_named` (each bound of D2 and NaN, one fault each); the "says neither" fault now reads `neither colours, nor rock, nor a kind of ground`; `without_its_colours_a_file_is_what_else_it_says` also for changed beds.
- [ ] Tests in `area_look.rs`: `the_smallest_area_with_beds_has_the_word` (a smaller area of colours alone does not count); `beds_do_not_fade`; `other_beds_are_another_stamp`; an entry of a rock alone changes no colour.
- [ ] See them fail, implement, see them pass, with `area_look`'s and `overrides`' own tests. Documents: the field in `developing.md`. Commit.

### Task 2: The formula

**Files:** create `crates/m7-app/src/rock_faces.rs`

**Interfaces:** produces `Rock::of(Beds) -> Rock`; `Rock::weight(slope: f32) -> f32`; `Rock::rows(&self, tri: [Corner; 3], slope: f32, own: [f32; 4], out: &mut Vec<Row>)`, with `Corner { at: Vec3, x: f64, z: f64, out: Vec3, push: f32, share: f32 }` and `Row { tri: [Vec3; 3], colour: [f32; 4] }`; `DEEPEST: f32`.

- [ ] Tests: `lines_keep_their_order` (random places, heights -500 to 9,000 m, every setting at its bounds); `two_triangles_cut_their_edge_at_the_same_points` (to the bit, corners given in any order); `the_rows_cover_the_triangle` (areas add up when nothing is pushed); `no_row_goes_deeper_than_deepest`; `under_sixty_degrees_there_is_no_row`; `the_slant_falls_where_it_says`.
- [ ] See them fail, implement from the spec, see them pass.

### Task 3: The ground is drawn in rows

**Files:** `crates/m7-app/src/road_view.rs`

**Interfaces:** consumes Tasks 1 and 2; produces `Tiles::rows(&self) -> bool` (D4).

- [ ] Tests on a made-up cliff (a set as `area_look_tests::striped`, 80 m high at 75 degrees, with a road at its foot): `a_cliff_is_drawn_in_rows`; `low_has_no_rows` (whole and near bricks: the sums before this task, recorded first); `nothing_is_pushed_beside_a_road_nor_where_resolutions_meet`; `the_cliff_has_no_hole` (every edge of the drawn rows inside a piece is shared by two triangles); `an_areas_beds_are_drawn`.
- [ ] See them fail, implement, see them pass; then `without_a_look_the_ground_is_as_it_was` and `resolution_borders_are_closed`.

### Task 4: Skirts behind the rows, and upright faces kept

**Files:** `crates/m7-app/src/road_view.rs`, `crates/m7-app/src/world_bake.rs`

- [ ] Tests: `no_skirt_stands_before_a_face` (rays from outside against the made-up cliff, piece and chunk borders: the first thing met is never a skirt); that something is there on every ray holds the cut and the edges between chunks too (D6 fell away with it).
- [ ] See the first fail as the trial's slits did: that proves the cause or refutes it. Implement D5. Commit, with Tasks 2 and 3: the rows without it show slits.

### Task 5: The Busa's two cliffs, and the seam said

**Files:** create `assets/overrides/open/busa-rock.ron`; `assets/overrides/open/files.txt` (by `m7-overrides list`); `crates/m7-app/src/rock_faces.rs`

- [ ] Test `an_outline_over_steep_rock_is_said_once`. Outlines chosen over ground under 60 degrees, checked against the bricks.
- [ ] Pictures with `render3.py`'s frames beside the approved ones; every log read for "panicked" and "0 waiting". Commit.

### Task 6: Measures, documents, review

- [ ] Triangles, time and memory of a brick's pictures, `high`, `medium`, `low`, at Arco and on the coast, against 1a3e7a0a, in an `alone` slot.
- [ ] Pictures: the coast's rock, a road cut into rock, a wall's foot, the castle's foot, close up, night, `medium`.
- [ ] `docs/design.md`, `manual.md`, `CHANGELOG.md`, `architecture.md`, README's pictures where they show a cliff.
- [ ] The self-test against `selftest-before.txt`. Then the review by `feat/overrides-coordination`, latest main merged or rebased on, the fixed list.
- [ ] The pictures to the contributor, with the spec's open questions. Push only on his word.
