# 7m

A low-fi driving game with sim-level physics. You get a lightweight open-wheel
roadster, a real 29 km coast road from Castel di Tusa to Cefalù, an empty parking lot
full of kerbs, cones and parked cars, and a car model that
is simulated rather than scripted: RK4 at 1 kHz, a flexible spaceframe chassis (FEM),
link suspension, Magic Formula tyres with enveloping contact, and an engine, clutch,
gearbox and limited-slip differential. Every slide comes out of the physics.

![Mid-drift on opposite lock, with the telemetry panel open](docs/img/drift.png)

A 30° power slide held on the throttle at 36 km/h. The telemetry panel (F3) shades the
time the rear has been sliding; the tyre marks and the SLIDE tag come from the same data.

![Chase view](docs/img/chase.png)

## Download and first run

Version 0.2.0 is built for macOS on Apple silicon, for Linux (x86_64 and aarch64) and for
64-bit Windows. Every package includes the Castel di Tusa to Cefalù road scene (credits
and licence: `SCENE-LICENCE.md`).

### macOS

With [Homebrew](https://brew.sh):

```bash
brew install --cask baol/tap/7m
```

Or by hand: open `7m-0.2.0-macos-arm64.dmg` and drag **7m** to Applications.

Either way, the app is not signed with an Apple developer ID, so macOS blocks the first
start. Allow it once, in a terminal:

```bash
xattr -dr com.apple.quarantine /Applications/7m.app
```

or try to open 7m, then go to System Settings > Privacy & Security and choose
**Open Anyway**.

### Linux

1. `chmod +x 7m-0.2.0-linux-x86_64.AppImage` (or `-aarch64`), then run it. A Vulkan
   driver for your GPU is needed (Mesa's `mesa-vulkan-drivers` on most distributions).
2. For a steering wheel with force feedback, install the udev rule once and replug the
   wheel:

   ```sh
   sudo cp packaging/linux/70-7m-wheel.rules /etc/udev/rules.d/
   sudo udevadm control --reload && sudo udevadm trigger
   ```

   The rule (also inside the AppImage, under `usr/share/doc/7m/`) gives the logged-in
   user access to the wheel's input and hidraw devices.

### Windows

Unzip `7m-0.2.0-windows-x86_64.zip` anywhere and run `7m.exe` from the unzipped folder
(keep the `assets` folder beside it: the road scene is in there). Windows 10 or 11 with a
DirectX 12 or Vulkan graphics driver is needed.

The program is not signed, so SmartScreen may show "Windows protected your PC" on the
first start: choose **More info**, then **Run anyway**. A console window with the game's
log opens next to the game window.

## Controls

Press H or F1 in the game for the same list.

### Keyboard

| Key | Action |
| --- | --- |
| Up | throttle |
| Down | brake |
| Left / Right | steer |
| Space | handbrake |
| A | shift up |
| Z | shift down (1 -> N -> R) |
| R | reset the car where it is (on a road: in the nearest lane) |
| Backspace | back to the start, reset the cones |
| N | scene: parking lot / SS113 / SS113 Castel di Tusa - Cefalù (only the baked ones, see "Real roads") |
| C | camera: chase / cockpit / orbit / top-down (mouse drag and wheel orbit) |
| E | engine: 2.0 l / 180 bhp or 1.6 l / 135 bhp |
| T | input aids on / off |
| F | frame flex exaggeration x1 / x20 / x100 |
| B | body: solid / translucent / frame only |
| M | engine sound on / off |
| P | pause and replay (P again: back to the live car) |
| F3 | telemetry panel |
| Tab | setup drawer (also the SETUP handle on the right edge) |
| F2 | controller setup (bind a steering wheel and pedals) |
| K or F12 | screenshot with location: saves the picture and a `.txt` saying where the view is (scene and its file, car, camera, a `--shots` line that redraws it) to `screenshots/` in the user data folder, and copies a one-line location to the clipboard to paste in a chat (web: the line only); then note mode, see below |
| H / F1 | help overlay |
| Esc | quit |

After K or F12 the game holds still on that frame in note mode: click the picture to drop a
numbered pin and type a note next to it (Enter keeps it; click a pin to edit it; an empty
note removes the pin), Esc when done (or K again). Nothing is lost: the drive (or the
replay) goes on exactly where it was. With at least one note, the picture, a copy with the
pins and their texts, and a `.txt` (the screenshot's, plus each note with its pixel and the
ground point under it: where the camera ray meets the terrain, buildings and walls not
counted) go to `7m-notes` on the Desktop (`$M7_HOME/7m-notes` when `M7_HOME` is set; the
data folder when there is no Desktop); a toast says where. The web build copies the notes
with the location line instead.

The keyboard goes through input shaping: steering speed depends on road speed and the
wheel self-centres, pedals ramp. With aids on (T), the throttle key backs off when the
rears spin up.

### Gamepad (Xbox layout)

| Control | Action |
| --- | --- |
| left stick | steer |
| RT | throttle |
| LT | brake |
| B or RB | shift up |
| A or LB | shift down |
| X | handbrake |
| Y | camera |
| Back / View | reset the car where it is |
| Start / Menu | help overlay |

The stick and both triggers have a progressive response by default: half travel gives
about a quarter (24 %), three quarters about half (51 %), and the full value comes only at
the end of the travel. That holds with aids on or off. Each of steering, throttle and brake
can be changed in the Controller tab (F2), **Response**, like the curves tool of a photo
editor: **max** is the output at full travel (0.10 to 1.00; on the stick it limits the
request, so with aids on the largest road-wheel angle asked for at that speed, with aids off the lock) and
**curve** the shape, from 0 (linear) through 0.50 (the default) to 1 (strongly
progressive). A small plot shows the curve against the straight line, with a dot at the
current stick or trigger position, and the read-out gives the output at half and three
quarters of the travel. The output is `max x ((1 + k)^x - 1) / k` with `k = 100^curve - 1`
(x the travel 0..1, steering mirrored about the centre):

| curve | k | half travel | three quarters |
| --- | --- | --- | --- |
| 0 | 0 | 50 % | 75 % |
| 0.25 | 2.2 | 36 % | 63 % |
| 0.50 | 9 | 24 % | 51 % |
| 0.75 | 31 | 15 % | 40 % |
| 1 | 99 | 9 % | 31 % |

The keyboard is not affected. **reset to defaults** brings the controller back to curve
0.50 and max 1.00.

With aids on (T) the stick is a steering angle, like hands on a wheel: centred holds the
front wheels straight, and full stick is a little more wheel than the car can use at the
current speed: the road-wheel angle for a 1.2 g corner plus 6 deg for the tyres' slip up to
100 km/h, the 6 falling to 2.5 at 170 km/h and 2 at 200 so that a full-stick flick does not
set the car swinging (full lock up to about 25 km/h, 11 deg at 60 km/h, 8 at 100, 6 at 130,
3 at 170; just past the grip peak up to about 110 km/h, short of it above), reached in about
0.1 s. Hands off, the car therefore runs straight and its
front axle keeps damping its yaw. Two things change that, both what a driver's hands do:

- When the tail slides (rear slip angle past 4 deg, fully from 8 deg) the hands go light
  and the caster turns the wheels towards the front axle's path: opposite lock by itself.
  The stick then sets how far the front tyres point away from that path (their slip
  angle; full stick is 9 deg into the turn), so a held stick still asks for a corner or a
  drift angle at any slip. The extra lock for this is always there (the limit grows by
  the tail's slip angle when the stick points against the slide).
- The hands catch the car's rotation relative to its path (the body-slip rate): 4 deg of
  steering against each rad/s of it. In a slide that unwinds the countersteer as the car
  swings back, so a slide is caught without a tank-slapper; in normal driving it acts
  only at speed (fading in from 90 to 180 km/h), where the car's own yaw damping is low.

As a formula, with `w` the slide weight (0 below 4 deg of rear slip angle, 1 from 8 deg),
`c = 4 deg x body-slip rate` and `a` the front slip angle, the road wheels move at
`rate x (target - angle)` towards `target = (1 - w) x (stick x limit + c x fast) +
w x (angle + 9 deg x stick + c - a)`, where `fast` fades from 0 at 90 km/h to 1 at
180 km/h and `rate` is 12 /s, in a slide `12 x (59 km/h / forward speed)^2.5` above
59 km/h (forward speed is along the car, so in a drift it stays near 12 /s). Below
walking pace the stick is a plain steering angle. With aids off the stick is a raw
steering angle up to full lock. Keyboard keys keep working while a gamepad is connected.

The keyboard and stick limits are road-wheel angles, so a setup with a longer steering
rack (more lock) gets the same steering on the keyboard and the stick at speed and its
extra lock only when parking or for opposite lock.

### Steering wheel and pedals

Press F2 (or open the drawer's Controller tab). Each detected device shows its live raw
axes and buttons and a **bind** button per function: steering, throttle, brake, clutch,
shift up, shift down, handbrake, reset, camera. After **bind**, move the control: for an
axis the one that moves most is taken with its rest and full positions (release, press
fully, release; for steering: centre, turn fully right, back to centre), so pedals that
rest at either end and inverted axes just work. For a button, the next press is taken.
Each binding has an invert toggle and a deadzone. On Linux, a device whose name contains
"G29" or "Driving Force" starts with a built-in guess you can rebind.

A wheel has no input shaping and no aids: the wheel angle maps 1:1 to the car's steering
("wheel range" 900 deg and "rotation for full lock" 612 deg by default, about 1.7 turns
lock to lock), the pedals are linear (optional brake gamma), and the clutch pedal drives
the clutch directly (the automatic clutch still works with the pedal up). The
**Response** section (see "Gamepad") edits the bound wheel and pedals while they are
connected (it says which device it edits, and the gamepad stays selectable); for them it
starts linear with max 1.00, and stays so unless you change it. The curve applies to the
steering fraction of full lock and to each pedal after the brake gamma.

Bindings, wheel settings, force feedback and response curves are saved in `controls.json`
(see "Where your files live") half a second after a change. Response curves are under
`"response"`: `{"gamepad": {"steer": {"max": 1.0, "curve": 0.5}, "throttle": {...},
"brake": {...}}, "devices": {"<device name>": {...}}}`. A file without that key loads with
the defaults; any keys the game does not know are kept.

Force feedback works with Logitech wheels that speak the classic Logitech protocol: G29,
G27, G25, Driving Force GT and Driving Force Pro (G920 and G923 use a different protocol
and are not supported). The force is the simulated steering torque from the tie rods,
plus a small vibration while the rear axle slides ("slide rumble"). To turn it on:
Controller tab, **Force feedback**, **Test direction**. The wheel pulls a little left,
then right; answer **felt left then right** or **reversed**. Until confirmed it stays
off. Strength, torque gain, damping, minimum force and slide rumble are saved per wheel.
The force is zeroed while paused, during a reset, when the window loses focus and if the
frames stop. Quit with Esc: if the game is killed, the wheel may keep its last force until
it is replugged.

## Setup drawer

Tab opens the setup drawer while you drive. It has one tab per group (Tyres F, Tyres R,
Springs & dampers, Roll & alignment, Differential, Brakes, Aero & steering, Driveline,
Frame) plus **Engine & setups** and **Controller**. Each row has a slider, fine - / +
buttons and a reset (R); values that differ from the default are yellow. Rows tagged
`rebuild` rebuild the car model (a brief hitch), so a slider drag on them applies when you
let go. **Engine & setups** switches the engine, resets the whole setup, saves and loads
named setups, and shows where your files are, with a button that opens the setups folder.
It also holds the **graphics quality** row (see "Graphics quality and frame rate").

### Setups

The default setup is tuned for the parking lot. Two setups are built in, each a few
changes on top of the default:

- **road**, for the real roads, which are bumpier and faster;
- **drift**, for holding long drifts in the parking lot.

Load one from **Engine & setups** in the setup drawer (built-ins are tagged `built-in`),
over MCP (`load_setup`, name `road` or `drift`), or at start with `7m --setup road` or
`7m --setup drift`. A saved setup of yours with the same name takes its place. When you
start on a real road with the default setup, a short note says `road` is available; the
game never switches setup by itself.

Both are simulation results: they were checked headlessly against the default (the
tests and evaluators named below), not driven by a person.

**road** changes five values:

| Value | Default | road | Why |
| --- | --- | --- | --- |
| Front spring rate | 21000 N/m | 24000 N/m | the front no longer reaches its bump stops over the road's dips (2.1 % of the time on the test stretch with the default, 0.0 % now) |
| Front bump-stop gap | 40 mm | 45 mm | the same, with margin: the result no longer hangs on the exact spring rate |
| Front rebound damping | 3800 N s/m | 3000 N s/m | wheels drop back into dips faster, so the tyre load varies less (front damping ratio in rebound 1.01 to 0.75) |
| Rear rebound damping | 3300 N s/m | 3000 N s/m | the same at the rear, kept near 0.65 of critical (0.73 to 0.66) so the body still settles without a bounce |
| Brake bias (front) | 0.62 | 0.66 | under hard braking the fronts lock before the rears (lowest locking pedal front 0.55, rear 0.70; default 0.65 and 0.60), so the car stays straight; keyboard braking on the 6.5 % downhill peaks at 0.4 deg of body slip (default 0.8) |

How it was checked: `road_eval.rs` drives the default and `road` over fixed stretches of
the `tusa-cefalu` scene through the game's own simulation loop (ride at 100-170 km/h, a
crest, a viaduct, a bumpy bendy stretch, braking 150 to 60 km/h downhill, cornering limits,
lift-off and keyboard provocations, a verge) and on level asphalt (heave and pitch kicks,
steering steps, pulses and lane changes at 80, 120 and 160 km/h). `road` keeps the
cornering speeds of the default (S-bend 93 km/h, sweeper 120 km/h), its body settles a
pitch kick with 5 % overshoot and a heave kick with none, and a 10 % change to any of its
values (brake bias 0.02) changes none of the results.

A weave at speed with a gamepad stick (about 1.5 Hz, worse the faster you go) was not the
setup but the stick law. It used to set the front slip angle everywhere, stick centred
meaning "zero front slip": the front wheels trailed along their path, the front axle gave
no yaw stiffness or damping, and the car swung on its rear axle alone. Slowing that law
down at speed helped on the level but not on the real road, where the owner's drive (21)
showed a growing swing hands-off at 100 km/h and a tank-slapper after a slide. The stick
is now a steering angle with caster countersteer only when the tail slides (see
"Gamepad"). Measured on the `road` setup (full-stick pulse, then hands off, on the
straights at 14450 and 1950 and on level asphalt; `stick_pendulum_report` in
`road_eval.rs`): the swing back at 80-100 km/h fell from 20-27 % of the first peak to
under 6 %, nothing grows or spins from 30 to 200 km/h, after a stick tap at full throttle
in 1st the car settles straight (largest yaw rate 1 deg/s, it used to keep turning at
12-14), a 15 deg slide at 80 km/h with the stick centred is caught without a swing (it
used to spin), and a half-stick step reaches 90 % of its lateral g in 0.26 / 0.36 s at
50 / 100 km/h (0.35 / 0.42 before). `stick_law_damped` checks it on `road` and `drift`.

**drift** changes two values:

| Value | Default | drift | Why |
| --- | --- | --- | --- |
| Rack travel (lock) | 50 mm (24.7 deg) | 90 mm (48.2 deg) | a 30-35 deg drift needs about as much opposite lock; with the default the steering runs out and the drift cannot be held at all |
| Front caster adjust | 0 deg | +3 deg | more self-centring and camber gain at lock: with the extra lock alone the held drift swings 25-37 deg and runs wide (124 m mean radius on a 20 m target); with the caster too, 28-37 deg and 56 m |

On a wheel the steering is also quicker: the same wheel movement turns the front wheels
almost twice as far. The keyboard and the stick give the same road-wheel angles as on
the default at speed. The diff, springs, dampers, brakes and tyres are the
default's; the tyre grip coefficients are untouched.

How it was checked: `drift_eval.rs` drives the default and `drift` on level asphalt (2.0
engine) with a driver model that reacts 0.25 s after a slide it did not start, controls a
drift it is driving with a 0.15 s delay, turns the hand wheel at most 700 deg/s and acts
only through the controls. Results for `drift` (the default fails all of the holds):

| Test | drift | default |
| --- | --- | --- |
| power-over in 2nd (50 km/h, 20 m circle), hands fixed: 5 to 30 deg of body slip | 2.4 s | never reaches 30 deg |
| the same with the driver: a drift that lasts, no spin | yes, 17-34 deg | no (5 deg) |
| handbrake entry at 60 / 80 km/h (3rd): rotates past 30 deg, no spin | yes / yes | yes / spins |
| drift held 8 s on the 20 m circle in 2nd (25-50 deg, mean 30-45) | 28-37 deg at 55 km/h, 79 % of lock | spins |
| fixed throttle positions that hold it | 0.50 to 1.00 | none |
| gentle lift from the drift | straight in 0.85 s, no snap back | - |

What it does not do, measured: a power-over in 1st from a tight 10 m circle at 30 km/h
only spins the inside rear wheel (the near-open diff); holding a drift in 3rd (70 km/h, 35 m
circle) and the figure-of-eight switch both spin the car with this driver model; the held
drift in 2nd runs on the rev limiter and drifts out to a wider circle than the one aimed
for. A 10 % smaller rack travel or caster (both values sit at the top of their range)
changes none of the results above. All of this is with the driver on a wheel: driving
through the gamepad stick law instead (`drift_stick_report`), the same driver model starts
slides on the handbrake (mean 19-23 deg at 60 / 80 km/h, never past straight the other
way) but does not hold a drift on the stick: in the hold it straightens up to about 5 deg
instead of holding 30-45 (with the stick law before this one it spun), its gentle lift
straightens the car, and its power-over does not start.

## Telemetry and replay

F3 opens the telemetry panel at the bottom of the window (drag its top edge to resize).
It plots the last 10, 30 or 60 s: speed; throttle, brake and steering; body slip angle and
yaw rate; front and rear slip angles; rear slip ratios; lateral and longitudinal g; the
four wheel loads; rpm and gear. Rear slides are shaded orange.

The last 5 minutes are kept in memory. P pauses the physics and turns the panel into a
timeline: click or drag on a plot to scrub, and the car, cameras and HUD show that instant.

| Key (paused) | Action |
| --- | --- |
| Space | play / pause the replay |
| Left / Right | one frame back / forward |
| [ / ] | previous / next slide start |
| Up / Down | replay speed 0.25x / 0.5x / 1x |
| Home / End | start / end of the recording |
| P | back to the live car, exactly where it stopped |

Every drive is also written to `telemetry.csv` (one row per frame, overwritten at each
start; see "Where your files live"). The last columns say where the car was: `x`, `y`,
`z` (centre of gravity, m; X east, Y up, Z south), `scene` (`lot` or `ss113`), and on
the road `road` (index), `station` (distance along that road, m) and `offset` (from its
centre line, m, positive to the right looking along the station; empty on the lot), then
`contact_n` (largest guard-rail / barrier / wall contact force since the previous row,
N). The very last three are the frame's cost: `frame_ms` (wall time of the rendered frame),
`phys_ms` and `phys_ticks` (wall time and number of physics ticks of the advance in it), so
a slow spot can be found by position afterwards. Older recordings without these columns
still replay.

`7m --where [file.csv]` lists where a recorded drive (default: the last one) left the
asphalt and what it hit:

```
off-road excursions: 1 (a wheel or the car's centre off the asphalt)
      time  road    station  side      offset      edge     speed  time off   furthest  worst
     6.5 s     0     1601 m  left      -7.36 m     8.0 m   61 km/h    5.47 s   -60.70 m  car off
impacts: 1 (recorded contact force with rails, barriers, walls)
      time  road    station  side      offset     speed   contact  peak force  peak g  speed lost
     6.5 s     0     1601 m  left      -7.36 m   61 km/h    0.08 s    228.6 kN    35.7      6 km/h
```

An excursion is located where a wheel (a point half a track width from the centre of
gravity, across the road) first reached verge or open ground; `edge` is the asphalt half
width on that side, `furthest` the largest offset reached, `worst` whether the whole car
went off. Impacts come from the recorded contact force (recordings without it: a jolt
above 2 g). On the parking lot only impacts are listed, by position.

## Not spinning

- Listen to the tyres. They are silent in normal driving; a broadband scrub means you are
  nearing the limit, a squeal means you are past it. The rear tyres sound lower than the
  fronts, so you can hear which end is going.
- Watch the HUD: **SLIDE** appears when the rear axle slides (above 15 km/h). That is the
  moment to unwind the steering and ease the throttle, not to lift abruptly.
- With force feedback on, the wheel rumbles when the rear lets go, and the steering torque
  tells you what the front tyres are doing.
- Be gentle with the throttle in first gear. The 1.6 l engine (E) is more forgiving.
- The input aids (T, on by default) help on keyboard and gamepad. A wheel never has aids.

## Real roads

Besides the parking lot there are two real-road scenes on the SS113 on the north coast
of Sicily:

- `ss113`: about 3 km east of Cefalù (around 38.0114 N, 14.2173 E), with the junction
  towards the motorway at the start: its slip roads, and the side road through a short
  tunnel.
- `tusa-cefalu`: the whole SS113 from Castel di Tusa to Cefalù, 29.0 km between the end
  barriers (the straight-line distance is about 25 km), through Finale, Pollina's coast,
  Sant'Ambrogio and the Cefalù through-road with its tunnel and roundabouts, over the
  Viadotto Tusa, Ponte Pollina and Ponte Arancio. You start at Castel di Tusa in the
  right-hand lane facing west (towards Cefalù).

Each is built from map data by a baker into one file, `assets/scenes/<name>.m7scene`
(about 7.4 MB and 64 MB); the game only ever reads that file. Start with
`7m --scene ss113` or `7m --scene tusa-cefalu`, or press N in the game to cycle the
baked scenes. `--at STATION|TOWN` starts at a station (metres along the route) or at a
place name (prefix, e.g. `--at Finale`), facing west. On a road scene the HUD's top right
shows the scene, the kilometre along the route, the distance to the town at the end of
the route ahead and the next place. Without the file the game stays in the parking lot
and N says how to bake it.

**Getting the scene data.** A clone has the small inputs (`window.json`, `ortho.json`, the
OpenStreetMap extracts, the feature files and the orthophoto measurements); the elevation
data is fetched with

```sh
tools/fetch-data.sh --dry-run all   # what is missing, from where, how big (no network)
tools/fetch-data.sh all             # or ss113 / tusa-cefalu
tools/fetch-data.sh --check all     # verify what is on disk (no network)
```

Every file is listed with its size, SHA-256, source and licence in
`tools/data-manifest.txt`; the script skips files already there, checks each download
against the manifest, never deletes anything, and ends with the bake commands.

- Copernicus GLO-30 elevation model, 4 tiles, 83.6 MB, shared by both scenes: downloaded
  from the public open-data bucket `copernicus-dem-30m` on AWS (no sign-in). Credit:
  "Contains modified Copernicus DEM data, © DLR e.V. 2010-2014 and © Airbus Defence and
  Space GmbH 2014-2018, provided under COPERNICUS by the European Union and ESA".
- Ministry lidar (DTM and DSM first return, 2 m), 52 tiles, 208.2 MB (`ss113` needs 8 of
  them, 32.0 MB): CC BY 4.0, credit "Ministero dell'Ambiente e della Sicurezza
  Energetica — Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar)". The
  Ministry offers them only through its interactive download application
  (https://sim.mase.gov.it/pst/), so they cannot be fetched by the script: download the
  zips there (the script prints which tiles) and pass them with
  `--lidar-archive FILE_OR_FOLDER`, or pass an archive of the tiles by URL if the
  project publishes one. Checksums are verified either way.
- Optional, off by default: `--with-ortho` fetches the orthophoto tiles (193 tiles,
  20.1 MB) from the Sicilian regional map service. They have no stated licence: a
  measuring reference only, never to be committed or redistributed. The bake does not
  need them (it uses `crates/m7-scene/measurements/<scene>.txt` and gives the same bytes).
- Never fetched: `dem_2m.tif` (regional model, licence not cleared; only for
  `--compare-sitr`).

All in all 291.8 MB for both scenes (115.7 MB for `ss113` alone), without orthophotos.

**Baking.** The raw data goes in `data/ss113/` and `data/tusa-cefalu/` (not in the
repository):

- `window.json`: the window, its origin and where the inputs are (see its `terrain`
  section; `tusa-cefalu` reads the lidar tiles from `../ss113/mase/` and needs the tiles
  covering 13.98-14.30 E, 38.00-38.04 N there).
- `mase/dtm/*.tiff` and `mase/dsm_first/*.tiff`: the lidar terrain model (bare earth) and
  surface model (first return) from the Ministry of the Environment's national geoportal
  (Ministero dell'Ambiente e della Sicurezza Energetica, Geoportale Nazionale; Piano
  Straordinario di Telerilevamento, flown 2008), downloaded with its "Download Banca Dati
  PST" service (https://gn.mase.gov.it/portale/distribuzione-dati-pst), 2 m grid. Tiles are
  named `sicilia_140_C<LAT><LON>_0202_DTM.tiff` / `..._DSMFirst.tiff`, where `<LAT>` and
  `<LON>` are the tile's south-west corner in hundredths of a degree (`C38001402` = 38.00 N,
  14.02 E); each covers 0.02 x 0.02 degrees in 1000 x 1000 pixels (WGS84 longitude /
  latitude, -9999 = no data). Put the tiles that cover the window in the two folders (more
  do no harm: the baker reads only those touching the window, 4 of each here).
- `osm.json`: OpenStreetMap ways and nodes (Overpass JSON with geometry; an optional
  `osm_extra.json` adds more).
- `ortho/*.jpg` (optional): orthophoto tiles (AGEA 2019, via the regional map service),
  used only as a measuring reference for road widths, the ground cover, the junction
  islands, river beds and terraces; they are not copied into the scene or distributed.
  What the bake measures on them is kept in the repository in
  `crates/m7-scene/measurements/<scene>.txt` (measurements only, no pixels: per road
  cross-section the asphalt's extent in 0.2 m steps, per 4 m cell a colour class, per
  probe point or island a yes or no), so a bake without the tiles gives the same bytes.
  With the tiles a bake checks its measurements against that file and reports how many
  differ; `--write-ortho-cache` rewrites it (with `--region`, the region's own section)
  and `--no-ortho` bakes from it even with the tiles there.
- `dem_2m.tif` (optional): the regional SITR 2 m model, used only for
  `m7-bake --compare-sitr` (a comparison report); it does not go into the scene.
- `data/panorama/copernicus/` (shared by both scenes; the `panorama` key of
  `window.json` can point elsewhere): the Copernicus GLO-30 elevation model tiles
  `Copernicus_DSM_COG_10_N{37,38}_00_E0{13,14}_00_DEM.tif` (1 x 1 degree, about 30 m,
  deflate-compressed GeoTIFF, sea = 0). They give the distant scenery (the Madonie and
  Nebrodi up to about 1,900 m, the headlands, the Rocca di Cefalù) out to 32 km from the
  scene, and fill the lidar's holes. Without them the scene has no panorama.

The lidar tiles are geographic, but their pixels are a nearest-neighbour copy of a 2 m
UTM grid; the baker finds that grid and uses its nodes, then resamples to the scene's 2 m
grid (ETRS89 / UTM 33N). The terrain in the scene is modified from the source: resampled,
with the roads, junctions, embankments and cuttings carved in.

Then

```sh
cargo run --release -p m7-scene --bin m7-bake                         # data/ss113 -> assets/scenes/ss113.m7scene
cargo run --release -p m7-scene --bin m7-bake -- --scene tusa-cefalu  # data/tusa-cefalu -> assets/scenes/tusa-cefalu.m7scene
cargo run --release -p m7-scene --bin m7-bake -- data/ss113 out.m7scene --views views/
cargo run --release -p m7-scene --bin m7-bake -- --info assets/scenes/tusa-cefalu.m7scene
```

`--views` writes orthophoto crops with the baked road edges, guard rails and railway on
top, for checking; `--compare-sitr` adds the lidar vs SITR comparison to the report (and,
with `--views`, a difference map). The `ss113` bake takes a few seconds, `tusa-cefalu`
about a minute and 5.2 GB of memory (the lidar of the whole 27 x 5 km window at 2 m);
both are deterministic (same input, same bytes) and print a progress line per stage and
what they found and decided. The game looks for the file in
`$M7_SCENES/`, `assets/scenes/` in the working directory or next to the executable, and
`scenes/` in the user folder. The only scene-specific settings (road number, the two end
points or the length, the start, how far the side roads are drivable) are in
`crates/m7-scene/src/bake/spec.rs`; everything else follows from the data by rules. Where
the road number has a gap in OSM (an unnumbered bridge or a through-town section), the
route continues along roads of the same class, taking the smallest change of heading at
each node (straight through roundabouts), until the number resumes.

**What is in it.**

- *The roads.* The route is the chain of ways with the road number (where the two
  directions run apart, the midline with a hatched median); each link and side road
  joining it within 260 m of path is a ribbon of its own (one-way, lanes and names from
  OSM). Each is a smooth ribbon fitted to the OSM line, with its height profile from the
  terrain model, widths measured on the orthophoto, 2.5 % crown and up to 7 %
  superelevation in bends, a gravel verge 4 cm below the asphalt edge, and cuttings and
  embankments blended into the terrain (near vertical behind retaining walls).
- *Junctions.* Where ribbons meet, one continuous paved surface (a baked raster: the
  ribbons' asphalt joined with corner fillets, heights blended between them), the islands
  it encloses (kerbed where the orthophoto shows no asphalt, hatched otherwise), each
  ribbon's lines clipped by the others (broken across junction mouths), stop and
  give-way lines where OSM tags them. The car drives on exactly the surface that is drawn.
- *Bridges, culverts, tunnels.* Bridges where OSM tags one or the lidar sees a deck: the
  first-return surface stays at road level while the bare ground drops more than 1.5 m
  below it, for 6 m or more (2 to 5 m is a culvert): a deck with parapets, piers and
  abutments over the real valley floor (drive off the deck and you fall to it). The deck
  is at the height the surface model shows it (the profile runs straight over the bridge
  from where the road meets the ground); under every deck and motorway viaduct, where the
  bare-earth model still holds the deck over a valley it is removed and the ground filled
  in from the valley around it, and a river or stream crossing under it gets a bed that
  never rises towards the sea. River and stream beds are dry gravel (the torrents here
  run only after rain). Tunnels where OSM tags one: a bore with lights and portals, the
  hill on top. The motorway's viaducts and tunnel portals nearby are scenery.
- *Surface.* A seeded roughness (ISO 8608, at the class A/B boundary, IRI about 2.6 m/km, plus
  a short-wave texture and repair patches), the same for the physics and the picture;
  `--road-roughness K` scales it (0 = glass, 1 = as baked). Paint has a little less grip,
  the verge and the ground less.
- *Around the road.* Guard rails where the ground drops away, retaining walls where the
  terrain model shows a near vertical cut face, buildings and walls from OSM (heights from
  tags, else from the lidar surface model, else defaults; pitched or flat roofs, solid)
  plus a few clearly rectangular raised roofs the lidar shows that OSM lacks, land cover
  and trees: trees and shrubs where the lidar canopy height is over 3 m / 0.7 to 3 m, the
  kind from the OSM land cover (orchards in rows, reeds on wetland), milestones and stop / give-way signs facing their traffic, the
  coastal railway (a smooth design profile on its own cut-and-fill formation, masonry
  arch and plate girder bridges, tunnel portals with the road held by a retaining wall
  where it runs close above a portal's approach, sleepers, masts and wire), landmarks
  digitised from the orthophoto and lidar (Torre Selichente, Camping Lo Scoglio, the
  castle tower and bastion, islets, a breakwater, fishing boats), minor roads (drawn
  only), concrete barriers at the ends of the
  drivable roads. Parked period vehicles (city cars, vans, 1970s two-door saloons, 1980s three-door
  hatchbacks and boxy two-door sports saloons, sixteen paint colours, all to realistic
  dimensions) stand at the kerb of the village streets and of the main road through the
  towns, a few on squares and quays along a wall, and single ones in lay-bys of the open
  road (`tusa-cefalu` 127, densest in Castel di Tusa and Cefalù; a few on `ss113`):
  placed by the game from the baked data (the same every time), solid like the walls, never
  in a driven lane, at a junction, on a bridge, in a tunnel, at a level crossing or on
  ground steeper than 12 %; drawn as two boxes each on `low`. On `medium` and `high`, wall faces near the car are coursed masonry
  (stone tones, a grey top course, damp stone at the foot) and the verges have dry grass
  tufts, small shrubs and white delineator posts every 50 m where there is no guard rail
  (drawn only, like the signs: the car passes through them). Axes as in the lot: X east, Y up, Z south, metres from the origin in the
  scene file.
- *Places.* Towns, villages and hamlets within 1.5 km of the route, Torre Selichente and
  Camping Lo Scoglio, with their station (HUD readout, `--at`, e.g. `--at torre`,
  `--at camping`; the camping's start is on its access lane above the pitches). Both have
  a drivable lane off the SS113: the camping's asphalt lane down along the pitches and
  Torre Selichente's gravel drive to the tower's forecourt.
- *Panorama.* Beyond the lidar, the Copernicus model to 32 km: drawn as a low-poly far
  field (64 m cells to 5 km from the car, 256 m beyond), coloured by land cover inside
  the scene and by height and slope outside, fading into the horizon haze (exponential
  distance fog, next to nothing within a few hundred metres) under a gradient sky (deep
  blue overhead, pale and a little warm at the horizon), a sea plane to the horizon
  and the earth's curvature approximated (land lowered by d^2 / 2R, R = 6371 km / 0.87
  for refraction; the sea stays flat). No physics there.

**Streaming.** A road scene is drawn in 256 m chunks built on worker threads within
900 m of the car (dropped beyond 1150 m) plus the far field, which is rebuilt in the
background with holes exactly where chunks are shown; trees, buildings and props have
visibility ranges. Everything is drawn relative to a render origin that follows the car
(moved in 256 m steps when the car is 1 km from it), so the GPU never sees coordinates
over a few kilometres even 14 km from the scene origin.

**Limits.** The terrain model is 2 m lidar from 2008: newer earthworks are missing and
the vegetation is the 2008 canopy (sparser than the 2019 photos in places). Its heights
sit about 0.5 m below the regional SITR model (no datum shift applied; which one is right
is not settled). Widths are an orthophoto estimate; road positions are the OpenStreetMap
lines, not surveyed (in places about 1 to 2 m off the asphalt in the photo). Which spans
are bridges and which walls retain a cutting is inferred from the lidar (no survey of
structures); piers are evenly spaced; buildings the lidar finds are boxes from a few
planar roofs, and many small or tree-covered buildings are missing. Junction lines follow
simple rules (no lane arrows); zebra crossings only where OSM has a crossing node on a
modelled road; speed limits are OSM's where tagged, else the general 50 / 90 km/h rule
at the town limits; pavements are drawn only (the car does not feel their kerb). Cones and
the lot's obstacles exist only in the lot; the self-test runs in the lot.
The ground under a deck is the lidar's interpolation there (or a smooth fill where it
kept the deck), not a survey; river beds are drawn dry wherever the photo shows gravel,
with no water. `tusa-cefalu` in particular: the clearance under Ponte Arancio is about
14 m (up to 22 m), Ponte Pollina 7 m and the Viadotto Tusa 8 m (from the lidar deck to
the valley floor); where ribbons of different heights meet in its town junctions the
paved surface is smoothed to at most about 8 % between them, and next to the small
bridges at the Castelbuono junction a patch border still has steps of up to 1 cm per 2 cm
(the 3 km scene: under 2 mm).

**Attribution and licence.**

- Terrain: Ministero dell'Ambiente e della Sicurezza Energetica — Geoportale Nazionale,
  Piano Straordinario di Telerilevamento (lidar), CC BY 4.0. Modified: resampled to the
  scene grid, roads carved in.
- Roads, railway, coastline, buildings, land cover: © OpenStreetMap contributors (ODbL)
- Orthophotos (AGEA) were used only as a measuring reference and are not distributed.
- Panorama and lidar hole filling: "Contains modified Copernicus DEM data, © DLR e.V.
  2010-2014 and © Airbus Defence and Space GmbH 2014-2018, provided under COPERNICUS by
  the European Union and ESA". Modified: resampled to 60 m, shifted by the median
  lidar - Copernicus difference, blended into the lidar.
- Colours of the ground, sea and hills were checked against Copernicus Sentinel-2
  imagery (2025), which is not copied into the scene: "Contains modified Copernicus
  Sentinel data 2025".
- The baked scene files (`*.m7scene`) are databases derived from OpenStreetMap and are
  offered under the Open Database License 1.0, with the credits above; see
  [SCENE-LICENCE.md](SCENE-LICENCE.md). The game's code keeps its own licence (below).

### Drivable villages

A scene spec can name drivable areas (`Spec::areas`: a place, a radius and the
`landuse=residential` polygons there, grown by 25 m). The baker then builds every
connected street inside them as a ribbon of its own (`RoadKind::Street`: residential,
service except driveways, unclassified, living streets, pedestrian ways open to vehicles),
with junction patches where streets meet. Widths come from the OSM `width` tag, else the
orthophoto asphalt, else a default by class, at least 3 m where the facades leave room,
moved away from a facade that crowds one side and narrowed (never under 2.2 m) where both
do. Stone setts (`surface=sett`, `paving_stones`, `cobblestone`) have lower grip (0.85)
and a joint texture; pavements are 12 cm kerbs (3 cm chamfer) felt by the tyres and the
same in junction patches. Footways and steps that open onto a street get bollards; short
street bridges (under 15 m) are built as culverts; railway bridges over the streets are
drawn as decks with the clearance measured from the lidar (rail level along the track
minus the street beside the deck, minus a 0.9 m deck: 2.6-4.5 m in Castel di Tusa), the
ground under them lowered to the street and the embankments beside them shaped as clean
banks. Features the map lacks are digitised by hand from the orthophoto and the lidar in
a small spec (`bake/digitised.rs`): squares and car parks (paved at the lidar level,
lighter paving, joined to the street without a step; `setts: true` paves one in stone
setts, drawn in the setts' grey and felt as stone off the streets' asphalt: the station
yard and the parking square by Via Littorio), the seafront parapet and the
harbour jetty; dry-stone terrace walls are found on the hillside in the lidar ground. Scene file format v4 carries the kerbs,
surfaces and patch kerbs, v7 the squares paved in setts (a game that reads only up to v6
refuses a v7 file); the game still reads v3 files.

Status for `tusa-cefalu` (Castel di Tusa, 39 streets, 5.5 km): the bake is
deterministic and leaves the SS113 outside the village unchanged (to the bit). Streets
that share an OSM node share one pinned height; junction surfaces have no step over 11 mm.
No street ribbon enters a building footprint (the carriageway moves away from a facade,
then narrows, never under 2.2 m); the SS113 through the village is narrowed to the
facades where it ran into them. Houses are seated: the ground under a footprint, the
strip to the street and gaps under 6 m between two houses are cut to the street's level.
The ground beside a street meets its edge (no bank over it, no shard where it passes the
SS113 at another height); steps between roads and the village's cuts and fills of 1.5 m
or more stand behind retaining walls. The headless street drives
(`cargo test --release -p m7-app village_ -- --ignored`: 78 drives, 11.8 km, and a 4.4 km
tour in six legs: SS113 - harbour - up the hill - lower town - SS113, then the old
centre: Via Stazione, the service street under the old town, Via Littorio, Via Alesa,
Via Messina, Via Castello to the castle and Via Turrisi; the car is turned round at each
dead end) are clean: no contact, no wheel
off the paving, no underbody contact, every metre of every village street driven (no
exemptions). Where a hairpin is tighter than the car's turning circle (12.4 m kerb to
kerb) the test driver turns the way a driver does: it stops, plans a sequence of
reversing and forward arcs on the scene's paving and obstacles (a hybrid A* over the
car's poses, 0.15 m and 5 degrees, at full and half lock and straight), drives each at
walking pace and carries on (Via Tusa twice, Via
Turrisi, Via Messina); the loop street's turnaround is paved to the orthophoto's
asphalt. The terraces round the village are long dry-stone walls following the lidar's
risers along the contours, their benches planted with olive and citrus rows; steep shaped
faces beside the streets stand behind retaining walls. Looks: terracotta roofs (some
tan-brown, flat grey only on large blocks), washed walls, grey-brown stone for the castle
ruin on the headland (no roof, lidar height) and historic buildings, grey-beige pebble
beach with dark grey rocks at the points, railway overhead masts; the colours were first
chosen from the orthophoto and lidar. Since then the hillsides along the whole route are
a darker olive-and-scrub green on slopes (flat fields by the road stay lighter), with dry
ochre patches, a hint of terracing as pale bands along the contours, and many more olive
crowns and scrub cushions (not on `low`); the shore-side houses of Castel di Tusa are
drawn about a storey taller (not on `low`); long blocks in every town read as rows of
house fronts in cream, ochre, pale yellow, white and pink, with stepped eaves and part of
them under terracotta gables (on `low` one palette colour per block). Where lanes overlap
(km 11.6's fan off the shared deck) only the outer edge of the paved union keeps a line,
and the tyres feel paint only where it is drawn; the grass gore between diverging ramps is
edged by the asphalt.

The baked scenes and the raw data are kept out of the repository (`/data/` and
`/assets/scenes/` are git-ignored). The baked `tusa-cefalu` scene is published as a
"scene pack" on the project's GitHub releases page and is inside every release package;
`packaging/scenes.txt` names the pack and its SHA-256 sums, and `scripts/fetch-scenes.sh`
downloads it into `assets/scenes/` (it never overwrites a scene you baked yourself). The
raw lidar and orthophoto data are not published. The attribution also appears in the
game's help overlay (H), in the scene file and in `SCENE-LICENCE.md`.

### Editing the map

The features no map data has (the village squares and car parks, the jetty, the station's
retaining wall, the landmarks' positions, the parking rows) are plain text in
`crates/m7-scene/features/<scene>.ron`, one file per scene, read at bake time. Each entry
is commented; the header says which coordinates each list uses (UTM for the digitised
outlines, scene metres `x,z` for the rest, the same as `--at`). A bad entry stops the bake
with the file, line and field, for example

```text
m7-bake: crates/m7-scene/features/tusa-cefalu.ron:99:19, field `width` of "jetty and breakwater, fishing beach": Expected float
```

The full Tusa - Cefalu bake takes over a minute, so to try an edit bake only a region:

```sh
# the village of Castel di Tusa (x 9450..11000, z 950..1750) in a few seconds
cargo run --release -p m7-scene --bin m7-bake -- --scene tusa-cefalu data/tusa-cefalu /tmp/scenes/ --region village
# or any box X0,Z0,X1,Z1 in scene metres (written under the same name)
cargo run --release -p m7-scene --bin m7-bake -- --scene tusa-cefalu data/tusa-cefalu /tmp/scenes/ --region 10400,1200,10900,1500
```

This writes `tusa-village.m7scene` (and its parking rows, `tusa-village.parking.json`)
into the folder; it never overwrites the full scene. The railway's level comes from the
full scene baked before (`assets/scenes/tusa-cefalu.m7scene`, or `--reference FILE`).
Inside the box the result matches the full bake (roads, terrain, buildings, walls,
props); the far field is cut down to the box plus 400 m, and side roads leaving it end at
its edge. Then look at it without opening a window:

```sh
echo "/tmp/seafront.png 10600,1338,0,free look 10650,7,1325,10560,0,1345" > /tmp/shots.txt
M7_SCENES=/tmp/scenes ./target/release/7m --scene tusa-village --shots /tmp/shots.txt
```

(one line per picture: output file, `--at` pose, `look` and eye/target `EX,EY,EZ,TX,TY,TZ`.)
`7m --scene tusa-village` also drives it. When the edit looks right, bake the full scene as
above (`--scene tusa-cefalu`) to ship it. `--features FILE` bakes with another feature file.

## Where your files live

| | macOS | Linux |
| --- | --- | --- |
| controller bindings (`controls.json`) | `~/Library/Application Support/7m/` | `$XDG_CONFIG_HOME/7m/` (default `~/.config/7m/`) |
| graphics quality (`graphics.json`) | `~/Library/Application Support/7m/` | `$XDG_CONFIG_HOME/7m/` (default `~/.config/7m/`) |
| saved setups (`setups/*.json`) | `~/Library/Application Support/7m/setups/` | `$XDG_DATA_HOME/7m/setups/` (default `~/.local/share/7m/setups/`) |
| last drive (`telemetry.csv`) | `~/Library/Application Support/7m/` | `$XDG_DATA_HOME/7m/` (default `~/.local/share/7m/`) |
| screenshots (K, `screenshots/shot-*.png` and `.txt`) | `~/Library/Application Support/7m/screenshots/` | `$XDG_DATA_HOME/7m/screenshots/` (default `~/.local/share/7m/screenshots/`) |

Set `M7_HOME=/some/folder` to keep all of them in one folder instead. `7m --help` prints
the folders in use. Folders are created when needed. If you ran a pre-release build that
kept `controls.json` in the working directory, it is copied over once on first start (the
old file is left alone).

## Building from source

Install Rust with [rustup](https://rustup.rs), then:

```sh
cargo build --release          # target/release/7m and target/release/m7-mcp
./target/release/7m
```

On Linux, install the development packages first:

```sh
# Debian / Ubuntu
sudo apt install build-essential pkg-config libasound2-dev libudev-dev \
    libwayland-dev libxkbcommon-dev libx11-dev mesa-vulkan-drivers
# Fedora
sudo dnf install gcc gcc-c++ pkgconf-pkg-config alsa-lib-devel systemd-devel \
    wayland-devel libxkbcommon-devel libX11-devel mesa-vulkan-drivers
```

Packages:

- `scripts/package-macos.sh`: builds for the host architecture and makes `dist/7m.app`
  (ad-hoc signed) and `dist/7m-<version>-macos-<arch>.dmg`. Needs the Xcode command line
  tools.
- `scripts/package-linux.sh x86_64|aarch64`: builds in a Debian bookworm container
  (Docker) and assembles `dist/linux-<arch>/7m.AppDir`. With `APPIMAGETOOL` pointing at an
  `appimagetool` binary it also makes the AppImage; the script never downloads it.
  `M7_NATIVE=1` builds on the Linux machine itself, without Docker.
- `scripts/package-windows.sh`: makes `dist/7m-<version>-windows-x86_64.zip`. On Windows
  (Git Bash) it is a native MSVC build; on macOS or Linux it cross-compiles with MinGW-w64
  (`brew install mingw-w64`, `rustup target add x86_64-pc-windows-gnu`), and that build
  cannot be run or tested there.
- All three scripts put the scene pack into the package (`scripts/fetch-scenes.sh`).
- Release packages are built by `.github/workflows/release.yml`. It runs only for a
  version tag (`v*`) or when started by hand, and leaves a draft release with both
  AppImages, the dmg, the Windows zip and their SHA-256 sums. The Windows job runs the
  self-test on Windows.
- The app icon is drawn by code: `cargo run --release -p m7-app --example make_icon --
  assets/icon-1024.png 1024`.

## For developers

Workspace:

- `crates/m7-physics`: the vehicle model, a plain library (nalgebra only, no Bevy, no I/O).
- `crates/m7-app`: the game (binary `7m`), built on Bevy and egui.
- `crates/m7-mcp`: an MCP server for live setup tuning.
- `crates/m7-scene`: real-road scenes: the baker (`m7-bake`) and the terrain the physics
  drives on (see "Real roads").

Design notes: [docs/design.md](docs/design.md).

Command-line options of `7m` (`7m --help` lists the main ones):

| Option | Effect |
| --- | --- |
| `--control` | open the live-tuning control channel on `127.0.0.1:47777` (closed by default) |
| `--control-port N` | the same on port N |
| `--no-ffb` | no force feedback (no access to the wheel's HID device) |
| `--ffb-test [--invert]` | play a short left / right pulse on the wheel and exit |
| `--pad-debug` | log controller connections, raw axis changes and buttons |
| `--demo-wheel` | add a simulated bound wheel (layout checks without hardware) |
| `--telemetry`, `--telemetry-window 10\|30\|60` | open the telemetry panel, set its span |
| `--size WxH` | window size (default 1600x900) |
| `--quality low\|medium\|high\|auto` | graphics quality for this run (see "Graphics quality and frame rate") |
| `--bench [S]` | frame-rate measurement, then exit; with `--bench-speed KMH`, `--bench-off LIST`, `--bench-stress`, `--bench-load MS`, `--bench-load-for S`, `--bench-gov-up S`, `--bench-switch S:PRESET,...`, `--bench-label T`, `--bench-out FILE` |
| `--scene lot\|ss113` | start in the parking lot (default) or on the SS113 (needs the baked scene) |
| `--at x,z,yaw_deg` | start the car somewhere else (on a road scene it snaps to the nearest lane, facing the way closest to `yaw_deg`; `--at x,z,yaw_deg,free` places it exactly) |
| `--road-roughness K` | scale the road surface roughness on a road scene (0 = glass smooth, 1 = as baked, the default) |
| `--setup NAME` | load a setup at start (a saved one, or the built-in `road`) |
| `--drawer <tab>` | open the setup drawer on a tab (`tyres_front`, ..., `setups`, `controller`) |
| `--selftest` | headless physics, input and contact checks; prints `SELFTEST PASSED` |
| `--replay [file.csv] [--raw]` | headless open-loop replay of a recorded drive (`--raw`: aids off), in the scene it was recorded in |
| `--where [file.csv]` | where a recorded drive left the asphalt or hit something (see "Telemetry and replay") |
| `--screenshot out.png` | render, save a PNG and exit; with `--frames N`, `--autodrive`, `--camera chase\|cockpit\|orbit\|top\|high`, `--top-height M`, `--body solid\|translucent\|frame`, `--flex 1\|20\|100`, `--rewind S`, `--help-overlay` |
| `--version`, `--help` | |

Environment: `M7_HOME` (user files), `M7_TRACE` (verbose `--replay` / `--selftest`
output).

### Live tuning with an MCP client

The game can take setup commands from an AI assistant while you drive:

1. Start the game with the control channel open: `7m --control` (from source:
   `cargo run -p m7-app --release -- --control`). It listens on `127.0.0.1` only.
2. Register `m7-mcp` with your MCP client. This repository's `.mcp.json` does that for
   Claude Code (server name `7m`, run through cargo); for the installed app point the
   client at the `m7-mcp` binary (inside `7m.app/Contents/MacOS/` on macOS,
   `usr/bin/` in the AppDir). `M7_CONTROL_PORT` selects another port.
3. Drive, then ask the assistant to look at the drive and change the setup. Every change
   appears on screen for a few seconds and moves the drawer's sliders; a green **MCP**
   badge shows while a client is connected.

| Tool | What it does |
| --- | --- |
| `drive_summary` | numeric analysis of the last N seconds (spins, wheelspin, lock-ups, balance, lift-off, g, speeds) |
| `car_status` | live snapshot: gear, speed, inputs, g, per-wheel load / slip / camber, position (scene, road station and offset) |
| `telemetry_trace` | raw 100 Hz rows for chosen channels |
| `list_tunables` | setup parameters with value, default, unit, range, description |
| `set_tunables` | change several values at once (validated, all or nothing) |
| `reset_setup` | back to the default setup (keeps the engine unless told) |
| `set_engine` | `"2.0"` or `"1.6"` |
| `save_setup`, `load_setup`, `list_setups` | named setups in the setups folder above |
| `reset_car` | reset in place, or back to the start with `to_start` |

The MCP server only talks to the game over TCP; it reads and writes no files itself.

### Tests and physics tools

```sh
cargo test --release --workspace      # unit, physics and drivability tests
./target/release/7m --selftest        # headless end-to-end check
cargo run -p m7-physics --release --example report     # handling metrics
```

The tests do not depend on the machine's speed or load: the throughput checks (physics
steps per second, nearest-section lookups) only print their figures unless
`M7_PERF_ASSERT=1` is set, and the chunk-streaming tests use modelled build times.

More examples in `crates/m7-physics/examples/` (`handling`, `oversteer`, `clumsy`,
`hsearch`, ...) print handling metrics and search setup spaces.

### Profiling a drive

`tools/profile.sh build` builds `target/profiling/7m`: the release code with symbols kept.
Run it and drive as usual; in another terminal `tools/profile.sh sample [seconds]` samples
the running game (macOS `sample`, Linux `perf`) and writes a call-tree report to
`target/profiling/reports/`. The drive recording's `frame_ms` / `phys_ms` columns say
where on the road the slow frames were (see "Telemetry and replay").

## Graphics quality and frame rate

Three presets, `low`, `medium` and `high`, set in the setup drawer (**Engine & setups**,
"Graphics quality") or for one run with `7m --quality low|medium|high|auto`:

| | low | medium | high |
| --- | --- | --- | --- |
| MSAA | off | 2x | 4x |
| sun shadows | off | 2 cascades, 1024 px, 100 m | 3 cascades, 2048 px, 140 m |
| 3D view drawn at most at (scaled up under the HUD) | 1280x720 | 1920x1080 | the window's size |
| road scene loaded around the car | 400 m | 700 m | 900 m |
| trees / buildings and walls / props drawn out to | 200 / 350 / 80 m | 455 / 770 / 245 m | 650 / 1100 / 350 m |
| masonry wall faces / verge grass, shrubs, posts | none / none | 155 / 110 m | 220 / 160 m |
| scene geometry | lighter (below) | full | full |
| smoke puffs / skid-mark pieces | 40 / 800 | 100 / 2000 | 160 / 3000 |

The 3D view is drawn into its own image at the preset's pixel count and scaled up to the
window; the HUD, the drawer and the telemetry panel stay at the window's full resolution.
When the window is within the cap (and always on `high`) the view is drawn straight into
the window as before.

`low`'s lighter geometry (what you drive on is the same: only the drawn meshes change):
terrain at 2 m only in the 32 m pieces a road or street runs through, coarser beyond, and
none under the asphalt and the paving; village streets and squares on a 1.5 m grid instead
of 0.5 m; the road surface in 2-sample sections where nothing changes; simpler tree
crowns and no extra hillside crowns; windows without shutters; flat wall tops instead of
copings; plain wall faces and bare verges; the distant landscape
in coarser cells beyond 3 km.

`high` is the game's original look. `auto` (the default) picks a preset from the graphics
adapter on first start (discrete GPUs and the unified-memory GPUs of recent Macs: `high`;
other integrated and software renderers: `low`; anything else: `medium`) and then steps down by itself, with a toast,
when one frame in ten is slower than 55 fps in two 10 s stretches running (isolated
hitches, frames in which scenery was loaded or the preset changed, and time with the
window unfocused or resized do not count); on an adapter that picked `high` it stops at
`medium` unless the median frame itself is slower than 60 fps. It tries one step up
again after two quiet minutes (at most twice per preset). Its steps last for the session
only: each start begins again from the adapter's pick. Picking a preset by hand turns that off. The
choice is saved in `graphics.json` beside `controls.json`. The game keeps its full frame
rate when another window has the focus (a wheel still drives it).

`7m --bench [S]` measures the frame rate: vsync off, the car on autodrive, and once the
scene around it has loaded and 3 s have passed, S seconds (default 30) are timed. It
prints mean fps, the 1 % low (the slowest 1 % of frames, averaged), the worst frame, the
50/95/99th percentile frame times, the main thread's CPU time per frame (physics,
streaming, HUD, the rest), the triangles and mesh draws of the main pass and of the
shadow cascades, the shaded pixels, and the `low` budget table; with `--quality low` it
exits with code 2 when a budget is exceeded. Options: `--bench-speed KMH` (autodrive
speed on a road scene, default 50), `--bench-off msaa,shadows,hud,detail` (switch a
feature off to see what it costs), `--bench-stress` (burns twice the main thread's time
again every frame: a CPU three times slower), `--bench-load MS` with `--bench-load-for S`
and `--bench-gov-up S` (an artificial load to watch the governor step down and back up),
`--bench-switch S:PRESET,...` (pick a preset at S seconds, as the drawer row does),
`--bench-vsync` (with vsync: the report then counts frames over 16.7, 25 and 50 ms and
puts each down to a cause), `--bench-trace FILE` (every frame's time and what streaming
did in it),
`--bench-label TEXT`, `--bench-out FILE` (appends one tab-separated line). For example:

```sh
7m --bench 30 --scene tusa-cefalu --at Castel --bench-speed 40 --quality low --size 1280x720
```

The low end (a 2016 laptop with integrated graphics, 1280x720) is **checked against
budgets measured on a fast machine, not measured on old hardware**: per frame at `low`, at
most 150 mesh draws, 300 k triangles, 1280x720 shaded pixels without MSAA, no shadow pass
and 6 ms of main-thread CPU. On the fast machine `low` meets all of them on every
benchmark run (Castel di Tusa's village is the heaviest place, about 265 k triangles at
worst), and `low_quality_budget` checks the triangles and draws headlessly at every named
place and every 2 km along the `tusa-cefalu` road, both ways. If you have such a machine,
`7m --bench` on it and an issue with the printed report would help.

The renderer needs what Bevy needs on Vulkan 1.1, Metal or DX12-class GPUs; the game
adds no compute passes, textures or texture arrays (all colour is in the vertices).

## Status and known limits

This is 0.2: the first release with a real road and a Windows build.

- Force feedback has been tested with one wheel, on macOS only.
- The Linux release builds are made on Ubuntu 22.04 (glibc 2.35 or newer needed) and
  pass the self-test there. Neither has been play-tested on a Linux desktop (window,
  sound, gamepad, wheel). Wayland and X11 are both enabled.
- The Windows release build runs the self-test on a GitHub Windows machine (the self-test
  drives the parking lot and does not load the road scene); it has not been play-tested (window, sound, gamepad, wheel, force feedback). It opens a console window
  beside the game, and `7m.exe` has no icon yet.
- macOS builds are ad-hoc signed, not notarised (see "Download and first run").
- One car, one parking lot and one real road (plus the SS113 scene if you bake it yourself), no sound
  settings beyond the M key.

## Licence

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the
[MIT licence](LICENSE-MIT), at your option. Changes: [CHANGELOG.md](CHANGELOG.md).

### Web build

A browser version (WebGL2; the parking lot and the SS113 scene, keyboard and gamepad, no
force feedback) is built by hand with a script, not in CI:

    rustup target add wasm32-unknown-unknown
    cargo install wasm-bindgen-cli --version <the wasm-bindgen version in Cargo.lock> --locked
    web/build.sh
    python3 -m http.server 8080 --directory web/dist   # then open http://localhost:8080/

`web/dist/` holds the page, the JS and wasm, and `assets/scenes/ss113.m7scene` (copied from
`$M7_SCENES` or `assets/scenes/`; `SCENES="" web/build.sh` leaves it out,
`SCENES="ss113 tusa-cefalu"` adds more). wasm-opt is used when it is installed
(`WASM_OPT=0` skips it). Serve the folder from any static web server.

Options go in the address: `?scene=ss113` (default: the parking lot), `?quality=low|medium|high`
(default auto, with the same governor as the desktop game), `?setup=NAME`, `?at=...`.
Settings, controller bindings and saved setups are kept in the browser's local storage
(keys `7m/...`) instead of the user folder; the drive recorder (telemetry.csv) is off.
