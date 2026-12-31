# La Tozza, the short wide hatchback

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: a homologation form of 1980 and a data sheet; proportions and part sizes from photographs and two drawings, looked at for measuring

An original low-poly design inspired by the mid-engined rally hatchbacks of the early 1980s: a small upright shell on very wide rear
arches, air intakes ahead of them, wider tyres behind, two seats. It takes materials from la Paciosa's `start.glb`, no shape.

```sh
mkdir -p target/models/tozza
blender -b --python-exit-code 1 --python models/cars/tozza/build/001-build.py -- models/cars/paciosa/start.glb target/models/tozza -
blender -b --python-exit-code 1 target/models/tozza/tozza.blend --python models/cars/tozza/build/002-people.py -- target/models/tozza/game.glb target/models/tozza/people.blend
```

`models/build.sh tozza` runs both and puts the file in `assets/cars/tozza/tozza.glb`.

`002` puts in the driver's place and what the car says to the game. The room's lining is part of `cabin`; so are the carpet over the
engine, the two seats and the instruments' block. The mirrors are nodes of their own. The front springs are torsion bars and are marked as not shown.

The wheels stand where the physics has them at rest (`WHEELS` in `001`): when her masses, springs or suspension change, those figures
are written anew. The front and the rear wheels have meshes of their own, since the tyres differ.

## Measurements

Metres; y runs backwards from the middle of the wheelbase, z up from the ground, x outwards from the middle.

Kinds of source:

- **H** the car's homologation form of 1980 (typed figures; its photographs only looked at).
- **P** published dimension (data pages that agree, a data sheet).
- **D1** a drawing in three views, scaled on the published wheelbase and read to the pixel (6.3 mm). Against the published figures:
  height 1.331 for 1.323, width 1.723 for 1.752 (its end views are stretched to the published width), length 3.604 for 3.664.
- **D2** a second drawing, four views, read the same way at 11 mm a pixel: height 1.334, length 3.565, front overhang 0.515, rear 0.620.
- **F** photographs of cars of 1980 to 1982, by proportion against the wheelbase or the tyre.
- **E** an estimate.

| What | Value | Source |
|---|---|---|
| Length, width, height | 3.664, 1.752, 1.328 | H, P, H; data pages give 1.323 for the height |
| Wheelbase; tracks front, rear | 2.430; 1.346, 1.474 | H, P |
| Body's width at the front axle, at the rear one | 1.576, 1.746 | H |
| Tyres front, rear: radius, width | 0.2745, 0.190; 0.3035, 0.220 | P, by the size; F gives 0.28 and 0.31 |
| Overhangs front, rear | 0.584, 0.650 | H; with the wheelbase they make the length. D1 0.520 and 0.654, D2 0.515 and 0.620: the drawings' noses are 64 to 69 mm short |
| Front bumper: top, lip's lower edge; half width | 0.583, 0.18; 0.780 | D1 0.773, widened with the arches |
| Bonnet: lip, over the axle, at the scuttle (middle) | y -1.65 z 0.79; 0.85; y -0.72 z 0.88 | D1; ahead of the front arch its nose is moved 64 mm forward, to the overhang of H |
| Bonnet's edge at the same stations | 0.75, 0.81, 0.856 | D1 |
| Screen: foot, head; its angle from level | y -0.71 z 0.88, y -0.16 z 1.29; 37 degrees | D1 |
| Roof: highest, at the hatch | 1.328 at y 0.49, 1.24 at y 1.21 | H for the height; D1 has the highest point at y 0.2, moved back to the middle pillar, where the roof's fold is |
| Roof's half width; cabin's at the waist | 0.57 to 0.59; 0.67 | D1: its front view gives 0.56, its rear view 0.59 |
| Waist; its half width at the door | 0.855; 0.74 | D1; E for the door's bulge |
| Hatch: from, to; its angle from level | y 1.22 z 1.22, y 1.77 z 0.61; 48 degrees | D1 |
| Lip over the hatch: its edge | y 1.28, z 1.27 | D1 |
| Rear bumper: top, foot; half width | 0.51, 0.27; 0.876 | D1 0.873; P for the width |
| Arch radii front, rear; the arches' tops | 0.320, 0.335; 0.605, 0.615 | D1 0.317 and 0.325; F for the rear one |
| Rear arch's shoulder: half width at z 0.65, 0.76 | 0.844, 0.805 | D1 |
| Air intakes: upper, lower | y 0.58 to 0.84, z 0.53 to 0.72; y 0.59 to 0.81, z 0.36 to 0.51 | D1 |
| Door lines: front, rear | y -0.66 curving to -0.53 at the waist; y 0.51 | D1 |
| Side glass: door, quarter | y -0.31 to 0.46, y 0.53 to 1.21; z 0.86 to 1.21 | D1 |
| Rear glass: half width at the head, foot | 0.45 at z 1.18, 0.49 at z 0.85 | D1 |
| Head lamps | x 0.37 to 0.61, z 0.58 to 0.73 | D1 |
| Side and turn lights in the bumper | x 0.33 to 0.64, z 0.48 to 0.53 | D1 |
| Fog lamps | x 0.42 to 0.58, z 0.33 to 0.41 | D1 |
| Tail lamps, turn light above | x 0.54 to 0.63, z 0.61 to 0.82; louvres beside them to 0.77 | D1 |
| Rear plate; reversing lamps beside it | x up to 0.30, z 0.66 to 0.78; to 0.42 | D1 |
| Seats: distance between their middles | 0.60 | H |
| Seat's lowest point to the roof, upright | 0.96 | H 0.97 |
| Lever's pattern: reverse far left and back, first ahead, fifth far right and ahead | | H |
| Exhaust | x 0.34, z 0.24, on the left | D1 |
| Steering wheel | 0.33 across | P |
| Rev counter | 0 to 7000 rpm: the limiter's 6500 by the rule of `models/README.md`; the car's own goes to 8000 | F |
| Its red mark: 7000 | the first one past the red's beginning, between 6000 and 6500 | a period road test |
| Speedometer's end 240 km/h; every other cabin size, the places of the vents and the lid | | E |
| Driver's eye | y 0.20, z 1.07, x 0.30 | the physics note's estimate; x by the seats |

The model against D1's outlines: rays cast on the finished mesh every 13 cm along the car (the top's height) and every 5.5 cm of height (the half
width), against the points read off the drawing. The points and the script are not kept here (D1's nose moved forward as said above):

| View | Mean | Worst | Where the worst is |
|---|---|---|---|
| Side | 0.8 cm | 2.4 cm | the screen's head; the tail's plate and lamps stand 2.0 proud |
| Front | 0.9 cm | 2.1 cm | the roof's edge, where the drawing's two end views disagree by 3.3 |
| Rear | 0.9 cm | 2.2 cm | the rear bumper's corner at z 0.36 |

Triangles: body 1,488 and its two mirrors 12 each, cabin 640 (its room's lining 202), glass 72, a wheel 116, the steering wheel 144,
the lever 24, a needle 12.

The wheels stand where a simulated rest has them, with a driver and a full tank.

## Paints

Her paints are in `assets/cars/tozza/car.ron` (`own_colours`), judged by eye. Bumpers and sills are charcoal in every paint; the cabin is red
with blue carpets, the dashboard's padded top and the vents charcoal.
