# The look of rock faces: beds, ledges and tones

Design note, 31 December 2026. Stage 5 of the overrides ([the note](2026-12-28-overrides-design.md); issue #186), whose
meaning has changed: it was "the ground reshaped", it is now the look of rock faces. Read on main 1a3e7a0a. A throwaway
trial made the pictures this note goes by; nothing of the trial's code is in the game. What was not looked at is listed
under "Not checked".

## Why the stage has changed

Beside the contributor's photographs of the cliffs round Arco the shape of the game's cliffs is right already. What was
wrong is their surface: one smooth sheet in one colour, where the rock has beds, ledges, streaks and several tones. So
nothing of the ground's shape changes here, and nothing a car feels. Heights in an outline and faces along a line, as the
first note has them, are left for the place that needs them.

## What is drawn

- **A steep triangle of the near ground is cut where the beds' lines cross it.** From 60 degrees on, all of the look from
  68. A bed is a face and the ledge over it.
- **A line's height is worked out from the place alone**, at each corner of the ground's triangles, and runs straight
  between two corners. Two triangles, two chunks and two bricks that share an edge therefore cut it at the same points.
- **Tones**: pale, ochre and grey patches over the ground's own colour there (an area's, where one gives it), darker
  ledges, dark streaks down the face.
- **Rows are pushed in and out** by up to about 0.6 m, so that light and shade show them: a bed leans out to its top, its
  ledge goes back in.
- **Edges are jittered up and down**, in small teeth and in blocks some 9 m wide. Without that the lines are too straight
  (the contributor's word on the second round of pictures; the third, with it, "looks good now").

## The settings

| | what it is | default | Linfano's cliff | the castle rock |
|---|---|---:|---:|---:|
| `thick_m` | the height of a thick bed, now and then among thin ones; 0: none, and all beds nearly alike in height, where any other value makes them uneven | 18 | 18 | 0 |
| `slant_deg` | how far the beds lie aslant | 0 | 3 | 33 |
| `falls_to_deg` | the bearing they fall towards, from the region's north | | 261 | 261 |
| `jagged_m` | how far an edge goes up or down in teeth; in blocks it goes twice as far | 1 | 1 | 1.5 |
| `lift_m` | how far the beds are moved up the face (the builder's addition) | 0 | -152.4 | -77.3 |

Five settings, where the first build had ten. What the two rocks have alike is fixed in the code: a row is 3 m high on the mean (a bed with its ledge is two; that a thick one starts at their 6 m is our choice),
thin beds give way to a thick one along the face, and there is one order of beds. Two follow from the others: blocks go up or down twice as far as teeth, and the
ledges' share of a bed varies where there are thick beds and is the same where there are none. Both rocks are drawn as with the ten.

**Every figure here, and every tone, is by eye**, from two photographs of the contributor's of December 2026: the cliff
over Linfano seen from the road, and the castle rock seen from the river. The bearing of the slant is a guess: one
photograph shows a slant only across the view. The two lifts put the beds where the approved pictures have them: the slant is
measured from an outline's first corner, and those pictures measured it from another place. The column "default" is Linfano's setting laid level: a working choice
of the builder's. The tones are shares of the steep ground's own colour at a place: as fixed colours of the Busa's pale rock they lay on
the brown rock of Cefalù as white blotches.

## The form

A new part of a `look` entry of a place's file, `rock`, whose one word says the kind: `Layered` is the one there is.

```ron
(
    label: "the castle rock",
    rock: Layered(thick_m: 0.0, slant_deg: 33.0, falls_to_deg: 261.0, jagged_m: 1.5),
    outline: [ /* latitude and longitude */ ],
)
```

- **Steep rock in no such outline is drawn as before**, to the pixel. **A setting left out has its default.** An entry has colours, a kind of ground, beds, or any of them together.
- **Beds do not fade in.** `fade_m` is the colours' alone. Between two settings the lines would tear, so a place has one
  setting or the other: that of the smallest area that holds it and gives beds.
- **An outline should run over ground that is not steep.** Where it crosses steep rock an upright seam shows, against another area's beds or plain rock. The game says
  so in the log, once for an area.
- **The Busa's in `open/`**: its beds are by eye, but its outlines were led by the measured heights, and the survey is credited. An entry by eye
  alone lies in `ours/`. **In a file of its own** (`busa-rock.ron`): a game older than this change refuses a
  file with a field it does not know, all of it, and would lose the Busa's colours with it.
- **Read again while the game runs**, as the colours are.
- **A survey of one cliff** has room later: the section `faces` stays read and unused.

## Where rows are not pushed, or not drawn

- **At nodes where pieces of ground of different resolution meet**: their edges would part.
- **Beside a road**, and near a tunnel's mouth, where other meshes end on the ground's own edges.
- **A triangle cut along a retaining wall** stays as it is.
- **On `low`**: as today. By day it draws the ground unlit, so a push shows nothing, and it is over its budget of triangles
  (issue #214). `low` draws the ground within 50 m of the car as `high` does (`near` in `assets/quality.json`), and the rows are
  left out there too: they would come and go 50 m from the car as it drives along a cliff. That is one exception to "within
  its reach a level draws everything as `high` does" (`docs/design.md`, "Near and mid bricks"), and it is written there with the build.
  `medium` and `high` have the full ground everywhere, so both have the rows.
- **The far ground**: as today, for now (below).

## Skirts

Under every edge of a piece and of a chunk hangs a skirt that hides cracks. Under a plain height field it is always inside
the ground. Under a pushed row it is not: where a bed below goes in, the skirt of the edge above stands before it, as a
dark slit. The trial had such slits where chunks meet. So:

- **A skirt under a pushed edge hangs behind the deepest that a row goes in**, not from the edge as it was.
- **Between two pieces of one resolution** both have the same pushed edge, point for point, so there is no crack to hide.

The first was the cause: a test looks at a made-up cliff of 83 degrees from three sides, met the skirts before the change and meets
none after it (`no_skirt_stands_before_a_face`). At 75 degrees no bed overhangs enough to show one. The skirts between pieces need
nothing more: where resolutions meet nothing is pushed. The cut into chunks drops what has next to no area seen from above (under a
billionth of a square metre), which a pushed face could have if it stood upright to the last digit; the same test finds nothing
missing, so the cut is as it was.

## Seen only

What a wheel feels, where trees, landmarks and parked cars stand, and what the join does stay as they are. A drawn face
may stand up to 0.6 m off the ground a car is held to. It could show at a road cut into rock, at a wall's foot and at the
foot of a landmark on a crag: each is looked at in a picture.

Where no file names a rock nothing changes, to the bit, however steep the ground: every other cliff, the lot, the self-test's lines, the made-up set's recorded colours.

## The ways considered

1. **Rows cut into the ground's triangles** (chosen; the pictures the contributor approved). For: true relief and shade, in
   the game's own flat style, the same on every machine. Against: more triangles, and what is cut leaves the compact
   records of the ground.
2. **The same beds in a shader.** For: no triangles. Against: no relief in the outline, thin beds break into specks from far
   off, and the engine's own shader would have to be changed.

## What it costs

With the two cliffs that are named, 0.3 % more triangles in the brick north of Arco, 0.5 % in the valley's, and none at Cefalù, where no file names a rock.

With beds on every cliff, as first built: in the brick with the most rock round Arco 7.7 % more triangles, 27 % more time to build its pictures on one thread (9.3 s for 7.3)
and 32 % more memory for them (414 MB for 313); in the valley and at Cefalù 1 % more triangles. `low`: nothing. Three still views of cliffs
lose 1 to 6 % of their frame rate, and none was under 85 a second. The tables are in `docs/design.md`, "The beds of steep rock".

## Still open

For the contributor, with pictures of the build:

- **The far view.** Far steep ground could take the mean tone of its beds, so that a cliff does not change tone where the
  rows begin.
- **What `low` gets.** Nothing, the tones alone, or the rows within its 50 m.
- **Bushes on ledges.** Not in this stage.

For the owner:

- **From where the slant is measured.** As built from the outline's first corner, so another first corner, or that one moved, moves all the
  beds of the area; the two lifts are what that costs. The other way: from nothing but the bearing, one plane through a fixed place of the region for every
  area. An outline could then be redrawn freely, and the lifts would be other numbers.

## Not checked

- The frame rate in a window, and while driving.
- A face in motion, the web build, Windows.
- Any cliff but those round Arco and Riva and the rock of Cefalù.

## Non-goals

A change of the ground's heights; folded beds, as the castle rock has; rock in the far view's shape; images on the ground.
