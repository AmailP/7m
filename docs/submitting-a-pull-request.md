# How to submit a pull request

For everyone who changes the game, and for coding agents above all. Everything you need for a pull
request is on this page. The project's other rules are in [`AGENTS.md`](../AGENTS.md), building and the
tools in [Developing](developing.md).

**In short:** run the tests of what you changed and one short, fixed list. GitHub runs the rest. Nobody
has to run every test on their own computer, unless the change reaches everything (step 4).

## 1. Make the change

- You need Rust 1.97 or later ([rustup](https://rustup.rs)), and on Linux a few development packages: [Building from
  source](developing.md#building-from-source) lists them. The commands on this page are for a Unix shell; on
  Windows use Git Bash.
- Start a branch from the latest main, in a fork or in the repository. Its name says in a few plain
  words what the change does (`cars-from-data-files`).
- A commit is one change that makes sense by itself, with its tests and its docs, and a message that
  says what changes and why. Fold corrections into the commit they belong to before you push.
- Update the docs in the same change: what a player notices goes into [the manual](manual.md) and the
  [changelog](../CHANGELOG.md), what a developer notices into [Developing](developing.md). When the game
  looks different, renew the pictures that show it.
- Use our own names and our own material: no makers' or models' names, no copied text, drawings, photos
  or models. Say where each figure comes from, and mark what is estimated.
- La Scheggia, the roadster, drives exactly as before: her recorded trace is never recorded again.

## 2. Test while you work

Tests must not touch your own saved settings, so give them a folder of their own:

```sh
export M7_HOME=<a scratch folder>
```

Then build and run only what the change touches. For example:

```sh
# The physics: one test file.
cargo test --release -p m7-physics --test paciosa
# The game: one group of tests. The quick profile compiles again only what an edit reaches.
cargo test --profile quick -p m7-app --bin 7m course_tests::
# The self-test, when the change can show in how a car drives. It ends with SELFTEST PASSED.
cargo build --release -p m7-app
./target/release/7m --selftest
```

When the look changes, start the game and look at it too.

Begin with the tests you think may fail: the ones the change touches, the checks with little margin
(budgets, bands, speed floors), whatever failed before.

The tests that read the real roads pass without doing anything when they have no scene bricks, on
GitHub too. When you change the scene or the road view, run those it affects with
`M7_WORLD=<folder of bricks>` set.

### Which tests to write, and which to keep

A test holds a feature that a player or a developer relies on.

1. **Start from the feature.** The test's comment says which feature it holds and which fault it would catch.
2. **Keep the test that catches a fault no other test catches.** To find out, put faults into the code on
   purpose, one at a time, and see which tests fail.
3. **A past fault keeps its test.** The one that names it most directly stays; copies can go,
   after a trial.
4. **Pick the cases that differ:** the edges, one in the middle, and each kind of thing once (each car, each
   kind of wall). Drive every combination only when a fault needs it.
5. **Ask what the player would notice:** "did the wall stop the car?" comes before "is the sum in its band?".
6. **Test at the cheapest level that shows the fault:** a sum before a drive, a drive before a whole lap.
7. **A new test that takes over a minute on GitHub** says in its comment why it needs the time.

A test goes only after a trial as in rule 2. Its pull request shows the faults put in, which tests caught
each, and what still holds the feature. The faults themselves are never committed.

## 3. Have it read

Somebody who did not write the change reads it: another person, or a separate agent. Fix what they find and
have it read again, until nothing is left that must or should be fixed. List in the pull request what stays
open.

## 4. Before the push: your tests and the fixed list

Merge the latest main in. On that final code run the tests of your change once more, and this list. Its
tests take about 3 minutes on a fast Mac and longer on a computer with fewer cores; the build before them
comes on top.

```sh
export CARGO_BUILD_WARNINGS=deny
cargo test --release -p m7-cells
cargo test --release -p m7-physics --test regression
cargo test --release -p m7-physics --test soil step_cost_on_and_off_the_road
cargo test --release -p m7-scene --test join without_rules_the_trees_are_those_of_before
cargo test --release --config profile.release.package.m7-app.codegen-units=16 -p m7-app -p m7-controls -- \
    cutting_across_the_land the_trial_beside_the_carousel the_bowls_berm_gives_a_car_back \
    road_setup_beats_default_on_the_road the_self_test_prints_the_saved_lines \
    the_cypress_is_drawn_as_before what_each_car_draws todays_shaping_is_reproduced \
    one_cars_marks_are_the_same_to_the_bit the_lot_is_the_lot_of_today_to_the_bit \
    the_controls_are_calibrated_on_la_scheggias_lock old_jobs_are_forgotten \
    without_a_look_the_ground_is_as_it_was a_changed_colour_is_drawn_without_a_new_start \
    controls_rules:: browser_tests:: no_place_is_named_in_the_running_code \
    every_option_read_in_the_code_is_in_the_table no_picture_is_saved_past_this the_figure_code_ \
    no_car_is_named_in_the_games_code the_simulation_names_nothing_above_it \
    no_model_file_names_a_folder_of_a_machine built_txt_holds_the_files model_cards_tests:: \
    placed_models_tests:: every_car_has_its_recorded_files the_list_has_every_checksum \
    none_of_the_games_cars_is_missing a_tree_is_in_no_other_models_list the_manuals_tables_are_these
```

The list holds the long tests that GitHub skips, and those GitHub compares only roughly, because their
exact values are of a Mac with Apple silicon. One counts what GitHub cannot count at all: the work of a physics step (below). `m7-cells` and the game's tests from `controls_rules::` on are
there because they are quick, about two seconds on a fast Mac, and most of them only read the code and the
files: what may be named where, which files belong together. Any change can break them. A new test of this
kind joins the list.

### When the physics takes more work a step

`step_cost_on_and_off_the_road` counts the instructions a step of each car takes, and fails when a count is more than 3 % over the
recorded one. Look first for the cause, and whether it can be cheaper. Record the counts anew only

- when a change of the physics is worth what it costs: the pull request names the change, and by how much the counts rose;
- when a car comes in or goes, or a change makes the step cheaper.

```sh
M7_RECORD_COUNTS=1 cargo test --release -p m7-physics --test soil step_cost_on_and_off_the_road
```

It writes `crates/m7-physics/tests/data/step-counts.ron`, which goes into the same commit, and says by how much the counts changed.

The record is of one compiler and one processor, the maintainers'. With others the test passes and says `recorded for ..., not compared`, and on
a machine that cannot count, GitHub's among them, `not counted`. It records nothing there either: say so in the pull request, and a
maintainer runs the test, or records, before the merge. When the maintainers' own compiler or Mac changes, they record with
`M7_RECORD_COUNTS=setup`, on main as it is and in a change of its own, so that no change of the physics hides in it.

### Other computers, and other kinds of change

- **No Mac with Apple silicon?** Run the list all the same; it compares a little less exactly there, and the work of a physics step not at all. (On Windows
  nobody has tried it yet: if it does not run, leave it out.) Say in the pull request which computer it ran
  on. A maintainer repeats it on such a Mac before the merge.
- **A change to docs alone** needs no tests before the push, and GitHub runs none for it. `docs/manual.md`,
  `SCENE-LICENCE.md` and the `.md` files beside the models are read by tests: for them GitHub runs everything.
- **A change that reaches everything**, such as a new version of the engine, has the full round before the
  push: `scripts/check.sh`, whose last line is `CHECK PASSED`. It needs Python 3 and Rust's
  `wasm32-unknown-unknown` target, and runs on macOS and Linux. On Windows, ask a maintainer to run it.

## 5. Push and open the pull request

A coding agent pushes, and opens a pull request, only when the person it works for has said so.

Look first whether the branch already has a pull request that was merged or closed. If so, put the new
commits on a new branch from the latest main and open a new pull request.

The text says, briefly:

- what changes and why;
- how to try it, when a player can see or feel it: the command that starts the game at the right place,
  what to look for, and a picture when the look changes;
- what you ran, and what you did not;
- what is assumed, and what nobody has tried yet.

When you open the game for somebody to try the change, follow [the rules for demos](agents/rules-for-demos.md).

## 6. What happens then

| When | What | Who |
|---|---|---|
| On every push to the pull request, on the change merged with main | the other tests, the self-test, a check that the web version compiles | GitHub, about 20 minutes; for docs alone nothing is built or tested |
| When main has moved | main merged in, then step 4 again on the result | you |
| The merge | when GitHub's jobs and the fixed list have passed | a maintainer |
| Once a day on main, and before a release | the full round | the maintainers |

- After "Update branch" on GitHub the merge is there first: fetch it, run step 4 on it, and say in the
  pull request that it is still to pass, then that it did.
- GitHub's jobs are paid for by the minute: push when your own tests are green, not to find out whether
  they are.
