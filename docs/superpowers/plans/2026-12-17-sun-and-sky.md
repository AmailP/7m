# Sun and Sky for the Real Day Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The sun stands where it really stands over the scene at the shown time (clock + a time shift from the drawer), and Bevy's atmosphere colours the sky and the light from it, on desktop builds.

**Architecture:** A pure astronomy module (`solar.rs`) gives the sun's direction and the local time; a clock resource (`sky_clock.rs`) holds the time shift and the run's fixed time; a Bevy plugin (`sky.rs`) owns the atmosphere, the sun light, exposure and the fallbacks. The old painted dome, fill light, ambient and fog stay for the browser, iOS and the hole detector.

**Tech Stack:** Rust, Bevy 0.20.1 (`bevy::light::Atmosphere`, `ScatteringMedium`, `AtmosphereEnvironmentMapLight`, `bevy::pbr::AtmosphereSettings`, `bevy::camera::{Hdr, Exposure}`, auto exposure from `bevy_post_process`), egui (drawer).

**Spec:** `docs/superpowers/specs/2026-12-17-sun-and-sky-design.md`. The throwaway spike's diff is in the session scratchpad (`spike.diff`) as a reference for the Bevy wiring only.

## Global Constraints

- No new crate dependencies (time zone and calendar maths written here).
- Desktop only: `sky::enabled()` is false on `wasm32`, on `ios`, and when `M7_HOLE_CHECK > 0`; then today's dome, fill, ambient, fog and clear colour are unchanged.
- The self-test prints the same lines as before (save `7m --selftest` output before Task 1, diff after Task 6). `crates/m7-physics/tests/regression.rs` untouched.
- Tests never read the wall clock: every function takes the time as a Unix time argument.
- Scene place: the road scene's `origin_latlon`; the parking lot uses the tusa-cefalu scene's `origin_latlon` copied into a constant (read it once with `m7_scene::format::Scene::load`, flag the constant with that basis).
- Time zone: Europe/Rome, UTC+1, UTC+2 from the last Sunday of March 01:00 UTC to the last Sunday of October 01:00 UTC (EU rule).
- Time shift: -12 h to +12 h, step 15 min, saved in `sky.json` beside `graphics.json`; tool runs (`--screenshot`, `--shots`, `--bench`, `--selftest`) neither read nor save it.
- Twilight stand-in: the light and sky use the sun's true azimuth and `max(elevation, -6°)`; flagged in code and manual as a stand-in until night lighting.
- Clear colour black, tonemapping `TonyMcMapface`, sun illuminance `light_consts::lux::RAW_SUNLIGHT`, sun colour white (the atmosphere dims and colours it) — from the spike.
- Every assumed value flagged in a comment with its basis; `cargo fmt` only on changed code; build without warnings.

## Review Focus

- **The hole detector** (`M7_HOLE_CHECK=1..3`) must still show magenta below the horizon: the atmosphere would paint over it. Expected: with the detector on, the old sky is used. Test in Task 3.
- **A time shift across midnight or a DST change** (e.g. +12 h at 20:00 on 25 October): the shown local time and date roll over correctly. Test in Task 2.
- **The sun far below the horizon** (shown time 02:00): no light from below the ground, no NaN in the light transform, the scene drivable at twilight level. Test in Task 3.
- **Switching scene** (G cycle, lot to road and back): the place, and so the sun, follow the new scene. Test in Task 3.
- **A `--shots` or notes `.txt` re-render on another day**: the sidecar's command carries `--time`, so the same sun comes back. Test in Task 4.

---

### Task 1: Solar position and local time (`solar.rs`)

**Files:**
- Create: `crates/m7-app/src/solar.rs` (tests in the same file, as the crate does)
- Modify: `crates/m7-app/src/main.rs` (`mod solar;`)

**Interfaces:**
- Produces:
  - `pub struct SunPos { pub elevation_deg: f64, pub azimuth_deg: f64 }` (azimuth from north, clockwise; elevation includes refraction)
  - `pub fn sun_position(unix_s: f64, lat_deg: f64, lon_deg: f64) -> SunPos`
  - `pub fn declination_deg(unix_s: f64) -> f64`
  - `pub fn sun_dir(p: SunPos) -> [f32; 3]` (scene frame X east, Y up, Z south)
  - `pub fn rome_offset_h(unix_s: f64) -> i32` (1 or 2)
  - `pub fn local_hm(unix_s: f64) -> (i64 /*days since 1970*/, u32 /*h*/, u32 /*min*/)` in Rome time
  - `pub fn unix_from_local(y: i64, m: u32, d: u32, h: u32, min: u32) -> f64` (Rome time in, UTC out)
  - `pub fn rise_set(day_unix_midnight_utc: f64, lat: f64, lon: f64) -> (Option<f64>, Option<f64>)` (unix of sunrise/sunset, sun centre at -0.833°; scan by minute then bisect is fine)

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn declination_meeus_example() { // Meeus, Astronomical Algorithms, ex. 25.a: 1992-10-13 0h TD, δ = -7.78507°
    assert!((declination_deg(718_934_400.0) + 7.785).abs() < 0.01);
}
#[test] fn tusa_today() { // NOAA solar calculator equations, 38.01 N 14.24 E, 2026-12-17
    let d = 1_797_465_600.0; // 2026-12-17 00:00 UTC
    let noon = sun_position(d + 11.0 * 3600.0 + 6.0 * 60.0, 38.01, 14.24);
    assert!((noon.elevation_deg - 28.6).abs() < 0.1 && (noon.azimuth_deg - 181.8).abs() < 0.3);
    let (r, s) = rise_set(d, 38.01, 14.24);
    assert!((r.unwrap() - (d + 6.0 * 3600.0 + 14.0 * 60.0)).abs() < 90.0);   // 07:14 local
    assert!((s.unwrap() - (d + 15.0 * 3600.0 + 46.0 * 60.0)).abs() < 90.0);  // 16:46 local
}
#[test] fn summer_solstice_noon_elevation() { // 90 - 38.01 + 23.44 ≈ 75.4 at true noon
    let p = sun_position(unix_from_local(2026, 6, 21, 12, 48), 38.01, 14.24);
    assert!((p.elevation_deg - 75.0).abs() < 0.5);
}
#[test] fn rome_dst_edges() {
    assert_eq!(rome_offset_h(1_774_745_940.0), 1); // 2026-03-29 00:59 UTC
    assert_eq!(rome_offset_h(1_774_746_000.0), 2); // 01:00 UTC
    assert_eq!(rome_offset_h(1_792_889_940.0), 2); // 2026-10-25 00:59 UTC
    assert_eq!(rome_offset_h(1_792_890_000.0), 1); // 01:00 UTC
}
#[test] fn sun_dir_axes() { // +Z is south, +X east
    let d = sun_dir(SunPos { elevation_deg: 0.0, azimuth_deg: 180.0 });
    assert!(d[2] > 0.99 && d[1].abs() < 1e-6);
    let e = sun_dir(SunPos { elevation_deg: 0.0, azimuth_deg: 90.0 });
    assert!(e[0] > 0.99);
}
```

(The Unix constants were checked with `date -u -d`.)

- [ ] **Step 2: Run `cargo test --release -p m7-app solar` — expect compile failure (module missing).**
- [ ] **Step 3: Implement.** NOAA solar calculator equations after Meeus (the spike's `sky_spike.rs` `sun_el_az` is a correct transcription); add refraction with Bennett's formula `R = 1/tan(h + 7.31/(h + 4.4))` arcminutes for `h > -1°` (Meeus 16.4), basis in a comment. Calendar maths with Hinnant's days-from-civil.
- [ ] **Step 4: Run the tests; expect PASS.**
- [ ] **Step 5: Commit** `solar: sun position, Rome time, sunrise and sunset`.

---

### Task 2: The sky clock (`sky_clock.rs`)

**Files:**
- Create: `crates/m7-app/src/sky_clock.rs`
- Modify: `crates/m7-app/src/main.rs` (`mod sky_clock;`, insert the resource at startup from `cli` and the saved file)

**Interfaces:**
- Consumes: `solar::{local_hm, unix_from_local, rome_offset_h}`.
- Produces:
  - `#[derive(Resource)] pub struct SkyClock { pub shift_min: i32, pub fixed: Option<f64>, pub persist: bool }`
  - `impl SkyClock { pub fn shown(&self, now_unix: f64) -> f64; pub fn set_shift(&mut self, min: i32); pub fn load() -> SkyClock; }` — `shown` = `fixed` if set, else `now + shift*60`; `set_shift` clamps to ±720, rounds to 15, saves to `sky.json` (`{"shift_min": N}`) through `crate::store` when `persist`.
  - `pub fn parse_time(v: &str, today_days: i64) -> Result<f64, String>` for `--time`: `HH:MM` (today, Rome time) or `YYYY-MM-DD HH:MM` / `YYYY-MM-DDTHH:MM` (Rome time).
  - `pub fn now_unix() -> f64` (the only wall-clock read; `web_time`/`std::time::SystemTime` as the crate already does elsewhere).

- [ ] **Step 1: Failing tests**

```rust
#[test] fn shift_rounds_and_clamps() { let mut c = SkyClock { shift_min: 0, fixed: None, persist: false };
    c.set_shift(37); assert_eq!(c.shift_min, 30); c.set_shift(-9999); assert_eq!(c.shift_min, -720); }
#[test] fn fixed_time_wins() { let c = SkyClock { shift_min: 120, fixed: Some(5.0), persist: false }; assert_eq!(c.shown(1.0e9), 5.0); }
#[test] fn shift_crosses_midnight_and_dst() { // 2026-10-24 20:00 Rome (+2) shifted +12 h -> 2026-10-25 07:00 Rome (+1)
    let c = SkyClock { shift_min: 720, fixed: None, persist: false };
    let t = c.shown(unix_from_local(2026, 10, 24, 20, 0));
    let (_, h, m) = local_hm(t); assert_eq!((h, m), (7, 0)); }
#[test] fn parse_time_forms() {
    let today = 20_804; // 2026-12-17
    assert_eq!(parse_time("16:46", today).unwrap(), unix_from_local(2026, 12, 17, 16, 46));
    assert_eq!(parse_time("2026-06-21T12:48", today).unwrap(), unix_from_local(2026, 6, 21, 12, 48));
    assert!(parse_time("25:00", today).is_err()); assert!(parse_time("noon", today).is_err()); }
```

(`20_804` checked: 2026-12-17 00:00 UTC / 86400.)

- [ ] **Step 2: Run `cargo test --release -p m7-app sky_clock`; expect FAIL.**
- [ ] **Step 3: Implement** following `quality.rs`'s `load_saved`/`save` pattern for the file (same folder, `crate::paths::dirs().config`).
- [ ] **Step 4: Run; expect PASS.**
- [ ] **Step 5: Commit** `sky clock: time shift saved in sky.json, --time parsing`.

---

### Task 3: The sky plugin (`sky.rs`)

**Files:**
- Create: `crates/m7-app/src/sky.rs`
- Modify: `crates/m7-app/src/world.rs` (dome, fill, ambient, clear colour only when `!sky::enabled()`; sun spawned as today, `sky.rs` moves it), `crates/m7-app/src/camera.rs` (atmosphere components on `MainCamera` when enabled; `DistanceFog` only when not), `crates/m7-app/src/main.rs` (add `SkyPlugin`).

**Interfaces:**
- Consumes: `SkyClock`, `solar::*`, `crate::SimRes` (road scene `origin_latlon`), `world::SkyFill`.
- Produces:
  - `pub fn enabled() -> bool`
  - `#[derive(Resource)] pub struct Place { pub lat: f64, pub lon: f64 }` updated when `sim.scene_gen` changes
  - `pub const LOT_PLACE: [f64; 2]` (tusa-cefalu origin, see Global Constraints)
  - `pub fn lit_sun(p: SunPos) -> SunPos` (elevation floored at -6°)
  - system `update_sun` (Update, after `Stage::View`): sets the sun's `Transform` to look along `-sun_dir(lit_sun(..))` every frame.

- [ ] **Step 1: Failing tests**

```rust
#[test] fn floor_keeps_azimuth() { let p = lit_sun(SunPos { elevation_deg: -40.0, azimuth_deg: 10.0 });
    assert_eq!(p.elevation_deg, -6.0); assert_eq!(p.azimuth_deg, 10.0); }
#[test] fn hole_check_disables_the_atmosphere() { // with M7_HOLE_CHECK set, enabled() is false
    // enabled_for(hole: u8, wasm: bool, ios: bool) -> bool is the testable core of enabled()
    assert!(!enabled_for(1, false, false)); assert!(enabled_for(0, false, false)); assert!(!enabled_for(0, true, false)); }
#[test] fn sun_follows_the_clock_and_the_scene() { /* World with SkyClock{fixed: Some(noon 2026-12-17)}, Place = LOT_PLACE, one
    DirectionalLight without SkyFill; run update_sun; the light's forward is -sun_dir(..) within 1e-4; set fixed to 02:00 -> forward.y
    is sin(6°) within 1e-4 and finite; change Place to (45.0, 7.0) -> direction changes. */ }
```

- [ ] **Step 2: Run `cargo test --release -p m7-app sky`; expect FAIL.**
- [ ] **Step 3: Implement.** On enabled: spawn `Atmosphere::earth(media.add(ScatteringMedium::default()))`; on `MainCamera` insert `Hdr`, `AtmosphereSettings::default()`, `AtmosphereEnvironmentMapLight::default()`, `Tonemapping::TonyMcMapface`, and auto exposure with its EV range set to cover the spike's hand-picked values (EV100 9.5 at dusk to 14 at noon; flag the range as matched to the spike, metering as a camera does); no `DistanceFog`; `ClearColor(Color::BLACK)`; `GlobalAmbientLight` brightness 0; no `SkyDome`, no `SkyFill`; sun `illuminance = RAW_SUNLIGHT`, colour white. Check `quality.rs`'s shadow handling still finds the sun, and the cascades at sun elevation 3° (look at the shadows in Task 6's pictures).
- [ ] **Step 4: Run tests; expect PASS. Then render one picture to check the wiring:**
  `M7_SNAPSHOT_AT_FRAME=999999 ./target/release/7m --screenshot /tmp/x.png --scene tusa-cefalu --at 9000 --camera chase --time 12:06` (after Task 4; before it, use a `SkyClock` fixed in code locally and do not commit that). Expected: blue sky, as the spike's noon picture.
- [ ] **Step 5: Commit** `sky: Bevy's atmosphere and the sun at the shown time (desktop)`.

---

### Task 4: `--time` and the screenshot sidecar

**Files:**
- Modify: `crates/m7-app/src/cli.rs` (a `--time` `Opt` in the window/graphics group; `check` uses `sky_clock::parse_time`), `crates/m7-app/src/main.rs` (sets `SkyClock.fixed`; tool runs: `persist: false`, `shift_min: 0`), `crates/m7-app/src/snapshot.rs` (sidecar line and `--time` in `command()`).

**Interfaces:**
- Consumes: `sky_clock::parse_time`, `SkyClock`, `solar::local_hm`.
- Produces: sidecar key `sky time` with value `YYYY-MM-DD HH:MM` (Rome); `command()` appends `--time YYYY-MM-DDTHH:MM`.

- [ ] **Step 1: Failing tests** — in `cli.rs` tests: `wrong(&["--time", "25:00"])` contains `"--time"` and `"HH:MM"`; `--time 16:46` accepted. In `snapshot.rs` tests: a record with shown time `unix_from_local(2026,12,17,16,46)` gives a sidecar containing `sky time: 2026-12-17 16:46` and a `command()` containing `--time 2026-12-17T16:46`.
- [ ] **Step 2: Run; expect FAIL.**
- [ ] **Step 3: Implement** the `Opt` (about: "The sky's date and time this run, Rome time: HH:MM today or YYYY-MM-DDTHH:MM. Not saved."; default: "the clock plus the drawer's time shift; tool runs: the clock"; example `--time 16:46`).
- [ ] **Step 4: Run; expect PASS. `7m --help` shows the entry.**
- [ ] **Step 5: Commit** `--time: the sky's time for a run, kept in screenshot sidecars`.

---

### Task 5: Time shift in the drawer

**Files:**
- Modify: `crates/m7-app/src/drawer.rs` (a `sky_row` after `graphics_row` in the Setups tab; the drawer system gets `ResMut<SkyClock>` and `Res<Place>`)

**Interfaces:**
- Consumes: `SkyClock::set_shift`, `solar::{local_hm, rise_set}`, `sky::Place`.
- Produces: `pub fn sky_text(shown: f64, real: f64, place: &Place) -> String` — e.g. `"shown 16:46 (real 14:46) · sunrise 07:14 · sunset 16:46"`.

- [ ] **Step 1: Failing test** `sky_text(unix_from_local(2026,12,17,16,46), unix_from_local(2026,12,17,14,46), &Place{lat:38.01, lon:14.24})` equals the string above.
- [ ] **Step 2: Run; FAIL. Step 3: Implement** the row: label "Time of day" (DIM like the graphics row), a slider over -12..=12 h with 0.25 steps showing the shift as `+2:00 h`, a "now" button that sets 0, and `sky_text` below; hidden when `!sky::enabled()`.
- [ ] **Step 4: Run; PASS. Step 5: Commit** `drawer: time of day shift with sunrise and sunset`.

---

### Task 6: Docs, pictures and the full check

**Files:**
- Modify: `docs/manual.md` (time of day: where the shift lives, its range and step, saved; the sky follows the real day at Tusa; the twilight stand-in after dusk), `docs/developing.md` (`--time`, `sky.json`), `docs/design.md` (the sun algorithm and its accuracy, the atmosphere, exposure, the twilight floor, what browser/iOS/hole detector keep), `CHANGELOG.md` "Unreleased", `README.md` (pictures), `docs/img/` (new `tusa.png`, plus `tusa-sunset.png`).
- `help.rs` unchanged (no key added).

- [ ] **Step 1:** Render at 1600x900 from the built game, km 9 chase view, `--time` 12:06, 15:45, 16:46, 17:10 on 2026-12-17; look at each; replace `docs/img/tusa.png` with the noon one if it reads well, add the sunset one to the README.
- [ ] **Step 2:** Run the full set from AGENTS.md "Running and checking" (build no warnings, tests, ignored village test, `--selftest` diffed against the saved output, the wasm build). Expected: all pass, self-test identical apart from wall-clock times.
- [ ] **Step 3:** Ask the owner to run `7m --bench` on their machine on the Tusa road at the low and medium presets; record the fps in the report (no claim of 60 fps until then).
- [ ] **Step 4: Commit** `docs: time of day, the sky and its pictures`.
