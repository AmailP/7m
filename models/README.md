# The model sources

Every car is made in [Blender](https://www.blender.org) by the scripts in its `build/` folder,
to the rules in [STYLE.md](STYLE.md). The scripts are the source. A `.blend` is what they make:
open it to look and to try things out, and write what is to stay into the script, because the
next build starts again from the scripts.

| Car | Folder |
|---|---|
| la Scheggia, the roadster | [`cars/scheggia`](cars/scheggia/README.md) |
| il Camoscio, the hatchback 4x4 | [`cars/camoscio`](cars/camoscio/README.md) |
| la Piera, the city car | [`cars/piera`](cars/piera/README.md) |
| la Peperina, the cup hatchback | [`cars/peperina`](cars/peperina/README.md) |
| la Paciosa, the saloon | [`cars/paciosa`](cars/paciosa/README.md) |
| la Berta | [`cars/berta`](cars/berta/README.md) |
| la Codamozza | [`cars/codamozza`](cars/codamozza/README.md) |
| la Lepre, the sports saloon | [`cars/lepre`](cars/lepre/README.md) |
| la Zeppa, the wedge saloon | [`cars/zeppa`](cars/zeppa/README.md) |
| la Scatoletta | [`cars/scatoletta`](cars/scatoletta/README.md) |
| il Soffione, the 2+2 coupé | [`cars/soffione`](cars/soffione/README.md) |
| la Visiera, the short wedge coupé | [`cars/visiera`](cars/visiera/README.md) |
| la Tozza, the short wide hatchback | [`cars/tozza`](cars/tozza/README.md) |
| la Briciola, the smallest | [`cars/briciola`](cars/briciola/README.md) |
| la Cassapanca, the estate | [`cars/cassapanca`](cars/cassapanca/README.md) |
| la Grintosa, the hatchback with four driven wheels | [`cars/grintosa`](cars/grintosa/README.md) |
| la Gipippa, the open 4x4 | [`cars/gipippa`](cars/gipippa/README.md) |

Seven cars also have a `start.glb`, the file their build opens first. It gives the places of the
wheels, the materials and, for five cars, some parts that no script makes yet; each car's README
says which. The plan is in
[the design note](../docs/superpowers/specs/2026-12-24-models-in-the-repository-design.md).

## The trees

| Tree | Folder |
|---|---|
| the slender cypress | [`trees/cypress`](trees/cypress/README.md) |
| the round tree | [`trees/round`](trees/round/README.md) |
| the olive | [`trees/olive`](trees/olive/README.md) |
| the umbrella pine | [`trees/umbrella-pine`](trees/umbrella-pine/README.md) |
| the orchard tree | [`trees/orchard`](trees/orchard/README.md) |
| the citrus tree | [`trees/citrus`](trees/citrus/README.md) |
| the flowering broom | [`trees/broom`](trees/broom/README.md) |
| the scrub | [`trees/scrub`](trees/scrub/README.md) |
| the reeds | [`trees/reeds`](trees/reeds/README.md) |
| the palm | [`trees/palm`](trees/palm/README.md) |

## Card

Every model's README opens, right under its title, with its card: a list, one line each, in this order.

| Word | Says |
|---|---|
| `Licence` | `MIT OR Apache-2.0`, as the rest of the repository |
| `Group` | `ours` or `open`: the licence group of what it was drawn from, which is also its folder in `assets/overrides/` for a tree or a landmark. One file holds one group |
| `Credit` | a source whose licence or whose picture asks for a credit, in that source's own wording as [LICENCE.md](LICENCE.md) has it, a line each. `open` needs at least one |
| `Measured from` | what its sizes come from, in a few words; the README below has the detail |

```
- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: published dimensions and a dimension drawing
```

## Identity

A finished file says inside itself what it is, in the glTF `asset` block, written by the build's last step
([shared/identity.py](shared/identity.py)):

| Entry | Holds |
|---|---|
| `copyright` | the card's licence and its credits; a source under CC BY with its licence's address and the words that figures were adapted from it |
| `extras.m7_model` | the model's key, the name of its folder here; no two models share one |
| `extras.m7_sources` | the fingerprint of its sources: SHA-256 over the paths and checksums of its own scripts, the files they read and its card. `none` for a file that is its own source (the driver's figure, il Bus) |

The build script and `shared/` are not in the fingerprint, so a change to those alone leaves a file the same, but
for what it changes in the shape. `built.txt` lists them all, the card too (`card`).

```sh
models/build.sh --identify FILE
```

names the model of any `.glb`, its licence and its state. It takes no Blender:

| State | Means |
|---|---|
| `current` | the file kept now, and a build would read today what its list says. A file that is its own source: the one kept |
| `same sources, other shared tools` | the model's own sources and card are as they were; the build script or a shared step changed since, and which |
| `same sources and tools, another build` | an older kept file whose sources are all as they are now |
| `old` | kept now or once, in the commit it names, and its own sources changed since, and which; or its sources are those of a commit |
| `same sources, but not the kept file` | the bytes are in no list, the fingerprint is today's: another build, other shared tools, or a file changed by hand; it does not say which |
| `old or changed` | neither the bytes nor the fingerprint are known |
| `built only` | a model whose finished file is not kept (none today) |
| `not known` | the file says nothing of its sources and the history never kept it |

A file from before the cards says no key: its root's name gives the model, and its bytes, looked for in the lists and in
every `.glb` of the branch's history, say whether it is really that one. Where they are not found it says "perhaps",
and gives no licence. It also says when there is no git history to look in, or only a part.
`cargo test -p m7-app model_cards` holds every card to its form, its credits to LICENCE.md and every
finished file to its card.

## Building a car

With Blender 5.3.1, from [blender.org](https://download.blender.org/release/Blender5.3/) or from
[mise](https://mise.jdx.dev): `mise install` installs the version pinned in `mise.toml`, and `mise run models` runs the
script below with it (`mise run models --check`, `mise run models piera lepre`). Run by itself, the script takes the
`blender` on the path, or the one `BLENDER` names:

```sh
models/build.sh                 # every car, tree and landmark
models/build.sh piera lepre     # these cars only
models/build.sh cypress         # just the cypress
models/build.sh --check         # build all, and say which tracked export differs
models/build.sh --open paciosa  # build one and open its .blend, the driver's markers in it
```

What is built goes to `target/models/<car>/`, which git ignores. For a car the game has, a
build also puts the file the game reads into its folder, `assets/cars/<car>/`, and writes the car's `built.txt`:
the Blender that ran, every file the build read and the game's file, each with its SHA-256. A
test holds those lines to the files (`cargo test --profile quick -p m7-app built_txt`), so the game's file and
the scripts cannot drift apart. Each car's README lists its steps one by one. La Codamozza
and la Scatoletta read il Camoscio's finished file, which the script builds first in the same
run.

A folder's name is the car's key, and so are the name of the finished file and of its root node:
the game looks for `<key>.glb` in the folder of the car or of the vehicle that is only parked (in a `--models` folder: `cars/<key>.glb`
and `parked/<key>.glb`), and asks a `--models` file for the key on its root (in a vehicle's own folder another name will do: a
copied one keeps its model's). The game draws
the cars from these files ("Car models as GLB files" in
[docs/developing.md](../docs/developing.md)). The game reads the whole file of every car, with the driver's markers in it; for la Piera
the car's last script writes the file as the reader takes it today.

A new car is a new folder: the script finds the cars by their folders and runs `build/001-build.py` and `build/002-people.py`,
on the starting file (its own or another car's) that the line `# Run:` of `001-build.py` names; without one the car is modelled from nothing.
What a script takes from another car (`"..", "..", "camoscio", "build", "trim.py"`, or il Camoscio's finished file) is found in it too, for `built.txt`.
Il Camoscio, la Piera and the minibus have steps of their own, written in the script.

The same script builds the trees from `trees/<key>/build/`, without a starting file, and
keeps `assets/overrides/ours/models/<key>.glb` and the tree's `built.txt`; after a change, write the lists of
that folder again: `cargo run --release -p m7-scene --bin m7-overrides -- list assets/overrides`. The GLB has an empty root
named by the key, which is one of the game's kinds of tree, with the mesh nodes `near` and `lighter` at the root's
origin. The `m7_lighter` property on `near` names the lighter node. A kind whose foliage is not of one colour in every tree
says its tones in `m7_tones`, on `near` too: red, green and blue of one after the other, linear, the material's own first; a tree has the
one its place gives it. Any other word `m7_...`, or one of these elsewhere, is refused. Its materials are `foliage_<key>`, whose colour the
game shades from tree to tree, and, where the tree has one, `trunk`, which is the same in all; the game refuses a file
with any other. A new tree is a new folder: the script finds the trees by their folders, and no other
model's `built.txt` changes. `trees/tree.py` holds the round crown, the trunk, the bush, the leaf and the export for the trees whose script reads it.
The game draws every tree of that kind from the
file where the scene bricks have it in their `overrides/` ("A kind of tree gets a model" in
[docs/developing.md](../docs/developing.md)).

`shared/` holds the steps the cars have in common: `helpers.py` the solids, cuts and counts,
`start.py` opens the starting file, `people.py` seats the driver and `game.py` writes what the
car says to the game (both below), `clean.py` finishes the meshes of the minibus, la Peperina,
la Paciosa and la Codamozza, and `check.py` ends a build by looking at the car from outside, where every
pane must meet its frame and no face may be seen from behind. La Scheggia, la Lepre,
la Zeppa and la Scatoletta do not run it in their build yet; on a finished file it runs as

```sh
blender -b target/models/zeppa/zeppa.blend --python models/shared/check.py -- check
```

No file here names a folder of the machine it was made on, and no `.blend` is kept, as Blender
writes such names into it; a test holds both
(`crates/m7-app/tests/model_sources.rs`).

## Landmarks

[Arco's castle](landmarks/arco-castle/README.md) is built by `models/build.sh arco-castle` from
`models/landmarks/arco-castle/`, with no starting GLB. The build records its inputs in `built.txt`
and puts the export in `assets/overrides/open/models/`; default builds and `--check` include it.
The root is named by the key. Each child mesh is relative to its own foot, with +X east, +Y up,
−Z north; the node translations arrange an assembled preview only. Nodes named `solid_<part>` or
`solid_<part>_<n>` are what a car is to hit: upright convex prisms at least 10 cm tall, never drawn, whose
material is not read. A part's property `m7_lighter` names the node drawn in its place from far, which
stands where the part stands and has no solid shape of its own. No part may have the key's own
name, which is the root's: a landmark of one part still names the part for what it is (`tower`,
and in it `walls`). `landmark_models` reads such a file from a set's `overrides/`; the game
compiles none in. It takes from a surface its colour, its normals (so a bend shaded smooth stays
smooth) and whether its material is seen from both sides, but not its roughness. It refuses, each by
its name: a part of more than 3,000 triangles, a model whose parts have more than 6,000 together, a
lighter version with no fewer triangles than its part, a node without a name, and any property
`m7_...` that it does not read, wherever in the file it is: on a node, on its mesh, on a material, on the scene.

The other landmarks are on the coast of Sicily.
[`landmarks/README.md`](landmarks/README.md) has the parts and the triangles of each and says what a file holds.

## Placed models

What stands in a place of the world, or is to be drawn wherever the scene has its kind, lies in `assets/overrides/`,
in the form of the [design note](../docs/superpowers/specs/2026-12-28-overrides-design.md): one part for each
licence group, the models in its `models/`, the places' files beside that. From the folder, in a set of scene bricks or given with
`--overrides`, the game draws the trees and, with the chunks round the car, the landmarks.

| Model | What | File | Its place | Licence group | Sources |
|---|---|---|---|---|---|
| [`arco-castle`](landmarks/arco-castle/README.md) | Arco's castle | `open/models/` | `open/arco-castle.ron` with its two lists and its far sheet | open data | lidar of the Province of Trento, CC BY 4.0; merlons, openings and colours by eye |
| [`tusa-castle`](landmarks/tusa-castle/README.md) | the castle at Castel di Tusa | `open/models/` | `open/tusa-castle.ron` | open data | the Ministry's lidar, CC BY 4.0; our measurements on the aerial photo of 2019; our own drawing |
| [`selichente-tower`](landmarks/selichente-tower/README.md) | Torre Selichente | `open/models/` | `open/selichente-tower.ron` | open data | the Ministry's lidar, CC BY 4.0; our own drawing |
| [`lampare-restaurant`](landmarks/lampare-restaurant/README.md) | the restaurant on the beach | `open/models/` | `open/lampare-restaurant.ron` | open data | the Ministry's lidar, CC BY 4.0; our measurements on the aerial photo of 2019; our own drawing |
| [`riverbed-sculpture`](landmarks/riverbed-sculpture/README.md) | the sculpture in the riverbed | `open/models/` | `open/riverbed-sculpture.ron` | open data | the Ministry's lidar, CC BY 4.0; our own drawing |
| [`selichente-yard`](landmarks/selichente-yard/README.md) | the outbuilding, garden walls and pergola beside the tower | `open/models/` | `open/selichente-yard.ron` | open data | the Ministry's lidar, CC BY 4.0; the Region's technical map 1:10,000, CC BY 4.0; our measurements on the aerial photo of 2019; our own drawing |
| [`club-block`](landmarks/club-block/README.md) | the block at the fork in Cefalù, the club in front | `open/models/` | `open/club-block.ron` | open data | the Region's technical map 1:2,000, CC BY 4.0; the Ministry's lidar, CC BY 4.0; our own drawing |
| [`steel-pyramid`](landmarks/steel-pyramid/README.md) | the steel pyramid on the hill | `open/models/` | `open/steel-pyramid.ron` | open data | the Ministry's lidar, CC BY 4.0 (the ground); our measurements on the aerial photo of 2019; our own drawing |
| [`open-canopy`](landmarks/open-canopy/README.md) | the canopy beside it | `ours/models/` | `ours/open-canopy-and-tables.ron` | our own work | our measurements on the aerial photo of 2019; our own drawing |
| [`table`](landmarks/table/README.md) | a table with four stools | `ours/models/` | `ours/open-canopy-and-tables.ron`, eight times | our own work | our own drawing |
| [`cypress`](trees/cypress/README.md) | the slender cypress | `ours/models/` | none: a kind of tree | our own work | by eye from a photograph of ours |
| [`round`](trees/round/README.md) | the round tree | `ours/models/` | none: a kind of tree | our own work | the shape the game's code draws, by eye |
| [`olive`](trees/olive/README.md) | the olive | `ours/models/` | none: a kind of tree | our own work | the shape the game's code draws, by eye |
| [`umbrella-pine`](trees/umbrella-pine/README.md) | the umbrella pine | `ours/models/` | none: a kind of tree | our own work | the shape the game's code draws, by eye |
| [`orchard`](trees/orchard/README.md) | the orchard tree | `ours/models/` | none: a kind of tree | our own work | the shape the game's code draws, by eye |
| [`citrus`](trees/citrus/README.md) | the citrus tree | `ours/models/` | none: a kind of tree | our own work | the shape the game's code draws, by eye |
| [`broom`](trees/broom/README.md) | the flowering broom | `ours/models/` | none: a kind of tree | our own work | the shape the game's code draws, by eye |
| [`scrub`](trees/scrub/README.md) | the scrub | `ours/models/` | none: a kind of tree | our own work | the shape the game's code draws, by eye |
| [`reeds`](trees/reeds/README.md) | the reeds | `ours/models/` | none: a kind of tree | our own work | the shape the game's code draws, by eye |
| [`palm`](trees/palm/README.md) | the palm | `ours/models/` | none: a kind of tree | our own work | the shape the game's code draws, by eye |

The licences and the credits: [`LICENCE.md`](LICENCE.md).

## What a car says to the game

The game moves a driven car's needles, lever and rods and stands its cockpit camera by what the
car's file says: custom properties of its nodes and of its glass. A car's last script writes
them with `shared/game.py` (la Scheggia's only one, the others' `people` script, beside the
driver's places):

| Call | What it writes | Needed |
|---|---|---|
| `say_dial("needle_speed", 160)` | the needle's scale: `m7_dial_values`, the values at its two ends (km/h or rpm; the first is 0, where the HUD's dials start), and `m7_dial_deg`, the angles it has there, clockwise from straight up as the driver sees it (-135 and 135 where nothing else is said) | for every needle |
| `say_gate([-9, -14, 9, -7, ...])` | `m7_gate_deg` on `gear_lever`: its lean towards the nose and to the car's right, in degrees, in reverse and then in each gear | for a lever |
| `say_transfer_gate([-3.5, 0, -10.5, 0, 10.5, 0])` | `m7_gate_deg` on `transfer_lever`: the 4x4 lever's lean in two-wheel drive, in four-wheel drive and, where there is one, in the low range | for a 4x4 lever that moves |
| `say_rod("shaft", body, end, radius)` | an empty `rod_shaft` where a round rod meets the body, with `m7_tied_to` (`axle_front` or `axle_rear`), `m7_tied_at` (the rod's end in that node's frame) and `m7_radius`: a leaf spring, a propeller shaft. The game draws it from one to the other as the axle moves | where the car has one |
| `say_unshadowed("cabin", "cabin_trim")` | `m7_unshadowed`: the cabin is lit as if the roof cast no shadow into it. A shell whose faces look outwards only would leave it black | under a closed roof |
| `o["m7_driven_only"] = True` | on a second piece of the body (`body_2`): a parked car is drawn without it. La Piera's step `005` finds the faces nobody sees of her parked and puts them there | for a car with many such faces |
| `say_see_through(.12)` | `m7_see_through` on the material `glass`: its opacity where the game draws the body see-through | where the game's own share (0.15 of 0.62) does not suit |
| `say_lamps("halogen-2000")` | places without faces at the lamps' glass (`light_head`, `light_rear`, `light_turn_front`, `light_turn_rear`), found from the body's largest pieces in `lamp`, `red` and `amber` on the left (without `amber` at the tail the rear turn signal is the `red` lamp, and the build says so), each pointing where the lamp lights, with its light: the headlamps' beam by the name of a file of `assets/beams/`, the others' strengths in candela, the flashes a minute | for a car whose lamps are not the game's |
| `say_supply(starts=1100, ...)` | `m7_supply` on `light_head`: the generator, battery, wires and ignition coil that feed the lamps (the function's text names every figure with its unit) | for a car whose lamps follow its engine; without it they are always the same |
| `say_springs_hidden("wheel_fl", "wheel_fr")` | `m7_springs_hidden` on the root: the wheels whose springs the game draws no rod for | where they do not show |
| `say_links(tie_rods=look(.010, (.85, .85, .9), .3, metallic=.6, links=(4, 9)))` | `m7_links` on the root: how the links of the suspension look, group by group, and a tube between two wheels (`between="wheel_rl wheel_rr"`) | where they stand in the open and are not all alike |
| `say_opens(seconds=.6, opening=[...], sky=3)` | `m7_opens` on `roof_fabric`: how long the roof takes, the four corners round the opening that the daylight falls through, and how much a full sky brightens the cabin | for a roof that opens |
| `say_shown("open", "roof_cloth")` | `m7_shown` on a part of the roof: when it is there ("always", "closed", "open", "moving"), with `m7_hidden` where the closed roof has it not, and `m7_unshadowed` if asked. The cloth's shapes on its way are its shape keys, each named by its share of the way, the last `1` | for its parts |
| `apart("mirror_l", "none", (.80, -.66, .93))` | a loose piece of `body`, told by the middle of the box round it, as a node of its own (several places: several pieces), with its `m7_contact`. The faces and normals stay as they are, and a piece that is not there stops the build | for mirrors, number plates, mudflaps, wings |
| `say_contact("corner", "wing_fl")` | `m7_contact` on nodes that are there already | for what is not `body` and counts |

- A shift lamp (`shift_lamp_1`, ...) has the custom property `m7_lit_below_limiter`: how far below
  the engine's limiter it lights, in rpm. La Peperina's `people` script writes it on her five.
- `camera_forward` is the driver's eye: the cockpit camera stands there.
- How clear the glass is, is the opacity of the material `glass`, the same on all of it.
- A dial's scale is the one drawn on its face. The HUD's dials go to the same top. A rev
  counter goes to the engine's limiter plus 400 rpm, rounded up to a thousand; a speedometer's
  top is the drawn dial's own.
- A car without a colour of the game's palette (la Scheggia) is painted in the colour of its
  material `paint`.
- `m7_chassis_origin` on a car's root says where it sits on the physics' chassis; without it the
  file is refused. The model and the origin move together or not at all: the wheels must stand
  where the physics has them.
- The file's own frame is under the middle of a car that is also parked, bumper to bumper, where it is stood (the widest gap is
  la Peperina's, 3.5 cm). A car that is only driven may have it elsewhere: la Gipippa's is about 16 cm off.
  `move_frame` (`shared/frame.py`) moves it, with the car and its origin, when a car's length changes.
- What the car touches walls, poles and cones with is measured from the file: the box round
  `body`, cut in two where a cabin or a roll hoop stands on it, a box round each wheel, and the lowest edge of the nose. The custom property `m7_contact`
  on a node says what the name does not: `"body"` (counts as the body), `"corner"` (belongs to the
  wheel beside it: a wing that stands off the body) or `"none"` (does not count: a mirror, a number
  plate, a mudflap). What hangs lowest in `body` is the underside of the whole box, so what gives way
  is a node of its own. "The contact outline" in [docs/developing.md](../docs/developing.md) has
  the rule.
- Export with Custom Properties on (`export_extras=True`), or all of this is lost. The game refuses
  a car without its origin, a needle without a scale, a lever without a gate, a shift lamp that does
  not say where it lights, and a rod tied to nothing.

The names are read in `crates/m7-app/src/model_extras.rs`; "Car models as GLB files" in
[docs/developing.md](../docs/developing.md) has every check. A test compares the needles' scales in
the game's files with the HUD and the engines' limiters (`cargo test --profile quick -p m7-app
the_games_files_have`).

## The driver's place

Every car the game drives has a driver, and the car's file says where: empties (nodes without
faces), which the car's build script makes. A file without `seat_driver` is refused. The
figure itself is `assets/models/people/figure.glb`, the same for every car.

`shared/people.py` places them in a finished car: each car's `people` script in its `build/`
holds its figures (the hip point, the feet, the outfit, the lean and `hands`), the hands are
put on the rim, both `hands` degrees up it from its middle (0 for most, il Camoscio 22, la Berta
-37.5, which is below the middle), and `build.sh` runs it as the car's last step before the
game's file is written, and leaves the car with its markers in `target/models/<car>/people.blend`,
which is what `--open` shows. La Scheggia's own script places hers, in her own .blend.
The figure's file is kept as it was built; its script comes into `models/` with stage 4 of
[the models' plan](../docs/superpowers/specs/2026-12-24-models-in-the-repository-design.md).

| Node | Parent | Where |
|---|---|---|
| `seat_driver` | the root | the hip point, 3 to 12 cm above the cushion's drawn top |
| `foot_l`, `foot_r` | the root | where the soles rest, at the pedals |
| `hand_l`, `hand_r` | `steering_wheel` | on the rim, the wheel straight ahead; at most 2 cm from it |

- Left and right are the driver's own, which are the car's: in Blender, where the car's nose
  points to -Y and up is +Z, left is the larger X. That holds for the hands too, although
  `steering_wheel` is turned and its own X may point the other way: look at the place in the
  scene, not on the node.
- `seat_driver` unturned is a driver sitting upright, facing the nose. To lean back by `a`
  degrees, turn it by `-a` about Blender's X. The turn of the others is not used.
- Scale 1 on every one of them. Set `matrix_world` after the parent, so that the place is the
  one in the scene.
- `seat_driver` has the custom property `m7_outfit`, a text: `racer` (overalls and helmet) or
  `suit` (suit and hat). `m7_figure` may name another figure's file; without it the
  one every car shares sits there, `figure`, whatever other files there are.
- Export with Custom Properties on (`export_extras=True`), and keep the empties in the export.
- A passenger's place has the same names with the seat's at the end: `seat_passenger`,
  `foot_l_passenger`, `hand_l_passenger`. The game reads and checks them, and leaves the seat
  empty for now.

A test holds the game's own files to this (`cargo test --profile quick -p m7-app every_car_seats_its_driver`),
and to a seat behind the wheel, limbs that reach, soles on the floor and legs clear of the
wheel; "Figures" in [docs/developing.md](../docs/developing.md) has the rest.

`check-seating.py` measures what that test does not see, on the game's files: the
arms against the trunk and the legs over the wheel angles the hands go with, the head against
the roof, and the legs in their full thickness against the wheel and the car.

```sh
python3 models/check-seating.py          # every driven car
python3 models/check-seating.py paciosa  # this one
```

It needs numpy, and takes Blender's own Python where the system's has none. It prints every gap
and ends with 1 if one is out of bounds. Three small ones are accepted and still said as `FAIL`:
il Camoscio's upper arm in the jacket (0.7 cm) and forearm on the thigh (0.1 cm), and la Berta's
upper arm in the jacket (1 cm), all near the end of the hands' way.

## Licence

MIT or Apache 2.0, at your option, as the rest of the repository: see [LICENCE.md](LICENCE.md).
