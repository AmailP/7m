# The reeds

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: by eye, the shape the game draws in code; set exact at 2 m, but for the blades' lengths, which are our choice

A clump of four tall blades. `models/build.sh reeds` builds [`build/001-build.py`](build/001-build.py) with Blender, without a starting file, and keeps
`assets/overrides/ours/models/reeds.glb` and [`built.txt`](built.txt). The leaf and the export are
[`../tree.py`](../tree.py)'s. The model is 1 m tall by the clump's recorded height, to be scaled to any, with its foot at the origin.

| Node | Blades | Triangles |
|---|---|---:|
| `near`, `lighter` | 4, each from both sides | 8 |

In shares of the height: a blade stands 0.06 from the middle, is 0.05 wide at its foot and leans out by 0.3 to a point; each is turned 1.7 radians on
from the one before. They are 0.87, 1, 0.80 and 0.93 long. `m7_lighter` on `near` names `lighter`, which is the same shape, as in code.

**Every blade is there twice, in one place, looking either way**: the game draws the bricks' pictures from the front of a face alone, and
the code draws a leaf so too. The step the models share (`to_obj` in `models/shared/helpers.py`) makes one corner of two in one place and turns
the faces to look one way, which would leave a leaf with one side, so `tree.py` writes a shape with leaves as it stands (`as_written`).

## Where the figures come from

- **Shape and colour** are those the game draws in code (`road_view::tree`, kind 5), chosen by eye. They were held against no measurement.
- **The blades' lengths differ from the code's.** There each is drawn by chance for every clump, 0.8 to 1 of the height. A model is one
  shape: it has one draw, of our choice, in the same range. Clumps still differ in height, turn and shade.
- **The foot** is, in code, 12 cm out and 10 cm wide whatever the height: the model has that at 2 m, our choice, a round figure. A clump of 1.4 m, the
  lowest in the scenes of before the bricks, has 8 and 7 cm, one of 2.6 m, the highest, 16 and 13 cm.
- **The turn.** The game turns each clump by its own angle, and the other way round than it turns the one built in code, as it does the
  cypress.

The material is `foliage_reeds`, sRGB (0.64, 0.66, 0.40), which the game shades from clump to clump. It is written as linear RGB, not metallic
and fully rough.

The game would draw the reeds of a set of scene bricks from this file where the set has it in its `overrides/`. No set has a tree of
this kind yet: a list of single trees can give it one (`docs/developing.md`, "Which trees grow where").
