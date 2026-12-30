# Licence of the baked scenes

This covers the baked real-road scenes, not the game's code. The code is under the MIT or
Apache 2.0 licence (see the README).

The scenes come as scene bricks: in the scene pack (in every release package) and online. A
set of them has three folders, and may have a fourth, each with its own licence file, which says what was changed:

- **`osm/`**, the map: roads, railway, coastline, water, buildings, walls, land cover, bridges,
  tunnels and places, with their tags. It holds data from OpenStreetMap and from nothing else,
  so it is made available under the [Open Database License (ODbL)
  1.0](https://opendatacommons.org/licenses/odbl/1-0/). You may copy, share and adapt it as
  long as you keep its credit and offer any database you derive from it under the same licence.
- **`open/`**, the ground, as measured or made from a map with heights, what stands on it and outlines of houses
  from an open technical map, under its sources' own licences, with nothing from OpenStreetMap in it.
- **`metadata/`**, what we chose for the game ourselves (where a car starts, where a ground of
  the game's own stands), under the licence of the game's code.
- **`overrides/`**, what the game puts over the bricks when it draws them, in three parts with terms of their own:
  `osm/` for what is drawn on the map (ODbL 1.0), `open/` for work of ours with figures read in open data (the licence
  of the game's code, with the credits of the two lidar surveys named below and of two maps of the Region, named in
  `overrides/LICENCE.txt`) and `ours/` for the rest of our own work (the licence of the game's code). It holds models of
  trees and landmarks and says where the landmarks stand and which of the map's buildings and walls each stands for.
  [`models/LICENCE.md`](models/LICENCE.md) says which file was read in what.

The game puts them together when it draws a place. Nothing it makes that way is stored
or passed on.

## Sources and credits

- **The map:** © OpenStreetMap contributors, ODbL 1.0.
  <https://www.openstreetmap.org/copyright>
- **The ground of the coast road (lidar):** Ministero dell'Ambiente e della Sicurezza Energetica —
  Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar), CC BY 4.0.
  <https://gn.mase.gov.it> Modified: resampled onto a 2 m grid, small holes filled; the steps
  in the ground, the heights over it and the flat surfaces found in it; the made ground of the hill of Tusa
  (below) starts at its heights.
- **The ground of the Busa (lidar):** Provincia Autonoma di Trento, LiDAR PAT 2014 / 2018
  (terrain model and first-return surface model; Servizio Geologico), CC BY 4.0.
  <https://siat.provincia.tn.it/geonetwork/> Modified: averaged from 0.5 m onto a 2 m grid,
  small holes filled; the steps in the ground, the heights over it and the flat surfaces
  found in it. And the walls and towers of Arco's castle measured in it, for its model and its place.
- **The outlines of houses in `open/`, on the coast:** Regione Siciliana - SITR, Carta Tecnica
  Regionale 1:10.000, 2012-2013, CC BY 4.0. <https://www.sitr.regione.sicilia.it> Modified: the
  outlines of buildings and huts alone, on whole centimetres, without their courtyards; those in
  which the lidar shows nothing standing, or of under 1 m², left out.
- **The ground far round and in the holes of the lidar:** produced using Copernicus WorldDEM-30
  © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS
  by the European Union and ESA; all rights reserved. The organisations in charge of the
  Copernicus programme by law or by delegation do not incur any liability for any use of
  the Copernicus WorldDEM-30. Whoever passes the scene on passes on this notice and this
  sentence with it. Modified: means of two by two posts for the far ground, its posts in whole
  centimetres in the holes; joined with the map below into the ground of the hill of Tusa.
- **The ground of the hill of Tusa, where there is no lidar:** Carta Tecnica Regionale 1:10.000,
  2012-2013: Regione Siciliana - SITR, CC BY 4.0. <https://www.sitr.regione.sicilia.it>
  Modified: cut to a window; the heights of its contours, spot heights, roads, walls and streams, and the
  places of its houses and bridges, joined with the Copernicus model into a ground on nodes
  2 m apart, and the steps found in it.

## Used as a reference only (nothing copied into the scene)

For the coast road (nothing of the kind was used for the Busa):

- Copernicus Sentinel-2 imagery (2025), to check the colours of the ground, the sea and
  the hills: contains modified Copernicus Sentinel data 2025.
- Photographs and films of the places, to judge shapes and colours.

Landmarks, houses and vegetation are simplified low-poly models made for the game; they
are not surveys of the real objects.

## Bricks and scene files published before

The bricks of format v11 (still online for the versions of the game that read them) and the
scene files of earlier releases were made from the sources above, but for the Carta Tecnica Regionale, and from two more:

- **Etna:** TINITALY 1.1, 10 m elevation model of Italy, INGV, CC BY 4.0: Tarquini S.,
  Isola I., Favalli M., Battistini A., Dotta G. (2023), doi:10.13127/tinitaly/1.1.
  <https://doi.org/10.13127/tinitaly/1.1>. Modified: interpolated bicubically from its 10 m
  posts onto the scene's 2 m nodes, with the roads, junctions and cuttings carved in.
- **Road widths and ground types of the coast road:** measured on the AGEA orthophotos of 2019
  (20 cm) shown by the map service of the Regione Siciliana (SITR), with the junction islands,
  river beds and terraces; some features the map lacks were drawn from them.
  <https://map.sitr.regione.sicilia.it> No part of the pictures is in the scene: the
  measurements are numbers and the drawn features outlines of our own.

In them the map and the elevation data were worked together: the scene files, and the `osm/`
folder of the v11 bricks, are ODbL databases that also hold heights of roads, buildings and
trees made from the CC BY 4.0 elevation data. Whether such material may be relicensed as part of
an ODbL database without the source's agreement is not settled; both licences are honoured by the
credits. Today's bricks keep the two apart.
