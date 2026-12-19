# The scene editor

A design note for the owner's review. Nothing here is built, baked, downloaded or
measured: what exists today is read from the docs and the code of main `e85ebc9`
(release 0.3.0, scene pack 3); efforts and costs are rough estimates or left open, and
flagged as such. It follows the roadmap's second block (a flyby, then an editor "where
we can load the scene and visualize, annotate, edit together"), and leans on the Italy
plan (issues 67 to 73, pull request 74) and `docs/scene-pipeline.md`.

## 1. What the editor is

In the owner's words (19 December 2026): "An application where the user can load
scenes. And view positions with note annotated in the app with i. And ask an agent we
run to add details, or fix issues. And get its own baked [scene] (only the changed
[scene sections]). Drive it. And eventually ask to merge (or we decide to merge). The license is
clear since the beginning. Contributions are for everyone to use later. And
contributions are mostly done via the app, using agents, that we operate. Or the user
own tokens and agent (if the user configures it via MCP)."

So the editor does not build anything itself. The player points, says what is wrong or
missing, and may sketch it on anything in the scene as a hint; an agent does the work the way a town is built today; the project's baker
makes the result from the real source data; the player drives it.

```
 in the game                 in the editor                        at the project
 -----------                 -------------                        --------------
 drive, press I,      ->     load the scene, fly to the     ->    an agent reads the notes
 pin notes on the            pins, read the notes, sketch         and sketches and edits
 picture                     a hint, pick: "Ask for this"         the scene's inputs

                             the agent's edits appear       <-    each edit is sent as it
                             LIVE in the editor, on the           is made
                             scene, before any bake

 drive the result     <-     the baked sections replace     <-    then the changed sections
 (a variant of the           the preview: "Drive it";             are baked from the real
 scene)                      then "Ask to merge"            ->    data; the owner's yes:
                                                                  in the next scene pack
```

## 2. Today

- **Notes exist, on the ground only.** I or F12 holds the frame; each pin is saved with
  its pixel and the point where the camera's ray meets the ground (read from the
  module's own description; what a pin on a house front records is to be checked in
  stage 1), the scene, the car's position, the camera, and a `--shots` line
  that renders the same view again (`notes.rs`; a set is two pictures and a `.txt` in
  `7m-notes`). The text is written for a reader, not for a program.
- **The agent's method exists, done by hand.** `docs/building-a-town.md`: read the
  source data round the spot, change the feature file
  (`crates/m7-scene/features/<scene>.ron`) or a rule, bake the place alone (9 to 15 s),
  render, compare, again. The owner's notes are worked through this way now, by an
  assistant in a coding session with the whole repository open.
- **A place can be baked alone and swapped in while the game runs**
  (`m7-bake --region`, `--watch`, `7m --watch-scene`, `Sim::reload_scene`), but as a
  scene of its own, not as a piece of the full one.
- **Only the project can bake.** The inputs are 0.3 GB for the coast road and 4.6 GB
  for the Busa, and not every source may be passed on.
- **The scene list is fixed in code** (`scene.rs`, `SceneId`): a scene the game has not
  been compiled to know cannot be driven.
- **A baked building, wall or tree has no id and no name** (`format.rs`), so nothing in
  a loaded scene can be pointed at from outside it.
- **Only the baker builds.** What the feature file describes is turned into things to
  draw and drive by the baker alone; some kinds need only the loaded scene (jetties,
  parapets, a stair, trees), paving is woven into the roads' junctions from the lidar
  and the orthophoto (`bake/mod.rs`, `bake/junction.rs`; read from the code, not run).
- **Nothing flies free**: every camera follows the car. Panels are egui. The game is one
  program with no library inside (`docs/architecture.md`, finding 3).
- **`m7-mcp`** lets an assistant change a car's setup in the running game; it knows
  nothing of scenes.
- **Scene sections are a plan**: the Italy plan's stage 2 (a store of scene sections)
  and stage 3 (repeatable baking section by section, with a manifest), with a bake
  machine and a host for the sections chosen there.
- **Scenes are released under the ODbL 1.0** (`SCENE-LICENCE.md`), since they derive
  from OpenStreetMap data.

## 3. Approaches considered

1. **Notes, an agent, and the project's own bake (chosen; the owner's description).**
   The player contributes what only a person on the spot knows: where it is wrong and
   what it should be. The result is the real bake, from the real data, so what the
   player drives is what everyone would get. Cost: a service to run, agent runs to pay
   for, and "only the changed scene sections" waits for the Italy plan's stages 2 and 3; until
   then a request returns its place baked alone.
2. **Sketches the agent builds from.** The player draws in the editor on anything in
   the scene, the ground, a house front, a wall, a roof: an outline for paving, a line
   for a wall, a mark on a façade, points for trees, each with a few words. The drawing
   is a hint. The agent reads it with the notes, checks it against the source data, and
   makes the edit. This is part of the chosen approach (section 4, "A sketch").
3. **Live first, baked after.** The agent's edits are drawn in the editor at once, by
   the editor itself, on the scene the player has open; the bake of the changed
   sections follows and replaces the preview with the real thing. Also part of the
   chosen approach (section 4, "Live in the editor, then baked"). The player never
   waits for a bake to see whether the agent understood.
4. **The baker and its inputs go to players.** Gigabytes per scene, and sources whose
   licences do not all allow passing them on. Ruled out.

## 4. The parts, and what changes for each

**A request** (new, the contract between all parts). A small folder: the note sets it
is made from (pictures and pins), a `request.json` with the scene, the checksum of the
scene file the notes were taken on, each pin's text and its point as zone and
UTM metres with its height and what it lies on, the sketches drawn for it, the view to render again, the sender's name,
and a state (drafted, sent,
in work, ready, merge asked, merged, declined). *Touches:* `notes.rs` writes each set's
facts as JSON beside the `.txt` (the `.txt` stays, the owner's notes folder is not
changed otherwise), and a pin records the point the camera's ray first meets on
anything drawn, a house front or a wall as well as the ground, with what it met.
*Cost:* small to medium: the ray must be tested against what is drawn, not only
against the terrain (how, and at what cost per click, is settled in stage 1).

**A sketch** (new, part of a request). A hand-drawn hint on anything in the scene: an
outline on the ground ("the square is paved to here"), a line ("a wall along this,
about a metre high"), a mark on a house front ("an arch here", "this wall is bare
stone"), a point or a row of points ("palms here"), each with a few words. It is stored
as points in zone, UTM metres and height, with what each lies on and its text; it is
drawn in the editor as a coloured line on the surface it was drawn on. The agent treats
it as it treats a note: a hint from someone who knows the place, checked against the
source data, and named in the `basis` of what it makes ("the sender's sketch, moved
0.6 m onto the mapped kerb"). A sketch that the data contradicts is answered in the
report, not followed blindly. *Cost:* small beyond the pin's ray above.

**A change set** (new, what an agent hands back). The difference to the scene's
tracked inputs, nothing else: entries added to or changed in the feature file, the
override kinds of `docs/scene-pipeline.md` (`Stair`, `Edge`, `Trees`, `Tweak`), rules
switched on for an area, each with its `basis` line and the note it answers. It is a
branch of the repository in the end, so a merge is an ordinary pull request. A change
to the baker's code is never part of a player's change set: an issue only code can fix
is passed to the project as a finding. *Touches:* `bake/feature_file.rs`; steps 1 to 4
of `docs/scene-pipeline.md` become this plan's groundwork (the byte-check list, input
checksums, the override kinds, rules per area). *Cost:* medium, and already wanted.

**A variant: the player's own baked scene** (`m7-scene`, `m7-app`). *What:* the
released scene with some pieces replaced. With the section store: the scene's index plus
the changed scene sections, each naming its bake, fetched into the player's folder; the
manifest of the Italy plan's stage 3 says which sections a change set touched. Before the
section store: the request's place baked alone (today's region bake), driven as a scene of
its own. The game's scene list becomes data: the released scenes plus what it finds in
the player's folder, in place of the fixed `SceneId`. A timed run on a variant is kept
apart from the released scene's records. *Touches:* `scene.rs`, `cli.rs` (`--scene`
takes a variant), `road_records`, `packaging/scenes.txt`'s role; `format.rs` and the
baker through the Italy plan. *Cost:* small before scene sections; that part is the Italy
plan's own work, and this plan is one more reason for its stages 2 and 3.

**The editor** (`7m-edit`, a new crate `m7-edit`; `m7-app` gains a library target).
*What:* loads a scene or a variant with the game's own drawing code; a free camera;
the player's notes shown as pins where they were made, with their pictures; the
sketch tools (outline, line, mark, points, each with its words, on any surface); notes and sketches picked
into a request; the request's state, the agent's report and its before and after
pictures; the agent's edits live on the scene, then the baked sections (next item);
"Fetch and drive it", which starts the game on the variant at the first pin;
"Ask to merge". No car and no physics in it. *Why a library:* the editor must draw a
scene exactly as the game does; it is the first step of finding 3. The game's web build
keeps compiling with the editor's panels, so a browser edition is a packaging step.
*Touches:* `m7-app` (`lib.rs`, a thin `main.rs`, `fly.rs` for the free camera, which
the game gets too as the flyby), `notes.rs` (reading sets back). *Cost:* medium. No new
dependency for the viewer; talking to the service needs an HTTP client on the desktop,
to be named with its reason when that stage comes.

**Live in the editor, then baked** (`m7-scene`, `m7-edit`, `m7-app`). *What:* two
steps, in this order.
- *Live.* As the agent makes each edit, the editor draws it at once on the open scene,
  beside a line saying in plain words what the agent is doing. The editor builds this
  preview itself from the change set and the loaded scene, with no bake: a new wall,
  stair, railing or tree; paving as a patch on the ground; a building's changed colour,
  height, roof or openings. A switch shows before and after from the same spot.
- *Baked.* When the player, or the agent, is content, the changed scene sections are
  baked from the real data and replace the preview in the editor with no restart (as
  `--watch-scene` does today); the same sections are what the game drives.
*What this needs:* (1) the builders for these kinds as shared code in `m7-scene`,
outside `bake`, called by the editor for the preview and by the baker for the bake;
the editor only draws them, so nothing here touches the physics or the ground the
wheels feel. (2) An id on every baked building, wall and tree in the scene file (its
OpenStreetMap id or its feature's name), so an edit to something that exists finds it:
a format change, with its reader for older files, timed with a scene pack. *Where the
preview and the bake differ, said openly:* kinds that need only the loaded scene come
out the same; paving is levelled and joined to the roads by the bake from finer data,
so its preview is right in place and outline and approximate at its edges; an edit
that moves a road or the ground, or that needs a rule of the baker, has no preview and
is shown as a marker, "waiting for the bake". *Touches:* `bake/mod.rs`,
`bake/junction.rs`, `bake/cefalu.rs`, `bake/features.rs` (builders moved out, kind by
kind), `format.rs` (ids), `scenery_view.rs` and `structures_view.rs` (drawing a
changed building), `scene_watch.rs`, `Sim::reload_scene`. *Cost:* the largest item of
this plan, taken a kind at a time. A bake of a place takes 9 to 15 s today; the preview
is there within a frame or two of the edit arriving.

**The agent's bench** (new: a runbook and tools, in the repository). *What:* the method
of `docs/building-a-town.md` as a procedure an agent follows for one request, and the
few tools it needs: read a request; list what stands near a point (roads, buildings,
walls, with their source ids and tags); write a change set; bake the place; render the
request's views before and after; check the change set (it parses, lies inside the
scene, touches only the requested area, changes no code); write a report in plain
words. The same tools serve the assistant in a coding session today, the agents the
project operates, and a player's own agent. *Rules built in:* a note's text is a
stranger's input and never an instruction to the agent beyond the scene; the agent can
write a change set and nothing else; it reads only sources the owner has cleared, and
reference pictures are looked at and measured, never copied or traced. *Touches:*
`m7-bake` (`--check-changes`, the report of what changed), `tools/`, `m7-mcp` (the
bench's tools beside the setup tools), `docs/building-a-town.md`. *Cost:* medium.

**The service** (new, outside the game; a note of its own before it is built). Takes
requests from the editor, runs an agent on the bench in a closed box beside the source
data, bakes on the Italy plan's bake machine, keeps variants' sections on its host, shows
state and pictures to the sender, and holds the queue the owner merges from. It also
offers the bench over MCP, so a player's own agent, on the player's tokens, can work a
request: it gets the notes, the pictures and the facts near a point, sends back a
change set, and the project still does the bake, since the source data stays with the
project. Needs accounts, limits per sender, and a monthly budget.

**The licence, from the first screen.** Before a first request the editor says, once
and in plain words: what you send (notes, pictures from the game, the resulting
changes) is for everyone to use, released with the scenes under their licence (ODbL
1.0 today). `SCENE-LICENCE.md` gains a list of contributors.

**Docs with each stage:** the manual (the editor, the flyby keys, variants), the help
card, `docs/developing.md`, `docs/architecture.md` (the library, the new crate, the
request's path), `docs/building-a-town.md`, README pictures.

## 5. Stages

| | Stage | A player gains | Checked by | Effort (rough) |
| --- | --- | --- | --- | --- |
| 1 | The flyby: a free camera in the game, "put the car here"; notes also saved as JSON | a look round any scene from the air | pictures; self-test lines unchanged; frame rate | 1 week |
| 2 | The library, and `7m-edit` as a viewer: scenes, the player's notes as pins, sketches drawn on any surface, a request saved as a folder | sees every note where it was made, sketches what is meant; a request to send by hand (a GitHub issue) | same self-test lines from the thin `7m`; packages run what they contain | 2 weeks |
| 3 | The agent's bench, run by the project by hand: a request in, a change set, the place baked alone, pictures and a report out; on one machine the editor shows each bake as it lands | an answer to a request, as files; the owner's own notes go through the same bench | one of the owner's note sets taken through; the check refuses a change set that leaves its area | 2 to 3 weeks |
| 3a | Live in the editor, first kinds: walls, parapets, stairs, railings, trees drawn from the change set before the bake; before and after | sees the agent's edits appear as they are made | preview beside its bake from the same spot, equal for these kinds; frame rate | 2 to 3 weeks |
| 3b | Live paving, and ids in the scene file: a building's colour, height, roof and openings live | sees paving and changed buildings at once | paving's preview beside its bake, the difference at its edges measured and shown; older scene files still load; with a scene pack | 3 to 4 weeks |
| 4 | Variants: the scene list as data, a place baked alone driven from the player's folder, "Fetch and drive it" | drives the answer to their request | released scenes load as before; records kept apart | 1 to 2 weeks |
| 5 | Merging: "Ask to merge", a change set as a pull request, contributors credited | their work in everyone's game with the next scene pack | a request taken through to a pack once | 1 week |
| 6 | The service: sending from the editor, agents the project operates, state, pictures, edits live and then the baked sections in the editor | asks from the app, watches the edits appear, drives the bake, with no one's hands in between | its own note; costs stated first | open |
| 7 | A player's own agent over MCP | works requests on their own tokens | the same check as any change set | open |
| 8 | Only the changed scene sections: variants as index plus sections | small downloads, the whole scene with the change in it | with the Italy plan's stages 2 and 3 | theirs |

Each stage merges and can ship alone. Stages 1 to 5 need no server and no account: the
project works requests by hand, which is how it learns what the service must do.
Stage 3 shares its groundwork with `docs/scene-pipeline.md` and touches the feature
file that scene pack 4 (Cefalù's town) is changing, so it is timed with that work.

## 6. The owner's decisions (19 December 2026)

1. **What is edited:** a scene, the detail of a place. Timed challenges and cars are
   not in this editor.
2. **Who:** players, from the start.
3. **Where:** an application of its own, with a web or native interface over a
   backend.
4. **How:** by notes, hand-drawn sketches and requests. Notes and sketches go on
   anything in the scene, buildings as well as the ground. The sketches are hints for
   the agent to build from, not finished pieces. An agent the project operates adds
   details or fixes issues; or the player's own agent on their own tokens, set up over
   MCP.
5. **The result:** the player sees the edits made from their notes live in the editor
   first; then they are baked, in scene sections, into the player's own scene to drive.
6. **Merging:** the player asks, or the project decides.
7. **The licence** is clear from the beginning: contributions are for everyone to use.
8. **The word** is scene: the scene editor.

Two earlier answers of the same day are replaced by these: "a small file sent in by
hand, no server" (now the way of stages 2 to 5 only), and the limit to what stands on
the ground (an agent with the baker and the data can also answer a note about a road).

## 7. My calls, and what is open

Calls made here, the owner's to overrule: sketch tools limited to outline, line, mark and points with words; the live preview
drawn in the editor only, the game drives baked sections; a preview that cannot match
the bake (paving's edges) or cannot be made (roads, ground) says so on screen;
requests worked by hand before any service exists; a place
baked alone standing in for changed scene sections until the section store; a change set never
holds code; the bake always done by the project, also for a player's own agent; runs
on a variant kept apart from the records; the editor on desktop first.

Open, most important first:

- **What the service costs.** Per request: an agent's run (tokens; the largest and
  least known figure, to be measured in stage 3 on real requests) and a bake (cents on
  the Italy plan's machine). Per month: the box that runs agents and the queue, and the
  sections of variants on the host. Figures before stage 6, the owner's decision.
- **Who may ask, and how often.** Accounts, limits per sender, and what happens to
  variants nobody merges (kept how long).
- **Who accepts.** The owner alone at first (proposed); what "we decide to merge" needs
  when requests are many.
- **Which sources an operated agent may read** beyond the data already cleared, and
  whether a player may attach their own photos as references (their own work, looked at
  and measured, never stored in the repository).
- **Two requests on one place.** Proposed: each variant is the released scene plus one
  request; they meet only at a merge, in the order the owner takes them.
- **A request made on an older scene pack.** Proposed: worked on the current one, the
  report saying so.
- **Issues only code can fix** (a rule of the baker, a road's fit): how the sender
  hears that it went to the project's own queue.
- **One file or two in a package** for the editor, measured at stage 2.
