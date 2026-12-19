# 7m: architecture

How the workspace is put together, drawn as C4 views (context, containers, components,
and one dynamic view of a frame), followed by a review: what holds up, and what to change.
The model and its figures are in [design.md](design.md); building, tools and options in
[developing.md](developing.md).

The diagrams are Mermaid flowcharts, which GitHub draws in place. Mermaid's own C4 diagram
types are still marked experimental and lay out poorly, so the C4 levels are drawn as
flowcharts with the C4 conventions: boxes for people, systems and containers, a dashed
edge for what lies outside, labelled arrows in the direction of use.

Line counts and module lists are as of main `2511065` (18 December 2026, with the ground set's
second stage); they are there to give a sense of scale and will drift.

## 1. System context

Who and what the simulator touches. The map data never reaches a player directly: scenes
are baked offline and shipped as release assets.

```mermaid
flowchart LR
    driver(["Driver / owner<br/><i>keyboard, gamepad, wheel, touch</i>"])
    ai(["AI assistant<br/><i>MCP client</i>"])
    sim["<b>7m simulator</b><br/>sim-level car physics on real roads<br/>(two scenes: a coast road, a lake valley)<br/>and practice areas, with timed runs<br/><i>macOS · Linux · Windows · iPad · web</i>"]
    wheel["Racing wheel<br/><i>HID device</i>"]
    rel["GitHub releases<br/><i>scenes-N assets</i>"]
    data["Map and elevation data<br/><i>OpenStreetMap, lidar terrain models<br/>(two regions), orthophotos</i>"]

    driver -- "drives, runs against the clock,<br/>tunes setups, leaves notes" --> sim
    ai -- "setup commands (through m7-mcp)" --> sim
    sim -- "force feedback" --> wheel
    rel -- "scene files" --> sim
    data -. "baked offline by m7-bake" .-> rel

    classDef ext stroke-dasharray: 5 4
    class wheel,rel,data ext
    style sim fill:#ffe600,stroke:#111,color:#111
```

## 2. Containers

Four crates: two programs a player runs (`7m`, `m7-mcp`), one developer tool (`m7-bake`),
and the libraries under them. Dependencies go one way, game → scene → physics; nothing
points back up.

```mermaid
flowchart TB
    driver(["Driver + wheel"])
    ai(["AI assistant"])
    raw[("data/<br/><i>raw map data, not in git</i>")]

    subgraph ws["7m workspace"]
        direction TB
        game["<b>7m</b> (m7-app)<br/>Bevy + egui game: window, input, views,<br/>HUD, audio, force feedback, Sim core,<br/>control channel"]
        mcp["<b>m7-mcp</b><br/>stdio MCP server, serde_json only"]
        scene["<b>m7-scene</b> (lib)<br/>scene format, SceneTerrain, the ground set, geo<br/>+ the bake module"]
        bake["<b>m7-bake</b> (bin in m7-scene)<br/>raw data → .m7scene<br/>(roads, ground, villages, lakes)"]
        phys["<b>m7-physics</b> (lib)<br/>nalgebra only, f64, no I/O<br/>FEM frame, linkages, tyres, driveline, RK4"]
        files[("assets/scenes/*.m7scene<br/><i>from a scenes-N release,<br/>checksums in packaging/scenes.txt</i>")]
        user[("User folder<br/><i>controls, setups, car.json,<br/>best times and records,<br/>telemetry.csv, notes;<br/>web: localStorage</i>")]
    end

    driver -- "input / force feedback" --> game
    ai -- "MCP, JSON-RPC over stdio" --> mcp
    mcp -- "JSON lines, TCP 127.0.0.1:47777<br/>(only with --control)" --> game
    browser(["Browser, phone or tablet"]) -- "HTTP: tuning page, live status<br/>(--control; --control-lan for the network)" --> game
    game -- "loads Scene, SceneTerrain;<br/>draws the ground set's chunks" --> scene
    game -- "Car::step at 1 kHz" --> phys
    scene -- "implements Terrain" --> phys
    game -- "reads" --> files
    game -- "reads / writes" --> user
    raw --> bake
    bake -- "writes" --> files

    style game fill:#ffe600,stroke:#111,color:#111
    style scene fill:#ffe600,stroke:#111,color:#111
    style phys fill:#ffe600,stroke:#111,color:#111
```

| Container | Kind | Depends on | Size |
| --- | --- | --- | --- |
| `m7-physics` | library | `nalgebra` | about 16 000 lines |
| `m7-scene` | library + `m7-bake` | `m7-physics`, `serde`, `ron`, `image` (JPEG), `miniz_oxide` | about 32 000, of which `bake/` about 20 000 and the ground set (`ground.rs`) about 3 600 |
| `m7-app` (`7m`) | binary | `m7-physics`, `m7-scene`, Bevy, egui, `hidapi` (native), `wasm-bindgen` (web), `winresource` (build script: the icon in `7m.exe`) | about 117 000 |
| `m7-mcp` | binary | `serde_json` | about 300 |

`m7-mcp` shares no code with the game, only the control channel's protocol: it reads and
writes no files and keeps no state of its own.

## 3. Components of the game

The modules of `m7-app` fall into five groups. The simulation core in the middle imports
no Bevy: it is the same code the window, the self-test, `--replay`, `--where`, the road
evaluation and the control channel's tests run.

```mermaid
flowchart TB
    subgraph input["Input (Bevy)"]
        i1["input · keymap · wheel bindings<br/>touch · touch_menu · ios_pad"]
    end

    subgraph svc["Services"]
        direction LR
        control["control · control_web · qr<br/>MCP lines and the tuning page,<br/>handle() on Sim"]
        tele["telemetry · rewind<br/>drivelog · road_records<br/>(the coast road's records)"]
        tools["selftest · replay · where<br/>snapshot · notes · bench<br/>results_demo · scene_watch<br/>(--watch-scene: the scene read again)"]
        store["store · paths · cli"]
    end

    subgraph core["Simulation core: plain Rust, no Bevy"]
        direction LR
        simc["<b>Sim</b> (sim.rs)<br/>tick: shaping → contact → Car::step, 1 ms<br/>advance: accumulator, catch-up ≤ 50 ms"]
        shaping["shaping<br/>steering rate, stick law,<br/>countersteer, pedal ramps"]
        contact["contact · cones<br/>crush per car piece,<br/>guard-rail deflection"]
        places["layout · training · circuit<br/>test_yard · field (a place's ground<br/>as one height field)<br/>courses · road_course · laps · results<br/>(timed runs, best times, a visit's laps)"]
        cars["cars: CarDef table<br/>tuning registry · scene"]
    end

    subgraph views["Views (Bevy plugins, egui)"]
        direction LR
        v1["world · road_view · scenery_view<br/>structures_view · junction_view<br/>training/circuit/yard/course views · sky"]
        v3["stream: 256 m chunks on<br/>worker threads, far field<br/>origin · meshes"]
        v4["car_view · vehicles<br/>cabins · parking"]
        v5["hud · minimap · help<br/>drawer · effects · camera<br/>course_run · run_hud · name_prompt<br/>(the run HUD and its start)"]
    end

    subgraph edge["Platform edges"]
        direction LR
        ffb["ffb: HID reports<br/>(not web, not iOS)"]
        audio["audio:<br/>synthesised voice"]
        web["web · stream_web<br/>(wasm32 only)"]
        qual["quality governor"]
    end

    phys[["m7-physics"]]
    scn[["m7-scene"]]

    input -- "RawInput, per frame" --> core
    svc -- "commands, records, headless runs" --> core
    core -- "state, read after Stage::Physics" --> views
    core -- "state" --> edge
    core -- "Car::step" --> phys
    core -- "RoadScene, terrain" --> scn
    v3 -- "chunk geometry; the ground set's<br/>triangles, drawn as they are felt" --> scn

    style core fill:#ffe600,stroke:#111,color:#111
```

Points that hold the design together:

- **One `Sim`.** `sim.rs` owns the car, the shaper, contacts, cones and the scene. Bevy
  holds it as the `SimRes` resource; nothing outside `Stage::Physics` and the control
  system changes it. Views and the HUD only read it.
- **One descriptor per car.** The game asks a car's `CarDef` (`cars/mod.rs`), never which
  car it is; its command-line flags and `--help` come from the descriptor too. `AGENTS.md`
  ("Adding a car") lists the files a new car takes.
- **World in f64, GPU in f32.** Physics runs in world coordinates; everything drawn is
  placed relative to a render origin kept near the car (`origin.rs`).
- **One store.** User files go through `store`: plain files natively, `localStorage` in
  the browser.
- **Timed runs are data in the core, drawn outside it.** A run's rules, penalties, best
  times and laps are plain data (`courses`, `laps`, `results`); `course_run` watches the
  car after each physics step and queues what the run HUD shows, `run_hud` draws it in
  egui and `name_prompt` asks who is driving. Times are saved in game runs only, never
  by a tool run.
- **One ground, drawn and felt.** In a real-road scene, the ground that is built on top of
  the terrain (the railway bed, kerbs, station platforms, rail bridge decks' tops and the
  fills behind their ends, the earth behind retaining walls) is one classified set of
  triangles per 256 m chunk (`m7-scene`'s `ground.rs`), a function of the scene file alone. The views draw a chunk's
  triangles (all but the walls' tops, which each wall's own mesh draws) and
  `SceneTerrain` answers the wheels from the same triangles, so the picture
  and the physics cannot drift apart there. A coarse map turns a lookup away at once
  where no such part can lie. Still outside the set, each with its own drawing and its own
  feel: the terrain, the roads and junctions, minor roads, and the solids (walls,
  parapets, trees, posts); [design.md](design.md) lists the stages that move them in and
  what is left of the older special cases. The Scrub Loop has the same property by another
  route: its land and track are one height field (`field.rs`) whose triangles are both
  driven on and drawn.
- **Scenes differ by data, not by code.** The coast road and the lake valley are two
  baked files of one format (version 9, which added the drawing rules a scene was baked
  for; version 8 added lakes, each at its own level, and ground above 605 m; files of
  version 3 to 8 still load). The game picks one from its scene
  list. The one road course is the coast road's; each record notes the scene it was set
  on. The list also holds region
  bakes, a part of a scene baked alone for quick map edits (`tusa-village`, Castel di Tusa;
  `cefalu-town`, Cefalù's streets): made locally with `m7-bake --region`, never shipped, and
  skipped by the scene key when their file is missing. With `--watch-scene`,
  `scene_watch.rs` notices a region bake written again by `m7-bake --region ... --watch`,
  reads it off the frame and hands it to `Sim::reload_scene`; the world is rebuilt round the
  car. A place's own pieces the map lacks are code in the baker, one module per place
  (`bake/cefalu.rs`: the cathedral terrace's stair, railing and palms, the Lungomare's
  trees); rules shared by every scene are modules of their own (`bake/dead_end.rs`: a
  street's dead end and the room to turn there, which decides its no-exit sign).
  One exception: the drawing that came with Cefalù's town (`low`'s ranges and paving
  grid, wall feet, stone monuments) is held back from the scene files players already
  have. The baker writes the drawing rules it bakes for into the file (`Scene::drawing`,
  format v9) and the game draws a scene with the town's look when they say so
  (`scene::town_look`): the coast road and its region bakes have it (each scene's spec
  says which rules it is baked for), the Busa and a file of version 8 or older (scene
  pack 3) are drawn as before.

## 4. One frame

A dynamic view of the `Update` schedule. Physics runs as many 1 ms ticks as real time owes
it (about 17 at 60 frames a second), then the views draw the state those ticks left.

```mermaid
sequenceDiagram
    participant C as control
    participant I as Stage::Input
    participant P as Stage::Physics
    participant O as origin
    participant V as View · Camera · Hud
    participant W as stream workers

    C->>P: up to 8 queued requests run on the Sim
    I->>P: RawInput for this frame
    loop n ≈ dt / 1 ms (dt capped at 50 ms)
        P->>P: shaping → contact forces → Car::step
    end
    P->>O: rebase the render origin if the car is far from it
    O->>V: pose meshes, camera, HUD, drawer
    W-->>V: finished chunk meshes, a few per frame
    Note over W: on the web: built on the main thread, time-boxed
```

The driver's input is held for the whole frame while its ticks run; the shaping layer ramps
it, so this shows as up to one frame of latency, not as steps.

Which camera gets the sun's shadows is decided by render layers, not by the frame's order:
the minimap sees its own layer (`minimap::MAP_LAYER`, which every mesh without layers of its
own carries beside layer 0, and `world`'s sky fill too) and is lit by a shadowless twin of
the sun, so only the road view's camera has shadow cascades; `quality` drops the cascades
Bevy builds for cameras that never draw them (the 2D ones, and the minimap's) before they
are culled.

Which sky is drawn is decided by the preset at run time: `quality::apply` sets
`sky::set_painted` (on `low`) before it restyles the chunks and the far field, since what
casts follows the sky; `world::switch_sky` then dresses or undresses the main camera and
swaps the atmosphere for the painted dome and fill light, and the minimap's exposure
(`minimap`), the skid marks' lighting (`effects`) and the flat lighting of every opaque
material (`world::flat_light`) follow the same flag. Builds without
the real sky (web, iPad, hole checks) see `sky::supported` false and never switch.

## 5. Review

### What holds up

| Choice | Why it pays |
| --- | --- |
| Physics with `nalgebra` only, f64, no I/O | Deterministic, testable alone; the hashed regression trace is possible at all. |
| A `Sim` with no Bevy in it | The self-test, replays, `--where`, the road evaluation and the control handler run headless on the code the game runs. |
| The `Terrain` trait at the bottom | Real roads plug into the physics without the physics knowing about maps. |
| One `CarDef` per car | The rest of the game is car-agnostic; command-line flags cannot fall behind. |
| Floating render origin | 15 km scenes in f64, small f32 numbers on the GPU. |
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
2. **The baker ships inside the game.** Nothing gates `m7-scene::bake`, so every game
   build, the web one included, compiles it and its three extra dependencies, and the
   game calls into it at run time (among others `road_course` uses
   `bake::lane_offset_left` and `road_view` uses `bake::structures::GroupDeck`; `sim`,
   `scene`, `scenery_view`, `structures_view`, `parking` and `layout` call it too). The
   scene crate's own runtime depends on it as well: the ground set uses
   `bake::railway::DeckFrame`, and `terrain.rs` uses `bake::index::SegIndex` and
   `bake::structures::group_deck`. The cost in download size has not been measured.
   *Change:* move the helpers the runtime needs, the scene crate's included, into
   `format` or `terrain`, and put `bake` behind a `bake` feature that `m7-bake` and the
   village tests turn on.
3. **`m7-app` is one binary crate with no library inside.** About 88 modules sit flat
   under `main.rs`. The Bevy-free core compiles with Bevy, so its tests build the whole
   engine, and test-only modules (`road_eval`, `stream_tests`, `village`, `crash_tests`,
   `rail_tests`, ...) live in `src/` behind `#[cfg(test)]`. `sim` is imported by 41
   files. *Change:* a `m7-sim` crate holding the core (sim, shaping, contact, cones, the
   places, tuning, `control::handle`, the physics half of each `CarDef`); the game keeps
   the plugins. Most of the work is splitting each car's descriptor into a simulation half
   and a drawing half; its size is an estimate until it is tried.
4. **`m7-mcp` types the car list by hand.** Its tool descriptions name the cars, engines
   and tyre sets in prose, and each new car must update them. *Change:* a `describe`
   request on the control channel that answers from the `CarDef` table, used by `m7-mcp`
   to fill its descriptions on connect, with today's text as the fallback when the game is
   not running.
5. **"The roadster must not change" is checked by hand.** The regression trace's hashes
   match a macOS build only, so `ci.yml` skips it and the check depends on a Mac run
   before each physics change. The same holds for one check of the ground set: the hash
   that ties the earth behind walls to the code before the set
   (`the_earths_triangles_are_mains`) is compared on macOS arm64 only; on Linux that test
   runs its two other checks, which cannot see a change inside the earth's builder.
   *Change:* a macOS job that runs only that test, only when
   `crates/m7-physics/**` changes. Its cost has not been measured and must be stated
   before it is added (macOS minutes cost about ten times Linux ones).
6. **Physics shares the main thread with rendering** (kept on purpose). Physics time adds
   to frame time, and a stall over 50 ms is dropped rather than caught up. A physics
   thread would decouple them, but the web build is single-threaded and rewind, the
   control channel and snapshots rely on the simple order. Still to measure: the heaviest
   car's physics time per frame in the browser.
7. **A few very large files.** `vehicles.rs` (about 7 500 lines), `road_view.rs`,
   `scenery_view.rs`, and `car.rs` in the physics. The mesh hash tests make splitting
   `vehicles.rs` by kind safe; best done with the next vehicle rather than on its own.

### How the review was made

From the crate manifests, every module header in the three larger crates, `main.rs`'s
schedule, `sim.rs`, `control.rs`'s connection loop, `ci.yml` and the existing docs.
Import counts come from a search for `crate::<module>` and are approximate. Nothing in
findings 1 to 7 has been built or run.
