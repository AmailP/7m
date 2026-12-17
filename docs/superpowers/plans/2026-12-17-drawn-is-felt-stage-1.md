# Drawn is felt, stage 1 (the railway bed) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The railway's ballast, sleepers and rails are generated once, as classified ground triangles, and those same triangles are both drawn and felt by the wheels.

**Architecture:** A new module in `m7-scene` (`ground.rs`) builds, per 256 m chunk and on first use, a set of ground triangles with an index of 1 m cells; it is a pure function of the scene file. `SceneTerrain` feels the higher of its own model and the set (as it does today with the earth behind walls). `m7-app` draws the bed from the set's triangles and keeps building only what is looked at (masts, wire, skirts, caps).

**Tech Stack:** Rust, the existing crates (`m7-scene`, `m7-app`, `m7-physics`). No new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-17-drawn-is-felt-design.md` (read it first, with `AGENTS.md`).

## Global Constraints

- `AGENTS.md` applies in full. `cargo -j 4`. `M7_HOME` = a scratch folder, `M7_SCENES=/Users/mirko/Developer/7am/assets/scenes`, `M7_SNAPSHOT_AT_FRAME=999999` for every run that renders. Never run `--bench`.
- `crates/m7-physics/tests/regression.rs` is not re-recorded and must pass unchanged. `7m --selftest` prints the same lines as `/private/tmp/claude-501/s/988352549706/scratchpad/selftest-before.txt` apart from wall-clock times and the `files:` path.
- No warnings in `cargo build --release --workspace`. `cargo fmt` only on code you changed. No new dependencies.
- No rebake, no change to the scene file or its format, no download, nothing pushed.
- Every figure in code has its basis in a comment; an estimate is flagged as one. No new grip figure in this stage: every part of the bed uses the existing ballast grip (`Cover::Ballast`), and the comment says that rail and sleeper grip are not modelled apart (flagged).
- The physics must not depend on the camera, the graphics setting or load order: a chunk's set is the same bits whenever and in whatever order it is built.
- The set holds no vertical ground face: a face (rail side, sleeper side) is a ramp 1 cm wide in plan, so the felt height is continuous (`m7-physics/src/terrain.rs`, the trait's note).
- The project's own words in code, comments and docs; plain words, no trade names.

## Review Focus

- A road passing under a rail bridge: a car on the road must feel the road, not the bed 6 m over it (the lookup takes the highest ground at or under the asking height + the model's level margin). Test in Task 2.
- A level crossing: the road must feel as before to within the rails standing at most 2 cm proud; no step at the asphalt's edge larger than today. Test in Task 2.
- A point exactly on a chunk border, and a track segment that spans two chunks: the same height from either side, no gap in the bed. Test in Task 1.
- A place asked for before its chunk was ever built (teleport, headless test), and two threads asking at once: same answer, no deadlock. Test in Task 1.
- The `low` graphics setting: the drawn bed may be simpler but never stands over the felt bed. Test in Task 3.

---

### Task 0: Baselines (no code)

- [ ] Record, into the scratch folder, before any change: the survey (`cargo test -j 4 --release -p m7-app -- --ignored drawn_against_felt_survey --nocapture`), the step cost (`... --ignored step_cost_on_drawn_triangles --nocapture`, first column only matters), the scene's own throughput tests in `crates/m7-scene/tests/tusa.rs` and `drive.rs` (`physics_throughput*`, with `--nocapture`), and `cargo run --release -p m7-scene --example lookup_bench -- $M7_SCENES/tusa-cefalu.m7scene` (ns per lookup and its checksum).
- [ ] Offscreen pictures at 1600x900 via `--shots`: the roadster on the track at `-2991.19,487.48,180,free` (orbit `80,8,6` and chase), a level crossing (take one from `SceneTerrain::crossings()`), and a station; keep the shots file to re-render the same views after.

### Task 1: The ground set and its index (`m7-scene`)

**Files:**
- Create: `crates/m7-scene/src/ground.rs`; Modify: `crates/m7-scene/src/lib.rs` (module line)
- Test: unit tests in `ground.rs`; scene-backed tests in `crates/m7-scene/tests/ground.rs` (skip without the baked scene, as `tests/tusa.rs` does)

**Interfaces (Produces):**
```rust
pub const CHUNK: f64 = 256.0;                 // m7-app's road_view::CHUNK becomes this constant
pub type Key = (i32, i32);                    // chunk (floor(x / CHUNK), floor(z / CHUNK))
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part { Ballast, Sleeper, Rail }      // what made a triangle (the picture's colour and layer)
#[derive(Clone, Copy, Debug)]
pub struct GroundTri { pub p: [[f64; 3]; 3], pub part: Part, pub own: bool }
// `own`: its track segment starts in this chunk (the picture draws each triangle once, in its own chunk)
pub struct GroundChunk { /* triangles overlapping the chunk, 1 m cell index */ }
impl GroundChunk {
    pub fn tris(&self) -> &[GroundTri];
    /// Highest ground at or under `ymax` at (x, z), with its part.
    pub fn top(&self, x: f64, z: f64, ymax: f64) -> Option<(f64, Part)>;
}
pub struct GroundSets { /* a flat grid of OnceLock<Option<Box<GroundChunk>>> over the scene's bounds */ }
impl GroundSets {
    pub fn new(scene: &Scene) -> GroundSets;          // cheap: only notes which chunks the track touches
    pub fn chunk(&self, key: Key) -> Option<&GroundChunk>;   // built on first use; None where nothing is
    #[inline] pub fn top(&self, x: f64, z: f64, ymax: f64) -> Option<(f64, Part)>;
}
/// The bed of one track segment a -> b (formation level points), ground faces only.
pub fn bed_segment(a: [f64; 3], b: [f64; 3], s0: f64, out: &mut Vec<([[f64; 3]; 3], Part)>);
```
- The bed's shape is today's picture (`fn railway` in `crates/m7-app/src/road_view.rs`), offsets from the formation level: ballast top +0.45 over ±1.5 m; shoulders from there down to -0.30 at ±2.6 m; sleepers' tops +0.49, ±1.3 m, every 0.6 m of track length (phase from `s0`, the distance along the line, so they do not restart at each segment); rails at ±0.72 m, 8 cm wide, top +0.61. Faces as 1 cm ramps. Keep the bases as stated in the existing code's comments; anything you must assume is flagged.
- Read `fn railway` for which segments it leaves out or treats apart (decks, stations, tunnels are already absent from `scene.railway`): the set covers exactly the segments the picture draws a bed on.
- The index follows the trial's `TriGrid` in `crates/m7-app/src/stream_tests.rs` (plane form, flat cell lists). Precision and layout are yours; measure them.

- [ ] Tests first (unit, on hand-made segments): heights at the centre (+0.49 on a sleeper, +0.45 between), on a rail (+0.61), on the shoulder (linear), `None` beyond ±2.6 m; continuity: along a line across the track sampled every 1 mm, no jump over 0.02 m per step; sleepers keep their spacing across two segments; `top` with `ymax` under the bed returns `None`.
- [ ] Tests (scene-backed): two builds of the same chunk in different orders and from two threads are bit-identical; a point on a chunk border and points 1 mm either side agree within 1 mm; every track segment has its bed in the set of every chunk it overlaps, `own` in exactly one.
- [ ] Implement, run, commit.

### Task 2: The wheels feel the set (`m7-scene`)

**Files:** Modify `crates/m7-scene/src/terrain.rs`; Test: `crates/m7-scene/tests/ground.rs`

**Interfaces:**
- Consumes: `GroundSets::top`.
- Produces: `SceneTerrain::ground_sets(&self) -> &GroundSets`; `level_height` (and so `height_at`, `Terrain::height`, `height_near`) returns the higher of the model's level and the set's top at or under `y + LEVEL_MARGIN`, applied the way the earth behind walls is (`level_with`'s `fill`), and only when the set's surface is not under a deck or tunnel level the model picked. `level_height_bare` / `height_at_bare` / `ground_at` are unchanged. `surface_near` returns `Surface::Ground(Cover::Ballast)` where the set's triangle is the felt top.
- Check every caller of `height_at` / `level_height` in `m7-scene` (the baker) and `m7-app` (drawing, parking, props) for places near the track where its answer now includes the bed, and decide each (`_bare` where the old ground was meant). List them in the commit message.
- `xing_clip` stays in this stage unless the survey and the crossing test show the crossing right without it; say which.

- [ ] Tests first (scene-backed): on open track the felt height at the centre line is formation + 0.45..0.49 and on a rail + 0.61 (±1 mm), sampled along the whole line off decks; along every road, at lane points every 5 m with `y = design_y + 0.3`, `height_near` equals `level_height` without the set (compare against a terrain built with the set switched off, or `level_with` directly) except within 3 m of a level crossing where it may be up to 0.02 m higher; under a rail bridge the road feels the road; a roadster dropped on the track settles with all four wheels loaded, its body's lowest point over the ballast, no fault, and drives 30 m along the track.
- [ ] Implement, run the whole `m7-scene` suite (`cargo test -j 4 --release -p m7-scene`, and the ignored drive tests it documents), commit.
- [ ] Measure: `lookup_bench` and the throughput tests against Task 0. Report the difference; if a lookup away from the track costs more than a few ns over the baseline, find out why before going on.

### Task 3: The picture is made from the set (`m7-app`)

**Files:** Modify `crates/m7-app/src/road_view.rs` (`fn railway`, `CHUNK`), `crates/m7-app/src/stream_tests.rs`; maybe `structures_view.rs` tests.

**Interfaces:** Consumes `SceneTerrain::ground_sets().chunk(key).tris()`; draws each `own` triangle on the layer and with the colour its `Part` has today. `fn railway` keeps only masts, wire, skirts and caps. On `low` the bed may leave out parts but adds no surface of its own.

- [ ] Test first (`stream_tests.rs`, runs with the scene, not ignored): for chunks along the track, every upward-facing drawn triangle of the railway layers within 2.7 m of the track's line feels, at its centroid, a height within 1 mm of itself (`height_at`), full and `low` (on `low`: never over the felt height).
- [ ] Implement; `railway_is_closed` and the other structure tests still pass.
- [ ] Remove the throwaway trial (`MeshGround`, `step_cost_on_drawn_triangles`) only if its numbers are no longer needed for stage 3's comparison; otherwise leave it marked as it is. Replace the older survey (`drawn_surfaces_over_felt_along_the_route`) by `drawn_against_felt_survey`.
- [ ] Re-run the survey: the two railway rows must agree within 2 cm on at least 99% of their area away from rail bridges and viaducts (those are stage 2); list what is left by place and cause. Re-render Task 0's shots and look at them: the car stands on the track; the track, the crossing and the station look as before.
- [ ] Commit.

### Task 4: Checks, docs, report

- [ ] The full checks of `AGENTS.md` ("Running and checking"), including `cargo test --release -p m7-app -- --ignored village`, the selftest diff, the wasm build. Step cost and lookup cost against Task 0. Frame rate: the `status:` line of the offscreen shots run before and after (the only figure available without `--bench`; say so).
- [ ] Docs in the same change: `docs/design.md` (the ground set: what it is, its limits, what is still on the old model), `docs/manual.md` (the track can be driven on, where a player would look for it), `docs/developing.md` (the survey and how to read it), `CHANGELOG.md` "Unreleased".
- [ ] Report in plain words: what changed, each check run and its result, numbers before and after, what is assumed, what nobody tried (the web build in a browser; `low` by eye; a wheel or controller).
