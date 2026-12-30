# La Scatoletta

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: the dimensions and photographs of a homologation form (December 1980), the width of the maker's brochure (July 1980), and proportions read off views; details by eye from photographs

The small hatchback with the sloping hatch. It starts from la Codamozza's `start.glb`, which gives no shape: nodes and materials.

```sh
mkdir -p target/models/scatoletta
blender -b --python-exit-code 1 --python models/cars/scatoletta/build/001-build.py -- models/cars/codamozza/start.glb target/models/scatoletta -
blender -b --python-exit-code 1 target/models/scatoletta/scatoletta.blend --python models/cars/scatoletta/build/002-people.py -- target/models/scatoletta/game.glb target/models/scatoletta/people.blend
```

Build il Camoscio, the hatchback 4x4, first: the driver's eye and the steering wheel come from its finished file. The root node, `codamozza` in the starting file, is called `scatoletta` in the finished one.

The wheels stand where the physics has them at rest with the driver aboard: `WHEELS` and `ORIGIN` in `001`, taken from a car built from `assets/cars/scatoletta/car.ron`. A change there that moves the wheels moves them here too.

`002` puts in the driver's place and what the car says to the game. `models/build.sh scatoletta` runs both and puts the file in
`assets/cars/scatoletta/scatoletta.glb`.
