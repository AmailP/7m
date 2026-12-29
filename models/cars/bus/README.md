# Il Bus, the parked van

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: the van's period sizes and by eye, as our builder in code drew it

`assets/cars/bus/bus.glb` is written by the game from that builder (`7m --export-models`, the function `bus` of
`crates/m7-app/src/vehicles/in_code.rs`), and is kept as it was written: the file is its own source, and there is no
`built.txt`. After a change to it, write what the card says into it again:

```sh
python3 models/shared/identity.py stamp models/cars/bus assets/cars/bus/bus.glb
```

Its line of `packaging/models.txt` changes with it.
