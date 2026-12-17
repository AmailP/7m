# Licence of the baked scene files

This covers the baked real-road scenes (`tusa-cefalu.m7scene`, `busa.m7scene`), not the
game's code. The code is under the MIT or Apache 2.0 licence (see the README).

Each scene file is a database made by the baker (`m7-bake`) from the sources below. It is
derived from OpenStreetMap data, so it is made available under the
[Open Database License (ODbL) 1.0](https://opendatacommons.org/licenses/odbl/1-0/). You may
copy, share and adapt it as long as you keep these credits and offer any database you
derive from it under the same licence.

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
- **Panorama and lidar hole filling:** contains modified Copernicus DEM data, © DLR e.V.
  2010-2014 and © Airbus Defence and Space GmbH 2014-2018, provided under COPERNICUS by
  the European Union and ESA. Modified: resampled to 60 m, shifted by the median lidar −
  Copernicus difference, blended into the lidar; in `busa` also the levels of the lakes
  beyond the lidar, and the cells of their beds and shores set from those levels.

## Used as a reference only (nothing copied into the scene)

For `tusa-cefalu` (nothing of the kind was used for `busa`):

- Copernicus Sentinel-2 imagery (2025), to check the colours of the ground, the sea and
  the hills: contains modified Copernicus Sentinel data 2025.
- AGEA orthophotos (2019, 20 cm, via the Sicilian regional map service), to measure road
  widths, ground cover and junction islands. The measurements (no imagery) are kept in
  `crates/m7-scene/measurements/`.
- Photographs and films of the places, to judge shapes and colours.

Landmarks, houses and vegetation are simplified low-poly models made for the game; they
are not surveys of the real objects.

## Open point

The terrain is CC BY 4.0 data inside an ODbL database. Both licences are honoured here by
the credits above, but whether CC BY 4.0 material may be relicensed as part of an ODbL
database without the source's agreement is not settled. If the Ministry or the Province
objects, the terrain layer of its scene is the part to take out or to license separately.
