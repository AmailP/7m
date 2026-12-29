# The umbrella pine

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: by eye, the shape the game draws in code; the trunk set exact at 12 m

`models/build.sh umbrella-pine` builds [`build/001-build.py`](build/001-build.py) with Blender, without a starting file, and keeps
`assets/overrides/ours/models/umbrella-pine.glb` and [`built.txt`](built.txt). The crown, the trunk and the export are
[`../tree.py`](../tree.py)'s, shared with the round tree and the olive. The model is 1 m tall by the tree's recorded height, to be
scaled to any, with its foot at the origin.

| Node | Crown | Trunk | Triangles |
|---|---|---|---:|
| `near` | 7 sides, 3 steps from pole to pole | 4 sides | 28 + 8 = 36 |
| `lighter` | 6 sides, 2 steps | 3 sides | 12 + 6 = 18 |

In shares of the height: the crown is a ball of radius 0.38 about 0.84, flattened to 0.35, so it goes from 0.707 to 0.973; the
trunk goes from the foot to 0.78 with a radius of 0.045. Faces are flat. The trunk has no ends: one is under
the ground, the other inside the crown. `m7_lighter` on `near` names `lighter`. In code the tree has 44 triangles near and 24 in the
lighter shape.

## Where the figures come from

- **Shape and colours** are those the game draws in code (`road_view::tree`, kind 1), chosen by eye. **They were held against no
  measurement**: the survey of Arco's castle rock does not tell pines apart. A contributor's photograph of Arco (December
  2026) shows a tree by the road that looks like an umbrella pine, species not checked: its crown is domed and much deeper for its
  width than this one, and the foot of its trunk is hidden, so no share of its height was taken from it.
- **The trunk's radius** is, in code, 0.04 of the height and 6 cm more. A shape that is scaled cannot have the 6 cm, so it has
  0.06 / 12, exact at 12 m: our choice, a round figure among the heights the game gives this kind, over 9 m and up to 22 m
  (`m7_scene::join::things`). A tree of 9.1 m gets 0.41 m for the code's 0.42, one of 22 m gets 0.99 m for 0.94.
- **The turn.** The game turns each tree by its own angle, trunk and all, and the other way round than it turns the crown built in
  code, as it does the cypress: the same tree stands turned otherwise with the model than without. In code the trunk does not turn. One of four
  sides is up to 1.4 times as wide from a corner as from a side, so a trunk near the road can look narrower or wider than in code.

The materials are `foliage_umbrella-pine`, sRGB (0.22, 0.38, 0.19), which the game shades from tree to tree, and `trunk`, sRGB
(0.40, 0.30, 0.20), which it does not. Both are written as linear RGB, not metallic and fully rough.

The game draws the umbrella pines of a set of scene bricks from this file where the set has it in its `overrides/`;
`7m --scene world --overrides assets/overrides` draws them so whatever the set has. Without it they are built in code.
