# The Busa to the border in the south, to Sarche in the north, and over Monte Bondone

Design note, 1 January 2027. Asked for by the contributor (AmailP), who chose the extents on that day, the last of the three after he had seen the first two. The
owner has not been asked about the wider area yet.

**Why.** The Busa's ground ended 1 km south of Torbole and 2.5 km short of Dro. The contributor wants to drive on along the lake, up the valley of the Sarca, and over
Monte Bondone.

## What is added

ETRS89 / UTM 32N, kilometres, in the Province's tiles of 500 m. The older square (E 640 to 649, N 5,080 to 5,089) stays as it is.

| | East | North | Tiles of each model |
| --- | --- | --- | --- |
| Both shores of the lake to the province's border | 640 to 649 | 5,076 to 5,080 | 129 |
| The valley by Dro and the Marocche | 644 to 651 | 5,089 to 5,096 | with the next two |
| On by Pietramurata to Sarche | 644 to 652 | 5,096 to 5,102.5 | 436 in the three |
| The whole Lago di Toblino | 650 to 654 | 5,100.5 to 5,103.5 | |
| The Cavedine valley and Monte Bondone, less what the others have | 650 to 663 | 5,091 to 5,106 | 676 |

Where the Province has no tile (the south-west corner, which is Lombardy) there is none.

- **South.** The east shore road (SS249) to the border past Tempesta, with its tunnels. Pregasina, and the west shore road (SS45bis): the long Galleria dei Titani, then 2.4 km
  with it on measured ground, through three short tunnels and a rock shelter.
- **North.** The valley road (SS45bis) by Ceniga, Dro, Pietramurata and Pergolese to Sarche, Drena on its slope, Lago di Cavedine and Lago di Toblino.
- **Monte Bondone.** The bounds follow the mountain road, the SP85, which lies in them from end to end: from the west bank of the Adige at Trento by Candriai, Vaneze, Vason and
  the Viote down to the valley. With it come the villages of the Cavedine valley from Masi di Vigo to Vezzano and all the summits (Monte Cornetto: 2,178 m on the map,
  2,180 m in the lidar). Trento is left out: the ground ends at the Adige.

## Sources: none that is new

- Ground and surface: "LiDAR PAT 2014 / 2018", CC BY 4.0, as before. The Province's text grids become GeoTIFFs of whole centimetres as the files on the
  list are. The converter was held against four files of the list: the same heights, place and tags.
- Map: OpenStreetMap as it was on 16 December 2026, the dates of the Busa's extracts, so that roads and houses meet at the seams. Six files beside
  the old ones, their queries in `data/busa/`. The objects that two extracts both hold are the same in both.
- The boxes of the map follow the lidar but for two places. In the south they go on past it: 3.1 km of the west shore road and 1.2 km of the east shore road
  lie on the coarse 30 m model. North-east of Arco a strip of 1.3 km² has the lidar and no map. Both can be put right with the next extract; each changes bricks.
- The lakes' outlines are in `osm_water.json` already, which covers 73 x 73 km.

## Ways considered

- *South only to the border (chosen)*, or on to Limone on the Ministry's lidar (1 m, a narrow strip along the shore), or to Malcesine on Veneto's 5 m model
  (IODL 2.0, a licence the CC Baker does not take). The two are left for later: each needs the owner's word.
- *North to Dro alone, or to Sarche (chosen).*
- *One new extract of the whole map*, or *small ones beside the old (chosen)*: the old files and their checksums stay, as for the hill of Tusa.

## Limits

The box round all of the Busa's ground is now 23 x 30 km. The CC Baker holds one grid of 2^28 nodes at the most, 32 x 32 km: much further in any direction needs
another way of reading regions that touch. A bake of the area took 13 GB of memory.

## What was looked at

- **The older ground.** Baked without the new files, the lists give the set that was online until 1 January, to the byte.
- **Drives without a picture** (la Scheggia).
  - The east shore road from Torbole to its end, 6.5 km, and 5.1 km of it back north: no wheel off, nothing hit.
  - The west shore road, southward only, to 45.8245° N, some 1.1 km short of its end on the map: one clip of 0.4 s off the asphalt, nothing hit.
  - The valley road by Dro to past Toblino: 76 starts, nothing hit; six of them left the asphalt for 0.07 to 0.33 s, in three places.
  - The mountain road, the valley road of Cavedine and the road by Garniga (SP85, SP84, SP25): 114 starts, of them 92 on a road with a name that the driver can be told to
    follow. 74 ran clean, 68 km. Six had light touches in tight bends or ran off the road, the longest for 5.7 s near Vason. Twelve say nothing: six never moved, two did not
    start, and four were sent after another road of the same name (one of these ran into a wall at 43 km/h and stayed there). The 22 on roads without a name say
    nothing either, so most of the road by Garniga is not driven.
- **Pictures.** The east shore from the places of the contributor's photographs: the bay, the cliff and the tunnels' mouths stand where they are in life. Not as in life, by the game's
  own rules: block walls where there is bare rock, guard rails where there is a stone parapet, no cypresses at the tunnel.
- **Frame rate.** 26 to 176 frames a second on `high` in eight places, and up to 3.5 times apart in one place on one day: the machine had much other work. To be measured again on a quiet
  one before anything is said about the floor of 60.
- **A fault of the game that the new ground shows**, to be mended in a change of its own: high up no houses and trees are drawn. (Mended the same day:
  [design.md](../../design.md), "Render origin".)

## Not in this change

No code. No start, landmark, tree rule or ground colour for the new places.

## Online

Uploaded by the contributor's word on 1 January 2027, 13:38 (the south and the valley to Sarche) and 16:53 (Cavedine and Monte Bondone), into the set the owner had
published on 30 and 31 December: only objects of the Busa's region and three lists changed. The contributor had reported the owner's word
for publishing the Busa on 29 December; the owner was not asked about the wider area before the upload, and was told afterwards.
The source files were not in the project's store then; without them both bakers stop. They have been since the evening of that day.
