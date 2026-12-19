# World scene: plan

**Goal.** A new scene, `world`, that is not in the game's packages: it lives in a public
object storage bucket (Scaleway) as S2 tiles, and the game downloads what is round the
car, keeps it in a cache on disk, and drops it from memory behind the car. Everything is
done at bake time, so that old computers can play: the game builds no triangles. The aim
is a world map; the first content is the Busa area, with the roads of the `busa` scene.

**Specification.** `docs/superpowers/specs/2026-12-19-world-scene-design.md` has the
detail: the S2 arithmetic, the frame, the file formats, the cutting rules, the game's
parts, the measured sizes, the tests. Where the two differ, the specification is the
later one.

**Status.** Plan only. Nothing is implemented. Figures marked *(measured)* or
*(computed)* were obtained on 19 December 2026 on an Apple M5 Max; no figure here comes
from an old computer.

## The rules

1. **Everything is done at bake time.** A picture object holds finished triangles; a
   felt object holds the finished ground and roads. The game inflates, hands triangles
   to the graphics card, and looks heights up.
2. **The area is built whole, then cut.** Physics and picture are made for the whole
   area as the game makes them for one scene today, and only then sorted into cells, so
   nothing has to match across a cut.
3. **S2 says where, not what.** Cell, name, parent and children follow from S2
   (s2geometry.io). A cell's content is final geometry in metres, in a frame the object
   states.

## The owner's decisions so far

| | Decision |
|---|---|
| Tiling | S2 cells, from the start (UTM squares and H3 hexagons were weighed) |
| Index | none: objects are named by their cell's S2 token; a parent lists its children |
| When work is done | all at bake time; old computers must be able to play |
| Far view | low-resolution objects, separate from the full ones |
| Bucket | public read, Scaleway; created and filled by the agent with credentials the owner gives |
| Download | native `ureq` with rustls (new dependency, agreed); web `fetch` |
| Cache | in the user data folder; the packages carry nothing of the world |
| The scene | `--scene world`, beside `busa`, with `busa`'s roads and start |

## The objects

| S2 level | At the Busa *(computed)* | Object | Holds |
|---|---|---|---|
| 15 | 267 x 230 m | chunk, `low` and `full` | every finished triangle in the cell |
| 13 | 1,067 x 918 m | tile (felt) | ground, roads, obstacles for the physics; its chunks' names |
| 11 | 4.3 x 3.7 km | mid | ground at 64 m, lakes, landmarks, for 900 m to 5 km; its tiles' names |
| 9 | 17.1 x 14.7 km | far | ground at 256 m, lakes, for 5 to 32 km; places; its mids' names |
| 5 | 272 x 230 km | directory | its fars' names; the only object with a fixed name |

The Busa: 104 tiles, 1,413 chunks, 12 mids, one far, one directory. Tiles there are
turned 15° from north with corners of 83° and 97°. The nearest cube-face edge is 156 km
south of Riva.

## What baking costs *(measured, plain encoding)*

| | `low` | full | Today |
|---|---|---|---|
| Triangles in the Busa's chunks | 19.9 million | 87.2 million | none stored |
| All chunks, deflated | 225 MB | 904 MB | 50 MB, the whole scene |
| To start | 7 MB | 27 MB | 50 MB |
| While driving at 100 km/h, not yet cached | 130 kB/s | 530 kB/s | nothing |

What it saves: building a chunk takes 25 ms at the median and up to 470 ms on one core of
this machine, more on an old one; and the far field's rebuilds.

## Steps

Each step ends with the project's checks (build without warnings, tests, `7m --selftest`
with the same lines for every existing car and scene, the web build compiling).

1. **S2 and the frame** (`m7-scene`): cells, tokens, the true-metre frame, the
   conversion with plain arithmetic. Tested against Google's library's values. No game
   change.
2. **The area**: the baker works in the new frame on `data/busa` (nothing downloaded).
   Reported beside `busa`: roads, heights, counts.
3. **The felt cut**: format version 9 (version 8 plus tagged extensions; shipped scenes
   unchanged), tiles cut from the area. Test: a tile equals the whole area, bit for bit.
4. **The picture bake**: `7m --bake-world` builds the area's picture at `low` and full
   with the game's own code, cuts it into chunks, makes the mid and far objects. Test:
   every triangle is in exactly one chunk, the ground covers each cell exactly.
   Reported: sizes with three encodings.
5. **The game from a folder**: world terrain, the stores, showing, the hold, the audit
   of what assumes one scene. Tests: a recorded drive equals the whole area's; no mesh
   is built during it. Reported on this machine and on the yardstick machine: read
   times, frame rate beside `busa`, memory; pictures.
6. **Fetching and the cache**, native and web, tested against a local server.
7. **The bucket and the upload**, each with the owner's word; cost stated first.
8. **Docs, pictures, review.**

Steps 1 to 4 change no shipped behaviour and can be read and merged one at a time.

## Not in this plan

More areas and the seam between them; fetching an area ahead of time; cube-face edges;
drives beyond about 16 km from the start; baking the packaged scenes' pictures the same
way; more far-view levels; removing old objects from the bucket.

## Risks

- **Size and bandwidth**: the figures above. If no encoding brings full geometry down
  enough, full may have to stay for fast lines.
- **The picture's code run offline** over a whole area instead of per chunk in the game.
- **Coarse ground under the car** when a chunk arrives late.
- **A change of look means a new bake and upload**, where today it means a new game.
- **One route assumed** in 57 places *(counted)*; some features will be off at first.
- **Nothing was measured on an old computer.**
