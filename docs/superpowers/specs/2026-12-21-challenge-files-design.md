# Challenges as data files

Every timed challenge is described by data: one list of all challenges, small enough to
show every start on the globe, and one file per challenge, read when that challenge is
started. Its course then appears round the car in a short festive build-up, and its
results go on a local leaderboard shaped so an online one can follow.

The machinery that runs, judges, shows and saves a run (`courses::Run`, `course_run`,
the HUD, the cards) keeps reading a `courses::Course`; what changes is where the course
comes from and when.

**Changed on 28 December 2026: a race on the roads is one file.** It is not in the list below; it holds gates as a point and a
heading, cones and the numbers of its streets, no centre lines and no legs, and the game finds the way. A file in the folder is enough. The
form is in `docs/developing.md`, "The races' files"; the race file shown below is the form before. The lot's challenges
and their list are as below.

## The two files

### The list: `assets/challenges/list.json`

Read at start. One entry per challenge: what the globe, a chooser and the drawer need,
nothing of the course itself.

```json
{
  "challenges": [
    {
      "id": "coast",
      "name": "LAMPARE - CEFALÙ",
      "type": "race",
      "length_m": 21400,
      "description": "West along the coast road from the Lampare at Castel di Tusa to Cefalù.",
      "ground": "tusa-cefalu",
      "file": "coast.json",
      "start": { "at": [38.01087, 14.25113], "heading_deg": 262.0 },
      "flag": { "at": [38.01090, 14.25105], "heading_deg": 82.0 }
    },
    {
      "id": "yard",
      "name": "TEST YARD",
      "type": "test-drive",
      "length_m": 420,
      "description": "Nine challenges on the flat yard: slalom, gates, ring, eight, stops, park.",
      "ground": "lot",
      "file": "yard.json",
      "start": { "at": [61.0, 69.0], "yaw_deg": 90.0 },
      "flag": { "at": [66.0, 72.5], "yaw_deg": 270.0 }
    }
  ]
}
```

- `id`: the key of its results, and its first `--at` name. Never renamed or reused:
  `circuit`, `yard` and `coast` keep the keys their saved times have today.
- `type`: `lap`, `race`, `drift` or `test-drive` (below).
- `start`: where its start box is. Latitude and longitude on a real place (a baked scene
  or the world scene), so the globe can ring it; metres on the lot, which is not on the
  globe. The challenge's own file is the authority for the box: the game draws and
  judges the file's box, a test checks the list agrees within 0.5 m, and a copy whose box
  lies further off is named in the log.
- `start`'s heading, `flag`: the run's way out of the box, and where the flag's pole
  stands with the way its cloth flies; on the earth a compass bearing (`heading_deg`),
  on the lot a car's yaw (`yaw_deg`), as in a challenge's file. They are all the game
  needs to draw a challenge before it is accepted, so the scene holds nothing of it.
- `ground`: `lot`, a baked scene's key, or `world`. A `world` challenge is reached from
  the globe like any place there (`globe_jump`); a baked scene's is reached in that scene
  and, once the area is in the world scene, from the globe as well.
- `length_m`, `description`: shown, not judged; a test checks the length against the
  course within 2%. A challenge of set tasks with no route (the yard) has no length.

(The figures in these examples are placeholders; stage 1 writes the real ones.)

### One file per challenge: `assets/challenges/<id>.json`

Read when the challenge is started (the driver stops in its start box and arms it, or
picks it on the globe or in the drawer).

```json
{
  "id": "coast",
  "type": "race",
  "same_as": [{ "version": "<pack 6 coast version>", "for": "<this file's version>" }],
  "rules": { "start": "line", "one_way": true, "laps": 1, "off_route_m": 60 },
  "start_box": { "at": [38.0103412, 14.2509871], "heading_deg": 262.0, "size_m": [6, 6] },
  "start_line": [[38.0104802, 14.2509413], [38.0104955, 14.2510921]],
  "legs": [
    { "name": "the climb", "osm_ways": [221362638, 391662091, 1088506693, 1088506696, 199397414],
      "line": [[38.0104878, 14.2510167], [38.0105061, 14.2509930]] },
    { "name": "the coast road", "osm_ways": [], "line": [] }
  ],
  "ways_in": [
    { "name": "the main road", "osm_ways": [71745244, 955364337], "line": [] },
    { "name": "Via Giovanni Meli", "osm_ways": [71745197, 1329645148], "line": [] }
  ],
  "towns": [{ "name": "Castel di Tusa", "from": "start", "to_m": 1650, "reach_m": 400 }],
  "finish_line": [[38.0389217, 14.0224311], [38.0389520, 14.0225802]],
  "checkpoints": [
    { "name": "Milianni", "from": "scene: the hamlet place \"Milianni\"",
      "line": [[38.0201, 14.1900], [38.0203, 14.1902]], "visible": true }
  ],
  "cones": [[38.0181203, 14.1650412]],
  "posts": [[38.0104790, 14.2509380], [38.0104970, 14.2510950]],
  "board": [38.0103300, 14.2510900],
  "words": { "record": "COAST", "missed": ["SPLIT", "SPLITS"], "armed": "go when ready" }
}
```

(Placeholders; stage 1 writes the real figures.)

- **Every point is on the earth**: latitude and longitude in degrees, 8 decimals (about
  1 mm), turned into the scene's own metres by its georeference (`m7_scene::geo::Georef`:
  UTM about the origin for a scene pack, the S2 tangent frame for bricks). Nothing in a
  file is in a scene's metres, so the same file serves a scene pack and the bricks of
  the same place. The lot, which is not on the earth, is the one ground in metres
  (`"ground": "lot"`, x and z).
- **Read as coordinates; names turned into points once.** The coast run's file was
  written by a test run on purpose (`challenge_fix::write_coast_file`), which loads the
  scene pack and finds what the course was first defined by (a place, a structure, a side
  road's mouth, a level crossing, a map feature, a street by its OpenStreetMap way) and
  writes the result as points, each with a `from` saying what it was found from. The game
  never searches a scene by name: it reads the points, which is all a brick, holding a
  small piece of the scene, can offer. A rebake from the same map data needs no new file
  (the per-scene test below says so), so this is a one-time migration: the tool and its
  list of names are deleted in the v11 step, once the same file has been read there
  unedited. New challenges are written as points from the start. What can go stale is
  only what was placed against a scene's own shapes: a post beside a house, the board's
  clear spot, a cone at a side road's mouth, and the way numbers if the map is fetched
  anew; the per-scene test names the line or post.
- `legs`: the course from the start line to the finish, in order. Each is the
  OpenStreetMap ways driven and the line along them (within 5 cm of the pack's centre
  line). That line is the course's centre line for everything
  timed: the distance along the course, off the course (`off_route_m`), R's spots, the
  minimap. It is the same in every scene, so the clock judges alike in a pack and in
  bricks.
- `ways_in`: other ways to the finish the run may take (Cefalù's two); the first leg's
  way is the measured one. `towns`: stretches where any street within `reach_m` of the
  course counts as on it.
- **Drawn on the road where the road is**: a band, a row of cones across a side road, a
  post beyond the kerb is placed on the scene road whose OpenStreetMap ways hold the
  leg's (both scene formats keep each road's `osm` list), at its nearest point. In
  bricks it is drawn when that brick's pictures are built.
- **Centimetres apart**: a pack and bricks may place a street a few centimetres apart.
  Timing lines reach 2 to 8 m past the street's edge, so no crossing changes; heights
  come from each scene's own ground at the point. A test per scene checks that every
  line spans its street and every cone and post stands on what it should; a miss is
  reported and the file's point moved to where it belongs.
- `checkpoints`: in order, each `visible` (a band across the road, flags at its ends)
  or not (a timing line only, like the slalom's gates, whose cones are the marks). A
  checkpoint without `check` is a gate. The yard's checks are written one to one as
  `test_yard::Check` is today: `gate`, `round`, `eight`, `stop_box`, `stop_line`,
  `park`, grouped in stations with their entry lines. They keep working as now.
- `cones` (with the rows across side roads the tool found), `posts` and `board` as
  points; `words` (the readout's and the cards').
- `rules`: what the type leaves open: how the clock starts (a line, or leaving the box),
  laps, one way or not, how far off the track ends the run, which penalties count.

## Types

| Type | What it is | Today |
|---|---|---|
| `lap` | Laps of a closed course; lap cards, a visit's summary | the Scrub Loop |
| `race` | Start to one finish, checkpoints in order | the coast run |
| `test-drive` | a sequence of driving tasks (gates, stops, ring, eight, park), each judged, against the clock | the Test Yard |
| `drift` | scored, not timed: points in marked drift zones | new |

A drift scores in its zones: a zone is a stretch of track between two lines, and while
the car is in one it gains points at a rate of its sideslip angle times its speed (the
signals of the HUD's drift readout, `hud::drift_text`). Hitting a wall or a cone in a
zone loses that zone's points. The run's score is the sum of its zones, with the
checkpoints judged as in a race. A drift file lists its zones:
`"zones": [{ "from": <line>, "to": <line>, "visible": true }]`; the figures of the
rate (the least angle and speed that count) are set and given their basis in stage 5.

## Loaded on demand, built up in a festive way

Before a challenge is accepted, two marks stand at its start: the start box painted on
the ground and its flag. Both are placed from the list's entry (`start` and
`flag`): nothing of a challenge is baked into a scene or read from one, so a challenge
is added by adding its file, with no rebake. The flag is seen from down the road and
the box is where the driver stops to accept; stopped in it, the readout names the
challenge. Everything else (the START board, the checkpoints, splits, finish, cones and
banners) appears once the challenge is accepted. A challenge picked on the globe or in
the drawer puts the car in its box, accepted.

The START board rises first in the build-up, beside the box, from the file's `board`.
The parked cars keep clear of every box and flag in the list when a scene is loaded
(today the coast box is clear because of where the parked cars happen to fall).

What comes with acceptance: the file is read, placed on the roads here, its course built
(`Course::from_file`), and its marks appear along the track from the start box outward,
in the second the run takes to be armed (`CONE_FADE_S`, the lot's cones' second):

- a wave runs along the course from the box: each mark comes up as it passes, the START
  board first, then the start gate and its band, each split's band, the finish gate and
  its band, each springing up out of the road with a small overshoot that settles;
- each route hint's cone springs up the same way as the wave reaches its side road, and
  stands as the physics cone it is;
- a short burst of coloured paper falls from the start gate as the run is armed.

The clock is armed only once the build-up is done, so it never times a course still
appearing. Leaving the challenge (driving away, or the restart key outside the box)
fades the marks out the same way backwards.

On bricks, the build-up goes as far as the bricks that are loaded. Accepting asks for
the bricks under the course, nearest first; the course's file and its placing need no
brick, so the course is known whole at once, and each mark waits only for the brick it
stands on:

- The marks up to the first stretch of the course whose brick is still loading build up
  at once. The clock is armed when the bricks under the start, the start line and the
  first checkpoint are in; until then the readout says "LOADING THE ROAD" with a filling
  bar.
- A mark farther along whose brick arrives later builds up when its brick does: the wave
  starts again from the edge of the brick and runs on to the end of it, with its cones
  and bands. The wave never waits for the whole route.
- Checkpoints are judged on the course's own lines, whole from acceptance, so timing
  never depends on which marks are drawn yet; the bricks ahead of the car load first,
  so the driver meets every mark already standing.

On a scene pack every brick is there from the start, and the build-up runs the whole
course in one wave.

The lot's two challenges keep their course drawn at all times, as now: their ground is
built for them, and their cones are in the lot's physics from the start
(`Layout::parking_lot`). Their files are read at start instead of when started.

## What stays in code

- The lot's ground, walls, gates and obstacles (`world`, `layout::Layout::parking_lot`),
  including the loop's start posts and the yard's parked cars: the physics and the
  roadster's regression trace depend on the obstacle list and its indices. The lot's
  cones keep their places in the lot's cone list.
- The Scrub Loop's track, land and props (`circuit`).
- How each check is judged, the penalties, the R key's spots from the course's line.
- What a lot course takes from its ground (`courses::place_ground`): the R key's ways,
  named by key in the file (the loop's `A` and `trial`), and what stands on the land (the
  loop's trees and stones, the yard's parked cars). A file gives points only for a way its
  ground lacks; points given with a key the ground has must be the ground's within a
  millimetre.
- Reading a data file, with its errors naming the file, the line and the field
  (`data_file`): the one way the game reads its data files. The challenge files use it
  first; the setups' and the bindings' files move to it in their own change.

## Where the files live

In the repository, `assets/challenges/`, built into the program (`include_str!`, as the
stock setups are), so packages and the web build carry them with nothing to install or
download. A copy in the user's folder (`challenges/<id>.json` in the data folder, beside
`setups/`) is read instead, so an edited course shows at the next start; an error names
which of the two was read. A challenge needs no rebake, no scene pack and no bricks
upload: its points are on the earth, and every scene of the place reads them.

## The leaderboard, local for now

One file of results for every challenge, `results.json` beside `best_times.json`,
where each result is a whole entry that stands on its own:

```json
{
  "challenge": "coast",
  "version": "9f3a21c0",
  "driver": "Anna",
  "class": { "car": "saloon", "engine": "1.6", "tyres": "road", "aid": false, "road": "baked" },
  "total_s": 912.4,
  "splits_s": [101.2, 188.0],
  "score": null,
  "penalties_s": 0.0,
  "date": "2026-12-21T17:40:00Z",
  "game": "0.9.0"
}
```

- It is `road_records`' record made general: by driver, by class (car and what is
  fitted that changes its pace), by challenge id and course version, with splits. The
  version is a hash of the challenge file's course (its points and names), so a pack and
  bricks of the same place share one table. A drift's result has a `score` instead of a
  time.
- A file names the earlier versions that drive the same course in `"same_as"`, each with
  the file's own version it was found the same for (`for`): an edited file is a new
  course. The tool wrote the coast run's pack 6 version there once the course from the
  file had matched the code's within a centimetre, so pack 6's times stay current through stage 1 and the
  switch to bricks: the coast run's times restart once, with pack 6, and not again.
  Versions of a different course stay listed under their notes.
- The board shows the best per driver and class on the course as it is now, then the
  older versions under their notes: in the drawer's Records tab (today's `road_board`,
  for every challenge), on the finish card (this run's place on it), and on the globe
  when a challenge's ring is pointed at (its record).
- `best_times.json` and `road_records.json` are read once into it, under their keys
  and versions, and left where they are.
- An online board later takes the same entries as they are; the file needs no change
  for it.

## The same course on a scene pack and on bricks

A course is measured on the file's own lines, the same in every scene: along the climb,
the route and each way in, from the start line. The clock's lines, the splits, the
finish, R's spots and the readout's distance all come from those lines and the points
of the file. A scene is asked only local questions, which a brick holding a small piece
of the place answers as well as a whole pack:

- **The street at a point**: the nearest stretch of road to a point, with its
  OpenStreetMap way, the point's offset across it, its heading, and the half widths of
  its asphalt, kerbs and verge. This places a gate's posts beside the asphalt, tells
  whether R's spot is on the course's own street, and checks that the file fits.
- **The ground's height at a point**, to drape the bands and stand the posts, the board
  and the cones.
- **The georeference** of the place: latitude and longitude to the scene's metres.

The pack and the bricks answer these through one interface ("the roads here"), so the
course is placed by the same code in both. No station along a scene road and no road's
number is kept: a course placed on bricks is the same course as on the pack wherever the
two scenes' roads agree.

The per-scene test checks that the file fits each scene: every line of the file reaches
across its street, each point of the file's lines lies on a street carrying its way
within a metre of its centre, the posts and the board stand off the asphalt. It runs on
the pack and on the bricks of the place. When the coast file passes it on the bricks
unedited, the tool that wrote it is deleted with its names.

A time goes in the list of its challenge and course version, wherever it was set: a time
set on the pack and one set on the bricks of the same file are in one list. The scene is
noted beside each time.

## Stages

Each stage merges and can ship alone. Each step ends with targeted checks; the full
list runs once per stage, before its review. Stages 2 and 3 go in either order: stage 3
builds on stage 1's coast file, and the lot's two challenges stay drawn at all times, so
it needs nothing from stage 2; the list names their starts from the start marks they
already have.

1. **The coast run from its file.** `coast.json` in earth coordinates, written once by
   the tool from train 2's start, climb, splits, ways in, towns and finish;
   `challenge_file.rs` reads every type, `data_file.rs` names file, line and field in its
   errors; the game puts the file on the scene's roads, and a copy in the user's folder
   is read instead. The name-finding leaves the game: it lives only in the tool, a test.
   The course built from the file equals the one built in code on the pack scene, within
   a centimetre per point; the self-test unchanged; pack 6's coast times stay current
   (`same_as`), and the CHANGELOG and the manual say so. The file is complete for bricks: the
   bricks world reads it unchanged in the v11 step that follows (its course, its marks
   in the bricks' pictures, `--at`).
2. **The yard and the loop from files.** Their checks, stations, cones and paint
   written out once from today's code and checked equal; ground and obstacles stay in
   code; self-test, regression and pictures unchanged.
3. **Challenges on the globe, loaded on demand.** `list.json` with every challenge, read
   by the globe and the drawer. The globe rings every challenge's
   start and jumps to it; a scene's challenge is read when started and built up as
   above; `--watch-challenges` re-reads an edited file while driving.
4. **The local leaderboard.** `results.json`, the Records tab for every challenge, the
   finish card's place, the record on the globe. The CHANGELOG and the manual say what
   happens to saved times: every time is kept and read in, the yard's and the loop's
   stay current, the coast run's from before pack 6 are listed under their notes.
5. **Drift.** Zones, the score and its readout, a drift's result on the board; the
   Test Yard is the first `test-drive` from stage 2 on.

## Non-goals

- The lot's ground, walls and obstacles in files; challenges inside scene files or the
  world's objects; an online board (the file is ready for one); an in-game editor.
