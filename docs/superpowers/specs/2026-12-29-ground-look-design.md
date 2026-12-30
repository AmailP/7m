# The look of the ground: colours and kinds by area

Design note, 29 December 2026. Stage 4 of the overrides ([the note](2026-12-28-overrides-design.md),
"The look of the ground"; issue #185): it settles the form that note left as a sketch. Read on main
8ee259a6. Nothing here is built. What was not looked at is listed under "Not checked".

## The aim

An area says its colours and what kind of ground lies there, paving included (the owner's answer on
pull request #174). His two cases lead it: the start of the coast run should stand on asphalt, and
the hills of the coast should have more Mediterranean colours.

Both are on the coast, whose data is not on the contributor's machine. So the mechanism is built and
proven on the made-up area and at Arco, and the coast's two files are the owner's to write (the
user's choice, 29 December).

## How the ground gets its look today

Read in the code:

- **Every 4 m cell of a brick is one of eleven kinds** (`Cover`: sea, sand, grass, scrub, trees,
  rock, paved, ballast, orchard, wetland, gravel). The join works it out from the map's land, from
  what the lidar shows standing, from the slope and from how near a house is (`join/things.rs`,
  `cover`). The far view has a kind for each coarse node.
- **The kind gives the colour and the grip.** The colour is one table in the code for every place
  (`road_view::cover_rgb`), tuned on the coast: its comments name a satellite picture and the
  owner's photographs of the beach. The grip and the soil come from the kind too (`Cover::mu`,
  `Surface::soil_of`).
- **On a slope the kind's colour hardly shows.** `road_view::ground_colour` takes a green kind four
  fifths of the way to one hill green (`HILL_GREEN`) on slopes, and any kind towards one colour of
  bare earth where it is steep. So "the colours of the hills" are those two colours more than the
  table.
- **Asphalt is no kind of ground.** It is a road's, and a paved square's: a car park or a square of
  the map that a road runs into becomes a paved square with a surface (asphalt, stone, gravel),
  which the road joins (`join/meets.rs`). One that no road runs into is cells of the kind `paved`:
  pale to the eye, 0.9 of asphalt's grip.
- **At the coast run's start the map has no forecourt**, so the bricks have sand and grass there,
  and the test that the start box is all on asphalt is switched off as a known fault
  (`road_bricks_tests.rs`).

## What an area says

A section `look` of a place's file (`m7_scene::placed`), in whichever part its basis puts it. An
entry has an outline and colours, a kind of ground, or both:

```ron
(
    drawn_from: "By eye from our own photographs of December 2026: what no season changes.",
    look: [
        (
            label: "the limestone of the Busa",
            colours: { "rock": "B9B4A8", "steep": "A9A294" },
            fade_m: 40.0,
            outline: [(45.86, 10.82), (45.86, 10.95), (45.97, 10.95), (45.97, 10.82)],
        ),
        (
            label: "a paved yard",
            ground: Paved(Asphalt),
            outline: [
                (45.9170, 10.8850), (45.9170, 10.8853), (45.9172, 10.8853), (45.9172, 10.8850),
            ],
        ),
    ],
)
```

(The colours and both outlines are made up.)

### Colours

- **`colours` gives the base colour of a kind of ground in the area**, in the place of the code's
  table: by the kind's name, `sand`, `grass`, `scrub`, `trees`, `rock`, `paved`, `ballast`,
  `orchard`, `wetland`, `gravel`, as sRGB in six hex digits.
- **Two more names are the shading's own**: `hill`, the green of slopes (`HILL_GREEN`), and `steep`,
  the bare earth of steep ground (the colour `ground_colour` mixes in by `rocky`). Without them an
  area could not change what a hillside looks like (above). The rest of the shading stays general
  and in the code: how much of each by the slope, the drying with height, the bare rock above the
  tree line, the jitter.
- **A kind the area does not name keeps the colour it has there.**
- **The colour fades in from the outline**: none at the outline, all of it `fade_m` inside (40 m
  where it is left out, my call; 0 for a yard). So no line shows across a hillside.
- **Where areas lie over each other, the smaller has the word**, as for the trees.
- **Everywhere the ground is coloured**: the near ground, the far view, and whatever else asks the
  table for a kind's colour today (fourteen places in four files, by a search). Not the trees'
  crowns, nor roads, houses or walls.
- **Seen only.** A colour changes no grip.
- **Read again while the game runs**, as a tree's model is: the chunks shown are drawn anew, and the
  far view's ground with them.

### A kind of ground

- **The area is laid over the map's land, in memory, as one more piece of it**, after the map's own,
  so that it lies on what the map has there. The join then treats it as it treats the map's. No rule
  is new: the kind's colour, its grip and its soil follow, steep ground is rock all the same, and
  the join's rules for what grows hold (rows in an orchard, no tree on sand).
- **`ground` is one of** `Sand`, `Grass`, `Scrub`, `Trees`, `Rock`, `Orchard`, `Wetland`, `Gravel`,
  or `Paved(surface)` with `Asphalt`, `Stone` or `Gravel`, the three surfaces a road has. (`Gravel`
  is a river's bed; `Paved(Gravel)` is a gravel yard that a street joins. It is refused for now with a fault of its own, "not built
  yet": of a paved square's surface the game knows asphalt and setts alone.)
- **Paving is asphalt to the eye and to the tyre**, as a road's is (built so for an area's paving; the map's own squares and car
  parks keep the paler paving they are drawn with), and a street that runs into it
  joins it level, as it joins a car park of the map; from the street's edge it goes over to the ground within 5 m (a car park of the
  map stays at the street's level for 6 m and has a ledge there: up to 25 cm at the coast run's start). The map's own squares are made so only where a
  road runs into them; an area's paving is made so wherever it lies, since it was written on purpose
  (my call; how is the builder's to find in `meets.rs`).
- **No tree stands on an area's paving** (my call: today a tall top of the lidar still gets a tree
  on paved cells).
- **It takes nothing away.** A house or a wall of the map on it stays; taking away is the map's part
  of a place (stage 2). What it lies on is no longer there: a car park of the map wholly under an area is that area's ground;
  one covered in part stays as it is, all of it.
- **What it costs beside it** (found while building): within 9 m of an area's paving a road has no holding wall of the join's,
  as at a junction, and no tree stands within 2.5 m of it, a listed one neither.
- **Roads are not touched**, as in the whole plan. A street that runs into an area's paving ends in
  it as it would in a car park: that is the paving's doing, and wanted.
- **Felt.** It changes what a car drives on, so it has driving tests of its own.
- **Read again at the next start**, until a place can be edited while it is driven (stage 2's change
  A2): the join has to work the brick out again.

### Which part

By what an entry was drawn on, as everywhere in `overrides/`: a colour we chose, also by eye from
our own photographs, and an outline of our choice lie in `ours/`; an outline read in the heights in
`open/`; one drawn on the map in `osm/`.

## Arco, the example

- **Colours: only what does not change with the season** (the user's choice, 29 December). The game
  has one season, and on the coast it is summer; the contributor's photographs of Arco are of late
  December. They can give the limestone of the cliffs (`rock`, `steep`) and the town's paving
  (`paved`), by eye; the greens stay the code's. A summer reference for the greens, a satellite
  picture to look at as the coast had, is a later step and the owner's call, as a source of data.
- **One area for it**, over the Busa as far as its lidar goes, its outline our choice.
- **One paved yard**: a level surface read in the lidar, held by eye against a photograph. Which one
  is the plan's to find.

## The ways considered

1. **Laid over the map's land before the join** (chosen). For: no new rule, paving joins its street,
   a start box on it is on asphalt. Against: the join sees it, so a changed kind works the brick out
   again.
2. **Repainted after the join.** For: the join is left alone. Against: paving would not join its
   street, trees would stand on it, and a start box on it would still fail its test.
3. **Through the map's baker**, as an edit of the map. For: the same result as the first. Against:
   every change is a bake, and an outline that was not drawn on the map may not go into `osm/`.

Colours need none of the three: they are looked up when the ground is coloured.

## Two changes

| | What | Where it works | When |
|---|---|---|---|
| **4a** | colours by area | the drawing alone | once stage 1 is on main |
| **4b** | kinds by area | the join | after stage 2's near change, which works in the same code |

Each merges alone, and each reports the loading time of a brick and the memory, with and without, as
every stage does.

## What is said aloud

- **A name that is no kind, a colour that is no six hex digits, an entry with neither colours nor a
  kind, an outline that is not closed or crosses itself**: the file is left out and named, as a
  place's file is.
- **`ground: Paved` over a road's own paving**: the road's stays.
- **Paving over open water**, by the map's lakes and coast: left out, all of it, and named. **Paving 250 m wide or more**: paved ground
  and no square, and named.
- **An area in which nothing of the set lies**: a line in the log.

## The proof

The made-up area gets a `look` of its own: an area of another rock colour with a fade, and a paved
yard that its street runs into. Tests hold a ground triangle's colour inside the area, at its
outline and half way through the fade; the same set without the file has its colours to the bit. For
the kind: a scripted car on the yard has asphalt's grip, the street joins it level, no tree stands
on it, and a start box set on it passes the rule for start boxes.

Pictures at Arco, with and without, go to the user before the look is called done.

## Still open, for the owner

- **Is this the form?** He asked for it to be settled when the stage starts.
- **`hill` and `steep` as names an area may give.** Without them his hills cannot change colour;
  with them an area reaches into the shading.
- **The code's table stays the coast's**, and other regions get areas, as the default mix of trees
  stays in the code.
- **An area's paving is a paved square wherever it lies**, and no tree stands on it.
- **The fade**, 40 m where an area says none.
- **A summer reference for the Busa's greens.**

## Not checked

- ~~How a paved square without a road running into it is drawn and felt today.~~ Read and tested in 4b: at the ground's own height,
  asphalt under a wheel; the map has none, an area's paving is one wherever it lies.
- ~~Which of the fourteen places that ask for a ground colour are reached from the far view.~~ Read in 4a: the middle and the far
  objects' nodes (`world_bake::node`, `stream::far_base`); the others are the near ground's and the islands' between ribbons.
- ~~What a look-up by position costs for each corner of the ground.~~ Measured in 4a: some 2 to 3 % of a brick's pictures, once a grid lies over
  each area (`docs/design.md`, "The ground's colours by area").
- ~~Any colour of Arco.~~ Three were chosen by eye in 4a: the rock, the steep ground, the paving.

## Non-goals

A road's surface; seasons; images on the ground; taking away what stands there; a palette with a
name that areas pick (the form has room for it later).
