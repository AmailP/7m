// Buildings, walls, land cover, waterways and sign nodes of the Busa window, as
// OpenStreetMap had them at the date below: tools/fetch-data.sh busa sends this to the
// Overpass API.
[out:json][timeout:180][date:"2026-12-16T22:22:12Z"];
(way[building](45.850,10.795,45.948,10.930);way[barrier](45.850,10.795,45.948,10.930);way[natural](45.850,10.795,45.948,10.930);way[landuse](45.850,10.795,45.948,10.930);way[waterway](45.850,10.795,45.948,10.930);way[man_made](45.850,10.795,45.948,10.930);node[place](45.850,10.795,45.948,10.930);node[highway](45.850,10.795,45.948,10.930);node[traffic_sign](45.850,10.795,45.948,10.930);node[crossing](45.850,10.795,45.948,10.930););
out tags geom;
