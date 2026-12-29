# La Codamozza

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: published dimensions, and dimension sheets whose views the outline was read off; lamps, grille, bumpers and mirrors by eye from photographs

The small hatchback with the cut-off black tail. `start.glb` gives no shape: it holds where the wheels stand, and materials. La Scatoletta starts from the same file.

```sh
mkdir -p target/models/codamozza
blender -b --python-exit-code 1 --python models/cars/codamozza/build/001-build.py -- models/cars/codamozza/start.glb target/models/codamozza -
```

Build il Camoscio, the hatchback 4x4, first: the driver's eye comes from its finished file. `unseen.py` leaves out the faces no eye reaches. The faces it is known to leave open are listed as `KNOWN` in the script. La Codamozza is a parked car in the game, which reads its outside only:

```sh
blender -b --python-exit-code 1 target/models/codamozza/codamozza.blend --python models/cars/codamozza/build/002-parked-export.py -- OUT.glb
```

`002` writes that file, and `models/build.sh codamozza` puts it in `assets/cars/codamozza/codamozza.glb`. The step goes when the game finds this car's whole file.
