# The yard beside Torre Selichente

- Licence: MIT OR Apache-2.0
- Group: open
- Credit: Ministero dell'Ambiente e della Sicurezza Energetica — Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar), CC BY 4.0, https://gn.mase.gov.it
- Credit: Regione Siciliana - SITR, Carta Tecnica Regionale 1:10.000, 2012-2013, CC BY 4.0, https://www.sitr.regione.sicilia.it
- Credit: Ortofoto AGEA 2019; AGEA; Regione Siciliana - S.I.T.R. (Sistema Informativo Territoriale Regionale), https://map.sitr.regione.sicilia.it
- Measured from: the Ministry's lidar; the Region's technical map 1:10,000; our measurements on the aerial photo of 2019; our own drawing

`models/build.sh selichente-yard` builds it into `assets/overrides/open/models/selichente-yard.glb`: the outbuilding, two low
garden walls and a pergola beside the [tower](../selichente-tower/README.md).

| Part | Triangles near / far | Solid shapes | Zero | Under the ground |
|---|---:|---|---|---:|
| `yard` | 182 / 42 | the outbuilding, two walls, four posts | the lawn between them, 19.0 m above the sea, 38.01453 N 14.20889 E (lidar) | 2 m |

| Figure | Value | Source |
|---|---|---|
| Outbuilding: length, width, turn | 8.1 by 4.8 m, 5 degrees anticlockwise from east | map 1:10,000 |
| Its roof, nearly level | 3.1 m up | lidar |
| | drawn at 3.4 m, clear of the terrace behind it, which the lidar has level with the roof | own |
| Tiled roof | | photo |
| Door and window to the lawn | | assumed |
| The two garden walls' ends | | photo |
| Their height and thickness | 0.8 and 0.35 m | own; the lidar has 1 to 2 m of wall and growth there |
| Pergola: size, turn | 6.0 by 4.4 m, 38 degrees | photo |
| | 2.7 m high | own |
| Colours | | own |

The outbuilding stands in the edge of a terrace: the lawn before it lies at 18.9 m, the terrace behind it at 21.9 m. The
survey's ground has the outbuilding's own roof in it, at 22.1 m, so in the game a bank rises over the lawn's last two
metres and covers part of the front. New heights in an outline, a later stage of the design note, are for this.

## The place

[`assets/overrides/open/selichente-yard.ron`](../../../assets/overrides/open/selichente-yard.ron) places it, in the form of the
[design note](../../../docs/superpowers/specs/2026-12-28-overrides-design.md), with the outline that is to be kept clear of
trees.

## Left out

The lawn, the gravel forecourt and the gravel drive from the coast road (photo): a places' file has no ground cover and no way.
