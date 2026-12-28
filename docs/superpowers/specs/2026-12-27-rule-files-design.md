# Rule files: what a baker is told beside its sources

Design note, 27 December 2026. The files in use are `packaging/inputs/osm-edits.json` and `open-rules.ron`; the made-up area of
`tools/made-up-area/` has an example of each.

## The words

- **Rule**: a data file a baker is given when it runs. Each baker has one of its own, as one more argument:
  `m7-osm OUT_DIR INPUT_DIR LIST SOURCES RULES [BRICK...]`, and the same of `m7-open`.
- **Default**: what the code does everywhere by the map's type.
- **A rule over the map** is an input of `m7-osm`, written in the map's form; what comes of it is in `osm/`.
- **A rule over the heights or other open data** is an input of `m7-open`, placed by coordinates; what comes of it is in `open/`.
- **The join** reads the two folders and nothing else about a place.
- **A rule file is read when a baker runs and is never compiled into a program**, tests apart.

Each file says in `drawn_from` what its lines and values were drawn from. One for `m7-osm` is drawn from the map alone, and a look it gives is one
the map shows; one for `m7-open` is drawn from the heights alone.

A new area is its source files, its lists, its descriptions and its rule files. No program is built for it.

An area with nothing to say has rule files without a rule. They lie with the reviewed lists, outside the input folder. The run prints the path and the SHA-256 of each, as it does for the lists.

## Over the map: `osm-edits.json`

The map's JSON, as the extracts have it, with `drawn_from` at its head and no header of the map's service. The elements are ours and
have negative numbers, each once, as an editor of the map numbers what is new. `note` is a label for the reader of the file.

**An area**: a closed way with this tag. A house is in it when the middle of the box round its outline is.

| Tag | Value | A house in it |
|---|---|---|
| `7m:houses_in_rows` | `yes` | a long wall is a row of houses, each with a front of its own |

Which houses are too tall for a row, how wide its fronts are and which colours there are stay defaults of the join and the drawing.

## Over the heights: `open-rules.ron`

`(drawn_from: "...", areas: [...], platforms: [...], paved: [...])`. An area has a `label` for the reader, an `outline` (latitude and longitude of its corners in turn, the last joined to the first)
and what is switched on in it:

| Switch | In the area |
|---|---|
| `houses_from_lidar: true` | the blocks of a town that the map leaves out get houses from what stands in the heights |

There is no field for a number of the map.

`platforms: [...]` (`[]`: none) puts a level platform somewhere, at sea or over the ground. It is our own drawing and no survey has it. All its fields are asked for:

| Field | |
|---|---|
| `label` | for the reader of the file |
| `outline` | its corners in turn, latitude and longitude; a side is straight in the brick's frame |
| `top_m` | its top over the sea, -450 to 9000 |
| `thick_m` | from its top to its underside, 0.1 to 100 |
| `surface` | `concrete` or `asphalt` |

What stands on it is not said here.

`paved: [...]` (`[]`: none) says that a piece of ground is paved. The heights show where ground is level and where it ends in a step,
not what it is made of: the outline is drawn from them, and that it is paved is our own statement. `drawn_from` says both. The ground keeps its measured heights. All its fields are asked for:

| Field | |
|---|---|
| `label` | for the reader of the file |
| `outline` | its corners in turn, latitude and longitude; 250 m at most north to south and east to west |
| `surface` | `asphalt` or `setts` |

## What the bakers write

| Rule | In the brick | Size |
|---|---|---|
| houses' tag | on the house itself, as what the map says of it: one more key. The outline is not stored | 2 to 4 bytes a tag before packing (estimate) |
| `houses_from_lidar` | a section of its own in the ground: the outline, cut at the cell's sides, and its switches | about 4 bytes a corner (estimate) |
| paved ground | a section of its own in the ground: the outline, cut at the cell's sides, and its surface | about 4 bytes a corner (estimate) |
| a platform | an object of its own (`platforms`) in each brick it lies in: its outline, cut at the cell's sides, its top, thickness and surface | about 100 bytes (estimate) |

A brick with a platform is there where nothing was measured too, with an empty ground.
These sections are there only where they say something, and so are the tags: a brick without a rule has the bytes it has without the file.

## What the join does with them

- It takes a house's look from the house's tags.
- The open baker cannot know which houses the map has, so it writes a plain mark on the ground. The join cuts the houses, as only it has the map's
  streets, houses and walls beside the heights. It reads the marks of the brick and of those beside it, so both bricks of a line come to the same.

- It lays a rule's paving out with the junctions, as a car park of the map that a road enters. It is part of the ground's own object for this:
  the paving is needed while the roads of the brick and of those beside it are laid out, when the join has their grounds at hand and no platforms yet. The parts of
  one outline in two bricks are one paving, with no edge along the line between them.

## What is said aloud

| Case | |
|---|---|
| an unknown key or field, a value that is none of the above, no `drawn_from`, a number or a key that stands twice | an error that names the file, the element and the fault; nothing is baked |
| an outline that is not closed, has fewer than three corners, crosses itself or has no area | the same |
| an area that gives nothing or switches nothing on | the same |
| an area with no house in it | a printed line: another area's extract may be left out of the run |
| an area over the heights with no measured ground, or nothing that stands on it, in the bricks baked in the run | a printed line |
| a platform in none of the bricks baked in the run | a printed line |
| paved ground over 250 m wide, or of another surface | an error, nothing is baked |
| paved ground with no measured ground in it, in the bricks baked in the run | a printed line |
| a section or a switch that a reader of the bricks does not know | an error of the reader |

## The proof

`tools/test-made-up-area.sh`, on `tools/made-up-area/`: both built bakers run on it, the join puts the two folders together, and the houses' looks and the houses cut from the heights
are those of `expected.json`; the same with rule files that hold no rule has none of them. The programs are the same files before and after. Where a car starts in the area
is no rule for a baker: it is a file of ours in the set's folder `metadata/` ([architecture](../../architecture.md#2-containers)), and the same script holds the game to it. The faults of the table above
are each in a test of the reader, and the programs' tests see one stop a run and one print its line.
