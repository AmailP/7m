# La Peperina, the cup hatchback

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: published dimensions and a line drawing; the widths of the roof, the nose and the tail are assumed

`start.glb` gives the steering wheel, the lever, the rev counter's needle, the five shift lamps and the cabin trim (724 of 2,913 triangles), where the wheels and the driver's eye stand, and the materials.

```sh
mkdir -p target/models/peperina
blender -b --python-exit-code 1 --python models/cars/peperina/build/001-build.py -- models/cars/peperina/start.glb target/models/peperina -
```

She has the five-door body, whose kerb mass the physics has. The front doors' lines are the drawing's; the rear doors' back edge is an estimate.

The faces it is known to leave open are listed as `KNOWN` in the script. The game reads the finished file as `cars/peperina.glb`, with `peperina` on its root.

`build/002-people.py` adds the driver's seat, foot and hand markers (`models/README.md`, "The driver's place") and writes what the car says to the game (the same, "What a car says to the game"); `models/build.sh peperina` runs it before the game's file is written. It also gives the mirrors nodes of their own, which touch nothing. She has no number plates.

## Known misses

Her body is 1.664 m wide over the arches, against the 1.634 m of her figures. Parked, her body stands 35 mm behind the middle of the place she is given. `the_cars_files_have_their_kinds_size` (`crates/m7-app/src/models.rs`) holds the two by name: take each out of its list when the model has it right.
