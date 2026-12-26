# Each source in its own folder, joined by the game

Design note, 25 December 2026.

**Goal.** Every folder of scene bricks is one source family, compiled. The game reads the
folders side by side and joins them on the player's machine, and keeps the result there.
Every published file has one source family and one licence.

```
 map files ────▶ osm/ ────┐
 elevation ────▶ open/ ───┤   on the player's machine
 town map ─────▶ houses/ ─┼──▶ join(brick) ──▶ kept on disk ──▶ picture, physics, placement
 our own set ──▶ ours/ ───┘
```

## The folders

| Folder | Holds | Made by a pass that reads |
|---|---|---|
| `osm/` | the map: every way, area and point with its tags, whole in every brick it touches; the globe's map layer | the map's files |
| `open/` | the ground as measured, at 2, 16 and 60 m; the highest points of what stands on it; the globe's ground layer | elevation files |
| `houses/` | whole houses by place: outline, use, ground and eaves level, where each came from | an open technical map's outlines, and elevation files |
| `ours/` | our own places, drawn on a photo or on the lidar, by location | our rules folder |

- Position is the only link between folders. A file names objects of its own folder only.
- Each folder has its own licence text, lists and index, and can be replaced alone.
- **Roads are one seam.** Roads, water, walls and areas have one form (`m7_cells::features`):
  lines and points with tags, whole in every brick they touch. The map's folder is written in
  it. Another source of roads writes the same form into a folder with its own licence, and
  the reader is the same.
- A height comes out of `open/`, a street out of `osm/`; a street's height is the game's.

## The map's folder

Each brick (S2 level 11) keeps the map as the map has it:

- **Everything that touches the brick**, with all of its tags and its number: lines that
  cross it, areas that cover it, points in it. Which streets are driven follows from our
  town outlines, so the game chooses them, and `osm/` has them all.
- **Whole elements.** A brick is read alone. Bricks go together by keeping each element once,
  and of two extracts that hold the same element the one named first has the word (today's
  regions share none). Of a relation its ways are kept; a lake that is in the wider water file
  too is there once for each file.
- **The map's own positions**, whole numbers of 1e-7 degree. They read back to the last bit,
  on every machine, and need no frame.
- **The bricks are those the map's files touch.** The ground has no say in which.

Smoothed road lines and junctions' paving are worked out in the join: a road line is a chain
of driven streets, and paving needs widths, which come from tags, our measurements or a
default, in that order.

## The ground's folder

A brick of `open/` keeps what the elevation files say and nothing worked out with the map:

- **Heights on the 2 m nodes of the brick's frame**, whole centimetres, where the terrain
  model has a value for the node. A node is in a brick when it or a node beside it lies in the cell, so the
  ground can be read anywhere in the cell from that brick alone.
- **Where data folders meet they are one ground**: node by node the folder named first has the
  word, for the ground and for what stands on it.
- **No data stays no data.** The national lidar has a grid of 2 m of its own, slightly turned against the
  frame's, so here and there a single line of nodes gets no value; the join closes it as any hole.
  Which hole is sea takes the coastline, so the join fills holes. Round
  each one stand the coarse model's own posts, on whole arc seconds.
- **The tops of what stands on the ground**: position, height, low growth or not. A roof is a top
  too; the join leaves out those on a house, a road or a deck.
- **The flat surfaces over the ground**: the surface model's height at each node that stands
  1.5 m or more over the ground and lies flat with its neighbours (within 0.15 m of one plane).
  Decks are there, and with them the flat and evenly pitched roofs, which the lidar alone
  cannot tell from a deck. Trees and all else that is not flat are left out.
- **The ground from far**: every eighth node for a brick, and for a level-9 cell the coarse
  model's posts, two by two.
- **The names of its sources**, as the folder's licence lists them with their terms.

These take the map and are the join's: the ground carved for roads and under short railway decks,
the sea's and the lakes' beds, a lake's level, and which part of the ground is near a road.

## Houses

The format fits either choice of source; the folder is written once the source is chosen.
A brick holds each house that touches it, whole:

| Field | Form |
|---|---|
| number | the source's own, or one made from the position |
| outline | rings of positions in 1e-7 degree, the first the outer one |
| use | one byte, from a table in the brick |
| ground and eaves | centimetres, each with where it came from: the outline's source, the lidar, or none |
| roof | kept flat or not |
| source of the outline | a name of the folder's licence |

- Heights are read from the lidar when the folder is made, and a roof's shape is made from them there.
- Basements and parts lower than 2 m are left out.
- **If the outlines come from an open town map**, `houses/` has them all and the join leaves the map's
  outlines unread there. **If they come from the map**, the outline stays in `osm/`, `houses/`
  is not made, and the join takes heights from the tops of `open/` or by a rule.

## Our own set

`ours/` holds what our rules add: the things whose one source is ours. The rules' reader sets that
source; this folder's writer takes it from there and opens nothing else. A thing with a mapped outline is
in `osm/` already, and our rule finds it by a point.

- **Checked against the map** (`m7_osm::copies`): each point of ours is compared with every point of
  the map's extract, and one within 0.1 m fails the check. A coordinate written to a decimetre
  lies within 0.07 m of its origin. A line moved sideways passes, so the note of each drawn
  shape names the picture it was drawn on.
- **Terms of a folder are one family.** Measurements read on a photo get a folder of their own
  with the photo's terms. The colour of the ground on a plain 4 m grid can stand there. Road widths
  measured at stations of the map's road lines are a mix, so they are measured again on
  places the photo alone gives, or taken from a rule.

## What holds the rule

1. **By construction.** `m7-osm` writes `osm/` and depends on `m7-cells` (cells, frames,
   object files) and a JSON reader. It has no reader for a height file, and one line of it opens files, by the
   map's three names.
2. **From outside.** A test makes the folder from the map's files alone and compares it, byte
   for byte, with the one made beside every other source. `m7-open` has the same test, the same two
   dependencies and an inflater, and each other folder gets them as its writer comes.
3. **In the text.** The licence of `osm/` names the map and no other source; a test reads it.

## The join

The second half of the baker, in a crate the game runs: road widths → road heights →
structures and railway → retaining walls → junction heights → carving → foot and floor of
houses, walls, trees and signs → parked cars.

- **Kept by what it was made from:** the checksums of its files and the rules' version. It is
  made again when one of them changes.
- **The same bytes on every machine.** Sums, products, quotients and square roots are the same
  everywhere; sine, exponential and the like go to one pinned library (`libm`). Heights are
  whole centimetres. No result depends on the order threads finish in.
- **First for a region, then for a brick.** The steps move as they are and run for a region,
  and the result equals today's bricks. Then each rule that reads far is made local:

| Rule | Made local by |
|---|---|
| Road height between two ties | each tie fades out within a fixed distance |
| Grade limit on lanes and the main road | a cap on how far it carries |
| Ties at junctions | the junction's height from the ground round it |
| Railway height | fixed points along the line, each from its own ground |
| Bridges, tunnels, decks | both ends belong to the brick that holds the middle |
| Lake level | a value measured by place on the ground of `open/`, the same in every brick of the lake |
| Wall runs | cut at fixed stations |
| Terrace walls | found on the lidar alone, in `open/` |

**A deck's height** is read from the flat surfaces of `open/` under the map's line, and between two
of them it is a straight line. Railway bridges are too narrow to show as flat nodes; what they use
is settled before the join.

Times to meet on the development machine (M5 Pro): 11 s for a brick, which is 200 km/h across
bricks of about 4 km with room to spare, and 1 s for the ground round the car after a jump.

## Stages

Each ends with its own tests and something to show; the full list of checks runs once, after
the last.

1. **The map's own folder**: `m7-cells`, `m7-osm`, the test from outside.
2. **The other folders**: `open/` first, then `ours/` on the rules' reader, then `houses/` when its
   source is chosen; each with its test from outside.
3. **The join for a region**: the steps moved as they are, equal to today's bricks.
4. **The rules made local**, one at a time, with pictures before and after; then a brick joins
   alone.
5. **The game's side**: the join on a worker, the neighbours a brick asks for, the result kept
   on disk, the globe's two layers.
6. **One bake of every place from one commit**, with pictures and frame rates.

The format is v12.

## Non-goals

A height grid of all that stands on the ground; joined files on a server; one file format
for all folders' contents.
