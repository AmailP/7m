# The world scene's globe: design

Status: built behind `--globe`: the sphere, the grid, the tiles of the world read from
the bucket or a folder (in the cloud, on this disk), the map (pictures of the cells from
above), an area's five main names, and the jump to any tile, fetched if need be, in one
camera move down to the car. The Busa's pictures are in the bucket. Not built: the way
in and the key while driving, touch. Nothing is pushed. It extends
`2026-12-19-world-scene-design.md` (the world scene) and changes nothing in it.

Figures marked *(measured)* or *(computed)* were obtained on 19 December 2026 on an Apple
M5 Max from this branch. Nothing here was measured on an old computer, and no frame rate
was measured at all (section 9).

## 1. What is asked

The owner's words, in order:

- "work on a viewer that opens a world sphere in 3d like google earth. the coastal lines
  should be visible but very minimal. it should be zoomable. it should show our grid in
  overlay and highlight what are the tiles that are currently available. this artifact
  should be usable in game in order to jump from one place of the map to another."
- "globe lives in the game. it is tied to the world-scene scenario. it should wait for the
  world scene to be built."
- The car lands on the nearest road to the place chosen (agreed).
- "it should show the available tiles in the world and the cached ones in a different
  color, maybe use transparency?" and: "with cached i meant on disk. the difference is in
  the cloud or available locally."
- The globe is both the way into the world scene and a map opened while driving in it.
- A jump to a tile that is not on disk shows the world scene's download, then places the
  car; a click where no tile is does nothing and says so (agreed).
- "do what you can now without disturbing the other builder."
- Natural Earth's medium set, land and lakes; "maybe draw the seas and body of water in
  light blue?"
- Close in: the grid and town names, "no roads".

## 2. What it is

A view inside the game that covers the whole window: the earth as a sphere, turned by
dragging and zoomed from the whole planet down to one tile, with

- the sea and the lakes in light blue, the land pale, the coast as a thin line;
- the S2 grid of the world scene's objects, finer as the camera comes down: directory
  (level 5), far (9), mid (11), tile (13);
- the tiles that exist lit in two see-through colours: in the cloud, and on this
  machine's disk;
- a line of text saying what is under the pointer: latitude, longitude, the tile's token
  and its state.

The game holds still under it. It draws nothing of the game's scenes and uses none of
their lights or sky: every colour is the colour on screen.

## 3. What is built now, and what waits

| Part | State |
|---|---|
| The earth's data file and its reader (`m7-scene`) | built |
| The grid's lines, cell patches, lit cells (`m7-scene`) | built |
| The view: sphere, fills, lines, camera, drag, wheel, keys, readout (`m7-app`) | built |
| What exists, from the world's directories followed down to the tiles | built (`globe_world`), read in the background from the source shown; tried on the bucket: 111 tiles |
| Tiles on disk: those listed that are in the folder or the cache | built; asked again once a second while the globe is open |
| Tiles in the cloud: those listed that are not | built; driven to, they are fetched |
| When no directory can be read | **a stand-in**: the cells each world area's lidar window touches (the Busa: 104) |
| An area's five main names close in, a ring at its start, Home to go there | built |
| The map: pictures of the cells from straight above, objects of the world like the others | built (section 11); the Busa: 123 pictures, 46 MB, in the bucket since 20 December 2026 |
| Knowing which directories exist worldwide | open: section 8, point 1 |
| The jump: a click chooses a place, Enter drives there | built (`globe_jump`), for a tile on this disk; tried on the Busa from a folder |
| The jump's shot: the globe dives onto the place and hands over to the game's camera, which comes down behind the car | built (section 12); seen as stills of six moments, not yet in motion |
| A jump to a tile in the cloud | built: its ground is fetched first (Arco from the bucket: 10 s) |
| The way in: the key while driving (Cmd-G, Ctrl-G) and the touch menu's row | built (`globe::Ask`); a gamepad button is still to be named |
| The switch: this machine's bricks or the online ones | built (`world_fetch::Side`, `globe::switch_side`) |
| Touch: drag, two-finger zoom, tap, Drive there and Close | built; not tried on a touch screen |

`--globe [LAT,LON,KM]` starts with it open. Until it is first opened nothing of the globe is
made and nothing read: no camera, no mesh, no change to any run, test or self-test line.

## 4. The earth's data

**Source.** Natural Earth, 1:50 million, public domain (naturalearthdata.com): the land
(`ne_50m_land`: 1,421 rings, 58,857 points) and the lakes (`ne_50m_lakes`: 412 lakes,
53 islands in them), as GeoJSON at a fixed commit of its repository, listed with their
checksums in `tools/data-manifest.txt` and fetched by `tools/fetch-data.sh globe` into
`data/natural-earth/` (out of git, as all raw data). *(counted)*

- The land set, not the coastline set, because filling the sea and the land needs closed
  shapes; it is the same coast.
- The land has one hole, the Caspian Sea, which the lakes set does not have: it is filled
  as water.
- **Lake Garda is not in the medium lakes** (nor Maggiore, Como): at the Busa the globe
  shows no lake. *Open: section 8, point 3.*

**Everything is done at pack time**, as in the world scene: the game computes no
triangle of it. `cargo run --release -p m7-scene --example globe_pack` writes
`crates/m7-scene/globe/earth.m7globe`, which is committed and compiled into the game
(`include_bytes!`), so the globe works without a network and on every platform with no
change to any package script.

**Triangles.** Each ring is cut into triangles on the flat map of longitude and latitude,
where the data's rings are simple (Natural Earth cuts them at the 180th meridian itself),
by cutting ears, the shortest cut on the sphere first, so the coast's bays and capes are
closed by small triangles and few long ones are left inland. Then every triangle is split
(its longest edge halved, the same point from both sides, so triangles still meet corner
to corner) until no edge is over 2 degrees of arc: a flat triangle then stays within
0.97 km of the sphere *(computed: the sagitta of a 2 degree chord of 6,371 km)*. An edge
running round a pole counts by the arc of latitude it sweeps, so the ice round the south
pole is split properly.

| | Rings read | Triangles | Share of the sphere |
|---|---|---|---|
| Land | 1,421 | 80,794 | 28.8251 %, the rings' own area 28.8251 % |
| Water on the land (lakes, the Caspian) | 413 | 16,930 | 0.2869 %, rings 0.2869 % |
| Islands in that water | 53 | 702 | 0.0035 % |

*(measured, by the pack tool: the triangles' signed area on the sphere against the
rings' area by the equal-area sum over their edges.)* 173 land triangles and 2 of the
water face inwards (thin ones near the poles, 0.0015 % of the sphere together); their
neighbours cover their place twice, so the fills are drawn from both sides and nothing
shows. A first version cut ears in ring order: 1.29 million land triangles and a 6.9 MB
file; shortest cut first gives sixteen times fewer.

**Lines.** The coast is the land's outlines without the 302 edges the flat map adds (along
the 180th meridian and at the south pole); the shores are the lakes', the Caspian's and
the islands'. No piece is over a degree.

**The file** (`M7GLOBE`, version 1): the three fills (points as longitude and latitude,
two 32-bit floats; triangle indices as differences), the two sets of lines, deflated,
with the FNV-1a 64 of the whole as in the scene format. **1,498,125 bytes** *(measured)*;
the same inputs give the same bytes *(checked)*. That is more than the 0.2 to 0.3 MB
estimated when only coast lines were planned: the fills are what add it. It could be
about halved (the lines repeat the rings' points; points could be stored as small whole
steps); not done.

## 5. Drawing

One unit of the globe's space is a kilometre; the sphere's radius is 6,371 km. S2's axes
are turned in order (its z, the north pole, is up), so nothing is mirrored.

- **A camera and an image of its own**, on a render layer nothing else is on, shown by a
  UI node over the whole view (as the minimap is). 4x MSAA, for the lines. No tone curve.
- **The sea** is a sphere 3 km under the rest and the only part that writes depth. So the
  land's flat triangles never dip under it, and its depth hides the far side of
  everything else. At the earth's edge that is 0.05 % of the radius, under a fifth of a
  pixel.
- **Land, water, islands, lit cells, lines** are blended layers that share one place and
  are drawn in that order by their material's order, whatever their depth: nothing can
  flicker against anything. (The order is also the pipeline's depth bias, which lines may
  not have, so the lines are at 0 and the fills count up to them from below.)
- **Lines** are one pixel wide, a line-list mesh. "Very minimal", as asked.
- **Precision.** Positions are 32-bit floats of kilometres: 0.4 m steps at the surface,
  under a pixel at the lowest height (a pixel is 1.2 m there).

The camera is over a latitude and longitude at a height, north up, looking straight
down: from 25,000 km (the whole earth with room round it) to 1.5 km (one tile fills the
view). A point of the screen under the camera is `2 h tan(20 deg) / view height`
kilometres.

**The grid.** A cell's edge is a line of constant s or t on its cube face, a great
circle. For the cap of the sphere in view, `globe::grid_lines` gives each such line once,
across the cap's reach on each face, in pieces short enough to stay on the sphere. A
level's lines appear when its cells are 14 points wide and reach full strength at 28;
of the levels shown the coarsest is the strongest. From 20,000 km the directory cells
(272 km) are 17 points wide: the whole earth shows the directory grid and the six cube
faces' edges.

**The lit tiles.** Shown at the finest of the four levels whose cells are at least
6 points wide. A tile is in the cloud's colour (orange) or the disk's (green), both
see-through so the land, the water and the grid show under them. A coarser cell that
holds tiles is the cloud's colour with a square of the disk's colour in its middle, as
much of the cell's area as the share of its tiles that are on disk: from far away one can
see both that a place has tiles and how much of it is on this machine. (Mixing the two
colours by the share gave a brown that is in no legend; discarded.)

**The colours** are a choice, shown to the owner in pictures: space dark, sea
`#b0d6f0`, land `#f1eee6`, coast a grey blue.

## 6. Where the lists come from

`GlobeTiles { cloud, disk, sums, fetches }` holds cells of level 13 and `GlobeWorld` the
places and the areas. The view only reads them. They are filled on a thread of its own
when the globe is made (`globe::load_world`, taken in by `receive`), through a reader
(`globe_world::Reader`): the source shown (`Fetched`: `world_fetch`, a baked folder or the
bucket with its cache), or a folder (`Folder`: the bake's own use and the tests). Until it
is done the globe shows the earth alone.

**Following the lists** (`globe_world::list`): each directory is read (a small scene file:
the frame, the area's start, its places, its far objects' checksums), then the far objects
it lists, then their mids, whose lists are the tiles. Every tile listed exists; it is on
this disk when its object is in the folder or the cache, else in the cloud. Nothing is
learnt from a file's name.

- **The directories** of a bucket cannot be listed: they are found by name from the
  places the game knows to be in the world (`world_fetch::directories`;
  docs/world-publishing.md, 1.1a). So the globe shows the areas this build knows of, and
  what is around them: an area nothing leads to would need a list of the directories.
  *Open: section 8, point 1.*
- **No geometry is read.** A far or mid object lists its children at its end: its last
  140 bytes are read (16 children, a `u64` each, between their count and the object's
  checksum), of a file its end, of the bucket a range request. Nothing else of the object
  is checked. Of a download the far objects are fetched whole all the same (5.5 MB for the
  Busa, once): the game reads every one when it opens the world, and they are then in the
  cache. The mid objects' ends are asked for again every run (44 requests for the Busa).
- A far or mid object that cannot be read is noted and logged: what is under it is not
  known, and nothing is lit there.
- Places and the start are in every directory of an area; they are taken once. A place's
  latitude and longitude come from the frame the directory states.
- **Which tiles are on this disk** is asked again once a second while the globe is open:
  a drive or a jump brings tiles into the cache.
- *Tried on the bucket (the Busa, an empty cache but for 24 tiles a drive had fetched):
  2 directories, 111 tiles listed, 24 on disk, the whole run under 4 s. From a baked
  folder: 111 listed, 111 on disk.*

**When no directory can be read** (no network and nothing cached, or a folder of tiles
alone as `m7-bake --cut-world` writes): the stand-in of section 3, and the tiles' files of
the folder by their names as on disk.

**Names.** The owner: "we need much less names of places. pick only the most important
4/5 in busa". Of each area the globe names its five most important places
(`globe::important`). The bake has no figure for importance (no population), so it goes
by kind: cities, towns, the places the route's own entry signs name (`city_limit`),
villages, the rest; within a kind in the bake's order, along the route. For the Busa, of
its 38 places: **Riva del Garda, Arco** (its two towns), **Torbole, S. Giorgio, Nago**
(the three with entry signs). *S. Giorgio is there by the rule, not by anyone's choice:
a village such as Varone or Bolognano could be meant instead; a list written by hand in
the area's bake would settle it.* A place is named when a point of the screen covers
less than a figure for its kind (a choice): cities under 3 km, towns under 0.35, the
others under 0.05 (the rest under 0.02), which at the usual size is from 3,700, 430 and
60 km up. A name that would lie over another, or not wholly in the view, is left out.
Each is on a light plate, to be read over the pale land and the dark map alike. The
HUD's font is ASCII: accents are dropped. A ring marks each area's start;
a name whose text would cross a ring starts after it. Home puts the camera 14 km over an
area's start, the next area at each press.

## 7. The jump

A click on the globe (a press and release that did not drag) chooses the place under it:
a pin, and under the pointer's line the place chosen and what Enter does there. Enter
drives there; `--globe LAT,LON,KM,jump` does both at the start for the place under the
camera.

- **Where there is a tile.** On this disk: at once. In the cloud: when the source is a
  download, its ground is fetched as the world's store asks for it, and the globe says
  "fetching the ground there..." meanwhile; from a folder that lacks it, it is refused
  ("that tile is listed, but it is not in this folder"). A place with no tile: "no tile
  there: nothing to drive on". After 90 s without the ground the jump is given up.
- **First half** (`globe_jump::start`): the world scene becomes the scene if it is not
  (`world_store`), the place's latitude and longitude become metres in the world's frame,
  and the car is put there. A place more than 16 km from the frame's point is refused: an
  area's frame and the drawn positions reach that far (the world scene's design, 5.2, 14).
  The globe stays open, so the game holds still, and says "reading the ground there...".
- **Second half** (`globe_jump::land`, every frame): the world's store is asked for the
  tiles round the place; when every tile on disk within 1.5 km of it is in memory, the
  nearest road in them is taken (`Roads::street_at`) and the car goes onto it. The globe then
  comes down to the car and closes (section 12).
  The place and heading become this run's start in the scene, so the restart key comes
  back to it. With no road in reach the car stays at the place itself, on the ground.
  After 30 s without the ground the jump is given up and the car is back at the area's
  start.
- **The lane** is the game's own rule for putting a car back on a road
  (`Roads::lane`, shared with `Sim::road_reset_point`): the right-hand lane of the way the car faces, a narrow
  street's middle, 8 m clear of a road's own end (a barrier closes it). The car faces the
  longer part of the road. A tile's road is a piece of a whole one: the tile says which of
  its ends are cuts and where the whole road begins and ends, and the piece's sample is
  found by its station.
- **Why 1.5 km**: the Busa's bake has 34 km of road in 81 km2, so the nearest road can be
  far from a place in a town. The store reads 2 km round the car, so the tiles within
  1.5 km are all read. *Measured on the Busa from a folder, M5 Max: a place in Arco's
  middle, the road 546 m away, the car on it 1.5 to 3.7 s after Enter with 18 tiles read;
  a place on the road at Torbole, 3 m, 1.0 s, 23 tiles.*

## 8. Open, for the owner

1. **Knowing which directories exist.** The world scene has no index: a parent lists its
   children, and the top is up to 6,144 directory objects with fixed names. In a folder
   they are found by listing it; a bucket's public address does not list. The game finds
   its own directory from where the car starts; a globe would have to ask for all 6,144
   to know which exist. Proposed: one small root object in the bucket listing the
   directories that exist. It is an addition to the world scene's design, so it is
   raised here and not made. Below a directory nothing more is needed (section 6).
2. **The gamepad button** that opens the globe while driving.
3. **Lake Garda**: take the missing large lakes from Natural Earth's fine set (2.7 MB of
   source), or leave the globe without them and let the world's own far objects show the
   lake close in.
4. **The colours** of the cloud's and the disk's tiles, the grid's strength, the pin.
5. **The file's size**, 1.5 MB in every package: accept, or spend the work to halve it.
6. **The fifth name** (section 6): S. Giorgio by the rule; say which places if others.
7. *(Decided and done: the pictures are in the bucket, docs/world-publishing.md, 2.5.)*
8. **Pictures by the game's renderer or by this one** (section 11): the map is drawn by a
   small renderer of its own, in a fixed midday light. It matches the game's colours and
   shapes, not its sky, its shadows or the hour.
9. **The shot's figures** (section 12): 1.2 km where the globe hands over, 3 s down to
   the car, 0.45 s of fade: say if it should be slower, faster or longer.

## 9. Not measured, and known rough edges

- **Frame rate**: not measured (`--bench` opens a window, and was not asked for). The
  globe draws about 130,000 triangles (32,000 of them the sea's sphere) and 80,000 line
  pieces, with the game's scene still
  drawn under it, unseen: under the real sky Bevy 0.20.1 stops the program when no camera
  with an atmosphere is drawn, so the 3D view's camera cannot simply be switched off
  while the globe is open. When the globe is the way into the world scene there is no
  scene under it yet; while driving this has to be solved or measured.
- **The shot has not been watched in motion**: it was rendered as stills of six moments
  (the hand-over, mid-fade, the fade's end, 1.0, 1.8 and 2.5 s) and its smoothness is the
  tests' word (the camera never turns more than 3 degrees in a 200th of a second, never
  moves away from the car, keeps the car within 12 degrees of the picture's middle).
- **The game's HUD shows during the descent** (dials, the frame rate's line reading 0,
  a toast): the globe's picture fades and the HUD is under it.
- **By night the map is a day picture**: the game follows the clock, the pictures are in
  a fixed light, so after dark the shot fades from a bright map into a dark scene.
- **The lakes are two blues**: the globe's own light blue, and in the pictures the game's
  dark blue.
- **The sea is not in the pictures** (the Busa has none; the bake's sea plane is not
  baked yet either): a coastal area would show its sea bed.
- **A place in the cloud is slow to reach the first time**: 10 s for Arco from the bucket
  (the store fetches two tiles at a time), with only the words "fetching the ground
  there..." to show for it, no progress.
- **Nobody has used it with a mouse**: the pictures are offscreen renders. Drag
  directions, the wheel's pace, the keys and the click follow from the arithmetic and its
  tests, not from use; the jump was made with `--globe ...,jump`, never by a click.
- **Esc while a jump reads its ground** closes the globe; the car is then put on its road
  a moment later, having stood on the ground at the place meanwhile.
- **The restart key after a jump** puts the car at the same point on the top level: under
  a bridge or in a tunnel that is the hill above, not the road.
- **One offscreen render stalled once** (50 minutes, until stopped) among some thirty that
  took seconds, while other builds were running on the machine; not seen again, cause not
  found.
- **Touch**: built and tested with made-up touches; no finger has tried it.
- **Notes** taken over the globe leave it as it was: open, the game held still.
- **Web and iOS**: compiled for the web only as part of the usual check; not run in a
  browser or on a device.
- **Many tiles**: the lit cells of the whole world are walked on every change of view.
  Fine for hundreds; a world's worth needs them kept by cell.

## 10. Tests

`m7-scene` (`globe`): ears fill a ring (square, L, comb; either way round); split
triangles meet corner to corner; an edge round the pole is split; land, water and islands
are sorted; the file comes back as written and a changed, cut or foreign file is refused;
the grid's lines are cell edges over the view (the Busa at tile level, the whole earth at
directory level, none for a level too fine); a cell's patch covers it and faces outwards
on both kinds of face; an inset covers its cell once; the committed earth file has the
land's and water's areas, Rome on land, the mid Atlantic not, the Caspian and Lake
Superior as water, no triangle over the limit and no coast along the 180th meridian.

`m7-app` (`globe_world`): the children at an object's end are the ones its whole reader
gives, and another count, a cut file and another kind of file are refused; a folder is
listed through its directories (a far object not there is noted, a tile under another
checksum is not on disk, a file nothing lists is not counted), with the places and the
start at their latitude and longitude; two directories of one area give its places once.

`m7-app` (`globe_jump`): the words for a position are read back by `--at`'s reader; with a
baked world (`M7_WORLD`, else skipped): a jump to a place near the Busa's start becomes
the scene and the place in the frame's metres, the tiles within reach are read, the car
lands on asphalt, parallel to the road, right of its middle, and over a grid of places no
landing is within 8 m of a road's own end; a place beyond the frame's reach is refused.

`m7-app` (`globe`): only a tile on disk is driven to; a point picked and put back is the same point, and a place past the
earth's edge is nowhere; places are named by kind and kept apart, and step aside for a
ring; a folder without a directory gets the stand-in; the stand-in is the Busa's 104 tiles; the option's values; the middle
of the view is the place under the camera, east is right and north is up, a hundred
points are a hundred times a point's kilometres; what is shown at each height; lit cells
share out cloud and disk; tiles on disk are named by their cells.
`m7-scene` (`topview`), `m7-app` (`globe_top`, `globe_shot`): sections 11 and 12.

## 11. The map: pictures from straight above

(As it was until 28 December 2026. The bricks of today carry no such pictures; section 13 is the map in their place.)

The owner: "can you do ortho pictures from above and use them in the map?" Taken to mean
pictures of our own baked world, not aerial photographs (those would be a download and a
licence to clear).

**What a picture is** (`m7_scene::topview`). An S2 cell seen from straight above, 512 by
512 pixels over the cell's own (s, t) square, so a cell's children are its quarters and a
cell's patch on the globe takes its picture with plain 0 to 1 coordinates. A tile is
about a kilometre: 2 m a pixel. Where nothing is drawn the picture is see-through and
the globe's land shows.

**How it is drawn.** By a small renderer of its own, with no window and no graphics card
(the same bytes on every machine): each triangle of the tile's chunk objects, the
objects the game itself draws, is put on the cell's (s, t) through the world frame, and
at each of 2 x 2 samples a pixel the highest one wins. So the picture has the ground's
colours, the roads and their paint, the roofs, the trees. A triangle's colour is its
corners', shaded by its slope against a light from the north-west, 45 degrees up, level
ground staying as the palette has it (the map makers' convention; a choice). Left out:
lamps, verge tufts and the shallow-water band. The lakes' surfaces come from the far
object over the tile, with the same highest-wins rule, so the shore is where the ground
rises out of the water. Full geometry is used where the tile lists it (roof ridges and
more trees than at `low`).

**The levels.** Tiles are drawn; a mid cell's picture is its tiles' side by side, each
made a quarter the size; a far cell's is its mids' the same way. The globe shows the
finest level whose cells are at least 256 points wide on screen (a picture is then
between half and twice its own size), and the far ones from 64 points: at the usual size
tile pictures below 5.9 km, mid pictures to 23.6 km, far ones to 377 km. They are
read in the background as they come into view and 64 are kept. Over a picture a cell on this disk
keeps its green as a 1.5 point edge only.

**Where they are.** The owner: "map pictures go into the bucket." They are objects of the
world like the others: beside those of their level, named by their own checksum,
`<level>/<token>.<checksum>.top.m7p`, so a picture never changes under its name and is
checked as it is fetched. Which there are, a list says: one for each directory, of the
pictures of the cells in it, under a fixed name beside the directory,
`5/<token>.top.m7l` (asked for once a run, as the directory is). `7m --bake-world` makes
them at its end; `7m --bake-top DIR` adds them to a folder baked before and removes the
ones that are not its own; `7m --check-world` checks every picture a list names and takes
any other for a stray; `scripts/publish-world.sh` uploads them with their levels and the
lists with the directories. The files: `M7TOP` (the cell, the size, the pixels as
differences along each row, deflated) and `M7TOPS` (the directory's cell, then each
pictured cell and its checksum), both ending in the scene format's checksum.

**On the globe** a picture is read on one of three threads of its own, from the folder or
fetched into the cache, when its cell comes into view; it appears when it is there. Tiles
in the cloud have their pictures too: the map shows what is there before it is fetched.
Over a picture a cell keeps its colour, the disk's or the cloud's, as a 1.5 point edge.

*Measured on the Busa (M5 Max): 110 tile pictures 43.0 MB (0.39 MB each on average),
12 mid 3.0 MB, 1 far 0.2 MB, all in 4.9 s; one tile has nothing to draw. A tile at full
geometry: 16 chunks, 1.46 million triangles, 0.56 million of them seen, 0.32 s (at
`low`: 0.43 million, 0.18 s). The same bake twice gives the same bytes (tested).*

A chunk stores its ground, trees and masonry as records of what to draw (meshfile
version 2); the bake draws them into triangles with the game's own functions
(`world_bake::expand`) before picturing them, and stops on a record it does not know.
From the Busa's version 2 objects the pictures come out the same sizes as from version 1.

`cargo run --release -p m7-scene --example top_show -- FILE.m7p OUT.jpg` writes a baked
picture as a JPEG to look at.

## 12. The shot of a jump

The owner: "when click enter can you zoom into the map and do an effect like you slide
into the car? like a single camera shot from top to the back of the car".

Two cameras make one move (`globe::shot`, `globe_shot`). The game holds still
throughout.

1. **The dive**, on the globe's camera. Its height shrinks by the same factor every
   second (9 times: from 14 km to the end in 1.1 s, from the whole earth in 4.4 s) down
   to 1.2 km, while it slides over the place chosen and then, once the car has its road,
   over the car. It waits at 1.2 km only if the car is not placed yet or the ground
   round it is not drawn (the world view's own "nothing is waiting"), 6 s at most.
2. **The hand-over.** At 1.2 km the game's camera is put straight above the car, north
   up, with the globe's field of view (40 degrees): the two cameras then see the same
   ground at the same size, the map's picture on the scene it was drawn from. The
   globe's picture fades out over 0.45 s while both come on down together. 1.2 km is
   where the chunks drawn round the car (900 m) fill the view.
3. **The descent**, on the game's camera, 3 s. Its distance from the car shrinks on a
   curve of its logarithm that starts at the dive's rate (so the zoom neither stops nor
   jumps at the hand-over; from rest after a wait) and ends at rest. From 0.6 s on it
   swings from above to where the player's own camera stands (the chase camera behind
   the car, usually; any camera does), looking at the car, its upright turning from
   north to that camera's; over the last 1.2 s it is eased onto that camera exactly.
   The field of view goes from the globe's to the camera's with the swing, and the fog
   is thinned for the height as the game's top-down camera does.

At the end the globe closes and the game goes on from the camera it would have had. Esc
during the shot closes the globe at once; the car is on its road all the same.

`M7_GLOBE_HOLD=S` stops the descent S seconds in and keeps it there, for pictures of a
moment (`--globe LAT,LON,KM,jump --screenshot`; `--time` gives them a daylight).

Tests (`globe_shot`): the distance comes down without a stop or a jump and starts at the
rate it is handed; the camera starts straight above, north up, east right, and ends on
the game's camera exactly; the way down is smooth and keeps the car in view; a camera
inside the car is an end as good as any. (`globe`): the dive comes down at its rate and
slides over its target, the short way across the 180th meridian. (`topview`): the
highest thing is seen and level ground keeps its colour; slopes are lit from the
north-west; the file comes back and a parent is its children side by side.
(`globe_top`): the level follows the zoom; with a baked world, every tile is pictured,
the levels above are their children's, and a second bake writes the same bytes and
removes an older picture.

## 13. The map, drawn in the game (30 December 2026)

Since the globe reads the bricks of format v12 it had no pictures: the two bakers write none, and a picture baked from both
folders would mix the map's data with the heights' in one file. Now the game draws the map itself, in memory, from what the
bricks hold. (Tried first and given up: the game's own far mesh on the sphere. Its 256 m cells are rough from above, and it has no roads.)

**What is drawn.** A picture for each level-9 cell, from the coarse model's heights (every 2 arc seconds, about 60 by 43 m here), and for
each brick, from its heights every 16 m, gone over into the coarse ones where they end. The light is that of section 11, from the
north-west, 45 degrees up, on the small forms and the large ones together. Lakes are the far maps' outlines, the sea where the
heights have it. The roads, streams, rails and houses are one mesh, made for the height, so that a road keeps its width on
screen; in a tunnel it is paler.

**Two looks**, chosen by a plate: dark, with the game's ground colours, and light, with the globe's own pale ones. The earth round
the map changes with them. It starts dark. No key: decided by the one who asked for it.

**When.** Only what is in view, nearest the middle first, on half the machine's threads (8 at most). A cell stays a square
until its picture is there, which then comes in over 0.3 s as the square goes. The pictures are as large as the screen can show them; those out of view go
when all take more than 128 MB.

**Choices by eye**, with no source behind them: the palettes, the widths of the roads, the heights from which each thing is
shown, how strong the relief is.

*Measured in one sitting, on the build before the review (M5 Max, both regions, the camera flown from 900 km to 5 over Arco, along the lake, to the coast; no vsync): at 1600x900 on the way
down the middle frame took 6.6 ms, 5.8 with the squares alone; at 3840x2160 10.8 and 9.5. Single longer frames, to 58 ms, came in both.
At 23 km over Arco the map asks an online side for 3.1 MB beyond what the globe's lists read.*

**Not there yet.** Woods the map does not have; roads outside the baked map, and short pieces of some at its edge. The areas' limestone ends
in a straight line where the area does. No browser has shown it: the browser's version reads no
bricks. If it ever does, a picture is drawn on its one thread, 75 to 240 ms each on the M5 Max, and holds the frame for so long.
