# La Scatoletta

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: the shell of il Camoscio, set on the parked kind's length, height and overhangs, period figures not verified

The small hatchback with the sloping hatch. It starts from la Codamozza's `start.glb`, which gives no shape: where the wheels stand, and materials.

```sh
mkdir -p target/models/scatoletta
blender -b --python-exit-code 1 --python models/cars/scatoletta/build/001-build.py -- models/cars/codamozza/start.glb target/models/scatoletta -
```

Build il Camoscio, the hatchback 4x4, first: the driver's eye and the steering wheel come from its finished file. The root node, `codamozza` in the starting file, is called `scatoletta` in the finished one. The game does not have this car yet.
