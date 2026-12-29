# The bus

`start.glb` gives the speedometer's dial and needle (176 of 2,431 triangles), where the wheels, the steering wheel and the driver's eye stand, and the materials.

```sh
mkdir -p target/models/bus
blender -b --python-exit-code 1 --python models/cars/bus/build/001-build.py -- models/cars/bus/start.glb target/models/bus/bus.blend
```

The `.glb` is written beside the `.blend`. The faces it is known to leave open are listed as `KNOWN` in the script. The game reads the finished file as `cars/bus.glb`, with `bus` on its root.

`build/002-people.py` adds the driver's seat, foot and hand markers (`models/README.md`, "The driver's place") and writes what the car says to the game (the same, "What a car says to the game"); `models/build.sh bus` runs it before the game's file is written. It also gives the mirrors and the number plates nodes of their own, which touch nothing.

To come: a narrower or chamfered front wheel housing in the cabin, which gives the driver's left foot its place left of the column.
