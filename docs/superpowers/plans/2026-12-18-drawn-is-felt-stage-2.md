# Drawn is felt, stage 2 (kerbs, platforms, rail decks, earth behind walls, minor roads) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Kerb slabs, station platforms, rail bridge and viaduct decks, the earth behind walls and the minor roads are generated once, as classified ground triangles in the ground set of stage 1, and those same triangles are both drawn and felt by the wheels.

**Architecture:** `m7-scene/src/ground.rs` (stage 1: the railway bed) becomes a set of several kinds. Each kind has its own source of triangles (a pure function of the scene file, built without the road roughness) and marks the 1 m cells it can lie in on the coarse map, from its own plan outline. `SceneTerrain` feels the set by the stage 1 rule (the highest ground at or just over the asking height); the earth behind walls keeps its present rule. `m7-app` draws each kind from the set's triangles and keeps building only what is looked at.

**Tech Stack:** Rust, the existing crates. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-17-drawn-is-felt-design.md` (read it first, with `AGENTS.md`, the stage 1 plan beside this file, and the "ground set" section of `docs/design.md`).

## Global Constraints

- `AGENTS.md` applies in full. `cargo -j 4`. `M7_HOME` = a scratch folder, `M7_SCENES=/Users/mirko/Developer/7am/assets/scenes`, `M7_SNAPSHOT_AT_FRAME=999999` for every run that renders. Never run `--bench`. The machine is shared: time things alternately with main's build (a detached worktree of `origin/main` fe85eda in the scratch folder, its own target folder) and count instructions (`/usr/bin/time -l`) where a timing is noisy.
- `crates/m7-physics/tests/regression.rs` is not re-recorded and passes unchanged. `7m --selftest` prints the same lines as main's apart from wall-clock times and the `files:` path.
- No warnings in `cargo build --release --workspace`; `cargo test --release --workspace --no-run 2>&1 | grep -E "^(warning|error)"` prints nothing. `cargo fmt` only on code you changed. No new dependencies.
- No rebake, no change to the scene file or its format, no download, nothing pushed. If a rebake turns out to be needed: stop and report.
- Every figure in code has its basis in a comment; an estimate or assumption is flagged as one. No new grip figure in this stage: each part reports an existing surface (below), and the comment says what is assumed.
- The set is the same bits whenever and in whatever order it is built, whatever the roughness setting (built with the roughness scale 0, except the earth behind walls: Task 4).
- The set holds no vertical ground face: a face is a ramp 1 cm wide in plan (stage 1's rule), placed inside the part so that nothing outside it changes height.
- **The model alone must not change** (`without_ground_set`: `ground_at`, `level_height`, `surface_near`, `surface` bit-identical to main at roughness 0, 0.5, 1 and 2, by the scratch checksum program of stage 1, `/private/tmp/claude-501/s/988352549706/scratchpad/ident/`), with one named exception in Task 4.
- **Cost away from the new ground:** after every task, `lookup_bench`'s count of bench points that pass the coarse map, its ns and its instructions per lookup beside main's. A lookup in a cell no part can lie in costs what it costs on main (1 261 instructions where main has 1 261; the map's test is not repeated per kind).
- Walls and parapets do not become solids here (stage 5, the owner's word).
- The project's own words in code, comments and docs.

## Decisions taken (the owner may overrule; each is reported)

1. Solids (walls, parapets) wait for stage 5. (2026-12-18: the owner's answer, relayed by the merging session: "Keep them pass-through for now." Stage 5 is not built; stages 3, 4 and 6 follow stage 2.)
2. The earth behind walls keeps its present feel rule (felt wherever the level picked is the ground, no height limit): bit-identical.
3. Corners stay f64. Memory is reported after every task; storing corners more compactly is looked at again at stage 3 (the terrain), where the size lies.
4. Minor roads are laid flush on the ground (the owner's answer of 2026-12-18, after pictures of both ways: "Lay them flush"): the strip is drawn on the ground's own triangles and the wheels feel the ground as today, so it adds no felt triangles. Tasks 1 to 4 are merged first as stage 2a; Task 5 follows on a fresh branch.
5. A rail deck's top beyond the bed reports the paved surface (it is drawn as concrete; assumed, flagged).
6. Rail viaducts of the `VIADUCT` kind would count as decks where the track runs on them, but the scene has none: no `VIADUCT`-kind deck lies within 10 m of any railway point (they are the road viaducts), so `ground::rail_decks` rightly leaves them out. The test `no_track_on_a_viaduct` guards it: a rebake that puts track on one fails it.
7. Platforms get a back and ends (ramps to the ground), shown in pictures before it is called done.

## Review Focus

- A kerb at the asphalt's edge: the asphalt 5 cm inside the edge feels exactly as on main; the kerb's top is felt; the road-side face is a 1 cm ramp inside the slab. Test in Task 1.
- A narrow village street between kerbs or walls: the coarse map must still turn away points on the carriageway (count the bench's and the village tests' points that pass it). Test in Task 1 and Task 4.
- A street under a rail bridge or viaduct: felt as on main; the deck never felt from below. Test in Task 3.
- A platform beside a second track: the platform must not cover that track's bed. Test in Task 2.
- A wall's foot: with the earth behind walls in the set, a car at the foot feels what it feels on main (the old rule), bit for bit. Test in Task 4.
- Two kinds in one cell (kerb over fill, platform over bed shoulder): the higher one at or under the asking height wins, the same from every chunk. Test in Task 1.

---

### Task 0: Baselines (no code)

- [ ] Main's build in the scratch folder (detached worktree of `origin/main`, own target folder).
- [ ] Record before any change: the survey (`cargo test -j 4 --release -p m7-app -- --ignored drawn_against_felt_survey --nocapture`); `lookup_bench` (ns, checksum, instructions per lookup, points passing the coarse map); the throughput tests of `crates/m7-scene/tests/tusa.rs` and `drive.rs`; `--ignored village --nocapture`; the set's `built()` size; the self-test; the stage 1 checksum program's table.
- [ ] Pictures at 1600x900 via `--shots` at `--time 12:00`: a kerb on the route with the car's wheel on it, a station platform (`3440,240`), a rail bridge deck from above, a retaining wall's earth, two minor roads and two village streets with the car on them. Keep the shots file.
- [ ] The ride baseline (the merging session's request): an autodriven run on two minor roads and two village streets (`--autodrive`, fixed start points, fixed length), recording the body's vertical position and acceleration per step and the step cost; the same run is repeated after each task that changes what those places feel. Say how it was recorded.

### Task 1: The set takes several kinds; kerbs

**Files:** Modify `crates/m7-scene/src/ground.rs`, `terrain.rs` (`surface_near`: part to surface), `crates/m7-scene/tests/ground.rs`; `crates/m7-app/src/scenery_view.rs` (`kerb_mesh` draws from the set), `stream_tests.rs` (the survey's rows split: platforms apart from caps, minor roads apart from end barriers, rail decks apart from motorway viaducts and arches).

**Interfaces (Produces):**
```rust
pub enum Part { Ballast, Sleeper, Rail, Kerb, Platform, Deck, Fill, WallTop, Minor }
impl Part { pub fn surface(self) -> Surface }   // Ballast for the bed; Pavement for Kerb and Platform; the paved cover for Deck and Minor; Fill and WallTop: the model's own surface there
// per kind: a source that lists, per chunk, its triangles, and marks its cells on the coarse map from its plan outline
```

- [ ] First, with no new kind: the generalised set gives the same chunks and the same lookups as main (the existing tests of `tests/ground.rs` unchanged and passing; `lookup_bench` checksum equal to main's; instructions per lookup not above main's).
- [ ] Kerbs (`wall::KERB`): the slab's top, its road-side face a 1 cm ramp inside the slab, its outer side down to the model's ground (roughness 0) by stage 1's bank rule (found while building: the baked foot stands up to 0.17 m over the ground at 55 of 2 604 cross lines). A kerb never lies on asphalt: where its slab would (the fold in the hairpin of Via Dante Alighieri), that part is left out, in the picture too; every place the rule cuts is listed. The step test is "no jump" (the felt height is continuous), not a bound per millimetre. Tests: `a_kerbs_top_is_felt` (within 1 mm along every kerb, sampled every 0.25 m); `the_asphalt_beside_a_kerb_is_mains` (5 cm inside the edge, bit-identical to the model alone); `no_step_onto_a_kerb` (sampled every 1 mm across, largest step under 1 cm per mm of plan); two kinds in one cell.
- [ ] `kerb_mesh` draws the set's kerb triangles (the picture's extra faces stay in the app). A test that every drawn kerb top triangle is in the set.
- [ ] Measure and report: kerb rows of the survey, cost figures, memory, pictures, the ride on the route beside a kerb. The outer face taller than 0.6 m is not felt from below (stage 1's bank rule): count and report.

### Task 2: Platforms

**Files:** `ground.rs` (source: station buildings + the line, the geometry of `structures_view.rs::station` moved here), `structures_view.rs`, tests.

- [ ] Top at formation + 0.9 from 1.75 to 4.75 m off the centre line (the picture's figures, flagged as the old picture's), track-side face a 1 cm ramp, back and ends ramped to the ground by the bank rule. Tests on hand-made data and on the scene: felt at +0.9 along each station; the bed off the platform unchanged (bit-identical lookups); no platform triangle over another track's bed; a roadster set down on a platform settles on it.
- [ ] Pictures before and after (the closed back and ends), survey row, cost, memory.

### Task 3: Rail bridge and viaduct decks

**Files:** `ground.rs` (source: `DeckFrame`; the scene has no `VIADUCT`-kind deck carrying track, so `rail_decks` stays the girder, arch and street decks; `no_track_on_a_viaduct` guards it), `structures_view.rs`, tests.

- [ ] The deck's top over its half width less the parapet, where it is above the bed's shoulder. Tests: `plan_view_is_the_models` extended to every street under a rail deck; the deck's top felt beyond the shoulders; no `VIADUCT`-kind deck within 10 m of the track (`no_track_on_a_viaduct`: none on the scene, so no bank sides to remove).
- [ ] Pictures, survey row, cost, memory.

### Task 4: The earth behind walls joins the set, its rule unchanged

**Files:** `ground.rs`, `backfill.rs`, `terrain.rs` (`level_with_rk`, `without_ground_set`), `scenery_view.rs`, tests.

- [x] The fill's triangles (`Backfill::surface`, `Backfill::top`) become `Part::Fill` and `Part::WallTop` of the set, built per wall once, with the roughness scale 1.0 as today (passed as an argument: the one kind not built at 0, because its heights today are; flagged). The feel rule for these two parts stays the old one. `without_ground_set` keeps them (the baker reads them).
- [x] Proof: the model-with-fill is bit-identical to main (the checksum program over its 15.2 million points and `lookup_bench`), `walls_stand_in_the_ground` passes, the separate fill index's table and lookup are removed (its grid's cell test and a direct read at level crossings stay, only to reproduce main's bits, until stage 6: design.md, *What is left of the old index*), the village tests level with main in alternation.
- [ ] If bit-identity cannot be kept with the fill in the set: stop, keep the fill as it is, report why. Do not move it to the general rule.

### Task 5: Minor roads, flush (its own piece, after stage 2a is merged)

- [x] The strip of `road_view.rs::minor_road` is clipped to the model's 2 m ground lattice and its diagonal (so that it lies exactly on the terrain's triangles; a plain grid breaks into slivers on slopes: the spike's `b1m` pictures) and drawn on the terrain as drawn (the terrain mesh's own triangle, in the terrain piece the lattice triangle lies in, on every graphics setting) plus a lift of at most 2 cm (the paint's kind of lift; state its basis). The 3 m skip rule stays and keeps exactly the segments drawn today (a test). The wheels feel the ground as today: no `Part`, no felt triangles, the ride bit-identical (the checksum table).
- [ ] The survey's minor-road row at 99 % or more within 2 cm (the lift counted as paint, as the crossings' rails are). Report: where the strip stands more than 5 cm over the drawn terrain (the spike: 0.3 % of corners, worst 0.49 m by a junction) and what is done about it; frame rate before and after at three places (about 7.7 drawn triangles a metre against 0.67, over 86 km); the `low` graphics setting looked at (the coarser terrain must not cover the strip); flicker at long range looked at in a moving run.
  - Done in stage 2b: first on the bare ground (the row at 99.0 %; under the drawn terrain at 296 cells of 10 m on tusa-cefalu, a curtain to a viaduct's deck, the strip lost at a tunnel's portal), then, by the coordinator's decision, on the terrain as drawn (`docs/design.md`, *Minor roads lie on the terrain as drawn*): the row at 98.1 %; on `high` and `low` the strip on the terrain mesh as built within 1 mm except at four places where a village retaining wall cuts the terrain's triangles and one piece border on `low` (recorded in `minor_roads_on_the_terrain_as_built`); after the review, each piece takes its heights from the terrain piece its lattice triangle lies in, and `low` follows the low terrain; the gap to the felt ground counted and bounded (0.68 % of corners on tusa-cefalu, 1.79 % on busa); the 120 points the roads' row lost traced (the viaduct); the strip's mesh indexed (59.3 MB against 79.9 MB on tusa-cefalu); `low` looked at in pictures; flicker looked at in still pictures from 200 and 400 m. Not done: the frame rate (no `--bench` without the owner), a moving run.
  - Decided (the owner, 2026-12-18): the baker grades minor roads into the ground at the next rebake (not a rebake of its own), as for the roads' formations; the strip then goes back to about one quad per segment and this clipped strip is the interim. The ride on minor roads changes then; side banks on steep hillside are new baker work of unknown size. Not started; the baker is not touched in stage 2b.
- [ ] Pictures before and after at the spike's three places (`/private/tmp/claude-501/s/988352549706/scratchpad/s2/minor/`), docs, reviewer, full checks.
  - Done in stage 2b: pictures, docs, full checks on the first version (the second, on the drawn terrain, had targeted runs only: the minor-road tests, the survey, the release build, the test build, the rides; the full round after merging main). Not done: the reviewer.

### Task 6: Docs, review, full checks, report

- [ ] `docs/design.md` (the model and its limits, cost and size figures), `docs/manual.md` and `CHANGELOG.md` "Unreleased" (what a player notices), `docs/developing.md` if a tool changed.
- [ ] A separate reviewer reads each task's commit; findings fixed or listed.
- [ ] On the final commit, with the latest `origin/main` merged: the full check set of `AGENTS.md`, the test build warning-free, self-test identical, the checksum table, `--ignored village` alternated with main, the ride comparison, frame rate at the places pictured, before/after pictures.
