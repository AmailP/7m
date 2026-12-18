# Run Results Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Timed runs on the Test Yard and the Scrub Loop show one number (the total), explain each penalty as it happens, end with a finish card or a lap card that adds up, start only from a start box under a driver's name, keep named and dated bests with the place's record, and leave knocked cones where they land.

**Architecture:** The run logic stays plain data in `courses.rs` (penalty events, counts, start boxes, arming, named bests) and `course_run.rs` (the Bevy glue, which now queues HUD events). New pure modules build what is shown (`results.rs`: card lines, verdicts, text; `laps.rs`: a visit's laps, splits and summary), and new egui modules draw it (`run_hud.rs`: readout, pop-ups, cards, lap list; `name_prompt.rs`: "Who's driving?"). The two car-specific actions merge into one; a start action is added.

**Tech Stack:** Rust, Bevy 0.20 (ECS, Bevy UI for the existing HUD), bevy_egui 0.43 / egui 0.36 (run HUD and prompt), serde_json (save files).

**Spec:** `docs/superpowers/specs/2026-12-17-run-results-design.md`

## Global Constraints

- Penalties unchanged: `CONE_S` = 2 s, `MISSED_S` = 10 s, `OVER_S` = 3 s; the shortcut rule (a station or challenge missed whole: no time, not a best) unchanged.
- The clock shown is always the total: driving time plus the penalties so far. Bests are totals.
- Pop-ups: "CONE +2 s", "GATE MISSED +10 s", "OVER THE LINE +3 s"; float up and fade in about 1.5 s, at the top under the readout. Clock line counts: `cones 2 · gates 1`.
- Finish card copy as the spec's example (`TEST YARD — FINISHED`, `driving time`, `3 gates missed  +30 s`, `1 over the line  +3 s`, rule, `total`), then the verdict; `CLEAN RUN` badge with no penalties; `NO TIME: 1 CHALLENGE MISSED` in place of the verdict on a shortcut.
- Verdicts: `NEW YARD RECORD!` / `NEW LOOP RECORD!`, `NEW BEST!`, `FIRST TIME SET`, or how far off the car's best. Best lines: `car best  1:47.3 · Anna · city car · 17 Dec`, `record    1:39.0 · Anna · hatchback 4x4 · 12 Dec`.
- Name: at most 12 characters; Esc or B keeps the last name (`—` when there is none); the game is paused while the prompt is open and the prompt takes every key (Esc does not quit, letters are not shortcuts).
- Keys: start on Y and D-pad down; car's own control on X (J kept as a second key) and D-pad left; restart the run on D-pad up. Nothing is timed without a start.
- Loop: lap card for about 4 s at the top, never pausing; list of this visit's last 8 laps on the right, best starred; session summary once when the driver stops or leaves.
- Placement: nothing in the middle while driving; only the yard's finish card (car stopped) may sit higher in the middle.
- Physics untouched: `crates/m7-physics/tests/regression.rs` is never re-recorded; `7m --selftest` prints the same lines for every car apart from wall-clock times (cone lines included; any difference is reported, not hidden).
- 60 frames a second is the floor; no new dependencies; LF line endings; `cargo fmt` only on code you changed; the project's own names for cars ("roadster", "city car", "hatchback 4x4", ...).
- Docs move with the code: `docs/manual.md`, `crates/m7-app/src/help.rs`, `docs/developing.md`, `CHANGELOG.md` Unreleased, README pictures from offscreen runs at 1600x900.
- Every command in this plan runs in `/Users/mirko/Developer/7am-run-results` with:
  ```sh
  export SCRATCH=${TMPDIR:-/tmp}/m7-run-results; mkdir -p "$SCRATCH/home"
  export M7_HOME=$SCRATCH/home
  export M7_SCENES=/Users/mirko/Developer/7am/assets/scenes   # the worktree has no scenes
  ```
- Commits are local only (no push, PR or merge without the owner's word); every commit message ends with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **The start key typed into the name.** The frame the prompt opens, the Y that opened it must not land in the name field, and the D-pad down that opened it must not step a letter. Test: `the_prompt_ignores_input_on_its_first_frame` (Task 5).
2. **Odd names.** A pasted multi-line name, tabs, emoji, a 30-character name, a name with quotes: shown and saved as a single line of at most 12 characters, and `best_times.json` still loads. Tests: `clean_name_is_one_line_of_at_most_twelve` (Task 5), `bests_keep_awkward_names` (Task 3).
3. **Hand-edited or old save files.** `best_times.json` from before this change, or with a field of the wrong type, loads without losing the other rows; missing names and dates show `—`. Tests: `bests_load_an_old_file`, `bests_survive_wrong_types` (Task 3).
4. **The start button at the wrong moment.** Pressed while rolling, mid-lap, outside a place, or after the yard's finish away from the box: no prompt and no change to the run. Test: `start_is_asked_only_standing_in_the_box` (Task 4).
5. **A visit that ends oddly.** Leaving the loop with no lap done shows no summary; a stop after the summary has been shown shows it again only after new laps; a restart mid-visit summarises the laps once. Test: `the_summary_shows_once_per_new_laps` (Task 7).

---

## File layout

| File | Status | Responsibility |
|---|---|---|
| `crates/m7-app/src/cones.rs` | modify | each cone keeps to its own place's bounds |
| `crates/m7-app/src/layout.rs` | modify | `place_bounds(at)`: lot, yard or loop bounds for a spot |
| `crates/m7-app/src/sim.rs` | modify | cones built with their bounds; the cone test |
| `crates/m7-app/src/courses.rs` | modify | `Counts`, `Penalty`, penalty events, splits, start boxes, arming (`Phase::Armed`, `Entrant`), `Best`/`Finish`/`Bests` with names, dates and record |
| `crates/m7-app/src/circuit.rs` | modify | `START_BOX` on the home straight, painted |
| `crates/m7-app/src/results.rs` | create | pure: dates, labels, counts text, pop-up text, verdicts, card lines, lap card, summary card, count-up reveal |
| `crates/m7-app/src/laps.rs` | create | pure: a visit's laps (`Session`), live gap from splits, lap list, summary |
| `crates/m7-app/src/course_run.rs` | modify | start/arm/restart glue, HUD event queue, session lifecycle, readout model; no drawing |
| `crates/m7-app/src/name_prompt.rs` | create | "Who's driving?": picker, pause, egui UI (keyboard, pad, wheel, touch grid), last name file |
| `crates/m7-app/src/run_hud.rs` | create | egui drawing of readout, pop-ups, finish card, lap card, lap list, summary |
| `crates/m7-app/src/results_demo.rs` | create | `--results-demo yard\|loop\|prompt`: fills the run state for pictures |
| `crates/m7-app/src/hud.rs` | modify | `RunPanel`/`RunText` replaced by an empty `RunSlot` node the egui readout sits under |
| `crates/m7-app/src/keymap.rs`, `input.rs`, `wheel.rs`, `cars/mod.rs`, `touch.rs`, `touch_view.rs`, `touch_menu.rs`, `help.rs`, `telemetry.rs`, `cli.rs`, `main.rs` | modify | merged control, start action, wiring |
| `crates/m7-app/src/course_tests.rs` | modify | physics-driven entries arm before starting |
| `docs/manual.md`, `docs/developing.md`, `CHANGELOG.md`, `README.md`, `docs/img/*.png` | modify/create | docs and pictures |

Why egui for the run HUD: the Bevy UI HUD font is ASCII only (`hud.rs` `ascii()`), and the spec's copy needs `—`, `·` and `−`; egui's bundled fonts have them and the drawer, help card and notes already draw in egui. The egui readout sits below an empty Bevy node (`RunSlot`) placed where the readout was, so the toasts above it never overlap.

---

### Task 1: Cones stay in their own place

**Files:**
- Modify: `crates/m7-app/src/layout.rs`, `crates/m7-app/src/cones.rs`, `crates/m7-app/src/sim.rs`
- Test: `crates/m7-app/src/sim.rs` (tests module), `crates/m7-app/src/layout.rs` (tests module)

**Interfaces:**
- Produces: `layout::place_bounds(at: [f64; 2]) -> [f64; 4]` (x0, x1, z0, z1); `Cone::new(at: [f64; 2], ground: f64, bounds: [f64; 4]) -> Cone`; field `Cone::bounds: [f64; 4]` (private is fine).

- [ ] **Step 1: Save the self-test baseline before any change**

```sh
cargo build --release -p m7-app --bin 7m
./target/release/7m --selftest > "$SCRATCH/selftest-before.txt" 2>&1; tail -1 "$SCRATCH/selftest-before.txt"
```
Expected: `SELFTEST PASSED`. Keep the file for Task 11.

- [ ] **Step 2: Write the failing tests**

In `sim.rs` tests:
```rust
#[test]
fn knocked_cones_stay_in_their_place() {
    let sim = Sim::new();
    let kin = crate::contact::CarKin::of(&sim.car); // the car in the lot, far from these cones
    let n_loop = crate::circuit::Circuit::shared().cones.len();
    for (what, i) in [("lot", 0), ("loop", sim.layout.lot_cones), ("yard", sim.layout.lot_cones + n_loop)] {
        let spot = sim.layout.cones[i];
        let mut c = sim.cones[i].clone();
        c.asleep = false;
        c.v.x = 1.0;
        c.v.z = 1.0;
        let mut f = Vec::new();
        for _ in 0..1000 {
            c.step(DT, &kin, sim.terrain.as_ref(), &mut f);
        }
        let d = (c.x.x - spot[0]).hypot(c.x.z - spot[1]);
        assert!(d < 2.0, "{what} cone {i} ended {d:.1} m from its spot");
    }
}
```
In `layout.rs` tests: `place_bounds_by_spot` asserts `place_bounds([0.0, 0.0]) == [-LOT_HALF_X, LOT_HALF_X, -LOT_HALF_Z, LOT_HALF_Z]`, `place_bounds([50.0, 100.0]) == test_yard::BOUNDS`, `place_bounds([200.0, 0.0]) == circuit::BOUNDS`.

- [ ] **Step 3: Run to see them fail**

Run: `cargo test --release -p m7-app knocked_cones_stay_in_their_place place_bounds_by_spot`
Expected: `place_bounds` not found (compile error). Comment out the layout test for a moment to see the sim test fail with "loop cone ... ended ~100 m" or "yard cone ... ended ~40 m".

- [ ] **Step 4: Implement**

`place_bounds`: the yard's bounds if the spot is inside `test_yard::BOUNDS`, the loop's if inside `circuit::BOUNDS`, else the lot's. `Cone::new` stores `bounds`; `Cone::step` clamps to `bounds` shrunk by 0.2 m on each side (the same 0.2 m and the same `v *= -0.3` bounce as now) in place of `LOT_HALF_X/Z`. The four `Cone::new` calls in `sim.rs` pass `crate::layout::place_bounds(c)`. Doc comment on the clamp: "inside its own place's walls (lot, yard or loop), from its spot in the layout".

- [ ] **Step 5: Run tests and the self-test**

Run: `cargo test --release -p m7-app knocked_cones_stay_in_their_place place_bounds_by_spot && cargo test --release -p m7-app sim::`
Expected: PASS.
Run: `cargo build --release -p m7-app --bin 7m && ./target/release/7m --selftest > "$SCRATCH/selftest-task1.txt" 2>&1; diff "$SCRATCH/selftest-before.txt" "$SCRATCH/selftest-task1.txt"`
Expected: only wall-clock lines differ (the self-test drives in the lot, whose cones keep the lot's bounds).

- [ ] **Step 6: Commit**

```bash
git add crates/m7-app/src/cones.rs crates/m7-app/src/layout.rs crates/m7-app/src/sim.rs
git commit -m "cones: a knocked cone stays in its own place (lot, yard, loop)" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 2: Penalty kinds as events, the total, splits

**Files:**
- Modify: `crates/m7-app/src/courses.rs`, `crates/m7-app/src/course_run.rs` (match arms only)
- Test: `crates/m7-app/src/courses.rs` (tests module)

**Interfaces:**
- Produces (in `courses`):
  ```rust
  #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
  pub struct Counts { pub cones: u32, pub missed: u32, pub over: u32 }
  impl Counts { pub fn seconds(&self) -> f64; pub fn is_clean(&self) -> bool; pub fn add(&mut self, o: Counts) }
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum Penalty { Cone, Missed(u32), Over }
  impl Penalty { pub fn seconds(self) -> f64 }
  // Event gains:
  Event::Penalty(Penalty)
  Event::Finished { time: f64, penalties: f64, skipped: u32, counts: Counts }
  impl Run {
      pub fn counts(&self) -> Counts;           // from cones_hit, missed, over
      pub fn total(&self) -> f64;               // clock() + penalties(); Done: the result's total
      pub splits: Vec<Option<f64>>,             // per course step: lap/run total when passed, this lap
      pub last_splits: Vec<Option<f64>>,        // the lap just finished (circuit), set before the next begins
  }
  ```
  `Run::penalties()` stays (= `counts().seconds()`).

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn penalties_come_as_events_by_kind() {
    // The yard's scripted run with every fault (`Faults { cone, skip_gate, over_box, .. }` as the
    // existing yard test builds them).
    let (d, _) = yard_run(Faults { cone: true, skip_gate: true, over_box: true, ..Default::default() });
    let p: Vec<Penalty> = d.events.iter().filter_map(|e| match e { Event::Penalty(p) => Some(*p), _ => None }).collect();
    assert!(p.contains(&Penalty::Cone));
    assert!(p.iter().any(|x| matches!(x, Penalty::Missed(n) if *n >= 1)));
    assert!(p.contains(&Penalty::Over));
    let sum: f64 = p.iter().map(|x| x.seconds()).sum();
    let (_, pen, _) = d.finished()[0];
    assert_eq!(sum, pen);
    let Event::Finished { counts, .. } = d.events.iter().rev().find(|e| matches!(e, Event::Finished { .. })).unwrap() else { unreachable!() };
    assert_eq!(counts.seconds(), pen);
}

#[test]
fn the_clock_is_the_total() {
    let c = Course::yard(TestYard::shared(), 0);
    let mut r = Run::new(&c);
    r.phase = Phase::Running; r.t0 = 0.0; r.now = 60.0; r.cones_hit = 2; r.missed = 1;
    assert_eq!(r.counts(), Counts { cones: 2, missed: 1, over: 0 });
    assert_eq!(r.total(), 60.0 + 2.0 * CONE_S + MISSED_S);
}

#[test]
fn a_lap_records_its_splits() {
    // circuit_scripted_laps' clean lap: one split per step, increasing, the last = the lap's total.
}
```
In `a_lap_records_its_splits`: after the first `Finished`, `d.run.last_splits.len() == course.steps.len()`, every entry `Some`, strictly increasing, last within `1e-9` of `time + penalties` of that finish. With `skip_mud_gate`, the skipped gate's split is `None`.

- [ ] **Step 2: Run to see them fail**

Run: `cargo test --release -p m7-app courses::tests`
Expected: compile errors (`Counts`, `Penalty`, `total`, `splits` not found).

- [ ] **Step 3: Implement**

`Run::update` pushes `Event::Penalty(Penalty::Cone)` for each cone counted while running, `Event::Penalty(Penalty::Missed(n))` where `missed += n`, `Event::Penalty(Penalty::Over)` where `over += 1`. `advance` takes the time the check was met (`t: f64`) and sets `splits[step] = Some(t - t0 + penalties())` for the step passed; steps jumped over stay `None`. `begin` resets `splits` to `vec![None; course.steps.len()]`; `finish` copies `splits` to `last_splits` before `begin`, and fills `Finished.counts`. In `course_run.rs` add `Event::Penalty(_) => {}` and the `counts: _` field so it compiles (the HUD comes in Task 7).

- [ ] **Step 4: Run tests**

Run: `cargo test --release -p m7-app courses:: course_run::`
Expected: PASS (all existing course tests unchanged).

- [ ] **Step 5: Commit**

```bash
git add crates/m7-app/src/courses.rs crates/m7-app/src/course_run.rs
git commit -m "courses: penalties as events by kind, the total clock, splits per check" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 3: Named, dated bests and the place's record

**Files:**
- Create: `crates/m7-app/src/results.rs` (date and label helpers only in this task)
- Modify: `crates/m7-app/src/courses.rs`, `crates/m7-app/src/course_run.rs`, `crates/m7-app/src/main.rs` (`mod results;`)
- Test: `crates/m7-app/src/courses.rs`, `crates/m7-app/src/results.rs`

**Interfaces:**
- Consumes: `Counts` (Task 2).
- Produces:
  ```rust
  // courses
  #[derive(Clone, Debug, Default, PartialEq)]
  pub struct Best {
      pub total: Option<f64>, pub driving: Option<f64>, pub counts: Option<Counts>,
      pub name: Option<String>, pub date: Option<String> /* "YYYY-MM-DD" */, pub furthest: usize,
  }
  #[derive(Clone, Debug, PartialEq)]
  pub struct Finish { pub driving: f64, pub counts: Counts, pub skipped: u32, pub name: Option<String>, pub date: Option<String> }
  impl Finish { pub fn total(&self) -> f64 }
  pub struct Bests { pub rows: BTreeMap<(String, String), Best> }
  impl Bests {
      pub fn get(&self, place: Place, car: &str) -> Best;
      pub fn record(&self, place: Place) -> Option<(String, Best)>;   // (car key, row) with the lowest total
      pub fn note_reached(&mut self, place: Place, car: &str, reached: usize) -> bool;
      pub fn note_finish(&mut self, place: Place, car: &str, f: &Finish, reached: usize) -> bool;
      // to_json / from_json / load / save / file as now
  }
  // results
  pub fn today() -> Option<String>;              // local date "YYYY-MM-DD"
  pub fn short_date(iso: Option<&str>) -> String; // "17 Dec", "—" for None or unreadable
  pub fn name_or_dash(name: Option<&str>) -> String;
  pub fn car_label(key: &str) -> String;         // CarKind::parse(key).label(), else the key
  ```

Save format (one object per place and car; old fields kept, new ones added, all optional on load):
```json
{
  "yard": {
    "city-car": { "best_s": 107.3, "furthest": 9, "driving_s": 74.3,
                  "cones": 0, "missed": 3, "over": 1, "name": "Anna", "date": "2026-12-17" }
  }
}
```
An older game reading this file reads `best_s` and `furthest` as before. A row from an older file loads with `driving`, `counts`, `name` and `date` as `None`. A field of the wrong type is `None` (or 0 for `furthest`); the row and the others stay. `note_finish` replaces the whole row's time fields (total, driving, counts, name, date) only when the total beats the old one and `skipped == 0`; `furthest` takes the max as now. `record` ignores rows without a total; on equal totals the earlier date wins, then the car key order.

- [ ] **Step 1: Write the failing tests**

In `courses.rs` (replacing `bests_save_and_load`):
```rust
fn fin(t: f64, name: &str, date: &str) -> Finish {
    Finish { driving: t - 3.0, counts: Counts { cones: 0, missed: 0, over: 1 }, skipped: 0, name: Some(name.into()), date: Some(date.into()) }
}

#[test]
fn bests_save_and_load_with_names_and_dates() {
    let mut b = Bests::default();
    assert!(b.note_finish(Place::Yard, "city-car", &fin(107.3, "Anna", "2026-12-17"), 9));
    assert!(!b.note_finish(Place::Yard, "city-car", &fin(110.0, "Ben", "2026-12-18"), 9));
    let r = Bests::from_json(&b.to_json());
    assert_eq!(r, b);
    let row = r.get(Place::Yard, "city-car");
    assert_eq!(row.total, Some(107.3));
    assert_eq!(row.driving, Some(104.3));
    assert_eq!(row.counts, Some(Counts { cones: 0, missed: 0, over: 1 }));
    assert_eq!(row.name.as_deref(), Some("Anna"));
    assert_eq!(row.date.as_deref(), Some("2026-12-17"));
    // A shortcut is no time.
    let mut s = fin(90.0, "Cy", "2026-12-18"); s.skipped = 1;
    assert!(!b.note_finish(Place::Yard, "city-car", &s, 9));
}

#[test]
fn bests_load_an_old_file() {
    let b = Bests::from_json(r#"{"yard": {"city-car": {"best_s": 107.3, "furthest": 9}}, "circuit": {"roadster": {"best_s": null, "furthest": 4}}}"#);
    let row = b.get(Place::Yard, "city-car");
    assert_eq!((row.total, row.furthest), (Some(107.3), 9));
    assert_eq!((row.name.clone(), row.date.clone(), row.driving, row.counts), (None, None, None, None));
    assert_eq!(b.get(Place::Circuit, "roadster").furthest, 4);
}

#[test]
fn bests_survive_wrong_types() {
    let b = Bests::from_json(r#"{"yard": {"city-car": {"best_s": "fast", "name": 7, "date": [], "furthest": "x"}, "bus": {"best_s": 120.0}}, "version": 2}"#);
    assert_eq!(b.get(Place::Yard, "city-car"), Best::default());
    assert_eq!(b.get(Place::Yard, "bus").total, Some(120.0));
}

#[test]
fn bests_keep_awkward_names() {
    let mut b = Bests::default();
    b.note_finish(Place::Yard, "bus", &fin(100.0, "Zoë \"Z\" \\", "2026-12-17"), 0);
    assert_eq!(Bests::from_json(&b.to_json()), b);
}

#[test]
fn the_record_is_the_best_of_the_cars() {
    let mut b = Bests::default();
    b.note_finish(Place::Yard, "city-car", &fin(107.3, "Anna", "2026-12-17"), 9);
    b.note_finish(Place::Yard, "hatchback-4x4", &fin(99.0, "Anna", "2026-12-12"), 9);
    b.note_reached(Place::Yard, "bus", 3);
    let (car, row) = b.record(Place::Yard).unwrap();
    assert_eq!((car.as_str(), row.total), ("hatchback-4x4", Some(99.0)));
    assert!(b.record(Place::Circuit).is_none());
}
```
In `results.rs`:
```rust
#[test] fn dates_and_labels() {
    assert_eq!(short_date(Some("2026-12-17")), "17 Dec");
    assert_eq!(short_date(Some("2026-01-02")), "2 Jan");
    assert_eq!(short_date(Some("junk")), "—");
    assert_eq!(short_date(None), "—");
    assert_eq!(name_or_dash(None), "—");
    assert_eq!(car_label("hatchback-4x4"), "hatchback 4x4");
    assert_eq!(car_label("unknown-car"), "unknown-car");
}
#[cfg(not(target_arch = "wasm32"))]
#[test] fn today_is_an_iso_date() {
    let d = today().unwrap();
    assert_eq!(d.len(), 10);
    assert!(d.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() }));
}
```

- [ ] **Step 2: Run to see them fail**

Run: `cargo test --release -p m7-app bests_ the_record dates_and_labels today_is`
Expected: compile errors (`Best`, `Finish`, `record`, `results` not found).

- [ ] **Step 3: Implement**

`today()`: native: the first 10 characters of `crate::snapshot::local_time(now).1` (now from `SystemTime`); wasm32: `js_sys::Date::new_0()` local `get_full_year`, `get_month() + 1`, `get_date()` formatted `YYYY-MM-DD`. `course_run::step` builds a `Finish` from `Event::Finished` with `name: None` and `date: results::today()` for now (the name arrives in Task 4) and calls `note_finish`; `Event::Reached` calls `note_reached`. `readout` reads `get(...).total`.

- [ ] **Step 4: Run tests**

Run: `cargo test --release -p m7-app courses:: results:: course_run::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/m7-app/src/results.rs crates/m7-app/src/courses.rs crates/m7-app/src/course_run.rs crates/m7-app/src/main.rs
git commit -m "bests: name, date, driving time and penalties per car; the record across cars" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 4: Start boxes and arming: nothing timed without a start

**Files:**
- Modify: `crates/m7-app/src/courses.rs`, `crates/m7-app/src/circuit.rs`, `crates/m7-app/src/circuit_view.rs` (only if it needs the box's mark), `crates/m7-app/src/course_run.rs`, `crates/m7-app/src/course_tests.rs`
- Test: those files' tests modules

**Interfaces:**
- Consumes: `Finish` (Task 3).
- Produces:
  ```rust
  // circuit
  /// The loop's start box (x0, x1, z0, z1) [m]: 6 m x 6 m like the yard's, on the home
  /// straight level with the gate, centred on the "circuit" start point (120, −5), 12 m
  /// before the line (z 10). DESIGN CHOICE.
  pub const START_BOX: [f64; 4] = [START[0] - 3.0, START[0] + 3.0, -8.0, -2.0];
  // courses
  #[derive(Clone, Debug, Default, PartialEq, Eq)]
  pub struct Entrant { pub name: Option<String> }   // None: "—"
  pub enum Phase { Idle, Ready, Armed, Running, Done }
  pub struct Course { /* ... */ pub start_box: [f64; 4] }
  impl Run {
      pub entrant: Option<Entrant>,
      pub fn arm(&mut self, e: Entrant) -> bool;           // Ready or Armed -> Armed; else false, unchanged
      pub fn armed(course: &Course, e: Entrant) -> Run;    // a new run already Armed (restart)
  }
  // course_run
  pub fn start_pressed(runs: &Runs) -> Option<Place>;      // the place whose prompt to open
  pub fn arm(runs: &mut Runs, name: Option<String>) -> bool; // also sets runs.last_name
  pub struct Runs { /* ... */ pub last_name: Option<String> }
  ```

Behaviour (both places): `Idle` or `Done` and standing still (`STOPPED`) with the body's reference point in `course.start_box` → `Ready`. `Ready` and out of the box → `Idle`. `arm` in `Ready` or `Armed` → `Armed`. Yard: `Armed` and leaving the box starts the clock (as `Ready` did). Loop: `Armed` and crossing the line starts the clock; leaving the box does not; `Idle` or `Ready` crossing the line starts nothing. Laps then follow as now; the entrant stays on the run across laps. `Course::yard` gets `start_box = y.start_box` and `home = ([box centre x, 69.0], −π/2)` (the restart goes back to the box, facing out of it to the south); `Course::circuit` gets `start_box = START_BOX` and keeps `home = (s0.start, s0.yaw)`, which lies in the box. The restart key: back to `home`, all cones up (as now), and `Run::armed(course, entrant)` when the old run had an entrant, else `Run::new`. `start_pressed` is `Some(place)` only with a run in `Ready` or `Armed` and the car's speed below `STOPPED`. The loop's box is painted as the yard's: four lines added to `Circuit::lines` and a `START` mark beside it if `circuit_view` draws labels (else lines only).

- [ ] **Step 1: Write the failing tests**

In `courses.rs` tests (and change the `Drive` helper: `Drive::new_armed(course, p, fwd)` builds `Run::armed(course, Entrant::default())`; every existing scripted test that expects a start uses it):
```rust
#[test]
fn no_lap_without_a_start() {
    let c = Circuit::shared();
    let course = Course::circuit(c, 0);
    let s0 = &c.stations[0];
    let (m0, f0) = (mid(s0.a, s0.b), dir(s0.yaw));
    let mut d = Drive::new(&course, add(m0, f0, -6.0), f0);
    d.go(add(m0, f0, 20.0), false);
    assert!(!d.events.contains(&Event::Started));
    assert_eq!(d.run.phase, Phase::Idle);
}

#[test]
fn the_loop_starts_from_its_box_at_the_line() {
    let c = Circuit::shared();
    let course = Course::circuit(c, 0);
    let b = course.start_box;
    let centre = [0.5 * (b[0] + b[1]), 0.5 * (b[2] + b[3])];
    let mut d = Drive::new(&course, centre, [0.0, 1.0]);
    d.wait(0.5);
    assert_eq!(d.run.phase, Phase::Ready);
    assert!(d.run.arm(Entrant { name: Some("Anna".into()) }));
    d.go([centre[0], b[3] + 3.0], false); // out of the box, before the line
    assert_eq!(d.run.phase, Phase::Armed);
    d.go([centre[0], 20.0], false);       // over the line (z 10)
    assert_eq!(d.run.phase, Phase::Running);
    assert_eq!(d.events.iter().filter(|e| **e == Event::Started).count(), 1);
}

#[test]
fn the_yard_box_needs_arming() {
    let y = TestYard::shared();
    let course = Course::yard(y, 0);
    let b = course.start_box;
    let x0 = 0.5 * (b[0] + b[1]);
    let mut d = Drive::new(&course, [x0, 69.0], [0.0, 1.0]);
    d.wait(0.5);
    assert_eq!(d.run.phase, Phase::Ready);
    d.go([x0, b[3] + 4.0], false);
    assert_eq!(d.run.phase, Phase::Idle, "left without a start");
    assert!(!d.run.arm(Entrant::default()), "only in the box");
}
```
In `course_run.rs` tests:
```rust
#[test]
fn start_is_asked_only_standing_in_the_box() {
    // Yard: teleport to the box centre, tick and step until Ready: start_pressed == Some(Place::Yard).
    // Rolling (set the car's velocity 3 m/s in the box): None.
    // On the loop mid-lap (phase forced Running): None. In the lot (no run): None.
}
#[test]
fn the_restart_keeps_the_name_and_goes_back_to_the_box() {
    // Yard: Ready, arm(Some("Anna")), phase forced Running, cones_hit = 1;
    // step(.., restart = true): run.phase == Armed, entrant name "Anna", penalties 0,
    // car within 0.5 m of the box centre; runs.last_name == Some("Anna").
}
```
Update `restart_clears_a_run_and_a_teleport_ends_it`: after the restart with no entrant, `phase` is `Idle` (as now). In `course_tests.rs` `enter_both`: the circuit leg drives to the box centre `[mx, -5.0]`, stops 2 s (`Phase::Ready`), calls `course_run::arm(&mut r, Some("Test".into()))`, then follows to `[mx, mz + 8.0]`; the yard leg arms after its `Ready` assertion. The expected result stays `Running` for both.

- [ ] **Step 2: Run to see them fail**

Run: `cargo test --release -p m7-app no_lap_without the_loop_starts the_yard_box start_is_asked the_restart_keeps`
Expected: compile errors (`Entrant`, `arm`, `start_box`, `Phase::Armed`).

- [ ] **Step 3: Implement** as described above. `readout` gains `Phase::Armed` (text in Task 7; for now "go when ready" for the yard and "cross the line to start" for the loop) and the loop's `Phase::Idle` text becomes "stop in the box to start".

- [ ] **Step 4: Run tests**

Run: `cargo test --release -p m7-app courses:: course_run:: circuit:: && cargo test --release -p m7-app every_car_enters_both_places`
Expected: PASS. If a circuit mesh test counts painted triangles, update its count for the four new lines (and say so in the commit message).

- [ ] **Step 5: Commit**

```bash
git add crates/m7-app/src/courses.rs crates/m7-app/src/circuit.rs crates/m7-app/src/circuit_view.rs crates/m7-app/src/course_run.rs crates/m7-app/src/course_tests.rs
git commit -m "runs: a start box on the loop, runs armed from the box, no lap without a start" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 4b: A challenge comes alive at its start (spec addendum, goals 11-13)

Runs after Task 4 (needs `Phase::Armed` and `arm`). Read the spec's addendum first; its three goals are this task's requirements.

**Files:**
- Modify: `crates/m7-app/src/sim.rs` (cones present per place), `crates/m7-app/src/course_run.rs` (arming waits for the fade), `crates/m7-app/src/courses.rs` (if a phase flag is needed), `crates/m7-app/src/world.rs` (cone fade, chequered lines, the start marker), `crates/m7-app/src/test_yard.rs` and `crates/m7-app/src/circuit.rs` (the line positions as data), the minimap module (gold start dots)
- Test: those files' tests modules

**Interfaces:**
- Produces:
  ```rust
  // courses or course_run
  pub const CONE_FADE_S: f64 = 1.0; // design choice
  /// Whether a place's challenge cones are out, and how far they have faded in (0..1).
  pub fn cones_out(runs: &Runs, place: Place) -> Option<f64>;
  ```
- Physics: a cone that is not out is neither stepped nor touched by the car (it does not exist for contact); it becomes touchable when its fade starts (rising from 0.5 m below the ground to its spot; it cannot hurt a car standing in the box because no challenge cone is within the start box). The lot's cones never change. The self-test drives in the lot only: its lines must not change.

- [ ] **Step 1: Failing tests:** `challenge_cones_wait_for_the_run` (yard cones absent while Idle and Ready; arming starts the fade; Armed only after `CONE_FADE_S`; a car driven through a yard cone's spot while Idle feels nothing), `knocked_cones_stay_until_you_leave` (after Done, a knocked cone stays; leaving the yard's bounds fades them out and puts them back), `restart_puts_cones_back_at_once`, `lot_cones_are_always_out`, and a mesh or data test that the yard and loop each have one chequered start line and one chequered finish line (the loop's being the same line).
- [ ] **Step 2: Implement.** Fade: per-cone alpha and a rise; materials alpha-blended only while fading, opaque otherwise (no cost when idle). Start marker: a vertical additive light column (a cylinder or crossed quads, gold, alpha falling with height) over each start box and a small board mesh with "START" (painted texture or the existing label painter), visible while the place's run is Idle or Ready, pulsing in Ready. Chequered lines: squares of 0.5 m in black and white paint across the line's width, replacing the plain line at those spots. Minimap: a gold dot at each start box.
- [ ] **Step 3: Verify:** the tests above, the full m7-app suite, the self-test diffed against the baseline (no line may change), the web build compiles. Render offscreen pictures (1600x900, `M7_SNAPSHOT_AT_FRAME=999999`): the yard's start box from the car, the loop's start, and a frame mid-fade; look at each and fix until right. Report frame cost of the marker and the fade.
- [ ] **Step 4: Commit** `runs: start markers, chequered lines, challenge cones fade in` with the trailer.

### Task 5: "Who's driving?" prompt

**Files:**
- Create: `crates/m7-app/src/name_prompt.rs`
- Modify: `crates/m7-app/src/course_run.rs` (`StartAsk`), `crates/m7-app/src/input.rs`, `crates/m7-app/src/touch_menu.rs`, `crates/m7-app/src/hud.rs`, `crates/m7-app/src/telemetry.rs`, `crates/m7-app/src/main.rs`
- Test: `name_prompt.rs`, `input.rs` tests modules

**Interfaces:**
- Consumes: `course_run::{start_pressed, arm}`, `Runs::last_name` (Task 4); `wheel::WheelInput`, `wheel::Func`.
- Produces:
  ```rust
  // course_run
  #[derive(Resource, Default)] pub struct StartAsk(pub bool);   // set by input (Task 8) and the touch menu
  // name_prompt
  pub const NAME_MAX: usize = 12;
  pub const NO_NAME: &str = "—";
  /// The picker's letters, in order (up steps forward, wrapping).
  pub const LETTERS: &str = " ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-.";
  #[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Pick { Up, Down, Left, Right, Confirm, Keep }
  #[derive(Clone, Debug, PartialEq)] pub struct Picker { chars: Vec<char>, pub cursor: usize }
  impl Picker { pub fn new(name: &str) -> Picker; pub fn apply(&mut self, p: Pick); pub fn text(&self) -> String }
  pub fn clean_name(s: &str) -> Option<String>;
  #[derive(Resource, Default)] pub struct NamePrompt { /* state: Option<PromptState>, paused_by_prompt: bool */ }
  impl NamePrompt {
      pub fn open(&mut self, place: Place, last: Option<String>, flags: &mut UiFlags);
      pub fn is_open(&self) -> bool;
      pub fn pause_is_ours(&self) -> bool;
      pub fn accepts_input(&self) -> bool;          // false on the frame it opened
      pub fn tick(&mut self);                       // one UI frame went by
      pub fn pick(&mut self, p: Pick, flags: &mut UiFlags) -> Option<Option<String>>; // Some(name) when it closes
      pub fn submit(&mut self, typed: &str, flags: &mut UiFlags) -> Option<Option<String>>; // Enter
      pub fn queue(&mut self, picks: impl IntoIterator<Item = Pick>);  // wheel picks from input
  }
  pub fn pad_picks(pad: &Gamepad) -> Vec<Pick>;   // D-pad up/down/left/right, A (South) Confirm, B (East) Keep
  pub fn wheel_picks(wi: &WheelInput, steer_held: &mut i8) -> Vec<Pick>;
  pub fn file() -> std::path::PathBuf;            // paths::dirs().config.join("driver.json")
  pub fn load_last(path: &Path) -> Option<String>;
  pub fn save_last(path: &Path, name: Option<&str>) -> Result<(), String>; // {"name": "Anna"} or {"name": null}
  pub struct NamePromptPlugin { pub persist: bool }
  ```

Behaviour:
- **Opening.** `update_runs` takes `StartAsk` (not while paused or frozen); with `start_pressed(&runs) == Some(place)` it calls `prompt.open(place, runs.last_name.clone(), &mut flags)`. `open` pauses the game as the touch menu does (`paused_by_prompt = !flags.paused; flags.paused = true`); closing restores it. `CourseRunPlugin` loads `runs.last_name` from `name_prompt::file()` when `persist`.
- **Closing.** Confirm (Enter, A, the wheel's start button, OK on the touch grid) arms with `clean_name(text)`; Keep (Esc, B, the touch grid's KEEP) arms with the last name unchanged (`None` shown as `—`). Either way `course_run::arm(&mut runs, name)` and, when `persist`, `save_last(&file(), name)`.
- **Picker.** `Picker::new(name)` holds the name's characters (an empty name: one space), cursor on the last character, so Confirm right away keeps it. Up/Down step the character under the cursor through `LETTERS` (a character not in it counts as its ASCII uppercase, else as the space); the result is uppercase. Right moves on, appending a space at the end while shorter than `NAME_MAX`; Left stops at 0. `text()` trims spaces at both ends.
- **`clean_name`.** Control characters (newlines, tabs) removed, runs of spaces collapsed, trimmed, cut to `NAME_MAX` characters (chars, not bytes); empty → `None`.
- **Wheel.** While the prompt is open `gather_input` polls the wheel and queues `wheel_picks`: shift up → Up, shift down → Down, steering past ±0.5 → Right/Left once (re-armed under ±0.25, `steer_held` keeps the state, a `Local` in `gather_input`), the start-run function (Task 8; `Func::RestartRun` until then) → Confirm. No wheel pick for Keep: Confirm on an unchanged name keeps it.
- **Every key.** `gather_input` returns right after that wheel poll while `prompt.is_open()` (as it does in note mode): no driving, no Esc quit, no pause, no shortcut. The prompt's egui system (`EguiPrimaryContextPass`, `.after(crate::drawer::drawer_ui)`) sets `cap.keyboard = true; cap.pointer = true` while open, so the drawer, telemetry, camera and screenshot keys stay off. The touch menu ignores the Menu button while the prompt is open.
- **UI.** A centred panel (the car is stopped): title "Who's driving?", the place's label, the name. Desktop and web with a keyboard: an egui `TextEdit::singleline` with `char_limit(NAME_MAX)`, focused from the second frame on (the first frame draws the name as a label: see Review Focus 1); Enter submits, Esc keeps. A pad's picks edit the same text (`Picker` rebuilt from the field after typing). Under it one dim line: "Enter or A: OK · Esc or B: keep {last or —} · d-pad: letters". On the touch layer (`TouchMode.enabled`): a grid of buttons A–Z, 0–9, space, ⌫, then KEEP and OK, at least 44 pt each.
- **REPLAY marks.** `hud.rs` and `telemetry.rs` pass `pause_only || prompt.pause_is_ours()` to `replay_tag_shows`.

- [ ] **Step 1: Write the failing tests**

In `name_prompt.rs`:
```rust
#[test] fn picker_starts_on_the_last_name_and_confirm_keeps_it() {
    let p = Picker::new("Anna"); assert_eq!(p.text(), "Anna"); assert_eq!(p.cursor, 3);
}
#[test] fn picker_letters_wrap() {
    let mut p = Picker::new("");
    p.apply(Pick::Up); assert_eq!(p.text(), "A");
    p.apply(Pick::Down); assert_eq!(p.text(), "");
    p.apply(Pick::Down); assert_eq!(p.text(), ".");
    let mut q = Picker::new("an"); q.apply(Pick::Up); assert_eq!(q.text(), "aO");
}
#[test] fn picker_moves_within_twelve() {
    let mut p = Picker::new("ABCDEFGHIJKL");
    p.apply(Pick::Right); p.apply(Pick::Up); assert_eq!(p.text().chars().count(), 12);
    for _ in 0..20 { p.apply(Pick::Left); } assert_eq!(p.cursor, 0);
    let mut q = Picker::new("AB"); q.apply(Pick::Right); q.apply(Pick::Up); assert_eq!(q.text(), "ABA");
}
#[test] fn clean_name_is_one_line_of_at_most_twelve() {
    assert_eq!(clean_name("  Annabelle-Marie  ").as_deref(), Some("Annabelle-Ma"));
    assert_eq!(clean_name("An\nna\tB").as_deref(), Some("AnnaB"));
    assert_eq!(clean_name("a   b").as_deref(), Some("a b"));
    assert_eq!(clean_name("Zoë🙂ééééééééééé").map(|s| s.chars().count()), Some(12));
    assert_eq!(clean_name(" \n "), None);
}
#[test] fn the_prompt_pauses_and_gives_the_pause_back() {
    let mut f = UiFlags { help: false, paused: false, autodrive: false, frozen: false };
    let mut p = NamePrompt::default();
    p.open(Place::Yard, Some("Anna".into()), &mut f);
    assert!(f.paused && p.pause_is_ours());
    p.tick();
    assert_eq!(p.pick(Pick::Confirm, &mut f), Some(Some("Anna".into())));
    assert!(!f.paused && !p.is_open());
    f.paused = true; // a replay was on
    p.open(Place::Yard, None, &mut f);
    p.tick();
    assert_eq!(p.pick(Pick::Keep, &mut f), Some(None));
    assert!(f.paused, "the replay's pause stays");
}
#[test] fn the_prompt_ignores_input_on_its_first_frame() {
    let mut f = UiFlags { help: false, paused: false, autodrive: false, frozen: false };
    let mut p = NamePrompt::default();
    p.open(Place::Circuit, Some("Anna".into()), &mut f);
    assert!(!p.accepts_input());
    assert_eq!(p.pick(Pick::Down, &mut f), None);
    p.tick();
    assert!(p.accepts_input());
    assert_eq!(p.pick(Pick::Confirm, &mut f), Some(Some("Anna".into())), "the D-pad down that opened it changed nothing");
}
#[test] fn enter_submits_the_cleaned_text() {
    // open, tick, submit("  Ben\n") == Some(Some("Ben")); submit("   ") after reopening == Some(None)
}
#[test] fn the_last_name_round_trips() {
    // save_last(tmp, Some("Anna")) then load_last(tmp) == Some("Anna"); save_last(tmp, None) -> None;
    // a missing or unreadable file -> None.
}
#[test] fn wheel_steering_moves_once_per_push() {
    // WheelInput with steer Some(0.6) twice -> [Right] then []; steer 0.1 then -0.7 -> [Left];
    // pressed[Func::ShiftUp.idx()] -> [Up].
}
```
In `input.rs` tests (the test `world()` also inits `StartAsk` and `NamePrompt`):
```rust
#[test]
fn nothing_acts_while_the_name_prompt_is_open() {
    let mut w = world(crate::sim::Sim::new());
    { let mut f = w.resource_mut::<crate::UiFlags>(); f.paused = false; }
    w.resource_scope(|w, mut p: Mut<crate::name_prompt::NamePrompt>| { let mut f = w.resource_mut::<crate::UiFlags>(); p.open(crate::courses::Place::Yard, None, &mut f); });
    let paused = w.resource::<crate::UiFlags>().paused;
    for k in [KeyCode::Escape, KeyCode::KeyP, KeyCode::KeyX, KeyCode::KeyO, KeyCode::KeyH] { press(&mut w, k); }
    assert!(w.resource::<Messages<AppExit>>().is_empty(), "Esc does not quit");
    assert_eq!(w.resource::<crate::UiFlags>().paused, paused);
    assert!(!w.resource::<crate::UiFlags>().help);
    assert_eq!(w.resource::<crate::SimRes>().0.kind, crate::sim::Sim::new().kind, "O did not change the car");
}
```
In `course_run.rs`: `a_start_ask_in_the_box_opens_the_prompt` runs `update_runs` in a bare world with the car Ready in the yard box and `StartAsk(true)`: afterwards `NamePrompt::is_open()` and `UiFlags.paused`; with the car rolling: not open.

- [ ] **Step 2: Run to see them fail**

Run: `cargo test --release -p m7-app name_prompt:: nothing_acts_while a_start_ask_in_the_box`
Expected: compile errors (module missing).

- [ ] **Step 3: Implement** `name_prompt.rs` and the wiring above; register `NamePromptPlugin { persist: !tool_run }` in `main.rs`.

- [ ] **Step 4: Run tests**

Run: `cargo test --release -p m7-app name_prompt:: input:: course_run:: touch_menu:: hud::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/m7-app/src/name_prompt.rs crates/m7-app/src/course_run.rs crates/m7-app/src/input.rs crates/m7-app/src/touch_menu.rs crates/m7-app/src/hud.rs crates/m7-app/src/telemetry.rs crates/m7-app/src/main.rs
git commit -m "runs: who's driving? prompt (keyboard, pad, wheel, touch), the game paused while it is open" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 6: What the results say (pure text and cards)

**Files:**
- Modify: `crates/m7-app/src/results.rs`
- Create: `crates/m7-app/src/laps.rs`; `mod laps;` in `main.rs`
- Test: both files' tests modules

**Interfaces:**
- Consumes: `Counts`, `Penalty`, `Best`, `Finish`, `Place`, `clock_text` (Tasks 2–3).
- Produces:
  ```rust
  // results
  pub fn counts_text(c: Counts) -> String;                 // "cones 2 · gates 1 · over 1", zeros left out, "" when clean
  pub fn penalty_rows(c: Counts) -> Vec<(String, f64)>;    // ("2 cones", 4.0), ("3 gates missed", 30.0), ("1 over the line", 3.0)
  pub fn popup_text(p: Penalty) -> String;                 // "CONE +2 s", "GATE MISSED +10 s", "2 GATES MISSED +20 s", "OVER THE LINE +3 s"
  pub fn signed_s(x: f64) -> String;                       // "−0.6 s" (U+2212), "+0.6 s", one decimal
  pub fn best_body(car: &str, b: &Best, with_car: bool) -> Option<String>; // "1:47.3 · Anna · city car · 17 Dec"; None without a total
  pub fn best_line(label: &str, car: &str, b: &Best) -> Option<String>;    // format!("{label:<10}{body}")
  #[derive(Clone, Debug, PartialEq)]
  pub enum Verdict {
      NoTime { skipped: u32 },
      NewRecord { gain: Option<f64>, old: Option<(String, Best)> },
      NewBest { gain: f64, old: Best },
      FirstTime { new_record: bool },
      Off { by: f64 },
  }
  pub fn verdict(car_before: &Best, record_before: Option<&(String, Best)>, f: &Finish) -> Verdict;
  #[derive(Clone, Copy, Debug, PartialEq)] pub enum Style { Head, Plain, Penalty, Rule, Total, Verdict, Note }
  #[derive(Clone, Copy, Debug, PartialEq)] pub enum Value { Clock(f64), Plus(f64), Gain(f64) }
  #[derive(Clone, Debug, PartialEq)]
  pub struct CardLine { pub left: String, pub value: Option<Value>, pub right: String, pub style: Style, pub badge: Option<&'static str> }
  impl CardLine { pub fn right_at(&self, frac: f64) -> String }   // value counted up to `frac` (0..1), else `right`
  pub fn finish_card(place: Place, car: &str, f: &Finish, v: &Verdict, car_after: &Best, record_after: Option<&(String, Best)>) -> Vec<CardLine>;
  #[derive(Clone, Copy, Debug, PartialEq)]
  pub enum LapTag { None, NoTime { skipped: u32 }, VisitBest { gain: f64 }, CarBest { gain: Option<f64> }, Record { gain: Option<f64> } }
  pub fn lap_tag(v: &Verdict, visit_best_before: Option<f64>, total: f64) -> LapTag;
  pub fn lap_card(n: u32, lap: &crate::laps::Lap, tag: LapTag) -> Vec<CardLine>;
  pub fn summary_card(place: Place, s: &crate::laps::Summary, car: &str, car_best: &Best, record: Option<&(String, Best)>) -> Vec<CardLine>;
  pub const LINE_S: f64 = 0.35;   // pause between card lines [s] (design choice)
  pub const COUNT_S: f64 = 0.3;   // a value's count-up [s] (design choice)
  pub fn reveal(lines: &[CardLine], age: f64) -> Vec<(CardLine, f64)>; // the lines shown at `age`, each with its count-up fraction
  // laps
  #[derive(Clone, Debug, PartialEq)]
  pub struct Lap { pub n: u32, pub driving: f64, pub counts: Counts, pub skipped: u32, pub splits: Vec<Option<f64>> }
  impl Lap { pub fn total(&self) -> f64; pub fn timed(&self) -> bool }
  #[derive(Clone, Debug, PartialEq)]
  pub struct Summary { pub laps: usize, pub best: Option<(u32, f64)>, pub average: Option<f64>, pub counts: Counts }
  #[derive(Clone, Debug, PartialEq)]
  pub struct Session { pub place: Place, pub car: String, pub laps: Vec<Lap> /* summarised: usize */ }
  impl Session {
      pub fn new(place: Place, car: &str) -> Session;
      pub fn push(&mut self, lap: Lap);
      pub fn best(&self) -> Option<&Lap>;                     // timed laps, lowest total; first on a tie
      pub fn gap(&self, now: &[Option<f64>]) -> Option<f64>;  // now − best at the last index where both have a split
      pub fn list(&self) -> Vec<(u32, Option<f64>, bool)>;    // last 8 laps: (n, total if timed, is the visit's best)
      pub fn summary(&self) -> Option<Summary>;               // None with no laps
      pub fn take_summary(&mut self) -> Option<Summary>;      // Some once per batch of new laps
  }
  pub const LAP_LIST: usize = 8;
  ```

Card copy (exact):
- Finish card: `Head` "TEST YARD — FINISHED" / "SCRUB LOOP — FINISHED"; `Plain` "driving time" `Clock(driving)`; one `Penalty` line per kind present (`penalty_rows`, value `Plus(s)`, shown "+30 s"); `Rule`; `Total` "total" `Clock(total)` with `badge: Some("CLEAN RUN")` when `counts.is_clean()`; then the verdict lines; then the foot: `Note` "car best" + `best_body(car, car_after, true)` and `Note` "record" + `best_body(record car, record_after, true)` (each only when it has a time).
- Verdict lines: `NewRecord` → `Verdict` "NEW YARD RECORD!" / "NEW LOOP RECORD!" with `Gain(−gain)` when there was one, then `Note` "was " + old record body (with its car); `NewBest` → "NEW BEST!" `Gain(−gain)`, `Note` "was " + old best body without the car; `FirstTime` → "FIRST TIME SET", plus "NEW YARD RECORD!" / "NEW LOOP RECORD!" when `new_record`; `Off` → `Note` "{signed_s(by)} off the car best"; `NoTime` → `Verdict` "NO TIME: 1 CHALLENGE MISSED" / "NO TIME: 2 CHALLENGES MISSED" (loop: "STATION"/"STATIONS"), and no total.
- `verdict` order: `skipped > 0` → `NoTime`; a record exists and `total < its total` → `NewRecord { gain: Some(old − total), old }`; no record → `FirstTime { new_record: true }`; no car best → `FirstTime { new_record: false }`; `total < car best` → `NewBest`; else `Off { by: total − car best }`.
- Lap card: `Head` "LAP 4" `Clock(total)`; `Note` "driving 0:59.2 · 1 cone +2 s" (`penalty_rows` joined by " · ", "driving 0:59.2" alone when clean); the tag: `Record` "NEW LOOP RECORD", `CarBest` "NEW BEST", `VisitBest` "BEST LAP", each with `Gain(−gain)` when known; `NoTime` "NO TIME: 1 STATION MISSED".
- `lap_tag`: `NoTime` for `Verdict::NoTime`; `Record` for `NewRecord` or `FirstTime { new_record: true }`; `CarBest` for `NewBest` or `FirstTime { new_record: false }`; else `VisitBest { gain: b − total }` when `visit_best_before` is `Some(b)` and `total < b`; else `None` (the first lap of a visit has no tag).
- Summary card: `Head` "SCRUB LOOP — 6 LAPS" ("1 LAP"); `Plain` "best lap" `Clock(t)` and right text " (lap 4)"; `Plain` "average" `Clock(avg)` over timed laps; `penalty_rows(counts)` lines; `Note` car best and record lines.

- [ ] **Step 1: Write the failing tests**

```rust
// results
#[test] fn counts_and_popups() {
    assert_eq!(counts_text(Counts { cones: 2, missed: 1, over: 0 }), "cones 2 · gates 1");
    assert_eq!(counts_text(Counts::default()), "");
    assert_eq!(popup_text(Penalty::Cone), "CONE +2 s");
    assert_eq!(popup_text(Penalty::Missed(1)), "GATE MISSED +10 s");
    assert_eq!(popup_text(Penalty::Missed(2)), "2 GATES MISSED +20 s");
    assert_eq!(popup_text(Penalty::Over), "OVER THE LINE +3 s");
    assert_eq!(signed_s(-0.64), "−0.6 s");
    assert_eq!(signed_s(2.05), "+2.1 s");
}
#[test] fn the_finish_card_adds_up() {
    let f = Finish { driving: 74.3, counts: Counts { cones: 0, missed: 3, over: 1 }, skipped: 0, name: Some("Anna".into()), date: Some("2026-12-17".into()) };
    let after = Best { total: Some(107.3), driving: Some(74.3), counts: Some(f.counts), name: Some("Anna".into()), date: Some("2026-12-17".into()), furthest: 9 };
    let card = finish_card(Place::Yard, "city-car", &f, &Verdict::FirstTime { new_record: true }, &after, Some(&("city-car".into(), after.clone())));
    let text: Vec<(String, String)> = card.iter().map(|l| (l.left.clone(), l.right_at(1.0))).collect();
    assert_eq!(&text[..6], &[
        ("TEST YARD — FINISHED".into(), "".into()),
        ("driving time".into(), "1:14.3".into()),
        ("3 gates missed".into(), "+30 s".into()),
        ("1 over the line".into(), "+3 s".into()),
        ("".into(), "".into()),
        ("total".into(), "1:47.3".into()),
    ]);
    assert_eq!(card[3].style, Style::Penalty);
    assert_eq!(card[4].style, Style::Rule);
    assert_eq!(card[5].badge, None);
    assert!(text.iter().any(|t| t.0 == "FIRST TIME SET"));
    assert!(text.iter().any(|t| t.0 == "NEW YARD RECORD!"));
    assert!(text.iter().any(|t| t.0 == "car best" && t.1 == "1:47.3 · Anna · city car · 17 Dec"));
}
#[test] fn a_clean_run_gets_its_badge() { /* counts clean -> total line badge == Some("CLEAN RUN") and no Penalty lines */ }
#[test] fn verdicts() {
    // record by another car 99.0 (Anna, hatchback-4x4, 2026-12-12), car best 107.3:
    //   total 98.0 -> NewRecord { gain: Some(1.0), old: Some(("hatchback-4x4", ..)) }; card says "NEW YARD RECORD!" "−1.0 s" and "was 1:39.0 · Anna · hatchback 4x4 · 12 Dec"
    //   total 105.0 -> NewBest { gain: 2.3, .. }; card "NEW BEST!" "−2.3 s", "was 1:47.3 · Anna · 17 Dec", then a "record" foot line
    //   total 109.4 -> Off { by: 2.1 } -> line "+2.1 s off the car best"
    //   total 107.3 -> Off { by: 0.0 }
    //   skipped 1 -> NoTime; card has "NO TIME: 1 CHALLENGE MISSED" and no "total" line
    //   no rows at all -> FirstTime { new_record: true }; record exists, no car row, slower -> FirstTime { new_record: false }
}
#[test] fn the_lap_card() {
    // Lap { n: 4, driving: 59.2, counts: Counts { cones: 1, .. }, skipped: 0, .. } with VisitBest { gain: 0.4 }:
    // lines ("LAP 4", "1:01.2"), ("driving 0:59.2 · 1 cone +2 s", ""), ("BEST LAP", "−0.4 s")
}
#[test] fn lap_tags() { /* each lap_tag rule above, including the first lap of a visit -> LapTag::None */ }
#[test] fn the_card_counts_up_line_by_line() {
    // a 6-line card: reveal(&c, 0.0).len() == 1; reveal(&c, LINE_S + 0.01).len() == 2;
    // the "driving time" line at its start + COUNT_S / 2 shows clock_text(74.3 / 2)
    // ("0:37.1"), and "1:14.3" from COUNT_S on.
}
// laps
#[test] fn the_gap_uses_the_last_common_split() {
    let mut s = Session::new(Place::Circuit, "roadster");
    s.push(Lap { n: 1, driving: 40.0, counts: Counts::default(), skipped: 0, splits: vec![Some(10.0), Some(20.0), None, Some(40.0)] });
    assert!((s.gap(&[Some(9.5), Some(20.6)]).unwrap() - 0.6).abs() < 1e-9);
    assert!((s.gap(&[Some(9.5)]).unwrap() + 0.5).abs() < 1e-9);
    assert_eq!(s.gap(&[None]), None);
    assert_eq!(Session::new(Place::Circuit, "roadster").gap(&[Some(1.0)]), None);
}
#[test] fn the_lap_list_keeps_eight_and_stars_the_best() { /* 10 laps -> list() has laps 3..=10; one starred; a no-time lap has None */ }
#[test] fn the_summary_adds_the_visit_up() {
    // laps totals 61.2, 59.0, a no-time lap, 60.0 -> laps 4, best Some((2, 59.0)), average over the 3 timed = 60.07, counts summed;
    // take_summary() Some then None; push another lap -> Some again
}
```

- [ ] **Step 2: Run to see them fail**

Run: `cargo test --release -p m7-app results:: laps::`
Expected: compile errors.

- [ ] **Step 3: Implement** the functions above. `right_at(frac)`: `Clock(v)` → `clock_text(v * frac)`, `Plus(v)` → `format!("+{:.0} s", v * frac)`, `Gain(v)` → `signed_s(v * frac)`. `reveal`: line *i* appears at `i * LINE_S`; its fraction is `((age − i * LINE_S) / COUNT_S).clamp(0, 1)`.

- [ ] **Step 4: Run tests**

Run: `cargo test --release -p m7-app results:: laps::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/m7-app/src/results.rs crates/m7-app/src/laps.rs crates/m7-app/src/main.rs
git commit -m "results: card lines, verdicts, pop-up text, a visit's laps, gap and summary" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 7: The run HUD (readout, pop-ups, cards, lap list, summary)

**Files:**
- Create: `crates/m7-app/src/run_hud.rs`, `crates/m7-app/src/results_demo.rs`
- Modify: `crates/m7-app/src/course_run.rs`, `crates/m7-app/src/hud.rs`, `crates/m7-app/src/cli.rs`, `crates/m7-app/src/main.rs`
- Test: `course_run.rs`, `run_hud.rs`, `cli.rs` tests modules

**Interfaces:**
- Consumes: everything from Tasks 2–6.
- Produces:
  ```rust
  // course_run
  #[derive(Clone, Debug, PartialEq)]
  pub enum HudEvent { Penalty(Penalty), Finish(Vec<CardLine>), Lap(Vec<CardLine>), Summary(Vec<CardLine>) }
  pub struct Runs { /* ... */ pub hud: Vec<HudEvent>, pub session: Option<Session> }   // `note` removed
  /// Standing still this long on the loop with laps done shows the visit's summary [s] (design choice).
  pub const SUMMARY_STILL_S: f64 = 3.0;
  #[derive(Clone, Debug, PartialEq)]
  pub struct Readout {
      pub place: &'static str, pub lap: Option<u32>, pub clock: String, pub gap: Option<f64>,
      pub counts: String, pub state: String, pub car_best: Option<String>, pub record: Option<String>,
  }
  pub fn start_hint(key: Option<&str>, touch: bool) -> String;   // Idle
  pub fn ready_hint(key: Option<&str>, touch: bool) -> String;   // Ready
  pub fn readout(runs: &Runs, car: &str, key: Option<&str>, touch: bool) -> Option<Readout>;
  pub fn take_events(runs: &mut Runs, events: Vec<Event>, car: &str) -> bool; // the run's events → bests, session, HUD queue; whether bests changed
  pub fn note_still(runs: &mut Runs, speed: f64, t: f64);  // the summary after SUMMARY_STILL_S standing still
  pub fn end_visit(runs: &mut Runs);                       // the session ends: its summary if it has new laps
  // run_hud
  pub struct RunHudPlugin;
  pub const POPUP_S: f64 = 1.5;      // a pop-up's life [s] (spec: about 1.5 s)
  pub const POPUP_RISE: f32 = 24.0;  // how far it floats up [pt] (design choice)
  pub const POPUPS_MAX: usize = 3;
  pub const LAP_CARD_S: f64 = 4.0;   // spec: about 4 s
  pub const SUMMARY_S: f64 = 10.0;   // design choice
  pub const CARD_MAX_S: f64 = 20.0;  // the yard's finish card at most [s] (design choice)
  pub fn popup_look(age: f64) -> Option<(f32, f32)>;  // (rise [pt], alpha 0..1); None once gone
  pub fn card_closes(age: f64, speed: f64, revealed: bool) -> bool; // revealed and speed > 1.5 m/s, or age > CARD_MAX_S
  // hud
  #[derive(Component)] pub struct RunSlot;   // empty full-width node where RunPanel was
  // results_demo
  pub enum Demo { Yard, Loop, Prompt }
  pub fn parse(s: &str) -> Option<Demo>;
  pub fn install(app: &mut App, demo: Demo);
  ```

`course_run::step` hands the run's events to `take_events`, calls `note_still` with the car's speed and sim time, and `end_visit` where the run is replaced or restarted. `take_events`: pushes `HudEvent::Penalty` for every `Event::Penalty`; on a yard finish computes the `Verdict` from the rows before noting, notes, and pushes `HudEvent::Finish(finish_card(..))` with the rows after; on a lap computes the verdict the same way, pushes the `Lap` (from the event, `run.last_splits` and the entrant) into `runs.session` (created on the first `Started` of an armed run on the loop, for that car), and pushes `HudEvent::Lap(lap_card(..))` with `lap_tag(&v, visit best before the push, total)`. The session ends (summary pushed if `take_summary` gives one) when the run is replaced by `follow`, on the restart, and on a teleport, reset or car change; standing still for `SUMMARY_STILL_S` with a run on the loop pushes `take_summary` too. The entrant's name goes into `Finish.name`.

`readout`: `place` the place's label; `clock` = `clock_text(run.total())`; `lap` = `Some(run.lap + 1)` on the loop while `Running`; `gap` = `session.gap(&run.splits)` on the loop while `Running`; `counts` = `counts_text(run.counts())`; `state`: `Idle` → `start_hint(key, touch)`, `Ready` → `ready_hint(key, touch)`, `Armed` → "{name or —}: go when ready" (yard) / "{name or —}: cross the line to start" (loop), `Running` → "next: {label}", `Done` → "finished"; `car_best` = `best_line("car best", car, ..)`, `record` = `best_line("record", record car, ..)`. `start_hint(None, false)` = "stop in the box to start"; `start_hint(Some("Y"), false)` = "stop in the box, Y / D-pad down to start"; `start_hint(_, true)` = "stop in the box, then Start the run in the menu". `ready_hint(None, false)` = "press start"; `ready_hint(Some("Y"), false)` = "Y / D-pad down to start"; `ready_hint(_, true)` = "Start the run in the menu". Until Task 8 `run_hud` passes `key: None`.

`run_hud.rs` (egui, `EguiPrimaryContextPass`, `.after(crate::drawer::drawer_ui)`, nothing over a replay as before):
- Readout: an `Area` anchored at the top centre, its top at the `RunSlot` node's top (its `UiGlobalTransform` and `ComputedNode`, physical pixels divided by egui's `pixels_per_point`). Panel fill `hud.rs`'s `PANEL` colour (0.05, 0.06, 0.10, 0.72), rounded 8. Clock line, one line: place, "lap N", the clock in a monospace font, the gap (green `#5ADC6E` ahead, orange `#FFA03C` behind), the counts dimmed. Then the state line, then the two best lines dimmed.
- Pop-ups: under the readout in the same column, newest at the bottom, at most `POPUPS_MAX`, each `popup_look(age)`: rising `POPUP_RISE` over `POPUP_S`, full alpha until 0.9 s, fading to 0 by 1.5 s; orange text.
- Lap card: under the pop-ups, `LAP_CARD_S`, never pausing anything; a new lap card replaces the old.
- Session summary: in the same top column, `SUMMARY_S`, closed early by a start or restart.
- Lap list: an `Area` anchored at the right edge, vertically centred, 16 pt in: "LAPS" then one row per `Session::list()` entry, "  4  1:01.2 ★" for the best ("—" for a no-time lap). If the picture shows the star as a box, use "*".
- Finish card (yard only): an `Area` anchored top centre at 22 % of the screen height, `reveal` line by line with the count-up, gold (`#FFD750`) for `Verdict` lines and the badge, a thin rule for `Rule`; closes by `card_closes`, on the restart or start.
- Timings use `Time<Real>` so the cards count up while the prompt pauses the game; the demo pins every age (`results_demo`).

`--results-demo yard|loop|prompt` (tool runs, for pictures; an `Opt` in `cli::OPTIONS` like `--touch-menu`: group Tools, needs `--screenshot`, example `--car city-car --at yard-park --results-demo yard --screenshot card.png --size 1600x900`): `yard` seeds bests (city car 1:47.3 Anna 17 Dec; hatchback 4x4 1:39.0 Anna 12 Dec), a `Done` yard run and its finish card fully revealed; `loop` seeds a session of five laps under "Anna" with a lap card (lap 4, BEST LAP), a "CONE +2 s" pop-up at age 0.4 s and a gap of −0.6 s; `prompt` opens the name prompt on "ANNA". Nothing is saved (tool runs never persist).

- [ ] **Step 1: Write the failing tests**

```rust
// course_run
#[test] fn the_readout_shows_the_total_and_counts() {
    // a yard run forced Running with t0 0, now 60, cones_hit 2: readout().clock == "1:04.0", counts == "cones 2"
    // forced Done with result (74.3, 33.0): clock == "1:47.3", state == "finished"
    // Armed with Entrant { name: Some("Anna") } in the yard: state == "Anna: go when ready"; with None: "—: go when ready"
    // a bests row for this car and another car: car_best starts "car best  1:47.3 · Anna · city car", record starts "record    1:39.0"
}
#[test] fn a_yard_finish_queues_its_card() {
    let mut r = runs();
    r.courses = courses::courses(0);
    let k = r.courses.iter().position(|c| c.place == Place::Yard).unwrap();
    r.run = Some((k, Run::armed(&r.courses[k], Entrant { name: Some("Anna".into()) })));
    let counts = Counts { cones: 0, missed: 3, over: 1 };
    take_events(&mut r, vec![
        Event::Started,
        Event::Penalty(Penalty::Missed(3)),
        Event::Penalty(Penalty::Over),
        Event::Finished { time: 74.3, penalties: 33.0, skipped: 0, counts },
    ], "city-car");
    assert_eq!(&r.hud[..2], &[HudEvent::Penalty(Penalty::Missed(3)), HudEvent::Penalty(Penalty::Over)]);
    let HudEvent::Finish(lines) = &r.hud[2] else { panic!("{:?}", r.hud) };
    assert_eq!(lines[0].left, "TEST YARD — FINISHED");
    let row = r.bests.get(Place::Yard, "city-car");
    assert_eq!((row.total, row.name.as_deref()), (Some(107.3), Some("Anna")));
}
#[test] fn laps_fill_the_session_and_queue_lap_cards() {
    // The loop's run armed under "Anna"; take_events with [Started], then twice
    // [Finished { time: 60.0 / 58.0, penalties: 0.0, skipped: 0, counts: default }, Started]
    // with run.last_splits set to a full vector before each: session.laps.len() == 2,
    // two HudEvent::Lap; the second's tag line is "NEW BEST" (FirstTime → CarBest on the
    // first, NewBest on the second: the car-best tag outranks BEST LAP).
    // Then run.splits = first lap's splits shifted by −0.5 s at index 0 only:
    // readout(..).gap == Some(-0.5) while Running.
}
#[test] fn the_summary_shows_once_per_new_laps() {
    // A loop session with 2 laps (as above). note_still(&mut r, 0.0, t) at t = 0 and
    // t = SUMMARY_STILL_S + 0.1: one HudEvent::Summary; again at t + 5: none.
    // end_visit(&mut r): none (no new laps). One more lap, end_visit: one Summary.
    // A fresh session with no laps, end_visit: none.
}
// run_hud
#[test] fn popups_rise_and_fade() {
    assert_eq!(popup_look(0.0), Some((0.0, 1.0)));
    let (r, a) = popup_look(1.2).unwrap(); assert!(r > 0.0 && r < POPUP_RISE && a < 1.0 && a > 0.0);
    assert_eq!(popup_look(POPUP_S + 0.01), None);
}
#[test] fn the_finish_card_leaves_when_driven_off() {
    assert!(!card_closes(2.0, 3.0, false));
    assert!(card_closes(5.0, 2.0, true));
    assert!(!card_closes(5.0, 0.5, true));
    assert!(card_closes(CARD_MAX_S + 0.1, 0.0, true));
}
// cli
#[test] fn results_demo_option() { /* "--results-demo yard" accepted, "--results-demo nope" refused with the list, help lists it */ }
```

- [ ] **Step 2: Run to see them fail**

Run: `cargo test --release -p m7-app course_run:: run_hud:: results_demo_option`
Expected: compile errors.

- [ ] **Step 3: Implement** `course_run` changes, `run_hud.rs`, `results_demo.rs`, `RunSlot` in `hud.rs` (the `RunPanel`/`RunText` nodes and `show_run` removed), the CLI option, and the plugin in `main.rs`.

- [ ] **Step 4: Run tests**

Run: `cargo test --release -p m7-app course_run:: run_hud:: cli:: hud::`
Expected: PASS.

- [ ] **Step 5: Look at the pictures**

```sh
cargo build --release -p m7-app --bin 7m
for d in yard loop prompt; do
  M7_SNAPSHOT_AT_FRAME=999999 ./target/release/7m --car city-car --at $([ $d = loop ] && echo circuit || echo yard) \
    --results-demo $d --size 1600x900 --screenshot "$SCRATCH/demo-$d.png"
done
```
Open each picture (Read tool) and check: the readout at the top with `·` and `—` drawn (no boxes), the pop-up and the lap card at the top, the lap list on the right, the finish card upper middle and adding up, the road clear in the loop picture. Fix and repeat until right.

- [ ] **Step 6: Commit**

```bash
git add crates/m7-app/src/run_hud.rs crates/m7-app/src/results_demo.rs crates/m7-app/src/course_run.rs crates/m7-app/src/hud.rs crates/m7-app/src/cli.rs crates/m7-app/src/main.rs
git commit -m "run HUD: total clock, penalty pop-ups, finish card, lap card, lap list, visit summary" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 8: One car's own control and the start button

**Files:**
- Modify: `crates/m7-app/src/keymap.rs`, `crates/m7-app/src/input.rs`, `crates/m7-app/src/wheel.rs`, `crates/m7-app/src/cars/mod.rs`, `crates/m7-app/src/touch.rs`, `crates/m7-app/src/touch_view.rs`, `crates/m7-app/src/touch_menu.rs`, `crates/m7-app/src/help.rs`, `crates/m7-app/src/run_hud.rs`, `crates/m7-app/src/name_prompt.rs`
- Test: those files' tests modules

**Interfaces:**
- Consumes: `StartAsk`, `RestartAsk`, `course_run::start_hint`, `name_prompt::wheel_picks`.
- Produces:
  ```rust
  // keymap: Transfer and Sunroof removed; NACT stays 24. Enum order == Action::ALL order.
  Action::CarControl  // key "car_control", title "car's own control (roof, 4x4 lever)", defaults X, J
  Action::StartRun    // key "start_run", title "start the run (stopped in the start box)", default Y
  Action::RestartRun  // default Cmd-Y (Ctrl-Y off Apple systems); old_defaults: [Y]
  // wheel: NFUNC 12
  Func::StartRun      // key "start_run", label "Start run"; unbound by default
  Func::CarControl    // key "car_control", label "Car's own control"; unbound by default
  // cars
  pub fn has_own_control(kind: CarKind) -> bool;               // has_sunroof || has_transfer
  pub fn own_control_label(kind: CarKind) -> Option<&'static str>; // Some("ROOF") / Some("4x4") / None
  // input
  pub(crate) fn car_control(sim: &mut Sim, persist: bool) -> bool; // the roof if the car has one, else the 4x4 lever; false when neither
  // touch_menu
  MenuItem::StartRun  // "Start the run", shown only when course_run::start_pressed is Some
  pub fn menu_items(kind: CarKind, available: impl Fn(SceneId) -> bool, can_start: bool) -> Vec<MenuItem>;
  ```

Groups: "Drive" lists `CarControl` where `Transfer` was; "Car & scene" lists `StartRun` and `RestartRun` where `Sunroof` and `RestartRun` were. Old saved maps (`controls.json` "keyboard"): with no `"car_control"` entry, its keys are the first binding of `"four_wheel_drive"` then of `"sunroof"` (duplicates dropped, at most 2, the defaults when neither is there); a saved `"restart_run": ["KeyY"]` is the old default and becomes Cmd-Y, leaving Y to `StartRun`. Pad: D-pad down → `StartAsk`; D-pad left → `car_control`; D-pad up → `RestartAsk` (as now). Wheel: `Func::StartRun` → `StartAsk`, `Func::CarControl` → `car_control`; `name_prompt::wheel_picks` uses `Func::StartRun` for Confirm. Touch: the ROOF button shows on `has_own_control` cars, labelled by `own_control_label`, and calls `car_control`; its menu label is "roof open / close" or "4x4 lever in / out" by car. `run_hud` passes `keys.first(Action::StartRun).as_deref()` as `readout`'s `key`. Help card: DRIVE row `Act(CarControl)` "car's own control: roof (city car), 4x4 lever (hatchback 4x4)"; CAR row `Act(StartRun)` "start a timed run (stopped in the start box)", `Act(RestartRun)` "restart the timed run (back to the box, name kept)"; GAMEPAD and IOS_PAD rows: "d-pad down" "start a timed run", "d-pad up" "restart the timed run", "d-pad left" "car's own control (roof, 4x4 lever)"; the WHEEL section names the two new functions if it lists functions.

- [ ] **Step 1: Write the failing tests**

```rust
// keymap
#[test] fn old_saved_keys_carry_over_to_the_merged_control() {
    let m = KeyMap::from_json(&json!({"four_wheel_drive": ["KeyZ"], "sunroof": ["KeyJ"], "restart_run": ["KeyY"]}));
    assert_eq!(m.bound(Action::CarControl).collect::<Vec<_>>(), vec![Bind::key(K::KeyZ), Bind::key(K::KeyJ)]);
    assert_eq!(m.bound(Action::StartRun).collect::<Vec<_>>(), vec![Bind::key(K::KeyY)]);
    assert_eq!(m.bound(Action::RestartRun).collect::<Vec<_>>(), vec![Bind::cmd(K::KeyY)]);
    let d = KeyMap::from_json(&json!({"four_wheel_drive": ["KeyX"], "sunroof": ["KeyJ"]}));
    assert_eq!(d.bound(Action::CarControl).collect::<Vec<_>>(), vec![Bind::key(K::KeyX), Bind::key(K::KeyJ)]);
    let s = KeyMap::from_json(&json!({"four_wheel_drive": ["KeyX"], "sunroof": ["KeyX"]}));
    assert_eq!(s.bound(Action::CarControl).collect::<Vec<_>>(), vec![Bind::key(K::KeyX)]);
    let custom = KeyMap::from_json(&json!({"restart_run": ["KeyZ"]}));
    assert_eq!(custom.bound(Action::RestartRun).collect::<Vec<_>>(), vec![Bind::key(K::KeyZ)]);
}
```
Update `defaults_are_the_approved_layout`: `(Action::CarControl, &[K::KeyX, K::KeyJ])`, `(Action::StartRun, &[K::KeyY])`, and `RestartRun` checked as `[Bind::cmd(K::KeyY)]` beside the back-to-start check.
```rust
// input (rename/adapt the existing roof tests)
#[test] fn x_and_j_work_the_cars_own_control() {
    // (take cars::SUNROOF_TEST_LOCK) hatchback 4x4: X toggles transfer_engaged, J too; city car: X opens the roof, J closes it;
    // roadster: X does nothing (no panic, transfer None, no roof)
}
#[test] fn d_pad_left_and_the_roof_tap_are_the_cars_own_control() { /* as the old dpad_left and roof_tap tests, now also on the hatchback 4x4's lever */ }
#[test] fn y_asks_for_the_start_and_cmd_y_for_the_restart() {
    // press Y -> StartAsk(true), RestartAsk(false); press_cmd(Y) -> RestartAsk(true); neither while paused
}
#[test] fn d_pad_down_asks_for_the_start() { /* gamepad DPadDown just pressed -> StartAsk(true); the 4x4 lever unchanged on the hatchback */ }
// cars
#[test] fn own_control_by_car() {
    // has_own_control: city car, hatchback 4x4 true; roadster, cup hatchback, saloon, bus false;
    // own_control_label: city car "ROOF", hatchback 4x4 "4x4", roadster None
}
// touch: roof_only_on_a_car_with_a_sunroof becomes the_roof_button_on_cars_with_their_own_control (city car and hatchback 4x4 have it, the roadster not)
// touch_menu
#[test] fn start_run_row_only_when_a_start_is_possible() { /* menu_items(.., true) contains StartRun, (.., false) not; picking it closes the menu (Resume) and sets StartAsk */ }
// help: sections_are_complete and rows_follow_the_bindings updated; a test that no help row names Action::Transfer or Action::Sunroof is the compiler's.
```

- [ ] **Step 2: Run to see them fail**

Run: `cargo test --release -p m7-app keymap:: input:: cars:: touch touch_menu:: help::`
Expected: compile errors (`CarControl`, `StartRun`), then failures.

- [ ] **Step 3: Implement** the above.

- [ ] **Step 4: Run tests**

Run: `cargo test --release -p m7-app keymap:: input:: cars:: touch touch_menu:: help:: wheel:: name_prompt::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/m7-app/src/keymap.rs crates/m7-app/src/input.rs crates/m7-app/src/wheel.rs crates/m7-app/src/cars/mod.rs crates/m7-app/src/touch.rs crates/m7-app/src/touch_view.rs crates/m7-app/src/touch_menu.rs crates/m7-app/src/help.rs crates/m7-app/src/run_hud.rs crates/m7-app/src/name_prompt.rs
git commit -m "controls: one key for the car's own control (roof, 4x4 lever); Y and d-pad down start a run" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 9: Docs

**Files:**
- Modify: `docs/manual.md`, `docs/developing.md`, `CHANGELOG.md`
- Check: `crates/m7-mcp/src/main.rs` (it names no keys today; change it only if a tool description mentions the sunroof key, the lever key or the restart key)

- [ ] **Step 1: `docs/manual.md`**
  - "Timed runs": the start box on each place (the loop's on the home straight level with the gate, 12 m before the line), stopping in it, the start button (Y, d-pad down, a wheel's **Start run**, the touch menu's **Start the run**), "Who's driving?" (typing, the letter picker, the touch keyboard, 12 characters, Esc or B keeps the last name), the game paused meanwhile; the yard's clock from leaving the box, the loop's from the line (flying laps), nothing timed without a start; the clock is the total; penalty pop-ups and their costs (2 s, 10 s, 3 s, unchanged); the finish card and its verdicts; the loop's lap card, gap (updated at each station and gate, green ahead, orange behind), lap list and visit summary; restart (d-pad up, Cmd-Y / Ctrl-Y): back to the box, cones up, name kept; knocked cones lie where they land until the next run or lap.
  - Best times: per place and car with name and date; the place's record is the best of its cars; old files show `—` for name and date until beaten.
  - Keys table and the Keyboard tab's names (`"car_control"`, `"start_run"`; old `"four_wheel_drive"` and `"sunroof"` entries carried over); the sunroof and 4x4 lever sections (X or J, d-pad left); the gamepad, wheel and touch sections; the HUD list (the readout's lines); "Where your files live": `driver.json` (the last name) beside `car.json`.
- [ ] **Step 2: `docs/developing.md`**: the `--results-demo yard|loop|prompt` row and the picture commands of Task 10.
- [ ] **Step 3: `CHANGELOG.md` "Unreleased"**: one entry per player-visible change (cones stay, total clock, pop-ups, finish card, start boxes and names, named bests and record, laps, merged control and the new keys with their carry-over).
- [ ] **Step 4: Check the docs build nothing broken**: `grep -n "four_wheel_drive\|sunroof open / closed\|cross the line to start" docs/manual.md` shows only the intended carried-over mentions.
- [ ] **Step 5: Commit**

```bash
git add docs/manual.md docs/developing.md CHANGELOG.md
git commit -m "docs: run results, start boxes, names on bests, laps, the merged control" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 10: Pictures

**Files:**
- Create: `docs/img/run-results.png`, `docs/img/laps.png`
- Replace: `docs/img/help.png`; `docs/img/ipad-help.png` and `docs/img/ipad-touch.png` only if they now look different
- Modify: `README.md`

- [ ] **Step 1: Render**

```sh
cargo build --release -p m7-app --bin 7m
B=./target/release/7m; export M7_SNAPSHOT_AT_FRAME=999999
$B --car city-car --at yard-park --results-demo yard --size 1600x900 --screenshot docs/img/run-results.png
$B --car hatchback-4x4 --at circuit --results-demo loop --size 1600x900 --screenshot docs/img/laps.png
$B --help-overlay --size 1600x900 --screenshot docs/img/help.png
$B --touch --size 2360x1640 --screenshot "$SCRATCH/ipad-touch.png"
```
(Use the exact commands `docs/developing.md` gives for `help.png` and the iPad pictures if they differ from these.)

- [ ] **Step 2: Look at every picture** (Read tool) and compare the iPad ones with the committed ones; replace only what changed.
- [ ] **Step 3: `README.md`**: add `![A Test Yard run's finish card: driving time, penalties, total and the verdict](docs/img/run-results.png)` by the Test Yard picture and `![Laps on the Scrub Loop: the lap card at the top, this visit's laps on the right](docs/img/laps.png)` by the Scrub Loop picture.
- [ ] **Step 4: Commit**

```bash
git add docs/img/run-results.png docs/img/laps.png docs/img/help.png README.md
git commit -m "pictures: the finish card, laps on the loop, the help card's new keys" -m "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"
```

---

### Task 11: Final verification and review

- [ ] **Step 1: The full check list** (with the Global Constraints' environment)

```sh
cargo build --release --workspace 2>&1 | grep -c warning          # 0
cargo test --release --workspace --no-fail-fast                    # all pass, regression.rs untouched
cargo test --release -p m7-app -- --ignored village               # passes
./target/release/7m --selftest > "$SCRATCH/selftest-after.txt" 2>&1; tail -1 "$SCRATCH/selftest-after.txt"   # SELFTEST PASSED
diff "$SCRATCH/selftest-before.txt" "$SCRATCH/selftest-after.txt" # only wall-clock lines differ
cargo build --release --target wasm32-unknown-unknown -p m7-app --bin 7m   # compiles, no warnings
git diff main --stat -- crates/m7-physics                          # empty
```
If `aarch64-apple-ios` is installed: `cargo check --release --target aarch64-apple-ios -p m7-app` with no warnings. Any self-test line other than timings that differs is reported with its cause, not hidden.

- [ ] **Step 2: Frame rate.** The run HUD draws a few dozen lines of egui text. `--bench` opens a visible window, so it is run only if the owner asks; report the frame rate as not measured otherwise.
- [ ] **Step 3: Separate reviewer.** A fresh reviewer reads the whole branch against the spec and this plan (Review Focus first). Fix findings or list them as open, in plain words.
- [ ] **Step 4: Report** what changed, what was checked and how, what is assumed (the design choices flagged in the code: `START_BOX`, `SUMMARY_STILL_S`, `POPUP_S`, `LAP_CARD_S`, `SUMMARY_S`, `CARD_MAX_S`, `LINE_S`, `COUNT_S`), what nobody has tried (a real wheel, a real controller, the iPad, the web build in a browser), and the pictures for the owner to look at. Commit locally; push and PR only with the owner's word.
