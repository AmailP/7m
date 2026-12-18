# The challenge table

Each timed challenge described once, in a table, the way each car is one entry of the car
table (`cars/mod.rs`: `CarKind`, `ALL`, `TABLE`, `CarDef`). No change a player can see:
same HUD text, same cards, same pictures, same keys, same saved files.

## Why

Two challenges in the lot's world, the Test Yard (`Place::Yard`, `test_yard.rs`) and the
Scrub Loop (`Place::Circuit`, `circuit.rs`, `circuit_view.rs`), share the run machinery
of `courses.rs` and `course_run.rs` with the coast road's run (`road_course.rs`).
`git grep -c -E 'Place::(Circuit|Yard)' -- crates/m7-app/src` came to 166 across 10
files. Most of them are tests (which may name places freely); 26 were in code, in five
files, each a `match` or a pair of places written out by hand. A third challenge would
have meant finding and extending each of them, and the places that list the two by
their modules (`Circuit::shared()`, `TestYard::shared()`) without naming a `Place`.

## Inventory: what varies per challenge today

| What | Where it was | Loop | Yard | Coast |
|---|---|---|---|---|
| Key in `best_times.json` | `Place::key` match | `circuit` | `yard` | `coast` |
| Name on readout and cards | `Place::label` match | SCRUB LOOP | TEST YARD | LAMPARE - CEFALÙ |
| Record word on cards | `results::record_word` match | LOOP | YARD | COAST |
| What is missed whole | `results::missed_word` match | STATION(S) | CHALLENGE(S) | SPLIT(S) |
| Readout once armed | `course_run::readout` match | cross the line to start | go when ready | (own readout) |
| Lap card's record line | `results::lap_card`, "NEW LOOP RECORD" written in | LOOP | | |
| Ground (area, bounds) | `Course::area` match; `course_run::in_a_place`, `training::place_at`, `Layout::terrain` list both | `Circuit::shared().area` | `TestYard::shared().area` | the scene's |
| Its course | `courses::courses` lists both builders | `Course::circuit` | `Course::yard` | `road_course::course` per scene |
| Cones and their place in the lot's list | `Layout::parking_lot` (yard's only), `courses::courses` offsets, `world::ConeLook` (two slots) | none | its own (slalom, gates, rings) | none |
| Named start points (`--at`) | `Layout::parking_lot` loops over each | `circuit`, `circuit-ford`, ... | `yard`, `yard-park`, ... | `road_course::start_names` |
| Start box | `Course::start_box` | `circuit::START_BOX` | `TestYard::start_box` | none |
| START board's place and turn | `world::spawn_lot`, written per place | land east of the home straight, 45° | box's east side + 1.2 m, 0° | none |
| Start light, minimap dot | `world::spawn_lot` loop over the two | at the box | at the box | none |
| Cone fade and start-marker easing | `world::update_cones`, `update_start_marks`: arrays of two, `if place == Circuit {0} else {1}` | slot 0 | slot 1 | |
| Laps or one finish | `Course::laps` (already data) | laps | one finish | one-way |
| How the clock starts | `Course::start` (already data) | line | leaving the box | line, one-way |
| Stations and checks | `Course::steps`, `stations` (already data) | 10 station lines + finish | 9 challenges' checks | splits |
| Restart and R | `Course::home`, `spots`, `ways`, `lie` (already data) | | | |
| Penalties | `Course::one_way` (no seconds), the rest generic | all | all | none |
| Kind of card | `Course::laps` (already data) | lap card, summary | finish card | readout line |
| Demos for pictures | `results_demo::stage` | `loop`, `summary` | `yard*`, `prompt` | |

Everything from "Laps or one finish" down was already read from the `Course` a place's
builder makes: the run (`courses::Run`), the HUD and the cards never asked which place
they were in for it. What was written out per place is the text, the list of the lot's
challenges, and how the lot draws and lays out each one.

## The shape

- `challenges.rs`: `Place` (moved from `courses.rs`, re-exported there, the same three
  variants in the same order) stays the small `Copy` key; `Place::ALL` and a `TABLE` of
  `&'static PlaceDef`, one per place, in `ALL`'s order. `Place::def()`, `key()`,
  `label()` read the table.
- `PlaceDef`, written in the place's own module (`circuit::PLACE`, `test_yard::PLACE`,
  `road_course::PLACE`): `place` (its own variant, checked against its row), `key`,
  `label`, `record_word`, `missed` (one and more), `armed` (the readout's words once
  started), and `lot: Option<Challenge>`.
- `Challenge` (a challenge on the lot's ground), small function pointers where the
  data comes from a shared, lazily built place: `area`, `course(cone_offset)` (its
  cones are the course's: the lot's cone list takes them from there), `starts` (the
  `--at` names), `board(start_box)` (the START board's x and turn).
- One challenge per ground. `course_run` gives the run to the first course whose bounds
  hold the car (and keeps the cones and answers R the same way), so two entries over
  the same ground would leave the second never run, its start light and dot lit for
  good. A test keeps the challenges' bounds from overlapping; two courses on one ground
  would be a design change to `course_run` (choosing a course by its start box), not
  another entry.
- `Place::lot()` walks the lot's challenges in table order; `courses::courses`,
  `Layout::parking_lot` (cones, start points), `Layout::terrain` (areas),
  `training::place_at`, `course_run::in_a_place` and `world` (cone look, start markers,
  their easing) iterate it. Behaviour that differs (laps or one finish, line or box
  start) stays in the `Course` each builder makes, as before: no new enum of behaviour
  was needed.
- Saved files unchanged: the keys are the same strings, `Bests` still keys by
  `place.key()`. The keymap does not involve places.

### The coast road

It joins the table as a place, with `lot: None`. Its key, name, record word and
missed-split word were matched beside the other two in the same functions
(`Place::key`, `label`, `record_word`, `missed_word`), so they belong in the same
descriptor; leaving it out would have kept a `match` with one arm per place. Its course
is not the table's: it is built from the scene when the scene loads (`road_course::course`,
with `resolve`), it is one-way, has no start box, no cones of its own and its own
readout, so it has no `Challenge`. Nothing of the lot iterates it.

### What stays written per challenge, and why

- `courses.rs`: `Course::circuit` and `Course::yard` set their own `place`. They are the
  two challenges' course builders (the table's `course` calls them); each is about its
  own place.
- `results_demo.rs`: the picture demos are named for a place (`loop`, `summary` on the
  loop; `yard*` and `prompt` in the yard).
- `course_run.rs`: `Place::Coast` twice (the coast road's own readout), not a challenge.
- The lot's ground plan names the two modules (not `Place`): the drawing in
  `world::spawn_lot` (each ground has its own view module and mesh split), the ground's
  rectangles for trees and grass (`world::place_rects`), the cones' place bounds
  (`layout::place_bounds`, the yard first where the two meet on x 100.6), and the
  obstacle list (`Layout::parking_lot`: the loop's posts, the yard's parked cars, the
  loop's solids, appended in an order that keeps every existing index, which the physics
  and its regression trace depend on). A challenge has ground of its own (one per
  ground, above), so a new challenge is new ground of the lot, laid out there; cutting
  its gate in a wall changes an existing wall piece, so the self-test and the roadster's
  regression are run after it.

## Proof that nothing changed

- `7m --selftest` before and after: the same lines apart from wall-clock times.
- The README's challenge pictures and three more demos, rendered offscreen before and
  after at 1600x900, `--time 12:00`, compared pixel by pixel; run-to-run noise measured
  by rendering the same picture twice with the old binary.
- The existing tests unchanged in what they expect. Two kinds of edits only: the lap
  card now takes its place (`results::lap_card(place, ...)`: the tests pass
  `Place::Circuit`), and the cone look's private fields are `Vec`s (one test builds one
  by hand: `vec![...]` for `[...]`).
- New tests walk the table (`challenges::tests`): the three keys and labels saved or
  shown before the table are unchanged; every row is its own variant's; keys, labels and
  record words are unique; no two challenges' ground overlaps; each challenge builds its own place's course, its cones are the lot's in
  table order inside its bounds; each start box is 6 m by 6 m, inside its place, holds
  its home and lies wholly before the first line the clock waits for; each challenge's
  `--at` names are the lot's start points and `--at KEY` resolves; each START board
  stands beside its box, in its place.
