# The block at the fork in Cefalù

- Licence: MIT OR Apache-2.0
- Group: open
- Credit: Regione Siciliana - SITR, Carta Tecnica 1:2000, CC BY 4.0, https://www.sitr.regione.sicilia.it
- Credit: Ministero dell'Ambiente e della Sicurezza Energetica — Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar), CC BY 4.0, https://gn.mase.gov.it
- Measured from: the Region's technical map 1:2,000; the Ministry's lidar; our own drawing

`models/build.sh club-block` builds it into `assets/overrides/open/models/club-block.glb`: a small block between two lanes,
the one-storey club with its flat roof and arched door at the northern tip and two taller houses behind it.

| Part | Triangles near / far | Solid shapes | Zero | Under the ground |
|---|---:|---|---|---:|
| `houses` | 1,092 / 71 | one for each house, two tables, two pots | the street before the club, 38.03834 N 14.02006 E | 2 m |

| Figure | Value | Source |
|---|---|---|
| The three outlines and their place | the club's front 4.3 m wide, its depth 6.4 m | map 1:2,000 |
| Club's height | 4.0 m | map: 3.75 m; lidar: 4.1 to 4.5 m |
| House behind it: eaves, ridge | 9.6 and 10.6 m | map: 10.2 m; lidar: 10.0 to 10.9 m |
| The last house: eaves, ridge | 12.4 and 13.8 m | map: 12.2 m; lidar: 12.7 to 15.2 m |
| Which way the roofs slope | | own |
| Round opening, 1.9 m wide and 2.45 m high, one leaf of its door open beside it | | own |
| Tiled edge over the front, awning, two lamps, niche, small board, stone corner, plinth | | own |
| The step, 0.12 m high and 1.35 m deep, its kerb in line with the side walls; drawn, not solid; two tables, two pots | | own |
| The board and its word, in plain strokes | | own |
| Windows, balconies, doors, colours | | own |

## The place

[`assets/overrides/open/club-block.ron`](../../../assets/overrides/open/club-block.ron) places it from the map 1:2,000, in the
form of the [design note](../../../docs/superpowers/specs/2026-12-28-overrides-design.md).

**Against the streets of the scene bricks of December 2026**: the lane east of it, which the coast race takes to its finish,
stays 1.3 m or more clear of the walls. The lane west of it, which the race's cones close, is drawn nearer than the survey has
it: the walls reach up to 1.2 m into it at the club's corner and 0.5 m along the house. The walls reach 0.7 m into the
crossing south of the block. The step, the tables and the pots stand within 1.4 m of the club's front, 1.2 m or more clear of the
raced lane. The race's row of cones across the western lane ends at the club's corner (`cones` of `coast.json`), and the
block's wall closes the rest.

The map's building that goes for the block is named in [`club-block.json`](../../../assets/overrides/osm/club-block.json).
