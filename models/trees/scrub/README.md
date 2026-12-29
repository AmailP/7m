# The scrub

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: by eye, the shape the game draws in code; the foot under the ground set exact at 1 m

A low rounded clump on the ground. `models/build.sh scrub` builds [`build/001-build.py`](build/001-build.py) with Blender, without a starting file, and keeps
`assets/overrides/ours/models/scrub.glb` and [`built.txt`](built.txt). The bush and the export are
[`../tree.py`](../tree.py)'s, shared with the flowering broom. The model is 1 m tall by the bush's recorded height, to be
scaled to any, with the ground at the origin.

| Node | Rings | Triangles |
|---|---|---:|
| `near` | 6 corners at the foot, 6 above turned half a side, a point | 18 |
| `lighter` | 6 corners at the foot, a point | 6 |

In shares of the height: the foot has a radius of 0.6 and lies 0.15 under the ground, the ring above has 0.468 at 0.4125, the point is at
0.75. Faces are flat, and there is none underneath. `m7_lighter` on `near` names `lighter`. The code's shapes have as many triangles.

**The drawn bush ends at 0.75 of its recorded height**, as in code.

## Where the figures come from

- **Shape and colours** are those the game draws in code (`road_view::tree`, kind 3, and `dome`), chosen by eye. They were held
  against no measurement.
- **Three tones.** In code a bush is olive, dry yellow-green or dark macchia by its place: sRGB (0.34, 0.39, 0.21), (0.48, 0.48, 0.29) and
  (0.20, 0.28, 0.14). `m7_tones` on `near` says the three, linear, and the game gives each bush the same one as in code. The
  material has the first.
- **The foot** is, in code, 15 cm under the ground whatever the height. A shape that is scaled has a share of it: it is exact at 1 m, our
  choice, so that a bush of more than that stands deeper on a slope than in code, not shallower. The game's scrub goes from
  0.8 to 3 m: the foot is at 12 cm under the lowest and at 45 cm under the highest. At the ground a bush of 2.3 m is about 3 % narrower
  than in code, 4 cm in its radius (worked out).
- **The turn.** The game turns each bush by its own angle, and the other way round than it turns the one built in
  code, as it does the cypress: the same bush stands turned otherwise with the model than without.

The material is `foliage_scrub`, sRGB (0.34, 0.39, 0.21), which the game shades from bush to bush. It is written as linear RGB, not metallic
and fully rough.

The game draws the scrub of a set of scene bricks from this file where the set has it in its `overrides/`;
`7m --scene world --overrides assets/overrides` draws it so whatever the set has. Without it it is built in code. The clumps that dress a
hillside (`road_view::hill_cover`) are no trees of the set and stay in code.
