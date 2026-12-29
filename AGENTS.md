# Notes for coding agents

## Keep the docs with the code

A change a player can notice (controls, keyboard, gamepad or wheel bindings, the HUD,
setups, options, the drawer) updates the docs in the same change, not afterwards:

- `docs/manual.md`, the player's guide. It covers what the in-game help has no room for
  (how a control behaves, thresholds, defaults, where a setting lives), not the key list
  again.
- `crates/m7-app/src/help.rs`, the in-game help card, when a key or button is added,
  moved or removed.
- `docs/developing.md` for changes a developer sees: command-line options, tools and
  scripts, the MCP server's tools.
- `docs/architecture.md` when the structure changes: a crate, a module group or a
  dependency added, moved or removed, a new path by which data flows between them, a
  design point that holds the parts together, or a finding of its review fixed or made
  worse. Its diagrams and tables are updated in the same change; the line counts only
  when they are off by a tenth or more.
- New screenshots in `docs/img/`, shown in `README.md`, whenever the game looks different:
  a new car, a new graphics feature, a changed HUD or help card. Render them offscreen at
  1600x900 from the built game, look at them, and replace pictures that no longer show the
  game as it is (the help card's picture after any key change).

## Ground rules

- **Check the assumptions.** Before a cause, an origin, a state or a figure is stated or
  acted on, look at what shows it: the code, the data, the run, the picture. This holds for
  docs, plans, commit messages, reports and briefs. What was not looked at is marked "not
  checked". Another agent's report is a claim to check.
- **Sim-level physics, no fudge factors.** Derive a figure from geometry, hardware or
  published data; do not adjust one to land a headline number. A result that misses its
  period figure is reported as a miss. Every assumed or estimated value is flagged in the
  code with its basis.
- **The project uses its own names and its own material.** Makers', models', tyre brands'
  and racing series' names are trademarks, and their badges, lettering, drawings, photos,
  models and data are their owners' work. Code, comments, docs, commit messages, file
  names and the models themselves use our own words and shapes: models carry plain
  surfaces, blank plates and blank number panels. The cars are original low-poly designs
  inspired by the cars of their period, and each is called by a name of our own (the next
  rule). Place names from the map and the names of tools and input devices are welcome.
- **Each car has a nickname of ours, said with its article, and a trade word.** "La
  Scheggia", "il Camoscio", "la Piera": the article belongs to the name wherever it
  is shown, as Italians say it. The nickname is coined the way
  Italians named their cars themselves: an animal, a diminutive, a given name, a word for
  how the car goes or what it is like, a number or a letter spelled out. The trade word is the
  coachbuilders' and the trade's common one for what the car is (barchetta, berlina,
  utilitaria, coppa, furgone, 4x4), written small. The bus is called by the plain word,
  "il Bus". A new nickname is searched on the web as a car, a maker
  and a nickname, past and present, in Italy and abroad, and is used when the search
  finds it free; the search and its date go in the car's design note. Docs introduce a
  car once as "la Piera, the city car" and then use the name; the game shows the
  name alone. The name without its article is also the car's key (`--car piera`, its
  setups folder, its model file) and its word in the code (`cars/piera.rs`,
  `CarKind::Piera`, `CarParams::piera()`, `tests/piera.rs`); comments go on saying in
  English what the car is. The names so far are the table of
  `docs/superpowers/specs/2026-12-19-car-names-design.md`.
- **Say where every figure comes from.** In the code and the design notes, give each
  figure's basis by kind (factory dimension sheet, period road test, parts catalogue,
  estimate) and flag what is assumed. Facts and measurements can be used; text, tables,
  drawings and pictures are not copied. The full list of sources, by name, goes to the
  owner with the work.
- **La Scheggia, the roadster, must not change.** `crates/m7-physics/tests/regression.rs` holds a hashed
  trace of it and is never re-recorded; `7m --selftest` must print the same lines for
  every existing car, apart from wall-clock times. Save the output before a change and
  diff it after.
- **60 frames a second is the floor.** Spend headroom above it on looks, and report the
  frame rate of anything that draws more.
- **Reference material stays out.** Photos, drawings and other people's models are look
  and measurement references only: never copied into the repository or a scene, never
  traced. The raw data folders (`data/`: lidar, imagery) stay out of git, and nothing in
  them is deleted or overwritten. Ask the owner before downloading anything.
- **Outward steps need the owner's word**: push, pull request, merge, tag, release,
  uploading scene bricks. Commit locally and say what is ready.
- Scripts and lists keep LF line endings. No new dependencies without a reason given.
  `cargo fmt` only on code you changed.

## The owner's notes

The owner comments on the game by taking a screenshot with notes in it (I or F12, then
click and type). Each set lands in `7m-notes` on their Desktop (`$M7_HOME/7m-notes` when
`M7_HOME` is set): `shot-DATE-TIME.png`, the same picture with numbered pins
(`-pins.png`) and a `.txt` with the version, scene, car position, camera, and one line per
note with its pixel and the ground point under it.

When asked to look for comments or notes, list that folder newest first, read the `.txt`
and look at the `-pins.png` of every set newer than the last one handled. A note is
anchored to its pin: work out which part is under the pixel before answering, and say what
you took it to mean. The `.txt` carries a `--shots` line that re-renders the same view, to
check a fix from the same spot. A set whose `.txt` begins `kind: course map` was taken on
the course map (Cmd-F): a note with words has a picture of its own
(`shot-DATE-TIME-note-N.png`), bare pins (`(pin)`) share pictures
(`shot-DATE-TIME-pins-N.png`), and the note's `view` line names its picture. A `picture:`
line says that the picture is not taken yet or out of date (`taken before pins 4 to 9 came
in`); without one it is as the note is. For each note there is a `place` line (course,
kilometres along it, metres off, the way it is nearest to, street, latitude and longitude),
that `view` line with a `--shots` line, and a `building` line when the ray passed through a
house on its way to the ground. Never edit or delete the owner's notes. Comments may also
be on GitHub (pull requests and issues of the repository).

## Running and checking

Tests and tool runs must not touch the owner's saved settings, and must not open windows
on their screen:

```sh
export M7_HOME=<a scratch folder>          # settings, setups, notes of this run

# A targeted run: what the change touches, at once.
scripts/slot.py small cargo test --release -p m7-physics --test paciosa
scripts/slot.py small cargo test --profile quick -p m7-app --bin 7m course_tests::
# The game itself, before a self-test or a render: the tests above do not build it. (The units
# let the compiler work on m7-app on several cores.)
scripts/slot.py small cargo build --release --config profile.release.package.m7-app.codegen-units=16 -p m7-app
scripts/slot.py small ./target/release/7m --selftest      # ends with SELFTEST PASSED

# The full round, once and last: the workspace's build and its tests, the self-test (ends with
# SELFTEST PASSED) and the web build, no warnings allowed. Its last line is CHECK PASSED.
scripts/check.sh
M7_WORLD=<bricks> VILLAGE_NEAR=<place> scripts/check.sh    # the street drives too: slow; after scene or road-view changes
```

- **Every build, test, render and bake goes through `scripts/slot.py`**, also those of the
  agents you started and the ones the docs show without it. No wait loops of your own:
  `pgrep` for cargo or Blender keeps no order among those who wait.
  - `small`: whatever is neither of the two below: a targeted test, one build, the self-test,
    a render, a model build, a bake, a package. It starts at once, so start no more side by
    side than the work needs.
  - `full`: a full round (`scripts/check.sh` asks for it by itself) or all of `m7-app`'s
    tests, which use every core. Two run at a time on a machine, the rest in the order they
    asked.
  - `alone`: a timing (`--bench`, `M7_PERF_ASSERT=1`, a comparison of build times). It has
    the machine to itself, so it is for timings only, one command at a time.
  - `scripts/slot.py status` says what runs and what waits.
- **Targeted tests of `m7-app` run with `--profile quick`** (`Cargo.toml`): it compiles again
  only what an edit reaches. It builds nothing into `target/release`, so the game there stays
  as it was last built. Use it also where the docs show such a test with `--release`,
  but not for timings. The full round keeps the plain release profile, the one that ships.
- **Each checkout has its own `target` folder.** Never point `CARGO_TARGET_DIR` at another
  checkout's, never share one and never copy one in: cargo goes by the files' times, takes
  the other's code for this one's without a word, and the tests then say nothing of the
  change.
- **One full round per change, last.** It took 19 minutes on 28 December 2026; it heats the
  machine for everyone, and the same checks on GitHub are paid, so neither is a way to find
  out whether a change works. The order is:
  1. While working, build and run only what the change touches: the test files or
     modules it affects, as above, and the self-test or a render when the change shows there.
  2. Run first the tests you think may fail: the ones the change touches, the checks with
     little margin (budgets, bands, speed floors), anything that failed before. Fix until
     they are green.
  3. Then the separate reviewer reads the change. Its findings are fixed with targeted
     runs again, until the reviewer has nothing left that must or should be fixed.
  4. Only then, with the latest main merged, run the full round once, on the final code.
     A change to docs alone does not need it.
  5. When main moves after a round that passed and before the pull request is merged, merge
     it in. If nothing but docs and the CHANGELOG had a conflict, the round stands, and two
     things are run on the merge instead: the change's targeted tests, and this list. It
     holds the long tests GitHub's jobs skip and the ones they compare only roughly, because
     the exact values are of a Mac with Apple silicon. It is built in release, not `quick`,
     and its tests take about 3 minutes:

     ```sh
     export CARGO_BUILD_WARNINGS=deny
     scripts/slot.py small cargo test --release -p m7-physics --test regression
     scripts/slot.py small cargo test --release --config profile.release.package.m7-app.codegen-units=16 -p m7-app -- \
         cutting_across_the_land the_trial_beside_the_carousel the_bowls_berm_gives_a_car_back \
         road_setup_beats_default_on_the_road the_self_test_prints_the_saved_lines \
         the_cypress_is_drawn_as_before what_each_car_draws todays_shaping_is_reproduced \
         one_cars_marks_are_the_same_to_the_bit the_lot_is_the_lot_of_today_to_the_bit \
         the_files_are_the_export the_shaping_is_calibrated_on_this_cars_full_lock old_jobs_are_forgotten
     ```

     - GitHub's jobs run the other tests on the same merge. The pull request is merged only
       when they and this list have passed.
     - Run the list before the push. After "Update branch" on GitHub the merge is there
       first: fetch it, run the list on it, and say in the pull request that it is still to
       pass, then that it did.
     - Left to the next full round, knowingly: that the web build links (GitHub only checks
       that it compiles).
     - The full round is run again when anything but docs and the CHANGELOG had a conflict,
       when the change itself was altered after the round in more than docs or comments, or
       when a check here or on GitHub fails; and, with `M7_WORLD` and `VILLAGE_NEAR`, when
       the change and what main brought both touch the scene or the road view: the tests
       that read real bricks pass on GitHub without running.
  A failure in the full round is fixed with targeted runs, then the full round is run
  once more. Do not run it earlier "to see", do not run it again after a fix that only
  touched docs or comments, and do not leave it to GitHub's jobs, but for step 5. A timing
  comparison is made once, in an `alone` slot, not repeated in alternation.
- **A change is what goes up for review**, not each step of the work. A plan whose steps
  land in one pull request ends each step with the targeted runs above (the step's own
  tests, the self-test against its saved copy when the step shows there) and runs the
  full round once, after the last step. Only a stage that merges on its own (its own pull
  request) is a change and gets its own full round. A plan says so: "each step ends with
  targeted checks; the full round runs once before review", not "each step ends with the
  project's checks".
- The self-test and the tests' scripted drivers drive on the frozen figures in
  `assets/controls/fixtures/`, whose values never change: a feel is tuned in the game's own
  files (`docs/developing.md`, "The devices' figures").
- Pictures come from offscreen runs: `7m --screenshot out.png` (with `--car`, `--scene`,
  `--at`, `--camera`, `--frames`, `--eye`, `--autodrive`), `--shots FILE` for many, and
  `--show-vehicle KIND[,COLOUR[,body]]` for a vehicle alone. They render offscreen but
  still open a window unless `M7_SNAPSHOT_AT_FRAME` is set: set it to a frame the run
  never reaches (`M7_SNAPSHOT_AT_FRAME=999999`) to keep the window hidden. `--bench`
  always opens a visible window: run it only when asked.
- Look at every picture you produce before describing it. A look change is shown to the
  owner before it is called done; la Piera is held to a higher bar than the rest and
  its accepted exterior and cabin are not changed without asking.
- Say what was run and what was not. "Compiles" is not "runs": the web build in a browser,
  a real wheel, a real controller and the Windows package on Windows are separate checks.

## Adding a car

A car is data plus a view. Read `cars/camoscio.rs` and `cars/piera.rs` and their
tests first and follow them.

1. **Physics** (`crates/m7-physics`): a new `cars/<name>.rs` with `CarParams::<name>()`,
   built from published dimensions, masses, gear ratios, brake and tyre sizes. The module
   header lists every figure with its basis and every simplification. A new suspension or
   driveline layout is a new kind beside the existing ones (`axle.rs`, `suspension.rs`,
   `driveline.rs`), inert for the other cars.
2. **Its tests** (`tests/<name>.rs`): corner weights and ride height at rest, ride
   frequencies, top speed (limited by power or gearing, or by the rev limit where the
   period figures show that), acceleration, braking, constant-radius limit and understeer
   gradient, roll per g, lift-off and trail-braking behaviour, kinematic curves of any new
   suspension kind, an energy check, step cost beside the other cars. Bands are regression
   bands with their period figure beside them, not fits.
3. **A second reader.** A physics patch is read by a separate reviewer who checks the
   figures against sources before it is committed; its findings go back as one list.
4. **Drawing** (`models/`, `assets/models/`). Its drawing is its model file, body, cabin and
   all. No body and no cabin of a new car is built in code.
   - Its sources are a folder `models/cars/<key>/`, built by `models/build.sh` into
     `assets/models/cars/<key>.glb` ("Building a car" in `models/README.md`; "The model files in
     the game" in `docs/developing.md`), with its line in `packaging/models.txt` and in
     `model_files.rs`. It is fitted to drawings or published dimensions by measurement, with its
     wheels, its steering wheel, its needles and its lever as nodes of their own, so the physics
     can move them.
   - The file says how its parts work: the driver's eye, the needles' scales, the lever's gate,
     how clear the glass is, the rods tied to the axle, the cabin's light, the springs that do not
     show, its lamps' places and beams (`say_lamps`) ("What a car says to the game" in
     `models/README.md`, written with `models/shared/game.py`). It has the driver's markers (seat, feet, hands: "The driver's
     place", same page); the figure that sits there is one file, shared by every car.
     `models/check-seating.py` checks the seating beyond the game's tests; its list of cars is
     written by hand: add the new car to it.
   - A car that is parked at the roadside too is a `VehicleKind` with its dimensions
     (`VehicleSpec`); `VehicleKind::car` says which car the kind is when driven, and one file then
     serves both ("Car models as GLB files" in `docs/developing.md`). `parking.rs` parks every
     kind at the roadside or names it as one that is not parked (its fallbacks and its test).
   - Code holds no car's body and no cabin. It holds what moves without a node: the suspension
     links, the strain-coloured frame and the contact shadow, drawn from the physics, and la
     Piera's cloth roof as it slides, with the daylight that falls into her cabin through it
     (`cloth_roof.rs`; the cloth's own shape in `vehicles.rs`). It also holds the builders in
     `vehicles.rs` of the parked kinds and, for the tests alone, of the driven city car (la
     Piera), the driven 4x4 (il Camoscio), the driven bus, the driven saloon (la Paciosa) and
     the driven cup hatchback (la Peperina), whose meshes are asserted bit-identical by hash
     tests: their rows are not edited.
5. **Game side** (`crates/m7-app/src`): the car is described once, in its own files;
   follow `cars/camoscio.rs`, and `cars/peperina.rs` for a car with options.
   - `cars/<name>.rs` builds its `CarDef`: names, parameters and engines, contact outline
     and underbody (the outline here, the underbody in its physics; la Scheggia's outline is
     `contact.rs`'s `SCHEGGIA_SHAPE`, the contact model's default), cameras, the speedometer
     (the rev counter comes from the engine's own limits), the engine voice (pitched from
     the engine's cylinders and firing intervals), the steering-wheel turn, its setups
     folder `setups/<car>/`, its body (`car_view::Body::File`, with its `VehicleKind` if it
     is a parked kind), its tyre sets and their pressure law (`tuning::PressureLaw`; a car
     whose pressure does not do what the shared law's text says writes its own pressure
     tunables with its own text, as la Paciosa does), its own tunables and ranges and the
     common ones it hides (`hidden_tunables`), and its options: one `CarOption` each, with
     its drawer row, command-line flag and key in `car.json`. Where an option lives
     (`Holder`) decides how it behaves: a setting is saved when chosen, a part the car keeps
     is fitted whenever the car is chosen and saved when it changes, a part only fitted is
     the setup's.
   - Its command-line entries come from the same descriptor: `--car <key>` from the
     table, and each option's `Flag` carries the flag's name, the name of its value, the
     values it takes (`names`), and its `--help` lines, default and example
     (`FlagHelp`). `cli.rs` lists and checks the cars' flags from there (`cli::all`);
     nothing is added to `cli::OPTIONS` for a car. Cars may share a flag: it goes to the
     driven car if it has one, otherwise to the first car in the table that does, the
     help lists each car's lines and values under the one flag, and a value the run's
     car does not take stops the run.
   - `cars/<name>/selftest.rs`: its part of the self-test (lines after the existing ones).
   - `car_view.rs`: only when the car has a part that moves in a way the others lack: a marker
     component and the system that moves it. The needles, the steering wheel, the lever, the
     shift lamps and the rods tied to the axle are there, each moved by what its node says. The
     car is seen by driving it: `--screenshot --car <name>`; `--show-vehicle` shows the parked
     kinds.
   - `incidents.rs`: the comment listing the cars whose contact it has been checked on.
   - `cars/mod.rs`, the table: its `mod` line, its `CarKind`, and the same place in the
     enum, `ALL` and `TABLE`; `--car`, the O cycle, the drawer's rows, the saved choice
     and the touch menu's car row come with it. The touch menu's 4x4 and engine rows and
     the touch layer's ROOF button are shown by what the descriptor says (a transfer
     case, more than one engine, an option with `Role::Roof`).
   - `model_contract.rs`: the parts its file must have, in `driven`. A part of a new name: in
     `what_is` of `model_car.rs` and in the node table of `docs/developing.md` ("Car models as GLB
     files"); what its node says beside its shape: in `model_extras.rs` and `models/README.md`.
   - `rewind.rs`: `NLINK` if it draws more suspension links than the cars before it.
   - Words written by hand: `cli.rs` only where a fixed option's text names cars (the
     `--car` and `--setup` entries' examples and defaults), `web.rs` (its notes on
     `?car=`), `help.rs` (the help card), `controls/function.rs` (the function table's
     help words, the help card's own: a test compares them), `crates/m7-mcp/src/main.rs` (the
     tool descriptions and the lists of cars, engines and tyre sets: a separate program
     that does not read the table) and `web/index.html` (the car links).
6. **Docs**: manual ("Choosing a car"), help card, README, CHANGELOG "Unreleased",
   `docs/design.md` for the model and its limits, `docs/developing.md` for new options.

## Adding a challenge

**A race on the real roads is a file, and no code**: `assets/challenges/<id>.json` with `"type": "race"` ("The races'
files" in `docs/developing.md`). It holds points of our own, headings and the numbers of the streets, never a line copied from the map.
Its places are named in the file alone (`place_names_tests.rs`). Try it from the player's folder with
`--watch-challenges`; then `M7_WORLD=<bricks>` and `road_bricks_tests.rs`, which take every race. An `id` is never renamed; a
file whose course changes drops its `same_as`. Docs: a paragraph in the manual beside "The coast road", CHANGELOG.

The rest of this chapter is for a challenge on the lot, whose ground is built in code.

A challenge on the lot is one entry in the table of timed places, `crates/m7-app/src/challenges.rs`
(`Place`, `Place::LOT`, `TABLE`), as a car is one entry in the car table. Read
`challenges.rs`, `test_yard.rs` (a run with one finish) and `circuit.rs` (laps) and their
tests first and follow them. The run itself (`courses::Run`), the readout, the cards, the
best times, the cones' fading, the start light and board and the minimap's dot read the
entry and its course; none of them is edited for a new challenge.

1. **The entry.** A `Place` variant at the end of the enum, of `Place::LOT` and of `TABLE` (its
   key is saved: never renamed), and a `PLACE: PlaceDef` in the challenge's own module:
   - `place`: its own `Place` (the table's tests check each row is its variant's).
   - `key`: its key in `best_times.json`, also the name of its first `--at` point.
   - `label`: its name on the readout and the cards; `record_word` ("NEW YARD RECORD!");
     `missed`, what is missed whole, one and more ("NO TIME: 1 CHALLENGE MISSED");
     `armed`, the readout's words once the run is started and the clock waits.
   - `lot: Some(Challenge { .. })` for a challenge on the lot's ground: `area` (its
     ground), and `course`, `starts` and `board`, which read its file
     (`challenges::lot_course`, `challenge_file::lot`, `challenges::lot_board`).
2. **Its file** (`assets/challenges/<key>.json`, built in by `challenge_file::built_in`,
   frame `lot`, and its entry in `list.json`): the course is data, read into a
   `courses::Course` (`challenge_file::Challenge::course`); what the run does comes from
   it, not from the place. Its rules give `laps` (the last step is the line, the next lap
   starts there, lap cards and a visit's summary) or one finish (a finish card), and the
   start by the line or by leaving the box; its checkpoints the checks of
   `test_yard::Check`, in order, with the lines that judge a shortcut (`entry`, `near`,
   `alt`); `cones`; `home` (where the restart key puts the car: in the start box, facing
   out); `starts` (its `--at` points, the key first, then `<key>-<part>`); `r_ways`,
   `lie` and `keep_clear` (where R may put the car). What is the ground's comes from the
   ground, `courses::place_ground`: R's ways by key and what stands on the land. The
   loop's and the yard's files are the models ("The Scrub Loop's and the Test Yard's
   files" in `docs/developing.md`). Penalties are the same
   everywhere (`courses::CONE_S`, `MISSED_S`, `OVER_S`, `RESET_S`); a check kind that
   does not exist yet is a new variant of `Check` (defined in `test_yard.rs`), judged in
   `courses::Run::update` with its test in `courses.rs`.
3. **Rules for the ground.**
   - One challenge per ground. The run, the cones' keeping and R go to the first course
     whose bounds hold the car (`course_run`), so a second challenge over ground another
     already has (a reversed loop, say) would never be run, and its start light and
     minimap dot would stay lit. The places' bounds must not overlap (they may meet on an
     edge; `challenges::tests::no_two_challenges_share_ground`). Two courses on one
     ground is a design change to `course_run` (choosing the course by its start box),
     not a new entry.
   - The start box is 6 m by 6 m, on plain ground (the way's own surface: no windrow,
     verge, bank or soft layer under it), inside the place's bounds, and wholly before
     the first line the clock waits for (the start line, or the first challenge's entry;
     it may be the box's own far edge). Its home is inside it.
   - Cones only if the challenge has them, every one inside its own place's bounds (a
     knocked cone keeps to its place, `layout::place_bounds`). They follow the lot's own
     and the challenges' before it in the lot's list, so an existing cone keeps its
     index.
   - The lot's triangle budget at `low` (`world::tests::lot_scene_triangles`,
     `bench::BUDGET_TRIS_TARGET`, 400,000): on 19 December 2026, with the parked cars'
     real bodies on `low`, the lot drew 376,825; on 25 December 2026 it draws 381,425, so **18,575
     triangles of headroom** (376,783 with the parked cars built in code, as the test counts
     them, and 4,642 more with their model files, which the game says at its start; the start flags of 21 December, 68 triangles each, took the
     place of the light columns, 96, and the minimap's dot meshes, 32, over the two boxes;
     the boxes' sides draped on the ground, one drawing path for every start, added 78). A new challenge's own start flag, board and dot are
     shared meshes; its ground and what stands on it need room found first (a coarser
     mesh at `low` elsewhere) or the owner's word on the budget. Report the frame rate
     of anything that draws more.
4. **Its ground** (a challenge has ground of its own, by the rule above): its own
   geometry module beside `circuit.rs` and `test_yard.rs` (its `Area`, its bounds, its
   start points, its view module beside `circuit_view.rs`), and the lot's ground plan,
   which is the lot's, not the table's: its drawing in `world::spawn_lot`, its rectangle
   in `world::place_rects` (trees and grass keep off it), its bounds in
   `layout::place_bounds`, a gate in the walls, and what stands on it in
   `Layout::parking_lot`'s obstacles, appended after every existing one (the physics
   and la Scheggia's regression trace depend on the indices). A gate is not only
   appended: cutting one splits an existing wall piece in its place in the obstacle list
   (`Layout::parking_lot`, the east and south walls' gates), which changes an existing
   obstacle and can move a car's run into that wall: save the self-test's output before,
   diff it after, and run la Scheggia's regression (`m7-physics --test regression`).
   The table's `area` puts it in the terrain, `training::place_at` and R's places.
5. **Its tests**: the table's own (`challenges::tests`) walk every entry with no edit
   (each row its variant's, keys and names unique, no two challenges' ground
   overlapping, start box inside the place and before its line, cones inside, `--at`
   names), and one checks the keys saved before the table stay as they are; add the challenge's own beside `test_yard.rs`'s and `circuit.rs`'s (its
   geometry, every check met by a scripted drive and missed by a shortcut, R's spots on
   firm ground) and a run of it in `course_tests.rs`. The self-test must print the same
   lines for every car.
6. **Docs and pictures**: a chapter in `docs/manual.md` beside "The Scrub Loop" and "The
   Test Yard" (and "Timed runs" if it adds a rule), a README picture of it rendered
   offscreen at 1600x900, `docs/design.md` for its ground and its figures,
   `docs/developing.md` if it adds a `--results-demo` or an option, CHANGELOG
   "Unreleased". The help card only if keys change; `help.rs`'s R line names the places
   with a safe spot ("loop and yard").

## Scenes

- The parking lot is built in code. The real roads are read from scene bricks;
  `docs/real-roads.md` describes the data and the credits. Read `docs/scene-data-sites.md`
  before fetching any data. `docs/building-a-town.md` says how today's places were made.
- `tools/fetch-data.sh` fetches the source data listed in `tools/data-manifest.txt` and
  never deletes or overwrites what is there. Data whose licence the owner has not cleared
  is not fetched, used or redistributed.
- The raw data is kept in one folder outside every checkout, one subfolder per scene
  beside `panorama/`, so every branch and worktree bakes the same inputs without the network.
  Each baker has an input folder of its own there and reads nothing else; `docs/developing.md`
  says how a file gets into one.
- Two bakers write scene bricks of format v12, one per licence: `m7-osm` the folder `osm/`,
  `m7-open` the folder `open/`. The game joins the two when a brick loads (`m7_scene::join`). The game reads
  this format alone, and says so of an older one.
- What we choose for the game ourselves (where a car starts in a place, where the lot stands) is in the third folder of a set, `metadata/`: from
  `assets/metadata/`, put there by `m7-metadata`, by no baker, with nothing of the map or the heights in it.
- What the game puts over the bricks (models, and what stands where in a place; it draws the trees' models so far) is in the fourth, `overrides/`: the source files of `assets/overrides/` as they are,
  in three parts by licence group (`osm/`, `open/`, `ours/`); no file mixes two. A new survey is credited in its `LICENCE.txt`. After a change there:
  `cargo run --release -p m7-scene --bin m7-overrides -- list assets/overrides`. `--overrides assets/overrides` drives with it. No baker reads it, and no program has a file of it compiled in.
- A player drives in two scenes: the parking lot, and the world, read from scene bricks
  (format v12) alone. The game asks no host for anything before the player chooses the online
  bricks or gives an address; every request goes out in one place
  (`world_fetch::Fetcher::call`).
- Every place is baked into the one set of bricks for a release, from the same commit: the
  pack in every release package and the online set. The pack is a zip on a GitHub release,
  listed with its checksum in `packaging/bricks.txt`; `scripts/fetch-bricks.sh` unpacks it
  into `assets/world/v12/`. After a rebake: upload the new pack and the online set (with the
  owner's word), update `packaging/bricks.txt`, and check that the set's licence files and
  `SCENE-LICENCE.md` still credit every source.
- No place is named in the running code: what is said of one place is in a data file (`packaging/inputs/`,
  `assets/metadata/`, `assets/overrides/`, `assets/challenges/`), and a test holds it (`place_names_tests.rs`).
- A new place needs its region in the bricks, its places for G and `--at`, the manual and
  `docs/real-roads.md`.

## Plans on GitHub

A plan (a design note in `docs/superpowers/specs/`) that goes to GitHub comes with its
issues, all in the same form and all labelled `enhancement`:

- **One issue per stage**, titled "<Topic>, stage N: <what it delivers>". Its body lists
  what the stage contains and ends with a line that links the design note.
- **One collector issue**, titled "<Topic>: plan and stages". Its body, in this order:
  a paragraph on what the thing is, ending "Each stage merges and can ship alone."; a
  checklist with one line per stage issue (`- [ ] #N stage N: ...`); "Decided (date):"
  with the decisions taken; "Still open:" with what is left; "Design:" with the note's
  path, its pull request and its branch until merged.

The collectors of the plans made so far are the models: "Italy as one scene, in sections",
"The scene editor", "The in-car hi-fi". A stage's pull request names its issue, and the
collector's box is ticked when the stage merges.

## Packages and releases

- `scripts/package-macos.sh` makes the app and the dmg for the host architecture.
- `scripts/package-linux.sh x86_64|aarch64` builds in a Debian bookworm container and
  makes the AppDir, and the AppImage when `APPIMAGETOOL` points at the tool.
- `scripts/package-windows.sh` makes the zip: a native build on Windows, a MinGW
  cross-build elsewhere, which cannot be run or tested there.
- `web/build.sh` makes the browser version in `web/dist/`; it needs `wasm-bindgen-cli` at
  the version pinned in `Cargo.lock`. Serve the folder and open it in a browser to test.
- Test a package by running what it contains, not the build tree: `--selftest` from inside
  the package, then a start from a clean user folder with the scene found.
- `.github/workflows/release.yml` builds all packages for a `v*` tag or when started by
  hand, runs the self-test on each platform and leaves a draft release. One run costs
  about $1.90 of a shared monthly budget (macOS minutes cost about ten times Linux ones,
  Windows about twice). State the cost before adding or changing a workflow, keep
  multi-platform builds to releases, and add no scheduled runs.
- A release: version in `Cargo.toml`, CHANGELOG section, README download names, then the
  tag, all with the owner's word.
- Homebrew follows every release, in the same sitting, once the release is published:
  `Casks/7m.rb` in the tap repository (`baol/homebrew-tap`) gets the new `version` and
  the `sha256` of the published `7m-<version>-macos-arm64.dmg` (computed from the
  release's own asset, not from a local build), and its caveats say what is true of that
  release. Check it with `brew fetch --cask baol/tap/7m`, which downloads the disk image
  and verifies the checksum, and say in the release report that the cask is updated.

## Before anything is pushed

What you push must already be finished work: an agent is responsible for what it sends.

- **Tested and working.** The full set of checks above has been run on exactly the code
  being pushed, and passed. Not an earlier version, not "should still pass". The one
  exception is a merge of main after the round (step 5 above): say then which commit had
  the round, what main brought, and what was run on the merge.
- **Reviewed.** A separate reviewer has read the change, and its findings are fixed or
  listed as open. Report those findings in plain words, without code.
- **Well made.** No leftovers, no half-finished paths, docs and pictures updated with the
  change, every assumption flagged.
- **On a live branch.** Fetch right before every push and check the branch's pull
  request. If it has already been merged or closed, put the new commits on a fresh branch
  from the updated default branch and open a new pull request, so nothing is pushed to a
  dead branch.
- **Reported honestly.** Say what changed, what was checked and how, what is assumed, what
  is rough, and what nobody has tried.
