# iPad: touch controls, controllers and a touch menu

Status: design, for the owner's approval. Builds on PR #18 (iOS groundwork), branch
`ipad-touch` on top of `claude/quirky-fermat-a9vakg`.

## Intent

Pick up the iPad and drive 7m with nothing attached; use a controller when one is paired.
The PC game stays exactly as it is: the drawer, the key help card and every key binding are
untouched on macOS, Linux, Windows and the web.

## Goals

1. **Touch driving**, multi-touch:
   - Left half of the screen: put a thumb down anywhere and slide sideways to steer. Travel
     is measured from the touch-down point; full lock at a set finger travel (builder's
     call, a tunable constant, starting near 110 pt; 220 pt after the owner's test on the iPad
     Air, 2026-12-16). Release returns the steering to
     centre through the existing self-centring of the shaping law.
   - Right edge: a tall throttle pedal and a brake pedal beside it (brake inboard of
     throttle). The finger's height on the pedal sets the pedal travel, 0 at the bottom of
     the pedal, 1 at the top; sliding is allowed while held. A finger that slides off a
     pedal keeps controlling it until it lifts.
   - Above the pedals: shift up and shift down buttons, and a handbrake button (held =
     full handbrake).
   - Top corners: small buttons for menu, camera, reset in place, pause/replay and help.
2. **Controllers on iOS** through Apple's GameController framework, mapped exactly like
   the PC gamepad today (same buttons, sticks, triggers and response curves). Rumble is not
   in scope.
3. **Screen fit on the iPad**: HUD scaled to the screen height, kept inside the screen's
   safe area (rounded corners, home indicator), and not under the touch controls.
4. **A touch menu** that replaces the drawer on iOS only. It offers exactly:
   - Car: pick one of the cars (and the city car's paint, since it is part of choosing it —
     builder may leave paint out if it complicates the menu; owner did not ask for it).
   - Scene: pick one of the scenes.
   - Replay: enter pause + replay, with a touch transport bar (play/pause, a scrub slider
     over the recorded time, speed, exit).
   - Low range (4x4 only), traction aid, back to start (owner, after the builder check).
   - Resume / close.
5. **Touch help on iOS**: the key card is not shown. Instead a picture of the touch areas
   (labels over the real controls) is shown on the first start and from the help button.
   With a controller in use, help shows the controller's buttons instead.

## Non-goals

- Setup tuning, controller tuning, key bindings, saved setups, graphics quality and the
  other drawer content on iOS. They stay PC-only.
- Tilt steering (option A). Can come later as a menu option.
- An automatic gearbox. Shifting stays manual sequential with the auto clutch.
- Touch on the web build or on touchscreen PCs. The touch layer is built for iOS; it may
  compile everywhere but is only switched on on iOS (and by `--touch`, below).
- iPhone layout. The code should not prevent it, but only the iPad is designed and tested.
- Fixing the iOS 27 launch problem (UIScene); a cloud agent is doing that on PR #18.
  Local tests on the iPad use the build-version workaround until it lands.

## Anti-goals (failure even if it works)

- Any change to the PC game's look, controls, drawer, help card or self-test output. The
  roadster regression trace and `7m --selftest` must be unchanged.
- Touch input going through the steering or pedal maths with new fudge factors. Touch uses
  the existing shaping laws (stick law for steering, analog pedal path for the pedals).
- Touch controls that miss a second finger: steering and a pedal must work together.
- Frame rate below 60 fps on the iPad Air M4 because of the overlay.

## Constraints

- Bevy 0.20, bevy_egui 0.43, winit 0.30, objc2 0.6 already in the tree. One new
  dependency is expected: the GameController bindings in the objc2 family already used
  (`objc2-game-controller`), iOS-only. No others without a reason.
- egui follows one pointer. Driving controls therefore read Bevy's `Touches` directly and
  are drawn with bevy_ui, beside the HUD. The menu uses egui (owner's choice).
- When the menu or a replay bar is open, touches on it must not also drive the car.
- iPad Air 11-inch M4: 1180x820 pt at scale 2, landscape only (Info.plist from #18).
  Touch targets at least 44 pt (Apple's guideline).
- `AGENTS.md` rules apply: docs with the code (manual, developing.md, help), new
  screenshots in `docs/img/` and README for the iPad layout, no pushing without the
  owner's word, `cargo fmt` only on changed code.

## How it is built (decided)

- **Input**: touch and the iOS controller are two more sources in `gather_input`
  (`input.rs`). Touch steering fills `RawInput` with the stick law (`analog_steer`,
  `stick_travel` from the drag), touch pedals use `analog_pedals`. The iOS controller
  feeds the same block as the gilrs gamepad, so curves, buttons and the source label
  behave the same. Discrete buttons OR into the existing bools (`up`, `down`, `reset`,
  `cam_next`, `help`, pause).
- **Showing and hiding**: the touch overlay shows on the first touch and hides when a key,
  a controller button or a stick is used; it comes back on the next touch.
- **Drawing**: the overlay is bevy_ui nodes on the HUD camera, semi-transparent, with
  pressed states; pedal fill shows travel; the steering area shows the touch-down point
  and the current offset while held.
- **HUD scaling**: on iOS a UI scale is chosen from the screen height so the HUD keeps its
  proportions; dials and panels move inward by the safe-area insets and clear the pedal
  column. PC keeps scale 1 and its current layout.
- **Menu**: an egui window, full-height side sheet or centred card (builder's call), with
  a touch style: 44 pt rows, larger text, no hover-only information. Car and scene
  switching reuse the code paths the O and G keys use. Replay reuses the pause and
  telemetry replay state; on iOS the transport is a touch bar instead of the plot panel's
  key bindings.
- **`--touch`** command-line option forces the touch layer on any platform, so offscreen
  screenshots of the iPad layout can be rendered at 2360x1640 on a Mac (`--screenshot`
  with the window size set). Documented in `docs/developing.md`.

## Calls made after the builder check (planner's calls, owner may override)

- **Base**: the branch is rebased onto current `main` (four cars, guard rails) before any
  work, so the menu, pictures and self-test baseline include the cup hatchback.
- **Touch response**: touch steering and pedals map linearly, without the gamepad's
  progressive curves. Basis: `shaping.rs` justifies those curves by short control travel
  (about 1 cm of stick, 8 mm of trigger); a touch pedal of about 250 pt and a 220 pt drag
  have many times that travel, as a real pedal does. Flick steering is off for touch.
  Steering still goes through the stick law, pedals through the analog pedal path.
- **Menu and pause**: opening the touch menu pauses the game; closing it resumes unless
  replay was chosen. Car and scene changes from the menu apply and resume driving.
  The first-start help picture also pauses until dismissed.

## Owner's answers after the builder check

- **Extra controls in the menu**: low range (the 4x4 lever, shown only on the 4x4),
  traction aid, and back to start, as large toggles/buttons in the touch menu. Neutral,
  mute, engine swap and sunroof have no touch control.
- **Controller and the menu**: the controller's Menu button opens and closes the touch
  menu; the d-pad moves through it and A chooses, B goes back/closes. Start stays help and
  Select stays reset, as on PC.

## Owner's additions (2026-12-16, after trying the iPad)

- **The remaining car actions on touch** (supersedes "no touch control" above): the city
  car's sunroof is an on-screen ROOF button while driving, shown only on a car with a
  sunroof, left of the brake pedal and level with its top; a tap works it as the sunroof
  key does (also while paused). The touch menu's Drive section gains "Engine: <name>" (only
  on a car with two engines; stays open), "Sound: ON/OFF" (stays open) and "Neutral"
  (resumes). Frame flex and body view stay off the iPad. The PC keys do as before.
- **Steering travel**: full lock at 220 pt of finger travel (110 pt steered too sharply).
- **The g-g panel**: hidden on the iPad (the touch layer), by the owner's ruling during
  the work; the PC HUD keeps it.

## Left to the builder

- Exact sizes, colours and positions inside the rules above; the menu's form.
- How the safe-area insets are read (UIKit via the objc2 crates already present, or fixed
  margins with their basis stated if UIKit is not reachable from Bevy's window).
- Whether paint goes in the menu.
- How the "first start" for the help picture is remembered (a flag in the settings file
  under `Documents/7m/`).
- Test split: unit tests for touch-to-`RawInput` mapping (multi-touch, slide-off, release),
  hide/show rules and HUD scale; a screenshot check via `--touch`; a real run on the iPad.

## Checks before it is called done

- Full `AGENTS.md` check set on the Mac (build without warnings, tests, `--selftest`
  identical apart from times, web build compiles), plus `cargo check` for
  `aarch64-apple-ios`.
- `scripts/package-ios.sh device`, installed on the owner's iPad, driven by touch and with
  a controller if one is available; frame rate reported.
- Pictures of the iPad layout looked at before they are shown to the owner.
