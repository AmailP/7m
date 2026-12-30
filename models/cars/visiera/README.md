# La Visiera, the very short wedge coupé

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: the dimensions of a homologation form (October 1974) and a period four-view drawing, by its proportions; details by eye from photographs

An original low-poly design inspired by the short mid-engined coupés of the 1970s. She takes materials from la Paciosa's
`start.glb`, no shape. Her signature is the windscreen, wrapped round the cabin like a helmet's visor and running on into the side
glass.

```sh
mkdir -p target/models/visiera
blender -b --python-exit-code 1 --python models/cars/visiera/build/001-build.py -- models/cars/paciosa/start.glb target/models/visiera -
blender -b --python-exit-code 1 target/models/visiera/visiera.blend --python models/cars/visiera/build/002-people.py -- target/models/visiera/game.glb target/models/visiera/people.blend
```

`002` puts in the driver's place and what the car says to the game. `game.glb` is `assets/cars/visiera/visiera.glb`.

## The measurements

Metres. Stations along the car (`y`) are from the middle of the wheelbase, ahead negative, as in the scripts; heights are from the
ground. Kinds of source:

- **published**: specification tables and a period road test, as in the car's design note (`2026-12-29-visiera-design.md`);
- **form**: the sporting authority's homologation form of 1974, read and not kept here;
- **drawing**: a coachbuilder's four-view drawing of 1973 at 1:10, looked at on a museum's page and measured there under a grid of
  100 mm squares. The scale was set on the published length and wheelbase together. One pixel was 8.5 mm: a reading is good to
  about 1 cm;
- **photo**: seen, or measured by proportion, on photographs of such cars, looked at and not kept;
- **estimate**: ours.

The drawing was checked before it was used: scaled along the car, its height comes to 1.10 to 1.115 (form 1.110) and its width
over the rear arches to 1.73 (form 1.760).

| What | Figure | Source |
|---|---|---|
| Length, width, height | 3.710, 1.760, 1.110 | form: the width over the rear arches, the height of the unladen car; other published tables say 1.750 and 1.114 |
| Width over the front arches | 1.724 | drawing; the form's small front view gives 1.73 to 1.77 by proportion, its own figure is not legible |
| Wheelbase; tracks front and rear | 2.180; 1.430, 1.460 | form |
| Overhangs front and rear | 0.885, 0.645 | drawing; the form's small side view gives 0.895 and 0.638, good to about 1 cm |
| Tyres | 205/70 R14: 0.643 across, 0.205 wide | published |
| Nose's edge | height 0.435 to 0.45; in plan 0.10 further back at its corners (x 0.73) than in the middle | drawing |
| Nose's face | slants back 0.09 down to height 0.30; the intake is 0.75 wide, from 0.43 down to 0.215 | drawing |
| Front lamps | x 0.43 to 0.74, height 0.30 to 0.415; built to x 0.70, where the corner turns | drawing |
| Flank's lower edge ahead of the front wheel | runs down from the nose's corner to height 0.19 at the arch | form, its small side view |
| Hidden headlamps' lids | x 0.43 to 0.65, y -1.84 to -1.62 | drawing |
| Bonnet's middle line | height 0.50 at y -1.89, 0.615 at -1.60, 0.67 at -1.40, 0.755 at -1.10 | drawing |
| Bonnet's louvres | x to 0.375 each side, y -1.70 to -1.235; four columns of short slots, drawn here as six full-width bars | drawing; the slots: form, its photograph |
| Windscreen's foot | y -0.93 in the middle, height 0.79; round to x 0.545 at y -0.47 | drawing |
| Windscreen's top | y -0.30 in the middle, height 1.055; round to x 0.38 at y -0.13 | drawing |
| Windscreen's angle in the middle | 23 degrees from level | drawing: 0.265 up over 0.63 |
| Side glass | foot from (y -0.40, x 0.565, height 0.79) by (0, 0.64, 0.815) up to its rear point (0.48, 0.50, 1.00); top at 1.05 falling to 1.03 | drawing |
| Side glass' lean | 43 degrees from upright | drawing: 0.22 in over 0.235 up, at y 0 |
| Roof | highest at y 0.3; rear edge at y 0.57, half width 0.48 | drawing; its height from the form |
| Engine cover's louvre | from the roof's rear edge down to y 1.12, height 0.90; half width 0.38 ahead, 0.57 behind | drawing |
| Rear deck | height 0.87 at y 1.13, 0.80 at 1.50, 0.77 at the tail (y 1.735) | drawing |
| Tail | upright from 0.77 down to 0.44, then slanting forward | drawing |
| Opening under the tail | its top at 0.61 out to x 0.35, falling to 0.46 at x 0.49 | form, its small rear view |
| Tail lamps | round, 0.20 across, x 0.60, height 0.635; built 0.224 across with the black ring | drawing |
| Widest line of the flank | x 0.825; height 0.545 behind the front wheel, 0.595 ahead of the rear one, 0.62 at the tail | x: drawing; heights: form, its small side view, where the line is drawn (the drawing's outline alone gave 0.50 and 0.575) |
| Belt crease | x 0.755, height 0.715 at y -0.70, 0.765 at 0, 0.805 at 0.60 | drawing |
| Door's lower line; sill's lower edge | 0.30; 0.16 | drawing |
| Arches | radius 0.365 front, 0.355 rear, about 0.30 up; front wings' blisters reach in to x 0.55 | drawing |
| Door lines | front y -0.67; rear from y 0.43 at the belt to 0.21 at height 0.29 | drawing |
| Engine cover's line ahead of the rear wheel | from y 0.62 at the belt back to 0.74 at height 0.61 | form, its small side view |
| Wheels | five broad spokes, bronze; the openings between them are flat dark marks, for the budget | photo |
| Trim | black louvres, screen seals, lamp rings, silencer across the tail; one wiper, at rest along the screen's foot on the passenger's side (where the real one rests: not found). The screen's pillars are painted. The engine cover's slats are black, as on later cars (the form's car of 1974 has them light). She is a car without the roof's deflector and the tail's spoiler, which the form gives as supplied from 1 November 1974 | photo; form |
| Cabin | alloy dial panel with two large dials, the rev counter ahead of the driver, and five small ones towards the door; speedometer to 250 km/h, rev counter to 9000 rpm; tan suede seats, red carpet | photo |
| Cabin's sizes, seats' and pedals' places | in the scripts | estimate |

The wheels stand where the physics has them at rest, with the driver aboard (`WHEELS` in `001`, from `assets/cars/visiera/car.ron`):
when her masses, springs or suspension change, those figures are written anew.

## How well she fits

The model against the readings, measured on the finished meshes:

| Line | Mismatch |
|---|---|
| Length, width, height, both overhangs | under 0.1 cm |
| Top line in the middle, nose to tail, 26 places | 1.4 cm at most, at the windscreen's upper half (y -0.40), which is flat here and slightly bowed on the drawing; 0.7 cm at the roof, at the form's height; elsewhere 1.2 cm at most |
| Half width in plan, 8 places | 1.8 cm at most, at the front arches' forward end (y -1.40); 1.5 cm just behind the front wheels (y -0.75), where the arch's lip has to cover the tyre; 1.2 cm at the rear wheels, for the form's width; elsewhere under 1 cm |

Triangles: body 1,498 (1,606 with the mirrors, the silencer and its pipes, which are nodes of their own), cabin 369 (furniture 222, the room's lining 147), a wheel 99, glass 124, each mirror 24, silencer and pipes 60,
steering wheel 172, each needle 12, lever 24.

## What is said to the game

- Mirrors and `tailpipe` (silencer and pipes) are nodes of their own, marked as no part of the contact outline.
- Speedometer 0 to 250 km/h, rev counter 0 to 9000 rpm (photo); her engines are limited at 7800 and 8600.
- The gate: first to the left and back, second and fourth ahead, third and fifth back, reverse to the left and ahead: assumed; the
  leans are estimates.
- The beam, `halogen-1985`, is assumed. Her headlamps lie under the bonnet's lids, which are drawn shut and stay shut, so the clear
  front lamps light up. The beam leaves from their top edge, 0.42 up: raised headlamps would stand higher (estimate: 0.65).
- No spring shows (`say_springs_hidden`).
- The driver leans back by 27 degrees under the low roof, in the racer's outfit; the seat, feet and eye are estimates, found with
  `models/check-seating.py`.

## Paints

Period colours by plain names; the shades are estimates by eye from photographs, sRGB.

| Name | Shade | Source |
|---|---|---|
| orange-red | `D9301A` | photo |
| light blue | `3F8FD0` | photo |
| yellow | `F2B90F` | photo |
| white | `EDEBE3` | photo of the show car |
| light green | `9CC46A` | named in a sale's text, the shade an estimate |
| dark blue | `1C2F5C` | named by an owners' forum only, the shade an estimate |
