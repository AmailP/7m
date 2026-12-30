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
LiDAR -----------------\
                        >--> CC Baker ----> open/ (CC)  --\
Overrides of the lidar-/                                   >--> V11 Bricks --> Scene Packager --> ScenePacks
Overrides of the map --\                                  /         \                                  /
                        >--> ODbL Baker --> osm/ (ODbL) -/           \--> Scene Loader (the game) <---/
OSM -------------------/
```

- The **ODbL Baker** (`m7-osm`) has one input, OpenStreetMap.
- The **CC Baker** (`m7-open`) takes the lidar and the other open data.
- **User Overrides**, what we measured or drew ourselves, are rules in data files that can override any source. One that
  overrides the map is written in a map-compatible format and is an input of the ODbL Baker; one that overrides the lidar or
  other open data is an input of the CC Baker. Each baker so keeps its one licence group.
- **No arrow joins the bakers, and none leads from the bricks back into one.** The two folders first meet in
  the game. The packager copies bricks folder by folder and merges nothing.
- **Both bakers take the bricks to bake as an argument**, and a brick is the same bytes whatever else is in the job.

## What the formats follow

In this order:

1. **Split by licence group.** This one never bends.
2. **Small and simple.** One place for each fact, nothing stored that a rule can give, no triangles.
3. **Quick to decode.** Where small and quick pull apart, small has the word.

## How the folders are made and joined

- **Sources whose terms fit are mixed by the baker**; a folder of its own is for terms that do not fit.
- **What needs both sides is made in the game**, in memory: the join writes no file.
- **The baker keeps what the source says and the game applies the rules.** A road's width where the map gives
  none, the edge of a junction, a painted line: worked out in the join, so a changed rule bakes nothing again.
- **The game's join is min, max, +, − and a factor**, on layers that share the brick's own ground grid: same
  origin, spacing and border, whole centimetres, one value for "none".
- **A layer that can be worked out from another is worked out.** The ground's own search (tops, terrace walls, flat
  surfaces, small holes) is done by the baker, since it needs the lidar's full detail.
- **A name is only shown.** Nothing is joined or drawn otherwise because of what a place or a road is called.
- **Position is the only link between the folders.** A file names objects of its own folder only.
- **Roads are one seam.** Another source of roads writes the same form into the folder of its licence, and
  the reader is the same.

## Everything is stored once

In both folders, by one rule (`crates/m7-cells/src/cut.rs`):

- **A point belongs to the brick whose cell holds it**: a height, a tree, a lamp.
- **A small shape belongs whole to the brick whose cell holds the middle of the box round it**: a house, a car park, a
  paved square.
- **What is long or wide is cut at the cell's sides**: roads, paths, walls, railways, the coast, land, water, terrace walls.
  Each part is in the brick it lies in. Two parts that meet have the point of the cut in common, to the
  centimetre, and say that it is a cut.
- **Near an edge the game reads its neighbours' files.** `osm/` is read with `osm/`, `open/` with `open/`; the two meet
  in the join alone. There the parts of a line are one line again and the point of the cut is gone, so a joined
  brick is the same as if nothing had been cut, in whatever order the files come.
- **A bridge or a tunnel is followed** from brick to brick until its end is there, and its ends are read from the ground they
  stand on. Where its road ends there, what leads up to it is read on the roads that go on from that point: 90 m, over
  as many roads as that takes.

The far view follows the same rule with its larger cells.

**Limit: two level-5 cells.** Bricks of different level-5 cells (some 300 km wide) have frames of their own, so their nodes
and cuts have different numbers, and their junction squares do not line up. A road that goes on more than
20 km past the line has a number and a count of its own on each side, and a house within decimetres of it may be in both
bricks or in neither. A cell that a shape only crosses between two of its points, or covers whole, has no bricks. How the game reads over such a line is open; no road or house of today lies on one.

## The map's folder

Each brick (S2 level 11) holds what the map says there, seen from above, and nothing else:

| What | Form |
|---|---|
| Public roads and streets | the map's own points, whole centimetres; the stretches along them, each with its way's number, kind and tags |
| Tracks, private ways, footpaths, steps, cycleways | a line with its kind and tags |
| Houses, barriers | an outline or a line with its kind and tags |
| Land, water | rings, the larger first |
| Railways, streams, the coast, piers, cliffs, rows of trees | a line with its kind and tags |
| Stop, give way, crossing, lamps, signs, gates, trees, masts | a point with its kind and tags |
| Towns, villages, hamlets | a name at a point |

- **A tag is a key and a whole number**, a text a number in the brick's list of texts. Values that look and drive alike
  are one (`crates/m7-osm-format/src/says.rs` lists them).
- **What the map does not say is not stored**: no value for "unknown", no width by class, no junction, no lane line, no
  bar worked out by a rule. A traffic island or a line the map itself draws is stored.
- **A road is one through its pieces.** It has a number and counts its points from its own start, so two bricks lay it out
  alike. Two things are the baker's: which ways are public roads, and which go on as one road. Changing those bakes
  the bricks again; changing any default does not.
- **Everything is stored once** (above).

A shape has no height in this folder: the game gives it one.

## The ground's folder

A brick of `open/` keeps what the elevation files say and nothing worked out with the map:

- **Heights on the 2 m nodes of the brick's frame**, whole centimetres, where the terrain
  model has a value for the node. A node is in the one brick whose cell holds it.
- **Where regions meet they are one ground**: node by node the region named first has the
  word, for the ground and for what stands on it.
- **Small holes are closed by the baker** from the ground round them: those under roads and houses, and the single
  lines of nodes the national lidar's own slightly turned grid leaves empty.
- **A wide hole stays marked.** The coarse model's own posts round it are stored, on whole arc seconds, each in the
  brick that holds it; the game
  makes it sea where the map has sea, and ground from the posts elsewhere.
- **What stands on the ground**: at each 2 m node where the surface model is 2.5 m or more over the
  terrain model, by how much, in steps of 25 cm. A house's height is read from it under the map's outline.
- **Trees**: the highest points, thinned by a fixed rule by place to about what is drawn.
- **Houses, where an open technical map draws them**: the outline as published and the middle of what stands in it. The baker leaves out an
  outline in which nothing stands and knows nothing of the map; whose houses a place has is the game's choice, in memory.
- **Terrace walls**: line, foot and top, from the steps of the lidar's ground. The game draws no wall for them; the ground has their shape.
- **Steep rock**, from the slope (to be built, as are the overrides).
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

### Junctions

The join lays the roads out from the map: a smooth line, a point about every metre, widths from the tags or by the road's
class, pavements where houses leave room. Where houses stand nearer than half its width, the line moves over to the middle
of what they leave, 1.5 m at most; a motorway's stays. A street does so within a few metres. A road between towns begins
12 m earlier and ends 12 m later, in arcs of 96 m: the least radius at 50 km/h on a level road, with the side friction of 0.205
that the Italian design rules (D.M. 6792 of 2001, 5.2.4) give for towns. Within 24 m of its end it goes back to the junction's
place. So a road stays narrow where houses stand close on both sides or change sides within a few metres, and by a
junction. Houses over a tunnel do not count. Whether two roads meet is read from the map's lines, before any move: a lane the
map ends short of a road stays apart from it, and one that ends on it comes to its height and reaches its paving wherever the
road has moved. From those it makes the junctions:

- **The zone** is where a junction's surface takes the roads' place: a rectangle round each meeting as far as its roads
  lie beside each other, and round each paved square a road runs into. Rectangles are never merged, so no chain grows.
- **It is made in squares of 32 m** of the frame's own net. A square follows from the roads near it and from
  nothing else. Eight of them make one of the 256 m chunks the ground is built in, so none lies across two chunks.
  The squares are the game's: neither folder stores anything of them.
- **A square has one owner: the brick whose cell holds its middle.** That brick makes it, once, with its islands and its
  paint, also the part past the cell's edge. Every brick it reaches into has that same piece, in picture and physics.
  Where no such brick is in the set, the first one at the square's corners is the owner.
- **The road stops where the zone begins**, in every brick, and the junction's surface leads over into it within 6 m.

**Near an edge the game reads the neighbours' files**, a few milliseconds for a map and some 75 ms for a ground,
without building those bricks. Of a neighbour's ground it keeps the 64 m along its sides.

**A junction is never missing.** A brick asks for the pieces its neighbours own before it is shown. If the
neighbour is being joined too, the brick waits for that one's own pieces, so its roads are worked out once. If it is
not loaded, its shared pieces alone are made from its files and kept.
So the result follows from the files, not from the order in which bricks load.

### Heights

- **Decks and tunnels** are straight lines between their two ends, and the ends are read from the ground. A tunnel that begins
  at a bridge's end on its road begins at the height of the deck; tunnels of two roads that meet in the hill run as one, straight
  from the first mouth to the last. A tunnel's lining stands about 1 m from its widest paving, and the strip beside the
  paving reaches it.
- **Crests and dips** are eased to a radius of 25 m or more.
- **A road under a railway bridge** is lowered where the bridge would leave it too little height, and the railway on a bridge lies at the
  level of its banks.
- **The railway's height** is a mean over a longer stretch of its line.
- **Heights of bricks that meet are equal**, because each is read from the same nodes by the same sums. Of 31 pairs three differ, at one place each, by 3, 4 and 19 cm; nine large houses over a line have their floor or eaves from one side's ground.
  Limits of grade and level turns depend on more of a road than one brick knows: over the last 30 m before the
  line between two bricks they fade out.

### What the join works out from both

Each of these needs the map's lines and the ground's heights, so it is made in the game and neither folder stores it.

| What | From the map | From the ground |
|---|---|---|
| A road's tilt (`roads.rs`) | the road's line and width, and how it bends | the slope of the ground across the paving, 7 % at most, where that ground is even (the line lies on the road's strip); elsewhere the tilt comes from the bend, and streets are level |
| A road's grade (`roads.rs`) | its class: 7 % at most on motorways, 10 % on slip roads, 12 % on trunk and primary roads, 20 % on secondary and tertiary, 35 % on streets and lanes (between the design rules of DM 6792/2001 and what the lidar shows of built roads: estimates) | the ground under it; where that is steeper, as at the edge of the lidar, the road climbs at its limit |
| A road at a tight bend (`roads.rs`, `terrain.rs`) | where the bend is tighter than its own paving | the road is level across the turn, so its inner edge meets itself; a point there belongs to the nearer leg |
| Roads that meet (`roads.rs`) | whose paving overlaps, and which road is the larger | the smaller road takes the larger one's height and slope as far as their paving is one, and comes back to its own ground over 20 to 45 m; where it meets two so close that the paving of the one ends as that of the next begins, it has the height of each where its line is nearest to it and climbs between the two, at 35 % at most whatever its class (more only where the two are too close for their heights). Its tilt is not evened there: the edge of the paving can still jump where the middle does not, by 0.34 m at most in the bricks of December 2026 |
| Roads that end at one place, bridges, tunnels (`roads.rs`) | which ends share a point, and what lies on or under what | one height for all that end there; a road up to a bridge takes the height of its deck, and so does a tunnel that begins at a bridge's end, where the lidar shows the deck |
| A road's bank (`terrain.rs`) | every road's paving | it ends at another road's edge; where the two stand apart in height, a step in the verge |
| Retaining walls (`held.rs`) | the road's edge; other roads, the railway, houses | the ground beside it stands 1.5 m or more over the road, or falls away as much, and a bank of 1 in 1 from the road's edge does not hold it (the ground is 1.5 m past the bank within 6 m of the edge) or would run onto another road, the railway or a house; outside a town a wall below a road is for the last case alone. On the lidar's ground alone: the coarse model's, known every 30 m, shows no wall |
| The map's walls (`held.rs`, `stands`) | the wall's own line, within 6 m of a road's edge | those that hold a road up or the ground over it: 1.5 m or more between the road and the ground behind, and across the wall (read 1.5 m each side of it, over the 2 m nodes that make a slope of an upright face), along the road within 45 degrees, whole or 8 m long; none is added beside one. The ground between road and wall is level with the road, and past the wall's ends it runs out to the hill as a bank. On the coarse model's ground the retaining walls, by their name, fitted to the road: at its edge where it holds the road up or the map's line is nearer, holding the hill read 15 m out, 1 to 7 m of it. The bricks keep every wall of the map |
| Where walls, parapets and rails stop (`clear.rs`) | the paving of every road, junction and car park, the edges of paved squares | the paving's own height, so a bridge over a road keeps its walls |
| What stands in the lidar and the map does not have (`things.rs`) | the town's land, the houses, the roads | trees at its tops, as elsewhere, and on what stands flat, in a town or outside, a tree every 6 m; the houses are the map's alone. The bricks keep what the lidar shows there, and `join::Unmapped` lists it: place, size, height, how even its surface is |
| Houses by area (`things.rs`) | a tag on the house in `osm/`; an area in the ground of `open/`. Each comes from the rule file of that folder's baker ([design note](2026-12-27-rule-files-design.md)) | a house with the tag is a row of houses, each with a front of its own, unless it is too tall for one or a station. In an area with `houses_from_lidar` the blocks of a town that the map leaves out are cut into houses, 5 to 8 m of front, their heights the lidar's; one across the outline goes by its middle |
| Houses at the road's level (`seat.rs`) | outline of a house within 6.5 m of a road | the ground before and under it is cut down to the road, by 4 m at most; the roof stays where the lidar has it |
| Culverts, walls beside a railway tunnel's mouth (`things.rs`) | a stream's line that meets a road; the tunnel's end | both heights |
| Level crossings (`things.rs`) | a railway's line that meets a road where neither is on a bridge or in a tunnel | the road's height: the rails lie flush with it, and the track climbs back to its own bed over 40 m |
| A crossing's barriers and signs (`terrain.rs`) | the road, the track | on the ground at the road's level, off paving, tracks and houses, with no wall between; where there is no room, up to 60 m further from the track |
| Signs and bollards (`signs.rs`, `things.rs`) | limits, stops, places' names, ways on foot | the finished ground they stand on |
| Trees (`things.rs`) | kind of the wood they stand in | place and height; the edge of a flat deck or roof is no tree |
| The sea (`land.rs`) | the coast's line | beyond it, ground nobody measured or below zero |
| Lakes (`land.rs`) | the lake's outline | its level; the shore is where the ground rises from it, so a harbour that opens on the lake is water and a mole stands dry |
| Guard rails (`roads.rs`) | the road's edge, on motorways, and outside towns on the main, secondary and tertiary roads and their slip roads (a design speed of 70 km/h or more: DM 223/1992, DM 6792/2001), and on an unclassified road the map gives 8.5 m or more; elsewhere where the map draws one | the ground falls 1 m or more at 2 in 3 or steeper (DM 2367/2004), beginning within 4 m of the edge; one rail over gaps up to 45 m, each at least 45 m long, less where a junction or a wall cuts it |
| Walls of bare stone (`things.rs`) | a building the map calls historic, a church, a castle | its height |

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
3. **A list read by a person.** The list is held to the reviewed one in the repository (`packaging/inputs/`), which each run is
   given, in its order. A file beside it describes the sources: the licence, the credit, what each folder holds and what
   its files leave out (`osm-sources.ron`, `open-sources.ron`). The licences a baker takes stand in its code. A rule file beside them says what is done otherwise than by default in one
   place (`osm-edits.json`, drawn from the map alone; `open-rules.ron`, drawn from the heights alone). A run prints
   the checksums of all three. A new input is a change to that file, seen in review. A test holds each file of
   `open/` to the record made when it was fetched from its publisher (`tools/data-manifest.txt`).
4. **Tests both ways**, by handing each baker the other side's files under every name and line; and a bake
   with everything but the baker's own folder shut to it, which gives the same bytes (`scripts/bake-shut-in.sh`).
5. **In the text.** The licence of each folder names its own sources and no other; tests read both.

What no program can see is where a value typed or drawn by a person was read from. So each drawing of ours
comes with what it was drawn on, and one drawn on the map, on a photo or over the mixed bricks stays out of `open/`.

## Reading the ground's files

The CC Baker reads any GeoTIFF of heights with one reader; where a file lies, its coordinates and its numbers come
from the file. The crates it takes, with the versions `Cargo.lock` holds them at:

| Crate | Version | Licence | Lines of Rust | What for |
|---|---|---|---|---|
| `tiff` | 0.11.3 | MIT | 8 800 | the container, the numbers, the predictors |
| `flate2` | 1.1.11 | MIT or Apache 2.0 | 8 100 | deflate, each block from its own bytes alone; in the game's tree through the engine |
| `ruzstd` | 0.9.1 | MIT | 12 600 | Zstandard in Rust; in the game's tree through the engine |
| `weezl` | 0.1.12 | MIT or Apache 2.0 | 3 300 | LZW; `tiff`'s own use of it refuses valid blocks without an end's mark |
| `proj4rs` | 0.3.1 | MIT or Apache 2.0 | 15 700 | the formulas of the maps |
| `crs-definitions` | 0.6.0 | CC0 | 18 700, nearly all a table | the EPSG register's numbers for them |

`m7-inputs` reads the descriptions, and `m7-open` its rule file, with `ron` 0.12.3 and `serde` (both MIT or Apache 2.0), which the engine has too. The last two of the
table are held to their exact version in the manifest, since they decide where a height lies.

Neighbouring regions are read into memory as one grid, today 187 km² at the most; a bake takes about 90 bytes a
node (measured up to 22 million nodes, 88 km²). The baker stops at 1,074 km², 2^28 nodes, which would be some 25 GB (not
tried). A larger survey needs its ground read in pieces first.

"Above the sea" is each publisher's own surface: the geoid ITALGEO 2005 for the two lidars, EGM2008 for the coarse model.
`open-sources.ron` says it at each source.

## Steps

Each step writes only what its row says.

| | Step | Written, by whom, from what | How it is tested that nothing else went in |
|---|---|---|---|
| 1 | **Formats, bakers and inputs apart** | `osm/`: the map as it is, ODbL Baker, OpenStreetMap. `open/`: heights, tops, flat surfaces, far ground, CC Baker, two lidars and the coarse model | the five points above |
| 2 | **Shapes seen from above, stored small** | `osm/`: roads, paths, houses, barriers, land, lines and points with what the map says of them; ODbL Baker, OpenStreetMap | the same; and every number of a shape follows from the map file alone: the bake with the other folder shut |
| 3 | **The rest of the ground** | `open/`: small holes closed, what stands on the ground, thinned trees, terrace walls, steep rock, overrides of the lidar; CC Baker, the same sources and our own drawings | the same; and each drawing's origin on the list |
| 4 | **The game's join** | nothing is written. The game reads the two folders as two inputs; the reader of the mixed bricks goes in the same change | the join has two readers for arguments and no writer; the packager's files are byte for byte the bakers' |

**Each step merges on its own; nothing is released until step 4 is in.** Until then the game draws and drives the
mixed bricks, which it goes on reading as they are. The baker that makes them goes when the two bakers are in; its reader goes with
step 4, which is accepted on pictures from the same spots before and after and on its loading time.

The heaviest brick of the coast road and the two of the lake's town, each brick's whole picture in full detail, one
run each, drawn on one thread:

| Brick | | Drawn | Triangles |
|---|---|---|---|
| 13173bc, coast | today | 12.0 s | 6.0 M |
| | the join | 10.4 s | 7.4 M |
| 4782114, lake | today | 6.0 s | 4.9 M |
| | the join | 17.7 s | 11.9 M |
| 478216c, lake | today | 5.7 s | 5.7 M |
| | the join | 23.1 s | 14.7 M |

The wait, from the program's start until the world can be driven, on the development machine, two to five runs each.
A brick's roads are worked out once, its junction squares and houses on several threads, and a run that starts at a
place opens that place's region alone:

| Start | Today | The join |
|---|---|---|
| Arco | 1.2 s | 5.3 to 5.5 s |
| Cefalù | 1.3 s | 2.4 to 2.7 s |

The memory the program holds (the system's footprint), at its highest and once settled:

| Place and quality | Today | The join |
|---|---|---|
| Arco, `low` | 4.6 and 3.3 GB | 4.5 and 4.1 GB |
| Arco, `high` | 8.8 and 8.4 GB | 9.4 and 9.2 GB |
| Cefalù, `low` | 3.4 and 2.8 GB | 4.0 and 3.6 GB |

A brick has more road because every road the map calls public is built in full: 450 km round the lake, of which today's
bricks build 47 km in full and 61 km as a plain strip, and 419 km on the coast, of which 62 km and 62 km.

## Non-goals

Joined files on a server; one file format for both folders' contents; pictures finished by a baker.
