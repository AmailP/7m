# The landmarks

Models of what stands at a place of its own: buildings that are in a scene once, a canopy, and a table that stands many
times. Each has a folder with its build script, its README with the source of every figure, and its `built.txt`.
`models/build.sh KEY` builds one with Blender, without a starting file, into the part of `assets/overrides/` it belongs to:
`open/models/` for what is sized on a survey or a public map, `ours/models/` for our own work (`- Group: ours` in its README).
[One table](../README.md#placed-models) has every placed model with its folder, its licence group and its sources.
The game's reader (`crates/m7-app/src/landmark_models.rs`) takes every one of them, and the game draws them,
solid, where a set of scene bricks has them. From far away it draws those
that their place's file calls `shown: Always`, so far Arco's castle and the steel pyramid.

| Model | Parts | Triangles near / far | Solid shapes |
|---|---|---:|---:|
| [`arco-castle`](arco-castle/README.md) | `keep` | 500 / 100 | 6 |
| | `summit_tower` | 104 / 28 | 10 |
| | `ring_wall` | 332 / 55 | 20 |
| | `long_wall` | 196 / 48 | 12 |
| | `palace` | 344 / 81 | 13 |
| [`tusa-castle`](tusa-castle/README.md) | `castle` | 464 / 124 | 6 |
| [`selichente-tower`](selichente-tower/README.md) | `tower` | 185 / 22 | 2 |
| [`lampare-restaurant`](lampare-restaurant/README.md) | `restaurant` | 359 / 88 | 6 |
| [`riverbed-sculpture`](riverbed-sculpture/README.md) | `slabs` | 708 / 352 | 7 |
| [`selichente-yard`](selichente-yard/README.md) | `yard` | 182 / 42 | 7 |
| [`club-block`](club-block/README.md) | `houses` | 1,092 / 71 | 7 |
| [`steel-pyramid`](steel-pyramid/README.md) | `pyramid` | 37 / 3 | 5 |
| [`open-canopy`](open-canopy/README.md) | `canopy` | 212 / 52 | 10 |
| [`table`](table/README.md) | `set` | 62 / 18 | 5 |

## What a file holds

- An empty root named by the key; every node is its child. Plain surfaces, no pictures. Faces are
  flat; Arco's castle has smoothed normals on some walls.
- Metres. In Blender +X east, +Y north, +Z up; in the file +X east, +Y up, -Z north. North is the grid's:
  ETRS89 / UTM 32N for Arco's castle, 33N for the others.
- One node per part. A part's zero is the ground at its place, and it goes 2 m or more under that, a depth we chose. The
  place a node has in the file is for looking at the whole.
- `m7_lighter` on a part names the node drawn in its place from far: `lighter_<part>`.
- `solid_<part>_1`, `solid_<part>_2` and on (`solid_<part>` for a part with one): what a car hits, each an upright
  convex prism of the material `solid`, never drawn.

Where each stands is said by the places' files, `assets/overrides/open/*.ron` and `assets/overrides/ours/*.ron`.
The game reads them through `m7_scene::placed`. What of the map each takes the place of is said in `assets/overrides/osm/`:
for Arco's castle, the castle of Castel di Tusa, the restaurant, the canopy, the block at the fork and the steel pyramid. The map has
no building where Torre Selichente, its yard and the sculpture stand.

`landmark.py` has what the scripts share beside `models/shared/helpers.py`, all but the one of Arco's castle: walls,
roofs, battlements, broken wall tops, openings, the solid shapes and the export.

## Where the figures come from

[Arco's castle](arco-castle/README.md) was sized on the Province of Trento's lidar; its README has the list. The
other READMEs mark every figure with one of these:

- **lidar**: the Ministry's survey of 2008, first returns and ground, in cells of about 1.8 by 2.2 m (some repeat
  their neighbour). A height is good to a few decimetres, an edge to about a cell.
- **photo**: our own measurement on the 2019 aerial photo, at 0.4 m a pixel, at the pyramid 2 m (credit for the photo: Ortofoto AGEA 2019; AGEA;
  Regione Siciliana - S.I.T.R., Sistema Informativo Territoriale Regionale). It is used for what the lidar
  does not show. Where both show a size, the lidar's is taken, and the README gives the photo's for comparison.
- **map**: an outline in the Region's technical map, 1:10,000 or 1:2,000 (credits: [`../LICENCE.md`](../LICENCE.md)).
- **published**: a figure that descriptions of the place give.
- **own**: drawn by us, by eye or by estimate. How many storeys, openings and roofs a building has, its
  colours and its broken edges were looked up in photos of the place; no size was read from them.
- **assumed**: no photo shows it.

Neither the survey nor any photo is in the repository. The licence and the credit: [`../LICENCE.md`](../LICENCE.md).

## Held against the lidar

```sh
python3 models/landmarks/compare.py LIDAR_DIR            # all; or name the keys
```

It is for the landmarks of the coast that are sized on that survey (`PLACES`). It lays each model over the survey's cells and prints
how far the heights and the outline differ. Most heights were read in the same survey, so it shows a faithful reading,
not an independent check. It needs numpy and GDAL's Python module, and only reads the survey.
