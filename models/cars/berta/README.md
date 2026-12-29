# La Berta, the parked van

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: the van's period sizes and by eye, as our builder in code drew her

`assets/cars/berta/berta.glb` is written by the game from that builder (`7m --export-models`, the function `berta` of
`crates/m7-app/src/vehicles/in_code.rs`), and is kept as it was written: the file is its own source, and there is no
`built.txt`. After a change to it, write what the card says into it again:

```sh
python3 models/shared/identity.py stamp models/cars/berta assets/cars/berta/berta.glb
```

Her line of `packaging/models.txt` changes with her.
