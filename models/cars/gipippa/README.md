# La Gipippa, the open 4x4

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: factory manuals; heights and openings scaled from side, front, rear and top views; the cabin by eye

An open tub on two live axles, modelled from nothing: it reads no `start.glb`. Its figures and their bases are in
[the design note](../../../docs/superpowers/specs/2026-12-28-gipippa-design.md) and at the top of the script.

| Step | What it does |
|---|---|
| `build/001-build.py` | the body, cabin, wheels, axles, levers and the driver's eye; prints the size against the factory figures |
| `build/002-people.py` | the driver's place, the dial's and lever's scales, the leaf springs and shafts as rods, and the file |

```sh
models/build.sh gipippa          # into target/models/gipippa/, and the game's file into assets/cars/gipippa/
```

Her lamps shine with the tungsten beam of `assets/beams/` (assumed: that beam is a European one). The tail has red glass alone,
so the red lamps are the rear turn signals. The mirrors and the plates are nodes of their own and do not count where the car
touches things.

The body is 1,396 triangles with 96 more for the mirrors and the plates, and its spare wheel 94, counted as a wheel; the cabin is 310, a wheel 94. She is the
first car with an `axle_front`, a `transfer_lever` and rods tied to the front axle.
