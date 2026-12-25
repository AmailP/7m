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
- All four scripts put the world's scene bricks into the package: `assets/world/v11/`, filled
  by `scripts/fetch-bricks.sh` from the pack listed in `packaging/bricks.txt`, or by hand
  while none is listed.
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
  `.github/workflows/ci.yml`, so that the answer comes in about half an hour. The `game`
  job builds the game with warnings as errors, runs its tests and the self-test (its
  last line must be `SELFTEST PASSED`). The `crates` job runs the tests of the physics,
  the scene crate and the MCP server, with warnings as errors too, and checks that the
  web build compiles. Both fetch the scene files first (`scripts/fetch-scenes.sh`),
  so the tests that drive on the baked road run there; without the scene they pass
  without doing anything. A newer push cancels the run in progress; it never runs on a
  schedule. It also runs on main for a push that changes `Cargo.lock` or the workflow,
  and that run saves the build cache every pull request reads; pull requests save none
  (theirs would be read by themselves alone). Main's cache is missing after a new stable
  Rust, after a week in which nothing read it or when the run on main failed: the workflow
  is then started by hand on main (Actions, ci, Run workflow), about $0.25. GitHub keeps
  10 GB of caches; one set of main's is up to 1.6 GB, and past the limit the ones read
  longest ago are removed first.
  What it does not cover, and stays a local run before a push:
  - la Scheggia's regression trace, whose hashes are of a macOS build (Linux's maths
    library differs in the last digits): run it on a Mac;
  - the game's four longest tests, skipped by name in the workflow's Tests step. Together
    they are 45% of the working time of the game's tests on GitHub's four cores (24
    December 2026; working time is all cores added up), each of them many drives over the
    same ground. They are plain tests, so the full round on the Mac runs them, before every
    push. A test renamed here is renamed in the workflow too, or it runs there again:

    | Test | What it holds | Working time |
    |---|---|---|
    | `course_tests::cutting_across_the_land` | a cut across the Scrub Loop's land is no quicker, or is caught | 17 min |
    | `loop_tests::the_trial_beside_the_carousel` | the Trial is quicker for no car; the 4x4 gets through | 11 min |
    | `loop_tests::the_bowls_berm_gives_a_car_back` | every car too fast into the bowl finishes its lap | 11 min |
    | `road_eval::road_setup_beats_default_on_the_road` | the road setup against the default on the coast road | 8 min |
  - the slow village drives (`cargo test --release -p m7-app -- --ignored village`; with
    `VILLAGE_ONLY=NAME` only the drives whose name contains NAME, with
    `VILLAGE_PROGRESS=1` each drive's start and end on stderr, so that a watch can stop
    a run whose drive takes too long, with `VILLAGE_WALL_S=N` a drive given up after N s
    of wall-clock time; `village_near_a_place_every_street_both_ways` drives the streets
    within `VILLAGE_RADIUS` m, 800 by default, of the place `VILLAGE_NEAR` of the scene
    `VILLAGE_SCENE`, read from `M7_SCENES`: a world area's streets from its world bake
    named as its scene) and the other `#[ignore]` tests;
  - linking the web build (`cargo check` only) and running it in a browser;
  - anything drawn: runners have no graphics device, so no screenshots and no frame rate;
  - macOS, Windows and iOS, which stay in `release.yml`.

  Cost at list price ($0.005 a minute, the jobs' minutes added up): about 45 min, $0.23 a
  run, estimated from the runs of 24 December 2026 (game about 29 min, crates 15, the third
  job 1). Without main's cache the game's build takes about 5.5 min more, $0.03.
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
  one region again after every save of its map files (the edit loop:
  [real-roads.md](real-roads.md#the-edit-loop)).
  `m7-bake` stops when the data folder's window, photo list or map differ from the
  checkout's `data/NAME`; `--own-inputs` goes on with them. `m7-bake --scene NAME DATA_DIR
  --count-buildings BRICKS_DIR [--but WAY,WAY]` counts the map's buildings against those of a
  folder of scene bricks, brick by brick, and fails when one is missing without a reason or its brick is not there. The test
  `cargo test --release -p m7-scene --test buildings` (with `M7_WORLD`) holds a set to the
  number of buildings of every brick, houses found in the lidar too: the new counts of a
  changed set go in `crates/m7-scene/tests/buildings.txt`.

Design notes: [design.md](design.md). How the crates and the game's modules fit together,
as diagrams: [architecture.md](architecture.md).

The world scene (a beta; with the lot, the scenes a player drives in, `SceneId::PLAYED`: a road
baked into a file of its own is entered by the tests alone, `scene::FILE_SCENES`; design in
`docs/superpowers/specs/2026-12-19-world-scene-design.md`, plan in
`docs/superpowers/plans/2026-12-19-world-scene.md`) is tiled by S2 cells
(`m7_scene::s2cell`) in a true-metre frame (`geo::Tangent`, `s2frame`). Its tools so far:

- `m7-bake --world busa DATA_DIR OUT_FILE` bakes an area of the world scene for format
  v10, in a frame of its own touching the earth at the area's point, as one scene file
  (default `assets/scenes/world-busa.m7scene`): the same data and settings as the scene of
  that name (`--scene busa`), whose metres are its bricks' (below). `--world tusa-cefalu`
  does the same for the coast road, `--world etna` for the SP92 up Etna, whose terrain is a
  10 m elevation model, not lidar: `window.json`'s `terrain` section names it with
  `"format": "geotiff-utm"`, GeoTIFF files in any UTM zone (the zone from each file's
  GeoKeys), interpolated bicubically onto the nodes (`m7_scene::utmdem`;
  [real-roads.md](real-roads.md#etna-a-world-area)). With `--region PRESET` only that
  region is baked, as `world-REGION.m7scene`. An area's orthophoto measurements have a
  cache of their own (`measurements/world-AREA.txt`, none written yet): without the
  orthophoto tiles such a bake does not run.
- Every scene is baked in the metres its scene bricks use: the frame of the level-5 cell
  holding it (`geo::Tangent::cells`), from the cell's centre, its grids starting at whole
  multiples of 256 m. The coast road lies some 78 km west and 37 km north of its cell's
  centre, so its places read like `-68626,-36571`. What was measured by hand in UTM grid
  metres about the scene's origin (the feature file's lists, the points and boxes written
  in `bake/landmarks.rs`, `bake/cefalu.rs` and `bake/street.rs`) stays in those metres and
  is carried over point by point (`bake::hand`): the landmark code reads the terrain
  through `hand::Hand`.
- `cargo run --release -p m7-scene --example places -- tusa-cefalu < OLD > NEW` turns the
  places of the packs up to pack 5 into today's: `--at X,Z,HEADING`, `--shots` lines with
  their `look`, `[X, Z]` points; with an old and a new scene file after the name also
  stations of the route (`s NUMBER`). Notes and shot lists taken before pack 6 need it. With `--back`
  at the end, the other way round: from a place read in the game to the metres the feature
  file is written in.
- `m7-bake --cut-world world-busa.m7scene OUT_DIR` cuts the area into its felt tiles
  (S2 level 13, about 1 km), written as `OUT_DIR/v10/13/<token>.<checksum>.m7t` (`v10`: the folder of the map
  format, `m7_scene::world::version_folder`);
  `m7-bake --info` reads one. `cargo test --release -p m7-scene --test world_cut` checks
  that every tile answers as the whole area, bit for bit (it needs `world-busa.m7scene`
  and `tusa-cefalu.m7scene` in `$M7_SCENES`; `M7_CUT_STEP` sets the spacing of the points,
  7 m by default).
- Scene bricks, format v11 (what the game reads; design note
  `docs/superpowers/specs/2026-12-20-scene-bricks-v11.md`): `m7-bake --scene NAME` bakes
  the scene pack's file and, beside it, its ground as measured (`NAME.heights`); the two
  are what the bricks are cut from, so the pack and the bricks are one bake. To bake a few
  bricks again, `m7-bake --scene NAME --bricks 478210c,4782114 DATA_DIR OUT_DIR/` reads the
  ground round those alone and writes `NAME-bricks.m7scene`, `.heights` and the list
  `NAME-bricks.bricks`; `7m --bake-world` cuts the listed bricks and no others from it, each
  the same bytes as from the whole scene's bake ([real-roads.md](real-roads.md#chosen-bricks)).
  `7m --bake-world
  NAME.m7scene --bake-out OUT_DIR --world-format v11` writes the scene's bricks into
  `OUT_DIR/v11/` (`world_bricks`): the map's set in `osm/`,
  the heights in `open/`, the brick lists (`osm/5/<token>.list`) and the index last. Into
  a folder holding bricks already, it measures every border with a brick there that it
  does not make and ends its output with the report: `borders: N with published bricks,
  S the same, D differing, U not read`, a line per differing border (`BRICK beside
  published NEIGHBOUR:` the ground as built and as measured, road height and road line,
  each the largest with where it is and the typical with the count compared; the nodes
  held on one side only; land cover; the widths' largest; the roads on one side only;
  road samples moved and renumbered; and the things on one side only, by kind), then one
  `border-json {...}` line per border with the same figures. The report never stops the
  bake; a neighbour that cannot be read is named in it. Each kind is compared over the
  margin a brick holds (ground and land cover 128 m, roads and paved patches 48 m,
  railway 128 m, the rest 32 m); the full list is in the design note. Two windows of one
  scene's data, each baked with `m7-bake --scene NAME`, are baked into
  one folder and their borders reported by `M7_WINDOW_A=A.m7scene M7_WINDOW_B=B.m7scene
  M7_WINDOW_OUT=DIR cargo test --release -p m7-app two_windows_measured -- --ignored
  --nocapture`, which empties both DIR and `DIR-alone` (the second scene's
  bricks baked on their own) first, and fails unless the bricks 1 km or more inside both windows (their map and
  heights; not the coarse cells, which reach past the cut) are the same bytes in both. Scenes in different
  level-5 cells go into one folder, each in its own cells' frame (the coast road and the Busa: one
  pack); a level-5 cell the folder already holds in another frame it refuses: an older
  bake's, or a neighbouring scene's whose distant ground reaches into that cell (such a scene goes
  into a folder of its own). `M7_BRICKS=FOLDER/v11,PACK.zip cargo test --release -p m7-app
  every_listed_place_has_ground -- --ignored --nocapture` puts the car at every place such
  folders and packs list. The coarse cells it shares with
  bricks there it writes over them (its own ground's values, the published ones beyond).
  The places G and `--at NAME` go to are listed per level-5 cell in
  `osm/5/<token>.places` (`m7_scene::places`, JSON), written with the bricks
  (`places::lists`): the places on the map in those just baked or starting there, the others kept.
  `7m --bake-world NAME.m7scene --bake-out REF_DIR` bakes the `v10` reference of the same
  file. `7m --check-bricks OUT_DIR --against REF_DIR [--sample N] [--payloads
  DIR]` reads the bricks back against that reference: each felt tile equal to its brick
  read back, each level-15 picture built from the bricks equal to the stored one, with
  the build times. `M7_WORLD=OUT_DIR/v11` drives one;
  so does an address serving `OUT_DIR` (`python3 -m http.server -d OUT_DIR 8000` and
  `M7_WORLD=http://localhost:8000`), downloaded into the cache as the bucket's `v11/`.
  `cargo test --release -p m7-app -- --ignored why_pictures_differ` (with `M7_SCENES`
  holding the area, `M7_DIAG_V10` its reference bake, and `M7_DIAG_V11`
  its bricks) names, for each level-15 picture built from a brick that differs from the
  reference's, the narrowest margin of the brick's cut that gives the reference's picture; with `M7_DIAG_PIECES` (cell
  tokens), `why_far_pictures_differ` (`M7_DIAG_VARIANTS`: `M/GM` margins, `roads`,
  `roads<`, `roads>`) shows what differs layer by layer and where, `why_walls_differ`
  compares the walls and the ground set there, and `where_pieces_are` prints each cell's
  middle for `--at`. These four live in `world_bricks_diag.rs`. Two more ignored tests
  need the coast road with its heights
  (`tusa-cefalu.m7scene` and `.heights` in `$M7_SCENES`) and take some minutes:
  `cargo test --release -p m7-app -- --ignored bricks_read_back_and_draw_as_the_area
  an_edit_changes_only_the_bricks_round_it`.
  `cargo test --release -p m7-app -- --ignored every_brick_holds_the_ground_set_it_draws`
  cuts every scene in `$M7_SCENES` into its bricks and names each square whose walls' earth,
  kerbs, railway bed, platforms or decks a brick lacks (seconds, no heights needed).
  `cargo run --release -p m7-scene --example heights_size -- AREA.m7scene AREA.heights
  OUT_DIR [--codecs]` measures how the heights and the carving compress.
- A scene pack as one file (`m7_scene::brick_zip`): `7m --zip-bricks OUT_DIR --zip-out
  coast.zip` writes the bricks of `OUT_DIR/v11/` as a zip, and `M7_WORLD=coast.zip` or
  `--baked-url coast.zip` drives it as it drives the folder. The files are stored, not
  deflated (the bricks are already), under their names in `v11/` (`index.m7i`,
  `osm/...`, `open/...`), in the order of their names and with one fixed time, so the same
  folder gives the same bytes. The zip takes the index and everything in the two sets (the
  lists, the bricks, a `LICENCE.txt` if one is there) but the objects no brick list names;
  a listed brick that is missing stops it. The game reads the zip's directory, at its end,
  then each object when it is needed; a zip that is cut short, damaged, compressed or
  without bricks is refused and says which. A zip holds less than 4 GB and 65,535 files.
- `7m --bake-world world-busa.m7scene --bake-out OUT_DIR` bakes everything else of the
  area into `OUT_DIR/v10/` (one area a folder; no window; about 2.5 min and 3 GB for the Busa,
  1.6 GB of objects): its chunks (S2 level 15, about 250 m) at `low` and full geometry,
  made by the game's own chunk builder (`15/<token>.<checksum>.low.m7m`, `.full.m7m`), the
  felt tiles listing their chunks (`13/...m7t`), the mid and far objects of the distant
  view (`11/...mid.m7m`, `9/...far.m7m`) and the directories (`5/<token>.m7t`, one part
  per area), then checks the folder. `7m --check-world OUT_DIR` checks one, of one area or
  several: every object listed is there under its checksum, nothing is there unlisted.
  `7m --merge-world OUT_DIR --merge-into ALL_DIR` puts an area into a folder of other
  areas of the format: the objects copied, the shared level-5 directories and lists merged
  (the area's parts replace its own, the others stay) and written last, then the index of
  the folder's directories (`index.m7i`, which a game reads first over HTTP), objects no
  directory reaches any more deleted, the folder checked; `OUT_DIR` is only read
  (`world_merge`; `--directories-only` merges only the level-5 files, as
  `scripts/publish-world.sh` does with the bucket's). A chunk stores its terrain grid, trees,
  shrubs and masonry as records the game draws with its own functions as it reads it;
  `M7_WORLD=DIR cargo test --release -p m7-app chunk_read_cost -- --ignored --nocapture`
  prints what reading and drawing every chunk costs on the machine it runs on.
- `7m --scene world` drives it: the objects are read from `--baked-url` or `$M7_WORLD` (a
  folder or an address, read in its `v11/`), else `assets/world/v11/` (git ignores it);
  or, once online is chosen on the globe, the bucket's `v11/` with its cache in `scenes/world/v11/` of the user data folder
  (`world_store`, `world_view`). One area at a time is open, on its own frame (the
  index's first, by the cells' numbers: Sicily before the Busa); a globe jump to another area's place opens that one. All reads go through `world_store::read_object`, where
  the download and the cache come in. `cargo test --release -p m7-app world_store` (with
  `M7_WORLD` and `M7_SCENES` set) drives the store through 6 km of the Busa and checks the
  ground felt against the whole area's, bit for bit.
- `cargo run --release -p m7-scene --example world_compare -- busa.m7scene
  world-busa.m7scene` puts the two side by side: counts, roads that differ, the felt
  ground at the same places.
- `cargo run --release -p m7-scene --example s2_table` prints a checksum of 10,000 cells;
  built with `--target wasm32-unknown-unknown`, `node tools/s2-table.mjs
  target/wasm32-unknown-unknown/release/examples/s2_table.wasm` prints the browser's.

### The course map

`course_map.rs` (the mode, the camera, the notes), `course_map/draw.rs` (what is drawn,
flat on the picture from projected world points), `course_map/goto.rs` (the names G finds)
and `course_map/text.rs` (the notes' text, written and read back). The manual's "The course
map" says what a player sees.

- `7m --course-map [KM[,HEIGHT]]` opens the map once the scene is up, the camera HEIGHT
  metres (120) over the course at KM and as far behind it; without KM at the car's place
  along the course, or the start. With `--screenshot` the picture is of the map, taken
  once the ground round the camera is drawn:
  `M7_SNAPSHOT_AT_FRAME=999999 7m --scene world --course-map 24.1,600 --size 1600x900 --screenshot map.png`.
- `M7_COURSE_MAP_NOTES="KM,text;KM,text"` with `--course-map` drops a note on the course at
  each distance, as a click there would (the same ray, from a steeper view; the same
  writing; the text `(pin)` drops a bare pin, as a gamepad does), waits for the ground under
  each (20 s at most) and, with `--screenshot`, ends the run when the set and its pictures
  are in `$M7_HOME/7m-notes`. Whatever went wrong (a distance beyond the course's end,
  ground not read, a note more than 3 m from the point asked for, a file not written) is a
  `problem:` line of the set and a warning in the log, and the run's exit code is 1. So it
  is when the map cannot open within 60 s because something else holds the game (the globe).
  A value that is not `KM,text;KM,text` stops 7m before anything opens, exit status 2. The
  first note waits 15 s for the sky's light meter, which opens from the dark at the start.
  `course_map::text::read_set` reads a set's text back (course, kilometres, metres off, way,
  street, latitude and longitude, text, and what its `picture:` line says): a session acts
  on a note from its `.txt` alone. The text and each picture are written beside the old file
  and put in its place whole, so a run ended at any moment leaves a set that is true: a note
  whose picture is missing or older than its pins has a `picture:` line
  (`text::Taken::late`). One ended in the middle of a save can leave a
  `shot-STAMP….part.png` or a `shot-STAMP.txt.part`: no text names them, the game neither
  reads nor deletes those of earlier visits, and they can be thrown away.
- The map is the first holder of the view place (`view_place::ViewPlace`,
  `docs/architecture.md`): the ground, the picture and the render origin follow its
  camera, and the car's ground is kept for leaving. The cones of the ground read stand round
  the camera too (`Sim::stand_cones`), the route's hint cones as an accepted run has them
  (`course_run::look_at`); they are taken in again on leaving.
- Its keys are functions of the table that act in the map's own mode (`When::map`), bound
  in `assets/controls/keyboard.json` under `fixed`; `course_map` itself is a key of the
  layouts and can be changed in the drawer. The gamepad's are `input::MAP_PAD`, beside the
  driving map `PAD_MAP`, and listed under it in the Controller tab. A hidden run takes no
  keys or mouse while the map is open: the scripted notes and the option are how it is
  driven there.
- The course comes from `road_course::here` (`Resolved`): nothing in the map names a
  course or a place.

### The world scene's globe

The globe over the game
(`docs/superpowers/specs/2026-12-19-world-globe-design.md`): the earth as a sphere, the
grid of the world's objects (S2 levels 5, 9, 11 and 13) and the tiles that exist, in one
colour where they are in the cloud and in another where they are on this machine's disk.

- Its key (`globe`, `Mod+KeyG`) and the touch menu open it, not during a timed run
  (`globe::Ask`); `7m --globe` opens it at the start. The game holds still under it. `7m --globe
  45.885,10.842,12` puts the camera over a latitude and longitude at a height in
  kilometres (1.5 to 25,000); with `,jump` after the height the car is driven to that
  place at once. Drag turns the earth, the wheel zooms, the arrow keys and
  Page Up / Page Down do the same, Home goes to an area's start, Esc closes it. A click
  chooses a place and Enter drives there: the world scene becomes the scene and the car
  goes onto the nearest road within 1.5 km, in its right-hand lane (`globe_jump`). Only
  where the tile is on this disk; elsewhere the line at the bottom says why not. A
  folder of scene bricks (`v11`) is listed from its bricks (`globe_world::list_bricks`):
  every brick's tiles, its places and its starts; the bricks of an address show as in the
  cloud. The
  globe then dives onto the place and the game's camera comes down behind the car, in one
  move (`globe_shot`); `M7_GLOBE_HOLD=S` stops that S seconds into the descent, for a
  picture of the moment. The line at the bottom says what is under the pointer. With `--screenshot` it is rendered offscreen like any other view.
- The globe's map is pictures from straight above of every tile, drawn from its own
  chunks, and of the mid and far cells above them: objects like the world's others
  (`<level>/<token>.<sum>.top.m7p`, listed for each directory in `5/<token>.top.m7l`).
  `7m --bake-world` makes them; `7m --bake-top DIR` adds them to a folder baked before
  (the Busa: 46 MB, 5 s); `7m --check-world` checks them; `scripts/publish-world.sh`
  uploads them. Of scene bricks they lie in `osm/`, drawn from the bricks by `7m --bake-top
  DIR`, and `--check-bricks` checks them. The globe shows them close in, fetched as they come into view. `cargo run --release -p m7-scene --example
  top_show -- FILE.m7p OUT.jpg` writes one as a JPEG to look at.
- What exists is read in the background from one of two sources, every area of it. The
  globe starts on the one the game drives the world scene
  from (`world_fetch`: `--baked-url` or `M7_WORLD`, a folder or an http(s) address; else a
  baked world in `assets/world`; with none it says so). No host is asked for anything before
  the switch is set to online or an address is given: a reader of an address is made by
  that choice alone (or by `M7_GLOBE_SOURCE=online`, a developer's, below) (`world_fetch::side`), and every request goes out in one place
  (`Fetcher::call`), which the tests refuse and count. Its switch (Space, or a click) goes to the other
  side (`world_fetch::Side`, `side`): this machine's is the folder or zip given, else
  `assets/world`; the online one the address given, else the bucket of
  `packaging/world.txt`, with its cache in `scenes/world/v11` of the user data folder. `M7_GLOBE_SOURCE=local`
  or `online` starts it on that side, for a picture. A side is read once in a run (again
  when it could not be read whole): bricks baked while the game runs show at the next start. An open world reads from the folder it
  was opened at for as long as it is held (`world_store::open_at`, `world_fetch::fetched_at`),
  so the two sources can hold areas of the same name. A tile is on this disk when it is in that folder
  or cache; one that is not is fetched when it is driven to. With the folder `7m --bake-world` writes, the
  globe follows its directories down to the tiles (reading a few kilobytes: no geometry),
  shows every tile listed, in the disk's colour where its file is there and the cloud's
  where it is not, names the places close in and rings the area's start; Home puts the
  camera over it. The start's log line says what was found. With no directory in the
  folder the list is a stand-in, the cells the Busa's lidar window touches, and tiles'
  files (`v10/13/<token>.<checksum>.m7t`, as `m7-bake --cut-world` writes) show as on disk.
- The earth's land and water are compiled in from `crates/m7-scene/globe/earth.m7globe`
  (1.5 MB), made from Natural Earth's 1:50 million land and lakes (public domain):
  `tools/fetch-data.sh globe` fetches the two files into `data/natural-earth/`, and
  `cargo run --release -p m7-scene --example globe_pack` writes the file again and prints
  what it read and made. The same inputs give the same bytes.
- Nothing of it is made, and nothing read, before it is first opened; the browser's build
  leaves it out.
  They must be equal (`s2frame::tests::same_numbers_everywhere` holds the native one).
- `tools/s2-reference/main.go` made the S2 tests' reference values
  (`crates/m7-scene/tests/data/s2_reference.txt`) with Google's S2 library for Go.
- Fetching and publishing ([world-publishing.md](world-publishing.md)): `Fetcher::get`
  gives an object by its name under the scene bricks' folder (`v11/`), from
  `--baked-url` or `$M7_WORLD` (a folder or an `http(s)://` address), or, chosen on the globe, from the bucket
  named in `packaging/world.txt`; downloads are checked and cached in `scenes/world/v11/`
  in the user data folder. `cargo test
  --release -p m7-app world_fetch` runs it against a local server;
  `M7_WORLD_BAKED=OUT_DIR cargo test --release -p m7-app world_fetch::tests::a_baked_world
  -- --ignored --nocapture` fetches every object of a baked folder through it.
  `7m --check-bricks DIR` checks that a folder of scene bricks is whole.
  `scripts/publish-world.sh [--dry-run [--public]] DIR` publishes it into the bucket's
  `v11/` (DIR is the whole set to be online; `--dry-run --public` says what would go up
  without any credentials). Given a bake of the older objects it publishes that area into the
  bucket's `v10/` beside the areas there (Cloudflare R2, `rattonero-gt`; its public access
  and CORS are set in Cloudflare's dashboard): the bucket's directories fetched and merged
  with the area's (`7m --merge-world ... --directories-only`), the objects it lacks
  uploaded and read back through the public address, then the licence, the directories,
  their lists and the index last (also when only their Cache-Control in the bucket is
  wrong), read back through the S3 endpoint, since the public address may serve an older
  copy of a fixed name; with the R2 keys
  (`R2_*` or `S3_ACCESS_KEY_ID` / `S3_SECRET_ACCESS_KEY`) from the environment or from a
  keys file on the uploading machine (`M7_WORLD_KEYS`, mode 600, never in git);
  `tools/test-publish-world.sh` (needs the built `7m`) runs the script against a local
  stand-in for the S3 API (`tools/s3-stand-in.py`), two areas published in turn included.

On the game side each car is one descriptor, a `CarDef` built in its own file in
`crates/m7-app/src/cars/` (`scheggia.rs`, `camoscio.rs`, `piera.rs`,
`peperina.rs`, `paciosa.rs`, `bus.rs`), with its part of the self-test in its own folder
(`cars/<name>/selftest.rs`), and listed in the table in `cars/mod.rs`. It holds what the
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
(`--car piera`).

A run of the game ends with the exit status of what ended it: 0, or 1 for a picture that
was not captured (`--screenshot`, `--shots`) or a scripted note of the course map not kept,
or 2 for `--bench` over its budget. `--selftest` and the other tools that open no window
end by themselves: 0 when they pass, 1 when they do not.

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
| `--try-card FILE`, `--try "line; line"` | show a "Try this" card over the game at a normal start, for whoever opens the game for someone else. The file's first line is the card's subtitle, then up to 8 lines (what to look at, which keys); `--try` gives lines after a semicolon each, added after the file's. The card sits in the bottom right corner, just above the clock and inclinometer, 300 px wide with its text wrapped, clear of the road and of the tuning page's card at the top left (`try_card::Place`, from the HUD's own measures; on the touch layer it stays at the top centre). Keep the lines short: a subtitle and eight one-row lines (about 36 characters each) make it 234 px high, which fits under the minimap from a window about 840 px high; longer lines wrap, and a taller card or a lower window reaches up over the minimap. A click on the card, Enter or Esc closes it (Esc does not quit the game while it shows). It is the QR card's frame (`qr::card_frame`), drawn by `try_card`; not in `--screenshot`, `--shots` or bench runs unless `--try-card-shot` is given, not in the browser |
| `--no-ffb` | no force feedback (no access to the wheel's HID device) |
| `--ffb-test [--invert]` | pull the wheel left, then right (1 s each at 20 %; a free rim turns some 40 degrees each way), print every report and whether it was written, and exit |
| `--ffb-record FILE` | while driving, write the force feedback's input per frame to a torque trace, overwriting the file if it exists (works without a wheel and with `--no-ffb`; see [Force-feedback traces](#force-feedback-traces)) |
| `--ffb-trace FILE [--ffb-strength X] [--ffb-real]` | replay a torque trace through the force-feedback path into a fake G29 and exit; with `--ffb-real` into the wheel, a 2 ms sleep a step |
| `--pad-debug` | log controller connections, raw axis changes and buttons |
| `--demo-wheel` | add a simulated bound wheel (layout checks without hardware) |
| `--telemetry`, `--telemetry-window 10\|30\|60` | open the telemetry panel, set its span |
| `--size WxH` | window size (default 1600x900) |
| `--views N` | split the window into 1 to 4 views (default 1), all of the driven car, each with its own camera, HUD and minimap: two one above the other, three and four a quarter each. The first starts in `--camera`'s mode, each next one a mode on; the keys act on the first, the mouse on the one under it. The quality's pixel cap is shared by all, and each draws its own picture and shadows: the frame rate falls with each view |
| `--touch` | the iPad's touch controls, menu and help picture on a computer (on iOS always on); with `--screenshot` the picture is drawn at 2 pixels a point, as on the iPad (`--size 2360x1640` is the iPad Air 11-inch's screen) |
| `--touch-menu` | with `--touch`: the touch menu opened 30 frames before the screenshot, for pictures |
| `--time HH:MM` or `--time YYYY-MM-DDTHH:MM` | the sky's time for this run, Italian time (not saved; default: the clock plus the drawer's shift, tool runs the clock); a screenshot's `.txt` records it and puts it in its `command:` line |
| `--quality low\|medium\|high\|auto` | graphics quality for this run (see [the guide](manual.md#graphics-quality-and-frame-rate)) |
| `--reverse-view turn\|overhead\|off` | what the chase camera does while reversing, this run (`off` also keeps the cockpit's driver looking ahead) (see [the guide](manual.md#reverse-view)); tool runs such as `--screenshot`: turn |
| `--bench [S]` | frame-rate measurement, then exit; with `--bench-speed KMH`, `--bench-road NAME` (autodrive follows the road of that name, or the one road whose name holds it, instead of the main road: a bench in a town, started on the street with `--at`), `--bench-off LIST`, `--bench-stress`, `--bench-load MS`, `--bench-load-for S`, `--bench-gov-up S`, `--bench-switch S:PRESET,...`, `--bench-label T`, `--bench-out FILE`, `--bench-trace FILE`, `--bench-vsync`, `--bench-winit-default` |
| `--car scheggia\|camoscio\|piera\|peperina\|paciosa\|bus` | drive this car this run (default: the car last chosen in the game; tool runs such as `--screenshot` and `--bench`: la Scheggia) |
| `--scene lot\|world` | start in the parking lot (default) or in the world scene, from this machine's bricks (`--baked-url`, `M7_WORLD`, `assets/world/v11`) |
| `--watch-challenges` | read your copies of the list of challenges and of the coast run's file (`challenges/list.json` and `challenges/coast.json` in the data folder) again whenever they change: the scene is rebuilt round the car with the boxes, flags and course where the files now put them. A coast run under way is left as it is until it is over. The Scrub Loop's and the Test Yard's boxes on the lot and its deck are drawn again at the next launch. Not in the browser (see [The list of challenges](#the-list-of-challenges)) |
| `--at STATION\|TOWN` | on a road scene: start at that station of the route (m) or at a town on it (name prefix, e.g. `--at Finale`), right-hand lane, facing west; `--at NAME` also takes a scene's named start points (`Layout::starts`) |
| `--at offroad\|PIECE` | in the lot: start in the off-road training area outside the west gate, or 4 m before one of its pieces, facing in (`asphalt`, `gravel`, `loam`, `wet-sand`, `dry-sand`, `clay`, `mud-pit`, `deep-mud`, `ramp-10` ... `ramp-50`, `sand-10` ... `sand-30`, `loam-10` ... `loam-30`, `camber-15`, `camber-25`, `twister`, `ruts`, `step-15`, `step-25`, `ditch`, `crest-20`, `crest-40`) |
| `--at circuit\|circuit-STATION` | in the lot: start 15 m before the Scrub Loop's start line (outside the east gate), or a little before one of its stations, facing the way round (`ford`, `esses`, `bowl`, `whoops`, `hairpin`, `climb`, `hilltop`, `ruts`, `knoll`, `last`) |
| `--at yard\|yard-CHALLENGE` | in the lot: start in the Test Yard's start box (outside the south gate), or just before one of its challenges (`slalom`, `wet-pad`, `drift-gate`, `gates`, `stop-box`, `turn`, `eight`, `hill-start`, `park`) |
| `--at lampare` | in the world scene, where its bricks hold the coast run: in the coast road's timed run's start box on the restaurant's forecourt, its middle, facing the start line (`road_course::home`; also the scene's own start) |
| `--driver NAME` | the driver's name for this run: the coast road's records go under it, and "Who's driving?" offers it (cut to the prompt's 12 characters) in the yard and on the loop. Not saved by itself; confirming the prompt saves the answer in `driver.json`, as the records pane does |
| `--road-roughness K` | scale the road surface roughness on a road scene (0 = glass smooth, 1 = as baked, the default) |
| `--setup NAME` | load a setup at start (a saved one, or the built-in `road` or `drift`) |
| `--drawer <tab>` | open the setup drawer on a tab (`tyres_front`, ..., `setups`, `controller`, `keyboard`), or on a group of figures in one, unfolded and in view (`keyboard_feel`, `controller_feel`, `wheel_feel`, `aids`); `records` opens the records pane (a picture run reads the saved records, best times, driver's name and ghost choice, and never writes them) |
| `--selftest` | headless physics, input and contact checks; prints `SELFTEST PASSED` |
| `--replay [file.csv] [--raw]` | headless open-loop replay of a recorded drive (`--raw`: aids off), in the scene it was recorded in |
| `--where [file.csv]` | where a recorded drive left the asphalt or hit something (see [the guide](manual.md#telemetry-and-replay)) |
| `--baked-url URL` | where the world scene's bricks are read from: an http(s) address, a folder or a zip of scene bricks (`--zip-bricks`); a bucket's address or a folder holding `v11/` is read in its `v11/`, an address ending in `/v11` or a folder holding the bricks' `index.m7i` as given; older versions are refused; wins over `M7_WORLD` (read the same way); an address is the choice of online, made at the start |
| `--world-format v10\|v11` | with `--bake-world`: the picture objects (`v10/`, the default) or the scene bricks (`v11/`) |
| `--bake-lot --bake-out DIR` | the lot's platform at sea as scene bricks under `DIR/v11/`: brick 477d1ac (44.6992 N, 13.2202 E), the sea round it, and the lot on a deck 90 m up in the brick's sections `SHAP` and `OBST`, its cones placed as props (see [real-roads.md](real-roads.md#the-lot-at-sea)); an empty folder makes a pack of its own, a world folder takes it as one more region (area `lot`), or as one more brick of the region that already holds bricks in its level-5 cell, in that region's frame (the coast-and-Busa pack: the Busa's; see [world-publishing.md](world-publishing.md#5-the-game-and-the-bucket)). Bake it last of the bricks, and the globe's pictures after it (`--bake-top`): a scene whose far field reaches the lot's level-5 cell is refused in a folder where the lot is already a region of its own. Drive it with `--scene world --baked-url DIR --at lot` (or any of the lot's start names); no window |
| `--zip-bricks DIR --zip-out FILE` | the scene bricks in DIR as one zip, a scene pack as one file, read by `--baked-url` and `M7_WORLD` as the folder is |
| `--check-bricks DIR` | a folder of scene bricks is whole: its index, lists, objects, places, pictures from above, and the licences as this version writes them |
| `--check-bricks DIR --against V10DIR [--sample N] [--payloads DIR]` | scene bricks read back and their pictures built, against the `v10` bake of the same file |
| `--merge-world DIR --merge-into OUT [--directories-only]` | put the area baked in DIR into the folder OUT of other areas: objects copied, the level-5 directories and lists merged and written last, the folder checked (see [world-publishing.md](world-publishing.md)) |
| `--globe [LAT,LON,KM[,jump]]` | start with the world scene's globe open over the game (see [The world scene's globe](#the-world-scenes-globe)) |
| `--bake-top DIR` | the globe's map: pictures from above of a baked world folder's tiles, added to it (`--bake-world` makes the older format's itself; a folder of scene bricks gets them from this option, run last) |
| `--top-picture HOW` | with `--bake-top` on scene bricks: `lossless` or `jpeg:QUALITY`, then `,SIDE` for a smaller side; default `jpeg:75,512` (see [world-publishing.md](world-publishing.md), 2.7) |
| `--export-vehicle KIND[,COLOUR] OUT.glb` | write a parked vehicle's model as a GLB file, for Blender (see [Car models as GLB files](#car-models-as-glb-files)); no window |
| `--export-car NAME OUT.glb` | write a car's own file as the game has it, byte for byte, cabin and driver's view included (a car's option flag, such as `--paint`, is refused); no window |
| `--models DIR` | try car models of one's own: `DIR/cars/CAR.glb` and `DIR/parked/KIND.glb`, where there are some, take the place of the game's own files (see [Car models as GLB files](#car-models-as-glb-files)), and so do the figures of `DIR/people/` (see [Figures](#figures)); the rest are the game's; desktop only |
| `--export-models DIR` | write them all: `DIR/parked/KIND.glb` (palette colour 0) and `DIR/cars/NAME.glb`; no window |
| `--screenshot out.png` | render, save a PNG and exit; with `--frames N`, `--autodrive`, `--autodrive-reverse` (the car selects reverse and backs straight up at about 1.5 m/s: pictures of the reverse view), `--camera chase\|cockpit\|orbit\|top\|high`, `--top-height M`, `--body solid\|translucent\|frame`, `--rewind S`, `--help-overlay`, `--orbit YAW,PITCH,DIST`, `--show-vehicle KIND[,COLOUR[,body]]`, `--eye EX,EY,EZ,TX,TY,TZ[,FOV]` (a camera fixed to the car: eye and target in the chassis frame, metres, X forward, Y up, Z right; vertical field of view in degrees) |
| `--keys FRAME:FUNCTION,...` | press functions in given frames of the run, counted from its first, as their keys would (names as in the keyboard file: `next_scene`, `back_to_start`, `camera`, ...; one-shot functions only, a held one such as the throttle does nothing): a picture run that goes somewhere first, such as G to the next place, `--scene world --baked-url DIR --keys 300:next_scene --frames 1200` |
| `--livery NAME\|N`, `--tyres slick\|road`, `--engine 1.6c\|1.6f` | la Peperina's livery (a palette colour by name, `sea-blue`, or number), tyres and engine, this run (tool runs: livery red, slicks, cup engine unless given) |
| `--paint NAME`, `--no-shift-assist`, `--sunroof open\|closed` | la Piera's paint (`pastel-blue`, `ivory`, `red`, ...), its gearbox by hand and its fabric roof, this run (tool runs such as `--screenshot`: red, assisted, closed unless given). With `--car paciosa`, `--paint` is la Paciosa's instead: any palette colour by name (`mustard`, `bronze`, `dark-green`, ...; tool runs: mustard), every second one with a black vinyl roof. With `--car bus` it is the bus's: one of the six period colours (`pastel-blue`, `ivory`, `red`, `mint`, `yellow`, `sea-blue`; tool runs: sea blue) for the lower body. A colour the run's car does not have stops the run with that car's list |
| `--results-demo WHICH` | with `--screenshot`: the run's results staged for a picture, without driving a run. `yard`, `yard-clean`, `yard-record`, `yard-no-time`: the Test Yard's finish card (with penalties and off the best, a clean new best, a new record, a challenge missed whole); `yard-running`: a yard run under way with two pop-ups; `loop`: the Scrub Loop's sixth lap just begun, with the fifth's lap card beside the readout, the lap list and the pop-up of the fifth's reset; `summary`: a visit's summary; `prompt`: "Who's driving?"; `quit`: the quit card ("Quit 7m?") that Esc opens with nothing else open. Invented times, made into cards by the run's own code; nothing is saved. Start in the place (`--at yard-park`, `--at circuit`) |
| `--shots FILE` | many screenshots in one run: one line per picture, `OUT AT CAMERA [YAW,PITCH,DIST]` or `OUT AT look EX,EY,EZ,TX,TY,TZ` (see [real-roads.md](real-roads.md#editing-the-map)) |
| `--no-control` | accepted for old scripts; the control channel is closed anyway unless asked for |
| `--version` / `-V`, `--help` / `-h` | |

The help card's picture (`docs/img/help.png`) is `7m --size 1600x900 --help-overlay
--screenshot help.png`. The card's layout is a function, `help::layout` (the context's
fonts, the window's size, the key map), so its fit is tested without a window at
1280x720, 1600x900 and 1920x1080: `cargo test --release -p m7-app -- help::` (with
`--nocapture` it prints the card's size, type step and wrapped rows at each). On a Linux
machine with no display the pictures render under `xvfb-run` with the software Vulkan
driver (`mesa-vulkan-drivers`, and `libxkbcommon-x11-0` for the X11 window), at about
4 frames a second: two minutes a picture.

Environment: `M7_ARM_AT=S` (for pictures: from `S` seconds of sim time on, a run standing
ready in its start box is started under no name, so its cones come out; without it a picture of the Test Yard shows no challenge cones, as in the game before a start), `M7_HOME` (user files), `M7_MODELS=DIR` (as `--models DIR`, which wins over it), `M7_KEEP_GHOST` (for pictures of a ghost: `cargo test -p m7-app a_lap_driven_is_a_ghost -- --nocapture` prints the path of the Scrub Loop lap it saves, to be put into `$M7_HOME/ghosts/`), `M7_TRACE` (verbose `--replay` / `--selftest`
output), `M7_AUTO_PICK=low|medium|high` (what `auto` quality picks for this machine, to
see another machine's first choice; the governor still steps from there), `M7_QUALITY=FILE`
(the quality levels' settings from this file instead of the built-in one, below).

### The quality levels' settings

`low`, `medium` and `high` are data: [`assets/quality.json`](../assets/quality.json), built
into the game. To try other settings without a build, copy the file, change it and start
with `M7_QUALITY=FILE`. A mistake is named with its line and field, and the built-in file is
used. Distances are in metres; `null` is no limit (for a sun's shadows: none).

| Under | Field | Says |
| --- | --- | --- |
| `picture` | `pixels`, `samples` | the most pixels the 3D view is drawn at; samples a pixel (1, 2, 4) |
| | `setts`, `smoke`, `skid_marks` | the stone setts' pattern; how many smoke puffs and skid-mark pieces |
| `light` | `sky` | `real` or `painted` |
| | `shadows` | the sun's shadows, under each of the two skies: cascades, map size, where the first cascade ends, how far they reach |
| | `casts` (in each sky's `shadows`) | what casts them, by kind: `true`, `false`, or within so many metres of the camera |
| `reach` | `loaded`, `dropped` | how far round a car the scene is loaded, and beyond which it is dropped |
| | `near` | how far from the car a view follows the near detail reaches, the mid one beyond; `null`: near everywhere |
| | `trees`, `buildings`, ... | how far from the camera each kind is drawn; `town`: with the town work's look |
| (the level itself) | `lot` | the practice lot's detail, `near` or `mid` |

For example, `"casts": { "trees": 60, ... }` under `high`'s `real` shadows lets only the
trees within 60 m of the camera cast. The distance is to the piece of the scene they stand in: 64 m
square near the car on a level with a `near`, 256 m on the others, where trees farther off in
the camera's own piece still cast.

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
| `list_tunables` | setup parameters with value, default, unit, range, description; after them the driver's figures: `keyboard.steer.turn_in_speed` and so on (group `keyboard_feel`), `controller.stick.full_stick_corner` (`controller_feel`), `wheel.handbrake.pull_speed` (`wheel_feel`), `aids.traction.throttle_cut_speed` (`aids`), each with the name of its part of the group (`part`: "Stick steering", "Traction aid (throttle key)") |
| `set_tunables` | change several values at once (validated, all or nothing), the car's and the driver's; two figures that stay in order can move together |
| `reset_setup` | back to the default setup (keeps the engine unless told, and leaves the driver's figures alone) |
| `set_engine` | la Scheggia's `"2.0"` or `"1.6"`; la Peperina's `"1.6c"` or `"1.6f"` (the other cars have one engine each: la Paciosa's is `"2.3v6"`, the bus's `"1.5"`) |
| `set_tyres` | la Piera's set of tyres: `"radial"` or `"cross-ply"`; la Peperina's `"slick"` or `"road"` |
| `save_setup`, `load_setup`, `list_setups` | named setups in the setups folder above |
| `reset_car` | reset in place, or back to the start with `to_start` |
| `show_toast` | one short line (`text`; longer text is cut at 120 characters) on the driver's screen for `seconds` (1 to 30, default 4), as the game's own messages show; up to six lines at once |
| `show_try_card` | the "Try this" card (`subtitle`, up to 8 `lines`) over the game until the driver closes it |

La Peperina's tyres and engine are one state in the game (parts it keeps,
`SimCar::kept`): `set_engine`, `set_tyres`, `load_setup` and `reset_setup` change it as the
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

The game's tests read the baked scenes from `M7_SCENES` alone when it is set, and a file
of the scene pack (`packaging/scenes.txt`) missing there fails the test that asked for it,
naming the folder: a test that skipped would pass having tested nothing. Unset, the
scenes are looked for as the game looks for them, and a pack file found nowhere fails the
same way.

Building a car costs 0.2-0.35 s of CPU (its frame's modes and its own 3.2 s settle), as
much as a few seconds of driving. The physics tests that run a car many times build it
once and put it back as built before each run (`as_built` in
`crates/m7-physics/tests/built`), and a run that several tests of one file read, such as
the 40 m constant-radius ramp, is made once and shared (`once` in
`crates/m7-physics/tests/once`). Runs that are independent go side by side over the cores
(`par_map` in `crates/m7-physics/tests/par`).

The lot's platform tests bake a folder of a made-up area beside the lot (`lot_brick`'s
`lot_brick_g_reaches_the_lot_beside_an_area`) and delete it when done; with
`M7_KEEP_LOT_BESIDE=1` the folder is kept and its path printed, for a picture run with G
(`--scene world --baked-url DIR --keys 300:next_scene`):

```sh
M7_KEEP_LOT_BESIDE=1 cargo test --release -p m7-app lot_brick_g_reaches -- --nocapture
```

The training area's report of every car through every piece (slow, about half a minute
on many cores; what the guide's [training area](manual.md#the-training-area) section quotes):

```sh
cargo test --release -p m7-app -- --ignored course_table --nocapture
```

Every stretch of road where `low` draws more than its triangle limit, in both road scenes,
with the worst view of each (about 15 s; what `low_quality_budget` and
`low_quality_budget_busa` hold on the main roads, and the side streets they do not):

```sh
M7_LOW_REPORT=FILE cargo test --release -p m7-app -- --ignored low_over_limit_report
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
of `loop_tests::LAPS` (0 the 4x4 with the lever in, 1 lever out, 2 la Scheggia, 3
la Piera, the default, 4 and 5 la Peperina on slicks and on road tyres, 6 la
Paciosa, 7 the bus) at the careful pace, and `M7_LAP_TRACE=FROM,TO` prints it every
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
    # a WAV per material (il Camoscio, driven as --autodrive in the training area) and
    # its spectrum figures
cargo test --release -p m7-app lot_drive_raw -- --ignored --test-threads=1
    # the lot drive's tyre sound is the same, sample for sample, as before the ground
    # voices, and its ground voices (the asphalt's rolling noise) as when they came
    # (hashes); with M7_FEEL_RAW=FILE the tyre sound is also written there as raw samples
cargo test --release -p m7-app -- --ignored voice_costs feel_costs --test-threads=1 --nocapture
    # what the voices cost the audio thread, and the marks the main thread
```

The sound lab (`crates/m7-app/src/sound_lab.rs`, tests only) drives a car by script on a
flat plane of one material and renders the game's three sources (engine, tyres, ground) as
`feed` feeds them. The materials are the scenes' own table (`m7_scene::Surface::ground`,
`feel::of_surface`), by name in `crates/m7-app/src/test_ground.rs`, which also puts a car on
one of them, level or on a grade, for the marks' and the feel's tests:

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

### The devices' figures

Four files built into the game hold every figure of the input shaping, one to a line:

| File | Holds | Read into |
| --- | --- | --- |
| `assets/controls/keyboard.json` | the steering keys' rates and limit, the pedals' rates, how far the brake key presses, the handbrake's rates; and the game's keys (below) | `KeySettings`, `keyboard.rs`; `Bindings`, `bindings.rs` |
| `assets/controls/controller.json` | the stick's angle law, the slide and its catch, the flick, the triggers' rates, the handbrake's | `ControllerSettings`, `stick.rs` |
| `assets/wheels/wheel.json` | the handbrake's rates | `WheelFeel`, `wheel.rs` |
| `assets/controls/aids.json` | the traction aid | `AidSettings`, `traction.rs` |

Each kind has one description, a `Kind` in `controls/figures.rs` (`KEYBOARD`, `CONTROLLER`,
`WHEEL`, `AIDS`): its table of figures (each one's place in the file, label, unit, range,
description and field), the pairs that stay in order, its files, its group's key and title, and
where the drawer shows it. The files' reader and writer, the drawer's groups, the control
channel's `<kind>.<place>`, the saver and a test of the manual's tables walk the list of the four
(`GROUPS`) and name none. A new figure is a field of the kind's struct, a row of its table and of
the manual's, and a line in the game's file and the frozen one. Speeds are km/h in the files and
m/s in the structs, rounded to six digits (`Figure::put`), so 169.2 km/h is 47 m/s to the bit. All
four files are of the second form (`"format": 2`); one of the first is refused with a line that
says so.

The structs, in `crates/m7-app/src/controls/shaping/`, say each figure's unit; the manual says
what each does ("The keyboard's feel", "The gamepad's feel", "The wheel's feel",
"The driving aids' figures"). The touch layer has no file: it goes through the stick's law
and the triggers' path, on the controller's figures (its handbrake with no pedal held: the
keyboard's rates). The files are read through
`controls/device_file.rs` (their common header, a number by its place) over
`data_file.rs`, so a mistake is named with the file, the line and the field. The response
curves are the player's saved settings in `controls.json` and stay in `curve.rs`. Left in
code are guards and shapes: the least speeds and lock that keep a division sound, gravity,
the powers of the flick's fades and of the keys' rates.

To try a figure without a build, change it in the drawer, or copy the file to the same place in the folder of
`controls.json` (`$M7_HOME/controls/keyboard.json`, `controls/controller.json`,
`controls/aids.json`, `$M7_HOME/wheels/wheel.json` when `M7_HOME` is set), change it and
start the game again. What drives on what:

| Run | Figures |
| --- | --- |
| a normal run | the game's files, each replaced by the player's copy if there is one (`controls::settings::load_player`, called from `main.rs`) |
| `--replay`, `--screenshot`, `--shots`, `--bench` | the game's files |
| `--selftest`, the tests and their scripted drivers, the parity record below; `--where` and the model exports, which build a car and drive nothing | the frozen files in `assets/controls/fixtures/` (`Settings::fixture`) |

The four files in `assets/controls/fixtures/` are copies of the game's whose values never change (a new figure is added to them),
so the self-test's lines, the tests' drives and the parity record stay the same when a figure
is tuned. Whoever builds a `Sim` says which set its car is driven on
(`Sim::with_settings`); `Sim::new`, for the tests alone, takes the frozen one, and the brake
and throttle keys' full press is read from the car's own hands. `Sim::set_settings` changes the
figures of a running sim, the hands where they are.

To make a figure the game's, change the game's file and count its `revision` up: no test
names its values. A new figure goes into the game's file and the frozen one, there with the
value that changes nothing (a test compares their fields), and into the test that names the
frozen figures (`the_fixtures_figures`, one beside each struct).

`--replay` shapes the recorded inputs again on the game's figures of the build that runs it:
a drive recorded on a player's own files, or before a figure was tuned, comes out differently.
A recording holds the pedal keys as far as they pressed.

### The keyboard's keys

`assets/controls/keyboard.json` holds the keys too, in four sections beside `settings`, read
and checked by `controls/bindings.rs`:

| Section | Holds |
| --- | --- |
| `layouts` | named sets of bindings, `arrows` and `letters`: a function (its `key` in the table of `controls/function.rs`) to a list of none or one key. They are the two columns of the Keyboard tab. The functions are those of the tab's rows (`KEYBOARD_GROUPS`); one that is not named has no key there |
| `fixed` | the keys not offered for change: a function to its keys (help, the drawer, the replay, the globe, the cards) |
| `reserved` | keys kept free besides, one by one or a run of function keys (`"F4-F11"`) |
| `variants` | what differs in one build: `web` for the browser. An entry of `variants.web.layouts.letters` stands in place of the one of `layouts.letters` for the same function |

A key goes by its `KeyCode` name, `Mod+` before it for the command modifier (`Mod+KeyR`: Cmd-R
or Ctrl-R), and is another key than the one without. A file is refused, with its line and field,
when it names a function or a key the game does not know; when one key gives two functions
that can act at the same time (`Function::shares_a_control_with`: Space is the handbrake and
the replay's play); when a layout has a key that is reserved, or fixed for a function that
acts always (F1, Tab, Esc), with `Mod+` or without; when a function has two keys in one layout,
or is there twice (the line is the second one's); when a function that acts only while driving, or
one that takes a position, is under `fixed`; when a variant, of this build or another, holds
anything but `layouts` of the file's names; or when the throttle, the brake or a steering direction
has no key in any layout. A fixed key counts with `Mod+` too, as the game acts on it then as well,
so the screenshot has neither the globe's Home nor `Mod+Home`. A player's file is judged by the
game's own fixed and reserved keys, whatever its own lists say, since the game acts on those, and its layouts are called `arrows` and `letters`
(`Bindings::read_own`).

The game's default keys (`Function::defaults`), the keys it keeps (`keymap::is_fixed`) and the
replay's (`keymap::is_replay_key`) come from this file. So do the keys of the places that act on a
fixed key: `input.rs` (help, quit), `esc.rs`, `drawer.rs`, `telemetry.rs`, `globe.rs`,
`snapshot.rs` and `records_pane.rs` ask by function (`Bindings::fixed_pressed`, `fixed_held`), and
the cards that read the panels' own key events, `notes.rs`, `name_prompt.rs` and `try_card.rs`, with
`keymap::fixed_typed`. A fixed key is changed in the file alone: the cards, the hints and the
help card name it by its function too (`keymap::fixed_label`, `fixed_first`, `fixed_caps`; a
player's by `KeyMap::label`, `first`, `hint`, `caps`), and `no_game_code_names_a_key` in
`controls/rules.rs` holds the code to it. Left in code are the keys that edit text: a text
field's Enter, and the command modifier's own keys with A, C, X and V (`keymap::EDIT_KEYS`,
`Platform::copy_pressed`). A change to the game's keys goes into the frozen file too (a test
holds the approved keys of both, `the_games_keys_are_the_approved_ones` in
`controls/bindings.rs`). A key that becomes the game's, fixed or reserved, counts the file's
`revision` up: `the_games_fixed_keys_are_the_approved_ones`, beside it, holds the fixed and the
reserved keys together with the revision and says so when one of them changes.

A player's `controls/keyboard.json` is whole: the figures, both layouts, `fixed`, `reserved` and
`variants`. The layouts in it are played (`controls::settings::keys`) from revision 2 on; a file
of revision 1 had the game's copied in, so its figures are read and its layouts are not. One
function writes the file, `Kind::save_player`: the Keyboard tab gives it the keys, the saver the
figures, and what is not given stays the player's. It reads back what it is about to write and
writes nothing the reader would refuse. In a browser a key goes into the layout and into the
entry of `variants.web` that would stand in its place, so it is there at the next start
(`controls/own_keys.rs`).

When it is read, a player's file is first brought to the game's day (`GameFile::bring_up`): a
function no layout names gets the game's key if that key is free, else none; missing sections
are the game's; a function the game no longer has is left out (`RETIRED` in
`controls/bindings.rs`: the name of one taken out of the table goes there); and in a file of an
earlier revision a key the game has since fixed or reserved is left out, that one alone, its function getting the game's key if it is free. What was
done is one line on the terminal, and the file is written back. Any other mistake refuses the
file, figures and keys. That is what the revision is counted up for.

Keys that an older game saved in `controls.json` under `"keyboard"` are moved once, at the start
of a normal run (`controls/saved_keys.rs`): `controls.json` is copied to `controls-v1.json`
(`controls-v1-2.json` and so on where that name has another text), the keys go into the player's
keyboard file, and the section is taken out, once the copy has been read back the same.
`controls.json` and the device files are written whole or not at all (`store::write_whole`: beside
the file first, then put in its place).
A keyboard file with keys of the player's own goes before the section; beside a refused one the
section stays and its keys are played until the file is mended.

### Who has which layout

`assets/controls/players.json` names the devices in use and gives each of their layouts to a
player, by number from 1 (`controls/players.rs`):

```json
"devices": { "keyboard": { "arrows": 1, "letters": 1 } }
```

`"arrows": 1, "letters": 2` is two players on one keyboard. `controls/driver.rs` reads each layout
by itself (`read_keyboard`) and merges a player's into their seat's reading; a function for the
whole game (`Scope::Shared` in the function table: pause, the screenshot, the next scene, the
engine sound) counts from any player's layout. The game drives one car, from seat 1, so what
another seat holds is read and not driven on yet. A device that is named has a player for
each of its layouts; one that is not named is not in use (its fixed keys, help and Esc, still act). A layout
that is given to nobody gives no key anywhere. One of a player the game does not drive gives the
functions for the whole game (pause, the screenshot, the next scene, the engine sound) and no
other. One line at the start of a normal run says so of either.
The keyboard is the one device with layouts now: gamepads, the wheel and the touch layer are
player 1's. A normal run reads the player's copy, `controls/players.json` beside `controls.json`,
in place of the game's; a refused one is named on the terminal with its line and field and the
game's is used. The tool runs, the tests and the self-test take the game's (the scripted drivers
press no key, so it has no frozen copy).

### The controls parity record

`controls_parity` (`crates/m7-app/src/controls_parity.rs`) holds what the input shaping
makes of scripted keys, stick, touch, wheel and pedals: per car and case, a hash of every
tick's `Controls` (their bits), with a few values beside it to read when one differs. It has
no physics in it, so it changes only with the shaping. The record,
`controls_parity.json`, is compared only on a macOS build on Apple silicon, where it was
made: other maths libraries differ in the last digits, and the test is ignored there.

```sh
cargo test --release -p m7-app -- controls_parity                                  # compare
M7_RECORD_CONTROLS_PARITY=1 cargo test --release -p m7-app -- controls_parity      # record
```

Record only from code whose shaping is unchanged (a new car or case is added to the
record before the code is rearranged); a change of the shaping's laws is recorded anew with
that change, and said in it; a figure tuned in the game's files does not touch it. A rearrangement of the code never is.

### What each car draws

`what_each_car_draws` (`crates/m7-app/src/car_view/drawn_tests.rs`) holds, for each car as a game
run draws it, a digest of its body and one of the physics shown (the links, the strain frame, the
contact shadow): just put down, seen through, and moved to a place set by hand. Four more rows hold a
car with its body hidden, la Piera's cloth roof half-way, la Peperina's other engine with its shift
lamps lit, and a second paint. It folds what is drawn (places, meshes, colours, materials, what is
hidden, what casts a shadow), so it tells whether a change of the
code changes a car's picture, which two runs of one build do not to the last pixel. A row changes
with a deliberate change to what it is drawn from: that car's file, its physics at rest (where the
wheels, the links and the body on them stand), or the lot's start point, where it is put down. Then
put zeros in it, run the test, and copy the table it prints. It is compared on a macOS build on
Apple silicon, where it is recorded; on any other the test says `NOT COMPARED` and checks nothing.

```sh
cargo test --release -p m7-app -- what_each_car_draws --nocapture
```

### The earth's hash

`the_earths_triangles_are_mains` (`crates/m7-scene/tests/ground.rs`) holds the earth
behind walls in the ground set to the triangles main felt before the earth joined the
set: their count, how many are walls' tops, and a hash of every triangle's part and
coordinates' bits (`FILL_ON_MAIN`, tusa-cefalu of scene pack 3). The counts are checked on
every platform; the hash only on a macOS arm64 build, where it was recorded: Linux's maths
library differs in the last digits (GitHub's Linux runners gave the same counts and another
hash), as with la Scheggia's trace, and elsewhere the test prints that the hash check is
skipped (seen with `--nocapture`). On every platform the test also walks the earth again in the same run, as main
did (`backfill::backfill` at roughness 1 per wall, then `Backfill::surface` and `top`), and
holds the set's earth to it triangle for triangle: that shares the earth's builder with
the set, so it checks what the set does with the earth (which walls, the order, the parts,
the on-edge rule), not the builder itself. The counts and hash are checked on scene pack
3 only (the test reads the file's own checksum, its last 8 bytes); on another bake only
the walk is, since main's code of then cannot read a newer file. The ground and
minor-road tests' other recorded figures are kept by bake in the same way (`PACK6` in
`ground.rs`, `MINOR_BAKES` in `stream_tests.rs`): a bake with no row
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

## Car models as GLB files

`7m --export-models DIR` writes every car model as a GLB file (glTF 2.0 binary), the format
Blender opens with nodes, pivots, materials and cameras; `--export-vehicle` and
`--export-car` write one. The code is `crates/m7-app/src/model_export.rs` (what is written) and
`glb.rs` (the file format).

- **Parked vehicles** (`parked/KIND.glb`) are the seven kinds of `vehicles.rs`, in one palette
  colour, written from their builders: again after a builder changes, and the same build writes
  the same bytes. The colour decides the variant too (la Piera's sunroof, guard and slots, la
  Paciosa's roof covering, the hatchbacks' lamps, la Peperina's livery). Each file gets one
  printed line: nodes, materials, triangles, bytes and bounds.
- **Driven cars** (`cars/NAME.glb`) are the cars of the car table, each the game's own file as it
  is (`model_files`), the driver's markers with it; its line says so.

Conventions:

- Metres, in glTF's axes: Y up, the nose towards +Z, the car's left towards +X. The game's
  (x forward, y up, z right) becomes (-z, y, x), a quarter turn about Y, exact in both
  directions (`glb::axes`). In Blender the car stands on the ground plane with its nose
  towards the front view.
- The model frame: the origin on the ground at y = 0. For the kinds of `vehicles.rs` and
  the cars drawn from them it is under the middle of the footprint; la Scheggia keeps its
  chassis' origin along the car, with its lowest tyre at y = 0. The other driven cars'
  tyres stand where the physics has them at rest: from 8 mm under the ground to 1 mm over
  it.
- A driven car's wheels carry the pose they stand in, from the physics: camber and toe are
  in the node's rotation, not in the mesh.
- One root node, named as the kind or the car (`piera`: a parked kind and its car share the word; the van is `berta`, the bus `bus`); every part is its
  child. A part that moves has its pivot at its node's origin; the needles and the lever
  are written at the place their motion is measured from (needles straight up the dial, the
  lever in neutral).
- Normals are the game's own, one per corner. No textures or images.

| Node | In | What it is |
|---|---|---|
| `body` | all | everything opaque fixed to the shell but the attachments below; parked kinds: the rigid axle too |
| `glass` | all | the windows, and only they. A lamp's lens or a mirror's glass belongs to `body` or the mirror's node, with its own material: of a closed pane in `glass` the game leaves out the inner face (below, "One file for the driven car and the parked one"), and would do so with a lens too |
| `wheel_fl`, `wheel_fr`, `wheel_rl`, `wheel_rr` | all | the wheels, origin at the wheel's centre, axle along the node's X |
| `axle_rear` | driven, rigid rear axle | origin midway between the rear wheels' centres |
| `wing_fl`, `wing_fr` | la Scheggia | the front wings that turn with the wheels, origin at the wheel's centre |
| `cabin`, `cabin_trim` | la Scheggia and il Camoscio (`cabin` alone), la Peperina, la Paciosa, il Bus; read on every car, needed on none | the cabin's glossy and dull parts; the bus's second glossy part is `cabin_2` |
| `steering_wheel` | driven; read on every car, needed on all but la Scheggia | origin at the hub, the column along the node's Z |
| `needle_speed`, `needle_revs` | driven, where the car has the dial; read on every car | origin on the dial's axis at its face, the needle straight up along the node's Y, the node's Z at the driver; its scale in `m7_dial_values` and `m7_dial_deg` |
| `gear_lever` | driven, where it moves; read on every car | origin at its pivot; its gate in `m7_gate_deg` |
| `shift_lamp_1` ... `shift_lamp_5` | la Peperina | the lit shift lamps, first to last; each says how far under the limiter it lights (`m7_lit_below_limiter`) |
| `roof_fabric`, `roof_lining` | la Piera | the closed cloth roof, and its underside as seen half way |
| `cabin_closed`, `cabin_open`, each with `_trim` | la Piera | the cabin under a closed roof and under an open one (the two are needed, their `_trim` is not) |
| `mirror_l`, `mirror_r`, ... | all, where the model has it | an attachment: a door mirror and its stalk |
| `wiper_l`, `wiper_r`, `wiper_front`, `wiper_rear`, ... | the same | an attachment: a wiper, its arm and its blade |
| `aerial` | the same (no model has one now) | an attachment: the radio's aerial |
| `tailpipe` | the same | an attachment: the exhaust's end outside the body, or a pipe along its side |
| `rack_bar`, ... (`rack_` and a word) | the same (no model has one now) | an attachment: a roof rack and what it stands on |
| `hoop` | the same (no model has one now) | an attachment: a roll-over hoop and its stays |
| `trim_fogs`, ... (`trim_` and a word) | all, where the model has it (no built-in model has one now) | an attachment: what a trim adds on the body (added lamps, a stripe, a strip along the side) |
| `camera_forward` | driven | the driver's view ahead. Its place is the driver's eye, where the cockpit camera stands; the direction and the field of view (75 degrees vertical, at 16:9) are for the work in Blender |
| `camera_back` | driven | the driver's view over the shoulder, where the cockpit camera ends its turn when reversing (`camera::cockpit_seat`, from the car's `CarCamera::look_back`) |
| `seat_driver`, `seat_passenger`, ... (`seat_` and a word) | driven; `seat_driver` in every car's file, the others where the file has them | a marker: where a [figure](#figures) sits, its hip point, turned as its trunk leans |
| `foot_l`, `foot_r`; for another seat `foot_l_passenger`, ... | the same | a marker: where that figure's soles rest |
| `hand_l`, `hand_r`; for another seat `hand_l_passenger`, ... | the same | a marker: where its hands hold, with the wheel straight. The driver's hang on `steering_wheel` |
| `rod_shaft`, ... (`rod_` and a word) | driven, where rods are tied to the axle: il Camoscio's leaf springs and propeller shaft, la Paciosa's shaft | a place without faces: where a round rod meets the body. Its extras say what it is tied to, where, and how thick it is; the game draws it between the two on every frame |

A name that comes again takes `_2`, `_3` (`cabin_2`: the second glossy part of the bus's cabin).

**Markers** say where figures go in a car. Each is a node without faces, and left and right are
the figure's own. The file of a driven car must have `seat_driver` with `foot_l` and `foot_r`,
or it is refused; `hand_l` and `hand_r` belong with them, and a test asks for them in the
game's own files.

- They hang on the root. A hand's may hang on `steering_wheel`, and the driver's must; one that
  stands on the root and has `m7_parent` = `steering_wheel` counts as hanging there from its
  place in the file.
- `seat_*` is the hip point, and its turn is the trunk's: unturned, the figure sits upright and
  faces the car's nose; turned about the car's left-right axis it leans back. A seat with its
  left to the car's right, or its up downwards, is refused. The turn of a foot's or a hand's
  marker is not used, only its place.
- A seat needs both its feet; hands without a marker lie idle.

The names after the side, which limbs there are and what the driver holds come from the
figures' table (`figure_contract::mark`). In the driver's seat the game draws a figure
([below](#figures)); the other seats are read, checked and left empty for now, and a parked car
has none. How the game's own files are held to their seats is
[below](#figures) too.

**Attachments** are what is fixed on the body and gives way before the body touches anything,
and what a trim adds on its surface (`trim_`: added lamps, a stripe).
Each is a node of its own, on driven cars and parked kinds alike
(`model_contract::ATTACHMENTS`), so that code that needs the body alone, its size first, has
it without them:

- Any of them may be on any model, none is needed, and each may come in pieces
  (`tailpipe_2`). After `mirror_`, `wiper_`, `rack_` and `trim_` comes a word of small
  letters, digits and `_` that says which one.
- They are drawn with the body, driven and parked, in its paint where the material says so.
  With the body's roughness they are joined to its mesh when the file is read and cost no
  draw of their own; with another they are drawn apart.
- They are no part of the vehicle's length, height and width, except what a trim adds, which
  does not give way and is measured with the body. Their triangles count.
- A file that has them inside `body` is read as before.

The builders make them in one mesh with the body, so the export takes them out by a rule:
each connected piece of the body that lies wholly in a box given for that part is the
part's. The boxes are in `model_export::attachments`, and a test holds the triangles that
each must find. What the models have:

| Model | Attachments |
|---|---|
| la Piera parked, built in code | `mirror_l`, two wipers (her file has no such nodes: her mirror is in the `body`) |
| la Paciosa parked | two mirrors (driven, from her file, she has none: her mirror is in the `body`) |
| la Codamozza, il Camoscio | two mirrors, two wipers, `wiper_rear`, `tailpipe` |
| la Peperina parked | two mirrors, `wiper_front`, `wiper_rear`, `tailpipe` (driven, from her file, she has them in the `body`) |
| bus | none (its mirrors are in the `body`; la Berta parked, built in code, has none either) |
| la Scheggia | none (its hoop and its exhaust along the side are in the `body`) |
| la Lepre | none |

| Material | What it is |
|---|---|
| `paint` | the body colour. A car with a colour of the palette is painted with that; la Scheggia, which has none, is painted in the colour this material has in its file, and needs it |
| `paint_070`, ... | a shade of it: the paint times a share, in sRGB. The digits are the share's, with the point after the first: `070` is 0.70, `110` is 1.10, `0925` is 0.925; as many as the share needs, three at least. A share over 1 can pass the range of glTF's colours: the colour written ends at 1 in each channel, and the name keeps the share |
| `glass` | the glass, in its colour and as clear as a driven car shows it; parked, it is drawn solid. `m7_see_through` on it is its opacity in the see-through body modes |
| `tyre`, `dark`, `chrome`, `lamp`, `amber`, `red`, `plate`, `white` | the shared colours of `vehicles.rs` (`ROLE_COLOURS`) |
| `c_RRGGBB` | any other colour, in sRGB (`c_RRGGBBAA` when not opaque: no model has one; a parked vehicle is drawn opaque with it, a driven car refuses it) |
| `vertex_colours` | triangles whose corners differ in colour, kept as a colour attribute (no model has any now) |

There is one material for each colour and roughness of a file, whichever parts use it: the
game sets roughness by part, so a colour on the body and on the wheels is two materials. A
dull surface (roughness 0.9 or more: the cabins' black trim) always has `_matt` at the end
of its material's name. Among the others the first to use a colour, in the order of the
nodes, has the plain name, and each further roughness adds its value in hundredths:
`dark`, `dark_r55`, `dark_matt`.

Paint is told from other colours by building the model in a second palette colour (and more,
where the second leaves a face open) and seeing what changes with it as the same share of
the paint.

La Piera's cabin under the open roof is in her file in the colours its faces have. The daylight
that falls through the roof is the game's, put on as it draws the file (`cloth_roof::daylight`): a
file with the daylight in its colours would have it twice.

| Extra | On | What it is |
|---|---|---|
| `m7_chassis_origin` | the root of a driven car | the physics' chassis origin in the file's axes [m]. Where la Scheggia sits on her chassis comes from the one in the game's own file, whichever file is drawn |
| `m7_hidden` | a node | true: not shown when the car is put down (the open roof's cabin, the lit shift lamps) |
| `m7_lit_below_limiter` | a `shift_lamp_` node | how far below the engine's limiter the lamp lights [rpm], 0 to 2800: with 400 it lights at 6800 rpm on an engine limited to 7200, at 7100 on one limited to 7500 |
| `m7_gate_deg` | `gear_lever` | the lever's gate: numbers in degrees, two for each place (its lean towards the car's nose, then towards the car's right, about the node's origin), reverse first, then each gear of the car; neutral is the lever as modelled. `[-9, -14, 9, -7, -9, -7, 9, 7, -9, 7]` is reverse back on the far left and four gears in an H. |
| `m7_dial_values` | a needle | the values at the two ends of its scale, the first 0, in km/h or rpm: `[0, 160]` |
| `m7_dial_deg` | a needle | where the needle points there, in degrees clockwise from straight up as the driver sees it: `[-135, 135]` |
| `m7_unshadowed` | a cabin (`cabin...`) | true: the cabin, with all that moves or sits in it, is lit as if the roof cast no shadow into it. One cabin node says it for all |
| `m7_see_through` | the material `glass` | the glass' opacity in the see-through body modes. Without it, 0.15/0.62 of its own (`model_extras::FAINTER`) |
| `m7_tied_to` | a `rod_` node | the node the rod is tied to: `axle_rear` |
| `m7_tied_at` | a `rod_` node | the rod's end in that node's own frame, in the file's axes [m] |
| `m7_radius` | a `rod_` node | the rod's radius [m] |
| `m7_springs_hidden` | the root of a driven car | the wheels whose springs the game draws no rod for, a space between them: `wheel_fl wheel_fr` (la Paciosa's front struts, inside the wings) |
| `m7_figure`, `m7_outfit` | a `seat_` marker | who sits there: the figure's file without `.glb`, and its outfit. Without them the first of each in name order |
| `m7_parent` | a hand's marker on the root | `steering_wheel`: it goes round with it |

Left out, as the game draws them from the physics each frame: the suspension links, la Scheggia's de
Dion tube, the strain-coloured frame and the contact shadow. La Piera's cloth is built as it moves
(`cloth_roof`). Of the game's materials the files carry colour, opacity, roughness and double sides,
and not: that the shift lamps are drawn at full brightness whatever the light (`unlit`), the
reflectance (0.7 on the glass of the driven cars but la Scheggia, the engine's 0.5 elsewhere), and
`metallic` (0 on every part written, and written as 0).

To work on a model in an open Blender window together with a coding session, run
`tools/blender-bridge.py` once in that window (Scripting tab, or
`exec(open("tools/blender-bridge.py").read())` in its Python console). Blender then looks
into a folder (`M7_BLENDER_BRIDGE`, or `~/.7m-blender-bridge`) twice a second: a Python
file put in `inbox/` runs in the open session as one undo step, what it printed goes to
`outbox/NAME.txt`, and a picture of the 3D view to `outbox/NAME.png`. A file named `stop`
ends it. Every file put there runs with Blender's full rights: the folder stays on the
machine.

A file goes through Blender and back, without a window, with

```sh
blender -b --python tools/blender-roundtrip.py -- IN.glb OUT.glb
```

which lists the nodes, prints every difference and ends with `SAME` (exit status 0) or
their number. It compares:

| What | Tolerance |
|---|---|
| node names, parents, extras; material names, blending, double sides; triangles of each material in each node; no images or textures | none |
| each triangle's three corners in its node's frame, and which way round they go | none |
| node places, scales and turns (the quaternion's parts); each node's bounds | 1e-5 (metres) |
| normals, corner by corner | 1 degree; the largest angle and the number of corners over it are printed |
| corner colours (`COLOR_0`): there, and their values; white where Blender adds them to the other materials of the same mesh | half a step of 8 bits, in sRGB: Blender's import keeps them in 8 bits a channel |
| material colour and roughness | 1e-5 |
| the camera's vertical field of view | 1e-4 rad |

`cars/piera.glb` ends with one difference: Blender turns the normal of one corner of its
body by 67 degrees, at a point shared with a triangle that has no area. Every other file
ends with `SAME`.

Triangles with no area (two corners in one place: a few in la Piera's body, where its
windows are cut) are dropped by Blender and counted apart. Triangles thinner than 0.01 mm
have no direction of their own: their normals are left out, and their number is printed.

### Drawing the parked vehicles from files

Every run draws the parked kinds and the cars from the model files in the game
([below](#the-model-files-in-the-game)). `7m --models DIR` (or `M7_MODELS=DIR` in the
environment; the option wins) is for trying a file of one's own: a parked kind is then drawn
from `DIR/parked/KIND.glb` when that file is there, else from the full file of the car it is,
`DIR/cars/CAR.glb` ([below](#one-file-for-the-driven-car-and-the-parked-one)), everywhere
the kind is parked: the lot and the roadsides, the merged mesh of `low`, `--show-vehicle`.
What the folder does not have is the game's own. A folder that is not there, or has no model
in it, stops the run, as a file that breaks the rules does: no run builds a model in code in
a file's place:

```sh
mkdir -p my-models/parked && cp assets/models/parked/lepre.glb my-models/parked/   # then edit it in Blender
7m --models my-models --show-vehicle paciosa,mustard --orbit 30,15,8
```

The export options write the parked kinds as built in code and the cars' files as the game has them
(`--models` with one of them is refused; `M7_MODELS` is not read there). `--replay`, `--where`,
`--check-world`, `--merge-world`, `--ffb-test` and `--ffb-trace` draw nothing and do not read the
models. `--selftest` draws nothing either, and before its verdict reads the game's own model files
as a start does (its `models:` line), so a package whose files are refused fails it. `--bake-world`
and `--check-bricks` build pictures with parked cars in them and read the models as a run does. The
colliders and the wheels' places come from the kind's figures (`vehicles::spec`), not from the file.
The code is `crates/m7-app/src/models.rs`; the names are `model_contract.rs`'s, which the export
uses too.

The files are read once at the start, a line each with the triangles and the time taken. A
`.glb` in `DIR/parked` that is not a kind's name (`salon.glb`, `Paciosa.glb`) or in
`DIR/cars` that is not a car's, one in `DIR` itself, or a link to nothing stops the run, so
that no file is left out unnoticed. A file with something wrong stops the run (exit status
1) with everything that is wrong with it, one line for each file, for example

```
my-models/parked/paciosa.glb: no node "wheel_rl"; unknown node "Cube.001"; material "Material" is not in the contract
```

These are the checks of a parked kind's own file, one with the six parts and its attachments:

| What is checked | Message |
|---|---|
| one root named as the kind, nothing beside it or outside the scene, and under it the six parts `body`, `glass`, `wheel_fl`, `wheel_fr`, `wheel_rl`, `wheel_rr`; beside them attachments and nothing else, no name twice | `no node "wheel_rl"`, `unknown node "Cube.001"`, `node "body" is there twice`, `node "body" stands beside the root (its parent must be "paciosa")` |
| every part has triangles, with normals and a material; positions and normals are floats, all figures are numbers, and the data is all there, in the file itself | `node "glass" has no triangles`, `node "body": faces without a material`, `node "body": its positions are cut short (999 said to be there)` |
| material names are those of the table above | `material "Material" is not in the contract` |
| scales are 1 (within 0.0001): apply them to the mesh in Blender | `node "body" is scaled 1.000 x 1.100 x 1.000 (apply the scale to its mesh)`, `node "glass" is under the scaled node "paciosa"` |
| turns are turns, and a matrix has no shear | `node "body" has a matrix that is not a turn, a scale and a move (sheared)` |
| no images or textures | `1 images and 1 textures: a model has colours only` |
| wheel origins within 5 mm of the kind's wheel centres | `wheel_fl at x 1.360, the kind's is 1.375` |
| length, height and width within 2 cm of the kind's (without the attachments that give way, with what a trim adds; for a file of il Camoscio or la Peperina with its mirrors in the `body`, the width below them) | `length 4.358, the kind's is 4.270` |
| on the ground within 1 cm; its middle within 2.5 cm along and 5 mm across of the origin | `stands 0.030 m from the ground` |
| triangles within the kind's budget: 3000 for la Piera, 1500 for the others, and la Peperina's wheels on top of its 1500 | `1602 triangles, the kind's budget is 1500` |

Places in the messages are in the game's axes (x forward, y up, z right). The limits of size
and place on the ground are the regression bands of the models built in code
(`vehicles::size_faults`), not tolerances from a source; the 5 mm of the wheels is an
assumption (`models::WHEEL_OFF`).

One file serves every paint: the materials `paint` and `paint_NNN` are given the colour the
vehicle is parked in, all others but `glass` (below) keep the file's. How dark or light a
shade is comes from
its name alone: the digits are the share of the paint with the point after the first one, so
`paint_070` is the paint times 0.70, `paint_110` times 1.10 and `paint_0925` times 0.925, in
sRGB. The colours of the paint materials in the file are a preview for whoever edits it:
recolouring `paint` alone, or any of its shades, changes nothing in the game. For another
shade give the faces a material with that name. (A share needs three digits or more:
`paint_70` is refused.)

What a kind built in code varies with the number of its colour does **not** vary from a
file, which has the variant it was written with: la Piera's fabric roof, nose guard and
cooling slots, la Paciosa's vinyl roof, the hatchbacks' pinstripe, indicators and fog lamps,
and the two tones of la Peperina's livery (which end wears the palette colour, and
whether the other is white or anthracite). The file's line at the start names what is lost
so. `--export-vehicle KIND,COLOUR` writes another variant.

### One file for the driven car and the parked one

A car's full file is all a car needs: `DIR/cars/CAR.glb` is drawn when the car is driven and
when it is parked. Which kind is which car is one table, `VehicleKind::car` in `vehicles.rs`:

| Parked kind | Car | File |
|---|---|---|
| `piera` | `piera` | `cars/piera.glb` |
| `peperina` | `peperina` | `cars/peperina.glb` |
| `camoscio` | `camoscio` | `cars/camoscio.glb` |
| `paciosa` | `paciosa` | `cars/paciosa.glb` |
| `berta` | `bus` | `cars/bus.glb` (one model: la Berta is the bus parked) |
| `lepre`, `codamozza` | none yet | only `parked/KIND.glb` |

`DIR/parked/KIND.glb` wins over the car's file. It may itself be a full file: it is read as
one when it has a node that only a driven car has (a cabin, a needle, a camera), or the
car's name on its root (`bus` in `parked/berta.glb`). A kind without a car may have any car's
parts in it.

The parked car takes `body`, `glass` (and their `_2`, `_3`, ...), the attachments, the four
wheels and la Piera's closed cloth roof, `roof_fabric` (`model_contract::parked_part`). It has **no
cabin**: that, the steering wheel, needles, lever, lamps, wings, rear axle, cameras and the
underside of la Piera's roof are the driven car's. That is for the triangles: the lot
parks some 56 cars, and `low` draws each with its real body.

The wheels keep their places and are stood upright and straight, as those of the kinds
built in code are, though the file's nodes carry the driven car's camber and toe: a choice,
as is its limit of 5 degrees (`models::UPRIGHT`; the cars have 3 at most), past which a node
counts as turned on purpose and stays as it is.

The colour and the opacity of `glass` in a file are the driven car's see-through glass, as it is
drawn with the body solid. In the see-through body modes it is fainter, by a share the game has or
as `m7_see_through` on the material says. All the glass of a file is of one kind. Parked, glass is
drawn solid in the game's one parked glass colour (`vehicles::GLASS`; `LOW_GLASS` on `low`), the
same for a kind from code or from a file.

Driven, glass is drawn from the front of its faces only (la Scheggia's from both), so the
game's own panes, single sheets facing out, are clear from inside. A pane in a file may be
such a sheet or a closed solid of any thickness, and looks the same: of a closed pane (no
edge with a face on one side only) a driven car draws the faces that the driver's eye is
behind, and leaves out those that face it, which would tint the driver's view and the far
side of the car a second time (`model_car::panes`; the file's line says how many).
Two separate sheets back to back are not a closed pane: both are drawn. The rule takes every
closed piece in `glass` for a window, which is why nothing else may be in it. Parked, all the
faces are drawn: solid glass hides its own inner ones.

A sheet of glass that stands off the body over its opening (il Camoscio's, 8 to 20 mm) lets the sun
through the step when the car is parked: lines of light in its shadow. So a parked car taken from a
full file gets a rim on such a sheet, 20 mm inwards from each edge that the glass does not share
with the body (`models::rim`; the depth is an assumption, twice the largest step of the models built
in code). It is 48 triangles on il Camoscio and none on the others. Closed panes need none, and of
two sheets back to back the one that faces out gets it. With it the lines are closed; one faint
speck of a few pixels remains in la Piera's shadow, its cause not found.

Refused, and the run stops: what is said above of names, structure, figures that are no
numbers, scales and turns; a part without triangles; faces of glass or see-through faces in
`body`, and other faces in `glass`; and a wheel more than 5 mm from where
**the car's physics** has it at rest, the driven car's own check (not the tracks of
`VehicleSpec`; a kind without a car is held to those).

Said in the file's line as `WARNING`, and the run goes on:

| What | Message |
|---|---|
| length, height, width or a track more than 2 cm from the kind's `VehicleSpec` (`models::SIZE_OFF`): all five are listed | `WARNING: not the size of the kind's figures (in brackets): length 4.280 (4.280), height 1.928 (1.940), width without door mirrors 1.750 (1.720), front track 1.375 (1.370), rear track 1.360 (1.360)` |
| off the ground or the middle of its footprint, by the limits of the table above | `its middle is -0.034 m along and 0.000 m across from the origin` |
| more triangles than the kind's budget | `WARNING: 2040 triangles parked, the kind's budget is 1500` |

So that the lot and the roadsides keep their budget on `low`, a file is to park with no more
than 1,500 triangles as `paciosa`, `berta`, `lepre`, `codamozza` or `camoscio`,
3,000 as `piera` and 1,880 as `peperina` (1,500 and its spoked wheels):
`vehicles::budget`.

With a car over its budget one more line gives the bill of the lot: the triangles of its
parked cars with these models and as built in code, beside the room the lot had on `low`
(23,175 of 400,000 on 19 December 2026, `models::LOT_ROOM`; `WARNING` when they pass it).

A `piera` file put in `parked/piera.glb` without its `roof_fabric` is drawn with an open
roof, and its line says so.

They are warnings because `--models` is for trying models: the kind's figures may be the
older ones, and what parked cars may cost is not decided yet. (The colliders and the parking
places keep to `VehicleSpec` whatever the file holds.) The 2 cm is the band of the table
above.

The attachments that give way (mirrors, wipers, an aerial, a rack, a hoop, a tailpipe) are left
out of every figure; what a trim adds (`trim_...`) is measured with the body. In a file with a mirror node (`mirror_l`) all of
the `body` counts. In one without, the width leaves out what looks like a door mirror: a piece
of the body, triangles joined by their corners, that is less than 0.30 m in each direction and stands wholly in the upper
half of the car (`models::MIRROR`). An assumption, from the seven cars modelled in December
2026: six have mirrors, 10 to 24 cm long, from 64 % of the height up, and the pieces that
make a car wide (sides, arches, bumpers) are longer or lower. A mirror welded to its door
counts in the width. Height and length are then the whole car's, mirrors and all.

### Drawing the driven cars from files

`DIR/cars/CAR.glb` of the same folder, named as `--car` names it (`paciosa.glb`,
`piera.glb`), is what that car is drawn from when it is driven: from the start, after a
change of car, and after a change of its paint or tyres. A car without a file there is
drawn from the game's own. All six cars can come from a file. The code is `crates/m7-app/src/model_car.rs`.

To try an edit made in Blender:

1. `mkdir -p my-models/cars && cp assets/models/cars/paciosa.glb my-models/cars/` (the
   game's own file; or the whole car as built, `target/models/paciosa/paciosa.glb` after
   `models/build.sh paciosa`). What is to stay goes into the car's script in `models/`.
2. Open `my-models/cars/paciosa.glb` in Blender (File, Import, glTF 2.0) and edit it. Keep the
   names of the nodes and the materials, and a part's origin where it should turn.
3. File, Export, glTF 2.0: format glTF Binary, **Include: Cameras** and **Custom
   Properties** on (the driver's eye is a camera's place, and the properties carry the
   dials' scales, the lever's gate and more), +Y Up on and, if you used modifiers,
   Apply Modifiers on, to the same file. Files not edited can be deleted from the folder.
   What is then drawn: a car without its file in `cars/` is the game's own; a parked kind
   without its file in `parked/` comes from its car's file in `cars/`, the folder's before
   the game's. A file in `parked/` wins over the car's for that kind.
4. `7m --models my-models --car paciosa`. The file is read at the start: start again to see the
   next edit.

How the game knows what is what:

| Question | Answer |
|---|---|
| which part is the steering wheel, a wheel, the lever, a needle | the node's name |
| what it turns about | the node: its origin is the pivot (the hub, the lever's foot, the dial's middle), and its turn gives the axis. The column is the steering wheel node's own Z, a needle turns about its own Z. Moving or turning the node in Blender moves the pivot or tilts the axis |
| how it moves | code turns it, by what its node says. A needle goes along its scale (`m7_dial_values`, `m7_dial_deg`; `car_view::DialScale`), and the HUD's dials go to the same top. The lever leans by its gate (`m7_gate_deg`). The steering wheel turns by the car's own steering gear (`CarDef::wheel_turn`), on every car whose file has the node, and each shift lamp lights as far below the engine's limiter as it says (`m7_lit_below_limiter`), whichever engine is fitted. The steering angle, the speeds and the gear are the physics' |
| a part the car does not have in the game's file | needles, a steering wheel, a lever and rods may be added to any car (rods to one with an `axle_rear`). A node of any other name needs code first |
| where the car sits on the chassis | the middle of the kind's four wheels (`VehicleSpec`) comes on the middle of the physics' four, whatever the file holds (`model_car::frame`); la Scheggia, which is no parked kind, sits where the game's own file of her says the chassis' origin is (`m7_chassis_origin`, `model_car::own_files_frame`) |
| whether the wheels are in the right place | each wheel node must be within 5 mm of the physics' wheel in that frame, or the file is refused: that is also how a model moved as a whole, or four wheels moved alike, is found. (The body moved alone is an edit like any other, and is drawn where it is.) The drawn wheel then stands at the physics' centre on every frame; the file's is not used further |
| where the cameras are | the cockpit camera stands at `camera_forward`, carried with the model as it stands on the chassis (`car_view::DriversEye`): moving the node moves the eye. Looking back it goes over the shoulder by the car's own figures (`CarCamera::look_back`), and the line printed at the start says how far `camera_back` is from there. The cameras outside are code (`CarDef`'s) |

From the file: every mesh with its colours and roughness, the glass' colour and how clear it is, the
driver's eye, the places and turns of the steering wheel, needles, lever and shift lamps, the dials'
scales and the lever's gate, the rods tied to the axle, which springs do not show, and whether the
cabin is lit without the roof's shadow. Still from code: the suspension links, the strain-coloured
frame, the contact shadow, la Piera's cloth roof and the daylight through it (`cloth_roof`, built as
it moves; the file's `roof_fabric` and `roof_lining` are read and checked, and drawn only parked:
the closed cloth, not the lining), and what is shown when (the roof's cabins, the lamps, the body
modes). The start prints that in one line, and one line for each file: nodes, triangles, the
driver's eye, the seats that have a marker (`seats: driver, passenger`), what it is parked as, and
the time taken, nearly all of it building the car's physics to check the wheels against: 0.1 to 0.2
s a car, and 0.2 s for all six, which are read side by side (on an Apple laptop).

The common checks of the table above hold (names, faces, scales, turns, textures,
materials), with the car's own parts in place of the kind's six; a `cabin` and a
`cabin_trim` may be there or not, on every car. Parts that stand still
(`body`, `glass`, the cabins) may come in pieces, `body_2`, `body_3`, each with a roughness
of its own (but for the glass). The driven car may be of any size; as a parked kind the same
file's size is compared with the kind's figures and said (above). A file of more than 1,000,000
corners is refused (`models::CORNERS`, parked kinds too). A driven car's budget is 3,000 triangles,
the driver apart (`models::DRIVEN_BUDGET`; an assumption, not a measured cost). A file of the
folder over it is drawn, and its line says `WARNING: 8516 triangles, a driven car's budget is 3000`;
la Piera's says so as she is, her cabin being in her file twice. A test holds the game's own files
to the same figure, and hers to 9,000 (`model_files`). Besides:

| What is checked | Message |
|---|---|
| each wheel within 5 mm of the physics' in x, y and z (an assumption, `models::WHEEL_OFF`) | `wheel_fr at z 0.681, the physics' is 0.711`; all four moved alike: `the middle of the wheels at x -0.000, y 0.401, z 0.000, the game's model has it at x -0.000, y 0.301, z 0.000 (all four have moved alike)` |
| one roughness on a node, within 0.001: the game draws a node with one material | `node "body" has materials of 2 roughnesses (0.50, 0.90): the game draws a node with one` |
| one roughness for all of the glass | `the glass nodes have roughnesses from 0.12 to 0.77: the game draws all the glass with one` |
| nothing but the glass see-through | `node "body" has see-through faces: only the glass is drawn see-through` |
| no faces on `camera_forward`, `camera_back` or a rod's node | `node "camera_forward" has faces: a camera is a place only, and nothing on it is drawn` |
| a lever with a gate: `m7_gate_deg`, as many pairs as the car has gears and one for reverse, none over 45 degrees and the largest at least 1 | `node "gear_lever" has no `m7_gate_deg`: give the node ...`, `node "gear_lever": `m7_gate_deg` is to be 12 numbers of at most 45 degrees, the largest at least 1: ...` |
| a needle with a scale: two values, the first 0 (the HUD's dials start there) and the second the larger, and two angles 1 to 360 degrees apart | `node "needle_speed": `m7_dial_values` is to be the two values at the ends of its dial (km/h or rpm); it is not there`; `... starts at 20: a dial is to start at 0, as the HUD's dial of the same car does` |
| a shift lamp with its place under the limiter, 0 to 2800 rpm (an assumption, to find a lamp that says the engine speed itself) | `node "shift_lamp_2": `m7_lit_below_limiter` is to be the lamp's distance below the limiter in rpm; it is not there`; `... is to be from 0 to 2800 rpm; it is 6050` |
| a rod tied to a node of the file, with its end there and a radius of at most 0.112 m | `node "rod_shaft": `m7_tied_to` is to name the part of the file that the rod is tied to (axle_rear); it is "axle"` |
| glass of one kind: one opacity, one `m7_see_through`, seen from one side or from both | `the materials "glass" and "glass_r77" are of glass of two kinds ...` |
| the wheels of `m7_springs_hidden` | `the root's `m7_springs_hidden` is to name wheels, a space between them (wheel_fl, wheel_fr, wheel_rl, wheel_rr); it is "front"` |
| a place for the driver | `no node "seat_driver": a driven car's file says where its driver sits (a node without faces, see models/README.md)` |
| a figure and an outfit that are there | `node "seat_driver": there is no figure "tall" (the figures: figure)`, `node "seat_driver": the figure "figure" has no outfit "smart" (its outfits: racer, suit)` |
| no faces on a figure's marker | `node "seat_driver" has faces: a figure's marker is a place only, and nothing on it is drawn` |
| a marker on the root, a hand's on the root or the steering wheel, the driver's on the wheel | `node "hand_r" hangs on "body": a figure's marker like it hangs on the root or "steering_wheel"`; `node "hand_r" does not hang on "steering_wheel", which the driver holds` |
| both feet for each seat | `no node "foot_l", for "seat_driver"` |
| `glass` on the `glass` node and nowhere else | `node "body" has faces of glass: they belong in the node "glass"` |

The extras matter, and Blender drops all of them when Custom Properties is off: a needle without its
scale, a lever without its gate and a rod without its end are refused. Without `m7_figure` the
figure every car shares sits there, without `m7_outfit` in its first outfit, and a driver's hand
marker that stands on the root is refused without its `m7_parent`. Where `m7_chassis_origin` or
`m7_hidden` is there and disagrees with what the game finds, the file's line says so and the run
goes on: `m7_chassis_origin says ..., the game's model ...: the game's counts`, `m7_hidden on
"cabin_open" is not what the game does`.

A moving part the file leaves out is said in its line too, so that a still part is known at
reading: `no node "gear_lever": if the cabin shows a gear lever, it stands still`, and the same
for `steering_wheel`, `needle_speed` and `needle_revs` where the car does not need them.

A wheel, a front wing or the rear axle whose node is turned, or a wing or the axle moved,
takes its mesh with it: the node's own frame does not have to stay as exported. Below 0.1 mm
and 0.0001 rad it counts as not moved (an assumption, `model_car::MOVED`). La
Peperina's wheels are written on its slicks and scaled to the road tyres when it has those.

Paint is put on by the materials' names, as on the parked kinds, and what else a car varies
with its colour's number stays as written: la Paciosa's vinyl roof, la Peperina's
livery. The gloss of each material is the file's in every paint. `--export-car` writes the file's
own colour.

### The cars made in Blender

`models/` holds the sources of the cars modelled in Blender: the build scripts, the files they
start from and the style rules. `models/build.sh` builds them (below) and each car's README
lists its steps; the results go to `target/models/`, as `KEY/KEY.glb` with the car's
key on the root node. The game reads the whole file of la Scheggia, and of il Camoscio, la
Peperina, la Paciosa and the bus with the driver's markers their `people` script adds
(`models/shared/people.py`). For la Piera, la Codamozza and la Lepre a last script of the
car's writes the file as the game reads it today (la Piera's roof states joined, the two
parked cars their outside only); these go when the reader takes the whole files. La Zeppa and
la Scatoletta are not in the game. A test (`cargo test -p m7-app --test model_sources`) holds
`models/` and `assets/models/` free of `.blend` files and of paths of the machine a file was
made on.

### The model files in the game

`assets/models/` holds the cars as modelled, built from their sources in `models/`: one file
for each car the game drives (`cars/CAR.glb`), from which its kind is parked too, and a parked
file for each kind that is no car of the game's (`parked/codamozza.glb`, `parked/lepre.glb`,
`parked/berta.glb`). They are in git and compiled into the game, natively and on the web
(`crates/m7-app/src/model_files.rs`). The van's file is still the model built in code, as
`--export-models` writes it, and a test holds it to a fresh export.

Every run draws every vehicle from them, on the desktop and in the browser, read and
checked at the start by the same code as a folder's (`--models DIR`, above); the lines of a
run that begin `builtin/` are theirs. A parked vehicle from a
file has the variant the file was written with, in every paint (above): every parked Piera
has the same roof, every Peperina the same livery. The run's first lines say what each file
gave and where a parked car is not the size of its kind's figures or over its budget.

`models/build.sh` builds them with Blender 5.3.1:

```sh
models/build.sh                 # every car; the game's files into assets/models/, each with its built.txt
models/build.sh piera lepre     # these cars only
models/build.sh --check         # build all into target/models/ and say which file of assets/models/ differs
models/build.sh --open paciosa  # build one and open its .blend
```

`models/cars/<car>/built.txt` is written by a build: the Blender that ran, every file the
build depends on (`models/build.sh`, the car's scripts, all the shared steps, its starting
file, and for la Codamozza il Camoscio's sources) and the file the game reads, each with its SHA-256. A test
(`cargo test -p m7-app built_txt`) holds its lines to the files, so a script changed without a
new build fails, and so does a file changed by hand. `packaging/models.txt` lists the
checksums of all the files compiled in, and a test holds it to them:

```sh
(cd assets/models && shasum -a 256 cars/*.glb parked/*.glb people/*.glb)   # its lines into packaging/models.txt
```

Build the game again after either, as the files are compiled in. A new car or kind needs its
file here: `model_files.rs` does not compile without it. After a change of the van's builder
or of the export, `7m --export-models` into a scratch folder gives its new `parked/berta.glb`.
The figures' files (`people/*.glb`, [below](#figures)) are made in Blender and not exported.

They add 1.34 MB to every build (ten files, the figure's among them, 25 December 2026). The web build's size has
not been measured with these files; with the thirteen written from the builders before
them (2.33 MB) and the reader, the release `.wasm` grew by 2.99 MB, from 79.16 to 82.15 MB
(after `wasm-bindgen`, 73.52 to 76.50 MB; gzipped, 17.09 to 17.77 MB), measured in December
2026 without `wasm-opt`.

### Figures

A figure is the driver or a passenger of a driven car: one file, `people/NAME.glb`, for every
car. Every driven car has a driver, whose place is in the car's file (the plan is
`docs/superpowers/specs/2026-12-23-car-figures-design.md`). The code is
`crates/m7-app/src/figure.rs`, and what a figure must have and may measure is one table,
`figure_contract::CONTRACT`.

The game's figures are in `assets/models/people/` and compiled in with the cars' files
(`model_files::PEOPLE`): a new one is a file put there, its line in that list and its line in
`packaging/models.txt`. With `--models DIR`, `DIR/people/NAME.glb` takes the place of the
game's figure of that name, or is one more beside them; the rest are the game's. A figure's
file that breaks the contract stops the run, as a car's does.

There is one figure now, `figure`, with two outfits: `racer` (racing overalls, an open helmet
with a comb) and `suit` (a dark suit and tie, a hat and glasses).

**Who sits there** is what the seat's marker says (`m7_figure`, `m7_outfit`); where it says
nothing, the figure every car shares, which is the one named `figure`
(`figure_contract::SHARED`), in its first outfit in name order. One more file in the folder
changes no car: it sits where a marker names it. A name that is not there is
refused. Only the driver's seat is taken for now (`model_car::OCCUPIED`). The run prints who
sits where: `scheggia: "seat_driver": NAME (OUTFIT), N triangles`.

**How it sits** (`Figure::posed`), the same for every figure and car:

- The trunk's pivot is on the seat's marker, turned as the marker. The head is at the trunk's
  top, level in the car.
- A leg goes from its hip joint to `foot_*`, then an arm from its shoulder to `hand_*`, or to
  the figure's `rest_*` on the thigh where the car has no such marker. Both parts keep their
  length: the knee goes up and the elbow down, square to the limb, turned outwards by the
  figure's degrees. A part's side axis is the car's right made square to its length.
- A limb that is too short for its marker is drawn straight towards it, and the run says by how
  much; so it does for one too long to fold to it.
- Each hand goes round with the steering wheel, on the place its marker has on the rim, for the
  figure's first degrees each way (`m7_hands_fixed_deg`: 35), and holds there beyond while the
  rim slides through it. The arm follows it every frame (`car_view::update_arms`), by the
  wheel's own angle.

The figure is part of the body in every body mode. The driver's head, with what it wears, is
not drawn in the view from the driver's own eyes (`car_view::hide_heads`, by render layers, so
that another player's view and the minimap still have it); its shadow in the scene's sun stays.
A ghost keeps its head.

**Where the game's own cars seat it** is held by a test
(`model_car::tests::every_car_seats_its_driver`), in every car's own file:

- Each hand's place is at most 2 cm from the steering wheel's rim, on its own side of the
  wheel. The rim is every triangle of `steering_wheel` whose corners all lie beyond 0.75 of
  the mesh's largest radius about the node's axis (an assumption that parts rim from spokes
  in the six files).
- Straight under the hip point the first face of the body or the cabin that looks up is 3 to
  12 cm down: the cushion. (An assumption: the six files have 3.4 to 9.8 cm, 25 December 2026,
  and the floor at the feet is 21 cm down and more.)
- The hip point is at most 2 cm to a side of the steering wheel's centre. (An assumption.)
- The lowest point of each shoe, on the posed figure, is between 0.2 cm in and 2 cm over the
  first face under it that looks up: the floor or a pedal. (An assumption; the six files have
  0.35 to 0.5 cm.)
- Legs and arms are long enough for their places, the wheel straight and turned as far as the
  hands go with it, each way.
- No thigh and no shin is in the steering wheel, the wheel straight. Each is taken as a round bar
  about the line from joint to joint, as thick as its mesh is wide, and the wheel as a full
  plate of its largest radius, as thick as its rim. (An assumption, on the strict side: a
  knee between two spokes counts as in the wheel.)
- The middle line of a thigh or a shin, from joint to joint, goes through no face of the body or
  the cabin. This is the line alone: up to half the limb's width can be in the body unseen.

It does not check the head against the roof, the arms against the doors, the trunk and the legs,
or the legs in their full thickness: `models/check-seating.py` measures those (`models/README.md`,
"The driver's place").

The figure stands in its file, arms down, facing the nose of the car (glTF's +Z), its origin at
the hip point. The nodes, with `_l` and `_r` for the figure's own left and right:

| Node | What it is |
|---|---|
| `figure` | the one root |
| `torso` | the trunk, its pivot at the hip point; it ends at the head's pivot |
| `head` | the bare head, its pivot at the neck's top |
| `upper_arm_*`, `forearm_*` | an arm, pivots at the shoulder and the elbow; the glove is the forearm's |
| `thigh_*`, `shin_*` | a leg, pivots at the hip joint and the knee; the shoe is the shin's |
| `grip_*`, `sole_*` | places without faces, under `forearm_*` and `shin_*`: where the arm ends in the hand and the leg on the floor |
| `rest_*` | a place without faces under `thigh_*`: where an idle hand lies |
| `eye` | a place without faces under `head`; not needed and not used |
| any other | a part of an outfit, with `m7_follows` |

The pieces hang on the root, or each on the one before it. Material names are the figure's
own: an outfit colours them by name.

| Extra | On | What it is |
|---|---|---|
| `m7_follows` | a part of an outfit | what it moves with: `torso` or `head` |
| `m7_outfits` | the root | the outfits, a table (as text, or as it is): `{NAME: {"nodes": [parts it puts on], "hide": [pieces it covers], "colours": {MATERIAL: "RRGGBB"}}}`. Where nobody says which, the first in name order. Without it the figure is its body alone |
| `m7_elbow_out_deg`, `m7_knee_out_deg` | the root | how far elbows and knees are turned outwards |
| `m7_hands_fixed_deg` | the root | how far the hands go round with the steering wheel, each way: 10 to 90 (an assumption) |

(`m7_hands_reach_deg` and `m7_hand_lift` on the root of the game's figure are for the hands'
shuffle, the plan's step 5; the game does not read them.)

What is measured: a piece's length from pivot to pivot, or to the place it ends in (the
head's is its own height); its width and depth, the whole extent of its mesh across that line,
with what an outfit puts on it, in the outfit where that is most; the distance between the
shoulders and between the hip joints, and their height over the hip point; the seated height,
from the hip point to the top of what is on the head with the trunk upright. Each has a least
and a most in the table. **They are first ranges, an assumption**: the one figure there is with
15 % either way, until they are measured in the cars. A file outside them is refused with
everything that is wrong with it. So is one whose mesh lies away from its joint (it starts at
its pivot, stops at its end and lies about the line between them, within a few centimetres:
`figure_contract::OVER`, `ASIDE`), or has see-through faces. More than 512 triangles in an outfit
get a `WARNING`:

```
people/tall.glb: thigh_l is 0.520 m long, the contract allows 0.366 to 0.494
```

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

## The list of challenges

`assets/challenges/list.json`, built into the game (`crates/m7-app/src/challenge_list.rs`),
lists every challenge: its id (the key of its saved times and its file, `<id>.json`), its
name, type, ground (`lot` or a baked scene's key), length and description, and the two
marks that stand at its start before it is accepted: the start box (`start`: its middle
and the run's way) and the flag (`flag`: its pole and the way its cloth flies). On the
earth a point is a latitude and longitude and a way a compass bearing (`heading_deg`); on
the lot a point is the lot's metres and a way a car's yaw (`yaw_deg`). Nothing of a
challenge is baked into a scene: an entry's box and flag stand only where its course is
built on the ground (`course_run::built`, the courses the run reads; an entry with no
course file has none), drawn by one path on every ground (`world::spawn_start`): on the
lot and its deck at sea the loop's and the yard's box stands where the list's `start`
puts it, of the size its course gives (`Course::start_box`, until `circuit.json` and
`yard.json` carry it), and the coast run's where its file's `box` does; and the parked cars keep clear of the coast run's when its road
scene loads (`parking::clear_of_starts`). The
coast run is judged by its own file's box: the list's is drawn only within 0.5 m of it
(a test checks the game's own list), and a box moved further in a copy is named in the
log and the file's drawn instead. A copy in the user's folder, `challenges/list.json`, is
read instead at the next launch; a copy that does not read is named in the log with its
line and field, and the game's own list is used. With `7m --watch-challenges` the game
reads the copies of the list and of `coast.json` again a second after they are saved
(`challenge_watch.rs`): the list is taken in (`challenge_list::reload`), the coast file
is checked against the coast road's scene when that is the one driven, and the scene is
rebuilt round the car (`Sim::reload_scene`), so the painted
boxes, the flags and the course's marks move to where the files now put them. The boxes of the Scrub Loop and the Test Yard, on the lot and on its deck in the
bricks, keep the place they were drawn at until the next launch. What is
built from the list and the files is kept per reading of them
(`challenge_list::generation`, `file_generation`). A copy that does not read keeps what
is there, is named in the log with its line and field, and is tried again at its next
save. A coast run under way is not changed: the change waits until it is over. The list
is also read by the globe (a ring at every challenge whose run the side shown holds) and the records
pane (one table of every challenge; Go to any one's box, on its scene: `course_run::go`, which puts the car down with `Sim::put_in_box`, as the globe's landing in a box does). The lot's two challenges still draw
their starts from their courses in code; a test checks their entries against them. The list was written once
from the game as it stood (the coast run's flag where the game used to search for a clear
spot beside its board):

```sh
M7_SCENES=$PWD/assets/scenes cargo test --release -p m7-app write_list -- --ignored --nocapture
```

## The coast road's timed run

The course is a data file, `assets/challenges/coast.json`, built into the game. Its shape
is the one every challenge file has (`crates/m7-app/src/challenge_file.rs`, the design
note `docs/superpowers/specs/2026-12-21-challenge-files-design.md`): its type and rules,
the start box, the start line and its gate's posts, the START board, the route as legs
(the climb, the coast road), each with its streets' OpenStreetMap way numbers and its
centre line, the ways in to the finish, the splits as checkpoints (a gate line each), the
finish, the towns, and the route hint's cones. Every point is a latitude and longitude
(8 decimals, about a millimetre). When the scene loads the game puts the file on the
scene's roads (`road_course::from_file`): each street found by its way numbers, each line
taken to its station. A line that does not cross its street is refused, and so is a file that
is not JSON or misses a field: the log names the file (the built-in copy or the user's,
by its path), the line and the field, and the scene has no timed run.

A copy in the user's folder, `challenges/coast.json` in the data folder (`M7_HOME` when
set), is read before the built-in one: edit a copy there and start the game again to try
a change, or run `7m --scene world --watch-challenges` and see it a second after
each save. A split moved, added or taken away shows in the split list and on the road;
the finish line moved changes the length (its gate's `posts` and the `board` are points
of their own: move them with it). The file's rules are read too (`off_route_m`, the
finish's `either_way`, each split's `visible`); the start box on the road is 6 m by 6 m,
and the words on the readout and the cards are still the game's own (`road_course::PLACE`)
until challenges are listed from their files. A split must lie on the route between the
climb's end and the first way in to leave it; each street's `enter` and `leave` on its
centre line, within a metre. The course's version is a fingerprint of the file's course; `same_as`
names an earlier version that drives the same course (with the file's version it was
written for), so times saved under it stay current while the file is as written.

The file was written once from the names the course was first defined by (places,
structures, side roads' mouths, level crossings near map points, map features, from the
map the scene is baked from), by a test that is not part of the game:

```sh
M7_SCENES=$PWD/assets/scenes cargo test --release -p m7-app write_coast_file -- --ignored --nocapture
```

(`crates/m7-app/src/challenge_fix.rs`.) A rebake from the same map data needs no new
file: `the_file_fits_this_scene` checks on the baked scene that every line reaches across
its street, the posts and the board stand off the asphalt and the cones off the route,
and `the_file_is_the_course_found_in_code` that the file is the course found by name
(every line, the box and the home within a centimetre). That module, with its list of
names, is a one-time migration: it is deleted in the step that reads the same file on the
bricks, once the file has been read there unedited. Only new map data (way numbers that
change) or a moved building beside a gate can make the file stale; the same test says
which line or post. `road_course_tests.rs` also checks that the start box stands on plain
asphalt before the line, that the climb reaches the route with no step or slope a car
cannot take, and that a drive up the climb and down the lane times each split and the
finish (it prints the course with each point's km and where its name comes from):

```sh
cargo test --release -p m7-app road_course -- --nocapture
```

The marks on the road (`course_view.rs`: the bands, the gates) and the route hints
(the file's `cones`: a row across each side road meeting the route, out only while a
run's clock is going, `Sim::hint_cones`) come from the same file. `M7_HINT_CONES=1` puts the hints out with no run going (pictures).
The log has one `timed run:` line for the start, each split, the finish (with its verdict)
and a run's end (with why). A drive recorder file (`telemetry.csv`) replays through the
timer, printing what the panel showed and when:

```sh
M7_TRACE=~/Library/Application\ Support/7m/telemetry.csv \
  cargo test --release -p m7-app replay_a_drive_recording -- --ignored --nocapture
```

The course version (an FNV-1a fingerprint of the file's course: everything but its
name, words, description and `same_as`, or the version `same_as` names) and the scene's
identity (a fingerprint of its roads, places and counts of what it holds) are what a
record is tied to.

The records, `road_records.json` in the data folder (`M7_HOME` when set; the browser's
storage on the web), one pretty-printed JSON object. Game runs read and write it and the
lot's `best_times.json` beside it; picture runs (`--screenshot`, `--shots`) only read
them, and the saved driver's name and ghost choice with them; `--bench`, `--selftest` and
the tests never read them. A picture of the records pane with times in it is a picture
run on a folder that holds the two files: `M7_HOME=<folder> 7m --screenshot out.png --drawer records` (with `--scene`,
`--at` for where the car stands, `--driver` for another name on it).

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
      "scene": "tusa-cefalu 5e6f7a8b", "driver": "Player", "car": "piera",
      "car_name": "la Piera", "fitted": "gear changes by the car, tyres ...",
      "input_aid": false, "road": "", "time_s": 1308.412, "time": "21:48.4",
      "resets": 1,
      "splits": [ { "name": "Camping Lo Scoglio", "m": 1588.0, "time_s": 92.731 }, ... ],
      "date": "2026-12-17", "game": "0.2.1" }
  ]
}
```

One row per course version, driver and class (`car`, `fitted`, `input_aid`, `road`):
that driver's best. `time_s` is start to finish with 10 s for each press of the reset key
on the way (`courses::ROAD_RESET_S`), and `resets` how many there were; a split's
`time_s` likewise counts the resets before it. `time` is `time_s` as the game shows it,
for reading; `time_s` is what is read back. Rows that cannot be read are skipped; a file that cannot be read is
taken as empty (and replaced by the next record). The driver's name is in
`driver.json` (`{"driver": "Player"}`) next to `graphics.json`, the same name the yard's
and the loop's "Who's driving?" offers and saves.

## Force-feedback traces

The force feedback is one path, the same on every system: the sim's steering-column
torque goes through the feel stage (`ffb/feel.rs`: strength over the wheel's peak torque,
soft limit, damping, the aids), then the writer (`ffb/writer.rs`: ramp, slew limit,
watchdog, slide rumble, 500 steps a second) to a device (`ffb/device.rs`'s `FfbDevice`:
the raw-HID backend for the G29 family, or a fake that records what it is sent). The
feel stage and the writer's step are pure code and use `libm` for `tanh` and `sin`, so a
trace gives the same forces, bit for bit, on every system.

```sh
7m --ffb-record lap.csv                 # drive; one row per frame (any controller); overwrites lap.csv
7m --ffb-trace lap.csv                  # replay into the fake G29, default settings
7m --ffb-trace lap.csv --ffb-strength 0.2
7m --ffb-trace lap.csv --ffb-real       # into the wheel (see below)
```

A trace is plain text with LF line ends: the line `# 7m ffb trace v1`, the line
`dt,torque_nm,speed,steer,wheel_rate,rear_alpha,rear_kappa,speed_h`, then one row per
drawn frame while the sim runs (not while paused or in note mode): the simulated time the
frame advanced (s; the frame time in normal play), the column torque (Nm, right
positive, after the 35 Hz filter), the car's speed (m/s), the steering (-1..1 of lock),
the steering wheel's speed (rad/s, from the lock setting), the mean rear slip angle (rad)
and slip ratio, and the horizontal speed (m/s). The numbers are written in Rust's
shortest round-trip form, so they read back with the same bits. Blank lines, `#` lines
and CR LF line ends are accepted; an error names the line. Rows are buffered, flushed
every 300 rows and when the game quits.

A trace holds only the feel stage's input. What decides whether the game sends a force at
all (pause, window focus, the hold after a reset, autodrive) and the settings are not in
it: the replay takes its settings from the command line or the saved file.

The replay runs each row through the feel stage, then the writer's step at 2 ms
(as many steps as fit the row's time, the remainder carried to the next row), with the
direction confirmed and force feedback on, the ramp included, and the G29's peak torque
of 2.3 Nm. It prints a line per row (time, torque, demand before the soft limit, target,
the last force sent) and a summary: rows, duration, the largest force, the share of time
in clipping, and `commands N hash XXXXXXXXXXXXXXXX`, the FNV-1a 64-bit hash of every
force sent, in order (the bits of each `f32`, little endian). The same file gives the
same hash on every system; a test (`ffb::tests`) pins the hash of
`crates/m7-app/tests/data/ffb-trace-lot.csv`, a drive in the lot recorded from the game
under `--autodrive` (offscreen, at about 20 rows a second, so its rows are longer than a
frame in normal play; the file's first lines say how). A second test checks, row by row
over the same drive, that the default settings give the force the earlier default
settings gave.

`--ffb-real` sends the replay to the first wheel of the family found, with that wheel's
saved settings and its steering binding's invert from `controls.json`. It sleeps 2 ms a
step, so it runs at about the drive's own pace, slower where the system's sleep is
coarser. It refuses unless the wheel's force feedback is confirmed and on in the game, and
must not be run while the game has the wheel. At the end, on Ctrl-C, on an error and
after a panic it sends the stop and turns the wheel's own centring back on. Ended or
held any other way (`kill`, closing the terminal, Ctrl-\, Ctrl-Z, a crash of the
process), the wheel may keep its last force until it is replugged: stop it with Ctrl-C.
When no saved steering binding is named like the wheel it says so and mirrors nothing.
A trace row must hold finite numbers and a `dt` of 0 to 1 s; the reader names the line
that does not.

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

`web/dist/` holds the page, the JS and wasm. It drives the parking lot: the world scene's
bricks are not read in the browser yet, and `?scene=world` stops with the words `--scene world`
has on a machine without bricks. wasm-opt is used when it is installed
(`WASM_OPT=0` skips it). Serve the folder from any static web server.

Options go in the address: `?quality=low|medium|high`
(default auto, with the same governor as the desktop game), `?setup=NAME`, `?at=...`.
Settings, controller bindings and saved setups are kept in the browser's local storage
(keys `7m/...`) instead of the user folder; the drive recorder (telemetry.csv) is off.

A browser starts no threads and refuses the standard library's clocks, sleeps, process
number and temporary folder: `std::thread::spawn` and `std::time::Instant::now` compile for
the web and stop the page when they run. Start a
thread only when something the browser does not have asks for it (the world's readers start
when a world is first shown, `world_view::Readers`), and take the time from
`bevy::platform::time::Instant`. The test `browser_tests` reads the source as the web build
has it and fails at every such line that is not listed there with the reason it is never
reached. No condition on the web build decides what the game does: work beside the frame goes
through `aside`, a request through `world_fetch::net`, and the rest is the same code.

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
