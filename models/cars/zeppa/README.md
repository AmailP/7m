# La Zeppa, the wedge saloon

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: the dimensions, photographs and drawings of a homologation form (February 1988), and a dimension drawing, by its proportions

It takes materials from la Paciosa's `start.glb`, no shape.

```sh
mkdir -p target/models/zeppa
blender -b --python-exit-code 1 --python models/cars/zeppa/build/001-build.py -- models/cars/paciosa/start.glb target/models/zeppa -
blender -b --python-exit-code 1 target/models/zeppa/zeppa.blend --python models/cars/zeppa/build/002-people.py -- target/models/zeppa/game.glb target/models/zeppa/people.blend
```

`002` puts in the driver's place and what the car says to the game. `models/build.sh zeppa` runs both and puts the file in
`assets/cars/zeppa/zeppa.glb`.

The room's lining is part of `cabin`. The wheels stand where the physics has them at rest (`WHEELS` in `001`, from
`assets/cars/zeppa/car.ron`): when her masses, springs or suspension change, those figures are written anew.
