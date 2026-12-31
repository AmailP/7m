# Il Soffione, the 2+2 coupé

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: the dimensions of a homologation form (June 1986) and of two data sheets; proportions and part sizes from photographs and a drawing in four views, looked at for measuring

It takes materials from la Paciosa's `start.glb`, no shape.

```sh
mkdir -p target/models/soffione
blender -b --python-exit-code 1 --python models/cars/soffione/build/001-build.py -- models/cars/paciosa/start.glb target/models/soffione -
blender -b --python-exit-code 1 target/models/soffione/soffione.blend --python models/cars/soffione/build/002-people.py -- target/models/soffione/game.glb target/models/soffione/people.blend
```

`models/build.sh soffione` runs both and puts the file in `assets/cars/soffione/soffione.glb`.

`002` puts in the driver's place and what the car says to the game. The room's lining is part of `cabin`. The wheels stand where
the physics has them at rest (`assets/cars/soffione/car.ron`): `WHEELS` in `001`.

What makes the shape: a low nose with hidden lamps, wings wider than the doors at all four wheels, a strongly leaning glasshouse, and
a domed glass hatch with a dark lip round its foot, which is the signature feature.

## The measurements

The measurements set his proportions; the shapes, the wheels and the surfaces are ours.

Axes as in the scripts: Y back from the middle of the wheelbase, Z up from the ground, X to the left. Metres.

| Source, by kind | How it was used |
|---|---|
| **Form**: homologation form | wheelbase, overhangs, length, cabin sizes; from the design note |
| **Sheets**: two enthusiasts' data sheets | tracks, width, height; from the design note |
| **Drawing**: a commercial drawing in four views, looked at as a preview 1280 px wide | points read on the screen, 5.8 mm a pixel along the car |
| **Photographs**: an auction house's, square to the side, the nose and the tail of one car, and of its cabin | points read on the screen; scale from the wheelbase or from the tyres' outer edges, corrected for the distance to the middle of the car |

The drawing was checked first. Along the car it is true: with the length at 4.230 the wheelbase comes to 2.405 and the tyre's
radius to 0.317. Its height is 1.235, where the sheets have 1.275 unladen. On the side photograph the sill's lower edge stands 0.14
over the ground, as on the drawing, and the roof about 1.25: the difference is mostly the height she rides at. So the body keeps the drawing's
heights and stands 3 cm higher, and 1 cm more is spread from the waist to the roof (`up` in `001`). Across the car the drawing is 4 to
6 % wide and its views differ; its widths are scaled to 1.735 over the rear arches and 1.71 over the front ones, which is what the
photographs of the nose and the tail give against the tyres.

| What | Value | Source |
|---|---|---|
| Length, wheelbase, overhangs | 4.230, 2.400, 0.860 / 0.970 | form |
| Width: rear arches / front arches / doors | 1.735 / 1.72 / 1.66 | sheets / photograph / drawing |
| Height | 1.275 | sheets |

Heights below are the drawing's own; the model's are 3 cm more, and up to 4 cm at the roof.

| Station Y | What | Height | Half width there | Source |
|---|---|---|---|---|
| -2.05 | the nose's foremost face | 0.24 to 0.46 | 0.41 | drawing |
| -1.98 | bonnet panel's front edge | 0.50 | 0.54 | drawing, photograph |
| -1.88 | | 0.60 | 0.69 | drawing |
| -1.65 | bonnet's front edge, behind the lamps' lids | 0.68 | 0.80 | drawing |
| -1.24 | over the front wheel | 0.80 | 0.865 | drawing |
| -0.84 | | 0.845 | 0.86 | drawing |
| -0.51 | the screen's foot in the middle; at its corners Y -0.36 | 0.89 | 0.835 | drawing |
| +0.09 | the screen's head | 1.205 | 0.585 at the roof's edge | drawing; width: photograph of the nose |
| +0.28 to +0.60 | the roof's highest line; the model has it at +0.50 | 1.233 | 0.598 | drawing |
| +1.03 | the hatch's front edge | 1.187 | 0.580 | drawing; width: photograph of the tail |
| +1.30 | widest | 1.155 | 0.8675 | drawing |
| +1.62 | | 1.08 | 0.84 | drawing |
| +1.90 | the hatch's rear edge | 0.97 | 0.75 | drawing, photograph (the wiper hides it on the drawing) |
| +2.09 | the tail's face, over the lamps | 0.80 | 0.67 | photograph |
| +2.15 | the lip's rear edge | 0.98 | 0.60 | drawing |

| Part | Measure | Source |
|---|---|---|
| Screen, in the middle | 28 degrees from the level | drawing: 0.32 over 0.60 |
| Hatch, in the middle | 14 degrees over its length, 7 at the head, 20 at the foot | drawing |
| Side windows | lean in 29 degrees from upright | the waist's and the roof's half widths |
| Arches | radius 0.35, their tops 0.63 in front and 0.66 behind | photograph; the rear ones are 2.4 cm higher than round |
| Side window | foot 0.85 to 0.89, rear corner Y +1.06 at 0.95 | drawing, photograph |
| Middle pillar | Y 0.59 to 0.67 | photograph |
| Door | front line Y -0.43 to -0.46, rear line +0.64 at the waist and +0.57 at its foot, lower edge 0.30 | photograph |
| Side strip | 0.56 up, 0.034 high, Y -0.51 to +0.77 | photograph |
| Lamps' lids | X 0.39 to 0.60, Y -1.87 to -1.65 | drawing, photograph |
| Turn lights, nose | X 0.33 to 0.63, 0.40 to 0.445 up; the model's 0.39 to 0.44, on the driving lamp | photograph |
| Driving lamps, nose | X 0.33 to 0.63, 0.295 to 0.385 up | photograph |
| Slots, nose | X to 0.25, at 0.43 and 0.29, one opening with the plate before it | photograph |
| Tail lamps | X 0.285 to 0.69 (the model's 0.66) and round the corner, 0.60 to 0.755 up | photograph, drawing |
| Rear bumper, its pads | 0.39 to 0.55 up; pads X 0.19 to 0.62 | photograph |
| Lip round the hatch | 0.094 deep across the tail; the model's 0.084 | photograph |
| Dials | four in a row under one hood, the speedometer left of the rev counter; to 300 km/h; the rev counter to 7000, the limiter (6500, design note's car.ron) and 400 more, rounded up, red from the limiter | photographs; parts catalogue |
| Room, front | 1.30 wide between the doors, met; the headlining 1.22 up over the driver, 0.94 along the seat's back, where the form has 0.95 | form |
| Room, rear | 1.22 wide, where the form has 1.12 | form |

Assumed: the housings' inner wall, the floor's height, the seats', the dashboard's and the console's sizes beyond the
form's figures, the steering wheel's 0.380 across.

## How near the model comes

Read on the finished model by lines of sight against the points measured on the drawing, lifted as above (centimetres; + is outside).

| View | Points | Mean size | Largest |
|---|---|---|---|
| Side, the top line | 34 | 0.9 | +2.6 at Y -1.77, over the lamps' lids; -2.0 on the hatch at +1.40 and +1.80, where the drawing has the wiper too |
| Plan, half widths | 23 | 1.0 | +2.3 at the nose's corner and at the door, where the side strip stands proud; -1.5 over the front wheels, where the photograph's narrower figure is taken |
| Nose, half widths | 14 | 1.0 | +3.0 at 1.02 up, where the hatch's lip shows beside the windows; +1.8 at the waist |
| Tail, half widths | 12 | 1.0 | -2.5 beside the hatch, from 1.05 to 1.15 up |

The uppermost slice, within 2 cm of the roof's top, is left out of the last two: there a centimetre of height is 20 of width.
Length 4.230 and height 1.275 are met; the width measures 1.732 over the rear arches (1.735), 1.719 over the front ones.

Triangles: body 1,496 with its mirrors, cabin 574 (furniture 310, the room's lining 264; 700 is the rule for a cabin that carries the room), glass 312, a wheel 92, steering wheel 144.
`models/check-seating.py` passes but for the upper arm, which touches the trunk by 0.3 cm.

The hidden lamps are drawn shut, their lids as shut lines. The nodes `light_head` stand at the driving lamps in the nose.
