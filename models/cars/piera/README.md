# La Piera, the city car

`start.glb` gives the cabin and its trim, the steering wheel, lever and needle, the roof rack, the nose guard, and the roof's linings and opening rim (about 3,300 of 7,214 triangles), where everything stands, and the materials.

```sh
mkdir -p target/models/piera
T=target/models/piera; K=models/cars/piera
blender -b --python-exit-code 1 --python $K/build/001-rebuild-clean.py -- $K/start.glb $T/1.blend
blender -b --python-exit-code 1 $T/1.blend --python $K/build/002-folded-cloth.py -- $T/2.blend
blender -b --python-exit-code 1 $T/2.blend --python $K/build/003-trim.py -- $T/piera.blend
blender -b --python-exit-code 1 $T/piera.blend --python $K/build/004-export.py -- $T/piera.glb
```

`001` makes body, glass and wheels, `002` the folded roof, `003` (about 45 seconds) takes out the faces nobody can see, `004` runs the check and writes the export. The faces it is known to leave open are listed there as `KNOWN`. The game reads this car as `cars/piera.glb`, with `piera` on its root. It does not know the roof's parts and the nose's by these names yet, so `005` writes the file with them joined as the reader takes them (the closed and the open roof, the trim), and `models/build.sh piera` puts it in `assets/models/cars/`:

```sh
blender -b --python-exit-code 1 $T/piera.blend --python $K/build/005-game-export.py -- OUT.glb
```

`build/006-people.py` adds the driver's seat, foot and hand markers (`models/README.md`, "The driver's place") and writes what the car says to the game (the same, "What a car says to the game"); `models/build.sh piera` runs it before the game's file is written. It also gives the mirror and the rear number plate nodes of their own, which touch nothing; the front bumper's blade is of the body.
