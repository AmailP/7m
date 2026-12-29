# The open canopy by the restaurant on the beach

- Licence: MIT OR Apache-2.0
- Group: ours
- Credit: Ortofoto AGEA 2019; AGEA; Regione Siciliana - S.I.T.R. (Sistema Informativo Territoriale Regionale), https://map.sitr.regione.sicilia.it
- Measured from: our measurements on the aerial photo of 2019; our own drawing

`models/build.sh open-canopy` builds it into `assets/overrides/ours/models/open-canopy.glb`. It is our own work: its
sizes and its place are our own measurements on the aerial photo, and the rest is drawn by us.

| Part | Triangles near / far | Solid shapes | Zero | Under the ground |
|---|---:|---|---|---:|
| `canopy` | 212 / 52 | eight posts, two sides of the fence | the ground at its middle | 2.5 m |

| Figure | Value | Source |
|---|---|---|
| Length, width | 12 by 7 m | photo |
| Turn | 34 degrees clockwise from east | photo |
| Place | 38.01087 N 14.25073 E | photo |
| Two pale strips on its roof | | photo |
| Height | 2.9 m | own |
| Posts, beams, fence | | own |
| Colours | | own |
| Tables under it | eight, in two rows of four, 2.7 m apart along it and 3 m across | own |

On the photo the pale area goes on about 2 m past the side by the [restaurant](../lampare-restaurant/README.md), up to
the rock. It is taken as paving (assumed).

## The places

[`assets/overrides/ours/open-canopy-and-tables.ron`](../../../assets/overrides/ours/open-canopy-and-tables.ron) puts the canopy in its place and the
[table](../table/README.md) eight times under it, each standing on the game's ground, with the canopy's roof as
the outline that is to be kept clear of trees. It has the form of the
[design note](../../../docs/superpowers/specs/2026-12-28-overrides-design.md).
