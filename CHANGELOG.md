# Changelog

## Unreleased

- `low` is now for old office computers with integrated graphics: it draws the painted
  sky of the web and iPad versions instead of the real day's sky (no atmosphere, adaptive
  exposure, glow or tone mapping), and every solid surface in its own colour without light
  and shade. On an Intel HD Graphics 630 a test build with these savings took `low`
  from about 18 to 95 frames a second. There is no time of day on `low`. A soft shade under the car keeps it on the
  road. `medium` and `high` are unchanged, and changing preset switches at once. The web
  and iPad versions are unchanged.

- The automatic graphics quality no longer gets stuck: on a slow graphics chip that ran
  `low` well, it used to step up to `medium` after two minutes and stay there at about
  10 frames a second. Now it steps back down after one stretch of 10 s, does not try that
  preset again, and remembers it for the graphics adapter, so later starts stay below it.

- Scene pack 4: the coast road now has Cefalù's town, with the old town's streets, squares
  and buildings between the coast road, the Rocca and the sea, and the Busa is rebaked by
  the same baker with the look it had. Both files are baked from one commit; the coast
  road's file is about 98 MB (it was 70 MB). A game of 0.3.0 or older reads scene pack 3.
- `low`'s triangle limit is 380 k (it was 360 k; the target stays 300 k), an assumption
  rather than a measurement: on a ten-year-old two-core Intel processor, release 0.3.0's
  `low` ran at 124 fps with a discrete card and 16.9 fps on the processor's integrated
  graphics with the same triangles, so on such chips the pixels decide the frame rate. With
  the town work's look, minor roads and tracks on `low` are drawn to 200 m (to any
  distance before): Cefalù's old town draws up to about 374 k.
- On the coast road a car can drive off the end of a railway bridge beside the track onto
  ground. Behind each bridge end the embankment is now as wide as the bridge between its
  parapets, 2.2 m past the end (up to 8 m on the skewed bridges), and slopes gently down
  to the track's shoulder. Before, a wheel there stepped down up to
  30 cm onto the shoulder, or fell up to 4.6 m to the ground beside the embankment; at the
  skewed bridges' sharp corners there was a gap up to 3 m long. Beyond the shoulder's
  edge a wheel still leaves the embankment, now off the side or back of that ground.
- Scene files are now format v9: the baker writes into each file the drawing rules it
  baked for, and the game draws Cefalù's town work by them rather than by the scene's
  name. The coast road baked with the town (the next scene pack) gets the town work's
  drawing; the Busa keeps the drawing of before, chosen in its spec; a file of format v8
  or older, such as the released scene pack 3, is read and drawn exactly as before
  (`m7-bake --info` prints which). A game of before this change cannot read a v9 file.
- With the town work's drawing, two faults that showed only with Cefalù's town are
  fixed: a long block's cuts into fronts keep 1.05 m clear of its corners (a cut a few
  centimetres from one left a sliver front whose coping stood in its neighbour, turned
  inward; cuts move in about 30% of the long blocks, Castel di Tusa's too, each front
  keeping its colour), and the ground beside a street whose earth strip rises up a bank
  stays under the strip's line (on Via dei Mulini it came to within 3 cm of the paving).
  What the wheels feel does not change.
- Cefalù's Via Pierre is no longer a driven street: its only way in is a passage under a
  house, which is not built, and entered from its far end against its one-way it was 24%
  steep with a bend barely wider than a car (a default awaiting a decision: measuring its
  corner from the lidar, or building the passage, are the other options). The baker
  leaves out any one-way street entered only through such a passage, and its
  continuation. In the released scene pack after the next rebake.
- Developers: the ground and minor-road tests keep their recorded figures per bake, chosen
  by the scene file's own checksum (`docs/developing.md`, "The earth's hash"): scene pack
  3's beside the coast road baked with the town, whose baker since pack 3 (retaining
  walls beside every street on steep ground) changes them all along the coast.

## 0.3.0

- Steadier frame rate at `high`: the sun's shadows are worked out only for the road view.
  Bevy also culled them for the two 2D cameras on the window, which draw none, and the
  minimap drew three shadow maps of its own on each of its 20 redraws a second. On the
  coast road at noon the slowest 1 % of frames went from about 109 to 138 fps (mean 218 to
  223 fps). The minimap now has no cast shadows; it showed them only on hilltops far above
  the car. `--bench`'s shadow draw count now counts the road view only (about 1,300
  before, 173 after), so earlier figures at `medium` and `high` are not comparable.
- Minor roads and tracks on the road scenes lie on the ground: their grey strip is laid
  on the terrain's own triangles as drawn, 12 mm up, where it used to hang about 12 cm
  over the ground (and dipped under it in places). A car on a track or a service road now
  stands on the strip, its tyres no longer sunk into it; the strip no longer shows gaps
  where the ground pushed through, stays on the ground under a viaduct and runs on over
  the hill at a tunnel's mouth. What the wheels feel there is the ground, as before; by a
  few retaining walls and tunnel mouths the strip, following the picture, stands off
  what the wheels feel. The strip casts no shadow of its own (it lies in the ground's):
  one mesh fewer in every shadow pass for each piece of the map with a track.
- The macOS app and dmg are signed with a developer ID and notarised by Apple, so macOS
  opens them without the quarantine workaround. `scripts/package-macos.sh` does it when
  given a signing identity and a notary profile, and the release workflow does it from
  repository secrets for tags (which fail without them) and for hand runs that ask for
  it; otherwise both sign ad hoc as before.
- A new app icon, a steering wheel with the "7m" mark and a mouse below it, on red under
  a chequered band, on macOS, Linux, Windows and iOS. Windows now shows it too: it is
  built into `7m.exe`, so Explorer and shortcuts show it, and the running game puts it in
  the title bar and on the taskbar. On Linux under Wayland the running game is matched to
  its launcher, so the taskbar and dock show the icon when the launcher is installed; an
  AppImage started on its own, with no launcher installed, still shows a generic icon
  there while it runs.
- The Cefalù town work draws differently, for now only in its region bake (`7m --scene
  cefalu-town`); the coast road gets this with the town in the next scene pack, and the
  released scene pack (`scenes-3`: `tusa-cefalu`, `busa`) looks exactly as before at every
  quality preset. On `low`: junction and square paving on a 3 m grid (1.5 m where a
  retaining wall's cut reaches; 1.5 m everywhere before) and buildings and walls drawn to
  200 m (350 m before), so Cefalù's paved old town and its houses stay within the `low`
  triangle budget (in a full bake of 2026-12-17 with the town, the worst `low` view along
  the coast road is 343 k triangles, Cefalù's old town); and a wall's foot reaches down to
  the lowest drawn ground under both faces and the ends (in that bake a wall face stood
  0.38 m over the drawn ground). On every preset, tall stone buildings (10 m or more to the
  eaves, in the baker's bare-stone colours: the cathedral, the old town's tall historic
  buildings) are drawn as monuments: one block in its stone, without a house's windows and
  door, a row of narrow openings high up. What the wheels feel does not change.
- Faster map edits: `m7-bake --region NAME --watch` bakes the region again after every
  save of its map files (the inputs are read once), and `7m --scene <region> --watch-scene`
  reads the scene again whenever the baker replaces it, rebuilding the world round the car,
  which stays where it is: an edit of Castel di Tusa is on screen about 12 s after the save
  on the test machine. Region bakes are faster with the same output (Cefalù 30 s to 18 s).
  `docs/building-a-town.md` describes how a place is made drivable.
- Cefalù in progress, as a region bake (`m7-bake --region cefalu`, `7m --scene
  cefalu-town`; not in the released scene pack yet): the centre and seafront inside a
  drawn outline, the old town's houses from the lidar where the map has none, the
  cathedral in stone with its two bell towers, the arched porch between them and the
  raised terrace with its stair, railing and palms in front, Piazza Duomo paved, the
  Lungomare's sea-side parking and promenade with its parapet and line of trees, and the
  old harbour's quay. The rounds of comparison with the orthophoto and public photos are logged in
  `docs/building-a-town.md`.
- Castel di Tusa streets: the lane from the station's parking to the street beside it is
  built (it ended in sand, and the street beyond started with a step the cars jumped
  off); one-way streets are no
  longer joined into one where both leave the same junction. In the released scene pack
  after the next rebake (Cefalù's Via Antonio Gramsci gains its last stretch with it, and
  stays apart from Via Luigi Pirandello). The low wall between Via Nazario Sauro and the
  beach is 0.6 m high (it stood 1.8 m, the default for a wall mapped without a height);
  a feature file sets a mapped wall's height with `wall_heights`.
- Village lanes whose dead end has no room to turn a car stay drivable and carry a
  no-exit sign at their mouth (11 in Cefalù's old town, none needed in Castel di Tusa; in
  the released scene pack after the next rebake).
- Cefalù streets: no house stands on Via Giovanni Meli's bridge any more (the lidar took
  the deck for a roof); Via Pierre is no longer built through the house it passes under
  (the lane beyond starts at the house's wall); Via Giovanni XXIII, mapped along a wall,
  moves off it into the street's room instead of shrinking to nothing; Vicolo Macello
  starts past the gap by the church of San Giuseppe that no car gets through. In the
  released scene pack after the next rebake.
- Village ground: a street's retaining wall stands behind its kerbed pavement, not on it
  (on Via Candeloro the bank rose a metre straight off the pavement's edge with the wall
  in front of it); a steep bank beside a street outside the village outlines gets its
  wall too (Via dei Mulini above the railway); a lane meeting a junction at its rim is no
  longer crossed by the main street's kerb (Via Bagni Cicerone): in the released scene
  pack after the next rebake. The paving by a wall through a junction no longer ripples
  along an off-centre lane (Via Pierre's end): a change in the game, but no place in the
  released scene pack (`scenes-3`) meets it (the ground the wheels feel there is exactly
  the same, checked on a 5 cm grid along every retaining wall), so it shows after the
  next rebake.
- The tuning page's address as a QR code: printed on the console at start (on a terminal; to
  a file the address only), and on a card in the game, the address under it, that stays
  until clicked (in place of the 20-second note). **show QR code** beside the address in
  the drawer's **Engine & setups** tab brings the card back. With `--control-lan` the code
  holds the network address, with `--control` this computer's, and the card says it opens
  on this computer only (with `--control-lan` and no network address found: to check the
  network connection and restart). On the touch layer a touch on the card does not reach
  the touch control under it. `--qr-card` shows the card in a screenshot run. The card and
  the drawer list each address with a label (with `--control-lan` this computer's too) and
  a **copy** button. Copying selected text in the game's panels (the setup drawer, the
  card) now works with Cmd+C on macOS and Ctrl+C on Windows and Linux in the desktop
  builds, with a note saying whether the clipboard took it (before, nothing reached the
  clipboard); cutting and pasting are unchanged. Cmd/Ctrl with C, V or X (Cmd on macOS,
  Ctrl on Windows and Linux) no longer also switches the camera, mutes the sound or works
  the car's own control (nor does it with A start an action bound to A alone). On
  the console each address stands alone on its line.
- Timed runs on the Test Yard and the Scrub Loop show one number, the total: driving time
  plus penalties, on the clock and in every best. A line under it counts the penalties
  (`cones 2 · gates 1`), and each one shows a pop-up as it is charged (CONE +2 s, GATE
  MISSED +10 s, OVER THE LINE +3 s, and RESET +5 s for R with the clock running). The
  penalties and what they cost are unchanged.
- The Test Yard ends with a finish card that adds up (driving time, a row per kind of
  penalty, total) and a verdict: NEW YARD RECORD!, NEW BEST!, FIRST TIME SET or how far
  off the car's best; CLEAN RUN for a run with no penalty, NO TIME for a shortcut. The
  Scrub Loop shows the lap number, a live gap to the best lap of the visit, a small lap
  card after each lap, a list of the last 8 laps and a summary when you stop or leave.
- A run starts when you ask: stop in the place's start box and press Y (gamepad d-pad
  down; a wheel's new **Start run** button; **Start the run** in the touch menu), and
  "Who's driving?" asks for a name (up to 12 characters; the last one is offered; typed,
  picked with the d-pad or the wheel, or tapped on touch; the game waits while it is
  open). The Scrub Loop no longer times a lap from any crossing of its line: it has a
  start box on the home straight, and the clock starts at the line after a start.
  Restarting the run (Cmd-Y / Ctrl-Y, gamepad d-pad up, a wheel's Restart run button) goes
  back to the box with the name kept. The restart was Y alone before; a saved key map
  that holds only that old default gets Cmd-Y.
- Best times are kept per place and car with the driver's name and the date, and each
  place has a record, the best of its cars. The readout and the cards show both. Old
  `best_times.json` files load; their bests show a dash for name and date until beaten.
  The last name is kept in `driver.json`.
- The car's own control is one key: X (J too), gamepad d-pad left, the touch layer's
  ROOF / 4x4 button, a wheel's new **Car's own control** button. It opens the city car's
  roof or moves the hatchback 4x4's lever, and does nothing on the other cars. Saved
  keys for the old 4x4 lever or sunroof carry over. The gamepad's d-pad down, which was the
  lever, now starts a run.
- Knocked-over cones now stay where they land. In the Test Yard and on the Scrub Loop a
  cone was thrown back to the parking lot's wall, some 185 m away; each cone now keeps to
  its own place (the new Scrub Loop has no cones). A cone's contact with the car is
  worked out from the shape of its flank and the car's outline, and a hard hit folds its
  wall (a gentle one bounces it off); see [design.md](docs/design.md).
- A challenge comes alive at its start: a column of gold light and a START board mark
  the Test Yard's and the Scrub Loop's start boxes (a gold dot on the minimap), start
  and finish lines are painted chequered, and the Test Yard's cones are not there until
  its run is started, then rise out of the ground over a second. Knocked cones stay where
  they fell until you leave the place or start again.
- A tuning page in the browser, for a second screen or a phone or tablet: live telemetry
  (speed, gear, revs, pedals, steering, a g-g diagram, each tyre's load, slip and sliding,
  a plot of the last 20 seconds), the drive summary, every setting of the setup drawer on
  its own tab, and the engine, tyres and saved setups. `--control` serves it on this
  computer, `--control-lan` also to phones and tablets on the network, `--control-key`
  keeps the same key between runs. The address, key included, is printed at start, shown
  when the game opens and kept at the top of the drawer's **Engine & setups** tab; the HUD's
  badge reads **WEB** while a page is connected. The control port now closes a connection
  whose first line is neither a JSON object nor an HTTP request, and its JSON-lines
  channel answers this computer only: before, a web page in a browser on the same
  computer could have sent setup commands to a game started with `--control`.
- A second real-road scene, still in the making: `busa`, the plain at the head of Lake
  Garda. The SS45bis round Riva del Garda and Arco (10.1 km) and the streets of Riva's
  centre, from the Province of Trento's lidar and OpenStreetMap; the car starts in Viale
  Giancarlo Maroni by the lake. The lake road from Riva to Torbole (the SS240, 4 km along
  the shore, two tunnels under Monte Brione, the Sarca bridge) is drivable too, and so
  are the road from Torbole up to Nago and the one from Nago to Arco: a round trip of
  about 17 km. `7m --scene busa`, or G; on Windows, "Play - Busa, Riva to Arco".
  For it the baker reads lidar tiles in the ESRI ASCII grid format, and a scene can skip
  stray road-number tags, take a circle as a drivable area and start on a side street.
  The credits on the help card and in `SCENE-LICENCE.md` name the Autonomous Province of
  Trento's lidar (CC BY 4.0) beside the Tusa scene's sources.
  `tools/fetch-data.sh busa` fetches its sources: the lidar and Copernicus tiles, and
  OpenStreetMap's roads and buildings as they were on the day the scene was made, which
  the baker verifies.
- Scene pack 3: the Busa is in the scene pack and in every package (about 86 MB more),
  beside a new bake of the coast road (format v8, signs off the carriageway), both baked
  from the same commit.
- Road signs no longer stand on the carriageway where a junction's paving or a second
  lane left them no room at the edge of their road: they stand at the first clear ground
  to the right of their crossing, or are left out (bakes from now on).
- Lakes: a road scene can have lakes and reservoirs, each at its own level, measured from
  the terrain data (Lake Garda at 64.93 m, Lago di Tenno at 573.73 m, 83 more in the
  distance round the Busa), with a shore band of shallow water like the sea's. A scene
  need not have a sea. Scene files are now format v8, which also holds ground above
  605 m (the old limit); files of older formats are still read.
- The coast road (Castel di Tusa to Cefalù): the railway is felt as it is drawn. A car on
  the track rides on the ballast, the sleepers and the rails (before, it sank into them
  and stood on the ground under the bed) and on the rail bridges' beds; under a rail
  bridge the road is felt, not the bed over it. The bed is made once as triangles and the
  same triangles are drawn and felt; the rails are now the standard gauge apart. At the
  level crossings the rails are flush with the asphalt (before, they stood up to 13 cm
  proud where the road's crossfall left it lower) and drawn on it like paint. Everything
  on the track grips like ballast. The bank's sides are steep faces, and a
  limit of the model shows there: from the ground beside the track a side up to 0.6 m
  tall is felt as a step, a taller one (about 2 % of the bank) is not felt and the car
  runs into the drawn embankment.
- The kerbed pavements, beside the coast road and in the villages' streets, are felt as
  they are drawn: a wheel on one rides on
  its top (before, it sank into the slab to the ground under it) and grips as on
  paving. The slab is made once as triangles, drawn and felt alike. A kerb never lies on
  the asphalt: on the hairpin of Via Dante Alighieri the inner pavement no longer folds
  over the road (it ends with a short gap at the corner), and on a few bends a sliver of
  a centimetre or two along the kerb's road side is left off.
- The station platforms are felt as they are drawn: a car on one rides on its top (before,
  it fell through to the ballast under it) and grips as on paving. Their backs and ends
  are closed, steep faces down to the ground, where the open slab showed before. Where a
  second track runs in beside a platform, the platform now stops short of its ballast.
- The rail bridges' decks are felt between their parapets beside the bed (before, a
  wheel that left the ballast on a bridge fell through the deck); they look as before.
- The sun stands where it really stands over the coast at the shown time, and the sky
  follows it: blue midday, golden hour, sunset and dusk, with the light, the shadows and
  the haze on the far hills coloured by the air (Bevy's atmosphere) and an exposure that
  adapts as an eye does. The shown time is the computer's clock in Italian time, moved by
  the drawer's new **Time of day** row (-12 to +12 hours in 15-minute steps, saved in
  `sky.json`), which also shows that day's sunrise and sunset. `--time HH:MM` or
  `--time YYYY-MM-DDTHH:MM` fixes the sky's time for a run; a screenshot's `.txt` keeps
  it. No night yet: after dusk the light stays at the end of civil twilight. Desktop
  only: the web build and the iPad keep the painted midday sky. The sun has a glow round
  it (bloom on the 3D view only: the HUD never glows), so it reads as a sun. Under it
  the ground casts shadows (quality `medium` and `high`): a slope, a bank or a ridge
  kilometres away that hides the low sun puts the road, the car and the trees in its
  shade, within the shadow distance of the camera (100 m on `medium`, 650 m on `high`:
  as far as the trees are drawn, so the road ahead no longer shows in the dawn sun and
  then falls into a shadow as the car nears it).
- The Test Yard shows its way round: faint tyre marks of the intended line through each
  challenge in order (darker before the stops, dashed for the reverse into the gap), and
  a weathered board beside the start box with a plan of the yard, the same line dashed
  on it and small arrows where the way could be read two ways. The start box has its
  "1". Drawing only.
- The parking lot's parked cars are now the vans, saloons and sports saloons parked on
  the coast road, in their period colours, instead of blocky stand-ins; they stand where
  the stand-ins stood, and hitting one feels as before.
- The parking lot's asphalt and the training area's grounds look like real surfaces:
  old asphalt with lighter and darker patches, bleached bays, dark wheel paths down the
  aisles, repairs, sealed cracks, oil stains in the bays, tyre marks round the cone
  circle and through the slalom, and worn paint; on the training area a rolled gravel
  yard with wheel lines along its track, and each strip and ramp in its own tone and
  grain (stones on the gravel, puddles on the mud). The Test Yard's asphalt is the lot's,
  its wet pad darker with standing water; the yard's two parked cars are real cars too.
  Look only: every surface grips and rides exactly as before.
- A timed run on the coast road (`tusa-cefalu`): from the Lampare, the beach below the
  castle at Castel di Tusa, 22.6 km west to Cefalù, with ten splits at named places (Camping
  Lo Scoglio, Galleria Tonnara, Milianni, Ponte Pollina, Spiaggia Rais Gerbi, the level
  crossing of Santa Maria, Bivio Castelbuono, the level crossing of Sant'Ambrogio, Fiume
  Carbone, Contrada San Cosimo), about 2 km apart. `--at lampare` or the run's restart key
  (Cmd-Y / Ctrl-Y, gamepad d-pad up) puts the car at the start; the clock starts at the
  line, with no start box or name prompt. Each split shows its time and the difference to
  the car's record, in the same readout as the yard's and the loop's, with this set-up's
  best and the course's record under it (driver, car, day). The course's
  points are found by name in the scene when it loads, so a new scene file that moves the
  finish moves the line; each record notes the course version it was set on, older versions'
  records are kept, and times compare only like for like. Records by driver and by car
  set-up (engine, tyres, gear changes, input aid, road roughness or wet) with their splits,
  the day and the game's version, in `road_records.json`; the drawer's new **Records** tab
  shows them and sets the driver's name (`--driver` for one run). A run with a split missed,
  autodrive, a setup change on the way or a slowed clock (under 20 frames a second) is shown
  but not kept. On the road: chequered bands and a gate over the road at the start and the
  finish, a yellow band at each split, and while the clock is going a row of cones across
  each of the 27 side roads that meet the route (found from the scene's roads). The readout
  calls the finish in the last 1.5 km, says when the car is off the route, and when a run
  ends on the way says why for 30 s. R keeps the clock going on the coast road, and so does
  a wrong turn. The log has a line for the start, each split, the finish and a run's end.
- Castel di Tusa: no more torn ground and pale shards across the lanes near the village's
  retaining walls. The ground was cut along a wall's line carried on for metres past the
  wall's bends and ends, and at a bend the side of the wall a point stood on was left to
  the last digit of a distance, so the Linux and macOS builds drew that ground
  differently. It is now cut only where the wall itself crosses it, the same on both.
- A minimap in the top right corner: the ground seen from straight above the car, heading
  up, with a yellow arrow for the car. U (remappable) or the gamepad's D-pad right steps it
  through near (400 m across), wide (1200 m) and off. A second camera draws it 20 times a
  second, so it costs little frame rate. Not on the iPad.
- A car change (O, the drawer's Car row, the touch menu) leaves the new car where the old
  one stood, facing the same way, stopped and set down on the ground there; the cones
  stay as they lie. Until now it went back to the scene's start (or the `--at` start).
  Back to the start still goes to the start, `--at`'s included. On the Scrub
  Loop and the Test Yard a run under way still ends with the change: the new car begins
  a fresh run. On the coast road it ends too and the readout says why; the new car stays
  where it stood, and the run starts again from the Lampare line (the restart key).
- Back to the start is Cmd-R on macOS and Ctrl-R on Windows and Linux (in the browser:
  Cmd-R on a Mac, Ctrl-R elsewhere, and Backspace too, in case a browser keeps those
  keys for its page reload). R alone is still the reset where you are, and does not
  also fire with Cmd or Ctrl held. Keys in the Keyboard tab can now be bound with Cmd or
  Ctrl (saved as `"Mod+KeyR"` in `controls.json`). A saved `controls.json` holding the
  old default, Backspace, gets the new one. The touch menu, gamepad and wheel buttons
  for it are unchanged.
- The chase camera turns round when you reverse: once reverse is engaged and the car is
  not going forwards faster than 3 km/h it swings round the car in about 0.7 s to look
  the way the car goes, and swings back, the mirror image, when a forward gear is engaged
  and the car is not going backwards faster than 3 km/h. Neutral changes nothing. A
  short delay and the gear, not the speed alone, keep it still on a hill start rolling
  back or a quick shift through R. It swings round the side with more room and comes
  in at once past a wall beside the car; the overhead view turns round instead when its
  spot is inside or behind a building. The drawer's new **Reverse view** row chooses
  **turn round** (the default), **overhead** (straight above the car, nose up) or
  **off**, saved with the graphics quality; `--reverse-view` sets it for one run. Replays
  turn the camera where the drive did. `--autodrive-reverse` backs the car straight up,
  for pictures.
- A stronger handbrake on the hatchback 4x4, the city car, the cup hatchback and the
  saloon: a full pull now locks both rear wheels at speed on dry tarmac, as it already
  did on the roadster, and the fronts keep turning, so the handbrake turn works on
  them. Their handbrake was an assumed 250 to 400 Nm per wheel, about half of what
  locking takes; it now comes from an estimated lever-and-cable linkage (400 N at the
  grip) and each car's own rear drums: 707, 650, 688 (the cup hatchback as the road
  car) and 874 Nm. The race-trim cup hatchback has a longer lever of its own (9 to 1
  against 7 to 1, an assumed part) for 1017 Nm: with the road car's lever its loaded
  outside slick kept turning in a turn. The roadster is unchanged. One exception: with
  the 4x4's lever in nothing locks (the coupled axles share the handbrake over four
  tyres). A saved setup that set the drawer's **Handbrake torque** itself keeps
  its figure.
- Two more places outside the parking lot, each through a new gate. Through the east
  wall, the Scrub Loop: a dirt circuit of 1.43 km over gently rolling land, in the manner
  of a club motocross or rallycross track, driven anticlockwise with no straight edge or
  square corner: a long sweep, a ford 15 cm deep at the bottom of a dip, esses, a banked
  bowl of dry sand, whoops, a tight hairpin, a climb of up to 9.6 % to a hilltop 12.5 m
  up, an off-camber drop into shallow ruts, a long carousel round a knoll and a last
  hairpin onto the home straight. Ten stations, each a line marked by a pair of small
  orange flags; the start/finish line under a chequered banner. One harder way, the
  Trial, goes straight on through a bog and up and over the knoll (up to 24 %) where the
  lap goes round it: quicker than the carousel for no car at the careful pace, and only the 4x4, the bus and the
  cup hatchback on road tyres get through it. Every car gets round the lap itself at a
  careful pace, in about 2:26 to 2:35. Low windrows of loose dirt line both edges of the
  track, growing into berms on the outside of the tight bends; the land off the track is
  loose gravel and soil, where a spinning wheel digs in. Cutting across the land does
  not pay. The trees' trunks, the rocks, the spectators' rail and the marshals' hut are
  solid; the bushes are not. The whole place is drawn in low-poly facets as one
  surface, the very triangles the wheels run on: packed ochre and red-brown earth with a
  darker worn line, dust at the edges, dry grass with olive and green patches and bare
  stony soil, scattered bushes, rocks and trees, and a spectators' bank. The ford's water
  is drawn only: the tyres run on its bed, with no water drag or spray yet. Through the south
  wall, the Test Yard: an asphalt driving-school course of ten challenges (start box,
  slalom, a lap of a wet pad with 0.71 of the dry grip, a drift exit gate, offset gates,
  a stop box, a full turn, a figure of eight, a hill start on a 12 % ramp, reversing
  into a gap between two parked cars). `--at circuit`, `--at yard` and `--at` with a
  station's or challenge's name (`circuit-hilltop`, `yard-park`, ...). The tyres sound
  and mark the loop's gravel, sand, loam, earth and mud and the yard's asphalt as they
  do the training area's.
- Timed runs on both: the clock, penalties (2 s a cone knocked over, 10 s a gate or
  check missed or the hill start's line run over, 3 s over the stop box's line or
  stopped a little over the hill start's) and the next station at the top of the
  screen; flying laps on the loop, and the furthest station for a car that cannot get
  round; best times per place and car saved in `best_times.json`. Drive round a station
  or challenge and the lap or run is shown with no time and never kept; run wide past
  it and it costs 10 s. The yard's run starts only after a stop
  in the start box. Times are taken where the line is crossed, not at the frame. Cones
  stand up again for each run and lap. A run under way survives up to 10 s off its
  place's edge, in the lot or on the other place's ground. Y (gamepad d-pad up, or a
  wheel button bound to **restart run**) restarts the run.
- R on the Scrub Loop and in the Test Yard puts the car down at the nearest safe spot on
  the way it was on (firm, clear of cones, posts and parked cars; level in the Test
  Yard, on the Scrub Loop on a grade of at most 10 %, where every car's handbrake holds,
  and out of the ford and the whoops' hollows), facing the way round, never past a
  line not yet crossed and on the Scrub Loop never ahead of the car; from the land beyond a windrow, back onto the way it left. With
  the clock running it costs 5 s and the run goes on. Elsewhere R still puts the car
  back on its wheels where it is.
- The tyres sound and mark the ground they are on, wheel by wheel. Every tyre now makes
  a rolling roar on every ground, asphalt included, growing with speed (about 9 dB a
  doubling) and fading to nothing at a standstill; at a steady 50 km/h on asphalt it
  sits a little under the engine. Asphalt and concrete keep the same squeal and the same
  black marks. Off them there is no rubber squeal: gravel is louder, a dense crunch of
  stones under the tread with the odd bigger one standing out, and stones thud against
  the floor when the tyre slips; grass, sand and mud are quieter and low, dry sand
  rushes only when a tyre really spins or slides, mud sucks and slaps irregularly (more
  the deeper the tyre sinks), bare rock roars and keeps half the squeal, and a wheel
  bouncing through ruts drums. Nothing hisses or rings, and at walking pace all of it
  is quiet. All the sounds are synthesised.
  Loose ground takes a print wherever a loaded tyre rolls, not only when it slides:
  stone lines on gravel, flattened grass, brown earth, a pale line in dry sand, dark wet
  sand and mud, darker and wider the deeper the tyre goes, wider and scuffed in a slide;
  rock and ballast keep only faint scuffs. Prints lie on the drawn ground and share the
  skid-mark budget of the graphics preset. `--autodrive` started on a training strip
  drives down it.
- The hatchback 4x4, the city car and the cup hatchback rest on their outer skin's
  corners (wing corners, the front panel, the rear quarters) when on their side, roof
  or nose, so the drawn body no longer sinks up to 24 cm into the ground there. Door
  mirrors still go into the ground, as they would fold. The roadster is unchanged.
- A car rolling down a bank no longer comes out of it with its body pushed in by up to
  0.7 m: a body point keeps a dent only while it is pressed into the ground, by its depth
  across the surface (not by the height of a slope it slid into). A body point pressed
  past its crush load into a steep face (a kerb's side, a wall's face) is pushed back out
  square to the face, whichever way it lies, not up over it. A car dropped on its roof
  from 10 m comes back up at most about 1 m.
- A car put back on the road (reset, or a new start) is lifted clear of a kerb or wall
  under its wheels or body, not just of the ground under its centre.
- The earth drawn behind retaining walls is now ground: a car can stand and drive on it,
  where it used to sink through it (up to 4.5 m) and roll down the hill under it. The low
  setting now draws it behind every wall, as the others do.
- A start in the parking lot more than about 130 m from its centre (`--at ramp-20`,
  `--at circuit-hilltop`, `--at yard-park`) no longer draws the car and the camera away
  from the lot's world: the lot keeps its drawing origin at its centre.
- An off-road training area outside the parking lot, through a new gate in the middle
  of its west wall: eight flat strips of asphalt, gravel, grass, wet sand, dry sand,
  clay, a shallow mud pit and deep mud; slope ramps of 10 to 50 % in concrete and of 10
  to 30 % in dry sand and in loam, long enough to stop and start again half way up;
  side slopes of 15 and 25 %; an axle twister that lifts a wheel; ruts; steps of 15 and
  25 cm; a ditch crossed at an angle; two sharp crests. Each is labelled on the ground.
  `--at offroad` starts at the gate, `--at` with a piece's name (`dry-sand`, `ramp-20`,
  `twister`, ...) before it. What every car manages on each is in the guide. The lot
  itself drives exactly as before.
- The city car you drive has clear glass: its side windows and rear window are cut out
  of the paint behind them, so the cabin shows through every window, and all its glass
  has a light tint instead of the dark one. Parked city cars are unchanged.
- Hatchback 4x4 cockpit: the road and the cones ahead no longer show through the car
  between the dash and the bonnet, or beside the feet of the screen pillars. The dash top
  now runs forward to the foot of the screen, following the bonnet's curve across the
  car, and the pillars' feet are lined inside.
- `7m --help` lists every option, by group: its argument, what it does, the values it
  takes (cars, scenes, each scene's `--at` names, each car's setups, the drawer's tabs,
  cameras, qualities, ...), its default and an example. A wrong command line (an unknown
  option, a missing or wrong value, an option twice, an `--at` name the scene does not
  know, a `--setup` the car does not have, a road scene not baked) stops 7m with a message
  naming the problem and the valid choices, exit status 2; before, most of these were
  ignored and the game started anyway.
- The start chosen with `--at` stays the start for the run: back to the start puts the
  car there, not at the scene's own start (a car change keeps the car where it is, see
  above). On
  another scene the car starts at that scene's start; back on the first, at the chosen
  one.
- A fifth car to drive: the saloon, a mid-size three-box four-door family saloon of the
  mid 1970s (a 2.3 litre V6 of 108 PS in front, four gears, rear drive, an open
  differential in a rigid axle on four links). O cycles roadster, hatchback 4x4, city
  car, cup hatchback, saloon; `--car saloon`, `?car=saloon` on the web, or the drawer's
  **Car** row. Drawn as a four-door of the parked saloon's size with the wheels and the
  axle where the physics puts them, clear glass all round with the cabin showing
  through it (seats, door linings, dashboard, parcel shelf), wipers, an exhaust tip.
  Its own cockpit, left-hand drive: a wide flat
  dashboard under the screen's foot, a hooded binnacle with a speedometer (to 200 km/h)
  and a rev counter (to 7000, red from 5700) that follow the car, a fuel and a
  temperature gauge that do not, a thin-rimmed two-spoke wheel that turns four turns
  lock to lock, a floor lever that follows the gearbox. The road shows from about 8 m
  ahead of the driver's eyes, hidden nearer only by the bonnet. A smooth six-cylinder
  note, cameras, contact outline, setups (folder `saloon`). The Car row has **Paint**
  (any palette colour, every second one with a black vinyl roof; saved in `car.json`;
  `--paint` for one run when the saloon is driven). New tunables: its tyre pressures
  (they set the tyres' radial rate only) and its front and rear springs by their rates at
  the spring. The keyboard traction aid watches its rear wheels. The self-test drives
  it: launch with and without the aid, up through the four gears and a stop, slalom, a
  stop from 80 km/h (with the order the wheels lock in), a constant-radius lap with the
  inside rear wheel's slip, the speed bump and the kerb (front wheels). Off the
  road it is a rear-drive car on road tyres with an open differential: what it manages
  in the training area is in the guide with the other cars.
- The web page's car links now include the cup hatchback (it was missing) and the saloon.
- A sixth car to drive: the bus, a forward-control bus of the early 1960s with a row of
  side windows (an air-cooled 1.5 litre flat four of 44 PS behind the rear axle, four
  gears, swing half-axles with reduction gears in the hubs, torsion bars all round, drum
  brakes, cross-ply tyres). O cycles roadster, hatchback 4x4, city car, cup hatchback,
  saloon, bus; `--car bus`, `?car=bus` on the web, or the drawer's **Car** row. Drawn in
  the parked van's size by a builder of its own, on the wheels where the physics puts
  them (the rear wheels lean as their swing axles rise and fall): two-tone with the
  white V down the front panel, a split screen, clear glass all round in rubber
  surrounds with the benches showing through, door lines, louvres, mirrors, wipers, the
  engine and its silencer under the tail. Its own cockpit, left-hand drive, the driver
  over the front wheels: a painted metal dashboard with one round speedometer in a pod on
  its top edge, read through the wheel (to 120 km/h), that follows the car and no rev counter (the HUD keeps its own, to 5000, red
  from 4300), a large thin-rimmed wheel lying nearly flat that turns 2.8 turns lock to
  lock, a long floor lever that follows the gearbox. The road shows from about 4.5 m
  ahead of the driver's eyes. A flat-four note, a higher and more distant chase camera,
  contact outline, setups (folder `bus`). The Car row has **Paint** (six period colours
  under the white upper half; saved in `car.json`; `--paint` for one run when the bus is
  driven). New tunables: its tyre pressures (they set the tyres' radial rate only) and
  its front and rear torsion springs by their rates; the coil spring and perch rows are
  not shown for it. The keyboard traction aid watches its rear wheels. The self-test
  drives it: launch with and without the aid, up through the four gears and a stop,
  slalom, a stop from 60 km/h (with the order the wheels lock in), a constant-radius lap
  until the tail steps out (with how far the swing axles lift the tail), the speed bump
  and the kerb. It is slow (0 to 80 km/h in about 16.5 s, about 113 km/h flat out), rolls
  about 8 degrees per g and corners at about 0.55 g, the tail leading from about 0.35
  g: the guide says how to drive it.
- A car hitting a guard rail, barrier or wall from the side no longer rides up and over
  it on ground that falls towards it (the hatchbacks, tall from sills to roof, could go
  through a rail this way).
- A fourth car to drive: the cup hatchback, a five-door front-drive supermini of about
  2000 prepared for one-make club racing (stripped, caged, 1.6 eight-valve, five gears,
  open differential, twist-beam rear with a bar inside, slicks). O cycles roadster,
  hatchback 4x4, city car, cup hatchback; `--car cup-hatchback`, `?car=cup-hatchback` on
  the web, or the drawer's **Car** row. Drawn from its parked prop with the wheels where
  the physics puts them (the inside rear goes light in a hard corner). Its own
  cockpit: bare metal in the livery's colour, the cage, a deep-dish wheel that turns with
  the steering, one large rev counter with five shift lights, a tall lever that follows
  the gearbox. Dials (240 km/h, 8000 rpm, red from 6900), a harder four-cylinder note,
  cameras, contact outline, setups (folder `cup-hatchback`). The Car row (all saved in
  `car.json`) has **Tyres** (slicks or road tyres), **Engine** (cup 130 bhp or free
  intake 168 bhp; L swaps them too) and **Livery** (any palette colour); `--tyres`,
  `--engine`, `--livery` for one run. New tunables: its tyre pressures and
  **Rear bar in the beam**; brake bias defaults to its rear valve's 93 % front. The
  control channel's `set_tyres` and `set_engine` take its sets and engines. The keyboard
  traction aid watches the front wheels on this car (it watched only the rear ones). The
  self-test drives it: launch with and without the aid, slalom, a stop from 80 km/h, a
  constant-radius lap with the inside rear's height off the road, the speed bump and kerbs with the
  underbody's clearance.
- Off the road the wheels no longer vanish into hillsides: the terrain is never drawn above
  the ground the tyres feel, and at most a few centimetres below it (on `low`, for its
  triangle budget, up to 0.5 m beside a road and 1.5 m elsewhere, and dry land is never
  drawn under the sea); trees stand on the ground as drawn, and the feet of walls,
  buildings, posts and signs reach down to it.
- Off the road the ground gives way: beach sand, scrub, woodland, orchards and wetland
  are soil (published terramechanics values: sand, sandy loam, clay, mud). The
  tyres sink in by their size, stiffness and load, the soil keeps the ruts pressed into
  it, wheelspin digs the wheels in, the soil ahead slows the car, grip builds up with
  slip without a peak, a car whose wheels sink past its ground clearance rests on its
  floor. Each car's figures decide what it manages; the hatchback 4x4 with the lever in
  gets furthest and is the only car that gets along on soft dry sand (with a light
  foot). The cup hatchback's slicks are the worst off the road; its road tyres do about
  as well as the 4x4 with the lever out.
  Grass, bare earth and dirt tracks are firm ground with 0.55 of the asphalt's grip, from
  published locked-wheel slides of cars on dry grass and dirt roads against dry asphalt
  (it was 0.45 without a source); wet, they turn to the soft wet loam. A body sliding on
  dry grass has steel's friction on a hard surface. Gravel, verges and rock stay firm.
  Roads, the parking lot and the self-test drive exactly as before. Wet ground is in the
  physics, not yet in the settings.
- `low`'s triangle budget is now a target of 300 k and a hard limit of 360 k (it was 300 k):
  keeping the off-road ground close to what the wheels roll on costs triangles, and Cefalù
  (km 26-27) is the only place over the target, by up to about 46 k (345 k at worst; about
  312 k there before). The benchmark reports a run over the target and fails only over the
  limit.
- Groundwork for iOS: the game compiles for iOS, and `scripts/package-ios.sh` bundles it
  as an app for a device or the simulator. On iOS the files live in `Documents/7m/` (shown
  in the Files app), Esc does not quit, and there is no wheel force feedback.
- The iPad can be driven with nothing attached. The left thumb steers by sliding sideways
  from where it touched down (full lock at 220 pt, about 42 mm, linear, set from a drive
  on the iPad; a soft horizontal track shows the travel); GAS and BRAKE take the
  thumb's height on them; UP, DOWN and HANDBRAKE beside
  them; MENU, HELP, CAM, RESET and PAUSE in the top corners; ROOF on the city car. Steering
  and a pedal work together, and a finger the system takes lets its control go. A touch
  menu (it pauses the game) picks the car and the scene, starts the replay, and has the
  4x4 lever, the traction aid, the engine, the sound, neutral, back to the start and the
  help. A replay bar (play, scrub, speed, exit) stands in for the telemetry panel, and a
  help picture labels the controls on the first start (`touch.json`). The HUD is scaled to
  the screen and kept in its safe area; the g-g panel and the setup drawer are left out.
  A controller paired with the iPad is read through Apple's GameController framework and
  drives as on the computer; its Menu button opens the touch menu (d-pad, A, B). `--touch`
  and `--touch-menu` show all this on a computer, for pictures. The new dependency is
  `objc2-game-controller`, iOS only. Driven on one iPad Air 11-inch; not tried on an
  iPhone. On iOS 27 the build script stamps the app with an earlier SDK version so that
  it starts there (the scene life cycle is not done yet). The
  drawer's Car row now logs the change of car, as O does.
- New default keys: the arrows or W A S D drive, Space is the handbrake, K or E shifts up
  and M or Q shifts down. The engine swap moved from E to L, the engine sound from M to V
  the screenshot with notes from K to I (F12 still works) and the next scene from N to G.
  N now selects neutral at once, as clicking the gamepad's right stick does. R, Backspace,
  C, B, F, P and T are unchanged.
- The keyboard can be remapped: the setup drawer's new **Keyboard** tab lists every action
  with its one or two keys; click a slot and press a key. A key that another action has is
  taken only after a confirming click, the driving controls always keep a key, H, F1,
  Tab, Esc and the F keys stay fixed, and **Reset to defaults** brings the layout back.
  Saved in `controls.json` under `"keyboard"` (files without it get the defaults). The help
  screen, the HUD and the telemetry panel show the keys as bound.
- A third car to drive: the city car, a small rear-engined two-door of the 1960s (499.5 cc
  air-cooled twin, 18 CV, four gears without synchromesh, swinging arms behind). O cycles
  roadster, hatchback 4x4, city car; `--car city-car`, `?car=city-car` on the web, or the
  drawer's **Car** row. Gear changes are made for it by default (double declutching, one
  to two seconds each, shown on the HUD stage by stage; a change that would over-rev the
  engine is refused and the HUD says so); **Gear changes: by hand** in the Car row (or
  `--no-shift-assist`) leaves the lever to you, with the dogs grinding when the speeds do
  not match and the HUD showing the speeds to match. Its own cabin: a dashboard in the
  body's colour, one round speedometer on the column whose needle shows the speed, a thin
  two-spoke wheel, a floor lever that follows the gearbox; six paints (Car row, or
  `--paint NAME`). Its own engine note (one even pulse per revolution, from the engine's
  firing intervals), dials (120 km/h, 6000 rpm), cameras, contact outline, setups (folder
  `city-car`) and tunables: tyre pressures front and rear, and two sets of tyres (radial
  or cross-ply) in the Car row. The control channel has `set_tyres`, and its status
  reports the tyres, the assist and a change in progress. The replay now records up to
  28 suspension links per frame (the city car has 28), so a frame is about 620 bytes.
- A second car to drive: the hatchback 4x4, a small 1980s three-door hatchback (965 cc,
  48 CV, front drive with part-time four-wheel drive, struts in front, a leaf-sprung rigid
  axle behind). O switches car (also the **Car** row in the drawer's Engine & setups tab,
  or `--car roadster|hatchback-4x4`, `?car=` on the web); the choice made in the game is
  remembered (`car.json`). X (D-pad down on a gamepad) moves its 4x4 lever, shown on the
  HUD as "4x4 in / out". Its own dials, engine note, chase and left-hand-drive cockpit
  views, steering (about 3.5 turns lock to lock), contact outline and setups (in a
  `hatchback-4x4` folder in the setups folder); the drawer and the MCP tools list only
  the tunables it has. The engine key is the roadster's only. Its cockpit has a thin
  two-spoke wheel low enough to see the bonnet over, a binnacle with two dials and door
  mirrors with their glass; it wears block-tread off-road tyres, its leaf springs and
  propeller shaft follow the rear axle, and paused replays draw all of its links.
- `telemetry.csv` gains a `car` column, and `7m --where` checks half that car's track
  either side (older recordings: the roadster's). The translucent and frame views rebuild
  the frame at most 60 times a second of driving instead of every frame.
- The city car's fabric sunroof opens: J (remappable, **sunroof open / closed** in the
  Keyboard tab), the drawer's **Car** row (**Sunroof: closed / open**) or
  `--sunroof open|closed` for one run. The cloth folds back in a little over half a
  second into a thick stack across the rear edge of the opening; open, the roof has a
  real hole edged in the body's colour, the sky shows through it from the driver's seat
  and daylight falls on the seats and the dashboard. Remembered with the car's other
  options in `car.json`; the key does nothing on the other cars. The replay does not
  record the roof and shows it as it is now. Closed, the car is as it was, and the parked
  city cars are unchanged.

## 0.2.1

- Real road: a few small 4x4 hatchbacks (the three-door hatchback's raised sister, with its bumpers, side bands, mud flaps and rear axle) parked in the towns, added to the vehicles already there.
- Gamepad: the stick turns the steering wheel no faster than hands can (800 deg/s of steering wheel, about 0.4 s from straight to full lock), with the input aids on or off.
- Removed the short early test road scene (`ss113`); Tusa to Cefalù is the real-road scene.
- Gamepad: flick steering, on by default. A quick flick of the stick to the edge now turns
  the wheels steadily at the keyboard's rate for as long as it lasts and lets them come
  back like a released key, so a short flick is a small correction instead of a
  near-full-lock jab; small and slow stick movements stay proportional, and catching a
  slide is unchanged. A switch in the Controller tab (F2), "flick steering", turns it off
  (saved in `controls.json`).

## 0.2.0

- The game is now called just "7m" (it was "7m: Parking Lot Drift").
- Windows package: one-click launchers for the road and the parking lot, a short how-to, and "Send my notes", which packs the notes folder into one zip to send.
- Real road: 29 km of the SS113 coast road from Castel di Tusa to Cefalù, baked from open
  map and lidar data and streamed while driving, with Castel di Tusa's streets, station
  and car parks drivable. The scene is inside every package (credits: `SCENE-LICENCE.md`).
- Windows build (64-bit, zip).
- Graphics quality presets (`--quality low|medium|high|auto`) with a frame-rate governor,
  and `--bench`.
- Parked vehicles in the villages, screenshot key (K or F12) that records where the view is.
- Notes on screenshots: after K the game holds still; click the picture to pin numbered notes,
  saved with the picture, a pinned copy and the ground point of each note to `7m-notes` on
  the Desktop.
- Web build (experimental).
- New help screen (H, F1 or Start): a centred card with the keys in sections, drawn as
  keycaps, and the scene credits.
- The speed is now a dial beside the rev counter, as on the car's dash.
- Setup drawer: the "Changed from default" list puts each value under its name, so long
  names no longer run into the values.
- The README is now short; the details moved to `docs/manual.md`, `docs/real-roads.md` and
  `docs/developing.md`.

## 0.1.0 (2026-12-11)

First public release.

- Parking-lot drift game with sim-level physics: RK4 at 1 kHz, flexible spaceframe
  (FEM, reduced to its lowest elastic modes), link suspension, Magic Formula tyres with
  enveloping contact on 3D ground, engine, clutch, gearbox and limited-slip differential.
- Two engines (2.0 l / 180 bhp and 1.6 l / 135 bhp), switchable while driving.
- Keyboard, gamepad, and steering wheel with pedals (bindings learnt in the Controller
  tab); force feedback for Logitech wheels of the G29 family.
- Setup drawer with every tunable, named setups, telemetry plots, 5-minute replay.
- Live-tuning control channel (`--control`, off by default) and the `m7-mcp` server.
- User files in a per-user folder (`M7_HOME` overrides).
- macOS app bundle and dmg; Linux AppDir build script.
