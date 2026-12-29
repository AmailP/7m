# The watch tower by the coast road

- Licence: MIT OR Apache-2.0
- Group: open
- Credit: Ministero dell'Ambiente e della Sicurezza Energetica — Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar), CC BY 4.0, https://gn.mase.gov.it
- Measured from: the Ministry's lidar; our own drawing

`models/build.sh selichente-tower` builds it. One part, `tower`: 185 triangles, 22 in the lighter version,
two solid shapes (the leaning foot as a box of its widest size over the ground, the shaft).

Its zero is the ground at its middle, 19.0 m above the sea, at 38.01464 N 14.20918 E (lidar). Its feet go 3 m
under; the ground at its walls differs by 0.2 m (lidar).

| Figure | Value | Source |
|---|---|---|
| Turn | 3 degrees clockwise | lidar: box fits give 2 to 5 |
| Width | 10.0 m square | lidar: 10.8 m east to west by 9.3 m, each to about a metre, drawn as a square of the same area |
| Deck | 12.6 m up | lidar |
| The rim's broken top | 12.8 to 13.4 m, one stump of 14.2 m at the south-east corner | lidar: the edge's cells, piece by piece; the gaps are where a cell reads the deck |
| Rim's thickness | 0.5 m | own |
| Leaning foot | 0.5 m out at the ground, 5 m high, under a string course | own |
| To the sea three tall openings one over the other and an arched door; two openings on the side next to it, taken as the east | | own |
| The south and west sides are plain | | assumed |
| Colours | | own |

For comparison, the tower measures 9.7 by 10.0 m on the photo.

## The place

[`assets/overrides/open/selichente-tower.ron`](../../../assets/overrides/open/selichente-tower.ron) places it from the lidar, in the form of the
[design note](../../../docs/superpowers/specs/2026-12-28-overrides-design.md), with the outline that is to be kept clear of
trees. The map has no building there that would have to go.

## Held against the lidar

**Against the lidar** (`compare.py`): over the 24 cells wholly under the model the middle difference is -0.3 m,
nine in ten between -2.9 and +1.8 m; the large ones are at the edge, where a cell holds the roof or the
ground. Area 115 m2 against 129 m2, the lidar's counted in whole cells.
