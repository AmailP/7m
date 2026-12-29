# The last six kinds of tree as model files: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`)
> syntax for tracking.

**Goal:** Kinds 3 (`scrub`), 4 (`orchard`), 5 (`reeds`), 7 (`citrus`), 8 (`palm`) and 9 (`broom`) are drawn from
`assets/overrides/ours/models/<key>.glb`, so that every kind of tree has a model, and look as they do now but where this plan says otherwise.

**Architecture:** As the kinds before (`2026-12-29-tree-models-round-olive.md`, `2026-12-29-tree-model-umbrella-pine.md`): Blender scripts
over `models/trees/tree.py` write the code's shapes 1 m tall. `tree.py` learns a bush and a leaf seen from both sides; the reader learns that
a kind's foliage may have several tones. The code's shapes stay for a set without the folder.

**Tech stack:** Blender 5.3.1 (Python), Rust (`m7-app`).

**Spec:** `docs/superpowers/specs/2026-12-28-overrides-design.md` ("Models"), stage 3 (issue #184).

**Base:** main 05afdcf2, branch `feat/tree-kinds-stage-3-the-rest`. One pull request, one full round.

**Who carries it out:** this session, task by task. The coordinator (feat/overrides-coordination) reviews this plan, then the code. The user
accepts the look kind by kind, from pictures. **A kind he does not accept leaves this pull request** and stays in code: each has a commit of its own.

## What each kind varies in code, and what a model makes of it

Read in `road_view::tree`; the triangles counted as drawn (a throwaway test, 29 December 2026), near / lighter.

| kind | what varies from tree to tree beside height, turn and shade | its model | code | model |
|---|---|---|---:|---:|
| orchard, 4 | nothing; 4 cm in the trunk's radius at any height | same look, the trunk as at 4 m | 40 / 22 | 32 / 16 |
| citrus, 7 | nothing; 4 cm likewise | same look, the trunk as at 3 m | 40 / 22 | 32 / 16 |
| broom, 9 | nothing; its foot 15 cm down at any height | same look, the foot as at 1 m | 18 / 6 | 18 / 6 |
| scrub, 3 | **one of three tones**, by the tree's key; its foot likewise | same look **if the reader takes tones** | 18 / 6 | 18 / 6 |
| reeds, 5 | **each blade's length**, 0.8 to 1 of the height; centimetres in the blades' width and foot | nearly: the lengths are the same in every clump | 8 / 8 | 8 / 8 |
| palm, 8 | nothing by chance, but **the fronds stop growing at 8 m**, and the trunk is 17 and 13 cm at any height | the same at 8 m only | 66 / 66 | 56 / 56 |

**Scrub needs the reader** (Task 2). With one tone all scrub would be one green, and it is the third commonest kind round Arco (counts below): a change
of look nobody asked for. The tones go into the file, `m7_tones` on `near`, and the game picks as the code does, `k % 3`.

**Reeds and the palm are questions of look for the user**, not settled here:
- Reeds: four blades of 0.87, 1, 0.80 and 0.93 of the height (our choice inside the code's range). The clumps are still turned and of different heights.
- Palm: exact at 8 m. The bakes there were before gave palms of 6.5 to 13 m, and a few of 2.8 m (`git show 466c660c`). At 11 m the fronds are 4.2 m long for the code's 3.0,
  the trunk 23 cm for 17; at 6.5 m 14 cm for 17; at 2.8 m 6 cm for 17. I would let it in if he accepts the pictures at 11 m, and else leave it in code
  until a file can say where a part stops growing.

**Who draws them today.** The join gives kinds 0 to 4 alone (`m7_scene::join::things::trees`, the one place that makes a tree of a set). Counted in the set
busa-v12, within 1.5 km each way of Arco: 14,945 round trees, 983 pines, 1,239 cypresses, 11,273 scrub (0.8 to 3 m, median 2.3) and **105,737
orchard trees** (3 to 4.5 m, median 3.75). So scrub and orchard trees are pictured as the set has them. **No set on this machine, nor the made-up area, has reeds,
citrus, palms or broom**, and the lot's trees are drawn by other code (`world::tree`): these four wait for the rules by area, as the olive does, and are pictured by a
throwaway build, labelled so.

## The shapes

In shares of the height, from the code. Every colour is the code's, sRGB.

| | trunk: top, radius | crown or bush | near | lighter | foliage | shade |
|---|---|---|---|---|---|---|
| orchard | 0.35, `0.025 + 0.04 / 4` | ball 0.36 about 0.62, flattened to 0.9 | 6 sides, 3 steps; trunk 4 | 5, 2; 3 | 0.17 0.31 0.14 | 0.88 to 1.12 |
| citrus | 0.25, `0.02 + 0.04 / 3` | ball 0.4 about 0.55, round | the same | the same | 0.11 0.26 0.10 | 0.9 to 1.1 |
| scrub | none | rings of 6: 0.6 at -0.15; 0.78 x 0.6 at 0.55 x 0.75, turned half a side; top 0.75 | 3 x 6 | foot to top, 6 | 0.34 0.39 0.21; 0.48 0.48 0.29; 0.20 0.28 0.14 | 0.9 to 1.1 |
| broom | none | the same with 0.8 for 0.75 | the same | the same | 0.86 0.74 0.16 | 0.9 to 1.1 |

- **Trunks.** Exact at round heights of our choice, inside the heights the code has given each kind: orchard 4 m (3 m: 0.105 m for the code's 0.115; 4.5 m: 0.158 for 0.152),
  citrus 3 m (2.6 m: 0.087 for 0.092; 3.4 m: 0.113 for 0.108). Their tops are inside the crown without a lid at both details (worked out: 0.010 of the height at the
  least, the orchard's lighter one; the test that is there holds it).
- **A bush's foot** is 15 cm down at any height in code. The model has it as at 1 m, 0.15 of the height, so that a bush of over 1 m stands deeper on a slope, not shallower; one of
  0.8 m, the lowest, has 12 cm. At the ground a bush of 2.3 m is about 3 % narrower, 4 cm in its radius (worked out).
- **Reeds**, at 2 m the code's: blade n turned by 1.7 n, foot 0.12 m out (0.06), half width 0.05 m (0.025), tip 0.3 further out; each blade seen from both sides; colour 0.64 0.66 0.40.
- **Palm**, at 8 m the code's: trunk of 3 sides in two pieces, radius `0.17 / 8` to 0.5 and `0.13 / 8` to 1, leaning 0.018 and 0.06; each with a lid of one triangle, as both tops can be seen; 7 fronds
  of length 0.38 bent in the middle, seen from both sides; trunk 0.50 0.42 0.32, foliage 0.30 0.46 0.20. The lighter shape is the same one, as in code.

**`tree.py` changes, and not a new helper beside it.** `build.sh` lists what a tree reads by name, and `tree.py` is the one name it knows: a new helper would change `build.sh` and so every
model's `built.txt`. A change of `tree.py` changes one line in those of the round tree, the olive and the pine; their `.glb` must come out the same to the byte. It is changed once, in Task 2.

## Global constraints

- No push, pull request or download without the user's word. Commits: `git -c user.email=862998+AmailP@users.noreply.github.com`.
- Runs go through `scripts/slot.py`; `M7_HOME` is a scratch folder; picture runs set `M7_SNAPSHOT_AT_FRAME=999999`. Own files outside the repository: `~/.cache/7m-trees-rest/`.
- `~/data/7m/bricks/busa-v12/v11` is read only.
- `models/build.sh`, the cypress's, the cars' and the landmarks' `built.txt` and every `.glb` that is there do not change by a byte.
- In `road_view.rs` only `tree`'s branch for a model (the tone) and `tree_model_tests` are touched; in `overrides.rs` only tests. The hillsides' clumps (`Call::Scrub`, `Call::Olive`) stay in code.
- Nothing in `ours/` is a figure read in open data. Every figure says its basis; all shapes are by eye, as in code, and held against no measurement.
- LF line endings; `cargo fmt` only on code changed.

## Review focus

1. The cypress, the round tree, the olive and the pine draw as before the reader's change, to the bit (Task 2: `the_cypress_is_drawn_as_before`, and the same for the other three).
2. `m7_tones` that is no list of colours is refused by the file's name, and the tree is drawn from code (Task 2).
3. A leaf keeps both its sides through Blender, whose merging of corners could drop one (Task 3, the counts and `each_leaf_is_seen_from_both_sides`).
4. The trunk of the orchard tree, the commonest tree there is, ends inside its crown in the lighter shape by a small margin (Task 1).
5. A folder with some of the files draws the other kinds from code (Task 1, `every_other_tree_is_the_codes`, the folder with the cypress alone, now with every other kind).

---

### Task 1: Orchard and citrus

**Files:** create `models/trees/{orchard,citrus}/{build/001-build.py,README.md}`; written by the build `built.txt` and the two `.glb`, and `assets/overrides/ours/files.txt` by `m7-overrides list`;
modify `crates/m7-app/src/tree_models.rs` (`TREES`, tests), `road_view.rs` (`tree_model_tests`), `overrides.rs` (tests).

- [x] **Step 1: Failing tests.** `TREES` gets both; a row each in `a_round_crown_stands_on_a_trunk_that_ends_inside_it` and in `each_tree_with_a_trunk_is_the_codes_shape` (kind 4 at 4 m, 7 at 3 m;
  `[(40, 32), (22, 16)]`); `only_the_foliage_is_shaded_from_tree_to_tree` gets `(7, "citrus", 0.9, 1.1)`; the kinds in `our_own_cypress_is_read`; the folder with the cypress alone is tried with every kind but 2.
- [x] **Step 2: See them fail** for want of the files:
  `scripts/slot.py small cargo test --profile quick -p m7-app --bin 7m -- tree_model overrides model_files placed_models`
- [x] **Step 3: The scripts**, as the round tree's, with the table's figures. Each built twice, the same bytes; the list; the READMEs in the pine's order.
- [x] **Step 4: The tests pass**, and `world_view::`, and `--test model_sources`. **One commit for each kind.**

### Task 2: Broom and scrub

**Files:** `models/trees/tree.py`; create `models/trees/{broom,scrub}/...` as above; `tree_models.rs`, `road_view.rs` (`tree`), `overrides.rs` (tests); the `built.txt` of round, olive, umbrella-pine, orchard and citrus.

**Interfaces, produced:**

```python
def bush(part, r, h, foot, sides, rings, material): ...   # the code's `dome`: rings=2 near, 1 lighter (the foot straight to the top)
def leaf(part, corners, material): ...                    # a flat piece as triangles, and again the other way round 1e-5 under it, which Blender's merging (1e-6) leaves
def say_tones(node, *rgb): ...                            # m7_tones: the foliage's colours one after the other, linear, the material's own first
```
```rust
pub(crate) struct TreeModel { pub near: Vec<Face>, pub lighter: Vec<Face>, /** sRGB; empty: the faces' own colour. */ pub tones: Vec<[f32; 4]> }
```

- [x] **Step 1: Hold today's trees.** On the unchanged code, `the_cypress_is_drawn_as_before` becomes `the_first_four_are_drawn_as_before`: the bits of kinds 0, 1, 2 and 6, both details, against constants recorded now.
- [x] **Step 2: Failing tests:** for a file with tones, `drawn` with keys 0 to 5 has the foliage `tones[k % n]` shaded by the tree, and a trunk its own colour; refused by name: tones that are no list, empty, not a
  multiple of 3, outside 0 to 1, or whose first is not the foliage's colour. For both kinds `a_bush_is_the_codes_shape`: at 1 m, at both details, the code's corners within 1 mm and its colours for keys 0 to 5, 18 and 6 triangles.
- [x] **Step 3: Implement**: the reader, one line in `tree`, the three functions of `tree.py`, the two scripts. Build the five trees that read `tree.py` and the two new ones: `git status` shows no older `.glb`.
- [x] **Step 4: Tests as in Task 1. Two commits:** broom with `tree.py`; scrub with the reader.

### Task 3: Reeds and palm

**Files:** create `models/trees/{reeds,palm}/...`; tests as above.

- [x] **Step 1: Failing tests.** `reeds_are_the_codes_shape`: at 2 m, 8 triangles, each blade's foot within 1 mm of the code's, its tip over the code's direction, at 0.8 to 1 of the height. `the_palm_is_the_codes_shape`: at 8 m, 56 triangles for the
  code's 66, the fronds' corners the code's within 1 mm, the trunk's corners at the code's radii round the same three points (its rings do not turn with the tree in code, so the corners themselves differ).
  `each_leaf_is_seen_from_both_sides`: for both, every face of foliage has one that looks the other way within 0.1 mm.
- [x] **Step 2: Scripts, READMEs** (what differs at 2.8, 6.5, 11 and 13 m in the palm's). **One commit for each kind**, so that either can go.

### Task 4: Pictures, measures, documents

- [x] **Step 1: Pictures**, 1600x900, pairs as before in one folder with a `what.md` that goes kind by kind. "Without" is a folder with main's four models. Scrub and orchard trees at Arco, near and far, on `high` and `low`. The other four by a
  throwaway build, never committed, that reads the round trees of a view as the kind at a height of its own: citrus 3 m, broom 2 m, reeds 2 m, palms 7 and 11 m; labelled so, both pictures of a pair from the same build.
- [x] **Step 2: Look at every picture**, then to the user through feat/overrides-coordination, with one question for reeds and one for the palm.
- [x] **Step 3: Measures.** Triangles of `low`'s heaviest view near Arco, with and without. The reader changes, so one pair of joining time and memory on `low` and on `high`, `scripts/slot.py alone`, as `docs/design.md`'s table has them.
- [x] **Step 4: Documents**: `models/README.md`, `models/LICENCE.md`, `SCENE-LICENCE.md`, `docs/design.md`, `docs/architecture.md`, `docs/world-publishing.md`, `docs/developing.md` (`m7_tones`; every kind has a model), `CHANGELOG.md`; `docs/manual.md` only if a picture shows a difference it speaks of.
- [x] **Step 5: The coordinator reviews the code.** Findings are fixed with targeted runs.
- [ ] **Step 6:** Main merged, `scripts/check.sh` once, last line `CHECK PASSED`, its self-test's lines against main's, built apart. The pull request's text in `~/.cache/7m-trees-rest/pull-request.md`. Report; no push.

## Review (feat/overrides-coordination, 29 December 2026)

Agreed, with these rulings:
- The tones go into the reader. They are a new word of the files' language: the pull request says so as a choice of ours for the owner to change, with the alternative (scrub left in code), and `models/README.md` lists it.
- The palm is pictured at 2.8 m too. If the user does not take it, it stays in code and the pull request says why. The bush's foot as at 1 m: yes.
- **Measures, beside those of Task 4, Step 3**: the time to draw out a brick's pictures (`world_bake::expand`, with the overrides entered) for a brick of the orchards, with and without, mean of three taken in turn, `alone`.
  If it costs more than a tenth more, stop and tell the coordinator before the documents. Every figure says its binary's build settings.
- The bits recorded in Task 2 are held only where they were recorded (`near::EXACT_HERE`).
- The READMEs of reeds and of the palm say why a leaf's second side lies 1e-5 under the first, and `each_leaf_is_seen_from_both_sides` holds them further apart than the merging's reach.
- The pull request has a line for each of the four kinds that no set draws.

What came out otherwise than planned:
- **A leaf's second side** does not lie 1e-5 under the first. `to_obj` also turns the faces to look one way, which made both sides look the same. `tree.py` writes a shape with leaves as it stands (`as_written`), the
  two sides in one place as in code; `each_leaf_is_seen_from_both_sides` holds that each face has exactly one that looks the other way. (The reviewer: better than the ruling.)
- **An unknown `m7_` word in a tree's file is refused**, asked for by the reviewer: a misspelt `m7_tones` would have made all scrub one green without a word.
- **Drawing out** the brick with the most orchard trees costs 3 % more near and 2 % less at the lighter detail (`docs/design.md`), within the runs' spread.
- **The look:** the user saw the pairs and takes all six kinds, the palm too, as it is at 2.8 and 11 m, though the reviewer and the author would have left it in code for now.
- **The code**, up to 0b0d0e75: nothing to fix (feat/overrides-coordination).
- **Main's cards** (each finished file says the fingerprint of its sources) came in before this went up. The six have theirs. `tree.py` is a source of the round tree, the olive and the pine, so their
  `.glb` do change, in the fingerprint alone: shapes, colours and all else in them are the same.
