# The sculpture in the riverbed

- Licence: MIT OR Apache-2.0
- Group: open
- Credit: Ministero dell'Ambiente e della Sicurezza Energetica — Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar), CC BY 4.0, https://gn.mase.gov.it
- Measured from: the Ministry's lidar; our own drawing

`models/build.sh riverbed-sculpture` builds it into `assets/overrides/open/models/riverbed-sculpture.glb`: two thick
upright slabs with a narrow way between them, a white one towards the sea and a black one inland. Each is open, limbs
under one bowed top, and their openings line up only in part. The shapes are our own.

| Part | Triangles near / far | Solid shapes | Zero | Under the ground |
|---|---:|---|---|---:|
| `slabs` | 708 / 352 | two limbs of the white slab, three of the black one, what is over them | 24.0 m above the sea, 37.99892 N 14.27126 E (lidar) | 2 m |

| Figure | Value | Source |
|---|---|---|
| Turn | the slabs run 25 degrees clockwise from east | lidar |
| Width | 13 m | lidar: 13.5 m, good to about a cell and a half (3 m) |
| Height | 17 m, the black slab 16 m | lidar: 16.7 m in the highest cell; published: 18 m |
| Two slabs, white and black | | published |
| Which one faces the sea | the white one | worked out from the skylines in two photos against the Copernicus height model (WorldDEM-30, cells of about 30 m): behind the white side stand mountains, 5 to 10 degrees high, which are to the south; behind the black side the skyline is low, as towards the sea |
| Thickness, the way between them | 1.2 and 0.5 m | own |
| Outlines and openings | | own shapes, by eye |

The solid shapes are upright: at a car's height the white slab's outer limb bows about 0.3 m out past its own.

## The place

[`assets/overrides/open/riverbed-sculpture.ron`](../../../assets/overrides/open/riverbed-sculpture.ron) places it from the
lidar, in the form of the [design note](../../../docs/superpowers/specs/2026-12-28-overrides-design.md), with the outline that
is to be kept clear of trees.
