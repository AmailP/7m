# The olive

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: by eye, the shape the game draws in code; the trunk set exact at 5 m

`models/build.sh olive` builds [`build/001-build.py`](build/001-build.py) with Blender, without a starting file, and keeps
`assets/overrides/ours/models/olive.glb` and [`built.txt`](built.txt). The crown, the trunk and the export are
[`../tree.py`](../tree.py)'s, shared with the round tree. The model is 1 m tall by the tree's recorded height, to be
scaled to any, with its foot at the origin.

| Node | Crown | Trunk | Triangles |
|---|---|---|---:|
| `near` | 6 sides, 3 steps from pole to pole | 4 sides | 24 + 8 = 32 |
| `lighter` | 5 sides, 2 steps | 3 sides | 10 + 6 = 16 |

In shares of the height: the crown is a ball of radius 0.46 about 0.58, flattened to 0.70, so it goes from 0.258 to 0.902; the
trunk goes from the foot to 0.34 with a radius of 0.05. Faces are flat. The trunk has no ends: one is under
the ground, the other inside the crown. `m7_lighter` on `near` names `lighter`.

**The drawn tree ends at 0.902 of its recorded height**, a tenth under it, as the olive in code does. It is kept so by
choice, with the pictures looked at (29 December 2026).

## Where the figures come from

- **Shape and colours** are those the game draws in code (`road_view::tree`, kind 6), chosen by eye.
- **Width, checked.** On Arco's castle rock, in the Province of Trento's LiDAR (0.5 m, CC BY 4.0), 894 trees that
  [the survey](../../landmarks/arco-castle/survey/trees.py) calls olives have a crown whose radius at 0.6 of the height, as a circle of
  the same area, is 0.45 of the height (median; quartiles 0.38 and 0.52). With what is nearer to another top left out it is
  0.31 (0.26 and 0.39). The model has 0.38, between the two: the first figure takes in neighbours' crowns, which touch in
  a grove, and the second cuts them. The survey tells the kinds apart by this same width, so it does not prove what a tree is.
- **Left as it was:** higher up the real crowns are narrower, 0.22 of the height at 0.75 of it (own cells) for the
  model's 0.34.
- **The trunk's radius** is, in code, 0.04 of the height and 5 cm more. A shape that is scaled cannot have the 5 cm, so it has
  0.05 / 5, exact at 5 m: our choice, a round figure for a common olive. Held against the survey, whose median height is 5.3 m, it is
  3 mm off there. A tree of 3 m gets 0.15 m for the code's 0.17, one of 15 m
  would get 0.75 m for 0.65.
- **The trunk's top** is at 0.34 of the height and at 0.30 in code: without an end to close it, it goes further into the crown.
- **The turn.** The game turns each tree by its own angle, trunk and all, and the other way round than it turns the crown built in
  code, as it does the cypress: the same tree stands turned otherwise with the model than without.

The materials are `foliage_olive`, sRGB (0.40, 0.46, 0.33), which the game shades from tree to tree, and `trunk`, sRGB (0.40, 0.30, 0.20), which
it does not. Both are written as linear RGB, not metallic and fully rough.

The game draws the olives of a set of scene bricks from this file where the set has it in its `overrides/`. The first are
those of the list of Arco's castle rock (`arco-castle.trees.tsv`): the join gives no tree of its own this kind (`docs/developing.md`, "Which trees grow where").
