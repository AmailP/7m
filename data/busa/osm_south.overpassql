// The roads of the lake shores south of the Busa window, as OpenStreetMap had them
// at the date below, that of osm.overpassql; sent to the Overpass API.
[out:json][timeout:180][date:"2026-12-16T22:18:09Z"];
(way[highway](45.820,10.800,45.852,10.925);way[railway](45.820,10.800,45.852,10.925);way[natural=coastline](45.820,10.800,45.852,10.925););
out tags geom;
