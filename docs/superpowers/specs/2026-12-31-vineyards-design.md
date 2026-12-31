# Vineyards

Design note, 31 December 2026. Asked for and agreed in outline by the contributor (AmailP) on that day; not seen by the owner yet. The part on the leaves was written
anew on the same day, after he had seen the first pictures.

**Why.** Driving the valley floor of the Busa should feel like the real place. Of its land the map calls 2,219 pieces, 6.8 km², vineyards. The game
draws them as orchards: round trees on trunks, 3 to 4.5 m high.

## What a player sees

- A mapped vineyard is rows of pergola along the field's longest side, a post every 5 m, with a green canopy and ground as under an orchard between
  the rows. **On level ground the pergola is double**, two arms that slant up and out; **on a slope it is single**, one arm, on the downhill side. In leaf: the game has one season, and it is summer.
- On a slope a row follows the ground. Bays of a row join.
- A car drives through vines, as it does through every tree along the real roads.
- Orchards, and every other tree, stay as they are to the bit.

## What is there already

- The bricks say it: a piece of orchard land whose crop is grapes has the tag `key::GROWS = grows::VINES`. The set of 29 December has 2,301 such
  pieces in 11 bricks, all in the Busa's region. **No bake and no new brick.** (5 of the 2,219 have no crop on the map and stay orchards.)
- The join plants orchards in rows (`join/things.rs`), 5.5 m apart, a tree every 5 m.
- A kind of tree is drawn from `overrides/ours/models/KIND.glb` where the set has it, and else from code.

## The shape and its figures

From the growers' protocol of Trentino's wine sector (Protocollo d'intesa, 2009, "Pergola doppia"): rows 4.5 to 5 m apart; the arms' slope 70 to 100 %; the
heel of the arms at 85 to 90 cm; 150 cm left between the outer wires of facing arms. Taken: rows 5 m, heel 0.90 m, slope 70 %. So each arm
reaches (5 - 1.5) / 2 = 1.75 m out, and its top is at 0.90 + 0.7 x 1.75 = 2.125 m. The contributor's photograph of 24 December 2026 beside
the road south of Arco shows this shape (looked at only, never copied).

For the single pergola the same protocol has rows 2.6 to 3.0 m apart and an arm of 2.20 m. Taken: rows 3 m, the heel at 0.90 m as above (an assumption: the
text gives none for this one), the arm rising 25 degrees (20 to 30 in descriptions of the trade). So it reaches 1.99 m out, and its top is at 1.83 m.

Estimates of ours: a post every 5 m, the post's and the arms' thickness, the colours. An assumption: every vineyard is a pergola. The map does not say how
vines are trained, and some fields have upright rows.

## Double or single

The protocol: "single pergola in the hillside vineyards, while on the valley floor the double one is more used". The contributor sees the double one on very
flat ground. Neither gives a slope, so it is **our choice: single from 5 % on**. Measured on the set of 29 December, 2,139 pieces large enough, the slope of the plane
that fits a piece's ground best:

| Slope | Pieces | Of the vineyards' land |
|---|---:|---:|
| under 2 % | 837 | 52 % |
| 2 to 5 % | 465 | 24 % |
| 5 to 10 % | 282 | 10 % |
| 10 to 20 % | 276 | 6 % |
| 20 % and more | 279 | 8 % |

There is no gap between two groups; up to 5 % the pieces get fewer with each hundredth, from there on they thin out slowly. So a quarter of the land gets single pergolas.

- **A field is one or the other**, by the plane through all of it: terraces are level one by one and a slope together. A field cut by the line between two
  bricks is one field: rows by the longest side of all its parts, judged by the ground within 50 m of the line, which both bricks have. (Judged in parts, 11 of the 79 cut
  fields were double on one side and single on the other, and in 57 the rows turned at the line.)
- **The arm points downhill: read out of the protocol, not said there.** It has the arm flatter the steeper the ground, so that it can be reached from below,
  which fits an arm that hangs out over falling ground.

## Decisions

- **`Cover::Vineyard`, a ground of its own**, with an orchard's grip, soil and sound, and a colour of its own, earthier. It is needed: on slopes the game strews olive crowns
  over orchard ground (`road_view::hill_cover`), and they would stand among the vines. An area colours it by the name `orchard`: no new word.
- **A bay of a row is one more thing among the trees** (kinds 10, double, and 11, single). A bay has a way to lie, which no tree has: `Tree::row`, the way of
  one metre along the row, its rise with it; a single one's arm is on the right of that way.
- **`Vineyard` as a kind of ground in a places' file**, for a vineyard the map lacks. No file of ours uses it yet: a game that does not know the word
  leaves the whole file out.
- **Leaves painted in code, seen through** (the contributor's choice, G of seven drafts). His words on the first pictures: "they don't look like vineyards, there is too
  much green, and the green should be more irregular"; then "smaller leaves, maybe with the help of a shader". A picture with a mask does what a shader of ours would, by the way the
  setts' pattern goes already, in the shadows and in the browser alike (the browser is not tried).
- **On `low` no more triangles than the orchards had.** Near a bay has more, at most 36; the frame rate stays about what it was.

## Uploaded, or part of the game?

Part of the game, all of it. The first plan had two model files in `overrides/`; with the leaves painted in code they would have held a post and some sticks. So there
is nothing to upload: a new game shows the vines over the bricks that are online, and an older one goes on showing orchards.

## Approaches

1. **A bay as a kind of tree with a way to lie** (chosen). Uses the trees' streaming, distances and shadows. Costs one field on every tree.
2. **A row as one long shape of its own.** Smoother, and simpler from far. But a new list in the scene and a new way to draw, stream and shade it.
3. **Low bushes in rows, with no way to lie.** Little work. It would not look like the photograph.

## Not in this change

Upright rows; terraces cut for the vines; bare vines in winter; solid posts; grapes; olives in the orchards the map calls olive groves; the
colour of a vineyard on the globe's map.

## The proof

- Without vines and without an area every tree and cell is the one of today (the recorded test), and every brick of the coast is the same.
- Pictures at the photograph's place and on a hillside, before and after, on `high` and `low`, are shown to the contributor before the look is called done.
- Reported: a brick's joining time, its trees and the triangles of `low` round Arco, before and after.
