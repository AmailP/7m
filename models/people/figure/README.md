# The driver

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: our own drawing, within the measures a figure may have (docs/developing.md, "Figures")

`assets/models/people/figure.glb` is the figure that sits in every car ("The driver's place" in
[models/README.md](../../README.md#the-drivers-place)). It was made in Blender and is kept as it was exported: the
file is its own source, and there is no `built.txt`. After a change to it, write what the card says into it again:

```sh
python3 models/shared/identity.py stamp models/people/figure assets/models/people/figure.glb
```

Its line of `packaging/models.txt` changes with it.
