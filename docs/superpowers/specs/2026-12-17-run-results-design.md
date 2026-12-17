# Run results: clear totals, a playful finish, named bests, cones that stay

Date: 2026-12-17. Status: approved by the owner (a commented sketch, "Run results sketch" canvas), before planning.

## Why

The owner finished a test-yard run and read `TEST YARD 1:14.3 +33 s / finished / best 1:47.3`.
Nothing on screen said what the +33 s was, the run's total was nowhere, and the driving time
(without penalties) sat beside the best (with penalties), so the run looked faster than the
best when it was the same run. A player should see at once what they did, what it cost and how
it compares, and want another go. Knocked cones also vanish, which looks broken.

## Goals

1. **Cones stay where they land.** A knocked cone lies where the car left it until the next
   run or lap puts it back up (as now, `reset_cones_in` with `KEEP_CONES`).
2. **One kind of number: the total.** The clock on the readout is driving time plus the
   penalties so far, during the run and after it. Best times are totals too (as now).
3. **Penalties explained when they happen.** Each penalty shows a short pop-up with its reason
   and its seconds ("CONE +2 s", "GATE MISSED +10 s", "OVER THE LINE +3 s"), floating up and
   fading in about 1.5 s, at the top of the screen under the readout. The clock line shows the counts by kind (`cones 2 · gates 1`).
4. **A finish card that adds up.** On a finish (the yard's run, each circuit lap) a card
   counts up line by line, a short pause between lines (the loop's laps get the small lap
   card of goal 9 instead):

   ```
   TEST YARD — FINISHED
     driving time        1:14.3
     3 gates missed       +30 s
     1 over the line       +3 s
     ─────────────────────────
     total               1:47.3
   ```

   followed by its verdict (goal 6), and:
   - no penalties: a `CLEAN RUN` badge beside the total;
   - a station or challenge missed whole: the existing rule stands (no time, not a best), the
     card says `NO TIME: 1 CHALLENGE MISSED` in place of the verdict.
5. **A challenge starts when the driver asks, and asks who is driving.** Each place (the
   test yard, the scrub loop) has a start box. Stopped in it, the driver presses the start
   button (keyboard Y, D-pad down, the wheel's run button); a "Who's driving?" prompt opens,
   filled with the last name used, so one press confirms:
   - keyboard: type, Enter confirms;
   - gamepad or wheel: an arcade letter picker (up/down change the letter, left/right move,
     A confirms);
   - touch and the web build: the on-screen keyboard;
   - at most 12 characters; Esc or B keeps the last name (or `—` when there is none);
   - the game is paused while the prompt is open, and the prompt takes every key (Esc does
     not quit, letters are not shortcuts).

   Then the run is armed: the yard says "go when ready" and its clock starts when the car
   leaves the box (as now); the loop's start box lies inside the gate before the line, and
   the clock starts when the car crosses the line, so the first lap is a flying lap and laps
   then follow one another as now, under that name, until the driver leaves the loop or
   restarts. **Nothing is timed without a start**: driving over the loop's line without one
   starts no lap (today it does). Near a start box the readout says how to start
   ("stop in the box, Y / D-pad down to start").
6. **Two bests: this car's and the place's.** Each finish is compared with the driven car's
   best and with the place's record across all cars. The card's verdict:
   - beats the record: `NEW YARD RECORD!` (or `NEW LOOP RECORD!`), the old record with its
     holder, car and date, and the gain;
   - beats only the car's best: `NEW BEST!`, the old best with holder and date, the gain,
     and the record below it;
   - the first finish with this car: `FIRST TIME SET` (and a record if there was none);
   - neither: how far off the car's best it was, and the record.
   Both are always shown, each with its car's name, on the card and on the readout:
   `car best  1:47.3 · Anna · city car · 17 Dec` and
   `record    1:39.0 · Anna · hatchback 4x4 · 12 Dec`.
7. **What is saved.** `best_times.json` keeps, per place and car: best total, its driving
   time and penalties, the name, the date (local date of the finish), and the furthest
   station as now. The place's record is the lowest of its cars' rows (not stored twice).
   Files from before load: their bests show `—` for name and date until beaten. The last
   name used is kept with the settings.
8. **One button for the car's own control.** Only the city car has an opening roof and only
   the hatchback 4x4 a 4x4 lever, so the two actions (`Sunroof`, `Transfer`) become one,
   "car's own control (roof, 4x4 lever)": keyboard X (J kept as a second key), D-pad left;
   it does nothing on the other cars. The touch layer's ROOF button becomes that button,
   labelled ROOF or 4x4 by the car; a wheel's button bound to either does the same. Saved
   key maps binding either old action carry over to the merged one. This frees D-pad down
   for the start button; D-pad up stays "restart the run" (back to the start box, cones
   up, clock cleared, the name kept).

9. **Laps on the loop.** While driving: the lap number, the lap clock (a total, with
   penalties) and a live gap to the best lap of this visit at the same point of the lap
   ("−0.6 s", green ahead, orange behind). After each lap a small lap card at the top of
   the screen for about 4 s while the next lap runs, never pausing: the lap's total, its
   driving time and penalties, and BEST LAP (of this visit), NEW BEST (this car) or
   NEW LOOP RECORD when it is one, with the gain. A list of this visit's laps on the right
   (last 8, totals, the best starred). When the driver stops or leaves the loop, a session
   summary once: laps, best lap, average, penalties by kind and seconds, car best and record.
10. **Placement: nothing in the middle while driving.** The pop-ups, the lap card and the
   readout sit along the top; the road stays clear. The yard's finish card, shown when the
   car has stopped, may sit higher in the middle.

## Non-goals

- No change to what earns a penalty or how many seconds it costs (`CONE_S`, `MISSED_S`,
  `OVER_S` stay), and no change to the shortcut rule.
- No online or shared leaderboards, no table of several times per car: one best per place
  and car with its holder, and the place's record as the best of those.
- No driver profiles: the name is asked at each start and belongs to the run and its best.

## Anti-goals

- A readout that needs reading during a run: the pop-ups are short and the clock line stays
  one line.
- Any change to physics or to the roadster's trace: the cone fix touches only cones, and the
  self-test output must stay as it is for every car (cone lines included, unless a line
  exercised the bug; any such difference is reported, not hidden).
- Frames below 60 a second from the card or pop-ups.

## What exists today (facts the plan builds on)

- The cone bug: `cones.rs` `Cone::step` clamps every awake cone to the parking lot's walls
  (`LOT_HALF_X` = 100, `LOT_HALF_Z` = 60). The test yard lies south of the lot
  (`test_yard::BOUNDS` z 60.6 to 245) and the scrub loop east of it (`circuit::BOUNDS`
  x 100.6 to 520), so a cone hit there is thrown back to the lot's wall, up to some 185 m
  away. The fix keeps each cone inside its own place's bounds (the lot, the yard or the
  circuit, from the cone's spot in the layout), checked by a test that hits a yard cone
  and a circuit cone and finds each within a few metres of its spot.
- Penalties are counted by kind in `courses.rs` (`cones_hit`, `missed`, `over`) and summed
  by `penalties()`; the run's events are `Started`, `Finished`, `Reached`. The pop-ups need
  a new event (or a diff of the counts each step) naming the kind.
- The readout text is built in `course_run.rs` `readout()`; the finish note in
  `course_run.rs`'s `Event::Finished` arm. The HUD draws it (`hud.rs`, `route_readout`).
- Bests: `courses.rs` `Bests`, saved in `best_times.json` by the settings store.
- There is no text entry in the game yet: the name prompt is new, for keyboard, gamepad,
  wheel and touch. Esc quits the desktop game today (`input.rs`) and letters are shortcuts.
- Today the loop times a lap from any crossing of the line (`Phase::Idle` "cross the line to
  start"); the yard already has a start box and "go when ready".
- Pad today: D-pad down the 4x4 lever (`Transfer`, X), D-pad left the roof (`Sunroof`, J),
  D-pad up restart the run (`RestartRun`, Y), D-pad right the minimap.

## Approaches

1. **Text only, in the existing readout** (bigger lines, a breakdown, the name typed into
   the readout). Least work, but not playful: no animation, the breakdown crowds the
   driving view.
2. **A finish card and pop-ups as their own HUD pieces, the readout kept for the running
   clock (chosen).** The readout stays one compact line plus the next station; the card
   appears on a finish over the middle of the screen and leaves when the car drives off or
   after a few seconds; the pop-ups sit under the clock. Room for the count-up and colour,
   and the readout stays readable while driving.
3. **A separate results screen** that stops the game after each run. Clearest, but it
   breaks the circuit's flowing laps and makes a retry slower; rejected for that.

## Left to the builder

- Fonts, colours and timings within the HUD's existing look (bright colour for NEW BEST,
  a soft panel like the current readout); the owner sees screenshots before it is called done.
- How the card leaves (time, driving off, or a key), keeping a retry quick.
- The loop's start box: its exact spot inside the gate and its markings.
- Where the last name is stored in the settings.
- The touch on-screen keyboard's form in the web build.

## Docs and checks

- `docs/manual.md`: penalties and what they cost, the finish card, names on bests.
- `crates/m7-app/src/help.rs` and its README picture: the start button and the merged
  car's own control.
- `CHANGELOG.md` Unreleased; a new README picture of the finish card (1600x900, offscreen).
- Tests: cones stay near their spot in the yard and on the circuit; the total clock and
  counts; the card's lines for each verdict; `Bests` round-trip with the new fields and
  loading an old file; the record across cars; the name prompt's letter picker and its
  hold on keys; no lap without a start; the merged control on each car and the carried-over
  key maps.
- The full check list from `AGENTS.md`, the self-test diff, the web build compiles, and a
  separate reviewer.

## Calls made without the owner (check these)

- The yard's name is asked at its start box too, like the loop's, not after a best.
- No lap is timed without a start (today the loop times any crossing).
- Keys: start on Y and D-pad down, car's own control on X (and J) and D-pad left, restart
  on D-pad up. Proposed in conversation, not yet confirmed.
- The record is computed from the cars' rows, not stored.

## Addendum, 18 Dec: a challenge comes alive at its start

The owner's goal for the finished feature: spots where the challenges can start, start and
finish lines, and the cones appearing with a fade-in as the challenge begins; fun graphics,
informative, clean, complete, helpful.

11. **A start spot you can find.** Each place's start box (yard and loop) carries a marker
    seen from a distance while no run is under way: a soft column of light over the box and
    a "START" board beside it, both in the HUD's gold. It pulses gently when the car is
    stopped in the box (Ready), and goes away while the run is Armed or Running. The
    minimap shows a gold dot at each start box.
12. **Start and finish lines.** Painted chequered lines: the yard's start line at the box's
    exit edge and its finish across the last bay (the gap between the parked cars); the
    loop's start/finish line between its posts. The existing plain lines there are replaced,
    not doubled.
13. **The cones come with the challenge.** A challenge's own cones (yard and loop; never the
    lot's training cones) are not there while no run is armed: not drawn, not touched. When
    the run is armed (after "Who's driving?"), they rise out of the ground and fade in over
    about one second (`CONE_FADE_S`, a design choice), and only then is the run Armed and
    the readout says go. After the finish, knocked cones stay where they lie until the
    driver leaves the place (out of its bounds) or arms a new run; then they fade out and
    are put back. The restart key puts them back at once, as now.

Calls made without the owner for this addendum: the column of light and the board (rather
than an arch or flags), gold to match the HUD, one second of fade, cones fading out on
leaving rather than staying out for good.
