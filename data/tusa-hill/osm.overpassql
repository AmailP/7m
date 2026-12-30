// The roads of the hill window behind the coast (two bricks, 37.944 to 37.998 N, 14.193 to
// 14.286 E, and a little round them), as OpenStreetMap had them at the date below, that of the
// coast window's extracts; sent to the Overpass API.
[out:json][timeout:180][date:"2026-12-11T22:08:07Z"];
(way[highway](37.940,14.185,38.000,14.295);way[railway](37.940,14.185,38.000,14.295);way[natural=coastline](37.940,14.185,38.000,14.295););
out tags geom;
