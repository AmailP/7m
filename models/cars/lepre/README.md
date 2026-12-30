# La Lepre, the sports saloon

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: the dimensions of a homologation form (July 1971, with its extensions to July 1972), and proportions read off views of the front and the rear; details by eye from photographs

She takes materials from la Paciosa's `start.glb`, no shape. Her proportions are measured in views of the front and the rear, her
size is a homologation form's; what is assumed stands at the head of `001`.

```sh
mkdir -p target/models/lepre
blender -b --python-exit-code 1 --python models/cars/lepre/build/001-build.py -- models/cars/paciosa/start.glb target/models/lepre -
blender -b --python-exit-code 1 target/models/lepre/lepre.blend --python models/cars/lepre/build/002-people.py -- target/models/lepre/game.glb target/models/lepre/people.blend
```

`002` puts in the driver's place and what the car says to the game. `models/build.sh lepre` runs both and puts the file in
`assets/cars/lepre/lepre.glb`. Parked and driven she is the same file. The parked car
is the body, the glass, the mirror and the wheels, within 1,500 triangles; it leaves out the cabin and `cabin_2`, the faces of the
outside that only the driven car shows (the underside, the lower faces of the bumpers and lamps, the window frames behind the
panes).

The wheels stand where the physics has them at rest (`WHEELS` in `001`, from `assets/cars/lepre/car.ron`): when her masses, springs
or suspension change, those figures are written anew.
