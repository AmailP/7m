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

[mise](https://mise.jdx.dev) is another way to the tools; nothing needs it to build the game. `mise install` in the
checkout installs what `mise.toml` names: Rust, GitHub's `gh`, GDAL with its Python bindings and numpy, in a Python of
its own (some 350 MB, from conda-forge), and Blender (a download of 360 to 425 MB, 950 MB on the disk of a Mac).
`mise.lock` pins the downloads of `gh`, GDAL and Blender by their checksums, for macOS, Linux and Windows; reading it
takes mise 2026.9.16 or later. After a version is changed in `mise.toml`, `mise lock` writes the file again (Homebrew's
mise on macOS from 2026.12.2 on: an earlier one cannot check where `gh` comes from, and stops).

GDAL is for one script, which writes the [made-up area](../tools/made-up-area/README.md) again:
`mise run made-up-area`. With the pinned GDAL the files come out the same, byte for byte (tried on macOS arm64). The
task looks for Python where macOS and Linux have it; on Windows it is elsewhere, and the task has not been tried there.
Without mise, run `python3 make.py` in `tools/made-up-area/` with any Python that has GDAL's bindings and numpy: another
GDAL may compress the three GeoTIFFs otherwise, and then they and the two lists with their checksums change although no
height does.

Blender is for `models/build.sh` ([The model files in the game](#the-model-files-in-the-game)): `mise run models` runs
it with the pinned Blender, or with the one `BLENDER` names, and what follows goes to the script, so
`mise run models --check` compares every model. Tried on macOS arm64 only, where every model came out the same, byte for byte.
`mise install` leaves Blender out on Macs with Intel processors and on Linux on arm64, which it has no build for, and on
Windows on arm64, whose build is not in `mise.lock`; there the task takes the `blender` on the path. Its Linux build
wants glibc 2.28 or later, so it is not for Alpine.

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
- All four scripts put the cars' files into the package (`assets/cars/`): the game does not start
  without them.
- All four scripts put `assets/metadata/grounds/` into the package: where the parking lot stands, read for the
  latitude and longitude of its pictures when no set of bricks says it. Without it those pictures have none, and
  the log says so once. The web version, which saves no pictures, has no such file.
- All four scripts put the world's scene bricks into the package: `assets/world/v12/`, filled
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
- Pull requests into main are checked by `.github/workflows/ci.yml` on Linux ARM machines. Two of them build side by
  side, with warnings as errors: `game` the game and its tests, `crates` the tests of the physics, the scene crates
  and the MCP server; `crates` checks too that the web build compiles. Then four machines share the tests so that each works
  about equally long: the longest test goes first, each to the machine with the least so far. `scripts/test-parts.py`
  does the building and the sharing, and `tools/test-test-parts.py` tests it. A new test or car finds its place by itself; the
  last job checks that the machines' tests add up to all there are. The self-test is one of the tests
  (`the_self_test_prints_the_saved_lines`; its last line must be `SELFTEST PASSED`). A test that
  failed there is run here by its name. To try the sharing itself:

  ```sh
  scripts/slot.py small scripts/test-parts.py build target/game.json --release -p m7-app
  scripts/slot.py small scripts/test-parts.py run target/game.json --part 2/4
  ```

  How long a test works is in `scripts/test-times.json`: processor time, all cores added up, of the tests of 5 s and
  more. A test without a time there counts as a quick one. A wrong or missing time makes one machine finish later and
  nothing worse. So renew the times when the slowest machine takes some minutes longer than the quickest (they differ a
  little in any case, as GitHub's machines come in two speeds). Give a new long test its own time, here `a_new_test`;
  for a new car's tests write `--only m7-physics/KEY`:

  ```sh
  export M7_HOME=<a scratch folder>
  scripts/slot.py small scripts/test-parts.py build target/game.json --release -p m7-app
  scripts/slot.py small scripts/test-parts.py build target/crates.json --release --workspace --exclude m7-app
  scripts/slot.py small scripts/test-parts.py times target/game.json target/crates.json --only a_new_test
  ```

  Without `--only` it measures them all: give it the workflow's `--skip` list then, and `--at-once 4`. That took half an
  hour on a fast Mac beside other work; the times need no quiet machine.

  A pull request that changes documents alone has none of this: a first small job reads the
  list of its files, and the last job then passes in a minute or so ($0.01). A document is a `.md` file in the
  top folder or under `docs/`, or a picture under `docs/`; not `docs/manual.md`, `SCENE-LICENCE.md` and the ones
  beside the models, which tests read. The rule is `scripts/docs-only.py`, and `tools/test-docs-only.py` tests it; GitHub
  runs main's copy, so a change to the rule counts from the pull request after its own. The tests drive on made-up places that
  they write themselves; those that need a baked set of bricks (`M7_WORLD`) say so and pass
  without doing anything there. A newer push cancels the run in progress; it never runs on a
  schedule. It also runs on main for a push that changes `Cargo.lock` or the workflow,
  and that run saves the build cache every pull request reads; pull requests save none
  (theirs would be read by themselves alone). Main's cache is missing after a new stable
  Rust, after a week in which nothing read it or when the run on main failed: the workflow
  is then started by hand on main (Actions, ci, Run workflow), about $0.25. GitHub keeps
  10 GB of caches; one set of main's was 2.6 GB on 29 December 2026, and past the limit the ones read
  longest ago are removed first.
  What it does not cover. The first three are in the fixed list before every push, and run on a Mac before the merge; the street drives and the web
  build's link are in the daily full round; the rest is run by hand where a change touches it
  ([How to submit a pull request](submitting-a-pull-request.md)):
  - the tests whose exact values are of a Mac with Apple silicon. On Linux they compare within
    a tolerance, or one of them nothing, and pass: `the_self_test_prints_the_saved_lines`,
    `the_cypress_is_drawn_as_before`, `what_each_car_draws`, `todays_shaping_is_reproduced`,
    `one_cars_marks_are_the_same_to_the_bit`, `the_lot_is_the_lot_of_today_to_the_bit`,
    `the_controls_are_calibrated_on_la_scheggias_lock`,
    `without_a_look_the_ground_is_as_it_was`, `a_changed_colour_is_drawn_without_a_new_start` and, of
    `m7-scene`, `without_rules_the_trees_are_those_of_before`; and
    `old_jobs_are_forgotten`, which needs a Mac's graphics unit and is not compiled there. A new
    test of this kind is added here and to the fixed list of
    [How to submit a pull request](submitting-a-pull-request.md), step 4;
  - la Scheggia's regression trace, skipped by name in the workflow. Any system can run it
    ("Records and maths libraries" below); its hashes, to the last bit, need a Mac with
    Apple silicon;
  - the game's four longest tests, skipped by name in the workflow's Tests step. Together
    they were 45% of the working time of the game's tests on GitHub's four cores (24
    December 2026; working time is all cores added up), each of them many drives over the
    same ground. They are plain tests, so the full round on the Mac runs them, and so
    does the fixed list before a push
    ([How to submit a pull request](submitting-a-pull-request.md), step 4).
    A test renamed here is renamed there and in the workflow too, or it runs on GitHub again:

    | Test | What it holds | Working time |
    |---|---|---|
    | `course_tests::cutting_across_the_land` | a cut across the Scrub Loop's land is no quicker, or is caught | 17 min |
    | `loop_tests::the_trial_beside_the_carousel` | the Trial is quicker for no car; the 4x4 gets through | 11 min |
    | `loop_tests::the_bowls_berm_gives_a_car_back` | every car too fast into the bowl finishes its lap | 11 min |
    | `road_eval::road_setup_beats_default_on_the_road` | the road setup against the default on a made-up road | 8 min on the coast road it drove before; not timed since |
  - the slow street drives of a place (`M7_WORLD=DIR VILLAGE_NEAR=PLACE cargo test --release
    -p m7-app -- --ignored village::`): every street within `VILLAGE_RADIUS` m, 800 by default,
    of the place of that name in the bricks at DIR, both ways; with `VILLAGE_ONLY=NAME` only
    the drives whose name contains NAME, with `VILLAGE_PROGRESS=1` each drive's start and end
    on stderr. The driver's search for a way on ends after a number of poses
    (`LATTICE_POSES`, `STUCK_POSES` in `village.rs`), not after a time, so a drive ends the same
    whatever else the machine does. A failing run names each drive that is not clean, with what was wrong and where:
    latitude and longitude. The streets of the tests' made-up town are driven on every push;
  - what `low` draws in a real place (`M7_WORLD=DIR LOW_NEAR="PLACE;PLACE" cargo test --release
    -p m7-app -- --ignored --nocapture low_keeps_its_budget_round`): the most triangles from a car on any road
    within 500 m of each place, against the limit. The made-up places are counted on every push. And the other `#[ignore]` tests;
  - the tests that read the made-up area's bricks (`M7_MADE_UP`): the full round leaves them out too.
    `tools/test-made-up-area.sh` bakes the area and runs them; run it after a change to a baker, the join or the overrides;
  - linking the web build (`cargo check` only) and running it in a browser;
  - anything drawn: runners have no graphics device, so no screenshots and no frame rate;
  - macOS, Windows and iOS, which stay in `release.yml`.

  Time and cost, at list price ($0.005 a minute, each job's minutes rounded up and added). GitHub's machines come in
  two speeds, and it does not say which one a job got. Measured on 31 December 2026, with eleven and twelve cars:

  | | Start to end | Cost |
  |---|---|---|
  | Before, in two jobs | 38 to 49 min | $0.32 to $0.37 |
  | Now, the first run | 22 min | $0.28 |

  Without main's cache the game's build should take about 5.5 min more, $0.03 (an estimate).
  The last job, of a few seconds, is `build, test, self-test, web check`. It passes when all the others
  passed, or when they were skipped for documents alone. Main's rule (the repository's settings, Rules)
  requires it, and it alone: GitHub counts a skipped job as passed, and the other jobs can
  be split or renamed without touching the rule. It is billed as one more minute.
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

- `crates/m7-physics`: the vehicle model, a plain library (nalgebra, and serde and ron to read a car's file; no Bevy).
- `crates/m7-controls`: what drives a car: the keys and functions, the devices' files of figures, and the shaping of their
  input into the positions of a car's controls. It can name none of the game's cars and none
  of its readers of devices: the compiler holds that, and `controls_rules.rs` in the game the other rules, by reading the code. Its feature `test-helpers` is for the game's tests.
- `crates/m7-files`: the player's folders (`paths`), a text file by its path, on the disk or in the browser's storage
  (`store`), a JSON data file read with its faults told by their place (`data_file`), the local time (`clock`). A crate
  whose tests read or write the player's files turns on its feature `test-folder` among its `[dev-dependencies]`: these tests
  then have a folder of their own. `cargo test -p m7-app` builds the game with that feature too, in the place of the one that
  ships; it plays the same and keeps to the player's folders, and `cargo build` puts the other back.
- `crates/m7-app`: the game (binary `7m`), built on Bevy and egui.
- `crates/m7-mcp`: an MCP server for live setup tuning.
- `crates/m7-osm`: the ODbL Baker, from OpenStreetMap to the scene bricks' folder `osm/` (format
  v12): `cargo run --release -p m7-osm -- OUT_DIR OSM_SOURCES packaging/inputs/osm.txt packaging/inputs/osm-sources.ron packaging/inputs/osm-edits.json [BRICK...]`.
- `crates/m7-open`: the CC Baker, from open elevation data and outlines of houses to the folder `open/`:
  `cargo run --release -p m7-open -- OUT_DIR OPEN_SOURCES packaging/inputs/open.txt packaging/inputs/open-sources.ron packaging/inputs/open-rules.ron [BRICK...]`.
  `OSM_SOURCES` and `OPEN_SOURCES` are the bakers' input folders (`sources/osm`, `sources/open`), which
  `scripts/fetch-sources.sh sources [AREA]` downloads (3.6 GB in all, 3.4 GB of it the area `busa`, of which 2.7 GB were not in the store yet on 1 January 2027; `--list` names the areas; the area `coast` comes without `hill`, the map that
  the ground behind it is made from: fetch both; `--check` compares a folder
  with the lists; `tools/test-fetch-sources.sh` tests it without the network). A `BRICK` is a cell's token (`13173bc`); without one all are baked (heights, the area `busa` alone: 104 s and 13 GB of
  memory on eighteen cores that had other work too; one brick of it 84 s). A brick is the same bytes either way.
- `crates/m7-inputs`: what lets a file into a baker. An input folder has a list, `sources.txt`: for each
  file its path, SHA-256, bytes, source, licence and origin, tabs between. The baker stops on
  anything not on it, on a content that is not its folder's, and on a line that is not in the
  reviewed list the run is given (`packaging/inputs/osm.txt`, `open.txt`), and prints which list,
  description and rule file it was given, with their SHA-256. To add a file: put
  it in the folder, add its line to both lists, and have the change to `packaging/inputs/` reviewed. A new folder or source is described in
  `packaging/inputs/osm-sources.ron` or `open-sources.ron` (their heads say how), and needs no code: the baker adds
  its credit to the licence file it writes where `packaging/world/v12/` does not have it yet. Heights are GeoTIFFs of whole or floating-point numbers of 16 bits or more
  (stored plain, deflate, LZW, PackBits or zstd; strips or tiles; TIFF or BigTIFF) in degrees or on
  a map of WGS84 or ETRS89 and the like by its EPSG code; what a file does not say of itself its source's description
  says, and the baker stops where neither does. A surveyed map with heights (folder kind `surveyed`) is shapefiles cut to the
  region, their heights and places as published; its description says which codes are contours, roads, houses and so on. Regions within 0.1° of each other are read as one grid, of 2^28 nodes
  at the most (32 km by 32 km, as the box round them all). Outlines of houses are text, written by `tools/house-outlines.py ZIP LAYER FIELD
  "CODE ..." ZONE BOX OUT` from an open technical map's shapefiles ([real-roads.md](real-roads.md), "Two folders, two bakers"); a file of them lies in the
  folder of a region with ground, and the baker names one that does not and stops. The map never goes into `sources/open/`, nor anything made from it.
  `M7_FOR_OPEN=... cargo test --release -p m7-open --lib -- --ignored every_file` reads a whole folder of heights and
  prints each source's range (2 s).
- `crates/m7-osm-format`, `crates/m7-open-format`: each folder's types, writer and reader.
- `crates/m7-cells`: S2 cells, the regional frames, the bricks' object files and lists: what has no
  source. Its test `walls` reads `Cargo.lock` and the walled crates' sources: a new crate, a new
  dependency behind the walls, a new line of a manifest there (`tests/data/manifests.txt`) or one that
  opens a file (`tests/data/reaches_out.txt`) is entered there, and seen in review.
- `scripts/bake-shut-in.sh NEW_OUT_DIR OSM_SOURCES OPEN_SOURCES [COMPARE_DIR]` (macOS) bakes both folders with
  everything but each baker's own input shut to it. An extract newly fetched from the map's
  service is checked before its line is approved: `M7_FOR_OSM=... cargo test --release -p m7-osm
  -- --ignored fetched`.
- `crates/m7-scene`: real-road scenes: the join of the scene bricks' folders, the scene it makes and the
  terrain the physics drives on (see [real-roads.md](real-roads.md)). Its program in
  `examples/`, `globe_pack`, makes the globe's file from Natural Earth's land and lakes.

Design notes: [design.md](design.md). How the crates and the game's modules fit together,
as diagrams: [architecture.md](architecture.md).

The world scene (a beta; with the lot, the scenes a player drives in, `SceneId::ALL`; design in
`docs/superpowers/specs/2026-12-19-world-scene-design.md`, plan in
`docs/superpowers/plans/2026-12-19-world-scene.md`) is tiled by S2 cells
(`m7_scene::s2cell`) in a true-metre frame (`geo::Tangent`, `s2frame`). Its tools so far:

- A scene is in the metres its scene bricks use: the frame of the level-5 cell holding it
  (`geo::Tangent::cells`), from the cell's centre, its grids starting at whole multiples of
  256 m. The coast road lies some 78 km west and 37 km north of its cell's centre, so its
  places read like `-68626,-36571`.
- Scene bricks, format v12 (what the game reads), are written by `m7-osm` and `m7-open`, a folder each, and joined by the game
  (`docs/superpowers/specs/2026-12-25-sources-apart-design.md`). `M7_WORLD=DIR` drives a folder that holds `osm/` and
  `open/`, or holds them in its `v12/`. The bricks of older formats are refused by name; the baker of format v11, `m7-bake`, is in the
  history up to commit 45e21439. `M7_BRICKS=FOLDER,PACK.zip cargo test --release -p m7-app
  every_listed_place_has_ground -- --ignored --nocapture` puts the car at every place such
  folders and packs list.
  `M7_BRICKS=FOLDER cargo test --release -p m7-scene --test paving -- --ignored`, with the
  folder that holds `osm/` and `open/`, joins every brick there and names each
  place that is wrong: walls, rails and earth on paving a car drives on, ground left deep behind a wall of the
  map (`no_trench_behind_a_wall_of_the_map`), level crossings, railway
  bridges, no-exit signs, one-way roads, grades, steps along a road (`no_road_has_a_step`), tight bends, road ends, a crossing's signs, and
  what differs between two bricks at their line (about half a minute each for 24 bricks, the last one
  minute; `M7_ONLY=TOKEN,...` for some bricks, but for the last one). With the same folder, `cargo test --release -p m7-app -- --ignored NAME` checks the
  tunnels (`every_tunnel_is_open_and_paved`), the starts (`every_start_has_a_free_way_ahead`), the
  lakes (`every_lake_has_one_level_in_the_bricks`) and drives every main road, both ways
  where both are allowed (`main_roads_are_driven_both_ways_without_contact`; `M7_TILES=TOKEN,...` for some bricks).
  `houses_on_the_paving_are_listed` of the same tests prints each brick's count of houses, its metres of retaining wall and the houses that
  reach more than 0.15 m onto the paving (add `--exact --nocapture`). `M7_HOUSES=map` or `open` gives all these tests the map's houses
  or the open ones everywhere, in place of the common rule.
  `what_the_map_does_not_have_is_listed` of the same tests writes to the file `$M7_UNMAPPED` what the
  lidar shows in the towns and the map does not have, a line each: latitude and longitude, area,
  height, and how even its surface is (a roof's is). In the game trees stand there.
  The places G and `--at NAME` go to are the map's, in the bricks (`m7_scene::places`).
  `cargo test --release -p m7-app -- --ignored every_stone_street` (with `M7_WORLD` set) checks that every
  stone street of the bricks is drawn with the setts' pattern where the tyres meet it.
  An address serving a folder that has the bricks in its `v12/` drives them too (`python3 -m http.server -d OUT_DIR 8000` and
  `M7_WORLD=http://localhost:8000`), downloaded into the cache as the bucket's `v12/`.
- **Rules by area** ([design note](superpowers/specs/2026-12-27-rule-files-design.md)): what is done otherwise than by
  default in one place is said in a data file given to a baker at each run, one for each baker, and never compiled in.
  `packaging/inputs/osm-edits.json` is for `m7-osm`, in the map's own form and drawn from the map alone: an area whose houses
  are rows (`7m:houses_in_rows`). `packaging/inputs/open-rules.ron` is for `m7-open`, by coordinates and drawn from the heights alone: an
  area where a town's blocks that the map leaves out get houses (`houses_from_lidar`), and, for all places alike, how ground
  is made from a surveyed map (`surveyed: (blend_m: 60.0, ...)`, each figure with its default in `crates/m7-open/src/rules.rs`). What they say is in the
  bricks, and the join reads it there. A new area needs no build: `tools/made-up-area/` is one, with all its files, and
  `tools/test-made-up-area.sh` bakes it with both bakers and joins it. A rule that is about nothing in a run is a
  printed line, a fault in a file stops the run. A house goes by its middle. With `houses_from_lidar`, keep an
  outline off the lines between bricks where blocks of houses reach more than 64 m over one: each brick cuts
  such a block by the part of it that it sees.
- **Where a car starts in a place** is a file of ours: `assets/metadata/starts/`, one file per area, each start with the
  place's `name`, a point `near` it, the point `at` which the car stands (latitude, longitude) and its compass bearing `heading_deg`. `cargo run --release -p m7-scene --bin
  m7-metadata -- SET` checks them and puts them into a set of bricks as its folder `metadata/` (SET: a set of format v12, with its `osm/` and `open/`), with no
  bake. The name is the map's, letter for letter, and both points lie within 1500 m of the place. A town or village without a start has the road nearest it; a hamlet or
  a suburb is a place for `--at` once it has one. A start that fits no place is named in the game's log when the places are listed (G, `--at`). The game reads the file with the set, so
  a new start needs no build: the made-up area's comes this way too. The zip and `scripts/publish-world.sh` take the folder with the set.
- **Where a ground of the game's own stands** is a file of ours too: `assets/metadata/grounds/`, in the set's `metadata/grounds/`, by the
  same tool: `{"grounds": [{"name": "lot", "at": [LATITUDE, LONGITUDE]}]}`. The parking lot is the one there is. The point is where the lot's middle
  stands, to the whole metre of the frame there; its height is the top of the level platform under it (`platforms` in `open-rules.ron`), and it
  always lies the same way, north up in the frame. `--check-bricks` names a ground with no platform under it and a field that is not known. In the
  game such a file, and a name this game does not know, is one line in the log, and that ground is not shown. A set without a `lot` has none: G does not stop there and `--at lot` says so.
- **What is put over the bricks** are the files of `assets/overrides/`, in three parts by where they come from: `osm/` (drawn on the map),
  `open/` (read in open data) and `ours/` (our own work), each under terms of its own (`LICENCE.txt`, which begins with
  `packaging/world/v12/LICENCE-overrides.txt` and then credits each survey: a new one is added there by hand). The game reads the files as they are; there is
  no bake. It takes the models of trees, one for each of the ten kinds, and of the places' files the landmarks ("What stands in a place") the trees given one by one and the ground's colours by area ("How the ground looks in an area"), and which trees grow where ("Which trees grow where"). After a change, `cargo run --release -p m7-scene --bin m7-overrides -- list assets/overrides` writes each part's list
  again (`files.txt`: path, bytes, checksum), which a test holds to the files; `m7-overrides put assets/overrides SET` checks the folder and copies it into
  a set of format v12, in the place of the one there. Paths are in small letters, digits, `-`, `_` and `.`, and end in `.ron`, `.tsv`, `.json` or `.glb`; `--check-bricks` names any
  other file, a list that is not the files' and a model, a rule or a list of trees the game cannot read. The zip and `scripts/publish-world.sh` take the folder with the set.
  To see a change without copying: `7m --scene world --overrides assets/overrides`. In a folder on this disk (that one, or the set's own) a changed file is read again within a
  second and the chunks shown are drawn anew; one that does not read keeps what was there and is one line in the log until it changes again. That is so for the trees' models and the ground's colours: a changed landmark, a place in a places' file, a file of `osm/`, the rules for trees or a list of trees is said once in the log and read at the next start. A zip and an
  address are read once a run.
- **A kind of tree gets a model** by a file `models/KIND.glb` in `ours/` or `open/` (KIND: `round`, `umbrella-pine`, `cypress`, `scrub`, `orchard`, `reeds`, `olive`,
  `citrus`, `palm`, `broom`; `tree_models::KINDS`). Its root has the kind's name and holds two nodes, `near` and `lighter` (the mid detail), and `near` names the other in `m7_lighter`; the
  tree is 1 m tall with its foot at the origin. Its materials are `foliage_KIND`, whose colour is shaded from tree to tree as in code, and, where it has one, `trunk`, which is not shaded; a file with any other is refused. A kind whose foliage is not of one colour in every tree says its tones in `m7_tones` on `near`: red, green and blue of one after
  the other, linear, the material's own first; the game takes the one at the tree's key modulo their number, as the code does. Any other word `m7_...`, or one of these two on anything but `near`, is refused too. Every tree of that kind in the set is drawn from it. (The olive
  and scrub clumps that dress a hillside, `road_view::hill_cover`, are no trees of the set and stay in code.)
- A scene pack as one file (`m7_scene::brick_zip`): `7m --zip-bricks OUT_DIR --zip-out
  coast.zip` writes the bricks of `OUT_DIR` (or of its `v12/`) as a zip, and `M7_WORLD=coast.zip` or
  `--baked-url coast.zip` drives it as it drives the folder. The files are stored, not
  deflated (the bricks are already), under their names in that folder (`osm/...`,
  `open/...`, `metadata/...`, `overrides/...`), in the order of their names and with one fixed time, so the same
  folder gives the same bytes. The zip takes everything in the two folders (the indexes, the
  lists, the bricks, their `LICENCE.txt`) but the objects no brick list names, and `metadata/` and `overrides/` where the set has them;
  a listed brick that is missing stops it. The game reads the zip's directory, at its end,
  then each object when it is needed; a zip that is cut short, damaged, compressed or
  without bricks is refused and says which. A zip holds less than 4 GB and 65,535 files.
- `7m --scene world` drives it: the objects are read from `--baked-url` or `$M7_WORLD` (a
  folder or an address, read in its `v12/`), else `assets/world/v12/` (git ignores it);
  or, once online is chosen on the globe, the bucket's `v12/` with its cache in `scenes/world/v12/` of the user data folder
  (`world_store`, `world_view`). One area at a time is open, on its own frame (the
  index's first, by the cells' numbers: Sicily before the Busa); a globe jump to another area's place opens that one. All reads go through `world_store::read_object`, where
  the download and the cache come in.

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
- `M7_COURSE_MAP_RACE="LAT,LON;...;LAT,LON;LAT,LON,LAT,LON"` with `--course-map` opens the race editor and puts down
  a start, the splits and a finish at those points, as clicks do, and a row of cones for each four numbers; a
  `--screenshot` waits for the race's way. It takes the place of the draft kept in that home folder: use a scratch
  `M7_HOME`. A value of another form stops 7m, exit status 2.
- `M7_COURSE_MAP_THEN="STEP,..."` with it does what comes after, one step every 90 frames: `name:WORDS`, `try` and `save` (the
  keys T and Cmd-S), `finish` or `finish:MISSED` (the try finished as by a drive along the race's line, with an invented time
  and that many splits missed; the car stands past the finish), `map` (the map's key), `open:ID` (a click in the list of races). The steps go the way a player's keys do, so a picture shows each state of the
  path: `name:GIRO,try,finish` with `--frames 700` the card at the finish. `save` writes into that home folder.
- The map is the first holder of the view place (`view_place::ViewPlace`,
  `docs/architecture.md`): the ground, the picture and the render origin follow its
  camera, and the car's ground is kept for leaving. The cones of the ground read stand round
  the camera too (`Sim::stand_cones`), the route's hint cones as an accepted run has them
  (`course_run::look_at`); they are taken in again on leaving.
- Its keys are functions of the table that act in the map's own mode (`When::map`), bound
  in `assets/controls/keyboard.json` under `fixed`; `course_map` itself is a key of the
  layouts and can be changed in the drawer. The gamepad's are `gamepad::MAP_PAD`, beside the
  driving map `PAD_MAP`, and listed under it in the Controller tab. A hidden run takes no
  keys or mouse while the map is open: the scripted notes and the option are how it is
  driven there.
- The course comes from `road_course::here` (`Resolved`): nothing in the map names a
  course or a place.

### The world scene's globe

The globe over the game
(`docs/superpowers/specs/2026-12-19-world-globe-design.md`): the earth as a sphere, the
grid of the cells (S2 levels 5, 9, 11 and 13) and the tiles that exist, in one
colour where they are in the cloud and in another where they are on this machine's disk; close in, a map.

- Its key (`globe`, `Mod+KeyG`) and the touch menu open it over the car, not during a timed run
  (`globe::Ask`); `7m --globe` opens it at the start. The game holds still under it. `7m --globe
  45.885,10.842,12` puts the camera over a latitude and longitude at a height in
  kilometres (1.5 to 25,000); with `,jump` after the height the car is driven to that
  place at once. Drag turns the earth, the wheel zooms, the arrow keys and
  Page Up / Page Down do the same, Home goes to an area's start, Cmd-C / Ctrl-C copies the
  place chosen or the car's (`globe::copy_place`), Esc closes it. A click
  chooses a place and Enter drives there: the world scene becomes the scene and the car
  goes onto the nearest road within 1.5 km, in its right-hand lane (`globe_jump`). Only
  where the tile is on this disk; elsewhere the line at the bottom says why not. A
  folder of scene bricks is listed from its bricks (`globe_world::list_bricks`):
  every brick's tiles, its places and its starts; the bricks of an address show as in the
  cloud. The
  place's ground is read as soon as it is chosen (`globe_ahead`), and Enter waits for it; the
  log says how long the reading took, how long Enter waited, and how many frames of the dive
  had ground still to be drawn (none, when all is well). The
  globe then dives onto the place and the game's camera comes down behind the car, in one
  move (`globe_shot`); `M7_GLOBE_HOLD=S` stops that S seconds into the descent, for a
  picture of the moment. The line at the bottom says what is under the pointer. With `--screenshot` it is rendered offscreen like any other view.
- What exists is read in the background from one of two sources, every area of it. The
  globe starts on the one the game drives the world scene
  from (`world_fetch`: `--baked-url` or `M7_WORLD`, a folder or an http(s) address; else a
  baked world in `assets/world`; with none it says so). No host is asked for anything before
  the switch is set to online or an address is given: a reader of an address is made by
  that choice alone (or by `M7_GLOBE_SOURCE=online`, a developer's, below) (`world_fetch::side`), and every request goes out in one place
  (`Fetcher::call`), which the tests refuse and count. Its switch (Space, or a click) goes to the other
  side (`world_fetch::Side`, `side`): this machine's is the folder or zip given, else
  `assets/world`; the online one the address given, else the bucket of
  `packaging/world.txt`, with its cache in `scenes/world/v12` of the user data folder. `M7_GLOBE_SOURCE=local`
  or `online` starts it on that side, for a picture. `M7_GLOBE_AIM=1` shows the
  crosshair without a controller, for a picture too. A side is read once in a run (again
  when it could not be read whole): bricks baked while the game runs show at the next start. An open world reads from the folder it
  was opened at for as long as it is held (`world_store::open_at`, `world_fetch::fetched_at`),
  so the two sources can hold areas of the same name. A folder's tiles are all on this disk; an
  address's are fetched, or read from its cache, when they are driven to. The
  globe reads a side's index and lists, and with the headers of its level-9 cells their far ground and far maps (6 MB for the coast
  and the Busa together: `Bricks::directory`), shows every tile
  listed, in the disk's colour for a folder's or a zip's and the cloud's for an address's,
  names the places close in and rings each area's start; Home puts the camera over it. The
  start's log line says what was found. A folder without bricks lights nothing, and the
  globe says so.
- **The map** (`globe::map`; under 420 km, whole from 260): a picture for each level-9 cell in view and, from 90 km, for each brick, drawn in memory
  beside the game from the bricks' records: the far ground's heights (every 2 arc seconds, a brick's every 16 m), the lakes,
  the land cover and, as one mesh, the roads, streams, rails and houses (from 45 km; above, the far maps' main roads). A cell's square stands until
  its picture is there and goes as that comes in, over 0.3 s; it stays while the cell cannot be read (asked for again after 2, 5, 10 and then every 30 s, `world_store::retry_wait`). On the way down to a place (`globe::Shot`) nothing is asked for. The pictures are 256 to 1024 pixels wide, by the
  height; those out of view go when all take more than 128 MB, and closing the globe lets go of all: a job
  under way reads no further cell, at most ends the picture it is drawing, and what it still sends is dropped. With the map the game took some 250 MB more in all (M5 Max,
  over Arco from 60 and from 6 km: the pictures, and the records held for them). The two looks are the constants `PALE` and `DARK`; the dark one has the
  game's ground colours with the areas' (`road_view::with_area_look`). The choice is in `globe.json`; `M7_GLOBE_MAP=light`, `dark`
  or `off` sets it for a picture, and a screenshot waits for the map. **Nothing of it is written to a file**, not to the cache either: a picture joins the
  map's data and the heights', whose licences the two folders keep apart.
- The earth's land and water are compiled in from `crates/m7-scene/globe/earth.m7globe`
  (1.5 MB), made from Natural Earth's 1:50 million land and lakes (public domain):
  `tools/fetch-data.sh globe` fetches the two files into `data/natural-earth/`, and
  `cargo run --release -p m7-scene --example globe_pack` writes the file again and prints
  what it read and made. The same inputs give the same bytes.
- Nothing of it is made, and nothing read, before it is first opened; the browser's build
  leaves it out.
  They must be equal (`s2frame::tests::same_numbers_everywhere` holds the native one).
- `tools/s2-reference/main.go` made the S2 tests' reference values
  (`crates/m7-cells/tests/data/s2_reference.txt`) with Google's S2 library for Go.
- Fetching and publishing ([world-publishing.md](world-publishing.md)): `Fetcher::get`
  gives an object by its name under the scene bricks' folder (`v12/`), from
  `--baked-url` or `$M7_WORLD` (a folder or an `http(s)://` address), or, chosen on the globe, from the bucket
  named in `packaging/world.txt`; downloads are checked and cached in `scenes/world/v12/`
  in the user data folder. `cargo test
  --release -p m7-app world_fetch` runs it against a local server;
  `M7_WORLD_BAKED=OUT_DIR cargo test --release -p m7-app world_fetch::tests::a_baked_world
  -- --ignored --nocapture` fetches every object of a baked folder through it.
  `7m --check-bricks DIR` checks that a folder of scene bricks is whole.
  `scripts/publish-world.sh [--dry-run [--public]] DIR` publishes the two folders of
  format v12 into the bucket's `v12/` and touches nothing beside it (DIR is the whole set to be online; `--dry-run --public` says what would go up
  without any credentials). The bucket is
  Cloudflare R2, `rattonero-gt`; its public access and CORS are set in Cloudflare's
  dashboard. The objects the bucket lacks are uploaded and read back through the public
  address, then the licences, the lists and the two indexes last (also when only their
  Cache-Control in the bucket is wrong), read back through the S3 endpoint, since the public
  address may serve an older copy of a fixed name; with the R2 keys
  (`R2_*` or `S3_ACCESS_KEY_ID` / `S3_SECRET_ACCESS_KEY`) from the environment or from a
  keys file on the uploading machine (`M7_WORLD_KEYS`, mode 600, never in git);
  `tools/test-publish-world.sh` (needs the built `7m`) runs the script against a local
  stand-in for the S3 API (`tools/s3-stand-in.py`).

#### A car's folder

A car is a folder, `assets/cars/<key>/`: `car.ron`, what it is and how it drives; `<key>.glb`, how it
looks; and `setups/`, if it has built-in setups. The folder's name is the car's key: small letters, digits
and `-`. The game reads the
folders at every start (`car_files`) and its car list is what it finds: no car is named in the code that
runs them. It looks for `cars` in the working folder, beside or above the program, or in the package, and
then in the player's own folder of cars (`cars` in the user data folder). A folder there under a new key is
one more car. Under the key of one of the game's cars it stands in that car's place, and what it lacks
(the model, the setups) is taken from the game's. In a browser the page fetches the folders that
`cars/index.txt` names (`web/build.sh` writes it).

A changed figure drives at the next start, without a build. A car with a fault is left out and the others
drive; the terminal has the file, the line and the fault. With no car left the game stops. The self-test
fails when one of the game's own cars (those listed in `packaging/models.txt`) is missing or left out. A game
started from its icon does not show that line.

    7m: cars/piera/car.ron, line 300: front suspension: clamp_node "LX" is no node of the chassis

A wrong file in the player's folder leaves that car out: the game's own does not stand in for it. So does one that is too
large: `car.ron` and a setup up to 1 MB, the model up to 16 MB, the chassis up to 100 nodes.

`car.ron` is RON with two parts. A field with a usual value may be left out, and a field the game does not
know is a fault.

- `physics:` (`m7_physics::car_file::CarFile`): chassis, suspension, springs, tyre sets, engines, gearbox,
  brakes, aero, steering, each figure with its basis in a comment. The order of nodes, members and
  masses is the order they are added up in, so moving one changes a car's last digits. Tests take a car
  with `CarFile::of_the_repository(key)`.
  What a car has beyond the usual is said there too: a steered live axle is the front `suspension:
  SteeredLeafAxle(axle: (..), knuckles: (..))`, whose `axle` has a `LeafAxle`'s fields (the fixed eye may be
  ahead of the axle or behind it) and whose `knuckles` may have a stop (`stop_deg`, the lock; `rack_travel` is then the way to
  it and the margin the axle's movement needs, for the steering input past the stop does nothing); a low range is `low_range: (ratio: .., efficiency: ..)` in the `transfer`; full-time
  drive of both axles is a `centre: (..)` in the `drive`, in place of a `transfer`: a centre differential's `driven_share` and
  `final_drive`, the other axle's `drive`, and a `viscous` coupling if it has one (`docs/superpowers/specs/2026-12-29-grintosa-design.md`); a
  torque-sensing differential is `diff: TorqueSensing(bias: .., bias_coast: ..)`; power
  assistance is `assist: (max: .., full_at: ..)` in the `steering`. `crates/m7-physics/tests/data/steered-axle.ron`
  has all three. An anti-roll bar on a De Dion axle or on semi-trailing arms is the axle's `anti_roll_bar:` with
  `bar_nodes: (mounts, second)` in `DeDion(..)` or `SemiTrailing(..)`: two pairs of the chassis' nodes, named without their side, that take its reaction, the bar's mounts and a pair off
  their line. A bar without them is a fault.
  A valve in the rear brake line is `rear_valve: (line: .., cut_in: .., share: .., cut_in_per_travel: ..)` in `brakes`: the pressure at
  full pedal, the pressure at which it cuts in, what it lets on of the rise beyond (0 a limiter, 1 no valve), and, for one that feels
  the load, how the cut-in rises with the rear wheels' travel. Pressures in Pa; `rear_max` is then the torque without the valve.
  A share above 1 is a fault, and so is a fixed cut-in the line's pressure never passes.
  An engine with `turbo: (..)` has a turbocharger (`m7_physics::turbo::Turbo`); its `wot` is then the torque at the pressure the
  wastegate holds. The fields, their units and where to find each: `docs/superpowers/specs/2026-12-29-soffione-design.md`,
  "The turbocharger".
- `game:` (`cars::game::Game`): the rest.

| In `game:` | What it says |
| --- | --- |
| `label`, `order` | its name, and its place among the cars (O, the drawer) |
| `engine_labels` | its engines' names for the player, by the engine's `id` |
| `top_speed_kmh` | the car's top speed, the published figure or, where there is none for the car as it comes, the one its physics test measures: the gamepad's page counts speeds in % of it. A car without it, one of a player's own, takes the end of its speedometer |
| `camera`, `speedometer`, `voice` | where the cameras sit, the dial's top and step (where no gap would stay between the numbers the HUD takes the next round step that leaves one: 40 for 240 by 20), the engine's sound. In `voice`, `turbo: (whistle: 0.08, rush: 0.25, back: 0.15, gate: 0.4, soft: 0.5)`, or some of them, is for a turbocharger heard differently from the usual strengths, which these are |
| `own_colours` | its own paints, `[("coral_red", (0.76, 0.22, 0.17)), ...]`: a name in small letters, digits and `_`, and red, green and blue from 0 to 1 as a colour picker shows them. Up to 16, in the order they are chosen in. They take the palette's place for its `Paint` option, its flag, `--show-vehicle` and its parked self. Without them the palette's sixteen serve, or the first `colours` of them |
| `parked` | its parked self, if it is parked: size, wheels, how often at the roadside and in the lot, in which colours, which stands there instead where it does not fit, its triangles |
| `standing` | only for a vehicle that is only parked: its mass, how much of it lies on the front axle, the height of its middle of mass, its yaw inertia, its handbrake and its tyre, for when it is hit. A car with `physics` has them there and is refused with this block |
| `model` | the nodes its model must have |
| `earlier_keys` | the keys it had in earlier versions: what the game saved under them (`car.json`, best times, race records, ghosts, setups, recordings) is read as its own, and `--car` refuses them. A copy in the player's own cars has none of it. An option has the same for its key in `car.json`, `saved_earlier` |
| `setups` | its built-in setups: the file name in `setups/` and what each is for (`--help` and the tuning server say it) |
| `rows`, `hidden_rows`, `ranges` | drawer rows it adds (each names a law: `TyrePressure`, `CoilRate`, `TorsionRate`, `BeamBar`), common ones it lacks, other ranges |
| `options` | what the driver chooses about the car: what it does (`ShiftAssist`, `Tyres`, `Engine`, `Paint`, `Roof`), its row, its flag with its `--help` lines, its key in `car.json` |
| `self_test` | which of the general drives of `cars/selftest.rs` it does and what it is held to |

Where an option lives decides how it behaves (`options::Holder`): a setting is saved when chosen, a part
the car keeps (`kept`) is fitted whenever the car is chosen and saved when it changes, any other part is
the setup's. Cars may share a command-line flag: it goes to the driven car if it has one, otherwise to
the first car that does. It has one form for all: a player's car that gives it a value where a car before
it has none, or none where that has one, is left out. They may share a key in `car.json` too: a copied folder shares its saved choices
with the car it was copied from until its `saved` keys are changed.

A vehicle that is only parked is a folder too: `car.ron` with `game:` alone, its `label` and `parked`, and its model
with body, glass and wheels. `car` in `parked` names the car it is when driven, where that has another folder (the van
`bus` is the minibus). A new folder in the player's own cars whose file has a `parked` block is parked as well, by its shares.

A copy says of itself what the car it was copied from says, so the setups and recordings that name no car
(`files_without_a_car`) stay the game's own car's.

No car is named in the code: `crates/m7-app/tests/no_car_names.rs` reads the folders' names and labels and the code of the
game, the physics, the tuning server and the web page, and fails on one it finds outside comments and tests.

The simulation and the bricks in memory name nothing that draws, shows or listens, nor the engine, but for what
`crates/m7-app/tests/module_directions.ron` lists. `cargo test --release -p m7-app --test module_directions` holds it
and says what to do when it fails. A module that is new in the simulation gets a line under `below` in that file.

To try a car without a build, copy a folder under a new key into the player's folder of cars, change its
`label` and `order`, and start `7m --car <key>`. Its model may keep the root name of the car it was copied
from.

Command-line options of `7m`. `7m --help` lists every one of them, by group, one block
each: its argument, what it does, the values it takes (the cars, the scenes, each scene's
`--at` names, the setups of each car, the drawer's tabs, ...), its default and an example.
It is written from the same list, `cli::all()` in `crates/m7-app/src/cli.rs`, that
checks the command line, so it cannot fall behind: the game's own options are the table
`cli::OPTIONS`, where a new option goes with its check and example, and the cars' option
flags are read from the cars' files; a test fails for any `"--name"` the code reads
that is not in the list. Options are written in full with the value after a space
(`--car piera`).

A run of the game ends with the exit status of what ended it: 0, or 1 for a picture that
was not captured or lacked ground (`--screenshot`, `--shots`: the ground round the car is waited for 600 s by the clock, and
the log names a picture whose ground came later or could not be read) or a scripted note of the course map not kept,
or 2 for `--bench` over its budget. `cargo test --release -p m7-app --test shots_pictures -- --ignored` takes a
picture both ways on `low` and on `high` and compares them (it needs a graphics card). `--selftest` and the other tools that open no window
end by themselves: 0 when they pass, 1 when they do not.

A wrong command line stops 7m before anything opens, with one line on standard error
naming the problem and the valid choices, and exit status 2: an unknown option (with the
nearest name, `did you mean --car?`), a missing value, a value that is not one of the
option's names or not a number of the right form, an option given twice, a sub-option
without its option (`--raw` without `--replay`), `--opt=value`, and a word that is not an
option. Checks that need the world are made when it is built and fail the same way: a
world without bricks, an `--at` name the scene does not know, a
`--setup` the car does not have. In the browser the message goes to the page's loading
line and the game does not start; that includes `?setup=NAME` for a setup saved in
another browser (each browser keeps its own). A `-psn_...` argument, which
macOS may add when Finder opens the app, is ignored.

| Option | Effect |
| --- | --- |
| `--control` | open the live-tuning control channel on `127.0.0.1:47777` (closed by default): the MCP channel and the tuning page |
| `--control-lan` | the same, and the tuning page also for phones and tablets on the network (listens on every interface; the MCP channel still answers this computer only) |
| `--control-key KEY` | the same, with this key for the tuning page instead of a new random one each run (10 to 64 of `a-z`, `0-9`, `-`) |
| `--control-port N` | the same on port N |
| `--qr-card` | show the tuning page's QR code card in a `--screenshot`, `--shots` or bench run too (with one of the options above; it is on at a normal start and off in tool runs, as the help card is) |
| `--try-card FILE`, `--try "line; line"` | show a "Try this" card over the game at a normal start, for whoever opens the game for someone else. The file's first line is the card's subtitle, then up to 8 lines (what to look at, which keys); `--try` gives lines after a semicolon each, added after the file's. The card sits in the bottom right corner, just above the clock and inclinometer, 300 px wide with its text wrapped, clear of the road and of the tuning page's card at the top left (`try_card::Place`, from the HUD's own measures; on the touch layer it stays at the top centre). Keep the lines short: a subtitle and eight one-row lines (about 36 characters each) make it 234 px high, which fits under the minimap from a window about 840 px high; longer lines wrap, and a taller card or a lower window reaches up over the minimap. A click on the card, Enter or Esc closes it (Esc does not quit the game while it shows). It is the QR card's frame (`qr::card_frame`), drawn by `try_card`; not in `--screenshot`, `--shots` or bench runs unless `--try-card-shot` is given, not in the browser |
| `--no-ffb` | no force feedback (no access to the wheel's HID device); it is off by itself in picture and bench runs and in every run that [reads no controller](#runs-that-read-no-controller) |
| `--ffb-test [--invert]` | pull the wheel left, then right (1 s each at 20 %; a free rim turns some 40 degrees each way), print every report and whether it was written, and exit |
| `--ffb-helper-test` | hold the wheel open, send it nothing, and let the helper process open it too and leave it clean, as after a crash; each says what it could do. Shows whether two processes can have the wheel at once on this system |
| `--wheel-helper` | not to be given by hand: the game starts itself with it as the helper process that leaves the wheel clean after a crash ([below](#a-wheel-that-comes-and-goes)) |
| `--ffb-record FILE` | while driving, write the force feedback's input per frame to a torque trace, overwriting the file if it exists (works without a wheel and with `--no-ffb`; see [Force-feedback traces](#force-feedback-traces)) |
| `--ffb-trace FILE [--ffb-strength X] [--ffb-real]` | replay a torque trace through the force-feedback path into a fake G29 and exit; with `--ffb-real` into the wheel, a 2 ms sleep a step |
| `--pad-debug` | log controller connections, what each device is bound to, raw axis changes and buttons; with it a picture or bench run reads the controllers too, unless its window is hidden |
| `--demo-wheel` | add a simulated bound wheel (layout checks without hardware) |
| `--telemetry`, `--telemetry-window 10\|30\|60` | open the telemetry panel, set its span |
| `--size WxH` | window size (default 1600x900); a window, also where full screen was the last choice |
| `--full-screen on\|off` | the game over the whole screen or in a window, this run (with `--bench` too; not for pictures) |
| `--resolution auto\|720\|1080\|1440\|1800\|2160\|full` | how large the scene is drawn at most, this run, in lines of a 16:9 picture (`auto`: the quality level's `picture.pixels`); `full` for a picture above 3200x1800 drawn pixel for pixel |
| `--views N` | split the window into 1 to 4 views (default 1), all of the driven car, each with its own camera, HUD and minimap: two one above the other, three and four a quarter each. The first starts in `--camera`'s mode, each next one a mode on; the keys act on the first, the mouse on the one under it. The pixel cap is shared by all, and each draws its own picture and shadows: the frame rate falls with each view |
| `--touch` | the iPad's touch controls, menu and help picture on a computer (on iOS always on); with `--screenshot` the picture is drawn at 2 pixels a point, as on the iPad (`--size 2360x1640` is the iPad Air 11-inch's screen) |
| `--touch-menu` | with `--touch`: the touch menu opened 30 frames before the screenshot, for pictures |
| `--time HH:MM` or `--time YYYY-MM-DDTHH:MM` | the sky's time for this run, Italian time (not saved; default: the clock plus the drawer's shift, tool runs the clock); a screenshot's `.txt` records it, as it does the lamps, and puts both in its `command:` line |
| `--lights off\|low\|high` | the car's lamps at the start (default: off; see [the guide](manual.md#lights)) |
| `--signal left\|right` | the car's turn signal on at the start |
| `--quality low\|medium\|high\|auto` | graphics quality for this run (see [the guide](manual.md#graphics-quality-and-frame-rate)) |
| `--reverse-view turn\|overhead\|off` | what the chase camera does while reversing, this run (`off` also keeps the cockpit's driver looking ahead) (see [the guide](manual.md#reverse-view)); tool runs such as `--screenshot`: turn |
| `--bench [S]` | frame-rate measurement, then exit (at the clock's hour: give `--time 12:00` to compare two runs, since a night draws more, on `low` above all); with `--bench-speed KMH`, `--bench-road NAME` (autodrive follows the road of that name, or the one road whose name holds it, instead of the main road: a bench in a town, started on the street with `--at`), `--bench-off LIST`, `--bench-stress`, `--bench-load MS`, `--bench-load-for S`, `--bench-gov-up S`, `--bench-switch S:PRESET,...`, `--bench-label T`, `--bench-out FILE`, `--bench-trace FILE`, `--bench-vsync`, `--bench-winit-default` |
| `--car KEY` | drive this car this run, by the name of its folder in `assets/cars/` (`7m --help` lists them; default: the car last chosen in the game; tool runs such as `--screenshot` and `--bench`: la Scheggia) |
| `--scene lot\|world` | start in the parking lot (default) or in the world scene, from this machine's bricks (`--baked-url`, `M7_WORLD`, `assets/world/v12`) |
| `--watch-challenges` | read your copy of the list of challenges and every challenge's file in the data folder's `challenges/` again whenever one changes: the boxes, flags, boards and courses stand where the files now put them, and a race's file saved there is a new race. A run under way is left as it is until it is over. A lot file that moves a cone is refused, and its `--at` points are taken at the next launch. Not in the browser (see [The races' files](#the-races-files)) |
| `--at STATION\|TOWN` | in the world: start at a town (name prefix, e.g. `--at Finale`), right-hand lane; at a station of a route (m) only where the bricks list the route's stations, which today's do not; `--at NAME` also takes a scene's named start points (`Layout::starts`) |
| `--at offroad\|PIECE` | in the lot: start in the off-road training area outside the west gate, or 4 m before one of its pieces, facing in (`asphalt`, `gravel`, `loam`, `wet-sand`, `dry-sand`, `clay`, `mud-pit`, `deep-mud`, `ramp-10` ... `ramp-50`, `sand-10` ... `sand-30`, `loam-10` ... `loam-30`, `camber-15`, `camber-25`, `twister`, `ruts`, `step-15`, `step-25`, `ditch`, `crest-20`, `crest-40`) |
| `--at circuit\|circuit-STATION` | in the lot: start 15 m before the Scrub Loop's start line (outside the east gate), or a little before one of its stations, facing the way round (`ford`, `esses`, `bowl`, `whoops`, `hairpin`, `climb`, `hilltop`, `ruts`, `knoll`, `last`) |
| `--at yard\|yard-CHALLENGE` | in the lot: start in the Test Yard's start box (outside the south gate), or just before one of its challenges (`slalom`, `wet-pad`, `drift-gate`, `gates`, `stop-box`, `turn`, `eight`, `hill-start`, `park`) |
| `--at RACE` | in the world scene, where its bricks hold the race: in the middle of its start box, facing the start line; a race's id or its start's name (`coast` or `lampare`, `tusa-milianni` or `"via nazionale"`) |
| `--driver NAME` | the driver's name for this run: the coast road's records go under it, and "Who's driving?" offers it (cut to the prompt's 12 characters) in the yard and on the loop. Not saved by itself; confirming the prompt saves the answer in `driver.json`, as the records pane does |
| `--road-roughness K` | scale the road surface roughness on a road scene (0 = glass smooth, 1 = as baked, the default) |
| `--setup NAME` | load a setup at start (a saved one, or the built-in `road` or `drift`) |
| `--drawer <tab>` | open the setup drawer on a tab (`tyres_front`, ..., `setups`, `controller`, `keyboard`), or on a group of figures in one, unfolded and in view (`keyboard_feel`, `controller_feel`, `wheel_feel`, `aids`); `records` opens the records pane (a picture run reads the saved records, best times, driver's name and ghost choice, and never writes them) |
| `--selftest` | headless physics, input and contact checks; prints `SELFTEST PASSED` |
| `--replay [file.csv] [--raw]` | headless open-loop replay of a recorded drive (`--raw`: aids off), in the scene it was recorded in, from the first row's place, car and speed; `telemetry.csv` or a note's `shot-....csv` |
| `--headless [S]` | the car drives itself for S seconds of the game's time (default 60) with no window, no picture and no controller, as fast as the machine goes: for "does the car get through, does it stay on the road, is ground missing". Prints a line every 10 s, how long the car stood, then what `--where` prints. It exits 1 when the drive was cut short (ground that cannot be read, no road of that name, a physics fault); a car that got stuck or reached the end of its road shows in the lines and in the time it stood. With `--car` and its options, `--setup`, `--scene`, `--at`, `--bench-road NAME`, `--bench-speed KMH`, `--autodrive-reverse`, and `--log FILE`, which writes the recording for `--where` and `--replay`. It waits for the ground 1.5 km round the car, so it finds the same road however fast it goes |
| `--where [file.csv]` | where a recorded drive left the asphalt or hit something (see [the guide](manual.md#telemetry-and-replay)) |
| `--baked-url URL` | where the world scene's bricks are read from: an http(s) address, a folder or a zip of scene bricks (`--zip-bricks`); a bucket's address or a folder holding `v12/` is read in its `v12/`, an address ending in `/v12` or a folder holding `osm/` and `open/` as given; older versions are refused; wins over `M7_WORLD` (read the same way); an address is the choice of online, made at the start |
| `--zip-bricks DIR --zip-out FILE` | the scene bricks in DIR as one zip, a scene pack as one file, read by `--baked-url` and `M7_WORLD` as the folder is |
| `--check-bricks DIR` | a folder of scene bricks is whole: its index, lists, objects, places, the licences as this version writes them (with what a baker adds for a source of its own), and no file of another format among them; of the two folders `osm/` and `open/` also the cells that one has and the other has not, which is no fault, and `metadata/` where the folder has it: its licence, each file right and of a cell with bricks. Any other folder is a fault |
| `--globe [LAT,LON,KM[,jump]]` | start with the world scene's globe open over the game (see [The world scene's globe](#the-world-scenes-globe)) |
| `--export-car NAME OUT.glb` | write the own file of a car or of a vehicle that is only parked, as the game has it, byte for byte, for Blender (see [Car models as GLB files](#car-models-as-glb-files)), cabin and driver's view included (a car's option flag, such as `--paint`, is refused); no window |
| `--models DIR` | try car models of one's own: `DIR/cars/CAR.glb` and `DIR/parked/KIND.glb`, where there are some, take the place of the game's own files (see [Car models as GLB files](#car-models-as-glb-files)), and so do the figures of `DIR/people/` (see [Figures](#figures)); the rest are the game's; desktop only |
| `--overrides DIR` | read DIR as the scene bricks' folder `overrides/`, in the place of the set's own; a file that changes is read again within a second; a folder that is not there, or has none of `osm/`, `open/`, `ours/`, stops the run; desktop only |
| `--export-models DIR` | write them all: `DIR/cars/NAME.glb`, and `DIR/parked/KIND.glb` for what is only parked; no window |
| `--screenshot out.png` | render, save a PNG and exit; with `--frames N`, `--autodrive`, `--autodrive-reverse` (the car selects reverse and backs straight up at about 1.5 m/s: pictures of the reverse view), `--camera chase\|cockpit\|orbit\|top\|high`, `--top-height M`, `--body solid\|translucent\|frame`, `--rewind S`, `--help-overlay`, `--orbit YAW,PITCH,DIST`, `--show-vehicle KIND[,COLOUR[,body]]`, `--eye EX,EY,EZ,TX,TY,TZ[,FOV]` (a camera fixed to the car: eye and target in the chassis frame, metres, X forward, Y up, Z right; vertical field of view in degrees). The picture has its latitude, longitude and heading written at the bottom edge ([the guide](manual.md#screenshots-and-notes)); with `--show-vehicle` it has none. On the real roads the car stands still until the ground round it is drawn, also when a drive (`--autodrive`) comes to ground not drawn yet |
| `--keys FRAME:FUNCTION,...` | press functions in given frames of the run, counted from its first, as their keys would (names as in the keyboard file: `next_scene`, `back_to_start`, `camera`, ...; one-shot functions only, a held one such as the throttle does nothing): a picture run that goes somewhere first, such as G to the next place, `--scene world --baked-url DIR --keys 300:next_scene --frames 1200` |
| `--livery NAME\|N`, `--tyres slick\|road`, `--engine 1.6c\|1.6f` | la Peperina's livery (a palette colour by name, `sea-blue`, or number), tyres and engine, this run (tool runs: livery red, slicks, cup engine unless given) |
| `--paint NAME`, `--no-shift-assist`, `--sunroof open\|closed` | la Piera's paint (`pastel-blue`, `ivory`, `red`, ...), its gearbox by hand and its fabric roof, this run (tool runs such as `--screenshot`: red, assisted, closed unless given). With `--car paciosa`, `--paint` is la Paciosa's instead: any palette colour by name (`mustard`, `bronze`, `dark-green`, ...; tool runs: mustard), every second one with a black vinyl roof. With `--car berta` it is the minibus's: one of the six period colours (`pastel-blue`, `ivory`, `red`, `mint`, `yellow`, `sea-blue`; tool runs: sea blue) for the lower body, and with `--car gipippa` la Gipippa's: any palette colour (tool runs: orange). La Lepre, la Scatoletta, la Zeppa and la Codamozza have colours of their own (`own_colours` in their files; tool runs: the first). With each of these four `--tyres` and `--engine` are the car's too (`7m --help` has the names). A colour the run's car does not have stops the run with that car's list |
| `--results-demo WHICH` | with `--screenshot`: the run's results staged for a picture, without driving a run. `yard`, `yard-clean`, `yard-record`, `yard-no-time`: the Test Yard's finish card (with penalties and off the best, a clean new best, a new record, a challenge missed whole); `yard-running`: a yard run under way with two pop-ups; `loop`: the Scrub Loop's sixth lap just begun, with the fifth's lap card beside the readout, the lap list and the pop-up of the fifth's reset; `summary`: a visit's summary; `prompt`: "Who's driving?"; `quit`: the quit card ("Quit 7m?") that Esc opens with nothing else open. Invented times, made into cards by the run's own code; nothing is saved. Start in the place (`--at yard-park`, `--at circuit`) |
| `--shots FILE` | many screenshots in one run: one line per picture, `OUT AT CAMERA [YAW,PITCH,DIST]` or `OUT AT look EX,EY,EZ,TX,TY,TZ`; the 3D view as `--screenshot` draws it on every quality, without the HUD's dials and minimap (a timed run's readout and the SETUP tab are on it). The latitude and longitude written in it are the camera's own for `look`, `orbit`, `left` and `right`, the car's for the others. The car stands still until the ground is drawn and the sky's light meter is at rest, and 1/60 s goes by from one of the `--frames` to the next, so two runs of one list show the same (with `--time`: without it the sun goes on; tiles still to be read farther off than the ground the car waits for are not waited for). A car just put down needs some tenths of a second to come to rest on its springs, so give it 60 frames or more. The frame rate such a run logs is no measurement: take that with `--screenshot` |
| `--no-control` | accepted for old scripts; the control channel is closed anyway unless asked for |
| `--version` / `-V`, `--help` / `-h` | |

The help card's picture (`docs/img/help.png`) is `7m --size 1600x900 --help-overlay
--screenshot help.png`, with scene bricks on the machine or given (`--baked-url DIR`): its credits are theirs. The card's layout is a function, `help::layout` (the context's
fonts, the window's size, the key map, the credits), so its fit is tested without a window at
1280x720, 1600x900 and 1920x1080: `cargo test --release -p m7-app -- help::` (with
`--nocapture` it prints the card's size, type step and wrapped rows at each). On a Linux
machine with no display the pictures render under `xvfb-run` with the software Vulkan
driver (`mesa-vulkan-drivers`, and `libxkbcommon-x11-0` for the X11 window), at about
4 frames a second: two minutes a picture.

Environment: `M7_ARM_AT=S` (for pictures: from `S` seconds of sim time on, a run standing
ready in its start box is started under no name, so its cones come out; without it a picture of the Test Yard shows no challenge cones, as in the game before a start), `M7_HOME` (user files), `M7_MODELS=DIR` (as `--models DIR`, which wins over it), `M7_OVERRIDES=DIR` (as `--overrides DIR`, which wins over it), `M7_KEEP_GHOST` (for pictures of a ghost: `cargo test --profile quick -p m7-app a_loop_lap_is_a_ghost -- --nocapture` prints the path of the Scrub Loop lap it saves, to be put into `$M7_HOME/ghosts/`), `M7_TRACE` (verbose `--replay` / `--selftest`
output), `M7_AUTO_PICK=low|medium|high` (what `auto` quality picks for this machine, to
see another machine's first choice; the governor still steps from there), `M7_QUALITY=FILE`
(the quality levels' settings from this file instead of the built-in one, below),
`M7_LAMPS=FILE` (the same for the cars' lamps).

### Runs that read no controller

A run for a picture or a measurement goes the same whatever is plugged in, or in somebody's
hands. So a run whose window is hidden (`M7_SNAPSHOT_AT_FRAME` set) reads no gamepad, wheel or
pedals and opens no wheel's force feedback, whatever the game's other options; nor does a run with
`--screenshot`, `--shots` or `--bench`, in a window that shows, nor one with `--headless`. The log says once that they are ignored,
and why. `devices.rs` decides it, and is the one place where controllers come into the game. The
options that have to do with a device:

- `--pad-debug` is for looking at what a device sends: with it a picture or bench run in a window
  that shows reads the controllers, still without force feedback. A hidden run does not.
- `--demo-wheel` needs no device: its simulated wheel is there in every run.
- `--ffb-record FILE` records in every run. Without a controller the car it records is driven by
  `--autodrive`, or by the keyboard in a window that shows.
- `--ffb-test` and `--ffb-trace FILE --ffb-real` are for the wheel itself, and end before there is
  a window: they open it as ever.
- `--control` alone, and `--autodrive`, are normal starts: the controllers are read. A run over the
  control channel that is to have none is a hidden one.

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
| | `shadows` | the sun's shadows, under each of the two skies: cascades, map size, where the first cascade ends, how far they reach (`reach`, and `moon_reach` once the moon has the sun's place) |
| | `casts` (in each sky's `shadows`) | what casts them, by kind: `true`, `false`, or within so many metres of the camera |
| `reach` | `loaded`, `dropped` | how far round a car the scene is loaded, and beyond which it is dropped |
| | `near` | how far from the car a view follows the near detail reaches, the mid one beyond; `null`: near everywhere |
| | `trees`, `buildings`, ... | how far from the camera each kind is drawn; `town`: with the town work's look |
| (the level itself) | `lot` | the practice lot's detail, `near` or `mid` |

For example, `"casts": { "trees": 60, ... }` under `high`'s `real` shadows lets only the
trees within 60 m of the camera cast. The distance is to the piece of the scene they stand in: 64 m
square near the car on a level with a `near`, 256 m on the others, where trees farther off in
the camera's own piece still cast.

### The cars' lamps

Each car's model file says where its lamps are, where they point and how they shine: places
without faces, `light_head`, `light_rear`, `light_turn_front` and `light_turn_rear`, on the car's
left or in its middle (the game sets the right one opposite; `light_head_2` is a second pair).
A lamp stands at its glass, a piece of the body in the material `lamp`, `red` or `amber`, and
lights along its node's own forwards. A car without `amber` glass at the tail signals with the `red`
lamps there: they flash in the tail lamps' colour, unless the file gives `m7_turn` a `colour`, and
the stop lamp of that side waits meanwhile. `say_lamps` in `models/shared/game.py` writes them, and a
new car brings its lights with its file.

A headlamp's light is a file of [`assets/beams/`](../assets/beams), which the car's file names:
candela by angle, for the low and the high beam, on angles of the file's own. With `--models DIR`,
`DIR/beams/NAME.json` is read beside the game's.

| Beam | What it is | Cars |
| --- | --- | --- |
| `halogen-1985` | low beam measured: the median of 37 European headlamps of the early and middle 1980s; high beam derived from `halogen-2000` | la Scheggia, la Paciosa, la Zeppa, il Soffione, la Visiera, la Tozza, la Cassapanca, la Grintosa (assumed) |
| `halogen-2000` | measured: the median of the headlamps of Europe's 20 best-selling cars of 2000 | la Peperina; the game's own beam, for a car that names none |
| `tungsten-1960` | derived from `halogen-2000` by the approval rules' limits for the two kinds of lamp; no measurement was found | la Piera, la Berta, la Briciola (assumed) |
| `tungsten-1985` | derived from `halogen-1985` the same way | il Camoscio; la Gipippa, la Lepre, la Scatoletta, la Codamozza (assumed) |

Each file says in words where its figures come from and what is assumed.

[`assets/lamps.json`](../assets/lamps.json), built into the game, has the rest; `M7_LAMPS=FILE`
tries another file. A mistake in it is named with its line and field, one in a car's file with
its node and field. Angles are in degrees, strengths in candela, reaches in metres, colours linear.

| Under | Says |
| --- | --- |
| `car` | what a car is taken to say where its file says nothing: the same names, the same fields |
| `reach` | how far the game follows the `low` and the `high` beam |
| `eye` | how many times stronger than it is the high beam is drawn at night (an assumption, not the lamp's) |
| `glow` | the lit faces' colours, as drawn |
| `brake` | the brake pedal's travel that lights the stop lamps |
| `stalk` | the steering wheel's turn that sets the turn signal's self-cancelling and lets it go |

A lamp's custom properties:

| Property | On | Says |
| --- | --- | --- |
| `m7_low`, `m7_high` | `light_head` | `beam`, the file's name, and `strength`, how many times stronger than it the lamp is |
| `m7_tail`, `m7_stop` | `light_rear` | `cd`, the peak; `colour`; `cones`, each with its `share` of the peak, `reach`, the half `angles` (full inside the first, dark outside the second), `dip` and outward `splay` from where the lamp points, and whether it casts `shadows` |
| `m7_turn` | `light_turn_front`, `light_turn_rear` | the same |
| `m7_flash` | `light_turn_front` | flashes `per_minute` and the `lit` share, for all the car's turn signals |
| `m7_supply` | `light_head` | what feeds all the car's lamps, so that their light follows the engine: the generator and its regulator, the battery, the wires, the ignition coil and, in `crank`, what makes the engine's speed swing within a turn. Every figure is to be there; only `crank` may be left out, and in it `look`, how many times its calculated size the beat is shown, set by eye (`say_supply` in `models/shared/game.py` names them with their units); a car without it has lamps that are always the same. La Piera has it |

Where the figures come from: the red and amber lamps' candela and the flashes are inside the UN
rules' limits (`say_lamps` names them). Estimates of ours, from no source: the red and amber
lamps' cones (share, angles, dip, reach), their colours, the lit faces' colours, the brake pedal's
travel, the stalk's angles, and how far the game follows a headlamp's beam. `eye` says its own.

`cargo test --release -p m7-app a_lamp_gives_what_its_table_says -- --ignored` runs the beams' shader lines
on the graphics card and compares them with the tables.

The game sorts the lights into the camera's clusters on the processor, on every system
(`sort_lights_on_the_processor`): the engine's way on the graphics card sizes its lists by a
number read back from the card, without a limit, and one wrong number ends the game.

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
| `list_tunables` | setup parameters with value, default, unit, range, description; after them the driver's figures: `keyboard.steer.turn_in_speed` and so on (group `keyboard_feel`), `controller.steering.curve` (`controller_feel`), `wheel.handbrake.pull_speed` (`wheel_feel`), `aids.traction.throttle_cut_speed` (`aids`), each with the name of its part of the group (`part`: "Steering", "Traction aid (throttle key)") |
| `set_tunables` | change several values at once (validated, all or nothing), the car's and the driver's; two figures that stay in order can move together |
| `reset_setup` | back to the default setup (keeps the engine unless told, and leaves the driver's figures alone) |
| `set_engine` | la Scheggia's `"2.0"` or `"1.6"`; la Peperina's `"1.6c"` or `"1.6f"`; la Lepre's `"1.3"`, `"1.1"` or `"1.3s"`, la Scatoletta's `"0.9"` or `"0.85"`, la Zeppa's `"3.0"` or `"2.5"`, la Codamozza's `"1.1"` or `"1.0"`, il Soffione's `"220"` or `"250"`, la Visiera's `"190"` or `"240"`, la Tozza's `"160"` or `"185"`, la Briciola's `"1275"`, `"1071"` or `"970"`, la Cassapanca's `"2.3"` or `"2.3hc"`, la Grintosa's `"210"`, `"215"` or `"185"` (the other cars have one engine each: la Paciosa's is `"2.3v6"`, the minibus's `"1.5"`) |
| `set_tyres` | la Piera's set of tyres: `"radial"` or `"cross-ply"`; la Peperina's `"slick"` or `"road"`; la Lepre's `"145"` or `"165"`; la Scatoletta's `"135"` or `"145"`; la Zeppa's `"60"` or `"55"`; la Codamozza's `"135"` or `"155"`; il Soffione's `"55"` or `"50"`; la Visiera's `"70"` or `"50"`; la Tozza's `"road"` or `"semi"`, la Briciola's `"145"` or `"165"`; la Cassapanca's `"185"` or `"70"`; la Grintosa's `"50"`, `"45"` or `"55"` |
| `set_transfer` | the 4x4 lever: `place` is `"2wd"`, `"4wd"` or, with a low range, `"4wd_low"` (`true` and `false` are 4wd and 2wd); an error says why the low range does not go in or out. `car_status` gives `transfer`, `transfer_places` and, as before, `four_wheel_drive` |
| `save_setup`, `load_setup`, `list_setups` | named setups in the setups folder above; of a car with a low range they keep the lever's place, and `transfer_not_moved` in the reply to `load_setup` says why it could not go there yet |
| `reset_car` | reset in place, or back to the start with `to_start` |
| `show_toast` | one short line (`text`; longer text is cut at 120 characters) on the driver's screen for `seconds` (1 to 30, default 4), as the game's own messages show; up to six lines at once |
| `wait_for_note` | the driver's next note, as soon as it is written, a set of the note mode or a single note of the course map (again when its words change): its files, its lines (text, pixel, place) and the car's state then; those taken since the last call at once (20 at most), none after `seconds` (25; at most 50). It asks the game's `notes` twice a second, and the other tools wait meanwhile |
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
refused and the toast says so. Desktop builds only. While the globe is open the key is the
globe's (`globe::copy_place`, in the web build too), not the panels'. With the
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
scripts/check.sh                      # the full round: build, self-test, tests, web build
cargo test --release --workspace      # unit, physics and drivability tests
./target/release/7m --selftest        # headless end-to-end check
CAR=scheggia cargo run -p m7-physics --release --example report     # handling metrics
```

`scripts/check.sh` is the full round, run once a day on main and before a release; what a change
passes before it goes up is shorter
([How to submit a pull request](submitting-a-pull-request.md)). It builds
the workspace, then runs the self-test, then all tests with the web build beside them; with
`VILLAGE_NEAR` (and `M7_WORLD`) set, the slow street drives of that place too. `M7_WORLD`
holds for the whole round, so the tests that skip without bricks run as well. A compiler
warning fails a step (`CARGO_BUILD_WARNINGS=deny`, cargo 1.97 or later; it builds nothing
again). The web build has its own folder, `target/web`, because two cargos in one folder
wait for each other; its first build there compiles Bevy for the web once more. Each step's
output is in `target/check/`, and the last line is `CHECK PASSED` or `CHECK FAILED` with the
steps' names. Settings go to a scratch folder unless `M7_HOME` is set.

`scripts/slot.py` shares one machine among several checkouts and agents:

| Start with | For | When it starts |
|---|---|---|
| `scripts/slot.py small COMMAND` | whatever is neither of the two below: a targeted test, one build, the self-test, a render, a model build, a bake, a package | at once |
| `scripts/slot.py full COMMAND` | a full round (`scripts/check.sh` asks by itself), or all of `m7-app`'s tests | two at a time, the rest in the order they asked |
| `scripts/slot.py alone COMMAND` | a timing: frame rate, build time | in its turn among the full rounds, once nothing else runs; all others wait until it ends |

The commands in this document are written without it. `scripts/slot.py status` lists
what runs and what waits. The script passes the command's exit code on, says whom it
waits for and keeps a Mac awake meanwhile. It counts only what is started through it, in
all checkouts of one user (`~/.cache/7m-slots`, or `M7_SLOTS`); a killed run gives its
slot back by itself, and stopping the script stops all that its command started.
`tools/test-slot.py` tests both scripts without building anything.

**A compiler cache, if you like.** With several checkouts on one machine the same crates are compiled
again in each. [kache](https://github.com/kunobi-ninja/kache) (Apache-2.0; macOS, Linux and Windows)
keeps what was compiled and hands it to the next checkout. Nothing here needs it. Install it
(Rust 1.95 or later):

```sh
cargo install kache --locked
```

and switch it on in your own cargo settings, `~/.cargo/config.toml` (not in the repository's folder: a
build there would then fail for whoever does not have it):

```toml
[build]
rustc-wrapper = "kache"
```

All cargo commands stay as they are, and each checkout keeps its own `target` folder. `kache stats` says
what it saved and how much disk it holds. The cache stays on your machine and needs no account; a shared one
exists only if you set it up.

By default kache keeps the cache to about 5 % of the disk (5 GiB at least, 100 GiB at most), and over that while
`target` folders still share its files; `kache config set --global cache.local_max_size 20GiB` sets another limit.
kache also tidies the `target` folders it has built in: what no build has used for 30 days goes, and what belongs to
dependency versions no longer in `Cargo.lock`. Copy out a test program you want to keep.

- `RUSTC_WRAPPER= ` in front of a command builds without it, for a release package and for a build time. What is
  already in the `target` folder is used again, so start from an empty one: `--target-dir` with a new
  folder each time (before the `--` of a `cargo test`), or for a package delete the folder it builds in first.
- If its background process is cut off during a compile, the build stops with "daemon compilation did not
  complete". Start the same command again.

A car takes a fifth to a third of a second to build, more than many a test's drive. The game's tests therefore build
each car once in a run and drive copies of it: `sim_car::built(params)`, which `Sim` uses too. A copy is the car as
built, to the last bit, and `sim_car::tests::a_copy_is_the_car_as_built` holds that for every car. A test that is about
the building itself calls `Car::new`.

For a targeted test of the game use `--profile quick` with `--bin 7m` (`cargo test
--profile quick -p m7-app --bin 7m course_tests::`), also where this document shows such
a test with `--release`, but not for one that measures time. The profile (`Cargo.toml`)
is release without optimising across crates, with `m7-app` lightly optimised and
compiled incrementally; like release it has no debug assertions and no overflow checks.
A test that passes with it has not passed on the build that ships: the full round, in release, says that. (GitHub
runs the tests in release too, with `m7-app` compiled in 16 units and not one, as in the third row below.)

It builds into `target/quick` (about 4 GB; the first build there compiles Bevy once
more, about 3 minutes). A changed dependency or profile builds beside the old one, which
cargo leaves there: delete the folder when it has grown. `--bin 7m` leaves out the
game's own binary, and `target/release` stays as it was, so build the game before a
self-test or a render; `--config profile.release.package.m7-app.codegen-units=16` makes
that faster, as the compiler then works on `m7-app` on several cores.

| Compile of `m7-app`'s tests after an edit | Time |
|---|---|
| `cargo test --release -p m7-app` | 236 s |
| the same with `--bin 7m` | 207 s |
| and with `--config profile.release.package.m7-app.codegen-units=16` | 71 to 73 s |
| `cargo test --profile quick -p m7-app --bin 7m` | 19 to 27 s |

Apple M5 Max, 18 cores, 28 and 29 December 2026, each timed once. The first two rows are
of a changed line in one function; the last two of three edits: a new test, a new method
on `CarKind`, a new field in `RawInput`. An edit in `m7-physics` or `m7-scene` was not
timed. The tests themselves take as long with each (`course_tests::`, 47 tests: 82 to 90
s). With `quick` la Scheggia's regression trace is the same and the self-test prints its
saved lines. The dev profile (no `--release`, no `--profile`) is no way to run the
game's tests: 33 of them fail in it, on debug assertions and overflow checks that
release does not have.

Two checkouts must not share a target folder, and one checkout's folder must not be
copied into another. Cargo names what it builds by the crate's place in the workspace,
not by the checkout's path, and tells old from new by the files' times: a checkout whose
files are older than the other's build is given the other's program, with no message.

The tests do not depend on the machine's speed or load: the throughput checks (the time of a
physics step, nearest-section lookups) only print their figures unless
`M7_PERF_ASSERT=1` is set (the physics' step is then timed over 20 s of driving
instead of 2 s), and the chunk-streaming tests use modelled build times.

What a step of the physics costs is held by a count instead of a time: `step_cost_on_and_off_the_road` (`m7-physics`, `tests/soil.rs`)
counts the instructions the processor takes for a step of every car on flat ground, on uneven hard ground and on sand, and allows 3 % over the
recorded counts. A count hardly moves with the machine's load (at most 0.85 % over five runs beside other jobs). It does not see a step that waits longer for
memory or takes slower instructions, nor what the two seconds of its drive leave out (braking, crashes, other soils, the look-up of the
ground in scene bricks). The first shows in a time alone, with `M7_PERF_ASSERT=1` in an `alone` slot. Only a Mac with Apple silicon counts, and the record
is of one compiler and one processor; elsewhere the test says in its output that it did not count, or what the record is of.

The game's tests drive on made-up places, written as a set of bricks into a scratch folder by the tests themselves
(`world_folders`, `made_run`, `m7-scene/tests/made/`), so a clone tests what CI tests. With `M7_WORLD` set, the tests of
the coast road and of the places to check run on that set too; without it they print that they were skipped.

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
    # (windrows_are_crossed_and_climbed, a_car_left_on_a_windrow_gets_off)
```

What a tick of the 4x4 costs by the clock is printed by three ignored tests, which check nothing: on the courses
(`step_cost_on_the_courses`), stuck in the bog (`step_cost_stuck_in_the_mud`), in the training area
(`step_cost_in_the_area`). A timing has the machine to itself:

```sh
scripts/slot.py alone cargo test --release -p m7-app -- step_cost_ --ignored --nocapture --test-threads=1
```

How far every car climbs from rest on sand and sandy loam, and how far she gets on the flat of the other soils, are two tables
in `docs/design.md`. `climb_tables` (ignored) prints their figures and checks nothing; about 20 minutes of processor time:

```sh
scripts/slot.py small cargo test --release -p m7-physics --test soil climb_tables -- --ignored --nocapture
```

The tests `climb_on_dry_sand`, `climb_on_wet_sand` and `climb_on_sandy_loam` drive each car on at most two slopes of
their soil: one that her own figures say she climbs, with 6 points or more to spare, and the first one more than 5 points over them,
where she only makes a start. Where there is no such slope between 5 and 30 %, that run is left out.

To follow one car round the lap, `one_car_traced` (ignored) drives the row `M7_LAP_CAR`
of `loop_tests::LAPS` at the careful pace: a car by the name it is shown by, with ", lever out" or ", lever in" where
it has a lever, and la Peperina with ", slicks" or ", road tyres" (default: la Piera). And `M7_LAP_TRACE=FROM,TO` prints it every
quarter second between those distances along the lap [m]:

```sh
M7_LAP_CAR="la Paciosa" M7_LAP_TRACE=900,1000 cargo test --release -p m7-app -- --ignored one_car_traced --nocapture
```

The tyre and ground sounds and the marks (see the design notes, "The ground's sound and
marks") have slow or file-writing checks of their own, all ignored by default. Run
those that measure a cost one at a time (`--test-threads=1`):

```sh
M7_FEEL_WAV=DIR cargo test --release -p m7-app ground_wavs -- --ignored --nocapture
    # a WAV per material (il Camoscio, driven as --autodrive in the training area) and
    # its spectrum figures
cargo test --release -p m7-app lot_drive_raw -- --ignored
    # the lot drive's tyre sound is the same, sample for sample, as before the ground
    # voices, and its ground voices (the asphalt's rolling noise) as when they came
    # (hashes); with M7_FEEL_RAW=FILE the tyre sound is also written there as raw samples
cargo test --release -p m7-app -- --ignored voice_costs feel_costs --test-threads=1 --nocapture
    # what the voices cost the audio thread, and the marks the main thread
```

The sound lab (`crates/m7-app/src/sound_lab.rs`, tests only) drives a car by script on a
flat plane of one material and renders the game's three sources (engine, tyres, ground) as
`feed` feeds them. The materials are the scenes' own table (`m7_scene::Surface::ground`,
`feel::of_surface`), but for the loam, the dry sand and the mud, which are the lot's, and
the Scrub Loop's land, by name in `crates/m7-app/src/test_ground.rs`, which also puts a car on
one of them, level or on a grade, for the marks' and the feel's tests:

```sh
M7_SOUND_DIR=DIR cargo test --release -p m7-app tagged_clips -- --ignored --nocapture
    # 48 kHz WAVs of the full mix named by car, ground, manoeuvre and speed
    # (4x4_gravel_steady30.wav, ...), with manifest.csv (speeds held, events, levels);
    # M7_SOUND_ONLY=TEXT keeps the clips whose name contains it
cargo test --release -p m7-app -- --ignored ground_levels ground_vs_engine --nocapture
    # the grounds' dB(A) against asphalt at 50 km/h, layer by layer, and the table of
    # road against engine in dB(A) at 5, 30, 50 and 60 km/h
M7_SOUND_DIR=DIR cargo test --release -p m7-app turbo_pull -- --ignored --nocapture
    # every car with a turbocharger: a pull in third from 2000 rpm and the lift after it, with the
    # turbocharger's sound and without (soffione_pull.wav, soffione_pull_without.wav), and the
    # engine and each part of the turbocharger in dB(A), every quarter of a second
cargo test --release -p m7-app sound_diagnose -- --ignored --nocapture
    # half-second rows through a few clips: speed, slide, layers, levels, spectrum
```

`--autodrive` started in the training area (`--at gravel`, `--at mud-pit`, ...) drives
down the strip it starts on: up to 8 m/s, a weave on the throttle from 5 to 9 s, then hard
braking. Elsewhere on the lot it does the lot's usual pull-away and power slide.

### A drive without a picture

Does the car get through a street, does it stay on the asphalt, is ground missing? That is a question for the simulation,
and `7m --headless` asks it there. It opens no window and no sound, reads no controller, wheel or pedals of the machine, and
leaves the saved settings and the last drive's recording as they are, so it runs beside a game that somebody is playing. A
minute's drive takes as long as the ground takes to read and the physics to run:

```sh
export M7_HOME=<a scratch folder> M7_WORLD=<bricks>
7m --headless 120 --scene world --at Finale --log drive.csv
    # two minutes along the main road from Finale, and the recording
7m --headless 60 --scene world --at Castel --bench-road Ruggero --bench-speed 20 --car berta
    # a town's street, slowly, in the minibus
7m --where drive.csv
    # where that drive left the road or hit something, once more
```

A hidden run of the game (`--screenshot`, `--shots`, `--autodrive` with the window kept hidden) is for what is drawn: a
picture, a frame time (with `--screenshot`), a brick whose picture comes late. The control channel is the game's too.

### The places to check

`crates/m7-app/tests/qa-places.ron` is the list of places the road tests drive, kept by hand: a stretch of up to
200 m for each combination of the map's attributes the roads have (kind of road, surface, bridge or tunnel, one way,
roundabout), places where things meet or end, and places where something was wrong once. Neither the game nor the
bakers read it. Two tests do (`src/qa_tests.rs`), on a folder of bricks of both kinds:

```sh
M7_WORLD=OUT_DIR cargo test --release -p m7-app qa_tests -- --nocapture
M7_PLACE=21 M7_WORLD=OUT_DIR cargo test --release -p m7-app the_places_to_check -- --nocapture
```

- `the_places_to_check_are_driven` drives them, both ways where the road is: the car touches nothing, keeps its lane
  and arrives, there is no step under its wheels, the paving is the map's and drawn where it is felt. A place marked
  `stone: true` is stone on the map all along its way: it fails on any asphalt there, junctions included. It loads the
  bricks of the list alone and says in one line each what fails, with latitude, longitude and heading. `M7_PLACE` is
  the number (`id`) of one place, which it keeps for good.
- `the_list_has_every_combination_of_the_roads` reads the map's records alone: it fails where the roads have a
  combination that is not on the list, with the line to add, and where a line of the list lies on no such road.
  Run it after every bake, it takes seconds: a new bake can bring a new combination, and GitHub has no bricks, so there
  the test passes without looking.

A fault that is found adds a line. One known and not put right yet has `open: true`: it is reported and does not fail.
The tests over every road of the bricks (`main_roads_are_driven_both_ways_without_contact`,
`every_stone_street_is_drawn_with_the_pattern`) take minutes and are run by hand before a release or after a bake of
every place, with `--ignored`; `M7_TILES=TOKEN,...` holds them to some bricks.

### The devices' figures

Four files built into the game hold every figure of the input shaping, one to a line:

| File | Holds | Read into |
| --- | --- | --- |
| `assets/controls/keyboard.json` | the steering keys' rates and limit, the pedals' rates, how far the brake key presses, the handbrake's rates; and the game's keys (below) | `KeySettings`, `keyboard.rs`; `Bindings`, `bindings.rs` |
| `assets/controls/controller.json` | the values of the gamepad's page | `ControllerSettings`, `m7-controls/src/shaping/gamepad.rs` |
| `assets/wheels/wheel.json` | the handbrake's rates | `WheelFeel`, `wheel.rs` |
| `assets/controls/aids.json` | the traction aid | `AidSettings`, `traction.rs` |

Each kind has one description, a `Kind` in `m7-controls/src/figures.rs` (`KEYBOARD`, `CONTROLLER`,
`WHEEL`, `AIDS`): its table of figures (each one's place in the file, label, unit, range,
description and field), the pairs that stay in order, its files, its group's key and title, and
where the drawer shows it. The files' reader and writer, the drawer's groups, the control
channel's `<kind>.<place>`, the saver and a test of the manual's tables walk the list of the four
(`GROUPS`) and name none. A new figure is a field of the kind's struct, a row of its table and of
the manual's, and a line in the game's file and the frozen one. Speeds are km/h in the files and
m/s in the structs, rounded to six digits (`Figure::put`), so 169.2 km/h is 47 m/s to the bit. All
four files are of the second form (`"format": 2`); one of the first is refused with a line that
says so.

The controller's file holds the values of the gamepad's page (`gamepad_page.rs`). What else the law goes by is a
constant in `m7-controls/src/shaping/gamepad.rs`, or in `car_grip.rs`, with its basis beside it: the hands' speed, the pedals' and the handbrake's, the least slip, and
how near the brake goes to the second lock.

What the stick and the brake need of the car is its `Grip` (in `CarSide`): the cornering of its weaker axle, the front
tyres' slip beyond the rear's at it, and the brake pedal at which a second wheel would lock now (while the driver steers, without a wheel under 7 % of the car's weight).
`car_grip.rs` works it out from the car, its loads and the valve in its rear brake line, for whatever car is driven, and again when its setup changes.
Assumed, not measured on a real car: a wheel counts as
locked beyond a slip of -0.25, the best cornering is taken as 98 % of the weaker axle's, a wheel hangs in a bend below 7 % of the car's weight, and the brake never goes below 3 % of the pedal.

The structs, in `crates/m7-controls/src/shaping/`, say each figure's unit; the manual says
what each does ("The keyboard's feel", "The gamepad's page", "The wheel's feel",
"The driving aids' figures"). The touch layer has no file: it goes through the stick's law
and the triggers' path, on the controller's figures (its handbrake with no pedal held: the
keyboard's rates). The files are read through
`m7-controls/src/device_file.rs` (their common header, a number by its place) over
`data_file.rs`, so a mistake is named with the file, the line and the field. The response
curves are the player's saved settings in `controls.json` and stay in `curve.rs`; what a wheel the
game knows starts on (the G29: rotation, brake gamma, curves, force) is `wheel::defaults_of`, by USB id,
and what it is bound to `wheel::default_profile`. Left in
code are guards and shapes: the least speeds and lock that keep a division sound, gravity,
the powers of the keys' rates.

To try a figure without a build, change it in the drawer, or copy the file to the same place in the folder of
`controls.json` (`$M7_HOME/controls/keyboard.json`, `controls/controller.json`,
`controls/aids.json`, `$M7_HOME/wheels/wheel.json` when `M7_HOME` is set), change it and
start the game again. What drives on what:

| Run | Figures |
| --- | --- |
| a normal run | the game's files, each replaced by the player's copy if there is one (`controls::settings::load_player`, called from `main.rs`) |
| `--replay`, `--screenshot`, `--shots`, `--bench` | the game's files |
| `--selftest`, the tests and their scripted drivers, the parity record below; `--where` and the model exports, which build a car and drive nothing | the frozen files in `assets/controls/fixtures/` (`Settings::fixture`) |

The files in `assets/controls/fixtures/` are copies of the game's whose values never change (a new figure is added to them; the controller's are of 30 December 2026, with its laws),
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
and checked by `m7-controls/src/bindings.rs`:

| Section | Holds |
| --- | --- |
| `layouts` | named sets of bindings, `arrows` and `letters`: a function (its `key` in the table of `m7-controls/src/function.rs`) to a list of none or one key. They are the two columns of the Keyboard tab. The functions are those of the tab's rows (`KEYBOARD_GROUPS`); one that is not named has no key there |
| `fixed` | the keys not offered for change: a function to its keys (help, the drawer, the replay, the globe, the cards) |
| `reserved` | keys kept free besides, one by one or a run of function keys (`"F4-F10"`) |
| `variants` | what differs in one build: `web` for the browser. An entry of `variants.web.layouts.letters` stands in place of the one of `layouts.letters` for the same function, and so for `arrows`, where `globe` and `course_map` have no key: a browser keeps Cmd-G and Cmd-F |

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
`snapshot.rs`, `screen.rs` and `records_pane.rs` ask by function (`Bindings::fixed_pressed`, `fixed_held`), and
the cards that read the panels' own key events, `notes.rs`, `name_prompt.rs` and `try_card.rs`, with
`panel_keys::fixed_typed`. A fixed key is changed in the file alone: the cards, the hints and the
help card name it by its function too (`keymap::fixed_label`, `fixed_first`, `fixed_caps`; a
player's by `KeyMap::label`, `first`, `hint`, `caps`), and `no_game_code_names_a_key` in
`controls_rules.rs` holds the code to it. Left in code are the keys that edit text: a text
field's Enter, and the command modifier's own keys with A, C, X and V (`keymap::EDIT_KEYS`,
`Platform::copy_pressed`). A change to the game's keys goes into the frozen file too (a test
holds the approved keys of both, `the_games_keys_are_the_approved_ones` in
`m7-controls/src/bindings.rs`). A key that becomes the game's, fixed or reserved, counts the file's
`revision` up: `the_games_fixed_keys_are_the_approved_ones`, beside it, holds the fixed and the
reserved keys together with the revision and says so when one of them changes.

A player's `controls/keyboard.json` is whole: the figures, both layouts, `fixed`, `reserved` and
`variants`. The layouts in it are played (`controls::settings::keys`) from revision 2 on; a file
of revision 1 had the game's copied in, so its figures are read and its layouts are not. One
function writes the file, `Kind::save_player`: the Keyboard tab gives it the keys, the saver the
figures, and what is not given stays the player's. It reads back what it is about to write and
writes nothing the reader would refuse. In a browser a key goes into the layout and into the
entry of `variants.web` that would stand in its place, so it is there at the next start
(`m7-controls/src/own_keys.rs`).

When it is read, a player's file is first brought to the game's day (`GameFile::bring_up`): a
function no layout names gets the game's key if that key is free, else none; missing sections
are the game's; a function the game no longer has is left out (`RETIRED` in
`m7-controls/src/bindings.rs`: the name of one taken out of the table goes there); and in a file of an
earlier revision a key the game has since fixed or reserved is left out, that one alone, its function getting the game's key if it is free. What was
done is one line on the terminal, and the file is written back. Any other mistake refuses the
file, figures and keys. That is what the revision is counted up for.

Keys that an older game saved in `controls.json` under `"keyboard"` are moved once, at the start
of a normal run (`m7-controls/src/saved_keys.rs`): `controls.json` is copied to `controls-v1.json`
(`controls-v1-2.json` and so on where that name has another text), the keys go into the player's
keyboard file, and the section is taken out, once the copy has been read back the same.

`controls.json` and the device files are written whole or not at all (`store::write_whole`: beside
the file first, then put in its place).
A keyboard file with keys of the player's own goes before the section; beside a refused one the
section stays and its keys are played until the file is mended.

### Who has which layout

`assets/controls/players.json` names the devices in use and gives each of their layouts to a
player, by number from 1 (`m7-controls/src/players.rs`):

```json
"devices": { "keyboard": { "arrows": 1, "letters": 1 } }
```

`"arrows": 1, "letters": 2` is two players on one keyboard. `m7-controls/src/driver.rs` reads each layout
by itself (`read_keyboard`) and merges a player's into their seat's reading; a function for the
whole game (`Scope::Shared` in the function table: pause, the screenshot, the next place, the
engine sound) counts from any player's layout. The game drives one car, from seat 1, so what
another seat holds is read and not driven on yet. A device that is named has a player for
each of its layouts; one that is not named is not in use (its fixed keys, help and Esc, still act). A layout
that is given to nobody gives no key anywhere. One of a player the game does not drive gives the
functions for the whole game (pause, the screenshot, the next place, the engine sound) and no
other. One line at the start of a normal run says so of either.
The keyboard is the one device with layouts now: gamepads, the wheel and the touch layer are
player 1's. A normal run reads the player's copy, `controls/players.json` beside `controls.json`,
in place of the game's; a refused one is named on the terminal with its line and field and the
game's is used. The tool runs, the tests and the self-test take the game's (the scripted drivers
press no key, so it has no frozen copy).

### Records and maths libraries

Some tests hold today's figures by a hash of their bits. Sines, powers and logarithms come
from the system's maths library, and the frame's matrix products run code chosen by the
processor: their last digits differ from one system to another, so those hashes hold only where they were made, on macOS with Apple silicon, and are compared there
alone. On every system the same tests also compare values, recorded in the same build, within
a tolerance written beside them with its basis:

| Test | Values beside the hash | Tolerance |
|---|---|---|
| `m7-physics`, `regression` (la Scheggia's trace) | her state after each second of 13 drives, `tests/data/scheggia-values.txt` | by quantity: place 6e-11 m, wheel speed 3.5e-11 rad/s |
| `effects::`, `one_cars_marks_are_the_same_to_the_bit` | averages, in the test | 3e-12 |
| `controls_parity` | averages, `controls_values.txt` of each car | 1e-14, of a lock up to 4 last digits away (`LOCK_DIGITS`) |
| `lot_guard_tests`, `lot_brick` | averages, `NEAR` | 1e-12 |
| `what_each_car_draws` | sums of averages, `drawn_values.txt` of each car | 1e-5 |
| `what_each_car_draws`, the body's triangles | sums of cosines, `drawn_triangles.txt` of each car | 0.01 (`TRIANGLES_NEAR`) |
| `selftest_lines` | the saved lines themselves | one unit of a decimal's last digit |

An average (`crates/m7-physics/tests/common/near.rs`) does not see a change smaller than its
tolerance times the number of values in it: a change meant to change nothing is proven by the
hashes, on a Mac. `a_small_change_is_outside_the_tolerance` changes five of la Scheggia's
figures one at a time, four by a hundred-millionth and a spring's perch by 1e-10 m, and sees each. Her values are written, from
drives whose hashes hold, with
`M7_REGRESSION_VALUES=1 cargo test --release -p m7-physics --test regression roadster`.

What is recorded of a car is in a folder of its own, `crates/m7-app/tests/recorded/<key>/`, written by the test that reads it when
its variable names the car (`all`: every car):

| Variable | Test | Files |
|---|---|---|
| `M7_RECORD_CONTROLS` | `todays_shaping_is_reproduced` | `controls_parity.json`, `controls_values.txt` |
| `M7_RECORD_DRAWN` | `what_each_car_draws` | `drawn_digests.txt`, `drawn_values.txt`, `drawn_triangles.txt` |
| `M7_RECORD_SELFTEST` | `selftest_lines` | `selftest_lines.txt`; the lines of no car are in `tests/data/selftest-lines.txt` |

A run that writes says of each file whether it changed. A car without its files fails these tests, and `every_car_has_its_recorded_files`, with
the command that writes them.

### The controls parity record

`controls_parity` (`crates/m7-app/src/controls_parity.rs`) holds what the input shaping
makes of scripted keys, wheel and pedals, and of a change from one device to another (the gamepad's laws have their tests beside them in `m7-controls/src/shaping/gamepad.rs`): per car and case, a hash of every
tick's `Controls` (their bits), with a few values beside it to read when one differs. It has
no physics in it, so it changes only with the shaping. The record, each car's
`controls_parity.json`, is compared on a macOS build on Apple silicon, where it was made; every
system compares the averages in `controls_values.txt`, written with it. A car's full lock comes
from the system's own sines, so averages that differ are compared again with the lock moved by up
to 4 of its last digits, and hold if one of these gives them (`LOCK_DIGITS`).

```sh
cargo test --release -p m7-app -- controls_parity                                  # compare
M7_RECORD_CONTROLS=all cargo test --release -p m7-app -- todays_shaping           # record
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
write the car's rows anew with `M7_RECORD_DRAWN=<key>`. The digests are compared on a macOS build on Apple silicon,
where they are recorded; the values on every system.

The digests also change when a part of the body becomes a node of its own, though the picture is
the same. So the test compares each car's body a third way, as one set of triangles with their
places, normals, colours and materials, whichever node each is in (`drawn_triangles.txt`): when
only the digests and the values differ, the same triangles are drawn from other pieces.

```sh
cargo test --release -p m7-app -- what_each_car_draws --nocapture
```

## Car models as GLB files

`7m --export-models DIR` writes every car model as a GLB file (glTF 2.0 binary), the format
Blender opens with nodes, pivots, materials and cameras; `--export-car` writes one. Each is the
game's own file as it is (`model_files.rs`), the driver's markers with it: the cars that are driven
in `cars/NAME.glb`, the vehicles that are only parked in `parked/KIND.glb`.

Separately, `models/build.sh` builds the tracked `assets/overrides/ours/models/<key>.glb` files of the trees from
`models/trees/<key>/` and writes each tree's `built.txt`; it finds the trees by their folders, so a new one changes no other model's list. The game reads them from a set of scene bricks, not
from `--models` ("What is put over the bricks" above).

Car conventions:

- Metres, in glTF's axes: Y up, the nose towards +Z, the car's left towards +X. The game's
  (x forward, y up, z right) becomes (-z, y, x), a quarter turn about Y, exact in both
  directions (`glb::axes`). In Blender the car stands on the ground plane with its nose
  towards the front view.
- The model frame: the origin on the ground at y = 0. For the parked kinds and
  the cars that are parked too it is under the middle of the footprint; la Scheggia keeps its
  chassis' origin along the car, with its lowest tyre at y = 0. The other driven cars'
  tyres stand where the physics has them at rest: from 8 mm under the ground to 1 mm over
  it.
- A driven car's wheels carry the pose they stand in, from the physics: camber and toe are
  in the node's rotation, not in the mesh.
- One root node, named as the kind or the car (`piera`: a parked kind and its car share the word; the van is `bus`, the minibus `berta`); every part is its
  child. A part that moves has its pivot at its node's origin; the needles and the lever
  are written at the place their motion is measured from (needles straight up the dial, the
  lever in neutral).
- Normals are the game's own, one per corner. No textures or images.

| Node | In | What it is |
|---|---|---|
| `body` | all | everything opaque fixed to the shell but the attachments below; parked kinds: the rigid axle too |
| `glass` | all | the windows, and only they. A lamp's lens or a mirror's glass belongs to `body` or the mirror's node, with its own material: of a closed pane in `glass` the game leaves out the inner face (below, "One file for the driven car and the parked one"), and would do so with a lens too |
| `wheel_fl`, `wheel_fr`, `wheel_rl`, `wheel_rr` | all | the wheels, origin at the wheel's centre, axle along the node's X |
| `axle_front`, `axle_rear` | driven, a rigid axle there | origin midway between its wheels' centres |
| `wing_fl`, `wing_fr` | la Scheggia | the front wings that turn with the wheels, origin at the wheel's centre |
| `wing_rl`, `wing_rr` | la Scheggia | the rear wings, which stand still on the body, in the body's frame |
| `cabin`, `cabin_trim` | la Scheggia and il Camoscio (`cabin` alone), la Piera, la Peperina, la Paciosa, la Berta; read on every car, needed on none | the cabin's glossy and dull parts; the minibus's second glossy part is `cabin_2`, and la Lepre's `cabin_2` holds the faces that show only on the driven car (her parked self leaves it out) |
| `steering_wheel` | driven; read on every car, needed on all but la Scheggia | origin at the hub, the column along the node's Z |
| `needle_speed`, `needle_revs` | driven, where the car has the dial; read on every car | origin on the dial's axis at its face, the needle straight up along the node's Y, the node's Z at the driver; its scale in `m7_dial_values` and `m7_dial_deg` |
| `gear_lever` | driven, where it moves; read on every car | origin at its pivot; its gate in `m7_gate_deg` |
| `transfer_lever` | driven, a car with a 4x4 lever that moves | origin at its pivot; its places in `m7_gate_deg` |
| `shift_lamp_1` ... `shift_lamp_5` | la Peperina | the lit shift lamps, first to last; each says how far under the limiter it lights (`m7_lit_below_limiter`) |
| `roof_fabric` | a car whose roof opens (la Piera) | the closed cloth, which the parked car wears too; it says how the roof opens (`m7_opens`) |
| `roof_cloth`, `roof_lining`, `roof_open_rim`, any `roof_` and a word | the same | a part of the roof that is there when it says (`m7_shown`): the cloth as it folds back, its underside on the way, the opening's edge. One with shape keys moves by them |
| `mirror_l`, `mirror_r`, ... | all, where the model has it | an attachment: a door mirror and its stalk |
| `wiper_l`, `wiper_r`, `wiper_front`, `wiper_rear`, ... | the same | an attachment: a wiper, its arm and its blade |
| `aerial` | the same (no model has one now) | an attachment: the radio's aerial |
| `tailpipe` | the same | an attachment: the exhaust's end outside the body, or a pipe along its side |
| `rack_bar`, ... (`rack_` and a word) | the same (no model has one now) | an attachment: a roof rack and what it stands on |
| `hoop` | the same (no model has one now) | an attachment: a roll-over hoop and its stays |
| `trim_fogs`, ... (`trim_` and a word) | all, where the model has it (no built-in model has one now) | an attachment: what a trim adds on the body (added lamps, a stripe, a strip along the side) |
| `plate_front`, `plate_rear`, ... (`plate_` and a word) | the same | an attachment: a number plate |
| `mudflap_fl`, ... (`mudflap_` and a word) | the same | an attachment: a mudflap behind a wheel |
| `camera_forward` | driven | the driver's view ahead. Its place is the driver's eye, where the cockpit camera stands; the direction and the field of view (75 degrees vertical, at 16:9) are for the work in Blender |
| `camera_back` | driven | the driver's view over the shoulder, where the cockpit camera ends its turn when reversing (`camera::cockpit_seat`, from the car's `CarCamera::look_back`) |
| `seat_driver`, `seat_passenger`, ... (`seat_` and a word) | driven; `seat_driver` in every car's file, the others where the file has them | a marker: where a [figure](#figures) sits, its hip point, turned as its trunk leans |
| `foot_l`, `foot_r`; for another seat `foot_l_passenger`, ... | the same | a marker: where that figure's soles rest |
| `hand_l`, `hand_r`; for another seat `hand_l_passenger`, ... | the same | a marker: where its hands hold, with the wheel straight. The driver's hang on `steering_wheel` |
| `light_head`, `light_rear`, `light_turn_front`, `light_turn_rear` | driven; where one is missing, the game's lamp at the largest glass of its kind | a place without faces at a lamp's glass, pointing where it lights; its extras say how |
| `rod_shaft`, ... (`rod_` and a word) | driven, where rods are tied to the axle: il Camoscio's leaf springs and propeller shaft, la Paciosa's shaft, la Gipippa's four leaf springs and two shafts, the four halves of la Scatoletta's two leaves | a place without faces: where a round rod meets the body. Its extras say what it is tied to, where, and how thick it is; the game draws it between the two on every frame |

A name that comes again takes `_2`, `_3` (`cabin_2`: a cabin's second glossy part).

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
(`model_names::ATTACHMENTS`), so that code that needs the body alone, its size first, has
it without them:

- Any of them may be on any model, none is needed, and each may come in pieces
  (`tailpipe_2`). After `mirror_`, `wiper_`, `rack_`, `trim_`, `plate_` and `mudflap_` comes a
  word of small letters, digits and `_` that says which one.
- They are drawn with the body, driven and parked, in its paint where the material says so.
  With the body's roughness they are joined to its mesh when the file is read and cost no
  draw of their own; with another they are drawn apart.
- They are no part of the vehicle's length, height and width, except what lies on its surface (what
  a trim adds, a number plate), which does not give way and is measured with the body. Their
  triangles count.
- A file that has them inside `body` is read and drawn as before, but they then count as body: a
  driven car's contact box is as wide as its mirrors ([the contact outline](#the-contact-outline)).
  The start line gives the box's size, and names a wing without a mark, which touches nothing.

What the models have:

| Model | Attachments |
|---|---|
| la Piera | `mirror_l`, `plate_rear` |
| la Paciosa | `mirror_l`, `plate_front`, `plate_rear` |
| il Camoscio | two mirrors, two plates, four mudflaps |
| la Codamozza | two mirrors |
| la Peperina | two mirrors |
| minibus | two mirrors, two plates (il Bus has none) |
| la Scheggia | `tailpipe`, its exhaust along the side (its hoop is in the `body`) |
| la Lepre | `mirror_l` |
| la Scatoletta, la Zeppa | two mirrors, from their files |

| Material | What it is |
|---|---|
| `paint` | the body colour. A car with a colour of the palette is painted with that; la Scheggia, which has none, is painted in the colour this material has in its file, and needs it |
| `paint_070`, ... | a shade of it: the paint times a share, in sRGB. The digits are the share's, with the point after the first: `070` is 0.70, `110` is 1.10, `0925` is 0.925; as many as the share needs, three at least. A share over 1 can pass the range of glTF's colours: the colour written ends at 1 in each channel, and the name keeps the share |
| `glass` | the glass, in its colour and as clear as a driven car shows it; parked, it is drawn solid. `m7_see_through` on it is its opacity in the see-through body modes |
| `tyre`, `dark`, `chrome`, `lamp`, `amber`, `red`, `plate`, `white` | the shared colours of `vehicles.rs` (`ROLE_COLOURS`) |
| `c_RRGGBB` | any other colour, in sRGB (`c_RRGGBBAA` when not opaque: no model has one; a parked vehicle is drawn opaque with it, a driven car refuses it) |
| `vertex_colours` | triangles whose corners differ in colour, kept as a colour attribute (no model has any now) |

In a wheel, `tyre` is also what bends under a driven car (`tyre_bend.rs`): all that lies further from the axle than the
tyre's inner ring of corners. The rim stays inside that ring, within 2 mm (`no_rim_reaches_into_its_tyre` holds it). A
ring of corners in the side wall, between that one and the tread, lets the wall bulge; without one it stays straight.
`cargo test --release -p m7-app the_card_bends_alike -- --ignored` runs the bend's shader lines on the graphics card and
compares them with the copy that the other tests try. After a change to either, a test of the normal runs asks for it.

There is one material for each colour and roughness of a file, whichever parts use it: the
game sets roughness by part, so a colour on the body and on the wheels is two materials. A
dull surface (roughness 0.9 or more: the cabins' black trim) always has `_matt` at the end
of its material's name. Among the others the first to use a colour, in the order of the
nodes, has the plain name, and each further roughness adds its value in hundredths:
`dark`, `dark_r55`, `dark_matt`.

Paint is told from other colours by building the model in a second palette colour (and more,
where the second leaves a face open) and seeing what changes with it as the same share of
the paint.

La Piera's cabin is in her file in the colours its faces have. The daylight that falls through the
open roof is the game's, put on as it draws the file (`opening_roof::Opens::daylight`): a file with
the daylight in its colours would have it twice.

**A roof that opens.** The cloth's shape in the mesh is the closed roof's; its shape keys are where
it is further on, each named by its share of the way (`0.2`), in order, the last one `1`. The cloth
goes straight from each to the next, and a corner that must go round a bend needs a key there. The keys
come with positions and normals, whole and not sparse (`export_try_sparse_sk=False` in Blender's
exporter). Only the roof's parts have any: another node with shape keys is refused.

| Extra | On | What it is |
|---|---|---|
| `m7_chassis_origin` | the root of a driven car | the physics' chassis origin in the file's axes [m]: where the car sits on its chassis. A driven car's file has it, or is refused |
| `m7_contact` | a node with faces, not a wheel | what the node is to the [contact outline](#the-contact-outline): `"body"`, `"corner"` or `"none"` |
| `m7_hidden` | a node | true: not shown when the car is put down (what of a roof is not there while it is closed, the lit shift lamps) |
| `m7_lit_below_limiter` | a `shift_lamp_` node | how far below the engine's limiter the lamp lights [rpm], 0 to 2800: with 400 it lights at 6800 rpm on an engine limited to 7200, at 7100 on one limited to 7500 |
| `m7_gate_deg` | `gear_lever` | the lever's gate: numbers in degrees, two for each place (its lean towards the car's nose, then towards the car's right, about the node's origin), reverse first, then each gear of the car; neutral is the lever as modelled. `[-9, -14, 9, -7, -9, -7, 9, 7, -9, 7]` is reverse back on the far left and four gears in an H. On `transfer_lever`: two for each place of the 4x4 lever, two-wheel drive, four-wheel drive and, where there is one, the low range. |
| `m7_dial_values` | a needle | the values at the two ends of its scale, the first 0, in km/h or rpm: `[0, 160]` |
| `m7_dial_deg` | a needle | where the needle points there, in degrees clockwise from straight up as the driver sees it: `[-135, 135]` |
| `m7_driven_only` | a second piece of the body or the glass (`body_2`) | true: a parked car is drawn without it. For what nobody sees of one, such as the room behind its dark windows. On another node, or with another value than true or false, the file is refused |
| `m7_unshadowed` | a cabin (`cabin...`) | true: the cabin, with all that moves or sits in it, is lit as if the roof cast no shadow into it. One cabin node says it for all |
| `m7_unshadowed` | a part of the roof (`roof_...`) | the same for that part alone: some of the roof is outside. Such a part without shape keys has the daylight on it too |
| `m7_shown` | a part of the roof | when it is there: `"always"`, `"closed"`, `"open"` (as soon as the roof is not closed) or `"moving"` |
| `m7_see_through` | the material `glass` | the glass' opacity in the see-through body modes. Without it, 0.15/0.62 of its own (`model_extras::FAINTER`) |
| `m7_tied_to` | a `rod_` node | the node the rod is tied to: `axle_front` or `axle_rear` |
| `m7_tied_at` | a `rod_` node | the rod's end in that node's own frame, in the file's axes [m] |
| `m7_radius` | a `rod_` node | the rod's radius [m] |
| `m7_low`, `m7_high`, `m7_tail`, `m7_stop`, `m7_turn`, `m7_flash`, `m7_supply` | a `light_` node | the lamp's light ([the cars' lamps](#the-cars-lamps)) |
| `m7_springs_hidden` | the root of a driven car | the wheels whose springs the game draws no rod for, a space between them: `wheel_fl wheel_fr` (la Paciosa's front struts, inside the wings) |
| `m7_links` | the root of a driven car | how its suspension's links look where they are not all alike: groups by any name, each `{"links": [4, 9], "radius": 0.010, "colour": [0.85, 0.85, 0.9], "metallic": 0.6, "roughness": 0.3}`, the links by their places among the physics' (`Car::links`), metres, sRGB. `"between": "wheel_rl wheel_rr"` in place of `links` is a tube between two wheels' middles (a De Dion axle's). A link in no group is drawn as every other car's. Not together with `m7_springs_hidden` |
| `m7_opens` | `roof_fabric` of a car whose roof opens | `{"seconds": 0.6, "opening": [x, y, z, x, y, z, ...], "sky": 3.0}`: the time from closed to right back, the four corners round the opening the sky is seen through (the file's axes [m]), and how much a full sky brightens a colour of the cabin (3: four times, counted up to half a sky). A roof that opens without it is refused |
| `m7_figure`, `m7_outfit` | a `seat_` marker | who sits there: the figure's file without `.glb`, and its outfit. Without them the first of each in name order |
| `m7_parent` | a hand's marker on the root | `steering_wheel`: it goes round with it |

Left out, as the game draws them from the physics each frame: the suspension links, a De
Dion axle's tube, the strain-coloured frame and the contact shadow. Of the game's materials the files carry colour, opacity, roughness and double sides,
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
What the folder does not have is the game's own. A timed run in a car whose file is the folder's is
shown and not saved, its ghost neither, and the card says so (`course_run::Runs::trial`). A folder that is not there, or has no model
in it, stops the run, as a file that breaks the rules does: no run builds a model in code in
a file's place:

```sh
mkdir -p my-models/parked && cp assets/cars/bus/bus.glb my-models/parked/   # then edit it in Blender
7m --models my-models --show-vehicle bus --orbit 30,15,8
```

The export options write the files as the game has them
(`--models` with one of them is refused; `M7_MODELS` is not read there). `--where`, `--ffb-test` and
`--ffb-trace` draw nothing and do not read the models. `--replay` draws nothing either, and reads
them as a run does, as a car's contact outline is measured from its model: replay a drive made with
a tried model with the same `--models`. `--selftest` reads the game's own model files first, as a
start does (its `models:` line, near the end), and drives with their outlines, whatever `--models`
or `M7_MODELS` says; a package whose files are refused fails it. The
colliders and the wheels' places come from the kind's figures (`vehicle_kinds::spec`), not from the file.
The code is in `crates/m7-app/src/`: `model_read.rs` reads a file, `models.rs` makes the cars of it, and the
names are `model_contract.rs`'s and `model_names.rs`'s.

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
| length, height and width within 2 cm of the kind's (without the attachments that give way, with what lies on its surface, a trim part or a number plate; for a file of il Camoscio or la Peperina with its mirrors in the `body`, the width below them) | `length 4.358, the kind's is 4.270` |
| on the ground within 1 cm; its middle within 2.5 cm along and 5 mm across of the origin | `stands 0.030 m from the ground` |
| triangles within the kind's budget: 3000 for la Piera, 1500 for the others, and la Peperina's wheels on top of its 1500 | `1596 triangles, the kind's budget is 1500` |

Places in the messages are in the game's axes (x forward, y up, z right). The limits of size
and place on the ground are regression bands set round the first models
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

Everything else is the same in every paint: a file has one variant.

### One file for the driven car and the parked one

A car's full file is all a car needs: `DIR/cars/CAR.glb` is drawn when the car is driven and
when it is parked. A kind is the car of its own folder, or the one that `car` in its `parked` names:

| Parked kind | Car | File |
|---|---|---|
| `piera` | `piera` | `cars/piera.glb` |
| `peperina` | `peperina` | `cars/peperina.glb` |
| `camoscio` | `camoscio` | `cars/camoscio.glb` |
| `paciosa` | `paciosa` | `cars/paciosa.glb` |
| `bus` | `berta` | `cars/berta.glb` (one model: il Bus is the minibus parked) |
| `lepre` | `lepre` | `cars/lepre.glb` |
| `codamozza` | `codamozza` | `cars/codamozza.glb` |

`DIR/parked/KIND.glb` wins over the car's file. It may itself be a full file: it is read as
one when it has a node that only a driven car has (a cabin, a needle, a camera), or the
car's name on its root (`berta` in `parked/bus.glb`). A kind without a car may have any car's
parts in it.

The parked car takes `body`, `glass` (and their `_2`, `_3`, ...), the attachments, the four
wheels and la Piera's closed cloth roof, `roof_fabric` (`model_contract::parked_part`). It has **no
cabin**: that, the steering wheel, needles, lever, lamps, wings, rear axle, cameras and the
underside of la Piera's roof are the driven car's, and so is a second piece with `m7_driven_only` (la Piera's `body_2`). That is for the triangles: the lot
parks some 56 cars, and `low` draws each with its real body.

The wheels keep their places and are stood upright and straight, as those of the first
parked models were, though the file's nodes carry the driven car's camber and toe: a choice,
as is its limit of 5 degrees (`models::UPRIGHT`; the cars have 3 at most), past which a node
counts as turned on purpose and stays as it is.

The colour and the opacity of `glass` in a file are the driven car's see-through glass, as it is
drawn with the body solid. In the see-through body modes it is fainter, by a share the game has or
as `m7_see_through` on the material says. All the glass of a file is of one kind. Parked, glass is
drawn solid in the game's one parked glass colour (`vehicles::GLASS`; `LOW_GLASS` on `low`).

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
with the body (`models::rim`; the depth is an assumption, twice the largest step of the first
models). It is 48 triangles on il Camoscio and none on the others. Closed panes need none, and of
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
than 1,500 triangles as `paciosa`, `bus`, `lepre`, `codamozza` or `camoscio`,
3,000 as `piera` and 1,880 as `peperina` (1,500 and its spoked wheels):
`vehicles::budget`.

With a car over its budget one more line gives the bill of the lot: the triangles of its
parked cars with these models and with the game's own, beside the room the lot had on `low`
(18,079 of 400,000 on 31 December 2026, `models::LOT_ROOM`; `WARNING` when they pass it). A run without
`--models` does not print it.

A `piera` file put in `parked/piera.glb` without its `roof_fabric` is drawn with an open
roof, and its line says so.

They are warnings because `--models` is for trying models: the kind's figures may be the
older ones, and what parked cars may cost is not decided yet. (The colliders and the parking
places keep to `VehicleSpec` whatever the file holds.) The 2 cm is the band of the table
above.

The attachments that give way (mirrors, wipers, an aerial, a rack, a hoop, a tailpipe, mudflaps) are
left out of every figure; what lies on the surface (`trim_...`, `plate_...`) is measured with the
body. In a file with a mirror node (`mirror_l`) all of the `body` counts. In one without, the width
leaves out what looks like a door mirror: a piece of the body, triangles joined by their corners,
that is less than 0.30 m in each direction and stands wholly in the upper half of the car
(`models::MIRROR`). An assumption, from the seven cars modelled in December 2026: six have mirrors,
10 to 24 cm long, from 64 % of the height up, and the pieces that make a car wide (sides, arches,
bumpers) are longer or lower. A mirror welded to its door counts in the width. Height and length are
then the whole car's, mirrors and all.

### Drawing the driven cars from files

`DIR/cars/CAR.glb` of the same folder, named as `--car` names it (`paciosa.glb`,
`piera.glb`), is what that car is drawn from when it is driven: from the start, after a
change of car, and after a change of its paint or tyres. A car without a file there is
drawn from the game's own. All the cars can come from a file. The code is `crates/m7-app/src/model_car.rs`.

To try an edit made in Blender:

1. `mkdir -p my-models/cars && cp assets/cars/paciosa/paciosa.glb my-models/cars/` (the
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
| a part the car does not have in the game's file | needles, a steering wheel, a lever and rods may be added to any car (rods to one with the axle they are tied to). A node of any other name needs code first |
| where the car sits on the chassis | the file: its `m7_chassis_origin` goes on the physics' chassis origin (`model_car::places`), and the model with it |
| what the car touches walls, poles, rails, parked cars and cones with | the file: its body, its wheels and the marks on its nodes ([the contact outline](#the-contact-outline)) |
| whether the wheels are in the right place | each wheel node must be within 5 mm of the physics' wheel in that frame, or the file is refused: that is also how a wrong `m7_chassis_origin`, a model moved from under it, or four wheels moved alike, is found. A parked kind stands by the file's own frame, so there the middle of the wheels must also be where the kind's is (`VehicleSpec`). (The body moved alone is an edit like any other, and is drawn where it is.) The drawn wheel then stands at the physics' centre on every frame; the file's is not used further |
| where the cameras are | the cockpit camera stands at `camera_forward`, carried with the model as it stands on the chassis (`car_view::DriversEye`): moving the node moves the eye. Looking back it goes over the shoulder by the car's own figures (`CarCamera::look_back`), and the line printed at the start says how far `camera_back` is from there. The cameras outside are code (`CarDef`'s) |

From the file: every mesh with its colours and roughness, the glass' colour and how clear it is, the
driver's eye, the places and turns of the steering wheel, needles, lever and shift lamps, the dials'
scales and the lever's gate, the rods tied to the axle, which springs do not show, whether the
cabin is lit without the roof's shadow, and a roof that opens, with its cloth's shapes and its opening. Still from code: the suspension links, the strain-coloured
frame, the contact shadow, the daylight that falls through an open roof, and when the lamps and the body
modes' parts are shown. The start prints that in one line, and one line for each file: nodes, triangles, the
driver's eye, the seats that have a marker (`seats: driver, passenger`), what it is parked as, and
the time taken, nearly all of it building the car's physics to check the wheels against: 0.1 to 0.2
s a car, and 0.2 s for the six cars before la Gipippa, which are read side by side (on an Apple laptop).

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
| each wheel within 5 mm of the physics' in x, y and z (an assumption, `models::WHEEL_OFF`) | `wheel_fr at z 0.681, the physics' is 0.711`; all four moved alike: `the middle of the wheels at x -0.000, y 0.401, z 0.000, the physics' at x -0.000, y 0.301, z 0.000 by the file's `m7_chassis_origin` (all four are off alike)` |
| `m7_chassis_origin` on the root | `the root has no `m7_chassis_origin` of three numbers, so the car has no place on its chassis (in Blender, export with Custom Properties on)` |
| a file that gives a contact outline | `node "mirror_l": `m7_contact` is to be one of "body", "none", "corner"; it is "wing"`, `node "wing_l" is marked "corner" and reaches across the middle of the car: give each side a node of its own`, and the like |
| one roughness on a node, within 0.001: the game draws a node with one material | `node "body" has materials of 2 roughnesses (0.50, 0.90): the game draws a node with one` |
| one roughness for all of the glass | `the glass nodes have roughnesses from 0.12 to 0.77: the game draws all the glass with one` |
| nothing but the glass see-through | `node "body" has see-through faces: only the glass is drawn see-through` |
| no faces on `camera_forward`, `camera_back`, a rod's node or a lamp's place | `node "camera_forward" has faces: a camera is a place only, and nothing on it is drawn` |
| a lever with a gate: `m7_gate_deg`, as many pairs as the car has gears and one for reverse, none over 45 degrees and the largest at least 1 | `node "gear_lever" has no `m7_gate_deg`: give the node ...`, `node "gear_lever": `m7_gate_deg` is to be 12 numbers of at most 45 degrees, the largest at least 1: ...` |
| a needle with a scale: two values, the first 0 (the HUD's dials start there) and the second the larger, and two angles 1 to 360 degrees apart | `node "needle_speed": `m7_dial_values` is to be the two values at the ends of its dial (km/h or rpm); it is not there`; `... starts at 20: a dial is to start at 0, as the HUD's dial of the same car does` |
| a shift lamp with its place under the limiter, 0 to 2800 rpm (an assumption, to find a lamp that says the engine speed itself) | `node "shift_lamp_2": `m7_lit_below_limiter` is to be the lamp's distance below the limiter in rpm; it is not there`; `... is to be from 0 to 2800 rpm; it is 6050` |
| a rod tied to a node of the file, with its end there and a radius of at most 0.112 m | `node "rod_shaft": `m7_tied_to` is to name the part of the file that the rod is tied to (axle_front, axle_rear); it is "axle"` |
| a lamp's place at its glass, and a light the game can read: a beam there is, figures in their range, no unknown field | `node "light_head": no glass of the body in `lamp` within 0.1 m of it`; `node "light_head": `m7_low.beam` should be one of the beams halogen-1985, halogen-2000, tungsten-1960, tungsten-1985, is "x"` |
| glass of one kind: one opacity, one `m7_see_through`, seen from one side or from both | `the materials "glass" and "glass_r77" are of glass of two kinds ...` |
| shape keys on a part of the roof alone, each named by its share of the way, in order, the last `1` | `node "mirror_l" has shape keys: only a part of the roof moves by them`, `node "roof_cloth": a shape key's name is its share of the way, each above the one before and the last 1` |
| a roof that opens: `m7_opens` on `roof_fabric`, `m7_shown` on each part, and one that is there when it is open | `node "roof_fabric": `m7_opens`: it is not there: a roof that opens says how`, `node "roof_cloth": `m7_shown` is to be "always", "closed", "open" or "moving"; it is null`, `no part of the roof is there when it is open (`m7_shown`)` |
| the wheels of `m7_springs_hidden` | `the root's `m7_springs_hidden` is to name wheels, a space between them (wheel_fl, wheel_fr, wheel_rl, wheel_rr); it is "front"` |
| a place for the driver | `no node "seat_driver": a driven car's file says where its driver sits (a node without faces, see models/README.md)` |
| a figure and an outfit that are there | `node "seat_driver": there is no figure "tall" (the figures: figure)`, `node "seat_driver": the figure "figure" has no outfit "smart" (its outfits: racer, suit)` |
| no faces on a figure's marker | `node "seat_driver" has faces: a figure's marker is a place only, and nothing on it is drawn` |
| a marker on the root, a hand's on the root or the steering wheel, the driver's on the wheel | `node "hand_r" hangs on "body": a figure's marker like it hangs on the root or "steering_wheel"`; `node "hand_r" does not hang on "steering_wheel", which the driver holds` |
| both feet for each seat | `no node "foot_l", for "seat_driver"` |
| `glass` on the `glass` node and nowhere else | `node "body" has faces of glass: they belong in the node "glass"` |

The extras matter, and Blender drops all of them when Custom Properties is off: a root without its
`m7_chassis_origin`, a needle without its scale, a lever without its gate and a rod without its end
are refused. Without `m7_figure` the figure every car shares sits there, without `m7_outfit` in its
first outfit, and a driver's hand marker that stands on the root is refused without its `m7_parent`.
Without its `m7_contact` a wing that is a node of its own is left out of its wheel's corner. Where
`m7_hidden` disagrees with what the game does, the file's line says so and the run goes on:
`m7_hidden on "roof_lining" is not what the game does`.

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

#### The contact outline

What a car touches walls, poles, rails, parked cars and cones with is measured from its
model file when the file is read: five boxes in the chassis frame (the body, then the four
wheel corners), the height that the body's box is cut in two at, and the height of the
body's front lower edge. The file needs nothing for it but its `body`, its four wheels and
`m7_chassis_origin` on the root. Three marks say what the names do not, in the custom
property `m7_contact` on a node:

| `m7_contact` | The node | For example |
|---|---|---|
| `"body"` | is of the contact body, as `body` is | a bumper that is a node of its own |
| `"corner"` | belongs to the wheel corner nearest to it; one node for each side | a wing that stands off the body |
| `"none"` | does not count | a mirror, a number plate, a mudflap, a trim part |

A node without a mark counts only when it is `body` (or `body_2`, `body_3`, ...).

La Scheggia's four wings are `"corner"`, and her roll hoop is in the `body`. The mirrors, the number
plates, il Camoscio's mudflaps and la Scheggia's exhaust (`tailpipe`) are `"none"`.

- **The body's box** is the bounding box of the contact body. What hangs lowest is the
  underside of the whole box: a mudflap or an exhaust that gives way is better a node of its
  own, marked `"none"`.
- **The cut.** Walls, poles, rails and parked cars meet the body as two boxes where a cabin or a
  roll hoop stands on it: a lower one, and an upper one that is as long and as wide as what is
  above the cut. The height is the one at which the two boxes take up the least room together,
  looked for in steps of 1 cm. A cut that saves less than a tenth of the one box is not made
  (`CUT_SAVES`): a body straight from its sills to its roof, as la Berta's, stays one box. The
  file says nothing about it. The cones know the one box only. The start line says where a
  car is cut.
- **A wheel corner's box** is the wheel's, joined with the nodes marked for it. A car whose wheels
  are drawn at the size of the tyre set fitted (la Peperina) gets the box of that tyre, from its
  radius, its section width (`section` of its tyre set) and the track. The wheels as drawn stand on the
  ground, at 0: what a round tyre reaches below it, drawn about its loaded centre, is taken off; a
  larger tyre than the drawn one reaches below 0 by the difference. Where the middle of the wheel is
  inside the body's box, seen from above, the corner ends at the body's underside. A wheel that
  stands beside the body, or has a marked wing that reaches out of it, keeps its full height.
- **The front lower edge** is the lowest point of the contact body at the nose: within 0.17 m of
  its foremost point, the radius of a cone's base (`cones::CONE_BASE`), ahead of the front tyres
  and between their inner faces. Only the cones read it. Faces are cut there, so a floor or a
  corner of a long face further behind does not decide it. A body with nothing there has its
  underside for it.
- **The size.** No corner of the boxes is more than 3.3 m from the chassis' origin
  (`contact::MAX_REACH`): that is as far as the contact search looks round a car, whichever way
  it lies. The file of a larger car is refused.

Every figure is rounded to the millimetre (a half goes away from zero), so the same file gives
the same outline on every machine. A file that gives no outline is refused, by the name of the
file and of what is missing.

The rule is `model_outline::outline`; the drawn car keeps what it gives (`DrivenCar::outline`), and
the contact, the cones, the timing's nose and the Test Yard's stops read it there
(`CarKind::shape_on`). `cargo test --release -p m7-app -- the_games_cars_have_their_files_outlines
--nocapture` prints the outline of every car on each of its tyre sets.

### The cars made in Blender

`models/` holds the sources of the cars modelled in Blender: the build scripts, the files they
start from and the style rules. `models/build.sh` builds them (below) and each car's README
lists its steps; the results go to `target/models/`, as `KEY/KEY.glb` with the car's
key on the root node. The game reads the whole file of every car, with the driver's markers its
`people` script adds (`models/shared/people.py`). For la Piera a last script of the
car's writes the file as the game reads it today (her roof states joined); it goes when the
reader takes the whole file. A test (`cargo test --profile quick -p m7-app --test model_sources`) holds
`models/`, `assets/cars/`, `assets/models/` and `assets/overrides/` free of `.blend` files and of paths
of the machine a file was made on.

### The model files in the game

The models are built from their sources in `models/`: one file for each car the game drives, in
its folder (`assets/cars/CAR/CAR.glb`), from which its kind is parked too, and one for each vehicle
that is only parked, in its folder too (`assets/cars/bus/bus.glb`). All are in git and read with their
folders at the start; only the figures in the seats are compiled into the game
(`crates/m7-app/src/model_files.rs`). The van's file was once written from code
that is gone: the file is its only source.

Every run draws every vehicle from them, on the desktop and in the browser, read and
checked at the start by the same code as a folder's (`--models DIR`, above); a run's lines
name each by its path, and those that begin `builtin/` are the figures'. A parked vehicle from a
file has the variant the file was written with, in every paint (above): every parked Piera
has the same roof, every Peperina the same livery. The run's first lines say what each file
gave and where a parked car is not the size of its kind's figures or over its budget.

`models/build.sh` builds them with Blender 5.3.1, the `blender` on the path or the one `BLENDER` names (`mise run models`
runs it with the one [mise](#building-from-source) installs):

```sh
models/build.sh                 # every car, tree and landmark; exports in assets/, each with its built.txt
models/build.sh piera lepre     # these cars only
models/build.sh --check         # build all into target/models/ and say which file of assets/ differs
models/build.sh --open paciosa  # build one and open its .blend
models/build.sh --identify FILE # which model a .glb is, its licence, and whether it is the one kept now
```

`models/cars/<car>/built.txt` is written by a build: the Blender that ran, every file the
build depends on (`models/build.sh`, the car's scripts, all the shared steps, its starting
file, and for la Codamozza and la Scatoletta il Camoscio's sources) and the file the game reads, each with its SHA-256. A test
(`cargo test --profile quick -p m7-app built_txt`) holds its lines to the files, so a script changed without a
new build fails, and so does a file changed by hand. The build also writes into each finished file its licence, its key
and its sources' fingerprint, from the card in the model's README ([Card and Identity](../models/README.md#card);
`cargo test --profile quick -p m7-app model_cards`). `packaging/models.txt` lists the
checksums of all of them, and a test holds it to them:

```sh
(cd assets && shasum -a 256 cars/*/*.glb models/people/*.glb)   # its lines into packaging/models.txt
```

A new file shows at the next start; build the game again after a figure's, which are compiled in.
The figures' files (`people/*.glb`, [below](#figures)) are made in Blender and not exported.

They add 1.34 MB to every build (ten files, the figure's among them, 25 December 2026). The web build's size has
not been measured with these files; with the thirteen written from the builders before
them (2.33 MB) and the reader, the release `.wasm` grew by 2.99 MB, from 79.16 to 82.15 MB
(after `wasm-bindgen`, 73.52 to 76.50 MB; gzipped, 17.09 to 17.77 MB), measured in December
2026 without `wasm-opt`.

### What stands in a place

A place's file says what of ours stands there (`m7_scene::placed`;
[the note](superpowers/specs/2026-12-28-overrides-design.md)). The game reads its `places`, its `trees` and its `look`; `ground` and `faces`
are checked and not used yet, which is one line in the log.
The files lie in `assets/overrides/open/` and `assets/overrides/ours/`, by the licence group of what they were drawn from,
and name models and lists of their own part alone. The example is Arco's,
[`assets/overrides/open/arco-castle.ron`](../assets/overrides/open/arco-castle.ron):

| Section | An entry | |
|---|---|---|
| `drawn_from` | a sentence | what the file was drawn from; always there |
| `places` | `label`, `model`, `parts`, `plan` | a landmark: its model's key, its parts, and the ground it keeps clear of trees and of an open map's houses (an outline, may be left out) |
| `parts` of a place | `node`, `at`, `heading_deg`, `seat`, `shown` | the model's node; latitude and longitude; the bearing of the model's north from true north, 0 up to 360; `Ground` (the default) or `Height(m above the sea)`, from −500 to 9,000; `Near` (the default), seen with the near ground alone, or `Always`, as far as 5 km too |
| `trees` | `label`, `list`, `outline` | trees given one by one (`.tsv`) in the place of the tall ones the lidar shows in the outline ([below](#which-trees-grow-where)) |
| `ground` | `label`, `kept_from_far` | ground whose shape the far view keeps: the `.json` of its heights, whose corners are its outline |
| `faces` | `label`, `list` | faces of rock (`.tsv`), for a later stage |
| `look` | `label`, `colours`, `fade_m`, `ground`, `outline` | how the ground looks in an area ([below](#how-the-ground-looks-in-an-area)) |

A section may be left out. A file with a fault is not taken at all: each fault is named with its
entry, and what the RON parser refuses (an unknown field, say) with its line, alone.

The far sheet (`<place>.far.json`) has `columns` by `rows` heights from the south-west node, row by
row from the south, between four `corners` in latitude and longitude. A node's place is its share
of the way between them ([how, step by step](../models/landmarks/arco-castle/README.md#the-place)).
Each cell is cut from its south-west to its north-east corner; a file that says another `cut` is
refused.

**Seen from far** is a part that its place's file calls `shown: Always`: in its lighter version (`m7_lighter`), out to 5,120 m. The ground within 64 m
of it is then drawn from far on 8 m cells of the brick's own heights in the place of 64 m ones (the measured ones, and in a hole of the survey the coarser model's, as near by), so nothing more has to be surveyed or written. It adds triangles (Arco's
castle and its crag about 13,400) and no mesh draw. A part that is small, or among houses, is better left `Near`: at 5 km a pixel of `low` is about 8 m.

**What of the map goes for it** is said in `assets/overrides/osm/<place>.json` (`m7_scene::taken`), since it is drawn on the map: in the
map's own form, a point takes the building whose outline holds it, a line the free-standing walls that run along it. The example is
[`arco-castle.json`](../assets/overrides/osm/arco-castle.json). Such a file may not name a landmark, nor a landmark's file the map's
things, as the two are under different licences. So a building or a wall goes when every point drawn for it lies within 20 m of a solid shape that
stands (our choice; Arco's farthest is 14.6 m), and stays, with a line in the log, when the model does not read, the point
finds no building, or the landmark's foot has no ground in the set. The landmark asked is the nearest one, those that failed too: where that one does
not stand, another near by does not stand for it, and the log names it. At each place of a wall's line it is the same. How far a part is counts from its solid
shapes and from its place's `plan` (where the place has that part alone); of one that failed there are no shapes, so its `plan` says it, or its foot. **So
give a landmark of one part a `plan`**: of a wide one that fails, the foot alone says little. (Of Arco's five parts, which have none, the ring wall by itself failing would
keep nothing, as the tower inside it is nearer; they are one model, and fail together where that does not read.) A places' file that does not read is not known at all. Of a wall the part along the line goes, and with it a piece left over that is shorter than 6 m.

The log says how each part stands: its height, its obstacles, and how many pieces of them lay under the ground and were left out. A
brick waits for the models it needs. Over an address, a file that does not answer is given up 10 s after the first failure
(about 17 s with the pauses between two tries) and left out for that run. To hold a set against the files:
`M7_WORLD=<bricks> M7_LANDMARKS=$PWD/assets/overrides cargo test --release -p m7-app -- --ignored every_selector_of_a_set`
tells every point and line that finds nothing.

### Which trees grow where

Trees stand at the tops the lidar shows, and the code gives each its kind by chance (`join::things::trees`): in woods 12 % cypresses, of the tops
over 9 m 45 % umbrella pines, the rest round; round outside woods; low tops scrub; rows in orchards, pergolas in vineyards. Two files of ours have a say in it.

No tree but a listed one stands on ground steeper than 60 degrees (`WALL` in `join/things.rs`; our choice): no top, nothing that grows where something
flat stands, no orchard's or vineyard's row. The lidar shows a cliff's own height as a tree's where its two models put the edge a metre apart, and a
brick's 2 m ground does not tell that from a tree on a ledge: real ones on a wall go too. The ground is drawn as rock from 48 degrees on
(`STEEP`); between the two figures trees stand on rock. Of the trees round Arco and Riva 2.1 % go by it (13,116 of 625,665), on the coast 0.3 % (735 of 223,240).

**`assets/overrides/ours/trees.ron`** (`m7_scene::tree_rules`) gives areas shares of the kinds (it has two so far, under Arco's castle rock):

```ron
(
    drawn_from: "Our own choice of how a place should look.",
    areas: [
        (
            label: "the olives under the castle",
            kinds: { "olive": 60, "cypress": 10 },
            to_m: { "olive": 6.5 },
            on: Any,
            outline: [(45.9195, 10.8840), (45.9245, 10.8840), (45.9245, 10.8910), (45.9195, 10.8910)],
        ),
    ],
)
```

| Field | |
|---|---|
| `drawn_from` | what the areas were drawn from; always there |
| `kinds` | percent of the tall tops by a kind's name, 100 together at the most. What is left keeps the code's kinds in their proportions, those the area names left out; where the area names them all, its shares are all there is. 0 says that a kind does not grow there. `scrub`, `orchard`, `reeds` and `broom` take no share: a share reaches tops of 3 to 22 m |
| `to_m` | the greatest height of a kind that has a share, over 3 and at most 22 m, by its name; for one that stays small, as an olive. A higher top gets none of that kind, and its share goes to the kinds the code has there, not to the area's others; where that leaves no kind at all, as with a limit on `round` outside woods, the code's own stand there all the same |
| `on` | `Woods` (the default): the tall tops where the map has woods. `Any`: all of them |
| `outline` | 3 to 4,096 corners in turn, latitude and longitude; not crossing itself, at most 60 degrees across. Its sides are straight in the region's metres: one some 40 km long along a parallel lies tens of metres off it |

Where areas lie over each other the smallest that has a say in a tree gives it its kind, whole: a small one of `Woods` in a large one of `Any` gives the trees of its woods their kinds, and those of its meadows keep the large one's. An area moves no tree. One that lies nowhere in the set is named in the log.
A palm as tall as a tall top is a large one: at 22 m its fronds are 8 m long ([the palm](../models/trees/palm/README.md)).

**A list** gives the trees one by one: an entry of `trees` in a places' file names it with its outline. It is a table with tabs between, a first line
`lat lon height kind`, then a tree a line; lines that begin with `#` are comments. At most 20,000 trees. The example is Arco's,
[`arco-castle.trees.tsv`](../assets/overrides/open/arco-castle.trees.tsv).

- In the outline the tall trees of the lidar go, and so does what grows where something flat stands that the map does not have. Low bushes and the orchards' and vineyards' rows stay.
- A listed tree stands where a tall one of the lidar could: not on a road, within 3 m of a house, in water or on what a landmark keeps clear. On ground
  steeper than 60 degrees it does stand, where no other tree may: the list says so, and one that is wrong is put right in the list. Of Arco's 1,602 trees
  1,486 stand, 28 of them on such ground. It is
  0.8 to 22 m high, whatever the list says, as any tree is.
- One outside the outline is left out, and the log says how many. Of two lists whose outlines meet, the one of the later file is a fault.
- A kind without a model in the set is drawn by the code's shape.

The rules are read when a set is opened, a list when a brick that it reaches is joined. Over an address the brick waits for it as for a landmark's model, 10 s from the first
failure and at the same time as for that; then the lidar's trees stay there, with a line in the log.

### How the ground looks in an area

An entry of `look` in a places' file of `open/` or `ours/` gives the ground its colours inside an outline
([the note](superpowers/specs/2026-12-29-ground-look-design.md); [how they are laid on, and what they cost](design.md#the-grounds-colours-by-area)).
The example is the Busa's, [`assets/overrides/ours/busa.ron`](../assets/overrides/ours/busa.ron):

| Field | |
|---|---|
| `label` | for the reader and the log |
| `colours` | six hex digits (sRGB) by name: a kind of ground (`sand`, `grass`, `scrub`, `trees`, `rock`, `paved`, `ballast`, `orchard`, `wetland`, `gravel`), `hill`, the green of slopes, or `steep`, the bare earth of steep ground. `orchard` colours vineyards too. What is not named keeps its colour |
| `fade_m` | how far inside the outline the colours are whole, 0 to 2,000 m; 40 where it is left out |
| `rock` | how steep rock is drawn there ([below](#the-beds-of-steep-rock)) |
| `ground` | the kind of ground that lies there: `Sand`, `Grass`, `Scrub`, `Trees`, `Rock`, `Orchard`, `Vineyard` (since 31 December 2026: a game of before leaves out the whole file that says it), `Wetland`, `Gravel` (a river's bed), `Paved(Asphalt)` or `Paved(Stone)` (setts). `Paved(Gravel)` is a fault for now: a gravel yard is not built yet |
| `outline` | 3 to 4,096 corners in turn, latitude and longitude; not crossing itself, at most 60 degrees across |

An entry has colours, rock, a kind of ground, or more of them than one. Where areas lie over each other the smaller has the word. A name given twice is a fault.

**A kind of ground** is laid over what the map has there, and everything follows by the join's own rules (`join::kinds`):

- The colour, the grip and the soil are the kind's. No tree grows on sand, an orchard has rows, a vineyard pergolas, and ground steeper than 48 degrees is rock whatever an area says.
- Paving is a paved square, as a car park of the map is, wherever it lies: asphalt or setts under the wheels, level with a street that runs into it, from whose
  edge it goes over to the ground within 5 m, and on the ground as measured where none is near. Its asphalt is drawn as dark as a road's; the map's own squares and car parks keep their paler paving.
- It takes nothing of the map away: houses, walls and roads on it stay. A car park of the map that lies wholly under an area is gone; one covered in part
  stays, all of it.
- No tree stands on paving or within 2.5 m of it, a listed one neither. Within 9 m of it a road has no holding wall of the game's own, as at a junction:
  on a hillside keep it farther off.
- A strip of ground less than 3 m wide left between it and other paving may be drawn as asphalt, as beside any junction (`SceneTerrain::paving_hole`); under a
  wheel it stays the ground it is.
- Paving 250 m wide or more is paved ground alone, pale and with less grip, and a line in the log says so. Paving that holds open water, by the map's
  lakes and coast, is left out with a warning.
- From far the ground has the kind at its nodes, 16 m apart.
- It is read when the game starts: a changed one waits for the next start, and the log says which file.

To try colours: `7m --scene world --overrides assets/overrides`, and save the file. The ground shown is built again near and far, and
each part keeps the old colour until its new one is there. A file that does not read keeps what it gave before. An area that lies nowhere in the set, nor beside it, is named in the log once.

Two things to know: a look in a file of `osm/` is not read by this version (an outline drawn on the map would belong there), and a game older than this
refuses a places' file with a `look` whole, so an area's look is best a file of its own.

`tools/test-made-up-area.sh` holds the made-up area's blue meadow. The timings behind the figures in `design.md` are `what_an_area_costs` (`M7_WORLD`, `M7_AT=45.919,10.885`) and
`how_long_a_saved_colour_takes` (`M7_LOOK_SET`, a set whose `overrides/` may be written to), both `--ignored`, in an `alone` slot.

#### The beds of steep rock

`rock: Layered(slant_deg: 33.0, falls_to_deg: 261.0)` in an entry of `look` sets how steep rock is drawn inside its outline
([the note](superpowers/specs/2026-12-31-rock-faces-design.md); [how it is drawn](design.md#the-beds-of-steep-rock)). A change saved while the game runs is
drawn as a colour's is. Steep rock in no such outline is drawn plain. What is left out has its default:

| Field | default | |
|---|---:|---|
| `thick_m` | 18 | the height of a thick bed, now and then among thin ones: 0 for none, or 6 to 18 m (our choice of bounds; a bed is 6 m high on the mean). With 0 all beds are laid out nearly alike in height, 4 to 8 m, before thin ones give way to a thicker one here and there, and their ledges have the same share of each. Any other value, a low one too, makes the beds uneven, and their ledges' share with them: at 6 many of the others are higher than the thick one |
| `slant_deg`, `falls_to_deg` | 0, 0 | how far the beds lie aslant, 0 to 60, and the bearing they fall towards, from the north of the region's metres, which is within about a degree of true north (0.9 at Arco). The slant is measured from the outline's first corner: another first corner moves the beds up or down |
| `jagged_m` | 1 | how far an edge goes up or down in small teeth, 0 to 5 m; in blocks it goes twice as far |
| `lift_m` | 0 | how far the beds are moved up the face, −500 to 500 m: to have a ledge where a photograph shows it |

The defaults are by eye. What the rows cost a brick is `what_a_bricks_pictures_cost` (`M7_WORLD`, `M7_AT=45.925,10.886`), `--ignored`, in an `alone` slot. Beds do not fade in: a place has those of the smallest area that holds it and gives some, so an outline
is best drawn over ground that is not steep: across a face the lines of the two sides break off along an upright seam, and the log names the area once with a place on it. A game older than this refuses a file with `rock` whole.

### Landmark model sources

`models/build.sh arco-castle` builds [Arco's castle](../models/landmarks/arco-castle/README.md)
from `models/landmarks/arco-castle/`, writes its `built.txt`, and keeps its GLB in
`assets/overrides/open/models/`. `landmark_models` reads such a file with the cars' own reader: the root
by the key, `solid_<part>` or `solid_<part>_<n>` the upright convex shapes a car is to hit (one less
than 10 cm tall is refused), the
node a part names as `m7_lighter` what is drawn of it from far, every other node a part, none of
them by the key's own name. What else it refuses, and what it takes from a surface, is in
[models/README.md](../models/README.md#landmarks). A shape's sides are a car's obstacles, but not
where they lie inside another shape of the part, and a shape 40 cm thick or less is one line of its
own thickness (`placed::obstacles`; [why, and what they cost](design.md#landmarks-from-files)). Its tests read the castle from disk and hold
the shapes to the drawn walls; `landmark_drive_tests` scrapes a car along them, each ninth joint in the suite and all of them with `--ignored`. The landmark is
not compiled in. Its tree and cliff TSVs
are lidar survey outputs and lie beside its place's file.

The landmarks of the coast are built the same way, a folder with `build/001-build.py` each, into
`assets/overrides/open/models/` and `assets/overrides/ours/models/`
([every placed model](../models/README.md#placed-models)). `placed_models_tests` reads them with `landmark_models` and holds
their counts; a new one joins its list. It also reads every places' file of `assets/overrides/` and holds what each names to
the files of its part. `models/landmarks/compare.py` lays those
sized on the lidar over it.

### Figures

A figure is the driver or a passenger of a driven car: one file, `people/NAME.glb`, for every
car. Every driven car has a driver, whose place is in the car's file (the plan is
`docs/superpowers/specs/2026-12-23-car-figures-design.md`). The code is
`crates/m7-app/src/figure.rs`, and what a figure must have and may measure is one table,
`figure_contract::CONTRACT`.

The game's figures are in `assets/models/people/` and compiled in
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
  12 cm down: the cushion. (An assumption: the six files have 3.4 to 11.8 cm, 29 December 2026,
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

A **race** on the real roads is a file and nothing else ("The races' files", below). Every
challenge on the lot is one entry of the table in
`crates/m7-app/src/challenges.rs`, for its ground is built in code: its `Place` (the key the best times are saved under)
and its `PlaceDef`, written in the place's own module (`circuit::PLACE`,
`test_yard::PLACE`): its name, the words of its cards and readout,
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
lists the lot's challenges; the races stand before them, each as its own file says (`races::Loaded::entry`), and need no
line here. An entry gives its id (the key of its saved times and its file, `<id>.json`), its
name, type, ground (`lot` or a baked scene's key), length and description, and the two
marks that stand at its start before it is accepted: the start box (`start`: its middle
and the run's way) and the flag (`flag`: its pole and the way its cloth flies). On the
earth a point is a latitude and longitude and a way a compass bearing (`heading_deg`); on
the lot a point is the lot's metres and a way a car's yaw (`yaw_deg`). Nothing of a
challenge is baked into a scene: an entry's box and flag stand only where its course is
built on the ground (`course_run::built`, the courses the run reads; an entry with no
course file has none), drawn by one path on every ground (`world::spawn_start`): on the
lot and its deck at sea the loop's and the yard's box stands where the list's `start`
puts it, of the size its file gives (`circuit.json`, `yard.json`), and a race's
where its file's `box` does. Every
run is judged by its own file's box: the list's is drawn only within 0.5 m of it
(a test checks the game's own list), and a box moved further in a copy is named in the
log and the file's drawn instead. A copy in the user's folder, `challenges/list.json`, is
read instead at the next launch; a copy that does not read is named in the log with its
line and field, and the game's own list is used. With `7m --watch-challenges` the game
reads the copies of the list and of the challenges' files again a second after they are
saved (`challenge_watch.rs`): the list is taken in (`challenge_list::reload`), a race's file
(`races::take_in`) is checked against the ground the car is on, and the painted
boxes, the flags and the course's marks move to where the files now put them; a lot file
is checked against its ground (`challenge_file::reload_lot`) and the lot's starts are
drawn again, on the lot and on its deck in the bricks (`world::redraw_lot_starts`). What is
built from the list and the files is kept per reading of them
(`challenge_list::generation`, `file_generation`). A copy that does not read keeps what
is there, is named in the log with its line and field, and is tried again at its next
save. A timed run under way is not changed: the change waits until it is over. The list
is also read by the globe (a ring at every challenge whose run the side shown holds) and the records
pane (one table of every challenge; Go to any one's box, on its scene: `course_run::go`, which puts the car down with `Sim::put_in_box`, as the globe's landing in a box does).

## The Scrub Loop's and the Test Yard's files

The lot's two courses are data files, `assets/challenges/circuit.json` and `yard.json`,
built into the game (`challenge_file.rs`) on the
lot's frame (`"frame": "lot"`): a point is the lot's metres and a way a car's yaw
(`yaw_rad`), written so that it reads back to the bit. Each gives the name and the
readout's words (the readout and the cards still take theirs from the table of timed
places, `challenges.rs`), the bounds, the start box (its middle, turn and size), its line and the
gate's posts, the START board, the checkpoints in order (a gate, a ring, a figure of
eight, a stop box or line, a parking bay, with the lines that judge a shortcut: `entry`,
`near`, `alt`, `alt_near`; checkpoints of one name in a row are one station), the
finish, the cones, the restart key's home, the `--at` points (`starts`), the R key's
ways (`r_ways`), how their ground is judged (`lie`) and anything more R keeps clear of
(`keep_clear`). The code keeps what judges a run (`courses::Run` and the check kinds).

What is the ground's comes from the ground (`courses::place_ground`): an R way named by a
key the ground has (the loop's `A` and `trial`) is the ground's own centre line, and
points given with it must be those to a millimetre; a way the ground lacks (the yard's,
round its tasks) carries its points and the step its spots are taken at (`every_m`). The
loop's trees and stones and the yard's parked cars, which R keeps clear of, are the
ground's too, which is code, on the lot and on its deck in the bricks.

A copy in the user's folder (`challenges/circuit.json`, `challenges/yard.json`) is read
before the built-in one; a copy that does not read, gives a way its ground does not fit,
moves the gate's posts off the ones standing, or has no START board on the box's far edge
is named in the log and the game's own file is used. With `--watch-challenges` a
saved copy moves the box (its paint and the START word before it with it), the board,
the lines, the home and R's spots a second later; the yard's and the loop's own ground
paint stays, being the ground's. The
lot's cones are part of its physics and are placed once a launch: a copy that moves, adds
or takes away a cone is refused, and its `--at` points are taken at the next launch.
`challenge_file::tests::the_lot_files_agree_with_their_ground` checks the game's own files
against the ground drawn in code (the loop's gates and posts, the yard's tasks, cones and
box), and the lot's hashes (`lot_guard_tests`) that the courses are the ones driven
before.

## The races' files

A race on the real roads is one file, `assets/challenges/<id>.json`, and the file is all there is of it: `build.rs`
builds every file of that folder into the game, and one with `"type": "race"` is a race (`races.rs`; the reader is
`race_file.rs`). Its row in the records with Go, its ring on the globe, its `--at` names, its start box, flag and board,
its gates, splits, cones, best times, ghosts and its course map come from it. No code names a race.

A file dropped into the player's folder, `challenges/<id>.json` in the data folder (`M7_HOME` when set), is a new race
at the next start; one with the id of a race of the game is driven in its place. With `--watch-challenges` a file saved
there is read a second later. The smallest race:

```json
{
  "id": "a-to-b", "type": "race", "frame": "earth", "name": "A - B",
  "start": {
    "box": {"at": [38.0, 14.0], "heading_deg": 90.0},
    "clock": {"at": [38.0, 14.0001], "heading_deg": 90.0}
  },
  "steps": [
    {"name": "Half", "cross": {"at": [38.0, 14.005], "heading_deg": 90.0}},
    {"name": "B", "cross": {"at": [38.0, 14.01], "heading_deg": 90.0}}
  ],
  "ways": [101, 102]
}
```

| field | what it says |
| --- | --- |
| `id` | small letters, digits and `-`; the file's name; the key of its `--at` and, without `saved_as`, of its times: never renamed. Not `circuit`, `yard` or `list`, the other files of the folder |
| `name`, `description`, `ground`, `length_m` | shown only |
| `start` | `box` (middle and the way out; 6 m by 6 m), `clock` (the start line), and if given `name` (its `--at` word), `flag`, `board` |
| `steps` | the lines in order; the last is the finish. Each has a `name`, no two the same, and `cross` |
| `cross`, `clock` | the line's middle `at`, the way it is driven (`heading_deg`), and if given `width_m` (else 28 m, at most 60), `either_way` (the finish counts both ways), `posts_m` (how far left and right the gate's posts stand, at most 30 m each; else beside the road). The heading is within 60 degrees of the street's |
| `ways` | the OpenStreetMap numbers of the streets the race drives, in any order; more than it needs do no harm |
| `ways_in` | other ways to the finish: a `name` and `ways` each |
| `towns` | stretches where any street will do: `name`, `from`, `to` (a point, `"start"` or `"finish"`), `reach_m` |
| `cones` | the route hints, a point each |
| `costs`, `score` | what the game does today and nothing else: resets 10 s, cones 0 s, a missed split no result, score `"time"` |
| `saved_as` | the key its times are saved under, where that is not the id: keep it in a file that stands in for one of the game's; a copy of one of the game's races under another id has it left out, and its times to itself |
| `same_as` | an earlier version whose times stay current (below) |

Points are a latitude and a longitude, headings compass degrees. The file has numbers of streets and points of ours: no
line of the map is copied into it. The game finds the route when the race's ground opens (`race_route.rs`): it reads the
streets named in `ways` from the bricks' maps, joins them where they meet, goes the shortest way over them from line to
line, one-way streets as they run, and lays it smooth. A line lies across its street at its point; a line whose point is
off every street of the race, a street the bricks do not have, a gap between two of them or another start box is refused:
the log names the file, its line and the field, and that race is not offered. The others are.

Several races may share a road. The start box the car stops in decides which one is on: its course is drawn, its cones
stand, its readout shows (`course_run::here_of`).

The **version** is a fingerprint of what is driven and judged (the box, the lines, the cones, the cost of a reset), not of names, words or the list of streets.
Times belong to a race (its `id`, or `saved_as`) and a version. `same_as` names an earlier version that drives the same course, with the
fingerprint of the file it was written for (`for`), so that a later change of the file ends it by itself. The coast
race's file was rewritten in this form on 28 December 2026 and names the version before: its lines were
compared and lie within a fifth of a millimetre of the old ones. In its rows of cones the wall of the club block
stands for four, and two moved by 0.06 and 0.23 m; lines, ways and costs are the same and the way left open is too, so the times stay.

**The race editor** (`course_map/editor.rs`, the hand, the list and the keys; `race_draft.rs`, the race being made and
its route) writes such files. The draft is a race as its file has it (`race_file::written`), with which of its lines
are there and which a hand turned, kept in `race-draft-<region>.json` in the data folder at every change. Its route is found on a
thread beside the game at each change (`race_draft::lay`: the streets named stay while they lead from line to line, else the
shortest way over all of them). A try takes it in under the id `draft`, which no file may have; the run notes where the car went
(`course_run::Runs::tried`), and `race_draft::driven` finds the streets of that. A street's number is the whole street's: a way
round between two crossings with the same street needs a split on it, and the try's card says so. How a try ended is
`results::TryEnd`, and its card `results::try_card`: `Editor::next` says the next step on the map, the card at the finish. Saving (`races::save`) writes
`challenges/<id>.json`, the id made from the name; it refuses the ids of the game's races, and keeps a file that is not
the one the draft was opened from or saved as beside it, `<id>.old`. The race `draft` goes when the map is next closed
without a try, or another race is gone to. A saved race has the points put down, the numbers of its streets and the player's words alone
(`a_race_made_is_tried` holds it). No street's name is put in either: the start is "Start" until the player names it.

What this does not do yet: laps on the roads (the file has no field for them; one would come beside `steps`), tasks other than lines, and a new challenge on the lot from its file alone (its
ground, what stands on it and its walls are code: `AGENTS.md`, "Adding a challenge").

Drafts are kept in
`assets/challenges/drafts/`, which the game does not read; try one from the player's folder. When one is taken over it
becomes the race's file without a `same_as` (it is another course: old times are not its). Two tests, run by name, help to make one:
`a_script_drives_the_whole_run_and_touches_no_cone` drives the course with the car's physics and the cones out (seven
minutes; `M7_FROM=24000` starts there and `M7_TO=24300` ends there, in metres; `M7_CAR=camoscio` takes that car, its
4x4 lever in, which gets out of the box by itself: `M7_FROM=0`; `M7_WAY=1` goes into the town by the second way), and
`write_the_ground_round_places` writes the ground round places as JSON (`M7_ROUND`, `M7_OUT`; map data, so it stays
out of the repository) for `tools/cone-rows.py`. That script reads a notes file of the course map and proposes a row
of cones for each side street with a "pins" note: straight, from edge to edge, 1.8 m apart at most. A note whose
street it cannot tell is named, with the reason; `--street` and `--also` say which street is meant. The steps are at
the head of the script.

A rebake from the same map data needs no new
file: the route is found again on the new bricks.
Only new map data (way numbers that
change) or a moved building beside a gate can make the file stale: with `M7_WORLD` set, `road_bricks_tests.rs` checks on
that set that the board, the gates and the cones fit it, that every line is drawn (each for every race), and (a known fault today, so ignored)
that the start box is on asphalt. `road_course_tests.rs` drives a made-up course: each split and the finish timed, the
rules of a reset, a wrong turn and a line crossed backwards:

```sh
cargo test --release -p m7-app road_course -- --nocapture
```

The marks on the road (`course_view.rs`: the bands, the gates) and the route hints
(the file's `cones`: rows across the side roads meeting the run, out only while a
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

## A wheel that comes and goes

`arrival.rs` takes a controller from being plugged in to driving: it gets ready (what it reports is not the driver's), is ready
(it may be set up), and drives. Every connection begins again, also the two a G29 makes as it changes its mode. The times
and thresholds are at the top of the file, each with its basis; most are assumed. What being unplugged does to the game is one constant there, `UNPLUGGED`.
`ffb/writer.rs` sends a wheel nothing before it is ready, then its range, and once it drives its own spring off and the force from zero; a wheel
that is there as the game starts gets "no force" at once.

At the first set-up the writer starts `ffb/helper.rs`: the same program with `--wheel-helper`, as a process of its own that
hears from the writer ten times a second down a pipe. If the pipe closes without a goodbye, or is silent for a second, it opens the wheel
and leaves it clean. Runs that read no controller (a hidden window, `--screenshot`, `--shots`, `--bench`) and those with `--no-ffb` open no wheel and
start no helper. `ffb/leaving_tests.rs` really ends a process in each way (quit, panic, abort, kill, a thread that hangs) and reads from a
file what the wheel was left with. The tests run on macOS and Linux; on Windows the helper has not been tried.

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
7m --ffb-trace lap.csv                  # replay into the fake wheel, general default settings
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
force feedback on, the ramp included, and the G29's peak torque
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
saved settings (its defaults if none are saved) and its steering binding's invert from `controls.json`. It sleeps 2 ms a
step, so it runs at about the drive's own pace, slower where the system's sleep is
coarser. It refuses if the wheel's force feedback is switched off in the game, and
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

A browser version (WebGL2; the parking lot, keyboard and gamepad, no
force feedback) is built by hand with a script, not in CI:

    rustup target add wasm32-unknown-unknown
    cargo install wasm-bindgen-cli --version <the wasm-bindgen version in Cargo.lock> --locked
    web/build.sh
    python3 -m http.server 8080 --directory web/dist   # then open http://localhost:8080/

`web/dist/` holds the page, the JS, the wasm and the cars' files (`cars/`), which the page fetches
before the game starts. It drives the parking lot: the world scene's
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
backend (`devices.rs` adds both readers): it polls Apple's GameController framework each frame and writes Bevy's own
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
