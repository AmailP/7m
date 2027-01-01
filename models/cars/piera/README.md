# La Piera, the city car

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: published dimensions and two dimension drawings, the tail from behind too; our first model of her, built in code, for the greenhouse and the roof; how the lamps sit, bumpers, the plate lamp's hood and hub caps by eye from photographs

`start.glb` gives the cabin and its trim, the steering wheel, lever and needle, the roof rack, the nose guard, and the roof's linings and opening rim (about 2,760 of the game file's 7,067 triangles, which has neither rack nor guard), where everything stands, and the materials.

```sh
mkdir -p target/models/piera
T=target/models/piera; K=models/cars/piera
blender -b --python-exit-code 1 --python $K/build/001-rebuild-clean.py -- $K/start.glb $T/1.blend
blender -b --python-exit-code 1 $T/1.blend --python $K/build/002-folded-cloth.py -- $T/2.blend
blender -b --python-exit-code 1 $T/2.blend --python $K/build/003-trim.py -- $T/piera.blend
blender -b --python-exit-code 1 $T/piera.blend --python $K/build/004-export.py -- $T/piera.glb
```

Her outline stands within 8 mm of the first drawing along the front lid and within 11 mm along the engine lid down to its lower arc, from the side; under that arc within 22 mm. The front lid is one round panel, as if pressed from one sheet: it is crowned along and across, its sides come down almost upright onto the joint, and its corners are round. It has no edge; the steepest fold between two faces is 25 degrees. The lid is shaded as one surface, each corner by the faces round it (`light` in `001`). Its outline and height are the drawing's, the roundness between them is by eye, from photographs. From above the body follows the first drawing within 20 mm, but for the rear arches. The middle of the flank is 19 mm narrower a side: the drawing's outermost line there is taken to be the door handle's. The front arches flare out over the wheels as drawn and run into the door; the rear arches' flare is up to 35 mm a side narrower behind the axle than drawn. The length is the bumpers'; their blades stand clear of the body at the middle, by 33 mm ahead and 52 mm behind, and close in on it at the corners; the front one's ends run into the arches' flare, the rear one's stand 8 mm off the body. The rear quarter's fields are split so that they bulge outwards (`skin` in `001`): left to Blender's own choice they had hollows, and the edge of the shade ran in teeth. The greenhouse is that of our first model of her: the drawings confirm it within 20 mm ahead of the door's rear edge. The windscreen is drawn anew from both: wide round upper corners, both edges bowed up, a dark seal 16 mm wide round the glass, and 22 mm of paint between seal and cloth roof as seen from ahead, where the first drawing has 56 and the second 19. The lamps stand at the first drawing's height (0.591 m) and size, sunk into the wing. The bumpers stand at the drawn height and are 1.14 m wide, as in both drawings. Behind the door the greenhouse follows the first drawing: it narrows to the tail by some 5 cm a side, and beside the engine lid the body rounds off, so that 0.42 m from the middle it lies some 8 cm lower than at the middle.

The engine lid's sides run straight down to a level lower edge, 0.406 m over the ground. (From above that edge is a curve, because the tail is round: it is no cut-off corner.) The row of slits under the rear window is on the body, not on the lid: 33 of them, where the drawing has 41, and the louvres have seven slits a side, where it has ten. The slits and the rear window's bright band are flat strips 1.5 mm over the skin, two triangles a slit. The row is the part `slot_band`.

The joints of the doors and lids are flat dark strips 5 mm wide, 2 mm over the skin (the front lid's comes as near as 0.4 mm between its bends), not the grooves of `STYLE.md`'s rule 9: a groove splits the paint beside it and cost three times as much. `005` leaves every piece of a joint on the parked car. Joints, slits, louvres, the windscreen's seal and the rear window's band are this car's exception from the rule on flat parts too, and from rules 8 and 11: each lies on closed skin, about 0.4 to 4 mm proud, and faces out. Two lines are made by normals alone (`light` in `001`): the waist line on the door catches a little light from above, fading out at both ends, and the lamp's fairing runs into the wing without an edge.

Parked she is 3,469 triangles, driven 7,067; the budget of a parked car of her kind is 3,000, a known miss. `005` puts the 468 triangles of the body that nobody sees of her parked into `body_2`, which a parked car is drawn without (`m7_driven_only`). Her underside stays closed, for a car pushed over a ledge; seen from there a few slits of about a centimetre are left in the arches.

`001` makes body, glass and wheels, `002` the folded roof, `003` (about 45 seconds) takes out the faces nobody can see, `004` runs the check and writes the export. The faces it is known to leave open are listed there as `KNOWN`. The game reads this car as `assets/cars/piera/piera.glb`, with `piera` on its root. It does not know the car's variants (the nose's parts, the steel roof, the rack), so `005` writes the file with one of them joined, and `models/build.sh piera` puts it there:

```sh
blender -b --python-exit-code 1 $T/piera.blend --python $K/build/006-people.py -- $T/people.glb $T/people.blend
blender -b --python-exit-code 1 $T/people.blend --python $K/build/007-roof.py -- $T/roof.blend
blender -b --python-exit-code 1 $T/roof.blend --python $K/build/005-game-export.py -- OUT.glb
```

`build/006-people.py` adds the driver's seat, foot and hand markers (`models/README.md`, "The driver's place") and writes what the car says to the game (the same, "What a car says to the game"); `models/build.sh piera` runs it before the game's file is written. It also gives the mirror and the rear number plate nodes of their own, which touch nothing; the front bumper's blade is of the body.

`build/007-roof.py` makes the cloth roof as it opens, from the closed cloth of `001`: `roof_cloth`, the panel with a stiff bar along its front edge and three folds, with a shape key at each of the four places where the front edge takes a row of the panel with it, one where the bar has its full thickness and one at the end, and `roof_lining`, its underside on the way. The folds right back are three pillows 69 mm high, by eye; `roof_folded`, the poster's pleats and rolls of `002`, stays out of the game's file. It says when each part is there and how the daylight falls in (`say_shown`, `say_opens`).

## Known misses

Measured on 1 January 2027 on the game's file, against the figures read off two dimension drawings (good to 5 and 7 mm), by the shortest distance between the outlines. Length, wheelbase and height are right to 2 mm; without the mirror she is 12 mm narrower than her published width. Where the two drawings differ, both are given:

| Place | Her file |
|---|---|
| behind the rear axle, seen from above | up to 34 mm narrow a side: the arch's flare |
| middle of the flank, seen from above | 19 mm narrow a side |
| roof from the cloth's rear edge to the rear window | 9 to 16 mm low against the first drawing, within 6 mm of the second |
| rear window, from the side | 10 mm low against the first drawing; within 5 mm of the second, but for its lower end, 14 mm high |
| tail under the lid's lower arc, from the side | up to 22 mm short |
