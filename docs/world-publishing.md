# The world scene: fetching and publishing

Steps 6 and 7 of the world scene's plan (`docs/superpowers/plans/2026-12-19-world-scene.md`;
its design, `docs/superpowers/specs/2026-12-19-world-scene-design.md`, sections 8.7 and
10.4, says what is asked). This document says what was built for them, where it departs
from that design and why, what it was checked with, and what the owner still has to decide.

Status: the game side and the publishing script are built and tested locally. The bucket
is `rattonero-gt` on Cloudflare R2, read by players at `https://bricks.gt.rattonero.com`
(`packaging/world.txt`), and the game reads the scene bricks in its `v12/`. The world store
(`world_store::read_object`) calls `world_fetch::Fetcher::get`.

## 1. In the game: `world_fetch`

One entry point, `world_fetch::Fetcher::get(rel) -> Result<Vec<u8>, String>`: a scene
brick's object, a list, an index, a file of `metadata/`, a list or a listed file of `overrides/`, or a folder's
`LICENCE.txt`, by its name in the
bricks' folder (2.1; the sum in an object's name is 16 hexadecimal digits). A name that is
not one of these is refused before anything is asked of a host: no other folder, no `..`.

### 1.0 One folder per format, every place in it

The scene bricks are at `<base>/v12/` (`m7_scene::bricks::FOLDER`); a later format's would go
beside it in a folder of its own number. A folder or an address naming another version
(`.../v9`) is refused up front with the version this build reads. Every place is in that one
folder, and the game and the globe show them together. The index of `osm/` and that of `open/` (`index.m7i`) name the level-5 cells
that hold bricks, and each cell's list names its bricks: a reader over HTTP, which cannot
list the bucket, reads the indexes first and then the lists, so a new place shows on the globe
with no new build of the game.

### 1.1 Where objects come from

The first that is set:

1. `--baked-url`, then `M7_WORLD`: a folder, a zip of scene bricks (`7m --zip-bricks`), or an
   `http(s)://` address;
2. the scene bricks in `assets/world`, here or beside the program (the packages carry them):
   their `v12/`.

The `base = URL` line of `packaging/world.txt`, compiled into the game, is the bucket (in its
`v12/`). It is read only once the player sets the globe's switch to online: no run asks it on
its own.

An address or a folder given (1.) names the version folder or what holds it
(`world_fetch::version_url`, `version_root`): a bucket's base, or a folder holding `v12/`,
is read in its `v12/`; an address ending in `/v12`, or a folder that holds `osm/` and
`open/` itself, is read as given. Another version is refused with the version this
build reads (`wrong_version`).

**A folder or a zip** is read as it is: it is the bake's, and `7m --check-bricks` checks it.
Nothing is copied.

**Over HTTP** every file is checked where it enters the machine, once:

| File | Checked |
|---|---|
| a brick's object (`.m7z`) | its payload's checksum is the one in its name, and its kind and cell are the ones its name says |
| an index, a list, a file of `metadata/`, a folder's `LICENCE.txt` | whole and readable (of a licence text: it credits somebody); their names carry no sum, and once one is here it is not asked for again in the run (a licence text that did not come is, while the help is open) |
| a part's list `overrides/<part>/files.txt` | every line reads and names a file a part may hold (no `..`, no other folder); asked for once a run and without a second try, as most sets need not have one |
| a file of `overrides/` | its size and its checksum are its list's. The cache's copy is used while they are; else it is downloaded, held to them, and kept or refused. A name the list does not have is asked of no one |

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

`<user data folder>/scenes/world/v12/<rel>`: one folder per format, so a game of
another format keeps its own (it is left as it is, not deleted); the user data folder of `paths.rs` (on macOS
`~/Library/Application Support/7m/`; `M7_HOME` moves it).

- An object named by its checksum is taken from the cache without asking the network.
- The bricks' index and lists (fixed names) are asked for once a run. When one is not had after
  the three tries, the cache's copy is used, a warning is logged and `world_fetch::out_of_date()` says so (the top right
  corner reads "offline: cached copy"), and the lists after it come from the cache at once.
  With no answer and no cached copy, `get` fails.
- The limit below is the folder's own: another version's folder beside `v12/` is neither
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
| source | `--baked-url` / `M7_WORLD` (folder, http, empty) before the list; a bucket's base and a folder holding `v12/` read in their `v12/`, an address ending in `/v12` and a folder holding `osm/` and `open/` as given; another version refused, its cache untouched; a list with no base gives none |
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
its index (`index.m7i`) and its licence under fixed names. The bricks of format v11, for
the versions of the game that read them, stay in a folder of their own beside it. Cache-Control comes from `packaging/world/cache-control.txt` (first
matching pattern; a shell pattern's `*` passes a `/`, so `v*/5/*` reaches `v12/osm/5/`, and
`v*/index.m7i` reaches `v12/open/index.m7i`):

| Keys | Cache-Control |
|---|---|
| `v*/5/*` (lists), `v*/metadata/*`, `v*/overrides/*`, `v*/LICENCE.txt`, `v*/index.m7i` | `public, max-age=300` |
| everything else under `v*/` | `public, max-age=31536000, immutable` |

Content-Type is `application/octet-stream`. Each set's licence is the one the bake wrote
into the folder, from `packaging/world/v12/`; `m7-metadata` writes that of `metadata/`, what we chose for the
game (where a car starts in a place), which a set may be without. So may it be without `overrides/`, what is put over the
bricks, whose licence comes with the folder (`m7-overrides put`).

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
   `metadata/` or `overrides/` that DIR does not have (it would stay online as it is).
3. An object the bucket holds under the same name must have the same size, or the run
   stops before uploading anything; one it holds is not uploaded again. The objects DIR's
   lists name and the bucket does not hold are uploaded one level at a time (11, then 9, of both
   folders), eight at once, and each is read back **through the public address**, as a player would
   read it, compared byte for byte (SHA-256) and with its Cache-Control. A level must be
   whole before the next begins. An object no list names stays behind.
4. Only then, one at a time and in this order, the two licences, the files of
   `metadata/` (its licence, the starts), those of `overrides/` (its licence, then each part's files and after them
   its `files.txt`), the lists (a cell's two together), `osm/index.m7i` and `open/index.m7i`, each when its bytes differ from what the bucket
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
the licences, the lists and the two indexes), the files of `metadata/` and of `overrides/` with them, and a set without one the bucket has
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
`https://bricks.gt.rattonero.com`. The scene bricks are in its `v12/` once published (those of format v11 are in `v11/`); objects of an earlier
bake stay (nothing is deleted). The public address answers 404 for keys not there.

Read through the public address on 20 December 2026 (`curl -sI`, twice each): every answer
said `cf-cache-status: DYNAMIC`, so Cloudflare's edge does not keep these objects today and
every read comes from the bucket. The game itself asks for the index once a run and does not
go by its Cache-Control; a browser (the web build) would. To check still:
`Access-Control-Allow-Origin: *` on a request from another origin, and anonymous listing
refused.

### 2.5 The files of a set, `v12/`

| Path | What |
|---|---|
| `osm/11/<token>.<sum>.map.m7z` | what the map says in a brick (about 4.5 km) |
| `osm/9/<token>.<sum>.mapfar.m7z` | the same for the view far off, of a level-9 cell |
| `open/11/<token>.<sum>.ground.m7z`, `....platforms.m7z` | the brick's ground as measured and what stands on it; the level platforms of the rule file |
| `open/11/...far.m7z`, `open/9/...far.m7z` | the ground at 16 m, and round about from the coarse model |
| `osm/5/<token>.list`, `open/5/<token>.list` | the lists of a level-5 cell: one row per object under it (cell number, kind, checksum), sorted by cell number |
| `osm/index.m7i`, `open/index.m7i` | the level-5 cells that have a list |
| `osm/LICENCE.txt`, `open/LICENCE.txt` | each folder's credits (`packaging/world/v12/`); a test holds them to `SCENE-LICENCE.md`'s list; the game shows them on the help card (`about.rs`) |
| `metadata/starts/<token>.json`, `metadata/grounds/<token>.json`, `metadata/LICENCE.txt` | what we chose for the game: where a car starts in a place, where the lot stands |
| `overrides/LICENCE.txt`, `overrides/{osm,open,ours}/files.txt` and the files they name | what the game puts over the bricks when it draws them (`m7_scene::overrides`): models, what stands where in a place, which trees grow where, and the ground's colours by area. It asks for the models of trees, the places' files and the rules for trees when a set is opened, and for a landmark's model or a list of trees when a brick near it is joined |

Every object (`m7_cells::object::Object`) is deflated and named by its payload's
checksum, so an unchanged brick keeps its name. `7m --check-bricks DIR` reads the indexes,
the lists, every object they name under its own checksum, `metadata/`, `overrides/` and the
licences, and refuses a file that the format does not have, by name.

## 3. What it costs

Cloudflare's R2 price list (Standard storage), read on 20 December 2026:

| | Price | Free each month |
|---|---|---|
| Storage | $0.0185 per GB a month ($0.015 for subscriptions begun before 2027, until 15 March 2027) | 10 GB |
| Writes and listings (class A) | $4.50 per million | 1 million |
| Reads (class B) | $0.36 per million | 10 million |
| Egress | free | |

For the coast, the Busa and the lot (51 MB in 461 files, counted in a set of format v12 of 28 December 2026), with the
138 MB in 1,369 files of format v11 beside them:

- **Storage**: inside the free 10 GB.
- **Publishing**: a full publication is about 460 writes and a few listings, and the
  same number of reads back; well inside the free requests.
- **Players**: no egress charge. A player who drives everywhere
  reads each file once (about 460 reads), after which the cache serves it; the free
  10 million reads a month are about 21,000 such players.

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
  the folder's bricks by their index and lists (`world_bricks::area`).
- `--baked-url` and `M7_WORLD` mean the same everywhere (1.1): a folder or an http(s)
  address, read in its version folder, or a zip of scene bricks. The user data folder's world is the cache,
  `scenes/world/v12/`.
- A world in the game is one area of the folder, on that area's own frame
  (`world_store::World::open(folder, area)`): its bricks, the ground round its start.
  `--scene world` opens the index's first (Sicily before the Busa). A jump from the globe to
  a place of another area (`globe_jump::area_for`: the region whose bricks hold the place's
  level-11 cell, however far from its frame's origin) opens that area as a scene
  switch does: its frame, its ground and obstacles; the globe lists every area's bricks,
  places and pictures.
- Bricks of one level-5 cell share one frame and are one region. The lot's platform is a region of its own, in cell 477c.
  Heights are above the geoid in every
  frame (the earth's curve is not baked), so the deck is level there. The sea is each level-9 header's
  own. The "out at sea"
  refusal reads the sea of the far cell at the point; only the sea surface round the car
  uses a reach: it is drawn at the highest sea of the far cells within its 60 km
  (`World::sea_within`). A region whose far cells lie in more than one level-5 cell has a directory for each
  (`Bricks::directories`, the start's cell first).
- The globe reads the world through the same source, in the background
  (`globe_world::list`): a folder's or a zip's tiles are on this disk; an address's are
  fetched, or read from the cache, when they are driven to.

Open:
- An offline start with nothing cached waits out the tries of the index
  (10 s to connect, three tries) before it says no.
- The store has two reading threads: of a download, the tiles round a place come two at a
  time.
- Not run: the full check round, the web build in a browser, a reviewer.
