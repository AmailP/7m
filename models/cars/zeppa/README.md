# La Zeppa, the wedge saloon

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: published dimensions and a dimension drawing, by its proportions

It takes materials from la Paciosa's `start.glb`, no shape.

```sh
mkdir -p target/models/zeppa
blender -b --python-exit-code 1 --python models/cars/zeppa/build/001-build.py -- models/cars/paciosa/start.glb target/models/zeppa -
blender -b --python-exit-code 1 target/models/zeppa/zeppa.blend --python models/cars/zeppa/build/002-export.py
```

The game does not have this car yet.
