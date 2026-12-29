# The round tree

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: by eye, the shape the game draws in code; the trunk set exact at 7.5 m

A holm oak or a round shrub: the game's most common tree. `models/build.sh round` builds
[`build/001-build.py`](build/001-build.py) with Blender, without a starting file, and keeps
`assets/overrides/ours/models/round.glb` and [`built.txt`](built.txt). The crown, the trunk and the export are
[`../tree.py`](../tree.py)'s, shared with the olive. The model is 1 m tall, to be scaled to any tree's height, with its
foot at the origin.

| Node | Crown | Trunk | Triangles |
|---|---|---|---:|
| `near` | 6 sides, 3 steps from pole to pole | 4 sides | 24 + 8 = 32 |
| `lighter` | 5 sides, 2 steps | 3 sides | 10 + 6 = 16 |

In shares of the height: the crown is a ball of radius 0.42 about 0.60, flattened to 0.85, so it goes from 0.243 to 0.957; the
trunk goes from the foot to 0.40 with a radius of 0.0367. Faces are flat. The trunk has no ends: one is under
the ground, the other inside the crown. `m7_lighter` on `near` names `lighter`.

## Where the figures come from

- **Shape and colours** are those the game draws in code (`road_view::tree`, kind 0), chosen by eye.
- **Width, checked.** On Arco's castle rock, in the Province of Trento's LiDAR (0.5 m, CC BY 4.0), 559 trees that
  [the survey](../../landmarks/arco-castle/survey/trees.py) calls round have a crown whose radius at 0.6 of the height, as a circle of
  the same area, is 0.33 of the height (median; quartiles 0.27 and 0.40). With what is nearer to another top left out it is
  0.27 (0.21 and 0.34). The model has 0.34. The first figure takes in neighbours' crowns and the second cuts
  crowns that touch. The survey tells the kinds apart by this same width, so it does not prove what a tree is.
- **Left as it was:** higher up the real crowns are narrower, 0.19 of the height at 0.75 of it (own cells) for the
  model's 0.34, and the model ends a little under the tree's recorded height, at 0.957 of it.
- **The trunk's radius** is, in code, 0.03 of the height and 5 cm more. A shape that is scaled cannot have the 5 cm, so it has
  0.05 / 7.5, exact at 7.5 m: our choice, a round figure for a common tree. Held against the survey, whose median height is 7.6 m, it is
  under 1 mm off there. A tree of 3 m gets 0.11 m for the code's 0.14, one of 15 m
  gets 0.55 m for 0.50.
- **Trees up to 2.5 m** have a trunk here and none in code, where the crown of one of 2 m hangs 0.39 m over the ground. It costs
  them 32 triangles for 24 near and 16 for 10 far; the taller ones save, 32 for 40 and 16 for 22.
- **The turn.** The game turns each tree by its own angle, trunk and all, and the other way round than it turns the crown built in
  code, as it does the cypress: the same tree stands turned otherwise with the model than without.

The materials are `foliage_round`, sRGB (0.26, 0.40, 0.18), which the game shades from tree to tree, and `trunk`, sRGB (0.40, 0.30, 0.20), which
it does not. Both are written as linear RGB, not metallic and fully rough.

The game draws the round trees of a set of scene bricks from this file where the set has it in its `overrides/`;
`7m --scene world --overrides assets/overrides` draws them so whatever the set has. Without it they are built in code.
