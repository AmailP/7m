# The restaurant on the beach

- Licence: MIT OR Apache-2.0
- Group: open
- Credit: Ministero dell'Ambiente e della Sicurezza Energetica — Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar), CC BY 4.0, https://gn.mase.gov.it
- Credit: Ortofoto AGEA 2019; AGEA; Regione Siciliana - S.I.T.R. (Sistema Informativo Territoriale Regionale), https://map.sitr.regione.sicilia.it
- Measured from: the Ministry's lidar; our measurements on the aerial photo of 2019; our own drawing

`models/build.sh lampare-restaurant` builds it into
`assets/overrides/open/models/lampare-restaurant.glb`. The [open canopy](../open-canopy/README.md) beside it and the
[table](../table/README.md) are models of their own.

| Part | Triangles near / far | Solid shapes | Zero | Under the ground |
|---|---:|---|---|---:|
| `restaurant` | 359 / 88 | the walls, five posts | 3.6 m above the sea at the middle, 38.01067 N 14.25077 E (lidar) | 2.5 m |

The ground at the restaurant's walls lies from 0.4 m under its zero to 3.7 m over it, on the side of the
rock (lidar).

| Figure | Value | Source |
|---|---|---|
| Restaurant: length, width | 27.2 by 13.0 m, each to about a metre | lidar |
| Its turn | long side 107 degrees anticlockwise from east (105 to 108) | lidar |
| Walls' top, ridge | 8.9 and 10.3 m up | lidar: along the edges 8.7 to 9.3 m, along the ridge 9.6 to 10.3 m |
| Roof on four slopes | | photo |
| Two storeys, the upper floor 4.6 m up | | own |
| Cornice and parapet, the roof 0.45 m behind them | | own |
| Five bays: doors on balconies, the arched gate, the doors below; two windows in the north end | | own |
| The south end and the back are plain | | assumed |
| Front canopy | 2.5 m deep | photo, a grey strip there, to about half a metre |
| | 3.1 m up at the wall, 2.8 m at the edge, from beside the gate, which stays free, to past the north end | own |
| Its five posts, beside the glazed doors; two downpipes on the front | | own |
| Colours | | own |

For comparison, the restaurant measures 26.8 by 11.8 m on the photo, turned 107 to 109 degrees.

## The place

[`assets/overrides/open/lampare-restaurant.ron`](../../../assets/overrides/open/lampare-restaurant.ron) places the restaurant from the lidar, in the form of the
[design note](../../../docs/superpowers/specs/2026-12-28-overrides-design.md). It has the outline that is to be kept clear of
trees, which takes in the balconies and the front canopy. The map's building
that goes for it, and the one that goes for the canopy, are named in [`lampare.json`](../../../assets/overrides/osm/lampare.json).

## Left out, and held against the lidar

A roof terrace sunk about 1 m into the restaurant's roof (lidar, photo) is left out.

**Against the lidar** (`compare.py`): over the 80 cells wholly under the restaurant the middle difference is
-0.2 m, nine in ten between -0.4 and +0.5 m. Area 406 m2 against 554 m2, which takes in whole cells and the
trees at its back.
