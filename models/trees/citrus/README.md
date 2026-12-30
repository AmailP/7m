# The citrus tree

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: by eye, the shape the game draws in code; the trunk set exact at 3 m

A tree of a citrus grove, with a small dense crown on a short trunk. `models/build.sh citrus` builds [`build/001-build.py`](build/001-build.py) with Blender, without a starting file, and keeps
`assets/overrides/ours/models/citrus.glb` and [`built.txt`](built.txt). The crown, the trunk and the export are
[`../tree.py`](../tree.py)'s, shared with the other trees that have a trunk. The model is 1 m tall by the tree's recorded height, to be
scaled to any, with its foot at the origin.

| Node | Crown | Trunk | Triangles |
|---|---|---|---:|
| `near` | 6 sides, 3 steps from pole to pole | 4 sides | 24 + 8 = 32 |
| `lighter` | 5 sides, 2 steps | 3 sides | 10 + 6 = 16 |

In shares of the height: the crown is a ball of radius 0.40 about 0.55, so it goes from 0.15 to 0.95; the
trunk goes from the foot to 0.25 with a radius of 0.0333. Faces are flat. The trunk has no ends: one is under
the ground, the other inside the crown. `m7_lighter` on `near` names `lighter`. In code the tree has 40 triangles near and 22 in the
lighter shape.

## Where the figures come from

- **Shape and colours** are those the game draws in code (`road_view::tree`, kind 7), chosen by eye. They were held against no
  measurement.
- **The trunk's radius** is, in code, 0.02 of the height and 4 cm more. A shape that is scaled cannot have the 4 cm, so it has
  0.04 / 3, exact at 3 m: our choice, a round figure. The scenes of before the bricks
  had citrus trees of 2.6 to 3.4 m (the groves in `docs/design.md`). A tree of 2.6 m gets 0.087 m for the code's 0.092, one of 3.4 m gets 0.113 m for 0.108.
- **The turn.** The game turns each tree by its own angle, trunk and all, and the other way round than it turns the crown built in
  code, as it does the cypress: the same tree stands turned otherwise with the model than without. In code the trunk does not turn.

The materials are `foliage_citrus`, sRGB (0.11, 0.26, 0.10), which the game shades from tree to tree, and `trunk`, sRGB
(0.40, 0.30, 0.20), which it does not. Both are written as linear RGB, not metallic and fully rough.

The game would draw the citrus trees of a set of scene bricks from this file where the set has it in its `overrides/`. No set has a tree of
this kind yet: a rule for an area or a list of single trees can give it one (`docs/developing.md`, "Which trees grow where").
