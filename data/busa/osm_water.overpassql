// The water areas mapped as ways, with a shoreline over 300 m, in the Busa's panorama
// (73 x 73 km), as OpenStreetMap had them at the date below: tools/fetch-data.sh busa
// sends this to the Overpass API. (The relations are asked for apart, in
// osm_water_rel.overpassql: together the request is too heavy for the public service.)
[out:json][timeout:300][date:"2026-12-16T23:23:00Z"];
way[natural=water](if: length() > 300)(45.57,10.39,46.23,11.33);
out geom;
