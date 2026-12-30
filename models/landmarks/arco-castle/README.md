# Arco's castle

- Licence: MIT OR Apache-2.0
- Group: open
- Credit: Provincia Autonoma di Trento, LiDAR PAT 2014 / 2018 (Servizio Geologico), under CC BY 4.0
- Measured from: the Province's lidar; merlons, openings and colours by eye

The castle on the rock over Arco, in the Busa: five drawn parts, 1,476 triangles, a lighter version
of each for far away, 312 in all, and the plain shapes a car is to hit. The game draws
it and a car hits it where a set of scene bricks has it in its `overrides/`; it is not compiled in. The trees and cliff traces lie beside its
place's file, separate from the model.

## Building and placing the parts

```sh
models/build.sh arco-castle
```

Blender 5.3.1 builds `assets/overrides/open/models/arco-castle.glb` from `build/001-build.py`,
`rock.json` and the shared helpers. The intermediate `.blend` stays in `target/models/arco-castle/`.
The tracked `built.txt` records the inputs and output. The app tests filtered by
`landmark_models::` and `built_txt` read the GLB with the shared reader and check its form and
provenance.

The empty root is `arco-castle`; the five drawn parts, their lighter versions and
their solid shapes are its direct children. The drawn parts' five plain materials are `stone`, `stone_worn`, `stone_pale`, `opening` and `rock` (the skirts, not terrain).
There are no images or textures. In the GLB, +X is east, +Y up, and −Z north, in metres aligned
to the ETRS89 / UTM 32N grid. Grid north here is about 1.36° east of true north, from the grid
convergence at the keep's longitude.

Each mesh is relative to its own foot. Its vertical zero is the height, rounded to the nearest
decimetre, of the 0.5 m lidar terrain cell that holds that foot. The translations on the nodes
arrange the castle around the keep for inspection. The game uses the part's local
geometry and the placement's own position and heading, **not** these translations as well.

| Node | Triangles | UTM east, north | Ground (m a.s.l.) | Latitude, longitude |
|---|---:|---|---:|---|
| `keep` | 500 | 646394.1, 5087086.1 | 231.3 | 45.921747, 10.887958 |
| `summit_tower` | 104 | 646451.0, 5087186.2 | 284.2 | 45.922635, 10.888722 |
| `ring_wall` | 332 | 646447.5, 5087189.0 | 283.8 | 45.922661, 10.888678 |
| `long_wall` | 196 | 646393.9, 5087126.25 | 242.4 | 45.922108, 10.887968 |
| `palace` | 344 | 646435.2, 5087079.3 | 242.5 | 45.921677, 10.888486 |

The trial used 283.0 m for the ring and 247.0 m (the room's top) for the palace. The geometry is
rebuilt about the two terrain heights above, without shifting the surveyed walls or roofline.

## The walls' bases

The masonry has its own bases, specified in the builder below the measured terrain beside the
walls (generally by 2–2.5 m, an allowance for coarser ground). Where needed it has a separate,
closed, rock-coloured skirt below that base. `rock.json` is the lower bound used for those skirts,
not a shape drawn by the model. The builder samples the sheet every 0.5 m along a wall, along the
centre and outside both faces, and extends the skirt to 0.5 m below the lowest sample on the
adjacent stretches. These margins are estimates, not measurements of foundations.

`survey/rock.py` makes the 155 × 285 m sheet on a 5 m grid. It starts at the lowest terrain cell
within 2 m on either axis, less 1 m, and lowers the corners until the triangulated sheet is under
that bound at each terrain cell centre. The trial's outer three rows are lowered 30, 12 and 4 m
respectively, to tuck the sheet beneath the coarser ground it was made for. The asset exports no
sheet, so any future near or far ground comes from the ground data, not from this GLB.

## From far away

Each part names a node `lighter_<part>` (its custom property `m7_lighter`), which stands where the
part stands and is drawn in its place in the far view, shaded flat: from
350 m on `low`, 700 on `medium`, 900 on `high` (`loaded` in `assets/quality.json`). At a lens of 60 degrees (assumed) a pixel there is 0.56,
0.75 and, on 1,440 lines, 0.72 m.

| Part | Triangles | From far | Left out |
|---|---:|---:|---|
| `keep` | 500 | 100 | the merlons' forks and thickness, the smallest window, the walls' level tops |
| `summit_tower` | 104 | 28 | the slit, a step of the broken corner, the level inside |
| `ring_wall` | 332 | 55 | five of its twenty points; its inside, but for what looks north |
| `long_wall` | 196 | 48 | two of its thirteen points, its top where it runs level |
| `palace` | 344 | 81 | steps of 1 m or less in its tops, which become slopes |

- **What is under 0.5 m is left out, and a line may move by as much**, in plan or at its top. An
  arched opening is a plain pane of its area, a merlon two panes as high as the forked one is in the
  mean.
- **Level tops are left out**, but for the room's: by the lidar no ground from 350 m on looks down on
  the keep by more than 8 degrees within 700 m, 11 within 1,500 m and 16 beyond, where a wall's top
  of 1.5 m is 0.2 to 0.4 m.
- **What no eye on that ground sees is left out**: looked at from 120 places of it, every 15 degrees
  from 350 to 1,500 m away, 1.5 m over the lidar's ground, with the rock's sheet for ground and each
  triangle in a colour of its own. That took away the inside of the ring but for the stretches that
  look to the ridge in the north, the one ground higher than the castle; the inside of the keep's
  uphill wall and of its north-west merlons; the skirts on a wall's uphill side and those less than
  3.5 m deep. A camera that hangs in the air can see that they are gone.
- **Compared** in Blender side by side, near and lighter, from eight directions at 350, 700 and 900 m
  (720, 1080 and 1,440 lines) and from the photographs' places (510, 850 and 1,630 m). At most 83
  pixels of a picture differ by more than a tenth of the scale, in the views from the west and the
  north, single pixels along edges; from the photographs' places at most 30. Letting a line move by
  0.75 m instead took 50 more triangles away when it was tried, and gave twice as many such pixels
  from the north-west, with the long wall's top straightened against the sky. Not looked at in the
  game.

A lighter version has no solid shape: a car hits the part's own.

## What a car hits

Beside each part stand its solid shapes, never drawn: nodes named `solid_<part>_<n>` from 1 (or
`solid_<part>` for a part with one), in a material of their own, `solid`. Each stands where its
part's node stands and is built about the part's foot, so it is placed with the part. Each is an
upright convex prism, to be taken as the game takes a building: an outline seen from above, a foot
and a top.

| Part | Solid shapes | What they are |
|---|---:|---|
| `keep` | 6 | its three standing walls, the low uphill wall and its two stubs; the inside is open |
| `summit_tower` | 10 | one full block up to the level inside, 8.4 m over its foot, and the walls above it |
| `ring_wall` | 20 | one for each stretch between two traced points; the inside is open |
| `long_wall` | 12 | one for each stretch |
| `palace` | 13 | the room, full; one for each stretch of its walls |

- **A stretch of wall** has the drawn wall's own mitred corners and thickness, the lower of its two
  bases and the higher of its two tops, as the game takes the walls it draws itself. So the
  masonry is always inside; where a top slopes, the shape holds some air over it, up to 5.3 m on
  the long wall. That shows most at the long wall's lower end, which is drawn 1.2 m over the ground
  and is solid to 5.7 m.
- **What is drawn full is full**: the tower under its inner level and the palace's room. Whether
  either is hollow is not known.
- **Every opening is closed**, as it is in the drawn model, where windows and doors are dark panes
  on a whole wall: the ring wall's doorway (0.7 m wide), the room's door, the palace's and the
  keep's windows, the tower's slit. None is wide enough for a car.
- **The merlons** are inside the keep's walls, whose shapes go up to the merlons' tips.
- **The skirts have no shape**: they are under the ground.

The shapes have 244 sides, and a car's obstacles are 209 of them in number: where two shapes of a part
share a side, or one is built into the other, the side is no obstacle over the heights both have. What
stands under the other's foot or over its top is still one, and most neighbouring stretches differ in
both. All shapes are thicker than 40 cm, so none is taken as a single line, and a car meets each 10 cm
outside its drawn face, as it does a house's.

The build stops at a part without a solid shape and at an outline that is not convex. A test holds
every corner of the drawn masonry to a shape: within 0.3 m of it seen from above (a choice; frames
and panes stand up to 6 cm proud) and between its foot and its top.

## The place

Its files lie in [`assets/overrides/open/`](../../../assets/overrides/open/), in the form of the
[design note](../../../docs/superpowers/specs/2026-12-28-overrides-design.md).
The game reads the five parts' places and the trees through `m7_scene::placed`; the cliff it does not use yet, nor the
ground from far: it draws the crag from the bricks' own heights.
What of the map the castle takes the place of is [`assets/overrides/osm/arco-castle.json`](../../../assets/overrides/osm/arco-castle.json).

- `arco-castle.ron`: the five parts on their feet (the table above), turned with the grid's north;
  the trees' list with its outline; the ground kept from far, by its sheet alone, whose corners are
  its outline; the cliff's list.
- `arco-castle.trees.tsv` and `arco-castle.cliff.tsv`: the two lists, written by `survey/trees.py` and `survey/cliff.py`.
- `arco-castle.far.json`: the rock's sheet (`rock.json`) for the view from far, written by
  `survey/far.py`. The sheet is a grid on UTM 32N, so on the map it is
  turned by 1.36 degrees and its rows run along no parallel. The file gives its four corners in
  latitude and longitude, and a node's place is read between them: for column `c` of `columns` and
  row `r` of `rows`, both from 0 at the south-west, take `u = c / (columns - 1)` and
  `v = r / (rows - 1)`, and add the corners with the shares `(1-u)(1-v)` south-west, `u(1-v)`
  south-east, `uv` north-east, `(1-u)v` north-west. Over this sheet that is within 1 cm of the
  projection. Heights are metres above sea level, rows from the south, each from the west. Each cell
  is cut from its south-west to its north-east corner: the sheet is held under the lidar's ground
  with that cut alone. Its three outer rows are sunk ("The walls' bases").

What the castle takes the place of on the map is not here: it is drawn on OpenStreetMap, under
another licence.

## Surveys

With the original Province tiles in `LIDAR_DIR` (`dtm/*.asc`, `dsm_first/*.asc`), use Python with
NumPy. Pillow is only for the optional tree diagnostic picture, which stays outside the source
folders. The TSVs store geographic ETRS89 degrees (latitude first, six decimal places), with
metre heights to a decimetre. That is output precision, not an accuracy claim.

```sh
cd models/landmarks/arco-castle
PLACE=../../../assets/overrides/open
python3 -IB survey/rock.py  "$LIDAR_DIR" rock.json
python3 -IB survey/trees.py "$LIDAR_DIR" "$PLACE/arco-castle.trees.tsv"
python3 -IB survey/cliff.py "$LIDAR_DIR" "$PLACE/arco-castle.cliff.tsv"
python3 -IB survey/far.py   rock.json    "$PLACE/arco-castle.far.json"
python3 -IB survey/test_survey.py
```

**Trees.** 1,602 tops (92 cypress, 931 olive, 579 round) in the 320 × 310 m survey box. The
first-return surface minus the terrain gives height above ground. A top is a local maximum of
2.5–30 m in a square extending 2 m in each direction; ties between eligible cells go south
first, then west. Masks keep out the castle plans, two roofs north-west of the keep, and two
boxes over the first houses of the town, all located from the lidar. The cliff mask excludes
tops within about 4 m of broad steep bands, where the two surfaces disagree. At 60% of the top's height, the script estimates a crown radius from the area above that level.
A cypress is at least 7 m tall with a radius at most the greater of 1.3 m and 14% of its height.
An olive is at most 6.5 m tall with a radius at least 1 m. These are estimates for this hill;
the rest are round. A broad crown can give several tops and a tree under
another none. The list preserves the trial's corrected selection and exports only location,
height above ground and kind, not the terrain height. The game stands 1,486 of them: 116
lack the room a tree needs there. 28 of them are on ground steeper than 60 degrees, where it stands
no other tree.

**Cliff.** A first survey, which no reader takes yet: two traces along the rock's south-east and
east faces, 25 and 9 stations, 2 m apart on the grid. Each row holds its `trace` (1 or 2), the
crest's latitude, longitude and height (`top`), and the toe's (`foot`). The ground is a crag, not
an upright wall: along the profiles the toe lies 3 to 34 m out from the crest and 19 to 125 m under
it on trace 1 (69 to 83 degrees), 3 to 11 m out and 130 to 155 m under it on trace 2 (86 to 89
degrees). A profile runs along the grid and may cross the face at a slant, so the rock can be
steeper than that.

The script uses the terrain model only: the first-return surface disagrees on the cliff. It looks
north from N 5087020.25 to 5087084.25 every 2 m from E 646404.25 to 646452.25, then west from
E 646478.25 to 646440.25 every 2 m from N 5087080.25 to 5087096.25. On each profile it takes the
steep band that climbs most: adjacent cells at 60 degrees or steeper, gentle ledges up to 3 m
bridged, at least 2 m of run and 10 m of rise. Its high end is the crest, its low end the toe. On
trace 1 a crest counts only from N 5087040 on, which keeps to the cliff's upper tier. A missing
band breaks the trace. Each trace runs with high ground on its left.

Estimates: the windows, that limit and the thresholds, chosen by reading the profiles of this hill.
What the list does not hold:

- **The foot below a ledge.** Where a ledge wider than 3 m cuts the cliff, the toe is the upper
  tier's, and the rock falls on below it: stations 2 to 7 of trace 1 (E 646406 to 646416), 10 to 12
  (E 646422 to 646426) and 24 (E 646450). At stations 1, 8 and 9 the ledge is narrower and bridged,
  so the toe is the foot of both tiers. That is why the toe's height jumps, by up to 43 m from one
  station to the next: trace 1's toes are not one line of the hill and are not to be joined as one.
- **The lower tier, and so the cliff below the keep.** Trace 1 starts at E 646404, just east of the
  keep. The same rule finds a face farther west too, on the profiles from E 646394 to 646402: 32 to
  48 m high, its crest near N 5087040, some 37 m south of the keep's south corner. It is the lower
  tier, which goes on under the ledge to E 646412. It is not in the list.
- **The turn between the traces**, which do not join.

## Where the dimensions and colours come from

The source of the measurements is **Provincia Autonoma di Trento, LiDAR PAT 2014 / 2018**
(Servizio Geologico; 0.5 m terrain and first-return surface models),
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The original tiles are not included.
Changes: measured dimensions interpreted as simplified meshes; the terrain reduced to a lower
sheet for the skirts; surveyed heights and coordinates selected and converted to the lists above.
No map data was used.

- **Keep:** rectangle 11.7 × 14.1 m, turned 45°. Three walls at 252–255 m (sills about 252.5 m),
  the north-east wall at 233–235 m with returns at 240–241 m. Outside ground from 224.6 m on the
  south-west to 234.6 m on the north-east. The roofless inside is at 231.3 m.
- **Summit tower:** 6.5 × 7.0 m, top 298–300 m, level inside at 292.6 m; the south wall falls to
  293.5 m for 1.8 m at the broken south-east corner.
- **Ring wall:** twenty lidar points, tops 285.6–287.7 m, outside ground about 277–283 m.
- **Long wall:** straight, about 76 m, measured along its length (see the stations in the script).
  Its height over ground is assumed to be 3 m along the stretch obscured by trees (50–70 m).
- **Palace:** a 247.0 m level on a four-cornered plan (assumed a roofed room); walls at 250–252 m
  beside it and on the cliff's edge. The ruin's corner is a 7.3 m wall at 245.5–247.5 m
  over ground at about 229–238 m, from E 646419.2 N 5087065.5 to E 646423.3 N 5087071.5, and a 3.0 m
  one that climbs to its south end from E 646416.7 N 5087067.2, from 239 to 247 m. (The first model
  had the corner 2.2 m too far west and the short wall on bare ground; the owner found it in the
  first-return surface. From where the south photograph was taken the tall wall should be 4.46 m
  wide on these figures; the picture has 4.45 m.)
- **By eye from the contributor's photographs of 24 and 26 December 2026:** merlons, openings,
  broken edges and limestone colours. The south-west view at about 850 m informs the keep's six
  forked merlons and three rows of openings, the tower's slit and the ring's doorway. The south
  view at about 510 m informs the keep's south-east openings and the palace openings, among them
  two in the ruin's tall wall, 1.4 m from its corner (the upper is a hole one sees the sky
  through; it is drawn as a dark pane). Photographs were used as reference only; none is included or traced.
- **Other estimates:** keep walls 1.5 m thick, summit tower 0.9 m, ring and long wall 0.8 m,
  palace 0.8 or 1.0 m; merlon thickness and forks; keep's unseen north-west face as on the
  south-east but without openings. Terrace walls and outlying buildings are left out.

## Checks and limits

The five feet were rechecked against their terrain cells. The Blender build reports zero open
edges for each part. In the south and south-west Blender previews on the lidar terrain the keep,
ring and palace meet the hillside; the long wall is visible on the slope from the south-west.
That is a check of the assembled file on the survey terrain, not of future ground placement,
distant ground, collision or frame rate in the game.
