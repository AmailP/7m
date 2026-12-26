# The scene pipeline: sources, rules, overrides, outputs

Written for the baker that worked map and heights together, which is no longer in the
repository; the two bakers' design is
`docs/superpowers/specs/2026-12-25-sources-apart-design.md`.

A design note for the owner's review, not built yet. It proposes how a real place
becomes a scene with clear inputs, clear outputs, a few hand-made overrides kept as
editable source, and a bake that is reproducible and incremental. Every step is meant to
be backward compatible: today's feature files, scene files and region bakes keep working,
and Castel di Tusa's region bake keeps its bytes until it is deliberately moved.

## Why

Cefalù's rounds 4 and 5 showed the costs of the present way:

- **Facts the map already had were missed.** The first stair was placed by reading a
  photo. OSM maps it (steps 425988644 and two short flights, 26 steps, with a kerb round
  the forecourt).
- **Gaps between mapped areas became grass or a junction's asphalt.** The forecourt, and
  the lane under the terrace, are not mapped as areas.
- **Hand-made values went into code.** The stair's width, the palms and the railing are
  constants in `bake/cefalu.rs`, which only a code change can edit, and they work for one
  place only.
- **A round's output is hard to review.** The report is long, and nothing says what
  changed since the last bake or which hand-made value produced what.

## The four parts

### 1. Inputs, each with its source

- **Every file a bake reads is listed**, with its bytes, sha256, source, licence and the
  date it was fetched. `tools/data-manifest.txt` already does this for the lidar and the
  orthophotos. The proposal adds the OSM extracts and `window.json`, which are in git but
  unlisted today.
- **A bake checks what it reads against the list** and writes the inputs' checksums at the
  head of its report: the same inputs and the same code give the same bytes. An unlisted
  input is a warning, not an error, so a bake without the list works as today.
- **Reference images are listed but never stored**: `data/<scene>/refs.txt` (outside git,
  like the lidar) names each picture, where it was seen and what it shows. Overrides cite
  them by name. Pictures stay look and measurement references, never traced or committed.
- **Sources keep their licence checks.** Data the owner has not cleared (Catasto) is not
  read (`docs/scene-data-sites.md`).

### 2. Rules: automation from what the data says

Generic rules in the baker read OSM tags and the lidar, and apply wherever they are
switched on. Their counts and their OSM ids go into the report. First candidates, all seen
in Cefalù:

| Rule | From | Builds |
| --- | --- | --- |
| steps | `highway=steps`, `step_count` | a flight on the mapped line: the rise from the lidar, the run from the map, each tread clear of the smoothed ground |
| terrace edges | `barrier=wall` round a raised area (`landuse`, `area=yes`) | the stone face from the ground outside up to the area's level, and a railing |
| gap paving | the unmapped space between paved areas, footways and steps | paving in place of grass or a junction's asphalt |
| church front | `building=cathedral` or `church` with tall lidar clusters | towers, the porch between them, and the nave cut at their inner faces (rounds 3-4, already generic) |
| trees | `natural=tree` with `leaf_type` or `species` | the matching tree kind (palm, pine, ...) |

**Switched on per area.** A rule runs only where a place turns it on: a new optional
`rules` list on an area in the feature file, empty by default. Turning on a rule is a
deliberate change, with before and after pictures. Places that leave rules off bake to
the same bytes as today.

### 3. Overrides: a few hand-made fixes, kept as editable source

What the data cannot say comes from the reference images and goes into the feature file
as data, never into code. New optional entry kinds:

- `Stair`: a mapped flight by its OSM id with what the map lacks (`width`), or an
  unmapped one by its points;
- `Edge`: a terrace's face and railing by points, with its finish (stone, plaster) and the
  openings over its stairs;
- `Trees`: points and kind (palms on a terrace, say);
- `Tweak`: one attribute of one mapped object by its OSM id (a façade's colour, a wall's
  height, "no windows").

Each entry carries a `basis` line ("photo from the square, refs.txt #3, by eye ±2 m";
"lidar step 3.7 m"), required on new kinds. An override that matches nothing is reported
as unused, so a stale fix shows up instead of silently doing nothing. Squares, jetties
and lot walls stay as they are: they are overrides already.

The order inside a bake: data, then rules, then overrides. An override always wins, and
its line in the report says what it replaced.

### 4. Outputs you can check

- **The scene file**: format unchanged.
- **The report, in sections**: the inputs and their checksums; the rules that fired, per
  area, with OSM ids; the overrides applied, each with what it produced, and the unused
  ones; then today's lines.
- **What changed since the last bake**: a per-chunk digest (256 m chunks and draw groups,
  as in the streaming plan) compared with the previous file. It names the chunks and
  layers that changed and the feature entries or rules behind them, so a round shows only
  what it touched.
- **Byte checks in one place**: `tools/scene-checks.txt` lists each region preset and its
  expected fnv1a. `m7-bake --check` bakes them and compares, which replaces the hand-run
  hash checks of Cefalù's rounds.

## Reproducible and incremental

- **Reproducible**: listed inputs and checksums, a deterministic baker (two full bakes
  compared byte for byte) and the byte-check list.
- **Incremental today**: `m7-bake --region ... --watch` rebakes a place in 11-18 s on each
  save.
- **Incremental later**: the tiled scene format (`docs/scene-tiles.md`, still to be
  written) lets a bake rebuild only the tiles and layers an edit touched. The game reads
  old single-file scenes and tiles alike during the change-over, and `m7-bake` converts an
  old file.

## A round, afterwards

1. Compare a picture with the render; note what is wrong.
2. Is it in the data? Look at the OSM tags around it first (footways, steps, barriers,
   areas), then the lidar.
3. If it is, it is a rule: switch it on for the area, or write it if it is new, so every
   place gets it.
4. If not, add an override with its basis.
5. Save. The watch loop rebakes and the game shows it. The report's change section says
   what moved.
6. Log the round in `docs/building-a-town.md`.

## Backward compatibility

- **Feature files**: new kinds and fields are optional with defaults (`#[serde(default)]`).
  Every existing file, including a branch's map in progress, parses and bakes as before.
  (The reader rejects unknown fields, so an *older* baker refuses a file that uses the new
  kinds, with an error naming the line; nothing breaks silently.)
- **Scene files**: no format change until the tiled format, which comes with its reader
  for old files and a converter.
- **Bytes**: rules are off where a place does not ask for them, and the byte-check list
  guards every preset. The first step, moving `bake/cefalu.rs`'s constants into
  overrides, must leave Cefalù's bytes unchanged.
- **Other branches** (Finale, the motorway, Milianni): nothing to change. Their feature
  files keep working. `docs/building-a-town.md` will gain a short "using rules and
  overrides" section when they exist.

## Steps, each its own commit with its checks

1. The byte-check list and `m7-bake --check` (no change to any output).
2. The report's input checksums, with the OSM extracts and `window.json` added to the
   manifest (report text only).
3. The override kinds `Stair`, `Edge`, `Trees`; `bake/cefalu.rs`'s constants move into
   them; Cefalù's bytes unchanged apart from the report text.
4. The rules, one at a time, each switched on for Cefalù with before and after pictures.
   Castel di Tusa stays off until the owner asks.
5. The per-chunk change report.
6. The tiled format: its design note first, for approval.

## Open questions for the owner

- Should rules be switched on per area (proposed) or per scene?
- Should a `basis` line be required on the existing kinds too, at the cost of editing
  every entry once?
- `refs.txt`: one list per scene in `data/` (proposed), or kept in the feature file as
  comments?
