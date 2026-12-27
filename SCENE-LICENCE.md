# Licence of the baked scenes

This covers the baked real-road scenes, not the game's code. The code is under the MIT or
Apache 2.0 licence (see the README).

The scenes come as scene bricks: in the scene pack (in every release package) and
online. They are databases made from the sources below, kept in two sets, each with its own licence file:

- **`osm/`**, the map set (roads, junctions, structures, buildings, trees, land cover, the
  roads' carving, the pictures from above): derived from OpenStreetMap data, so it is made
  available under the [Open Database License (ODbL)
  1.0](https://opendatacommons.org/licenses/odbl/1-0/). You may copy, share and adapt it as
  long as you keep these credits and offer any database you derive from it under the same
  licence.
- **`open/`**, the heights set: the ground as measured, only resampled, with nothing from the
  map in it, under its sources' own licences.

## Sources and credits

- **Roads, railway, coastline, lakes, buildings, land cover:** © OpenStreetMap
  contributors, ODbL 1.0. <https://www.openstreetmap.org/copyright>
- **Terrain, `tusa-cefalu`:** Ministero dell'Ambiente e della Sicurezza Energetica —
  Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar), CC BY 4.0.
  <https://gn.mase.gov.it> Modified: resampled to the scene's 2 m grid, with the roads,
  junctions, embankments and cuttings carved in.
- **Terrain, `busa`:** Provincia Autonoma di Trento, LiDAR PAT 2014 / 2018 (terrain model
  and first-return surface model; Servizio Geologico), CC BY 4.0.
  <https://siat.provincia.tn.it/geonetwork/> Modified: averaged from 0.5 m onto the
  scene's 2 m grid, with the roads, junctions, embankments and cuttings carved in and
  drawn beds under the lakes.
- **Terrain, Etna (the world area `etna`):** TINITALY 1.1, 10 m elevation model of
  Italy, INGV, CC BY 4.0: Tarquini S., Isola I., Favalli M., Battistini A., Dotta G.
  (2023), doi:10.13127/tinitaly/1.1. <https://doi.org/10.13127/tinitaly/1.1>. Not lidar.
  Modified: interpolated bicubically from its 10 m posts onto the scene's 2 m nodes,
  with the roads, junctions and cuttings carved in.
- **Road widths and ground types, `tusa-cefalu`:** measured on the AGEA orthophotos of 2019
  (20 cm) shown by the map service of the Regione Siciliana (SITR), with the junction islands,
  river beds and terraces; some features the map lacks were drawn from them.
  <https://map.sitr.regione.sicilia.it> No part of the pictures is in the scene: the
  measurements are numbers and the drawn features outlines of our own.
- **Panorama and lidar hole filling:** produced using Copernicus WorldDEM-30 © DLR e.V.
  2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by
  the European Union and ESA; all rights reserved. The organisations in charge of the
  Copernicus programme by law or by delegation do not incur any liability for any use of
  the Copernicus WorldDEM-30. Whoever passes the scene on passes on this notice and this
  sentence with it.
  Modified: resampled to 60 m, shifted by the median lidar −
  Copernicus difference, blended into the lidar; in `busa` also the levels of the lakes
  beyond the lidar, and the cells of their beds and shores set from those levels.

## Used as a reference only (nothing copied into the scene)

For `tusa-cefalu` (nothing of the kind was used for `busa`):

- Copernicus Sentinel-2 imagery (2025), to check the colours of the ground, the sea and
  the hills: contains modified Copernicus Sentinel data 2025.
- Photographs and films of the places, to judge shapes and colours.

Landmarks, houses and vegetation are simplified low-poly models made for the game; they
are not surveys of the real objects.

## Open point

The map set (`osm/`) holds content made from CC BY 4.0
elevation data inside an ODbL database: the heights of roads, buildings and trees. Both licences are honoured here by the credits above,
but whether CC BY 4.0 material may be relicensed as part of an ODbL database without the
source's agreement is not settled. If the Ministry, the Province or INGV objects, what is
made from its data is the part to take out or to license separately. The heights set
(`open/`) is apart for this reason.
