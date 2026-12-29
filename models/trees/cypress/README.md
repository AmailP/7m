# The slender cypress

- Licence: MIT OR Apache-2.0
- Group: ours
- Measured from: by eye from a photograph of ours

`models/build.sh cypress` builds [`build/001-build.py`](build/001-build.py) with Blender,
without a starting file. It keeps `assets/overrides/ours/models/cypress.glb` and [`built.txt`](built.txt).
The model is 1 m tall so it can be scaled to any tree height. Its foot is the origin; in
Blender, +Z is up, +X east and +Y north.

| Node | Sides | Rings (height, radius), in metres | Tip | Triangles |
|---|---:|---|---:|---:|
| `near` | 6 | (0.03, 0.045), (0.30, 0.075), (0.70, 0.050) | 1.00 m | 30 |
| `lighter` | 5 | (0.08, 0.075) | 1.00 m | 5 |

Both meshes have flat faces, no bottom cap, and stand at the same origin under the `cypress`
root. The `m7_lighter` property on `near` names `lighter`.

The widths follow the estimates recorded in [pull request #172](https://github.com/baol/7m/pull/172).
Seven cypresses on Arco's castle rock were judged by eye from our photograph (24 December 2026,
from about 850 m away): an estimated 16–19 m tall, with widths 0.12–0.21 times their heights,
about 0.15 in the middle. The check against the Province of Trento's LiDAR (0.5 m, CC BY 4.0)
found a median crown radius of 0.076 of the height, measured at 0.6 of the height on 52 likely
tops. The foot, shoulder and level of the widest ring are estimates by eye; the lighter cone
uses the same widest radius. The photograph is not in the repository. The side counts are
chosen for the triangle budgets, not measured.

The `foliage_cypress` material takes the base colour of the procedural cypress in
`road_view::tree`, sRGB (0.15, 0.29, 0.15) converted to linear RGB for glTF. It is non-metallic
and fully rough to give the foliage a matte surface.

The game draws the cypresses of a set of scene bricks from this file where the set has it in its `overrides/`;
`7m --scene world --overrides assets/overrides` draws them so whatever the set has. A set without it has the wide cone built in code.
