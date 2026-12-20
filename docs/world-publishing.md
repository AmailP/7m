# The world scene: fetching and publishing

Steps 6 and 7 of the world scene's plan (`docs/superpowers/plans/2026-12-19-world-scene.md`;
its design, `docs/superpowers/specs/2026-12-19-world-scene-design.md`, sections 8.7 and
10.4, says what is asked). This document says what was built for them, where it departs
from that design and why, what it was checked with, and what the owner still has to decide.

Status: the game side and the publishing script are built and tested locally. On Scaleway
(20 December 2026, with `scw`): the project `7m` in the organization `vivid-tucan`, the
publisher's application and key, and the bucket `7m-world` in Paris with its policy and
CORS rules, read back and checked (section 2.4). Nothing has been uploaded, and the game
does not read through this yet: the world
store (`world_store::read_object`, on `feat/world-scene`) calls `world_fetch::get` once the
two branches meet (one line, by whichever merges second).

Figures marked *(measured)* were taken on 19-20 December 2026 on an Apple M5 Max, with the
Busa baked from commit `7a94968` (3,121 objects, 1,592 MB). Since `15a1d52` on
`feat/world-scene` (meshfile version 2: the ground, trees, shrubs and masonry stored as
records) the Busa is 610 MB; section 3's cost is from that figure, reported by that
branch. Objects baked before it are version 1, which the game refuses: the first upload is
a new bake.

## 1. In the game: `world_fetch`

One entry point, `world_fetch::get(rel) -> Result<Vec<u8>, String>`: an object's bytes by
its name under `f1/` (`5/<token>.m7t`, `9/<token>.<sum>.far.m7m`, `11/...mid.m7m`,
`13/<token>.<sum>.m7t`, `15/...low.m7m` and `.full.m7m`; the pictures from above,
`9|11|13/<token>.<sum>.top.m7p`, and a directory's list of them, `5/<token>.top.m7l`; the
sum is 16 hexadecimal digits).
A name that is not one of these is refused before anything is read: no other folder, no
`..`.

### 1.1 Where objects come from

The first that is set:

1. `M7_WORLD`: a folder holding `f1/`, or an `http(s)://` base holding `f1/`;
2. a baked world in `assets/world`, here or beside the program (a developer's: the
   packages carry none);
3. the `base = URL` line of `packaging/world.txt`, compiled into the game: the bucket.

**A folder** is read as it is: it is the bake's, and the bake checked it (`7m --bake-world`
ends with `--check-world`). Nothing is copied. *Departs from a first reading of the design,
which checks every object: checking a felt tile means inflating it, up to 28 ms for the
largest (measured), and the store inflates it again to read it. Done on every read from a
folder, that would double the cost step 5 is measuring against its 50 ms budget.*

**Over HTTP** every object is checked where it enters the machine, once:

| Object | Checked |
|---|---|
| picture (`.m7m`) | its last 8 bytes are the FNV-1a 64 of the rest, and equal the sum in its name |
| felt tile (`.m7t`) | inflated (`world::object_scene_file`), the scene file's trailer is the FNV-1a 64 of the rest and equals the sum in its name |
| directory (`5/...m7t`) | inflated, its scene file whole; its name carries no sum |
| picture from above (`.top.m7p`) | as a picture object: its last 8 bytes, equal to the sum in its name |
| list of pictures (`5/...top.m7l`) | whole (its last 8 bytes); its name carries no sum, and it is asked for as a directory is |

Checking the whole Busa *(measured, the largest of each kind)*: a directory 0.1 ms, a far
object 0.3 ms, a mid 0.7 ms, a chunk 3.7 ms, a felt tile 27.8 ms.

### 1.1a Finding the directories, and an object's end

A bucket does not list (2.4), and nothing is an index. `world_fetch::directories` finds
the directories by name: from the places the game knows to be in the world (`seeds`: the
world areas' own points, `m7_scene::bake::spec::WORLD`), each one's level-5 cell is asked
for, then the neighbours of every directory found, until none is new. A neighbour that is
not there answers 404 (checked on the bucket); any other failure of a neighbour is logged
and taken as none. Without the network (the first directory came from the cache), the
directories in the cache are used, as found before. From a folder: those in it.
*The Busa: its two directories and their nine other neighbours, 11 requests a run.*
*Limits: a directory across a cube face's edge is not a neighbour here (`Cell::neighbours`
gives none there; the Busa's is on such an edge, 156 km from the nearest ground it has);
an area that nothing the game knows leads to is not found. A list of the directories that
exist, one small object, would lift both; not made.*

`world_fetch::tail(rel, n)` gives an object's last bytes: of its file when it is at hand,
else by a range request (`Range: bytes=-n`, 206; checked on the bucket), unchecked and not
cached. The globe reads a far or mid object's list of children so (140 bytes of each).

`world_fetch::ready()` says whether the world can be opened without waiting for the
network (a folder, or the first directory in the cache): the scene key offers the world
only then. `--scene world` and the globe open it regardless.

### 1.2 Downloads

Native builds use `ureq` 3 with rustls and the Mozilla root certificates compiled in
(`webpki-roots`), the same on every system. The crypto provider is ureq's default,
aws-lc-rs: rustls deprecated its ring provider in 0.23.48. *aws-lc-sys builds a C library;
it built here on macOS; the Linux container, the MinGW cross-build, Windows and iOS have not
been tried with it.*

- 10 s to connect, 30 s for the whole object; objects over 64 MB are refused (the largest
  is 2.7 MB).
- Three tries, 1 and 2 s apart, for anything that may pass on a second try: no connection,
  a cut transfer, a 408, 429 or 5xx answer, bytes that fail their check. Any other answer
  (404: a listed child that is not there; 403) fails at once. A failed object is tried
  again when it is next asked for.
- At most four downloads at once (`DOWNLOADS`), whichever threads ask: the design's four
  download threads, kept as a limit because the store's own threads do the asking.
- A downloaded object is written beside its place as `<name>.<pid>-<n>.part` and renamed
  into place, so a file in the cache is always whole and checked; two threads fetching the
  same object each write their own part and the second rename puts the same bytes.

### 1.3 The cache

`<user data folder>/scenes/world/f1/<rel>`: the user data folder of `paths.rs` (on macOS
`~/Library/Application Support/7m/`; `M7_HOME` moves it).

- An object named by its checksum is taken from the cache without asking the network.
- A directory (fixed name) is asked for once a run, with the ETag it was last given
  (`If-None-Match`, kept beside it as `<name>.etag`). A 304 keeps the cached copy; a new
  one replaces it. Without an answer, or with an answer that fails its check, the cached
  copy is used, a warning is logged and `world_fetch::out_of_date()` says so (for a line on
  screen; nothing shows it yet). With no answer and no cached copy, `get` fails.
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

`get` cannot wait for the network in a browser. There it never blocks: it hands over an
object that has arrived, otherwise asks for it (`fetch`, with the browser's HTTP cache, which
follows the bucket's Cache-Control) and fails with an error that `world_fetch::is_pending`
recognises: ask again on a later frame. Objects are checked as on native builds. The source
is `packaging/world.txt` only (no environment in a browser). *Compiled for wasm32; never
run: the world store uses threads and does not run in the browser yet.*

### 1.5 Tests

`cargo test --release -p m7-app world_fetch`, against a small HTTP server inside the tests
(it can cut a transfer, answer 304/403/404, count requests and connections, and be switched
off):

| Test | Passes when |
|---|---|
| names | the five kinds are read; 14 malformed names, `..` and other folders are refused |
| checks | whole objects pass; another object's bytes, a byte changed inside, a truncation fail |
| source | `M7_WORLD` (folder, http, empty) before the list; a list with no base gives none |
| clean start | downloaded, checked, cached, no `.part` left; asked again (this run and the next), the network is not asked |
| server off | cached objects and the directory come from the cache, the world is said to be out of date; an uncached object fails; with no cache nothing is written |
| cut transfer | tried again and passes; always cut: three tries, nothing cached, tried again when asked again |
| wrong checksum | refused, not cached |
| missing | a 404 or 403 fails after one request; a name that is not an object's is not asked for |
| directory | asked once a run; the next run sends its ETag and keeps its copy on 304; a new one replaces it; a damaged one is refused and the cached one used |
| cache limit | the oldest unused objects go; one used in this run is spared although it is the oldest |
| concurrent trims | 400 objects stored by 16 threads into a cache of 1 byte: none of them is deleted |
| four at once | 12 threads asking: at most four connections open |
| folder | read as it is, nothing copied, only objects' names |

The concurrent-trim test came from the run below: a trim in one thread deleted an object
another thread had just renamed into place but not yet marked as used (813 objects lost
out of 3,121). Objects are now marked before they are renamed into place.

`M7_WORLD_BAKED=OUT_DIR cargo test --release -p m7-app world_fetch::tests::a_baked_world --
--ignored --nocapture` fetches every object of a baked folder from a local server into an
empty cache (cache limit 1 GiB, so trimming runs), compares every byte, then reads them all
again with the server off. The Busa *(measured)*: 3,121 objects, 1,591.8 MB, fetched and
checked in 2.2 s by 8 threads (4 downloads at once), read again from the cache in 0.2 s.

## 2. In the bucket

### 2.1 Layout and headers

As the design's 10.4: `<base>/f1/LICENCE.txt`, `f1/5/<token>.m7t`, and every other object
under its level, named by its checksum. The pictures from above (`m7_scene::topview`, the
globe's map) are objects like the others, beside those of their level:
`f1/<9|11|13>/<token>.<sum>.top.m7p`; which there are, a list beside each directory says,
under a fixed name as the directory's: `f1/5/<token>.top.m7l`. Cache-Control comes from
`packaging/world/cache-control.txt` (first matching pattern):

| Keys | Cache-Control |
|---|---|
| `f1/5/*` (directories, lists of pictures), `f1/LICENCE.txt` | `public, max-age=300` |
| everything else under `f1/` | `public, max-age=31536000, immutable` |

Content-Type is `application/octet-stream` for objects. `packaging/world/LICENCE.txt` is
`SCENE-LICENCE.md`'s text for the world (OpenStreetMap, ODbL; the Province of Trento's
lidar, CC BY 4.0; Copernicus DEM), with the same open point.

### 2.2 Publishing: `scripts/publish-world.sh`

```
scripts/publish-world.sh --setup                     bucket, policy, CORS
scripts/publish-world.sh [--dry-run] [--no-check] OUT_DIR
```

1. The folder is checked (`7m --check-world OUT_DIR`; `--no-check` skips it).
2. The bucket's keys under `f1/` are listed (paged).
3. An object the bucket holds under the same name must have the same size, or the run
   stops before uploading anything. Objects it does not hold are uploaded children first,
   one level at a time (15, 13, 11, 9), eight at once, and each is read back **through the
   public address**, as a player would read it, compared byte for byte (SHA-256) and with
   its Cache-Control. A level must be whole before the next begins.
4. Only then are the licence and the directories uploaded (when their bytes differ from
   what the bucket holds: the listing's ETag is the MD5 of a single upload) and read back.
   A player sees the old world or the new one.
5. Nothing is deleted. Objects no longer listed stay (removing them is a later tool).

`--dry-run` lists the bucket and prints what would go up. `--setup` uses `scw`: creates the
bucket if it is missing (private ACL), sets the policy and the CORS rules from
`packaging/world/`.

**Tools**: `scw` (in `mise.toml`) for the bucket; objects go up with `curl --aws-sigv4`
(curl 7.75 or later), so nothing else is installed (the owner's choice, over aws CLI,
rclone and s3cmd).

**Credentials**: the key of an IAM application made for publishing, `7m-world-publisher`,
whose policy grants Object Storage in the `7m` project only and no deletes (buckets read and
write, objects read and write, bucket policies). It expires on 19 December 2027 (the
organization allows a year at most). It is stored in the owner's private 1Password, item
"Scaleway 7m world publisher" (fields "Access Key ID" and "Secret Key"), and given to the
script for one run only, e.g.

```sh
SCW_ACCESS_KEY="op://Private/<item id>/Access Key ID" \
SCW_SECRET_KEY="op://Private/<item id>/Secret Key" \
SCW_DEFAULT_PROJECT_ID=<the 7m project's id> \
op run --account <the owner's account> -- scripts/publish-world.sh OUT_DIR
```

Checked: the key lists the project's buckets and is refused reading the organization's
projects.

The script passes the key to curl on its standard input, never on a command line, and
never prints it; nothing is written to `~/.config/scw/`.

**Policy** (`packaging/world/policy.json`, filled in by `--setup`): anyone may `GetObject`
on `BUCKET/f*`; the principals in `M7_WORLD_OWNER` keep full access (the publisher's
application and the owner's user), since a Scaleway bucket policy that does not name its
owner shuts the owner out. **CORS** (`packaging/world/cors.json`): `GET` and `HEAD` from any
origin, `ETag` and `Content-Length` exposed. *Both are written from the S3 API's shape and
Scaleway's policy version `2023-04-17`; neither has been applied to a real bucket. Check
them against Scaleway's documentation, and read the result back, when the bucket is made.*

### 2.3 Tests

`tools/test-publish-world.sh` runs the script against `tools/s3-stand-in.py`, a local
stand-in for the part of the S3 API it uses (standard-library Python). The stand-in checks
every request's SigV4 signature and the payload hash of every upload, pages its listings
five keys at a time (or as many as a test asks), and quotes ETags as Scaleway does
(`&#34;`). Checked: the order (each level whole, then the licence and
the directories), Cache-Control by key, the licence's bytes, nothing uploaded twice (three
pages listed), a new chunk and a changed directory uploaded with the chunk first, a damaged
read-back stopping the run before the directories, a held object of another size stopping
it before any upload, `--dry-run` writing nothing, a wrong secret refused at the listing and
not printed, and a bucket of 2,500 keys listed in pages of 1,000 within 30 s.

The last two came from the first publication to the real bucket, after it: Scaleway quotes
ETags as `&#34;`, which the script did not strip, so the licence and the directories would
have gone up again on every run; and splitting a page of 1,000 keys with bash's own
replacement took minutes (the stand-in's pages of five hid it). Both fixed; the old script
fails each check.

The whole Busa through the script into the stand-in *(measured)*: the folder's check, then
3,119 objects (1,591.8 MB) uploaded and read back in 87 s, then the licence and the two
directories; every stored object equal to the folder's; a second run uploaded nothing.

### 2.4 The bucket as made

`7m-world`, made on 20 December 2026 by `publish-world.sh --setup` with the publisher's key
and read back with `scw`:

- owned by the `7m` project, in `fr-par`, private ACL, no versioning;
- the policy as stored: anyone `s3:GetObject` on `7m-world/f*`; full access for the
  publisher's application and the owner's user on the bucket and everything in it;
- the CORS rules as stored, and a browser's preflight from another origin answered with
  `GET, HEAD`, origin `*`, `ETag` and `Content-Length` exposed;
- anonymous: listing the bucket and reading outside `f1/` are refused (403); a missing
  key under `f1/` is a 404, so reading there is allowed;
- the publisher's key lists the bucket through curl's signature (`--dry-run`: 0 objects
  held, nothing written).

### 2.5 Published

The Busa, baked from `0565a03` (`feat/world-scene`'s `15a1d52` merged; meshfile version 2),
published on 20 December 2026: 3,119 objects (632.7 MB), then the licence and the two
directories, every one read back through the public address and equal, in 4 min 53 s.
Checked by hand after it:

- an object, a directory and the licence answer with their Cache-Control (a year and
  immutable; 300 s for the fixed names), `x-amz-storage-class: ONEZONE_IA`, and the bake's
  bytes;
- a request from another origin gets `Access-Control-Allow-Origin: *`; anonymous listing is
  still refused;
- a second run (`--dry-run`): the bucket holds 3,122 objects under `f1/`, nothing to
  upload (44 s).

The same bake through the game's fetch layer from a local server: all 3,121 objects equal,
1.4 s. The game reads the bucket itself since section 5.

**The pictures from above**, with the owner's word, on 20 December 2026: baked beside that
bake (`7m --bake-top`), 123 pictures (46.2 MB: 110 of tiles, 12 of mid cells, one of a far
cell) with their levels, then one list (`f1/5/4784.top.m7l`, 2,125 bytes), every one read
back and equal, in 59 s. The dry run before it: the bucket held 3,122 objects, and nothing
but these 124 was to go up. After it: a picture answers with a year and immutable, the
list with 300 s, and a picture's bytes are the bake's; from an empty cache the globe on the
bucket lists 111 tiles and 123 pictures and shows the Busa's map (8.4 MB fetched: the far
objects and 12 pictures). The bucket now holds 3,246 objects under `f1/`, 679 MB.

## 3. What it costs

Scaleway's price list, read on 20 December 2026 (Paris region, before tax):

| | Price |
|---|---|
| Standard Multi-AZ storage | €0.01606 per GB a month |
| Standard One Zone storage | €0.00803 per GB a month |
| Requests, ingress | included |
| Egress | 75 GB free every month, then €0.01 per GB |

Storage is billed by the started GB-hour.

For the Busa at 610 MB (full chunks 372 MB, `low` 168 MB, tiles 68 MB, distant view
24 MB; as reported by `feat/world-scene` for `15a1d52`):

- **Storage**: about €0.008 a month in One Zone, the class chosen (1 GB billed; the
  script uploads with `x-amz-storage-class: ONEZONE_IA`); Multi-AZ would be €0.016. The
  objects can be baked again from the data folder, so one zone is enough. *The class's
  name is the S3 one Scaleway documents for One Zone; it is checked on the first object
  uploaded to the real bucket.*
- **Publishing**: reading every object back is 610 MB of egress per full publication,
  inside the free 75 GB. A later publication uploads and reads back only what changed.
- **Players**: a player who drives everywhere fetches each object once, after which the
  cache serves it: about 260 MB at `low`, 464 MB at full. The free 75 GB a month is about
  290 such players at `low` or 160 at full; past that, €0.005 for a whole Busa at full.

So: under a cent a month while the traffic stays under 75 GB a month. Accepted by the owner
on 20 December 2026.

## 4. For the owner to decide

Decided (20 December 2026): organization `vivid-tucan`, a project `7m` in it, the Paris
region (`fr-par`) in one zone for now, uploads with curl, a narrow key for an IAM
application `7m-world-publisher` (section 2.2), the bucket `7m-world`
(`https://7m-world.s3.fr-par.scw.cloud`, in `packaging/world.txt`), the cost (section 3),
and a cache limit of 4 GB (1.3: how much of a player's disk the game may fill with world
objects before it deletes the oldest).

Open: the first upload, of a bake from `15a1d52` or later, with the owner's word.

## 5. The game and the bucket

Built (20 December 2026, on `feat/world-scene-viewer`, which holds this branch).

- `world_store::read_object(root, rel)` fetches (`world_fetch::get`) when `root` is this
  run's cache, and reads a baked folder as it is otherwise. `World::open` finds the
  directories by name (1.1a) and reads the far objects side by side.
- `M7_WORLD` means the same everywhere: a folder holding `f1/`, or an http(s) base. The
  user data folder's world is the cache, `scenes/world/`.
- The globe reads the world through the same source, in the background
  (`globe_world::Run`): a tile is on this disk when its object is in the folder or the
  cache; a tile that is not is fetched when it is driven to.

*Tried on the bucket from an empty cache (M5 Max, a home line): `7m --scene world` opened
the world in 4.9 s (2 directories, 33 far objects, 16 mid objects and 24 tiles round the
start) and drove at Riva with 54 MB in the cache; the globe then listed 111 tiles, 24 of
them on disk, in under 4 s for the whole run; a jump to Arco, whose tiles were not on
disk, put the car on its road 10.2 s after Enter, the cache then 90 MB.*

**The pictures from above** are in the bucket (2.5): `7m --bake-world` makes them now and
`7m --bake-top DIR` adds them to a folder baked before; `scripts/publish-world.sh DIR`
uploads them with their levels and the list with the directories.

Open:
- An offline start with nothing cached waits out the tries of the first directory
  (10 s to connect, three tries) before it says no.
- The store has two reading threads: of a download, the tiles round a place come two at a
  time (the 10 s of the jump above).
- Not run: the full check round, the web build in a browser, a reviewer.
