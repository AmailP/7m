# The flowering broom

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: by eye, the shape the game draws in code; the foot under the ground set exact at 1 m

A low round shrub in bright yellow flower. `models/build.sh broom` builds [`build/001-build.py`](build/001-build.py) with Blender, without a starting file, and keeps
`assets/overrides/ours/models/broom.glb` and [`built.txt`](built.txt). The bush and the export are
[`../tree.py`](../tree.py)'s, shared with the scrub. The model is 1 m tall by the bush's recorded height, to be
scaled to any, with the ground at the origin.

| Node | Rings | Triangles |
|---|---|---:|
| `near` | 6 corners at the foot, 6 above turned half a side, a point | 18 |
| `lighter` | 6 corners at the foot, a point | 6 |

In shares of the height: the foot has a radius of 0.6 and lies 0.15 under the ground, the ring above has 0.468 at 0.44, the point is at
0.8. Faces are flat, and there is none underneath. `m7_lighter` on `near` names `lighter`. The code's shapes have as many triangles.

**The drawn bush ends at 0.8 of its recorded height**, as in code.

## Where the figures come from

- **Shape and colour** are those the game draws in code (`road_view::tree`, kind 9, and `dome`), chosen by eye. They were held
  against no measurement.
- **The foot** is, in code, 15 cm under the ground whatever the height. A shape that is scaled has a share of it: it is exact at 1 m, our
  choice, so that a bush of more than that stands deeper on a slope than in code, not shallower. A bush of
  1.7 m, as in the scenes of before the bricks, has its foot at 26 cm.
- **The turn.** The game turns each bush by its own angle, and the other way round than it turns the one built in
  code, as it does the cypress: the same bush stands turned otherwise with the model than without.

The material is `foliage_broom`, sRGB (0.86, 0.74, 0.16), which the game shades from bush to bush. It is written as linear RGB, not metallic
and fully rough.

The game would draw the brooms of a set of scene bricks from this file where the set has it in its `overrides/`. No set has a tree of
this kind yet: a list of single trees can give it one (`docs/developing.md`, "Which trees grow where").
