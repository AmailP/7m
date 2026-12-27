# World scene: design

Status: proposal, waiting for the owner's word. Nothing is built. The plan that orders the
work is `docs/superpowers/plans/2026-12-19-world-scene.md`; where the two differ, this
document is the later one.

Figures marked *(measured)*, *(computed)* or *(counted)* were obtained on 19 December 2026
on this machine (Apple M5 Max, 18 cores) from the code at `1782b0d` and the `busa` scene of
`scenes-3`. Every other figure is a design figure: the step that builds the thing checks
it and reports it.

## 1. What is asked

The owner's words, in order:

- "a new scene called world scene that is not meant to be stored locally but loaded from
  an object storage on scaleway. it should be tiled. use as much as possible the same
  format but make it tiled. put only the busa area for now"
- "not necessarily an index file, maybe tile coordinates file/objects convention is
  enough. everything should be tiled we aim to do a world map. ... bucket should be
  public read. doesn't exist yet. you should upload the files ask me for credentials.
  ... they don't come with the game package. the game will download and keep them
  cached. ... it is a new scene, same roads as busa at the moment"
- "tiles should be ready to load."
- "S2 from the start" (after UTM squares and H3 hexagons were weighed)
- "maybe we need also low res tiles for far scene rendering?"
- "I want everything to be done at bake time, I want the game to be playable by old
  computers"

Assumed, because asked and not yet answered (section 13 lists them again):

- when the car reaches the edge of what is loaded, the simulation holds;
- where the lidar ends inside a tile, coarser ground stands in and no lidar is fetched;
- the far view shows what it shows today (no houses or roads beyond the loaded chunks).

## 2. What the code is today, and what was measured

| Fact | Where | |
|---|---|---|
| One file per scene, read whole: `busa.m7scene` 86 MB, 50 MB gzipped | `format.rs`, `scene.rs` | *(measured)* |
| It holds descriptions, not triangles: ground heights, roads as cross-sections, buildings as outlines, trees as points | `format.rs` | |
| Read in 0.11 s; the physics surface over the whole scene built in 1.05 s | `scene::road` | *(measured)* |
| The picture is built while driving: 256 m square chunks on three worker threads, as they come within 900 m | `stream.rs` | |
| Building one chunk: 25 ms at the median, 48 ms at the 95th centile, 470 ms at most, on one core; all 1,296 chunks of the Busa: 38 s of one core | `road_view::build_chunk` | *(measured)* |
| The Busa's chunks hold 19.9 million triangles at `low` geometry and 87.2 million at full; as plain vertex data 1.14 GB and 4.97 GB, deflated 225 MB and 904 MB | the same | *(measured; plain encoding, no shared vertices)* |
| The far field is one mesh rebuilt on a worker whenever the set of shown chunks changes | `stream.rs` | |
| `low` is meant for a 2016 laptop with integrated graphics at 1280 x 720: 300,000 triangles in view, 6 ms of main thread | `docs/design.md`, "Budgets" | |
| Parked vehicles are placed when a scene loads: 79 in the Busa, 148 ms | `parking.rs` | *(measured)* |
| The surface the tyres feel off the road is a 2 m square lattice anchored at the frame's (0, 0); roads are whole ribbons; the surface derives limits, wall weights, gaps, roughness tables per road at load | `SceneTerrain` | |
| The frame is UTM grid metres: 0.015 % short of true metres and 1.32° off true north at the Busa | `geo.rs` | *(computed)* |
| The code that builds the picture is in the game (`m7-app`), not in the baker (`m7-scene`); the game depends on the baker's crate, not the other way | `Cargo.toml` | |
| The native game has no HTTP client | `m7-app/Cargo.toml` | |

This machine says nothing about an old computer: its chunk times are those of the fastest
core the game will meet.

## 3. The shape of the design

```
 lidar, OSM, Copernicus      7m --bake-world busa                    publish-world.sh
 (data/busa, as for busa) ─► 1. bake the area whole, one frame  ─►  objects in a  ─►  bucket
                             2. build every triangle of it          folder, named     (public)
                             3. cut both into S2 cells              by S2 token          │
                                                                                         │
     the game:  download ─► cache on disk ─► read ─► show            ◄───────────────────┘
                no triangle is computed; physics looks its ground up
```

Three rules carry it.

**Everything is done at bake time.** A picture object holds finished triangles: the game
inflates them and hands them to the graphics card. A felt object holds the finished
ground and roads: the game reads them and looks heights up. The game builds no mesh,
places no object, and rebuilds nothing when a neighbour arrives or leaves.

**The area is built whole, then cut.** The baker makes the whole area's physics and the
whole area's picture as the game makes them for one scene today, and only then sorts the
results into cells. So nothing has to match across a cut: it was one piece.

**S2 says where, not what.** Which cell, its name, its parent and its children follow
from S2. What a cell holds is final geometry, in metres, in a frame the object states.

What the game still computes when it reads a felt tile is listed in section 8.3, with a
budget.

## 4. S2 as used here

S2 is used as published (s2geometry.io): the unit sphere, six cube faces, the quadratic
projection, cells numbered along a Hilbert curve. A place's latitude and longitude
(ETRS89, which the data is in; within 1 m of WGS84) are taken as the sphere's, as S2's
users do.

### 4.1 Coordinates

For a point `p = (cos lat cos lon, cos lat sin lon, sin lat)`:

- **face** 0..5: the axis of `p`'s largest component, +3 if that component is negative;
- **(u, v)** on the face, each in [-1, 1]: for face 2, `u = -px / pz`, `v = -py / pz`
  (the other faces as S2 defines them);
- **(s, t)** in [0, 1]: `s = 0.5 sqrt(1 + 3u)` for `u >= 0`, else `1 - 0.5 sqrt(1 - 3u)`;
  back: `u = (4 s^2 - 1) / 3` for `s >= 0.5`, else `(1 - 4 (1 - s)^2) / 3`;
- **(i, j) at level L**: `i = floor(s 2^L)`, `j = floor(t 2^L)`. A level-L cell is
  `(face, L, i, j)`. Its edges are great circles. Its four children fill it exactly.

### 4.2 Levels and objects

| Level | At the Busa *(computed)* | Object | Holds | Used |
|---|---|---|---|---|
| 15 | 267 x 230 m | **chunk** (picture), `low` and `full` | every finished triangle in the cell | within 900 m of the car |
| 13 | 1,067 x 918 m | **tile** (felt) | ground, roads, obstacles: what the physics needs; its 16 chunks' names | within 2 km |
| 11 | 4.3 x 3.7 km | **mid** (picture) | ground at 64 m, lakes, landmarks, viaducts, in one patch per chunk; its 16 tiles' names | 900 m to 5 km |
| 9 | 17.1 x 14.7 km | **far** (picture) | ground at 256 m, lakes, in one patch per mid cell; places; its 16 mids' names | 5 to 32 km |
| 5 | 272 x 230 km | **directory** | its 256 fars' names | once a start |

At the Busa the cells' sides run 14.9° east of north and 7.8° north of west, meeting at
83° and 97°. Across the globe a level's cells differ by up to a factor of two in area
(S2's published figures). The Busa's lidar window touches 104 tiles and 1,413 chunks,
in 12 mids, one far (9, 193) and one directory (0, 12), all on face 2 *(computed)*. The
nearest cube-face edge is at latitude 44.48° on that meridian, 156 km south.

### 4.3 Names

A cell's 64-bit number is S2's (`S2CellId`: three face bits, the Hilbert position, a
marker bit), and its **token** is that number in hexadecimal without trailing zeros.
An object is named by its cell's token. Any S2 library or web tool can then tell which
object covers a place.

### 4.4 The module

`crates/m7-scene/src/s2cell.rs`, no dependency:

```rust
pub struct Cell { pub face: u8, pub level: u8, pub i: u32, pub j: u32 }
impl Cell {
    pub fn of_latlon(lat: f64, lon: f64, level: u8) -> Cell;   // baker and start-up only (uses sin, cos)
    pub fn id(self) -> u64;            pub fn from_id(id: u64) -> Option<Cell>;
    pub fn token(self) -> String;      pub fn from_token(t: &str) -> Option<Cell>;
    pub fn parent(self, level: u8) -> Cell;
    pub fn child(self, di: u32, dj: u32, levels: u8) -> Cell;
    pub fn neighbours(self) -> [Option<Cell>; 8];   // None across a face edge (section 14)
}
pub fn st_to_uv(s: f64) -> f64;   pub fn uv_to_st(u: f64) -> f64;
```

The Rust `s2` crate (0.2.0) is not used: it is not assessed, and this is about 300 lines.

## 5. Frames: where metres come from

Roads, buildings, triangles and physics need a flat frame in metres. S2 has none, so an
object states the frame its metres are in.

### 5.1 Definition

A frame has a point `(lat0, lon0)`. With `p0` its unit vector, `e = (-sin lon0, cos lon0,
0)` (east) and `n = (-sin lat0 cos lon0, -sin lat0 sin lon0, cos lat0)` (north), a point
`p` on the sphere has

```
xi = (p . e) / (p . p0)        x =  Ne xi        Ne = a / sqrt(1 - e2 sin^2 lat0)
eta = (p . n) / (p . p0)       z = -Nn eta       Nn = a (1 - e2) / (1 - e2 sin^2 lat0)^1.5
```

with `a`, `e2` of GRS80. `x` is metres east, `z` metres south, `y` the height the data
gives (above the geoid), as in every scene today. `Ne` and `Nn` are the ellipsoid's two
radii of curvature at the frame's point, so a metre in the frame is a metre on the ground
there, in both directions.

### 5.2 Accuracy

- At the frame's point: true metres, true north. *Measured against Vincenty's geodesic
  on GRS80, out to 10 km in 16 directions from the Busa's point: lengths within 8.7 parts
  per million, directions within 2.6 microradians.*
- Away from it the north-south scale drifts with the ellipsoid's curvature: 16 parts per
  million at 10 km north or south *(computed from GRS80: `Nn` grows 64 km per radian of
  latitude there)*, which is 8 cm of position in 10 km. East-west and the plane's own
  stretch are smaller (the plane: `r^2 / R^2`, 2.5 parts per million at 10 km).
- For comparison, today's frame is 150 parts per million short everywhere and turned
  1.32°.
- An area baked in one frame is therefore kept under about 30 km across. *Flagged: a
  choice, not a limit of the format.*

### 5.3 To S2 with plain arithmetic

`p` is proportional to `q = p0 + x ex + z ez` with `ex = e / Ne` and `ez = -n / Nn`, which
is linear in `(x, z)`. The nine numbers `p0`, `ex`, `ez` are written in every object. From
`(x, z)` the game gets `q` with six multiplications and six additions, the face from its
largest component, `(u, v)` as two ratios, `(s, t)` with two square roots, then the cell.
This is the only S2 arithmetic the game does while driving: which tile holds this point,
which chunk holds that one. A cell's edges are great circles, so they are straight lines
in the frame; its corners come back from S2 to `(x, z)` by scaling a direction onto the
plane (`S2Frame::local_of`).

**The same on every machine.** These steps use only + - x / and sqrt, which IEEE 754
defines to the last bit, and Rust does not fuse or reorder them. The sines and cosines
that make `p0`, `ex`, `ez` run once, in the baker. So every machine and the browser agree
on which cell a point is in. *Checked: a checksum of 10,000 cells is the same natively
(aarch64-apple-darwin) and in wasm32 under node.*

### 5.4 One frame per bake

All objects baked together state the same frame, and their content is in it without any
conversion. The game's working frame is the frame of the tile the car starts in. An
object of another frame is placed by a rotation and a shift: that is for more areas than
one (section 14).

### 5.5 Code

`geo.rs`: `LocalFrame` gains a kind, `Utm` (as now, the existing scenes) or `Tangent`
(above). `to_local`, `to_utm` and `latlon_to_local` keep their meaning, so the baker's 54
uses do not change. New, in `crates/m7-scene/src/s2frame.rs`:

```rust
pub struct S2Frame { pub p0: [f64; 3], pub ex: [f64; 3], pub ez: [f64; 3] }
impl S2Frame {
    pub fn of(frame: &Tangent) -> S2Frame;                            // baker
    pub fn cell(&self, x: f64, z: f64, level: u8) -> Cell;            // the partition
    pub fn corners(&self, c: Cell) -> [[f64; 2]; 4];
    pub fn cells_in(&self, bbox: [f64; 4], level: u8, step: f64) -> Vec<Cell>;
}
```

## 6. The felt tile (level 13)

What the physics and the contact need for one cell. It is a scene file of the existing
format: the area's scene, cut.

### 6.1 Content

*Built in step 3 (`crates/m7-scene/src/world.rs`); this section describes what was built.*

| Section | In a tile |
|---|---|
| name, title, attribution | `<area>:<token>`, the area's title and credits |
| ground (`grid.fine`), cover (`cover.cells`) | the area's lattices in their own geometry (origin, cell, node numbering), cut into 32 m blocks (16 nodes of ground, 8 of cover) instead of the area's 256 m, with only the blocks that come within `GROUND_MARGIN` (8 m) of the cell and hold data |
| coarse ground (`grid.far`), coarse cover, water raster | the area's grids in their own geometry, their values kept within the margin (the water raster within `WATER_MARGIN`, 480 m: the shore band is 240 m wide) and 0 elsewhere; deflate makes the rest small |
| waters | the area's whole list (names and levels: a few dozen) |
| roads | pieces (section 6.2), with the `ROAD` record |
| rails, barriers, walls, islands, paint, scenery, patches, buildings, structures and bridge groups, trees, props, railway and minor lines | by the cutting rules (section 6.2); buildings, trees, walls and props are there as obstacles for contact, their look is in the chunks |
| roughness settings | the area's |
| panorama, places | empty: the far view is baked (section 7), places are in the far object |

Why the grids keep the area's geometry: a grid whose origin is moved interpolates in other
floating-point steps, and the last bits of a height change. Kept as they are, a tile's
nodes are the area's nodes, read by the same arithmetic. The cost is memory: a tile's
coarse grids are as large as the area's (4.5 MB of scene file at the least, mostly zeros,
0.01 MB as an object). *Flagged: to be revisited when areas grow.*

### 6.2 Cutting

Distances are to the cell's outline (a convex quadrilateral in the frame), not to its
bounding box: a cell turned 15° has a bounding box twice its area.

| Element | Goes into the tile when | Kept as |
|---|---|---|
| road | a sample lies within `MARGIN` (128 m) of the cell | one piece per road: from the first such sample to the last (a road that leaves and comes back stays one piece, as in the whole area), one sample more at each end, extended to hold whole every structure it carries and, through bridge groups, the other members and their roads |
| rails, barriers, walls, islands, paint, scenery, railway and minor lines, junction surfaces, buildings | its bounding box may come within the margin | whole |
| structure, bridge group | its road's piece overlaps it | whole, with the indexes rewritten to the tile's lists |
| tree, prop | it lies within the margin | as is |

Railway lines are kept whole for now (exact by construction: the sleepers keep their pitch
from the line's start). *Flagged: a world of long lines needs them cut, with the `LINE`
record of 9.1.*

### 6.3 What the surface derives at load

Each must come out the same from a piece as from the whole. What step 3 found:

| Derived in `SceneTerrain::new` | Holds in a tile because |
|---|---|
| segments; the 8 m index of roads near each point (`MAX_HITS` nearest) | the margin; in a world scene the index's cells lie on whole multiples of 8 m in the frame, so a tile's cells are the area's |
| a road's reach (its widest formation plus the fade) | the whole road's widest formation, from `ROAD` |
| the curvature limits (`inner_limits`, a 30 m window sized by the first section's length) | the whole road's first section's length, from `ROAD` |
| the embankment's cap beside the railway, eased at 0.5 m per metre | the margin where it matters: the easing carries a low cap for kilometres, but past the formation plus 24 m it is clipped and has no effect (measured: 690 samples of the Tusa route differ in the raw value, none in the clipped one) |
| the weight of overlapping roads near their ends (`SHARE_END`) | the whole road's length, from `ROAD`: measured from stations, it assumed a road starting at station 0 (found by the test: 2.3 cm at one point of the Tusa coast) |
| roughness: seeded by the road's index, tabulated over its stations, repair patches drawn along it | seeded by the whole road's index, over its whole stations and widest formation, from `ROAD` |
| wall weights, gaps, bridge groups, junction surfaces, islands, zebras, level crossings, the earth behind walls, the railway bed, the shore band | the margin, structures and groups whole, railway lines whole |
| the nearest sample of a road at any distance (`nearest_on`) | not a tile's: readouts only, answered from the tiles in memory (step 5) |

**Margins measured** with the test of 11.2 at the Busa: the roads pass from 32 m (16 m
fails), the ground from 0 m (-4 m fails). Kept: 128 m and 8 m. The Busa has no railway,
and the railway's easing is the longest reach expected; the Tusa coast, cut with a frame
borrowed for the test, passes at 128 m.

## 7. The picture objects

### 7.1 How the baker makes them

*Built in step 4a (`crates/m7-app/src/world_bake.rs`, `7m --bake-world`); this section
describes what was built.*

The picture is made by the code that makes it in the game today: `road_view::chunk_tiles`
(the terrain, roads, junctions, structures, scenery, buildings, trees, parked vehicles)
for each 256 m square chunk of the area, as the game builds it, twice: at `low` geometry
and at full. Its `Tiles` gains a split mode, and nothing else in the drawing changes (the
game's chunks are bit for bit as before: a fingerprint of 60 Busa chunks at both
geometries, taken before and after).

In the split mode each finished triangle goes to a level-15 cell:

- **Everything drawn goes whole to the cell that holds its anchor** (the point the game
  already keeps it by in a square chunk): a house, a tree, a stretch of road or wall is
  never split.
- **The ground's own triangles** (the terrain mesh, `Tiles::ground`, and the shallow-water
  band) **are clipped to the cells they cross** (Sutherland-Hodgman against the cell's
  outline, a fan in each). A crossing of an edge is computed from the segment's ends and
  the edge's corners each taken in a fixed order, so the two cells sharing the edge find
  the same point, to the bit (tested). The pieces' own skirts (vertical, under 32 m
  pieces of different resolution) go by their anchor.
- **A skirt** hangs `SKIRT_DEPTH` (20 m; under a distant cell, below the lowest ground beside the edge) under every stretch of
  a cell's ground that lies on its outline, facing out, in the skirt colour.
- A cell is written once every square chunk under it is built (rows in order, a row's
  chunks on worker threads, merged in a fixed order). A cell with nothing drawn in it is
  not written.

Flat-shaded triangles have a normal per face, so clipping changes no shading; colours are
interpolated along the cut edge.

**Tested** (`world_bake::tests`): for 24 square chunks at each geometry, the split build's
triangles are the game's, each once (465,384 at `low`, 1,393,194 at full); the clipped
ground covers the plan area the game's did, every piece inside its cell.

### 7.2 The chunk object (level 15)

For each draw group (`stream::layer_group`: ground, road, buildings, trees, thin things,
water band, vehicles, glass, ...): the group's number and its triangles. Two objects per
chunk: `low` and `full`. An old computer downloads only `low`.

The game shows a chunk by inflating it and handing each group to the graphics card with
the group's material, visibility range and shadow setting, which stay the game's
(`stream::style_chunk_entity`, the quality preset).

### 7.3 The mid object (level 11) and the far object (level 9)

*Built in step 4b (`world_bake::Land`, `bake_distant`); this section describes what was
built.* They replace the far field the game rebuilds today.

| | Mid (level 11, 4.3 x 3.7 km) | Far (level 9, 17.1 x 14.7 km) |
|---|---|---|
| Ground lattice | 64 m, anchored on whole multiples of 64 m in the frame | 256 m, the same |
| Cut into patches | one per chunk cell (level 15): 256 | one per mid cell (level 11): 16 |
| Made | round the area's fine ground out to 6 km (the far field's fine ring is 5,120 m round the car), and over every tile | wherever the area's panorama reaches (73 km at the Busa), and over every mid |
| Also in it | | the lakes' surfaces (`road_view::lake_quads`, as the game spawns them today), clipped to the cell, draw group `LAKE_GROUP` |
| The Busa | 44 objects, 1.62 million triangles, 18.6 MB | 33 objects, 0.45 million triangles, 5.7 MB |

- **Heights and colours** by the far field's rules today (`stream::far_builder`): the
  area's ground where it has some, its panorama elsewhere; the land cover's colours
  averaged over a third of a cell, the far palette beyond the cover. A lattice node is
  computed by one function from its position, so it is the same bits in every object
  that holds it.
- **Patches** are the lattice's triangles clipped to the patch cell's outline, as the
  chunks' ground is (the same clipping), with the same 20 m skirt under every edge. Two
  neighbouring patches have the same points on their shared edge, to the bit, and a
  patch covers its cell's area (tested, `distant_patches_cover_their_cells_and_meet`).
  A patch and the chunk beside it do not share points (the chunk's ground is finer): the
  skirts close the step, as between the game's terrain pieces of different resolution.
- **One object, many patches**: a part holds all its patches' triangles with a range per
  patch (first triangle, count, the patch cell's id), so the game draws the patches not
  replaced by something finer by choosing ranges.
- **The earth's curvature** is not baked: the far field lowers its vertices as seen from
  the car; the game will do it per object as it shows one (step 5).
- **Not baked yet**: landmark pyramids, sculptures and viaducts, which the far field draws
  today over every distance (the Busa has none; the bake says so when an area has some);
  the sea plane (the Busa has no sea; the directory carries the sea level).
- On a scene with a sea, lattice squares wholly under it are left out, as the far field
  does.

### 7.4 What decides what is shown

For every chunk within reach: the chunk object if it is within the load radius and in
memory, else its patch in the mid object. For every mid cell: the mid object if within
5 km and in memory, else its patch in the far object. With today's radii and the same
hysteresis (`LOAD` 900 m, `UNLOAD` 1,150 m, the preset's own).

### 7.5 What the game no longer does in the world scene

- build chunk meshes on worker threads;
- measure and choose the ground's resolution;
- rebuild the far field;
- place parked vehicles;
- merge layers into draw groups.

The existing scenes (`busa`, `tusa-cefalu`) keep working as they do.

## 8. The game

### 8.1 Names in the code

| New | Where | What |
|---|---|---|
| `s2cell`, `s2frame` | `m7-scene` | sections 4 and 5 |
| `format::TileInfo`, `Scene::tile: Option<TileInfo>` | `m7-scene` | the extensions, read and written |
| `world::Tile`, `world::WorldTerrain` | `m7-scene` | a read tile; `m7_physics::Terrain` over the tiles in memory |
| `meshfile` | `m7-scene` | the picture objects' format, read and written (no Bevy) |
| `world_bake` | `m7-app` | `7m --bake-world`: the picture, built and cut |
| `world_store` | `m7-app` | what is wanted, its state, loading and dropping |
| `world_view` | `m7-app` | showing chunks, mid and far objects |
| `world_fetch` | `m7-app` | source (folder, HTTP, cache), native and web |
| `SceneId::World` | `m7-app` | key `world`, label "World (downloaded)" |

### 8.2 The world terrain

- `height`, `height_near`, `mu_near`, `ground_near` at `(x, z)`: `S2Frame::cell(x, z, 13)`
  names the tile; that tile's `SceneTerrain` answers, unchanged code on a cut scene. The
  last tile is remembered per thread.
- **The partition is exact**: one function says which tile, so every point belongs to
  exactly one, and both tiles agree on a point of their shared edge because each equals
  the whole there (section 11.2).
- **Where no tile exists** (the parent lists none): the world ends. The car is stopped
  there as at a wall, and a line says so. *Flagged: a first rule; the roads end in
  barriers before it.*
- Tiles are inserted and removed whole; a query sees a tile or does not.

### 8.3 What is still computed when a felt tile is read

On a worker thread, once per tile, about a kilometre of driving apart:

- inflating and parsing the file;
- `SceneTerrain::new` on the tile's cut scene: the index of which road pieces lie in
  which cell, the per-road limits, the roughness tables of the tile's road pieces, the
  earth behind walls, the railway bed's triangles for the tile's chunks (today made on
  first use; here made at read, so no wheel waits for them);
- the obstacle index for contact (`ObstacleGrid`).

The whole Busa takes 1.05 s for this today on this machine *(measured)*. A tile took 46 ms
at the median and 174 ms at most when all were built in parallel, 80 ms each one at a
time (step 3, M5 Max). Of the 80, the walls take 40 to 45 ms (the earth behind them and
the walls through junction surfaces), the water's shore band 8 to 10 ms (computed over the
area's whole water raster, which every tile carries). **Budget: 50 ms of one background thread per tile on the
yardstick machine** (section 13 asks which). Step 5 measures it there. If it is over,
the tables are baked into the tile too; they are not baked from the start because that
ties the file to the game's internal structures, and a change to the physics surface's
code would need every tile baked again.

Computed once a start, as today: the road's short-wave roughness texture.

### 8.4 The stores

State per object: wanted, fetching, reading (a worker), ready, shown, dropped.

| Object | Wanted within | Dropped beyond | Basis |
|---|---|---|---|
| tile (felt) | 2,000 m of the car, nearest first, measured from the point `LEAD` seconds ahead | 2,600 m | the car must never wait for ground |
| chunk | the preset's load radius (900 m) plus 300 m fetched ahead | its unload radius (1,150 m) | as today's chunks |
| mid | 5,120 m + 1 km | + 2 km | the far field's inner radius today |
| far | 32,768 m | | its outer radius today |

**Holding.** The simulation advances only while the tile under the car and every tile
within 60 m of it are ready. Otherwise it holds: time stops, the picture stays, a line
says "loading the road ahead". At 200 km/h a tile is 17 s of driving and tiles are
fetched 2 km ahead, so holding means the network failed, not that the car was fast.

**A chunk that is late** is not a hold: its patch of the mid object stays on screen
until it arrives. The car then drives on ground that is felt right and drawn coarse.
*Flagged: on a slow line at speed this will be seen; section 9.3.*

**Order of a start.** Directory, far, mid, the tiles round the start, the chunks round
the start, then the game begins. Progress is shown as objects and megabytes.

### 8.5 Showing

- A chunk's groups are uploaded at most `SPAWN_TRIS` (100,000 triangles) a frame, as now.
- Chunk meshes are chunk-relative 32-bit floats about a reference point written in the
  object, placed by the floating origin as now.
- Mid and far objects: one entity each; its index buffer rewritten when the shown set
  changes, its transform updated for the curvature when the car has moved 100 m.

### 8.6 Contact, and everything that assumes one scene

`Sim` keeps `road: Option<Arc<RoadScene>>` for the single-file scenes and gains
`world: Option<Arc<World>>`. Obstacles are made per tile when it is read and looked up
in the tiles near the car. A rail bent in a tile is forgotten when the tile is dropped.
*Flagged.*

The audit of step 5 goes through every module that reads a scene. Expected outcome:

| Module | In the world scene |
|---|---|
| `road_view`, `junction_view`, `structures_view`, `scenery_view`, `parking` | run in the bake only |
| `stream` | not used; `world_view` shows baked objects |
| `layout`, `contact`, `incidents` | per tile near the car |
| skid marks and smoke off the road (`stream::mark_ground`) | on the felt ground; on `low`, away from roads, the drawn ground can lie up to 1.5 m under it, as the car does today |
| `sky`, `solar` | the frame's point for latitude and longitude |
| `minimap` | roads of the tiles in memory |
| `input` (kilometre readout), `telemetry`, `drivelog` | the road under the car by identity and station; no route kilometre |
| `road_course`, `course_run`, `road_records`, `road_board`, `village`, `road_eval` | off: they belong to the Tusa route |
| `rewind` | within the tiles in memory; a rewind past a dropped tile waits for it |
| `notes`, `snapshot` | position written as latitude and longitude as well |
| `--at` | a place's name from the far object, or `LAT,LON` in degrees |
| `--replay` | records the directory's checksums; refused on other tiles |
| the quality preset | chooses `low` or `full` chunks; a change shows the other set as it arrives |

Whatever is off is named in the manual.

### 8.7 Fetching and the cache

Source, first that is set: `M7_WORLD` (a folder or an `http(s)://` base), else the base
in `packaging/world.txt` (compiled in, one line, like `packaging/scenes.txt`).

Native (`ureq`, rustls):

- four download threads; 10 s to connect, 30 s per object; three tries with 1, 2, 4 s
  between; then the object is failed and tried again when next wanted;
- an object goes to `<data folder>/scenes/world/f1/<level>/<name>.part`, is checked,
  then renamed into place: a file in the cache is always whole and checked;
- a cached file is used without asking the network (its name carries its checksum);
- directories (fixed names) are asked for once a start with `If-None-Match`; without a
  network the cached copy is used and a line says the world may be out of date;
- with no network and no cache: the parking lot, and the reason on screen;
- the cache is kept under a limit by deleting the files used longest ago, never one in
  use. *Proposed: 4 GB; the Busa whole is 1.2 GB with both geometries.*

Web: `fetch` with the browser's cache. Reading an object is inflating and copying, on
the main thread there; step 6 measures the hitch.

iOS: as native; the cache is in the app's data folder. Not tried on a device in this
work.

## 9. Files, sizes and what they cost

### 9.1 The scene format, version 10 (felt, mid, far, directory)

Version 10 is version 9 (the drawing rules) followed by tagged extensions:

```
... sections of v9 ...
u8   places have start poses (1) or not (0); if 1, a pose or a 0 byte per place, as in v9
u32  number of extensions
     each: 4 bytes tag, u32 length, payload
u64  FNV-1a 64 of everything before it          (as now)
```

- A scene with no extension is written as version 9, byte for byte as today: the shipped
  scenes and their checksums in `packaging/scenes.txt` do not change.
- From v10 a byte says whether the places' start poses follow (in v9 they were whatever
  came after the bridge groups), then a `u32` count of extensions.
- A reader skips a tag it does not know. Versions 3 to 9 are still read.

| Tag | In | Payload |
|---|---|---|
| `TILE` | all | `u8` face, `u8` level, `u32` i, `u32` j; `str` area name; `f64` margin [m]; `u64` the whole area's file checksum |
| `FRAM` | all | `u8` kind (1 = tangent); `f64` lat0, lon0, Ne, Nn; 9 x `f64`: `p0`, `ex`, `ez` |
| `ROAD` | tile | `u32` count; per road, in the roads' order: `u32` the whole road's index in the area; `u8` cut marks (1 = its first sample is a cut, 2 = its last); `u32` index of its first sample in the whole road; `f64` the whole road's first and last station, its widest half formation and its first section's length |
| `LINE` | tile | not written yet (railway lines are whole): per railway line, its identity, cut marks and the distance of its first point from the whole line's start |
| `PARK` | tile | parked vehicles: `u8` kind, `f64` x, z, yaw each (for contact; their look is in the chunks) |
| `KIDS` | tile | its 16 chunks, row by row: `u64` checksum of the `low` object, `u64` of the `full`, 0 = none |
| `KIDS` | directory | its 256 far objects, row by row: `u64` checksum, 0 = no such child |

Mid and far objects are picture objects (9.2) and carry their children's checksums in
their own last field.
| `MESH` | mid, far | the picture (section 9.2) |

A road's identity is its index in the area's bake (with the area's name and checksum in
`TILE`): the same in every tile that holds a piece of it.

A file is stored as: `"M7TILE\0\0"`, `u32` 1, `u64` length, then the scene bytes
zlib-deflated (miniz_oxide). The scene's own checksum is checked after inflating and
must equal the one in the object's name.

### 9.2 The picture format (`meshfile`)

*As built in steps 4a and 5b (`crates/m7-scene/src/meshfile.rs`, version 2).*

```
"M7MESH\0\0", u32 2
u8 face, u8 level, u32 i, u32 j          the cell
u8 kind                                  0 chunk at low geometry, 1 chunk at full, 2 mid, 3 far
f64 x, y, z                              the reference point positions are relative to
u32 number of parts                      triangles stored as such, by draw group
  each part:  u8 group, u32 triangles, u32 ranges, u64 deflated length, then deflated:
              positions (9 x f32 a triangle), normals (3 x i16 a triangle: the face's),
              colours (3 x 4 x u8 a triangle, sRGB), ranges (u32 first triangle,
              u32 count, u64 cell id: the patches of a mid or far object)
u32 grids, u64 deflated length, deflated: per grid f64 ax, az, res, u8 n, u32 triangles,
              u32 skirts; then every grid's (n + 1)^2 heights (f32), every triangle's number
              (u16), every triangle's colour (4 x u8), every skirt's segment (u16) and
              depth (f32)
u32 calls, u64 deflated length, deflated: per call u8 group, u8 kind, u8 words; then
              every call's words (u32)
u32 children, u64 each                   their checksums, row by row (mid and far)
u64 FNV-1a 64 of everything before it
```

- **Triangles** where nothing smaller describes them: roads, junction surfaces, buildings,
  walls, props, parked vehicles, the shallow-water band, and the terrain's triangles that
  cross a chunk's edge (clipped) or a village retaining wall's line (cut).
- **Grids** (step 5b): a 32 m terrain piece's grid triangles that lie wholly in the chunk
  (the piece's corner, its resolution, its vertex heights, per triangle drawn its number
  and colour) and the skirts along its edges (per quad its segment and depth). The game
  draws them with `road_view::GridPiece`, the same arithmetic the terrain mesh uses.
- **Calls** (step 5b): drawing calls that make many triangles from a few numbers: a tree
  (its placed position, height, kind and index), a hillside olive or scrub clump (base,
  radius, twist, colour), a wall's masonry face (the arguments of `masonry`). The game
  runs the same functions (`road_view::Call::draw`) at the chunk's own geometry.
- **The same bits.** Drawn, grids and calls give the triangles the bake would otherwise
  have stored, positions, normals and colours to the bit (`world_bake::tests::
  objects_draw_what_the_bake_had`; the game's own chunks unchanged: a fingerprint of 60
  Busa chunks at both geometries). Nothing is placed, measured or decided when they are
  drawn.
- **Cost in the game** (`world_bake::tests::chunk_read_cost`, one thread of an M5 Max):
  reading and drawing a chunk 1.3 ms at the median, 7.8 ms at most at `low`; 3.4 ms and
  20 ms at full; on the readers' threads, not the frame's.
- **Encodings measured** for triangles (step 4a): none lossless smaller than the plain one.

### 9.3 Sizes, and what baking costs

**Baked in step 5b, with grids and calls** (the Busa, the same 1,465 and 1,466 chunks):
`low` 168 MB (median object 0.10 MB), full 372 MB (median 0.19 MB); everything with tiles,
mid and far objects 610 MB. Of full's 372 MB: grids 134, buildings and walls 92 (still
triangles), other terrain triangles (clipped at chunk edges, cut at walls, junction
surfaces) 78, calls 41, roads 15. Of `low`'s 168: grids 65, buildings and walls 50, other
terrain 39. Download for a computer on `low`: 168 + 68 (tiles) + 24 (distant view) =
260 MB for the whole Busa.

**Baked in step 4a** (the Busa area in the world frame, 1,465 S2 chunks): `low` 26.3
million triangles, 354.5 MB (median object 0.23 MB, largest 1.10 MB), baked in 39 s; full
95.6 million triangles, 1,145 MB (median 0.77 MB, largest 2.69 MB), baked in 105 s; 3 GB
of memory, an M5 Max. More than the estimate below, made from the game's own square
chunks: the cell-edge skirts, the triangles split at the cells' edges, and the frame's
grid, 4 % larger than `busa`'s (the lidar window turned in it). The rest of this section
is the estimate as it was made.

Measured for the Busa's 81 km2 with the plain encoding, on the game's 1,296 square chunks
of 256 m (an S2 chunk there is 6 % smaller):

| | `low` | full | Today |
|---|---|---|---|
| Triangles in the chunks | 19.9 million | 87.2 million | none stored |
| Chunks, deflated, all | 225 MB | 904 MB | |
| A chunk, mean | 0.17 MB | 0.70 MB | |
| To start (about 39 chunks within 900 m) | 7 MB | 27 MB | 50 MB, the whole scene |
| While driving at 100 km/h | 130 kB/s | 530 kB/s (4 Mbit/s) | nothing |
| While driving at 200 km/h | 260 kB/s | 1,060 kB/s (8.5 Mbit/s) | nothing |

Felt tiles, measured in step 3: 108 objects, 0.57 MB at the median, 2.58 MB at most, 67.7 MB
in all (the area whole: 50 MB deflated; the margins carry the rest). Estimated: mid and far
objects under 0.3 MB each.

What this says:

- Baking moves the work of building chunks out of the game: 25 ms a chunk at the median
  and up to 470 ms on this machine's core, more on an old one. It also removes the far
  field's rebuilds.
- It costs download: 4.5 times today's scene at `low`, 18 times at full, and a steady
  stream while driving through places not yet in the cache.
- Once a place is in the cache, nothing is downloaded and nothing is built.
- An old computer on a slow line is served by `low`: 7 MB to start, 130 kB/s at
  100 km/h.
- A way to fetch a whole area ahead of time ("download the Busa": 225 MB at `low`) is
  the obvious companion. *Not in this design; section 14.*

## 10. The bake and the bucket

### 10.1 A world area

`bake/spec.rs` gains

```rust
pub struct WorldArea { pub name: &'static str, pub spec: &'static Spec, pub frame_latlon: [f64; 2], pub data: &'static str }
pub const WORLD: [&WorldArea; 1] = [&WorldArea { name: "busa", spec: &BUSA, frame_latlon: [45.885, 10.842], data: "busa" }];
```

The Busa's roads, start and settings are `BUSA`'s, untouched. Its inputs are
`data/busa`'s (the same `window.json`, OSM files and lidar): nothing is downloaded and no
new input is tracked. The frame's point is `busa`'s origin, a round figure inside the
window, at most 8.6 km from its corners.

### 10.2 Baking the area in the frame

`bake_with_options` takes the frame from the area, not from `window.json`'s UTM origin.

- **The lidar.** The province's tiles are a UTM grid of 0.5 m cells; the frame is turned
  1.32° against it. Each node of the baker's 2 m grid sits at whole multiples of 2 m in
  the frame, and its value is the mean of the lidar cells whose centres fall in the
  2 x 2 m square round it: 16 on average, 14 to 18. A plain mean with no filter, as now.
  These are the nodes the game's felt ground is anchored on (`SceneTerrain::natural`),
  so the world's ground is resampled once less than `busa`'s, whose nodes lie at odd
  metres in its frame. *Built in step 2: `ascgrid::load_frame`; a cell centre is placed
  exactly every 10 m along its row and linearly between.*
- **The geographic lidar** (the coast road's: GeoTIFF pixels of 0.00002 deg, a nearest-
  neighbour copy of a 2 m UTM grid). The UTM grid is recovered as the UTM bake recovers
  it (`Mosaic::lattice`, `Mosaic::reconstruct`: the same nodes), and its nodes are the
  lidar's cells: each frame node is the plain mean of the grid nodes whose positions fall
  in its 2 x 2 m square, by the same rule. With source nodes as far apart as the frame's,
  a square holds one on average and now and then none (the frame is turned about half a
  degree against the grid there): those are holes, filled as any lidar hole. A surface
  model on the same grid takes the same nodes; otherwise it is sampled bicubically at
  them. *Built: `ascgrid::grid_frame`, `bake::input::read_lidar_geotiff_frame`; in the
  test's synthetic tile 47 of 72 865 nodes are holes.*
- **The window's corners.** The lidar window is a UTM square, turned in the frame; the
  slivers of the frame's grid outside it (4 % of its nodes at the Busa) are filled as the
  baker fills any lidar hole: the Copernicus model, with the lidar's difference from it
  carried in from the edge.
- **OSM and the Copernicus tiles** go through the frame as they do now.
- **Nothing else changes**: the route, links, junctions, structures, walls, features and
  checks are the same code on the same kind of grid.

The area is not `busa` in other coordinates: its ground is averaged over other squares,
so every fitted profile and placed object differs a little. Step 2 reports how much.

### 10.3 The commands

*As built in steps 2 to 4.*

```
m7-bake --world AREA [DATA_DIR] [FILE]       the area as one scene file
                                             (default assets/scenes/world-AREA.m7scene)
7m --bake-world FILE --bake-out DIR          everything else, into DIR/f1/ (an empty folder)
7m --check-world DIR                         the folder checked (also at the end of a bake)
m7-bake --cut-world FILE DIR                 the felt tiles alone (without their chunks' list)
m7-bake --info FILE                          a scene file or a felt tile / directory object
```

`--bake-world`, children before parents: the chunks at `low` and at full; the felt tiles
(the area's tile cells and every parent of a chunk), each listing its 16 chunks' two
checksums; the mid objects, each listing its 16 tiles; the far objects, each listing its
16 mids; the directories (level 5), each listing its 256 far objects and holding the frame,
the start, the places, the credits, the waters and the sea level. Then `check_folder`:
every object a directory reaches is there under the checksum its parent lists, of its
cell and kind, and nothing unlisted is there (shown to fail on a stray object, a missing
tile and a damaged chunk). The Busa: 2 min 17 s, 3 GB, on an M5 Max; 1.6 GB of objects
(chunks 1,500 MB, tiles 68, mid 19, far 6).

### 10.4 The bucket

```
<base>/f1/LICENCE.txt
<base>/f1/5/<token>.m7t                         Cache-Control: public, max-age=300
<base>/f1/9/<token>.<checksum>.far.m7m          Cache-Control: public, max-age=31536000, immutable
<base>/f1/11/<token>.<checksum>.mid.m7m         the same
<base>/f1/13/<token>.<checksum>.m7t             the same
<base>/f1/15/<token>.<checksum>.low.m7m         the same
<base>/f1/15/<token>.<checksum>.full.m7m        the same
```

- `f1` is the format generation: a game reads the one it knows, and an older game keeps
  working when `f2` appears beside it.
- `<checksum>` is the object's FNV-1a 64 as 16 hexadecimal digits, the one its parent
  lists. It guards against damage, not against tampering; the transport is HTTPS.
  *Flagged.*
- **Publishing** (`scripts/publish-world.sh OUT_DIR`): upload every object with a
  checksum in its name that is not there yet, read each back and compare, then upload
  the directories. A player sees the old world or the new one. Objects no longer listed
  are left; removing them is a later tool.
- **Bucket**: Cloudflare R2 (`rattonero-gt`), S3 API, read through its public address
  (`https://bricks.gt.rattonero.com`); CORS allowing `GET` and `HEAD` from any origin.
  Both are set on the bucket in Cloudflare's dashboard.
- **Credentials**: an R2 API token's S3 key with write access to the bucket, kept in a
  file on the uploading machine (mode 600, never in git) or given through the
  environment, and never printed. Objects go up with `curl --aws-sigv4`.
- **Licence**: every object carries its attribution; `LICENCE.txt` is
  `SCENE-LICENCE.md`'s text for the world (terrain: Provincia Autonoma di Trento, CC BY
  4.0; map data: OpenStreetMap contributors, ODbL; far ground: Copernicus DEM). The
  same data is already public in the `scenes-3` release.
- **Cost**: stated from the R2 price list (`docs/world-publishing.md`, 3): the Busa's
  storage inside the free allowance, and no charge for traffic.

## 11. Tests and what is reported

### 11.1 Reported (figures, no pass mark)

- The area beside `busa`: road count and lengths; height difference along every road
  (median, 95th centile, largest) and over the window; counts of trees, buildings,
  walls, props.
- Objects: count, smallest, median, largest and total size per kind, raw and deflated,
  for the plain encoding and the two others of 9.2.
- Bake time and memory.
- On this machine and on the yardstick machine: time to read a felt tile; time to read
  a chunk; main-thread time of the frame that shows one; memory on a drive across the
  Busa; frame rate on that drive beside `busa`'s at the same preset (60 a second is the
  floor).
- Download to start and per kilometre, `low` and full.
- Pictures from the same spots in `busa` and in the world, at `low` and at full,
  1600 x 900, looked at; the same after a chunk was held back (the coarse patch under
  the car).

### 11.2 Tests (pass or fail)

| Test | Passes when |
|---|---|
| S2 values | cells, numbers and tokens of 200 points (the Busa, the face edge, the poles, the date line) equal Google's library's, written into the test |
| children | every cell's four children tile it; a point on a shared edge is given to exactly one cell |
| frame | distances and bearings to 10 km against Vincenty's on GRS80, within 20 parts per million |
| same on the web | a table of 10,000 `cell` results computed natively equals the one computed in `wasm32` (under a wasm runtime if one is at hand; else reported as not run) |
| format | a v10 scene round-trips; a scene without extensions is byte-equal to its v9 file; `busa.m7scene` and `tusa-cefalu.m7scene` read as before; a picture object round-trips |
| **tile equals whole** | for every tile, at a point every 3 m of its cell and every 0.25 m along its edges: `height_near`, `ground_near`, the hits and the cover of the tile's surface equal the whole area's, to the bit |
| **picture equals whole** | every triangle of the whole area's picture that is not ground is in exactly one chunk; the ground triangles of each chunk cover its cell with no gap and no overlap (areas add up; edges shared with the neighbour vertex for vertex) |
| patches | the patches of a mid object cover its cell; of a far object, its cell |
| children listed | every child a parent lists is in the folder under that checksum; none is there unlisted |
| determinism | two bakes on one machine give the same bytes |
| drive | a recorded drive of the Busa's round trip gives the same trace on tiles as on the whole area; with tiles arriving in another order; with a tile 5 s late (the hold) |
| no building | on that drive the game's mesh builders are never called (a counter) |
| existing scenes | `7m --selftest` prints the same lines for every car; the chunk mesh hashes of `tusa-cefalu` are unchanged; the roadster's regression trace is untouched |
| fetching | against a local server: a clean start; a second start with the server off; a truncated object; a checksum that does not match; a 404 for a listed child |
| cache | the limit is kept; a file in use is not deleted |

Tests read objects from a folder (`M7_WORLD`), never the network. The bucket is checked
by hand after an upload.

## 12. Steps

1. `s2cell`, `s2frame`, the `Tangent` frame, their tests. No game change.
2. The area: the baker in the frame, `--whole`, the report beside `busa`.
3. Format v10 and the felt cut; tile equals whole.
4. The picture bake: `7m --bake-world`, `meshfile`, chunks, mid and far objects,
   parents; picture equals whole; the sizes of the three encodings.
5. The game from a folder: world terrain, stores, showing, the hold, the audit; the
   drive, the frame rate, the pictures, the times on the yardstick machine.
6. Fetching and the cache, native and web.
7. The bucket and the upload, each with the owner's word.
8. Docs, pictures, review.

Steps 1 to 4 change no shipped behaviour and can be read and merged one at a time.

## 13. For the owner to decide

1. **The cost of baking** (9.3): 225 MB at `low` and 904 MB at full for the Busa, a
   stream while driving, against 50 MB once today. Go ahead as designed?
2. **The yardstick machine**: which old computer is "playable" measured on? The
   project's budget names a 2016 laptop with integrated graphics; is there one to run
   step 5 on?
3. **The tables of a felt tile** (8.3): computed when the tile is read, baked only if
   over 50 ms on the yardstick machine. Or baked regardless?
4. **Holding** when the car outruns the felt tiles; a coarse patch when it outruns the
   chunks (8.4). Assumed.
5. **Edge tiles**: coarser ground where the lidar ends, no new lidar. Assumed.
6. **The far view as today** (no houses beyond the chunks). Assumed.
7. **What is off in the world scene at first** (8.6): the route's kilometre readout,
   timed road courses and records.
8. **Reference values for the S2 tests**: installing Google's S2 library once, in a
   scratch folder, to generate them.
9. **The cache limit**: 4 GB.
10. At step 7: the bucket, its public address, where the keys live, the upload tool.

## 14. Not in this design

The format leaves room for each; none is solved here.

- **More areas.** Each has its frame; an object of another frame is placed by a rotation
  and a shift. Where two areas meet, the later bake takes the earlier one's edge: a
  bake-time rule to be designed, with which bake owns a cell on the seam.
- **Fetching an area ahead** ("download the Busa") and showing what is cached.
- **Cube-face edges.** `(i, j)` turn there; `neighbours` returns none across one. The
  nearest is 156 km south of Riva.
- **Long drives.** The working frame is good to about 16 km from its point for drawn
  32-bit floats, as today; beyond, it has to follow the car.
- **Baking the packaged scenes' pictures** (`busa`, `tusa-cefalu`) the same way.
- **More levels for the far view** (houses and roads in simple form).
- **Removing old objects** from the bucket.

## 15. Risks

- **Size and bandwidth.** The measured figures are for a plain encoding. If no encoding
  brings full geometry down enough, full may have to stay for fast lines, or be built
  by the game as today on machines that can.
- **The picture's code run offline.** It was written to run per chunk in the game; run
  over a whole area it must not depend on the window, the preset in force or the order
  of chunks. The "picture equals whole" test and a second bake's bytes show it.
- **Coarse ground under the car** when a chunk is late (8.4).
- **The margin.** Section 6.3 gives expectations; an effect that reaches further is
  found by "tile equals whole" and costs a wider margin or one more baked value.
- **One route assumed.** 57 places in the game and the scene library ask for "road 0"
  *(counted)*. The audit may switch off more than section 8.6 expects.
- **A change of look means a new bake and upload** of every chunk, where today it means
  a new game.
- **Nobody has driven it**, and nothing here was measured on an old computer.
