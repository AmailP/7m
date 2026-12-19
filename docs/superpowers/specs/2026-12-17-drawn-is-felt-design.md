# What is drawn is what is felt: design

Status: proposal, waiting for the owner's word. Nothing is built yet apart from the
measurement and a throwaway trial (both in `crates/m7-app/src/stream_tests.rs`).

## Why

In the real-road scene the picture and the physics are two separate descriptions of the
same place. The picture is triangles built in `m7-app` (`road_view.rs`, `junction_view.rs`,
`scenery_view.rs`, `structures_view.rs`). The wheels feel `SceneTerrain` in `m7-scene`, a
formula evaluated at every lookup, to which roads, junctions, kerbs, level crossings, decks,
tunnels and the earth behind walls were added by hand one at a time. Whatever was not added
is drawn and not felt (the railway bed), and a long list of adjustments exists only to make
the two agree where they meet.

The owner's words: "large change. fix at the root. I'm sure without 15 special cases it
will be faster." and "what we draw can be either solid (collision) or ground (collision +
wheels) or decoration (bush, flowers, etc). or soft (mud over ground). right?"

## What was measured

All on `tusa-cefalu`, on this machine, release build. The survey is
`drawn_against_felt_survey`, the trial is `step_cost_on_drawn_triangles` (both ignored
tests, printed only).

### How big the split is

192 chunks along the main road, 60 m to both sides, a point every 0.5 m: 10.4 km2 of drawn
surface. At each point, the top drawn surface a car could stand on against the top level
the physics feels. "Over" means the drawn surface stands over the felt ground (the car
sinks into the picture); "under" means the car floats above it.

| What is drawn on top | Area | Agrees within 2 cm | Over by more than 10 cm | Under by more than 10 cm |
|---|---|---|---|---|
| Railway bed: ballast top, sleepers, rails | 48,300 m2 | 0.1% | 48,000 m2 | 30 m2 |
| Railway bed: ballast shoulders | 23,300 m2 | 3.7% | 19,000 m2 | 10 m2 |
| Platforms and caps beside the track | 2,300 m2 | 1.0% | 2,100 m2 | 0 |
| Minor roads and tracks | 215,500 m2 | 1.2% | 184,300 m2 | 15 m2 |
| Kerbs' tops (kerb walls) | 3,900 m2 | 3.9% | 3,300 m2 | 0 |
| Terrain on roads' cuttings and embankments | 73,400 m2 | 0% (all of it is the part over 5 cm) | 13,600 m2 | 12,000 m2 |
| Terrain within 2 m of a road's edge | 30,800 m2 | 0% (same) | 460 m2 | 15,800 m2 |
| Terrain within 2.5 m of a wall | 7,900 m2 | 0% (same) | 730 m2 | 4,400 m2 |
| Terrain within 6 m of the track | 4,900 m2 | 0% (same) | 840 m2 | 1,600 m2 |
| Terrain elsewhere, over 5 cm off | 3,900 m2 | 0% (same) | 740 m2 | 980 m2 |
| Terrain, all the rest | 9,498,600 m2 | 98.5% (the rest within 5 cm) | 0 | 0 |
| Roads: asphalt, verges, pavements, paint | 377,100 m2 | 91.2% | 130 m2 | 2,300 m2 |
| Junctions: paving, islands, paint | 74,000 m2 | 92.6% | 650 m2 | 1,000 m2 |
| Earth behind walls | 49,800 m2 | 95.4% | 60 m2 | 700 m2 |
| Road bridges, tunnels, culverts (structure faces) | 580 m2 | 48.4% | 140 m2 | 100 m2 |
| Viaducts and rail bridges (scenery) | 4,600 m2 | 0.1% | 4,500 m2 | 80 m2 |
| Walls' tops | 17,100 m2 | 2.0% | 6,100 m2 | 20 m2 |

What this says:

- The railway mismatch is real and is what the code suggested: the ballast top is drawn
  0.45 m and the rails 0.61 m over the ground the wheels feel, on all 48,000 m2 of track
  bed. A roadster put on the track sits buried to its body (pictures:
  `track-side.png`, `track-chase.png` in the shared notes folder, `drawn-felt/`).
- It is not the only one, and not the largest. Minor roads and tracks are drawn 12 cm over
  the ground they are felt at (184,000 m2). Kerb walls and station platforms are drawn and
  not felt at all. Rail bridges and viaducts are drawn and are not ground.
- The terrain itself is two descriptions. On roads' cuttings and embankments the wheels
  feel a smooth formula and the picture is that formula sampled every 2 to 4 m: 73,000 m2
  disagree by more than 5 cm, in both directions, up to about half a metre in ordinary
  places and more at a few. Near road edges and walls the drawn terrain is pulled down on
  purpose (to hide under the road) and the car floats over it where no road covers it.
- Where one description already makes both, they agree: the earth behind walls is the one
  place where the wheels feel the very triangles that are drawn (95% within 2 cm; the rest
  is at its borders).
- Not looked into yet: 29,500 m2 of dry felt ground with nothing drawn over it at all
  (holes in the picture, or places the survey's choice of layers leaves out), and the
  second level under bridges and inside tunnels (the survey compares top levels only).
  The `low` graphics setting was not surveyed.

### Whether it is faster without the special cases

A throwaway ground that answers heights from the drawn triangles (bucketed in 1 m cells),
against today's model:

| | Today's model | Drawn triangles |
|---|---|---|
| One height lookup on paving | 96 to 112 ns | 53 to 58 ns |
| One height lookup off the road | 53 to 55 ns | 10 ns |

The roadster's physics step (1 ms of simulated time, about 2,500 lookups) at five places
along the route, best of three runs of 10,000 steps:

| Place (metres along the main road) | Today's model | Drawn triangles, surface from the model | Drawn triangles alone |
|---|---|---|---|
| 1,472 | 206 us | 67 us | 58 us |
| 3,700 | 180 us | 71 us | 68 us |
| 14,541 | 146 us | 76 us | 74 us |
| 17,260 | 153 us | 66 us | 66 us |
| 26,543 | 159 us | 69 us | 68 us |

So the owner's expectation holds in the trial: the step takes about 40% of today's time
(2.1 to 3.5 times faster). Ground lookups are most of a physics step today.

The cost on the other side: the index of one 256 m chunk's triangles took 2.1 to 2.3 ms to
build and 4.3 MB (about 39,500 upward-facing triangles, 4.4 per 1 m cell; half the size is
possible with single-precision numbers). Building a chunk's meshes took 37 to 39 ms, as it
does today on the worker threads.

What the trial does not show:

- Frame rate was not measured. `--bench` opens a window and is run only when asked. The
  offscreen screenshot run reported 151 fps at the track, today's code. The change moves
  work that is already done (building meshes) and adds the index; it draws nothing more.
  It must be measured at each stage.
- The ride is not the same. The trial's drive is crude (a fixed throttle and a slow weave)
  and at three of the five places the car left the road in one variant or the other, so
  those ride figures are not comparable. At the one clean place (17,260 m) the body's
  vertical acceleration was 0.31 m/s2 RMS on today's model and 0.25 on the triangles:
  the fine road roughness between the picture's points is lost. The design below keeps it.
- Vertical faces. The physics asks for heights that change continuously (a kerb's face is
  a steep ramp over about a centimetre, never a jump). The trial ignored that.

## Goals

- One description of the scene's surfaces. Each drawn thing belongs to exactly one class,
  and its class decides what the car feels. Nothing drawn as ground can be unfelt, and
  nothing is felt that is not drawn.
- The adjustments that exist only to make two descriptions agree are deleted, not added to.
- Faster physics on the real roads, measured at every stage.
- The survey becomes the standing check: at the end it asserts agreement instead of
  printing disagreement.

## Not goals

- The parking lot and its training areas (built in code, their own ground). They have the
  same split in small; they get this when they become a baked scene, as already planned.
- New physics for water, for knocking things over, or for new soft ground. The classes
  leave room for them; they are separate work.
- A rebake or a new scene file. Everything here is built from the scene file as it is.
  If a stage turns out to need a rebake, it stops and asks.

## What must not happen

- The roadster's regression trace changes, or `7m --selftest` prints different lines.
  Neither touches the real-road scene today (both run on flat ground and the lot), so
  neither should move; both are saved before and compared after every stage.
- The physics depends on the camera, the graphics setting, or what happened to be loaded.
  The same place must feel the same in a headless test, on the web, on `low`, and in a
  replay.
- A stage that leaves the picture and the feel further apart than before it.
- Below 60 frames a second, or a slower physics step, without it being reported.

## The classes, checked against the scene

The class belongs to a surface, and one object can have surfaces of two classes (a bridge:
ground on top, solid at the sides and underneath).

| Class | The car | In the scene |
|---|---|---|
| Ground | Wheels roll on it, the body strikes it | Terrain with its cuttings, embankments and wall steps; asphalt, verges, pavements, kerbs, islands; junction paving; earth behind walls; bridge decks and tunnel floors; the railway's ballast, sleepers and rails; minor roads; station platforms |
| Solid | The body strikes it, wheels do not roll on it | Walls, buildings, guard rails, end barriers, shelter posts, parked cars, bridge piers and abutments, tunnel walls and portals |
| Decoration | Nothing | Bushes, tufts, hillside cover, wires, tree crowns, the far landscape beyond the drivable area, hidden skirts and curtains |

"Soft" is not a fourth kind of geometry: it is a property of ground. Reasons:

- The soft-ground physics that exists (sinkage, ruts, digging in, from published soil
  figures in `m7-physics/src/soil.rs`) already works this way: it takes the ground's
  height and a soil, and computes how far the tyre sinks. The sinking is calculated, not
  modelled as a second surface.
- Mud "over" ground would need two surfaces only where the layer is thin enough to reach
  firm ground through it. That is one more number on the property (depth to firm ground),
  not a second mesh, and the soil model already has it (a soil's `depth`).
- It is drawn as the ground's colour, on the same surface.

The same holds for the other things that change how ground feels without changing its
shape. So every ground surface carries: its grip, its soil if it gives way (with the
scene's wet or dry state, as today), and its fine roughness (the road's own roughness and
the joints of setts, as today). Paint (lines, zebra bars, arrows) and asphalt repairs are
properties of the road surface they lie on: grip and roughness, no height. They are drawn
6 to 16 mm over the road only so that they show, and that lift is not felt (the
builder's call: a felt 12 mm step at every dash would be wrong, and the 2 cm tolerance
of the check covers it).

Where the owner's four classes do not fit as they stand:

- **Bridges and tunnels.** Ground above ground. "The" ground height at a place does not
  exist; the question is "the highest ground at or under this wheel". Triangles answer
  that by themselves, and today's hand-written level picking goes away. A deck's underside
  and a tunnel's roof are solid by class only: the body's contact is with upright shapes
  today and nothing here adds contact from above (the builder's call).
- **Level crossings.** Two grounds overlap (the road at rail-top height, the track bed
  under it). The higher one is felt, which is right: the car rolls on the road and over
  rails standing a centimetre proud. Today's crossing clip goes away.
- **Kerbs, steps, platform edges.** Ground with a near-vertical face. The wheel climbs it
  or the body strikes it, as with the kerbs felt today. Needs the one general rule about
  faces below (not a rule per feature).
- **Water.** The sea is drawn as a surface that is neither ground nor solid: the wheels
  feel the seabed under it with a low grip. It fits as a property too (depth of water over
  ground). No new water physics here: it stays as it feels today.
- **Things a car can knock over** (cones in the lot; on the roads, delineator posts, small
  signs). A fifth class, "movable": solid with its own motion. It exists in the lot for
  cones. On the real roads nothing is movable today, and this design does not add it.
- **Trees, lamp posts, sign posts, catenary masts.** Drawn, and on the real roads the car
  drives through all of them today (read from the code that lists the road scene's
  obstacles, not tried in the game). By the classes their trunks and posts are solid. That is a change a
  player notices, so it is its own stage and needs the owner's word (see Stages).
- **Walls' tops.** Solid, though a car dropped on one would see it as ground. Walls stay
  solid as a whole; a kerb wall is ground as a whole.
- **Lower detail.** The picture of far or `low` ground is coarser than the ground. Rule:
  the car feels the full-detail ground always; a coarser picture may lie under it by the
  bounds the existing test holds (5 cm at full detail, 0.5 m and 1.5 m for the far pieces
  of `low`) and never over it. `low` keeps its triangle budget. The adjustments that serve this (lowering
  trees and walls onto the coarse picture) stay; they are about detail, not about two
  descriptions.

## Approaches

**A. The wheels feel the triangles that are drawn (recommended, with the two additions
below).** The ground surfaces of each 256 m chunk are generated once, as classified
triangles, by code that has no graphics in it. The picture is made from those triangles
and the wheels look them up through an index of 1 m cells. Measured: lookups 2 to 5 times
faster, the step about 2.5 times faster. Nothing drawn as ground can be unfelt because
there is nothing else to feel. Cost: the ground generators move from `m7-app` to
`m7-scene`, which is most of `road_view.rs` and `junction_view.rs` by weight; every test
band on the real roads is re-checked; the ride on paving needs care (below).

**B. Keep the formula, add what is missing.** The railway bed, minor roads, kerb walls and
platforms each become one more case in `SceneTerrain`, and the picture keeps sampling it.
Smallest change, and the one the owner turned down. The measurement adds a reason: even
the plain terrain disagrees on 73,000 m2 of slopes, because a formula and its samples
differ wherever the formula bends between samples. It does not converge, and it makes the
step slower, not faster.

**C. Keep the formula as the truth and draw it exactly.** Sample the picture so finely
that it matches the formula everywhere within a centimetre. Agreement without moving code,
but many more triangles on every slope and edge (against the frame rate), the missing
things still have to be added by hand as in B, and the step stays at today's cost.

A is the pick: it is the only one where agreement is a property of the construction
instead of a result of effort, and it is the fast one.

Two additions to A, both forced by the measurements:

1. **Fine roughness stays a property, not geometry.** Road roughness has detail far below
   the picture's spacing, and it is what the suspension works against. The wheel's height
   is the triangle's height plus the surface's roughness at that point (the existing
   roughness function, which is cheap). The picture does not show roughness of that size
   today either.
2. **A gate on the ride over paving.** Triangles turn a smooth road into flat facets with
   small kinks between them. Before the roads move onto triangles (stage 4), a clean
   constant-speed drive on a straight and through a crest compares the body's and wheels'
   vertical acceleration on the formula and on the triangles. The roads' ground triangles
   are made fine enough that the difference is under a bound stated then with its basis.
   If no reasonable spacing achieves it, a paved triangle keeps a reference to its road's
   smooth shape and the wheel reads that, still found through the same index. Which of the
   two it is, is decided by that measurement and reported.

## How it is built

- **A ground set per chunk.** A new part of `m7-scene` produces, for a chunk, its ground
  triangles, each with a class and a surface (grip, soil, roughness, which thing made it).
  It is a pure function of the scene file: the same on every machine, at every graphics
  setting, whenever it is asked for. `SceneTerrain` stays, as the generator of the smooth
  shapes (road sections, embankments, junction rasters) evaluated when the set is built,
  and for the baker; it leaves the per-lookup path stage by stage.
- **The picture is made from the set.** `m7-app` turns the set's triangles into meshes
  (colour, shading, coarser versions for distance under the rule above) and adds what is
  only looked at. A thing that should be felt is added to the set; there is no other way
  to draw ground.
- **The wheels read the set.** The physics' terrain for the scene looks up the chunk's
  index: the highest ground at or under the asking point, plus that surface's roughness;
  grip and soil come with the triangle.
- **Faces.** One general rule replaces the per-feature ones: where ground triangles meet
  in a face steeper than a stated slope, the height between its foot and its top is a
  ramp over about a centimetre, as the physics requires. It applies to kerbs, steps,
  platform edges, rails and wall steps alike.
- **Being there in time.** The game keeps the sets of the chunks around the car built
  ahead on the worker threads that build the picture now. A set that is asked for and not
  there (a teleport, a rewind, a headless test) is built on the spot. The measured cost of
  a whole chunk's meshes is 37 to 39 ms and the ground is a part of that; a hitch of that
  size happens only on a jump, where the scene already streams in.
- **Solid things** keep their present shape (upright prisms found through a grid), and
  already come from the scene records that are drawn. They move to being registered by
  the code that draws them, in the same pass, in stage 5.

## Stages

Each stage passes the full checks of `AGENTS.md`, is read by a separate reviewer, updates
`docs/design.md`, `docs/manual.md` and `CHANGELOG.md` where a player or developer can
notice it, and reports the survey table, the step cost and the frame rate before and
after. Nothing is pushed without the owner's word.

1. **The railway bed, as the proof.** The ground set, its index and the path from set to
   picture and to wheels, carrying one thing: ballast, sleepers and rails, generated once.
   The wheels feel the higher of today's model and the set (as the earth behind walls is
   felt today). The crossing clip is removed if the survey shows the crossing right
   without it. Done when the two railway rows of the table read as agreeing, a car stands
   on the rails in the picture, and the step is not slower by more than a stated few
   microseconds. Platforms and rail bridges' decks belong here if they are cheap, else
   stage 2.
2. **The other things drawn and not felt**: minor roads and tracks (laid into the ground
   instead of floating 12 cm over it), kerb walls, platforms, rail bridge and viaduct
   decks, and the earth behind walls moved into the set (it is the same idea, built
   earlier).
3. **The terrain**: the wheels feel the terrain's triangles, with its cuttings,
   embankments and wall steps. The pulls that hide the terrain under roads are replaced
   by cutting the terrain at the road's edge.
4. **Roads and junctions**, behind the ride gate above. Decks and tunnel floors become
   plain ground triangles and the level picking goes. This is where most of the speed
   arrives, since most driving is on paving.
5. **Solid things from the same pass**, and the question of trees, posts and masts.
6. **Clearing out**: the agreement adjustments and the unused parts of the per-lookup
   model are deleted, and the survey becomes a test that fails on disagreement.

Stages 1 and 2 add a lookup on top of today's model, so the step gets slightly slower
before it gets faster in 3 and 4. That is measured and reported, not assumed.

## What changes for a player

- Stage 1: a car on the track rides on the ballast, sleepers and rails.
- Stage 2: kerb walls and platforms can be climbed or struck; minor roads sit in the
  ground.
- Stages 3 and 4: off the road, slopes are where they look; on the road, nothing should
  be noticeable. Every car's figures on the real roads move a little and their test bands
  are re-checked, each with its reason.
- Stage 5, only with the owner's word: trees and posts stop the car. Decided on
  2026-12-18 (the owner's answer, relayed by the merging session, to "Should stage 5 make
  trees, posts, masts, walls and parapets stop the car?"): "Keep them pass-through for
  now." Stage 5 is not built; the owner may reopen it. The order after stage 2 is 3
  (terrain), 4 (roads and junctions), 6 (clearing out).

## What "agrees" means (the builder's calls)

- A point agrees when the top drawn ground and the felt ground are within 2 cm, leaving
  out points within 0.25 m of a face (where the felt ramp and the drawn face differ by
  construction) and the coarse-picture bounds above.
- A stage is done for its rows of the table when at least 99% of their area agrees and
  the rest is listed by place and cause. The final test (stage 6) asserts that for every
  ground row, with the exceptions written in the test.
- The 29,500 m2 of felt ground with nothing drawn over it is looked into in stage 3 and
  either drawn, or shown to be the survey's own blind spot.
- `drawn_against_felt_survey` is the standing measure and replaces the older print-only
  survey (`drawn_surfaces_over_felt_along_the_route`). The live test
  `drawn_ground_is_never_over_the_physics_ground` stays until stage 6 folds it in.
- On the web there are no worker threads and the picture is built a few milliseconds per
  frame. Ground sets are built ahead of the picture there (they are needed first and are
  the smaller part of a chunk). Whether a hitch is left in ordinary driving on the web is
  measured in stage 1 in a browser and reported; it is not known now.

## Left to the builder

- The layout of the set and index (single or double precision, cell size), with the
  lookup and build cost measured.
- How coarse pictures are derived from the set.
- The slope and width of the face rule, with its basis.
- The order of things inside stage 2.

## Open, for the owner

- The pick of approach A with its two additions.
- Whether trees, lamp and sign posts and masts become solid (stage 5): answered on
  2026-12-18, they stay pass-through for now, and so do walls and parapets. What waited
  for stage 5 stays an open limit, each listed in `docs/design.md`: a wheel passes
  through a parapet or a wall's face; the drops off a rail bridge deck's ends (0.30 m to
  the bed's shoulder, up to 4.63 m beyond it) have no abutment to stop at. The deck-end
  drops could instead be closed as ground, by letting the embankment's sides follow the
  deck's ends: a matter for stage 3, not decided.
