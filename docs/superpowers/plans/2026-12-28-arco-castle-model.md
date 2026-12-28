# Arco's Castle Model Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build Arco's castle as a tracked, test-only model and prepare its lidar tree and cliff lists without changing the game.

**Architecture:** Import only the trial's `models/landmarks/arco-castle/` at `02938765`. Blender exports five independently ground-seated parts; the survey scripts produce standalone TSVs for later stages. Extend the cypress branch's build families and test the tracked GLB through `m7-app`'s existing reader, never its runtime registry.

**Tech Stack:** Blender 5.3.1, POSIX sh, Python with the existing NumPy survey environment, Rust (`m7-app`, tests only).

**Spec:** `docs/superpowers/specs/2026-12-28-overrides-design.md` (PR #174, read in `feat/overrides`), sections “Models”, “The ground”, “Arco's castle, as the example”, “What of the two branches moves where”, stage 2. Build-family precedent: `docs/superpowers/plans/2026-12-28-tree-models-cypress-file.md` in that stream. This plan covers source assets only; no runtime reader, map edit, scene change, collision, or distribution.

## Global Constraints

- Work in `feat/landmark-model-arco` only. Local commits with `git -c user.email=862998+AmailP@users.noreply.github.com`; no push, PR, or download without consent.
- “Its axes: +X east, +Y up, -Z north”; the grid is ETRS89 / UTM 32N, not true north. “A part's zero is the ground at its place”; the in-file offsets arrange the preview only. “No images: plain surfaces.”
- Lidar only for coordinates, heights and surveys; our photographs inform unmeasured shapes, never traced, tracked, or uploaded. Credit Provincia Autonoma di Trento, LiDAR PAT (CC BY 4.0); record changes and assumptions. No map data here.
- No new dependencies, no tracked `.blend`, machine paths, or CRLF. One cargo or Blender run at a time: `pgrep -fl 'cargo|blender'` before either. Use a scratch `M7_HOME`, `M7_SCENES=$PWD/assets/scenes`, and keep windows hidden.
- Save the base self-test (the cypress stream ran it on the plan-only base). Targeted checks during work; one full round with latest main after the coordinator review. Main at `22d184c6` no longer reads `M7_SCENES`; the village check, when applicable, uses `M7_WORLD` and `VILLAGE_NEAR`.

## Review Focus

1. Wrong datum doubles the node's displacement or lowers the room: check both local heights and assembled node transforms (Task 2).
2. A strip of the rock is accidentally drawn or textured: reject unexpected nodes/materials and count the triangles with the real reader (Task 2).
3. A wide cliff picked from a nodata or terrace edge yields false relief: test invalid and shallow profiles and inspect the real trace against the DTM (Task 1).
4. A changed survey format silently changes the detected trees: compare all exported rows against the trial's exact ordered list after an independent conversion (Task 1).
5. A changed `rock.json` leaves the export stale, or updating the shared builder changes unrelated GLBs: require the rock checksum and byte-compare builds (Task 3).

### Task 1: Lidar sources and survey lists

**Files:** Import `models/landmarks/arco-castle/{README.md,build/001-build.py,rock.json,survey/rock.py,survey/trees.py}` only. Add `survey/{lidar.py,cliff.py,test_survey.py,arco-castle.trees.tsv,arco-castle.cliff.tsv}` under that folder.

**Interfaces:** `lidar.tile(folder, kind, e, n)` reads the validated Province tile, south-first; `lidar.latlon_of_utm32(e, n)` returns latitude then longitude in degrees. The survey entry points take `LIDAR_DIR OUT.tsv`; `trees.py` keeps its optional diagnostic picture. `cliff.steep_band(profile)` returns the first and last sample indices or `None`.

- [x] Write `test_survey.py`: check the inverse against `(646394.1, 5087086.1) → (45.921747, 10.887958)` rounded to six places. Test `steep_band` on a synthetic 0.5 m profile: a sustained rise separated by one gentle sample gives the outer indices; a narrow high step, a gentle ramp and a profile with NaN give `None`. Test the tree TSV header and six places using the real writer and a literal test row. Run with the existing offline NumPy environment and observe red.
- [x] Keep the trial's corrected tree selection unaltered. Move the tile reader to `lidar.py` for both TSV surveys; keep the script invokable with `python -I`. Implement the inverse transverse Mercator on GRS 80 from the contributor's reference formula. Export `lat\tlon\theight\tkind`, preserving order, height to 0.1 m and kind. Preserve the rock survey and sheet unchanged.
- [x] Implement the cliff survey on the DTM alone. Cross the southern face on northbound transects and the eastern face on westbound transects, sampled from the 0.5 m grid at 2 m intervals along the hill. Document the search windows against observed terrain. Choose the largest rise across intervals of ≥60° over ≥2 m and ≥10 m total relief; bridge gentle interruptions of up to 3 m inside a steep band (the DTM profiles showed that the original 1.5 m allowance split the palace face at short ledges). Write the band's high end as the crest and its low end as the toe, each with its own place and height: `trace\tcrest_lat\tcrest_lon\ttop\ttoe_lat\ttoe_lon\tfoot`, six decimals and decimetre heights. (Changed after the review: the first list gave the crest's place alone, with a blank row between traces, and its window cut three toes short.) Record the windows and thresholds as estimates; do not extend a line across a missing transect.
- [x] Run `test_survey.py` to green; regenerate TSVs, check them byte-for-byte against a second run, and compare the tree rows to the 1,602 rows from `02938765` using the external inverse. Inspect the cliff trace and profiles against lidar to confirm the reaches and document gaps. Commit the survey and its source sheet locally; leave the Blender source for Task 2.

### Task 2: Five grounded parts and their contract

**Files:** Edit `models/landmarks/arco-castle/build/001-build.py` and its `README.md`; add `crates/m7-app/src/landmark_models.rs` and a `#[cfg(test)] mod landmark_models;` in `main.rs`.

**Interfaces:** `landmark_models::LANDMARKS = ["arco-castle"]`; `contract(key: &'static str) -> Contract` names five parts, all direct children of the empty key-named root. The test reads the asset with `fs::read` and `models::read`; it never includes bytes.

- [x] Write the Rust contract test before changing the Blender geometry: fixed plain materials `stone`, `stone_worn`, `stone_pale`, `opening`, `rock`; the reader rejects images/textures; direct children; triangle counts `[500, 104, 332, 196, 372]`; preview translations `[0,0,0]`, `[56.9,52.9,-100.1]`, `[53.4,52.5,-102.9]`, `[-0.2,11.1,-40.15]`, `[41.1,11.2,6.8]` in that part order. Check identity rotations and part-local highest Y: ring `3.9` m (287.7 − 283.8), palace `9.5` m (252.0 − 242.5), and the room at `4.5` m (247.0 − 242.5); confirm absolute heights from the source dimensions before pinning with a 1 mm tolerance. Observe `cargo test --release -p m7-app -- landmark_models::` fail on missing GLB or on the trial export's obsolete contract.
- [x] Verify all five foot cells in the DTM (cell containing the coordinate, rounded to 0.1 m). Rebuild ring and palace geometry relative to 283.8 and 242.5 m respectively, retaining the absolute elevations, footprint and skirts. Remove `rock`, `turf`, and the trial's placement/line sidecar. Retain the sheet interpolation and skirt-building operations; root is `arco-castle`. A direct build writes a GLB and an untracked Blender preview in the scratch output only.
- [x] Check the direct build against the shape contract. Compare it byte-for-byte to the family build, which the Rust test reads from the tracked destination. Render the new GLB with the existing offline lidar preview from the south and south-west, use the keep as the preview root anchor, and inspect both images. Keep the photographs outside the checkout; no game screenshot, since it is not drawn by the game. Commit the Blender source and test with the GLB and build integration in Task 3.

### Task 3: Landmark family and documentation

**Files:** `models/build.sh`, `models/landmarks/arco-castle/built.txt`, `assets/models/landmarks/arco-castle.glb`, existing built lists, `crates/m7-app/src/model_files.rs`, `models/{README,LICENCE}.md`, `docs/{developing,architecture}.md`.

- [x] Merge only the cypress stream's completed Task 1 SHA (request by tell). Extend the existing built-list test's `(folder, file)` chain for `LANDMARKS`; require `rock.json` among the castle's `in` paths. Check the `landmarks/` repository folder has exactly the declared GLBs in the landmark test, not in the built-in packaging manifest. Observe `cargo test --release -p m7-app -- built_txt` fail on the absent landmark list.
- [x] Add `LANDMARKS="arco-castle"` alongside the existing families. Extend `dir_of`, `out_of`, `known`, default and `--check` selections, and name dispatch. `reads arco-castle` emits `models/landmarks/arco-castle/rock.json`, not a starting GLB. Keep `--open`'s existing behavior and make the output directory from `out_of` before installing. Do not register the GLB or add it to `packaging/models.txt`.
- [x] Run `models/build.sh` then `models/build.sh --check`; confirm all sibling GLBs are byte-identical to their pre-change tracked versions and the castle matches its second build. Confirm an unknown key exits 2 and lists all three families. Run `cargo test --release -p m7-app -- landmark_models:: built_txt the_list_has_every_checksum` and `cargo test --release -p m7-app --test model_sources` to green.
- [x] Document the build, preview-only transforms, feet, materials, actual counts, base/skirt rationale, survey TSVs and assumptions, and the lidar credit/changes. Describe the test-only path in developing/architecture docs. Check `git diff --check` and commit the asset, tests, manifests, docs and build path locally.

## Review and final checks

Tell `feat/overrides` the review range and evidence once the targeted checks pass, and tell the user in this stream. Address review findings with targeted runs. With latest main merged, run the AGENTS.md full list once: release workspace build and tests, ignored village checks if a scene or road-view change requires them, self-test and wasm build. Compare self-test to the baseline (timing aside); report each result or what was not run. The asset does not change the game view, so there is no gameplay performance claim or screenshot update.

---

# Second part: solid shapes and stage 2's drafts (28 December 2026, after the owner's answers on #174)

The owner's answers make landmarks solid from the first one on and put the castle's files in
`overrides/open/`. The note was rewritten to them (`feat/overrides`, 28cbc8c0). This part adds the
solid shapes to the model and prepares the data; still no reader, no game side, nothing drawn.

**Decisions (mine, flagged in the README):**

- A solid is a convex upright prism, one node each: `solid_<part>` where a part has one,
  `solid_<part>_<n>` from 1 where it has more. A child of the root at its part's place, built about
  the part's foot. Material `solid`.
- A wall is one prism per stretch between two traced points, its outline the drawn wall's own
  mitred corners, its foot the lower of the stretch's two masonry bases, its top the higher of the
  two tops. So a solid is never less than the masonry; over a sloping top it holds some air.
- What the model draws as full is one prism (the tower up to its inner level, the palace's room).
- Every opening is closed to a car: they are dark slabs on a full wall in the drawn model too.
- The skirts are not solid: they are under the ground.
- 0.3 m is the test's margin for a masonry corner outside its solid (merlons and window frames
  stand up to 6 cm proud of a wall).

### Task 4: The solid shapes

**Files:** `models/landmarks/arco-castle/build/001-build.py`, its `README.md`,
`crates/m7-app/src/landmark_models.rs`; written by the build: the `.glb`, `built.txt`.

- [x] The test first: `solid_of(name) -> Option<&'static str>` names a solid's part; every part has
  one or more; each solid stands at its part's place, uses `solid` alone, has its corners at two
  heights with the upper outline over the lower, and is convex (its top's area is its hull's); every
  drawn corner but the skirts' lies within 0.3 m of a solid seen from above and between that
  solid's foot and top. Drawn parts keep 1,504 triangles and do not use `solid`. See it fail on
  today's file.
- [x] `sides(P2, t, closed)` split out of `wall`, used by both; `solid(part, outline, foot, top)`
  refuses an outline that is not convex; the build stops at a part without a solid.
- [x] The drawn parts' geometry is the same as before, compared corner by corner.

### Task 5: Stage 2's drafts, `models/landmarks/arco-castle/place/`

- [x] `survey/far.py rock.json OUT.json` writes `arco-castle.far.json`: the sheet's columns, rows
  and heights, and its four corners in latitude and longitude, seven decimals. A node's place is
  read between the corners. Tests: the far corner and a middle node against the inverse series,
  within 2 cm; heights kept.
- [x] `arco-castle.ron` in the note's form. Tests: each part's place is its foot's, the ground's
  outline is the sheet's corners (Python); the file parses and its nodes are the model's parts (Rust).
- [x] Each says at its head that it is a draft no reader takes.

### Task 6: The map's part, outside the repository

- [x] `arco-castle.json` in the contributor's notes folder, drawn on the map extract alone (ODbL).
  Check: each point lies in exactly one building of the extract; every wall left standing is held
  against the model's solids and what still crosses them is reported.

Then the targeted runs, the review, and the full round once.
