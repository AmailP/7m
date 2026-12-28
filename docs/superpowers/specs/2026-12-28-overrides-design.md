# Overrides: models and rules beside the bricks

Design note, 28 December 2026. A proposal for the owner, from the discussion of 28 December and the
page "7m: rules and models from data files" (train 17). Written on main 22c6d047 and read against
pull request #173 (head f3237721, open on that day), after which the code starts. Nothing here is
built. What was not looked at is listed under "Not checked".

## The aim

What stands in a scene comes from model files, and data files say which model stands where, how
often, and what it takes the place of. The code holds general defaults by type and nothing of one
place: no coordinate, no place name, no number of the map, in the game or in the bakers. A place
gets its own look, or a new place is added, without a bake and without a build, in the packaged set
and in the online one.

One form carries every case:

- **A kind of thing, drawn from one model wherever the scene has it**: a cypress, an olive.
- **How often a kind stands in an area**: 30 % cypresses on one hill, 1 % along a coast.
- **One model at one place, in the place of what the map has there**: the castle at Castel di Tusa
  (38.0105, 14.2502), drawn today as a grey block; Torre Selichente (38.0145, 14.2092), where
  nothing is drawn (both by the owner's report, not looked at here).
- **One model with what belongs to it**: the restaurant on the Lampare beach (38.0107, 14.2509) with
  its canopy.
- **One model at many places**: tables, parasols, boats, rocks.
- **A landmark of several parts, each on a place of its own, with single trees round it**: Arco's
  castle on its rock.
- **The ground's own shape, where a grid of heights loses it**: the cliff under Arco's castle.

Two of them are worked through here, because their material exists: **the slender cypress** (pull
request #172) and **Arco's castle** (the branch `feat/arco-castle`). The landmarks of the coast road
at Tusa are the same form with other files, and are held against it in "The coast's landmarks in
this form" below; their models are not made yet.

## The words

- **Override**: a record, beside the bricks, of something that is otherwise in one place than the
  bricks and the defaults make it. It adds a thing, takes a thing away, changes the odds of a
  default, or reshapes the ground.
- **Model**: a `.glb` built by a Blender script, as the cars are. **Library**: one `.glb` that holds
  many small models, each a node.
- **Key**: the name a record calls a model by (`cypress`, `arco-castle`). **Catalogue**: the one
  file of a set that says which file and node a key is today.
- **Placement**: a key, a node, a place, a heading and how it is seated.
- **Default**: what the code does everywhere by type, as in the rule files' note.

## What an override may do

- **Add a thing**: a model's part at a place; a tree at a point.
- **Take a thing away**: the map's building at a point; the free-standing walls along a line; the
  lidar's tree tops in an outline.
- **Change the odds of a default**: 30 % cypresses in an outline.
- **Reshape the ground**: heights in an outline; a face along a line, where the ground breaks as a
  cliff; an outline whose ground the far view keeps sharp.

It does not take away what it cannot name by position and type, and it does not change how a kind is
drawn in one place: a kind has one model everywhere.

**Roads and junctions are not in this plan.** A road's line, and how roads meet, stay an edit of the
map through its baker, as the page has it: the baker says which ways are roads and numbers them, so
that two bricks lay one out alike. What a road is like along a stretch (its width, its surface, its
rails, its paint) is worked out by the join and could be an override of the map's side by position;
it is left out here to keep the plan to trees, landmarks and the ground off the roads.

What changes what a baker writes stays a rule file of that baker (`osm-edits.json`,
`open-rules.ron`: rows of houses, houses from the lidar, platforms). An override changes no brick.

## Where it lies

A set of bricks, with the brick that holds Arco (`478213c`, in level-5 cell `4784`, under level-9
cell `478214`):

```
v12/
├─ osm/                                     ODbL
│  ├─ index.m7i, LICENCE.txt
│  ├─ 5/4784.list                           the baker's: untouched
│  ├─ 11/478213c.<sum>.map.m7z              untouched
│  └─ overrides/
│     ├─ 5/4784.list                        names the override objects of this side
│     └─ 11/478213c.<sum>.replaced.m7z      which of the map's buildings and walls go
├─ open/                                    CC BY and our own
│  ├─ index.m7i, LICENCE.txt
│  ├─ 5/4784.list                           untouched
│  ├─ 11/478213c.<sum>.ground.m7z           untouched
│  └─ overrides/
│     ├─ NOTICE.txt                         our own work, and what was measured where
│     ├─ 5/4784.list
│     ├─ 5/4784.<sum>.wide.m7z              the wide areas of the cell, whole: tree odds
│     ├─ 11/478213c.<sum>.placed.m7z        placements, trees, small areas, heights, faces
│     ├─ 9/478214.<sum>.placedfar.m7z       from far: placements, ground kept sharp
│     └─ models/
│        ├─ catalogue.json                  fixed name: key → file, node
│        ├─ library.<sum>.glb               the small models of no place: cypress, ...
│        └─ arco-castle.<sum>.glb           a landmark: one file
└─ metadata/                                unchanged
```

- **The level is a folder and the cell is in the name**, as the bricks have it:
  `<level>/<token>.<sum>.<kind>.m7z`.
- **The override objects are in the bricks' own container, with lists of their own.** The bakers'
  lists and bricks keep their bytes, and a rebake leaves the overrides as they are. They have no
  index of their own: the cells are those of the folder's index.
- **By brick, by the rule the bricks follow** (`m7-cells/src/cut.rs`): a point is in the brick whose
  cell holds it, an area is cut at the cell's sides. A placement goes by its place, a tree by its
  point.
- **A wide area is stored whole, once**, in its level-5 cell (cut at that cell's sides). An area is
  wide when it covers a brick whole. A changed share in a region then rewrites one object, not each
  brick's.
- **What is shown from far has a record at level 9**, since the far view is made from the level-9
  cells and reads no brick.
- **Models are stored once per set**, shared by every region, and named by checksum. A record names
  a key, never a file: a reshaped cypress changes the library and the catalogue, and no brick's
  object.
- **A set without `overrides/` is whole**: the game draws it by its defaults.

## Who writes it

The sources are in the repository, one file per place, never by brick:

```
models/trees/cypress/build/, built.txt               →  assets/models/trees/cypress.glb
models/landmarks/arco-castle/build/, survey/, built.txt
                                                     →  assets/models/landmarks/arco-castle.glb
assets/overrides/open/trees.ron                      tree odds by area
assets/overrides/open/arco-castle.ron                the parts' places, the rock's trees
assets/overrides/open/arco-castle.trees.tsv          the points
assets/overrides/open/arco-castle.cliff.tsv          the cliff's line, foot and top
assets/overrides/osm/arco-castle.json                what of the map the castle replaces
```

The built `.glb` files are tracked, as the cars' are, and compiled into no program.

`models/build.sh`, a model's `built.txt` and the test that holds them know cars alone today. The
stage that tracks the first model of a new family teaches them that family.

**Each side is written by a command of its own baker's crate** (my call): `m7-open-overrides SET
SOURCES` and `m7-osm-overrides SET SOURCES`. Each reads its own source folder and nothing measured
or mapped, checks everything first, cuts the records into cells and writes its folder's `overrides/`
only when all is right, as `m7-metadata` does. Neither reads a lidar file or a map extract, so it
runs in seconds. One tool for both sides would depend on both formats and write, which the wall
forbids (`crates/m7-cells/tests/walls.rs`). The open side's command also joins the small models into
the library, copies the landmarks' files and writes the catalogue and the notice. The map's side's
command reads the set's own `osm/` to say which of its selectors find nothing.

Each source file says in `drawn_from` what its figures were drawn from, as the rule files do. One
for the map's side is drawn on the map alone; one for the open side on the heights alone, or is our
own.

**What the wall asks of such a command** (read on main 22d184c6, after pull request #173 was merged
and after this note was first sent). A baker's crate opens no file but through its door
(`m7-inputs`): every file it reads is on a reviewed list with its checksum, its source and its
licence, and has a form the door knows by its bytes. Every line of such a crate that reaches out of
the program is recorded (`crates/m7-cells/tests/data/reaches_out.txt`), and so is every line of its
manifest. `m7-open` has no reader of JSON. So the open side's command is more than a small one: the
models and the override sources are inputs on a reviewed list of their own, the door learns the form
of a `.glb`, and the catalogue is RON, not JSON. A folder that passes the bakers by has none of this
to do: `metadata/` is already known to `m7-metadata`, the set's check, the fetcher, the packer and
the publisher. That is the weight of the first point under "Open, for the owner".

## What the game does with it

For one brick, in this order:

1. It reads the brick's two objects and those beside it, as today, and with each the override
   objects of the same cells.
2. **The map's side first**: the buildings and walls that `replaced` names leave the map's records,
   before roads are laid out, houses seated and trees cleared. So the ground is not cut for a house
   that is not drawn.
3. **The open side**: heights in an outline and faces reshape the ground's records first. Then the
   tree tops in an outline that takes them away leave them, and the listed tree points join them,
   marked as given.
4. **The join, as today.** A given tree passes the same clearance as any other (houses, walls,
   roads, tracks, water), stands on the game's ground and keeps its kind and height. A top without a
   given kind gets one by the area's odds where an area has some, by the default elsewhere. A
   placement may give a plan (`plan`, an outline), which is kept clear of trees as a house's is (my
   call; Arco's needs none, as its list leaves the castle out).
5. **The placements** are set on the finished ground and drawn with the brick; those of the level-9
   record with the far view, on the ground that record keeps sharp.

- **Nothing joined is written**, as today.
- **A brick's identity takes in its override objects' checksums and the catalogue's**, so a changed
  override is drawn anew.
- **A thing near the line between two bricks comes out the same in both**, because each reads the
  other's records, as for the areas of `houses_from_lidar`.
- **A replacement is all or nothing.** The map's thing goes only where the model that takes its
  place was read and has the node. Otherwise the brick is drawn by its defaults, and the log names
  the fault.
- **Until a model has solid shapes, it takes away nothing a car can drive into** (my call on how
  that is held). A building or a wall is an obstacle; a model so far is not. The join has the roads:
  where the paving of a road lies within 30 m of the thing to take away (our own choice of a
  figure), the map's thing stays and the part that would take its place is not drawn. Footpaths and
  steps are no roads. At Arco the rule does not bite, by the measure of the branch's agent in the
  map's extract: paths and steps touch the outlines to take away, and the nearest ways for wheels
  are a pedestrian way 51 m from the keep's and an alley 52 m from the palace's. Whether the join
  lays a pedestrian way as a street was not looked at.
- **A reader of the bricks as they are sees no override.** The set's check is one. The two others
  that the branch's reviews found (the globe's pictures from above, the comparison of bricks with
  their pack) are gone on pull request #173. Should a picture of the bricks be written again, it is
  made without overrides, so that no tree or model of the open side goes into `osm/`.

## Models

**Files.** A landmark is one file. The small models of no place travel as one library, each a node
of it: a place then asks for one file, not thirty. In the repository each stays its own script and
its own `.glb`. More libraries (by kind of country, say) are more rows of the catalogue; a key lives
in one file.

**The catalogue** (`open/overrides/models/catalogue.json`):

```json
{"models": [
 {"key": "cypress", "file": "library.5c0e6a1f9b2d4e77.glb", "node": "cypress", "work": "ours"},
 {"key": "arco-castle", "file": "arco-castle.93a1f02c7d55e810.glb", "work": "measured",
  "credit": "Provincia Autonoma di Trento, LiDAR PAT 2014 / 2018, CC BY 4.0"}
]}
```

(The checksums here are made up.)

**What a model says to the game** is in the file, as a car's is (`models/shared/game.py`, custom
properties `m7_*`):

- **Its parts**: one node per part, by name. For a landmark, whose parts are each placed alone.
- **Its axes**: +X east, +Y up, -Z north, as Blender writes a file built with north to +Y.
- **Where a part meets the ground**: a part's zero is the ground at its place. The place a part's
  node has in the file is for looking at the whole in Blender; the game uses the placement's alone.
- **Its lighter version**: `m7_lighter` on a node, the name of the node drawn in its place from far.
  For every model that has one.
- **Its size**: a tree is built 1 m tall and is scaled to the tree's height.
- **What a car hits** (stage 4): nodes named `solid_<part>`, plain prisms that are never drawn. For
  what stands where a car can reach it.

How the game draws them:

- **One way of drawing.** A tree's triangles go into the brick's pictures where the code's shape
  goes today, turned and shaded by the same draws. The lighter node stands where the mid detail's
  shape stands today.
- **No images**: plain surfaces, as the cars'.
- **Kinds move over one at a time.** A kind with a model in the set is drawn from it; a kind without
  keeps its shape in code. The cypress is the first.

**The cypress.** Its figures are those of pull request #172, written as a script: near, six sides
with rings at 0.03, 0.30 and 0.70 of the height and radii of 0.045, 0.075 and 0.050 of it, 30
triangles; lighter, five sides, a cone from 0.08 of the height with a radius of 0.075, 5 triangles.
Their basis is in that pull request (seven trees measured by eye in a photograph of ours, held
against the Province's lidar).

## Tree rules

`assets/overrides/open/trees.ron`:

```ron
(
    drawn_from: "Our own choice of how a place should look. No figure is a survey's.",
    areas: [
        (
            label: "the hills of the coast",
            kinds: { "cypress": 1 },
            outline: [(38.10, 13.90), (38.10, 14.40), (37.90, 14.40), (37.90, 13.90)],
        ),
        (
            label: "the castle rock and the slopes round it",
            kinds: { "cypress": 30 },
            outline: [
                (45.9195, 10.8840), (45.9245, 10.8840), (45.9245, 10.8910), (45.9195, 10.8910),
            ],
        ),
    ],
)
```

(Both outlines and both shares are examples, not measured.)

- **A share is in percent of the tops the default gives a kind by chance**: today the tops in woods
  that are not scrub. The rest keep the default's proportions among themselves. Scrub and orchard
  rows stay as they are.
- **The default stays in code**, general and by type: today's odds (in woods 12 % cypress, and of
  the tops over 9 m 45 % umbrella pine; the rest round).
- **An area reaches the tall tops in woods, or every tall top whatever the map calls its ground**
  where it says `on: Any` (my call). The castle rock shows why: of the five parts' feet only the
  long wall's lies in a wood of the map's extract, and the ring wall's in scrub (read by the
  branch's agent too; the extracts hold no relation).
- **Where areas lie over each other, the smaller has the word.**
- **The draw is the one of today**, by the top's own node, so a tree has one kind in every brick and
  every run.
- **A single tree** is a line of a list (`.tsv`: latitude, longitude, height, kind), named by a
  place's file with the outline whose lidar tops it takes the place of. Its kind is one of the
  game's kinds by name (`cypress`, `olive`, `round`), drawn from a model where the catalogue has
  that key and by the code's shape until then.
- **Named mixes** ("mediterranean", picked and adjusted by an area) are left for later; the form has
  room for them.

## The ground

The bricks hold the ground on nodes 2 m apart, and the far view draws it in cells of 64 m and of 256
m. A cliff is lost twice. Near, an upright face becomes a ramp some nodes wide. From far, a crag 130
m wide by the lidar is a smooth hill, some 40 m lower by eye in one picture from 1.6 km, and a
castle on it hangs in the air. Three records put it right, all on the open side:

- **Heights in an outline** (`heights`): new heights for the brick's own nodes inside it, in whole
  centimetres. For ground the survey has wrong or the averaging onto 2 m has blurred.
- **A face** (`faces`): a line with a foot and a top at each of its points. Along it the ground
  breaks: the nodes on its upper side are held to the top, those on its lower side to the foot, and
  an upright face of rock is drawn between the two. The bricks hold terrace walls as such lines
  today (line, foot, top), which the game does not draw.
- **Ground kept from far** (`kept_from_far_m`): an outline whose ground the far view draws at the
  spacing it gives (8 m, say) in the place of its own coarse cells. The open side's command reads
  those heights from the set's own `open/`, with the two records above laid on. So it needs no
  survey of its own, and near and far cannot differ. At 8 m it can still lie some metres under a
  cliff's edge: the stage that brings it holds the parts' bases against it, so that no wall hangs
  from far.

What holds for them:

- **The default stays the baker's.** Steep rock found by its slope, everywhere, is planned for
  `m7-open` (the note on the two bakers: "to be built"). A face in an override is for the place
  where that is not enough, and has the same form, so the join reads one kind of record.
- **Ground first.** Heights and faces are laid before the roads, so roads, the seats of houses,
  trees and placements follow the new ground.
- **Off the roads.** Within 8 m of a road's paving, as far as a road shapes the ground beside it, a
  record is not applied, and the log says so. How a road and a reshaped ground share a piece of it
  is left for later.
- **Bricks agree.** A record is cut at the cell's sides, and each brick reads the edge of the one
  beside it with its records, as it reads its ground.
- **Drawn from.** Heights and faces read in a lidar are the survey's, and credited. Those drawn by
  us say on what; one drawn on the map or on a photograph stays out, as the rule of the two folders
  has it.
- **Near ground is driven.** This is the one override that changes what a car stands on, so it has a
  stage and driving tests of its own. What a car feels at a face (the grid's one steep cell, or a
  wall of its own) is that stage's to settle. Ground kept from far is drawn only: the car drives on
  the bricks round it (read in `world_store.rs`, not tried).

## Arco's castle, as the example

`assets/overrides/open/arco-castle.ron`:

```ron
(
    drawn_from: "The Province of Trento's lidar alone (0.5 m). The model's basis: its README.",
    places: [
        (
            label: "Arco's castle",
            model: "arco-castle",
            parts: [
                (node: "keep", at: (45.921747, 10.887958),
                 heading_deg: 1.36, seat: Ground, shown: Always),
                (node: "summit_tower", at: (45.922635, 10.888722),
                 heading_deg: 1.36, seat: Ground, shown: Always),
                (node: "ring_wall", at: (45.922661, 10.888678),
                 heading_deg: 1.36, seat: Ground, shown: Always),
                (node: "long_wall", at: (45.922108, 10.887968),
                 heading_deg: 1.36, seat: Ground, shown: Always),
                (node: "palace", at: (45.921677, 10.888486),
                 heading_deg: 1.36, seat: Ground, shown: Always),
            ],
        ),
    ],
    trees: [
        (
            label: "the trees of the castle rock",
            list: "arco-castle.trees.tsv",
            outline: [
                (45.920564, 10.885415), (45.920513, 10.888508), (45.921070, 10.888527),
                (45.921063, 10.888965), (45.921549, 10.888982), (45.921539, 10.889575),
                (45.923284, 10.889634), (45.923352, 10.885509),
            ],
        ),
    ],
    ground: [
        (
            label: "the castle rock",
            kept_from_far_m: 8,
            outline: [
                (45.921301, 10.887116), (45.921268, 10.889114),
                (45.923832, 10.889201), (45.923865, 10.887203),
            ],
        ),
    ],
    faces: [
        (label: "the cliff under the keep and the palace", list: "arco-castle.cliff.tsv"),
    ],
)
```

- The places are the feet of the branch's `arco-castle.place.json`, turned from ETRS89 / UTM 32N
  into latitude and longitude with the standard series, and held by the branch's agent against a
  second formula: each within 2 cm of its foot.
- `heading_deg` is the compass bearing of the model's own north. The model is built on the grid of
  UTM 32N, whose north stands 1.36° east of true north there (worked out from the longitude, and
  again by the branch's agent). A check for the builder: the frame's own -z is not true north
  either. At Arco grid north lies 0.415° east of it (a test of the branch holds that figure), and a
  reader that takes -z for north turns the 76 m wall by 1.2 m at its end.
- `seat: Ground` sets a part's zero on the game's ground at its place; the parts reach 2 m and more
  under it. Two parts of the branch's model have their zero elsewhere, by its agent's reading of the
  lidar: the ring wall's 0.8 m under the ground at its foot, the palace's 4.5 m over it, at its
  room's top. The castle's stage builds them anew with their zero on the ground.
- The trees' outline is the survey's box (320 by 310 m on the grid, so turned 1.36° on the map),
  less the two boxes over the first houses of the town, where the survey lists nothing on purpose.
  It lists nothing within 4 m of the cliff and on two roofs either: those tops go with nothing in
  their place. The join's clearance thins the list further: by the branch's own rule 262 of 1,600
  fell, most beside the terrace walls the cypress rows stand by.
- `shown`: `Near` with the brick (the default), `Always` from far too.
- `ground` keeps the rock's shape from far, in the place of the sheet of rock the branch draws under
  the castle. Its outline is that sheet's box (155 by 285 m).
- `faces` names a list (latitude, longitude, foot, top) that a survey script writes from the lidar,
  as the trees' list is written. Neither the script nor the list exists yet.
- **Seen only, at first.** A car passes through the parts. What they take the place of is held to
  the rule of the roads above.

`assets/overrides/osm/arco-castle.json`, in the map's form, as `osm-edits.json`:

```json
{
 "version": 0.6,
 "generator": "7m rules",
 "drawn_from": "The map alone (busa/osm.json): the outlines and lines it draws on the castle rock.",
 "elements": [
  {"type": "node", "id": -1, "lat": 45.92172, "lon": 10.88796,
   "tags": {"note": "the keep, which the map outlines as a ruin", "7m:replaced": "building"}},
  {"type": "way", "id": -2,
   "geometry": [{"lat": 45.92262, "lon": 10.88884}, {"lat": 45.92270, "lon": 10.88890}],
   "tags": {"note": "the ring wall as the map draws it", "7m:replaced": "wall", "7m:within": "4"}}
 ]
}
```

(Two of its lines, with made-up places: the real ones are drawn on the map's own outlines.)

- **A point takes away the one building whose outline holds it.** None or two is a fault.
- **A line takes away the free-standing walls within its distance**, where they run along it: one of
  the map's walls is the castle's long wall for two thirds of its length alone. What is left of a
  cut wall and is shorter than 6 m goes too (the trial's figure). Retaining and terrace walls stay:
  they hold the ground.
- **No number of the map.** A selector is a place and a type.
- **No blanket rule.** Nothing goes because it stands inside an outline, so a house the map gains
  later stays.

### What of the two branches moves where

From `feat/arco-castle`, what each thing becomes. Its models, scripts and lists are taken from its
tip (02938765, whose crate does not compile and is not taken); the counts are its agent's and its
reviews':

- **`models/landmarks/arco-castle/`** (build script, README, `rock.json`, `survey/`): the same
  folder, built by `models/build.sh`, with a `built.txt`. `rock.json` and `survey/rock.py` stay: the
  build reads the rock's sheet for the walls' bases and the skirts under them. The sheet itself is
  drawn no more.
- **`assets/models/landmarks/arco-castle.glb`** (six parts, 5,038 triangles, 3,534 of them the
  rock's): the tracked export, without the rock (1,504 triangles); compiled in no more, copied into
  `open/overrides/models/`.
- **`arco-castle.place.json`**, the parts' feet: `assets/overrides/open/arco-castle.ron`, as above.
- **`arco-castle.trees.tsv`** (1,602 trees at the tip: 92 cypresses, 931 olives, 579 round):
  `assets/overrides/open/arco-castle.trees.tsv`, in latitude and longitude, an input of the join.
- **`arco-castle.replaces.json`**, lidar lines with distances that came from the map:
  `assets/overrides/osm/arco-castle.json`, drawn anew on the map's own outlines and lines. Its lidar
  lines go.
- **Its `ground` outline and `roofs`**, against houses made from the lidar's canopy: nothing. The
  join makes no house from the lidar there (no `houses_from_lidar` area), so there is nothing to
  take away. Not checked on bricks of format v12.
- **`crates/m7-app/src/landmarks.rs`** (1,392 lines at 3287e81d): goes. Reading: the format crates.
  Taking away and trees: the join. Drawing: one view for every placement.
- **`model_files.rs`, `LANDMARKS`**: goes.
- **The part `rock`**: goes from the model. Its work is the ground's: the outline kept from far.

From `feat/slender-cypress` (pull request #172):

- **The new shape of kind 2 in `road_view::tree`**: `models/trees/cypress/build/001-build.py`, the
  first node of the library.
- **Its two tests of the shape**: the model's contract (triangles, rings, faces outward).
- **Its picture and its paragraph in `docs/design.md`**: reused, with the stage that brings the
  model.

### The coast's landmarks in this form

None of these is drawn or measured yet: the lines say what each would be, not its figures. The
places are the page's.

- **The castle at Castel di Tusa.** Open side: one placement, one part. Map's side: a point, the
  building the map calls a castle there. Needs nothing beyond Arco's example.
- **Torre Selichente.** Open side: one placement, one part. Map's side: nothing, as the map has no
  building there. Needs nothing more.
- **The restaurant on the Lampare, its canopy and tables.** Open side: a placement with two parts,
  and one key (`table`) at many places. Map's side: a point, if the model takes the place of the
  map's building. The coast run starts on its forecourt, so what a car hits there matters: stage 4
  comes before anything is taken away.
- **Rocks, boats, parasols.** Open side: one key at many places, a list as the trees' is. Map's
  side: nothing. Needs a heading for each line of a list, which a tree does not have.

So the form holds them with one addition, a heading in a list's lines. Whether a road passes within
30 m of the castle at Castel di Tusa was not looked at: if one does, by the rule of the roads its
building stays until its model has solid shapes.

## Licence groups

- **Which of the map's buildings and walls go**: the map's group (ODbL), in `osm/overrides/`.
- **Tree points, outlines, heights and faces read in a lidar**: the survey's (CC BY), credited, in
  `open/overrides/`.
- **A model whose sizes were read in a lidar** (the castle): to settle; the credit stands either
  way. In `open/overrides/models/`.
- **A model of our own (the cypress), tree odds, the catalogue**: the code's, in `open/overrides/`,
  marked `ours`.
- **Starts, grounds, challenges**: the code's, in `metadata/`, as today.

Every file holds one group. Position is the only link between the two sides: no file names an object
of the other folder. `open/LICENCE.txt` and `SCENE-LICENCE.md` come to say that `open/` also holds
models and choices of our own, which the notice lists.

## What is said aloud

- **An unknown field, no `drawn_from`, an outline that is not closed or crosses itself, a share that
  is no percent**: an error that names the file and the fault; nothing is written.
- **A key without a model, a node the model does not have**: the same.
- **A point of the map's side that no building holds, or two; a line with no wall along it**: a
  printed line when the set has the brick; nothing when it has not.
- **A thing to take away within 30 m of a road's paving, for a model without solid shapes**: the
  brick by its defaults; a line in the log.
- **Heights or a face within 8 m of a road's paving**: not applied there; a line in the log.
- **A model that cannot be read when the brick loads**: the brick by its defaults; a line in the
  log.
- **An override object of a kind the reader does not know**: an error of the reader.

## The proof

`tools/made-up-area/` gets a model of its own (a plain tower), a placement that takes the place of
one of its houses, a tree list, and an area with a share. `tools/test-made-up-area.sh` writes both
sides' overrides into the baked set and holds the join to `expected.json`: the house gone, the tower
placed, the listed trees standing, the share kept within its band, a thing on the line between its
two bricks the same in both. The same set without `overrides/` gives what it gives today. The
programs are the same files before and after.

With the stage that brings the ground it gets a face across its hillside, which a scripted car does
not climb, and an outline kept from far.

## The ways considered

1. **The two rule files of the bakers, extended.** For: nothing new beside the bricks. Against:
   every change is a bake; 1,600 tree points and the placements would be in the bricks.
2. **A third baker and a third folder beside `osm/` and `open/`.** For: the base stays as it is.
   Against: one folder would hold the map's selectors and the lidar's points together, or be split
   in two again.
3. **Files beside the bricks in each licence folder, read by the game** (chosen). For: no bake, no
   build; each side keeps its group; the bricks keep their bytes. Against: four places learn the new
   names: the set's check, the fetcher, the packer, the publisher.

## Stages

This note, with its example files, is the page the train asks for as a first pull request. Each
stage merges and can ship alone. Each ends with targeted checks; the full list runs once before
review. Each reports the triangles and the frame rate at Arco on `low`.

1. **The cypress from a model file.** `models/trees/cypress/`; the open side's command, for the
   models alone; the library and the catalogue in a set; `overrides/` known to the set's check, the
   fetcher, the packer and the publisher; the game draws the cypress from the library where the set
   has one. Takes the place of pull request #172.
2. **Placed models, seen only.** The castle's parts on their places; the map's side, `replaced`; the
   level-9 record, with the parts shown from far and the rock's ground kept sharp there (drawn
   only).
3. **Trees by rule.** Odds by area; listed trees through the join's clearance; the rock's list. The
   made-up area has both.
4. **What a car hits.** Solid shapes in a model, on something that stands by a road.
5. **The ground reshaped.** Heights in an outline and faces, laid before the roads, drawn and
   driven; the cliff under Arco's castle; driving tests on the made-up hillside.

Left for later, in this form: the other kinds of trees, mixes and libraries by kind of country,
building looks, Castel di Tusa's castle, Torre Selichente and the canopy on the Lampare (the page's
steps 1 to 3, which are stage 2's format with other files), what a road is like along a stretch, and
the browser, which downloads no brick yet.

## The page's four questions, as proposed here

1. **What may a rule change?** Add, take away, change a default's odds, reshape the ground off the
   roads. Roads and junctions are not in this plan. No other value of a brick, and not how a kind is
   drawn in one place.
2. **Where do placed models live?** In `open/overrides/models/`, once per set.
3. **Which shape does the car hit?** A plain one in the same `.glb`, in nodes named `solid_<part>`;
   stage 4.
4. **How does a model say its lighter version?** `m7_lighter` on the node, naming another node of
   the file.

## Open, for the owner

- **The models' folder.** `open/overrides/models/` keeps one reader and one catalogue; `open/`'s
  licence must then say it holds work of our own, and the models come in through the CC baker's
  door, on a reviewed list ("What the wall asks of such a command"). A folder `models/` beside the
  three fits a library that overrides nothing, and is a fourth folder for every tool. `metadata/`
  fits our own models and has every tool already; it cannot hold the castle, which was measured.
- **The licence of a model measured on a lidar.** Whether figures read in CC BY data make the model
  CC BY.
- **Shapes judged from our own photographs.** The castle's merlons, openings and colours and the
  cypress's width are by eye from photographs of ours: counts and proportions, nothing traced. The
  rule of the two folders keeps a drawing made on a photograph out of `open/`. Whether such a model
  may lie in `open/overrides/models/`, and what the notice says of it.
- **The ground.** It meets the work on the ground behind walls and the baker's planned steep rock.
  Whether a face is the same record as a terrace wall, how the far view draws one outline finer than
  its cells, and what a car feels at a face are best settled together.
- **How far trees are drawn.** 650 m on `high`: from the roads the rock's slopes are bare round the
  castle.
- **The override objects in the bricks' container, with their own lists.** Read on pull request
  #173, not tried: the set's check and the packer go by the kind of object; the fetcher and the
  publishing script name the two folders by hand.
- **Two commands or a third baker.** Two commands in the bakers' crates keep the wall as it is.
- **A number of the map in a data file.** Not used here. It would be the way out where a place and a
  type cannot tell two things apart.

## Not checked

- Pull request #173 was read, not built or run. It was open, with one of its two checks still
  running.
- What the join of format v12 draws on the castle rock today: no picture was made.
- The heading in the game.
- The branch's counts and measures are its agent's and its reviews', not taken again here, but for
  the lines of `landmarks.rs`.
- How much of the castle rock is wood on the map beyond the parts' feet, and which of the map's ways
  the join lays as roads (a pedestrian way or an alley among them or not).
- The frame rate of anything here.
- How the ground's mesh takes a break along a line, and how the far view could draw one outline
  finer than its cells: neither was read.

## Non-goals

A bake for a changed place; a model or a rule compiled into a program; images in a model; an editor
in the game; the existing rule files moved; a change to `metadata/`.
