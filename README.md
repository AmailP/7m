# 7m

A low-fi driving game with sim-level physics: seventeen very different cars on 29 km of real
Sicilian coast road, from Castel di Tusa to Cefalù, or in a parking lot full of kerbs and
cones. A lightweight open-wheel roadster, a small 1980s hatchback 4x4, a 1960s
rear-engined city car, a front-drive club racing hatchback on slicks, a family saloon, a
minibus, an open 4x4, three small front-drive cars, a rear-drive sports saloon, a
mid-engined wedge, a tiny 1960s saloon on rubber springs, a big estate and a turbocharged
hatchback with four driven wheels, each built from its own measurements, and each with an Italian nickname of our own. The cars are
simulated, not scripted: RK4 at 1 kHz, a flexible chassis, link, strut, leaf-spring and
swinging-arm suspension, Magic Formula tyres, and an engine, clutch, gearbox and
differential. Every slide comes out of the physics.

On the desktop the sun stands where it stands in Sicily at that moment: it rises, sets and
lights the road as it does on the real day, and a time shift in the drawer (Setups tab)
moves the hour. After dusk it gets dark, and the cars have their lamps: low and high beam,
stop lamps and turn signals.

![The SS113 coast road at Finale](docs/img/road.png)

![Mid-drift on opposite lock, with the telemetry panel open (F3)](docs/img/drift.png)

![The SS113 past Castel di Tusa](docs/img/tusa.png)

![Slender cypresses in Arco, drawn from the model that goes over the scene bricks](docs/img/arco-cypress.png)

![Arco's castle on its rock: the keep, the palace at the edge and the long wall up the hill, drawn from a model that goes over the scene bricks, among the cypresses and olives a survey found there](docs/img/arco-castle.png)

![The same castle from 1.6 km, over the vines and the roofs of the town](docs/img/arco-castle-far.png)

![A vineyard south of Arco: rows of double pergola, the shade of their leaves on the ground](docs/img/arco-vineyards.png)

![Arco's castle rock, drawn in beds with ledges and streaks, the castle's summit tower on it; the cliff on the right is drawn plain](docs/img/rock-faces.png)

![The east shore road of Lake Garda south of Torbole, where a tunnel goes into the cliff](docs/img/garda-east-shore.png)

![Sunset on the coast road, under the sky of the real day](docs/img/tusa-sunset.png)

![The low sun over the hills by the coast road at half past three in December](docs/img/tusa-sun.png)

![Night in Riva del Garda on the low beam: la Paciosa's headlamps light the road, a zebra crossing and the house fronts, her tail lamps the asphalt behind her](docs/img/night-low.png)

![The high beam on the coast road: la Peperina lights the bend and the hillside above it](docs/img/night-high.png)

![Dusk at Castel di Tusa: la Piera with her low beam on the wall and her left turn signal lit, front and rear; the green arrow on the dash blinks with it](docs/img/night-signal.png)

![A lane of an old town in the world scene, paved in setts between the houses, made drivable with room for a car](docs/img/old-town-lane.png)

![Via Bagni Cicerone in Cefalù, paved in granite setts laid in fans: the stones drawn are the stones the tyres meet](docs/img/stone-street.png)

![A guard rail bent where a car hit it at 100 km/h, its posts pushed back with it, the car farther down the road](docs/img/bent-rail.png)

![The minimap, top right: the road ahead from above, heading up, the compass's red needle pointing north; above it the scene and where its bricks are read from; along the top the car, its engine and the input](docs/img/minimap.png)

## Download and first run

Version 0.3.0 is built for macOS on Apple silicon, for Linux (x86_64 and aarch64) and for
64-bit Windows. Every package includes both road scenes (credits and licence:
`SCENE-LICENCE.md`): the coast road from Castel di Tusa to Cefalù in Sicily, and the
Busa between Riva del Garda and Arco on Lake Garda, still in the making.

### macOS

With [Homebrew](https://brew.sh):

```bash
brew install --cask baol/tap/7m
```

Or by hand: open `7m-0.3.0-macos-arm64.dmg` and drag **7m** to Applications.

The app is signed with a developer ID and notarised, so macOS opens it like any other
downloaded app.

### Linux

1. `chmod +x 7m-0.3.0-linux-x86_64.AppImage` (or `-aarch64`), then run it. A Vulkan
   driver for your GPU is needed (Mesa's `mesa-vulkan-drivers` on most distributions).
2. For a steering wheel with force feedback, install the udev rule once and replug the
   wheel:

   ```sh
   sudo cp packaging/linux/70-7m-wheel.rules /etc/udev/rules.d/
   sudo udevadm control --reload && sudo udevadm trigger
   ```

   The rule (also inside the AppImage, under `usr/share/doc/7m/`) gives the logged-in
   user access to the wheel's input and hidraw devices.

### Windows

Unzip `7m-0.3.0-windows-x86_64.zip` anywhere and run `7m.exe` from the unzipped folder
(keep the `assets` folder beside it: the road scenes are in there). Windows 10 or 11 with a
DirectX 12 or Vulkan graphics driver is needed.

The program is not signed, so SmartScreen may show "Windows protected your PC" on the
first start: choose **More info**, then **Run anyway**. A console window with the game's
log opens next to the game window.

## Playing

Drive with the arrow keys or W A S D, Space for the handbrake, K / M (or E / Q) to shift
up / down. Press **H** in the game for every key; the setup drawer's **Keyboard** tab
(Tab) changes them. Keyboard, gamepad and steering wheel with pedals all work.

Seventeen cars, switched with O (or start with `7m --car camoscio`,
`7m --car piera`, `7m --car peperina`, `7m --car paciosa`, `7m --car berta`, `7m --car gipippa`,
`7m --car lepre`, `7m --car scatoletta`, `7m --car zeppa`, `7m --car codamozza`, `7m --car soffione`,
`7m --car visiera`, `7m --car tozza`,
`7m --car briciola`, `7m --car cassapanca` or `7m --car grintosa`):

- **La Scheggia** (barchetta), the roadster: about 565 kg, rear drive, a limited-slip differential and two engines
  to choose from (L).
- **Il Camoscio** (4x4), the hatchback 4x4: 48 CV, front drive with a lever that brings in the rear axle (X),
  on mud-and-snow tyres. Slow, tall and soft, and it climbs where the others spin.
- **La Piera** (utilitaria), the city car: an 18 CV air-cooled twin behind the rear axle and four gears without
  synchromesh. The game double-declutches for you unless you ask to do it by hand, a
  change takes a second or two, and its balance follows its tyre pressures. The fabric
  sunroof opens and closes (X), and it comes in six paints.
- **La Peperina** (coppa), the cup hatchback: a stripped and caged front-drive supermini for one-make club
  racing, on slicks or road tyres, with a 130 bhp cup engine or a 168 bhp free-intake one
  (L). Lift off mid-corner and the tail comes round; push hard and the inside rear wheel
  goes light.
- **La Paciosa** (berlina), the saloon: a mid-1970s four-door family saloon, a 2.3 litre V6 in front, four
  gears, rear drive through an open differential on a rigid axle. Soft and roomy: it
  rolls, it understeers a little, and full throttle out of a tight corner spins the
  inside rear wheel. Sixteen paints.
- **La Berta** (pulmino): a mid-1960s forward-control minibus with a row of side windows, a 44 PS
  air-cooled flat four behind the rear axle, swing axles and torsion bars. You sit over
  the front wheels with the road right under the split screen. Slow and tall: it leans
  a lot, the tail rises and steps out if you corner it hard, and 113 km/h is all it has.
  Two-tone, in six paints.
- **La Gipippa** (4x4), the open one: an early-1980s 4x4 without doors or roof, a 4.2 litre six, rear drive with a lever for the
  front axle and a low range (X), two live axles on leaf springs. It crawls up what the others slide down; on a fast
  bend it leans a lot, and braking in one swings the tail out. Sixteen paints.
- **La Lepre** (berlina sport), the sports saloon: a small boxy two-door of 1972, front drive, 67 PS from a 1.3 and four
  gears. Three engines (L), two sizes of tyre, six paints.
- **La Scatoletta** (utilitaria), the box-shaped small hatchback of 1980: 45 PS, 740 kg with its driver, leaf springs behind and nothing to
  stop it leaning. Two engines, two sizes of tyre, eight paints.
- **La Zeppa** (berlina sport), the wedge saloon of 1987: a 3.0 litre V6 in front, the gearbox and a limited-slip differential at the rear
  axle, 236 km/h. Two engines, two sizes of tyre, three paints.
- **La Codamozza** (utilitaria), the small hatchback of 1989 with the cut-off tail: 56 PS, five gears, light and willing. Two engines, two
  sizes of tyre, seven paints.
- **Il Soffione** (coupé), the turbocharged 2+2 of 1986: a 2.5 litre four in front, the gearbox at the rear axle, 220 PS and 255 km/h.
  At 2000 rpm the push takes two seconds to come, at 5000 it is there almost at once. Two engines, two sizes of tyre, four paints.
- **La Visiera** (berlinetta), the very short wedge coupé of the 1970s: a V6 across the car behind two seats, 190 PS, 1105 kg with its
  driver, 242 km/h. She turns in at once and asks for a quiet hand at speed. Two engines, two sizes of tyre, six paints.
- **La Tozza** (berlinetta), the short wide hatchback of 1980: two seats and a turbocharged 1.4 behind them, rear drive, 160 PS and 211 km/h. Two
  engines, two sets of tyres, three paints.
- **La Briciola** (utilitaria sport), the smallest: a square two-door of 1964, three metres long, front drive, rubber cones for springs, 76 bhp and 715 kg with its
  driver. Three engines, two sizes of tyre, six paints.
- **La Cassapanca** (familiare), the long square estate of 1987: a 2.3 litre four in front, a live axle on coils behind, 115 PS for 1450 kg with
  its driver, and a good deal of lean. Two engines, two sizes of tyre, eight paints.
- **La Grintosa** (berlina 4x4), the wide-arched five-door of 1992: a turbocharged two litre four across the front, 210 PS, and all four wheels driven all
  the time. Three engines, three sizes of tyre, four paints.

![Il Camoscio in Finale](docs/img/camoscio.png)

![La Piera on the coast road, sunroof open](docs/img/piera.png)

![From la Piera's seat](docs/img/piera-cockpit.png)

![La Peperina on the coast road](docs/img/peperina.png)

![La Paciosa on the coast road](docs/img/paciosa.png)

![From la Paciosa's seat](docs/img/paciosa-cockpit.png)

![The minibus in the parking lot](docs/img/berta.png)

![From the minibus's seat](docs/img/berta-cockpit.png)

![La Gipippa on the training area](docs/img/gipippa.png)

![From la Gipippa's seat](docs/img/gipippa-cockpit.png)

![La Lepre between the hills and the railway](docs/img/lepre.png)

![La Scatoletta at Castel di Tusa](docs/img/scatoletta.png)

![La Zeppa on the coast road by Finale](docs/img/zeppa.png)

![From la Zeppa's seat](docs/img/zeppa-cockpit.png)

![La Codamozza above the sea at Sant'Ambrogio](docs/img/codamozza.png)

![Il Soffione on the coast road at Sant'Ambrogio](docs/img/soffione.png)
![La Visiera on the coast road at Finale](docs/img/visiera.png)

![La Briciola in Cefalù](docs/img/briciola.png)

![La Cassapanca on the hill of Tusa](docs/img/cassapanca.png)

![La Tozza in Finale](docs/img/tozza.png)

![La Grintosa in Finale](docs/img/grintosa.png)

Through the gate in the parking lot's west wall there is an off-road training area:
strips of every ground from asphalt to deep mud, slope ramps up to 50 %, side slopes, an
axle twister, ruts, steps, a ditch and crests, to try each car on (`7m --at offroad`; see
[the training area](docs/manual.md#the-training-area)).

![The off-road training area outside the parking lot](docs/img/training-area.png)

![Il Camoscio twisted on the axle twister](docs/img/training-twister.png)

Through the east wall, the Scrub Loop: a 1.43 km dirt circuit over rolling land, with a
ford, esses, a banked sandy bowl, whoops, a hairpin, a climb to a hilltop, ruts and a
long carousel round a knoll, and the Trial, a harder way through a bog and straight over
the knoll (`7m --at circuit`). Through the south wall, the Test Yard: an asphalt driving-school
course from slalom and wet pad to a hill start and reversing into a parking gap
(`7m --at yard`). Both are timed from a start box, under your name, with a total clock,
the penalties explained as they happen, a finish card or lap card, and best times kept per
car with the record of the place (see [timed runs](docs/manual.md#timed-runs)).

![The Test Yard's start box: the START board and the chequered flag beside it, the chequered line](docs/img/start-box.png)

![Finding the starts: gold arrows at the screen's edges point to the Test Yard and the Scrub Loop, behind and to the side, with their distances](docs/img/start-arrow.png)

![A Test Yard run's finish card: driving time, penalties, total and the verdict](docs/img/run-results.png)

![Racing the ghost of the best lap: the pale, see-through Camoscio ahead on the Scrub Loop](docs/img/ghost.png)

![Laps on the Scrub Loop: the lap card beside the readout, this visit's laps on the right](docs/img/laps.png)

![Il Camoscio on the way down to the Scrub Loop's ford, the water ahead between two flags, the rolling land and trees around](docs/img/scrub-loop.png)

![The Test Yard's wet pad inside its ring of cones](docs/img/test-yard.png)

![Tracks in the dry sand strip: each tyre leaves its print, wider where it slid](docs/img/training-tracks.png)

On the coast road a timed run goes from the restaurant on the Lampare beach at Castel di
Tusa, through the village and along the SS113 into Cefalù's old town, 24.5 km with
ten splits at named places on the way, and keeps records by car and by driver
(`7m --scene world --at lampare`); a short race of 6.7 km goes through the village to
Milianni (`--at tusa-milianni`). A race is one file: put your own beside them (see
[the coast road](docs/manual.md#the-coast-road-lampare-to-cefalù) and
[races of your own](docs/manual.md#races-of-your-own)).

![The coast road's timed run: the car stopped in the start box on the forecourt of the restaurant on the Lampare beach, the run's card above it (Lampare - Cefalù, 24.46 km, 10 splits) and the chequered flag beside it; the START board and the start gate rise once the start is pressed](docs/img/coast-run.png)

Every challenge is a row of the records pane (the drawer's **Records** entry), with **Go**
to its start box, beside the chosen one's hall of fame by car or by driver and the splits
of its best runs; Go is greyed where the challenge has no run, and the globe rings in gold
each one on the earth whose run is in the world scene (see [the coast road](docs/manual.md#the-coast-road-lampare-to-cefalù)).

![The records pane over the coast run's start: on the left every challenge with its type, length, place, best and Go; on the right Lampare - Cefalù's hall of fame by car, with set-up, and the best run's splits](docs/img/records-challenges.png)

![The globe 4 km over the coast at Castel di Tusa, a dark map with the coast, the roads, the motorway in and out of its tunnels and the houses: the gold rings of the two races at their start boxes, with their names, and the car as a blue dot in the village](docs/img/globe-challenges.png)

Cmd-F (Ctrl-F on Windows and Linux) or the setup drawer opens the course map: a camera that flies free over the scene with the run's course drawn
on it, to look at any part of it and pin notes there (see
[the course map](docs/manual.md#the-course-map)).

![The course map over Cefalù: the coast run's course as a yellow line down the lane to the finish, the finish line with its kilometre, another way in in blue with its street's name, and the keys along the foot](docs/img/course-map.png)

On the map, N makes a race of your own: click the start, the splits, the finish and the cones, and the game finds the way
between them. T tries it, Cmd-S (Ctrl-S) saves it among your races, and the list says the next step all along (see
[races of your own](docs/manual.md#races-of-your-own)).

![The race editor over the coast road: the way found as a yellow line, a split across the road, three cones on a side road, and at the right the race's lines with their kilometres and the buttons to try and save it](docs/img/race-editor.png)

See [choosing a car](docs/manual.md#choosing-a-car). Il Camoscio, la Piera, la
Peperina, la Paciosa and la Berta are in the packages from version 0.3.0.

![The help screen](docs/img/help.png)

On the iPad the car is driven by touch: a thumb on the left of the screen steers, the
right thumb works the brake, throttle, gears and handbrake, and a menu picks the car,
the scene and the replay, swaps the engine, turns the sound off, takes neutral and starts
a timed run. La Piera's sunroof and the lever of il Camoscio and la Gipippa have a button of their
own. A controller paired with the iPad works too.

![Touch controls on the iPad](docs/img/ipad-touch.png)

![The touch menu](docs/img/ipad-menu.png)

![The touch help](docs/img/ipad-help.png)

A tuning page in the browser shows live telemetry and every setting of the setup drawer,
on a second screen or on a phone or tablet on the same Wi-Fi: start the game with
`7m --control-lan` and scan the QR code it shows, or open the address under it (see
[tuning from a phone or tablet](docs/manual.md#tuning-from-a-phone-or-tablet)).

![The tuning page on a tablet and a phone](docs/img/tuning-page.png)

At the start the game shows the page's address as a QR code, on a card that stays until
clicked (here with `--control`, this computer only, and a made-up key):

![The tuning page's QR code card](docs/img/tuning-qr-card.png)

## More

- [Player's guide](docs/manual.md): gamepad and wheel in depth, force feedback, setups,
  telemetry, graphics quality, where your files live, known limits.
- [Real roads](docs/real-roads.md): the scenes, their data and credits, and how they
  were made.
- [Developing](docs/developing.md): building from source, packaging, command-line
  options, live tuning over MCP, tests, the web build.
- [Adding a car](docs/adding-a-car.md): the standard a car is made to, and the steps.
- [How to submit a pull request](docs/submitting-a-pull-request.md): the steps, and which
  tests to run.
- [Architecture](docs/architecture.md): the crates and how they fit together, as C4
  diagrams, with a review.
- [Design notes](docs/design.md) and the [changelog](CHANGELOG.md).

## Licence

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the
[MIT licence](LICENSE-MIT), at your option. This covers the models and their sources too
([models/LICENCE.md](models/LICENCE.md)). So are the spots where a car starts
(`assets/metadata/`) and what goes over the scene bricks (`assets/overrides/`), but for
`assets/overrides/osm/`, which is drawn on OpenStreetMap and under the ODbL 1.0
([its terms, part by part](assets/overrides/LICENCE.txt)). The scene bricks' map set is offered under the
ODbL 1.0 and their open set (heights, and houses of an open technical map) under its sources' licences, with credits to
OpenStreetMap contributors, the Italian Ministry of the Environment's lidar, the Autonomous Province of Trento's lidar, the Regione
Siciliana's technical map and Copernicus: see
[SCENE-LICENCE.md](SCENE-LICENCE.md).
