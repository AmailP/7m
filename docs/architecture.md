# 7m: architecture

How the workspace is put together, drawn as C4 views (context, containers, components,
and one dynamic view of a frame), followed by a review: what holds up, and what to change.
The model and its figures are in [design.md](design.md); building, tools and options in
[developing.md](developing.md).

The diagrams are Mermaid flowcharts, which GitHub draws in place. Mermaid's own C4 diagram
types are still marked experimental and lay out poorly, so the C4 levels are drawn as
flowcharts with the C4 conventions: boxes for people, systems and containers, a dashed
edge for what lies outside, labelled arrows in the direction of use.

Line counts and module lists are as of main `0c56ad88` (30 December 2026), tests and comments
included; they are there to give a sense of scale and will drift.

## 1. System context

Who and what the simulator touches. The map data never reaches a player directly: scenes
are baked offline and shipped as release assets.

```mermaid
flowchart LR
    driver(["Driver / owner<br/><i>keyboard, gamepad, wheel, touch</i>"])
    ai(["AI assistant<br/><i>MCP client</i>"])
    sim["<b>7m simulator</b><br/>sim-level car physics on real roads<br/>(two scenes: the parking lot with its practice areas,<br/>and the world, real roads), with timed runs<br/><i>macOS · Linux · Windows · iPad · web</i>"]
    wheel["Racing wheel<br/><i>HID device</i>"]
    rel["GitHub releases<br/><i>the scene pack, listed in<br/>packaging/bricks.txt</i>"]
    data["Map and elevation data<br/><i>OpenStreetMap, lidar terrain models<br/>(two regions), a technical map's houses and heights, orthophotos</i>"]

    driver -- "drives, runs against the clock,<br/>tunes setups, leaves notes" --> sim
    ai -- "setup commands (through m7-mcp)" --> sim
    sim -- "force feedback" --> wheel
    rel -- "scene bricks, in every package" --> sim
    data -. "baked offline, one baker per licence" .-> rel

    classDef ext stroke-dasharray: 5 4
    class wheel,rel,data ext
    style sim fill:#ffe600,stroke:#111,color:#111
```

## 2. Containers

Ten crates: two programs a player runs (`7m`, `m7-mcp`), two developer tools (the bakers `m7-osm`
and `m7-open`), and the libraries under them. Dependencies go one way, game → scene → physics; nothing points back up.

**Every file a tool of ours writes holds sources of one licence group.** So the data goes one way too:

```
LiDAR -----------------\
Surveyed map (CC) ------\
Houses' outlines (CC) --\
                        >--> CC Baker ----> open/ (CC)  --\
Overrides of the lidar-/                                   >--> V12 Bricks --> Scene Packager --> ScenePacks
Overrides of the map --\                                  /         \                                  /
                        >--> ODbL Baker --> osm/ (ODbL) -/           \--> Scene Loader (the game) <---/
OSM -------------------/
```

The **ODbL Baker** (`m7-osm`) takes OpenStreetMap. The **CC Baker** (`m7-open`) takes the lidar, the outlines of houses of
open technical maps, and where no lidar was flown the heights of a surveyed map with the coarse model. What we measured or drew
ourselves goes to the baker whose source it overrides, in that source's form (`packaging/inputs/`: `osm-edits.json` for the map, `open-rules.ron` for the ground). No arrow joins the two, and none leads from the bricks back into a
baker; the two folders first meet in the game. The packager copies bricks folder by folder.

A set of bricks has a third folder, `metadata/`, which passes both bakers by (and a fourth, below):

```
assets/metadata/ (ours) --> m7-metadata --> metadata/ (ours) --> the game
```

| Folder | What is in it | Written by | Licence |
| --- | --- | --- | --- |
| `osm/` | the map | the ODbL Baker | ODbL 1.0 |
| `open/` | the ground, measured or made from a surveyed map, what stands on it and open technical maps' houses | the CC Baker | the sources' (CC BY) |
| `metadata/` | what we choose for the game: where a car starts in a place, where a ground of the game's own stands | `m7-metadata`, from `assets/metadata/` | the game's own code's |
| `overrides/` | source files the game puts over the bricks when it draws them: models, and what stands where in a place. Today it draws every kind of tree, ten, from its model, says which grow where, and draws the landmarks, which a car hits too, and the ground's colours, its kinds and the beds of its steep rock by area | `m7-overrides put`, a copy of `assets/overrides/` as it is | by its part: `osm/` ODbL 1.0, `open/` and `ours/` the game's own code's, `open/` with the credits of the surveys and maps it was read in |

The first two are apart because their licences do not mix. The third is apart because of what it is: a choice of ours,
of neither the map nor the heights, which can change without a bake. The map's content (lines, outlines, tags) stays out of
it: a start names its place by the plain name and a point near it. It holds `starts/` and `grounds/` (a file for each level-5 cell with any); another
kind of file gets a folder of its own beside that. It lies in the set, and the game's one reader takes it from a folder, a zip or an address, so
a place put online later has its start in games already installed. A set without it is whole: each car starts on the road nearest the place.

The fourth folder, `overrides/`, passes the bakers by too ([design note](superpowers/specs/2026-12-28-overrides-design.md)):

```
assets/overrides/ --> m7-overrides put --> overrides/ --> the game (world_fetch, world_store, overrides)
```

It has three parts, `osm/`, `open/` and `ours/`, one for each group of licences, so that no file mixes two. Nothing
is baked: the game reads the source files themselves, and reads them again when they change in a folder on this disk.
Each part has a `files.txt`, the list of its files with their sizes and checksums, because an address cannot be
listed; the names, the lists and the checks are `m7_scene::overrides`. The game takes from it the models of the kinds of
tree, one for each of the ten in `ours/models/`, and the landmarks: their models, the places' files that say where they stand,
and in `osm/` what of the map goes for them. Of the same files it takes the trees given one by one, the ground's colours by area, its kinds and the beds of its steep rock, and from `ours/trees.ron` the shares of the kinds of tree by area. A place's ground and faces are read and not used yet. A set without the folder is whole and is drawn from code. No baker names the folder and no
program has a file of it compiled in (a test of `walls.rs` holds both).

The game reads the four folders of format v12 and nothing else: a set of an older format is refused by name.

`osm/` holds what the map says and no more: no width by class, no junction, no triangle. The game applies the rules in
the join (`m7_scene::join`), in this order for one brick:

| Module | From | Makes |
| --- | --- | --- |
| `houses` | both folders, of the brick and of those beside it | the houses in use: the map's, or the open technical map's where a cell of level 14 has none of the map's; every later step takes them as the map's. Once the streets are laid out, an open house is cut along the edge of the paving it reaches onto |
| `kinds` | the areas of ours that give the ground a kind (`Records::kinds`) | one more piece of the map's land each, after all the map has there; an orchard of ours has its own rows alone; paving of ours is a paved square of the plan too, with a street into it or without |
| `land` | both folders | the finished ground, the sea |
| `laid` | the map of the brick and of those beside it | the roads in plan: smooth lines, widths, pavements |
| `meets` | the roads in plan | the junctions in squares of 32 m, each made by the one brick whose cell holds its middle, and their paint |
| `roads` | the roads in plan and the ground | heights, decks, tunnels, walls, the junctions' surfaces |
| `seat` | the houses, the roads, the ground and the walls that stand | the ground before and under a house beside a road, cut down to the road's level, not behind a wall of the map that stands between, nor, for an open house, across its street; last, every house's walls go down to the lowest ground beside it |
| `held` | the roads, the ground, the railway and the houses | which of the map's walls stand, with the ground before them level with the road (`things::walls`, before the junctions are made of that ground); then retaining walls where no bank of earth fits |
| `clear` | the finished paving | walls and rails, cut where they would stand on it |
| `things` | both folders, the roads | houses (rows where the house's tag says so; from the lidar in the areas the ground names), walls, bollards, culverts, trees, rails, land cover |
| `signs` | the map, the roads | signs and what they say |
| `far` | both folders, the areas of ours | what is seen from far |
| `platforms` | `open/` | the level platforms a rule puts there: outline, top, thickness, surface |

`world_folders::Folders` (in `m7-app`) reads the files for it. A brick needs the pieces of junctions that its neighbours
own; those are made from the neighbours' files, without building them, and kept, or waited for where the
neighbour is being joined itself. So no brick depends on which others are loaded. Work whose parts need nothing of each
other (junction squares, houses) goes over several threads (`side`), one after the other in a browser.

What holds the wall ([design note](superpowers/specs/2026-12-25-sources-apart-design.md)):

- each folder's form (types, writer, reader) is a crate of its own, `m7-osm-format` and
  `m7-open-format`, over `m7-cells`, which holds only what has no source; a baker depends on its own form, the
  game on both and on no baker (`crates/m7-cells/tests/walls.rs` reads `Cargo.lock`);
- a baker reads files only through `m7-inputs`: an input folder of its own, each file on a reviewed
  list (`packaging/inputs/osm.txt`, `open.txt`) with its source, licence, origin and checksum, and of
  the form its folder is said to hold, by content. Anything else stops the bake;
- a baker names no source, file or place in its code (a test holds this): which sources there are,
  under which licence, and what each folder holds is described beside the lists
  (`osm-sources.ron`, `open-sources.ron`), and what it does otherwise than by default in one place stands in a rule file of its own
  (`osm-edits.json`, `open-rules.ron`); all three are given to the baker at each run, and what a rule says is in the bricks; where a GeoTIFF lies, its coordinate system, its scale
  and its no-data value come from the file.

```mermaid
flowchart TB
    driver(["Driver + wheel"])
    ai(["AI assistant"])
    rawosm[("sources/osm/<br/><i>the map's files,<br/>not in git</i>")]
    rawopen[("sources/open/<br/><i>elevation files, outlines<br/>of houses, a surveyed map,<br/>not in git</i>")]

    subgraph ws["7m workspace"]
        direction TB
        game["<b>7m</b> (m7-app)<br/>Bevy + egui game: window, input, views,<br/>HUD, audio, force feedback, Sim core,<br/>control channel"]
        mcp["<b>m7-mcp</b><br/>stdio MCP server, serde_json only"]
        scene["<b>m7-scene</b> (lib)<br/>the scene in memory,<br/>the join of `osm/` and `open/`,<br/>SceneTerrain, the ground set, shapes"]
        osm["<b>m7-osm</b> (lib + bin)<br/>the ODbL Baker"]
        open["<b>m7-open</b> (lib + bin)<br/>the CC Baker"]
        inputs["<b>m7-inputs</b> (lib)<br/>the door to an input folder:<br/>lists, descriptions,<br/>checksums, content"]
        fosm["<b>m7-osm-format</b> (lib)<br/>osm/: types, writer, reader"]
        fopen["<b>m7-open-format</b> (lib)<br/>open/: types, writer, reader"]
        cells["<b>m7-cells</b> (lib)<br/>S2 cells, regional frames,<br/>object files and lists"]
        ctl["<b>m7-controls</b> (lib)<br/>devices' input shaped into<br/>a car's controls; knows no car"]
        files["<b>m7-files</b> (lib)<br/>the player's folders, the files<br/>in them, data files read,<br/>the local time"]
        phys["<b>m7-physics</b> (lib)<br/>f64; reads a car's file<br/>FEM frame, linkages, tyres, driveline,<br/>turbocharger, RK4"]
        carfiles[("assets/cars/&lt;key&gt;/car.ron<br/><i>each car's physics</i>")]
        bricks[("assets/world/v12/<br/><i>scene bricks: the release's pack<br/>(packaging/bricks.txt), or online</i>")]
        user[("User folder<br/><i>controls, setups, car.json,<br/>best times and records,<br/>telemetry.csv, notes;<br/>web: localStorage</i>")]
    end

    driver -- "input / force feedback" --> game
    ai -- "MCP, JSON-RPC over stdio" --> mcp
    mcp -- "JSON lines, TCP 127.0.0.1:47777<br/>(only with --control)" --> game
    browser(["Browser, phone or tablet"]) -- "HTTP: tuning page, live status<br/>(--control; --control-lan for the network)" --> game
    game -- "loads Scene, SceneTerrain;<br/>draws the ground set's chunks" --> scene
    game -- "Car::step at 1 kHz" --> phys
    scene -- "implements Terrain" --> phys
    scene --> cells
    osm --> fosm --> cells
    open --> fopen --> cells
    osm --> inputs
    open --> inputs
    rawosm --> osm
    rawopen --> open
    game -- "reads" --> bricks
    phys -- "reads" --> carfiles
    game -- "RawInput, CarSide" --> ctl --> phys
    ctl --> files
    game --> files -- "reads / writes" --> user

    style game fill:#ffe600,stroke:#111,color:#111
    style scene fill:#ffe600,stroke:#111,color:#111
    style phys fill:#ffe600,stroke:#111,color:#111
```

| Container | Kind | Depends on | Size |
| --- | --- | --- | --- |
| `m7-physics` | library | `nalgebra`, `serde`, `ron` | about 13 000 lines |
| `m7-files` | library | `serde_json`, `web-sys` (web: the browser's storage) | about 1 100 |
| `m7-controls` | library | `m7-files`, `m7-physics` (what a controller gives: `Controls`), `serde_json`, `bevy_input` and `bevy_ecs` (the keys' names, a seat as the engine keeps it), `web-sys` (web: which computer) | about 9 300, nearly half of them tests |
| `m7-cells` | library | `miniz_oxide` | about 1 900 |
| `m7-osm-format`, `m7-open-format` | libraries | `m7-cells` | about 2 000 together |
| `m7-inputs` | library | `ron`, `serde` (the sources' description) | about 660 |
| `m7-osm` | library + `m7-osm` | `m7-cells`, `m7-osm-format`, `m7-inputs`, `serde_json`; a test holds these lists | about 2 500 |
| `m7-open` | library + `m7-open` | `m7-cells`, `m7-open-format`, `m7-inputs`; `tiff`, `flate2`, `ruzstd` and `weezl` (GeoTIFF: numbers, compression), `proj4rs` and `crs-definitions` (coordinate systems), `ron` and `serde` (its rule file) | about 5 900 |
| `m7-scene` | library | `m7-physics`, `m7-cells`, `m7-osm-format`, `m7-open-format`, `serde`, `serde_json`, `ron` (what stands in a place), `miniz_oxide` | about 25 000, of which the join (`join/`) about 7 700 and the ground set (`ground.rs`) about 3 600 |
| `m7-app` (`7m`) | binary | `m7-controls`, `m7-files`, `m7-physics`, `m7-scene`, `m7-osm-format`, `m7-open-format`, Bevy, egui, `hidapi` (native), `libm` (force feedback's maths, pinned), `ctrlc` (native: stopping a trace replay's force), `keepawake` (macOS, Windows, Linux: the screen kept on), `wasm-bindgen` (web), `winresource` (build script: the icon in `7m.exe`), `miniz_oxide` (the ghosts' files), `gltf` (reads car models from GLB files); `gilrs-core`, under Bevy's gamepads, is the copy in `vendor/` (below) | about 204 000, nearly half of them tests |
| `m7-mcp` | binary | `serde_json` | about 380 |

`m7-mcp` shares no code with the game, only the control channel's protocol: it reads and
writes no files and keeps no state of its own.

**One library is a copy.** `vendor/gilrs-core` is gilrs-core 0.6.8, the reader of gamepads and
wheels under Bevy, with one correction of its own project's that is in no release yet: without it
the d-pad of a wheel with 16 buttons or more never reaches the game on macOS. The workspace's
`Cargo.toml` puts it in the place of the published crate (`[patch.crates-io]`). The copy goes at
their next release: update the crate, delete the folder and the entry. What was changed, and why
it is a copy, is in `vendor/gilrs-core/README-7m.md`; its licence texts are beside it.

### The format of our data files

A data file of our own is RON. It takes comments, so a figure has its basis beside it, and it
writes a choice (`Tyres`, `Ground`) as the code names it. Another format has one of these reasons:

- **The form is somebody else's:** OpenStreetMap's JSON for what we add to the map or take from
  it, glTF, Cargo's TOML, the workflows' YAML.
- **It is a long table:** TSV.
- **A program writes it, or one in another language reads it:** JSON, as the Python scripts read
  no RON.
- **It is a player's own:** what the game saves for them (settings, setups, races, times) is
  JSON, and the files they have go on being read.

Written before this rule, in JSON without such a reason: `assets/challenges/`,
`assets/controls/`, `assets/wheels/`, `assets/beams/`, `assets/metadata/`, `assets/lamps.json` and
`assets/quality.json`. The first three share a reader with files of a player, so a change of
format there goes on reading JSON too.

## 3. Components of the game

The modules of `m7-app` fall into five groups. The simulation core in the middle runs without
a Bevy app: it is the same code the window, the self-test, `--replay`, `--where`, `--headless`, the road
evaluation and the control channel's tests run.

The core and the bricks in memory are to name nothing above them: nothing that draws, shows or
listens, nor the engine. They still do in places, the engine's log and clock among them, and the
controls, a crate of their own, take the keys' names from the engine's `bevy_input`. `crates/m7-app/tests/module_directions.ron` says which modules these are and lists what they
still name above them; a test (`module_directions.rs`) reads the code, fails on a new name and says what to
do about it. The list gets shorter; a name may take the place of another that hid it.

```mermaid
flowchart TB
    subgraph input["Input (Bevy)"]
        i1["devices (whether a run reads<br/>controllers) · input · panel_keys · gamepad · wheel bindings<br/>touch · touch_menu · ios_pad"]
        seat["controls::Seat: a player's Actions<br/>(functions pressed and held, positions,<br/>what gave them), once a frame"]
        i1 --> seat
    end

    subgraph svc["Services"]
        direction LR
        control["control · control_web · qr<br/>MCP lines and the tuning page,<br/>handle() on Sim; the last notes<br/>written (notes, course_map)"]
        tele["telemetry (the plots) · recorder<br/>(a row a frame of the drive)<br/>drivelog · road_records<br/>(the records of the races on the roads)"]
        tools["selftest · incidents (--where)<br/>redrive (--replay) · last_drive<br/>(a note's last minute)<br/>headless (--headless: a drive<br/>without a picture)<br/>snapshot · notes · picture · bench<br/>shots (--screenshot, --shots)<br/>results_demo<br/>challenge_watch (--watch-challenges:<br/>the list and the challenges' files read again)<br/>overrides_watch (a changed file of<br/>overrides/ read again)<br/>world_bake (pictures) · world_bricks (bricks)"]
        store["cli · numbers · driver_name · blend<br/>(numbers, names as text;<br/>how colours are mixed)<br/>in m7-files: store · paths ·<br/>data_file (data files read with<br/>file, line and field in their errors)<br/>· clock (the local time as text)"]
    end

    subgraph core["Simulation core: runs without a Bevy app"]
        direction LR
        simc["<b>Sim</b> (sim.rs): the world and its cars (SimCar)<br/>tick: controller → contact → Car::step, 1 ms, per car<br/>advance: accumulator, catch-up ≤ 50 ms"]
        shaping["m7-controls: a Controller per car<br/>(CarSide in, Controls out)<br/>shaping: keyboard · gamepad · wheel<br/>(curve: a wheel's own) over rate<br/>traction (the player's aid)<br/>settings (each device's and the aid's<br/>figures: the player's file, else the<br/>game's in assets/), read by device_file<br/>bindings (the keyboard file's layouts,<br/>fixed and reserved keys)<br/>own_keys · saved_keys (the player's keys<br/>in their keyboard file; those an older<br/>game saved, moved there once)<br/>keymap (the keys' names, which key<br/>does what) · wheel_functions (what a<br/>wheel can be bound to)<br/>players (whose each layout is)<br/>driver (a player's layouts merged)"]
        contact["contact · cones · pushed<br/>crush per car piece,<br/>guard-rail deflection,<br/>parked cars that were hit"]
        changes["changes · ground_mark<br/>one list: bent rails, tyre marks,<br/>cones at rest, parked cars moved"]
        auto["autodrive<br/>the scripted driver:<br/>one per drive"]
        replayed["replay · rewind<br/>the recording, the cursor in it<br/>and the car it shows"]
        places["layout · training · circuit<br/>landing (where a car is put down<br/>in the world)<br/>test_yard · field (a place's ground<br/>as one height field)<br/>lot_record (the lot and its places<br/>as one record, read by layout)<br/>lot_brick (a brick's exact ground<br/>and fixed obstacles: the lot at sea)<br/>courses · road_course · laps · results<br/>(timed runs, best times, a visit's laps)<br/>challenge_file (a challenge read from<br/>assets/challenges, put on the scene's roads<br/>or on the lot's ground)<br/>challenge_list (every challenge's start box<br/>and flag, drawn before it is accepted;<br/>read by the globe and the records pane)"]
        cars["car_files · cars: the folders found<br/>vehicle_kinds · parking (which vehicles<br/>stand parked, and where)<br/>lamp_switches (a car's lamp switches<br/>and its turn signal's stalk)<br/>tuning registry · setups (which a car has,<br/>read and applied) · scene<br/>glb · model_read · model_names (a model's<br/>file read into plain nodes and triangles)"]
    end

    subgraph views["Views (Bevy plugins, egui)"]
        direction LR
        v1["world · road_view · scenery_view<br/>rails_view (guard rails as bent)<br/>pushed_view (parked cars moved)<br/>structures_view · junction_view<br/>training/circuit/yard/course views · sky<br/>dusk (the night over the day's light)<br/>engine_fixes (three faults of the engine's<br/>drawing, mended from outside)"]
        v3["stream: 256 m chunks on<br/>worker threads, far field<br/>place (a chunk cut in bricks,<br/>near and mid detail)<br/>brick_pictures (a region's pictures,<br/>near and from far)<br/>choice · sight (what each view shows<br/>and what casts in it)<br/>origin · view_place · meshes"]
        v4["car_view · vehicles · parking_view<br/>lamps (the cars' lights, said by the<br/>model files; assets/beams, lamps.json)<br/>lamp_supply (what feeds them: the engine<br/>is read, nothing goes back to it)<br/>opening_roof (moves the roof that a model<br/>file has, and its daylight)<br/>tyre_bend (a driven car's tyres, bent<br/>as the physics has them)"]
        v6["models<br/>model_contract · model_car<br/>model_extras (what a file says<br/>beside its shapes)<br/>(car models as GLB files, written<br/>by --export-models, read by --models)<br/>model_files (the cars' from their<br/>folders; people, compiled in)<br/>overrides · tree_models (the trees' models<br/>of a set of bricks)<br/>area_look (the ground's colours and<br/>its rock's beds by area, of the<br/>same files) · rock_faces (steep<br/>rock cut in beds)<br/>region_trees (which trees grow where,<br/>of the same files, for the join)<br/>region_ground (which ground is of what<br/>kind, of the same files, for the join)<br/>figure · figure_contract<br/>(the people in the cars: read,<br/>checked and seated)<br/>landmark_models · placed (a landmark's<br/>parts at their places)"]
        v5["course_map (its camera, course and notes)<br/>hud · toasts (messages for a few seconds)<br/>instruments · dash · minimap · help<br/>drawer (gamepad_page) · effects<br/>camera · views<br/>course_run · run_hud · name_prompt<br/>ghost (the best run, recorded and raced)<br/>start_arrow (the run HUD, its start<br/>and the way to it)<br/>try_card (the Try this card,<br/>on qr::card_frame)<br/>records_pane · road_board<br/>(the challenges and their halls of fame)<br/>esc (one Esc stack, the quit card,<br/>a card's own pause)"]
    end

    subgraph edge["Platform edges"]
        direction LR
        ffb["ffb: feel → writer → device<br/>helper: a second process, cleans<br/>the wheel after a crash<br/>classic_hid: HID reports<br/>(not web, not iOS)"]
        audio["audio:<br/>synthesised voice"]
        web["web<br/>(wasm32 only)"]
        awake["awake: the screen stays on<br/>while played (keepawake;<br/>macOS, Windows, Linux)"]
        qual["quality governor<br/>levels (assets/quality.json)<br/>screen (scene size, full screen)"]
    end

    phys[["m7-physics"]]
    scn[["m7-scene"]]

    input -- "RawInput, per frame;<br/>input::act: what was pressed" --> core
    core -- "CarFeel, per frame" --> ffb
    svc -- "commands, records, headless runs" --> core
    core -- "state, read after Stage::Physics" --> views
    core -- "state" --> edge
    core -- "Car::step" --> phys
    core -- "RoadScene, terrain" --> scn
    v4 -- "a kind's triangles; the drawn car's<br/>entities, by their markers" --> v6
    v6 -- "a parked kind or a driven car read from<br/>its file" --> v4
    v3 -- "chunk geometry; the ground set's<br/>triangles, drawn as they are felt" --> scn

    style core fill:#ffe600,stroke:#111,color:#111
```

Points that hold the design together:

- **One `Sim`.** `sim.rs` owns the world (the scene, its obstacles, the cones, the
  drive's changes) and a list of cars, `cars: Vec<SimCar>` (`sim_car.rs`: the car model,
  its controller, contacts, crush, filters and faults; `transfer_lever.rs`: when its 4x4 lever
  moves, and the words for its places), player 1's first. A method acting on
  one car takes its index (`sim.teleport(0, ..)`); readers name it (`sim.cars[0]`). A tick
  shapes and resolves each car in turn, steps the cones among all of them, then steps each
  car. Bevy holds it as the `SimRes` resource (`shared.rs`, with the pause's holders and the
  stages of a frame). The cars move in `Stage::Physics` alone; what the
  player asks of it is done by `input::act` in `Stage::Input` (shifts, resets, another car
  or scene) and by the screens with controls of their own (the dash, the drawer, the touch
  menu, the globe, the records pane, the course map), what a run's rules ask by `course_run` (the
  car at its start, the cones set again), an MCP client's by the control system. `view_place`
  brings in the ground and the cones of a held view. Two things that are drawn are written into
  it: the tyre marks (`effects`) and the cars' lamps, whose stalks and relays `lamps` works once
  a frame. The other views only read it while a player drives (`--shots` and `--show-vehicle`
  place things for their pictures).
- **One rule for Esc, one notion of a card's pause.** What can be open over the game is
  one stack in `esc.rs` (`Layer::STACK`, topmost first): Esc closes the topmost, and with
  nothing open shows the quit card; a layer whose Esc is its own word (a text field, the
  notes screen, the name prompt, the key capture, the try card) keeps it. Beyond those,
  nothing else reads Esc. `esc::CardPause` says when the pause is a card's own (the name prompt,
  the records pane, the quit card, the touch help and menu): the replay's plots and tag
  stay shut under it, and one card holds the pause at a time. The pause has known
  holders, the player, the live car's wait for its ground after a replay
  (`UiFlags::waiting`) and the cards (`UiFlags::card_takes`, `card_lets_go`), and ends
  only when none is left. The touch menu, which holds a pause of its own, stays shut under
  the cards (`touch_menu::menu_shut`), so no two of them hold it over each other.
- **A seat per player, a controller per car.** The controls (`m7-controls`) lie between the
  devices and the cars, on two clocks. Once a drawn frame `input::gather_input` reads the
  devices into the player's `Seat`. The keyboard goes through the driver
  (`m7-controls/src/driver.rs`): each of its layouts is read by itself (`KeyMap::read`), the players'
  file (`assets/controls/players.json`, `m7-controls/src/players.rs`) says whose it is, and a player's
  layouts are merged into one reading, of which the game takes seat 1's; the functions for the
  whole game come from every player's. The seat's `Actions` hold the functions pressed and held
  (rows of the table in `m7-controls/src/function.rs`), the positions before shaping (`RawInput`) and
  which kind of device gave them. Whether a run reads the controllers at all is decided once, in
  `devices.rs`. Each kind is read in a file of its own, and `gather_input` puts them
  together: the keyboard in `m7-controls/src/driver.rs`, the gamepad in `gamepad.rs`, a wheel in `wheel.rs`, a
  finger in `touch.rs`. `input::act`, right after, does what was pressed and
  reads no device, so a press counts once however many physics steps the frame has, none
  included. Once a physics step each car's own `Controller` (`Scripted`, told the positions
  and the player's aids by `Sim::tick`) turns them into the car's `Controls`, reading the
  car as the plain numbers of a `CarSide`; a car put elsewhere starts it from rest. The way
  back is `CarFeel`, once a frame, which the force feedback reads. The aids (`Sim::aids`)
  are the player's, for every car in the list. The shaping has one file per kind of device
  over shared pieces, and one for the traction aid, a layer over the throttle: a kind uses
  no other kind and has its own figures, so one is changed on its own, and nothing in
  `m7-controls` knows a car: what the gamepad's stick and brake need of its tyres and brakes comes as the
  numbers of a `Grip` in the `CarSide`, worked out by `car_grip.rs` beside `sim_car.rs`. The full lock the keys are calibrated on
  is la Scheggia's, a constant (`controls::shaping::BASE_LOCK_DEG`) that a test holds to her file.
  The figures are data: a file per kind of device (`assets/controls/keyboard.json`,
  `controller.json`, `assets/wheels/wheel.json`) and one for the traction aid, which is the
  player's (`assets/controls/aids.json`). They are compiled in, and each is read by its kind
  into a struct of its own (`KeySettings`, `ControllerSettings`, `WheelFeel`,
  `AidSettings`) through `m7-controls/src/device_file.rs`, which checks the header they share. Each
  kind is described once (`m7-controls/src/figures.rs`: a `Kind` with its table of figures, their
  order, its files and its group), and the files, the drawer, the control channel and the saver
  walk the list of the four without naming one. The drawer and the channel change figures while
  driving (`Sim::set_settings`, for every car), and `input::save_figures_on_change` saves a
  changed kind to the player's file. At
  the start of a normal run `m7-controls/src/settings.rs` reads the player's own files from the user
  folder, each in place of the game's. Whoever builds the simulation gives it the four to
  drive on (`Settings`, `Sim::with_settings`): `SimCar::new` hands them to the car's
  controller, which keeps them until it is given others, and the shaping functions take theirs as an argument;
  `input::gather_input` reads from the car's controller how far the pedal keys press. The
  touch layer drives on the controller's. The runs that take pictures or measure and `--replay` take the
  game's files without the player's; the self-test, the tests' scripted drivers, `--where`
  and the model exports take a frozen copy
  (`assets/controls/fixtures/`, `Settings::fixture`), so their results do not move when the
  game's figures are tuned.
  The keyboard's file holds its keys too: two layouts, the fixed keys and the reserved ones.
  `m7-controls/src/bindings.rs` reads them into `Bindings`, by the functions of the table, and checks
  that a key gives one function at a time; it is written for any device's file, and the
  keyboard's is the one that has bindings. `m7-controls/src/keymap.rs` takes from the game's file the default
  keys, the keys no function may be given and the replay's (`bindings::keyboard`), and the places
  that act on a fixed key ask for it there by function; the kind's
  reader (`figures.rs`) checks a player's with their figures, against the game's fixed keys. The
  keys played are `keymap::KeyMap`'s, the same two layouts as the player has changed them. A key's
  path is: the file (`controls/keyboard.json`, the player's in place of the game's), its layout,
  the layout's reading, the seat of the player who has it, and the game, which acts on the
  function. The player's file is whole, figures and keys, and one function writes it
  (`Kind::save_player` in `m7-controls/src/settings.rs`), for the drawer's Keyboard tab and for the
  saver of figures alike; `m7-controls/src/own_keys.rs` brings an older one to the game's day when it is
  read, and `m7-controls/src/saved_keys.rs` moves the keys an older game kept in `controls.json` there
  once. `controls.json` holds the controllers' bindings. Text that names a key asks for it by its
  function, a player's from `KeyMap`, a fixed one from the file.
  `controls_rules.rs` holds these rules by searching the sources.
- **A list of views.** A view is a 3D camera entity (`views::spawn_view`) with whose it is
  (`ViewId`, the player's) and the car it follows (`Follows`), drawn as its `Profile`
  says: in the scene's light or a flat one without shadows, into the player's part of the
  window or into a picture of its own, so many times a second. Each player, one for now,
  has two: the road (`camera::MainCamera`, with its camera state, `CamState`; `--views N`
  splits the window among several for development) and the minimap (`minimap`), a picture.
- **One interface to a view in a picture.** Its user says from where it looks and through
  which lens (`Picture::show`), lays its picture out in the HUD (`Picture::node`,
  `FrameOf`) and asks what lies where in the picture on show (`Picture::shown`).
  The camera, its light, sky and layers, the picture's size and the pacing stay in `views.rs`,
  for any number of views; a mirror would use the same calls.
  What is drawn over the map is its owner's, in the HUD: the car's arrow (`hud`), the
  compass (`instruments`), the starts' dots (`start_arrow`).
- **What else is a player's.** Their HUD camera, whose viewport is their rectangle
  (`views::rect`, laid out each frame in what the telemetry panel leaves), their painted
  sky and every written part of their HUD carry their `ViewId`; systems go over the views
  and show each the car it follows. The pixel cap, the quality's or the player's, is shared among the road's
  views by area. The window's own parts stay single and take the first view where they need
  one: egui (drawer, telemetry panel, notes, help, run cards), the globe, the touch layer,
  the keys. One world is drawn for all: the render origin, the streaming, the sound and the
  replay follow car 0, as shown: in a replay the origin, the scene's chunks and the world's
  bricks are kept round the replayed car (`replay::Rewind::place`).
- **A car's physics is a file.** `assets/cars/<key>/car.ron` holds every figure of it with its
  basis in a comment; `m7-physics`'s `car_file` reads and checks it, and `car_files` in the game
  finds it at the start: in the player's own folder of cars, then beside the program or in its
  package (in a browser the page's files are fetched first). What a tyre set, a pressure
  or a spring row changes is a law in the file, so the game has one code for every car.
- **So is the rest of it.** The same file's `game:` part (`cars::game`) has its name, cameras, sound,
  options, drawer rows and self-test, and its model and setups lie beside it. The car list is the folders
  found: `CarKind` is an index into it, and the game asks a car what it has, never which car it is.
  Command-line flags and `--help` come from the files too. A faulty car is left out with its
  file, line and fault said; the others drive. A vehicle that is
  only parked is a folder without `physics`. No car's name stands in the code: a test
  (`tests/no_car_names.rs`) reads it and fails on one.
- **One view place.** Where the view is, is one resource, `view_place::ViewPlace`: the
  render origin (`origin::rebase`) and the world's bricks (`world_view`) follow it, and `choice` takes
  the near detail from a held one. It follows the car shown; a view that is not a car's holds it (`hold`, `release`)
  and holds the simulation still, and the view place then asks the store
  for the ground round the held place and round the live car, and stands the scene's cones
  there as the simulation does while it runs. The course map
  (`course_map`, with the race editor, `course_map/editor.rs` and `race_draft.rs`, whose races go
  back into the game as files by `races::save`) is its first holder; a jump from the globe and a scene editor are to hold
  it the same way.
- **Who is aboard is part of the car's parameters.** `m7-physics`'s `occupants` names the
  front seats and who sits in them; a car's file builds its `CarParams` for any
  occupants (`CarFile::params_for`), the default being its driver alone. A
  passenger is a mass kept apart in the frame (`FrameDef::aboard`), added after the springs
  are set for the driver alone.
- **Car models leave the game as files.** `7m --export-models` (and `--export-car`)
  writes the game's own files, byte for byte, for Blender (`model_files`). `glb` holds the one
  step between the game's axes and glTF's (`glb::axes`). The names are a contract with whoever edits the files, listed in
  [developing.md](developing.md#car-models-as-glb-files); `model_contract` is the one table of
  them, over the words any model shares (`model_names`), and `model_read` reads a file by it.
- **Every run draws the cars from their files.** `models` reads the game's own files once
  at the start (and a folder's over them, `--models DIR` or `M7_MODELS`, to try a model),
  checks each against the contract and the kind's `VehicleSpec`, and keeps them for the run;
  a file of that folder that is refused stops the run, a car or a parked vehicle whose own file is refused is left
  out of it, and nothing is built in code in its place. `vehicles::assemble`, behind `build`
  and `build_body`, asks it first, so those who draw parked vehicles do not know where one
  came from. A kind that is a car when driven (`VehicleKind::car`) and has no file of its own
  is taken from that car's, `DIR/cars/CAR.glb`: one file, read once, gives the driven car and
  the parked one, whose wheels are then checked against the car's physics.
- **The cars' model files are assets of the game.** Each car's, and each vehicle's that is only parked, is in its
  folder, `assets/cars/<key>/<key>.glb`, read with it at the start. All are in git, listed in `packaging/models.txt`.
  Every run hands their bytes to the same reader as a folder's (`models::registry`),
  in the browser too, where there are no folders and no threads and they are read one after
  another. They are built from the cars' sources in `models/` by `models/build.sh`, and each
  car's `built.txt` ties the file to the scripts it came from; a parked kind that is a car of
  the game's has no file of its own and is taken from its car's. The van's file is
  its own source.
- **The Blender cars' sources stand beside the game.** `models/` holds the scripts that build the
  cars in Blender, their starting files and the steps they share; what they make goes to
  `target/models/`, each file and its root node named by the car's key, as the reader asks. The
  game does not read the folder: `models/build.sh` puts what it reads into the cars' folders in `assets/cars/`,
  the whole file of each car, with the driver's markers in it, and for la Piera the file a last
  script of the car's writes for the reader. The same script builds tree sources in `models/trees/`
  into tracked GLBs under `assets/overrides/ours/models/`, which is no part of `model_files`' library: they
  reach the game with a set of bricks.
- **A kind of tree is drawn from the model its set has.** `overrides` reads `models/<kind>.glb` of a set's
  `overrides/` through `tree_models` and the shared `model_read::read`, once for each set, and names what does not
  read in the log. A brick's picture holds a tree as a record; where the records are drawn
  (`world_view::whole_read`, `cut_read`) the set's models are in force for that thread
  (`road_view::with_overrides`), and `road_view::tree` takes the model of the tree's kind or, without one, builds the
  shape in code. The lot and every picture that is not of a set's bricks never enter that scope. `overrides_watch` looks at
  the folder once a second and has a changed file read again; `overrides::generation` then makes the view read
  its chunks anew, each staying until its successor is there. The bricks stay joined.
- **The world is driven without its pictures.** `World` (`world_store`) keeps the felt tiles round the car and takes the list of
  those that exist from the set (`Bricks::has_ground`); no ground waits for a picture. `brick_pictures::Pictures` keeps what is
  drawn of a region: the chunks of the last bricks made ready to draw, and the middle and far views, read the nearest first by two
  threads of their own while driving, more while a picture waits, round the places it is told every frame (`Pictures::tend`). `world_view` shows them and `globe_ahead`
  has them read before a jump; both ask for the store of a region (`brick_pictures::of`), so what one read the other has. When a
  view takes a region up, its first picture waits until what is seen from far round the car was read, or until some of it could
  not be, which is asked for again; a run without a picture reads none of it.
- **The ground's colours by area reach the shading by the thread that builds.** `area_look` takes them from the places' files `overrides::Places` has
  read (`Areas`, the same for every region) and lays them in a region's metres (`AreaLook`). `brick_pictures` builds the near and the distant ground with it in force for
  their thread (`road_view::with_area_look`); there a place is asked once (`tint_at`), and `ground_colour` takes the code's colour, which decides, and the one shown. The lot and a scene of no set never enter that scope.
  Whatever keeps ground that is drawn has the look's stamp: the pictures of the chunks in their keys, the middle and far objects beside them. When
  `overrides::generation` moves, `WorldView` asks for its chunks again, and `Pictures::renew` has a thread of its own look at the distant ground again, so that nothing else waits for it. The main thread asks for that number alone.
  The beds of steep rock come the same way: where the look in force gives an area a rock, `terrain_mesh_on` gives the ground's triangles to `rock_faces`, which asks it for the settings. Elsewhere steep ground is drawn as all other.
- **Which trees grow where is the join's to say, and reaches it beside the bricks.** `m7_scene::tree_rules` reads the rules and the lists, `overrides::Places` keeps
  them, `region_trees` has them in a region's metres (as `region_ground` has the areas of a kind of ground, which `Folders::base` and `Folders::coarse`
  give to the join, for a brick and its neighbours alike), and `Folders::brick` gives those that reach a brick to `join::Base::with_trees`. They are asked for with the
  models of the landmarks near it, before the brick's roads are worked out, and for the brick alone: its neighbours, whose junctions it needs, are laid out without
  trees. Each top's kind is drawn by its own node, so a tree has one kind in every brick, and without rules and lists the trees are those of the code, to the bit.
- **Landmark sources are no part of the program.** `models/build.sh` builds
  `models/landmarks/<key>/` into `assets/overrides/open/models/` (sized on a survey) or
  `assets/overrides/ours/models/` (our own work); the places' files lie beside `models/`. The
  files are in no program: the game reads them from a set's `overrides/`, the tests from disk. They are
  not part of `model_files`' built-in library. The trees and cliff traces surveyed for Arco
  lie beside its place's file, their scripts with the landmark's sources.
- **What stands in a place is read by the brick that needs it.** `m7-scene`'s `placed` reads a place's
  file (RON: a landmark's parts and where each stands, listed trees, ground kept from far) and the
  sheet of heights it names (JSON), with every fault named. `landmark_models` reads a landmark's
  model through the shared `model_read::read` into parts, the lighter version of each for far away
  and the upright shapes a car hits, any landmark by what its file is. The game's `placed` stands a part in a region's frame, with true
  north read off a meridian there, and gives its triangles, with their normals and which are seen from
  both sides, and its obstacles: the sides of its shapes that are the part's outside, as
  `Layout::road` takes a building's, and a thin shape as one line.
- **A landmark goes through the join, the world and a view of its own.** `overrides::Places` has the text files of a set,
  read once, and each model when a brick within its reach asks for it. `landmarks::Region` says what of them concerns the bricks of
  one level-5 cell. For a brick, `world_folders` first takes out of the map what `osm/<place>.json` names
  (`m7_scene::taken`, `join::without`) where a solid shape stands within 20 m of it and the landmark nearest to it did not fail, so houses, walls, roads' edges and trees are laid out
  as if it had never been there, and alike in the bricks beside it; the join then keeps the shapes' outlines and the place's `plan` clear of trees
  (`Records::clear`). A house of an open technical map that a landmark stands on is left out of the ground the same way (`Region::shapes`,
  `join::left_open`), and a place whose every house of the map went takes no open ones instead. `Region::stood` seats each part on the ground of the brick that holds its foot, and gives that brick its obstacles.
  `world_store` adds them to the layout as it does a brick's, and holds the car until those near it are there. `landmarks_view` draws the parts
  whose feet lie in one chunk as one mesh while that chunk is shown: not in the bricks' pictures, which keep one normal a triangle. A part its place's file calls `shown: Always` is
  seen from far too: `Pictures::carried` puts its lighter triangles into the middle view's ground, in the patch of the same chunk, and that patch and those round it
  on 8 m cells of the brick's measured heights (`world_bake::Carried`). The patch is left out exactly while the chunk is shown, so the part is drawn once at every distance, with no draw
  of its own from far. No middle object waits for this, as a model may be long in coming: each is made without, and `Pictures::renew`'s thread looks at it again. The two parts of the folder never name each
  other: what goes for which landmark is worked out from where they lie ([the plan](superpowers/plans/2026-12-29-landmarks-in-the-world.md)).
- **A figure is a file held to a contract.** `figure_contract` is one table: a figure's
  pieces and the least and most of each measure. `figure` reads any file of `people/` against
  it and knows none by name, nor any car; a test reads the two sources for such names, and
  `figure` for a place or an angle written as a number. The figures' files are compiled in by
  `model_files` and come in by the same path as the cars' (`models::registry`), a folder's
  over the game's by name.
  Where one sits, rests its feet and holds the wheel is in the car's file, as nodes without
  faces whose names the same table gives: `model_car` keeps them (`DrivenCar::markers`), and
  `models` refuses a driven car's file that does not say where its driver sits.
  `figure` holds the one rule that brings a figure to such places (`Figure::posed`, and
  `LimbRule` for one limb of it). When the files are read, `models` has each car seat the
  figures it names (`DrivenCar::seat`), so what does not fit is said once; the spawn draws them
  as parts of the body. Each frame `car_view::update_arms` asks the same rule again for the
  arms that hold the steering wheel, from the angle the wheel is drawn at, held to the degrees
  the figure's hands go with it, so a replay and a ghost need nothing recorded for them. The
  driver's head is taken out of the view from its own eyes by render layers
  (`car_view::hide_heads`), view by view.
- **What stands on a body is apart from it.** Mirrors, wipers, aerials, tailpipes, racks, a
  roll-over hoop and what a trim adds (`trim_`) are nodes of their own
  (`model_names::ATTACHMENTS`), each apart in the file. The
  readers join them to the body to draw it and leave what gives way out of its size; a
  trim's parts are measured with it.
- **So can a driven car.** `DIR/cars/CAR.glb` is read and checked at the same time, against
  the car's own physics. `car_view::spawn_kind` is the one place that takes it (given by
  `DrawnAs`, for the cars of the run and for a ghost), and `model_car` then spawns the file's
  nodes with the marker components by which `car_view`'s systems move, show and hide them. The
  node is the pivot and the axis, and what a part does there is said by the file too, in its
  custom properties: a needle's scale, the lever's gate, how far under the limiter a shift
  lamp lights, the rods tied to the axle, how clear the glass is, whether the cabin takes the
  roof's shadow. `model_extras` is the one table of them. The driver's eye is the file's
  `camera_forward`; the spawn leaves it on the car's root (`car_view::DriversEye`), where
  `camera` finds it. The HUD's dials take their tops from the same scales (`CarKind::dials`).
  Code draws the links, the frame and the contact shadow from the physics, the links as the
  file's `m7_links` says where they are not all alike. A roof that opens is the file's
  (`opening_roof`): each part says when it is there, the cloth's shapes from closed to folded are
  the node's shape keys, and the one cabin gets the daylight through the opening the file states.
- **A driven car's tyres bend in a vertex shader.** `m7-physics` says in its telemetry where the plane lies that each
  tyre stands on and where its contact patch stands against the rim; the recorder keeps both for the replays (`rewind::TyreState`),
  and `tyre_bend` gives the wheels of the cars that the simulation moves a material that bends the tyre so, and one that
  bends its shadow. Nothing is enlarged and nothing goes back to the physics. Every quality level draws it alike. Ghosts
  and parked cars keep round tyres.
- **What a car touches things with is what is drawn.** `model_outline` measures the contact
  outline from the car's file as it is read (the body's box, the height that it is cut in two at
  where a cabin stands on it, a box for each wheel corner, the front lower edge; the marks
  `m7_contact` say what a node's name does not) and `DrivenCar` keeps it, one for each tyre set
  where the wheels are drawn as fitted. The contact, the cones, the timing's nose and the yard's
  stops ask `CarKind::shape_on`, which takes this run's file or, where the run has read none
  (the self-test, the tests), the game's own. So the data goes file → outline → contact, and no
  car's dimensions are written in code for it. The rule knows node names and marks, never a car,
  and rounds to the millimetre, so that a file gives the same outline on every machine.
- **A car's drawing is in its folder.** The model file has all that is drawn and says where the
  model sits on the chassis (`m7_chassis_origin`); `parked` in `car.ron` has the
  figures of its parked self (`VehicleKind`: size, how often, where, in which colours). La
  Scheggia has none: her file also says what colour her paint is.
  Where a run has no files installed (the tests) `car_view::spawn_kind` draws a car from the
  game's own file (`models::own_car`), and a test holds what is drawn to the file's faces,
  read by a second reader (`glb::read`).
- **World in f64, GPU in f32.** Physics runs in world coordinates; everything drawn is
  placed relative to a render origin kept near the car (`origin.rs`). Meshes are built
  in f32 numbers measured from the thread's build origin (`meshes::with_origin`): the
  world's origin for a scene, the brick's corner for a scene brick's pictures
  (`world_bake::build_origin`), which lie up to 200 km from their frame's centre.
- **One store.** User files go through `store` (`m7-files`): plain files natively, `localStorage` in
  the browser. The pictures and texts of notes and snapshots, which the
  browser does not keep, are written as files directly.
- **Timed runs are data in the core, drawn outside it.** A run's rules, penalties, best
  times and laps are plain data (`courses`, `laps`, `results`); `course_run` watches the
  car after each physics step and queues what the run HUD shows, `run_hud` draws it in egui
  and notes back whether a finish or lap card is up (the player's scene changes wait for a
  run and its card, `course_run::scene_held`, asked in `input::choose_scene`), and
  `name_prompt` asks who is driving. `start_arrow` points to the starts, and marks them
  on the minimaps, from the `world::StartSpot`s the start markers leave in the world. The
  courses of the ground open are built in two parts, `course_run::lot_courses` (the lot
  scene, the lot's deck in a world) and `road_course::here` (the races of the world's region that
  holds them: `races` reads their files, `race_route` finds each one's way over the streets it names in the bricks, `road_course` places its
  lines by latitude and longitude, measures along the way, and asks `m7_scene::roads::Roads`
  only near the car, so one course serves a pack and bricks still loading), into `Runs::courses`, and that one list decides what is offered of a
  challenge (`course_run::built`): its start box, flag, START board, minimap dot and
  arrow and its Go are there only for a course built on the ground, its ring on the globe
  only where the bricks of the side shown hold the whole run (`course_run::built_in`);
  elsewhere Go is refused in plain words (`course_run::go_refused`, which the
  records pane's greyed Go shows too), and from a world of bricks it never opens a scene
  file. A start is drawn by one path on every ground, `world::spawn_start`, from a placed
  box (`world::PlacedStart`: middle, turn, size, start line, START word, board, flag) on
  that ground's `course_view::Ground`: the box's outline, its line and word as a mesh of
  their own, then the flag, the board and the `StartSpot`. The places come from the
  challenges' files, not from the ground meshes: a race's from its file's box
  (`course_view::StartBox::placed`, drawn by `course_view::world_starts`), the loop's and the yard's middle and turn
  from their entries' start in `list.json` (`world::lot_start`, on the lot and on its
  deck), their size and board from their files, `circuit.json` and `yard.json`. No chunk, brick or place mesh (`circuit_view`,
  `test_yard_view`) paints a start box. Times are saved in game runs only, never by a
  tool run.
- **A drawn car is a root with what it shows.** `car_view::spawn_kind` draws a car of any
  kind; its root carries `Shown`, one instant of a car (`rewind::View`: poses and the
  driver's channels), and every part of it goes where that says. Three sources fill it: the
  simulation's car, the replay (`show_cars`) and a recorded run (`ghost`, which records
  after `course_run`, keeps the best and dresses its car see-through). The drawing itself
  never asks which.
- **One force-feedback path.** The wheel's force goes sim → `CarFeel` → feel → writer → device:
  `ffb/feel.rs` turns the sim's steering-column torque into a fraction of the wheel's
  motor (strength over the device's peak torque, soft limit under the force limit,
  damping, the aids) and
  `ffb/writer.rs`'s `WriterCore` sends it 500 times a second (ramp, slew limit, watchdog,
  slide rumble) to an `FfbDevice` (`ffb/device.rs`): the G29 family's raw HID reports
  (`classic_hid.rs`) or a fake that records what it is sent (`fake.rs`). Feel and writer
  are pure code with `libm` maths, so a recorded torque trace (`ffb/trace.rs`,
  `--ffb-record`, `--ffb-trace`) gives the same forces, bit for bit, on every system.
- **A controller drives when it has arrived.** `arrival.rs` stands between the connection and everything that reads a device
  (`WheelState::bound`): a wheel that still turns by itself steers nothing and is sent nothing. The writer opens
  the wheel anew at each arrival and sets it up from scratch once it is ready.
- **The wheel is cleaned by who is left.** The writer does it as the game ends; after a crash, a kill or a hang of the writer
  `ffb/helper.rs` does, the same program as a second process, which knows of the game only through a pipe.
- **One rendering pipeline, set by rules.** `low`, `medium` and `high` are three sets of
  settings in `assets/quality.json` (`levels.rs`): picture, sky, shadows and what casts
  them, how far each kind of thing is drawn, how far the near detail reaches. No drawing
  code asks which level it is. One of them the player may set over the level's: the size the
  scene is drawn at (`screen.rs`, which has the full screen too; `camera::fit_view` reads it). A chunk near a car is cut in 64 m bricks, each built in the
  near and the mid detail (`place.rs`); the meshes are shared by all
  views. For each view `choice.rs` then takes, from what Bevy found in its picture and in
  its shadow maps, the bricks in the other detail, those the ground hides from the eye
  (`sight.rs`) and those the rules let cast nothing there. The detail follows the distance
  to the car the view follows, the rest the distance to its camera. The builders take the
  detail as an input (`road_view::with_low`, for the thread that builds), so near and mid are
  built side by side.
- **One paving, drawn, felt and heard.** Stone setts are described once, in
  `m7-scene`'s `setts.rs`: which stone lies at a place on the paving and how high its top
  is. `SceneTerrain` says where a point lies on it (`sett_place`: a street's centre line
  and stations, a square's metres) and adds its height under the tyres; the game's
  `setts_view.rs` paints one period of it into a pattern, the game's first texture, made
  in code at scene load, and places every triangle laid in setts on the same paving by
  the same call, so the stones drawn are the stones felt; `audio.rs` takes the rumble's
  pitch from its row spacing. The setts' triangles are a draw group of their own
  (`road_view::LAYER_SETTS`), collected from the road's and the junctions' builders by
  their colour (`setts_view::LAID`) and placed when a chunk's meshes are finished
  (`Tiles::lay_setts`). A brick's pictures carry the places
  (`picture::Part::uv`) and are drawn with one material (`setts_view::Look`). The vines' leaves go the same way: a picture painted
  in code, seen through between the leaves, and a draw group of their own (`leaves_view.rs`, `LAYER_LEAVES`).
- **One list of what a drive changes.** The scene is as it was baked; what any car has changed
  in it is in `Sim::changes` (`changes.rs`): how far each rail node is bent (written by the
  contact), the tyre marks (by `effects`, since a mark lies at the height of the ground as
  drawn), the cones come to rest (by the
  tick), the parked cars that were pushed (by `pushed`, as they move). A change is named by its place: a rail by its two ends and heights, a cone by its
  spot, a parked car by where it was parked, a mark by its number, never by an obstacle's number, which depends on the order the
  ground was read in. A reader keeps the count it has read up to and asks for what is new. What
  a thing was before is kept as long as the replay reaches back, and a view asks for the moment
  it shows (`At::shown`), so a replay shows rails, marks, cones and parked cars as they were. The list is
  cleared with the scene. The contact reads bends from it by name.
- **One rail, bent and drawn.** A guard rail's bend is the world's, for any number of cars
  (in the list of changes, above): per piece of rail, how far each node (every 0.5 m) is
  pushed and to which side. The contact writes both in one number and reads only how far, so the side
  changes no force. `rails_view` reads both: the chunk builder hands it a chunk's rails as
  pieces (two ends, a post or not), and one function (`rail_mesh`) makes their mesh,
  straight or bent, in a draw group of its own (`road_view::LAYER_RAILS`). The view asks the
  list what is new (`Changes::since`), so it makes again only the rails of a chunk near a new bend, one job a frame, on the main thread. That mesh stands
  beside the chunk's bricks and in none of them (`stream::merge_place`), so a bend is made
  once whatever details the views draw the place in, and the bricks never change. The world
  scene's chunks have the same mesh (`rails_view::Ground`), its pieces read from the rail
  lines of the world tile in memory, the ones its obstacles are made of.
- **A parked car is an obstacle that can be pushed.** It is one of the layout's obstacles, like a
  wall. When a car touches it, `Sim::pushed` (`pushed.rs`) finds which vehicle it is and makes it
  a body (`m7_physics::standing`: it slides and turns on its tyres, with the figures of its
  car file). Its obstacle keeps its number and moves with it (`Layout::moved`). One contact code
  serves both: `contact::resolve_among` takes a body's outline and speed, a driven car's or a parked
  one's, and hands back forces that `pushed` turns round on whom they met. `pushed_view`
  draws it from the list of changes. The meshes of the places stay as they were built: each says where
  its parked cars' corners lie (`pushed_view::Holds`), and those of a car that moved are blanked on the
  graphics card.
- **One ground, drawn and felt.** In a real-road scene, the ground that is built on top of
  the terrain (the railway bed, station platforms, the rules' level platforms, rail bridge decks' tops and the
  fills behind their ends, the earth behind retaining walls) is one classified set of
  triangles per 256 m chunk (`m7-scene`'s `ground.rs`), a function of the scene alone. The views draw a chunk's
  triangles, each filed where its wall or track segment starts (all but the walls' tops, which each wall's own mesh draws; the minor roads'
  strip lies on the earth behind walls by the same rule that draws it, `drawn_earth`) and
  `SceneTerrain` answers the wheels from the same triangles, so the picture
  and the physics cannot drift apart there. A coarse map turns a lookup away at once
  where no such part can lie. Still outside the set, each with its own drawing and its own
  feel: the terrain, the roads and junctions, minor roads, and the solids (walls,
  parapets, trees, posts); [design.md](design.md) lists the stages that move them in and
  what is left of the older special cases. The Scrub Loop has the same property by another
  route: its land and track are one height field (`field.rs`) whose triangles are both
  driven on and drawn.
- **The lot is read from one record.** Everything the physics and the self-test read from
  the parking lot and its places (obstacles in their order, cones, parked cars, starts,
  paint, raised ground, the places' pieces and height fields) is one run of bytes
  (`lot_record.rs`): tagged sections, every f64 kept as its bits. `Layout::parking_lot`
  reads it; it is written once a run from the builders (`Layout::built_lot`,
  `Layout::terrain_built`), and the challenges' cones and `--at` points are added from their files after it is
  read (`Layout::with_challenges`); a test holds that the two give the same lot to the bit.
  Still read from the builders' statics: the loop's and the yard's own geometry
  (`Circuit::shared`, `TestYard::shared`) and what a course takes from its ground (R's
  ways and what stands on the land, `courses::place_ground`), `training::place_at`, the
  places' looks and sounds, and the views. The courses themselves are their files
  (`challenge_file::lot`).
- **A ground of the game's own stands on a platform** (`lot_brick.rs`). The set's `metadata/grounds/` gives a
  name and a point; the platform under the point is ground of the set (`m7_scene::decks`, a rule of `m7-open`'s), and its top the
  height. When a set's regions are opened, `lot_brick::Standing` takes the point to the whole metre of its region's
  frame; the bricks the lot's outline meets then carry the lot's exact ground, built by the lot's own builders, and
  `world_store` puts it into the physics once, as an exact piece of `WorldTerrain`
  (`m7_scene::world::Exact`: inside its box it answers before the tiles, in its own
  metres, heights lifted, `flat_region` forwarded), with its obstacles as one
  block in their order (not matched by their bits against the tiles')
  and the props' cones (`lot_brick::props`), which the simulation picks up after a pump (`Sim::sync_cones`).
  It is moved, never turned, so its ground equals the lot scene's to the bit at the same point in its own metres.
  A name the game does not know is a line in the log, and a set without the lot's has none.
  The lot built in is in no set's world; where on the earth it is, for its sun (`sky::follow_place`) and the
  globe over it, is read from the same file by `about.rs`: this machine's set when first asked about, one behind an
  address when its regions are opened, so that no frame waits for a host.
  The help card's credits come the same way, from `osm/LICENCE.txt` and `open/LICENCE.txt`, each folder's
  text read and shown apart: what a baker adds there for a new source is on the card. Where a text cannot be read the card has the credits
  of the format's own text, which every set's begins with. Its last line, with a set or none, names `SCENE-LICENCE.md` for what is
  the game's own.
  `Sim::lot_here` takes a point on it back into its own metres for the
  reset lift and the feel and sound (`training::place_at`). A set without exact pieces
  asks no lock for them (`WorldTerrain`'s flag). `world::sync_lot_on_bricks` draws the lot there
  (the lot scene's own drawing under one root at its offset and lift, on bare concrete between the places, with no planting)
  and the courses' start marks; the platform's sides and underside are the set's.
  The lot's timed runs go through the same placement (`course_run::OnDeck`): the courses
  are the lot's, in its own metres, their cones from where the lot's props start
  (`layout::LotProps`); the car is seen, put home and put on R's spots (judged on the
  piece's ground) through it, and the ghost is kept in the lot's metres and drawn placed
  (`Ghost::view_placed`).
- **A drive has a driver of its own.** `autodrive::Autodrive` drives by script (`--autodrive`, the bench, the tests): along a
  road, over the lot, down a training lane or backwards. It reads the `Sim`, gives a `RawInput` as a player's devices
  would, and keeps what it needs from tick to tick itself, so drives run side by side. In the game it is the resource
  `input::AtTheWheel`. It lies outside `m7-controls`, which knows no car.
- **A scene's roads are asked in one place** (`m7_scene::roads`): the road at a point, its
  lanes, the ground there. The rules are the trait's own, over the parts of
  ground in memory; a scene held whole (one part, as the tests make it) and the scene bricks (a part per felt tile) say only
  which parts those are, and where the places are listed. `Sim::roads` hands out whichever the run is on. On it:
  the reset to the road, the surface under a tyre, the globe's landing, the street and
  kilometre readout, `--at`, the drive log and `--where`, autodrive, the timed run on a race's
  course, the course map and its editor. The game looks for a road 2 km round (`roads::AROUND`, the ground the
  bricks keep in memory). A road is known by its own number and stations, never by its place in a list.
- **One set of rules puts a car down in the world.** `landing` says which area holds a place, which road and lane the car lands on
  there, which way it faces and which ground must be in memory first. A run's start, G's places and the globe's jump
  all ask it (`Sim`, `world_store`, `globe_jump`).
- **Scenes differ by data, not by code.** No place is named in the running code: a test reads
  the names from the data files and looks for them there (`place_names_tests.rs`). The
  world scene is read from scene bricks (`v12/`, `m7_scene::bricks`, `world_folders`), every
  place in one set, each object named by its checksum; the game opens one area at a time
  on that area's own frame (`world_store`). The bricks hold
  what the sources say, in a folder per licence
  (`osm/`, `open/`), with sorted brick lists per level-5 cell; the join makes a brick's scene of them in memory, and
  the game builds its pictures from that. Nothing in them names a
  larger whole than a brick. The frames are the level-5 cells' (`geo::Tangent::of_cell`,
  origin at the cell's centre), every grid starting at whole multiples of 256 m of
  it (`world::GRID_ANCHOR`). Each level-5 cell with bricks is a region (`world_bricks::regions`) in its
  own frame, an area that G, `--at` and the globe open on the way to a
  place of it. `World`
  reads all its ground through its own region, the far ground of the level-5 cells beside it
  too (within 32 km of its bricks: `world_folders::FAR_VIEW`), so hills do not end at a
  cell's side. It reads a region through one directory per level-5 cell its far cells lie in
  (`Bricks::directories`), and a globe dive goes to the region whose bricks hold the
  place's level-11 cell (`AreaFrame::holds`). The sea
  level is each level-9 header's own (`m7_scene::join::header`, made from the far objects), collected as the directory is
  put together (`Bricks::directory_seas`, again while a header could not be read): the sea
  surface round the car is drawn at the highest sea of the far cells within its reach,
  and the "out at sea" refusal reads the sea of the cells at the point
  (`World::sea_within`), so an inland place has no sea though the coast is in its frame. Each building, tree and road
  keeps its own number (`world::building_key`, `world::tree_key`, `world::road_keys`),
  which seeds a road's look (a building's, a wall's and a tree's come from their places on
  the earth, `scenery_view::look_key`, `point_key`); a road's arrows, its `low` sections and the vehicles parked along it
  follow its own stations (`SceneTerrain::piece`: which stretch of the whole road the brick
  holds), so two bricks draw and park the same at their line.
  The same set can be one file, a zip of it (`m7_scene::brick_zip`, `7m --zip-bricks`):
  a third source of `world_fetch` beside the folder and the address, its objects handed
  out by `world_store::read_object` like the others', read from the file one by one.
  The places come from the headers, as the map gives them (`scene::listed`); the game leaves out a place whose starting brick is absent, adds the
  challenges' start boxes from their own list, and G (`globe_jump::next_stop`, `go_to`; to another area `Going`, which names it on the screen first) and
  `--at NAME` (`Sim::goal`) take it from there. Where the set's `metadata/starts/<token>.json`
  (`m7_scene::metadata`, `Bricks::starts`) has a start for a place, the car is put exactly there (`scene::started`, and
  `World::layout` for the world's opening); a file that is not right is named in the log and left out.
  The globe shows one of two sources, this machine's bricks or the online ones
  (`world_fetch::Side`), each read by a `Fetcher` of its own; a jump opens its world at that
  source's folder (`globe_jump::start` → `Sim::set_world_at` → `world_store::open_at`, kept by
  folder and area). From the moment a place is chosen `globe_ahead::Ahead` reads what the jump
  will need, beside the car's world: the area opened on a thread of its own
  (`World::open_for`) or, in the area open already, the place kept beside the car's
  (`World::keep_round`), with what is seen from far there (`Pictures::keep_round`), then the pictures round
  the landing point (`world_view::ReadAhead`, which leaves them in the region's `Pictures`). Enter hands that world over
  (`world_store::take_in`) and the dive starts once `world_view` has drawn it. Every read of an open world goes by its own folder
  (`world_store::read_object` → `world_fetch::fetched_at`).
  The globe lists a folder of scene bricks through the same door
  (`globe_world::list` → `world_bricks::regions` → `list_bricks`): every brick's tiles,
  on this disk, as squares of one colour. Close in `globe::map` draws a map over them: it asks the regions' two folders for the far ground and the maps
  (`world_folders::Folders::read_far`, `read_far_map`, `read_map`) on threads of its own, holds them apart from the game's, and joins them in memory alone, `map::picture` the ground and
  `map::lines` the roads and houses; `map::stream` says each frame what the view needs and what is let go. `World` reads such a folder
  through `world_bricks::area`, which cuts the felt tiles out of the bricks. A race on the roads is a file (`races`), its place in the table of timed places taken as it is read (`challenges::Place::race`); each record notes the scene it was set
  on. A player's scenes are the lot and the world (`SceneId::ALL`). The list of challenges (`challenge_list`) is read by three parts: the course's marks
  (`course_view::course_marks`, each line, sign, flag
  and post once its own ground is in memory; the start boxes by
  `course_view::world_starts` through
  `challenge_list::in_world`, the entries whose box lies on the open world's ground and
  whose course `course_run::Runs` has built there, drawn by `world::spawn_start` on a
  `course_view::Ground`, which the bricks' tiles answer as the lot's ground does), the globe's rings
  (`globe`, those of the courses built, whose jump lands in a challenge's box,
  `globe_jump`) and the records pane (`road_board`, whose Go is `course_run::go`: refused
  where the course is not built, else its ground opened, then `Sim::put_in_box`,
  the globe's way into a box too).
  With `--watch-challenges`, `challenge_watch.rs` reads the user's copies of the list and
  the challenges' files again when they change, moves `challenge_list`'s generation on (by
  which `course_view::marks`, `road_course::here` and `course_run`'s courses build again), once no
  timed run is under way; a lot file is taken in by `challenge_file::reload_lot` and the lot's
  starts are drawn again (`world::redraw_lot_starts`).

## 4. One frame

A dynamic view of the `Update` schedule. Physics runs as many 1 ms ticks as real time owes
it (about 17 at 60 frames a second), then the views draw the state those ticks left.

```mermaid
sequenceDiagram
    participant C as control
    participant I as Stage::Input (seat)
    participant P as Stage::Physics
    participant O as origin
    participant V as View · Camera · Hud
    participant W as stream workers

    I->>I: devices → seat (gather_input), then what was pressed (act)
    I->>P: the seat's RawInput for this frame
    C->>P: up to 8 queued requests run on the Sim, before its ticks
    loop n ≈ dt / 1 ms (dt capped at 50 ms)
        P->>P: controllers (shaping) → contact forces → Car::step
    end
    P->>O: the view place (the car shown, or its holder's camera), then rebase the render origin if it is far
    O->>V: pose meshes, camera, HUD, drawer
    W-->>V: finished chunk meshes, a few per frame
    Note over W: on the web: built on the main thread, time-boxed
```

The driver's input is held for the whole frame while its ticks run; the shaping layer ramps
it, so this shows as up to one frame of latency, not as steps.

After the views are drawn, `engine_fixes` empties the engine's own lists of drawing jobs
(render world, `RenderSystems::Cleanup`), so that a view that stops drawing leaves none
behind; it goes when the engine does this itself (`design.md`, "Two faults of the engine").

Which camera gets the sun's shadows is decided by render layers, not by the frame's order:
a view in flat light (the minimap) sees the world on its layer (`views::FLAT_LAYER`, which
every mesh without layers of its own carries beside layer 0, and `world`'s sky fill too)
and is lit by a shadowless sun of its own (`views::FlatSun`), so only the 3D views' cameras
have shadow cascades, each its own; `quality` drops the cascades Bevy builds for cameras
that never draw them (the 2D ones, and the minimap's) before they are culled. What one view
must not see of another's is on layers too: a view's 3D camera sees the world's layer 0 and
its own (`views::eye_layer`: its painted dome, centred on it), its map's camera the flat
light's layer and its own (`views::picture_layer`: that dome). The globe's camera sees a
layer of its own (`globe::LAYER`), which nothing of the world is on.

Which sky is drawn is decided by the preset at run time: `quality::apply` sets
`sky::set_painted` (on `low`) before it restyles the chunks and the far field, since what
casts follows the sky; `world::switch_sky` then dresses or undresses the views' cameras and
swaps the atmosphere for the painted domes and fill light, and the skid marks' lighting
(`effects`) and the flat lighting of every opaque material (`world::flat_light`) follow
the same flag. Builds without the real sky (web, iPad, hole checks) see `sky::supported` false and never switch.

## 5. Review

### What holds up

| Choice | Why it pays |
| --- | --- |
| Physics on `nalgebra`, f64; its one file is a car's, read before anything moves | Deterministic, testable alone; the hashed regression trace is possible at all. |
| A `Sim` that needs no Bevy app | The self-test, replays, `--where`, `--headless`, the road evaluation and the control handler run headless on the code the game runs. |
| The `Terrain` trait at the bottom | Real roads plug into the physics without the physics knowing about maps. |
| One folder per car | The rest of the game is car-agnostic; command-line flags cannot fall behind; a car needs no build. |
| Floating render origin | A frame up to 200 km from its centre in f64, small f32 numbers on the GPU. |
| Chunk streaming with hysteresis and a lead point | Worker threads natively, a time-boxed main-thread stand-in on the web, one job queue. |
| One ground set, drawn and felt | What a wheel stands on is the triangle the picture shows, for the parts moved into the set so far; a survey test counts where the two still differ. |
| MCP over a protocol, not a link | The relay stays tiny and never touches files; the game owns all state. |

### Findings, most important first

1. **The control port ran JSON lines that arrived inside an HTTP request** (fixed). A web
   page open on the same machine could POST to `http://127.0.0.1:47777` while the game ran
   with `--control`: the request line and headers failed as JSON, and a JSON line in the
   body ran. Now each connection's first line decides what it is: a JSON object starts
   the JSON-lines channel (from this computer only), an HTTP request line goes to the
   tuning page's server (`control_web.rs`), whose calls need the run's key, and anything
   else is refused. See [developing.md](developing.md#the-tuning-page) for the page's
   other guards.
2. **The baker shipped inside the game** (fixed). The game and the scene crate depend on no
   baker: what they drew with stands in `m7_scene::shapes`.
3. **`m7-app` is one binary crate with no library inside** (begun: the controls and the files are
   crates of their own, `m7-controls` and `m7-files`). About 170 modules, and some 30 more of
   tests, sit flat under `main.rs`. The core compiles with Bevy, so its tests build the whole
   engine, and test-only modules (`road_eval`, `stream_tests`, `village`, `crash_tests`,
   `rail_tests`, ...) live in `src/` behind `#[cfg(test)]`. Most
   modules name each other in one circle, so none of them can be taken out alone. *Change:* a
   `m7-sim` crate holding the core (sim, contact, cones, the places, tuning, `control::handle`, the physics half of
   each car's `game:` part); the game keeps the plugins. The way there is the list in
   `crates/m7-app/tests/module_directions.ron`: with it empty, the core's game code can move
   out; its tests that name modules above stay behind. What that saves in build time is not
   measured.
4. **`m7-mcp` typed the car list by hand** (fixed). Its tool descriptions name no car, engine or
   tyre set: they point to what `car_status` and `list_tunables` say of the car driven.
5. **La Scheggia's trace, which checks that the physics is sound, is run by hand.** The regression trace's hashes
   match a macOS build only. The test also compares her state each second within a
   tolerance, on every system (`crates/m7-physics/tests/common/near.rs`, which the game's
   tests read by its path), but `ci.yml` still skips it, so the check depends on a run
   by hand before each physics change. The earth behind walls has a gap of its own, on every
   system: `the_earths_triangles_are_the_walls_own` (`m7-scene`, `tests/ground.rs`) compares the
   ground set with the earth's builder, so it cannot see a change inside that builder.
   *Change:* the trace taken off the workflow's skipped tests, so that Linux runs it on
   every pull request; its cost is stated before that.
6. **Physics shares the main thread with rendering** (kept on purpose). Physics time adds
   to frame time, and a stall over 50 ms is dropped rather than caught up. A physics
   thread would decouple them, but the web build is single-threaded and rewind, the
   control channel and snapshots rely on the simple order. Still to measure: the heaviest
   car's physics time per frame in the browser.
7. **A few very large files.** Over 3 500 lines: `road_view.rs`, `scenery_view.rs`, `course_run.rs`,
   `model_car.rs`, `globe.rs`, `world.rs` (the lot's picture), `terrain.rs` and `ground.rs` in
   `m7-scene`, and `car.rs` in the physics.
   (`vehicles.rs`, once about 7 500 lines, is small since the bodies come from files, for the
   game and for the tests.)

### How the review was made

From the crate manifests, every module header in the three larger crates, `main.rs`'s
schedule, `sim.rs`, `control.rs`'s connection loop, `ci.yml` and the existing docs.
Import counts come from a search for `crate::<module>` and are approximate. Nothing in
findings 1 to 7 has been built or run.
