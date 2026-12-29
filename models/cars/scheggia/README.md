# La Scheggia, the roadster

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: a dimension drawing, read off; the physics' frame, wheels and tyres; our first model of her, built in code, for the tub, the sills, the roll hoop and the lamps' places; screen, seat and dash estimated

`start.glb` gives no shape: it holds where the wheels, wings and the driver's eye stand, and the materials.

```sh
mkdir -p target/models/scheggia
blender -b --python-exit-code 1 --python models/cars/scheggia/build/001-build.py -- models/cars/scheggia/start.glb target/models/scheggia
```

The end of the build does not run `shared/check.py` yet: the screen's edges stand 22 to 25 mm off the body, which the check takes for a gap. The game reads this car from her folder, with `scheggia` on its root. The seat, hand and foot markers its script places say where the driver sits; `models/build.sh scheggia` puts the file in `assets/cars/scheggia/`.

The four wings are nodes of their own, marked as their wheels' corners for what the car touches things with (`models/README.md`, `m7_contact`); the rear ones stand still. The exhaust is a node of its own too (`tailpipe`), marked as giving way, so the outline is as wide as the tub on both sides.

Her rear lamps and her filler cap have 12 sides, not the 8 of a round lamp in [STYLE.md](../../STYLE.md): they are
small, seen from close behind, and meant to read as round. The lamps' chrome rings are 1 cm wide, under the 2 cm of rule
11, for the same reason. The roll hoop is one six-sided tube with bent corners. The
lamps' size and spacing, the tube's thickness and the bends' radius are estimates by look, flagged in the script.
