# Il Bus, the parked van

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: the van's period sizes and by eye, as our builder in code drew it

`assets/cars/bus/bus.glb` was written by the game from that builder, which is gone since. The file is the van's only
source, and there is no `built.txt`: a change is made in the file itself (`7m --export-car bus out.glb` writes it out for
Blender). After a change to it, write what the card says into it again:

```sh
python3 models/shared/identity.py stamp models/cars/bus assets/cars/bus/bus.glb
```

Its line of `packaging/models.txt` changes with it.
