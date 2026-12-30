# The steel pyramid on the hill

- Licence: MIT OR Apache-2.0
- Group: open
- Credit: Ministero dell'Ambiente e della Sicurezza Energetica — Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar), CC BY 4.0, https://gn.mase.gov.it
- Credit: Ortofoto AGEA 2019; AGEA; Regione Siciliana - S.I.T.R. (Sistema Informativo Territoriale Regionale), https://map.sitr.regione.sicilia.it
- Measured from: the Ministry's lidar (the ground); our measurements on the aerial photo of 2019; our own drawing

`models/build.sh steel-pyramid` builds it into `assets/overrides/open/models/steel-pyramid.glb`. It is a
tall pyramid on three sides in weathered steel, with a thin dark slit up its western edge.

| Part | Triangles near / far | Solid shapes | Zero | Under the ground |
|---|---:|---|---|---:|
| `pyramid` | 37 / 3 | five, one on the other, each as wide as the steel at its foot; the lowest as at the lowest corner's ground, the second as 1.5 m over its foot | the ground at its middle | 10 m, for the slope |

| Figure | Value | Source |
|---|---|---|
| Height over the ground at its middle | 30 m | published; its shadow on the photo gives about 29 m |
| Three corners, from the middle, east and north | -11.3, 5.7; 6.7, 7.7; 4.7, -12.8 m, each to about 2 m | photo |
| Place | 37.99980 N 14.27864 E | photo, the middle of the three corners |
| How far each corner's ground lies under the middle's | 6.3, 1.5 and 2.0 m, good to a few decimetres | lidar |
| The top stands over the middle | | own |
| A long slit up the western edge | | published: descriptions of the work |
| Its width across the edge, its ends | 0.4 m; 3 and 26 m up | own, an estimate: no description found gives them |
| Colour, one plain rust brown | | own |

The photo was at hand at 2 m a pixel here. The survey of 2008 is older than the pyramid: it gives the ground alone.

## The place

[`assets/overrides/open/steel-pyramid.ron`](../../../assets/overrides/open/steel-pyramid.ron) places it, in the form of the
[design note](../../../docs/superpowers/specs/2026-12-28-overrides-design.md), with the outline that is to be kept clear of
trees.

The map's building that goes for it is named in [`steel-pyramid.json`](../../../assets/overrides/osm/steel-pyramid.json).

## Left out

- A long dark block that lies on the ground south of the pyramid. The photo of 2019 shows a thin dark line there, about 32 m
  south of the middle, 16 m long and a pixel or two wide: too little to take its width and height from. The survey of
  2008 and the Region's map (surveyed there in 2003) are older than both.
- The bare pale earth round the pyramid and the track that climbs to it (photo): a places' file has no ground cover and no way.
