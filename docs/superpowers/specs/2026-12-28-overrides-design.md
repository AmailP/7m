# Overrides: models and rules beside the bricks

Design note, 28 December 2026, from the discussion of that day and the page "7m: rules and models
from data files" (train 17). Brought in line with the owner's answers on pull request #174 (28
December): what he changed is marked "the owner's answer". Read on main 22d184c6, after pull request
#173 was merged.

**Built so far:** the models of the cypress (pull request #175) and of Arco's castle with its solid
shapes (#176); its lighter versions, and the code that reads a place's file and a landmark's model and
turns a part at its place into triangles and obstacles (#180, #181); the folder itself, read by the game,
with the cypress drawn from it (stage 1); the trees by area and one by one (stage 3; how it was settled:
`docs/superpowers/plans/2026-12-29-trees-by-area.md`); and of stage 2 the landmarks, solid, in the place
of what the map has there, near and from far. What of stage 2 is still to come: a place edited while it is driven. What was not looked at is listed under "Not checked".

## The aim

What stands in a scene comes from model files, and data files say which model stands where, how
often, and what it takes the place of. The code holds general defaults by type and nothing of one
place: no coordinate, no place name, no number of the map, in the game or in the bakers. A place
gets its own look, or a new place is added, without a bake and without a build, in the packaged set
and in the online one. A place can be edited while it is driven.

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
- **The look of the ground in an area**: its colours and what kind of ground lies there, paving
  included.
- **The ground's own shape, where a grid of heights loses it**: the cliff under Arco's castle.

Two of them are worked through here, because their material exists: **the slender cypress** and
**Arco's castle**. The landmarks of the coast road at Tusa are the same form with other files, and
follow Arco's castle; they are held against the form in "The coast's landmarks in this form" below.
Their models are not made yet.

## The words

- **Override**: a record, beside the bricks, of something that is otherwise in one place than the
  bricks and the defaults make it. It adds a thing, takes a thing away, changes the odds of a
  default, gives the ground its look, or reshapes the ground.
- **Model**: a `.glb` built by a Blender script, as the cars are. **Key**: its file's name without
  the ending, by which a record calls it (`cypress`, `arco-castle`).
- **Placement**: a key, a node, a place, a heading and how it is seated.
- **Default**: what the code does everywhere by type, as in the rule files' note.

## What an override may do

- **Add a thing**: a model's part at a place; a tree at a point.
- **Take a thing away**: the map's building at a point; the free-standing walls along a line; the
  lidar's tree tops in an outline.
- **Change the odds of a default**: 30 % cypresses in an outline.
- **Give the ground its look**: the colours of an area, and what kind of ground lies in it.
- **Reshape the ground**: heights in an outline; a face along a line, where the ground breaks as a
  cliff; an outline whose ground the far view keeps sharp.

It does not take away what it cannot name by position and type, and it does not change how a kind is
drawn in one place: a kind has one model everywhere.

**Roads and junctions are not in this plan.** A road's line, and how roads meet, stay an edit of the
map through its baker, as the page has it: the baker says which ways are roads and numbers them, so
that two bricks lay one out alike. What a road is like along a stretch (its width, its surface, its
rails, its paint) is worked out by the join and could be an override by position; it is left out
here.

What changes what a baker writes stays a rule file of that baker (`osm-edits.json`,
`open-rules.ron`: rows of houses, houses from the lidar, platforms). An override changes no brick.

## Where it lies

In a folder of its own beside the three, `overrides/`, in three parts by licence group. **The game
reads the source files themselves** (the owner's answer): what lies in a set is what is written in
the repository, file for file.

```
v12/
├─ osm/   open/   metadata/                 untouched: no baker and no brick changes
└─ overrides/
   ├─ LICENCE.txt                           which part is under which terms, with the credits
   ├─ osm/                                  drawn on the map (ODbL)
   │  ├─ files.txt                          the part's files
   │  └─ arco-castle.json                   what of the map the castle replaces
   ├─ open/                                 read in open data (CC BY and like terms)
   │  ├─ files.txt
   │  ├─ arco-castle.ron                    the parts' places, the rock's trees, its ground
   │  ├─ arco-castle.trees.tsv              the points
   │  ├─ arco-castle.cliff.tsv              the cliff's crest and toe
   │  ├─ arco-castle.far.json               the rock's heights for the far view
   │  └─ models/arco-castle.glb             a model measured on a survey
   └─ ours/                                 our own choices and work (the code's licence)
      ├─ files.txt
      ├─ trees.ron                          tree odds by area
      └─ models/cypress.glb                 a model of our own
```

- **Three parts, one licence group each** (the owner's answer). Every file lies in the part of its
  group and names nothing of another part: position is the only link between them, as between `osm/`
  and `open/`. A part is there only where it has something to say.
- **One file per place, never by brick.** A place's file says where its things are; the game works
  out which bricks they reach.
- **A model is `models/<key>.glb`** in the part of its group, once per set, shared by every region.
- **`files.txt` names a part's files**, each with its size and its checksum (my call). A folder on a
  disk can be read as it is, and a zip has its own list; over an address nothing can be listed, so
  the game asks for this file first. The checksum also tells a cache whether the file it keeps is
  still the one. One command writes the list; a test holds it to the tracked folder, and the set's
  check to the set's.
- **A set without `overrides/` is whole**: the game draws it by its defaults.

## How the files get there

They are tracked in the repository, in the same three parts:

```
assets/overrides/
├─ osm/    arco-castle.json
├─ open/   arco-castle.ron, arco-castle.trees.tsv, arco-castle.cliff.tsv, arco-castle.far.json
│          models/arco-castle.glb           built by models/build.sh
└─ ours/   trees.ron
           models/cypress.glb               built by models/build.sh
```

- **A set gets a copy of the folder as it is**, with its licence. The packer and the publishing
  script take it with the set, as they take `metadata/`. No tool changes a file on the way.
- **The models' own sources stay where the cars' are** (`models/trees/cypress/`,
  `models/landmarks/arco-castle/`); `models/build.sh` puts a built file into its part, and a
  `built.txt` holds it to its scripts.
- **`--overrides DIR`** (or `M7_OVERRIDES`) reads a folder in the place of the set's own (my call):
  the repository's `assets/overrides/`, to edit a place while driving it.
- **Each text file says in `drawn_from`** what its figures were drawn from, as the rule files do.
  One of `osm/` is drawn on the map alone; one of `open/` on the heights alone; one of `ours/` is a
  choice or a work of our own. No program of ours writes a file of one part from another's: the
  lists of `open/` come from survey scripts that read the lidar and nothing else.
- **A third baker comes later, and only if loading time or memory ask for it** (the owner's answer).
  It would pack the same files, with the same result on the screen. So every stage measures the
  loading time of a brick and the memory, with and without overrides.

## What the game does with it

**As built in stage 2** ([the plan](../plans/2026-12-29-landmarks-in-the-world.md), its findings 1 to 3), where this
section says otherwise:

- A landmark is not drawn with the brick: the bricks' pictures keep one normal a triangle and one culled
  material. It has a view of its own, and comes and goes with the chunk under its foot.
- The text files are read when the first brick needs them, a model when a brick within its reach is joined.
- What goes for which landmark is a matter of where they lie: a building's point, and every point of a wall's line, within
  20 m of a solid shape that stands (our choice), and only if the landmark nearest to it, those that failed
  included, is one that stands (the owner's answer). Where not, the map's thing stays and the log says so.
- The solid shapes' outlines are kept clear of trees and of houses made from the lidar, and the `plan` beside them:
  the lidar sees the castle's walls, and with the map's houses gone nothing else would clear them.
- **From far** a part `Always` is in the middle view's own ground, in the patch of the chunk under its foot, and the patches round it are on 8 m cells of the
  brick's measured heights. **So `kept_from_far` is not needed so far**, and is not built: a file that has it is read and checked, and nothing is drawn of it.
- A changed place or model is said in the log and read at the next start. Reading it again while the game runs is a change of its own.

When a set's regions are opened, it reads the text files of the three parts and keeps what they say
by the brick it reaches: a point by the cell that holds it, an area and a line by every cell they
cross, as the bricks themselves are cut (`m7-cells/src/cut.rs`). A model is read when a brick that
draws it is first built. Then, for one brick, in this order:

1. It reads the brick's two objects and those beside it, as today, and takes what the overrides say
   of those cells.
2. **The map's part first**: the buildings and walls that `osm/` names leave the map's records,
   before roads are laid out, houses seated and trees cleared. So the ground is not cut for a house
   that is not drawn.
3. **Then `open/` and `ours/`**: heights in an outline and faces reshape the ground's records first.
   Then the tree tops in an outline that takes them away leave them, and the listed tree points join
   them, marked as given.
4. **The join, as today.** A given tree passes the same clearance as any other (houses, walls,
   roads, tracks, water), stands on the game's ground and keeps its kind and height. A top without a
   given kind gets one by the area's odds where an area has some, by the default elsewhere. A
   placement may give a plan (`plan`, an outline), which is kept clear of trees as a house's is (my
   call; Arco's needs none, as its list leaves the castle out).
5. **The placements** are set on the finished ground, drawn with the brick and felt with it; those
   shown from far are drawn with the far view, on the ground kept sharp there.

- **Nothing joined is written**, as today.
- **A file that changes while the game runs is read again** (the owner's answer). Once a second the
  folder's files are compared with those last seen, as `--watch-challenges` does for the challenges'
  files; the bricks that the old and the new file reach are joined and drawn anew, and no other. A
  file that does not read keeps what is there and is reported once. This holds for a folder on a
  desktop (the set's own, or `--overrides DIR`): a zip and an address do not change under a run.
- **A brick's identity takes in the checksums of the files that reach it**, so a changed file
  redraws those bricks alone.
- **A thing near the line between two bricks comes out the same in both**, because both take it from
  the same file.
- **A replacement is all or nothing.** The map's thing goes only where the model that takes its
  place was read and has the node. Otherwise the brick is drawn by its defaults, and the log names
  the fault.
- **A placed model is solid from the first one** (the owner's answer). A building or a wall is an
  obstacle, and what takes its place is one too: a part that takes something away has a solid shape
  in its model, or the map's thing stays and the log says so.
- **A reader of the bricks as they are sees no override.** The set's check is one. Should a picture
  of the bricks be written again, as the globe's were, it is made without overrides, so that no tree
  or model of the overrides goes into `osm/`.

## Models

**Files.** A model is one file, `models/<key>.glb`, with its key as its root's name. Over an address
each is one request; whether the small models of no place should travel as one file is a question
for the baker that may come later, with the measures in hand.

**What a model says to the game** is in the file, as a car's is (`models/shared/game.py`, custom
properties `m7_*`):

- **Its parts**: one node per part, by name. For a landmark, whose parts are each placed alone. None
  has the key's own name, which is the root's and may stand in the file once: a landmark of one part
  still names the part for what it is (`tower`, and in it `walls`).
- **Its axes**: +X east, +Y up, -Z north, as Blender writes a file built with north to +Y.
- **Where a part meets the ground**: a part's zero is the ground at its place. The place a part's
  node has in the file is for looking at the whole in Blender; the game uses the placement's alone.
- **Its lighter version**: `m7_lighter` on a node, the name of the node drawn in its place from far.
  For every model that has one: a landmark's part names its lighter node as a tree's `near` does.
  That node stands where the part stands, is no part of its own and has no solid shape.
- **Its size**: a tree is built 1 m tall and is scaled to the tree's height.
- **What a car hits**: nodes named `solid_<part>`, or `solid_<part>_<n>` where a part has several,
  never drawn. Each is an upright convex prism: the game
  takes its outline seen from above, its foot and its top, as it takes a building's (my call). One less
  than 10 cm tall is refused. A part's solid shapes are placed with the part. A side that lies inside
  another shape of the part is no obstacle, over the heights that shape has; a shape 40 cm thick or
  less is one line of its own thickness, so that a post is hit no wider than it is drawn. Pieces of sides
  that lie under the ground are dropped. What the obstacles cost, and how a car scrapes along them, is in
  [design.md](../../design.md#landmarks-from-files).
- **What it may weigh** (my call): 3,000 triangles a part, as a driven car's file, and 6,000 for its
  parts together. A lighter version has fewer triangles than its part.
- **Nothing is lost without a word**: the normals and the two-sided surfaces are carried (a material's
  roughness is not), and a property `m7_...` the reader does not know is refused by its name.

How the game draws them:

- **One way of drawing.** A tree's triangles go into the brick's pictures where the code's shape
  goes today, turned and shaded by the same draws. The lighter node stands where the mid detail's
  shape stands today.
- **No images**: plain surfaces, as the cars'.
- **Kinds move over one at a time.** A kind with a model in the set is drawn from it; a kind without
  keeps its shape in code. The cypress is the first.

**The cypress.** Built: `models/trees/cypress/` (pull request #175). Near, six sides with rings at
0.03, 0.30 and 0.70 of the height and radii of 0.045, 0.075 and 0.050 of it, 30 triangles; lighter,
five sides, a cone from 0.08 of the height with a radius of 0.075, 5 triangles. Its widths are by
eye from a photograph of ours (seven trees, held against the Province's lidar), so it is our own
work and lies in `ours/` (the owner's answer).

## Tree rules

`assets/overrides/ours/trees.ron`:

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
- **The default stays in code** (the owner's answer), general and by type: today's odds (in woods 12
  % cypress, and of the tops over 9 m 45 % umbrella pine; the rest round).
- **An area reaches the tall tops in woods, or every tall top whatever the map calls its ground**
  where it says `on: Any` (my call). The castle rock shows why: of the five parts' feet only the
  long wall's lies in a wood of the map's extract, and the ring wall's in scrub (read by the
  castle's agent too; the extracts hold no relation).
- **A kind may have a greatest height in an area** (`to_m`; the user's choice, 30 December 2026, over one height for the
  whole area and over a fixed one for each kind). The first area we tried made olives of trees of up to 17.7 m.
- **Where areas lie over each other, the smaller has the word.**
- **The draw is the one of today**, by the top's own node, so a tree has one kind in every brick and
  every run.
- **A single tree** is a line of a list (`.tsv`: latitude, longitude, height, kind), named by a
  place's file with the outline whose lidar tops it takes the place of. Its kind is one of the
  game's kinds by name (`cypress`, `olive`, `round`), drawn from a model where the set has one of
  that key and by the code's shape until then.
- **Named mixes** ("mediterranean", picked and adjusted by an area) are left for later; the form has
  room for them.
- **How far trees are drawn stays as it is** (the owner's answer): 650 m on `high`.

## The look of the ground

A stage of its own, after the trees (the owner's answer): an area says its colours and what kind of
ground lies there, paving included. Two cases lead it, both on the coast: the start of the coast run
should stand on asphalt, and the hills there should have more Mediterranean colours.

A sketch of the form, to be settled when the stage starts:

```ron
(
    drawn_from: "Our own choice of how a place should look.",
    areas: [
        (label: "the forecourt on the beach", ground: Asphalt, outline: [...]),
        (
            label: "the hills of the coast",
            colours: { "scrub": "8A8F5A", "grass": "A9A26B" },
            outline: [...],
        ),
    ],
)
```

(The colours are made up.)

- **A kind of ground is felt as well as seen**: asphalt grips and sounds as asphalt. So this stage,
  like the ground reshaped, changes what a car drives on, and has driving tests of its own.
- **A colour is seen only.** It is given by the kind of ground it tints, and the far view takes it
  too.
- **Which part a file lies in follows what it was drawn on**: a choice of ours in `ours/`, an
  outline read on the heights in `open/`, one drawn on the map in `osm/`.
- **Roads stay out**: an area gives no road its surface.

## The ground

The bricks hold the ground on nodes 2 m apart, and the far view draws it in cells of 64 m and of 256
m. A cliff is lost twice. Near, an upright face becomes a ramp some nodes wide. From far, a crag 130
m wide by the lidar is a smooth hill, some 40 m lower by eye in one picture from 1.6 km, and a
castle on it hangs in the air. Three records put it right, all in the part `open/`:

- **Heights in an outline** (`heights`): new heights for the brick's own nodes inside it, in whole
  centimetres. For ground the survey has wrong or the averaging onto 2 m has blurred. A case: the
  outbuilding in the yard beside Torre Selichente stands in the edge of a terrace, and the survey's
  ground has its roof in it, 22.1 m, so a bank rises over the last two metres of the lawn and covers
  part of the front. An outline before the front and beside the house, on the lawn's side, at 18.9 m
  puts it right; the terrace behind it, 21.9 m, stays.
- **A face** (`faces`): a line of stations, each with the cliff's crest and its toe: a place and a
  height for either. Between the two lines the ground is the face, drawn as rock; the nodes above
  the crest are held to the top and those beyond the toe to the foot. Where crest and toe are one
  place the face is upright, which a grid of heights cannot hold. The cliff under Arco's castle is a
  crag, by the survey on the branch `feat/landmark-model-arco` (26254475): on its south-east side
  the toe lies 3 to 34 m out from the crest and 19 to 125 m under it, on its east side 3 to 11 m out
  and 130 to 155 m under it, all but upright. It also has two tiers with a ledge between them, where
  one face is not enough: a cliff in tiers is a face for each. The bricks hold terrace walls as
  lines with a foot and a top today, which the game does not draw; whether a face and a terrace wall
  are one kind of record is settled when this stage starts (the owner's answer).
- **Ground kept from far** (`kept_from_far`; not built, as the bricks' own heights serve: "As built in stage 2"): a grid of heights at a spacing of its
  own (5 or 8 m, say), which the far view draws in the place of its own coarse cells. The heights
  are read in the lidar by a survey script, as the castle's sheet of rock is (`rock.json`, 5 m). The
  grid is held under the true ground, as that sheet is, so that from near the bricks' own ground
  covers it. The stage that brings it holds the parts' bases against it, so that no wall hangs from
  far. The grid's four corners are its outline; the place's file has none beside them.

  **Its file** (`<place>.far.json`): `drawn_from`; `cell_m`, about how far its nodes stand apart;
  `columns` and `rows`; `corners`, the four in latitude and longitude; `rows_from_the_south`, the
  heights above the sea, each row from the west. A node is found by its share of the way between
  the corners, so a grid that lies turned on the map needs no projection to read. `cut` says how a
  cell is made two triangles, from its south-west to its north-east corner: the one way there is.

What holds for them:

- **The default stays the baker's.** Steep rock found by its slope, everywhere, is planned for
  `m7-open` (the note on the two bakers: "to be built"). A face in an override is for the place
  where that is not enough.
- **Ground first.** Heights and faces are laid before the roads, so roads, the seats of houses,
  trees and placements follow the new ground.
- **Off the roads.** Within 8 m of a road's paving, as far as a road shapes the ground beside it, a
  record is not applied, and the log says so. How a road and a reshaped ground share a piece of it
  is left for later.
- **Bricks agree.** Each brick takes the records that reach it or the edge it reads of the one
  beside it, from the same file.
- **Drawn from.** Heights and faces read in a lidar are the survey's, and credited. Those drawn by
  us say on what.
- **Near ground is driven.** Heights and faces change what a car stands on, so their stage has
  driving tests of its own. What a car feels at a face (the grid's one steep cell, or a wall of its
  own) is that stage's to settle. Ground kept from far is drawn only: the car drives on the bricks
  round it (read in `world_store.rs`, not tried).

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
            kept_from_far: "arco-castle.far.json",
        ),
    ],
    faces: [
        (label: "the cliff under the keep and the palace", list: "arco-castle.cliff.tsv"),
    ],
)
```

- The places are the feet of the trial's `arco-castle.place.json`, turned from ETRS89 / UTM 32N into
  latitude and longitude with the standard series, and held by the castle's agent against a second
  formula: each within 2 cm of its foot.
- `heading_deg` is the compass bearing of the model's own north. The model is built on the grid of
  UTM 32N, whose north stands 1.36° east of true north there (worked out from the longitude, and
  again by the castle's agent). A check for the builder: the frame's own -z is not true north
  either. At Arco grid north lies 0.415° east of it (a test of the trial holds that figure), and a
  reader that takes -z for north turns the 76 m wall by 1.2 m at its end.
- `seat: Height(h)` is held to −500 to 9,000 m, what the earth has (my call).
- `seat: Ground` sets a part's zero on the game's ground at its place; the parts reach 2 m and more
  under it. The model on the branch `feat/landmark-model-arco` has every part's zero on the lidar's
  ground at its foot.
- **Solid**: each part has its solid shapes in the model.
- The trees' outline is the survey's box (320 by 310 m on the grid, so turned 1.36° on the map),
  less the two boxes over the first houses of the town, where the survey lists nothing on purpose.
  It lists nothing within 4 m of the cliff and on two roofs either: those tops go with nothing in
  their place. The join's clearance thins the list further: by the trial's own rule 262 of 1,600
  fell, most beside the terrace walls the cypress rows stand by. As built 1,486 stand and 116 fall. 28 of those
  that stand are on ground steeper than 60 degrees, where the game puts no tree but a listed one.
- `shown`: `Near` with the brick (the default), `Always` from far too.
- `ground` keeps the rock's shape from far, in the place of the sheet of rock the trial draws under
  the castle. It names the sheet and no outline: the sheet's corners are that (a box of 155 by
  285 m), so that one fact stands in one file. Its heights are the sheet's
  (`rock.json`, turned into latitude and longitude).
- `faces` names a list: for each station its trace, and the crest's and the toe's latitude,
  longitude and height. A survey script writes it from the lidar, as the trees' list is written. A
  first one is on the branch `feat/landmark-model-arco` (two traces, 34 stations, the upper tier
  alone); no reader takes it yet.
- The castle's sizes were read in a lidar, so the model and these files lie in `open/` with the
  survey's credit, though its merlons, openings and colours are by eye from photographs of ours (the
  owner's answer).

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
- **No number of the map** (the owner's answer). A selector is a place and a type.
- **No blanket rule.** Nothing goes because it stands inside an outline, so a house the map gains
  later stays.

### What of the branches moves where

From the trial `feat/arco-castle` (its tip 02938765, whose crate does not compile and is not taken),
by way of `feat/landmark-model-arco`, which has its model and surveys as files of the repository:

- **`models/landmarks/arco-castle/`** (build script, README, `rock.json`, `survey/`): the same
  folder, built by `models/build.sh`, with a `built.txt`. `rock.json` stays: the build reads the
  rock's sheet for the walls' bases and the skirts under them. The sheet itself is drawn no more.
- **The model** (five parts, 1,476 triangles, from far 312; the trial's sixth part, the rock, 3,534 triangles, is
  gone): `assets/overrides/open/models/arco-castle.glb`, with its solid shapes. Compiled into no
  program.
- **`arco-castle.place.json`**, the parts' feet: `assets/overrides/open/arco-castle.ron`, as above.
- **The trees' list** (1,602 trees: 92 cypresses, 931 olives, 579 round) and **the cliff's**:
  `assets/overrides/open/`, in latitude and longitude.
- **`arco-castle.replaces.json`**, lidar lines with distances that came from the map:
  `assets/overrides/osm/arco-castle.json`, drawn anew on the map's own outlines and lines. Its lidar
  lines go.
- **Its `ground` outline and `roofs`**, against houses made from the lidar's canopy: nothing. The
  join makes no house from the lidar there (no `houses_from_lidar` area), so there is nothing to
  take away. Not checked on bricks of format v12.
- **`crates/m7-app/src/landmarks.rs`** (1,392 lines at 3287e81d): goes. Reading: the game's readers
  of the override files. Taking away and trees: the join. Drawing: one view for every placement.
- **The part `rock`**: gone from the model. Its work is the ground's: the outline kept from far.

From `feat/slender-cypress` (pull request #172, closed), by way of pull request #175:

- **The new shape of kind 2 in `road_view::tree`**: `models/trees/cypress/build/001-build.py`. Its
  file moves from `assets/models/trees/`, where #175 has it, to
  `assets/overrides/ours/models/cypress.glb`.
- **Its two tests of the shape**: the model's contract (triangles, rings, faces outward).
- **Its picture and its paragraph in `docs/design.md`**: reused, with the change that draws the
  model.

### The coast's landmarks in this form

They follow Arco's castle in the same stage (the owner's answer). None is drawn or measured yet: the
lines say what each would be, not its figures. The places are the page's, the distances the owner's,
by the map.

- **The castle at Castel di Tusa**, 18 m from Piazza Castello. One placement, one part, solid. In
  `osm/`: a point, the building the map calls a castle there.
- **The restaurant on the Lampare, its canopy and tables**, 12 m from Via Cesare Battisti; the coast
  run starts on its forecourt. A placement with two parts, solid, and one key (`table`) at many
  places. In `osm/`: a point, if the model takes the place of the map's building.
- **Torre Selichente**, 42 m from the SS113. One placement, one part, solid. Nothing in `osm/`: the
  map has no building there.
- **Rocks, boats, parasols.** One key at many places, a list as the trees' is, with a heading for
  each line, which a tree does not have.

A model made by eye alone lies in `ours/`, and its placement with it; one whose sizes were read in a
survey lies in `open/` with that survey's credit.

## Licence groups

Settled by the owner's answer:

- **Which of the map's buildings and walls go**: the map's group (ODbL), in `overrides/osm/`.
- **Tree points, outlines, heights and faces read in a lidar**: the survey's (CC BY), credited, in
  `overrides/open/`.
- **A model whose sizes were read in a lidar** (Arco's castle): in `overrides/open/`, with the
  survey's credit, whatever else of it is by eye.
- **A model made by eye from our own photographs alone** (the cypress): our own work, in
  `overrides/ours/`.
- **Tree odds, the look we choose for the ground**: the code's, in `overrides/ours/`.
- **Starts, grounds of the game's own, challenges**: the code's, in `metadata/`, as today.

Every file holds one group, and lies in the part of its group. Position is the only link between the
parts: no file names an object of another. `overrides/LICENCE.txt` says which part is under which
terms and carries every credit, and `SCENE-LICENCE.md` names the fourth folder.

## What is said aloud

The game reads the files, so it is the game that says what is wrong with one: in its log as it runs,
and as a fault of `--check-bricks`, which reads every file of `overrides/` with the same readers.

- **An unknown field, no `drawn_from`, an outline that is not closed or crosses itself, a share that
  is no percent**: the file is left out, and named with its fault.
- **A key without a model, a node the model does not have, a model that cannot be read**: what it
  would place is left out, the map's thing it would replace stays.
- **A part that takes something away and has no solid shape**: the same.
- **A point of the map's part that no building holds, or two; a line with no wall along it**: a line
  in the log when the brick is joined, and in a test that walks a set (`cargo test -- --ignored`,
  with `M7_WORLD`).
- **Heights or a face within 8 m of a road's paving**: not applied there; a line in the log.
- **A file `files.txt` does not name, or one it names that is not there or is not the one**: a fault
  of the set's check.
- **A file that stops reading while the game runs**: what was read before stays; said once.

## The proof

`tools/made-up-area/` gets an `overrides/` of its own: a model (a plain tower, with its solid
shape), a placement that takes the place of one of its houses, a tree list, and an area with a
share. `tools/test-made-up-area.sh` copies it into the baked set and holds the join to
`expected.json`: the house gone, the tower placed and felt, the listed trees standing, the share
kept within its band, a thing on the line between its two bricks the same in both. The same set
without `overrides/` gives what it gives today. A test changes a file under a running world and
holds the bricks it reaches to the new text, and the others to their old pictures. The programs are
the same files before and after.

With their stages it gets an area that is asphalt, which a scripted car feels, a face across its
hillside, which it does not climb, and an outline kept from far.

## The ways considered

1. **The two rule files of the bakers, extended.** For: nothing new beside the bricks. Against:
   every change is a bake; 1,600 tree points and the placements would be in the bricks.
2. **Files in each licence folder (`open/overrides/`, `osm/overrides/`), written by commands of the
   two bakers' crates.** This note's first proposal. Against: the two bakers' crates are the most
   guarded code there is, and both would have to open for models and rule files.
3. **A third baker that cuts the sources into records by brick.** This note's second proposal. For:
   the game reads small objects, each brick its own. Against: a step between writing a file and
   seeing it, and a new guarded program, before anyone knows that loading needs it.
4. **The game reads the source files itself** (chosen; the owner's answer). For: a place is edited
   live; nothing stands between the file and the screen; no new program. Against: the game reads
   every place's files when a region opens, which grows with the number of places. That is measured
   from the first stage, and is what a baker would take away later.

## Stages

Each stage merges and can ship alone. Each ends with targeted checks; the full list runs once before
review. Each reports the triangles and the frame rate at Arco on `low`, and **the loading time of a
brick and the memory, with and without overrides** (the owner's answer).

1. **The cypress from a model file.** The model and its build (pull request #175). Then: its file in
   `assets/overrides/ours/models/`; `overrides/` known to the set's check, the fetcher, the packer
   and the publisher, with `files.txt`; the game reads the folder, draws the cypress from its model
   where the set has one, and reads it again when it changes; `--overrides DIR`. Can start before
   the owner's coming fixes.
2. **Placed landmarks, solid.** Main merged first: the owner's fixes to the join, `road_view.rs` and
   the fetcher. Arco's castle: its parts on their places, their solid shapes, what of the map they
   take the place of, the parts shown from far and the rock's ground kept sharp there (drawn only).
   Then the coast's three: the castle at Castel di Tusa, the restaurant on the Lampare, Torre
   Selichente.
3. **Trees by area.** Odds by area; listed trees through the join's clearance; the castle rock's
   list. The made-up area has both.
4. **The look of the ground.** Colours and kinds of ground by area, paving included; the coast run's
   start on asphalt, the coast's hills in their colours.
5. **The look of rock faces**, since 31 December 2026 ([its note](2026-12-31-rock-faces-design.md)): beds, ledges and tones
   on steep ground, drawn only. What the stage was before is left for the place that needs it:
   **the ground reshaped.** Heights in an outline and faces, laid before the roads, drawn and
   driven; the cliff under Arco's castle; the lawn before the yard's outbuilding at Torre
   Selichente; driving tests on the made-up hillside.

Left for later, in this form: the other kinds of trees, named mixes, building looks, what a road is
like along a stretch, a baker that packs the files, and the browser, which downloads no brick yet.

## The page's four questions

1. **What may a rule change?** Add, take away, change a default's odds, give the ground its look,
   reshape the ground off the roads. Roads and junctions are not in this plan. No other value of a
   brick, and not how a kind is drawn in one place.
2. **Where do placed models live?** In `overrides/`, once per set: `ours/models/` for work of our
   own, `open/models/` for a model measured on a survey.
3. **Which shape does the car hit?** A plain one in the same `.glb`, in nodes named `solid_<part>`, or
   `solid_<part>_<n>` from 1 where a part has several,
   from the first landmark on.
4. **How does a model say its lighter version?** `m7_lighter` on the node, naming another node of
   the file.

## Still open

Calls of this note that the owner has not seen, each marked "my call" above:

- **`files.txt`**, a list of each part's files with their checksums, so that a set can be read over
  an address.
- **`--overrides DIR`**, to drive the repository's own files and edit them live.
- **A solid shape as an upright prism**, taken as a building's outline is.
- **How the far view draws one outline finer than its cells**, for the ground kept from far: not
  read in the code yet.

For their stages: the form of the ground's look; whether a face and a terrace wall are one record, a
cliff in tiers, and what a car feels at a face.

## Not checked

- What the join draws on the castle rock today: no picture was made.
- The heading in the game.
- The castle's and the trial's counts and measures are their agent's and its reviews', not taken
  again here, but for the model's triangles, the trees' count and the lines of `landmarks.rs`.
- How much of the castle rock is wood on the map beyond the parts' feet.
- The coast's distances are the owner's.
- The loading time, the memory and the frame rate of anything here.
- How the ground's mesh takes a break along a line, how the far view could draw one outline finer
  than its cells, and how a brick already drawn is joined again for a changed file: none was read.

## Non-goals

A bake for a changed place; a baker for the overrides before the measures ask for one; a model or a
rule compiled into a program; images in a model; an editor in the game; the existing rule files
moved; a change to `metadata/`.
