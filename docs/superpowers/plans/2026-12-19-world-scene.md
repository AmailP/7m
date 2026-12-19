# World scene: plan

**Goal.** A new scene, `world`, that is not in the game's packages: it lives in a public
object storage bucket (Scaleway) as S2 tiles, and the game downloads what is round the
car, keeps it in a cache on disk, and drops it from memory behind the car. Everything is
done at bake time, so that old computers can play: the game builds no triangles. The aim
is a world map; the first content is the Busa area, with the roads of the `busa` scene.

**Specification.** `docs/superpowers/specs/2026-12-19-world-scene-design.md` has the
detail: the S2 arithmetic, the frame, the file formats, the cutting rules, the game's
parts, the measured sizes, the tests. Where the two differ, the specification is the
later one.

**Status.** Plan only. Nothing is implemented. Figures marked *(measured)* or
*(computed)* were obtained on 19 December 2026 on an Apple M5 Max; no figure here comes
from an old computer.

## The rules

1. **Everything is done at bake time.** A picture object holds finished triangles; a
   felt object holds the finished ground and roads. The game inflates, hands triangles
   to the graphics card, and looks heights up.
2. **The area is built whole, then cut.** Physics and picture are made for the whole
   area as the game makes them for one scene today, and only then sorted into cells, so
   nothing has to match across a cut.
3. **S2 says where, not what.** Cell, name, parent and children follow from S2
   (s2geometry.io). A cell's content is final geometry in metres, in a frame the object
   states.

## The owner's decisions so far

| | Decision |
|---|---|
| Tiling | S2 cells, from the start (UTM squares and H3 hexagons were weighed) |
| Index | none: objects are named by their cell's S2 token; a parent lists its children |
| When work is done | all at bake time; old computers must be able to play |
| Far view | low-resolution objects, separate from the full ones |
| Bucket | public read, Scaleway; created and filled by the agent with credentials the owner gives |
| Download | native `ureq` with rustls (new dependency, agreed); web `fetch` |
| Cache | in the user data folder; the packages carry nothing of the world |
| The scene | `--scene world`, beside `busa`, with `busa`'s roads and start |

## The objects

| S2 level | At the Busa *(computed)* | Object | Holds |
|---|---|---|---|
| 15 | 267 x 230 m | chunk, `low` and `full` | every finished triangle in the cell |
| 13 | 1,067 x 918 m | tile (felt) | ground, roads, obstacles for the physics; its chunks' names |
| 11 | 4.3 x 3.7 km | mid | ground at 64 m, lakes, landmarks, for 900 m to 5 km; its tiles' names |
| 9 | 17.1 x 14.7 km | far | ground at 256 m, lakes, for 5 to 32 km; places; its mids' names |
| 5 | 272 x 230 km | directory | its fars' names; the only object with a fixed name |

The Busa: 104 tiles, 1,413 chunks, 12 mids, one far, one directory. Tiles there are
turned 15° from north with corners of 83° and 97°. The nearest cube-face edge is 156 km
south of Riva.

## What baking costs *(measured, plain encoding)*

| | `low` | full | Today |
|---|---|---|---|
| Triangles in the Busa's chunks | 19.9 million | 87.2 million | none stored |
| All chunks, deflated | 225 MB | 904 MB | 50 MB, the whole scene |
| After step 5b (records, not triangles) | 168 MB | 372 MB | |
| To start | 7 MB | 27 MB | 50 MB |
| While driving at 100 km/h, not yet cached | 130 kB/s | 530 kB/s | nothing |

What it saves: building a chunk takes 25 ms at the median and up to 470 ms on one core of
this machine, more on an old one; and the far field's rebuilds.

## Steps

Each step ends with targeted checks: the tests the step touches and, where the step shows
there, `7m --selftest` against its saved copy. The full list (build without warnings, every
test, the self-test, the web build) runs once before review, after the last step that
goes into the pull request, with main merged (the owner's rule of 19 December 2026).

1. **S2 and the frame** (`m7-scene`): cells, tokens, the true-metre frame, the
   conversion with plain arithmetic. Tested against Google's library's values. No game
   change.
2. **The area**: the baker works in the new frame on `data/busa` (nothing downloaded).
   Reported beside `busa`: roads, heights, counts.
3. **The felt cut**: format version 9 (version 8 plus tagged extensions; shipped scenes
   unchanged), tiles cut from the area. Test: a tile equals the whole area, bit for bit.
4. **The picture bake**: `7m --bake-world` builds the area's picture at `low` and full
   with the game's own code, cuts it into chunks, makes the mid and far objects. Test:
   every triangle is in exactly one chunk, the ground covers each cell exactly.
   Reported: sizes with three encodings.
5. **The game from a folder**: world terrain, the stores, showing, the hold, the audit
   of what assumes one scene. Tests: a recorded drive equals the whole area's; no mesh
   is built during it. Reported on this machine and on the yardstick machine: read
   times, frame rate beside `busa`, memory; pictures.
6. **Fetching and the cache**, native and web, tested against a local server.
7. **The bucket and the upload**, each with the owner's word; cost stated first.
8. **Docs, pictures, review.**

Steps 1 to 4 change no shipped behaviour and can be read and merged one at a time.

## Progress

**Step 1, done (19 December 2026).** `s2cell` (cells, numbers, tokens, parents,
children, neighbours on a face), `geo::Tangent` (the true-metre frame), `s2frame` (metres
to cells with plain arithmetic, cell corners in the frame).
- Cells and tokens of 200 points at nine levels equal Google's S2 library for Go's,
  including both sides of the cube-face edge south of Riva, the poles and the date line.
- The frame against Vincenty's geodesic on GRS80, to 10 km in 16 directions: lengths
  within 8.7 parts per million, directions within 2.6 microradians.
- A checksum of 10,000 cells is the same natively and in wasm32 under node.
- The Busa's window: 104 tiles, 1,413 chunks, 12 mids, one far (tested).

**Step 2, done (19 December 2026).** `m7-bake --world busa` bakes the Busa in the world
frame from the `busa` data folder.
- A UTM-frame bake is unchanged: `busa` from the new baker is byte-identical to the one
  published in `scenes-3` (`f9db0207...`), and so is the one from the code before.
- The lidar is averaged straight onto 2 m nodes at whole multiples of 2 m in the frame
  (`ascgrid::load_frame`), the nodes the felt ground is anchored on: one resampling less
  than `busa`.
- Bake: 86 s, 2.6 GB, 86.7 MB (`busa`: 111 s, 2.6 GB, 86.1 MB) on an M5 Max.
- Beside `busa` (`examples/world_compare.rs`): 214 roads against 216, 33.8 km against
  33.9; two short streets on the edge of Riva's drivable circle (450 m) fall just outside
  it in true metres (Via H. Sudermann's 40 m piece, whose points lie 447 to 452 m from the
  centre, and a 10 m service street); 46 junction surfaces against 47; trees 66,938
  against 67,005, buildings 11,852 against 11,789, walls 13,619 against 13,489 (the
  frame's grid reaches into the window's corners).
- Felt height on the roads at the same places: median difference 3 mm, 95th centile
  5 cm, largest 1.24 m. Over the window every 20 m: median 3.3 cm, 95th centile 24 cm,
  largest 15 m (cliffs, where 2 m blocks averaged over other squares differ most).
- The corners of the frame's grid outside the lidar window (925,000 nodes, 4 %) are
  filled from the Copernicus model, as any lidar hole.

**Step 3, done (19 December 2026).** Format v9 and the felt tiles.
- `format::WorldExt`: the frame (`FRAM`), the tile's cell (`TILE`), the road pieces
  (`ROAD`), children (`KIDS`), written as tagged extensions after the v8 sections; a
  scene without them is written as v8, byte for byte as before (`busa` from the new baker:
  still `f9db0207...`).
- `world::cut`: a tile of a whole area (the design, 6); `m7-bake --cut-world` writes them
  as objects (`13/<token>.<checksum>.m7t`, the scene file deflated).
- **Tile equals whole** (`tests/world_cut.rs`): every tile, written and read back,
  answers as the whole area at points every 7 m over its cell and every 0.5 m along its
  edges, bit for bit: height, the level and ground felt at four heights, land cover, the
  roads located there. The Busa: 108 tiles, 2,577,131 points. The Tusa coast (railway,
  level crossings, a bridge group; given a frame for the test): 104 tiles, 2,932,313
  points. At the design's density (every 3 m): 12,129,292 and 14,019,772 points, none
  differing. Shown to fail when it should: a box shrunk inside the cell, a piece's widest
  formation off by 0.5 m, the ground's margin 4 m short.
- Found and fixed by the test: the weight of overlapping roads near their ends measured a
  road's length from its samples (a piece's length is not its road's: 2.3 cm at one point
  of the Tusa coast); the 8 m road index is anchored on multiples of 8 m in world scenes.
- Sizes: 67.7 MB for the Busa's 108 tiles (median 0.57 MB, largest 2.58 MB), against
  50 MB for the area in one deflated file. Cut by distance to the cell's outline with 32 m
  ground blocks; by the bounding box with 256 m blocks it was 130 MB.
- **Open: building a tile's surface takes 46 ms at the median and 174 ms at most (all
  tiles in parallel), 80 ms one at a time, on an M5 Max**: over the design's budget of
  50 ms on an old computer before any is measured there. The walls take about half, the
  shore band over the whole water raster about a tenth, and the road surface's fine
  roughness texture 23 ms (measured: `rough::tests::speed`): the same 2 MB texture for
  every tile, made again by each (it can be made once a start and shared). Step 5
  measures it on the yardstick machine and decides between making these faster and
  baking them.

**Step 4a, done (19 December 2026).** The chunks: `7m --bake-world FILE --bake-out DIR`
bakes the picture of a world area into S2 level-15 objects at `low` and full geometry
(`world_bake`, `m7_scene::meshfile`).
- The game's own chunk builder, run square chunk by square chunk with a split mode in
  `road_view::Tiles`: drawn things whole to the cell of their anchor, the ground's
  triangles clipped to the cells, a 20 m skirt under every cell edge. The game's own
  chunks are bit for bit as before (a fingerprint of 60 Busa chunks).
- Tested: the split build holds the game's triangles, each once (24 chunks, both
  geometries); the clipped ground covers the same area, each piece in its cell; a
  triangle across an edge is cut at the same points from both sides, to the bit.
- The Busa: 1,465 chunks; `low` 26.3 million triangles, 354.5 MB; full 95.6 million,
  1,145 MB; 2 min 26 s, 3 GB. Over the estimate (225 and 904 MB): the skirts, the
  split triangles, a 4 % larger grid.
- Encodings measured: none lossless is smaller than the plain one (the design, 9.2).
- Not yet: anything shown in the game (step 5).

**Steps 4b and 4c, done (19 December 2026).** The distant view and the parents:
`7m --bake-world` now bakes everything of an area, children before parents, and checks
the folder; `7m --check-world DIR` checks one.
- Mid objects (level 11): ground on a 64 m lattice, a patch per chunk cell; far objects
  (level 9): 256 m, a patch per mid cell, and the lakes' surfaces. Heights and colours by
  the far field's rules. Patches clipped to their cells as the chunks are, with skirts.
- Felt tiles list their 16 chunks (both geometries), mids their tiles, fars their mids,
  the directories (level 5) their fars, with the frame, start, places, credits, waters.
- The Busa, all of it in 2 min 17 s: 1,465 + 1,466 chunks, 111 tiles, 44 mids, 33 fars,
  2 directories (the 73 km panorama crosses a level-5 cell's edge); 1.6 GB.
- Tested: patches cover their cells and meet their neighbours at the same points; the
  folder check fails on a stray object, a missing tile and a damaged chunk.
- Not baked yet: landmark pyramids, sculptures and viaducts (none in the Busa), the sea
  plane (no sea in the Busa); the earth's curvature is the game's to apply (step 5).

**Step 5, first version (19 December 2026): drivable from a folder.** `7m --scene world`
reads the objects from `$M7_WORLD` or `assets/world` (`world_store`, `world_view`).
- Physics: `WorldTerrain` answers each point from the tile holding it; tiles are read on
  two threads within 2 km, let go beyond 2.6 km; the simulation holds while a tile within
  60 m of the car is not there. Contact: each tile adds its walls, buildings, rails,
  barriers and parked vehicles (new: the `PARK` record), once; the list only grows.
- Picture: chunks within the preset's load radius at its geometry, read on three threads;
  mid objects within 5,120 m without the patches under a chunk shown; far objects without
  the patches under a mid shown, with the lakes; mid and far lowered for the curvature as
  seen from the car, again every 400 m.
- Lot-only things keyed on the scene, not on "no road scene" (timed courses, the reset in
  a place, the render origin); the sun from the world's place.
- Tested: the store, driven 6 km across the Busa, gives the area's ground at 1,200 points,
  bit for bit, and lets go of the tiles behind. Pictures at the start (chase, 260 m up)
  match `busa`'s; 260 m up 2.5 km away, no holes.
- Found on the way: the visibility ranges are measured from where an entity stands, so a
  baked chunk is placed at its middle (its positions moved by a multiple of 64 m);
  the lakes were baked white.
- Open: a tile's arrival costs up to 30-35 ms on the main thread (the contact grid is
  rebuilt over all obstacles so far: 250,000 after 6 km); the obstacles are never let go;
  no route readout, timed runs or `--at` names; the download, the cache, the measurements
  on an old computer.

**Step 5b, done (20 December 2026): smaller chunks.** The owner asked for the three
biggest parts of the chunks to be stored as what makes them, not as triangles:
- the terrain's grid triangles as each 32 m piece's heights, per-triangle colours and
  skirt depths (`road_view::GridPiece`);
- trees and hillside shrubs, and masonry faces, as drawing calls (`road_view::Call`):
  the arguments of the functions that draw them.
The game draws both with the same functions when it reads a chunk (`world_bake::expand`);
the result is the bake's triangles, to the bit (tested), and the game's own chunks are
unchanged (fingerprint).
- The Busa: full 1,145 MB to 372 MB, `low` 355 MB to 168 MB; everything 1.6 GB to 610 MB.
- Reading and drawing a chunk: 1.3 ms at the median and 7.8 ms at most at `low`, 3.4 and
  20 ms at full (one thread, M5 Max).
- Left as triangles: buildings and walls (92 MB at full), roads, junction surfaces, the
  terrain at chunk edges and wall lines.

## Not in this plan

More areas and the seam between them; fetching an area ahead of time; cube-face edges;
drives beyond about 16 km from the start; baking the packaged scenes' pictures the same
way; more far-view levels; removing old objects from the bucket.

## Risks

- **Size and bandwidth**: the figures above. If no encoding brings full geometry down
  enough, full may have to stay for fast lines.
- **The picture's code run offline** over a whole area instead of per chunk in the game.
- **Coarse ground under the car** when a chunk arrives late.
- **A change of look means a new bake and upload**, where today it means a new game.
- **One route assumed** in 57 places *(counted)*; some features will be off at first.
- **Nothing was measured on an old computer.**
