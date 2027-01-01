// The roads of the valley north of the Busa window, to Sarche (three
// boxes, as the lidar's tiles there lie), as OpenStreetMap had them at
// the date below, that of osm.overpassql; sent to the Overpass API.
[out:json][timeout:180][date:"2026-12-16T22:18:09Z"];
(way[highway](45.946,10.857,46.002,10.951);way[railway](45.946,10.857,46.002,10.951);way[natural=coastline](45.946,10.857,46.002,10.951);
 way[highway](46.002,10.857,46.042,10.964);way[railway](46.002,10.857,46.042,10.964);way[natural=coastline](46.002,10.857,46.042,10.964);
 way[highway](46.042,10.857,46.070,10.991);way[railway](46.042,10.857,46.070,10.991);way[natural=coastline](46.042,10.857,46.070,10.991););
out tags geom;
