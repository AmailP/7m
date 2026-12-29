# Colours of the ground by area Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An area written in a place's file gives the ground its colours there: the base colour of a kind of ground, the green of slopes and the bare earth of steep ground, fading in from the area's outline, wherever the game colours ground, and again when the file changes while the game runs.

**Architecture:** The form is read by `m7_scene::placed` (a section `look`). The game takes a set's areas from the places' files it reads already (`overrides::Places`), turns them into a region's metres once, and the functions that colour ground in `road_view` ask them through a thread-local, as the trees' models are asked (`with_overrides`). What is kept of the ground once drawn (a brick's pictures, the distant ground) carries the look's stamp and is built again when it changes. The kind of ground still decides everything but the colour shown: without a look every colour is the same to the bit.

**Tech Stack:** Rust (workspace crates `m7-scene`, `m7-app`), `ron`/`serde` as `placed.rs` uses them, Bevy only where `road_view` already has it. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-29-ground-look-design.md` (change 4a of it; the owner said yes to the form on pull request #190, 29 December 2026: "Today's colours stay the default everywhere else. The Busa's greens stay as they are for now."). Stage issue #185.

**Branch:** `feat/ground-look-stage-4-colours`, from the tip of `feat/landmarks-points-stage-2-landmarks-in-the-world` once that has main merged: it reads the places' files (`overrides::Places`, `place_file`, `late`), which this change works beside. If main does not hold the spec yet, merge `fork/feat/stage-4-ground-look-note`.

## Global Constraints

- **Change 4a alone.** A kind of ground by area (`ground:`) is read and checked here and used by nothing: that is 4b, after the landmarks' near change is on main.
- **Without a look, nothing changes.** A set without `look`, the parking lot and every test that draws without overrides give the same colours to the bit. `7m --selftest` prints the same lines as a build of the base branch; `crates/m7-physics/tests/regression.rs` is not touched.
- **Seen only.** A colour changes no grip, no soil, no kind, no tree and no decision the code takes from a kind's colour (the hillside's share, the wet band of a beach, the terraces).
- **No place is named in the running code** (`place_names_tests.rs`): names live in the data files.
- **Every figure says where it comes from**, in the code and in `docs/design.md`; a choice of ours is flagged as one.
- **60 frames a second is the floor.** Report what a brick's pictures cost to build with and without (below).
- **Checks:** each task ends with its targeted tests; `scripts/check.sh` runs once, after the last task and the review. Every run goes through `scripts/slot.py` (no `--` before the command). A targeted run of `m7-app` is `scripts/slot.py small cargo test --release --config profile.release.package.m7-app.codegen-units=16 -p m7-app --bin 7m <filter>`; the game for a self-test is built with the same `--config` (`AGENTS.md`, "Running and checking").
- **Before Task 1:** build the base (a708e32e) and save its self-test's lines; every later self-test is held to them. Record there too a checksum of the ground's colours of the made-up set's pictures (Task 4's test compares with it).
- **Nothing is pushed.** The coordinator (`feat/overrides-coordination`) pushes on the user's word. Pictures go to the user before the look is called done.
- **Photographs** in `~/data/7m/busa/photos/` are looked at and measured, never copied into the repository.

## The decisions this plan takes (the spec leaves them open)

| | Decision | Why |
|---|---|---|
| D1 | The names an area may colour: `sand grass scrub trees rock paved ballast orchard wetland gravel hill steep`. `sea` is refused. | the spec's list |
| D2 | A colour is `"RRGGBB"`, sRGB, upper or lower case; shown as `[r, g, b] / 255` beside `cover_rgb`'s own sRGB values. | as `MeshBuilder::colour` takes them |
| D3 | The weight of an area at a place is `smooth01(d / fade_m)`, `d` the distance inside from the outline [m]; 0 outside; 1 everywhere inside where `fade_m` is 0. `fade_m` is 40.0 where left out, and at most 2,000. | our choice; `smooth01` is the shading's own step |
| D4 | Where areas lie over each other they are laid on in the order of their size, largest first (ties: file name, then place in the file), each mixing the colour so far towards its own by its weight. | "the smaller has the word", and one order for every brick |
| D5 | The kind's own colour of the code (`cover_rgb`) goes on deciding what a colour decides today: `greenness`/`hillness`, the beach's wet band, `hillside_detail`'s `base`. Only what is mixed into the picture is the area's. | seen only |
| D6 | Above the tree line the rock shown is the area's `rock`; the drying with height keeps the code's colour. | the kind's colour is the area's; the shading's amounts are the code's |
| D7 | An outline is in latitude and longitude [deg], closed by its last point to its first, at least 3 and at most 4,096 points, not crossing itself (`outline_fault`, as a place's `plan`). A side is straight in the region's metres; the check takes it straight in degrees (some 4 m apart in the middle of a 15 km side, by estimate): said in the documents. | as `placed.rs` checks a plan |
| D8 | The look comes from the places' files as `overrides::Places` has read them (`open/` and `ours/`; no `.ron` of `osm/` is read, which the documents say): no file is read twice at the start and no fault said twice. `look_again` reads the places' files again for their look alone, file by file: one that stops reading keeps the look it gave before, with one line in the log. Where `places` gets a late answer from an address, the look, its stamp and `generation` move with it. | one reading; as a tree's model for the rest |
| D9 | What holds ground colours once built carries the stamp of the look it was built with: `Bricks.chunks`, `Drawn.squares`, `World.mids`, `World.fars`, and the entities of `WorldView` (`chunks`, `cuts`, `mids`, `fars`). A changed colour builds them again; a changed model of a tree does not (as today). Nothing is let go before its successor is there: `Bricks.drawn` is kept (its terrain is worked out once), and a mid or a far is swapped in place, since `wanted_tiles` and `ready_within` read the tiles from the mids' `kids`. | pictures hold the ground's colours; trees are drawn out later; the ground round the car must stay ready |
| D10 | An area none of whose corners lies in a region's level-5 cell or in one beside it is left out of that region's look, silently. The set says once, in one `info` line, the areas that lie in none of the level-5 cells it lists nor beside one. | the spec wants it said; with one folder for every set it is the usual case, so it is no warning, and a set of two regions says it once |
| D11 | A place is looked up once: `AreaLook::at(p)` gives the weights of the areas there (`Tint`), and every colour of that triangle or node is taken from them. A distant node uses its own place for the nine samples of its footprint. | a triangle would ask seven times, a distant node some 39 |
| D12 | A road's island (`gore_grass`) has the grass of the ground round it, so it is given its place too. | the spec: whatever asks the table for a kind's colour |
| D13 | The module is `area_look.rs` and the thread-local's entrance `with_area_look`: `ground_look.rs` is the lot's asphalt, and `scenery_view::with_look` is taken. | names that exist |
| D14 | An outline that reaches over more than 60 degrees of latitude or longitude is a fault of its file (one over the 180th meridian with it). | a region has it on a plane that touches the earth in its middle, where a corner a quarter of the way round has no place; found by the builder in Task 2 |

## Rulings from the builder's second reading (they overrule a task's text where the two differ)

| | Ruling | Task |
|---|---|---|
| R1 | D9 holds for the near ground too. When `generation` alone moves (the same scene, the same geometry), `WorldView` keeps every chunk and cut shown, asks for each again and replaces it when its new one is ready; the landmarks, which are shown while their chunk is, stay with them, and a replay's `there` still has its ground. A change of scene or of geometry clears as today. The "no hole" test covers a chunk, a cut and a landmark. | 5 |
| R2 | `without_colours` clears `drawn_from` too, and `late` takes a file that is not there as an empty one: a places' file removed is still named, a file of colours alone added or removed is not. "A file that does not read" is one that is there and does not parse. Tests: a file of colours alone added while the game runs, then removed. | 1, 4 |
| R3 | The tests ask `late(root)` before `look_again(root)`, in the watch's order, as `a_changed_place_is_said_once_and_not_taken_in` does: after it, `late` is always empty. | 4 |
| R4 | The main thread compares `generation` alone (an atomic) and queues the renewals; a loader thread compares the stamps and leaves an object whose stamp is the set's. The main thread never asks the overrides: `places` holds their lock while it asks an address. | 5 |
| R5 | A mid or a far that arrives under a stamp that is no longer the set's is dropped only where one is there already. For an empty place it is kept, and renewed after: its tiles must be known for the ground to be ready. | 5 |
| R6 | A `Tint` carries what it needs (the look's `Arc` beside the weights): `Tint::colour(&self, tone, code)`, with no look given. | 2, 3 |
| R7 | D10 keeps an area also when it holds the middle of the region's level-5 cell or of one beside it: an area as large as a country has no corner near. | 2 |

Smaller: the recorded checksum of colours is gated with `near::EXACT_HERE`, as the other recorded hashes are; the test of a late answer lies where its test server is (world_fetch's tests), or the server is opened to the crate; two filters in one cargo run go after `--`.

## Review Focus

- **An area over the line between two bricks, or two regions.** A corner both bricks draw has one colour: the look-up goes by the place alone, in the frame the brick is drawn in. (Task 2: `one_colour_from_either_side`.)
- **Areas of one size over each other, and an area inside another with both fading.** The order is D4's, whatever order the files are read in. (Task 2: `the_smaller_has_the_word`.)
- **A file that stops reading while the game runs** (a typo saved from an editor): the colours before stay, one line says so, and the next good save is taken. (Task 4: `a_look_that_does_not_read_keeps_the_one_before`.)
- **A colour given twice in one entry, and a file with `look` read by an older game.** The first is a fault, named. The second is refused whole by a game older than this change (unknown fields), which is why the Busa's look is a file of its own: said in the documents. (Task 1: `every_fault_of_a_look_is_named`.)
- **A colour for a kind whose own colour decides something**: sand turned dark keeps its wet band at the water; grass turned brown is still darkened on a hillside as grass is. (Task 3: `the_kind_decides_and_the_area_colours`.)
- **The far view after a changed colour, with the car standing still.** The mids and the fars in memory are built again and shown; the tiles in memory stay, and the ground round the car is ready throughout. (Task 5.)
- **An area as large as the set with thousands of ground corners in it.** What it costs is measured and reported, and a place outside every area's box asks no outline. (Task 2: `outside_every_box_nothing_is_asked`; Task 6: the measure, with an outline of 4,096 points too.)

---

### Task 1: The form, read and checked

**Files:**
- Modify: `crates/m7-scene/src/placed.rs` (and its tests)

**Interfaces:**
- Produces:
  - `pub struct Look { pub label: String, pub colours: BTreeMap<Tone, [u8; 3]>, pub fade_m: f64, pub ground: Option<Ground>, pub outline: Vec<[f64; 2]> }` and `File::look: Vec<Look>` (`#[serde(default)]`).
  - `pub enum Tone { Sand, Grass, Scrub, Trees, Rock, Paved, Ballast, Orchard, Wetland, Gravel, Hill, Steep }` with `pub const ALL: [Tone; 12]`, `pub fn name(self) -> &'static str` (the lower-case names of D1) and `pub fn of_cover(c: Cover) -> Option<Tone>` (None for the sea).
  - `pub enum Ground { Sand, Grass, Scrub, Trees, Rock, Orchard, Wetland, Gravel, Paved(Paving) }`, `pub enum Paving { Asphalt, Stone, Gravel }`.
  - `pub const FADE_M: f64 = 40.0;` and `pub const FADE_MOST_M: f64 = 2000.0;`
  - `File` derives `PartialEq` if it does not, and has `pub fn without_colours(&self) -> File`: the same without every `look` entry that has no `ground` (it is colours alone, outline and label too), the others with `colours` empty and `fade_m` at `FADE_M`. Task 4 tells with it whether anything changed that waits for the next start.
  - `ground: Paved(Asphalt)` is written without `Some(..)`, as the owner agreed to it: `ron` wants `Some` for an `Option` unless its `IMPLICIT_SOME` is on, and that is not switched on for the file. The field has a `deserialize_with` of its own.

- [ ] **Step 1: Write the failing tests** in `placed.rs`'s tests.

```rust
const LOOK: &str = r#"(drawn_from: "made up", look: [
    (label: "pale rock", colours: { "rock": "B9B4A8", "steep": "a9a294" }, fade_m: 0.0,
     outline: [(45.86, 10.82), (45.86, 10.95), (45.97, 10.95), (45.97, 10.82)]),
    (label: "a yard", ground: Paved(Asphalt),
     outline: [(45.9170, 10.8850), (45.9170, 10.8853), (45.9172, 10.8853)]),
])"#;

#[test]
fn a_look_is_read() {
    let f = of(LOOK).unwrap();
    assert_eq!(f.look.len(), 2);
    assert_eq!(f.look[0].colours[&Tone::Rock], [0xB9, 0xB4, 0xA8]);
    assert_eq!(f.look[0].colours[&Tone::Steep], [0xA9, 0xA2, 0x94]);
    assert_eq!((f.look[0].fade_m, f.look[1].fade_m), (0.0, FADE_M));
    assert_eq!(f.look[1].ground, Some(Ground::Paved(Paving::Asphalt)));
    assert!(f.look[1].colours.is_empty());
}

#[test]
fn every_fault_of_a_look_is_named() {
    let with = |entry: &str| of(&format!(r#"(drawn_from: "x", look: [{entry}])"#)).unwrap_err();
    let ring = "outline: [(45.0, 10.0), (45.0, 10.1), (45.1, 10.1)]";
    for (entry, says) in [
        (format!(r#"(label: "a", colours: {{ "sea": "000000" }}, {ring})"#), "\"sea\" is no kind of ground"),
        (format!(r#"(label: "a", colours: {{ "rock": "B9B4A" }}, {ring})"#), "\"B9B4A\" is no colour"),
        (format!(r#"(label: "a", colours: {{ "rock": "GGGGGG" }}, {ring})"#), "\"GGGGGG\" is no colour"),
        (format!(r#"(label: "a", {ring})"#), "neither colours nor a kind of ground"),
        (format!(r#"(label: "a", colours: {{ "rock": "B9B4A8", "rock": "000000" }}, {ring})"#), "\"rock\" twice"),
        (format!(r#"(label: "a", colours: {{ "rock": "B9B4A8" }}, fade_m: -1.0, {ring})"#), "a fade of -1 m"),
        (format!(r#"(label: "a", colours: {{ "rock": "B9B4A8" }}, fade_m: 2000.5, {ring})"#), "a fade of 2000.5 m"),
        (r#"(label: "a", colours: { "rock": "B9B4A8" }, outline: [(45.0, 10.0), (45.0, 10.1)])"#.to_string(), "its outline"),
        (r#"(label: "a", colours: { "rock": "B9B4A8" }, outline: [(45.0, 10.0), (45.1, 10.1), (45.1, 10.0), (45.0, 10.1)])"#.to_string(), "its outline"),
    ] {
        let e = with(&entry);
        assert!(e.contains("look 1 (a)") && e.contains(says), "{entry}: {e}");
    }
}

#[test]
fn a_file_with_a_look_alone_says_something() {
    assert!(of(r#"(drawn_from: "x", look: [(label: "a", colours: { "rock": "B9B4A8" },
        outline: [(45.0, 10.0), (45.0, 10.1), (45.1, 10.1)])])"#).is_ok());
}

#[test]
fn without_its_colours_a_file_is_what_else_it_says() {
    let (a, b) = (of(LOOK).unwrap(), of(&LOOK.replace("B9B4A8", "000000").replace("fade_m: 0.0", "fade_m: 7.0")).unwrap());
    assert_ne!(a, b);
    assert_eq!(a.without_colours(), b.without_colours());
    assert_ne!(a.without_colours(), of(&LOOK.replace("Asphalt", "Stone")).unwrap().without_colours());
    // an entry of colours alone, moved or added, is no change that waits: `c` has the first entry's outline moved
    // and a third entry with colours alone.
    assert_eq!(a.without_colours(), c.without_colours());
}
```

- [ ] **Step 2: Run** `scripts/slot.py small cargo test --release -p m7-scene placed::` and see the four fail to compile or fail.
- [ ] **Step 3: Implement.** `colours` is read as its pairs in the order written (a visitor of its own: a map would take a name given twice silently) and checked into `BTreeMap<Tone, [u8; 3]>` with the faults named as the tests have them, each begun `look N (label):` as the other sections' are. The outline goes through `outline_fault` with at most 4,096 points (D7). `of`'s "a file that says nothing" counts `look`. Unknown fields are refused (`deny_unknown_fields`).
- [ ] **Step 4: Run** the same command: all of `placed::` pass. Then `cargo test --release -p m7-app placed_models_tests` (the repository's own files still read).
- [ ] **Step 5: Commit** "A place's file may say how the ground looks in an area: read and checked".

### Task 2: Areas in a region's metres, and the colours at a place

**Files:**
- Create: `crates/m7-app/src/area_look.rs` (D13)
- Modify: `crates/m7-app/src/main.rs` (the `mod` line), `docs/architecture.md` (the module in its group)

**Interfaces:**
- Consumes: `placed::{Look, Tone, FADE_M}` (Task 1); `m7_scene::s2frame::S2Frame::local_of`, `m7_scene::s2cell::{xyz_of_latlon, Cell}` (as `landmarks::Region::of` turns a place into the frame and asks which cell holds it).
- Produces:
  - `pub(crate) struct Areas { .. }` with `pub fn of<'a>(files: impl Iterator<Item = (&'a str, &'a placed::File)>) -> Areas` (every entry of every file that has colours, in D4's order), `pub fn is_empty(&self) -> bool`, `pub fn stamp(&self) -> u64` (FNV-1a over names, outlines, fades and colours: equal for equal looks; 0 for none) and `pub fn outside(&self, cells: &[Cell]) -> Vec<String>` (the names, `file: label`, of the areas no corner of which lies in one of these level-5 cells or beside one: D10).
  - `pub(crate) struct AreaLook { .. }` with `pub fn of(areas: &Areas, frame: &S2Frame, home: Cell) -> AreaLook` (the look of the region of level-5 cell `home`: D10's areas left out), `pub fn stamp(&self) -> u64` (its `Areas`'), and `pub fn at(&self, p: [f64; 2]) -> Tint` (`p` is (x, z) of the frame: D11).
  - `pub(crate) struct Tint { .. }`: the areas that hold a place, largest first, each with its weight there. `Tint::NONE`; `pub fn colour(&self, look: &AreaLook, tone: Tone, code: [f32; 4]) -> [f32; 4]`: `code` laid over by each of them that has `tone` (D3, D4); `code` itself, the same bits, for `Tint::NONE`.
  - `pub(crate) fn weight(outline: &[[f64; 2]], fade: f64, p: [f64; 2]) -> f32` (D3).
  - For the tests alone, a counter of outlines walked that belongs to the one `AreaLook` (`walked()`), not to the module: tests run side by side.

- [ ] **Step 1: Write the failing tests** in `area_look.rs`. They build `Areas` from `placed::of` texts and an `S2Frame` as `landmarks.rs`'s tests do (`crate::made::cell()`, `crate::made::middle(..)`, `landmarks::tests::latlon`), with outlines given as squares round the middle. In the sketches below `colour(tone, code, p)` stands for `look.at(p).colour(&look, tone, code)`.

```rust
// A square of 200 m round the middle, rock B9B4A8, fade 40 m; `at(d)` is d metres inside its west side.
#[test] fn the_colour_fades_in_from_the_outline() {
    let code = [0.50, 0.49, 0.46, 1.0];
    let want = [0xB9 as f32 / 255.0, 0xB4 as f32 / 255.0, 0xA8 as f32 / 255.0, 1.0];
    assert_eq!(look.colour(Tone::Rock, code, at(-5.0)), code);           // outside
    assert_eq!(look.colour(Tone::Rock, code, at(0.0)), code);            // on the outline
    close(look.colour(Tone::Rock, code, at(20.0)), mix(code, want, 0.5)); // half way: smooth01(0.5) = 0.5
    close(look.colour(Tone::Rock, code, at(40.0)), want);
    close(look.colour(Tone::Rock, code, at(100.0)), want);
    assert_eq!(look.colour(Tone::Grass, code, at(100.0)), code);         // a kind it does not name
}
#[test] fn without_a_fade_the_colour_is_whole_inside() { /* fade_m: 0.0: at(0.01) is `want`, at(-0.01) is `code` */ }
#[test] fn the_smaller_has_the_word() {
    // a 200 m square (rock 000000) and a 50 m square inside it (rock FFFFFF), both fade 0, read in either order
    // of files and of entries: in the small one white, in the large one alone black. Two squares of one size,
    // one in "a.ron" one in "b.ron": "b.ron"'s is laid on last, whichever is given first.
}
#[test] fn one_colour_from_either_side() {
    // the same Areas in the frames of two level-5 cells that share a side (a helper of this test's own:
    // cell().parent(5), a neighbour of it, the middle of the side they share), with a fade of 40 m: at places on
    // the line and 10 m to either side, given to each in its own metres, the colours agree to half a colour step
    // (1 / 510): the two frames stretch distances a little differently.
}
#[test] fn outside_every_box_nothing_is_asked() {
    // an outline of 4,096 points; a place 1 km outside its box: `look.walked()` stays 0, `at` gives `Tint::NONE`,
    // and the colour is `code` to the bit. A place inside walks the outline once, whatever number of tones is asked.
}
#[test] fn an_area_far_from_the_region_is_left_out_and_named() {
    // an area 600 km off: `areas.outside(&[home])` names it ("far.ron: the hills") and not the one that is here;
    // `AreaLook::of` leaves it out, and a place inside it, were it asked, has `Tint::NONE`.
}
#[test] fn equal_looks_have_one_stamp() { /* same text twice: equal; one colour, one fade or one corner changed: not */ }
```

- [ ] **Step 2: Run** the targeted run of `m7-app` (Global Constraints) with the filter `area_look::` and see them fail.
- [ ] **Step 3: Implement.** An area in a frame keeps its outline in metres, its box grown by nothing (the weight is 0 outside the outline), its fade and its twelve `Option<[f32; 4]>`. `at` gives `Tint::NONE` when no box holds `p`, and walks an outline once for a place inside its box. Inside a box: even-odd crossing for "inside", the least distance to a side for `d`. Mixing is `road_view::mix`.
- [ ] **Step 4: Run** the same command: pass.
- [ ] **Step 5: Commit** "The ground's look in a region's metres: the colour of a kind at a place".

### Task 3: The shading asks the look

**Files:**
- Modify: `crates/m7-app/src/road_view.rs` (`cover_blend`, `ground_colour`, `terrain_colour`, the thread-local beside `OVERRIDES`), `crates/m7-app/src/stream.rs` (`far_base`), `crates/m7-app/src/structures_view.rs` (the ground under a structure, about line 688), `crates/m7-app/src/world_bake.rs` (`node`)

**Interfaces:**
- Consumes: `area_look::{AreaLook, Tint}`, `placed::Tone::of_cover`.
- Produces:
  - `pub(crate) fn with_area_look<R>(look: Option<Arc<AreaLook>>, f: impl FnOnce() -> R) -> R` in `road_view.rs`, put back however `f` ends, as `with_overrides` is.
  - `pub(crate) fn tint_at(p: [f64; 2]) -> Tint`: the look of this thread asked once for a place (D11); `Tint::NONE` where there is none.
  - `pub(crate) fn shown(t: &Tint, cover: Cover) -> [f32; 4]`: `cover_rgb(cover)` laid over; `cover_rgb(cover)` itself for `Tint::NONE` and for the sea.
  - `pub(crate) fn shown_blend(cg: &CoverGrid, x: f64, z: f64, t: &Tint) -> [f32; 4]`: as `cover_blend`, each of its four cells by `shown`.
  - `pub(crate) fn gore_grass(jit: f32, t: &Tint) -> [f32; 4]` (D12).
  - `stream::far_base(x, z, y, slope, r, t: &Tint)` returns `([f32; 4], [f32; 4])`: the code's base and the one shown.
  - `pub(crate) fn ground_colour_at(base: [f32; 4], shown: [f32; 4], t: &Tint, slope: f32, y: f32, jitter: f32) -> [f32; 4]`: today's `ground_colour` with `hillness(base, slope)` deciding and `shown` mixed, towards the look's `hill` in the place of `HILL_GREEN`, its `steep` in the place of `[0.56, 0.52, 0.46, 1.0]` and its `rock` above the tree line (D5, D6). `ground_colour(base, slope, y, jitter)` stays and is `ground_colour_at(base, base, &Tint::NONE, ..)`.

The callers, all of them (the builder's review found no other on a708e32e: skirts, verges, the earth behind walls, shallow water, the wet band, gravel roads and the globe have colours of their own and take nothing from the table):

| Where | Becomes |
|---|---|
| `road_view::terrain_colour` | `t = tint_at([x, z])` once; `base = cover_blend(..)` as today, for `hillside_detail`'s `base` and the beach's test; the colour from `ground_colour_at(base, shown_blend(.., &t), &t, ..)`; its island by `gore_grass(jit, &t)` |
| `structures_view.rs`, the ground beside a structure | the same pair at its `(x, z)` |
| `world_bake::node` | the same pair; outside the cover's grid `stream::far_base` gives both: it returns `(base, shown)` |
| `stream::far_base` | each `cover_rgb(Cover::unmapped(..))` beside `shown(t, ..)`, `t` the node's own (D11) |
| `road_view::gore_grass`, at its three places in `road_mesh` and in `junction_view.rs` | given the tint of its place (`c`, `m` or `mx, mz`; `ox, oz`) |
| the test at `road_view.rs` about line 5778 | unchanged |

- [ ] **Step 1: Write the failing tests** in `road_view.rs`'s tests.

```rust
/// A look that turns rock, steep, hill, sand and grass, whole (fade 0), over the place asked.
fn turned() -> Arc<AreaLook> { /* rock FF0000, steep 00FF00, hill 0000FF, sand 101010, grass 804020 */ }

#[test] fn without_a_look_the_ground_has_the_codes_colours_to_the_bit() {
    // for every Cover but the sea, slopes 0.0, 0.2, 0.9, 1.6, heights 0, 400, 2300, jitter 0.3:
    //   ground_colour_at(cover_rgb(c), shown(&tint_at(p), c), &tint_at(p), s, y, j) == ground_colour(cover_rgb(c), s, y, j)   (==, not close)
    // and shown_blend(cg, x, z, &tint_at([x, z])) == cover_blend(cg, x, z) on a grid of three kinds.
}
#[test] fn an_area_colours_the_kind_the_hillside_and_the_steep_ground() {
    with_area_look(Some(turned()), || {
        // level rock: red (times the jitter's shade). Rock at slope 1.5: mixed 0.8 towards green (rocky = 0.8).
        // Trees at slope 0.3: mixed 0.8 * hillness towards blue. At 2,600 m any kind: red (bareness 1).
        // Each asserted against mix(..) of the turned colours with today's amounts, to 1e-6.
    });
}
#[test] fn the_kind_decides_and_the_area_colours() {
    with_area_look(Some(turned()), || {
        // grass turned brown (804020) at slope 0.3: the share mixed towards `hill` is hillness(cover_rgb(Grass), 0.3),
        //   not hillness of the brown.
        // terrain_colour on a made beach 0.3 m over the water: the wet band is mixed in as much as without the look
        //   (the same `wet`), though sand is 101010 (`made::coast` has a beach).
        // gore_grass(0.5, &tint_at(p)) is the turned grass, shaded as gore_grass(0.5, &Tint::NONE) shades the code's.
    });
}
#[test] fn the_look_is_put_back() { /* as `with_overrides`'s own test: after a panic caught on the thread, `shown` is the code's again */ }
```

- [ ] **Step 2: Run** the targeted run of `m7-app` with the filter `road_view::tests::` and see the four fail.
- [ ] **Step 3: Implement** the functions and change the callers of the table.
- [ ] **Step 4: Run** the four, then the tests that hold today's pictures (filters `road_view::`, `world_bake::`, `stream::`, `structures_view::`, `junction_view::`), then build the game and run `scripts/slot.py small ./target/release/7m --selftest` against the saved lines of the base (the same but for timings).
- [ ] **Step 5: Commit** "The ground's colour asks the look of the place: the kind decides, the area colours".

### Task 4: A set's look, on the ground near the car, and read again

**Files:**
- Modify: `crates/m7-app/src/overrides.rs` (`Overrides`, `of`, `places`, `look_again`, `late`, the line in the log for what is not used yet), `crates/m7-app/src/world_bricks.rs` (`Bricks::drawing`, `cells`, the keys of `chunks` and of `Drawn.squares`)
- Test: the tests of `overrides.rs` and `world_bricks.rs`

**Interfaces:**
- Consumes: `area_look::{Areas, AreaLook}`, `road_view::with_area_look`, `placed::File::without_colours`.
- Produces:
  - `Overrides::look: Arc<Areas>` and `Overrides::looks: BTreeMap<String, Vec<placed::Look>>` (by file, so that one file that stops reading keeps what it gave): made from `Places::files` where `of` and `places` make the overrides, with no second reading (D8). `Areas::outside` of the set's level-5 cells is said once there (D10).
  - `look_again` reads the places' files again for their look alone and takes a reading in when the trees' `sum` or the look's stamp changed (today it looks at `sum` alone, which is the trees'); `generation` rises for either.
  - `Bricks::look(&self) -> Option<Arc<AreaLook>>`: the set's look in the bricks' frame and for their level-5 cell, made once for a stamp and kept; None where the set has none or none of it lies here (then nothing is entered and nothing is asked).
  - `Bricks::drawing` runs what it is given inside `road_view::with_area_look(..)`, on the thread that builds. The look is taken once for a call of `cells`, its stamp is part of the keys of `chunks` and of `Drawn.squares`, and entries of another stamp are dropped when one of the new stamp is asked for: a thread that began under the look before cannot put a square where a new picture reads it. `Bricks.drawn` is not let go (D9).
  - `overrides::late` names a places' file only when `without_colours()` of it changed, and not a file that does not read at that moment.

- [ ] **Step 1: Write the failing tests.**

```rust
// overrides.rs (the made-up sets of its tests and of landmarks.rs's: `world_folders::set_of`, `overrides::tests::wooded`)
#[test] fn a_sets_look_comes_with_its_places() {
    // a set whose ours/hill.ron has one look entry: overrides::of(root).look.is_empty() == false, and each file was
    // asked for once (count the reads of the `Get`); a fault in it is in the faults once. A set without: the stamp is 0.
}
#[test] fn a_changed_colour_is_taken_in_and_a_changed_place_is_not() {
    // rewrite ours/hill.ron with another colour, then with its outline moved, then with a second entry of colours
    // alone: each time look_again(root) == Ok(true), the stamp differs, generation rose, late(root) is empty.
    // rewrite open/tower.ron with another heading, or give hill.ron an entry with `ground:`: late(root) names it.
}
#[test] fn a_look_that_does_not_read_keeps_the_one_before() {
    // two files with a look each; save one cut in half: one line names it, the stamp is the one before, late(root)
    // does not name it; change the other's colour meanwhile: taken in, the broken one's look still there;
    // save the first whole with a new colour: taken in.
}
#[test] fn a_late_answer_moves_the_look() {
    // over an address (the local test server of world_fetch's tests) the places' file answers at the second asking:
    // before, the stamp is 0; after `places(root)` got it, the stamp and `generation` have moved.
}
// world_bricks.rs
#[test] fn a_bricks_ground_has_the_areas_colour() {
    // a made-up set with a look that turns every Tone to FF0000, fade 0, over the whole brick. After
    // `world_bake::expand`, every level triangle of the ground (slope under 0.05; no skirt, wall cut, island or
    // paved hole: tell them by their layer or leave out what is not the ground's grid) of its level-15 pictures,
    // low and full, is red times a shade in 0.93..=1.07. The same set without the file: the checksum of its
    // colours is the one recorded on the base before Task 1.
}
#[test] fn a_changed_colour_is_drawn_without_a_new_start() {
    // build the pictures, change the colour in the file, look_again, build again: the new colour, and the brick's
    // `Drawn` is the same one (Arc::ptr_eq). A tree's model changed alone: the pictures are the same Arc.
}
#[test] fn a_square_begun_under_the_look_before_is_not_read() {
    // with the stamp in the key: a square put under the old stamp after the look changed is not in a picture built
    // under the new one.
}
```

- [ ] **Step 2: Run** the targeted run with the filters `overrides::tests::` and `world_bricks::tests::` and see the new ones fail.
- [ ] **Step 3: Implement.** In the log, a file's `ground:` entries join the line stage 2 writes for what "is not used by this game yet".
- [ ] **Step 4: Run** the same, then the filters `overrides_watch::`, `landmarks::`, `world_low_tests::`, and the self-test against the saved lines.
- [ ] **Step 5: Commit** "A set's look colours the ground of its bricks, and a changed colour is drawn without a new start".

### Task 5: The distant ground

**Files:**
- Modify: `crates/m7-app/src/world_bricks.rs` (`Bricks::distant`), `crates/m7-app/src/world_store.rs` (`World.mids`, `World.fars`, the loader's jobs), `crates/m7-app/src/world_view.rs` (when a mid or a far shown is out of date)
- Test: the tests of `world_store.rs`, and one beside `overrides_watch.rs`'s own, which is the model for it

**Interfaces:**
- Consumes: `Bricks::look` (Task 4), `road_view::with_area_look`.
- Produces:
  - `Bricks::distant` builds inside `with_area_look(self.look(), ..)`.
  - Every mid and far in `World` knows the stamp of the look it was built with. `World.fars` is behind a lock (today a plain list read once when the world opens).
  - When the set's look has another stamp, the loader threads build each mid and far in memory again and put it in the place of the one before: none is taken away first, and its `kids` are there throughout (D9). What arrives built under a stamp that is no longer the set's is dropped.
  - `WorldView` takes a mid or a far shown for out of date when the object in `World` is another one than the one it drew (today it looks at the cells under it and at how far the car moved).

- [ ] **Step 1: Write the failing tests.**

```rust
// world_store.rs
#[test] fn the_distant_ground_has_the_areas_colour() { /* a node of a mid and of a far inside the area, after World::open_round */ }
#[test] fn a_changed_colour_renews_the_distant_ground_in_place() {
    // open the world round a place, note its mids and fars; change the colour, look_again, let the loader work:
    // every mid and far there is another object with the new colour; at every step between, `ready_near(p)` is true
    // and `wanted_tiles(p)` is what it was; the tiles in memory are the same Arcs.
}
#[test] fn a_mid_begun_under_the_look_before_is_dropped() { /* one that arrives with the old stamp is not kept */ }
// beside overrides_watch.rs's test of what is drawn anew
#[test] fn a_saved_colour_shows_near_and_far_with_the_car_standing_still() {
    // the game's own view and watch on a made-up set: save another colour; within the watch's second and the
    // loader's turn the chunks, a mid and a far shown have it, and no frame between shows a hole (the entities
    // of a mid or a far are replaced when the new one is there, not before).
}
```

- [ ] **Step 2: Run** the targeted run with the filters `world_store::tests::` and `overrides_watch::` and see the new ones fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same, then `world_view::`, `world_low_tests::`, `landmark_drive_tests::` (the world still waits for a wall that may reach in), and the self-test against the saved lines.
- [ ] **Step 5: Commit** "The distant ground has the area's colours, and is renewed in place when they change".

### Task 6: The made-up area's look, Arco's, the measures and the documents

**Files:**
- Modify: `tools/made-up-area/make.py`, `tools/made-up-area/expected.json`, `tools/test-made-up-area.sh`, `tools/made-up-area/README.md`
- Create: `tools/made-up-area/overrides/ours/hill.ron`; `assets/overrides/ours/busa.ron`
- Modify: `assets/overrides/ours/files.txt` (written by `m7-overrides list assets/overrides`); `assets/overrides/LICENCE.txt` only if a source is new (none is: the colours are ours)
- Modify: `docs/design.md`, `docs/developing.md`, `docs/architecture.md`, `docs/real-roads.md` or `docs/building-a-town.md` where they say how a place's look is made, `CHANGELOG.md` ("Unreleased"), the spec's "Not checked" where this change checks one; `README.md`'s two pictures of Arco (`docs/img/arco-castle.png`, `docs/img/arco-cypress.png`) rendered again if the look of what they show changed

- [ ] **Step 1: The made-up area.** `hill.ron` has one area over a part of the made-up ground with `rock` and `steep` of made-up colours and `fade_m: 40.0`. `tools/test-made-up-area.sh` compares the set told its overrides with the same set told them less `hill.ron` (the two sets it has today differ in the bakers' rules too): a ground triangle well inside the area has the area's colour, and one outside the same colour in both. Run it.
- [ ] **Step 2: Arco's colours** (`assets/overrides/ours/busa.ron`, a file of its own: a game older than this change refuses a file with `look` whole). One area over the Busa as far as its bricks go (four corners, our choice), `fade_m: 40.0`, with `rock`, `steep` and `paved` only (the spec: what no season changes; the greens stay the code's, as the owner confirmed). Each colour is chosen by eye so that the game's picture at the photograph's place and hour sits beside the photograph: render with `7m --screenshot` (`M7_SNAPSHOT_AT_FRAME=999999`), compare, adjust, at most three rounds a colour. `drawn_from` says "By eye from our own photographs of December 2026: what no season changes." `docs/design.md` lists, for each colour, the photographs by their date and what they show, the value before and after, and that it is by eye.
- [ ] **Step 3: Pictures for the user**, outside the repository, in `~/data/7m/busa/photo-notes/ground-look/`: the cliffs of the castle rock and of the valley's west wall, a square of the old town, and one view from the air, each before and after, on `low` and `high`, with a `what.md`. Look at every one. The look is not called done before the user's answer comes through the coordinator.
- [ ] **Step 4: Measure**, one run each in an `alone` slot, at Arco with and without `busa.ron`: a brick joined (mean), a brick's pictures built (mean, `low` and `high`), a mid and a far built, peak memory, triangles (unchanged); how long a saved colour takes to show, near and far; and a brick's pictures built under a throwaway area of 4,096 corners over all of it (not in the repository). Write the table into `docs/design.md` with the binary's build settings. If a brick's pictures cost more than a tenth more to build under either area, stop and report before going on (the remedy would be a coarse grid over an area, or a lower limit in D7).
- [ ] **Step 5: Documents.** Beside what the files list asks: a colour's edge is as fine as the ground's triangles (2 to 32 m near, 64 and 256 m far), so `fade_m: 0` gives a stepped edge; a side of an outline is straight in the region's metres (D7); a look in `osm/` is not read by this change; a file with `look` is refused whole by an older game. Then `m7-overrides list assets/overrides`, the targeted tests of the folder (`placed_models_tests`, `licences`), and commit "The Busa's limestone and paving by area, the made-up area's look, the measures and the documents".

## After the last task

1. Ask the coordinator for the review (`workstreams tell`, wake), with the range of commits and the pictures' folder.
2. Fix what the review finds, with targeted runs.
3. Merge the latest main, then `scripts/check.sh` once; the self-test's lines against a build of that main.
4. Report: the commit, the round, the measures, what is assumed, what nobody tried, and the pull request's text in a file outside the repository (title on line 1). Push nothing.
