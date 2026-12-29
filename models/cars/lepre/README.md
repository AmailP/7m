# La Lepre, the sports saloon

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: published dimensions and the proportions of our first model of her, built in code; provisional, no drawing used

It takes materials from la Paciosa's `start.glb`, no shape. The shape is provisional: it was built without a drawing.

```sh
mkdir -p target/models/lepre
blender -b --python-exit-code 1 --python models/cars/lepre/build/001-build.py -- models/cars/paciosa/start.glb target/models/lepre -
blender -b --python-exit-code 1 target/models/lepre/lepre.blend --python models/cars/lepre/build/002-export.py
```

The shape was trimmed for the parked budget (1,450 triangles of body, glass, wheels and the door mirror, a node of its own, `mirror_l`), accepted on 25 December 2026.

```sh
blender -b --python-exit-code 1 target/models/lepre/lepre.blend --python models/cars/lepre/build/003-parked-export.py -- OUT.glb
```

La Lepre is a parked car in the game, which reads its outside only: `003` writes that file, and `models/build.sh lepre` puts it in `assets/cars/lepre/lepre.glb`. The step goes when the game finds this car's whole file.
