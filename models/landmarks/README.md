# The landmarks

Models of what stands at a place of its own: buildings that are in a scene once, a canopy, and a table that stands many
times. Each has a folder with its build script, its README with the source of every figure, and its `built.txt`.
`models/build.sh KEY` builds one with Blender, without a starting file, into:

- `assets/models/landmarks/` Arco's castle;
- `assets/overrides/open/models/` the three buildings of the coast, sized and placed on a survey;
- `assets/overrides/ours/models/` the open canopy and the table, our own work.

The last two are the folders of the [overrides design note](../../docs/superpowers/specs/2026-12-28-overrides-design.md).
The game's reader (`crates/m7-app/src/landmark_models.rs`) takes every one of them in its tests; the game does not draw
them yet.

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

Drafts of the places, where there are any, are in `<key>/place/`, one file for each part of `assets/overrides/`.
`m7_scene::placed` can read them, the game does not yet.

`landmark.py` has what the scripts share beside `models/shared/helpers.py`, all but the one of Arco's castle: walls,
roofs, battlements, broken wall tops, openings, the solid shapes and the export.

## Where the figures come from

[Arco's castle](arco-castle/README.md) was sized on the Province of Trento's lidar; its README has the list. The
other READMEs mark every figure with one of these:

- **lidar**: the Ministry's survey of 2008, first returns and ground, in cells of about 1.8 by 2.2 m (some repeat
  their neighbour). A height is good to a few decimetres, an edge to about a cell.
- **photo**: our own measurement on the 2019 aerial photo, at 0.4 m a pixel (credit for the photo: Ortofoto AGEA 2019; AGEA;
  Regione Siciliana - S.I.T.R., Sistema Informativo Territoriale Regionale). It is used for what the lidar
  does not show. Where both show a size, the lidar's is taken, and the README gives the photo's for comparison.
- **own**: drawn by us, by eye or by estimate. How many storeys, openings and roofs a building has, its
  colours and its broken edges were looked up in photos of the place; no size was read from them.
- **assumed**: no photo shows it.

Neither the survey nor any photo is in the repository. The licence and the credit: [`../LICENCE.md`](../LICENCE.md).

## Held against the lidar

```sh
python3 models/landmarks/compare.py LIDAR_DIR            # all; or name the keys
```

It is for the three buildings of the coast, whose survey it reads. It lays each model over the survey's cells and prints
how far the heights and the outline differ. Most heights were read in the same survey, so it shows a faithful reading,
not an independent check. It needs numpy and GDAL's Python module, and only reads the survey.
