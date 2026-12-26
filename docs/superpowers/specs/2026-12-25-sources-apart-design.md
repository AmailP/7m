# Two bakers, two folders, joined by the game

Design note, 26 December 2026.

**Goal.** Scene bricks load quickly, download small, and keep the map's data and the open data in files of
their own. The bakers do the heavy work; the game reads heights and adds layers.

```
 the map ───────────────────▶ map baker ────▶ osm/  shapes seen from above ──┐
                                                                             ├─▶ game: heights
 lidar, our own drawings ───▶ ground baker ─▶ open/ heights ─────────────────┘   under shapes
```

## The rules

- **Two folders, by licence.** `osm/` is made from the map alone. `open/` is made from everything under terms
  that fit together: elevation files, our own measurements and drawings. Sources whose terms fit are
  mixed by the baker; a folder of its own is for terms that do not fit.
- **Neither baker reads the other's sources**, and what needs both is made in the game.
- **The baker finishes what one side can decide.** The game searches for nothing, smooths no surface and cuts no road into
  triangles.
- **The game's join is min, max, +, − and a factor**, on layers that share the brick's own ground grid: same
  origin, spacing and border, whole centimetres, one value for "none".
- **A layer that is quick to work out from another is worked out**, and one that is slow to work out and small is shipped.
- **Position is the only link between the folders.** A file names objects of its own folder only.
- **Roads are one seam.** Another source of roads writes the same form into the folder of its licence, and
  the reader is the same.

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

The map baker also finishes what the map alone decides, and writes it seen from above:

| Finished shape | Form |
|---|---|
| road lines, smoothed, with their widths | a point about every metre; widths from tags, or a rule by the road's class |
| junctions | the paving's edge, islands, kerbs |
| paint, arrows, paving stones | lines and areas in plan |
| houses | outline, roof kind, colour, storeys where tagged |
| walls | line, thickness, kind |
| woods, fields, water, beach | areas |
| roads, junctions and paint as triangles | corners in plan, added to the shapes above by its own stage |

A shape has no height in this folder: the game gives it one.

## The ground's folder

A brick of `open/` keeps what the elevation files say and nothing worked out with the map:

- **Heights on the 2 m nodes of the brick's frame**, whole centimetres, where the terrain
  model has a value for the node. A node is in a brick when it or a node beside it lies in the cell, so the
  ground can be read anywhere in the cell from that brick alone.
- **Where data folders meet they are one ground**: node by node the folder named first has the
  word, for the ground and for what stands on it.
- **Small holes are closed by the baker** from the ground round them: those under roads and houses, and the single
  lines of nodes the national lidar's own slightly turned grid leaves empty.
- **A wide hole stays marked.** The coarse model's own posts stand round it, on whole arc seconds; the game
  makes it sea where the map has sea, and ground from the posts elsewhere.
- **What stands on the ground**: at each 2 m node where the surface model is 2.5 m or more over the
  terrain model, by how much, in steps of 25 cm. A house's height is read from it under the map's outline.
- **Trees**: the highest points, thinned by a fixed rule by place to about what is drawn.
- **Terrace walls**: line, foot and top, from the steps of the lidar's ground.
- **Steep rock**, from the slope.
- **The ground from far**: every eighth node for a brick, and for a level-9 cell the coarse
  model's posts, two by two.
- **The names of its sources**, as the folder's licence lists them with their terms.

Our own measurements and drawings, and any house source with compatible terms, are
mixed into the same files, and the folder's licence names every source.

**Limit: regions that lie close together.** The baker reads folders that lie within 0.1° of each other as one
grid, the box round all of them. Two regions of 30 km that touch at a corner take about 20 GB of memory
(an estimate). Such regions are read in smaller windows.

## The join

On the player's machine, for one brick. The times are measured on the coast road's heaviest brick (a town with
2,706 houses), one thread of the development machine.

| What the game does | With | Time |
|---|---|---|
| Unpack and read `open/` | | 16 ms |
| Road height: the ground under its line, a mean over 10 m each way, taken twice | +, factor | 0.4 ms |
| All roads drawn into two layers: a weight (1 on the road, 0 eight metres beyond) and the road's height | max | 12 ms |
| Finished ground = ground + weight × (road − ground) | −, ×, + | 0.4 ms |
| Junction paving, on 1 m: sum of weight × height, over the sum of weight | +, factor | 10 ms |
| Foot and ridge of the houses | max | 7 ms |
| Trees off roads and houses | mask | 0.6 ms |

- **Decks and tunnels** are straight lines between their two ends, and the ends are read from the ground.
- **A retaining wall** reads the ground on both of its sides.
- **The railway's height** is a mean over a longer stretch of its line.
- **A height we set by hand** is a height by place, in `open/`.
- **Heights of bricks that meet are equal**, because each is read from the same nodes by the same sums.

## What holds the rule

1. **By construction.** `m7-osm` writes `osm/` and depends on `m7-cells` (cells, frames, object files) and a
   JSON reader. It has no reader for a height file, and one line of it opens files, by the map's three names.
2. **From outside.** A test makes the folder from the map's files alone and compares it, byte for byte, with
   the one made beside every other source. `m7-open` has the same test, the same two dependencies and an
   inflater.
3. **In the text.** The licence of `osm/` names the map and no other source; a test reads it. The licence of
   `open/` names every source mixed in it.

## Stages

Each merges and can ship alone, takes the old form's place in the same change, and is no heavier and no
slower than what players have today. Figures are for the heaviest brick; those after the first row are estimates from measured
parts, times on one thread.

| | Stage | Download | Loading | What a player notices | Bricks |
|---|---|---|---|---|---|
| | today | 12.5 MB | 16.0 s | | |
| 1 | **Bricks stored small** | 4.3 MB | 15.9 s | a quicker download | rewritten |
| 2 | **Ground, roads, junctions, bridges and railway joined by the game** | 3.0 MB | 15.9 s | road heights a few centimetres apart | new bake |
| 3 | **Houses, walls and trees joined by the game** | 3.3 MB | 15.9 s | some roofs and trees differ | new bake |
| 4 | **Land cover and widths from the map and the lidar: the folders are apart** | 3.0 MB | 15.9 s | some widths and field colours differ | new bake |
| 5 | **Road and junction triangles made by the map baker** | 3.9 MB | 4.8 s | towns appear about three times sooner | `osm/` baked |
| 6 | **Ground triangles made by the ground baker** | 3.9 MB | about 3 s | open country appears sooner | `open/` baked |

- The map baker's shapes are written so that stage 5 adds to them.
- Stages 2, 3 and 4 are accepted on pictures from the same spots before and after.
- The full list of checks runs once for each stage, at its end.

### Stage 1: bricks stored small

- Roads, paving, houses, walls, trees, small roads, rails, paint and islands are whole numbers in columns, each
  number written as its change from the one before.
- Shapes and heights are sections of their own, so a later stage takes the heights out and leaves the rest.
- Paving keeps every value it has today. All else lies within half a step of today's: 1 mm for roads and
  rails, 0.1 mm for a road's height, 1 cm for houses, walls, trees and paint.
- The published bricks are rewritten; every other file of a set stays byte for byte.
- The folder of this form is `v12`.

## Non-goals

Joined files on a server; one file format for both folders' contents; pictures finished by a baker.
