# Adding a car

A car is a folder, `assets/cars/<name>/`: `car.ron`, `<name>.glb` and its built-in `setups/`.

## The standard

- **Exact physics wherever the sources allow.** Research deeply before writing: the workshop and service manuals, the factory's
  technical sheets, homologation forms, the parts catalogue, period road tests. Each figure names its kind of source, two where they can
  be had. A gap is an estimate, flagged, with its working.
- **One consistent version.** Engine, frame, suspension, gearbox, brakes, tyres and weight are of one model year's car: the one with
  the best data.
- **Blueprints for dimensions, proportions and looks.** Search for them, check them against the published dimensions, and measure them.
  The heights, stations and angles measured go in the model's `README.md` or at the head of its build script.
- **The looks are inspired, the shape is our own.** Proportions, taper and one signature feature say what the car is; surfaces and
  details are our design. Drawings and photographs stay outside the repository and the scenes, as references to measure and look at.
- Ask the owner before downloading a file.

## The steps

The game's list of cars is the folders it finds. Read `assets/cars/camoscio/car.ron` and `assets/cars/piera/car.ron`, and
those cars' tests, first and follow them; "A car's folder" in `docs/developing.md` has the format.

1. **Physics**: `physics:` in `assets/cars/<name>/car.ron`, from published dimensions, masses, gear
   ratios, brake and tyre sizes. Its head comment says what the car is, the kinds of source
   and every simplification; every figure has its basis in a comment beside it, a worked-out one
   its working, which the car's test works out again (`m7_physics::springs` has the formulas).
   What a player's change moves is a law of the file (`Inflation`, `lever`, `inner_bar`). A new
   suspension, driveline layout or law is code: a new kind in `m7-physics` beside the existing
   ones (`axle.rs`, `suspension.rs`, `driveline.rs`, `tyre.rs`), inert for the other cars.
2. **Its tests** (`tests/<name>.rs`): corner weights and ride height at rest, ride
   frequencies, top speed (limited by power or gearing, or by the rev limit where the
   period figures show that), acceleration, braking, constant-radius limit and understeer
   gradient, roll per g, lift-off and trail-braking behaviour, kinematic curves of any new
   suspension kind, an energy check. What a step of it costs is counted with all the other cars
   (`tests/soil.rs`): [record the counts anew](submitting-a-pull-request.md#when-the-physics-takes-more-work-a-step).
   Bands are regression
   bands with their period figure beside them, not fits. Runs flat out are driven by the driver all cars
   share (`tests/sprint/mod.rs`), whose changes of gear take 0.84 s.
3. **A second reader.** A physics patch is read by a separate reviewer who checks the
   figures against sources before it is committed; its findings go back as one list.
4. **Drawing** (`models/`). Its drawing is its model file, body, cabin and
   all. No body and no cabin of a new car is built in code.
   - Its sources are a folder `models/cars/<key>/`, built by `models/build.sh` into
     `assets/cars/<key>/<key>.glb` ("Building a car" in `models/README.md`; "The model files in
     the game" in `docs/developing.md`), with its line in `packaging/models.txt`.
     It is fitted to drawings or published dimensions by measurement, with its
     wheels, its steering wheel, its needles and its lever as nodes of their own, so the physics
     can move them.
   - The file says how its parts work: the driver's eye, the needles' scales, the lever's gate,
     how clear the glass is, the rods tied to the axle, the cabin's light, the springs that do not
     show, its lamps' places and beams (`say_lamps`) ("What a car says to the game" in
     `models/README.md`, written with `models/shared/game.py`). It has the driver's markers (seat, feet, hands: "The driver's
     place", same page); the figure that sits there is one file, shared by every car.
     `models/check-seating.py` checks the seating beyond the game's tests.
   - Code holds no car's body and no cabin. It draws what moves without a node: the suspension
     links, the strain-coloured frame and the contact shadow, from the physics. How the links look
     where they are not all alike (`m7_links`) is in the model file, and so is a roof that opens:
     its parts, when each is there (`m7_shown`), the cloth's shapes on its way (shape keys) and the
     opening the daylight falls through (`m7_opens`); `opening_roof.rs` moves what is there. The tests
     read the same files: what they ask of a car's shape is asked of her file (`vehicles/shape_tests.rs`).
   - A car that is parked too says so in `parked:` of its `car.ron`: its size, how often it stands at
     the roadside and in the lot, in which colours, and which stands there instead where it does not
     fit. A vehicle that is only parked is a folder whose `car.ron` has no `physics:`
     (`assets/cars/bus/car.ron`), with what it weighs and how it stands in `standing`; a car's comes from its physics.
     The van's file, `assets/cars/bus/bus.glb`, is its only source: a change to it is made in the file itself
     (`models/cars/bus/README.md`).
5. **Game side**: `game:` in the same `car.ron` (`crates/m7-app/src/cars/game.rs`): name and place among the cars, engine
   names, cameras, speedometer, engine voice, drawer rows it adds, hides or gives another range, its options
   (with their flags, help lines and keys in `car.json`), paints of its own (`own_colours`), its built-in setups, the self-test's drives and what
   they are held to. `--car`, the O cycle, the drawer, the touch menu, `--help` and the saved choice come with it.
   Saved keys and flags of the cars there are never change.
   - Its `top_speed_kmh` is the published figure, or the one its physics test measures where there is none; the gamepad's steering goes by it.
   - Its contact outline is measured from its model file, by the marks `m7_contact` on its nodes
     (`docs/developing.md`, "The contact outline").
   - A new kind of row or option, or a new drive of the self-test, is code for every car: a `Law` or a `Role` in `cars/game.rs`,
     a drive in `cars/selftest.rs`.
   - `car_view.rs`: only when the car has a part that moves in a way the others lack: a marker
     component and the system that moves it. The needles, the steering wheel, the lever, the
     shift lamps and the rods tied to the axle are there, each moved by what its node says.
   - The nodes its model must have: `model: (needs: ...)`. A part of a new name: in `PARTS` of `model_names.rs`,
     in `what_is` of `model_car.rs` and in the node table of `docs/developing.md` ("Car models as GLB
     files"); what its node says beside its shape: in `model_extras.rs` and `models/README.md`.
   - `rewind.rs`: `NLINK` if it draws more suspension links than the cars before it.
   - `incidents.rs`: the comment listing the cars whose contact it has been checked on.
   - No car is named in the game's code, its help, the tuning server or the web page: they read the folders.
     `crates/m7-app/tests/no_car_names.rs` holds that.
6. **Recorded values**: the tests hold every car to values a command writes, in a folder of its own,
   `crates/m7-app/tests/recorded/<key>/`. Write the new car's, on a Mac with Apple silicon, and look at them in the diff; the other cars'
   files stay as they are:

   ```sh
   M7_RECORD_CONTROLS=<key> scripts/slot.py small cargo test --profile quick -p m7-app --bin 7m -- todays_shaping_is_reproduced --nocapture
   M7_RECORD_DRAWN=<key> scripts/slot.py small cargo test --profile quick -p m7-app --bin 7m -- what_each_car_draws --nocapture
   M7_RECORD_SELFTEST=<key> scripts/slot.py small cargo test --profile quick -p m7-app --test selftest_lines -- the_self_test_prints_the_saved_lines --nocapture
   ```

   Each says which files it wrote anew. The tests that go through every car find it by its folder. Written by hand are its line in
   `packaging/models.txt`, its place among the tests' parked kinds if it is parked too (`VehicleKind::ALL` in `vehicle_kinds.rs`), its own tests, its handbrake's
   in `tests/handbrake.rs`, and its name where it does something else than the others (`BEACHED_ASTRIDE` in `course_tests.rs`, say): the test
   that finds this fails and says so.
7. **Docs**: manual ("Choosing a car"), README, CHANGELOG "Unreleased",
   `docs/design.md` for the model and its limits, `docs/developing.md` for new options.
