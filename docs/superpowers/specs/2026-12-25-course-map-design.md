# The course map

A view of the real scene from a free camera, with a course drawn over it and notes dropped
on it by a click: the places along a 24 km run are marked without driving to them.

## What it is

A mode of the game. The car is held where it is; a camera with six degrees of freedom takes
the main view; the ground, the picture and the render origin follow the camera. The scene is
the driving scene, drawn by the same pipeline from the same bricks and model files, so what
is seen is what is driven: a house missing here is missing on the road.

## The view place

One resource, `view_place::ViewPlace`, says where the view is and how fast it moves. Ground
loading (`world_view`, the world store's pump) and the render origin
(`origin::rebase`) read it and nothing else. While driving or replaying it is the car shown
(`Rewind::place`); a view that is not a car's holds it (`hold`, `release`) and it then
keeps the ground read round the held place and round the live car, so the car has its
ground when the view is left. The course map is its first holder; a jump from the globe and
a scene editor hold it the same way.

A holder holds the simulation still (`UiFlags::frozen`): the simulation's own pump asks for
the car's ground alone.

## Entering and leaving

- The function `course_map` in the function table, key Cmd-F (Ctrl-F; F until 29 December 2026) in the keyboard's data file, none in a browser, its
  words on the help card; the setup drawer's **Course map** entry opens it too. The key or Esc leaves; the car, its run and its clock are as they were.
- From a gamepad the left stick's click opens it only while the car stands still in a start
  box and its run is ready and not started (decided on 25 December 2026: only
  inside the box, before the race is accepted); B leaves. A stick, trigger or key held on
  leaving does nothing to the car until it has been let go once.
- `--course-map [KM[,HEIGHT]]` opens it at a distance along the course (default the car's
  place along it, else the start), for hidden pictures and scripted runs.
- The course is the one of the open ground (`road_course::here`); with none the map opens
  on the scene alone and notes carry no course.

## The camera

Position in world metres (f64) and a free orientation.

| | keyboard and mouse | pad |
|---|---|---|
| forward, back, left, right | W S A D | left stick |
| up, down | E Q | triggers |
| turn, pitch | right button drag, arrows | right stick |
| roll, level | Z C, X | bumpers, right stick click |
| speed | wheel; Shift five times | |
| note | left click | A: a bare pin under the cross-hair |
| previous, next line | [ ] | d-pad left, right |
| start, finish | Home, End | d-pad up, down |
| go to | G: a km, a place, a line, a street | |
| open | Cmd-F, the drawer | left stick click, in a start box before the start |
| leave | Cmd-F, Esc | B |

The speed follows the height above the ground: two heights a second, 5 m/s at least,
3 km/s at most. 24 km take about ten seconds from 1200 m up; by a kerb it is walking pace.

Every key is a function of the table that acts in the map's own mode (`When::map`), bound
in `assets/controls/keyboard.json`.

## What is drawn

All from `road_course::Resolved`, drawn flat on the picture by projecting world points
(the start arrow's way), in the game's font and plain shapes. Lines show through hills and
houses: the course is always found.

- The main way (the climb, the route and the course's own way in): a thick yellow line.
- The other ways in: cyan lines with their names.
- The cones: orange marks with a dark edge.
- The off-route limit: two thin lines beside the main way.
- The start's box and line (green), the finish's line (white), every split's line with its
  name and its kilometres.
- A tick with its number each kilometre.
- The notes' pins with their numbers.
- Top left: the course, and for the ground under the cross-hair its kilometres along, its
  metres off, the way it is nearest to, the street, latitude and longitude; the camera's
  height and speed. A line of keys at the bottom.

A course point takes its height from the ground once that is in memory and keeps it; before
that it takes the height of the nearest point along the course that has one.

## Ground while flying

The view place asks the store for the ground round the camera. High and fast the middle
and far ground carry the picture (6 km and 60 km); the 2 m ground comes as the camera
slows. A click where the ground is not in memory yet says so and drops nothing.

## Notes

The notes folder and its machinery (`notes::notes_dir`, the ray onto the terrain, the note
line, the `key: value` text). One set per visit, `shot-STAMP.txt`, written again at every
note kept. A note with words has a picture of its own, `shot-STAMP-note-K.png`, taken with
the pin and the course on it. Bare pins (a pad's A, no words) share pictures,
`shot-STAMP-pins-N.png`: a pin that the set's latest shared picture shows (in its frame
with a tenth to spare, within 300 m of its eye) takes that picture, else a new one is
taken. A picture that has gained pins, or whose note changed its number or words, is taken
again from its own view when the map is left, since taking it moves the camera; the old
file stays until the new one is saved, and until then the note's `picture` line says it is
out of date, so the text is true whenever the game ends. A second bare pin within 5 cm of
the last bare one is refused.

```
kind: course map
taken: 2026-12-25 10:40:02 +01:00
version: 0.3.0
scene: world
course: coast | LAMPARE - CEFALÙ | version a2c12348 | 24.31 km
window: 1600x900
notes: 1
note 1: pixel 800,450 of 1600x900; ground -68623.05,2.95,-36567.98 (10.27 m from the camera); cone missing at the fork
note 1 place: course coast | km 24.105 | 3.2 m off | way main | street Via Roma | lat 38.038315 lon 14.020064
note 1 view: picture shot-STAMP-note-1.png | eye x,y,z | target x,y,z | shots line OUT X,Z,YAW,free look EX,EY,EZ,TX,TY,TZ
note 1 building: the ray passed through a building 14.2 m before the ground
note 1 picture: out of date: taken before the words were changed
```

`way` is `main`, a way in by its name, or `none` beyond the off-route limit. The
`building` line is written when the ray crossed a building's footprint below its roof on
its way to the ground: the note is then probably about the building.

`M7_COURSE_MAP_NOTES="KM,text;KM,text"` with `--course-map` drops a note on the course at
each distance in a hidden run, as a click there would, and ends the run when the set is
written.

## Steps

Each step ends with targeted checks; the full list runs once before review.

1. The view place and the camera; a hidden picture.
2. The course drawn.
3. Notes, the scripted hook and its test; jumps by [ ], Home and End. First try.
4. Go to by km and by name; the pad. Second try.
5. Shared pictures for bare pins, after the first set of 228 notes (1.2 GB of pictures).
6. Docs, help card and pictures; reviewer; the full round.

## Non-goals

Courses of the lot (the loop, the yard) are shown when their courses come from files
through the same loader. Buildings are not ray-tested for the ground point itself.
