# La Codamozza

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: published dimensions, and dimension sheets whose views the outline was read off; lamps, grille, bumpers and mirrors by eye from photographs

The small hatchback with the cut-off black tail. `start.glb` gives no shape: it holds nodes and materials. La Scatoletta starts from the same file.

```sh
mkdir -p target/models/codamozza
blender -b --python-exit-code 1 --python models/cars/codamozza/build/001-build.py -- models/cars/codamozza/start.glb target/models/codamozza -
blender -b --python-exit-code 1 target/models/codamozza/codamozza.blend --python models/cars/codamozza/build/002-people.py -- target/models/codamozza/game.glb target/models/codamozza/people.blend
```

Build il Camoscio, the hatchback 4x4, first: the driver's eye comes from its finished file. `unseen.py` leaves out the faces no eye reaches. The faces it is known to leave open are listed as `KNOWN` in the script.

The wheels stand where the physics has them at rest with the driver aboard: `WHEELS` and `ORIGIN` in `001`, taken from a car built from `assets/cars/codamozza/car.ron`. A change there that moves the wheels moves them here too. The front seats stand 11 cm behind the sheets' place and the steering wheel 5 cm higher (estimates), so that the driver fits.

`002` puts in the driver's place and what the car says to the game. `models/build.sh codamozza` runs both and puts the file in
`assets/cars/codamozza/codamozza.glb`.
Parked and driven she is the same file: 1,486 triangles parked, the red line on the bumper and the fog lamps, which she wears in every colour, among them.
