# iPad touch controls, controllers and a touch menu: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Drive 7m on the iPad with nothing attached (multi-touch steering, pedals, buttons,
a touch menu, a touch help picture) or with a paired controller, while the PC game stays
exactly as it is.

**Architecture:** A pure module (`touch.rs`) turns touch events and a layout computed from the
screen size and safe insets into a per-frame `TouchFrame`, which `gather_input` merges into
`RawInput` after the gamepad block. Bevy-side code (`touch_view.rs`) reads `TouchInput`,
draws the overlay in bevy_ui and fits the HUD; the menu, replay bar and help picture are egui
(`touch_menu.rs`). The iOS controller is polled through GameController and fed into Bevy's
own gamepad messages (`ios_pad.rs`), so the existing gamepad block in `gather_input` handles
it unchanged. Everything is switched on only on iOS or with `--touch`.

**Tech Stack:** Rust, Bevy 0.20.1 (bevy_ui, bevy_input touch and gamepad messages),
bevy_egui 0.43 (egui 0.36), winit 0.30.13, objc2 0.6 / objc2-game-controller 0.3 (iOS only).

**Spec:** `docs/superpowers/specs/2026-12-16-ipad-touch-design.md`

## Global Constraints

- PC unchanged: no change to the PC game's look, controls, drawer, help card or self-test
  output; `crates/m7-physics/tests/regression.rs` is never re-recorded; `7m --selftest`
  prints the same lines as the baseline saved before Task 1, apart from wall-clock times.
- The touch layer is active only when `cfg!(target_os = "ios")` or `--touch` is given.
  Everywhere else `TouchMode.enabled == false`, no touch system runs, `UiScale` stays 1.0.
- Touch uses the existing shaping laws: steering through the stick law (`analog_steer`,
  `stick_travel`), pedals through the analog pedal path (`analog_pedals`); linear mapping,
  no progressive curve, flick steering off while touch steers. No new fudge factors.
- Steering and a pedal must work at the same time (multi-touch).
- Touch targets at least 44 pt (Apple's guideline).
- iPad Air 11-inch M4: 1180x820 pt, scale 2, landscape only.
- When the menu, the help picture or the replay bar is open, touches on it must not drive.
- One new dependency only: `objc2-game-controller` (with `objc2` 0.6 and
  `objc2-foundation` 0.3, both already in `Cargo.lock`), iOS-only.
- Every figure in code carries its basis (estimate, Apple guideline, measured); estimates
  are flagged.
- 60 fps floor on the iPad Air M4; report the measured frame rate.
- Docs with the code: `docs/manual.md`, `docs/developing.md`, `crates/m7-app/src/help.rs`,
  `README.md` pictures in `docs/img/`, `CHANGELOG.md` "Unreleased".
- `cargo fmt` only on code you changed; LF line endings; no warnings.
- Commit locally only. Never push, open a pull request, tag or upload.
- Tests and tool runs never touch the owner's settings: `export M7_HOME=$CHECK/home`,
  `export M7_SCENES=$PWD/assets/scenes`, with `CHECK=${TMPDIR:-/tmp}/m7-ipad-check`.
  Offscreen runs set `M7_SNAPSHOT_AT_FRAME=999999`.

## Review Focus

1. **A finger lost by the system** (Control Center swipe, a call, app to background: iOS
   sends `Canceled` or nothing at all). Expected: that control releases at once (no stuck
   throttle); on focus loss every control releases. Tests in Task 1
   (`cancel_releases_like_end`, `clear_releases_everything`) and the focus hook in Task 2.
2. **The menu or help opens while a finger holds the throttle** (second finger on Menu,
   controller Menu button). Expected: throttle drops to 0 and stays 0 after the menu closes until
   that finger lifts. Test in Task 1 (`gate_change_drops_held_controls`).
3. **Screen size changes while fingers are down** (rotation between the two landscapes,
   Stage Manager / split view). Expected: held fingers keep their control and the steering
   anchor; new touches hit the new layout. Test in Task 1
   (`layout_change_keeps_held_fingers`).
4. **Touch and controller both in use** (pad connected, player touches the screen).
   Expected: touch steering wins only while a finger is on the steering area; pedals only
   while a finger is on a pedal; otherwise the pad's values stand. Test in Task 1
   (`touch_overrides_pad_only_while_held`).
5. **A touch in the gap between controls** (between brake and throttle, between corner
   buttons). Expected: nothing happens, and sliding later into a control does not take it.
   Test in Task 1 (`touch_in_gap_takes_nothing`).

---

## File Structure

- Create `crates/m7-app/src/touch.rs`: pure. Layout constants, `layout()`, hit testing,
  `TouchControls` finger tracking, `TouchFrame`, `apply_to_raw`, `gate`, `next_visible`,
  `hud_scale`, `hud_place`. Unit tests.
- Create `crates/m7-app/src/touch_view.rs`: Bevy. `TouchPlugin`, `TouchMode`,
  `TouchFrameRes`, reading `TouchInput`, safe insets, overlay nodes, show/hide, HUD fit.
- Create `crates/m7-app/src/touch_menu.rs`: egui. `TouchMenu`, menu items and actions,
  replay transport bar, touch help picture, `touch.json` first-start flag. Unit tests for
  the non-visual parts.
- Create `crates/m7-app/src/ios_pad.rs`: pure `PadState` diff to Bevy gamepad changes
  (tested on macOS) plus a `#[cfg(target_os = "ios")]` GameController poller.
- Modify `crates/m7-app/src/input.rs`: merge `TouchFrameRes`; shared `choose_car`,
  `choose_scene`, `back_to_start` used by the O, G and Backspace paths and by the menu.
- Modify `crates/m7-app/src/hud.rs`: `HudRoot` marker on the four root nodes.
- Modify `crates/m7-app/src/telemetry.rs`: `Rewind::enter(touch)`, `Act`/`apply` made
  `pub(crate)`, no plot panel on touch.
- Modify `crates/m7-app/src/drawer.rs`, `help.rs`, `camera.rs`, `main.rs`, `Cargo.toml`.
- Docs: `docs/manual.md`, `docs/developing.md`, `README.md`, `CHANGELOG.md`, `docs/img/ipad-*.png`.

---

### Task 1: Touch core and the RawInput merge

**Files:**
- Create: `crates/m7-app/src/touch.rs` (tests in its `#[cfg(test)] mod tests`)
- Create: `crates/m7-app/src/touch_view.rs` (plugin skeleton: resources, `TouchInput` reader)
- Modify: `crates/m7-app/src/input.rs` (`gather_input` merge), `crates/m7-app/src/main.rs`
  (`mod touch; mod touch_view;`, `--touch`, plugin)

**Interfaces:**
- Consumes: `crate::shaping::RawInput` (f64 fields `steer`, `throttle`, `brake`,
  `handbrake`; bools `analog_steer`, `analog_pedals`, `direct_steer`, `direct_pedals`;
  `stick_travel: Option<f64>`).
- Produces (all in `touch.rs`, positions in logical points, origin top-left, y down,
  rectangles are `bevy::math::Rect`):
  - Constants: `STEER_FULL_PT: f32 = 110.0`, `PEDAL_W: f32 = 96.0`, `PEDAL_H: f32 = 250.0`,
    `PEDAL_GAP: f32 = 12.0`, `EDGE: f32 = 16.0`, `SHIFT_H: f32 = 72.0`,
    `HANDBRAKE_H: f32 = 56.0`, `CORNER_BTN: f32 = 56.0`, `CORNER_GAP: f32 = 8.0`,
    `CORNER_MARGIN: f32 = 12.0`, `MIN_TARGET: f32 = 44.0`,
    `IPAD_LANDSCAPE_INSETS: Insets = Insets { top: 0.0, bottom: 20.0, left: 0.0, right: 0.0 }`.
  - `pub struct Insets { pub top: f32, pub bottom: f32, pub left: f32, pub right: f32 }` (Copy, Default, PartialEq, Debug)
  - `pub enum Button { Menu, Help, Camera, Reset, Pause }`
  - `pub enum Control { Steer, Throttle, Brake, ShiftUp, ShiftDown, Handbrake, Button(Button) }`
  - `pub struct TouchLayout { pub screen: Vec2, pub steer: Rect, pub throttle: Rect, pub brake: Rect, pub shift_up: Rect, pub shift_down: Rect, pub handbrake: Rect, pub buttons: [(Button, Rect); 5] }`
  - `pub fn layout(screen: Vec2, insets: Insets) -> TouchLayout`
  - `impl TouchLayout { pub fn hit(&self, p: Vec2) -> Option<Control> }`
  - `pub enum Phase { Start, Move, End }` (Bevy's `Canceled` maps to `End`)
  - `pub enum Gate { Drive, ButtonsOnly, Off }`
  - `pub fn gate(menu_open: bool, help: bool, paused: bool) -> Gate`
  - `pub struct TouchControls` with `pub fn event(&mut self, id: u64, phase: Phase, pos: Vec2, layout: &TouchLayout, gate: Gate)`, `pub fn set_gate(&mut self, gate: Gate)`, `pub fn clear(&mut self)`, `pub fn held(&self, c: Control) -> bool`, `pub fn frame(&mut self, layout: &TouchLayout) -> TouchFrame` (returns and clears the tap edges)
  - `pub struct TouchFrame { pub steer: Option<f64>, pub steer_points: Option<(Vec2, Vec2)>, pub throttle: Option<f64>, pub brake: Option<f64>, pub handbrake: bool, pub shift_up: bool, pub shift_down: bool, pub menu: bool, pub help: bool, pub camera: bool, pub reset: bool, pub pause: bool }` (Default, Clone, Copy, PartialEq, Debug)
  - `pub fn apply_to_raw(f: &TouchFrame, r: &mut RawInput, keys_steer: bool, keys_pedals: bool) -> bool` (returns true when touch steered this frame)
  - `pub fn next_visible(visible: bool, touched: bool, other_input: bool) -> bool`
  - In `touch_view.rs`: `#[derive(Resource)] pub struct TouchMode { pub enabled: bool, pub visible: bool, pub insets: Insets, pub layout: TouchLayout, pub scale: f32 }`, `#[derive(Resource, Default)] pub struct TouchFrameRes(pub TouchFrame)`, `pub struct TouchPlugin { pub forced: bool }`, system `pub fn track_touches` (in `Stage::Input`, before `gather_input`).

Layout (decided; every figure is an estimate for a thumb on an 11-inch screen, flagged as
such in the code, except `MIN_TARGET` = Apple's 44 pt guideline and the insets, below):
- Throttle at the right: `x = W - insets.right - EDGE - PEDAL_W`, bottom at
  `H - insets.bottom - EDGE`, height `PEDAL_H`. Brake inboard of it, `PEDAL_GAP` apart.
- Above the pedals, `PEDAL_GAP` up: shift up over the throttle, shift down over the brake,
  each `PEDAL_W x SHIFT_H`. Above those, `PEDAL_GAP` up: handbrake spanning both columns,
  height `HANDBRAKE_H`.
- Top-left from `insets.left + CORNER_MARGIN`: Menu, Help. Top-right ending at
  `W - insets.right - CORNER_MARGIN`: Camera, Reset, Pause. `CORNER_BTN` square,
  `CORNER_GAP` apart, top at `insets.top + CORNER_MARGIN`.
- Steering: `x` from `insets.left` to `W / 2`, `y` from below the corner buttons
  (`insets.top + CORNER_MARGIN + CORNER_BTN + CORNER_GAP`) to `H - insets.bottom`.
- `hit` priority: corner buttons, then pedals / shift / handbrake, then steering.
- `IPAD_LANDSCAPE_INSETS` basis: status bar hidden (`UIStatusBarHidden` in
  `scripts/package-ios.sh`), 20 pt home-indicator inset of iPads without a home button in
  landscape; an estimate used only off-device (`--touch`); the device reads its own.

Tracking rules (decided):
- A finger takes the control under its touch-down point and keeps it until it lifts, wherever
  it slides; a finger that lands on nothing takes nothing.
- Steering: `steer = clamp((x - x_down) / STEER_FULL_PT, -1, 1)`; when several fingers own
  steering, the newest one counts (an older one takes over again if the newest lifts).
- Pedals: `travel = clamp((rect.max.y - y) / rect.height(), 0, 1)`: 0 at the bottom, 1 at the
  top, clamped once the finger is off the pedal. Newest finger on a pedal counts.
- Shift up/down and corner buttons fire once on `Start` (edge); handbrake is held.
- `gate`: `menu_open || help` gives `Off`; `paused` gives `ButtonsOnly`; else `Drive`.
  Under `ButtonsOnly` only corner buttons can be taken; under `Off` nothing. `set_gate` to a
  stricter gate strips the forbidden control from held fingers; they take nothing new until
  they lift.

- [ ] **Step 1: Save the baseline before any change**

```bash
CHECK=${TMPDIR:-/tmp}/m7-ipad-check; mkdir -p $CHECK/home
export M7_HOME=$CHECK/home M7_SCENES=$PWD/assets/scenes
cargo build --release --workspace
./target/release/7m --selftest > $CHECK/selftest-before.txt
tail -1 $CHECK/selftest-before.txt
```
Expected: `SELFTEST PASSED`.

- [ ] **Step 2: Write the failing tests in `touch.rs`**

```rust
const IPAD: Vec2 = Vec2::new(1180.0, 820.0);
const WIDE: Vec2 = Vec2::new(1280.0, 720.0); // 16:9

#[test] fn layout_fits_and_targets_are_big_enough() {
    for (s, i) in [(IPAD, IPAD_LANDSCAPE_INSETS), (WIDE, Insets::default())] {
        let l = layout(s, i);
        let all = [l.throttle, l.brake, l.shift_up, l.shift_down, l.handbrake]
            .into_iter().chain(l.buttons.iter().map(|b| b.1));
        for r in all {
            assert!(r.width() >= MIN_TARGET && r.height() >= MIN_TARGET);
            assert!(r.min.x >= i.left && r.max.x <= s.x - i.right);
            assert!(r.min.y >= i.top && r.max.y <= s.y - i.bottom);
        }
        // nothing overlaps (steering excluded: it is the open left half)
        // brake inboard of throttle, both PEDAL_H tall, shift buttons above the pedals
        assert!(l.brake.max.x <= l.throttle.min.x);
        assert_eq!(l.throttle.height(), PEDAL_H);
        assert!(l.shift_up.max.y <= l.throttle.min.y && l.handbrake.max.y <= l.shift_up.min.y);
        assert!(l.steer.max.x <= s.x / 2.0 + 0.01 && l.steer.max.x < l.brake.min.x);
    }
}
#[test] fn hit_finds_each_control() // centre of every rect hits its own Control
#[test] fn steer_is_linear_from_touch_down() {
    // Start at (300,500), move to (355,500): steer == Some(0.5); to (190,500): Some(-1.0) (clamped)
}
#[test] fn steer_and_pedal_together() {
    // finger 1 on steering moved +55, finger 2 on throttle at 3/4 height
    // frame: steer == Some(0.5), throttle == Some(0.75) (±1e-6), brake == None
}
#[test] fn slide_off_pedal_keeps_control() {
    // finger starts on throttle, moves far left above it: still throttle, travel clamped to 1.0;
    // moves below the screen bottom: 0.0
}
#[test] fn release_returns_none() // End: steer None, throttle None, handbrake false
#[test] fn cancel_releases_like_end() // Phase::End from a Canceled touch: same as release
#[test] fn clear_releases_everything()
#[test] fn newest_finger_steers()
    // two fingers in steering: second counts from its own anchor; it lifts → first counts again
#[test] fn buttons_fire_once() {
    // Start on shift_up: frame().shift_up == true, next frame() == false while still held;
    // Start on Menu: frame().menu == true once; handbrake held → handbrake true each frame
}
#[test] fn touch_in_gap_takes_nothing() {
    // Start between brake and throttle (x = brake.max.x + PEDAL_GAP/2), move onto throttle:
    // throttle == None
}
#[test] fn gate_change_drops_held_controls() {
    // throttle held at 0.8; set_gate(Off): frame().throttle == None;
    // set_gate(Drive), finger still down and moving: throttle stays None until End,
    // a new finger on throttle works
}
#[test] fn buttons_only_gate() // under ButtonsOnly a Start on throttle takes nothing, on Pause fires pause
#[test] fn layout_change_keeps_held_fingers() {
    // steer held at +55 with layout(IPAD); frame(&layout(WIDE)) still Some(0.5);
    // throttle finger keeps throttle and measures travel on the new throttle rect
}
#[test] fn gate_rules() {
    assert_eq!(gate(true, false, false), Gate::Off);
    assert_eq!(gate(false, true, true), Gate::Off);
    assert_eq!(gate(false, false, true), Gate::ButtonsOnly);
    assert_eq!(gate(false, false, false), Gate::Drive);
}
#[test] fn apply_to_raw_maps_linearly() {
    let f = TouchFrame { steer: Some(0.5), throttle: Some(0.6), handbrake: true, ..default() };
    let mut r = RawInput::default();
    assert!(apply_to_raw(&f, &mut r, false, false));
    assert_eq!((r.steer, r.stick_travel, r.analog_steer), (0.5, Some(0.5), true));
    assert_eq!((r.throttle, r.brake, r.analog_pedals, r.handbrake), (0.6, 0.0, true, 1.0));
    assert!(!r.direct_steer && !r.direct_pedals);
}
#[test] fn keys_win_over_touch() // keys_steer / keys_pedals true: r keeps the key values
#[test] fn touch_overrides_pad_only_while_held() {
    // r pre-filled as the pad block leaves it (steer 0.3 analog, throttle 0.2 analog);
    // empty TouchFrame: r unchanged and returns false; steer Some(-0.4): only steer changes
}
#[test] fn visibility_rules() {
    assert!(next_visible(false, true, true));   // a touch wins
    assert!(!next_visible(true, false, true));  // key / button / stick hides
    assert!(next_visible(true, false, false));
}
```

- [ ] **Step 3: Run them to see them fail**

Run: `cargo test --release -p m7-app touch::`
Expected: FAIL (module and functions not defined).

- [ ] **Step 4: Implement `touch.rs`** to the interfaces and rules above. `TouchControls`
  keeps `Vec<Finger { id, control: Option<Control>, down: Vec2, at: Vec2 }>` in touch-down
  order; "newest counts" is the last finger owning the control.

- [ ] **Step 5: Run them to see them pass**

Run: `cargo test --release -p m7-app touch::`
Expected: PASS, all tests above.

- [ ] **Step 6: Wire it in**
  - `main.rs`: `mod touch; mod touch_view;`; parse `--touch` (bool); add
    `touch_view::TouchPlugin { forced: args.iter().any(|a| a == "--touch") }`; add `--touch`
    to the usage text.
  - `TouchPlugin::build`: always inserts `TouchMode { enabled: cfg!(target_os = "ios") || forced, visible: enabled, insets: IPAD_LANDSCAPE_INSETS (non-iOS), layout: layout(Vec2::new(1180.0, 820.0), ..), scale: 1.0 }` and `TouchFrameRes::default()`; registers systems only when `enabled`. Overlay starts visible on the touch layer (the iPad's default input; see manual).
  - `track_touches(MessageReader<TouchInput>, ResMut<TouchState>, ResMut<TouchFrameRes>, Res<TouchMode>, Res<UiFlags>)`: computes `gate(false, flags.help, flags.paused)` (Task 4 adds the menu), calls `set_gate`, feeds every message (`TouchPhase::Canceled` → `Phase::End`, `id` as u64, `position` in logical px = pt), then `TouchFrameRes(frame(&layout))`. Reads `TouchInput` messages rather than `Touches` so a start and end in one frame are both seen.
  - `gather_input`: add parameter `touch: Res<crate::touch_view::TouchFrameRes>` (the 16th, Bevy's limit). After the gamepad block: `let touch_steer = crate::touch::apply_to_raw(&touch.0, &mut r, key_left || key_right, key_thr || key_brk);` Set `sim.0.shaper.flick = wheel.settings.flick_steer && !touch_steer` (moved below the merge; same value whenever touch is idle). OR the edges: `up |= touch.0.shift_up; down |= touch.0.shift_down; reset |= touch.0.reset; cam_next |= touch.0.camera; help |= touch.0.help;` and pause: `if just(Action::Pause) || touch.0.pause`. When touch steered or pressed a pedal, `active = "touch"`.

- [ ] **Step 7: Check the PC path is untouched**

```bash
cargo build --release --workspace 2>&1 | grep -c warning   # 0
cargo test --release -p m7-app input::
./target/release/7m --selftest > $CHECK/selftest-t1.txt; diff $CHECK/selftest-before.txt $CHECK/selftest-t1.txt
```
Expected: no warnings; input tests pass; diff shows only wall-clock time figures.

- [ ] **Step 8: Commit**

```bash
git add crates/m7-app/src/touch.rs crates/m7-app/src/touch_view.rs crates/m7-app/src/input.rs crates/m7-app/src/main.rs
git commit -m "Touch input core: layout, multi-touch tracking, merged into the driver's input"
```

---

### Task 2: Overlay drawing and show / hide

**Files:**
- Modify: `crates/m7-app/src/touch_view.rs`

**Interfaces:**
- Consumes: `TouchMode`, `TouchState`, `TouchFrameRes`, `layout`, `next_visible`, `Control`,
  `Button` (Task 1); `crate::camera::HudCamera`.
- Produces: `#[derive(Component)] pub struct TouchUi(pub Control)`; systems
  `update_layout` (Stage::Input, before `track_touches`), `touch_visibility`
  (Stage::Input), `draw_overlay` (Stage::Hud); `TouchMode.layout` is current every frame.

- [ ] **Step 1: Layout from the HUD camera.** `update_layout` sets
  `mode.layout = layout(cam.logical_viewport_size(), mode.insets)` from the `HudCamera`
  (works for the window and for the offscreen screenshot image).
- [ ] **Step 2: Show / hide.** `touch_visibility` sets
  `mode.visible = next_visible(mode.visible, any TouchInput Started this frame, any key just_pressed || any gamepad button just_pressed || any stick axis beyond 0.08)`
  (0.08: the left-stick deadzone `gather_input` already uses). Also on
  `WindowFocused { focused: false }` call `TouchState.clear()` (Review Focus 1).
- [ ] **Step 3: Spawn the overlay** at Startup when enabled: one absolutely positioned node
  per pedal, shift button, handbrake and corner button, `TouchUi(control)`, semi-transparent
  fill (alpha 0.25 idle, 0.5 pressed; estimate), a text label (`MENU`, `HELP`, `CAM`,
  `RESET`, `PAUSE`, `UP`, `DOWN`, `HANDBRAKE`, `GAS`, `BRAKE`; plain words, the default font
  has no icon glyphs), a child fill node on each pedal; a ring (touch-down point) and a dot
  (current finger) for the steering, hidden when idle. `GlobalZIndex` above the HUD.
- [ ] **Step 4: Draw each frame.** `draw_overlay` places nodes at
  `px(rect.min / mode.scale)` with size `px(rect.size() / mode.scale)` (UiScale is applied
  on top, Task 3), pressed state from `TouchState.held`, pedal fill height = travel, steering
  ring and dot from `TouchFrame.steer_points`. Visibility: everything hidden unless
  `mode.visible`; pedals, shift, handbrake and steering also hidden under `Gate::ButtonsOnly`
  and `Gate::Off`; corner buttons hidden under `Gate::Off` (menu / help cover the screen).
- [ ] **Step 5: Look at it**

```bash
M7_SNAPSHOT_AT_FRAME=999999 ./target/release/7m --touch --size 1180x820 --screenshot $CHECK/t2.png
```
Open `$CHECK/t2.png`: controls where the layout says, labels readable. Then
`./target/release/7m --size 1600x900 --screenshot $CHECK/t2-pc.png` (with
`M7_SNAPSHOT_AT_FRAME`) shows no overlay.
- [ ] **Step 6: Commit** `git commit -m "Touch overlay: pedals, buttons and steering marks in bevy_ui"`

---

### Task 3: HUD scale and safe area on the touch layer

**Files:**
- Modify: `crates/m7-app/src/touch.rs` (pure functions and tests), `crates/m7-app/src/touch_view.rs`
  (systems), `crates/m7-app/src/hud.rs` (marker only)

**Interfaces:**
- Consumes: `TouchLayout`, `Insets`, `TouchMode` (Tasks 1, 2).
- Produces:
  - `pub const HUD_BASE_H: f32 = 900.0;` (basis: the HUD was laid out for the default
    1600x900 window, `main.rs --size` default)
  - `pub fn hud_scale(touch: bool, height_pt: f32) -> f32` = 1.0 when `!touch`, else
    `(height_pt / HUD_BASE_H).clamp(0.6, 1.5)` (clamp: estimate, keeps text legible).
  - `#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)] pub enum HudRoot { Dials, Centre, Gg, TopBar }` in `hud.rs`, added to the four root nodes (inert on PC).
  - `pub struct HudPlace { pub dials: (f32, f32) /* left, bottom */, pub centre_left: f32, pub gg: (f32, f32) /* right, top */, pub top_bar: (f32, f32, f32) /* left, right, top */ }` (UI px, i.e. pt / scale)
  - `pub fn hud_place(screen: Vec2, insets: Insets, l: &TouchLayout, scale: f32) -> HudPlace`
  - `pub const HUD_NOMINAL: [(HudRoot, Vec2); 3]`: panel sizes in UI px measured from a
    1600x900 PC screenshot (basis stated in the comment).
  - Systems: `read_insets` (iOS), `fit_hud` (Stage::Hud), setting `UiScale` and the root
    nodes' `left/right/top/bottom` (`Val::Auto` for the side not used).

Placement (decided): dials bottom-left at the PC's 16 px plus the insets; the g-g / tyre
panel moves to the top-right under the right corner buttons (the pedal column owns the
bottom-right); the centre panel is centred in the free span between the dials and the brake;
the top bar is narrowed to clear both corner clusters.

- [ ] **Step 1: Failing tests**

```rust
#[test] fn hud_scale_is_one_off_touch() {
    assert_eq!(hud_scale(false, 820.0), 1.0);
    assert_eq!(hud_scale(false, 2000.0), 1.0);
    assert!((hud_scale(true, 820.0) - 820.0 / 900.0).abs() < 1e-6);
}
#[test] fn hud_clear_of_touch_controls() {
    // at IPAD with IPAD_LANDSCAPE_INSETS and at WIDE with Insets::default():
    // rects built from hud_place + HUD_NOMINAL * scale do not intersect each other,
    // nor any control rect except steering, and stay inside screen minus insets
}
```
- [ ] **Step 2: Run** `cargo test --release -p m7-app touch::tests::hud` — FAIL.
- [ ] **Step 3: Implement** `hud_scale`, `hud_place`, `HUD_NOMINAL`.
- [ ] **Step 4: Run** `cargo test --release -p m7-app touch::tests::hud` — PASS.
- [ ] **Step 5: Systems.** `fit_hud` runs only on the touch layer: sets
  `mode.scale = hud_scale(true, layout.screen.y)`, `UiScale(mode.scale)`, and the
  `HudRoot` nodes from `hud_place`. `read_insets` on iOS (`#[cfg(target_os = "ios")]`,
  `NonSendMarker`) reads `bevy::winit::WINIT_WINDOWS`: insets = inner rect minus outer rect
  (`inner_position`/`inner_size` vs `outer_position`/`outer_size`, divided by the scale
  factor). Basis: winit 0.30.13 reports the iOS safe area as the inner rect
  (`platform_impl/ios/window.rs` 158-193). Off iOS, `IPAD_LANDSCAPE_INSETS`.
- [ ] **Step 6: Check PC and the picture**

```bash
cargo test --release -p m7-app
./target/release/7m --selftest > $CHECK/selftest-t3.txt; diff $CHECK/selftest-before.txt $CHECK/selftest-t3.txt
M7_SNAPSHOT_AT_FRAME=999999 ./target/release/7m --touch --size 1180x820 --screenshot $CHECK/t3.png
M7_SNAPSHOT_AT_FRAME=999999 ./target/release/7m --size 1600x900 --screenshot $CHECK/t3-pc.png
```
Expected: tests pass; diff only times; `t3.png` HUD clear of the controls; `t3-pc.png`
identical in layout to a pre-change PC screenshot (compare with one taken at Step 1 if
in doubt). On the device (Task 10) confirm the reported insets and that a touch at a corner
lands on its button (Bevy's window size on iOS may be the safe area, not the full screen).
- [ ] **Step 7: Commit** `git commit -m "Touch layer: HUD scaled to the screen height and kept in the safe area"`

---

### Task 4: Shared actions and the touch menu

**Files:**
- Modify: `crates/m7-app/src/input.rs` (shared actions), `crates/m7-app/src/drawer.rs`
  (hidden on the touch layer), `crates/m7-app/src/touch_view.rs` (gate uses the menu)
- Create: `crates/m7-app/src/touch_menu.rs`

**Interfaces:**
- Consumes: `TouchFrameRes.menu`, `TouchMode`, `gate` (Task 1); `Sim::set_car`,
  `Sim::set_scene -> Result<(), String>`, `Sim::toggle_transfer`, `Sim::reset_to_start`,
  `Sim::reset_cones`, `CarKind::ALL`, `CarKind::has_transfer`, `SceneId::ALL`,
  `SceneId::available`, `shaper.traction_aid`, `CarChoice.persist`, `ControlUi.toasts`.
- Produces:
  - In `input.rs`: `pub(crate) fn choose_car(sim: &mut Sim, kind: CarKind, persist: bool)`,
    `pub(crate) fn choose_scene(sim: &mut Sim, id: SceneId) -> Result<(), String>`,
    `pub(crate) fn back_to_start(sim: &mut Sim)`; the O, G and Restart paths call them with
    `kind.next()` / `scene.next()` (same logging and saving as today).
  - In `touch_menu.rs`:
    - `pub enum MenuItem { Car(CarKind), Scene(SceneId), Replay, FourByFour, TractionAid, BackToStart, Help, Resume }`
    - `pub fn menu_items(kind: CarKind, available: impl Fn(SceneId) -> bool) -> Vec<MenuItem>`: order cars (all four), available scenes, `Replay`, `FourByFour` (only if `kind.has_transfer()`), `TractionAid`, `BackToStart`, `Help`, `Resume`.
    - `pub enum MenuOutcome { Stay, Resume, Replay }`
    - `pub fn activate(item: MenuItem, sim: &mut Sim, persist: bool) -> Result<MenuOutcome, String>`: Car → `choose_car`, `Resume`; Scene → `choose_scene`, `Resume` (Err → toast, `Stay`); Replay → `Replay`; FourByFour / TractionAid → toggle, `Stay`; BackToStart → `back_to_start`, `Resume`; Help → closes the menu and sets `UiFlags.help`, `Stay`; Resume → `Resume`.
    - `#[derive(Resource, Default)] pub struct TouchMenu { pub open: bool, pub sel: usize, paused_by_menu: bool }`
    - `impl TouchMenu { pub fn open(&mut self, flags: &mut UiFlags); pub fn close(&mut self, flags: &mut UiFlags); pub fn finish(&mut self, out: MenuOutcome, flags: &mut UiFlags); pub fn nav(&mut self, len: usize, dir: i32) }`
      `open` pauses only if not paused and remembers it; `close` (B, Menu button) resumes only
      a pause it made; `finish(Resume)` closes and sets `paused = false`; `finish(Replay)`
      closes and keeps `paused = true`; `nav` clamps to `0..len` (no wrap).
    - `pub struct TouchMenuPlugin` with `touch_menu_ui` (EguiPrimaryContextPass, after
      `drawer_ui`), registered only on the touch layer.

Menu form (builder's call, decided): a centred egui card, width 560 pt; rows 44 pt minimum,
text 20 pt; car and scene as rows of large selectable buttons with the current one marked;
toggles show ON/OFF; the selected row (controller) drawn with an accent outline. No hover
text. The 4x4 row is labelled "4x4 lever (rear drive)": the hatchback 4x4's lever engages the
rear axle; there is no low-range gearbox in the model. Paint is left out (owner did not ask).

- [ ] **Step 1: Failing tests in `touch_menu.rs`** (headless `Sim::new()`, as `drawer.rs` tests do)

```rust
#[test] fn four_by_four_only_on_the_4x4() {
    assert!(menu_items(CarKind::Hatchback4x4, |_| true).contains(&MenuItem::FourByFour));
    assert!(!menu_items(CarKind::Roadster, |_| true).contains(&MenuItem::FourByFour));
}
#[test] fn unavailable_scenes_are_not_listed() // available = |s| s == SceneId::Lot → only Scene(Lot)
#[test] fn opening_pauses_and_closing_resumes_only_its_own_pause() {
    // flags.paused false: open → paused; close → not paused
    // flags.paused true (replaying) before open: close → still paused
}
#[test] fn replay_keeps_the_pause() // open, finish(Replay): open false, paused true
#[test] fn car_from_menu_changes_car_and_resumes() {
    // activate(Car(CityCar), &mut sim, false) == Ok(Resume); sim.kind == CityCar
}
#[test] fn traction_aid_toggles_and_stays() // Ok(Stay), shaper.traction_aid flipped
#[test] fn back_to_start_resumes() // car moved by teleport first; after activate: at layout.spawn
#[test] fn nav_clamps() // len 5: from 0 dir -1 → 0; from 4 dir +1 → 4
```
(Use the real `CarKind` variant names from `cars.rs`.)
- [ ] **Step 2: Run** `cargo test --release -p m7-app touch_menu::` — FAIL.
- [ ] **Step 3: Refactor `input.rs`** to the three shared functions; run
  `cargo test --release -p m7-app input::` — PASS (behaviour unchanged).
- [ ] **Step 4: Implement** `touch_menu.rs` to the interfaces; `touch_menu_ui` opens/closes
  on `TouchFrameRes.menu`, draws the card, calls `activate`, pushes errors to
  `ControlUi.toasts` with 6 s like the G key. `track_touches` now uses
  `gate(menu.open, flags.help, flags.paused)`.
- [ ] **Step 5: Drawer off on the touch layer.** In `drawer_ui`, when `TouchMode.enabled`:
  keep `model.open = false`, skip Tab / F2 and the edge handle, still set `UiCapture`.
- [ ] **Step 6: Run** `cargo test --release -p m7-app touch_menu::` — PASS; then the
  selftest diff as in Task 1 Step 7 — only times differ.
- [ ] **Step 7: Commit** `git commit -m "Touch menu: car, scene, replay, 4x4 lever, aid, back to start"`

---

### Task 5: Replay transport bar

**Files:**
- Modify: `crates/m7-app/src/telemetry.rs`, `crates/m7-app/src/touch_menu.rs`

**Interfaces:**
- Consumes: `Rewind`, `rewind::SPEEDS` (`[0.25, 0.5, 1.0]`), `Ring::span()`,
  `Playhead { t, playing, speed_idx }`, `TouchMenu`, `TouchMode`.
- Produces:
  - `pub(crate) enum Act` and `pub(crate) fn Rewind::apply(&mut self, act: Act)` (was private).
  - `pub(crate) fn Rewind::enter(&mut self, touch: bool)`: the block of
    `record_and_replay` that enters replay, with `panel_open = !touch` instead of `true`
    (and `panel_before` saved as now). `record_and_replay` gets `Res<TouchMode>` and calls it.
  - `replay_bar_ui` in `touch_menu.rs` (EguiPrimaryContextPass): shown when
    `mode.enabled && rw.active && !menu.open && !flags.help`.

Bar (decided): bottom of the screen inside the safe area, left of the pedal column's x,
height 64 pt; play/pause button (`Act::Toggle`), a slider over `ring.span()` showing
`head.t` (`Act::Seek(t)` while dragged), three speed buttons from `SPEEDS`
(`Act::Speed(i)`), and Exit (`flags.paused = false`). Time label `cursor_rel()` as
`{:+.1} s`.

- [ ] **Step 1: Failing tests in `telemetry.rs`**

```rust
#[test] fn entering_replay_opens_the_plots_on_pc() {
    let mut rw = Rewind::default(); rw.enter(false); assert!(rw.active && rw.panel_open);
}
#[test] fn entering_replay_keeps_the_plots_closed_on_touch() {
    let mut rw = Rewind::default(); rw.enter(true); assert!(rw.active && !rw.panel_open);
}
```
- [ ] **Step 2: Run** `cargo test --release -p m7-app telemetry::` — FAIL.
- [ ] **Step 3: Implement** `enter`, visibility changes, the bar.
- [ ] **Step 4: Run** `cargo test --release -p m7-app telemetry::` and
  `cargo test --release -p m7-app recorder_tests` — PASS; selftest diff only times.
- [ ] **Step 5: Look** at `--touch --size 1180x820 --rewind 3 --screenshot $CHECK/t5.png`
  (offscreen): bar drawn, no plot panel.
- [ ] **Step 6: Commit** `git commit -m "Touch replay bar: play, scrub, speed, exit"`

---

### Task 6: Touch help picture and first start

**Files:**
- Modify: `crates/m7-app/src/touch_menu.rs`, `crates/m7-app/src/help.rs`, `crates/m7-app/src/main.rs`

**Interfaces:**
- Consumes: `TouchLayout`, `TouchMode` (`visible == false` means a key or controller is in
  use), `help::GAMEPAD`, `help::section` (private now: make it `pub(crate)`), `UiFlags.help`.
- Produces:
  - `pub fn help_labels(l: &TouchLayout) -> Vec<(Rect, &'static str)>`: one per control:
    steering "steer: thumb down, slide sideways", throttle "throttle", brake "brake",
    shift up "shift up", shift down "shift down", handbrake "handbrake (hold)", Menu "menu:
    car, scene, replay", Help "this help", Camera "camera", Reset "reset the car", Pause
    "pause / replay".
  - `pub fn touch_file() -> PathBuf` = `crate::paths::dirs().config.join("touch.json")`;
    `pub fn load_help_seen(path: &Path) -> bool`; `pub fn save_help_seen(path: &Path) -> Result<(), String>` writing `{"help_seen":true}` through `crate::store`.
  - `pub fn help_pause(help: bool, paused: bool, ours: bool) -> (bool /*paused*/, bool /*ours*/)`:
    help shown and not paused → `(true, true)`; help gone and `ours` → `(false, false)`;
    else unchanged.
  - In `help.rs`: `pub const IOS_PAD: Section` = `GAMEPAD` rows plus
    `row(&[Cap("Menu")], "touch menu (help is in it); d-pad and A in it, B closes")`; `help_ui` returns early
    when `TouchMode.enabled` (the touch help draws instead).
  - `touch_help_ui`: scrim, labels placed at `help_labels` rects over the overlay (overlay
    stays visible under it), a "tap anywhere to close" line; tap closes. With a controller
    in use (`!mode.visible` and a gamepad exists) it draws the `IOS_PAD` section instead.

First start: `main.rs` sets `UiFlags.help` on the touch layer to
`!load_help_seen(&touch_file())` for normal runs, `--help-overlay` for tool runs; closing the
first picture calls `save_help_seen` unless `CarChoice.persist == false` (tool runs). A
system applies `help_pause` each frame on the touch layer.

- [ ] **Step 1: Failing tests**

```rust
#[test] fn every_control_has_a_label() // help_labels(&layout(IPAD, IPAD_LANDSCAPE_INSETS)).len() == 11, rects inside the screen
#[test] fn help_seen_round_trip() {
    // path in a fresh folder under std::env::temp_dir(): load → false; save; load → true
}
#[test] fn help_pauses_and_resumes_only_its_own_pause() {
    assert_eq!(help_pause(true, false, false), (true, true));
    assert_eq!(help_pause(false, true, true), (false, false));
    assert_eq!(help_pause(false, true, false), (true, false)); // player's own pause stays
}
```
and in `help.rs` tests: `ios_pad_card_names_menu()` (a row with `Cap("Menu")` exists).
- [ ] **Step 2: Run** `cargo test --release -p m7-app touch_menu:: help::` — FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --release -p m7-app touch_menu:: help::` — PASS. PC help
  card picture unchanged: `--help-overlay --screenshot $CHECK/t6-pc.png` compared with
  `docs/img/help.png`.
- [ ] **Step 5: Commit** `git commit -m "Touch help: labels over the controls, shown on first start"`

---

### Task 7: iOS controller through GameController

**Files:**
- Create: `crates/m7-app/src/ios_pad.rs`
- Modify: `crates/m7-app/Cargo.toml`, `crates/m7-app/src/main.rs`, `crates/m7-app/src/touch_menu.rs`

**Interfaces:**
- Consumes: Bevy `RawGamepadEvent`, `RawGamepadButtonChangedEvent`,
  `RawGamepadAxisChangedEvent`, `GamepadConnectionEvent`, `GamepadConnection` (as
  `bevy_gilrs` 0.20.1 writes them, `gilrs_system.rs`); `TouchMenu::{open, close, nav, finish}`,
  `activate`, `menu_items` (Task 4).
- Produces:
  - `pub const BUTTONS: [GamepadButton; 17] = [South, East, West, North, LeftTrigger, RightTrigger, LeftTrigger2, RightTrigger2, Select, Start, Mode, LeftThumb, RightThumb, DPadUp, DPadDown, DPadLeft, DPadRight];`
  - `pub const AXES: [GamepadAxis; 4] = [LeftStickX, LeftStickY, RightStickX, RightStickY];`
  - `#[derive(Clone, Copy, Debug, Default, PartialEq)] pub struct PadState { pub buttons: [f32; 17], pub axes: [f32; 4] }`
  - `pub enum PadChange { Button(GamepadButton, f32), Axis(GamepadAxis, f32) }`
  - `pub fn changes(prev: &PadState, now: &PadState) -> Vec<PadChange>`
  - `#[cfg(target_os = "ios")] pub struct IosPadPlugin` with `poll_controllers`
    (PreUpdate, `.before(bevy::input::InputSystems)`).
  - Menu navigation in `touch_menu_ui`: `GamepadButton::Start` (the controller's Menu button,
    owner's choice) just pressed toggles the menu on the touch layer; there its help role is
    off (`gather_input` ignores Start for `help` while `TouchMode.enabled`), help is the menu's
    `Help` item;
    while open, `DPadUp`/`DPadDown` → `nav(len, ∓1)`, `South` → activate selected, `East` →
    `close`.

Mapping (GCExtendedGamepad → Bevy, the Xbox layout `gather_input` expects): buttonA→South,
buttonB→East, buttonX→West, buttonY→North, leftShoulder→LeftTrigger,
rightShoulder→RightTrigger, leftTrigger.value→LeftTrigger2, rightTrigger.value→RightTrigger2,
buttonOptions→Select, buttonMenu→Start, buttonHome→Mode, left/rightThumbstickButton→
Left/RightThumb, dpad up/down/left/right→DPad*, left/rightThumbstick x/y→stick axes (both
APIs: y positive up).

Dependency (iOS only):
```toml
[target.'cfg(target_os = "ios")'.dependencies]
objc2 = "0.6"
objc2-foundation = { version = "0.3", default-features = false, features = ["std", "NSArray", "NSString"] }
objc2-game-controller = { version = "0.3", default-features = false, features = ["std", "GCController", "GCExtendedGamepad", "GCControllerElement", "GCControllerButtonInput", "GCControllerAxisInput", "GCControllerDirectionPad", "GCPhysicalInputProfile", "GCDevice"] }
```
Why 0.3: it is built on objc2 0.6, already compiled for iOS in this tree (via
`dispatch2`/`ctrlc` under `bevy_app`, and cpal's audio crates); 0.2 would tie to objc2 0.5,
which only winit uses, and no GameController object is ever passed to winit. Adjust feature
names to what the crate's `Cargo.toml` declares.

- [ ] **Step 1: Failing tests in `ios_pad.rs`** (run on macOS: the module's pure part is not cfg-gated)

```rust
#[test] fn no_change_no_events() // changes(&s, &s).is_empty()
#[test] fn button_and_axis_changes() {
    // now.buttons[0] = 1.0 (South), now.axes[0] = -0.5:
    // == [Button(South, 1.0), Axis(LeftStickX, -0.5)]
}
#[test] fn trigger_reports_analog_value() // RightTrigger2 0.0 → 0.37 gives Button(RightTrigger2, 0.37)
```
- [ ] **Step 2: Run** `cargo test --release -p m7-app ios_pad::` — FAIL.
- [ ] **Step 3: Implement** `changes`; then the iOS poller: each frame read
  `GCController::controllers()`, key controllers by their object address; a new one spawns an
  entity and writes `GamepadConnectionEvent` (name = `vendorName` or "controller") to both
  `RawGamepadEvent` and `GamepadConnectionEvent`; a vanished one writes `Disconnected`; for
  each `extendedGamepad` build a `PadState` and write `changes` as raw button/axis
  messages. Home (`buttonHome` → Mode) is left to the system and has no game role.
- [ ] **Step 4: Run** `cargo test --release -p m7-app ios_pad::` — PASS; then
  `cargo check --release --target aarch64-apple-ios -p m7-app` (no warnings) and
  `cargo tree --target aarch64-apple-ios -p m7-app -i objc2-game-controller` (depends on
  `objc2 v0.6.5`). The poller itself is checked on the device (Task 10).
- [ ] **Step 5: Commit** `git commit -m "iOS controllers through GameController; the Menu button opens the touch menu"`

---

### Task 8: `--touch` screenshots and README pictures

**Files:**
- Modify: `crates/m7-app/src/camera.rs`, `crates/m7-app/src/main.rs`, `crates/m7-app/src/notes.rs` (call sites only)
- Create: `docs/img/ipad-touch.png`, `docs/img/ipad-menu.png`, `docs/img/ipad-help.png`
- Modify: `README.md`

**Interfaces:**
- Consumes: `--touch`, `TouchMenu::open`.
- Produces: `OffscreenTarget(pub Handle<Image>, pub f32)` with
  `pub fn target(&self) -> bevy::camera::RenderTarget` building
  `ImageRenderTarget { handle, scale_factor: self.1 }`; scale `TOUCH_SHOT_SCALE: f32 = 2.0`
  (the iPad's scale factor) with `--touch`, 1.0 otherwise. `--touch-menu` opens the touch
  menu at start (screenshot use).

- [ ] **Step 1: Implement** the offscreen scale and `--touch-menu`; usage text lists both.
- [ ] **Step 2: Check the PC screenshot is unchanged**: `--size 1600x900 --screenshot` is
  still 1600x900 with the same HUD (compare against `docs/img/help.png` with `--help-overlay`).
- [ ] **Step 3: Render the iPad pictures** (2360x1640 pixels = 1180x820 pt at scale 2)

```bash
B="env M7_SNAPSHOT_AT_FRAME=999999 ./target/release/7m --touch --size 2360x1640 --scene tusa-cefalu --car hatchback-4x4"
$B --screenshot docs/img/ipad-touch.png
$B --touch-menu --screenshot docs/img/ipad-menu.png
$B --help-overlay --screenshot docs/img/ipad-help.png
file docs/img/ipad-*.png
```
Expected: `2360 x 1640` each. Look at every picture: controls, HUD and safe-area margin as
designed, egui text at iPad scale (if bevy_egui ignores the image target's scale factor,
set its context scale from `TOUCH_SHOT_SCALE` for screenshots).
- [ ] **Step 4: README**: an "On the iPad" paragraph with the three pictures, next to the help
  screen picture.
- [ ] **Step 5: Commit** `git commit -m "Screenshots of the iPad layout (--touch)"`

---

### Task 9: Docs

**Files:**
- Modify: `docs/manual.md`, `docs/developing.md`, `CHANGELOG.md`

- [ ] **Step 1: `docs/manual.md`**: new "### Touch (iPad)" under "## Controls": steering from
  the touch-down point, full lock at 110 pt, linear, no flick; pedal travel by finger height
  (0 at the bottom), sliding off keeps the pedal; buttons; overlay shows on a touch, hides on
  a key or controller; the touch menu (each item, pause rules, "4x4 lever"); replay bar;
  help picture on first start, remembered in `Documents/7m/touch.json`. Under "### Gamepad":
  on iOS through GameController, same mapping, the Menu button opens the menu (help is in it) (d-pad, A, B).
  "## Where your files live": `touch.json`. "## Status and known limits": no rumble, no
  setup tuning on iOS, iPhone untested.
- [ ] **Step 2: `docs/developing.md`**: `--touch`, `--touch-menu` in the options table; iOS
  section: the new dependency and why, the device test steps of Task 10 (the `vtool`
  workaround marked local and temporary).
- [ ] **Step 3: `CHANGELOG.md` "Unreleased"**: one entry for the iPad touch controls,
  controllers and menu.
- [ ] **Step 4: Commit** `git commit -m "Manual, developing notes and changelog for the iPad"`

---

### Task 10: Final checks

- [ ] **Step 1: Full AGENTS.md set on the Mac**

```bash
export M7_HOME=$CHECK/home M7_SCENES=$PWD/assets/scenes
cargo build --release --workspace 2>&1 | grep warning      # nothing
cargo test --release --workspace --no-fail-fast            # all pass
./target/release/7m --selftest > $CHECK/selftest-after.txt
diff $CHECK/selftest-before.txt $CHECK/selftest-after.txt   # wall-clock times only
cargo build --release --target wasm32-unknown-unknown -p m7-app --bin 7m
cargo check --release --target aarch64-apple-ios -p m7-app  # no warnings
cargo fmt --check -p m7-app                                # on changed files
```
- [ ] **Step 2: Device build and install** (owner's iPad Air 11-inch M4)

```bash
M7_IOS_IDENTITY=... M7_IOS_PROFILE=... scripts/package-ios.sh device
# Local workaround until the UIScene fix lands on PR #18 (never in the script):
vtool -set-build-version ios 14.0 18.0 -replace -output dist/ios/7m.app/7m dist/ios/7m.app/7m
codesign --force -s "$M7_IOS_IDENTITY" --entitlements <the script's entitlements file> dist/ios/7m.app
xcrun devicectl device install app --device <device id> dist/ios/7m.app
```
- [ ] **Step 3: On the iPad**: first-start help shows and pauses; steer and throttle with two
  thumbs; slide off a pedal; menu (each item), replay bar, help button; a Control Center
  swipe while holding throttle releases it; HUD inside the safe area; log the insets read.
  With a controller if available: stick, triggers, A/B shifts, the Menu button opens the menu, d-pad
  and A/B in it, the overlay hides. Frame rate from the HUD fps line, overlay on and off.
- [ ] **Step 4: Review**: a separate reviewer reads the whole branch; findings fixed or
  listed. Report what was run, what was not (e.g. no controller tried), the frame rate,
  and the assumed figures (layout sizes, the 20 pt inset, the HUD clamp).
