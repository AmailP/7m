# The scene editor

A design note for the owner's review. Nothing here is built, baked, downloaded or
measured: what exists today is read from the docs and the code of main `e85ebc9`
(release 0.3.0, scene pack 3); efforts are rough estimates and flagged as such. It
follows the roadmap's second block (a flyby, then an editor "where we can load the scene
and visualize, annotate, edit together") and is written to fit the Italy plan (issues 67
to 73, pull request 74) and `docs/scene-pipeline.md`.

## 1. Today

- What a scene holds beyond its source data is hand work in one text file per scene,
  `crates/m7-scene/features/<scene>.ron` (292 lines for `tusa-cefalu`): paved squares,
  jetties, lot walls, wall heights, landmarks, parking rows. A few pieces of one place are
  constants in code (`bake/cefalu.rs`: a stair, a railing, palms, a line of trees).
- Only the baker can turn an entry into something drawn and driven, and it needs the
  lidar: 0.3 GB of inputs for the coast road, 4.6 GB for the Busa. A player has neither.
  The kinds differ in how much they need (read from the code, not run):
  - **From the loaded scene alone:** jetties, parapets, a mapped wall's height, Cefalù's
    stair, railing, palms and trees (`bake/cefalu.rs`). Parking rows need no builder: the
    game already reads them from a file beside the scene.
  - **Woven into the bake:** paved squares and lot walls. A square's level is a median
    of the 1 m lidar; `junction::build` then merges it with the roads into the junction
    patches, reading the orthophoto; lot walls change the ground heights and the roads'
    edges; the paving repaints the ground cover, which decides where trees stand
    (`bake/mod.rs` `digitised_squares` and `digitised_walls`, `bake/junction.rs`).
- A baked building, wall or tree carries no id and no name (`format.rs`), so nothing in
  a loaded scene can be named from outside it.
- The edit loop: `m7-bake --region NAME --watch` bakes one place again on every save (9
  to 15 s) and `7m --watch-scene` reads the new file off the frame and rebuilds the world
  round the car (`scene_watch.rs`, `Sim::reload_scene`). Castel di Tusa took eleven
  rounds of it, each one: edit text, bake, render, compare.
- The owner's notes (`notes.rs`): a held frame, numbered pins, and for each pin the point
  where the camera's ray meets the ground. The picking an editor needs is there.
- Cameras follow the car (chase, cockpit, orbit, top-down); nothing flies free.
- Panels are egui (the setup drawer); the control channel and `m7-mcp` change setups, not
  scenes.
- The game is one program with no library inside (`docs/architecture.md`, finding 3), and
  the baker's code ships inside it (finding 2). Both matter below.
- `docs/scene-pipeline.md` already proposes the hand work as data with its basis: the
  kinds `Stair`, `Edge`, `Trees`, `Tweak`, and "an override always wins". The Italy plan's
  decision 5 says later town detail comes from other people in that form.

## 2. What the editor is

A program of its own, `7m-edit`, beside the game in every desktop package. A player
opens a scene, flies over it, and adds or changes what stands on the ground. The edit is
a small file in the player's folder. Editor and game lay it over the released scene when
they load it, so it is seen and driven at once, with no bake and no source data. To
share it, the player sends the file; once the owner accepts it, it joins the tracked
feature file and reaches everyone with the next scene pack.

```
7m-edit  [ tusa-cefalu v ]  layer: my-cefalu.ron *      [Undo] [Save] [Drive here]
+---------------------------------------------------------------+---------------+
|                                                               | Paving        |
|        (the scene, free camera: fly with keys and mouse,      |  name  quay   |
|         click the ground to drop a corner, drag to move)      |  finish setts |
|                                                               |  parapet 2-5  |
|   tools: Select  Paving  Wall  Stair  Trees  Parking  Note    |  basis  ...   |
+---------------------------------------------------------------+---------------+
```

**What an edit can do:** add paving (a square, a quay, a car park) with its finish and
parapet; add a wall or give a mapped one its height; add a stair, a terrace edge with a
railing, trees and palms, parking rows; change one thing that is there (a building's
colour, height or windows; hide it); pin a note to a point.

**What it cannot do:** move a road, a junction or the ground. Those come from measured
data through the baker. In the editor that is a pinned note ("this bend is too tight"),
sent in with the file and answered by a rebake.

## 3. Approaches considered

1. **The edit is laid over the released scene at load (chosen).** The builders that
   today live in the baker become shared code; the editor and the game run them on the
   heights already in the scene file, the baker runs the same code on the lidar. One
   format, an edit shown at once. Cost: that part of the baker is taken apart once, and
   paving is the exception to "one code path": a live paving lies over the baked ground
   at the scene's own heights (2 m apart in today's scenes), while the bake levels it
   from 1 m lidar and merges it with the roads. The two differ at the paving's edges
   until the edit is baked in, and the note says so wherever it matters.
2. **The editor previews, a rebake makes it real.** Cheap, and all the owner alone would
   need. A player could never drive their own edit: it does not meet "players from the
   start".
3. **The baker and its inputs go to players.** 0.3 to 4.6 GB per scene, and sources
   whose licences do not all allow passing them on. Ruled out.

For the program itself: a mode inside the game (one program on every platform) against
a separate program. The owner chose the separate program; the cost is the split of the
game's code in section 4 and one more program in each package.

## 4. The architectural changes

**A layer: the edit as a file** (`m7-scene`, new module `layer.rs`). *What:* a layer is
the feature file's own format with a head: the scene's name, the checksum of the scene
file it was made on, the author's name, a format number. Its entries are today's kinds,
the kinds `docs/scene-pipeline.md` proposes (`Stair`, `Edge`, `Trees`, `Tweak`), and
`Note` (a point and a text). Every entry carries a name and a `basis` line. Every point
of a new layer is written as zone and UTM metres (today the squares are, with the zone
implied; landmarks and parking rows are in the scene's own frame and stay so in the
tracked file). A change to something that exists names it by a stable id, never by its
place in a list; the scene file must first carry such ids (next item but one). *Why:* one format from the player's folder to the tracked file, and entries that
keep their meaning when the Italy plan cuts scenes into tiles (a layer is then filed by
the tile holding each entry's anchor). *Cost:* small.

**Shared builders** (`m7-scene`: a module outside `bake`, here called `overlay`).
*What:* each entry kind is built by a function from the entry and the loaded scene to
scene parts. `Scene::with_layers` applies layers in order, released content first, the
player's last, and reports any entry that matched nothing. Two groups, from section 1:
- *The kinds that need the loaded scene alone* (jetties, parapets and free-standing
  walls, stairs, terrace edges, trees) move out of `bake/mod.rs`, `bake/junction.rs`
  and `bake/cefalu.rs` as they are; the baker calls the same functions, so its bytes
  should stay (checked by comparing both scenes).
- *Paving* gets a second, simpler builder for a live layer: a patch laid over the baked
  ground, clipped against the roads' edges, drawn and felt through the ground set. It
  does not rebuild junction patches, move trees or repaint the cover. When the entry is
  accepted, the baker builds it its own way, as today. *Lot walls that reshape the
  ground* are not a live kind: a player's wall stands on the ground as it is.
*Why:* what the editor shows is, for most kinds, what the baker will build, and for
paving close to it. It is also half of finding 2's change (what the running game needs
moves out of `bake`). *Cost:* the largest item.

**Ids in the scene file** (`format.rs`, the baker). *What:* buildings, walls and trees
gain an optional stable id (the OpenStreetMap id, or the feature's name). *Why:*
`Tweak` and "hide" must find their object in a loaded scene, and the Italy plan's stage
3 asks for looks seeded by such ids anyway. *Cost:* a format change with its reader for
older files, timed with a scene pack; until then a change finds its object by position.

**Drawn and felt, with layers** (`m7-scene` `ground.rs`, `terrain.rs`; `m7-app`
`stream.rs`). *What:* the ground set and `SceneTerrain` are built from the scene with
its layers applied, so a player's paving, wall or stair is felt by the wheels as it is
drawn. "A function of the scene file alone" becomes "of the scene file and its layers".
After an edit only the 256 m chunks it touches are built again. *Why:* the project's
rule that the picture and the physics cannot drift apart must hold for edits too.
*Touches:* the one-world work in progress; to be timed with that session. *Cost:* medium.

**The game's views as a library** (`m7-app`). *What:* `m7-app` gains a library target;
`7m` becomes a thin program over it. `7m-edit` is a new crate, `m7-edit`, that uses the
same views (`world`, `road_view`, `scenery_view`, `structures_view`, `junction_view`,
`stream`, `origin`, `meshes`, `sky`, `quality`, `camera`, `store`, `paths`) with no car
and no `Sim`. *Why:* a separate program must draw a scene exactly as the game does. It is
the first step of finding 3, and leaves the `m7-sim` split for later. *Cost:* medium;
mostly visibility and start-up code. No new dependency: Bevy, egui and `ron` are there,
and the editor lists scenes and layers from the folders itself instead of a file dialog.

**The editor** (`m7-edit`). A free camera (`fly.rs`, in the library so the game has it
too); picking (the ray to the ground from `notes.rs`, and the nearest wall, tree or
footprint under it); the tools of section 2; a properties panel; an undo list; the list
of layers with each one on or off; Save; "Drive here", which starts the game at the
camera's spot. Desktop first (macOS, Linux, Windows); the browser follows with the
central place (section 6); the iPad is open.

**The game** (`m7-app`). `scene.rs` reads the player's layers from the user folder
(`edits/<scene>/`, through `store`) and applies them; `--edits FILE` and `--no-edits`;
`scene_watch.rs` watches layer files as it watches scene files, so with editor and game
both open a save shows in the game after about a second: this is "edit together", for
two people or for a player and an assistant editing the same text file. A free camera
on a key (the flyby), with a key to put the car down where the camera is. A line on the
HUD when a layer is on. A timed run on a scene with a player's layer on is kept apart
from the records of the released scene (`road_records`). The self-test, the tests and
the picture tools run without layers unless given one, so their lines stay as they are.
60 fps is the floor: layers are applied at load and off the frame, and the frame rate
is reported for every stage that draws more.

**The baker and the way back** (`m7-bake`). The tracked feature file is the first
layer of every bake, built by the shared builders. `m7-bake --check-layer FILE` reads a
sent-in file with no source data: does it parse, is it inside the scene, what does it
add, change and hide, which entries match nothing. Accepted entries are moved into the
tracked file with their author and basis; `SCENE-LICENCE.md` gains a list of
contributors. The next scene pack bakes them for everyone.

**Docs with each stage:** the manual (a chapter for the editor, the flyby keys), the
help card, `docs/developing.md` (options), `docs/architecture.md` (the library, the new
crate, the layer's path), `docs/real-roads.md` (the edit loop), README pictures.

## 5. Stages

| | Stage | A player gains | Checked by | Effort (rough) |
| --- | --- | --- | --- | --- |
| 1 | The flyby: a free camera in the game, and "put the car here" | a look round any scene from the air | pictures; self-test lines unchanged; frame rate | 1 week |
| 2 | The library, and `7m-edit` as a viewer with pinned notes saved to a layer | opens a scene, flies, leaves notes to send in | same self-test lines from the thin `7m`; packages run what they contain | 1 to 2 weeks |
| 3 | Layers laid over at load, the kinds that need the scene alone: walls and parapets, jetties, trees, parking rows; the game reads and watches them | edits a scene and drives it at once | both scenes' bytes compared before and after; a tracked jetty taken out and laid back as a layer gives the same picture; drawn against felt on an edited chunk; frame rate | 2 to 4 weeks |
| 4 | Live paving, stairs and terrace edges; undo; `bake/cefalu.rs`'s constants become entries | paves a square or a quay and drives on it | a tracked square as a live layer beside its bake, the difference at its edges measured and shown; Cefalù's pictures unchanged after the move | 3 to 4 weeks |
| 4b | Ids in the scene file; `Tweak` and hide | changes what is there (a building's colour, height, windows), not only adds | older scene files still load; with a scene pack | 1 to 2 weeks |
| 5 | Sending in and accepting: the file to send, `--check-layer`, credit, a contributor's page in the docs | their work in everyone's game | a sent-in file taken through to a bake once | 1 week |
| 6 | The central place (section 6): edits submitted from the editor, checked and pictured by a service, accepted by the owner | sends an edit with one button and sees where it stands | a submitted layer taken through to a scene pack once | open; its own note, with monthly costs |
| 7 | The editing agent (section 6): a place asked for is edited by an agent the project runs | asks for a place and gets it | the agent's layer passes the same checks as a player's | open; its own note, with the cost per request |
| 8 | Later, each with a note of its own: timed challenges as files edited here; the editor on iPad; layers per tile with the Italy plan's stage 3 | | | open |

Each stage merges and can ship alone. Stages 1 and 2 wait for nothing. Stage 3 is timed
with the one-world work and with scene pack 4 (Cefalù's town), which changes the same
feature file. Stage 4b rides on a scene pack that changes the format anyway. Stage 4's
move of the Cefalù constants is step 3 of
`docs/scene-pipeline.md`: done once, there or here.

## 6. Where this is going

The owner's direction, given after reading the stages (19 December 2026): "In the end
this will probably be a backend tool with a web or native ui. Where people can submit
their edits to a central place. Or ask for some specific places to be edited
automatically by a dedicated agent we maintain and operate."

Stages 1 to 5 stay as they are, because each leaves a piece that end state needs. What
the direction adds to them:

- **The layer file is the contract.** A player's editor, the central place and the
  agent all produce and read the same file. Its head already names the scene, the scene
  file it was made on and the author; it gains the state of a submission (sent, checked,
  accepted, in which scene pack).
- **Everything a service must do runs without a window.** Checking a layer
  (`--check-layer`), applying it (`Scene::with_layers`) and picturing it (`7m --shots`
  with `--edits`, offscreen) are command-line steps from stage 3 and 5 on. The service
  is then those steps behind an address: receive a layer, check it, render before and
  after pictures, queue it for the owner's yes, and hand accepted layers to the next
  bake on the Italy plan's bake machine.
- **The editor's interface must also run in a browser.** The game already builds for
  the web with the same drawing code; the library of stage 2 keeps that build compiling
  with the editor's panels in it, so "web or native" is a packaging choice and not a
  second editor.
- **The agent is one more author.** It works as the assistant does today on a town:
  reads the scene and public descriptions, writes entries with their basis, renders
  pictures, compares, and submits a layer that passes the same checks and waits for the
  same yes. Its tools are the command-line steps above plus the `m7-mcp` tools left
  open in section 8. The project's rules bind it as they bind a person: reference
  pictures are looked at and measured, never copied or traced, and every entry says
  where it comes from.

To settle in the notes of stages 6 and 7, all the owner's: where the service runs and
what it costs a month (the Italy plan's host holds files, it does not run checks);
accounts and how a sender is known; who may accept; the licence a contribution enters
under; what an agent's run costs and who may ask for one; which reference sources the
agent may read.

## 7. The owner's decisions (19 December 2026)

1. **What is edited:** a scene, the hand work of a place (paving, walls, stairs, trees,
   parking rows, a building's look). Timed challenges and cars are not in this editor.
2. **Who edits:** players, from the start.
3. **Where:** a separate editor program.
4. **What happens to an edit:** a small file, shown at once, sent in by hand at first;
   a central place to submit to, and an agent that edits on request, are where it is
   going (section 6).
5. **The limit:** an edit adds or changes what stands on the ground. Roads, junctions
   and terrain stay the baker's; in the editor they are pinned notes.
6. **The word** is scene: the scene editor.

## 8. My calls, and what is open

Calls made here, the owner's to overrule: laying edits over at load (approach 1); live
paving as a patch over the baked ground, close to the bake but not equal to it; ids
added to the scene file; the layer in the feature file's own format; a library target in `m7-app` and a new crate for
the editor; desktop first; runs on an edited scene kept apart from the records; no new
dependency.

Open, most important first:

- **The licence of a contribution.** What a sender states (their own work, from the game
  and their own knowledge, nothing copied from other sources) and under which licence it
  enters the scene data. Needed before stage 5; the owner's decision.
- **How sent-in files arrive until the central place exists:** a GitHub issue with the
  file attached (proposed, no cost) or a pull request.
- **One file or two in a package.** A separate program can be a second file of the
  game's size or the same file started under another name; the sizes are measured at
  stage 2 and the choice put to the owner then.
- **How close live paving comes to the bake:** level and edges, measured at stage 4 on
  Castel di Tusa's tracked squares. If the difference shows, the editor marks live
  paving as a preview of the bake.
- **Where a mapped wall's height finds its wall at load:** the scene file does not hold
  the source's wall lines; it waits for the ids of stage 4b.
- **A layer made on an older scene pack:** applied with a warning, or held back until
  looked at. Proposed: applied, with the HUD line saying so.
- **An assistant's tools** (`m7-mcp`: list a layer, add a note, move an entry). The
  text file and the watch already allow working together; tools wait for a need.
