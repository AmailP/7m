# Real roads

Besides the parking lot there is one real-road scene, on the SS113 on the north coast
of Sicily:

- `tusa-cefalu`: the whole SS113 from Castel di Tusa to Cefalù, 29.0 km between the end
  barriers (the straight-line distance is about 25 km), through Finale, Pollina's coast,
  Sant'Ambrogio and the Cefalù through-road with its tunnel and roundabouts, over the
  Viadotto Tusa, Ponte Pollina and Ponte Arancio. You start at Castel di Tusa in the
  right-hand lane facing west (towards Cefalù).

A second scene, still in the making, is in the world too: `busa`,
the plain at the head of Lake Garda between Riva del Garda and Arco (see
[The Busa](#the-busa-in-the-making)).

It is built from map data by a baker and driven as scene bricks, in the world scene:
`7m --scene world --baked-url DIR`, or `7m --scene world` with the bricks in
`assets/world/v11`. `--at STATION|TOWN` starts at a station (metres along the route) or at a
place name (prefix, e.g. `--at Finale`), facing west. On a road scene the HUD's top right
shows the scene, the kilometre along the route, the distance to the town at the end of
the route ahead and the next place.

**Getting the scene data.** A clone has the small inputs (`window.json`, `ortho.json`, the
OpenStreetMap extracts, the feature files and the orthophoto measurements); the elevation
data is fetched with

```sh
tools/fetch-data.sh --dry-run all   # what is missing, from where, how big (no network)
tools/fetch-data.sh all             # or tusa-cefalu
tools/fetch-data.sh --check all     # verify what is on disk (no network)
```

Every file is listed with its size, SHA-256, source and licence in
`tools/data-manifest.txt`; the script skips files already there, checks each download
against the manifest, never deletes anything, and ends with the bake commands.

- Copernicus GLO-30 elevation model, 4 tiles, 83.6 MB: downloaded
  from the public open-data bucket `copernicus-dem-30m` on AWS (no sign-in). Credit:
  "Contains modified Copernicus DEM data, © DLR e.V. 2010-2014 and © Airbus Defence and
  Space GmbH 2014-2018, provided under COPERNICUS by the European Union and ESA".
- Ministry lidar (DTM and DSM first return, 2 m), 52 tiles, 208.2 MB: CC BY 4.0, credit "Ministero dell'Ambiente e della Sicurezza
  Energetica — Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar)". The
  Ministry offers them only through its interactive download application
  (https://sim.mase.gov.it/pst/), so they cannot be fetched by the script: download the
  zips there (the script prints which tiles) and pass them with
  `--lidar-archive FILE_OR_FOLDER`, or pass an archive of the tiles by URL if the
  project publishes one. Checksums are verified either way.
- Optional, off by default: `--with-ortho` fetches the orthophoto tiles (218 tiles,
  21.0 MB) from the Sicilian regional map service. They have no stated licence: a
  measuring reference only, never to be committed or redistributed. The bake does not
  need them (it uses `crates/m7-scene/measurements/<scene>.txt` and gives the same bytes).
- Never fetched: `dem_2m.tif` (regional model, licence not cleared; only for
  `--compare-sitr`).

All in all 291.8 MB, without orthophotos.

**Baking.** The raw data goes in `data/tusa-cefalu/` and, for the lidar, `data/ss113/mase/` (the
folder of a removed early test scene; not in the repository):

- `window.json`: the window, its origin and where the inputs are (see its `terrain`
  section; `tusa-cefalu` reads the lidar tiles from `../ss113/mase/` and needs the tiles
  covering 13.98-14.30 E, 38.00-38.04 N there).
- `mase/dtm/*.tiff` and `mase/dsm_first/*.tiff`: the lidar terrain model (bare earth) and
  surface model (first return) from the Ministry of the Environment's national geoportal
  (Ministero dell'Ambiente e della Sicurezza Energetica, Geoportale Nazionale; Piano
  Straordinario di Telerilevamento, flown 2008), downloaded with its "Download Banca Dati
  PST" service (https://gn.mase.gov.it/portale/distribuzione-dati-pst), 2 m grid. Tiles are
  named `sicilia_140_C<LAT><LON>_0202_DTM.tiff` / `..._DSMFirst.tiff`, where `<LAT>` and
  `<LON>` are the tile's south-west corner in hundredths of a degree (`C38001402` = 38.00 N,
  14.02 E); each covers 0.02 x 0.02 degrees in 1000 x 1000 pixels (WGS84 longitude /
  latitude, -9999 = no data). Put the tiles that cover the window in the two folders (more
  do no harm: the baker reads only those touching the window, 4 of each here).
- `osm.json`: OpenStreetMap ways and nodes (Overpass JSON with geometry; an optional
  `osm_extra.json` adds more).
- `ortho/*.jpg` (optional): orthophoto tiles (AGEA 2019, via the regional map service),
  used only as a measuring reference for road widths, the ground cover, the junction
  islands, river beds and terraces; they are not copied into the scene or distributed.
  What the bake measures on them is kept in the repository in
  `crates/m7-scene/measurements/<scene>.txt` (measurements only, no pixels: per road
  cross-section the asphalt's extent in 0.2 m steps, per 4 m cell a colour class, per
  probe point or island a yes or no), so a bake without the tiles gives the same bytes.
  With the tiles a bake checks its measurements against that file and reports how many
  differ; `--write-ortho-cache` rewrites it (with `--region`, the region's own section)
  and `--no-ortho` bakes from it even with the tiles there.
- `dem_2m.tif` (optional): the regional SITR 2 m model, used only for
  `m7-bake --compare-sitr` (a comparison report); it does not go into the scene.
- `data/panorama/copernicus/` (the `panorama` key of
  `window.json` can point elsewhere): the Copernicus GLO-30 elevation model tiles
  `Copernicus_DSM_COG_10_N{37,38}_00_E0{13,14}_00_DEM.tif` (1 x 1 degree, about 30 m,
  deflate-compressed GeoTIFF, sea = 0). They give the distant scenery (the Madonie and
  Nebrodi up to about 1,900 m, the headlands, the Rocca di Cefalù) out to 32 km from the
  scene, and fill the lidar's holes. Without them the scene has no panorama.

The raw data can live outside the checkout: the baker takes the data folder as its
argument, and the paths in `window.json` are relative to it (the panorama is looked for in
`../panorama/copernicus/` beside it). Keeping one folder with a subfolder per scene, and
linking the checkout's `data/` folders to it, lets every branch bake the same inputs
without network access. The small files tracked in git (`window.json`, `osm*.json`,
`ortho.json`) stay the reference; copy them there when they change. The baker compares the two
and stops if one differs or is missing, naming it: `--own-inputs` bakes from the folder's own
files, for a trial with an edited map. Files `window.json` lists under `osm_content` (the
Busa's, Etna's) are held to those checksums too: to bake from an edited one, take its line out of
the folder's `window.json` as well. The checkout's own `data/NAME` is taken as it is, edited or not; with
`--watch` the comparison is made at the start only.

After a bake into scene bricks, `m7-bake --scene NAME DATA_DIR --count-buildings BRICKS_DIR`
sets the map's buildings against the bricks', brick by brick: mapped, outside the baked window,
left out for a reason (a landmark stands for it, it is under 3 m2, or its outline is not closed),
missing, in a brick the folder does not have, drawn, and drawn without being mapped (from the
lidar). It ends with an error that lists the missing ones with their places, or that says how many
belong to absent bricks. A building counts as found when any piece of it is drawn; the bake's own
report gives the area each cut leaves. `--but WAY,WAY` names those known to lie on a road whole: on the coast 1088983379,
a 30 m2 hut. A building mapped as a relation (an outline with courtyards) is neither baked nor
counted.

The lidar tiles are geographic, but their pixels are a nearest-neighbour copy of a 2 m
UTM grid; the baker finds that grid and uses its nodes, then resamples to the scene's 2 m
grid (ETRS89 / UTM 33N). The terrain in the scene is modified from the source: resampled,
with the roads, junctions, embankments and cuttings carved in.

Then

```sh
cargo run --release -p m7-scene --bin m7-bake                         # data/tusa-cefalu -> assets/scenes/tusa-cefalu.m7scene
cargo run --release -p m7-scene --bin m7-bake -- data/tusa-cefalu out.m7scene --views views/
cargo run --release -p m7-scene --bin m7-bake -- --info assets/scenes/tusa-cefalu.m7scene
```

`--views` writes orthophoto crops with the baked road edges, guard rails and railway on
top, for checking; `--compare-sitr` adds the lidar vs SITR comparison to the report (and,
with `--views`, a difference map). The bake takes
about a minute and 5.2 GB of memory (the lidar of the whole 27 x 5 km window at 2 m);
it is deterministic (same input, same bytes) and prints a progress line per stage and
what they found and decided. The game
drives the scene bricks cut from it ([Chosen bricks](#chosen-bricks)); the tests read the file, in
`$M7_SCENES/` or `assets/scenes/`. The only scene-specific settings (road number, the two end
points or the length, the start, how far the side roads are drivable) are in
`crates/m7-scene/src/bake/spec.rs`; everything else follows from the data by rules. Where
the road number has a gap in OSM (an unnumbered bridge or a through-town section), the
route continues along roads of the same class, taking the smallest change of heading at
each node (straight through roundabouts), until the number resumes.

**What is in it.**

- *The roads.* The route is the chain of ways with the road number (where the two
  directions run apart, the midline with a hatched median); each link and side road
  joining it within 260 m of path is a ribbon of its own (one-way, lanes and names from
  OSM). Each is a smooth ribbon fitted to the OSM line, with its height profile from the
  terrain model, widths measured on the orthophoto, 2.5 % crown and up to 7 %
  superelevation in bends, a gravel verge 4 cm below the asphalt edge, and cuttings and
  embankments blended into the terrain (near vertical behind retaining walls).
- *Junctions.* Where ribbons meet, one continuous paved surface (a baked raster: the
  ribbons' asphalt joined with corner fillets, heights blended between them), the islands
  it encloses (kerbed where the orthophoto shows no asphalt, hatched otherwise), each
  ribbon's lines clipped by the others (broken across junction mouths), stop and
  give-way lines where OSM tags them. The car drives on exactly the surface that is drawn.
- *Bridges, culverts, tunnels.* Bridges where OSM tags one or the lidar sees a deck: the
  first-return surface stays at road level while the bare ground drops more than 1.5 m
  below it, for 6 m or more (2 to 5 m is a culvert): a deck with parapets, piers and
  abutments over the real valley floor (drive off the deck and you fall to it). The deck
  is at the height the surface model shows it (the profile runs straight over the bridge
  from where the road meets the ground); under every deck and motorway viaduct, where the
  bare-earth model still holds the deck over a valley it is removed and the ground filled
  in from the valley around it, and a river or stream crossing under it gets a bed that
  never rises towards the sea. River and stream beds are dry gravel (the torrents here
  run only after rain). Tunnels where OSM tags one: a bore with lights and portals, the
  hill on top. The motorway's viaducts and tunnel portals nearby are scenery.
- *Surface.* A seeded roughness (ISO 8608, at the class A/B boundary, IRI about 2.6 m/km, plus
  a short-wave texture and repair patches), the same for the physics and the picture;
  `--road-roughness K` scales it (0 = glass, 1 = as baked). Paint has a little less grip,
  the verge and the ground less.
- *Around the road.* Guard rails where the ground drops away, retaining walls where the
  terrain model shows a near vertical cut face, buildings and walls from OSM (heights from
  tags, else from the lidar surface model, else defaults; pitched or flat roofs, solid)
  plus a few clearly rectangular raised roofs the lidar shows that OSM lacks, land cover
  and trees: trees and shrubs where the lidar canopy height is over 3 m / 0.7 to 3 m, the
  kind from the OSM land cover (orchards in rows, reeds on wetland); the scatter is
  drawn on cells fixed in the scene's frame, each with draws of its own, so two bakes
  whose data covers a place plant the same trees there; milestones and stop / give-way signs facing their traffic, the
  coastal railway (a smooth design profile on its own cut-and-fill formation, masonry
  arch and plate girder bridges, tunnel portals with the road held by a retaining wall
  where it runs close above a portal's approach, sleepers, masts and wire), landmarks
  digitised from the orthophoto and lidar (Torre Selichente, Camping Lo Scoglio, the
  castle tower and bastion, islets, a breakwater, fishing boats), minor roads (drawn
  only), concrete barriers at the ends of the
  drivable roads. Parked period vehicles (city cars, vans, 1970s two-door saloons, 1980s three-door
  hatchbacks, a few of their raised 4x4 sisters, and boxy two-door sports saloons, sixteen paint colours, all to realistic
  dimensions) stand at the kerb of the village streets and of the main road through the
  towns, a few on squares and quays along a wall, and single ones in lay-bys of the open
  road (127, densest in Castel di Tusa and Cefalù):
  placed by the game from the baked data (the same every time), solid like the walls, never
  in a driven lane, at a junction, on a bridge, in a tunnel, at a level crossing or on
  ground steeper than 12 %; drawn in one mesh with the buildings on `low`. On `medium` and `high`, wall faces near the car are coursed masonry
  (stone tones, a grey top course, damp stone at the foot) and the verges have dry grass
  tufts, small shrubs and white delineator posts every 50 m where there is no guard rail
  (drawn only, like the signs: the car passes through them). Axes as in the lot: X east, Y up, Z south, metres from the origin in the
  scene file.
- *Places.* Towns, villages and hamlets within 1.5 km of the route, Torre Selichente and
  Camping Lo Scoglio, with their station (HUD readout, `--at`, e.g. `--at torre`,
  `--at camping`; the camping's start is on its access lane above the pitches). Both have
  a drivable lane off the SS113: the camping's asphalt lane down along the pitches and
  Torre Selichente's gravel drive to the tower's forecourt.
- *Panorama.* Beyond the lidar, the Copernicus model to 32 km: drawn as a low-poly far
  field (64 m cells to 5 km from the car, 256 m beyond), coloured by land cover inside
  the scene and outside it as the baker colours land nothing maps (scrub with patches of
  wood and dry grass, rock where steep; all of it bare rock above 2,000 to 2,500 m), fading into the horizon haze (exponential
  distance fog, next to nothing within a few hundred metres) under a gradient sky (deep
  blue overhead, pale and a little warm at the horizon), a sea plane to the horizon
  and the earth's curvature approximated (land lowered by d^2 / 2R, R = 6371 km / 0.87
  for refraction; the sea stays flat). No physics there.

**Streaming.** A road scene is drawn in 256 m chunks built on worker threads within
900 m of the car (dropped beyond 1150 m) plus the far field, which is rebuilt in the
background with holes exactly where chunks are shown; trees, buildings and props have
visibility ranges. Everything is drawn relative to a render origin that follows the car
(moved in 256 m steps when the car is 1 km from it), so the GPU never sees coordinates
over a few kilometres even 14 km from the scene origin.

**Limits.** The terrain model is 2 m lidar from 2008: newer earthworks are missing and
the vegetation is the 2008 canopy (sparser than the 2019 photos in places). Its heights
sit about 0.5 m below the regional SITR model (no datum shift applied; which one is right
is not settled). Widths are an orthophoto estimate; road positions are the OpenStreetMap
lines, not surveyed (in places about 1 to 2 m off the asphalt in the photo). Which spans
are bridges and which walls retain a cutting is inferred from the lidar (no survey of
structures); piers are evenly spaced; buildings the lidar finds are boxes from a few
planar roofs, and many small or tree-covered buildings are missing. Junction lines follow
simple rules (no lane arrows); zebra crossings only where OSM has a crossing node on a
modelled road; speed limits are OSM's where tagged, else the general 50 / 90 km/h rule
at the town limits; pavements are drawn only (the car does not feel their kerb). Cones and
the lot's obstacles exist only in the lot; the self-test runs in the lot.
The ground under a deck is the lidar's interpolation there (or a smooth fill where it
kept the deck), not a survey; river beds are drawn dry wherever the photo shows gravel,
with no water. `tusa-cefalu` in particular: the clearance under Ponte Arancio is about
14 m (up to 22 m), Ponte Pollina 7 m and the Viadotto Tusa 8 m (from the lidar deck to
the valley floor); where ribbons of different heights meet in its town junctions the
paved surface is smoothed to at most about 8 % between them, and next to the small
bridges at the Castelbuono junction a patch border still has steps of up to 1 cm per 2 cm
(the 3 km scene: under 2 mm).

**Attribution and licence.**

- Terrain: Ministero dell'Ambiente e della Sicurezza Energetica — Geoportale Nazionale,
  Piano Straordinario di Telerilevamento (lidar), CC BY 4.0. Modified: resampled to the
  scene grid, roads carved in.
- Roads, railway, coastline, buildings, land cover: © OpenStreetMap contributors (ODbL)
- Road widths and ground types: measured on the AGEA orthophotos of 2019 (20 cm), shown by
  the map service of the Regione Siciliana (SITR). No part of the pictures is distributed.
- Panorama and lidar hole filling: "Contains modified Copernicus DEM data, © DLR e.V.
  2010-2014 and © Airbus Defence and Space GmbH 2014-2018, provided under COPERNICUS by
  the European Union and ESA". Modified: resampled to 60 m, shifted by the median
  lidar - Copernicus difference, blended into the lidar.
- Colours of the ground, sea and hills were checked against Copernicus Sentinel-2
  imagery (2025), which is not copied into the scene: "Contains modified Copernicus
  Sentinel data 2025".
- The baked scene files (`*.m7scene`) are databases derived from OpenStreetMap and are
  offered under the Open Database License 1.0, with the credits above; see
  [SCENE-LICENCE.md](../SCENE-LICENCE.md). The game's code keeps its own licence (see the [README](../README.md#licence)).

## Drivable villages

A scene spec can name drivable areas (`Spec::areas`: a place, a radius and the
`landuse=residential` polygons there, grown by 25 m). The baker then builds every
connected street inside them, the streets leaving them up to their next junction and
a single stretch of street (one OSM edge) joining two kept streets outside them, as a ribbon of its own (`RoadKind::Street`: residential,
service except driveways, unclassified, living streets, pedestrian ways open to vehicles),
with junction patches where streets meet. A piece under 10 m (OSM often maps a street's
last metres to the road it meets as a way of its own) is built as the end of the street
it finishes; the bake report's "pieces under 10 m" lists each one and what became of it.
Widths come from the OSM `width` tag, else the
orthophoto asphalt, else a default by class, at least 3 m where the facades leave room,
moved away from a facade that crowds one side and narrowed (never under 2.2 m) where both
do. Stone setts (`surface=sett`, `paving_stones`, `cobblestone`: the baker's
`surf::STONE`) have lower grip (0.85) and are one paving of granite setts laid in fans
(`m7_scene::setts`), which the tyres meet stone by stone and the picture draws on the
same stones, in junction patches too: a patch is drawn in the surface felt there
(`SceneTerrain::surface_near_model`), the fans running on with the street they belong
to. The scene file says only where the stone is; the paving itself is the game's, so a
scene baked before it shows it too. Pavements are
12 cm kerbs (3 cm chamfer) felt by the tyres and the same in junction patches. Footways and steps that open onto a street get bollards; short
street bridges (under 15 m) are built as culverts; railway bridges over the streets are
drawn as decks with the clearance measured from the lidar (rail level along the track
minus the street beside the deck, minus a 0.9 m deck: 2.6-4.5 m in Castel di Tusa), the
ground under them lowered to the street and the embankments beside them shaped as clean
banks. Features the map lacks are digitised by hand from the orthophoto and the lidar in
a small spec (`bake/digitised.rs`): squares and car parks (paved at the lidar level,
lighter paving, joined to the street without a step; `setts: true` paves one in stone
setts (`paint::SETTS`), the same paving as a stone street's with its fans running north,
drawn and felt as stone off the streets' asphalt, up to a street's last point: the station
yard and the parking square by Via Littorio), the seafront parapet and the
harbour jetty; dry-stone terrace walls are found on the hillside in the lidar ground. Scene file format v4 carries the kerbs,
surfaces and patch kerbs, v7 the squares paved in setts (a game that reads only up to v6
refuses a v7 file), v8 the lakes and ground above 605 m (see [The Busa](#the-busa-in-the-making)),
v9 the drawing rules the scene was baked for (`Scene::drawing`: the baker writes the scene's
`Spec::drawing`, `DRAWING_TOWN` for every scene since scene pack 6; the game draws a
scene of `DRAWING_TOWN` with the Cefalù town work's look, `scene::town_look`, and reads a v8 file or older as drawn before it, so scene pack 3
keeps its look); the game still reads v3 files, and `m7-bake --info` prints the rules.

Status for `tusa-cefalu` (Castel di Tusa, 39 streets, 5.5 km): the bake is
deterministic and leaves the SS113 outside the village unchanged (to the bit). Streets
that share an OSM node share one pinned height; junction surfaces have no step over 11 mm.
No street ribbon enters a building footprint (the carriageway moves away from a facade,
then narrows, never under 2.2 m; a footprint that still reaches onto a road is cut at the
road's edge, in every part of a scene); the SS113 through the village is narrowed to the
facades where it ran into them. Houses are seated: the ground under a footprint, the
strip to the street and gaps under 6 m between two houses are cut to the street's level.
The ground beside a street meets its edge (no bank over it, no shard where it passes the
SS113 at another height); steps between roads and the village's cuts and fills of 1.5 m
or more stand behind retaining walls. The headless street drives
(`cargo test --release -p m7-app village_ -- --ignored`: 78 drives, 11.8 km, and a 4.4 km
tour in six legs: SS113 - harbour - up the hill - lower town - SS113, then the old
centre: Via Stazione, the service street under the old town, Via Littorio, Via Alesa,
Via Messina, Via Castello to the castle and Via Turrisi; the car is turned round at each
dead end) are clean: no contact, no wheel
off the paving, no underbody contact, every metre of every village street driven (no
exemptions). Where a hairpin is tighter than the car's turning circle (12.4 m kerb to
kerb) the test driver turns the way a driver does: it stops, plans a sequence of
reversing and forward arcs on the scene's paving and obstacles (a hybrid A* over the
car's poses, 0.15 m and 5 degrees, at full and half lock and straight), drives each at
walking pace and carries on (Via Tusa twice, Via
Turrisi, Via Messina); the loop street's turnaround is paved to the orthophoto's
asphalt. The terraces round the village are long dry-stone walls following the lidar's
risers along the contours, their benches planted with olive and citrus rows; steep shaped
faces beside the streets stand behind retaining walls. Looks: terracotta roofs (some
tan-brown, flat grey only on large blocks), washed walls, grey-brown stone for the castle
ruin on the headland (no roof, lidar height) and historic buildings, grey-beige pebble
beach with dark grey rocks at the points, railway overhead masts; the colours were first
chosen from the orthophoto and lidar. Since then the hillsides along the whole route are
a darker olive-and-scrub green on slopes (flat fields by the road stay lighter), with dry
ochre patches, a hint of terracing as pale bands along the contours, and many more olive
crowns and scrub cushions (not on `low`); the shore-side houses of Castel di Tusa are
drawn about a storey taller (not on `low`); long blocks in every town read as rows of
house fronts in cream, ochre, pale yellow, white and pink, with stepped eaves and part of
them under terracotta gables (on `low` one palette colour per block). Where lanes overlap
(km 11.6's fan off the shared deck) only the outer edge of the paved union keeps a line,
and the tyres feel paint only where it is drawn; the grass gore between diverging ramps is
edged by the asphalt.

The baked scenes and the raw data are kept out of the repository (`/data/` and
`/assets/scenes/` are git-ignored). The release packages carry the scene bricks
(`packaging/bricks.txt`, `scripts/fetch-bricks.sh`). The scene files they are cut from
(`tusa-cefalu` and `busa`, both baked from the same commit), which the tests read, are
published on the project's GitHub releases page;
`packaging/scenes.txt` names them and its SHA-256 sums, and `scripts/fetch-scenes.sh`
downloads them into `assets/scenes/` (it never overwrites a scene you baked yourself).
Each scene file also has an `fnv1a` line there, its own checksum (the file's last 8
bytes). A new pack adds these lines with its
SHA-256 sums (`packaging/scenes.txt` says how; a test checks every file has one). The
raw lidar and orthophoto data are not published. The attribution also appears in the
game's help overlay (H), in the scene file and in `SCENE-LICENCE.md`.

A scene's bricks (`7m --bake-world ... --world-format v11`) can also be one file, a zip
that the world scene reads as it reads their folder: `7m --zip-bricks DIR --zip-out FILE`
(`docs/developing.md`). The release pack is such a zip. The bake writes each set's credits into the
folder (`osm/LICENCE.txt`, `open/LICENCE.txt`), and the zip carries them.

**The map's own folder (format v12, being built;
`docs/superpowers/specs/2026-12-25-sources-apart-design.md`).** `m7-osm OUT_DIR DATA_DIR...`
writes `OUT_DIR/osm/` from the map's files of the data folders (`osm.json`, `osm_extra.json`,
`osm_water.json`) and opens nothing else in them: every way, area and point of the map with
its tags, whole in every brick it touches. All regions go in one run; where two extracts hold
the same element, the data folder named first has the word. `m7-bake --map-out DIR` writes the same
folder after a bake, and the two must be equal byte for byte. The game reads v11 for now.

**The measured ground's own folder (v12 too).** `m7-open OUT_DIR DATA_DIR...` writes
`OUT_DIR/open/` from the elevation files alone: the ground's heights on 2 m nodes wherever the
terrain model has data, the highest points of what stands on it, and the Copernicus model round
the holes and round about. Nothing is cut into the ground and no hole is filled: that takes the map's
roads and coastline. Each object names its sources, and `open/LICENCE.txt` has their credits and
terms. Where two data folders have a height at one node, the one named first has the word.

## The Busa (in the making)

`busa` is the first stage of a larger scene round the north end of Lake Garda: the SS45bis
from where it leaves the lake-side tunnels south of Riva del Garda, round the town through
the Galleria Englo, along Via Sant'Andrea and Via Santa Caterina, round Arco on its bypass
and north towards Dro, 10.1 km between the end barriers, with the streets of Riva's centre
(104 streets, 6.7 km) and the lake road from Riva to Torbole: the SS240 from Riva's Largo
Bensheim roundabout along the shore (Viale Rovereto), through the two tunnels under the
foot of Monte Brione (109 and 246 m), along Via Gardesana, over the Sarca and through
Torbole to the roundabout where the east shore road leaves it, 4.0 km. From there the
SS240 goes on up the ramp above the lake (Pontera nuova) to the roundabout at Nago, 2.1 km,
and the SS240dir runs from that roundabout north to Arco, 4.9 km, where it meets the
bypass: a round trip Riva, Torbole, Nago, Arco, Riva of about 17 km. The car starts in Viale Giancarlo Maroni in Riva, by the sailing
club on the lake shore, facing north. `7m --scene world --at arco` starts in it.

**Data** (`data/busa/`, 9 x 9 km, ETRS89 / UTM 32N, origin at 45.885 N, 10.842 E):

- Terrain: the Autonomous Province of Trento's lidar survey "LiDAR PAT 2014 / 2018"
  (flown 2013 to 2015, completed in 2018; ETRF2000, heights on the ITALGEO 2005 geoid;
  stated accuracy 0.25 m in height and 0.5 m in position), the terrain model (DTM) and
  the first-return surface model (DSM First), CC BY 4.0, credit "Provincia Autonoma di
  Trento". 324 tiles of each, 4.4 GB, from the province's download folders
  (`https://siatservices.provincia.tn.it/stemdata/2014_lidar_dtm_asc/` and
  `.../2014_lidar_dsmfirst_asc/`), into `data/busa/pat/dtm/` and `data/busa/pat/dsm_first/`.
  A tile is an ESRI ASCII grid of 1000 x 1000 cells of 0.5 m, named after its south-west
  corner in hundreds of metres (`5h642050830_DTM.asc`: E 642,000, N 5,083,000).
- `window.json` names them with `"format": "asc-utm"` in its `terrain` section (the
  default, `"geotiff-geographic"`, is the national lidar's tiles). The baker averages the
  0.5 m cells onto the scene's 2 m grid: each node is the mean of the 16 cells of its
  2 x 2 m block (`crates/m7-open/src/ascgrid.rs`), a plain mean with no filter.
- `osm.json`, `osm_extra.json`: OpenStreetMap's roads, buildings, land cover, waterways and
  sign nodes of the window (ODbL), 54 MB.
- `osm_water.json`: OpenStreetMap's water areas (`natural=water`, ways and multipolygon
  relations with their geometry, shorelines over 300 m) over the whole panorama,
  73 x 73 km (ODbL, 4 MB). Without the file a scene has no lakes.
- The panorama: Copernicus GLO-30 tiles N45 and N46, E010 and E011 in
  `data/panorama/copernicus/`.
- No orthophotos: widths come from OSM tags and class defaults, the ground cover from
  OSM areas and the lidar canopy.

**Getting the data.** A clone has `data/busa/window.json`, the lake outlines
(`osm_water.json`) and two Overpass queries, `data/busa/*.overpassql`; everything else is
fetched:

```sh
tools/fetch-data.sh --dry-run busa   # what is missing, from where, how big (no network)
tools/fetch-data.sh busa             # 654 files, 4.6 GB
tools/fetch-data.sh --check busa     # verify what is on disk (no network)
```

The lidar and Copernicus tiles are direct downloads, each checked against its size and
SHA-256 in `tools/data-manifest.txt`. The roads and buildings (`osm.json`,
`osm_extra.json`) come from the Overpass API, where each query carries a `date`: the
service answers with the map as it was then (16 December 2026, when the scene was made),
not as it is today, so the scene's settings (way numbers, places) keep meaning what they
meant. The public service is often busy: the script says what the service answered, waits
and tries again, eight times over about nine minutes a file, and a later run takes up
where it stopped (`M7_OVERPASS=URL` names another instance, which must keep the map's
history). The service does not give the same bytes twice (the order of an object's tags
varies, the header carries the time of the request), so these files have no SHA-256: the
baker checks the content of every OSM file, whatever its order, against the checksums in
`window.json` (`osm_content`) and stops if one holds anything else. `m7-bake --osm-content
data/busa` prints those checksums; to bake from the map of another day, change the dates
in the queries and the checksums in `window.json`.

The lake outlines are in the repository because the public service cannot answer that
query for a past date: asked for the water areas of the panorama as they were, it runs
out of memory (2 GB), for the whole area, for a quarter of it, with or without the
shoreline filter. Asked without a date it answers, with the map of the day.

The bake is deterministic: from this data and the commit a scene was published from it
gives that scene's bytes (compare the SHA-256 in its release notes).

**Scene settings** (`bake/spec.rs`, `BUSA`). Four things the Tusa scene did not need:

- `route_skip`: OSM ways that carry the road number but are not on the route. In the
  middle of Arco a few metres of a street and of a small roundabout are tagged SS45bis;
  with them the route cut through the old town, not round it on the bypass.
- `Outline::Circle` for a drivable area: Riva's built-up land is not mapped as
  `landuse=residential` polygons, so its area is a circle of 450 m round the old town.
- `Start::On`: the start on a named street off the route, by place, compass bearing and
  OSM way.
- `arms`: other numbered roads built whole. The baker cuts every road joining the route
  260 m from it; an arm names a road number and two places, and the stretch of the ways
  carrying that number between the places (going along those ways only; a number in a
  list such as `SS240;SS249` counts, and so do both carriageways of a divided stretch) is
  built however far from the route it is, with its own side roads to 260 m. An arm is not
  one ribbon like the route: it is the chain of ribbons its OSM ways make, joined by
  junction surfaces, and has no kilometre readout. The three arms are 47 ribbons, 11.1 km.

**Baking**: `cargo run --release -p m7-scene --bin m7-bake -- --scene busa` takes about
two minutes and 2.5 GB of memory and writes `assets/scenes/busa.m7scene` (86 MB).
`m7-bake --info FILE` lists the scene's lakes with their levels.

**Attribution and licence**, in the same form as the Tusa scene's (in the scene file, in
the help overlay, in [SCENE-LICENCE.md](../SCENE-LICENCE.md)):

- Terrain: Provincia Autonoma di Trento — LiDAR PAT 2014 / 2018 (terrain and first-return
  surface models), CC BY 4.0. Modified: averaged onto the scene grid, roads carved in,
  lake beds drawn.
- Roads, lakes, buildings, land cover: © OpenStreetMap contributors (ODbL).
- Panorama, and the levels of the lakes beyond the lidar: "Contains modified Copernicus
  DEM data, © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018, provided
  under COPERNICUS by the European Union and ESA".
- No orthophotos or satellite imagery were used.
- The baked file is a database derived from OpenStreetMap, offered under the Open
  Database License 1.0 with these credits.

**Lakes** (`bake/water.rs`). A scene may have lakes and reservoirs, each a body of water at
its own level, beside the sea or without one. A scene has a sea when its window has a
coastline or its far view reaches the open sea, as Etna's does (the Busa has none:
`sea_level` is then `format::NO_SEA` and no sea is drawn). A scene without a coastline that
has ground below 0, such as reclaimed land, gets no sea from its far view: the sea has one
level and would be drawn over that ground.

- *Which.* OSM's water areas, without flowing water (rivers, streams, canals) and
  anything under a hectare. An area touching a larger one (a marina mapped on its own) is
  part of it. 85 in the Busa's panorama.
- *Their levels* are measured, not read from a tag: where the lidar covers a lake, the
  median of the terrain model's nodes inside its outline (the model has the water's
  surface as the survey saw it, flat: Lake Garda 64.93 m over 1.6 million nodes, Lago di
  Tenno 573.73 m); elsewhere the median of the Copernicus model inside the outline, with
  the scene's lidar - Copernicus offset (Lago di Ledro 650.5 m, Lago d'Idro 365.0 m, Lago
  di Cavedine 238.0 m, Lago di Toblino 242.5 m). An outline whose inside is not flat in
  the model that measures it is not made a lake (a reservoir drawn down when surveyed, an
  often-dry karst lake).
- *In the scene's grid* the water is the nodes inside the outline at the level and the
  nodes at the level joined to them up to 60 m outside it: the outline is a drawing, the
  shore is where the terrain model rises from the water. The ground under them becomes a
  bed. No depths are known: the bed is drawn as the sea's is, 0.5 m under the surface at
  the shore and 5 cm deeper per metre from it, to 8 m. It is not the lake's real bottom.
- *In the panorama* the water cells (60 m) lie 1 m under their level, and dry cells within
  two cells of them are raised to 0.5 m over it where the Copernicus model has them lower
  (it is another model than the one a lake's level may come from, and metres off it; the
  ground below a dam that close to its reservoir is raised too).
- *In the scene file* (format v8): the list of waters with their levels, and which one
  lies where as a grid with the panorama's geometry.
- *In the game* each lake has a flat surface at its level, with the sea's shallow-water
  band along its shore; far shores are kept from sinking under their lake by the earth's
  curvature as the sea's are; parked vehicles and grass tufts keep off the water. The car
  can drive into a lake and along its bed, as into the sea: no water is simulated.

**Ground above 605 m.** Up to format v7 the height grid held centimetres in 16 bits from
-50 m, so nothing above 605.34 m; 23 % of the Busa's window is higher (to 1,578 m). From
v8 each 256 m tile of the grid has a base of its own (655 m of relief per tile at any
height, still to the centimetre) and the coarse grid holds 32 bits.

**Signs.** A sign stands on its traffic's right at the edge of the road it is for, moved
back along that road until it is clear of every paved surface. In a town that can fail for
30 m on end: a wide junction's paving, a second carriageway or a slip lane lies where the
sign would go, and the sign used to be left standing on the asphalt (81 of the Busa's 885).
Such a sign now stands on the first clear ground straight out to the right of its node, up
to 20 m away (117 signs), and with none there either it is left out (5). No sign stands on
a carriageway; `cargo run --release -p m7-scene --example prop_surfaces -- FILE` counts
what the signs of a baked scene stand on.

**What is missing** (looked at in two dozen pictures, not driven):

- Lago di Tenno lies on the window's north edge: its last 100 m are drawn from the
  panorama's 60 m cells and show as blocks beside the lake.
- The rivers are still drawn as dry gravel beds, the Sarca included: under the lake
  road's bridge at Torbole it is a wide pale strip where the river should be.
- The look is the Sicilian one: ground colours, trees and house colours are not adapted.
- Riva's and Arco's centres have drivable streets (below). The streets of Torbole and Nago and the other numbered roads (the SS240 beyond Nago, the SS421 to Tenno, the SS249 down the east
  shore and Via Linfano to Arco) are not built beyond 260 m from the route and the arms.
- The walls: OSM maps many walls here (9,500 retaining and 3,800 free ones in the window);
  how they look along the roads has not been checked.
- No parking rows, no hand-placed features, no village drives, no frame-rate figure.

**Arco's centre.** Arco's area is a drawn outline
(`ARCO_OUTLINE`): the old town under the castle hill, the streets round it to the ring road,
the river and the gate, and a strip along the road over the bridge to 200 m short of the
route's roundabout, so that the route's 260 m reach meets it (the centre lies 500 to 700 m
from the bypass). Two switches of the area (`spec::Area`), by the owner's choice:

- `pedestrian`: every linear pedestrian way in it is a street, whatever its access tags
  (`network::open_pedestrian`): 72 OSM ways, 3.2 km, most of them the old town's lanes,
  closed to traffic in life. Pedestrian areas, footways, steps and passages through a
  building stay as they were.
- `room`: room for a car between the houses (`bake::room`). OSM draws the lanes between
  house outlines 1 to 2.5 m apart. Round every segment of a driven street (cut to the area;
  not those mapped as tunnels, which pass under their house) lies a strip 1.45 m to
  either side with round ends (the street builder's own clearance: a 2.2 m carriageway
  with its verge and façade gap; drawn 5.1 cm wider, so that the footprint loader's own
  5 cm merge of close points never brings a wall nearer), and every footprint loses what
  lies in the strips, by polygon subtraction: a façade moves back, a corner at a junction
  is rounded, a street through a footprint splits it, a concave one may fall into pieces.
  Walls, gates and fences lose what lies in the strips inside the area. In Arco: 233
  footprints trimmed (1,706 m2 of floor), none in pieces, none left out; 78 barrier lines
  cut (465 m). This departs from the map on purpose; the bake reports it.

The bake has 242 street ribbons (15.8 km; with Riva's centre alone 106, 6.9 km). The street
drives (`village_near_a_place_every_street_both_ways`, every street within 800 m of the
place, both ways, on the world's bake) are 247 of 260 clean (21 December 2026). The 13 that
are not fall into five situations, open:

- A lane mapped as passing under a house (a short `tunnel=yes` piece) gets a road tunnel's
  entrance arch and walls standing in the lane (6 drives).
- Hairpins of about 150 degrees between houses, with a retaining wall or a railing on the
  inside: la Scheggia cannot turn (3).
- A steep bend between retaining walls closer than the car needs (1).
- Bollards (the baker's, across a footway where it leaves a street) where a lane opens
  onto a square or into a courtyard (3).

Frame rate in the old town's lanes, from the world's bricks: 98 to 106 fps in four of them
(quality high, 1600 x 900, an Apple M5 Max; the offscreen runs' own count).

## Etna (a world area)

`etna` is an area of the world scene on Etna's south-east flank: the SP92 from Zafferana
Etnea up to Rifugio Sapienza, 18.2 km between the end barriers and 1,300 m of climb (607
to 1,907 m), its first part named Via Cassone in OSM. Above Zafferana it winds through the
hairpins on Monte Pomiciaro, then through the woods and over the lava fields along the rim
of the Valle del Bove to the open ground at the top. The car starts at the bottom, on the
edge of Zafferana, facing uphill. It is baked for the world scene only (`m7-bake --world
etna`, then `7m --bake-world`); it is not a scene of its own in the game's scene list.

**Data** (`data/etna/`, 14.3 x 9.6 km, ETRS89 / UTM 33N; the world frame's point at
37.70 N, 15.06 E, a round figure 324 m from the road's middle):

- Terrain: TINITALY 1.1, INGV's elevation model of Italy with a 10 m cell (Tarquini S.,
  Isola I., Favalli M., Battistini A., Dotta G. (2023), doi:10.13127/tinitaly/1.1),
  CC BY 4.0: one GeoTIFF of 50 x 50 km, `w41510_s10.tif`, in WGS 84 / UTM zone 32N
  (EPSG:32632) though the area lies in zone 33, from
  `https://tinitaly.pi.ingv.it/data_1.1/w41510_s10/w41510_s10.zip` (77 MB), unzipped into
  `data/etna/tinitaly/`. **This ground is coarser than the lidar scenes'**: a 10 m model
  made from contour lines, survey points and other sources, not a lidar survey; the
  national 2 m lidar does not reach these slopes. Small features (a ditch, a low bank, a
  terrace wall, a lava block) are not in it, and the bake's notes and credits say so.
- `window.json` names it with `"format": "geotiff-utm"` in its `terrain` section: GeoTIFF
  files in any UTM zone, the zone read from each file's GeoKeys
  (`crates/m7-open/src/utmdem.rs`). Each node of the scene (the world frame's 2 m nodes,
  or a plain bake's 2 m grid) is taken to latitude and longitude, then into the file's
  zone, and interpolated there from the 4 x 4 posts round it, bicubically (Catmull-Rom),
  so the slope is continuous across the posts; bilinear interpolation would leave a crease
  on every post line, every 10 m, that the shading shows and the wheels feel. Beside a
  sharp break of slope the cubic overshoots by up to about 7 % of the step there. There is
  no surface model: trees and buildings come from OSM alone.
- `osm.json`, `osm_extra.json`: OpenStreetMap's roads, buildings, land cover, waterways
  and sign nodes of the window (37.660-37.745 N, 14.975-15.135 E; ODbL, 6.4 MB), as the
  map was on 20 December 2026, fetched with the two queries in `data/etna/*.overpassql`
  and checked against `osm_content` in `window.json`, as the Busa's.
- The panorama: Copernicus GLO-30 tiles N37 E014, N37 E015 and N38 E014 in
  `data/panorama/copernicus/`.
- No orthophotos: widths come from OSM tags and class defaults.

`tools/fetch-data.sh etna` fetches them (`tools/data-manifest.txt` lists their sizes,
checksums, sources and licences; the OSM files from the Overpass API with the queries in
git); the TINITALY archive is then unpacked where it lies
(`unzip -n data/etna/tinitaly/w41510_s10.zip -d data/etna/tinitaly/`), which the script
says when it is done.

**Scene settings** (`bake/spec.rs`, `ETNA`; the world area `etna` in `WORLD`). The route
is the ways numbered SP92 (OSM names the first part Via Cassone); at Rifugio Sapienza the
number has three gaps across the plaza, bridged along the unnumbered ways of the same
class. No drivable areas or arms: the side roads are built to 260 m from the route.

**Baking** (measured on a four-core Linux machine): `m7-bake --world etna data/etna
world-etna.m7scene` takes 1 min 46 s and 1.1 GB of memory and writes 71 MB; `7m
--bake-world world-etna.m7scene --bake-out DIR` then takes 2 min 32 s and 0.9 GB and
writes 4,193 objects, 494 MB on disk:

| Objects | Count | Size | Median object |
|---|---:|---:|---:|
| chunks at `low` geometry (5.5 million triangles) | 1,916 | 44.7 MB | 0.011 MB |
| chunks at full geometry (81.3 million triangles) | 1,916 | 339.6 MB | 0.176 MB |
| felt bricks (20 parked vehicles) | 137 | 47.0 MB | 0.370 MB |
| mid objects | 41 | 17.2 MB | 0.425 MB |
| far objects | 30 | 4.9 MB | 0.148 MB |
| pictures from above (bricks, mid and far cells) | 151 | 55.4 MB | |

A player at `low` reads the `low` chunks, the felt bricks and the mid and far objects:
113.8 MB for the whole area (and the pictures from above where the globe's map shows
them). `7m --check-world` finds every object where its parent lists it and nothing
unlisted.

**The road as baked**: 607 to 1,907 m, steepest gradient 10.6 % (10.2 % over 50 m),
bank up to 7 %; the centre line keeps within 1.4 m of the OSM line through every
hairpin. The 10 m model carries the slopes but not their detail, so where a hairpin is
cut into a steep face the baker holds the cutting with retaining walls: 8 walls, 243 m
in all, 3 to 6 m high, at four places (at the top, halfway up, at a hairpin below Sarro
and in Sarro).

**What is missing** (not driven, no frame rate measured):

- Across the roundabout on the plaza at Rifugio Sapienza the route's centre line runs up
  to 10 m off the OSM line: the plan smoothing cuts across the small ring, as on any
  roundabout the route goes through.
- In the pictures from above the lava fields and the bare ground at the top are as
  green as the woods below them: the ground colours have not been worked on here.
- The panorama has no Copernicus tile N38 E015: its far north-east corner (from about
  30 km away, the land north of 38 N and east of 15 E) is missing and shows as sea,
  as does the lowest metre and a half of the plain of Catania.
- G stops at Sarro on the one level stretch of the road there, 330 m along from the
  village's old stop, with the car in its lane beside the centre line, and not at Zafferana
  Etnea, where the road climbs at 6 % right at the end barrier; the jump from the globe
  reaches it.
- Zafferana's streets are not drivable beyond 260 m from the route.

## The lot at sea

The parking lot, the training area, the Scrub Loop and the Test Yard also stand on a
platform in the northern Adriatic, in brick `477d1ac` (44.6992 N, 13.2202 E), as one
region of scene bricks. `7m --bake-lot --bake-out DIR` writes it under `DIR/v11/` in
under a minute and with no source data: into an empty folder, a pack of its own in its
level-5 cell's frame; into a world folder, beside its areas, or, where a region already
holds bricks in that cell (the Busa's in the coast-and-Busa pack), as one more brick of
that region, in its frame.

- **The sea**: sea level 0 m and cover `Sea` all round, over a flat seabed at -40 m (an
  estimate of the open water's depth there). No 2 m ground: the far field answers.
- **The deck**: 810 m by 420 m, its top 90 m above the sea, its middle (the lot's point
  122.5, 40) at the brick's middle to the whole metre; its sides and underside are drawn
  as a plain box for now.
- **The lot on it**, in two sections of the brick's object, each with its placement (the
  offset into the frame, the lift of 90 m): `SHAP`, the exact ground (the lot's raised
  features over its flat ground, and the places' pieces and height fields with their
  soils, and what the ground shows between the places: the bare deck by default);
  `OBST`, the fixed obstacles in their order, the parked cars' boxes among them. They are
  today's builders turned into data, so the deck drives to the bit as the lot does.
- **Its parked cars** are boxes in `OBST`, not records of the bricks' `PARK` section: a
  `PARK` record becomes a capsule sized from its vehicle, not the lot's box (half 0.92 m
  across, 2.12 m along): la Berta's (the van) 6 cm narrower and 2 cm longer, la
  Paciosa's (the saloon) 7 cm narrower and 1.5 cm longer, la Lepre's (the sports saloon)
  12.5 cm narrower and 19 cm shorter, the box's corners 0.39 to 0.55 m outside it, turned
  by the car's yaw where the box is not, added with the tiles' obstacles ahead of the
  lot's (so every index after them moves), and drawn a second time beside the lot's own
  drawing. A `PARK` kind that holds an exact box comes with the picture step.
- **Its cones** are loose props, not the brick's: the lot's 23 (out) and the challenges'
  (the yard's 33, waiting for their run) come from the game's record of the lot, placed
  on the deck by its placement, each kept in its place.
- **Its places**: `lot` at the lot's spawn, where G stops, and the 50 start names of the
  lot (`gravel`, `circuit`, `yard-slalom`, ...), which G passes by; `--at` takes them all.
- **Its area** is `lot`: the region's name in its headers, so the areas already in a
  folder keep theirs.

The lot's picture on the deck is still drawn from the game's own record of the lot, by
the piece's `between`: bare concrete between the places, with no grass or trees (the
default), or today's garden; the brick holds what the physics reads.

**Its timed runs are the lot's**, through the piece's one placement: the courses are built
in the lot's own metres, their cones where the lot's props start in the world's list
(`layout::LotProps`), and the car, its cones and its moves (the restart key's home, R's safe
spots, judged on the piece's own ground) are taken through the placement; the start marks
and the minimap's dots stand at the lot's points placed, and a ghost is kept in the lot's
metres, so one recorded on the lot drives on the deck and back. Not there yet: the legs
and the boom, and water (off the deck the car falls to the seabed).

## Editing the map

The features no map data has (the village squares and car parks, the jetty, the station's
retaining wall, the landmarks' positions, the parking rows, the height of a mapped wall the
map gives none for, `wall_heights`, and the OSM buildings a landmark stands for,
`replaced_buildings`: never built from their OSM footprints, each named in the bake
report) are plain text in
`crates/m7-scene/features/<scene>.ron`, one file per scene, read at bake time. Each entry
is commented; the header says which coordinates each list uses (UTM for the digitised
outlines, UTM grid metres about the scene's origin for the rest: the metres of the packs
up to pack 5, which the bake carries into the scene's own). A bad entry stops the bake
with the file, line and field, for example

```text
m7-bake: crates/m7-scene/features/tusa-cefalu.ron:99:19, field `width` of "jetty and breakwater, fishing beach": Expected float
```

When a hand-made landmark stands where the map has a building (a pergola over a mapped
terrace, a castle drawn as its parts), list that building in `replaced_buildings` with its
OSM way id and the landmark it is drawn as:

```ron
ReplacedBuilding(way: 1088460432, by: "the restaurant's pergola terrace"),
```

The way id is on openstreetmap.org: click the building, the page is `way/<id>`.
The next bake leaves that building out whatever its distance from the roads, keeps its
ground taken so the lidar adds no house there either, and names it in the report
(`buildings: OSM way 1088460432 (...) not built: drawn as ...`). A way listed twice stops
the bake; a way the map lacks (or outside a `--region` box) is reported. The ground and the
streets still follow the footprint: the landmark stands there.

The full Tusa - Cefalu bake takes over a minute, so to try an edit bake only a region:

```sh
# the village of Castel di Tusa in a few seconds
cargo run --release -p m7-scene --bin m7-bake -- --scene tusa-cefalu data/tusa-cefalu /tmp/scenes/ --region village
# or any box X0,Z0,X1,Z1 in scene metres (written under the same name)
cargo run --release -p m7-scene --bin m7-bake -- --scene tusa-cefalu data/tusa-cefalu /tmp/scenes/ --region -68219,-36494,-67718,-36193
```

This writes `tusa-village.m7scene` (and its parking rows, `tusa-village.parking.json`)
into the folder; it never overwrites the full scene. The railway's level comes from the
full scene baked before (`assets/scenes/tusa-cefalu.m7scene`, or `--reference FILE`).
Inside the box the result matches the full bake (roads, terrain, buildings, walls,
props); the far field is cut down to the box plus 400 m, and side roads leaving it end at
its edge. A region is for the baker's own checks (its report, `--views`, the tests); to see an
edit in the game, bake the bricks it touches (below). `--features FILE` bakes with another
feature file.

The presets are `village` (Castel di Tusa, written as `tusa-village`, about 9 s) and
`cefalu` (the centre and seafront of Cefalù, `cefalu-town`, about 15 s). A region baked before
scene format v9 is drawn without the town work's look (its file carries no drawing rules):
bake it again.

### Chosen bricks

A place is mended in the world scene by baking the few scene bricks (S2 cells of level 11,
about 4.5 km) it lies in:

```sh
cargo run --release -p m7-scene --bin m7-bake -- --scene busa --bricks 478210c,4782114 data/busa /tmp/scenes/
./target/release/7m --bake-world /tmp/scenes/busa-bricks.m7scene --bake-out /tmp/world --world-format v11
```

The map and the photo are read whole, so every road keeps its width, its line, its stations
and its rank; the ground is read round the chosen bricks only: their box, the whole of every
road (on to its next junction), bridge, tunnel, open stretch of railway and lake that reaches
it (with the lakes that touch that one), and 1256 m more. A brick then has the same bytes as
when the whole scene is baked, as long as the height of a road at that next junction does not
itself hang on a junction beyond the ground read.
`cargo test --release -p m7-app chosen_bricks_are_the_whole_scenes -- --ignored` checks it on
the folders in `M7_BRICKS_FEW` and `M7_BRICKS_WHOLE`. The file is for cutting bricks:
`busa-bricks.bricks` beside it lists them, and it is not a scene to drive.

### Where things stand

The baker's last step (`bake/stand.rs`) reads the height of every guard rail, barrier,
sign, other prop and tree from the finished ground, the one the game makes, and brings down
the foot of a wall that hangs over it. Signs are placed once all walls are known: 20 cm
clear of a wall's face and in front of the earth it holds, moved up to 15 m back along
their road (a milestone either way) to the first such spot; the report counts those with none. A guard rail ends where it would run into a wall. The bake's report
says how many things moved and how far. On scenes baked with it:

```sh
M7_SCENES=/tmp/scenes cargo test --release -p m7-scene --test tusa baked_things_stand -- --ignored --nocapture
```

### The edit loop

The baker watches the map files and writes the region again after every save:

```sh
cargo run --release -p m7-scene --bin m7-bake -- --scene tusa-cefalu data/tusa-cefalu /tmp/scenes/ --region village --watch
```

Map files edited in another folder than the checkout's `data/` need `--own-inputs`.

It reads the lidar and the map extracts once and keeps them, so a pass after an edit skips
that part. Each pass writes the scene to a temporary file and renames it into place; a pass
that fails (a bad entry in the feature file) prints why and leaves the last good scene where
it is. A watched pass gives the same bytes as a one-shot bake.

The game drives bricks, so the edited place is driven from the few bricks it touches: bake
them as above (`--bricks`), cut them with `7m --bake-world FILE --bake-out DIR
--world-format v11`, and start `7m --scene world --baked-url DIR`.

How a new place is declared, built and checked, and how a branch with a map in progress
is brought up to date: [building-a-town.md](building-a-town.md).

### The places by hand

Where G stops in the world scene, and the names `--at` takes there, come from the map: its
towns, villages, suburbs and hamlets beside the route, the names on town signs and the
landmarks. The car starts where `--at` puts it in the scene file. `assets/places.json`
corrects them, for every scene in one file:

```json
{"edits": [
{"do": "add", "name": "The pass", "kind": "village", "at": [45.87, 10.9], "heading_deg": 90},
{"do": "move", "name": "Arco", "near": [45.917, 10.886], "at": [45.92, 10.88], "heading_deg": 180},
{"do": "rename", "name": "Riva", "near": [45.885, 10.842], "to": "Riva del Garda"},
{"do": "stop", "name": "Nago", "near": [45.876, 10.89], "stop": true},
{"do": "hide", "name": "Varone", "near": [45.9, 10.84]}
]}
```

Points are latitude and longitude. `near` says which place of that name: the nearest
that starts within 1.5 km of it. `heading_deg` is a compass bearing; without one the car goes
onto the road nearest `at`. The changes are made in order, each on the names as the one before
left them. G stops at a `town`, a `village` or a `lot` (the platform's, above) unless a
`stop` says otherwise. The file is built
into the baker: build it again, then bake any brick of the level-5 cell, and the changes
hold for all of that cell's bricks. A place belongs to the brick it lies in on the map; its
start, on the road beside it, may lie in the next one, and the bake of either brings it up
to date. The globe's labels do not follow the changes by hand: they come from the bricks'
headers.
