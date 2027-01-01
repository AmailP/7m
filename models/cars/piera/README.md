# La Piera, the city car

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: published dimensions and a dimension drawing; our first model of her, built in code, for the greenhouse, the roof and the lamps' places; lamps' shapes, bumpers, louvres and hub caps by eye from photographs

`start.glb` gives the cabin and its trim, the steering wheel, lever and needle, the roof rack, the nose guard, and the roof's linings and opening rim (about 3,300 of 7,246 triangles), where everything stands, and the materials.

```sh
mkdir -p target/models/piera
T=target/models/piera; K=models/cars/piera
blender -b --python-exit-code 1 --python $K/build/001-rebuild-clean.py -- $K/start.glb $T/1.blend
blender -b --python-exit-code 1 $T/1.blend --python $K/build/002-folded-cloth.py -- $T/2.blend
blender -b --python-exit-code 1 $T/2.blend --python $K/build/003-trim.py -- $T/piera.blend
blender -b --python-exit-code 1 $T/piera.blend --python $K/build/004-export.py -- $T/piera.glb
```

`001` makes body, glass and wheels, `002` the folded roof, `003` (about 45 seconds) takes out the faces nobody can see, `004` runs the check and writes the export. The faces it is known to leave open are listed there as `KNOWN`. The game reads this car as `assets/cars/piera/piera.glb`, with `piera` on its root. It does not know the car's variants (the nose's parts, the steel roof, the rack), so `005` writes the file with one of them joined, and `models/build.sh piera` puts it there:

```sh
blender -b --python-exit-code 1 $T/piera.blend --python $K/build/006-people.py -- $T/people.glb $T/people.blend
blender -b --python-exit-code 1 $T/people.blend --python $K/build/007-roof.py -- $T/roof.blend
blender -b --python-exit-code 1 $T/roof.blend --python $K/build/005-game-export.py -- OUT.glb
```

`build/006-people.py` adds the driver's seat, foot and hand markers (`models/README.md`, "The driver's place") and writes what the car says to the game (the same, "What a car says to the game"); `models/build.sh piera` runs it before the game's file is written. It also gives the mirror and the rear number plate nodes of their own, which touch nothing; the front bumper's blade is of the body.

`build/007-roof.py` makes the cloth roof as it opens, from the closed cloth of `001`: `roof_cloth`, the panel with a stiff bar along its front edge and three folds, with a shape key at each of the four places where the front edge takes a row of the panel with it, one where the bar has its full thickness and one at the end, and `roof_lining`, its underside on the way. The folds right back are three pillows 69 mm high, by eye; `roof_folded`, the poster's pleats and rolls of `002`, stays out of the game's file. It says when each part is there and how the daylight falls in (`say_shown`, `say_opens`).

## Known misses

Measured on 31 December 2026 on the body without lamps, bumpers and mirror. Length, wheelbase and height are right to 2 mm, the width to 4 mm. The outline differs from the figures read off two dimension drawings at these places. Both drawings bear it out, except at the rear window, where they are 65 mm apart and her file lies between them:

| Place | Her file |
|---|---|
| front lid | up to 19 mm high |
| windscreen, rear window | 21 and 24 mm low |
| engine lid, and its lower edge | 33 and 38 mm high |
| corners of the nose, seen from above | 30 mm wide a side |
| behind the front lamps, seen from above | 20 mm narrow a side |
| corners of the tail, seen from above | 80 to 110 mm wide a side against the body's line in the first drawing (the older figures are too wide there themselves), and the tail 20 mm long |
