# The scene editor

A design note, not built yet. What exists today is read from the docs and the code of
main `e85ebc9` (release 0.3.0, scene pack 3); nothing was run or measured for it.
Efforts are rough estimates. It builds on the Italy plan (issues 67 to 73, pull
request 74) and on `docs/scene-pipeline.md`.

## 1. What the editor is

Decided on 19 December 2026:

1. **An application of its own** in which a player loads a scene and flies through it.
   Web or native interface, over a backend.
2. **Notes and sketches say what to change.** Notes are the ones pinned in the game
   with I; sketches are drawn by hand in the editor. Both go on anything in the scene:
   the ground, a house front, a wall, a roof. They are hints, not finished pieces.
3. **An agent makes the edits**: one the project operates, or the player's own, on
   their own tokens, connected over MCP.
4. **Live first, baked after.** The player sees each edit appear in the editor as the
   agent makes it. Then the changed scene sections are baked from the real data.
5. **The player drives the baked result**, as their own variant of the scene.
6. **Merging** into the released scene: the player asks, or the project decides.
7. **Contributions are for everyone to use**, and the editor says so before the first
   request.

It edits the detail of a place. Timed challenges and cars are not part of it.

```
 in the game              in the editor                       at the project
 -----------              -------------                       --------------
 press I, pin notes  ->   fly to the pins, sketch,      ->    an agent reads them and
                          "Ask for this"                      edits the scene's inputs
                          edits appear live             <-    each edit, as it is made
 drive the variant   <-   baked sections replace the    <-    the changed sections, baked
                          preview; "Ask to merge"       ->    merged: in the next pack
```

## 2. Today

- **Notes** (`notes.rs`): a held frame, numbered pins, the scene, the camera and a line
  that renders the same view again. A pin records where its ray meets the terrain, so
  one placed on a house front lands on the ground behind it. The file is text for a
  reader, not for a program.
- **The agent's method, by hand** (`docs/building-a-town.md`): read the source data
  round the spot, change the feature file (`crates/m7-scene/features/<scene>.ron`),
  bake the place alone (9 to 15 s), render, compare, repeat.
- **Swapping a bake in while running**: `m7-bake --region --watch` with
  `7m --watch-scene` (`scene_watch.rs`, `Sim::reload_scene`). The place is a scene of
  its own, not a piece of the full one.
- **Only the baker builds**, and only the project can bake: the inputs are 0.3 GB for
  the coast road and 4.6 GB for the Busa, and not every source may be passed on. Some
  kinds need only the loaded scene (jetties, parapets, a stair, trees); paving is
  joined to the roads from the lidar and the orthophoto (`bake/mod.rs`,
  `bake/junction.rs`).
- **A baked building, wall or tree has no id** (`format.rs`): nothing outside a scene
  file can point at one.
- **The scene list is fixed in code** (`scene.rs`, `SceneId`).
- **Every camera follows the car.** Panels are egui. The game is one program with no
  library inside (`docs/architecture.md`, finding 3).
- **`m7-mcp`** changes a car's setup in the running game; it knows nothing of scenes.
- **Scene sections** are the Italy plan's stages 2 and 3, with a bake machine and a
  host chosen there.
- **Scenes are released under the ODbL 1.0** (`SCENE-LICENCE.md`).

## 3. Approaches considered

1. **Notes and sketches, an agent, a live preview, the project's bake (chosen).** The
   player gives what only someone who knows the place can: where it is wrong and what
   it should be. The agent does the slow work. The preview answers at once; the bake
   makes it real, from the real data.
2. **Bake only, no preview.** Far less to build: the editor would show each bake as it
   lands, 9 to 15 s after every round. The player waits to learn whether the agent
   understood, and each look costs a bake.
3. **The player builds by hand, the game shows it without a bake.** No agent and no
   backend, but the player does the slow work, and nothing is ever baked from real
   data unless the project redoes it.
4. **The baker and its inputs go to players.** Gigabytes per scene, and sources that
   may not be passed on.

## 4. The parts

Each part lists what is new and what it touches.

**A pin on anything** (`notes.rs`). A pin records the first thing its ray meets, with
its height and what it is (ground, road, building, wall). Each note set is also saved
as JSON. The text file and the notes folder stay as they are.

**A sketch** (`m7-edit`). An outline, a line, a mark or a row of points, drawn on any
surface, with a few words: "paved to here", "a wall along this, a metre high", "an
arch here", "palms". Stored as points (zone, UTM metres, height) with what each lies
on. The editor draws it as a coloured line. Nothing is built from it directly.

**A request** (new; the contract between editor, agent and backend). A folder: the
note sets and sketches it is made from, the scene and the checksum of its file, the
sender's name, and a state (drafted, sent, in work, ready, merge asked, merged,
declined).

**A change set** (new; what an agent produces). Changes to the scene's tracked inputs
and nothing else: feature-file entries, the override kinds of `docs/scene-pipeline.md`
(`Stair`, `Edge`, `Trees`, `Tweak`), rules switched on for an area. Each entry names
its basis and the note or sketch it answers. In the end it is a branch, so merging is
an ordinary pull request. It never holds code: an issue only code can fix goes to the
project's own queue. Steps 1 to 4 of `docs/scene-pipeline.md` are its groundwork.

**The agent's bench** (new; a procedure and tools in the repository). The method of
`docs/building-a-town.md` written for one request, with tools to read a request, list
what stands near a point, write a change set, bake, render before and after, check
the change set, and report in plain words. The same bench serves an assistant in a
coding session, the project's agents and a player's agent (through `m7-mcp`). Built
in: a note's text is a stranger's input, never an instruction beyond the scene; the
agent can produce a change set and nothing else; it reads only cleared sources;
reference pictures are looked at and measured, never copied.

**The live preview** (`m7-scene`, `m7-edit`). The editor draws each entry of a change
set as it arrives, from the loaded scene alone. Two things make that possible:
- *Shared builders.* The code that builds each kind moves out of `bake` into
  `m7-scene` proper; the baker and the editor both call it. The editor only draws, so
  the physics and the ground the wheels feel are untouched.
- *Ids in the scene file.* Every baked building, wall and tree carries its source id
  or its feature's name, so an edit to something that exists can find it. A format
  change, timed with a scene pack; older files still load.

How close the preview is to the bake:

| Kind | Preview |
| --- | --- |
| walls, parapets, stairs, railings, trees | the same as the bake |
| a building's colour, height, roof, openings | the same, once ids exist |
| paving | right in place and outline, approximate at its edges |
| a road, a junction, the ground, a new baker rule | none: a marker, "waiting for the bake" |

The editor says which of these applies to what is on screen.

**The bake and the variant** (`m7-scene`, `m7-app`). The changed scene sections are
baked by the project and replace the preview in the editor with no restart (the
`--watch-scene` mechanism). A variant is the released scene plus those sections, kept
in the player's folder; the game's scene list becomes data so it can drive one. Timed
runs on a variant are kept apart from the released scene's records. Until scene
sections exist, the request's place is baked alone and driven as a scene of its own.

**The editor** (`7m-edit`, new crate `m7-edit`). `m7-app` gains a library target so
the editor draws a scene with the game's own code; `7m` becomes a thin program over
it. The editor adds a free camera (also given to the game as the flyby), pins,
sketch tools, the request panel, the preview, before and after, "Drive it" and "Ask
to merge". It has no car and no physics. The web build keeps compiling with it, so a
browser edition is a packaging step.

**The backend** (new, outside the game; its own note before it is built). Receives
requests, runs agents on the bench beside the source data, streams their edits to the
editor, bakes on the Italy plan's machine, keeps variants on its host, and holds the
merge queue. It offers the bench over MCP to a player's own agent; the bake stays with
the project, since the source data does.

**The licence.** Shown once, before a first request: what you send, and what is made
from it, is released with the scenes under their licence. `SCENE-LICENCE.md` lists
contributors.

Docs change with each stage: the manual, the help card, `docs/developing.md`,
`docs/architecture.md`, `docs/building-a-town.md`, README pictures.

## 5. Stages

Each stage merges and can ship alone. Stages 1 to 6 need no backend and no account:
requests are worked by hand, on one machine, which also shows what the backend must do.

| | Stage | A player gains | Checked by | Effort |
| --- | --- | --- | --- | --- |
| 1 | Flyby camera in the game; pins on anything; notes as JSON | flies over any scene; notes land where they point | pictures; self-test lines unchanged; frame rate | 1 to 2 weeks |
| 2 | The library; `7m-edit` as a viewer with pins, sketches and requests saved as folders | sees notes in place, sketches, sends a request by hand | thin `7m` gives the same self-test lines; packages run | 2 weeks |
| 3 | The agent's bench, with the place baked alone shown in the editor as it lands | an answer to a request: pictures, a report, a bake | one real note set taken through; a change set leaving its area is refused | 2 to 3 weeks |
| 4 | Live preview: walls, parapets, stairs, railings, trees | sees edits appear as they are made | preview beside its bake, equal | 2 to 3 weeks |
| 5 | Live preview: paving; ids in the scene file; building changes | sees paving and changed buildings at once | paving's edges measured against the bake; older files load | 3 to 4 weeks |
| 6 | Variants and merging: the scene list as data, "Drive it", "Ask to merge", contributors credited | drives the result; their work reaches everyone | released scenes load as before; one request taken through to a pack | 2 weeks |
| 7 | The backend, and the project's agents | all of it from the app, with nobody's hands in between | its own note, costs first | open |
| 8 | A player's own agent over MCP | works requests on their own tokens | the same check as any change set | open |
| 9 | Variants as scene sections | small downloads; the whole scene with the change in it | the Italy plan's stages 2 and 3 | theirs |

To time with other work: stages 3 to 5 change the feature file and the baker that
scene pack 4 (Cefalù's town) is changing; stage 5's ids ride on a scene pack.

## 6. Assumed here, to confirm

- The preview is drawn in the editor only; the game drives baked sections.
- Sketch tools are outline, line, mark and points, with words; nothing else.
- The project always does the bake, also for a player's own agent.
- The editor comes to the desktop first, the browser with the backend.
- No new dependency before the backend; talking to it needs an HTTP client, named
  with its reason then.

## 7. Open

- **Cost.** Per request: an agent's run (the least known figure; measured in stage 3
  on real requests) and a bake (cents on the Italy plan's machine). Per month: the
  machine that runs agents and the queue, and variants on the host.
- **Who may ask, and how often.** Accounts, limits, how long unmerged variants are kept.
- **Who accepts** when requests are many.
- **Sources an agent may read**, and whether a player may attach their own photos.
- **Two requests on one place.** Proposed: each variant is the released scene plus one
  request; they meet at the merge.
- **A request made on an older scene pack.** Proposed: worked on the current one.
- **How a pin's ray finds a building**, and what it costs per click (stage 1).
- **One file or two in a package** for the editor (measured in stage 2).
