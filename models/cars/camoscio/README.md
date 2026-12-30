# Il Camoscio, the hatchback 4x4

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: our first model of her, built in code, and published dimensions

`start.glb` gives the steering wheel and the rear axle (400 of 2,372 triangles), where the wheels and the driver's eye stand, and the materials.

```sh
mkdir -p target/models/camoscio
blender -b --python-exit-code 1 --python models/cars/camoscio/build/001-build.py -- models/cars/camoscio/start.glb target/models/camoscio -
T=target/models/camoscio
blender -b --python-exit-code 1 $T/before-lever.blend --python models/cars/camoscio/build/002-gear-lever.py -- $T/camoscio.blend $T/camoscio.glb -
```

`001` makes the car, with `trim.py` and `offroad-wheels.py`; `002` takes the gear lever out of the cabin as a part of its own. La Codamozza's and la Scatoletta's builds read the finished `camoscio.glb`, so build this car first. The game reads the finished file as `cars/camoscio.glb`, with `camoscio` on its root.

`build/003-people.py` adds the driver's seat, foot and hand markers (`models/README.md`, "The driver's place") and writes what the car says to the game (the same, "What a car says to the game"); `models/build.sh camoscio` runs it before the game's file is written. It also gives the mirrors, the number plates and the mudflaps nodes of their own, which touch nothing. Its last step moves the file's frame (`models/shared/frame.py`) to the middle of the car's 3.39 m.
