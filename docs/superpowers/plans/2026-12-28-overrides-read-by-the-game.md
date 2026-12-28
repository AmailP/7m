# The game reads `overrides/` and draws the cypress from its model: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`)
> syntax for tracking.

**Goal:** A set of scene bricks carries a folder `overrides/` of source files, every tool that
handles a set knows it, and the game reads it and draws the cypress from its model file, again when
the file changes.

**Architecture:** `m7_scene::overrides` holds the folder's names, its lists of files and its checks
(no drawing, no Bevy), with a small program `m7-overrides` that writes the lists and puts the folder
into a set. `m7-app`'s `overrides` module reads the files into memory (in this plan: tree models),
`road_view::tree` draws a kind from its model where the set has one, and a watch reads a changed
file again. No baker, no record by brick, nothing compiled in.

**Tech stack:** Rust (`m7-scene`, `m7-app`), bash (`scripts/publish-world.sh`), `models/build.sh`.

**Spec:** `docs/superpowers/specs/2026-12-28-overrides-design.md` on pull request #174 ("Where it
lies", "How the files get there", "What the game does with it", "Models", stage 1). It is the rest
of stage 1 after pull request #175.

**Base and branch:** `feat/tree-model-cypress` (3a695326, pull request #175, which has main
22d184c6 merged); a branch `feat/overrides-read` in its own worktree. Commits carry
`git -c user.email=862998+AmailP@users.noreply.github.com`.

## Global constraints

- `cargo build --release --workspace` gives no warnings. `cargo fmt` only on code changed.
- No new dependency.
- The licence wall (`crates/m7-cells/tests/walls.rs`) is not opened: no walled crate changes, and
  none names `overrides`. `m7-scene` and `m7-app` are the game's side.
- No file of `assets/overrides/` is compiled into a program (`include_str!`, `include_bytes!`).
- A set without `overrides/` is drawn, checked, packed and published as today, to the byte where a
  tool writes bytes.
- Without overrides `road_view::tree` builds what it builds today: `7m --selftest` prints the same
  lines as before (save its output before Task 1, diff after the last), and la Scheggia's
  regression is not touched.
- The cars' files in `assets/models/` do not change by a byte.
- The names: the folder `overrides`; its parts `osm`, `open`, `ours`; a part's list `files.txt`;
  a model `models/<key>.glb`; the licence `overrides/LICENCE.txt`.
- The cypress: near 30 triangles, rings at 0.03, 0.30 and 0.70 of the height with radii 0.045,
  0.075 and 0.050; lighter 5 triangles, a ring at 0.08 with radius 0.075; both to a point at 1.0.
- One build or test run at a time, also beside other agents (`pgrep -fl 'cargo|blender'`).
  `M7_HOME` is a scratch folder for every run; a picture run sets `M7_SNAPSHOT_AT_FRAME=999999`.
- Nothing is pushed and no pull request is opened without the user's word.

## Review focus

1. A path in `files.txt` that climbs out of the folder (`../`, an absolute path, a backslash): no
   file is read or fetched for it (Task 1 and Task 3).
2. A model that does not read (no `near`, an image, not a `.glb`): that kind keeps its shape in
   code, the fault is said once, and the game runs (Task 4).
3. A file half written when the watch looks: what was read before stays, and the next look takes
   the whole file (Task 6).
4. Over an address: a file whose bytes are not the list's is not kept in the cache and not drawn
   (Task 3).
5. The lot and every picture not made from a set's bricks draw their trees from code, whatever a
   set says (Task 5).

---

### Task 1: The folder's names, lists and checks

**Files:**
- Create: `crates/m7-scene/src/overrides.rs`, `crates/m7-scene/src/bin/m7-overrides.rs`,
  `packaging/world/v12/LICENCE-overrides.txt`
- Modify: `crates/m7-scene/src/lib.rs` (`pub mod overrides;`), `crates/m7-cells/tests/walls.rs`

**Interfaces:**
- Produces, in `m7_scene::overrides`:

```rust
pub const FOLDER: &str = "overrides";
pub const LIST: &str = "files.txt";
pub const LICENCE_FILE: &str = "overrides/LICENCE.txt";
pub const LICENCE: &str = include_str!("../../../packaging/world/v12/LICENCE-overrides.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part { Osm, Open, Ours }
impl Part { pub const ALL: [Part; 3]; pub fn name(self) -> &'static str; }

/// A file of a part, as its list has it. `path` is from the part's folder, with `/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed { pub path: String, pub bytes: u64, pub sum: u64 }

pub fn checksum(bytes: &[u8]) -> u64;                       // m7_cells::object::fnv1a
pub fn is_path(path: &str) -> bool;                         // a file a part may hold
pub fn rel(part: Part, path: &str) -> String;               // "overrides/<part>/<path>"
pub fn list_rel(part: Part) -> String;                      // "overrides/<part>/files.txt"
pub fn known(rel: &str) -> Option<(Part, String)>;          // a rel back to its part and path
pub fn list_of(text: &[u8]) -> Result<Vec<Listed>, String>;
pub fn list_text(files: &[Listed]) -> String;
pub fn walk(dir: &Path, part: Part) -> Result<Vec<Listed>, String>;   // dir: an overrides folder
pub fn write_lists(dir: &Path) -> Result<Vec<String>, String>;        // a line a list written
pub fn faults(dir: &Path) -> Vec<String>;
pub fn put(from: &Path, set: &Path) -> Result<Vec<String>, String>;
```

- `is_path`: one to four parts joined by `/`, each of lower-case letters, digits, `-`, `_` and `.`,
  beginning with a letter or a digit, none `.` or `..`; the last ends in `.ron`, `.tsv`, `.json` or
  `.glb`; it is not `files.txt`. `known` takes exactly what `rel` writes.
- A list's line: `PATH<TAB>BYTES<TAB>SUM` (16 hex digits, lower case), sorted by path, LF, a first
  line `# path, bytes, checksum (tabs between)`. `list_of` refuses a line of another form, a path
  that `is_path` refuses, a path twice.
- `walk`: every file under `dir/<part>/` but `files.txt` and names beginning with `.`, sorted; a
  name `is_path` refuses is an error that names it; a link is an error.
- `faults(dir)`: nothing where `dir` is not there. Else: `LICENCE.txt` begins with `LICENCE`; a
  folder beside the three parts and the licence; for each part there, its `files.txt` is
  `list_text(walk(..))`. One line a fault, `overrides/...: what`.
- `put`: `faults(from)` must be empty; then `set/overrides` is replaced whole by a copy (made as
  `overrides.part` beside it and moved), and the lines say what went. `set` must hold `open/`.
- `m7-overrides list DIR` (`write_lists`) and `m7-overrides put DIR SET` (`put`); anything else is
  usage and exit 2; an error is `m7-overrides: ...` and exit 1. As `bin/m7-metadata.rs` is made.
- `LICENCE-overrides.txt`, in the manner of `LICENCE-metadata.txt`: what the folder is; its three
  parts and the terms of each (`osm/`: ODbL 1.0, drawn on OpenStreetMap, © OpenStreetMap
  contributors; `open/`: read in open data, each source credited below with its terms; `ours/`:
  the authors' own choices and work, MIT or Apache 2.0); that the game puts them together when it
  draws and nothing it makes that way is stored. A draft is in commit aab8d632 of
  `feat/overrides-baker`: take it without its sentence on catalogues.
- `walls.rs`: a test `the_overrides_are_no_bakers_and_in_no_program`, made as
  `what_we_choose_for_the_game_is_no_bakers_and_in_no_program` is: no source embeds
  `assets/overrides`, no walled crate's code has the word `overrides`.

- [ ] **Step 1: Write the failing tests** (module `tests` at the end of `overrides.rs`):
  `only_these_are_a_parts_files` (eight paths taken, among them `models/cypress.glb` and
  `arco-castle.trees.tsv`; refused: `../x.ron`, `/x.ron`, `a\\b.ron`, `x.txt`, `files.txt`,
  `Models/x.glb`, `.hidden.ron`, `a/b/c/d/e.ron`, `x.ron/`); `a_list_reads_back` (round trip;
  each refusal); `a_folder_is_held_to_its_lists` (a scratch folder: right, then a file changed, a
  file added, a file gone, an older licence, a fourth folder: one fault each);
  `the_folder_is_put_into_a_set_whole` (a second `put` after a file was removed from the source
  leaves none of it in the set; a source with a fault writes nothing).
- [ ] **Step 2: Run to see them fail.** `cargo test --release -p m7-scene overrides::`
- [ ] **Step 3: Write the module, the program and the licence text.**
- [ ] **Step 4: Run.** `cargo test --release -p m7-scene overrides::` and
  `cargo test --release -p m7-cells` Expected: PASS.
- [ ] **Step 5: Commit** "The folder overrides/: its names, its lists of files, its checks".

### Task 2: The cypress where the game reads it

**Files:**
- Move: `assets/models/trees/cypress.glb` to `assets/overrides/ours/models/cypress.glb`
- Create: `assets/overrides/LICENCE.txt`, `assets/overrides/ours/files.txt` (written by the
  program)
- Modify: `models/build.sh`, every `built.txt` (written by the build),
  `crates/m7-app/src/tree_models.rs`, `crates/m7-app/src/model_files.rs`,
  `crates/m7-app/tests/model_sources.rs`, `crates/m7-scene/src/overrides.rs` (one test)

**Interfaces:**
- Consumes: Task 1's program.
- Produces: the tracked folder `assets/overrides/` as a set takes it.

- `models/build.sh`: `out_of` gives a path from the repository's root (`assets/models/cars/...`,
  `assets/models/parked/...`, `assets/overrides/ours/models/<key>.glb` for a tree); `keep` and
  `--check` use it as it is. After keeping a file under `assets/overrides/`, it prints the line to
  run: `cargo run --release -p m7-scene --bin m7-overrides -- list assets/overrides`. Commit
  5665970a of `feat/overrides-baker` has `out_of` in this form (never run): take that part, not
  its `list()` nor the two lists of `packaging/inputs/`.
- `assets/overrides/LICENCE.txt` is `LICENCE-overrides.txt` as it is: no survey is credited yet.
- A test in `overrides.rs`, `our_own_overrides_are_right`: `faults` of the repository's
  `assets/overrides` is empty; its message names the command above.

- [ ] **Step 1: Change the tests first**: the path in `tree_models.rs`; the tree's `out` line in
  `built_txt_holds_the_files`; `model_sources.rs` reads `assets/overrides` too;
  `our_own_overrides_are_right`.
- [ ] **Step 2: Run to see them fail.** `cargo test --release -p m7-app -- tree_models:: built_txt`
  and `cargo test --release -p m7-scene our_own_overrides`
- [ ] **Step 3: `git mv` the file, change `models/build.sh`, write the licence.**
- [ ] **Step 4: Build every model** (`build.sh` is a source of each): `models/build.sh`, then the
  line it prints.
- [ ] **Step 5: No car's file changed.** `git status --short assets models`: the move, the list,
  the licence, and each `built.txt` in its `models/build.sh` line (the tree's also in its `out`
  line). `models/build.sh --check` prints `same` for every file. If a car's `.glb` differs, stop
  and report.
- [ ] **Step 6: Run** the tests of Step 2 and `cargo test --release -p m7-app --test
  model_sources`. Expected: PASS.
- [ ] **Step 7: Commit** "The cypress's file lies in assets/overrides/ours/, with its list".

### Task 3: The set's tools know the folder

**Files:**
- Modify: `crates/m7-app/src/world_folders.rs` (`check_whole`), `crates/m7-app/src/world_fetch.rs`
  (`Fetcher`), `crates/m7-app/src/world_store.rs`, `crates/m7-scene/src/brick_zip.rs`
  (`names_of`), `scripts/publish-world.sh`, `packaging/world/cache-control.txt`,
  `tools/test-publish-world.sh`, `tools/test-made-up-area.sh`

**Interfaces:**
- Consumes: Task 1.
- Produces, in `world_store`:

```rust
/// The files of the set's `overrides/`, each with its part: a folder is read as it lies, a zip
/// by its own names, an address by each part's `files.txt`. None where the set has no such
/// folder. `sum` is 0 where only the reading can tell it (a folder).
pub fn overrides_files(root: &Path) -> Result<Vec<(Part, Listed)>, String>;
/// One of them, whole: from an address, held to its list's size and checksum.
pub fn read_override(root: &Path, part: Part, file: &Listed) -> Result<Vec<u8>, String>;
```

- `check_whole`: the faults of `m7_scene::overrides::faults(root/overrides)` are faults of the
  set; a file of `overrides/` is no longer "not a file of osm/, open/ or metadata/".
- `Fetcher`: `overrides/<part>/files.txt` is a fixed name, asked once a run and without the tries
  a brick gets; a part that is not there is no fault. A listed file is taken from the cache when
  its bytes have the list's size and checksum, else downloaded, held to them, and kept or
  refused. No other name under `overrides/` is asked for.
- `names_of`: a pack holds every file of `overrides/` where the set has the folder.
- `publish-world.sh`: the files of `overrides/` go up after the objects and before the lists and
  indexes, each when the bucket's bytes differ, with the short Cache-Control (`v*/overrides/*`
  in `cache-control.txt`, before the last pattern); a file the bucket has under `overrides/` and
  the folder has not stops the run, as for `metadata/`. Commit 70fa8a91 of
  `feat/overrides-baker` has the order, that refusal and the test's frame: take them, without the
  models by checksum.
- `tools/test-made-up-area.sh`: builds `m7-overrides`, puts the repository's `assets/overrides`
  into the set baked with the rules, and `7m --check-bricks` passes on it; the set baked without
  rules gets none and passes too.

- [ ] **Step 1: Write the failing tests.** `world_folders.rs`, beside
  `a_whole_pair_of_folders_passes_and_every_fault_is_named`: a right `overrides/` passes; a
  changed file, a stale list and an unknown file are a fault each. `world_fetch.rs`, beside
  `the_two_folders_come_from_an_address`: a part's list and a file come from an address and are
  kept; a file with other bytes is refused and not kept; a part without a list is none;
  `overrides/ours/../x.ron` is asked of no one. `brick_zip.rs`: a pack with `overrides/` holds
  its files; a pack of a set without it has the names it had. `tools/test-publish-world.sh`: a
  set with `overrides/` goes up, its file is read back with the short Cache-Control, a second run
  uploads nothing.
- [ ] **Step 2: Run to see them fail** (`cargo test --release -p m7-app -- world_folders::
  world_fetch::`, `cargo test --release -p m7-scene brick_zip`, the publishing test).
- [ ] **Step 3: Write the changes.**
- [ ] **Step 4: Run them**, and `tools/test-made-up-area.sh`. Expected: PASS.
- [ ] **Step 5: Commit** "The set's check, the fetcher, the packer and the publisher know
  overrides/".

### Task 4: The game reads the tree models of a set

**Files:**
- Create: `crates/m7-app/src/overrides.rs`
- Modify: `crates/m7-app/src/tree_models.rs` (no longer for the tests alone),
  `crates/m7-app/src/main.rs`

**Interfaces:**
- Consumes: Task 3's two functions; `models::read`; `tree_models::contract`.
- Produces:

```rust
// tree_models.rs
/// The game's kinds of tree by name (`m7_scene::format::Tree::kind`): round 0, umbrella-pine 1,
/// cypress 2, scrub 3, orchard 4, reeds 5, olive 6, citrus 7, palm 8, broom 9.
pub(crate) const KINDS: [(&str, u8); 10];
/// A kind's model, 1 m tall, its foot at the origin, in the game's axes.
pub(crate) struct TreeModel { pub near: Vec<[[f32; 3]; 3]>, pub lighter: Vec<[[f32; 3]; 3]>,
                              pub colour: [f32; 4] }        // sRGB, as `MeshBuilder::colour`
pub(crate) fn tree_model(file: &str, bytes: &[u8], key: &'static str) -> Result<TreeModel, String>;

// overrides.rs
/// What a set's overrides say, in memory. In this stage: the models of the kinds of tree.
#[derive(Default)]
pub struct Overrides { pub trees: BTreeMap<u8, Arc<TreeModel>>, pub sum: u64 }
/// Read from what `files` lists; every fault as a line, and what has one is left out.
pub fn read(files: &[(Part, Listed)], get: &dyn Fn(Part, &Listed) -> Result<Vec<u8>, String>)
    -> (Overrides, Vec<String>);
/// The overrides of the set at `root`, read once and kept, their faults said in the log once.
pub fn of(root: &Path) -> Arc<Overrides>;
```

- A file `models/<key>.glb` whose key is one of `KINDS`, in `ours/` or `open/`, is that kind's
  model. A `.glb` of another key, and every other file, is not read in this stage and is no fault.
- `tree_model` wants what `contract` wants and `m7_lighter` on `near` naming `lighter`; the
  colour is the one material's, turned to sRGB (`models::srgb`).
- `sum`: 0 without files, else a checksum over every file's path and the checksum of its bytes
  as read, in the order of their names.
- The lighter node `m7_lighter` names is the one drawn at the mid detail.

- [ ] **Step 1: Write the failing tests** in `overrides.rs`: `our_own_cypress_is_read` (the
  repository's `assets/overrides`: kind 2 has a model of 30 and 5 triangles; `sum` is not 0); `a_model_that_does_not_read_is_left_out_and_said` (bytes that are no `.glb`; a `.glb`
  without `lighter`: no model of the kind, one fault that names the file);
  `a_set_without_overrides_has_none` (`trees` empty, `sum` 0, no fault);
  `another_models_file_is_no_fault` (`models/tower.glb`).
- [ ] **Step 2: Run to see them fail.** `cargo test --release -p m7-app -- overrides::`
- [ ] **Step 3: Write the module**, and take `#[cfg(test)]` off `mod tree_models`.
- [ ] **Step 4: Run.** `cargo test --release -p m7-app -- overrides:: tree_models::` PASS.
- [ ] **Step 5: Commit** "The game reads the tree models of a set's overrides".

### Task 5: A kind of tree is drawn from its model

**Files:**
- Modify: `crates/m7-app/src/road_view.rs` (`tree`, and a scope beside `with_low`),
  `crates/m7-app/src/world_bricks.rs`

**Interfaces:**
- Consumes: `overrides::of`, `Overrides`.
- Produces: `road_view::with_overrides<R>(o: Option<Arc<Overrides>>, f: impl FnOnce() -> R) -> R`,
  a scope of the thread as `with_low` and `scenery_view::with_look` are.

- In `tree`: where the scope has a model of `tr.kind`, its triangles are built in the place of
  the code's shape: `near`, or `lighter` where `low_geometry()`; each corner scaled by the
  tree's height, turned about Y by the tree's own `twist`, set on `base`; the colour
  `shade(model.colour, 0.9 + 0.2 * jit)`. Every other kind, and every kind outside the scope, is
  built as today.
- `world_bricks.rs`: every picture of a brick is drawn inside `with_overrides(Some(of(root)))`
  (`Bricks::drawing` is where the brick's look is set today; the builds under `with_low` at
  lines 116, 134, 742 and 1823 of main 22d184c6 are the ones to hold against it).
  `Bricks::identity` takes `sum` in where it is not 0, so a picture kept by its identity is not
  shown for other overrides.
- The lot, `--show-vehicle` and every other picture not made from a set's bricks never enter the
  scope.

- [ ] **Step 1: Write the failing tests** in `road_view.rs` (a module `tree_model_tests`), with a
  tree of kind 2, 20 m tall, at (12, 3.1, -6): under the scope with the repository's cypress,
  near: 30 triangles, every corner on one of the rings (0.6, 0.9), (6.0, 1.5), (14.0, 1.0),
  (20.0, 0.0) (height over the base, radius) and each ring met, every face looking outward; mid:
  5 triangles on (1.6, 1.5), (20.0, 0.0). Outside the scope, and under the scope for a tree of
  kind 1: the mesh is equal to the one built before this change (compare with a build under
  `with_overrides(None)`), and the cypress has 6 triangles. In `world_bricks.rs`: `identity` of a
  cell differs between a set with and without overrides, and is as today without.
- [ ] **Step 2: Run to see them fail.** `cargo test --release -p m7-app -- tree_model_tests`
- [ ] **Step 3: Write the scope, the branch in `tree`, the calls in `world_bricks.rs`.**
- [ ] **Step 4: Run them**, and `./target/release/7m --selftest` after a build: the same lines as
  saved before Task 1.
- [ ] **Step 5: Commit** "A kind of tree is drawn from its model where the set has one".

### Task 6: `--overrides DIR`, and a changed file is read again

**Files:**
- Create: `crates/m7-app/src/overrides_watch.rs`
- Modify: `crates/m7-app/src/overrides.rs`, `crates/m7-app/src/cli.rs`,
  `crates/m7-app/src/main.rs`, `crates/m7-app/src/world_bricks.rs`,
  `crates/m7-app/src/world_view.rs`

**Interfaces:**
- Produces:

```rust
// overrides.rs
/// The folder given with `--overrides DIR` or `M7_OVERRIDES`, which is read in the place of
/// every set's own.
pub fn given(args: &[String]) -> Option<PathBuf>;
/// The folder on this disk whose files the set at `root` is read from, if it is one: the given
/// one, or `root/overrides` of a set that is a folder. None for a zip and an address.
pub fn folder_of(root: &Path) -> Option<PathBuf>;
/// Reads the folder again. `Ok(true)`: what it says changed and was taken in; `Ok(false)`: the
/// same; `Err`: it does not read, and what was read before stays.
pub fn look_again(root: &Path) -> Result<bool, String>;
/// Counts the times the overrides of any set were taken in anew.
pub fn generation() -> u32;
```

- `--overrides DIR` in `cli::OPTIONS`, group and form as `--models DIR`: "read DIR as the scene
  bricks' folder overrides/ (its parts osm/, open/, ours/) in the place of the set's own: the
  repository's assets/overrides, to change a place while driving it. A file that changes is read
  again within a second. Desktop only." A folder that is not there stops the run.
- The watch (`overrides_watch::install`, a system of `Update`, native builds, as
  `challenge_watch` is made): once a second, where a world is open and `folder_of` gives a
  folder, the names, sizes and modification times under it are compared with those last seen;
  on a change `look_again`. Taken in: `Bricks` lets go of what it drew
  (`world_bricks::forget_drawn(root)`: the `drawn` and `chunks` it holds, of every region), and
  `WorldView` shows its chunks anew: its `gen` takes `overrides::generation()` in beside the
  geometry, so the chunks go and the rest stays, as when the geometry changes. A file that does
  not read: one line in the log that names it, said once until the folder changes again.
- It is always on for a folder: no option switches it.

- [ ] **Step 1: Write the failing tests.** `overrides.rs`:
  `a_changed_file_is_taken_in_and_a_broken_one_is_not` (a scratch folder with the cypress;
  `look_again` is `Ok(false)`; another model put in the file's place (the made-up area's, or the
  same with its two shapes changed by the test): `Ok(true)`, `generation` one more, `of(root)` has the new model; then bytes that are no model:
  `Err`, and `of(root)` still has the last good one; then the first file again: `Ok(true)`);
  `the_given_folder_stands_for_every_set` (`given`; `folder_of` of a folder set, of a zip, with
  and without a given folder). `world_bricks.rs`: after `forget_drawn`, a chunk built again has
  the triangles of the new model (on the made-up area the tests of `world_folders` write, with a
  wood on it if it has no cypress: say in the test how its trees come about). `cli.rs`: the
  option is known, wants a value, and is in `--help`.
- [ ] **Step 2: Run to see them fail.**
- [ ] **Step 3: Write it.**
- [ ] **Step 4: Run them.** Then by hand, once: `M7_WORLD=<a set with Arco> ./target/release/7m
  --scene world --at Arco --overrides assets/overrides` is NOT run here (it opens a window): the
  proof by picture is Task 7's.
- [ ] **Step 5: Commit** "--overrides DIR, and an override file that changes is read again".

### Task 7: The measures, the pictures, the documents

**Files:**
- Create: `docs/img/arco-cypress.png` (and its "before", outside the repository)
- Modify: `README.md`, `docs/developing.md`, `docs/architecture.md`, `docs/design.md`,
  `docs/world-publishing.md`, `AGENTS.md` ("Scenes"), `SCENE-LICENCE.md`, `models/README.md`,
  `models/trees/cypress/README.md`, `CHANGELOG.md`

- **The set to measure on**: a set of format v12 with Arco in it. One lies at
  `~/data/7m/bricks/busa-v12/v11` (it holds `osm/` and `open/`); if this game does not read it,
  stop and report: nothing is downloaded or baked for this.
- **The measures** (the owner asked for them from stage 1 on), each once, at a moment when no
  other build or test runs, with and without `--overrides assets/overrides`, on `low` and on
  `high`: an offscreen picture run at Arco (`--screenshot`, `--scene world`, `--at Arco`,
  `--frames` enough for the place to settle), under `/usr/bin/time -l`. Report: the game's own
  lines `brick ... joined in ... ms` (their mean and their worst), the wall time to the picture,
  the peak memory footprint and the resident size `time` prints, the triangles and the frame
  rate the run reports. A table in `docs/design.md` beside the cypress's paragraph, with the
  date, the machine, and what is an estimate.
- **The pictures**: the same view with and without, at 1600x900, a cypress row near and one
  from the road; look at both. `docs/img/arco-cypress.png` is the one with; the README shows it
  where pull request #172 showed its picture (that branch, `feat/slender-cypress`, has the line
  and the paragraph for `docs/design.md` to reuse).
- **The documents**, each saying what is true after this plan: the fourth folder and its three
  parts; that the game reads its files and reads them again; `m7-overrides list` and `put`;
  `--overrides DIR`; how a kind of tree gets a model; that the folder holds the cypress alone so
  far. `docs/architecture.md`: the two modules, the path of the data, the table of folders, the
  wall's new test.

- [ ] **Step 1: Run the measures and the pictures.**
- [ ] **Step 2: Write the documents.**
- [ ] **Step 3: Run the tests that read them**: `cargo test --release -p m7-cells`,
  `cargo test --release -p m7-app -- place_names cli::`.
- [ ] **Step 4: Commit** "Docs, pictures and measures: the overrides the game reads".

## After the tasks

A separate reviewer reads the change (ask the stream `feat/overrides`); its findings are fixed with
targeted runs. Then, with the latest main merged, the project's full list runs once (`AGENTS.md`,
"Running and checking"), with the self-test's lines the same as before Task 1. The pictures are
shown to the user before the change is called done.

## Not in this plan

Placements, solid shapes, what is taken away of the map, tree rules by area, lists of trees, the
look of the ground, the ground reshaped: stages 2 to 5. The `.ron`, `.tsv` and `.json` files are
named and carried by this plan and read by none of it. The browser, which downloads no brick yet.
