# The minibus

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: published dimensions and a dimension drawing, by its proportions; look checked against photographs

`start.glb` gives the speedometer's dial and needle (176 of 2,630 triangles), where the wheels, the steering wheel and the driver's eye stand, and the materials.

```sh
mkdir -p target/models/berta
blender -b --python-exit-code 1 --python models/cars/berta/build/001-build.py -- models/cars/berta/start.glb target/models/berta/berta.blend
```

The `.glb` is written beside the `.blend`. The build's check of the finished car (`models/shared/check.py`) knows no open face of hers. The game reads the finished file as `cars/berta.glb`, with `berta` on its root.

The cab doors' lines are cut into the shell. The two side doors stand on the right alone, so their lines are flat marks laid on it. Where the doors and the louvres stand is an estimate, from the windows.

`build/002-people.py` adds the driver's seat, foot and hand markers (`models/README.md`, "The driver's place") and writes what the car says to the game (the same, "What a car says to the game"); `models/build.sh berta` runs it before the game's file is written. It also gives the mirrors and the number plates nodes of their own, which touch nothing.

The front wheel housings slant away from the driver's feet in the cab. How far they can is the tyre's: at full lock and 0.10 m up, by the physics, it stays 3 cm from the slanted wall at the cab's floor and just touches the wall's foot, hidden 10 cm under it. The left foot stands left of the column, between it and the clutch pedal.
