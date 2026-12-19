# Developing 7m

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
  and `dist/7m-<version>-macos-<arch>.dmg`. Needs the Xcode command line tools. Ad-hoc
  signed by default. With `M7_SIGN_IDENTITY` set to a Developer ID Application identity in
  the keychain, the app (with the hardened runtime, no entitlements) and the dmg are
  signed with it; with `M7_NOTARY_PROFILE` too, a `notarytool` keychain profile
  (`xcrun notarytool store-credentials <name>`; `M7_NOTARY_KEYCHAIN` if it is not in the
  login keychain), the app is notarised and stapled, then the dmg is made around it,
  notarised and stapled, and both are checked with `spctl`. Each submission waits for
  Apple, usually a few minutes and at most 20; a rejection or a timeout stops the script
  with Apple's log when there is one (`dist/notary-*.json` keeps each answer).
- `scripts/package-linux.sh x86_64|aarch64`: builds in a Debian bookworm container
  (Docker) and assembles `dist/linux-<arch>/7m.AppDir`. With `APPIMAGETOOL` pointing at an
  `appimagetool` binary it also makes the AppImage; the script never downloads it.
  `M7_NATIVE=1` builds on the Linux machine itself, without Docker.
- `scripts/package-windows.sh`: makes `dist/7m-<version>-windows-x86_64.zip`. On Windows
  (Git Bash) it is a native MSVC build; on macOS or Linux it cross-compiles with MinGW-w64
  (`brew install mingw-w64`, `rustup target add x86_64-pc-windows-gnu`), and that build
  cannot be run or tested there. Every Windows build of the game needs a resource compiler
  for the icon in `7m.exe`: the Windows SDK's `rc.exe` (installed with the MSVC build
  tools) or MinGW's `x86_64-w64-mingw32-windres`.
- `scripts/package-ios.sh [device|sim]`: an iOS build, not yet a release package. Makes
  `dist/ios/7m.app` for a device (`aarch64-apple-ios`) or `dist/ios-sim/7m.app` for the
  simulator, from the plain `7m` binary without an Xcode project. Needs macOS with Xcode
  and the Rust target. The simulator app is ad-hoc signed; a device build is signed, and
  put into `dist/7m-<version>-ios.ipa`, when `M7_IOS_IDENTITY` (a codesign identity) and
  `M7_IOS_PROFILE` (a provisioning profile for `M7_IOS_BUNDLE_ID`, default
  `io.github.baol.m7`) are set. On iOS the game keeps its files in `Documents/7m/`, which
  the Files app shows; there is no wheel force feedback (no HID), no OS clipboard, and Esc
  does not quit. It is driven by touch, a controller or a hardware keyboard (see
  [iPad build](#ipad-build)).
  The iOS code can be type-checked from Linux with `cargo check --target
  aarch64-apple-ios -p m7-app` once a C compiler and stand-in headers are given for the
  two dependencies that build C (`blake3`, `tracing-oslog`); linking needs Xcode.
- All four scripts put the scene pack into the package (`scripts/fetch-scenes.sh`).
- Release packages are built by `.github/workflows/release.yml`. It runs only for a
  version tag (`v*`) or when started by hand, and leaves a draft release with both
  AppImages, the dmg, the Windows zip and their SHA-256 sums. The Windows job runs the
  self-test on Windows. For a tag, and for a hand run with **notarise** ticked, the macOS
  job signs with the Developer ID and notarises, from five repository secrets
  (`MACOS_CERT_P12` and `MACOS_CERT_PASSWORD`: the certificate and its key as a base64
  .p12; `APPLE_API_KEY_P8`, `APPLE_API_KEY_ID`, `APPLE_API_ISSUER_ID`: an App Store
  Connect API key for the notary service), put in a keychain of the run's own and deleted
  at the end of the job. A tag without them fails; a hand run without them warns and
  signs ad hoc. Notarising adds about 3 to 13 macOS minutes to the run ($0.25 to $1), and
  the macOS job stops at 70 minutes.
- Pull requests into main get two Linux ARM jobs side by side,
  `.github/workflows/ci.yml`, so that the answer comes in under 20 minutes. The `game`
  job builds the game with warnings as errors, runs its tests and the self-test (its
  last line must be `SELFTEST PASSED`). The `crates` job runs the tests of the physics,
  the scene crate and the MCP server, with warnings as errors too, and checks that the
  web build compiles. Both fetch the scene pack first (`scripts/fetch-scenes.sh`),
  so the tests that drive on the baked road run there; without the scene they pass
  without doing anything. A newer push cancels the run in progress; it never runs on a
  schedule. It also runs on main for a push that changes `Cargo.lock` or the workflow,
  to save the build cache where every pull request can read it (a cache saved by a pull
  request is read by that pull request alone); that cache is missing after a new stable
  Rust, after a week in which nothing read it or when the run on main failed, and the
  workflow is then started by hand on main.
  What it does not cover, and stays a local run before a push:
  - the roadster's regression trace, whose hashes are of a macOS build (Linux's maths
    library differs in the last digits): run it on a Mac;
  - the slow village drives (`cargo test --release -p m7-app -- --ignored village`; with
    `VILLAGE_ONLY=NAME` only the drives whose name contains NAME, with
    `VILLAGE_PROGRESS=1` each drive's start and end on stderr, so that a watch can stop
    a run whose drive takes too long) and the other `#[ignore]` tests;
  - linking the web build (`cargo check` only) and running it in a browser;
  - anything drawn: runners have no graphics device, so no screenshots and no frame rate;
  - macOS, Windows and iOS, which stay in `release.yml`.

  Cost at list price ($0.005 a minute, the two jobs' minutes added up), measured with a
  cold cache: the game job 20.4 min, the crates job 14.5 min, billed as 36 min, $0.18 a
  run. With the cache the game's build step is shorter (its dependencies are not built
  again); the tests take the same time.
  A third job of a few seconds, `build, test, self-test, web check`, passes only when
  both passed: it is the one check main's rule requires, so the two jobs can be split
  or renamed without touching the rule. It is billed as one more minute.
- The app icon is a drawing, `packaging/icon/icon.svg` (and `icon-fullbleed.svg`, the
  same without the rounded corners), exported to `assets/`: `icon-1024.png` and
  `icon-256.png`, `7m.icns` (macOS), `7m.ico` (Windows) and `icon-fullbleed-1024.png`
  (iOS, which rounds the corners itself and wants an opaque square). Where each platform
  shows it:
  - macOS: `7m.icns` in the app bundle (`CFBundleIconFile`), in Finder and in the Dock
    while the game runs; the game sets no icon of its own there.
  - Linux: `icon-256.png` as the AppDir's icon and in `usr/share/icons/hicolor`, named by
    `packaging/linux/7m.desktop`. While the game runs, X11 shows the window icon the game
    sets from `icon-256.png`; Wayland finds the launcher by the window's app id, `7m`
    (Bevy's `Window::name`), which the desktop file names as `StartupWMClass=7m`. That needs the
    desktop file installed: an AppImage run on its own, not integrated into the
    desktop, has none, and Wayland then shows a generic icon while it runs (winit sets
    no window icon there).
  - Windows: `7m.ico` is built into `7m.exe` as a resource by `crates/m7-app/build.rs`
    (`winresource`, built on every host as a build dependency, used only when the
    target is Windows), so Explorer and shortcuts show it; while the
    game runs it sets the title bar's and the taskbar's icon from `icon-256.png`.
  - iOS: PNGs scaled from `icon-fullbleed-1024.png` by `scripts/package-ios.sh`.

## Workspace and tools

Workspace:

- `crates/m7-physics`: the vehicle model, a plain library (nalgebra only, no Bevy, no I/O).
- `crates/m7-app`: the game (binary `7m`), built on Bevy and egui.
- `crates/m7-mcp`: an MCP server for live setup tuning.
- `crates/m7-scene`: real-road scenes: the baker (`m7-bake`) and the terrain the physics
  drives on (see [real-roads.md](real-roads.md)). `m7-bake --region PRESET --watch` bakes
  one region again after every save of its map files; with `7m --watch-scene` the game
  shows each pass (the edit loop: [real-roads.md](real-roads.md#the-edit-loop)).

Design notes: [design.md](design.md). How the crates and the game's modules fit together,
as diagrams: [architecture.md](architecture.md).

On the game side each car is one descriptor, a `CarDef` built in its own file in
`crates/m7-app/src/cars/` (`roadster.rs`, `hatchback_4x4.rs`, `city_car.rs`,
`cup_hatchback.rs`, `saloon.rs`, `bus.rs`), with its part of the self-test in its own folder
(`cars/<name>/selftest.rs`; a new car's cabin goes there too, `cars/<name>/cabin.rs`, as
the saloon's and the bus's), and listed in the table in `cars/mod.rs`. It holds what the
game needs to know about the car: its name, parameters and engines, contact outline,
cameras, dials, engine voice, steering-wheel turn, setups folder, body and cabin, tyre
sets and their pressure law, its own tunables and ranges and the common ones it hides, and
its options (drawer row, command-line flag and key in `car.json` for each, read and saved
by `cars/options.rs` for every car alike; where an option lives decides whether it is
saved when chosen, kept with the car or only fitted). The rest of the game reads the
descriptor. `AGENTS.md` ("Adding a car") lists every file a new car takes, the few
hand-written texts among them (the `?car=` notes in `web.rs`, the help card, the MCP
server's tool descriptions, the web page's car links). A car's command-line entries come
from its descriptor too: `--car` takes the table's names, and each option's flag carries
its value names, its `--help` lines, its default and its example (`cars::options::Flag`,
`FlagHelp`). Cars may share a command-line flag: it goes to the driven car if it has one,
otherwise to the first car in the table that does.

Command-line options of `7m`. `7m --help` lists every one of them, by group, one block
each: its argument, what it does, the values it takes (the cars, the scenes, each scene's
`--at` names, the setups of each car, the drawer's tabs, ...), its default and an example.
It is written from the same list, `cli::all()` in `crates/m7-app/src/cli.rs`, that
checks the command line, so it cannot fall behind: the game's own options are the table
`cli::OPTIONS`, where a new option goes with its check and example, and the cars' option
flags are read from the cars' descriptors; a test fails for any `"--name"` the code reads
that is not in the list. Options are written in full with the value after a space
(`--car city-car`).

A wrong command line stops 7m before anything opens, with one line on standard error
naming the problem and the valid choices, and exit status 2: an unknown option (with the
nearest name, `did you mean --car?`), a missing value, a value that is not one of the
option's names or not a number of the right form, an option given twice, a sub-option
without its option (`--raw` without `--replay`), `--opt=value`, and a word that is not an
option. Checks that need the world are made when it is built and fail the same way: a
road scene whose baked file is missing, an `--at` name the scene does not know, a
`--setup` the car does not have. In the browser the message goes to the page's loading
line and the game does not start; that includes `?setup=NAME` for a setup saved in
another browser (each browser keeps its own). When the page cannot download the road
scene it still starts in the parking lot, without `?at=`. A `-psn_...` argument, which
macOS may add when Finder opens the app, is ignored.

| Option | Effect |
| --- | --- |
| `--control` | open the live-tuning control channel on `127.0.0.1:47777` (closed by default): the MCP channel and the tuning page |
| `--control-lan` | the same, and the tuning page also for phones and tablets on the network (listens on every interface; the MCP channel still answers this computer only) |
| `--control-key KEY` | the same, with this key for the tuning page instead of a new random one each run (10 to 64 of `a-z`, `0-9`, `-`) |
| `--control-port N` | the same on port N |
| `--qr-card` | show the tuning page's QR code card in a `--screenshot`, `--shots` or bench run too (with one of the options above; it is on at a normal start and off in tool runs, as the help card is) |
| `--no-ffb` | no force feedback (no access to the wheel's HID device) |
| `--ffb-test [--invert]` | play a short left / right pulse on the wheel and exit |
| `--pad-debug` | log controller connections, raw axis changes and buttons |
| `--demo-wheel` | add a simulated bound wheel (layout checks without hardware) |
| `--telemetry`, `--telemetry-window 10\|30\|60` | open the telemetry panel, set its span |
| `--size WxH` | window size (default 1600x900) |
| `--touch` | the iPad's touch controls, menu and help picture on a computer (on iOS always on); with `--screenshot` the picture is drawn at 2 pixels a point, as on the iPad (`--size 2360x1640` is the iPad Air 11-inch's screen) |
| `--touch-menu` | with `--touch`: the touch menu opened 30 frames before the screenshot, for pictures |
| `--time HH:MM` or `--time YYYY-MM-DDTHH:MM` | the sky's time for this run, Italian time (not saved; default: the clock plus the drawer's shift, tool runs the clock); a screenshot's `.txt` records it and puts it in its `command:` line |
| `--quality low\|medium\|high\|auto` | graphics quality for this run (see [the guide](manual.md#graphics-quality-and-frame-rate)) |
| `--reverse-view turn\|overhead\|off` | what the chase camera does while reversing, this run (see [the guide](manual.md#reverse-view)); tool runs such as `--screenshot`: turn |
| `--bench [S]` | frame-rate measurement, then exit; with `--bench-speed KMH`, `--bench-off LIST`, `--bench-stress`, `--bench-load MS`, `--bench-load-for S`, `--bench-gov-up S`, `--bench-switch S:PRESET,...`, `--bench-label T`, `--bench-out FILE`, `--bench-trace FILE`, `--bench-vsync`, `--bench-winit-default` |
| `--car roadster\|hatchback-4x4\|city-car\|cup-hatchback\|saloon\|bus` | drive this car this run (default: the car last chosen in the game; tool runs such as `--screenshot` and `--bench`: the roadster) |
| `--scene lot\|tusa-cefalu\|busa\|tusa-village\|cefalu-town` | start in the parking lot (default) or on a real road, or a region bake of one (needs the baked scene, see [real-roads.md](real-roads.md); `busa` is still in the making) |
| `--watch-scene` | with a road `--scene`: read the scene again whenever its file changes (`m7-bake --region ... --watch` replaces it after each map edit); the world is rebuilt round the car, which stays where it is. Not in the browser (see [real-roads.md](real-roads.md#the-edit-loop)) |
| `--at STATION\|TOWN` | on a road scene: start at that station of the route (m) or at a town on it (name prefix, e.g. `--at Finale`), right-hand lane, facing west; `--at NAME` also takes a scene's named start points (`Layout::starts`) |
| `--at offroad\|PIECE` | in the lot: start in the off-road training area outside the west gate, or 4 m before one of its pieces, facing in (`asphalt`, `gravel`, `loam`, `wet-sand`, `dry-sand`, `clay`, `mud-pit`, `deep-mud`, `ramp-10` ... `ramp-50`, `sand-10` ... `sand-30`, `loam-10` ... `loam-30`, `camber-15`, `camber-25`, `twister`, `ruts`, `step-15`, `step-25`, `ditch`, `crest-20`, `crest-40`) |
| `--at circuit\|circuit-STATION` | in the lot: start 15 m before the Scrub Loop's start line (outside the east gate), or a little before one of its stations, facing the way round (`ford`, `esses`, `bowl`, `whoops`, `hairpin`, `climb`, `hilltop`, `ruts`, `knoll`, `last`) |
| `--at yard\|yard-CHALLENGE` | in the lot: start in the Test Yard's start box (outside the south gate), or just before one of its challenges (`slalom`, `wet-pad`, `drift-gate`, `gates`, `stop-box`, `turn`, `eight`, `hill-start`, `park`) |
| `--at lampare` | on `tusa-cefalu`: 15 m before the coast road's timed run's start line, in the westbound lane (`road_course::home`) |
| `--driver NAME` | the driver's name for this run: the coast road's records go under it, and "Who's driving?" offers it (cut to the prompt's 12 characters) in the yard and on the loop. Not saved by itself; confirming the prompt saves the answer in `driver.json`, as the drawer's Records tab does |
| `--road-roughness K` | scale the road surface roughness on a road scene (0 = glass smooth, 1 = as baked, the default) |
| `--setup NAME` | load a setup at start (a saved one, or the built-in `road` or `drift`) |
| `--drawer <tab>` | open the setup drawer on a tab (`tyres_front`, ..., `setups`, `controller`, `keyboard`, `records`) |
| `--selftest` | headless physics, input and contact checks; prints `SELFTEST PASSED` |
| `--replay [file.csv] [--raw]` | headless open-loop replay of a recorded drive (`--raw`: aids off), in the scene it was recorded in |
| `--where [file.csv]` | where a recorded drive left the asphalt or hit something (see [the guide](manual.md#telemetry-and-replay)) |
| `--screenshot out.png` | render, save a PNG and exit; with `--frames N`, `--autodrive`, `--autodrive-reverse` (the car selects reverse and backs straight up at about 1.5 m/s: pictures of the reverse view), `--camera chase\|cockpit\|orbit\|top\|high`, `--top-height M`, `--body solid\|translucent\|frame`, `--flex 1\|20\|100`, `--rewind S`, `--help-overlay`, `--orbit YAW,PITCH,DIST`, `--show-vehicle KIND[,COLOUR[,body]]`, `--eye EX,EY,EZ,TX,TY,TZ[,FOV]` (a camera fixed to the car: eye and target in the chassis frame, metres, X forward, Y up, Z right; vertical field of view in degrees) |
| `--livery NAME\|N`, `--tyres slick\|road`, `--engine 1.6c\|1.6f` | the cup hatchback's livery (a palette colour by name, `sea-blue`, or number), tyres and engine, this run (tool runs: livery red, slicks, cup engine unless given) |
| `--paint NAME`, `--no-shift-assist`, `--sunroof open\|closed` | the city car's paint (`pastel-blue`, `ivory`, `red`, ...), its gearbox by hand and its fabric roof, this run (tool runs such as `--screenshot`: red, assisted, closed unless given). With `--car saloon`, `--paint` is the saloon's instead: any palette colour by name (`mustard`, `bronze`, `dark-green`, ...; tool runs: mustard), every second one with a black vinyl roof. With `--car bus` it is the bus's: one of the six period colours (`pastel-blue`, `ivory`, `red`, `mint`, `yellow`, `sea-blue`; tool runs: sea blue) for the lower body. A colour the run's car does not have stops the run with that car's list |
| `--results-demo WHICH` | with `--screenshot`: the run's results staged for a picture, without driving a run. `yard`, `yard-clean`, `yard-record`, `yard-no-time`: the Test Yard's finish card (with penalties and off the best, a clean new best, a new record, a challenge missed whole); `yard-running`: a yard run under way with two pop-ups; `loop`: the Scrub Loop's sixth lap just begun, with the fifth's lap card beside the readout, the lap list and the pop-up of the fifth's reset; `summary`: a visit's summary; `prompt`: "Who's driving?". Invented times, made into cards by the run's own code; nothing is saved. Start in the place (`--at yard-park`, `--at circuit`) |
| `--shots FILE` | many screenshots in one run: one line per picture, `OUT AT CAMERA [YAW,PITCH,DIST]` or `OUT AT look EX,EY,EZ,TX,TY,TZ` (see [real-roads.md](real-roads.md#editing-the-map)) |
| `--no-control` | accepted for old scripts; the control channel is closed anyway unless asked for |
| `--version` / `-V`, `--help` / `-h` | |

Environment: `M7_ARM_AT=S` (for pictures: from `S` seconds of sim time on, a run standing
ready in its start box is started under no name, so its cones come out; without it a picture of the Test Yard shows no challenge cones, as in the game before a start), `M7_HOME` (user files), `M7_TRACE` (verbose `--replay` / `--selftest`
output), `M7_AUTO_PICK=low|medium|high` (what `auto` quality picks for this machine, to
see another machine's first choice; the governor still steps from there).

## Live tuning with an MCP client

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
| `set_engine` | the roadster's `"2.0"` or `"1.6"`; the cup hatchback's `"1.6c"` or `"1.6f"` (the other cars have one engine each: the saloon's is `"2.3v6"`, the bus's `"1.5"`) |
| `set_tyres` | the city car's set of tyres: `"radial"` or `"cross-ply"`; the cup hatchback's `"slick"` or `"road"` |
| `save_setup`, `load_setup`, `list_setups` | named setups in the setups folder above |
| `reset_car` | reset in place, or back to the start with `to_start` |

The cup hatchback's tyres and engine are one state in the game (parts it keeps,
`Sim::kept`): `set_engine`, `set_tyres`, `load_setup` and `reset_setup` change it as the
drawer and the engine key do, and a game run saves it to `car.json` for the next run.

The MCP server only talks to the game over TCP; it reads and writes no files itself.

### The tuning page

The same port serves a page for a browser (see the player's guide, "Tuning from a phone
or tablet"). `crates/m7-app/src/control_web.rs` holds the HTTP side and
`control_page.html` the page, built into the binary (plain HTML, CSS and script, no
outside files). Each connection's first line decides what it is: a JSON object starts the
JSON-lines channel (`m7-mcp`, from this computer only), an HTTP/1.x request line goes to
the page's server, and anything else is answered with an error and closed, so a command
in the body of a browser's request never runs.

| Request | What it does | Guarded by |
| --- | --- | --- |
| `GET /` | the page | nothing (it holds no secret) |
| `POST /api` | one command object, as a JSON line; the reply as JSON | `X-M7-Key` header, `Content-Type: application/json` |
| `GET /events?key=KEY` | the `status` reply ten times a second, as server-sent events | the key in the query |

Against other web sites' pages:

- The custom header and the JSON content type make a browser ask before another site's
  page may send the call (a CORS preflight); the server refuses that question and sends
  no CORS headers.
- A request whose `Origin` is another site, or that the browser marks as sent by another
  site (`Sec-Fetch-Site` other than `same-origin` or `none`), is refused: the second
  covers requests without an `Origin`, such as an image probing `/events` for the key.
- The `Host` must be an IP address or `localhost` with the game's port, which stops DNS
  rebinding (a site's own name re-pointed at this computer, so that its page counts the
  game as its own origin).
- A wrong key is answered after one second. The key is random per run (10 characters,
  about 49 bits) unless `--control-key` sets one of at least 10 characters.

Against stuck clients: at most 32 connections are served at once; a connection must send
its first line within 10 s (an HTTP request the rest of itself too), and more than 16
blank lines first close it; a live stream whose client stops reading is dropped after a
10 s blocked write. The JSON-lines channel keeps no read timeout once it has started, as
`m7-mcp` stays connected while idle. One request per HTTP connection; no new dependency.
The page asks the game for `describe` (the car, its engines, tyre sets and setup groups, a
command added for it) and then uses the commands listed above.

The address is printed at start with its QR code, and shown as a QR code on a card until
clicked (`crates/m7-app/src/qr.rs`; the drawer's **show QR code** brings it back). The
console's code uses the upper half block, two module rows a line, with both colours set
explicitly (256-colour codes 16 and 231, the colour cube's black and white, which terminal
themes do not remap), meant to keep dark modules on light whatever the terminal's theme
(not yet scanned from a real terminal with a phone). It goes to standard output, not the
log, whose prefixes would break its lines, and only when that is a terminal: to a file or
a pipe the addresses are written without the code or escape sequences. Write errors are
ignored, so a closed standard output does not stop the game. For an address only this
computer can open (`127.0.0.1`) the card and the console point to `--control-lan` instead
of offering the code to a phone, or, when `--control-lan` was given and no network address
was found, to the network connection and a restart (`qr::advice`). Without a code beside
it (to a file, or none made) the console's advice does not mention scanning.

Copying from the game's egui panels (the card's and the drawer's **copy** buttons, and
selected text with the copy key: Cmd+C on macOS, Ctrl+C on Windows and Linux) goes
through `crates/m7-app/src/egui_copy.rs`.
bevy_egui does this only with its `manage_clipboard` feature, which stays off: on Linux it
would add `smithay-clipboard`, not otherwise in the tree. Instead the copy key is handed to
egui as its copy event at the start of each pass, and the text egui copies goes to Bevy's
own clipboard (the one the screenshot key uses), with a toast saying whether it took the
text. The key is read from Bevy's keyboard input with `keymap::Platform`, the game's one
choice of command modifier (Cmd on Apple systems, Ctrl on Windows and Linux; Ctrl on macOS
and the Windows / Super key elsewhere are no modifier), which also names the key in what
the game shows (`Platform::copy_key`); its test covers the three platforms by argument.
Bevy's clipboard is the system one on all three (`arboard`); on Linux it uses Wayland's
data-control protocol when the compositor offers it, else X11, and with no display it is
refused and the toast says so. Desktop builds only; the web build is unchanged. With the
command modifier held, the editing keys (A, C, V, X: `keymap::EDIT_KEYS`) start no one-shot
action bound to the key alone, so Cmd-C does not also switch the camera, Cmd-V mute the
sound or Cmd-X work the car's own control. No new dependency.

The code is made by the `qrcode` crate (0.15, MIT OR Apache-2.0, default features off: no
dependencies of its own; it needs Rust 1.85, well under Bevy's 1.97.1), byte mode at
error correction level M. A crate rather than an encoder of our own because the
Reed-Solomon blocks, the module order and the mask choice are easy to get subtly wrong and
it is well used. Its output is checked in the tests by a reader of our own, written from
the standard (format bits, fixed patterns, masks, block layout and each block's
error-correction codewords), for versions 1 to 6, which hold every tuning page address
(at most 98 bytes); it also reads two codes made by another encoder (the system's on
macOS), at versions 3 and 6. The card is not drawn in tool runs unless `--qr-card` is
given, nor in note mode. On the touch layer a touch that starts on the card reaches no
touch control under it (`touch_view::track_touches` reads the card's place from
`ControlUi::card_rect`).

## Tests and physics tools

```sh
cargo test --release --workspace      # unit, physics and drivability tests
./target/release/7m --selftest        # headless end-to-end check
cargo run -p m7-physics --release --example report     # handling metrics
```

The tests do not depend on the machine's speed or load: the throughput checks (physics
steps per second, nearest-section lookups) only print their figures unless
`M7_PERF_ASSERT=1` is set (the physics tests' step costs then time 20 s of driving
instead of 2 s), and the chunk-streaming tests use modelled build times.

Building a car costs 0.2-0.35 s of CPU (its frame's modes and its own 3.2 s settle), as
much as a few seconds of driving. The physics tests that run a car many times build it
once and put it back as built before each run (`as_built` in
`crates/m7-physics/tests/built`), and a run that several tests of one file read, such as
the 40 m constant-radius ramp, is made once and shared (`once` in
`crates/m7-physics/tests/once`). Runs that are independent go side by side over the cores
(`par_map` in `crates/m7-physics/tests/par`).

The training area's report of every car through every piece (slow, about half a minute
on many cores; what the guide's [training area](manual.md#the-training-area) section quotes):

```sh
cargo test --release -p m7-app -- --ignored course_table --nocapture
```

The Scrub Loop's measurements (what the guide's [Scrub Loop](manual.md#the-scrub-loop)
section quotes) are part of the normal run; with `--nocapture` they print their figures.
The loop is built once per test process (`Circuit::shared()`).

```sh
cargo test --release -p m7-app -- circuit::tests::the_lap_measures --nocapture
    # the lap's length, steepest grade, tightest bend, nearest legs and each station's
    # distance; M7_LAP_PROFILE=1 adds the lap's profile every 10 m
cargo test --release -p m7-app -- loop_tests --nocapture
    # a_fair_lap_for_every_car (each car's careful lap time),
    # the_bowls_berm_gives_a_car_back (into the bowl at 10 and 12 m/s),
    # the_trial_beside_the_carousel (who gets through the Trial, and its time against
    # the carousel's); about two minutes on many cores
cargo test --release -p m7-app -- course_tests --nocapture
    # R along the lap and the Trial (r_along_the_lap_and_the_trial), from beyond a
    # windrow (r_from_beyond_a_windrow_is_back_on_the_way), off the track with a run
    # going, out of the bog (a_car_stuck_in_the_bog_gets_out_with_r); the handbrake on
    # R's steepest spots (the_handbrake_holds_every_car_where_r_puts_it); the cuts
    # across the land (cutting_across_the_land); the windrows
    # (windrows_are_crossed_and_climbed, a_car_left_on_a_windrow_gets_off); the step
    # cost (step_cost_on_the_courses, step_cost_stuck_in_the_mud)
```

To follow one car round the lap, `one_car_traced` (ignored) drives the row `M7_LAP_CAR`
of `loop_tests::LAPS` (0 the 4x4 with the lever in, 1 lever out, 2 the roadster, 3 the
city car, the default, 4 and 5 the cup hatchback on slicks and on road tyres, 6 the
saloon, 7 the bus) at the careful pace, and `M7_LAP_TRACE=FROM,TO` prints it every
quarter second between those distances along the lap [m]:

```sh
M7_LAP_CAR=6 M7_LAP_TRACE=900,1000 cargo test --release -p m7-app -- --ignored one_car_traced --nocapture
```

The tyre and ground sounds and the marks (see the design notes, "The ground's sound and
marks") have slow or file-writing checks of their own, all ignored by default. The
`--autodrive` scripts keep process-wide state, so run these one at a time
(`--test-threads=1`):

```sh
M7_FEEL_WAV=DIR cargo test --release -p m7-app ground_wavs -- --ignored --test-threads=1 --nocapture
    # a WAV per training strip (hatchback 4x4 on --autodrive) and its spectrum figures
cargo test --release -p m7-app lot_drive_raw -- --ignored --test-threads=1
    # the lot drive's tyre sound is the same, sample for sample, as before the ground
    # voices, and its ground voices (the asphalt's rolling noise) as when they came
    # (hashes); with M7_FEEL_RAW=FILE the tyre sound is also written there as raw samples
cargo test --release -p m7-app -- --ignored voice_costs feel_costs --test-threads=1 --nocapture
    # what the voices cost the audio thread, and the marks the main thread
```

The sound lab (`crates/m7-app/src/sound_lab.rs`, tests only) drives a car by script on a
flat plane of one ground (the training strips' and the Scrub Loop's physics grounds) and
renders the game's three sources (engine, tyres, ground) as `feed` feeds them:

```sh
M7_SOUND_DIR=DIR cargo test --release -p m7-app tagged_clips -- --ignored --nocapture
    # 48 kHz WAVs of the full mix named by car, ground, manoeuvre and speed
    # (4x4_gravel_steady30.wav, ...), with manifest.csv (speeds held, events, levels);
    # M7_SOUND_ONLY=TEXT keeps the clips whose name contains it
cargo test --release -p m7-app -- --ignored ground_levels ground_vs_engine --nocapture
    # the grounds' dB(A) against asphalt at 50 km/h, layer by layer, and the table of
    # road against engine in dB(A) at 5, 30, 50 and 60 km/h
cargo test --release -p m7-app sound_diagnose -- --ignored --nocapture
    # half-second rows through a few clips: speed, slide, layers, levels, spectrum
```

`--autodrive` started in the training area (`--at gravel`, `--at mud-pit`, ...) drives
down the strip it starts on: up to 8 m/s, a weave on the throttle from 5 to 9 s, then hard
braking. Elsewhere on the lot it does the lot's usual pull-away and power slide.

What is drawn against what the wheels feel, along the whole Tusa - Cefalù route (about
half a minute; needs the baked scene):

```sh
cargo test --release -p m7-app -- --ignored drawn_against_felt_survey --nocapture
M7_SURVEY_OUT=cells.csv cargo test --release -p m7-app -- --ignored drawn_against_felt_survey --nocapture
    # also a CSV of every 32 m cell holding a disagreement over 5 cm, by kind
```

It samples every chunk along the road on a 0.5 m raster and compares the top drawn
surface a car could stand on (faces at most 60 degrees off level) with the top level the
physics feels there. One row per kind of drawn surface: how many points agree within
2 cm, and how many stand under or over the felt ground in bins (-50 cm, -10, -2, +2,
+10, +50), with the worst of each and its place. Over means the car would sink into what
is drawn, under that it would float over it. Read the rows with the kind in mind: the
railway's two rows include the overhead line and the platforms where they are the top
drawn surface (over by 0.5 m and more), and the 1 cm ramps of the rails' and sleepers'
sides are steeper than the survey's 60 degrees, so a point on one counts as drawn under
the felt ramp (4 to 15 cm). Beside the track, the platforms (within 90 m of a station
building) are a row apart from the caps and the rest; off the track, the road ends'
barriers apart from the minor roads; and in the scenery layer the railway's bridge decks
and the viaducts the track runs on apart from the road viaducts and the arches' masonry.
`crates/m7-scene/examples/lookup_bench.rs` times the
physics' height lookup along every road with and without the railway's bed
(`SceneTerrain::without_ground_set`) and prints the points where the two differ. On a
busy machine its figures move by a few nanoseconds from run to run: compare runs taken
one after the other, or count instructions (`/usr/bin/time -l` on macOS prints the
instructions retired).

### The earth's hash

`the_earths_triangles_are_mains` (`crates/m7-scene/tests/ground.rs`) holds the earth
behind walls in the ground set to the triangles main felt before the earth joined the
set: their count, how many are walls' tops, and a hash of every triangle's part and
coordinates' bits (`FILL_ON_MAIN`, tusa-cefalu of scene pack 3). The counts are checked on
every platform; the hash only on a macOS arm64 build, where it was recorded: Linux's maths
library differs in the last digits (GitHub's Linux runners gave the same counts and another
hash), as with the roadster's trace, and elsewhere the test prints that the hash check is
skipped (seen with `--nocapture`). On every platform the test also walks the earth again in the same run, as main
did (`backfill::backfill` at roughness 1 per wall, then `Backfill::surface` and `top`), and
holds the set's earth to it triangle for triangle: that shares the earth's builder with
the set, so it checks what the set does with the earth (which walls, the order, the parts,
the on-edge rule), not the builder itself. The counts and hash are checked on scene pack
3 only (the test reads the file's own checksum, its last 8 bytes); on another bake only
the walk is, since main's code of then cannot read a newer file. The ground and
minor-road tests' other recorded figures are kept by bake in the same way (`PACK3` and
`TOWN_19E3A35` in `ground.rs`, `MINOR_BAKES` in `stream_tests.rs`): a bake with no row
fails and names its checksum, and its figures are measured, their causes found, and
recorded beside the others. The figure comes from
main's own code, which this tree no longer has (main's index of the earth, and its
`Backfill` without the roughness argument), so it cannot be recomputed here: the test's
copy of that index (`OldFill`) and its walk read this tree's `Backfill`, and would only
check this code against itself. After a rebake, recompute it in a checkout of main at d330a8c
(before the earth joined the set) with this file as
`crates/m7-scene/tests/zz_fill_hash.rs` (not committed there):

```rust
// The hash of every earth triangle main felt (main's walk over `t.backfill().walls`).
use m7_scene::{Scene, SceneTerrain};
#[test]
fn fill_hash_on_main() {
    let dir = std::path::PathBuf::from(std::env::var_os("M7_SCENES").unwrap());
    let scene = Scene::from_bytes(&std::fs::read(dir.join("tusa-cefalu.m7scene")).unwrap()).unwrap();
    let t = SceneTerrain::new(&scene);
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |b: &[u8]| {
        for &x in b {
            h ^= x as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    let (mut n, mut tops) = (0usize, 0usize);
    let flat = |p: &[[f64; 3]; 3]| {
        let e1 = [p[1][0] - p[0][0], p[1][2] - p[0][2]];
        let e2 = [p[2][0] - p[0][0], p[2][2] - p[0][2]];
        (e1[0] * e2[1] - e2[0] * e1[1]).abs() < 1e-9
    };
    for (w, bf) in scene.walls.iter().zip(&t.backfill().walls) {
        let Some(bf) = bf else { continue };
        for i in 0..w.pts.len() - 1 {
            let s = bf.surface(i).map(|p| (p, 0u8));
            let top = bf.top(w, i).into_iter().flatten().map(|p| (p, 1u8));
            for (p, tag) in s.chain(top) {
                if flat(&p) {
                    continue;
                }
                n += 1;
                tops += tag as usize;
                feed(&[tag]);
                for q in p.iter().flatten() {
                    feed(&q.to_bits().to_le_bytes());
                }
            }
        }
    }
    println!("{n} triangles, {tops} of walls' tops, hash {h:016x}");
}
```

```sh
M7_SCENES=DIR cargo test --release -p m7-scene --test zz_fill_hash -- --nocapture
```

For busa, read `busa.m7scene` instead of `tusa-cefalu.m7scene` (pack 3 gives 851 771
triangles, 386 616 of them walls' tops; the test holds only tusa-cefalu's figure).

This works while d330a8c's code can still load the scene. A later scene format it cannot
read ends it, and once this branch is merged no main has the old index any more. From
then on the figure can only be carried forward by showing that the earth's builder
(`Backfill` and the walk over its walls) has not changed, or re-derived from this stage's
parent commit, as long as that commit can load the scene.

More examples in `crates/m7-physics/examples/` (`handling`, `oversteer`, `clumsy`,
`hsearch`, ...) print handling metrics and search setup spaces.

## Challenges

Every place with a timed run is one entry of the table in
`crates/m7-app/src/challenges.rs`: its `Place` (the key the best times are saved under)
and its `PlaceDef`, written in the place's own module (`circuit::PLACE`,
`test_yard::PLACE`, `road_course::PLACE`): its name, the words of its cards and readout,
and, for a challenge on the lot's ground (one challenge per ground), its ground, its
course, its `--at` points and its START board. What a run does (laps or one finish, a
line or a box to start, the checks, the cones, where R and the restart key put the car)
is in the `courses::Course` the entry builds. `Place::lot()` walks the lot's
challenges; the run, the HUD, the cards, the lot's cones and start markers read from
there. How to add one, and the rules (start
box, cones, the triangle budget): `AGENTS.md`, "Adding a challenge". The design and its
inventory: `docs/superpowers/specs/2026-12-18-challenge-table-design.md`.

## The coast road's timed run

The course is defined in `crates/m7-app/src/road_course.rs` (`START`, `FINISH`,
`SPLITS`): each point by a name and how to find it in the scene when it loads (a place
of the scene, a structure, a side road's mouth, the level crossing near a map point, a
map feature's latitude and longitude, all from the map the scene is baked from), never
by the road's coordinates. To move a point, change its `Find`; to add a split, add a
`Mark` in its order along the road. `road_course_tests.rs` checks, on the baked scene,
that every point is found, in order, 1.4 to 3 km apart, and that a drive down the lane
times each split and the finish (it prints the course with each point's km and where its
name comes from):

```sh
cargo test --release -p m7-app road_course -- --nocapture
```

The marks on the road (`course_view.rs`: the bands, the gates) and the route hints
(`road_course::mouths`: a row of cones across each side road meeting the route, out only
while a run's clock is going, `Sim::hint_cones`) are found from the same resolved course,
so they move with it. `M7_HINT_CONES=1` puts the hints out with no run going (pictures).
The log has one `timed run:` line for the start, each split, the finish (with its verdict)
and a run's end (with why). A drive recorder file (`telemetry.csv`) replays through the
timer, printing what the panel showed and when:

```sh
M7_TRACE=~/Library/Application\ Support/7m/telemetry.csv \
  cargo test --release -p m7-app replay_a_drive_recording -- --ignored --nocapture
```

A split that ends up within 1 km of the start, of the split before it or of the finish,
or past the finish, is left out with a line in the log (`timed run: split ... left
out`). The course version (an FNV-1a fingerprint of the points' names and stations to the
metre and of the route's centre line and height between start and finish to 0.1 m) and
the scene's identity (a fingerprint of its roads, places and counts of what it holds)
are what a record is tied to.

The records, `road_records.json` in the data folder (`M7_HOME` when set; the browser's
storage on the web), one pretty-printed JSON object:

```json
{
  "about": "7m: timed runs on the real roads. ...",
  "format": 1,
  "courses": [
    { "version": "1a2b3c4d", "scene": "tusa-cefalu 5e6f7a8b", "start": "Lampare",
      "finish": "Cefalù", "length_m": 22623.0,
      "splits": [ { "name": "Camping Lo Scoglio", "m": 1588.0 }, ... ],
      "first_seen": "2026-12-17" }
  ],
  "runs": [
    { "course": "tusa-cefalu", "start": "Lampare", "version": "1a2b3c4d",
      "scene": "tusa-cefalu 5e6f7a8b", "driver": "Player", "car": "city-car",
      "car_name": "city car", "fitted": "gear changes by the car, tyres ...",
      "input_aid": false, "road": "", "time_s": 1298.412, "time": "21:38.4",
      "splits": [ { "name": "Camping Lo Scoglio", "m": 1588.0, "time_s": 92.731 }, ... ],
      "date": "2026-12-17", "game": "0.2.1" }
  ]
}
```

One row per course version, driver and class (`car`, `fitted`, `input_aid`, `road`):
that driver's best. `time` is `time_s` as the game shows it, for reading; `time_s` is
what is read back. Rows that cannot be read are skipped; a file that cannot be read is
taken as empty (and replaced by the next record). The driver's name is in
`driver.json` (`{"driver": "Player"}`) next to `graphics.json`, the same name the yard's
and the loop's "Who's driving?" offers and saves.

## Profiling a drive

`tools/profile.sh build` builds `target/profiling/7m`: the release code with symbols kept.
Run it and drive as usual; in another terminal `tools/profile.sh sample [seconds]` samples
the running game (macOS `sample`, Linux `perf`) and writes a call-tree report to
`target/profiling/reports/`. The drive recording's `frame_ms` / `phys_ms` columns say
where on the road the slow frames were (see [the guide](manual.md#telemetry-and-replay)).

## Web build

A browser version (WebGL2; the parking lot and the Tusa to Cefalù road, keyboard and gamepad, no
force feedback) is built by hand with a script, not in CI:

    rustup target add wasm32-unknown-unknown
    cargo install wasm-bindgen-cli --version <the wasm-bindgen version in Cargo.lock> --locked
    web/build.sh
    python3 -m http.server 8080 --directory web/dist   # then open http://localhost:8080/

`web/dist/` holds the page, the JS and wasm, and `assets/scenes/tusa-cefalu.m7scene` (69 MB, copied from
`$M7_SCENES` or `assets/scenes/`; `SCENES="" web/build.sh` leaves it out). wasm-opt is used when it is installed
(`WASM_OPT=0` skips it). Serve the folder from any static web server.

Options go in the address: `?scene=tusa-cefalu` (default: the parking lot), `?quality=low|medium|high`
(default auto, with the same governor as the desktop game), `?setup=NAME`, `?at=...`.
Settings, controller bindings and saved setups are kept in the browser's local storage
(keys `7m/...`) instead of the user folder; the drive recorder (telemetry.csv) is off.

## iPad build

The touch layer (`touch.rs` for the layout and the fingers, `touch_view.rs` for the
overlay and the HUD's fit, `touch_menu.rs` for the menu, the replay bar and the help
picture) is on only on iOS or with `--touch`; elsewhere its systems do not run and the PC
game is as before. Controllers on iOS are read by `ios_pad.rs`, because gilrs has no iOS
backend: it polls Apple's GameController framework each frame and writes Bevy's own
gamepad messages, so the rest of the game takes an iOS controller as any other. That is
the one dependency the iPad adds, `objc2-game-controller` 0.3, iOS only; it is built on
`objc2` 0.6 and `objc2-foundation` 0.3, which the tree already compiles for iOS.

Pictures of the iPad layout come from the Mac:

```sh
M7_SNAPSHOT_AT_FRAME=999999 ./target/release/7m --touch --size 2360x1640 \
    --screenshot ipad-touch.png              # add --touch-menu for the menu
```

To try it on an iPad (landscape, connected by cable, Developer Mode on; the layout is made
for the iPad Air 11-inch):

```sh
rustup target add aarch64-apple-ios
cargo check --release --target aarch64-apple-ios -p m7-app   # must give no warnings
M7_IOS_IDENTITY="Apple Development: ..." M7_IOS_PROFILE=path/to.mobileprovision \
    scripts/package-ios.sh device
xcrun devicectl list devices
xcrun devicectl device install app --device <device id> dist/ios/7m.app
```

On the iPad check: the help picture at the first start, pausing the game; steering and
throttle with two thumbs at once; a thumb sliding off a pedal; every menu row, the replay
bar and HELP; a swipe into Control Center while holding the throttle lets it go; the HUD
inside the screen's safe area, and a tap at the very corner of each corner button and at
the bottom of each pedal lands on it. With a controller: stick, triggers and buttons
drive, the Menu button opens the menu, the d-pad, A and B work in it, and the touch
controls hide. Read the frame rate on the HUD's fps line with the touch controls shown and
hidden: 60 fps is the floor. `xcrun devicectl device process launch --console --device
<device id> io.github.baol.m7` starts the app with its log in the terminal; a warning
there that the window is not the screen means the touches may be offset.

iOS 27: the app does not use UIKit's scene life cycle (winit 0.30 has none), and iOS 27
stops at launch an app linked against its own SDK without it. `scripts/package-ios.sh`
therefore stamps the binary as built with the iOS 18 SDK (`xcrun vtool
-set-build-version`), which the system runs the old way; this was tried on an iPad with
iOS 27. `M7_IOS_SDK_STAMP=0` skips the stamp. An App Store build would need the real scene
life cycle.
