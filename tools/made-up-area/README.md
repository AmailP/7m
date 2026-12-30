# A made-up area

A village that is not there, in the open Atlantic, as the two bakers take an area: map objects, heights, lists,
descriptions of the sources and both rule files, and beside them where the car starts. No program holds a word or a number of it, so what the bakers and the game
make of it comes from these files alone: a new area needs no new build.

| | |
|---|---|
| `osm/`, `open/` | the two input folders, each with its `sources.txt` |
| `lists/` | what is given beside them: the reviewed lists, the sources' descriptions, the rule files `osm-edits.json` and `open-rules.ron` |
| `metadata/` | where the car starts in the village and in the hamlet: chosen for the game, given to no baker |
| `overrides/` | what the game puts over the bricks here: a landmark's model and its place (`open/`), the house of the map it takes the place of (`osm/`), the colours of the ground in an area, the kind of tree in another, a yard of asphalt and a list of trees (`ours/`). Given to no baker, and in no baked set yet |
| `expected.json` | what has to come of it: each house's tags, which blocks become houses, the start |
| `make.py` | writes all of these but this text: `mise run made-up-area`, with the GDAL that `mise.toml` pins; twice the same bytes ([without mise](../../docs/developing.md#building-from-source)) |

What is in it, on purpose:

- a house whose outline reaches into an area and whose middle does not, and one the other way round;
- a block of roofs that the map does not have, across the line between two bricks; one more in the area; one outside of it;
- a start away from the village's point, which without its file would be on another street;
- a hamlet, which is a place to go to only because a start was chosen for it;
- a plain tower, 4 m square and 9 m tall, turned by 30 degrees, in the place of the easternmost house of the main street;
- a meadow north-west of the crossing whose grass is blue, and more so to 40 m inside its outline;
- a yard of asphalt that the map does not have, where the street north of the crossing ends;
- one tree in the heights, which a rule makes an olive, and a list of four more on either side of the line between two bricks;
- heights in whole centimetres with their scale in the file, and coordinates west of Greenwich.

The form of the rule files: [`docs/superpowers/specs/2026-12-27-rule-files-design.md`](../../docs/superpowers/specs/2026-12-27-rule-files-design.md).
