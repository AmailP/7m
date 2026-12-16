# Changelog

## Unreleased

- The city car you drive has clear glass: its side windows and rear window are cut out
  of the paint behind them, so the cabin shows through every window, and all its glass
  has a light tint instead of the dark one. Parked city cars are unchanged.
- Hatchback 4x4 cockpit: the road and the cones ahead no longer show through the car
  between the dash and the bonnet, or beside the feet of the screen pillars. The dash top
  now runs forward to the foot of the screen, following the bonnet's curve across the
  car, and the pillars' feet are lined inside.
- `7m --help` lists every option, by group: its argument, what it does, the values it
  takes (cars, scenes, each scene's `--at` names, each car's setups, the drawer's tabs,
  cameras, qualities, ...), its default and an example. A wrong command line (an unknown
  option, a missing or wrong value, an option twice, an `--at` name the scene does not
  know, a `--setup` the car does not have, a road scene not baked) stops 7m with a message
  naming the problem and the valid choices, exit status 2; before, most of these were
  ignored and the game started anyway.
- The start chosen with `--at` stays the start for the run: changing cars (O, the
  drawer's Car row) and Backspace put the car there, not at the scene's own start. On
  another scene the car starts at that scene's start; back on the first, at the chosen
  one.
- A car hitting a guard rail, barrier or wall from the side no longer rides up and over
  it on ground that falls towards it (the hatchbacks, tall from sills to roof, could go
  through a rail this way).
- A fourth car to drive: the cup hatchback, a five-door front-drive supermini of about
  2000 prepared for one-make club racing (stripped, caged, 1.6 eight-valve, five gears,
  open differential, twist-beam rear with a bar inside, slicks). O cycles roadster,
  hatchback 4x4, city car, cup hatchback; `--car cup-hatchback`, `?car=cup-hatchback` on
  the web, or the drawer's **Car** row. Drawn from its parked prop with the wheels where
  the physics puts them (the inside rear goes light in a hard corner). Its own
  cockpit: bare metal in the livery's colour, the cage, a deep-dish wheel that turns with
  the steering, one large rev counter with five shift lights, a tall lever that follows
  the gearbox. Dials (240 km/h, 8000 rpm, red from 6900), a harder four-cylinder note,
  cameras, contact outline, setups (folder `cup-hatchback`). The Car row (all saved in
  `car.json`) has **Tyres** (slicks or road tyres), **Engine** (cup 130 bhp or free
  intake 168 bhp; L swaps them too) and **Livery** (any palette colour); `--tyres`,
  `--engine`, `--livery` for one run. New tunables: its tyre pressures and
  **Rear bar in the beam**; brake bias defaults to its rear valve's 93 % front. The
  control channel's `set_tyres` and `set_engine` take its sets and engines. The keyboard
  traction aid watches the front wheels on this car (it watched only the rear ones). The
  self-test drives it: launch with and without the aid, slalom, a stop from 80 km/h, a
  constant-radius lap with the inside rear's height off the road, the speed bump and kerbs with the
  underbody's clearance.
- Groundwork for iOS: the game compiles for iOS, and `scripts/package-ios.sh` bundles it
  as an app for a device or the simulator. On iOS the files live in `Documents/7m/` (shown
  in the Files app), Esc does not quit, and there is no wheel force feedback.
- The iPad can be driven with nothing attached. The left thumb steers by sliding sideways
  from where it touched down (full lock at 220 pt, about 42 mm, linear, set from a drive
  on the iPad); GAS and BRAKE take the thumb's height on them; UP, DOWN and HANDBRAKE beside
  them; MENU, HELP, CAM, RESET and PAUSE in the top corners; ROOF on the city car. Steering
  and a pedal work together, and a finger the system takes lets its control go. A touch
  menu (it pauses the game) picks the car and the scene, starts the replay, and has the
  4x4 lever, the traction aid, the engine, the sound, neutral, back to the start and the
  help. A replay bar (play, scrub, speed, exit) stands in for the telemetry panel, and a
  help picture labels the controls on the first start (`touch.json`). The HUD is scaled to
  the screen and kept in its safe area; the g-g panel and the setup drawer are left out.
  A controller paired with the iPad is read through Apple's GameController framework and
  drives as on the computer; its Menu button opens the touch menu (d-pad, A, B). `--touch`
  and `--touch-menu` show all this on a computer, for pictures. The new dependency is
  `objc2-game-controller`, iOS only. Driven on one iPad Air 11-inch; not tried on an
  iPhone. On iOS 27 the build script stamps the app with an earlier SDK version so that
  it starts there (the scene life cycle is not done yet). The
  drawer's Car row now logs the change of car, as O does.
- New default keys: the arrows or W A S D drive, Space is the handbrake, K or E shifts up
  and M or Q shifts down. The engine swap moved from E to L, the engine sound from M to V
  the screenshot with notes from K to I (F12 still works) and the next scene from N to G.
  N now selects neutral at once, as clicking the gamepad's right stick does. R, Backspace,
  C, B, F, P and T are unchanged.
- The keyboard can be remapped: the setup drawer's new **Keyboard** tab lists every action
  with its one or two keys; click a slot and press a key. A key that another action has is
  taken only after a confirming click, the driving controls always keep a key, H, F1,
  Tab, Esc and the F keys stay fixed, and **Reset to defaults** brings the layout back.
  Saved in `controls.json` under `"keyboard"` (files without it get the defaults). The help
  screen, the HUD and the telemetry panel show the keys as bound.
- A third car to drive: the city car, a small rear-engined two-door of the 1960s (499.5 cc
  air-cooled twin, 18 CV, four gears without synchromesh, swinging arms behind). O cycles
  roadster, hatchback 4x4, city car; `--car city-car`, `?car=city-car` on the web, or the
  drawer's **Car** row. Gear changes are made for it by default (double declutching, one
  to two seconds each, shown on the HUD stage by stage; a change that would over-rev the
  engine is refused and the HUD says so); **Gear changes: by hand** in the Car row (or
  `--no-shift-assist`) leaves the lever to you, with the dogs grinding when the speeds do
  not match and the HUD showing the speeds to match. Its own cabin: a dashboard in the
  body's colour, one round speedometer on the column whose needle shows the speed, a thin
  two-spoke wheel, a floor lever that follows the gearbox; six paints (Car row, or
  `--paint NAME`). Its own engine note (one even pulse per revolution, from the engine's
  firing intervals), dials (120 km/h, 6000 rpm), cameras, contact outline, setups (folder
  `city-car`) and tunables: tyre pressures front and rear, and two sets of tyres (radial
  or cross-ply) in the Car row. The control channel has `set_tyres`, and its status
  reports the tyres, the assist and a change in progress. The replay now records up to
  28 suspension links per frame (the city car has 28), so a frame is about 620 bytes.
- A second car to drive: the hatchback 4x4, a small 1980s three-door hatchback (965 cc,
  48 CV, front drive with part-time four-wheel drive, struts in front, a leaf-sprung rigid
  axle behind). O switches car (also the **Car** row in the drawer's Engine & setups tab,
  or `--car roadster|hatchback-4x4`, `?car=` on the web); the choice made in the game is
  remembered (`car.json`). X (D-pad down on a gamepad) moves its 4x4 lever, shown on the
  HUD as "4x4 in / out". Its own dials, engine note, chase and left-hand-drive cockpit
  views, steering (about 3.5 turns lock to lock), contact outline and setups (in a
  `hatchback-4x4` folder in the setups folder); the drawer and the MCP tools list only
  the tunables it has. The engine key is the roadster's only. Its cockpit has a thin
  two-spoke wheel low enough to see the bonnet over, a binnacle with two dials and door
  mirrors with their glass; it wears block-tread off-road tyres, its leaf springs and
  propeller shaft follow the rear axle, and paused replays draw all of its links.
- `telemetry.csv` gains a `car` column, and `7m --where` checks half that car's track
  either side (older recordings: the roadster's). The translucent and frame views rebuild
  the frame at most 60 times a second of driving instead of every frame.
- The city car's fabric sunroof opens: J (remappable, **sunroof open / closed** in the
  Keyboard tab), the drawer's **Car** row (**Sunroof: closed / open**) or
  `--sunroof open|closed` for one run. The cloth folds back in a little over half a
  second into a thick stack across the rear edge of the opening; open, the roof has a
  real hole edged in the body's colour, the sky shows through it from the driver's seat
  and daylight falls on the seats and the dashboard. Remembered with the car's other
  options in `car.json`; the key does nothing on the other cars. The replay does not
  record the roof and shows it as it is now. Closed, the car is as it was, and the parked
  city cars are unchanged.

## 0.2.1

- Real road: a few small 4x4 hatchbacks (the three-door hatchback's raised sister, with its bumpers, side bands, mud flaps and rear axle) parked in the towns, added to the vehicles already there.
- Gamepad: the stick turns the steering wheel no faster than hands can (800 deg/s of steering wheel, about 0.4 s from straight to full lock), with the input aids on or off.
- Removed the short early test road scene (`ss113`); Tusa to Cefalù is the real-road scene.
- Gamepad: flick steering, on by default. A quick flick of the stick to the edge now turns
  the wheels steadily at the keyboard's rate for as long as it lasts and lets them come
  back like a released key, so a short flick is a small correction instead of a
  near-full-lock jab; small and slow stick movements stay proportional, and catching a
  slide is unchanged. A switch in the Controller tab (F2), "flick steering", turns it off
  (saved in `controls.json`).

## 0.2.0

- The game is now called just "7m" (it was "7m: Parking Lot Drift").
- Windows package: one-click launchers for the road and the parking lot, a short how-to, and "Send my notes", which packs the notes folder into one zip to send.
- Real road: 29 km of the SS113 coast road from Castel di Tusa to Cefalù, baked from open
  map and lidar data and streamed while driving, with Castel di Tusa's streets, station
  and car parks drivable. The scene is inside every package (credits: `SCENE-LICENCE.md`).
- Windows build (64-bit, zip).
- Graphics quality presets (`--quality low|medium|high|auto`) with a frame-rate governor,
  and `--bench`.
- Parked vehicles in the villages, screenshot key (K or F12) that records where the view is.
- Notes on screenshots: after K the game holds still; click the picture to pin numbered notes,
  saved with the picture, a pinned copy and the ground point of each note to `7m-notes` on
  the Desktop.
- Web build (experimental).
- New help screen (H, F1 or Start): a centred card with the keys in sections, drawn as
  keycaps, and the scene credits.
- The speed is now a dial beside the rev counter, as on the car's dash.
- Setup drawer: the "Changed from default" list puts each value under its name, so long
  names no longer run into the values.
- The README is now short; the details moved to `docs/manual.md`, `docs/real-roads.md` and
  `docs/developing.md`.

## 0.1.0 (2026-12-11)

First public release.

- Parking-lot drift game with sim-level physics: RK4 at 1 kHz, flexible spaceframe
  (FEM, reduced to its lowest elastic modes), link suspension, Magic Formula tyres with
  enveloping contact on 3D ground, engine, clutch, gearbox and limited-slip differential.
- Two engines (2.0 l / 180 bhp and 1.6 l / 135 bhp), switchable while driving.
- Keyboard, gamepad, and steering wheel with pedals (bindings learnt in the Controller
  tab); force feedback for Logitech wheels of the G29 family.
- Setup drawer with every tunable, named setups, telemetry plots, 5-minute replay.
- Live-tuning control channel (`--control`, off by default) and the `m7-mcp` server.
- User files in a per-user folder (`M7_HOME` overrides).
- macOS app bundle and dmg; Linux AppDir build script.
