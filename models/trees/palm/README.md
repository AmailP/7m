# The palm

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: by eye, the shape the game draws in code; set exact at 8 m

A thin leaning trunk and seven drooping fronds. `models/build.sh palm` builds [`build/001-build.py`](build/001-build.py) with Blender, without a starting
file, and keeps `assets/overrides/ours/models/palm.glb` and [`built.txt`](built.txt). The leaf and the export are
[`../tree.py`](../tree.py)'s. The model is 1 m tall by the tree's recorded height, to be scaled to any, with its foot at the origin.

| Node | Trunk | Fronds | Triangles |
|---|---|---|---:|
| `near`, `lighter` | 2 pieces of 3 sides, each with its upper end | 7 of 3 triangles, each from both sides | 14 + 42 = 56 |

In shares of the height: the trunk's lower piece has a radius of 0.02125 and goes to 0.5, the upper one 0.01625 and goes to 1; it leans by 0.018 at the
middle and 0.06 at the top. A frond is 0.38 long and 0.133 wide in the middle, rises by 0.0456 to there and ends 0.133 under the trunk's top. In code the tree has 66
triangles: the model leaves out the ends under the ground and in the lower piece, and makes each other one of 1 triangle for 3. `m7_lighter` on `near`
names `lighter`, which is the same shape, as in code.

**Every frond is there twice, in one place, looking either way**: the game draws the bricks' pictures from the front of a face alone, and
the code draws a leaf so too. The step the models share (`to_obj` in `models/shared/helpers.py`) makes one corner of two in one place and turns
the faces to look one way, which would leave a leaf with one side, so `tree.py` writes a shape with leaves as it stands (`as_written`).

## Where the figures come from

- **Shape and colours** are those the game draws in code (`road_view::tree`, kind 8), chosen by eye. They were held against no measurement.
- **It is the code's palm at 8 m and at no other height.** In code the trunk is 17 cm in radius below and 13 cm above whatever the height, and the
  fronds grow with the height up to 8 m and no more. One shape that is scaled cannot do either:

  | height | fronds, code | fronds, model | trunk below, code | trunk below, model |
  |---:|---:|---:|---:|---:|
  | 2.8 m | 1.06 m | 1.06 m | 17 cm | 6 cm |
  | 6.5 m | 2.47 m | 2.47 m | 17 cm | 14 cm |
  | 8 m | 3.04 m | 3.04 m | 17 cm | 17 cm |
  | 11 m | 3.04 m | 4.18 m | 17 cm | 23 cm |
  | 13 m | 3.04 m | 4.94 m | 17 cm | 28 cm |

  Those are the heights of the palms in the scenes of before the bricks. 8 m is our choice, since the code's fronds stop there.
- **The turn.** The game turns each palm by its own angle, trunk and all, and the other way round than the code does, as it does the
  cypress: it leans another way with the model than without.

The materials are `foliage_palm`, sRGB (0.30, 0.46, 0.20), which the game shades from tree to tree, and `trunk`, sRGB
(0.50, 0.42, 0.32), which it does not. Both are written as linear RGB, not metallic and fully rough.

The game would draw the palms of a set of scene bricks from this file where the set has it in its `overrides/`. No set has a tree of
this kind yet: a rule for an area or a list of single trees can give it one (`docs/developing.md`, "Which trees grow where").
