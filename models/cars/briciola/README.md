# La Briciola, the small saloon

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: the dimensions of a homologation form (1964) and published ones, and a four-view drawing, by its proportions; details by eye from photographs

An original low-poly design inspired by the small two-door saloons of the 1960s with their wheels at the corners. She takes materials from la
Paciosa's `start.glb`, no shape. Her size is the published one; her proportions are measured, as the table says.

```sh
mkdir -p target/models/briciola
blender -b --python-exit-code 1 --python models/cars/briciola/build/001-build.py -- models/cars/paciosa/start.glb target/models/briciola -
blender -b --python-exit-code 1 target/models/briciola/briciola.blend --python models/cars/briciola/build/002-people.py -- target/models/briciola/game.glb target/models/briciola/people.blend
```

## The measurements

Sources, by kind:

- **H**: the car's homologation form of 1964, read as numbers; its photographs were looked at for the places of parts.
- **P**: published dimensions (period data sheets', as reference sites give them).
- **D**: a four-view line drawing of the 1965 car, read on screen, 6.4 mm a pixel. Its scale is the wheelbase. Checked against P: height
  1.341 m (published 1.346), length 3.05 (3.054). Its widths come out 3 % too wide and are multiplied by 0.97. Its competition parts (wider
  arches, roof rack, extra lamps) are left out.
- **F**: photographs of the side, the front and the rear on a site that compares cars' sizes, scaled on the length and the width. A cross-check: the
  near side is some 4 % enlarged.
- **E**: an estimate by eye.

Metres. "From the axle" is behind the front wheels' centre; heights are above the ground.

| What | Figure | Source |
|---|---|---|
| Length, width, height | 3.054, 1.410, 1.346 | P; H: 3.055, 1.410, 1.350 unladen |
| Wheelbase; tracks front, rear | 2.036; 1.207, 1.176 | P, H for the tracks (H has 2.035 for the wheelbase) |
| Tyres | 145-10 on rims of 3.5 x 10 inches | H |
| Overhangs front, rear, over the bumpers | 0.493, 0.525 | D; F's differ by 4 cm (perspective) |
| Nose: headlamps' middle | 0.497 off the middle, 0.625 up; rim 0.10 in radius | D; F: 0.535 off, uncorrected for perspective |
| Side lamps | 0.497 off the middle, 0.416 up; 0.04 in radius | D, F |
| Grille | top 0.595 up and 0.385 half wide; foot 0.37 up and 0.42 half wide; its foot strip out to 0.60 | D |
| Bonnet on the middle line: from the axle, up | -0.33 0.765; -0.23 0.79; -0.07 0.826; 0.06 0.848; 0.19 0.861; 0.23 0.874 | D |
| Wing's top: from the axle, up | -0.29 0.771; -0.07 0.797; 0.09 0.81; 0.25 0.823 | D |
| Bonnet's side lines | 0.36 off the middle at the nose, 0.48 at the scuttle | D |
| Screen, middle: foot, top | 0.32 0.94; 0.525 1.207; 38 degrees off upright | D |
| Screen, its sides: foot, top | 0.40 0.86; 0.63 1.194; the bow is 8 to 10 cm deep | D |
| Screen's half width foot, top | 0.553, 0.497 | D |
| Roof's middle line: from the axle, up | 0.59 1.284; 0.73 1.316; 0.89 1.335; 1.05 1.341; 1.37 1.341; 1.69 1.332; 1.91 1.309; 2.01 1.284; 2.11 1.232 | D; F within 2 cm |
| Gutter | 1.225 up; 0.545 off the middle | D; F: 0.505 to 0.523 |
| Cabin's side at the waist | 0.60 off the middle, 0.83 up (leans in 11 degrees to the gutter) | D 0.618, F 0.58: the middle of the two |
| Side's widest | 0.69 off the middle, 0.60 up; over the arches 0.705 | D, P |
| Shoulder | 0.664 off at 0.75 up; 0.62 off at 0.81 up | D |
| Sill's foot | 0.245 up | D, F |
| Door: front, rear edge, foot | 0.40, 1.32, 0.266 up | D |
| Door window | foot 0.47 to 1.29, top 0.68 to 1.28; 0.842 to 1.175 up | D |
| Rear side window | 1.35 to 2.02 at the foot, to 1.86 at the top | D |
| Outer hinges | 0.35 to 0.54; 0.69 and 0.355 up | D, F |
| Rear window | foot 2.34 0.906; top 2.14 1.18; 37 degrees off upright; half width 0.456 foot, 0.42 top | D; a photograph of the first year's car within 2 cm |
| Tail: from the axle, up | 2.36 0.88; 2.43 0.823; 2.46 0.797; 2.50 0.70; 2.51 0.624, then upright | D |
| Boot lid | 0.466 half wide, 0.37 to 0.80 up | D |
| Tail lamps | 0.55 off the middle, 0.506 up; 0.06 wide, 0.17 high | D; F: 0.585 off |
| Bumpers | front 0.285 to 0.34 up, rear 0.294 to 0.352; 0.66 half wide | D |
| Wheel arches | radius 0.295, their middle 0.255 up | D 0.29, F 0.30 |
| Outer seams, front | from the gutter 0.67 1.213 over 0.41 0.861 to the arch 0.20 0.522 | D |
| Outer seams, rear | 1.93 1.20; 2.01 1.053; 2.14 0.829; 2.25 0.688; 2.33 0.541; 2.375 0.381 | D |
| Fuel cap | on the left, 2.30 from the axle, 0.765 up | D, F |
| Exhaust | under the bumper, 0.38 left of the middle | E, off H's rear photograph |
| Steering wheel | two spokes; 0.40 across, 34 degrees off upright | H's photograph; the figures E |
| Shelf, dial in its middle, seats, pedals | | E, after H's photograph of the cabin and others |

## The car

- The outer seams are her signature: from the gutter down the screen's pillar to the front arch, and round the rear corner.
- The roof has a colour of its own under every paint (`c_EDEADD`): the format repaints `paint` alone.
- Body, glass, mirror and wheels are the parked car. `cabin_2` holds the faces of the outside that only the driven car shows.
- The wheels (`WHEELS` in `001`) are the car's as simulated at rest with its driver, places and leans: camber 2 degrees in front and 1 behind, top
  out. They stand on loaded tyres, so the round tyre as drawn reaches 1.8 cm (front) and 1.3 cm (rear) into the ground.
- The front housings' inner walls stand 0.391 off the middle, 4 cm further in than the rear ones. At full lock (33.1 degrees on the inner wheel, 27.1
  on the outer, turned about the steering axis of `car.ron`) the wheel clears everything by 1.2 cm at rest, and up to 4 cm of bump. At the 9.3 cm of
  full bump the round tyre reaches some 3 cm into the arch.
- The front plate (`plate_front`) and the mirror give way: they are no part of the contact outline.
- Made flat for the budget, against the style's rule 8: the grille's bright bars and the wheels' dark holes. The headlamps have 12 sides, as la
  Lepre's.

## How the built car compares

Taken off the finished file, in centimetres, against the table above:

- Length, width, height and wheelbase: 0.
- Middle line: bonnet within 0.5, rear window 0, screen's foot 1.4, tail within 1.9; roof within 0.9 but for its two ends, 1.4 low.
- From the front: the cabin and the shoulder 0.6 to 0.8 narrower a side; the widest part of the side 1.7 and the gutter 1.5 narrower a side than D, whose
  widths are the weakest figures: the photographs give less.
- H's screen is 1.12 wide at most and 1.05 at least; the glass drawn is 1.17 across its foot and 1.00 across its top, corner to corner, so it
  tapers more. H's interior is 1.168 wide behind the steering wheel; the room drawn is 1.18 at the foot of the windows.
- Parked: 1,487 triangles of 1,500 (body 1,099, front plate 6, glass 12, mirror 18, a wheel 88). Cabin 620 (its furniture 410, the room's lining 210);
  `cabin_2` 289, steering wheel 184, lever 32, needle 12.

`models/shared/check.py` calls the screen a pane that is not flat: it is bent, three flat facets. `models/check-seating.py` passes, with
no room to spare at the arms and 1 mm at the left shin.

## Paints that suit her

Estimates by eye, sRGB: deep red `9E1F1C`, dark green `1F3B2B`, pale blue `7FA3B5`, cream `E3DCC3`, pale yellow `E6D58A`, smoke grey `6F7470`.
The roof stays cream white under each.
