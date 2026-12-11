# 7m: Parking Lot Drift

A low-fi parking-lot drift game with sim-level physics. You get a lightweight open-wheel
roadster, an empty parking lot full of kerbs, cones and parked cars, and a car model that
is simulated rather than scripted: RK4 at 1 kHz, a flexible spaceframe chassis (FEM),
link suspension, Magic Formula tyres with enveloping contact, and an engine, clutch,
gearbox and limited-slip differential. Every slide comes out of the physics.

![Mid-drift on opposite lock, with the telemetry panel open](docs/img/drift.png)

A 30° power slide held on the throttle at 36 km/h. The telemetry panel (F3) shades the
time the rear has been sliding; the tyre marks and the SLIDE tag come from the same data.

![Chase view](docs/img/chase.png)

## Download and first run

Version 0.1.0 is built for macOS on Apple silicon and for Linux (x86_64 and aarch64).

### macOS

With [Homebrew](https://brew.sh):

```bash
brew install --cask baol/tap/7m
```

Or by hand: open `7m-0.1.0-macos-arm64.dmg` and drag **7m** to Applications.

Either way, the app is not signed with an Apple developer ID, so macOS blocks the first
start. Allow it once, in a terminal:

```bash
xattr -dr com.apple.quarantine /Applications/7m.app
```

or try to open 7m, then go to System Settings > Privacy & Security and choose
**Open Anyway**.

### Linux

1. `chmod +x 7m-0.1.0-linux-x86_64.AppImage` (or `-aarch64`), then run it. A Vulkan
   driver for your GPU is needed (Mesa's `mesa-vulkan-drivers` on most distributions).
2. For a steering wheel with force feedback, install the udev rule once and replug the
   wheel:

   ```sh
   sudo cp packaging/linux/70-7m-wheel.rules /etc/udev/rules.d/
   sudo udevadm control --reload && sudo udevadm trigger
   ```

   The rule (also inside the AppImage, under `usr/share/doc/7m/`) gives the logged-in
   user access to the wheel's input and hidraw devices.

## Controls

Press H or F1 in the game for the same list.

### Keyboard

| Key | Action |
| --- | --- |
| W / Up | throttle |
| S / Down | brake |
| A D / Left Right | steer |
| Space | handbrake |
| Shift | shift up |
| Q / Ctrl | shift down (1 -> N -> R) |
| R | reset the car where it is |
| Backspace | back to the start, reset the cones |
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
| H / F1 | help overlay |
| Esc | quit |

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

With aids on, the stick steers relative to the car's path, which makes catching a slide
easier. Keyboard keys keep working while a gamepad is connected.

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
the clutch directly (the automatic clutch still works with the pedal up).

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
start; see "Where your files live").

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

## Where your files live

| | macOS | Linux |
| --- | --- | --- |
| controller bindings (`controls.json`) | `~/Library/Application Support/7m/` | `$XDG_CONFIG_HOME/7m/` (default `~/.config/7m/`) |
| saved setups (`setups/*.json`) | `~/Library/Application Support/7m/setups/` | `$XDG_DATA_HOME/7m/setups/` (default `~/.local/share/7m/setups/`) |
| last drive (`telemetry.csv`) | `~/Library/Application Support/7m/` | `$XDG_DATA_HOME/7m/` (default `~/.local/share/7m/`) |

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
- Release packages are built by `.github/workflows/release.yml`. It runs only for a
  version tag (`v*`) or when started by hand, and leaves a draft release with both
  AppImages, the dmg and their SHA-256 sums.
- The app icon is drawn by code: `cargo run --release -p m7-app --example make_icon --
  assets/icon-1024.png 1024`.

## For developers

Workspace:

- `crates/m7-physics`: the vehicle model, a plain library (nalgebra only, no Bevy, no I/O).
- `crates/m7-app`: the game (binary `7m`), built on Bevy and egui.
- `crates/m7-mcp`: an MCP server for live setup tuning.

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
| `--at x,z,yaw_deg` | start the car somewhere else |
| `--drawer <tab>` | open the setup drawer on a tab (`tyres_front`, ..., `setups`, `controller`) |
| `--selftest` | headless physics, input and contact checks; prints `SELFTEST PASSED` |
| `--replay [file.csv] [--raw]` | headless open-loop replay of a recorded drive (`--raw`: aids off) |
| `--screenshot out.png` | render, save a PNG and exit; with `--frames N`, `--autodrive`, `--camera chase\|cockpit\|orbit\|top`, `--body solid\|translucent\|frame`, `--flex 1\|20\|100`, `--rewind S`, `--help-overlay` |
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
| `car_status` | live snapshot: gear, speed, inputs, g, per-wheel load / slip / camber |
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

More examples in `crates/m7-physics/examples/` (`handling`, `oversteer`, `clumsy`,
`hsearch`, ...) print handling metrics and search setup spaces.

## Status and known limits

This is 0.1, a first public release.

- Force feedback has been tested with one wheel, on macOS only.
- The Linux builds are made in a Debian bookworm container (glibc 2.35 or newer needed).
  The aarch64 build passes the self-test there; the x86_64 build is cross-compiled and has
  not been run. Neither has been play-tested on a Linux desktop (window, sound, gamepad,
  wheel). Wayland and X11 are both enabled.
- No Windows build.
- macOS builds are ad-hoc signed, not notarised (see "Download and first run").
- One car, one parking lot, no sound settings beyond the M key.

## Licence

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the
[MIT licence](LICENSE-MIT), at your option. Changes: [CHANGELOG.md](CHANGELOG.md).
