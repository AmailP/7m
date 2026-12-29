# The castle at Castel di Tusa

- Licence: MIT OR Apache-2.0
- Group: open
- Credit: Ministero dell'Ambiente e della Sicurezza Energetica — Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar), CC BY 4.0, https://gn.mase.gov.it
- Credit: Ortofoto AGEA 2019; AGEA; Regione Siciliana - S.I.T.R. (Sistema Informativo Territoriale Regionale), https://map.sitr.regione.sicilia.it
- Measured from: the Ministry's lidar; our measurements on the aerial photo of 2019; our own drawing

`models/build.sh tusa-castle` builds it. One part, `castle`: 464 triangles, 124 in the lighter version, six
solid shapes, one for each block.

Its zero is the ground at the main block's middle, 29.0 m above the sea, at 38.01046 N 14.25020 E (lidar).
The keep is two bodies of bare stone, `main` and `east`. The blocks stand on uneven rock, which is the
ground's and no part of the model. Each has its own depth:

| Block | Size | Roof over the zero | Lowest ground at its walls | Its feet |
|---|---|---|---:|---:|
| `main`, the keep | 15.5 by 10.5 m | ridge 14.4 m, eaves 12.6 m | -4.7 m | -7 m |
| `east`, the keep's tower | 7.5 by 8 m | 12.2 m south, 11.1 m north | -7.9 m | -10 m |
| `west` | 7 by 7 m | 12.2 m east, 11.3 m west | +0.4 m | -2.5 m |
| `high` wing | 9 by 9 m | 13.1 m west, 10.5 m east | -0.1 m | -2.5 m |
| `low` wing | 20 by 8.5 m | 6.8 m west, 4.1 m east | -0.6 m | -3 m |
| `bastion` | 9 by 7 m | terrace -1.3 m, sills -0.8 m, merlons 0.0 m | -12.6 m | -15 m |

| Figure | Source |
|---|---|
| Place, size, turn and roof heights of `main`, `east`, `west`, `high`, `low` | lidar |
| Place, size, turn and heights of `bastion` | lidar |
| Its merlons' spacing | photo |
| Tiled roofs of `main`, `west`, `high`, `low` | photo |
| Ground at the walls | lidar |
| Feet, 2 m or more under that ground | own |
| Broken tops of `east` and of `high`'s outer wall | own |
| Merlons' width and thickness, the keep's six openings, its rendered wall | own |
| The walls of `west`, `high` and `low` without openings; the stone of `west` and `low`, coloured as the stone beside them | assumed |
| Colours | own |

For comparison, `bastion` measures 9.3 by 7.0 m on the photo.

A solid shape ends near its walls' top, that of `main` 0.9 m over it: the roofs of `low` and `high` rise up to 2.7 m over
their shapes.

**What belongs to it**, from the lidar and photos of the place:

- `main` and `east`: one bare stone keep in the photos.
- `west`: its walls join `main` and its roof reaches nearly the same height (lidar).
- `high`: its walls join the keep (lidar), with a ruined wall of the same stone (photos). The hole in that
  wall is left out.
- `low`: its walls join `high` (lidar); its tiled roof is its own and lies 6 m lower. Photos show low tiled
  roofs right behind the keep.
- `bastion`: a battlemented stone tower (photos) at the end of the same rampart.
- Left out: a small low house east of `low`, with 4 to 5 m of open court between them (lidar) and a roof of
  its own; the town's houses; the rampart along the cliff.

## The place

[`assets/overrides/open/tusa-castle.ron`](../../../assets/overrides/open/tusa-castle.ron) places it from the lidar, in the form of the
[design note](../../../docs/superpowers/specs/2026-12-28-overrides-design.md), with the outline that is to be kept clear of
trees, in one piece with a strip 1 m wide out to `bastion` (own). The map's building
that goes for it is named in [`tusa-castle.json`](../../../assets/overrides/osm/tusa-castle.json).

## Held against the lidar

**Against the lidar** (`compare.py`): over the 114 cells wholly under the model the middle difference is
-0.1 m, nine in ten between -0.8 and +1.9 m. By block, the middle difference: `main` -0.1, `east` -0.3,
`west` -0.4, `high` +0.3, `low` +0.3, `bastion` 0.0 m. Area 568 m2 against 885 m2: the lidar's takes in the
houses built against it and the trees in the court.
