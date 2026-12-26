# Two bakers, two folders, joined by the game

Design note, 26 December 2026.

## The rule

**Every file a tool of ours writes holds sources of one licence group.** `osm/` holds the map alone. `open/`
holds open data under CC BY and like terms, and our own drawings, alone. This is the condition of every step below, for
trial output and for tools that only rewrite files too. Shapes come from the map alone and heights from the
lidar alone. A file that holds both is read by no tool that writes.

**Goal.** Under that rule, scene bricks load quickly and download small. The bakers do the heavy work; the
game reads heights and adds layers.

```
LiDAR ----------\
                 >--> CC Baker ----> open/ (CC)  --\
User Overrides -/                                   >--> V11 Bricks --> Scene Packager --> ScenePacks
OSM ----------------> ODbL Baker --> osm/ (ODbL) --/         \                                  /
                                                              \--> Scene Loader (the game) <---/
```

- The **ODbL Baker** (`m7-osm`) has one input, OpenStreetMap.
- The **CC Baker** (`m7-open`) takes the lidar and the **User Overrides**: what we measured or drew ourselves.
  Where an override moves or replaces something of the map, the game applies it at the join, by place.
- **No arrow joins the bakers, and none leads from the bricks back into one.** The two folders first meet in
  the game. The packager copies bricks folder by folder and merges nothing.
- **Both bakers take the bricks to bake as an argument**, and a brick is the same bytes whatever else is in the job.

## How the folders are made and joined

- **Sources whose terms fit are mixed by the baker**; a folder of its own is for terms that do not fit.
- **What needs both sides is made in the game**, in memory: the join writes no file.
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

The ODbL Baker also finishes what the map alone decides, and writes it seen from above:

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
- **Where regions meet they are one ground**: node by node the region named first has the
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

**Limit: regions that lie close together.** The baker reads regions that lie within 0.1° of each other as one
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

1. **Crates that cannot meet.** `m7-cells` holds what has no source: cells, frames, the object container. Each
   folder has a format crate of its own (`m7-osm-format`, `m7-open-format`) with its types, writer and reader. A baker
   depends on its own format; the game depends on the formats and on no baker. A folder's writer takes only its own
   kinds of object, so a wrong mix does not compile. A test reads what every crate is built from, in `Cargo.lock`,
   and every line behind the walls that opens a file
   (`crates/m7-cells/tests/walls.rs`).
2. **An input folder for each baker, and one door to it** (`m7-inputs`). The folder has a list of its files:
   checksum, size, source, licence, origin. The baker stops, naming every fault, on a file that is not on the
   list, a source that is not its own, a content that is not its source's (an extract of the map, a brick, a scene file or a
   photo is known by its bytes, whatever its name), a link, or a missing file.
3. **A list read by a person.** The list is held to the reviewed one in the repository (`packaging/inputs/`), which the program
   carries, in its order. A new input is a change to that file, seen in review. A test holds each file of
   `open/` to the record made when it was fetched from its publisher (`tools/data-manifest.txt`).
4. **Tests both ways**, by handing each baker the other side's files under every name and line; and a bake
   with everything but the baker's own folder shut to it, which gives the same bytes (`scripts/bake-shut-in.sh`).
5. **In the text.** The licence of each folder names its own sources and no other; tests read both.

What no program can see is where a value typed or drawn by a person was read from. So each drawing of ours
comes with what it was drawn on, and one drawn on the map, on a photo or over the mixed bricks stays out of `open/`.

## Steps

Each step writes only what its row says.

| | Step | Written, by whom, from what | How it is tested that nothing else went in |
|---|---|---|---|
| 1 | **Formats, bakers and inputs apart** | `osm/`: the map as it is, ODbL Baker, OpenStreetMap. `open/`: heights, tops, flat surfaces, far ground, CC Baker, two lidars and the coarse model | the five points above |
| 2 | **Shapes seen from above, stored small** | `osm/`: smoothed roads with widths from tags and class, junctions, paint, houses, walls, land cover, places; ODbL Baker, OpenStreetMap | the same; and every number of a shape follows from the map file alone: the bake with the other folder shut |
| 3 | **The rest of the ground** | `open/`: small holes closed, what stands on the ground, thinned trees, terrace walls, steep rock, User Overrides; CC Baker, the same sources and our own drawings | the same; and each drawing's origin on the list |
| 4 | **The game's join** | nothing is written. The game reads the two folders as two inputs; the reader of the mixed bricks goes in the same change | the join has two readers for arguments and no writer; the packager's files are byte for byte the bakers' |
| 5 | **Road and junction triangles in plan** | `osm/`, ODbL Baker, OpenStreetMap | as step 2 |
| 6 | **Ground triangles** | `open/`, CC Baker, its own sources | as step 3 |

**The smallest change that can merge is steps 1 to 4 together.** The game draws and drives a brick only when it has
its shapes and its heights, and until step 4 it gets them from the mixed bricks. Steps 5 and 6
each merge alone: they make loading quicker and change nothing a player sees.

Step 4 is accepted on pictures from the same spots before and after. It is no heavier and no slower than today:

| Heaviest brick, one thread | Download | Loading |
|---|---|---|
| today | 12.5 MB | 16.0 s |
| after step 4 (estimate from measured parts) | 3.0 MB | 15.9 s |
| after step 5 (estimate) | 3.9 MB | 4.8 s |
| after step 6 (estimate) | 3.9 MB | about 3 s |

## Non-goals

Joined files on a server; one file format for both folders' contents; pictures finished by a baker.
