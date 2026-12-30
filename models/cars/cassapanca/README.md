# La Cassapanca, the long square estate

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: published dimensions, and a factory dimension sheet and a four-view drawing, by their proportions; details by eye from photographs

An original low-poly shape inspired by the long square estates of the 1980s. It takes materials from la
Paciosa's `start.glb`, no shape.

```sh
mkdir -p target/models/cassapanca
blender -b --python-exit-code 1 --python models/cars/cassapanca/build/001-build.py -- models/cars/paciosa/start.glb target/models/cassapanca -
blender -b --python-exit-code 1 target/models/cassapanca/cassapanca.blend --python models/cars/cassapanca/build/002-people.py -- target/models/cassapanca/game.glb target/models/cassapanca/people.blend
```

`002` puts in the driver's place and what the car says to the game.

The version, the wheels and the overhangs are those of `docs/superpowers/specs/2026-12-29-cassapanca-design.md`: a car of 1987 with this
market's longer bumpers. The body between the bumpers is the one measured below. The wheels stand where the physics has them at rest
(`WHEELS` in `001`): when her masses, springs or suspension change, those figures are written anew.

## The measurements

Metres. `y` is counted from the middle of the wheelbase, the nose at minus; `z` from the ground. The sources, by kind:

- **P**: published dimensions of such a car.
- **D1**: a factory dimension sheet of the first years' car, side and top view, with its figures written on it. Its scale, from
  the wheelbase written on it, gives the written length within 0.6 % and the written height within 0.2 %.
- **D2**: a four-view scale drawing of the later car with short bumpers. Its scale, from its wheelbase, gives the published
  length within 0.4 %, and a height of 1.46 (the figure written beside it, 1.435, does not agree with its own scale and is not used).
- **F**: photographs, by eye, for what a part looks like and not for its size.

D1 and D2 were looked at on the screen, enlarged, and read by proportion: one pixel is 12 mm on D1 and 6 mm on D2, so a figure
is good to about 1 cm. Where the two differ, the later car (D2) is taken.

| What | Figure | Source | How |
|---|---|---|---|
| length | 4.840 | P | the version's; with the shorter bumpers of the drawing 4.790, D2 reads 4.81 |
| width over the mouldings | 1.707 to 1.710 | P, D1 | written on the sheet; D2's front view reads 1.70 |
| height | 1.460 | P, D1 | written on the sheet; both drawings' scales agree |
| wheelbase | 2.650 | P | the version's; the drawings say 2.640, which is the scale used to read them |
| front overhang | 0.970 | P, D2 | the length shared out in D2's proportions (0.955 on the shorter bumpers): estimate |
| rear overhang | 1.220 | P, D2 | the same (1.205): estimate |
| wheel's centre over the ground | 0.315 | D1, D2 | both; the model's stand at 0.301 and 0.304, the physics' own |
| tyre | 0.650 across, 0.188 wide | P | the design note |
| bonnet, middle line | z 0.852 at y -2.12, 0.91 at -1.77, 0.96 at -1.32, 1.00 at -0.84 | D1, D2 | side views; they differ by up to 1 cm |
| wing's shoulder | z 0.80 at the lamp, 0.89 at the axle, 0.915 at the door | D1, D2 | side views |
| nose, its lean | 13 to 14 degrees from upright: y -2.12 at z 0.85, -2.20 at 0.55 | D2 | side view |
| nose, its bow in plan | about 6 to 8 cm, middle to corner | D1, D2 | top views |
| windscreen, middle | foot y -0.835 z 1.00, head y -0.325 z 1.42: 40 degrees from level | D1, D2 | side views |
| windscreen, corners | foot y -0.63 and 0.71 out, head y -0.28 and 0.60 out | D1, D2 | top views: bowed by 20 cm at the foot, 5 at the head |
| roof | z 1.44 at the front edge, 1.46 over the doors, 1.44 at the tail | D1, D2 | side views |
| roof's half width | 0.595 at the edge (z 1.39), 0.50 at the corner's top (z 1.43) | D2 | front view; the top views give 0.60 to 0.61 all along |
| belt, under the windows | z 0.97, half width 0.737; 0.935 at the tail | D1, D2 | side and front views |
| shoulder and widest line | half width 0.80 at z 0.917; 0.84 at z 0.79 | D2 | front view |
| half width in plan | 0.745 at the lamps, 0.79 at y -1.78, 0.82 at -1.25, 0.84 at the doors, 0.81 at 2.0, 0.78 at the tail | D1, D2 | top views |
| tailgate | upright below z 0.93 at y 2.448; above it leans 18 to 21 degrees, to y 2.275 at the roof | D1, D2 | side views: 18 on D2, 21 on D1 |
| side windows | z 0.987 to 1.348 | D1, D2 | side views |
| front door's window | front corner y -0.58 below, -0.23 above | D2 | side view |
| middle pillar | y 0.24 to 0.34 | D2 | side view |
| pillar behind the rear door | y 1.05 to 1.15 below, 0.94 to 1.05 above | D2 | side view |
| long rear window | to y 2.28 below, 2.17 above | D2 | side view (D1: 2.33 and 2.18) |
| door lines | y -0.67, 0.26, 1.10 | D1, D2 | side views |
| arch radii | front 0.36, rear 0.345, about z 0.315 | D2 | side view: arch tops at z 0.68 and 0.64 to 0.69 with the lip |
| underside of the sill | 0.235 to 0.25 | D1, D2 | side views |
| dark band on the sill | up to z 0.384 | D2 | side view |
| front bumper | z 0.384 to 0.526, half width 0.80, back to y -1.76 | D2 | side and front views |
| apron under it | down to z 0.254 | D2 | side view |
| rear bumper | z 0.377 to 0.557, half width 0.826, forward to y 2.06 | D2 | side and rear views |
| headlamps, grille | z 0.567 to 0.797; the grille 0.29 to each side, the corner lamps from 0.665 | D2 | front view |
| corner lamps | z 0.573 to 0.794, back to y -1.955; amber below z 0.69 | D2 | side view |
| tail lamps | z 0.573 to 0.892, 0.62 to 0.775 out, forward to y 2.376; from below red, amber, white, red | D2 | side and rear views |
| moulding along the side | z 0.734 at the lamp, 0.773 at the front axle, 0.795 at the doors, 0.779 at the tail | D2 | side view |
| door handles | z 0.866, y 0.14 and 0.98 | D2 | side view |
| mirrors | 0.73 to 0.88 out, z 0.97 to 1.10 | D2 | front view |
| seats | cushion's top z 0.60; the front seat's back from y 0.23 to 0.42 | D1 | side view, the seats drawn in it |
| load floor | z 0.59 | D1 | written on the sheet |
| dashboard: a raised part before the driver and the middle, a strip of wood, a square pad on the wheel | | F | by eye |
| steering wheel | 0.390 across | | estimate |

## What is ours

The upright ribs of the grille, the wheels' discs, the blank plates. The brown of the seats and the strip of wood are the accent.

## How far the model is from the measurements

In centimetres, model minus measurement; read from flat renders and from the mesh.

| What | Off by |
|---|---|
| length, height | 0.0, 0.0 |
| width without mirrors | -0.3 |
| top line, bonnet to tail | -0.7 to +1.0 |
| windscreen's middle | -2.6 to -3.4 in height: the glass lies 1.4 cm behind the frame, and the bow is three flat panels |
| half width along the side, with the moulding (it stands 1.35 proud) | -0.4 to +2.3 |
| half width at the front corners (y -2.00) | +3.5 against the top views; the front view, which puts the lamps' edge at 0.750 to 0.765, agrees within 1. The lamps lie on the wing, 1 to 2 proud of its widest line |
| tail lamps | their outer edges about +2, their inner edges upright where the drawing's lean |
| tailgate's window | its upper edge about -2 |
| side windows, door lines, arches, bumpers | about 1 or less, by eye on the renders; the rear door's lower line runs further ahead of the wheel arch than a car's would |

Triangles: body 1,484 and each mirror 12 (budget 1,500 for the body), cabin 560 with the room's lining (the budget says 400; STYLE.md
allows up to 700 with the room), a wheel 118 (100; il Camoscio's have 120), glass 88, steering wheel 144, lever 24, a needle 12, the
rear axle 88.

`models/shared/check.py`, the round trip and `models/check-seating.py` pass, and the game draws it.

## Paints

Suggestions. The kinds of colour are those seen on such cars in photographs and in paint lists of the 1980s; every shade is an estimate by eye.

| Paint | sRGB |
|---|---|
| dark red | `7A1F22` |
| bright red | `A8231F` |
| dark green | `1F3A2E` |
| mid blue, metallic | `3E5F82` |
| light grey-blue, metallic | `8FA0AB` |
| silver, metallic | `A9ABAA` |
| beige | `C2B393` |
| white | `E8E6DF` |
