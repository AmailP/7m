// Buildings, walls, land cover, waterways and sign nodes of the lake shores south of the Busa window, as
// OpenStreetMap had them at the date below, that of osm_extra.overpassql; sent to the Overpass API.
[out:json][timeout:180][date:"2026-12-16T22:22:12Z"];
(way[building](45.820,10.800,45.852,10.925);way[barrier](45.820,10.800,45.852,10.925);way[natural](45.820,10.800,45.852,10.925);way[landuse](45.820,10.800,45.852,10.925);way[waterway](45.820,10.800,45.852,10.925);way[man_made](45.820,10.800,45.852,10.925);node[place](45.820,10.800,45.852,10.925);node[highway](45.820,10.800,45.852,10.925);node[traffic_sign](45.820,10.800,45.852,10.925);node[crossing](45.820,10.800,45.852,10.925););
out tags geom;
