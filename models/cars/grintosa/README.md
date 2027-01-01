# La Grintosa, the turbocharged hatchback

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: the dimensions of a workshop manual and of a homologation form (January 1992); proportions from a four-view drawing and photographs, looked at for measuring

A square five-door of the early 1990s on four driven wheels. It takes materials from la Paciosa's `start.glb`, no shape.

```sh
mkdir -p target/models/grintosa
blender -b --python-exit-code 1 --python models/cars/grintosa/build/001-build.py -- models/cars/paciosa/start.glb target/models/grintosa -
blender -b --python-exit-code 1 target/models/grintosa/grintosa.blend --python models/cars/grintosa/build/002-people.py -- target/models/grintosa/game.glb target/models/grintosa/people.blend
```

`models/build.sh grintosa` runs both and puts the file in `assets/cars/grintosa/grintosa.glb`.

`001` builds the car and says how far it is from the stations below; `002` puts in the driver's place and what the car says to the game.

The body is 1,475 triangles with 24 more for the mirrors, the cabin 608 (its furniture 402, the room's lining 206), a wheel 116. Faces of
the parts on the shell that no eye outside sees are left out, and the cut shell is thinned by up to 5 mm, its dark parts by up to 8 (`trim.py` of il Camoscio). The
vents, the plates, the fog lamps, the repeaters, the filler's cap, the tail lamps' dark edges and the wheels' slots are flat marks 3 to 12 mm
off the surface behind them: an exception to `models/STYLE.md` ("Flat parts"), as their depth has no room in the body's budget. Seen from
behind they are open, so the build does not run `models/shared/check.py`: on the finished file it lists these marks and nothing else.

The room's lining is part of `cabin`. The wheels stand and lean as the physics has them at rest
(`WHEELS` in `001`, from `assets/cars/grintosa/car.ron`): when her masses, springs or suspension change, those figures are written anew.
Her chassis' origin is the model's own, as the physics has the ground there too.

Her signature is the four boxed arches (`SWELL` in `001`): over each wheel the side comes out by 8 cm under a sloping shelf. The
front one starts behind the lamps and ends at the door, the rear one grows out of the rear door and dies away at the tail lamp. With
them go four round lamps in a dark band, a bulged bonnet with rows of vents, and a wing on two feet at the top of the hatch.

## Measurements

Metres; *along* is counted from the middle of the wheelbase, back positive; heights are over the ground.

Bases: **P** published dimensions (factory manual). **H** the homologation form of a car of 1992: its figures, and its drawing from above,
read by proportion, good to about 1 cm. **D** read off a four-view drawing of a car of 1992, by proportion. **F** by eye from
photographs of a car of 1992. The drawing was held against the published figures first: with the scale of its wheelbase, its length is
3.882 against 3.898 (-0.4 %); its heights are 2.4 % and its width from ahead 5 % too small, so each axis is scaled to the published figure.
Its wheels are drawn about 8 % too large: the wheels are the published ones. A pixel of it is 1.2 cm: a reading is good to about 1.5 cm.

| What | Figure | Basis |
|---|---|---|
| length, width over the arches, height | 3.898, 1.767, 1.365 | P |
| wheelbase; tracks | 2.479; 1.516, 1.504 | P |
| overhangs, front and rear | 0.762, 0.657 | P |
| width at the rear axle | 1.735, drawn 1.74 | H |
| nose's face (the band of the lamps) | along -1.924 at 0.60 high, -1.892 at 0.77: it leans back | D |
| bonnet's front edge | along -1.86, 0.792 high | D |
| bonnet, down the middle | 0.854 at -1.64, 0.895 at -1.48, 0.926 from -1.32 to -1.11, 0.916 at -1.00 | D |
| bonnet, at its sides | 0.76 at the nose, 0.85 at the axle, 0.87 at the pillar | D |
| the bulge's edge | 0.44 out at -1.90, 0.53 at -1.64, 0.605 at -1.32, 0.64 at -1.06; about 3 cm high (estimate) | D, F |
| screen's foot | along -0.945 in the middle (0.905 high), -0.76 at the pillars | D |
| roof, down the middle | 1.314 at -0.30, 1.365 at 0.27, 1.350 at 0.80, 1.325 at 1.12 | D, P |
| screen | straight in side view: 1.111 at -0.62, between its foot and the roof | D |
| hatch | one slope: 1.12 at 1.446, 1.02 at 1.62 (the glass ends there), 0.937 at 1.78 | D |
| tail's upper edge, tail's face | 0.875 high, along 1.833, upright | D |
| wing | blade along 1.12 to 1.30, its top 1.30 high, 1.08 across | H, D |
| waist | 0.875 to 0.89 | D |
| crease along the doors | 0.683 high, 0.80 to 0.81 from the middle | D |
| shelf over the arches | crest 0.74 high from -1.42 to -1.05 and from 0.96 to 1.39 | D |
| half width in plan, front | 0.767 at -1.85, 0.84 at -1.64, 0.876 at -1.43, 0.884 at -1.21, 0.865 at -1.00 | D |
| the same behind the front arch | 0.82 at -0.84 | H |
| half width in plan, rear | 0.81 at 0.38, 0.834 at 0.59, 0.86 at 0.80, 0.87 at 1.23, 0.86 at 1.44, 0.824 at 1.65, 0.77 at 1.81 | D |
| half width from ahead | 0.768 at 0.21 high, 0.83 at 0.39, 0.857 at 0.52, 0.875 at 0.58, 0.884 at 0.695, 0.86 at 0.716, 0.80 at 0.76, 0.768 at 0.84, 0.726 at 0.97, 0.647 at 1.16, 0.58 at 1.30 | D |
| front arch: half length, top | 0.348, 0.688 high | D |
| rear arch: half length, top | 0.332, 0.631 high | D |
| doors' lines | along -0.785, 0.257, 1.23 | D |
| side windows | from 0.88 to 1.26 high; the post between the doors 0.11 wide at its foot, leaning; a thin post at 0.89 | D |
| rear pillar's front edge | from along 0.91 at the top to 1.19 at the waist | D |
| sill | skirt from 0.29 down to 0.165 | D; lower edge: the design note's estimate |
| front bumper | face at the car's front end from 0.44 to 0.56 high, top 0.585, fold at 0.40, apron down to 0.25 | D |
| rear bumper | face from 0.44 to 0.57 high, fold at 0.41, receding to along 1.76 at 0.265 | D |
| round lamps | 0.614 and 0.467 from the middle, 0.66 high, about 0.11 across, drawn 0.13 and 0.12 | D |
| grille | 0.76 by 0.17, in two halves, bright frame, red line | D, F |
| openings in the bumper | the middle one 0.69 wide, 0.42 to 0.52 high; the outer ones to 0.65 out, with the turn lights at their ends; the lower one 1.2 wide, 0.285 to 0.365 high, with the fog lamps | D, F |
| bonnet's vents | rows at along -1.73 to -1.61 (0.80 wide) and -1.20 to -1.04 (0.90 wide), drawn to -1.64 and from -1.21 to -1.10, ahead of the bonnet's fold; short ones 0.52 to 0.66 out beside the first, drawn 0.565 to 0.675, clear of the bulge | H |
| tail lamps | 0.59 to 0.84 high, from 0.57 out round the corner; red, amber, red | D, F |
| plate's recess in the tail | 0.72 wide, 0.68 to 0.84 high | D |
| filler's cap | on the left, along 1.536, 0.79 high, 0.10 across | D |
| tail pipe | one, 0.63 to the left | D, F |
| wheels | bright, with many slots between spokes: drawn as twelve | F |
| steering wheel | 0.37 across, drawn 0.38; its middle 0.31 from the car's, along -0.38, drawn 0.32 and -0.36 so that the driver's arms clear | H |
| front seats | their middles 0.32 from the car's, backs from along 0.08 to 0.40, drawn 0.155 to 0.42 so that the driver's back rests on it; head restraints from 0.35 to 0.48 | H |
| room between the doors, front and rear | 1.335, 1.340 | H |
| from the steering wheel's middle to the brake pedal | 0.600, drawn 0.63 | H |
| from it back to the rear seat's back, its rear side | 1.600, drawn 1.59 at the steering wheel's height | H |
| gate | first, third, fifth ahead; second, fourth, reverse back | H |
| dials | 0 to 240 km/h; the rev counter to 7000 rpm, by the rule of `models/README.md` for her limiter (a sister car's goes to 8000); both sweeps the HUD's, where the car's speedometer runs from the left over the top to straight down | F |
| cabin's floor, heights of seats, dashboard and steering wheel, dashboard's depth, driver's eye, the wheel housings' inner walls | | estimates |
| lamps' beam | halogen lamps of the car's years | assumed |

### How far the model is from them

`001` prints it for the top line and the outlines from ahead and from above: the top line 0.4 cm off on average, 1.0 cm at most, but for the
screen, which is 2.7 cm low in its middle (its pane lies 1 cm deep in the frame and is flat across, the car's is bowed); the outline from ahead 0.9 cm on
average, 1.8 cm at most; the outline from above 0.3 cm on average, 1.3 cm at most. Length, width and height are the published ones to the millimetre.

## Paints

Her paints are in `assets/cars/grintosa/car.ron` (`own_colours`), judged by eye. Bumpers, sills, mirrors and wing take the paint. No lettering, no stripes.
