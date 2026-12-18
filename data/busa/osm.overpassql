// The roads of the Busa window, as OpenStreetMap had them at the date below (the state
// the scene was baked from): tools/fetch-data.sh busa sends this to the Overpass API.
[out:json][timeout:180][date:"2026-12-16T22:18:09Z"];
(way[highway](45.850,10.795,45.948,10.930);way[railway](45.850,10.795,45.948,10.930);way[natural=coastline](45.850,10.795,45.948,10.930););
out tags geom;
