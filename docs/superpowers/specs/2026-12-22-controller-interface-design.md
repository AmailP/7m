# The controller driver and the game's controller interface

A plan, 22 December 2026. Read from the code at main e443326, and its input code again at 6e4a144.
Its first page, "Concepts and flow", is the whole of it in short; what is built is listed
with the stages.

## Concepts and flow

Three layers. The devices know their own controls and nothing else. The driver in the
middle knows players and functions and nothing of a device's wiring or a car's physics.
The game and the car take controls and give back what the car does.

```
 CONTROLLER DEVICES          THE CONTROLLER DRIVER                GAME AND CAR
 each exposes:               its own file: who has what
  its controls              ┌────────────────────────────────┐
  its layouts (bindings)    │ 1 select the devices in use    │ Actions (a frame)
  its feel figures   Sample │ 2 give each layout to a player │─────────────────▶ cards, views
  what it can receive ─────▶│ 3 merge a player's layouts     │ Controls (a step)
                            │   into their seat              │─────────────────▶ the car
 keyboard  gamepad          │ 4 shape, per car, each step    │
 wheel  touch  remote       │                                │ CarSide (a step)
                    ◀───────│ 5 feedback to the device that  │◀───────────────── CarFeel,
                   Feedback │   steers                       │ Situation (a frame)
                            └────────────────────────────────┘
```

| Concept | Is | Example |
|---|---|---|
| function | one thing a player can ask for; one list for every device (`controls/function.rs`), each with its scope: a player's, shared by all, or a card's | `shift_up` (a player's), `pause` (shared) |
| device | a connected thing with controls. It exposes what can be set on it: its layouts and its feel figures, and says what it can receive | a gamepad: two sticks, two triggers, its buttons; receives rumble |
| layout | a named set of bindings on one device, enough for one player to drive. Most devices have one; a keyboard has two | the keyboard's `arrows` and `letters` |
| binding | one row of a layout: a function and the controls that give it | `shift_up`: B, right bumper, right stick up |
| feel figure | a named number that shapes how a device's controls become the car's, with unit, range and the game's value; the device's | the keyboard's `brake.full_press` 0.7 |
| player | someone driving: a seat, a view, aids of their own | player 1 |
| driver | selects the devices in use, gives each layout to a player, merges a player's layouts into their seat, shapes, and hands the game actions per frame and controls per step. Its own file says who has what | "both keyboard layouts and any gamepad are player 1's" |
| game and car | take actions and controls; give back the car's side for the shaping and the feel for the hands | speed and slip up; steering torque up |

### Changing a control is the same on every device

Pick the device, and its layout where it has more than one. Two groups follow, the same
for a keyboard, a gamepad, a wheel and the touch layer:

- **Bindings**, a row per function with its controls in slots: click a slot, then press
  the key or button or move the axis; **x** empties the last slot. An axis is taken with
  its rest and full positions. This is the Keyboard tab's row of today, for every device.
- **Feel**, a row per figure, in parts to open: a slider with unit and range, the game's
  value beside a changed one, **R** for one and a reset for all. This is the keyboard's
  feel group of today, for every device.

A change acts at once and is saved whole in the player's copy of that device's file. The
rows are drawn from what the device exposes; the tab holds no list of its own.

### Flow down, a drawn frame and then each step

1. Each device offers a sample: its controls as they are now, and the presses since the
   last one.
2. The driver reads each layout of each selected device into function values, through
   that layout's bindings. Nothing in this reading knows of another device or a player.
3. The driver's file says which player a layout belongs to. A player's layouts are merged
   into their seat by the seat's rules (keys held before a wheel, a wheel before a stick;
   the bindings plan lists them). Shared functions count from any layout.
4. The game reads the seat once a frame: `Actions`, what was pressed and held, and the
   merged positions.
5. Each physics step, the car's controller shapes the positions with the feel figures of
   the device that gave them, the player's aids and the car's side, into `Controls`.

### Flow up

1. Each step the car hands its side to the shaping: its lock, speed, slip.
2. Each frame the car hands the seat its feel: steering torque, speeds, a hit.
3. The driver sends feedback to the device that steers for that player, within what the
   device said it can receive: force to a wheel, rumble to a gamepad.

### Where each thing lives

| Thing | Owner | File |
|---|---|---|
| a device's controls, layouts and feel figures | the device | the game's file for it (`assets/controls/`, `assets/wheels/`), the player's whole copy when changed |
| the code that shapes with those figures | the driver, one file per kind in `controls/shaping/` | |
| which devices are in use, which player has which layout | the driver | the game's policy, the player's copy when changed (`controls/players.json`) |
| a player's aids (the traction aid, flick steering) and their figures | the driver, per player | today's `aids.json`, which joins the driver's file |
| a car's lock, steering limit, pedal feel | the car | its descriptor and data |

### Worked example: two players on one keyboard, and a wheel

```
 devices         layouts                    the driver's file            seats
 keyboard ─┬─ arrows  (↑ ↓ ← → K M Space) ──▶ player 1 ─┐
           └─ letters (W S A D E Q)       ──▶ player 2  ├─▶ seat 1: steer, pedals from the wheel;
 wheel    ─── its one layout              ──▶ player 1 ─┘           the arrows still shift and reset
 shared, from any layout: Esc pause, H help            └──▶ seat 2: all from the letters
```

- Player 2 holds A: the keyboard's sample has A down; `letters` reads it as `steer_left`;
  seat 2 steers by the keyboard's feel figures; car 2 turns. Seat 1 sees nothing of it.
- Player 1 turns the wheel a quarter right and taps K: the wheel's layout gives `steer`
  0.29, `arrows` gives `shift_up`; both are player 1's and merge into seat 1, the wheel
  steering while no steering key is held.
- Car 1's steering torque goes up to seat 1, and from there as force to the wheel, the
  device that steers for player 1. The keyboard receives nothing.
- With one player the same file gives both keyboard layouts to player 1: up arrow and W
  are both the throttle, which is the game as it is today.

## Why

Today the game reads devices itself: one function turns keys, buttons, axes and touches
into one input record, and the shaping of that record sits inside each simulated car.
A second player, a better keyboard feel, a wheel whose force and buttons belong
together and a car that tells the hands how big its wheel is all need the same thing: a
line between the devices and the game, with one small interface on each side of it.

Three aims, in this order: a clean architecture; every device behaving as it does
today, for now; and one kind of device (keys, stick, wheel) changed on its own, simply.

The files a device is described by, its bindings and the function table are the plan
`2026-12-21-controls-from-data-design.md` ("the bindings plan"); this note is the two
interfaces they sit behind.

Two clocks run through it, as they do today: devices are read once a drawn frame; the
car is stepped every millisecond, none to fifty times a frame (`sim.rs`, `DT`), and the
shaping runs in each step.

## 1. The controller driver's interface

### What a device provides

A device is an id and one system of the engine that reads the proven layer under it
and hands the driver a sample each drawn frame. It knows its own controls and nothing
else.

| The device's system calls | With | Owner of the data |
|---|---|---|
| `driver.connect(id: DeviceId, takes: Takes)` | kind, model (usb ids or name), instance for the session; what feedback it can take (force with its peak torque, rumble motors, a rotation range) | device |
| `driver.offer(id, sample: Sample)` | its controls as they are now | device |
| `driver.feedback(id) -> Feedback` | what to send to the device this frame | driver |
| `driver.disconnect(id)` | | device |

```rust
pub struct Sample {
    pub values: Vec<(Input, f32)>,   // every axis and button, as the layer under it reports
    pub edges: Vec<(Input, bool)>,   // downs and ups since the last sample, in order
}
pub struct Feedback { pub force: Option<f32>, pub rumble: [f32; 2], pub range_deg: Option<u16> }
```

`Input` is a key, a button, an axis or a place on the touch layer (the bindings plan's
`controls::file::Input`). The kinds, and the layer each stands on:

| Kind | Stands on | Takes |
|---|---|---|
| keyboard | the engine's keyboard input | nothing |
| gamepad | the engine's gamepad layer (gilrs under it) | rumble, through the same layer |
| wheel | the same layer for axes and buttons; `ffb::FfbDevice` for the force | force, range, rumble |
| touch | the engine's touches and `touch::TouchLayout` | nothing |
| remote | the control channel (`control.rs`), when a remote driver is wanted | nothing |

### What the driver offers

| Function | Does |
|---|---|
| `select(DeviceId, bool)` (stage 2) | whether a device is in use |
| `assign(DeviceId, layout, Player)` (stage 2; until then one seat, player 1's) | which player a layout of a device drives, so one keyboard serves two. The game's policy gives every layout to player 1; split screen adds policies. Both are kept in the driver's file |
| `read(now, situation: &Situation)` | once a drawn frame: each sample becomes function values through each layout of the device's file; each player's layouts are merged by the seat's rules (the bindings plan's) |
| `seat(Player) -> &mut Seat` | the game's side, section 2 |
| `name(Function, Player) -> Name` | the control's printed name for the device in that player's hands |
| `files()` | the library: the game's files, the player's own, saving one whole |

### The shared pieces

`controls/shaping/`. A piece is a pure function of its arguments, used by more than
one kind, and written once. Every argument is a figure from the device's settings, from
the car's side or, for the traction aid, from the player's own aids file.

| Piece | Signature | Used by |
|---|---|---|
| curve through points | `curve::at(pts: &[[f64; 2]], x) -> f64`, `curve::inverse(pts, y, rising) -> f64`, `curve::steepest(pts) -> f64` | the tap model's press, release and level curves |
| response curve | `curve::power(x, curve, max) -> f64` and its inverse | stick, triggers, pedals |
| span and dead zone | `span::scale(raw, rest, full, deadzone, invert) -> f64` | every axis |
| towards a target by rates | `rate::towards(x, target, up, down, dt) -> f64` | today's key rates, pedals |
| towards a target by a time constant, capped | `rate::follow(x, target, tau, cap, dt) -> f64` | a tap train's level, damping |
| the steering limit | `limit::steer(x, table: &SteerLimit, ground, speed) -> f64` | every kind whose file says `"steer_limit": true`: the game's keyboard and gamepad files do, its wheel files do not (stage 7) |

A kind's shaping is one file beside them that calls the pieces and holds the laws only
that kind has: `keyboard.rs` (today's speed-scaled key rates with their limit, as *rates*; the tap
model, as *taps*), `stick.rs` (today's limit by speed and slip, its
catch in a slide, flick steering), `wheel.rs` (rotation to lock, the brake's
curve), `touch.rs`.

## 2. The game's abstract controller interface

The only thing the game sees: a seat per player, a controller per car, two records
down, three up. The two are apart because their owners are: a player has one set of
devices, and may drive several cars, each with shaping state of its own.

```rust
/// A player's devices, read once a drawn frame.
impl Seat {
    /// What was asked for, and the merged record of the positions.
    pub fn frame(&self) -> &Actions;
    /// What the car does to the hands (stage 7; until then the force feedback
    /// builds and reads its `CarFeel` itself).
    pub fn feel(&mut self, feel: &CarFeel);
}

/// One car's controls, shaped once a physics step.
pub trait Controller: Send {
    /// The positions of this car's controls.
    fn step(&mut self, car: &CarSide, dt: f64) -> m7_physics::Controls;
    /// The car was put somewhere else: the shaping starts from rest.
    fn reset(&mut self);
}
```

Each car of the simulation's list (pull request 140) holds a `Controller`. `Scripted`
is the one every car has today: it is handed a `RawInput` and the player's aids at
every tick of the simulation (`set(raw, aids)`) and shapes them. A driven car is handed its seat's
`frame().raw`; autodrive, the self-tests, the tests that build a `RawInput` and
`--replay`'s rows hand it theirs, the script itself staying the game's, since it reads
the road. While there is one player every car is handed player 1's, as today.

### Down, owned by the controller driver, read by the game

`Actions`, once a drawn frame:

| Field | Type | Is |
|---|---|---|
| `pressed` `held` | `FunctionSet` | the functions given this frame (shift up, reset, camera, pause, accept …), each press once |
| `value` | `Option<(Function, f32)>` | a slider's value (the replay's position), from stage 2 |
| `choice` | `Option<(Function, usize)>` | an item of a list (a car, a scene), from stage 2 |
| `raw` | `RawInput` | the merged positions before shaping, for the recorder, the rewind's channels and the drive log, as today |
| `from` | `Source { steer: Option<DeviceKind>, pedals: Option<DeviceKind> }`, and the device's id from stage 2 | what gave them: the status line, the names, the force's gate |
| `flick` | `bool` | flick steering, the player's setting, off while a finger steers |
| `live` | `bool` | whether driving functions act this frame (not paused, not the replay), as the reading saw it |

The traction aid and the flick are one pair on the simulation, the player's
(`Sim::aids`), handed to every car's controller with the positions; the head-up
display shows the aid and a timed run saves it from there. How the traction aid acts is
the player's too, in a file of its own (`assets/controls/aids.json`, a player's own in
`controls/aids.json`); the flick's figures are the controller's (`controller.json`). A car's
controller is given both when it is built.

`m7_physics::Controls`, once a physics step: `steer` −1..1 of the wheel's lock;
`throttle`, `brake`, `clutch`, `handbrake` 0..1; `shift_up`, `shift_down`. The type
the car takes today. A separate shifter's lever joins it with the wheel plan's stage
2.

### Up, owned by the game, read by the controller driver

`CarSide`, once a physics step, what the shaping needs:

| Field | Type | From | Changes |
|---|---|---|---|
| `wheel_turn_deg` | `f64` | the car's descriptor (`CarDef::wheel_turn`) | per car |
| `wheel_diameter_m` | `f64` | the car's descriptor, a new figure measured on the cabin's drawn wheel (stage 7) | per car |
| `steer_limit` | `&SteerLimit`: for each kind of ground, points of speed against the share of lock | the car's own data: `cars/<car>/steer_limit.json`, named by its descriptor (stage 7) | per car |
| `ground` | `GroundClass`: paved, loose or soft, from the surface the sim finds under the wheels (`m7_scene::terrain::Surface`) | the sim (stage 7) | per step |
| `full_lock_deg` `wheelbase_m` | `f64` | the car's parameters | per car, per setup |
| `clutch_pedal` `own_control` | `bool`, `Option<&'static str>` | the car's descriptor | per car |
| `pedals` | `Option<PedalFeel>`: travel and force at full | the car's parameters where a car has them; none has today | per car |
| `speed` | `f64` m/s | the sim | per step |
| `front_alpha` `rear_alpha` `rear_slip` `slip_rate` | `f64` | the sim (`sim_car::shape_input` computes them today) | per step |

`CarFeel`, once a drawn frame, what the feedback needs (`ffb::FfbInput` and the
rumble's inputs of today): `steer_torque_nm`, `wheel_rate`, `steer`, `speed`,
`ground_speed` (over the ground in any direction: the slide's rumble reads it, where
`speed` is forward), `rear_alpha`, `rear_kappa`, `hit`, and `resets`, the count of
times the car was put somewhere else (the force fades in after one). `wheel_rate` is
at the player's wheel, so the seat scales it by that wheel's lock setting.

`Situation`, once a drawn frame, an argument of `read`: driving, the replay or the
globe; the card that is up; paused; whether the window has the focus. It decides which
functions act (the bindings plan's "When") and stops the force.

Nothing else crosses. The game never asks which device; the driver never asks which
car.

### One example per device

Figures after an arrow follow today's formulas where one is named; the tap's level,
the stick's limit and the torque are for illustration.

```
A KEY, the up arrow, tapped for about 95 ms
 keyboard    → Sample { edges: [(ArrowUp, down)] }, two frames on: [(ArrowUp, up)]
 file        → ArrowUp is `throttle`
 merge       → the seat's pedals come from the keys; raw.throttle 1, then 0
 step ×95    → taps::Channel(throttle).step(feel.throttle, down, 1 ms, pace 1.0) rises to 0.18,
               min(0.18, the traction aid's ceiling)
 Controls    → throttle 0.18;  Actions.from.pedals keyboard
```

```
A STICK, pushed half left at 90 km/h
 gamepad     → Sample { values: [(LeftStickX, −0.50), …] }
 file        → `left_x` is `steer`; settings: deadzone 0.08, curve 0.5, flick on
 merge       → raw.steer −0.50, raw.analog_steer
 step        → span::scale(−0.50, 0, 1, 0.08) = −0.457 → curve::power(−0.457, 0.5, 1.0) = −0.21
               × the stick's limit of today (25 m/s, car.rear_alpha, car.full_lock_deg, car.wheelbase_m) ≈ 0.25
 Controls    → steer −0.05;  Actions.from.steer gamepad
```

```
A WHEEL WITH FEEDBACK, a G29 turned a quarter right, the car pushing back
 wheel       → Sample { values: [(LeftStickX, 0.20), (RightStickX, 0.31), …] }
 file        → `rim` is `steer`; settings: rotation 900°, rotation for full lock 612°
 step        → 0.20 × 900 / 612 = 0.294 (`wheel::wheel_to_steer`); the hands are the shaping
 Controls    → steer 0.294;  Actions.from.steer wheel
 CarFeel     → steer_torque_nm 3.1, speed 21, rear_alpha 0.01, resets 4
 feedback    → Feedback { force: ffb::feel(…, the file's settings, takes.peak_nm).target, range_deg: 900 }
```

```
A REMOTE DRIVER through the control channel       A SCRIPT (autodrive, a self-test)
 remote  → Sample { values: [(steer, 0.2), (throttle, 0.5)] }   game → scripted.set(RawInput { steer: 0.2, … })
 file    → `remote.json`: each value is its function           step → the same shaping → Controls
```

## The rules that keep it clean, each with its check

Each check is a test in `controls/rules.rs` that searches the sources, unless said, and
holds from the stage named.

| Rule | Check | From stage |
|---|---|---|
| A kind's base law drives alone; every aid is a layer on top. | Each kind's shaping has one base law (keys or stick to the wheel) and its aids (the steering limit, the catch in a slide, flick steering, the traction aid) as separate steps, each switched by a setting: in the device's file, and the traction aid by the player's own, with its figures in `aids.json`. A test per kind drives its recorded patterns with every aid off and with each one on alone. | built |
| One kind is changed on its own. | A change to how keys, a stick or a wheel behaves touches that kind's shaping file and its device file, nothing else: no kind's shaping file imports another's, and each kind's recorded patterns are a test of their own, so a change to the keys leaves the stick's and the wheel's tests untouched. One test stands between two kinds while their figures are equal: `the_flick_starts_from_the_keys_rates` records that the stick's flick starts from the keys' rates, and is deleted with the first retune of either. | built |
| The game never reads a device. | `sim.rs`, `sim_car.rs`, `main.rs`'s `step_physics`, the recorder and the rewind take input only as `Controller`, `Actions`, `m7_physics::Controls`. | built |
| | No key is named outside `controls/` and `keymap.rs` (key names): the game asks by function. | built |
| | No button, axis or touch type is named outside `controls/` and `ios_pad.rs`. | 5 |
| No device knows a car. | Nothing under `controls/` imports `cars`, `sim`, `sim_car`, or a car's parameters; the roadster's lock, on which the keys' and the stick's rates are calibrated, is a constant of the shaping (`BASE_LOCK_DEG`) that a test holds to the car's file. | built |
| Shaping is written once. | `shaping.rs`, `response.rs` and the key-feel trial module are gone; each piece's name is defined once in the sources. That a kind's file holds only its own laws is the reviewer's read. | built |
| Every parameter is in a file, with a default. | For each kind, the settings its shaping reads equal the keys of `settings` in the game's file for it, both ways (`controls/figures.rs`). | built |
| A saved file is complete. | A player's file written by the game has every section and every figure of the game's, and is read back before it is written (`controls/settings.rs`). | built |
| Proven layers underneath, a device's own protocol last. | The table of kinds is the list; `hidapi` is used by one file, `ffb/classic_hid.rs`. | built |
| Same input, same drive. | The self-test prints the same lines (it goes through `Scripted` and the same shaping: the keyboard's *rates* and the stick). The *taps* kind gives the key-feel page's figures on its recorded patterns (`tools/keyfeel/port-vectors.json`). | built |

## The keyboard's shaping: the key-feel model

Agreed on 22 December 2026 with the session that wrote it (`tools/keyfeel/`, its port
`keyfeel.rs` on branch `keyfeel`):

- The port moves to `controls/shaping/` with its recorded patterns and their test:
  `Channel`, `Params`, `Keys` into `keyboard.rs`'s *taps*; its `interp`, `inverse`,
  `steepest` become `curve.rs`; its `follow` becomes `rate::follow` with the cap as an
  argument. `Channel::step(params, down, dt, pace)` is called once a physics step, as
  the page calls it once a millisecond.
- Its parameters are the object the page saves, as it is: top level `version`,
  `wheel_full_deg`; per control `full`, `press`, `release`, `level`, `train`,
  `follow_up`, `follow_down`, `train_gap`, `stamp_after`, `average`, `hold_wait`,
  `hold_gain`. The page's own fields (`fast_rate`, `slow_rate`, `heavy_tap`,
  `measured_taps`) are kept in the file and not read by the game.
- The lab's finding, 22 December 2026: the base steering law must be drivable alone,
  with the aids as layers on top; the game is driven with the aids off. It is the rule
  above, for every kind.
- The keyboard has two kinds: *rates* (today's speed-scaled rates with the free-wheel
  return, its figures unchanged) and *taps*.
- From the car's side the model takes three separate inputs: the steering limit at
  this speed and ground, where the keyboard's file asks for it; a pace that scales how
  fast the control moves without touching tap timing (2 × `wheel_full_deg` / the car's `wheel_turn_deg`, and from
  stage 7 the wheel's diameter); and the traction aid's ceiling on the throttle.
- A key's edge reaches the model at the first step of the frame it was read in. The
  engine's keyboard input carries no time, so a tap's length is known to the drawn
  frame (17 ms at 60 frames a second; the measured light taps are 55 ms ± 20). A tap
  that starts and ends between two reads counts as down for half that frame's steps:
  an assumption, to be tried at the keyboard.

## Stages, by device (each merges and is tried alone)

Each stage ends with its own targeted checks; the full list runs once before review.
Built: the two interfaces with today's reading behind them, `controls/shaping/` with
today's figures, every shaping figure in its device's file, stage 1: the feel of every
kind as a table (the keyboard's, the gamepad's, the wheel's, the driving aids') shown in
the drawer, saved whole and set over the control channel, and stage 2, the keyboard's
bindings: the file with its layouts, fixed and reserved keys and its check; the driver's file
and the merge into seats; the Keyboard tab with a column per layout; the player's file whole,
figures and keys, through one writer; the keys of `controls.json` moved to it once; and every
key named on the screen asked for by its function.

| Stage | Delivers | The player sees | Size, added |
|---|---|---|---|
| 1. Feel tables | The gamepad's, the wheel's and the aids' figures as tables in the keyboard's form: 47 figures (39, 2 and 6) with name, unit and range; each device's feel group; each saved whole | every shaping figure of every device is a slider, and can be set while driving | 800 to 1,100: the rows 370 to 450, the three files' saving and the group drawn per device 200 to 300, tests 150 to 200, the manual's tables 90. Estimated from the keyboard's 17 figures, 921 lines with the mechanism |
| 2. The keyboard's bindings (built) | The file form with layouts and its check; the keyboard's file with its two layouts and its fixed keys; the driver's file, with the policy that gives everything to player 1; layouts read one by one and merged into a seat; the bindings group drawn from the device; today's saved keys read once | the Keyboard tab drawn from the file, a column per layout; saved keys are a file. Two players on one keyboard is a change of the driver's file, proven by a test with two seats | 2,600 to 3,300: code 1,500 to 1,900, tests 900 to 1,200, data 120, docs 100. It carries what the later stages share: the form, the check, the library, the merge, the driver's file |
| 2b. The wheel's own return | The steering column's torque on the car's side each step; each car's steering inertia and friction at the column, with their basis; one shared piece, the wheel's own run: while the column's torque points towards what is asked, the wheel gathers speed by that torque less friction over the inertia, and the steering moves at the faster of the hands' pace and that run, stopping at what is asked. Against the tyres' pull the hands hold their pace, as today. The law is chosen in the device's file (`hands`, the frozen files'; `wheel`, the game's). Measured first: the torque's sign and size in a held slide, that the loop is steady at 1 ms, and the time to the asked lock for a countersteer let go and a turn out with the tyres' pull, under today's law and this one, with a turn-in shown unchanged | a countersteer let go on the stick comes back to the car's line as a real wheel does, faster with speed; turning against the tyres' pull is as before | 550 to 750, 8 tasks. The keys take the same piece by one entry in their file once their return is settled at the keyboard |
| 3. The gamepad's bindings | The gamepad's file with its controls and its layout in place of the table in code; capture of a button, a trigger and a stick in the same rows; a gamepad stays a gamepad when rebound | a gamepad's buttons can be changed, by the same rows and click as the keys | 1,300 to 1,700 |
| 4. A wheel's defaults | A file per known wheel and system, found by the device's ids, with its controls and layout; a wheel is one because its layout binds steering; the capture stays for a wheel without a file | a known wheel works its buttons when plugged in | 1,100 to 1,500; tried with a wheel in the hands |
| 5. Touch | The touch layer's controls and its menu's rows through the function list and a file | the touch layer as it is | 900 to 1,300 |
| 6. Names | `name(function, player)`: the hints, the help card and the tabs print the control in that player's hands | "L3 to start" with the wheel, "d-pad down to start" with a gamepad | 900 to 1,300, from the 20 places and 70 help rows counted in the bindings plan |
| 7. Feedback | The way up through the driver: force to the wheel that steers, rumble to a gamepad, the steering wheel's diameter in each car and the hands' pace from it, the steering limit as each car's data | force on the wheel that is steered; rumble; a big wheel turns slower | counted by its plan (`ffb/mod.rs` is 635 lines today) |

Stage 2b is the first piece of stage 7's way up, built where it is felt first.

Stages 2 to 5 together are 5,900 to 7,800 lines, the bindings plan's 6,400 to 7,800 for
all four devices at once, now cut by device. Each takes out the code it replaces:

| Stage | Leaves today's code |
|---|---|
| 2 | `keymap.rs`'s list of actions, defaults and saved form (347 lines counted), the fixed keys read directly (23), the keyboard's part of the reading in `input.rs` |
| 3 | the gamepad's table and its reading in `input.rs`, the Controller tab's rows of its own (278), the gamepad's half of the name test that tells a wheel from a gamepad (a device with no file of its own is a gamepad from here on; the wheel names go with stage 4) |
| 4 | `wheel.rs`'s list of functions and saved form (202), the built-in guess for one wheel on one system |
| 5 | the touch layer's own lists of controls, buttons and menu rows |

Stage 4 is the wheel plan's stage 2 (`2026-12-19-wheel-ffb-design.md`, "Profiles, axes
only", issue 128) and owns it: a wheel's file, its settings, loading and saving a profile.
The wheel plan's stages 3 to 5, a force backend per system, build on stage 7's path.

Every file of these stages is read through `data_file.rs`: a mistake is named with the
file, the line and the field. The response curves and the wheel's rotation, which are one
setting for every gamepad and every wheel in `controls.json` today, move into their
device's file with that device's bindings stage.

Not known: whether the gamepad layer's rumble reaches every controller; how short a tap
the engine's keyboard input delivers on each system; whether the input layer hands a
reconnecting device over as the same instance.

## What today's code already fits, and what it does not

Read at e56cabe on `controls-keyboard-feel`; the feel figures' row at stage 1 on
`controls-feel-tables`; the function, layout, player and driver rows at stage 2 on
`controls-keyboard-bindings`.

| Concept | Fits | To come |
|---|---|---|
| function | one table with key, scope, when, title and help words (`controls/function.rs`) | one more list lives beside it and is mapped onto it: the wheel's `wheel::Func` (stage 4) |
| device | each kind's shaping in a file of its own; a device file's header, reader and check of figures (`device_file.rs`); the gamepad's built-in map as one table (`input::PAD_MAP`) | a device is not yet a thing of its own: keyboard, gamepad, wheel and touch are read in one function (`input::gather_input`), with no id and no word on what each can receive |
| layout and binding | the keyboard's rows, slots, capture and conflict check (`keymap.rs`, the Keyboard tab): the model for every device; its two columns are the two layouts of its file (`controls/bindings.rs`), where a key stays in the one it is given in, and its fixed keys are read from there by function | three stores and three forms: the keys in the keyboard's file, the gamepad's in code, a wheel's profile in `controls.json`. A gamepad given a binding is read as a wheel |
| feel figure | every shaping figure in its device's file, a player's copy whole; every kind's as a table with name, unit and range, read by the file, the drawer and the control channel (`controls/figures.rs`, stage 1) | the response curves and the wheel's rotation are one setting for every device of a kind |
| player | the aids are the player's, on the simulation (`Sim::aids`) | one seat, a single resource (`controls/seat.rs`), filled with the first player's reading; the aids' figures are handed to every car as one set |
| driver | the seat and its record of a frame (`Actions`), a controller per car, the shaping apart from the devices, rules kept by tests (`controls/rules.rs`); the keyboard's layouts given to players by the driver's file (`assets/controls/players.json`) and merged per seat (`controls/driver.rs`) | the other devices are not in that file and are player 1's: the pad in use is the most recently used (`wheel::pick_pad`), a wheel is told from a gamepad by its name until bound |
| game and car | the game takes `Actions` and `Controls` only; the car's side goes up each step (`CarSide`) | the force feedback finds its own device and builds the car's feel itself (`ffb/mod.rs`); hints and the help card carry control names in their own text |

## Open

- **A wheel and the car's own turns.** Today every car reaches full lock at the same
  rotation (612°, a setting). With the car's side a wheel can follow each car: the
  bus's four turns on a 900° wheel then reach five eighths of its lock. Recommended:
  follow the car where the wheel has the rotation, the setting otherwise, in stage 7.
- **The steering limit: by speed and kind of ground, as data.** Each car has its own
  table, `cars/<car>/steer_limit.json`, handed up on the car's side; the driver
  applies it where the device's file asks for it. What is built keeps today's two laws and
  figures, so no feel and no self-test line changes. Stage 7 brings the table and the
  ground with today's behaviour: the limit on for keys and stick, the stick keeping
  the tail's angle as its allowance, loose and soft ground given the paved figures
  until they are driven. Every car's first table is sampled from today's keys' law at
  its own lock, which changes the self-test's lines once.
- **Which kind the game's keyboard ships.** *Rates*, today's, until *taps* has been
  driven in the game; *taps* is one setting away and takes the limit as *rates* does.
- **The hands' pace from the wheel's diameter** changes how fast keys and stick turn
  the wheel on every car but the one the rim speed is fixed on, so those cars'
  self-test lines change once. Recommended: fix it on the roadster's wheel at today's
  800 degrees a second and show the other cars' new figures.
- **Two paces for the steering keys**, turning in and coming back, and whether coming
  back is the hands or the front wheels' own return: to be settled at the keyboard,
  with the key-feel page.

## Non-goals

Split screen itself and how players join; network play;
pedal feel for a car, until a car has the figures; a recording of input fine enough to
replay a drive step for step.
