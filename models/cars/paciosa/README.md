# La Paciosa, the saloon

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: a dimension sheet, and the published length of the later series; height and tyres from the physics; the rest estimated

`start.glb` gives the rear axle (128 of 2,514 triangles), where the wheels, dials and lever stand, and the materials. La Lepre and la Zeppa take materials from it.

```sh
mkdir -p target/models/paciosa
blender -b --python-exit-code 1 --python models/cars/paciosa/build/001-build.py -- models/cars/paciosa/start.glb target/models/paciosa
```

The faces it is known to leave open are listed as `KNOWN` in the script. The game reads the finished file as `cars/paciosa.glb`, with `paciosa` on its root.

`build/002-people.py` adds the driver's seat, foot and hand markers (`models/README.md`, "The driver's place") and writes what the car says to the game (the same, "What a car says to the game"); `models/build.sh paciosa` runs it before the game's file is written. It also gives the mirror and the number plates nodes of their own, which touch nothing. Its last step moves the file's frame (`models/shared/frame.py`) to the middle of the car's 4.34 m.

## Known misses

The housing of the rear axle has no room of its own: it stands in the closed box under the rear seat and in the seat's lower part, and its lowest 27 mm come out through the dark plate under the body. It shows from below, if at all. `la_paciosas_axle_has_no_more_in_its_way` (`crates/m7-app/src/vehicles/shape_tests.rs`) holds the two parts by name: take them out of its list when the model has the room.
