# The world scene: fetching and publishing

Steps 6 and 7 of the world scene's plan (`docs/superpowers/plans/2026-12-19-world-scene.md`;
its design, `docs/superpowers/specs/2026-12-19-world-scene-design.md`, sections 8.7 and
10.4, says what is asked). This document says what was built for them, where it departs
from that design and why, what it was checked with, and what the owner still has to decide.

Status: the game side and the publishing script are built and tested locally. The bucket
is `rattonero-gt` on Cloudflare R2, read by players at `https://bricks.gt.rattonero.com`
(`packaging/world.txt`), and the game reads the scene bricks in its `v11/`. The world store
(`world_store::read_object`) calls `world_fetch::Fetcher::get`.

## 1. In the game: `world_fetch`

One entry point, `world_fetch::Fetcher::get(rel) -> Result<Vec<u8>, String>`: a scene
brick's object, a list, the places, a picture from above or the index, by its name in the
bricks' folder (2.6; the sum in an object's name is 16 hexadecimal digits). A name that is
not one of these is refused before anything is asked of a host: no other folder, no `..`.

### 1.0 One folder per format, every place in it

The scene bricks are at `<base>/v11/` (`m7_scene::bricks::FOLDER`); a later format's would go
beside it in a folder of its own number. A folder or an address naming another version
(`.../v9`) is refused up front with the version this build reads. Every place is in that one
folder, and the game and the globe show them together. `index.m7i` names the level-5 cells
that hold bricks, and each cell's list names its bricks: a reader over HTTP, which cannot
list the bucket, reads the index first and then the lists, so a new place shows on the globe
with no new build of the game.

### 1.1 Where objects come from

The first that is set:

1. `--baked-url`, then `M7_WORLD`: a folder, a zip of scene bricks (`7m --zip-bricks`), or an
   `http(s)://` address;
2. the scene bricks in `assets/world`, here or beside the program (the packages carry them):
   their `v11/`.

The `base = URL` line of `packaging/world.txt`, compiled into the game, is the bucket (in its
`v11/`). It is read only once the player sets the globe's switch to online: no run asks it on
its own.

An address or a folder given (1.) names the version folder or what holds it
(`world_fetch::version_url`, `version_root`): a bucket's base, or a folder holding `v11/`,
is read in its `v11/`; an address ending in `/v11`, or a folder that holds the bricks'
`index.m7i` itself, is read as given. Another version is refused with the version this
build reads (`wrong_version`).

**A folder or a zip** is read as it is: it is the bake's, and `7m --check-bricks` checks it.
Nothing is copied.

**Over HTTP** every file is checked where it enters the machine, once:

| File | Checked |
|---|---|
| a brick's object (`.m7z`) | its payload's checksum is the one in its name, and its kind and cell are the ones its name says |
| picture from above (`.top.m7p`) | its last 8 bytes, the FNV-1a 64 of the rest, equal the sum in its name; its cell is its name's |
| the index, a list, the places, a list of pictures | whole and readable; their names carry no sum, and they are asked for once a run |

`world_fetch::ready()` says whether this run has a world of its own to open: a folder with its
index, a zip that opens, or an address given to the run. The scene key offers the world then,
or once a world has been opened; else it says why there is none.

### 1.2 Downloads

Native builds use `ureq` 3 with rustls and the Mozilla root certificates compiled in
(`webpki-roots`), the same on every system. The crypto provider is ureq's default,
aws-lc-rs: rustls deprecated its ring provider in 0.23.48. *aws-lc-sys builds a C library;
it built here on macOS; the Linux container, the MinGW cross-build, Windows and iOS have not
been tried with it.*

- 10 s to connect, 30 s for the whole object; objects over 64 MB are refused (the largest
  brick of December 2026 is 9.7 MB).
- Three tries, 1 and 2 s apart, for anything that may pass on a second try: no connection,
  a cut transfer, a 408, 429 or 5xx answer, bytes that fail their check. Any other answer
  (404: a listed object that is not there; 403) fails at once. A failed object is tried
  again when it is next asked for.
- At most four downloads at once (`DOWNLOADS`), whichever threads ask: the design's four
  download threads, kept as a limit because the store's own threads do the asking.
- A downloaded object is written beside its place as `<name>.<pid>-<n>.part` and renamed
  into place, so a file in the cache is always whole and checked; two threads fetching the
  same object each write their own part and the second rename puts the same bytes.

### 1.3 The cache

`<user data folder>/scenes/world/v11/<rel>`: one folder per format, so a game of
another format keeps its own (it is left as it is, not deleted); the user data folder of `paths.rs` (on macOS
`~/Library/Application Support/7m/`; `M7_HOME` moves it).

- An object named by its checksum is taken from the cache without asking the network.
- The bricks' index and lists (fixed names) are asked for once a run. When one is not had after
  the three tries, the cache's copy is used, a warning is logged and `world_fetch::out_of_date()` says so (the top right
  corner reads "offline: cached copy"), and the lists after it come from the cache at once.
  With no answer and no cached copy, `get` fails.
- The limit below is the folder's own: another version's folder beside `v11/` is neither
  counted nor trimmed.
- The cache is kept under `CACHE_LIMIT` (4 GB, the owner's choice): after each
  object is stored, if the cache is over the limit, the files used longest ago are deleted
  until it is at 95 % of it. A file's modification time is set when it is used. Never
  deleted: an object used in this run (asked for, from the network or the cache), which is
  this layer's reading of "never one in use": it does not know what the store still holds.
  When everything left was used in this run, the next trim waits until the cache has grown
  by another 5 % of the limit, so a long drive past the limit does not rescan the cache for
  every object.
- `.part` files an hour old, left by a run that stopped, are deleted when the cache is
  counted.

### 1.4 The web build

The browser build runs the same code: it finds no folder of bricks, so the world, G and the
globe say what they say on any machine without one. Two things are its own: work beside the
game runs in its turn, a browser having no threads (`aside`), and the request itself
(`world_fetch::net`), which is *not written yet* and says so when online is chosen. A
browser's request answers in a later frame, and the readers here wait for theirs: that is
what the world in the browser still needs.

### 1.5 Tests

`cargo test --release -p m7-app world_fetch`, against a small HTTP server inside the tests
(it can cut a transfer, answer 403/404, count requests and connections, and be switched
off):

| Test | Passes when |
|---|---|
| scene bricks from a zip, from an address | every kind of file comes as it was written; a damaged object, another object's bytes, a name of no brick are refused; a copy damaged in the cache is fetched again |
| source | `--baked-url` / `M7_WORLD` (folder, http, empty) before the list; a bucket's base and a folder holding `v11/` read in their `v11/`, an address ending in `/v11` and a folder holding the index as given; another version refused, its cache untouched; a list with no base gives none |
| clean start | downloaded, checked, cached, no `.part` left; asked again (this run and the next), the network is not asked |
| server off | cached objects and the index come from the cache, the world is said to be out of date; an uncached object fails; with no cache nothing is written |
| cut transfer | tried again and passes; always cut: three tries, nothing cached, tried again when asked again |
| another object's bytes | refused, not cached |
| missing | a 404 or 403 fails after one request; a name that is not an object's is not asked for |
| index and lists | asked once a run; a cut index is tried again; with the server off the cache's are used, and the lists after the index do not wait out their tries |
| cache limit | the oldest unused objects go; one used in this run is spared although it is the oldest |
| concurrent trims | 400 objects stored by 16 threads into a cache of 1 byte: none of them is deleted |
| four at once | 12 threads asking: at most four connections open |
| folder | read as it is, nothing copied, only objects' names |

The concurrent-trim test came from the run below: a trim in one thread deleted an object
another thread had just renamed into place but not yet marked as used. Objects are now marked
before they are renamed into place.

`M7_WORLD_BAKED=OUT_DIR cargo test --release -p m7-app world_fetch::tests::a_baked_world --
--ignored --nocapture` fetches every object of a baked folder from a local server into an
empty cache (cache limit 1 GiB, so trimming runs), compares every byte, then reads them all
again with the server off.

## 2. In the bucket

### 2.1 Layout and headers

The script publishes format v12: `v12/osm/` and `v12/open/`, each whole in itself, with its
objects under their level (`11/`, `9/`), named by their checksums, its lists (`5/<token>.list`),
its index (`index.m7i`) and its licence under fixed names. What is online today is format v11 (2.6),
in a folder of its own beside it. Cache-Control comes from `packaging/world/cache-control.txt` (first
matching pattern; a shell pattern's `*` passes a `/`, so `v*/5/*` reaches `v12/osm/5/`, and
`v*/index.m7i` reaches `v12/open/index.m7i`):

| Keys | Cache-Control |
|---|---|
| `v*/5/*` (lists), `v*/metadata/*`, `v*/LICENCE.txt`, `v*/index.m7i` | `public, max-age=300` |
| everything else under `v*/` | `public, max-age=31536000, immutable` |

Content-Type is `application/octet-stream`. Each set's licence is the one the bake wrote
into the folder, from `packaging/world/v12/`; `m7-metadata` writes that of `metadata/`, what we chose for the
game (where a car starts in a place), which a set may be without.

### 2.2 Publishing: `scripts/publish-world.sh`

```
scripts/publish-world.sh [--dry-run [--public]] [--no-check] DIR
```

DIR holds `osm/` and `open/`, or holds them in its `v12/`, and is the whole set to be online. A folder
of the older format is refused by name.

1. The folder is checked (`7m --check-bricks DIR`; `--no-check` skips it).
2. The bucket's keys under `v12/` are listed (paged), and no others: `v11/` beside it is neither
   read nor changed. The two indexes and their lists are fetched **through the S3 endpoint**, not
   the public address (whose copies may be five minutes old). One that is not whole stops the run
   before any upload; so does a cell the bucket's lists hold and DIR's do not, and a file of
   `metadata/` that DIR does not have (it would stay online as it is).
3. An object the bucket holds under the same name must have the same size, or the run
   stops before uploading anything; one it holds is not uploaded again. The objects DIR's
   lists name and the bucket does not hold are uploaded one level at a time (11, then 9, of both
   folders), eight at once, and each is read back **through the public address**, as a player would
   read it, compared byte for byte (SHA-256) and with its Cache-Control. A level must be
   whole before the next begins. An object no list names stays behind.
4. Only then, one at a time and in this order, the two licences, the files of
   `metadata/` (its licence, the starts), the lists (a cell's two together), `osm/index.m7i` and `open/index.m7i`, each when its bytes differ from what the bucket
   holds (the listing's ETag is the MD5 of a single upload) or when the bucket's copy has another
   Cache-Control (its headers asked of the S3 endpoint, `HEAD`), each read back **through
   the S3 endpoint**: their names are fixed, so the public address may serve an older copy
   for a while, and Cloudflare's cache takes no notice of a request's
   `Cache-Control: no-cache`.
5. Nothing is deleted. Objects no longer listed stay (removing them is a later tool).

A list goes up only after every object it names. A first set is there for a player when its last file
is: the game reads the two folders only when both indexes are there, and takes the regions from
`open/`'s. Over a set that is online already the lists change one after the other, so a game that starts
in those seconds may read a cell's new map with its old ground.

`--dry-run` lists the bucket and prints what would go up; nothing is written to the bucket.
With `--public` it asks the public address about each file instead of the S3 endpoint and
needs no credentials.

One publisher at a time.

**Tools**: objects go up with `curl --aws-sigv4` (curl 7.75 or later) against R2's S3
endpoint (signing region `auto`), so nothing else is installed.

**Credentials**: an R2 API token's S3 key (access key ID and secret), with write access to
the bucket. The script takes `R2_ACCESS_KEY_ID` and `R2_SECRET_ACCESS_KEY` (or, where those
are absent, `S3_ACCESS_KEY_ID` and `S3_SECRET_ACCESS_KEY`) from the environment, or else from a file on the uploading machine (`M7_WORLD_KEYS`, default
`~/dev/7m/.r2-upload.env`, lines `NAME=value`, mode 600, never in git), which it reads as
text and never runs. It passes the key to curl on its standard input, never on a command
line, and never prints it. It warns when the file can be read by others.

**Public access and CORS** are set on the bucket in Cloudflare's dashboard, not by the
script: the public address above (a custom domain on the bucket), and CORS rules allowing
`GET` and `HEAD` from any origin with `ETag` and `Content-Length` exposed (for the web
build). Listing stays private: R2's public address serves objects by key only.

### 2.3 Tests

`tools/test-publish-world.sh` runs the script against `tools/s3-stand-in.py`, a local
stand-in for the part of the S3 API it uses (standard-library Python). The stand-in checks
every request's SigV4 signature and the payload hash of every upload, pages its listings
five keys at a time (or as many as a test asks), and quotes ETags as `&#34;`, as some S3
services do; the listing's fields in R2's order, Size before ETag, which
the script reads in any order. Checked, on made-up bricks: the order (each level whole, then
the licences, the lists and the two indexes), the files of `metadata/` with them, and a set without one the bucket has
refused, every key under `v12/` and nothing beside it asked for, Cache-Control by
key, the licence's bytes, the fixed names read back through the endpoint and the objects
through the public address, a fixed name held with the right bytes but another Cache-Control
uploaded again alone, nothing uploaded twice (three pages listed), a new brick and the
changed list uploaded with the brick first, a damaged read-back stopping the run before the
lists, a held object of another size stopping it before any upload, `--dry-run` writing
nothing, a wrong secret refused at the listing and not printed, a bucket of 2,500 keys listed
in pages of 1,000 within 30 s, no storage class asked for, and the keys read from a keys file
when the environment has none (the file not run, the secret not printed, a warning when
others can read it; the keys under the names `S3_ACCESS_KEY_ID` and `S3_SECRET_ACCESS_KEY`
too, in the file or the environment; no file, or half the keys, refused); a damaged list in
the bucket stops the run before any upload; only what the lists name goes up; the dry run
through the public address needs no keys and writes nothing; a set without a brick the
bucket holds, or with a listed object missing, is refused before any upload. The last line
is `PUBLISH TEST PASSED`. It needs the built `7m` for the check (`M7_BIN`, default
`target/release/7m`).

The ETag and paging checks came from the first publication to an earlier bucket: it quoted
ETags as `&#34;`, which the script did not strip, so the fixed names would
have gone up again on every run; and splitting a page of 1,000 keys with bash's own
replacement took minutes (the stand-in's pages of five hid it).

### 2.4 The bucket

`rattonero-gt` on Cloudflare R2, endpoint
`https://7ad8be97d9e8197aa41097f9dfe2f775.r2.cloudflarestorage.com`, public address
`https://bricks.gt.rattonero.com`. The scene bricks are in its `v11/`; objects of an earlier
bake stay (nothing is deleted). The public address answers 404 for keys not there.

Read through the public address on 20 December 2026 (`curl -sI`, twice each): every answer
said `cf-cache-status: DYNAMIC`, so Cloudflare's edge does not keep these objects today and
every read comes from the bucket. The game itself asks for the index once a run and does not
go by its Cache-Control; a browser (the web build) would. To check still:
`Access-Control-Allow-Origin: *` on a request from another origin, and anonymous listing
refused.

### 2.6 Scene bricks, `v11/`

The scene bricks (design note `docs/superpowers/specs/2026-12-20-scene-bricks-v11.md`) are in
`v11/`, in two sets of files, one per
licence, each with its `LICENCE.txt`:

| Path | What |
|---|---|
| `v11/osm/11/<token>.<sum>.brick.m7z` | a scene brick (about 4.5 km): its cut of the scene, 32 m beyond its cell (roads, structures, buildings, trees, props, parked vehicles, land cover; no heights), the carving of its 2 m ground, the parked vehicles as drawn, the look of its pictures |
| `v11/open/11/<token>.<sum>.heights.m7z` | the brick's 2 m ground as measured |
| `v11/osm/11/...coarse.m7z`, `v11/open/11/...coarseheights.m7z` | round a level-11 cell: the far field's carving, its land cover and the water cells; the far field as measured |
| `v11/osm/9/...coarse.m7z`, `v11/open/9/...coarseheights.m7z` | round a level-9 cell: the panorama's carving and the scene's header (frame, credits, start, sea level, waters, places); the panorama as measured |
| `v11/osm/5/<token>.list` | the brick list of a level-5 cell: one row per object under it (cell number, kind, checksum), sorted by cell number |
| `v11/osm/5/<token>.places` | the places of a level-5 cell (JSON, `m7_scene::places`), written with the bricks; asked for once as the bricks are opened, and an address that answers 404 has none: the places of the headers |
| `v11/osm/<9\|11\|13>/<token>.<sum>.top.m7p` | the globe's pictures from above: of each felt tile, each brick and each level-9 cell; a JPEG, or without loss (2.7) |
| `v11/osm/5/<token>.top.m7l` | which pictures there are in a level-5 cell, and how they were made; asked for once, and an address that answers 404 has none: its bricks are shown plain on the globe |
| `v11/index.m7i` | the level-5 cells that have a list |
| `v11/osm/LICENCE.txt`, `v11/open/LICENCE.txt` | each set's credits (`packaging/world/v11/`): every source whose content is in the set, so the elevation data in both; a test holds them to `SCENE-LICENCE.md`'s list |

Every object (`m7_scene::bricks::Object`) is deflated and named by its payload's
checksum, so an unchanged brick keeps its name.

The script that published them is that of commit 45e21439; today's publishes format v12 (2.2). `7m --check-bricks DIR` reads the index,
the lists, every object they name under its own checksum, the places, the pictures and the
licences, and refuses a file that format v11 does not have, by name: each format's files lie
in a folder of their own. That does not look at what the bricks show:
before a set goes up, `M7_WORLD=DIR cargo test --release -p m7-scene --test buildings` holds it to
the recorded number of buildings of every brick.

The game reads `v11/` from the bucket, or from what `M7_WORLD` or `--baked-url`
gives (1.1); downloads go into the cache's `v11/` (each object checked against the checksum in
its name and kept; the index and the lists asked once a run, the cache's copies used when
the address does not answer).

### 2.7 The globe's pictures of scene bricks

A tile's picture comes from its brick and the coarse cells round it (`Bricks::draw_from_above`):
the brick's own pieces, the middle view's coarse ground where the brick has no 2 m ground,
the lakes and the sea, and the lot's deck, which the game draws and no brick stores. A
brick's picture is its sixteen tiles' made smaller; a level-9 cell's is put together from up
to sixteen bricks. The list keeps the checksum of the
brick list it was made for: `--check-bricks` names pictures of other bricks. The bricks do not
need them: a folder without pictures passes the check, and
they can be uploaded later when the bucket has none of its cells yet.

The list keeps how they were written (`topview::Made`), and each
picture's file says how to read it, so the game needs no setting.

| How | Pictures of the coast, the Busa, Etna and the lot (124 MB of bricks) |
|---|---|
| `lossless` | 169.9 MB |
| `lossless,256` | 48.5 MB |
| `jpeg:75,512` (default) | 17.4 MB |
| `jpeg:75,256` | 5.0 MB |

Measured on 25 December 2026, drawn in 50 s on an M5 Max; with the lot's deck and the far
ground's colours of the same day the default makes 17.9 MB. From 6 km up a 256-pixel side is
plainly softer; JPEG 75 is not told apart from `lossless` from 6 and from 40 km. So the
default, JPEG 75 at full resolution, is the setting the scene's pictures are made with.

## 3. What it costs

Cloudflare's R2 price list (Standard storage), read on 20 December 2026:

| | Price | Free each month |
|---|---|---|
| Storage | $0.0185 per GB a month ($0.015 for subscriptions begun before 2027, until 15 March 2027) | 10 GB |
| Writes and listings (class A) | $4.50 per million | 1 million |
| Reads (class B) | $0.36 per million | 10 million |
| Egress | free | |

For the coast, the Busa, Etna and the lot with their pictures (138 MB in 1,369 files, counted
in the folder `assets/world/v11` of 25 December 2026):

- **Storage**: inside the free 10 GB.
- **Publishing**: a full publication is about 1,400 writes and a few listings, and the
  same number of reads back; well inside the free requests.
- **Players**: no egress charge. A player who drives everywhere and looks at every picture
  reads each file once (about 1,400 reads), after which the cache serves it; the free
  10 million reads a month are about 7,000 such players.

So: nothing a month while the world stays under 10 GB and the reads under 10 million.

## 4. Decided and open

Decided: uploads with curl, the bucket `rattonero-gt` on Cloudflare R2 read at
`https://bricks.gt.rattonero.com` (`packaging/world.txt`), the keys in a file on the
uploading machine, and a cache limit of 4 GB (1.3: how much of a player's disk the game may
fill with world objects before it deletes the oldest).

## 5. The game and the bucket

Built (20 December 2026, on `feat/world-scene-viewer`, which holds this branch).

- `world_store::read_object(root, rel)` fetches (`Fetcher::get`) when `root` is a
  download's cache, and reads a baked folder as it is otherwise. `World::open` opens
  the folder's bricks by their index and lists (`world_bricks::of`).
- `--baked-url` and `M7_WORLD` mean the same everywhere (1.1): a folder or an http(s)
  address, read in its version folder, or a zip of scene bricks. The user data folder's world is the cache,
  `scenes/world/v11/`.
- A world in the game is one area of the folder, on that area's own frame
  (`world_store::World::open(folder, area)`): its bricks, the ground round its start.
  `--scene world` opens the index's first (Sicily before the Busa). A jump from the globe to
  a place of another area (`globe_jump::area_for`: the region whose bricks hold the place's
  level-11 cell, however far from its frame's origin) opens that area as a scene
  switch does: its frame, its ground and obstacles; the globe lists every area's bricks,
  places and pictures.
- Bricks of one level-5 cell share one frame: in the packs in use, bricks added to a folder that
  held some in that cell took the frame the folder had there and joined its region. The lot's
  platform stands that way. In the coast-and-Busa pack, whose Busa region holds bricks
  in the lot's cell 477c in cell 4784's frame, it is one more brick of the Busa's region,
  in that frame: the region keeps its name, the lot is one of its places (G stops there),
  and the deck lies 311 km from that frame's origin. Heights are above the geoid in every
  frame (the earth's curve is not baked), so the deck is as level there and its ground the
  same to the bit (`lot_brick_in_a_joined_frame_is_the_same_deck`). Its sea is its own
  header's: each level-9 header keeps the sea level its bake gave it. The "out at sea"
  refusal reads the sea of the far cell at the point; only the sea surface round the car
  uses a reach: it is drawn at the highest sea of the far cells within its 60 km
  (`World::sea_within`). So the Busa stays without a sea (`lot_brick_keeps_its_sea_to_itself`).
  A region whose far cells lie in more than one level-5 cell has a directory for each
  (`Bricks::directories`, the start's cell first), so `World` lists and reads its ground
  in all of them: the deck's in 477c as the Busa's in 4784.
- The globe reads the world through the same source, in the background
  (`globe_world::list`): a folder's or a zip's tiles are on this disk; an address's are
  fetched, or read from the cache, when they are driven to.

**The pictures from above** (2.7) went up with their levels.

Open:
- An offline start with nothing cached waits out the tries of the index
  (10 s to connect, three tries) before it says no.
- The store has two reading threads: of a download, the tiles round a place come two at a
  time.
- Not run: the full check round, the web build in a browser, a reviewer.
