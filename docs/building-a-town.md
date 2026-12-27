# Building a town on a real-road scene

How the towns of today's scene bricks were made, with the baker that worked map and heights
together. That baker is no longer in the repository, so its files and commands named here are
in the history alone, up to commit 45e21439.

How a place on the SS113 (Castel di Tusa, Cefalù, and the places after them) is made
drivable, and how a branch with a map in progress is brought up to date with the tools.
The data and baking are in [real-roads.md](real-roads.md); where the data comes from and
how to fetch it politely is in `docs/scene-data-sites.md`.

## The method

Castel di Tusa took eleven rounds of: bake the region, render views from the street and
from above, compare them with public photos of the same spots and with the orthophoto, fix
the features file, the spec or the baker, and again. Photos and orthophotos are look and
measuring references only: never copied into the repository or a scene, never traced.

1. **Declare the place** in `crates/m7-scene/src/bake/spec.rs` (a whole new scene also needs
   its `Spec::pano_offset`, the lidar's median difference from the far ground's heights: bake
   once with 0, write the figure the bake reports, bake again; a whole bake warns when the
   two differ by more than 5 cm):
   - an `Area` (name, place, radius, grow, outline). `outline: &[]` builds the streets of
     the OSM `landuse=residential` polygons near the place; a drawn `outline` (latitude,
     longitude points, as `CEFALU_OUTLINE`) is for a town whose built-up polygon is larger
     than the part to drive, and also turns on the lidar town blocks (`features::town_blocks`:
     the houses of the blocks the map lacks, kept clear of the roads, their bridges
     included: a bridge's deck stands over the bare ground in the lidar like a roof);
   - two switches of the `Area`, both off unless the owner asks: `pedestrian` (its linear
     pedestrian ways are streets, whatever their access tags) and `room` (its house
     footprints, walls, gates and fences kept the street builder's clearance from the
     driven streets: `bake::room`);
   - a `RegionPreset` (`--region NAME`) with its own scene name and box;
   - a `SceneId` for that scene name in `crates/m7-app/src/scene.rs` (key, label, `ALL`)
     and the match arms the compiler asks for.
   Add each entry at the end of its list, in a block of its own: several places are built
   on separate branches at once.
2. **Edit with the loop** (the edit loop):
   `m7-bake --region NAME --watch`, then its bricks in the game.
3. **Features the map lacks** (squares, car parks, quays, walls, parking rows) go into
   `crates/m7-scene/features/<scene>.ron`, in a commented section per place.
4. **Drives**: the street drives of the place on its bricks (`M7_WORLD=DIR VILLAGE_NEAR=PLACE
   cargo test --release -p m7-app village_near -- --ignored`) must be clean: no contact, no wheel off the paving.
5. **The rest unchanged**: bake the full scene and compare it with one baked before the
   change; outside the place nothing may differ.
6. **Every house there**: `m7-bake --scene NAME DATA_DIR --count-buildings BRICKS_DIR` on the
   whole scene's bricks names each mapped building that is missing
   ([real-roads.md](real-roads.md)).

## Bringing a branch with a map in progress up to date

These changes to the baker's spec and the game's scene list came with Cefalù and the edit
loop. A branch made before them meets them as merge conflicts in `spec.rs` and
`scene.rs`; the scene file format and the features file did not change.

- **`Area` has an `outline` field.** Add `outline: &[]` to every `Area` the branch
  declares: it keeps the residential polygons, as before.
- **Region presets are `RegionPreset` structs**, not `(&str, [f64; 4])` tuples:
  `("village", [x0, z0, x1, z1])` becomes
  `RegionPreset { name: "village", scene: "tusa-village", bbox: [x0, z0, x1, z1] }`.
  Each preset names the scene it is written under; a new preset gets a scene name of its
  own (before, every region was written as `tusa-village`), and that name needs a
  `SceneId` in the game to be driven.
- **The game's scene cache is replaceable** (`scene::road`, `scene::read`,
  `scene::replace`): code that called `scene::road` keeps working. A scene can now be
  dropped and another read in its place during a run, so a cache of anything worked out
  from a scene must not key on its address alone (as `parking::for_road` did; it keeps a
  `Weak` of the scene's physics surface now) and should follow `Sim::scene_gen`.
- **New option**: `m7-bake --watch`. Nothing to change for them.

Then rebake the region and the full scene from the branch's feature file and compare
them with bakes made before the update. The tools themselves change no bytes (checked on
the Castel di Tusa and Cefalù region bakes); the data did change with Cefalù (the window
reaches north to N 4211000, and the town-block houses come only for an area with a drawn
outline), so look at any difference before trusting it.

## Where this is going

`docs/scene-pipeline.md` proposes listed inputs, rules switched on per area, hand-made
overrides kept in the feature file with their basis, and a report of what changed (a
design note awaiting the owner's approval).

## Round log

Each place keeps a short log of its rounds here: what was compared, what was wrong, what
changed.

### Arco (in progress)

- Round 1: the centre as a drawn outline, every lane of the old town a street
  (`pedestrian`): 72 OSM ways, 3.2 km; 239 street ribbons in the Busa (106 before). No
  orthophoto here: widths from OSM tags and class defaults, the lanes mostly sett. Street
  drives 210 of 244 clean: the old town's lanes are drawn between house outlines 1 to
  2.5 m apart, narrower than the car.
- Round 2 (the owner: "a bit of space so that a car can drive through when necessary"):
  `room`. Footprints kept 1.45 m from the driven streets' centre lines, trimmed or split;
  walls, gates and fences cut in that strip. Splitting the houses over lanes mapped as
  tunnels made six drives fail that had passed (the tunnel's own walls left standing in the
  open): such lanes are left to pass under their house. 243 of 256 clean.
- Round 3: moved to the world's Busa alone (`BUSA_WORLD`); the `busa` scene bakes to the
  published bytes again (both have it since scene pack 6). On the world's bake 237 of 256 clean (its frame puts the grid and
  the lanes slightly differently). Open: the five situations in
  [real-roads.md](real-roads.md#the-busa-in-the-making). The new tiles were published to
  the bucket on 21 December 2026.
- Round 4 (a separate review): the room was made by moving the outline's points out of the
  strip and splitting along a street's whole line, which could leave a footprint larger
  and still over a street it barely crossed, cut a whole house for a short dead end, and
  join a concave footprint's pieces into one bad ring. Now by polygon subtraction of each
  street segment's strip (Greiner-Hormann), the streets cut to the area first. 224
  footprints trimmed (1,565 m2), none in pieces; 244 of 258 drives clean. A second review:
  the footprint loader's 5 cm merge could bring a wall back nearer (the strips are drawn
  5.1 cm wider and the merge done in the subtraction), strips inside a footprint are
  retried until nothing more opens, walls crossing the area's edge are cut too. 233
  footprints trimmed (1,706 m2); 247 of 260 drives clean; 98 to 106 fps in the lanes.

### Cefalù (in progress)

- Round 1: centre and seafront drawn as an outline; 144 streets (19.4 km), 990 OSM
  buildings and 1450 lidar town houses in 433 blocks. Corso Ruggero reads right (houses
  lining the street); OSM lacks most old-town buildings.
- Round 2: from above Piazza Duomo, looking east. The cathedral was in OSM
  (`building=cathedral`) but drawn as a flat-roofed block of flats; the square in front of
  it was rough grass. Now: the cathedral in stone under a gabled tile roof along the nave
  (height from the lidar); Piazza Duomo paved from its OSM outline (in setts: the scene
  has no lighter stone slabs). Still wrong: the cathedral's walls carry the houses' rows
  of windows; its two west towers are missing (the lidar pass caps heights at 25 m); the
  raised terrace between the square and the church is grass inside a wall, not paving
  with steps. A region bake now keeps only the squares that reach into its box (before,
  every square of the route was paved, over no lidar, in every region).
- Round 3: the cathedral's two west towers, which the map does not draw, found in the
  lidar (`features::cathedral_towers`: clusters standing more than 8 m over the nave; the
  towers' tops at 39-40 m, the nave 24-25 m) and drawn as square stone towers, 37 m to
  their tops. From the square the view now has the towers over the square and La Rocca
  behind them. Still wrong: the main block rises to the nave's height right to its west
  edge, where the lidar shows the lower porch between the towers (13 m); the towers are
  flat-topped (their small pyramid caps are missing); the windows and the terrace as
  in round 2.
- Round 4: the west front. A map of the lidar along the church showed the second tower
  placed 5 m off its top (the cluster's middle had been taken as a polygon's centroid,
  not the mean of its cells) and the footprint's long side 8 degrees off the façade (3.4 m
  over the 24 m between the towers). Now the towers stand on their lidar tops, square to
  the line through them; the porch between them is its own flat stone block at its lidar
  height (14.7 m), and the nave ends at the towers' inner faces. Round 2's "height from
  the lidar" was wrong: the houses' rule stops at 25 m and the nave kept its default; the
  cathedral now has its own rule (walls to the median of its footprint's tops, less half
  the roof's rise: 15.5 m over the floor at the east end). Public descriptions agree with
  the lidar: a low porch of three arches between two square towers, each capped by a
  small 15th-century spire. The terrace in front is paved from its OSM ring (way
  316419981, the wall's line), 977 m2 at the lidar level, 5.8 m over the square's middle.
  Compared with the owner's photos (an aerial view and one from the square): the masses
  now stand where they should. Still wrong: the porch and the nave carry house windows
  (the porch should be three tall arches); the towers lack their storeys of arched
  openings, battlements and small spires; the terrace's broad stair, its retaining wall
  and railing with statues, and the palms are missing; the cloister on the north side
  and the bishop's palace beside the terrace are generic blocks.
- Round 5 (the owner: "with palm trees and stairs"). A first try put a stair on the north
  half of the terrace's front by reading the photo; the owner's crop of the result showed
  it wrong, beside an asphalt patch with grass edges. OSM maps the stair: steps 425988644
  (18 steps) and two short flights (5 and 3) up the middle of the west face, with a curved
  kerb round its north side; the asphalt was the junction's paving over a forecourt that
  is neither Piazza Duomo's ring nor the terrace's. Now: that forecourt paved as a square
  (the two rings' own points); the stair on its mapped line, its 26 steps each a 26th of
  the lidar's 3.3 m rise and of the mapped 12 m run, 12 m wide (estimate), each tread
  raised to clear the lidar's ground, which smooths the flight into a bulging ramp
  (`bake::cefalu`: constants with their basis, no new entry kind in the feature file);
  the terrace's stone face either side, a railing along the front open over the stair;
  three palms (two on the terrace, one in the square). Lesson: read the map's footways and
  steps before reading a photo. Then (the owner's crop of the terrace's south-west corner
  and a photo of it): the strip between the square, the terrace and Via Passafiume's foot
  was grass and asphalt; it is now paved from the mapped points round it, with the
  terrace's face and railing along its south edge, its 5 mapped steps down to the lane,
  and the square's 5 mapped steps up towards the lane (risers of 6 cm: the lidar shows
  only 0.3 m over them; the photo's steps look higher, so the lane's ground is likely
  smoothed there too). Still wrong: the stair's sides are open blocks (no
  cheek walls) and the railing's posts carry no statues; the windows, the towers' tops,
  the cloister and the bishop's palace as in round 4.
- Round 6: the cathedral's walls. The porch was drawn as a row of town houses in town
  colours (the game splits a long building into fronts), the nave with a house's rows of
  windows. Now the game draws a building of bare stone 10 m or more to its eaves as a
  monument (`scenery_view::is_monument`; the baker's stone colours shared as
  `format::STONE_WALLS`): whole, in its stone, with a row of narrow openings high up on
  each wall. On the whole route that is only Cefalù's cathedral and three other tall stone
  buildings of its old town; Castel di Tusa has none. (Only in scenes drawn with the town
  work's look, `scene::town_look`, which the baker marks in the file: the coast road since
  format v9, every scene since scene pack 6.) Still wrong: the porch's three arches,
  the towers' tops (arched openings, battlements, small spires), the statues on the
  railing, the cloister and the bishop's palace.
- Round 7: the towers' tops. A keep 25 m or taller is drawn as a bell tower
  (`scenery_view::belfry`; Castel di Tusa's keep, 14 m, is unchanged): two openings side
  by side on each face at three storeys under the top, merlons round the rim, a small
  lantern with a pyramid spire (sizes estimated from public photos). From the square the
  view now has the towers, the stone front between them, the stair and the palms in the
  places the owner's photo shows them. Still wrong: the porch's three arches (its west
  face is plain), the statues on the railing, the cloister and the bishop's palace; the
  two towers' spires are the same, where one is square and the other octagonal.
- Round 8: the porch's arches. A flat stone monument whose two ends touch bell towers is
  a church porch (`scenery_view::church_porches`, worked out once from the scene's
  buildings): three round arches on each long wall, from its floor to two thirds of its
  height, dark under them (Cefalù's: three arches on four columns in public photos;
  proportions estimated). The porch's outline has a corner on its front, so a wall is
  taken as a run of edges within 5 degrees of each other. The view from the square now
  has the towers, the arched porch, the front above it, the stair and the palms. Still
  wrong: the arches are all round (the outer two are pointed), the statues on the
  railing, the spires alike, the cloister and the bishop's palace.
- Round 9: the Lungomare. Looking along it from the road showed sand up to the kerb on
  the sea side. The orthophoto with the baked streets drawn over it showed what is there:
  a row of parked cars on asphalt along the kerb, then a paved promenade with a line of
  trees, then a wall down to the beach and the lidos. OSM maps the promenade only as a
  centreline (pedestrian way 244696235), so both areas were added to the feature file
  as squares, their outlines made from the two OSM lines offset by measured widths: the
  parking 4.7 m wide from the kerb, the promenade out to 2 m beyond its centreline, with
  a parapet along its 404 m beach edge. The car park on the land side was already paved.
  Still wrong: the promenade has no trees and is the asphalt's grey, the round lookout
  and the lidos are not drawn, the car park is empty, and the promenade's west half
  (past the road's change of OSM way at x -10697) is not done.
- Round 10: the promenade's edge and trees. A closer look at the orthophoto (8 pixels a
  metre) showed round 9's beach edge 8 m short at the west end: there the paving, more
  parked cars and a line of trees run out to a second walkway along the lidos (OSM
  244696244). The edge now follows that walkway at the west end and 244696235 east of
  it, 1.5 m out from either line (424 m of parapet). The line of trees between the two
  walkways is placed in `bake::cefalu` (13 broad trees 8.5 m apart, measured from the
  orthophoto; their kind and 7 m height estimated). Lesson: check an outline over the
  orthophoto at full resolution before baking; at 2 pixels a metre the two walkways
  looked like one.
- Round 11: the old harbour's quay. The Rocca came next (a green hill where the real one
  shows bare limestone), but its cells are classed from the orthophoto's colour by a rule
  shared with the whole route, so a fix there would change every scene: left for a
  per-area override (`docs/scene-pipeline.md`). The quay of the Porto Vecchio, west of
  the old town, was scrub and grass: OSM maps only the walkways on it. Its outline was
  read off the orthophoto at 8 pixels a metre and added as a square with a parapet
  along its seawall (1336 m2, 106 m). Still wrong: the harbour's houses are plain blocks
  with grids of windows (the lidar's lots), the boats and the rock armour are not drawn.
