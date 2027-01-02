# 7m player's guide

The in-game help (H, F1 or the gamepad's Start) lists every key as bound now; the same
keys close it, and so does a click anywhere on the card (that click does not turn the
camera; a click beside the card, on the dimmed view, still does). This guide covers
what the help has no room for. Building, testing and the developer tools are in
[developing.md](developing.md); the real-road scenes and their data in
[real-roads.md](real-roads.md).

## Choosing a car

Seventeen cars can be driven:

- **la Scheggia**, the roadster (barchetta; the default): a light open-wheeler with a spaceframe, a 2.0 l (or
  1.6 l) twin-cam, five gears, rear drive with a limited-slip differential;
- **il Camoscio**, the hatchback 4x4 (4x4): a small 1980s three-door hatchback, steel unibody, a 965 cc
  four of 48 CV, five gears, front drive with a lever for the rear axle (part-time
  four-wheel drive, no centre differential, open differentials), struts in front, a
  leaf-sprung rigid axle behind, an unassisted rack with about 3.5 turns lock to lock.
  Left-hand drive.
- **la Piera**, the city car (utilitaria): a small, rounded, rear-engined two-door of the 1960s, 520 kg,
  a 499.5 cc air-cooled twin of 18 CV behind the rear wheels, four gears without
  synchromesh (see [La Piera's gearbox](#la-pieras-gearbox)), a transverse leaf
  spring in front, swinging arms behind, about 2.5 turns lock to lock. Left-hand drive.
  It corners at about 0.7 g.
- **la Peperina**, the cup hatchback (coppa): a five-door front-drive supermini of about 2000 prepared for
  one-make club racing, about 1010 kg with its driver, a 1.6 eight-valve four (130 bhp
  with the cup's sealed intake, or 168 bhp with a free one), five gears, an open
  differential, struts in front and a twist beam with a bar inside it behind, racing
  13-inch slicks, 106 mm off the ground. Stripped inside, with a roll cage and one seat on
  the left. It corners at about 1.3 g and rolls about 1.5 degrees per g.
- **la Paciosa**, the saloon (berlina): a mid-size three-box four-door family saloon of the mid 1970s, about
  1200 kg with its driver, a 2.3 litre pushrod V6 of 108 PS in front, four gears, rear
  drive through an open differential in a rigid axle on four links and coil springs,
  double wishbones in front, unassisted steering with 4 turns lock to lock, 185/70 R13
  tyres. Left-hand drive. It corners at about 0.8 g, rolls about 5.7 degrees per g and
  tops out at about 176 km/h.
- **la Berta** (pulmino): a forward-control minibus of the mid 1960s with a row of side windows, 4.28 m
  long and 1.94 m high, about 1150 kg with its driver, an air-cooled 1.5 litre flat four
  of 44 PS behind the rear axle, four gears, swing half-axles with reduction gears in the
  hubs, torsion bars all round, drum brakes, 7.00-14 cross-ply tyres, 2.8 turns lock to
  lock. Left-hand drive, the driver over the front wheels. It tops out at about 113 km/h,
  corners at about 0.55 g and rolls about 8 degrees per g (see [The minibus](#the-minibus)).
- **la Gipippa** (4x4), the open one: a short, tall, doorless 4x4 of the early 1980s, about 1470 kg with its driver,
  a 4.2 litre pushrod six, five gears, rear drive with a lever for the front axle and a low range, two live
  axles on leaf springs, assisted steering, 235/75 R15 off-road tyres. Left-hand drive. It tops out at about
  147 km/h, corners at about 0.7 g and rolls about 15 degrees per g (see [La Gipippa](#la-gipippa)).
- **la Lepre**, the sports saloon (berlina sport): a small boxy two-door of 1972, about 860 kg with its driver, a transverse 1.3
  overhead-camshaft four of 67 PS, four gears, front drive, struts all round and one leaf spring across the back,
  unassisted steering, 145 R13 tyres. Left-hand drive. It tops out at about 158 km/h, corners at about 0.8 g and rolls about
  5 degrees per g.
- **la Scatoletta** (utilitaria), the box-shaped small hatchback: a plain three-door of 1980, about 740 kg with its driver, a 903 cc pushrod four
  of 45 PS, four gears, front drive, a rigid rear axle on leaf springs, no anti-roll bars, brakes and steering
  without assistance, 135 R13 tyres. Left-hand drive. It tops out at about 141 km/h, corners at about 0.8 g and rolls about 7
  degrees per g.
- **la Zeppa** (berlina sport), the wedge saloon: a four-door sports saloon of 1987, about 1280 kg with its driver, a 3.0 litre V6 of 188 PS in
  front, clutch and five gears at the rear axle with a limited-slip differential, a De Dion rear axle, discs all round,
  assisted steering, 195/60 R14 tyres. Left-hand drive. It tops out at about 236 km/h, corners at about 0.9 g and rolls about
  5 degrees per g.
- **la Codamozza** (utilitaria), the hatchback with the cut-off tail: a small three-door of 1989, about 870 kg with its driver, a 1.1 overhead-camshaft
  four of 56 PS, five gears, front drive, a rigid tube on trailing arms behind, 135 R13 tyres. Left-hand
  drive. It tops out at about 165 km/h, corners at about 0.75 g and rolls about 6 degrees per g.
- **il Soffione** (coupé), the turbocharged 2+2: a coupé of 1986, about 1355 kg with its driver, a 2.5 litre four of 220 PS with a
  turbocharger in front, clutch in front and five gears at the rear axle, rear drive through an open differential, struts in front,
  semi-trailing arms on torsion bars behind, discs all round, assisted steering, 205/55 and 225/50 R16 tyres. Left-hand drive. It
  tops out at about 255 km/h, corners at about 0.84 g and rolls about 4 degrees per g (see [Il Soffione](#il-soffione)).
- **la Visiera** (berlinetta), the short wedge coupé: a two-seater of 1974, 3.7 m long and about 1105 kg with its driver, a 2.4 litre V6 of
  190 PS across the car behind the seats, five gears, rear drive with a limited-slip differential, double wishbones in front and
  struts behind, discs all round without a servo, 205/70 R14 tyres. Left-hand drive. It tops out at about 242 km/h, corners at about 0.83 g
  and rolls about 4 degrees per g.
- **la Tozza**, the short wide hatchback: a two-seater of 1980, about 1045 kg with her driver, a turbocharged 1.4 litre four of 160 PS
  behind the seats, five gears, rear drive through an open differential, wishbones all round, discs all round, 190/55 R340 tyres in front and
  220/55 R365 behind. Left-hand drive. She tops out at about 211 km/h, corners at about 0.88 g and rolls about 3.6 degrees per g
  (see [La Tozza](#la-tozza)).
- **la Briciola** (utilitaria sport), the smallest: a square two-door saloon of 1964, 3.05 m long and about 715 kg with its driver, a 1275 cc pushrod four of
  76 bhp across the front, four gears, front drive, rubber cones for springs and no anti-roll bars, front discs and rear drums with a
  servo, 145 R10 tyres. Left-hand drive. It tops out at about 164 km/h, corners at about 0.74 g and rolls about 9 degrees per g.
- **la Cassapanca** (familiare), the long square estate: a five-door of 1987, 4.84 m long and about 1450 kg with its driver, a 2.3 litre four of
  115 PS, five gears, rear drive, struts in front, a live axle on trailing arms, coils and a Panhard rod behind, discs all round,
  assisted steering, 185 R14 tyres. Left-hand drive. It tops out at about 179 km/h, corners at about 0.7 g and rolls about
  11 degrees per g.
- **la Grintosa**, the wide-arched hatchback: a five-door of 1992, about 1375 kg with her driver, a turbocharged two litre four of 210 PS across the
  front, five gears, all four wheels driven all the time through a centre differential, a differential behind that sends the
  torque to the wheel with grip, struts and discs all round, assisted steering, 205/50 R15 tyres. Left-hand drive. She tops out at about
  227 km/h, corners at about 0.75 g and rolls about 5.5 degrees per g (see [La Grintosa](#la-grintosa)).

La Lepre, la Scatoletta, la Zeppa and la Codamozza have a chapter together, [four cars](#la-lepre-la-scatoletta-la-zeppa-and-la-codamozza), and the cars
after il Soffione [another](#the-newest-cars).

Every car has its driver, who holds the wheel and turns it with you: in overalls and a helmet
in la Scheggia and la Peperina, in a suit in the others. In the cockpit view you see the arms
and legs, not the head. The hands go with the wheel for the first 35 degrees each way
and hold there beyond, while the rim slides through them. Parked cars are empty.

Change car with O (the next car; remappable, **next car** in the Keyboard tab), with the
**Car** row at the top of the drawer's **Engine & setups** tab, or for one run with
`7m --car NAME`: `scheggia`, `camoscio`, `piera`, `peperina`, `paciosa`, `berta`, `gipippa`, `lepre`,
`scatoletta`, `zeppa`, `codamozza`, `soffione`, `visiera`, `tozza`, `briciola`, `cassapanca` or `grintosa` (the web build:
`?car=NAME`).
O goes la Scheggia, il Camoscio, la Piera, la Peperina, la Paciosa, la Berta, la Gipippa, la Lepre, la Scatoletta, la Zeppa,
la Codamozza, il Soffione, la Visiera, la Tozza, la Cassapanca, la Grintosa, la Briciola, and round.
The new car takes the old one's place: where it stood, facing the same way, stopped, on
its default setup, set down on the ground there (on a road scene and in the places
outside the lot from a little higher, so no wheel starts below a slope or a bump; on a
road scene it stays where it was, not moved to a lane as R moves it). The cones stay as
they lie, the replay buffer starts again, and back to the start (Cmd-R, Ctrl-R) still
takes you back to the start. On the Scrub Loop and the Test Yard a run under way ends; the new car stays
where it is, and a new run needs a new start in the start box. On the coast road a run
under way ends too, and the readout says why (`RUN ENDED: car changed`); the new car
stays where it stood, and a new run needs a new start in the start box at Lampare (the
restart key, Cmd-Y, takes you there). The choice made in the game is remembered for the next start
(`car.json`, next to `graphics.json`; the web build keeps it in the browser); `--car`
applies to that run only. A car or an option in that file that the game does not
know (a file from before the cars had their names) is passed over, and the terminal names
it at the start.

What follows the car: the dials (il Camoscio's speedometer reads to 160 km/h, its rev
counter to 7000 rpm, red from 5700), the engine note, the cameras (a taller chase view;
the cockpit view from the left-hand seat), the steering (the keyboard asks for the
same road-wheel angles, the stick for what each car can use; the hands turn the steering wheel as fast,
so il Camoscio's slower rack takes longer from lock to lock), the setup drawer's rows and its
setups, and what it touches walls and cones with: its body and wheels as they are drawn.

La Piera's HUD speedometer reads to 120 km/h and its rev counter to 6000 rpm, red
from 4700: the engine has no limiter, its valves float at about 5000 rpm and it gives
nothing more above that. Its note is the twin's: both pistons rise together and the
cylinders fire a turn apart, one even pulse per revolution, a low thrum. In the cockpit
view you sit low and close to a shallow, wide screen, with almost no bonnet in sight; the
dashboard is painted metal in the body's colour, and the one instrument is the round
speedometer in its pod on the steering column (plain marks to 120 km/h, straight up is
60; there is no rev counter in the cabin, the HUD has one). The thin two-spoke wheel
turns with the steering and the floor lever goes where the gearbox is. Its rear wheels
are drawn where the physics puts them: they lean in at the top under load and out as the
tail rises, which you can see from the chase view in a hard corner.

Three things in the **Car** row of the drawer belong to la Piera only, all remembered
in `car.json`: **Gear changes** (assisted or by hand, below; `--no-shift-assist` for one
run), **Paint**, six period colours (the dashboard and the cabin's metal follow it;
`--paint ivory` and so on for one run) and **Sunroof** (below). The row's **Tyres** fit
the other set of tyres (below). The engine key (L) does nothing on
this car, and its X is the roof (below).

### La Piera's sunroof

La Piera you drive has a fabric roof, in every paint. X or J (the car's own control,
remappable, **car's own control** in the Keyboard tab), d-pad left on a gamepad or a wheel, the
touch layer's ROOF button, or the **Car** row's **Sunroof: closed / open** unclips it
at the screen and folds it back in a little over half a second, into a thick dark stack
of folds across the rear edge of the opening, over the rear seats; the same again draws
it forward. Open, there is a hole in the roof from just behind the screen's top to above
the rear seats, edged in the body's colour: from the driver's seat the sky shows through
it at the top of the view, and daylight falls on the seats, the floor and the top of the
dashboard. On il Camoscio and la Gipippa the same key moves the 4x4 lever instead, and it does nothing on the
other cars; the roof works while paused and in the replay.

The roof is as you left it at the next start (`car.json`, `"sunroof": "open"` or
`"closed"`; closed until first opened); `--sunroof open` or `--sunroof closed` sets it
for one run. It changes nothing about how the car drives or sounds. A replay does not
record it: the replay, the rewind and a screenshot show the roof as it is now. The
parked city cars keep their roofs shut.

### La Piera's gearbox

La Piera's four gears have no synchromesh: a gear goes in only when the two sides of
its dog clutch turn at nearly the same speed. A driver of the time double-declutched:
clutch in, lever to neutral, clutch out, let the revs fall (changing up) or blip the
throttle (changing down) until the engine turns the gearbox at the speed the next gear
needs, clutch in, lever home, clutch out.

**Assisted** (the default): the shift keys ask for a gear and the car does all of that
for you, as a competent driver would. It takes its time: a change up lasts between one
and two seconds, during which the car coasts, so change before the hill, not on it. The
top of the HUD shows the change while it lasts, stage by stage with the time so far
(**SHIFT 1 > 2: clutch out in neutral, revs falling  1.2 s**). A second press while it
works is ignored, but for reverse: there a press up takes you back to neutral, and another press down
tries again. A change that cannot be made is refused and the HUD says why for a
couple of seconds: **SHIFT REFUSED: that gear would over-rev the engine at this speed**
(second to first at 30 km/h, say), or that the car is rolling the other way (first
while moving backwards). Slow down and ask again.

**By hand** (the **Car** row's *Gear changes: by hand*, or `--no-shift-assist`): the
lever does only what you do. A press of a shift key pulls the lever out of gear and
pushes it at the next one for a moment. If the speeds do not match, the dogs clash (you
hear them grind, and the HUD says **GRINDING**) and the lever comes to rest in neutral;
the HUD then shows the gearbox input speed and what the gears either side need
(**NEUTRAL  gearbox input 3100 rpm | 3 needs 2450 | 1 needs 6900**). Bring the input
speed to the number and press again:

- With a wheel and three pedals you can double-declutch properly: the clutch pedal is
  yours, the throttle is yours, the paddles or shifter move the lever.
- On a keyboard or gamepad there is no clutch pedal; the clutch is worked for you and
  stays engaged while the lever is in neutral, so the engine and the gearbox input turn
  together. That leaves the clutchless change: changing up, lift off, wait for the input
  speed to fall to the number, press up again; changing down, press down, blip the
  throttle up to the number, press down again. It works (the tests do exactly this), but
  it wants a steady hand on a key that is either on or off; a gamepad's trigger is
  easier. The assist is the practical choice on a keyboard.

Pulling away, stopping and reverse use the clutch as on the other cars. N selects
neutral at once.

### La Piera's tyres and handling

The engine hangs behind the rear wheels and the rear suspension is a pair of swinging
arms, so the car's manners depend on its tyre pressures more than the other cars' do.
The **Tyres F** and **Tyres R** tabs have a **Pressure** row each (0.8 to 2.4 bar). A
softer tyre has less cornering stiffness, runs at a bigger slip angle and rolls harder;
its peak grip is taken as unchanged.

- The factory's 1.2 bar front, 1.6 rear (the default) makes the light front end slip
  first: the car pushes wide before the tail moves, which is what you want with the
  weight behind you.
- Equal pressures, or a soft rear, take that margin away: the tail comes round sooner
  and with less warning.
- Whatever the pressures, do not lift off abruptly in the middle of a fast corner: the
  tail rises, the rear wheels lean out on their arms and lose grip, and the car turns in
  hard or spins. Slow in a straight line, then turn.

The **Car** row's **Tyres** fits either set to all four wheels at the present pressures:
the 125 R 12 radials (the default) or 125-12 cross-plies of the period, which grip less
and reach their peak at a bigger slip angle. The set is kept in a saved setup with the
pressures. La Piera's setups live in a `piera` folder inside the setups folder.

### Tyres that bend

The tyres of a car that is driven are drawn as the simulation has them: flat where they stand on the road, pushed
sideways under the rim in a bend and back in a stop. As you drive it is a matter of a few centimetres, so look for it
close to the wheel, in a replay say; from behind the car it hardly shows. A hard landing can press a tyre flat down to its
rim. Ghosts and parked cars have round tyres.

### La Peperina

A club racer built from a small family hatchback: the interior is bare metal in pale
primer, a welded cage runs round the cabin, and the one seat is on the left. The cockpit view is from a seated driver's eyes
(0.75 m over the race seat's base, the helmet just under the roof): the road shows over
the scuttle and over the rim of a small, low deep-dish wheel (330 mm; it turns with the
steering, three turns lock to lock), and through the wheel's upper half you read a plain
black pod on the dash with one large rev counter (0 to 8000 rpm, red from 6900), a small speedometer beside it, and a row of five shift lights
above it that come on from the left, green, amber, then red 400 rpm below the limiter
(6800 rpm with the cup engine's 7200). The tall gear lever goes where the gearbox is. The HUD's dials match:
speedometer to 240 km/h, rev counter to 8000, five gears.

**Driving it.** It drives the front wheels through an open differential, so:

- Out of a slow corner the inside front wheel spins if you give it full throttle while
  the wheel is still turned (you hear the engine flare, and the car runs wide). Feed the
  throttle in as you unwind the steering. The keyboard's traction aid (T, on by default)
  watches the front wheels on this car and backs the throttle off when they spin; the
  self-test's launch reaches 45 km/h in three seconds with it, 32 without.
- Lifting off in a fast corner moves weight forward and the rear steps out: lift-off
  rotation, which a front-drive racer uses to turn in. A little lift tightens the line;
  a big one in a fast corner, and the tail keeps coming. Throttle back on straightens it.
- Hard in a corner the inside rear wheel goes light: the twist beam with its bar is very
  stiff in roll, so the rear carries much of the weight transfer and the front tyres keep
  their grip. At the very limit it may just clear the ground (a few millimetres: 7 mm at
  1.27 g on the self-test's 16 m circle); kerbs and bumps in a corner lift it further. It
  is drawn where the physics puts it. A light inside rear costs little: it does little
  in a front-drive car.
- Hard on the throttle in first and second, over bumps or with one front wheel lighter
  than the other, the steering can tug to one side as the drive changes the front tyres'
  grip and pull on their steering axes (torque steer); hold the wheel straight.
- The brakes put about 93 % of their force in front: the valve in the rear line is set
  where the rear wheels do not lock in a stab stop, so the fronts lock first. A
  full-pedal stop locks both front wheels and is not the shortest: on slicks from 100
  km/h it takes about 44 m (about 29 m from 80), against about 36 m at half pedal, just
  short of locking.

**The Car row** has three things for this car, all remembered in `car.json`:

- **Tyres**: `slick` (the default; 20.0x8.0-13 racing slicks, 508 mm across, 1.9 bar) or `road`
  (175/65 R14 treaded road tyres, 2.1 bar front, 2.0 rear). Changing set fits it at its
  usual pressures. The road tyres grip much less and give more warning. `--tyres road`
  for one run; `set_tyres` on the control channel (saved like the drawer's choice).
- **Engine**: the cup engine (130 bhp, the default, the production throttle and plenum
  as one-make rules keep them) or the free intake (168 bhp, individual throttles on tuned
  runners, a 7500 rpm limit). L swaps them too, as on la Scheggia; `--engine 1.6f` for
  one run; `set_engine` on the control channel (saved like the drawer's choice).
- **Livery**: any of the palette's colours for the body, with a white number panel on
  each door.
  `--livery sea-blue` (or a palette number) for one run.

**Setup.** The drawer has what a race car is set up with: tyre pressures front and
rear (the **Tyres F / R** tabs), camber and toe front and rear, springs, dampers, the
front anti-roll bar and **Rear bar in the beam** (the diameter of the solid bar welded
inside the twist beam: 28 mm by default, 0 for the plain beam; the beam's own twist is
already a rear anti-roll bar), brake bias (default the valve's 0.93; 0.70 to 0.98), the
final drive (3.82) and the gears. On the cup engine the car tops out at about 213 km/h,
limited by its power (fifth would be good for about 226 km/h at the 7200 rpm limiter).
There is no rear anti-roll bar row (the beam is that) and no
tyre radial rate row (the pressure sets it). The setups live in a `peperina` folder
inside the setups folder.

The underbody: the car stands 106 mm off the ground. Over the lot's speed bump and along
its kerb strip the lowest point of the body (the front subframe, left) stays about 50 to
60 mm clear; over its square 120 mm kerb at walking pace it clears by about 20 mm. It
touches nothing there, but take high kerbs slowly and square on.

### La Paciosa

A family car of the mid 1970s: long bonnet, three boxes, four doors, a soft ride. The
glass is clear all round, so the cabin shows from outside and you look out through every
pane from the seat, also back through the rear window between the seats. Inside,
tan vinyl seats and door linings, a wide flat dashboard with a black padded top and a
wood-toned strip across its face, and in front of the driver a hooded binnacle with four
plain dials: the speedometer on the left (0 to 200 km/h, a long mark every 20) and the
rev counter on the right (0 to 7000 rpm, red from 5700; the engine is limited at 6000),
both following the car, and between them a fuel gauge and a temperature gauge that stand
still (the game has no fuel level and no coolant temperature). The thin-rimmed two-spoke
wheel is 400 mm across and turns with the steering, four turns from lock to lock, so on
a wheel controller with less rotation the road wheels turn further than your hands. The
floor lever follows the gearbox: first and second on the driver's side, third and fourth
beside them.

The cockpit view is from a seated driver's eyes, on the left, 1.11 m over the road. The
dashboard's top is no higher than the foot of the windscreen, and the binnacle's hood and
the wheel's rim stay under your line of sight over the bonnet, so what hides the road
close to the car is the bonnet alone: on a level road you see the surface from about 8 m
ahead of your eyes (not quite 6 m ahead of the front bumper). For comparison, la
Peperina, with its short nose, shows the road from about 7 m ahead of its driver's eyes.

**Driving it.** Rear drive through an open differential, soft springs, tall tyres:

- It leans: about 5.7 degrees per g, more than most cars here. Let it take its set
  before asking for more; quick left-right changes (the slalom) make it sway.
- At the limit, about 0.8 g, the front runs wide first, but only just (about 1 degree
  per g of understeer). Lifting off in a corner tightens the line without spinning the
  car.
- Full throttle out of a slow corner in first or second unloads the inside rear wheel,
  and the open differential lets it spin: the engine runs up to its limiter, the car
  stops accelerating and the outside wheel gets no more drive than the spinning one.
  Ease the throttle until it hooks up. The keyboard's traction aid (T, on by default)
  watches the rear wheels on this car; from a standstill the self-test reaches 38 km/h in
  three seconds with it and 31 without.
- The four gears are long: about 52, 96 and 139 km/h at the limiter in the first three,
  and fourth pulls to the top speed of about 176 km/h (0 to 100 km/h takes about 11.5 s).
- A full-pedal stop locks all four wheels (no anti-lock brakes); from 80 km/h it takes
  about 31 m. The nose dips a lot: nearly 4 degrees in a hard stop.

**The Car row** has one thing for this car: **Paint**, any of the palette's sixteen
colours (mustard unless you choose another), as on the parked saloons along the road.
The choice is remembered in `car.json`; `--paint bronze` sets it for one run
when la Paciosa is the car driven (with another car that has a paint it is that car's,
and with one that has none la Piera's).

**Setup.** Tyre pressures front and rear (the **Tyres F / R** tabs; 1.8 and 2.0 bar; on
this car the pressure changes how stiff the tyre is as a spring, so the car sits lower and
rides softer on less air, and nothing else: grip and cornering stiffness stay as they are
at the usual pressures). **Front spring (at the spring)** and **Rear spring (at the
spring)** are the rates of the coil springs themselves (48.2 and 25 kN/m; the rear figure
is an assumption); both springs sit part-way along their arms, so at the wheel they act
softer (about 18 and 15 kN/m). Dampers, the front anti-roll bar (the car has no rear one,
and there is no row for one on any car), brake balance (73 % front), front camber, toe and
caster, the gears and the final drive (3.44) are as on the other cars. There is no rear
camber or toe row: the rear wheels are on a rigid axle. The car has only its default
setup; the ones you save live in a `paciosa` folder inside the setups folder.

The underbody: the sills and the crossmember under the engine touch down with the road
0.14 m below them (144 mm; the drawn sills are higher, 0.20 m off the road), and the
differential housing in the middle of the rear axle about 0.17 m. Over the lot's speed
bump at 30 km/h, and with the front wheels driven up its square 120 mm kerb at walking
pace (the self-test stops there: the rear wheels stay down), the self-test records no
contact under the body. Walls, rails and other cars meet the body everywhere, under the
tail too. The ground is different: the rear axle itself has no contact point (as on
il Camoscio), and the body touches down at a few points only, so a rock or a kerb's
edge that would catch the axle's housing between the wheels is not felt.

### The minibus

La Berta, a minibus of the mid 1960s: a tall box on a short wheelbase, the driver in front of
everything, the engine under a lid at the very back. Two colours, the paint below and
white above, with the white running down the front panel in a V between the round
headlamps; a split windscreen with a pillar down its middle, four windows a side in
rubber surrounds, louvres for the engine's air high on the rear quarters, cab doors, two
side doors on the right, painted bumpers, mirrors on stalks, blank plates. The glass is
clear all round, so the benches show from outside and you look out through every pane.

Inside, the cab's bench stands on a box over the front wheels, with two more benches
behind it and a deck over the engine at the back. The dashboard is painted metal in the
body's colour, and its one instrument is a round speedometer in a pod in front of the
driver (0 to 120 km/h, a long mark every 20) that follows the car. There is no rev counter
in the cabin, as in buses of the period; the HUD's rev counter stays (0 to 5000 rpm, red
from 4300; the engine's torque fades from 4600). The thin-rimmed two-spoke wheel is 430 mm
across and lies nearly flat on a steep column; it turns with the steering, 2.8 turns from
lock to lock. The long floor lever follows the gearbox: first and second on the driver's
side, third and fourth beside them.

The cockpit view is from a seated driver's eyes, on the left, just behind the front axle
and 1.61 m over the road, with nothing ahead but the dashboard and the screen. On a
level road you see the surface from about 4.8 m ahead of your eyes, which is 3.7 m ahead
of the front bumper: nearer than in any car here with a bonnet (la Paciosa: about 8 m).
The speedometer stands in a pod on the dashboard's top edge and is read through the
upper half of the wheel, clear of the HUD's panels; with the wheel turned a fifth of a turn
or more a spoke passes over it. The screen's pillars are close to your eyes and
wide for it, and the roof is low over the screen: you look out under it. The chase camera
stands further back and higher than the other cars', to see over the roof.

**Driving it.** 44 PS for over a tonne, a high centre of gravity (0.72 m) and swing axles
behind:

- It is slow: 0 to 50 km/h takes about 7 s, 0 to 80 about 16.5 s, and it tops out at
  about 113 km/h in fourth (the maker's figure is 105). Change up early; the engine pulls
  best around 2000 to 3400 rpm.
- It leans a great deal: about 8 degrees per g, well over la Paciosa's 5.7. Turn in early
  and gently and let it take its set.
- The rear wheels swing on half-axles pivoted at the gearbox. In a corner the outside
  wheel pushes the tail up (about 38 mm per g), the wheels lean out at the top and the
  rear loses grip: up to about 0.3 g the minibus understeers a little; past it, speeding up
  slowly round a corner, the tail starts to lead from about 0.35 g and you hold the
  corner with less steering than the corner needs. The limit is about 0.55 g. Brake
  before the corner, not in it, and keep the speed down: 45 km/h round a 30 m bend is
  near the limit.
- Lifting off in a corner near the limit lets the tail settle (30 to 40 mm) and turn in
  a little more; it does not spin from that alone.
- Under power the reduction gears in the hubs lift the tail: about 26 mm at full
  throttle in third, 18 mm in fourth. With the steering held still it keeps its line.
- The brakes are drums without a servo. A pedal pressed progressively locks a rear
  wheel first, above about 0.8 g, and the tail then wants to come round; a pedal
  stamped on at 60 km/h locks the fronts first, after about 0.2 s, and the rears after
  about half a second (0.47 and 0.59 s in the self-test). From
  80 km/h it takes about 32 m.
- Fully laden (nine aboard and luggage, 2070 kg) the minibus sits about 75 mm lower at the
  front and 85 mm at the back, the front on its bump rubbers. The game's runs are with
  the driver alone.

**The Car row** has one thing for this car: **Paint**, one of the six period colours for
the lower body (pastel blue, ivory, red, mint, yellow, sea blue; sea blue unless you
choose another), the same six the parked vans along the road wear. The choice is
remembered in `car.json`; `--paint mint` sets it for one run when the minibus is the car
driven.

**Setup.** Tyre pressures front and rear (the **Tyres F / R** tabs; 1.96 and 2.26 bar,
the maker's 2.0 and 2.3 in the old gauge unit; on this car the pressure changes how stiff
the tyre is as a spring and nothing else, as on la Paciosa). **Front torsion leaves** and
**Rear torsion bar** are the springs' own torsion rates (1539 Nm/rad and about 10.2
kNm/rad; 19.6 and 30 kN/m at the wheels). The rows for coil spring rates and spring
perches are not there: the minibus has neither. Dampers, the front anti-roll bar, brake
balance (65 % front), camber and toe, the gears and the final drive (5.51 with the hub
gears) are as on the other cars. The car has only its default setup; the ones you save
live in a `berta` folder inside the setups folder. What you saved while her key was `bus` (times, ghosts,
recordings, setups in the folder `bus`, her paint) is still hers; il Bus is now the van that is parked along the roads.

The underbody: the sills are 0.30 m off the road, the engine behind the rear axle 0.25 m
and the lowest part, the front axle's lower tube, 0.22 m. Over the lot's speed bump at 30
km/h and with the front wheels up its square 120 mm kerb the self-test records no contact
under the body.

### La Gipippa

An open 4x4 of the early 1980s: a tub without doors or roof, a flat screen in an upright frame, a hoop behind the seats
and the spare wheel on the tailgate. The cockpit view is from high up, 1.50 m over the road. Of the instruments
in front of you only the speedometer works (0 to 160 km/h); the engine's speed is on the HUD. Both floor levers move: the
long one follows the gearbox, the short one beside it the drive (forwards for the low range, back for four-wheel drive).

**The drive.** She drives her rear wheels. X or J steps the lever through **2WD**, **4WD** and **4WD low** (see
[The 4x4 lever](#the-4x4-lever)). In 4WD low first gear is 34.7 to 1, against 13.3 in the high range: at idle she walks at
about 3 km/h, and on dry tarmac grip, not the engine, ends the climb, at about 70 %.

**Driving it.** A big slow engine, soft leaf springs, a high body on a short wheelbase:

- The engine pulls from idle and has given its best by 3200 rpm. Change up early: 0 to 100 km/h takes about 12 s. She is
  fastest in fourth, about 147 km/h; fifth is a long gear for a quiet cruise, and 142 is all it reaches.
- It leans about 15 degrees per g, more than any car here. Turn in gently and wait for it to settle.
- Slow down before a fast bend, not in it. When you lift off or brake with the wheel held still, the bend tightens and the
  tail can come round. In a bend of half a g, lifting off hardly moves it at 70 km/h and spins her at 90 in third gear; with a
  light touch of the brake she spins from about 75. A higher gear, or opening the wheel as you lift, helps.
- The two rigid axles tilt with the ground, so the wheels stay on it where it is rough. A wheel that hangs in the
  air spins (both differentials are open).

**The Car row** has the lever and **Paint**, any of the palette's sixteen colours (orange unless you choose another).
The choice is remembered in `car.json`; `--paint dark_green` sets it for one run when la Gipippa is the car driven.

**Setup.** Tyre pressures (1.93 bar; they change how stiff the tyre is as a spring, and nothing else), dampers, brake balance,
the gears and the final drive (3.31), which moves both axles together. There is no anti-roll bar as she comes. The setup
**highway** comes with the car: the factory's longer final drive, 2.73, and 2.1 bar, for long roads. The ones you save live in a
`gipippa` folder inside the setups folder.

### La Lepre, la Scatoletta, la Zeppa and la Codamozza

Each has two or three engines, two sizes of tyre and paints of its own. The **Car** row has **Tyres** and **Paint**, L (the
engine key) goes round the engines, and all three choices are remembered in `car.json`. For one run there are `--engine`, `--tyres`
and `--paint`. The first of each is the car as it comes:

| | Engines | Tyres | Paints |
|---|---|---|---|
| la Lepre | `1.3`, 67 PS; `1.1`, 55 PS; `1.3s`, 75 PS, the sister coupé's | `145`; `165` (165/70 R13) | `bright_green`, `orange_red`, `white`, `lemon_yellow`, `arctic_grey`, `light_green` |
| la Scatoletta | `0.9`, 45 PS; `0.85`, 34 PS | `135`; `145` (145/70 R13) | `coral_red`, `white`, `ivory`, `enamel_blue`, `bay_blue`, `land_brown`, `sand_beige`, `black` |
| la Zeppa | `3.0`, 188 PS; `2.5`, 156 PS | `60` (195/60 R14); `55` (195/55 R15) | `racing_red`, `black`, `mid_grey` |
| la Codamozza | `1.1`, 56 PS; `1.0`, 45 PS | `135`; `155` (155/70 R13) | `bright_red`, `white`, `dark_red`, `quartz_grey`, `dark_green`, `deep_blue`, `spring_blue` |

The gearbox and the weight stay the same with every engine. What they do, driver aboard, tank full:

| | 0 to 100 km/h | Top speed |
|---|---|---|
| la Lepre 1.3 / 1.1 / 1.3s | 13.6 / 16.2 / 12.7 s | 158 / 148 / 165 km/h |
| la Scatoletta 0.9 / 0.85 | 18.3 / 22.8 s | 141 / 130 km/h |
| la Zeppa 3.0 / 2.5 | 7.7 / 8.9 s | 236 / 223 km/h |
| la Codamozza 1.1 / 1.0 | 14.9 / 17.6 s | 165 / 154 km/h |

**Driving them.** The three small ones drive their front wheels. Too fast into a bend they run wide, and lifting off brings the nose
back in; the tail stays behind you, even with a light touch of the brake. La Scatoletta leans the most. In a hard stop on
dry tarmac, from about half the pedal, a rear wheel of la Lepre, la Scatoletta or la Codamozza locks before the front ones if you leave the
steering wheel alone: steer to keep her straight, and ease the pedal; near the limit la Scatoletta's rear wheel locks first even so. La Zeppa drives her rear wheels, and both of them pull out of a bend, thanks to the differential.
Her weight is nearly even front and rear, and she holds her line when you lift off.

**Setup.** Tyre pressures (they change how stiff the tyre is as a spring, and nothing else), dampers, brake balance, the gears and the final
drive. La Scatoletta comes without anti-roll bars. La Zeppa's rear wheels stand upright on their tube, so there is no camber or toe to
set behind. The setups you save live in a folder of the car's own inside the setups folder.

### Il Soffione

Two engines, two sizes of tyre and four paints. The **Car** row has **Tyres** and **Paint**, L (the engine key) changes the engine, and
all three choices are remembered in `car.json`. For one run there are `--engine`, `--tyres` and `--paint`.

| Engine | 0 to 100 km/h | Top speed |
|---|---|---|
| `220`, 220 PS, as he comes | 6.9 s | 255 km/h |
| `250`, 250 PS, the later one | 6.6 s | 264 km/h |

Tyres: `55` (205/55 in front, 225/50 behind, both R16) or `50` (225/50 in front, 245/45 behind, both R16). Paints: `signal_red`, `white`, `slate_blue`,
`light_bronze`.

**The turbocharger.** The exhaust turns a small wheel that blows air into the engine, and that wheel takes time to spin up. Lift off
and it slows down; open the throttle again and the engine first pulls like a plain 2.5, then the push grows. How long that takes goes by
the revs: from off the throttle to nearly full boost 2.3 s at 2000 rpm, 0.9 s at 3000, 0.4 s at 5000. The `250` has a larger turbine: more push at
the top, and a longer wait, most of all below 3000. You hear it too: a faint whistle climbs
as the wheel spins up, and when it has stopped climbing the boost is there. Lift off, and it falls away under a quiet rush of air. So keep him above 3000 rpm, change down before a bend and not after it, and open the
throttle a little before you want the push. Feed it in gently on a bend: the push arrives after your foot has moved.

**Driving him.** His weight is nearly even front and rear, and he runs a little wide at the limit. In a hard stop the front wheels lock first, so
he stays straight. The handbrake is a weak one: in a straight line it may lock one rear wheel only, in a bend it brings the tail round.

**Setup.** Tyre pressures (2.5 bar; they change how stiff the tyre is as a spring, and nothing else), springs, dampers, both anti-roll
bars, brake balance, the gears and the final drive. The setup **sport** comes with him: stiffer springs and front bar, for smooth roads. The ones you save live
in a `soffione` folder inside the setups folder.

### The newest cars

As with the four above: L changes the engine, **Tyres** and **Paint** are in the **Car** row, and `--engine`, `--tyres` and `--paint` choose for
one run. The first of each is the car as it comes:

| | Engines | Tyres | Paints |
|---|---|---|---|
| la Visiera | `190`, 190 PS; `240`, 240 PS, the rally tune | `70`; `50` (205/50 R15 in front, 225/50 R15 behind) | `orange_red`, `light_blue`, `yellow`, `white`, `light_green`, `dark_blue` |
| la Briciola | `1275`, 76 bhp; `1071`, 70 bhp; `970`, 65 bhp | `145`; `165` (165/70 R10) | `deep_red`, `dark_green`, `pale_blue`, `cream`, `pale_yellow`, `smoke_grey` |
| la Cassapanca | `2.3`, 115 PS; `2.3hc`, 131 PS | `185`; `70` (185/70 R14) | `dark_red`, `bright_red`, `dark_green`, `mid_blue`, `grey_blue`, `silver`, `beige`, `white` |

| | 0 to 100 km/h | Top speed |
|---|---|---|
| la Visiera 190 / 240 | 6.9 / 6.3 s | 242 / 263 km/h |
| la Briciola 1275 / 1071 / 970 | 11.1 / 12.6 / 13.8 s | 164 / 162 / 155 km/h |
| la Cassapanca 2.3 / 2.3hc | 12.8 / 12.1 s | 179 / 187 km/h |

**La Visiera** has 61 % of her weight on the rear wheels and her engine close to the middle: she answers the steering wheel at once. In a
bend she turns in a little more as you go faster, so she needs small, smooth movements at speed. Lift off in
a fast bend and her tail comes round, slowly at first: steer against it at once, for after half a second it is mostly too late. Above 230 km/h a hard jerk of the
wheel spins her. In a stop her front wheels lock first. Her setup, **highway**, has the longer final drive.

**La Briciola** has a wheel at each corner and little weight to move. She drives her front wheels and runs a little wide when you ask too
much. Her springs are cones of rubber that stiffen as they are loaded, so she rides alike with one aboard or four; the drawer has a row
for each cone's rate. Her setup, **hills**, has the shorter final drive.

**La Cassapanca** leans more than any other but la Gipippa, and takes her time. In a hard stop her front wheels lock
first: ease the pedal when you need to steer. Her handbrake holds her on a hill and does not lock the rear wheels
in a straight line. She is fastest in fourth; fifth is for quiet roads. Her setup, **highway**, has firmer tyres.

### La Tozza

Two engines, two sets of tyres and three paints. The **Car** row has **Tyres** and **Paint**, L (the engine key) changes the engine, and
all three choices are remembered in `car.json`. For one run there are `--engine`, `--tyres` and `--paint`.

| Engine | 0 to 100 km/h | Top speed |
|---|---|---|
| `160`, 160 PS, as she comes | 8.3 s | 211 km/h |
| `185`, the tuning kit's 185 PS | 7.8 s | 213 km/h |

Tyres: `road`, her own metric ones, or `semi`, the semi-slicks of the time. Paints: `garnet_red`, `lake_blue`, `pearl_white`.

**The turbocharger** works as [il Soffione's](#il-soffione) does, on a much smaller engine: below 2250 rpm there is little push to wait for, at
3000 it takes about two seconds to come, at 5000 0.7 s. Keep her above 3500.

**Driving her.** Six tenths of her weight are on the rear wheels. In a hard stop on a straight the front wheels lock first. In a fast bend stay off the brake: a light touch on
the pedal, held while she slows, can bring the tail round.

**Setup.** Tyre pressures (1.5 bar in front, 2.0 behind; they change how stiff the tyre is as a spring, and nothing else), springs, dampers, both
anti-roll bars, brake balance, the gears and the final drive. The setup **kit** comes with her: the 185 PS engine on the semi-slicks. The ones
you save live in a `tozza` folder inside the setups folder.

### La Grintosa

Three engines, three sizes of tyre and four paints. The **Car** row has **Tyres** and **Paint**, L (the engine key) changes the engine, and
all three choices are remembered in `car.json`. For one run there are `--engine`, `--tyres` and `--paint`.

| Engine | 0 to 100 km/h | Top speed |
|---|---|---|
| `210`, 210 PS, as she comes | 8.2 s | 227 km/h |
| `215`, the later version's 215 PS | 7.7 s | 230 km/h |
| `185`, the first version's 185 PS | 8.6 s | 215 km/h |

Tyres: `50`, `45` or `55`, by the height of the sidewall. Paints: `rally_red`, `white`, `dark_green`, `night_blue`.

**The turbocharger** works as [il Soffione's](#il-soffione) does: at 2000 rpm the full push takes nine seconds to come, at 3000 one and a half, at
4500 0.65 s.

**Four driven wheels.** There is no lever: a centre differential gives 47 % of the torque to the front and 53 % to the rear, and lets the axles turn at
different speeds, so she does not bind in a corner on dry tarmac. When one axle starts to spin a coupling sends torque to the other, and the rear differential gives
the wheel with grip up to five times the other's. The handbrake still locks the rear wheels alone.

**Driving her.** On dry tarmac she runs wide, on the throttle too, and stays on her line when you lift off or brake lightly in a bend. On
very slippery ground and on gravel she runs wide first; stay on the full throttle in first or second and her tail comes out after two to five seconds.

**Setup.** Tyre pressures (2.2 bar all round; they change how stiff the tyre is as a spring, and nothing else), springs, dampers, both anti-roll bars,
brake balance, the gears and the final drive. The setup **laden** comes with her: 2.5 bar all round, for a heavy load. The ones you save live in a `grintosa`
folder inside the setups folder.

### The 4x4 lever

Il Camoscio drives its front wheels. X or J (the car's own control, remappable,
**car's own control** in the Keyboard tab; on a gamepad or a wheel, d-pad left; on the touch layer,
the 4x4 button) moves the lever: in, the rear axle is coupled rigidly to the front
one, so both turn together and the drive is shared by grip; out, front drive again. The
HUD's amber **4X4** lamp is lit while it is in (a click on the lamp works it too; on the
touch layer the top line says **4x4 in** or **4x4 out**), and the drawer's car row has the lever
too. Every car change starts with the lever out. On la Scheggia the key does nothing, and
the lever does not move while the game is paused (la Piera's roof does); the drawer's row and the touch menu's move it then too.

**A car with a low range** (la Gipippa, who drives her rear wheels in 2WD) has three places on the same control: **2WD**, **4WD**, **4WD low**,
and round again. The low range gears the engine down before both axles, for pulling away on a
steep climb and for crawling. It goes in and out only below 5 km/h with the clutch open: stop on the
brake (the automatic clutch opens by itself), select neutral, or press the clutch pedal of a wheel. Otherwise the step from
4WD goes back to 2WD, or the lever stays in 4WD low, and a message says why. The lamp's name reads
**4X4** in 4WD and **4X4 LOW** in 4WD low; the drawer, the touch menu and the touch layer's top line name the place. A saved setup
of such a car keeps the lever's place (one that names none is 2WD); a replay's lamp shows the place the
lever had then, on every car with a lever.

On dry tarmac keep it out. There is no centre differential, so in a corner the front
wheels, which run on a wider arc, must turn as fast as the rears: the tyres scrub
against each other and the drive line winds up. On full lock at a quarter throttle the
fronts end up braking (about 3 % slip backwards) while the rears push (3 to 9 % forwards):
the car runs wider, with more slip angle at the front, and is slower round the circle
(15 km/h after eight seconds against 17 in front drive). Off the lock it hardly matters. It pulls away a little better
in: 32 km/h after three seconds of full throttle against 29 km/h in front drive (the
self-test's figures), because the front tyres no longer spin as the weight moves back.
The lever is meant for gravel, mud, sand and wet grass, where the tyres can slip enough
to let the wind-up go (see [Off the road](#off-the-road)).

### The handbrake

The handbrake (Space, X on a gamepad, HANDBRAKE on the touch screen) works on the rear
wheels only, on every car. A full pull in a straight line on dry tarmac locks both of
them (checked at 30, 60, 100 and 140 km/h; il Camoscio and la Gipippa to 130, la Piera to 80, the minibus,
la Lepre, la Scatoletta and la Codamozza to 100); the front wheels keep turning. Keys, buttons and the touch bar are all or
nothing: the lever is fully up while held (it takes about a tenth of a second to get
there) and down when released.

- With the rears locked the tail has almost no side grip: with any steering on, the car
  turns round its front wheels, which is the handbrake turn. Pulled at 60 km/h with
  30 % of the lock on, the cars have turned about 135 to 200 degrees two seconds later
  (the minibus about 80).
  La Peperina in race trim has a longer handbrake lever than the road car: with
  the road car's lever its slicks grip too well, and the loaded outside rear would
  keep turning in a turn.
- In a straight line the locked rears slow the car at 0.3 to 0.5 g (la Scheggia at
  0.55 to 0.75), and a long pull at speed lets the tail step out on its own: at
  100 km/h with the hands straight the cars have turned 45 to 130 degrees after two
  seconds (la Piera 45 to 70 at 80 km/h; the minibus only a few degrees).
- How soon they lock: 0.1 to 0.25 s after the pull on la Piera, il Camoscio
  and la Peperina (0.1 to 0.55 s as the road car), later the faster
  the car goes. La Paciosa, la Scheggia and the minibus drive their rear wheels, and in
  gear the engine holds them up until the clutch lets go: 0.25 to 0.8 s on la Paciosa,
  about 0.55 s on la Scheggia and 0.35 to 0.5 s on the minibus. With the clutch pedal down
  it is 0.15 to 0.45 s on la Paciosa, 0.13 to 0.3 s on la Scheggia and 0.1 to 0.3 s on
  the minibus. The game lets the clutch go for you as the engine slows; with a clutch
  pedal, press it first.
- Il Camoscio with the lever **in** is another exception. Its rear axle is tied
  rigidly to the front one, so the rears cannot stop without the fronts: the handbrake's
  force is shared by all four tyres, none locks, and the car just brakes, harder than
  in front drive (about 0.7 g from 60 km/h). For a handbrake turn, take the lever out.
- The drawer's **Handbrake torque** row (Brakes) sets the torque per rear wheel at full
  lever. The defaults are 900 Nm on la Scheggia, 707 on il Camoscio, 650 on
  la Piera, 1017 on la Peperina (688 as the road car), 874 on la Paciosa and 956 on
  the minibus. A
  saved setup holds only the values that were changed, so one that set this row keeps
  its own figure and every other setup gets the new default.

## Off the road

Off the asphalt the ground can give way. Beach sand, scrub, woodland, orchards, vineyards and
wetland are soil: the tyres sink in (you can see the wheels go down into it), the soil
ahead of them slows the car as if the brakes were dragging, and grip builds up gently
with wheelspin instead of peaking as it does on tarmac.

Gravel, verges and dry grass are firm ground, each with less grip than the one before:

- **A hard track** (a gravel or dirt road, the training yard, the Scrub Loop) holds a little over three quarters of what
  tarmac does (0.78). It is the best ground off the road: a stop with the wheels locked takes about 16 m from 50 km/h.
- **A verge** holds a little less (0.72), **loose gravel** and shingle less again (0.66, locked).
  On loose gravel a locked wheel ploughs the stones up before it and stops the car a little sooner than a wheel that
  still turns.
- **Dry grass** and bare earth hold half of what tarmac does (0.50): the same stop takes about 25 m, and bends
  want to be taken much slower.

On all of them the tyres give no sudden break-away in a slide: the side grip rises to its top and stays there. Sticky tyres are no help:
a tyre counts at most as a good road tyre, so la Scheggia and la Peperina on slicks lose most of their lead. Rock is firm and
slippery as well.

Wheelspin digs: a wheel spinning in soft sand digs itself a hole up to four times its
normal depth within a second or two (faster the faster it spins), and the car then has
to climb out of it. Feather the throttle
so the wheels turn only a little faster than the car moves. A car stopped in soft ground
sits in its ruts, which nearly hold it on a gentle slope: it creeps down slowly, about a
centimetre a second, so use the brakes.

What a car manages follows from its own tyres, weight and drive: narrow tyres under a
heavy corner sink deepest, wide light ones float; la Gipippa on her big tyres gets
furthest, then il Camoscio, both with the lever in. On deep soft sand only those two get along well, up gentle slopes too, with a light
foot; la Piera, la Berta and la Gipippa with her lever out get some way, the other cars bog down after a few metres.
That is the deep sand of the off-road area's strip and ramps. A beach is easier: about 5 cm of loose
sand over firm, damp sand. The tyres go through the loose sand and stand on the firm: every car pulls away, gets
going again after spinning its wheels, and climbs a gentle slope; up a 10 % slope la Scheggia hardly moves. Sand drags,
and more the faster you go, because the tyres throw it aside: at 60 km/h it slows you by about a third of
a g, at walking pace by a tenth. Grip in bends is low, about half of what a road tyre holds on tarmac or less, but locked wheels dig in and stop the
car about as soon as on a hard track. La Peperina's slicks have no grooves to
bite with: on deep sand she is the worst of the cars, and does better on her road tyres (the drawer's
**Tyres**). In deep mud every car bogs down and can settle on its floor. With the
4x4 lever out, a wheel in the mud spins while the one on firm ground stands still: put
the lever in.

The ground is dry; wet ground (grass turning to a soft wet loam, softer loam elsewhere,
deep greasy mud in the wetlands, firm wet beaches) is in the physics but not yet in the game's
settings.

The railway beside the coast road (Castel di Tusa to Cefalù) can be driven on: the car
rides on the ballast, the sleepers and the rails as they are drawn (the sleepers stand 4
cm over the ballast, the rails 15 cm) and on the rail bridges' beds. Everything there
grips like ballast (the rails and sleepers have no grip of their own yet), also where the
bed reaches onto the road's edge (beside the track near km 12 and km 28.5-29 of the coast
road). The bank's sides are steep faces: a car on the bank feels them as a drop. From
the ground beside the track a side up to 0.6 m tall is felt as a step (a limit of the
ground model, not a promise that a car gets up it); where the bank stands taller over
the ground (about 2 % of its length) the side is not felt and the car runs into the drawn
embankment instead of onto it. Under a rail bridge the road is the road, not the bed over it. At a
level crossing the rails are flush with the asphalt (their heads are drawn on it, like
paint); just off the asphalt the bed rises to its own height, up to about 20 cm over the
verge in one step.

The pavements beside the streets and at their junctions are felt as they are drawn: a wheel that mounts one
rides on its top, 12 cm over the asphalt's edge, and grips as on paving.

The four station platforms are felt as they are drawn: a car that climbs onto one (its
edge stands about 0.45 m over the ballast) rides on its top, 0.9 m over the track's
formation, and grips as on paving. Their backs and ends are closed now, steep faces down
to the ground. Where a second track runs in beside a platform (at the western end of one
of them, for about 30 m), the platform stops short of that track's ballast.

The rail bridges' decks are felt beside the bed too, flat at the bed's foot between the
parapets: on the wide street deck of two tracks and on the widest arch a wheel that leaves
the ballast rides on the deck (before, it fell through to the road or the ravine below).
On the narrower bridges, 6 m wide, the deck is felt as a strip about half a metre wide
each side, between the ballast's edge and the parapet. From under a bridge nothing of the
deck is felt. A wheel that leaves a bridge's end beside the track rolls down a short slope
onto the track's shoulder; beyond the shoulder's edge it still drops off the embankment.

### What you hear and see off the asphalt

Each wheel sounds and marks the ground under it, so you can hear and see which wheels
have left the road. Every tyre makes a rolling roar that grows with speed (about 9 dB
louder each time the speed doubles) and fades to nothing at a standstill, on asphalt
too: at a steady 50 km/h it sits a little under the engine. On asphalt and concrete (the
Test Yard's wet pad too) the tyres also scrub near the limit and squeal past it, and a
sliding tyre leaves a black rubber mark. Off it there is no rubber squeal; the ground
makes the noise instead, louder the faster the wheel rolls, the harder it slides, the
more load it carries and the deeper it sinks, each wheel on its own side (left wheels to
the left). At walking pace all of it is quiet:

| Ground | Rolling | Sliding or spinning | What it leaves |
| --- | --- | --- | --- |
| asphalt, concrete | a smooth roar | scrub and squeal (the tyres) | black rubber marks |
| stone setts (the old streets and squares of the villages) | a louder roar and a rumble that rises with the speed: the stones passing under the tyre | scrub and squeal, as on asphalt | black rubber marks |
| gravel, verges, the training yard, the Scrub Loop's track, its ford's bed and its berms' faces | a louder, dense crunch of stones under the tread, the odd bigger stone standing out | stones thudding against the floor and the arches | lines of pushed-aside stones, spread wider in a slide |
| grass, the loam strips, ramps and ruts, the Scrub Loop's damp loam, its ruts and the Trial's climb | a low, soft rumble, quieter than asphalt | soft thumps of torn turf | flattened darker grass; earth showing where the tyre sinks in |
| earth (scrub, woods, orchards, vineyards, the Scrub Loop's land, windrows and spectators' bank) | a dull rumble, a little grit, the odd clod | soil thrown, clods against the car | a brown print |
| clay | a dull rumble and clods | soil thrown, a sticky suck | a dark brown print |
| dry sand (the Scrub Loop's bowl too) | a low, quiet rumble | a dull rush of thrown sand (only when the tyre really spins or slides) | a pale line of turned-over sand |
| wet sand | lower still | a softer rush, a little suck | a dark wet print |
| mud (the Trial's bog too) | a thick low rumble and irregular sucks and slaps, more the deeper the tyre sinks | thrown mud and more sucking | a dark wet rut |
| bare rock | a louder rough roar and a drumming | half the asphalt's squeal | faint dark scuffs |
| railway ballast | a loud, coarser crunch | stones thrown against the car | faint pale scuffs |

Off the asphalt a wheel bouncing through ruts or over rough ground also drums. On loose
ground the tyre leaves a print whenever it rolls there loaded, not only when it slides:
darker and wider the deeper it sinks, wider and scuffed when it slides. Crossing from one
ground to another the sound changes over about a fifth of a second. The marks are only
drawn: the car does not feel its own tracks (the physics keeps its own memory of a rut
under a stopped wheel). Prints and rubber marks share the skid-mark pieces of the
graphics preset (see "Graphics quality"), and past that number the oldest go first; a long
straight print is one piece (three on gravel, one per line of stones). A replay shows the
marks laid by its moment, of those still kept, and the knocked cones where they last lay still before it (their
way there is not recorded). In a replay the ground's sound follows
the replayed wheels, without the sinking and drumming, which are not recorded.

## The training area

Through the gate in the middle of the parking lot's west wall (turn round from the start
box) lies an off-road training area, with every kind of ground and slope side by side so
you can try a car on each and compare. `--at offroad` starts outside the gate, `--at`
with a piece's name (below) just before that piece, facing into it. R puts the car back
on its wheels where it is (on a slope too), Cmd-R (Ctrl-R) back to the start.

Leaving the gate you face west across a gravel yard. Straight ahead are the surface
strips, beyond them the slope ramps; to the right (north) the side slopes, the axle
twister and the ruts; to the left (south) the steps, the ditch and the crests. Each is
labelled on the yard before it. Everything that is not soil is concrete, taken as grippy
as dry asphalt; the yard is gravel.

Each ground has its own look so you can tell them apart at a glance: grey speckled gravel
with stones lying on it, grass worn to earth in the wheel lines, tan wet sand with darker
damp patches, pale rippled dry sand, red-brown clay with a paler crust, dark mud with
puddles in its hollows (the deep mud darker and wetter). The tracks, puddles and stones
are only drawn: each strip grips the same all over, and the stones do not move the car.
The same goes for the parking lot: its repairs, cracks, oil stains, tyre marks and worn
paint are only drawn on level asphalt, which grips the same everywhere.

What each car managed below comes from the game's own runs, see
[developing](developing.md): mostly `course_table`, a steady driver starting 4 m before
each piece, asking for 9 km/h (22 km/h on the strips), feathering the throttle on soil,
straight along its middle; the stop and restart on the ramp and the crawl over the
twister (5.4 km/h) from `cars_on_the_20_percent_ramp_and_the_dry_sand`; the figures from
rest on dry sand from the physics' soil tables (`crates/m7-physics/tests/soil.rs`).
They are not tuned: a better line, more or less speed, or the lever change the outcome.
**The 4x4** in them is il Camoscio. La Gipippa was not driven over each of them; what was seen of her is said by name.

**Surface strips** (`asphalt`, `gravel`, `loam`, `wet-sand`, `dry-sand`, `clay`,
`mud-pit`, `deep-mud`): eight flat strips 75 m long and 15 m wide, to brake, corner and
pull away on each ground. The grass is a sandy loam, the mud pit 15 cm of mud on a firm
bottom, the deep mud has no bottom. Every car gets across the grass, the wet sand and the
clay. Dry sand is the
test: from rest only a 4x4 with the lever in gets going well (the soil tables, in ten seconds: la Gipippa 55 m,
il Camoscio 32 m; la Grintosa 25 m, la Visiera 21 m, la Piera 16 m, la Tozza 15 m, la Berta and la Gipippa with the lever out 11 m, the others 8 m or less, la Peperina on slicks
half a metre); with the short run-up from the yard most
cars get across, but il Camoscio with the lever out bogs down after about 67 m, la Paciosa after 37 m, la Codamozza after 33 m, la Briciola after 23 m and
la Peperina on slicks after 14 m. The mud pit lets only la Grintosa and the 4x4s
with the lever in through, she and il Camoscio with their floors dragging (la Gipippa with the lever out and la Berta get furthest of the others, 30 and 27 m); in the deep mud every car sinks onto its
floor within a few metres.

**Slope ramps** (`ramp-10` to `ramp-50`, `sand-10` to `sand-30`, `loam-10` to
`loam-30`): 6 m wide, a 2 m easing at half the grade, 10 m at the full grade, another
easing, an 8 m flat top, and down the far side at the same grade or 20 %, whichever is
gentler; 1.2 m high at 10 % to 6 m at 50 %. The sides are walls: keep to the middle.
Long enough to stop half way up and start again: on the 20 % ramp every car holds on the
brake and restarts rolling back less than 10 cm. On concrete every car climbs 10 to 30 %;
at 40 % the 4x4 with the lever out and la Piera stop part way up (la Scheggia, la Peperina, la Paciosa, la Zeppa and
il Soffione get up touching their floors); at 50 % only la Scheggia, the minibus
(its engine's weight is on the driven wheels), il Soffione, la Visiera, la Tozza, la Grintosa, la Gipippa and the 4x4 with the lever in get up. With a run-up, il Camoscio with the lever in, la Gipippa, la Visiera and la Grintosa
get up 10 % of dry sand, and la Gipippa with the lever in up 20 % (from rest, in the soil tables: il Camoscio 15 %, la Gipippa a little
way up 25 % before she stops); nothing climbs 30 %. Every car climbs 10 % of loam; the 4x4s, la Piera, la Berta, la Visiera, la Tozza, la Grintosa and la Scheggia
20 %, but il Camoscio only with the lever in; at 30 % only la Grintosa and the 4x4s with the lever in get up.

**Side slopes** (`camber-15`, `camber-25`): 8 m wide, leaning across at 15 and 25 %,
twisting in and out over 10 m. Every car crosses both; at 25 % most lift a wheel, and la
Scheggia, la Paciosa, la Zeppa, la Codamozza, il Soffione and la Tozza touch their floors.

**Axle twister** (`twister`): humps and holes 20 cm high and deep, 2.4 m apart along the
lane and 1.4 m across it, so one wheel of each axle is on a hump while the other is in a
hole and the car twists diagonally. It lifts a wheel on every car. At a crawl (5.4 km/h)
the 4x4 with the lever out, la Peperina, la Paciosa, la Berta, la Lepre, la Zeppa, la Codamozza, il Soffione, la Grintosa and la Briciola stop with a driven wheel
spinning in the air (an open differential sends the drive to the wheel that is free; la Grintosa's rear one multiplies the torque of the wheel in the air, which is none): on
the 4x4, put the lever in. A little faster they roll through. La Gipippa gets through with the lever in or out.

**Ruts** (`ruts`): two grooves 20 cm deep, 1.44 m apart, in wet loam. La Scheggia, la Peperina, la Piera, il Soffione, la Visiera, la Tozza and la Briciola beach on the
crown between the ruts and stop; the other cars get through, most with their floors brushing it.

**Steps** (`step-15`, `step-25`): a square step up of 15 or 25 cm, 8 m of flat, a step
down. Every car gets up both; on the 25 cm step every car but la Gipippa and the 4x4 with the lever out
hits its floor.

**Ditch** (`ditch`): 0.5 m deep, 1 m wide at the bottom and 3 m at the top, crossing
the lane at 45° so the wheels drop in one at a time. Every car crosses; all but la Gipippa
touch their floor.

**Crests** (`crest-20`, `crest-40`): straight up at 20 or 40 % over 3 m (0.6 or 1.2 m high) to a sharp top and
straight down, for approach, departure and breakover angles. On the 20 % crest la Scheggia, la Peperina, la Paciosa, la Zeppa,
il Soffione, la Tozza, la Cassapanca and la Grintosa ride over on their floor, and the others clear it;
over the 40 % crest every car slides on its floor.

## The Scrub Loop

Through the gate in the parking lot's east wall, just north of its middle (follow
**SCRUB LOOP** painted on the lot), lies the Scrub Loop (`--at circuit`): a closed dirt
lap of 1.43 km over gently rolling land, in the manner of a club motocross or rallycross
track. It has no straight edge and no square corner: sweeping bends of different radius,
esses, hairpins, a banked sandy bowl, a row of whoops, a climb to a hilltop 12.5 m up and
the drop from it, driven anticlockwise. Ten stations come in order, each a line across
the track marked by a pair of small orange flags on thin posts, one on either verge; the
only line painted across the track is the start/finish line, under a chequered banner on
two posts. `--at circuit` starts 15 m before the start line, `--at circuit-STATION`
(`ford`, `esses`, `bowl`, `whoops`, `hairpin`, `climb`, `hilltop`, `ruts`, `knoll`,
`last`) a little before a station, facing the way round.

The track is packed gravel, 7 to 9 m wide (the widest on the home straight and in the
bowl), its edges wandering a little, every bend laid in towards its inside (at most 5 %).
It runs in shallow cuts and on low fills through the land, which rises and falls round
it. Off the track the land is loose gravel and soil, 3 cm over a firm bed: a wheel that
spins there digs in, down to the bed.

1. **Start / finish** on the home straight, running south past the gate, with the
   spectators' bank (1.8 m high) on its left, a wooden rail along its top and a small
   marshals' hut at its south end.
2. A long left sweep onto the south side.
3. **Ford**: down into a dip about 1.3 m deep, through a ford 14 m long and 15 cm deep,
   and up the far side on damp loam (3 cm over a firm bed). The water is drawn only: the
   tyres run on its firm, wet gravel bed, and the water itself (its drag, its wave, its
   spray) is not in the physics, so the ford drives as a dip.
4. **Esses**: four linked bends.
5. **Bowl**: a banked left-hand half circle about 27 m in radius, on 4 cm of dry sand,
   with a berm round its outside.
6. **Whoops**: 48 m of rollers 13 cm high and 6 m apart, west through the middle, set a
   little askew so they rock the car as well as lift it.
7. **Hairpin**: right, 15 m in radius, the tightest bend of the lap.
8. **Climb**: east again and up the hill, 9.6 % at its steepest.
9. **Hilltop**: a left-hand bend on top, 12.5 m above the start.
10. **Ruts**: on the way down, first 48 m that lean out of their bend at 8 % (off-camber),
    then two ruts 5 cm deep over 30 m in damp loam.
11. **Knoll**: the carousel, a long right-hander about 44 m in radius round the knoll.
12. **Last turn**: north, then a left hairpin about 20 m in radius onto the home straight.

**Windrows and berms.** Both edges of the track are lined with windrows: low rounded
banks of loose dirt, about 30 cm high (higher and lower by up to a third along the way)
and 2.5 m across at the base, about a metre out from the edge, as a grader leaves them
beside a dirt track. On the outside of the tighter bends (under 45 m radius) the windrow
grows into a berm, 60 cm high on a 6 m base at 24 m radius and tighter, its face packed
hard. Running off over a windrow costs time and rarely traps a car: run off at 29 km/h,
turned 20 or 45° off the way, every car gets across in 2.5 to 4.8 s. Coming back from the land, from rest
with a run-up of about 25 m, every car gets back over, square on or at 45°, on a quarter of the pedal or more; low cars
scrape their floor on the crest. How it goes depends on the place: the windrows' height
wanders (about 15 to 39 cm as the ground has them). Left astride a windrow, the floor on its crest, most cars drove off
within 5 s where it was tried, la Berta in 11 s, la Gipippa with the lever out, il Soffione and la Tozza in 28 s, la Briciola in 33 s; la Peperina on slicks, la Paciosa,
la Zeppa, la Visiera and la Cassapanca stayed beached.
The windrows have no gaps: R brings a car back onto the way it left (5 s with the clock
running).

Cutting across the land does not pay: from every leg of the lap to every other leg
within 80 m of it, il Camoscio with the lever in driving straight across got stuck
on the land, took longer, or missed a station whole (no time).

**What is solid.** The start/finish posts, every tree's trunk and every rock stop a car,
and so do the spectators' rail and the marshals' hut. The bushes are soft: a car drives
through them. Nothing stands near the track: trees at least 8 m beyond a windrow's
outer foot, rocks 5 m, bushes 3 m.

**The Trial** is the one harder way, for those who want it. Just before the carousel a
narrower way (about 5 m wide) goes straight on where the lap bends left into the
carousel, runs 143 m through a bog
(12 m of mud 15 cm deep), across a firm level landing, straight up the knoll's east face
on 10 cm of loam (up to 24 %), over its top and down the far side (18 %), and rejoins the
lap before the last turn. The carousel it stands in for is 230 m. The knoll's station
line runs on across the Trial at the knoll's top, so a lap by the Trial misses nothing.
It is quicker than the carousel for no car at the careful pace: it is the hard way
round, not a short cut. A car
stuck in the bog or on the climb gets out with R (5 s).

What the cars do (the game's own runs, see [developing](developing.md):
`a_fair_lap_for_every_car` and `the_trial_beside_the_carousel`; a scripted driver, not a
car's best). The careful driver goes 43 km/h at most, takes bends at a third of a g and
slows at 1.5 m/s², and takes 18 km/h through the ford and the ruts, 22 km/h over the
whoops and 25 km/h on the bowl's sand. Every car gets round at that pace with no station
missed and no penalty, never off the way and with its floor never touching, but for la Zeppa, whose low front apron
brushes the ground once. Into the
bowl's sand at 50 km/h the cars slide 5 to 6.5 m wide onto the berm and come back off
it (la Piera, who does not reach that speed there, stays within 4 m); at 36 km/h none goes more than 2 m off its line. The Trial was driven at 22 km/h
into the bog and up the climb:

| Car | Careful lap | The Trial | Round the carousel |
| --- | --- | --- | --- |
| il Camoscio, lever in | 2:28.5 | 28.8 s | 19.9 s |
| il Camoscio, lever out | 2:30.4 | 30.8 s | 19.9 s |
| la Scheggia | 2:29.5 | stuck in the bog | 19.8 s |
| la Piera | 2:37.4 | stops on the climb | 20.6 s |
| la Peperina, slicks | 2:27.0 | 30.8 s | 19.8 s |
| la Peperina, road tyres | 2:25.9 | 28.1 s | 19.8 s |
| la Paciosa | 2:27.4 | 28.4 s | 19.9 s |
| la Berta | 2:29.5 | 29.3 s | 20.0 s |
| la Gipippa, lever in | 2:25.9 | 28.0 s | 19.9 s |
| la Gipippa, lever out | 2:26.7 | 28.2 s | 19.9 s |
| la Lepre | 2:27.1 | 28.0 s | 19.9 s |
| la Scatoletta | 2:29.0 | 28.7 s | 19.9 s |
| la Zeppa | 2:25.8 | 27.8 s | 19.9 s |
| la Codamozza | 2:27.7 | 28.3 s | 19.9 s |
| il Soffione | 2:25.7 | 27.8 s | 19.8 s |
| la Visiera | 2:25.2 | 27.7 s | 19.8 s |
| la Tozza | 2:26.1 | 27.6 s | 19.9 s |
| la Briciola | 2:27.6 | 28.6 s | 19.9 s |
| la Cassapanca | 2:26.6 | 27.5 s | 20.0 s |
| la Grintosa | 2:25.6 | 26.9 s | 19.9 s |

(The Trial's and the carousel's times run from where the Trial leaves the lap to where it
is back on it.)

## The Test Yard

Through the gate at the east end of the lot's south wall (follow **TEST YARD** painted on
the lot) lies the Test Yard (`--at yard`): an asphalt driving-school course with ten
challenges on one line, marked with paint, numbers and cones. `--at yard` starts in the start box,
`--at yard-CHALLENGE` (`slalom`, `wet-pad`, `drift-gate`, `gates`, `stop-box`, `turn`,
`eight`, `hill-start`, `park`) just before a challenge.

1. **Start box**: stop in it; the clock starts when you leave it.
2. **Slalom**: four cones 15 m apart on a line a little west of the start box; pass the
   first on its right, the next on its left, and so on.
3. **Wet pad lap**: a 36 m square of wet asphalt with a ring of cones 14 m in radius on
   it. In through the gap at the north, one lap inside the ring, out through the gap at
   the west. The wet asphalt has 0.71 of the dry grip (published adhesion figures for wet
   and dry asphalt; on the game's own runs la Scheggia brakes at 1.23 g on the dry
   asphalt and 0.87 g on the pad, la Piera 0.83 and 0.58 g).
4. **Drift exit**: out of the ring through a two-cone gate 4 m wide set at 45°.
5. **Offset gates**: three cone gates 3 m wide, 15 m apart, set 2.5 m off the line to
   alternate sides.
6. **Stop box**: 5 m long and 4 m wide; stop with the nose inside it.
7. **Full turn**: once round a single cone, within 12 m of it.
8. **Figure of eight**: round two cones 16 m apart, one way round one and the other way
   round the other.
9. **Hill start**: a 12 % ramp 7 m wide; stop on the ramp with the nose at most 1.5 m
   short of the line half way up, then go on over the top.
10. **Reverse park**, the finish: back into the gap between the two parked cars (a bay
    3 m wide) and stand still, nose out.

Faint tyre marks on the asphalt show one way to drive it: a pair of wheel lines from the
start box through every challenge in order, darker where you brake for the stop box and
the hill start's line (where they end, the longest car's nose is just short of the
line), and lighter dashes for the reverse into the parking gap. They are
only a hint, below the paint: the run is judged by the cones, lines and boxes alone.

Beside the start box, on its right as you drive in, an old board shows a plan of the
yard: the wet pad, the ramp, the bays, the cones, the challenges' numbers as painted on
the ground, the same way round as a dashed red line with small arrows where the way could
be read two ways (round the wet pad, the full turn and the eight; past the parking gap,
then a hollow arrow backing into it), and a red dot where you stand. It
is drawn only: the car passes through it.

## Timed runs

On the Scrub Loop, in the Test Yard and on the coast road (see
[the coast road](#the-coast-road-lampare-to-cefalù)) a readout at the top of the screen
shows the clock, the penalties so far (on the coast road, only resets) and the next station,
challenge or split. Nothing is timed until you start a run: each place has a start box
(on the coast road, on the forecourt of the restaurant on the beach at Lampare), and the run begins
from there, under your name.

**Starting.** Find the chequered flag by the place's start box (below; the gold arrow at
the screen's edge points the way), drive in and stop:
the box is 6 m by 6 m, and "stopped" means slower than 0.2 m/s (0.7 km/h). The readout
then says how to start, with the keys as bound: **Y** on the keyboard, **d-pad down** on a
gamepad or a wheel, a wheel's **Start run** button (bind it in the Controller tab; unbound until you
do), or **Start the run** in the touch menu, which lists it only while a start is
possible. Pressed anywhere else, while rolling, or while paused, it does nothing; pressed
again once the run is armed in the box, it only asks for the name again.

The press opens **Who's driving?**, filled in with the last name you used, so a single
Enter (A on a gamepad) is enough to start under it. The game is paused while it is open,
and it takes every key: Esc does not quit and letters are not shortcuts.

- **Keyboard**: type; Backspace deletes; Enter confirms.
- **Gamepad**: a letter picker, as on an arcade machine. The d-pad up and down change the
  letter under the cursor (a space, A to Z, 0 to 9, a dash and a full stop), left and right
  move along the name; A confirms.
- **Wheel**: the same picker: the d-pad as a gamepad's; or the shift paddles change the letter and steering past half lock
  either way moves the cursor. The **Start run** button confirms (confirming the name
  unchanged keeps it).
- **Touch and the web build**: an on-screen keyboard, or the device's own.
- A name is at most 12 characters, on one line. Esc or B leaves the last name as it was
  (a dash when there is none) and starts the run under it.

The name belongs to the run and to any best it sets. The last one is kept in `driver.json`
(see [Where your files live](#where-your-files-live)).

Then the Test Yard's cones rise out of the ground and fade in over a second (see below;
the Scrub Loop has no cones, and its run is armed after the same second), and the run is
armed: the readout says **NAME: go when ready** in the Test Yard and **NAME:
cross the line to start** on the Scrub Loop, with your name (a dash when there is none).

- **The Test Yard** runs from the start box: the clock starts as you leave it, and stops
  when you stand still for a second backed into the parking gap.
- **The Scrub Loop** runs from the line: the start box lies on the home straight, level
  with the gate and 12 m before the line, and the clock starts as you cross the line, so
  the first lap is a flying lap. It stops as you cross it again, after the ten stations in
  order (the knoll's line also lies across the Trial, so a lap by the Trial counts), and
  the next lap starts there; laps follow one another under your name until you
  leave the loop or restart. A car that cannot get round has the furthest station it
  reached as its result, kept with the best times.
- Driving over the loop's line without a start times nothing. Leaving the box without
  pressing start, or leaving it in that second while the cones are coming out, cancels
  the start: stop in the box and press it again.

**Restart**: Cmd-Y (Ctrl-Y on Windows and Linux; in the browser Enter as well), a
gamepad's or a wheel's **d-pad up**, or a wheel's **Restart run** button puts the car back in the
place's start box, stands the cones up at once and clears the clock. Your name is kept,
and a run that had been started under it stands armed again in the box (no new prompt;
the clock starts as it did before); one nobody had started stays unstarted. (Y alone was
the restart before it became the start; a `controls.json` that holds only that old
default gets the new one.) Back to the start or a new car end a run, and start the next
one afresh; R on the loop or in the yard does not (below).

**The scene stays during a run.** From the start pressed until the run is over and its
finish or lap card is gone (on the coast road, the finish's line on the readout), G, the
touch menu's scene rows and a **Go** to a challenge on another scene do nothing but say
so. Go back to the start first (Cmd-R / Ctrl-R, or **Back to the start** in the touch
menu): it ends the run and clears its result. A restart does not, as the run stands armed
again.

**The clock is the total.** What the clock shows, during the run and after it, is the
driving time plus the penalties so far, and so are the best times. A line under it counts
the penalties by kind (`cones 2 · gates 1`).

- **Penalties**: 2 s for each cone knocked over; 10 s for each gate, station line or
  check missed (passing it by: crossing a later one first; a station's line passed wide),
  and for driving over the hill start's line without stopping; 3 s for running the nose
  over the stop box's far line, or for stopping with it a little over the hill start's
  line (up to 1.5 m); 5 s for each reset (R) while the clock runs. These are the game's
  own choices. Each one shows a short pop-up at the top of the screen as it is charged,
  floating up and fading in a second and a half: **CONE +2 s**, **GATE MISSED +10 s**
  (a station's line too), **OVER THE LINE +3 s** or **RESET +5 s**, and goes onto the
  clock at once.
- **No time**: drive round a station or challenge and the lap or run doesn't count. On
  the Scrub Loop that is passing a station more than 4.5 m off the track (3.5 m beyond
  the end of its line); in the Test Yard, never crossing a challenge's way in before
  going on to a later one. The lap or run shows **NO TIME**, is never kept as a best, and
  the furthest station counts only up to the first one left out.
- **Run wide and it costs 10 s**: anything missed at a station or challenge the car came
  to (a station's line passed wide, within those 4.5 m; a gate passed wide; the stop
  box overshot; the hill start's line run over) is a 10 s penalty, and the time stands.
- **Times** are taken where the car crosses a line, leaves the start box or comes to
  rest, not at the frame that sees it.

**The Test Yard's finish card.** When the run ends the card counts up line by line over
the middle of the screen: the **driving time**, a row for each kind of penalty with its
count and seconds (`3 gates missed +30 s`), a rule and the **total**. A run with no
penalty carries a **CLEAN RUN** badge. Below it the verdict:

- **NEW YARD RECORD!** if it beats the best of every car (with the old record, who held
  it and the gain);
- **NEW BEST!** if it beats this car's best only (the old best, its holder and the gain,
  and the record under it);
- **FIRST TIME SET** for the first finish with this car;
- otherwise how far off this car's best it was, and the record.

A run with a station or challenge missed whole says **NO TIME** and the number of them
instead of a verdict. The card goes when you drive off (faster than walking pace), go
back to the start, change car, or after 20 s, and stays put while the game is paused. Verdicts compare what the clock shows,
to the tenth: a run that only ties the best is not a new best.

**The Scrub Loop's laps.** While driving, the readout shows the lap number, the lap's
clock and a live gap to the best lap of this visit at the same point of the lap, read at
each station (`−0.6 s`, green when ahead, orange when behind). Nothing sits in
the middle of the screen. After each lap a small **lap card** stays at the top, left of
the readout, for about 4 s while the next lap runs (on a screen too narrow for it, under
the readout): the lap's total, its driving time and penalties, and **BEST
LAP** (of this visit), **NEW BEST** (this car's) or **NEW LOOP RECORD**, with the gain. A
list on the right shows the last 8 laps of this visit, their totals, the best starred (when
this visit's best lap is older than the last 8, it heads the list in place of the oldest of
them, so the best is always in it). When you stand still for 3 s with laps
done, or leave the loop or restart, a **summary** shows once: the laps, the best lap, the
average, the penalties by kind and seconds, this car's best and the record. It comes
again only after new laps.

**Finding the start.** Beside each place's start box stands a gold START board, and by
it a chequered flag on a 9 m pole that shows over the lot's walls and the parked cars;
the minimap shows a gold dot at the box. Stop in the box and the flag flaps harder. Board
and flag go away once the run is armed and come back after it. On the coast road the
board is part of the course: it rises when the run is started and goes when the run is
left.

While no run is under way, a small **gold arrow** at the edge of the screen points to a
start you cannot see (behind you, off to a side, beyond the screen), with its name and
how far it is (**SCRUB LOOP 70 m**). It shows only near a start: it points to the
nearest two starts within 100 m (on the coast road only in the last stretch before the
box), fading in from 100 to 80 m. A start in view has no arrow (its flag is there to
see), and nothing points to a start once you are at it. The arrows are drawn on the
touch layer and in the browser too.

**Start and finish lines** are painted chequered: in the Test Yard the start box's far
edge, and the mouth of the parking gap between the two parked cars; on the Scrub Loop the
one line between the posts.

**The cones come with the run.** The Test Yard's cones are not there until a run is
started (the Scrub Loop has none): then they rise out of the ground and fade in over a second,
and only then is the run armed. After the finish, knocked cones lie where they fell for as
long as you stay in the place; drive out of it, or start again, and they go and are put
back. The restart puts them back at once. The lot's training cones are always there. A
cone knocked over anywhere stays where it lands, in its own place: it is not carried back
to the lot's wall.

- **Reset (R)**: on the Scrub Loop and in the Test Yard, R puts the car down, stopped and
  facing the way round, at the safe spot nearest where the car is now (on the Scrub
  Loop, on the way it last drove), and never past a line it has not crossed. In detail:
  the spot is on the centre line of the lap or of the Trial (in the Test Yard on the way through the
  challenges' start points), and at least 3 m from the cones, the posts, the parked cars
  and, on the Scrub Loop, the trees, rocks, rail and hut. The ground under the whole car must be firm: on the Scrub Loop the track, the
  bowl's sand, the damp loam and the ruts count as firm, the Trial's bog and its climb's
  loam and the windrows do not. In the Test Yard it must be level; on the Scrub Loop it
  may lie on a steady grade along the way of at most 10 % (the steepest on which every
  car's handbrake holds it, facing up or down), level across, and not in a hollow where
  water would stand (the ford, a whoop's trough). On the Scrub Loop it is the first such
  spot back along the way and never more than a metre ahead of the car: from the middle
  of the Trial's bog R puts the car back before the bog, not on the far bank. If there
  is no such spot behind the car on its way, R rights the car where it stands. On the lap the spot is at most
  13 m back; on the Trial up to about 33 m (from the steep way down, back to the knoll's
  top). It keeps the car on the way it is
  on: from the Trial to the Trial, from the lap to the lap, and from the land beyond a
  windrow back onto the way it left (about 35 m from where it stands at most). It never puts
  the car past a station or challenge line it has not crossed, so pressing it again and
  again never carries it past one. With the clock running each reset costs 5 s, counted
  in the penalties (its pop-up, **RESET +5 s**, the clock and the count line show it:
  `resets 1`), and the run goes on; before the clock starts (in the box, or armed and on
  the way to the line) a reset costs nothing. R works while paused too, as everywhere:
  the car is put down and the 5 s counted, the clock still held. After the car was moved some other
  way (back to the start, a new car or scene) the way it drove before is forgotten: R
  from the land then goes to the nearest way. Replay and rewind are unchanged. Elsewhere
  R puts the car back on its wheels: where it is on the lot and in the training area, on a
  road scene at the nearest point of a road, in the right-hand lane the way it was facing.
- **Cones** stand up again when a run or a lap starts (those within 5 m of the car's centre
  stay as they lie, so none is stood up under or against the car); a cone already down then is not counted.
- Off the edge of the place, into the lot or onto the other place's ground, a run under
  way goes on for 10 s (run wide and come back); after that it ends. A run not yet under
  way gives way at once to the place the car is in. Pausing holds the clock; a replay
  does not change the run.
- **Best times** are kept per place and per car (the total, with its driving time and
  penalties), with the driver's name and the date of the finish, and the furthest station
  on the loop, in `best_times.json` (see [Where your files live](#where-your-files-live)).
  The readout and the cards show two lines: `car best  1:47.3 · Anna · la Piera · 17 Dec`
  and `record    1:39.0 · Anna · il Camoscio · 12 Dec`, the record being the best of
  all cars' bests in that place. A file from an earlier version loads; its bests show a
  dash for the name and the date until they are beaten.
  A run in a car model on trial (`7m --models`) shows its time and is not kept, nor is its
  ghost: the card says `NOT SAVED: MODEL ON TRIAL`.
- **The ghost.** The best run is recorded, and drives along on your next one: the same car,
  see-through, from the moment your clock starts, on every lap again. It is a picture only:
  no contact, no sound, no shadow, and it fades out where it comes within 6 m of your car.
  It runs by driving time, so penalties do not hold it up; a reset shows as a jump. The
  **Ghost** row in the records pane's header, beside the driver, chooses **this car's best** (as it comes),
  **the best of any car** in that place, or **none**; the choice is kept. A run is kept as
  the ghost when it is the first or faster than the one before (on the coast road: for the
  same set-up, as its records are); times set before this version have none until the next
  run. A course that has changed starts without a ghost. Rewinding shows it for the lap or
  run under way, not for one already finished.

### The coast road: Lampare to Cefalù

On the coast road, in the world scene (`--scene world --at lampare`, or **Go** in the records), there is a timed run from the restaurant on
the Lampare, the fishing beach below the castle at Castel di Tusa, through the village
to the SS113, west along it to Cefalù and through the town to Via Vittorio
Emanuele by the shore: 24.5 km with ten splits on the way.

- **Start**: as on the Scrub Loop. The start box is a square of white lines, 6 m by 6 m,
  on the asphalt forecourt in front of the restaurant by the sea, its far side about 12 m
  before the start line, which crosses Via Cesare Battisti's one-way loop where it leaves
  the forecourt between two houses, with the chequered flag beside it
  and a gold dot on the minimap (within 100 m, the gold arrow at the screen's edge points
  to it). The scene starts there, and `--at lampare` or the restart key anywhere on the
  road (Cmd-Y, Ctrl-Y on Windows and Linux, a gamepad's or a wheel's d-pad up) puts the car in the
  box's middle, facing the line.
  Stop in the box and press the start (**Y**, **d-pad down**, a wheel's **Start run**,
  or **Start the run** in the touch menu): **Who's driving?** asks for the name, and the
  run is armed.
- **The course appears when you start**: before the start only the box and the flag
  stand on the road. When you press the start, the START board rises beside the box and
  the rest of the course builds up from the box outward over the next second (the gates,
  the bands across the road and the route hints' cones, each springing up out of the
  road); the run is armed once it is all up. When the run is left (back to the start
  box with no run, a teleport, a new car, a new scene), the course goes again from the
  finish back. The clock starts as you cross the start line, and stops at the finish
  line in Cefalù. Driving over the line without a start times nothing, and an armed run
  driven more than 200 m from the box without crossing the line is no longer armed
  (start again in the box). Before a start the readout shows only within 40 m of the
  box: how to start, and the course (its length, its splits, the start line). The run is
  kept under the name you give, the game's one driver's name (also set in the Records
  tab, below). The restart key puts the car back in the box with the run armed again
  under the same name.
- **Out of Castel di Tusa**: from the line the run follows the loop the way it runs, up Via Cesare
  Battisti to the junction under the railway, then Via Stazione to the SS113, which is Via
  Nazionale in the village: 459 m, at
  most 11 % steep, then west along the coast road. There are no splits on
  this stretch; the readout counts the distance from the start line along it.
- **Into Cefalù**: the finish line crosses Via Vittorio Emanuele, the narrow one-way
  street along the shore in the old town, between the houses, 45 m north of its corner
  with Piazza Garibaldi. Two ways lead there from the SS113, and the line counts
  whichever way you cross it:
  - **the main road** (the course's own, 925 m): off the SS113 at km 23.51 into Via
    Gibilmanna, down Viale Mazzini, round Piazza A. Diaz and Piazza Garibaldi and north
    up Via Vittorio Emanuele to the line. The course's length and the readout's distances
    are measured this way.
  - **Via Giovanni Meli** (2.34 km, 1.1 km earlier off the SS113, at km 22.40): down Via
    Giovanni Meli where the main road bends, Via Prof. Domenico Portera, Via Giudecca,
    Via Candeloro, Via Veterani and Via Vittorio Emanuele from the north, the last 17 m
    against the street's one-way, to the line. Where it leaves the SS113 the cones leave a
    gap of 3.3 m. On this way the readout's distance to the
    finish is this way's.
- **In the towns any street will do**: in Castel di Tusa, from the start to where its
  houses along the coast road end (1.4 km from the start), and in Cefalù, from the fork
  at Via Giovanni Meli to the finish, you may take any of the town's streets: the run is
  not called off the route anywhere within 400 m of the course there, and no split stands
  in either town. Cones close the side streets there too, but they only show the way.
- **On the road**: the start line and the finish line are chequered bands painted across
  the carriageway under a gate over the road (two slim grey posts on the pavements, or
  just past the verges where there is none, or against a house at the road's edge, and
  a banner 5 m over the road: green at the
  start, chequered at the finish); each split is a
  yellow band across the carriageway (across both, where the road is divided). The gates are drawn only: a car does not hit them.
  Under 1.5 km from the finish the readout calls it with its distance (`FINISH 900 m`).
- **Route hints**: during a run, rows of cones close the side roads that meet the run, on
  the coast road, in the towns and along both ways into Cefalù: 898 cones, in straight rows from edge to
  edge, no more than about 1.8 m apart, so the way on is the
  one left open. They are real cones, knocked over like the lot's, and with no penalty:
  a hint, not a rule. They come out when the run is started in the box, stand up
  afresh at the start line, and are taken in at the finish and when the run is left.
  Each stands where the course's file has it.
- **Splits**: at each one the readout shows its time and, when this car has a record on
  this course, the difference to that record's time at the same split (minus: ahead);
  the difference then stays beside the clock until the next split, green when ahead,
  orange when behind. Between splits it shows the next one and how far it is. Under the
  readout's lines, as in the yard and on the loop, `car best` (this car and set-up) and
  `record` (the course's best of every car) with the driver, the car and the day. The
  finish shows as a line of the readout for 12 s: its time (with the resets' seconds,
  and `resets 2 +20 s` when there were any) and **RECORD**, **PERSONAL
  BEST**, **FIRST RECORD**, the difference to this set-up's record, or **NOT A RECORD**
  and why; there is no finish card on the coast road (a try of [a race of your own](#races-of-your-own) has one).

  | km | split | where the name comes from |
  | --- | --- | --- |
  | 0.00 | start: Lampare | the forecourt of the restaurant on the beach "Lampare" |
  | 0.46 | (the SS113) | where Via Stazione meets the coast road; no split |
  | 2.46 | Camping Lo Scoglio | the scene's campsite |
  | 3.91 | Galleria Tonnara | the scene's tunnel of that name on the motorway's slip road above the road |
  | 5.62 | Milianni | the scene's hamlet |
  | 8.15 | Ponte Pollina | the scene's bridge over the Pollina |
  | 10.92 | Spiaggia Rais Gerbi | the beach of that name on the map |
  | 13.52 | Passaggio a livello Santa Maria | the scene's level crossing by the beach "Spiaggia di Santa Maria" |
  | 15.61 | Bivio Castelbuono | where the "Strada statale di Castelbuono" meets the road (a level crossing beside it) |
  | 17.84 | Passaggio a livello Sant'Ambrogio | the scene's level crossing below Sant'Ambrogio |
  | 19.94 | Fiume Carbone | where "Via Fiume Carbone" meets the road |
  | 22.01 | Contrada San Cosimo | the scene's hamlet |
  | 22.40 | (Via Giovanni Meli) | the fork: the second way into Cefalù leaves the road; no split from here on |
  | 23.51 | (Via Gibilmanna) | the main road leaves the SS113 into Cefalù |
  | 24.46 | finish: Cefalù | Via Vittorio Emanuele in Cefalù's old town, by the shore |

  The splits are about 2 km apart (1.45 to 2.77 km; 2.42 km from the last to the
  finish). Other named places were left out
  where they crowd these: Torre Selichente (0.8 km from the tonnara and 1 km from
  Milianni), Finale and the beaches of Costa Turchina, Torre Conca, Ai Pini, Santa Maria
  (its level crossing is the split) and Rocca Palumma. The level crossings carry no name
  in the map: each is called after the named place beside it. The holiday village in the
  map lies west of Cefalù, past the finish, so it is not a split.
- **The course is a file**: the start, the splits, the finish, the gates and the cones
  are read from `coast.json`, every point a place on the earth; the way between them the game finds on the
  roads of the scene, by the streets the file names. See [Races of your own](#races-of-your-own). Each course has a **version**,
  and the records pane shows which version each record belongs to. Scene pack 6
  opened a new list of best times (its course stands a little differently), with no best
  to beat yet; every time set before stays in the records pane under the older course's
  notes. The course through Via Stazione with its rows of cones is a new one again: times set on the course before it
  stay in the pane under that one. A copy whose course you have edited is a new course, with its
  own list. Nothing is deleted.
- **Fair runs**: back to the start, a teleport, a new car or a new scene ends the run.
  For the first three the readout says so and why for 30 s (`RUN ENDED: car moved`, with
  `Cmd-Y / D-pad up: back to the start box`); a new scene has no race readout, and the log says
  why. R does not: with the clock going it puts the car back on the course where it was
  last on it (where it left the road, or the route in a town), in the right-hand lane
  heading along the run (on a divided road on the carriageway that goes the run's way, also when you strayed onto
  the other), stopped, and adds **10 s** for each press, paused or not (a
  `RESET +10 s` pop-up, and `resets 1` beside the clock, which shows the total). Nor does a wrong turn: off
  the route by more than 60 m outside the towns the readout says `OFF THE ROUTE` until
  you are back (or R puts you back for 10 s), and the clock goes on. A run that finishes is a record
  only with every split crossed (going round one is no time), without autodrive, with the
  car's setup unchanged all the way from the start line to the finish (changed and put
  back counts as changed), and with the clock not slowed:
  below 20 frames a second the game's time runs slower than real time, and a run that
  took more than 2 % or 3 s longer in real time than on the clock is shown but not kept.
  Pausing holds the clock; a replay does not change the run.
- **Records** are kept by driver and by car: for each course version, driver and car
  set-up, the best run with its split times (each with the resets' seconds so far) and
  its resets (counted in its time), the day, the game's version, the course
  version and the scene it was driven on. The set-up is what is fitted (engine, tyre
  set, who changes gear on la Piera), whether the input aid was on at any time of the
  run, and the road when it is not as the scene has it (`--road-roughness` other than 1,
  or wet).
  Runs of different set-ups are listed apart, never compared. A total compares only with
  totals on the same course version, and a split with that record's split of the same name.
- **The records pane** (the drawer's Records entry) has the driver's name at its top (Player until you
  type another; Enter or a click elsewhere keeps it; `--driver NAME` for one run). It is
  the one name of the game: the name last given to **Who's driving?** shows here, and a name typed here is the one the next prompt offers (Player,
  the name until you give one, is offered as no name; a name longer than the prompt's 12
  characters is offered cut, and kept whole if you confirm it unchanged). With the coast
  road chosen it shows its hall of fame per car and per driver on the course as it is now,
  the chosen line's splits, and the records of older course versions under their notes. They are kept in
  `road_records.json` (see [Where your files live](#where-your-files-live); the web build
  keeps them in the browser's storage, as its settings). A file that cannot be read is
  kept beside it as `road_records.damaged-1.json` (then `-2`, ...) and the records start
  empty, so nothing in it is overwritten.

### The short race: Castel di Tusa to Milianni

6.7 km, for when the whole of the coast road is too long: from the bridge east of Castel di Tusa along the SS113, through
the village and west to the houses of Milianni, with splits at Camping Lo Scoglio (3.65 km) and Galleria Tonnara
(5.01 km). Its start box is on the road itself: **Go** in the records, `--at tusa-milianni`, or its ring on the
globe. Everything else is as on the long race: the start, the resets, the cones (104), the records and the ghost, kept
apart from the long one's.

The two races share the road. The box you stop in decides which one you drive: the course that appears, the cones and
the readout are that race's, and the lines of the other count for nothing. A race under way stays the
one driven, also in the other's box: go back to the start (Cmd-R / Ctrl-R) to end it, then start the other.

### Races of your own

You make one in the game, on the [course map](#the-course-map), and drive it before you save it:

1. Open the course map (Cmd-F / Ctrl-F) and press N. A list of the race opens at the right.
2. Click the road where the race starts. The start box lies along the road, its line 6 m ahead of it. Drag as you click
   to point it yourself.
3. Click the splits, then press 3 and click the finish. The yellow line is the way the race goes: the shortest one along
   the streets, with its kilometres. A split pulls it onto the streets you want. Lines turn with the way; **turn** in the list,
   or a drag as you put one down, turns a line by hand, and it stays so.
4. Cones (4) are the hints at the side streets: a click puts one, a drag a row of them, 1.8 m apart.
5. Press T to **try it**. The map closes and the car stands in the start box: press the start and
   drive. It is a run like any other, with its gates, splits and resets, but no record. The first time you finish it, the
   streets you drove are the race's; a later try leaves them: to take other streets, put a split on them.
6. A card at the finish says whether the try counts and what comes next, and stays while you stand there, until you drive off (20 s if you do not stop). Press Cmd-F (Ctrl-F), or stop and
   click a gamepad's left stick: the map opens on your race. If the try does not count (a split missed, the race changed since it
   began), the card says why, and which key takes you back to the start box or to the race.
7. Give the race a name at the top of the list, and Cmd-S (Ctrl-S) **saves** it. It is at once in the drawer's Records with **Go**, on the globe and on the road.
8. T now puts you in the start box of the race itself, and its times count.

The list says all along where you are (MAKE, TRY, SAVE, RACE) and what to do next, and the button for that is gold. Saving before a finished
try is not possible; the answer is under the buttons. A race being tried is in the records until you
next close the map without T (with no run under way), or go to another race.

| In the race editor | Keys and mouse |
| --- | --- |
| start, split, finish, cones | 1, 2, 3, 4, then click the road |
| move a thing | drag it |
| go to a line | click it in the list |
| turn a line | drag as you put it down; or choose it in the list, then **turn**: the other way round |
| name the line chosen, take it (or a cone) away | Enter, Delete or Backspace |
| undo | Cmd-Z (Ctrl-Z) |
| try, save | T, Cmd-S (Ctrl-S) |
| leave | N or Esc |

The camera flies as on the map; clicks leave no notes while the editor is open. What you are making is kept when you leave the editor or the game, and is there the next time; each region of the world has its own. **New race**
begins another; Cmd-Z brings the one before back, until the game closes or you open the editor in another region.

**RACES HERE** at the foot of the list has the races of this region with their kilometres, yours first, then the game's. A click
opens one, yours to be changed (**Open**), the game's as a copy (**Open a copy**), and flies the camera to its start; the car stays where it is.
The one in hand is marked, and says "not saved" while it is new or changed. If the race you leave this way is not saved, the list says so, and
Cmd-Z brings it back. To drop what you changed in a saved race, open another one and then it again. N pressed in a race's start box opens that race at once, when nothing unsaved is in hand.

Move a line, the box or a cone of a saved race and it is another version of the race: you try it to its finish again before you save, and
its best times start afresh; the older times stay in the records under the version before. New names need no try. One of the game's races opens
as a copy with a name and times of its own: the editor never changes the game's. A race's file that you edited by hand since it was opened
in the editor is kept beside the new one, as `<id>.old`.

If a try's card says "the race does not go all the way you went", part of the way you took is on streets the race uses elsewhere as well:
put a split on that part.

The editor makes races from one place to another. Laps, areas, stops, several ways to one finish, and races on the parking
lot are not in it; it needs a keyboard and a mouse, and a browser does not have it.

A race is one file. Put a file with a race into the `challenges` folder (see
[Where your files live](#where-your-files-live)) and it is there at the next start of the game (one saved in the editor at once): in the records with
**Go**, on the globe, with its start box, gates, splits, cones, best times and course map. A file with the name of one of
the game's races is driven in its place; take it away and the game's own is back. The file has the
points of the start, the splits and the finish with the way they are crossed, the cones, and the numbers of the streets
the race takes; the game finds the way along them. How to write one is in the
[developer notes](developing.md#the-races-files). A file the game cannot use (a field missing, a line off its street) is
named in the log with the line and the field, and that race is not offered. A race needs its whole road in the scene:
where it is not, its Go is grey.

## Where you start

The game starts at the scene's own start: the west end of the parking lot, or the
world scene's first place. `--at` picks another place for one run: a position
(`--at -60,12,90`: x and z in metres, as the notes' `.txt` files give the car's position,
and a heading in degrees; a place noted in the road scenes of an older game has other metres
and is not found again by them), and in the world a
town's name (`--at Finale`, `--at castel-di-tusa`, or just the start of the name, `--at
castel`). In the parking lot the names are the places outside it: `offroad` and the
training area's pieces (`ramp-20`, ...), `circuit` and the Scrub Loop's stations
(`circuit-hilltop`, ...), `yard` and the Test Yard's challenges (`yard-park`, ...). On the
coast road `lampare` is the long race's start box and `tusa-milianni` the short one's. `7m
--help` lists the names each scene knows (not those of bricks read from an address).

The Busa, the land round the head of Lake Garda, is in the world scene too, still in the
making (`--scene world --at arco`; on Windows, "Play - Busa, Riva to Arco";
[real-roads.md](real-roads.md#the-busa-in-the-making) describes it). It has no timed run; the
centres of Riva and Arco are drivable, every lane of Arco's old town included (a few too
tight to get through yet). Where the scene bricks carry them, the shore roads go on south along both sides of the
lake to the province's border and a little past it, and the valley road goes on north by `--at Dro` and
`--at Pietramurata` to `--at Sarche` and Lago di Toblino. East of it lie the villages of the Cavedine valley (`--at Cavedine`,
`--at Lasino`) and Monte Bondone: its mountain road climbs from the edge of Trento (`--at Sardagna`) over the top and down to the valley. (High on the mountain the game does not draw houses and trees yet.) Where the scene bricks carry its model, Arco's castle stands on its rock
with its towers and walls, which are solid, and shows from 5 km away. Its vineyards stand in rows of
pergola, two-armed on the valley floor and one-armed on the slopes; a car drives
through them, as it does through every tree along the real roads.

Where the scene bricks carry them, the hill villages of Tusa and Pettineo behind the coast road are places too
(`--at Tusa`, `--at Pettineo`). No lidar was flown there: the ground is made from a surveyed map, less exact than
on the coast, and the hillsides are bare but for the rows of the orchards.

That place is the start for the rest of the run. Back to the start (Cmd-R) puts the
car there, wherever you had driven to. Changing cars (O, the drawer's **Car** row or the
touch menu's) leaves the new car where the old one stood, and R puts the car back on its
wheels where it is (on the Scrub Loop and in the Test Yard at a safe spot close by: see
[Timed runs](#timed-runs)). The start
belongs to the scene it was given for: on another scene (G) the car starts at that
scene's own start, and coming back brings the chosen start back. A name, a value or an option 7m does not know stops it
at once with a message saying what it takes, rather than starting somewhere else.

**The world scene (beta).** The game starts in the parking lot. The other scene is the
world: the real roads, in baked bricks. With bricks on this computer G and the touch menu
go to it, and `--scene world` starts there; the globe (Cmd-G, or Ctrl-G on Windows and
Linux: below) opens it at any place. Bricks on this computer are the folder or zip named
with `--baked-url`, or a baked world in `assets/world` (its `v12/`).

**The game contacts no other computer until you choose the online bricks**: with the switch
on the globe (**this machine | online**, below), or by starting it with an address
(`--baked-url https://...`). Every start is on this machine again. Without bricks here and
with nothing chosen, the parking lot is the one scene, and the globe says that there are no
bricks on this machine.

The game reads what is
round the car as it drives and builds nothing itself, so it should run on older computers.
Every area baked so far is in it (the Busa, the coast road with Cefalù); `--scene
world` starts in the first of them its index names (in
Sicily), and a jump from the globe opens the area of the place you chose. Online bricks are downloaded as you drive and kept on this computer (in
`scenes/world` of the data folder, 4 GB at most for each version of the bricks); `--baked-url` names another place to take
them from, an address, a folder or a zip of scene bricks (the environment variable `M7_WORLD` does the same, and
the option wins). If the car reaches ground not read yet, the game stands still until it
is there, and after a second a line on the screen says it is reading the ground. A brick
that cannot be had (no network, say) is asked for again after 2, 5, 10 and 30 seconds,
then every 30 seconds, and the line says so and when the next try is; the game goes on by
itself once it is read. In the world scene G goes from place to place: to the next town, village or challenge start whose ground is baked (a challenge's only
where its run is in the world),
always in the same order, each beside the last on the map where it can be, and its name
shows for three seconds. With several scenes in one folder or zip (the coast road and
the Busa, say) G goes through the places of them all, and `--at` takes their names. Going from one of the scenes to another, the game stands still for a moment (a few seconds on a slow machine): the screen names the place and says it is loading the ground. The place becomes the car's start (back to the start, Cmd-R / Ctrl-R, comes
back to it). The first G goes on from the place nearest the car, a later one from the place G
brought you to, wherever you have driven since. To leave the world scene, choose another
in the touch menu or start the game again. Hamlets are
not on G's way; the globe and `--at` reach them. A challenge's start box and flag stand
only where its run is: the lot's on its deck, the coast run's at Lampare where the bricks
hold the coast road, the short race's at the bridge east of Castel di Tusa. The [coast run](#the-coast-road-lampare-to-cefalù) is the one of its own
scene, with the same start box, splits, finish, best times and ghosts; its marks and the
hint cones come with the ground they stand on. **Go** on it in the records pane, `--at
lampare`, the restart key and R reach ground that is not loaded yet: the car waits for it,
and the game with it, the clock of a run under way too; the reset key does nothing until the
car is there (after a minute and a half without the ground it takes the car back). `--at` also takes the names of the challenges whose run is in the
world, and a name whose own ground is not baked is not known.
The parking lot, with the training area, the Scrub Loop and the Test Yard, also stands in
the world scene, on a deck 90 m above the open sea of the northern Adriatic, when the
bricks say where it stands (see [real-roads.md](real-roads.md#the-lot-at-sea)); bricks that do
not have no `lot`, and `--at lot` says so.
G stops there as `lot`, `--at` takes the lot's own start names (`gravel`, `circuit`,
`yard-slalom`, ...), and **Go** on the Scrub Loop or the Test Yard in the records pane puts
the car in its start box on the deck, from anywhere in the world scene. Between the places
the deck is bare concrete, with no grass or trees (nothing there was ever solid). It
drives, sounds and hits as the lot scene does, and its timed runs are the lot's: the
Scrub Loop and the Test Yard start from their boxes as on the lot (their flags, START
boards and the minimap's dots stand there), R puts the car on the same safe spots, the
best times are the same records, and a ghost of the lot drives on the deck and back. The
deck has no rail at its edge: a car that leaves it falls to the seabed, and back to the
start (Cmd-R / Ctrl-R; Backspace in the browser) brings it back to its start, the place
G or `--at` brought it to. R there only puts it on its wheels on the seabed.
With `--at` the game
waits for the ground there, then puts the car on the road at that place, or for `X,Z` on
the nearest road within 1.5 km, as a jump from the globe does (`,free`: on the spot). For a town or
a village, with G or by its name, that is the nearest road that leads through and has traffic both ways,
not a street of its old town (`X,Z,through` asks for the same). On a one-way road the car faces the way
its traffic goes. If a brick in those 1.5 km cannot be had for 90 seconds, the car goes onto the
nearest road among those read, or onto the ground at the place. A place with no ground
(out at sea, beyond the bricks) is refused: at the start the game says so and stops, and
later the car stays where it is and the screen says why. A folder or an address
of another version of the bricks (`.../v9`) is refused at the start with the version this
build reads (`v12`).

### The globe

The globe for choosing where to drive: Cmd-G (Ctrl-G on Windows and Linux) or **Globe** in
the touch menu opens it over the game, which waits under it, and the same key closes it.
It opens above your car, marked with a blue dot, near enough to see the ground round it; on the
parking lot that is the open sea, where the lot's platform stands
(with no scene bricks nothing says where that is: it opens where you left it, without the dot). `7m --globe` starts with it
open over the whole earth. During a timed run it stays shut, as the scene stays, and
the screen says why. Drag (or the
arrow keys) turns the earth. The mouse wheel, or two fingers on a trackpad, goes closer or
farther about the pointer: the place under it stays under it. PgUp and PgDn do the same about
the middle of the picture, and so does the wheel with the pointer off the earth.
Home goes over an area's start (the next area at each press), and Esc closes it. From far up
the bricks are coloured squares, those on this machine and those online apart. Under some 400 km the squares go over into a map of
the country: mountains, lakes and main roads, lower down the streets, tracks, fields and houses. A line round the bricks, green for
this machine and orange for online, says where you can drive; click a
place inside it and press Enter, and the view dives onto the place and comes down behind the car on the nearest road. Every challenge on the earth
whose run is in the world has a gold ring at its start box, named beside it close in;
click inside the ring and press Enter, and the car lands in the box itself, facing the
way the run goes.

The ground of a place is read from the moment you choose it, from the side of the switch the
globe is on, while your car stays where it is; choosing another place drops the one before.
Enter starts the dive once that ground is ready. If it is not yet, the globe says so ("reading
the ground there...", or "fetching the ground there: 2 bricks left" online) and goes by itself
when it is; choosing another place or Esc calls it off. If the ground cannot be read, the globe
says why and stays open, your car where it was; Enter tries again. The help
card (H) lists these keys under GLOBE (BETA).

Cmd-C (Ctrl-C on Windows and Linux) copies the place you chose as latitude and longitude, for
instance `38.026285, 14.027063`, ready to paste into a map; with none chosen it copies your
car's place. A line at the bottom says for three seconds what was copied, and which of the two
it is. It needs a keyboard. (In a browser the copying is not tried yet: the line is shown
before the browser has answered, which may still refuse.)

The plate at the top left, **this machine | online**, says which bricks the globe shows;
a click on it or Space shows the other ones. **This machine** is the folder or zip the game was given, or a baked world put in `assets/world`; with neither it says "no bricks on this
machine". **Online** is the address the game was given, or the bricks this version of the game
reads from the network: nothing is asked of the network before you choose it. The globe
starts on this machine, or on the address the game was started with. The switch
changes the globe alone: the car stays on the ground it is on until you drive to a place,
and then stands on the ground of the side shown. If the online bricks cannot be read, the
globe says so, and Space goes back.

The plate under it, **light | dark**, changes the colours of the globe and its map with a click: dark, as it is at first, with the game's own
colours of the ground, or light, as a printed map. The choice is kept. It takes the mouse or
a finger: no key and no controller's button changes it. The map is drawn from the bricks as you come
over a place, so a cell can stay a square for a moment. Online the ground, the streets and the houses round the bricks are fetched from some 90 km down (about 3 MB
over Arco). The roads end where the bricks' map ends, and a wood the map does not have is not on it.

With a gamepad the left stick or the d-pad turns the earth, the right trigger goes closer and
the left one farther, about the crosshair in the middle of the picture; A drives to the place
under the crosshair (inside a challenge's ring: to its start box), and B closes the globe. The
crosshair is there while a controller is the last thing you used: the mouse or a finger
hides it; the keys work about it, and Enter drives to its place.

A steering wheel does the same: its d-pad turns the earth, the paddles go closer and farther, **Start run**
drives to the crosshair's place. A G29 also has cross for driving there and circle for closing.
Turning the wheel itself does nothing here. The Controller tab binds each of
these (the rows **Globe: west** to **Globe: close**) to any button, one that has a function while
driving too.

On a touch screen one finger drags the earth, two zoom about the middle between them, a tap chooses a place, and the
buttons at the bottom right are **Drive there** and **Close**. (No finger has tried this yet: it was
checked by its tests only.) A browser keeps Cmd-G for itself: there the globe opens from the touch menu, or with a key of your
own (the drawer's Keyboard tab), and says that it finds no bricks: the browser version does not
read them yet.

## Guard rails

A guard rail gives way when a car hits it, about a metre at most, and stays bent: you see
the dent where you hit, the beam pushed back from the road and its posts with it, running
out along the rail to both sides. Every car meets the rail where the last one left it, and
a second hit in the same place pushes it further. Rails stay bent for the whole drive,
through R, a reset, another car and the start of a run; they are straight again when you
change scene. A replay shows them as they were at its moment: straight before the hit.

## Parked cars

Cars are parked along the streets, on squares and here and there beside the open road; none on a motorway, on
a slip road, on a bridge or in a tunnel.

A parked car moves when you hit it, as a car of its weight with the handbrake on does: the braked
wheels slide, the others roll, and it turns if you catch it off its middle. It is heavier than
it looks from the driver's seat, from the 520 kg of la Piera to the 1130 of la Paciosa, so your own car
is slowed and dented as well. Pushed against a wall, a rail or another parked car it pushes back,
and a row of them passes the push on. Its corners are square: leave it room as you pass, for
catching a corner by a hand's width costs much of your speed, and a heavy car's stops you. It
mounts a kerb only when it is pushed hard, and it stands where it stops, on a slope too. It keeps
its shape (your own does as well), and it never tips over.

A car you have moved stays there for the drive, solid where it stands now, through R and another
car. It is back where it was parked when a timed run or a lap starts, when you go back to the
start (Cmd-R, Ctrl-R) or change scene, and when your car is put down in the place it was pushed to.
One whose own place is taken, by your car or by another one you moved, waits where it is.
A replay shows it as it was at its moment. The cones pass through a parked car as it slides.

## Stone streets

The old streets of Castel di Tusa and Cefalù, and some of their squares, are paved in
small granite setts laid in fans. The picture and the car share the same stones: every
sett you see is where the tyres meet it. To drive they are harder and busier than
asphalt:

- **Less grip.** About 85 % of dry asphalt's: the car brakes later into its stops and
  slides sooner in a bend. Rain on stone is not modelled.
- **A rougher ride.** The street's own waves are about three times as high as the main
  road's, and every stone and joint is there under the tyre (a few millimetres each).
  The wheel loads and the steering wheel's force flutter with them, more the faster you
  go; a car set low and stiff for the circuit is busier here than one on its road setup.
- **The sound.** A louder roar than asphalt's and a rumble whose pitch follows the
  speed, the stones passing under the tread: about 83 Hz at 30 km/h, 139 Hz at 50 km/h.

On `low` the setts are drawn from a smaller pattern without the sharpening at shallow
angles; the stones under the tyres are the same on every preset. The world scene's stone
streets, Arco's old lanes among them, are drawn, felt and heard the same way.

## Village lanes with no exit

Some of the village lanes end with no room to turn a car round: less than about 45 m² of
free paving (a bay 5 m by 9 m) near the end. There are 13 in and round
Cefalù, none in Castel di Tusa, and 54 in Riva's and Arco's towns. They can still be driven, and you reverse out of
them. A blue square
sign with a white upright and a red bar across its top stands at the mouth of each one,
on the right as you turn in. A lane whose end has room to turn has no sign. Some are
narrower than the wider cars: one narrows to 1.6 m of carriageway at a corner, and la
Paciosa is 1.70 m wide. (Via Pierre, entered only through a passage under a house, is not a
driven street.)

## The HUD

- Bottom left, as on the car's dash: the speedometer (0-240 km/h on la Scheggia, 0-160 on
  il Camoscio, 0-120 on la Piera, 0-240 on la Peperina, 0-200 on la
  Paciosa, 0-120 on the minibus, with the speed in
  figures at the bottom of the dial) and the rev counter (x1000 rpm, red from 7300 on la
  Scheggia, 5700 on il Camoscio and on la Paciosa, 4700 on la Piera, 6900 on
  la Peperina, 4300 on the minibus) with
  the gear in its centre. Beside them, the dash's column (not on the iPad), each item with
  its name under it and each doing with a mouse click what its key does: the green
  **AIDS** lamp, lit while the input aids are on (left out with a wheel, which has none);
  on il Camoscio and la Gipippa the amber **4X4** lamp, lit while the lever is in (**4X4 LOW** in the low range of a car that has one; it does not
  move while the game is paused, as the key); then toggle switches, a round base with a
  short lever: **HELP** (the lever up while the help card shows), **CAMERA** (the next
  camera; its lever flicks up and springs back) and, on la Piera, **ROOF** (up while
  the roof is open). Between the two dials stand the switches of the [lights](#lights):
  **LIGHTS** at the top (up while they are on) and the beam at the bottom, named **HIGH**
  with the lever up and **LOW** with it down. The green arrows in the dials' outer top
  corners flash with the turn signals, and a click on one is the turn signal's key. The
  pointer over one lights its name orange.
- Top centre on the Scrub Loop, in the Test Yard and on the coast road: the timed run
  (place, the clock as a total, the penalty counts, the next station, the car's best and
  the record, or how to start; the penalty pop-ups float under it, and on the loop the
  lap card beside it; the loop's lap list is on the right; see [Timed runs](#timed-runs)).
  On the coast road at the start box and during the run it shows the next split and how
  far, each split's time and difference, the finish's distance in the last 1.5 km,
  `OFF THE ROUTE` while the car is more than 60 m from it, `RUN ENDED` and why when a run
  stops on the way (see [The coast road](#the-coast-road-lampare-to-cefalù)). Nothing
  sits in the middle of the screen while you drive; the Test Yard's finish card, with the
  car stopped, may.
- At the screen's edge, while no run is under way: the gold arrow to the nearest starts
  out of view, with their names and distances (see [Timed runs](#timed-runs), "Finding
  the start").
- Top centre on la Piera: its gear change in progress, a refused change, or the
  lever resting in neutral (see [La Piera's gearbox](#la-pieras-gearbox)).
- Bottom centre: throttle, brake and handbrake as the car gets them (after input shaping),
  and the steering.
- Bottom right (not on the iPad, see [Touch (iPad)](#touch-ipad)): two dials drawn as the
  speedometer and the rev counter. The **clock** shows the sky's time and date (Italian
  time; see [Time of day](#time-of-day)), with a sweep seconds hand, the date above the hub
  and the year under it, and is set right there with the mouse: drag on the face to turn the
  hands (a whole turn is 12 hours, in 5-minute steps; turned past midnight the date moves
  with them), or turn the wheel over it, 5 minutes a notch; click the date's left half
  for a day back, its right half for a day on, or turn the wheel over the date;
  right-click it to go back to the computer's clock and date. Four round black buttons
  stand at the corners of its square: **H** (top left) moves the time, **D** (top right)
  the day and **M** (bottom right) the month (the day of the month kept, the month's last
  day where it is shorter), each by the wheel over it or by pressing it and dragging up
  (on) or down (back), 5 minutes, a day or a month a step every 16 pixels; **NOW**
  (bottom left) goes back to the computer's clock and date. With the pointer over the
  clock the rim lights orange (the date too, over the date; a corner button's ring, over
  it), the cursor shows what it can do and a line above says what dragging, clicking and
  the wheel do; while the hands or a button turn, that line shows the date and time
  being set. The sky follows at once, and the setting is saved.
  The web version, which
  draws only the painted midday sky, has no clock. The **inclinometer** is a ball whose
  horizon stays level: it sinks as the nose rises (the ladder on the ball reads the pitch,
  marked every 10 degrees) and turns as the car leans (the orange marks at its ends read
  the roll on the bezel's scale, every 5 degrees to 45). It shows the body's true
  attitude against the vertical, as an aircraft's gyro horizon does: it reads the slope
  and the lean, not the pull of a corner or of braking (a ball or pendulum instrument
  would lean with those too). In a
  replay it shows the recorded car.
- Top line, in this order: the car's name; the engine (with its key where the car has
  more than one); what the car carries that matters while driving it, from the car's own
  list: the gearbox assist (**gears**), the tyres (**tyres**), the roof (**roof**, with its
  key); on the touch layer the 4x4 lever (**4x4 in** / **4x4 out**, or its place on a car with a low range); the input device;
  on the touch layer the aids (**aids ON** / **aids OFF**, left out with a wheel, which has none; on the
  PC the dash's lamps show the lever and the aids); **changed:**
  with what is not at its default when anything is: the number of setup values changed
  from the car's defaults (the drawer's "Changed from default"), and on the PC the body
  view (**body translucent**); then tags while they apply: **PAUSED**,
  **CONTACT** (the car touches an obstacle), **SCRAPE** (the underbody touches the
  ground), **SLIDE** (the rear axle slides, above 15 km/h); and **H help** on the PC.
  The usual line of every car fits on one line in a window 1280 pixels wide.
  From dusk to dawn this line and the lines at the top right are light on a soft dark ground.
- Top right: frame rate and physics rate; on the world scene (a beta), where its bricks come
  from (**online**, **offline: cached copy** when the network did not answer, **from a
  folder**, **from a zip**) and their format. On a road also its name in a town and the kilometre along
  the nearest main road.
- Top right, below them: the minimap, the ground seen from straight above the car with
  the car's heading up; the yellow arrow in the middle is the car. The compass in its
  bottom-right corner is a needle whose red end points north. It turns with the car
  and is redrawn 20 times a second (the 3D view keeps its own frame rate). U
  (remappable, **minimap near / wide / off** in the Keyboard tab) or a gamepad's or a wheel's D-pad
  right steps it through near (400 m from edge to edge), wide (1200 m) and off; every
  start begins near. It is a quarter of the view's height, smaller with the telemetry
  panel open, and not on the iPad.

## Controls

### The help card

H, F1 or a gamepad's Start opens the help card over the game, and closes it again; Esc
or a click anywhere on it closes it too. It lists the keys as bound now, the gamepad's
buttons and the globe's keys, in three columns, one short phrase a row: what the key
does, then what it steps through, separated by " / ".

The card always fits the window, with at least 24 points between it and the window's
edge on every side, from 1280x720 up:

- It is as wide as the window allows, up to 1480 points at the full type, and its three columns share that
  width equally. In each column the key caps stand under each other and the descriptions
  start on one line beside them.
- A description too long for its column wraps under itself, after a slash where it has
  one, so that a list breaks between two of its options. With the default keys no row
  needs it at 1280x720, 1600x900 or 1920x1080; a narrow, tall window (1280x1024) wraps
  the longest, and keys bound to long names can. Nothing is cut and the card does not
  scroll.
- In a low window the whole card is set in smaller type, in steps: descriptions of 13.5,
  12.5, 11.5, 10.5 or 9.5 points, the largest at which the card fits, and every key cap
  and gap with them. 1600x900 and larger get the full 13.5 points, 1280x720 gets
  11.5 points (with bricks of many sources, whose credits take more lines, less). A window smaller than 1280x720 may still cut the card at the
  smallest step.
- The scene credits at the bottom are whole, wrapped to the card's width. They are read from the scene
  bricks the game has loaded, the map's and the ground's apart, so bricks of a new area bring their own. The last line,
  the only one when there are no bricks, names the file about the game's own colours and what they were checked against.

What its rows leave out, for room:

- **car's own control** is la Piera's sunroof and il Camoscio's transfer lever;
  the other cars have none.
- **switch engine** is for the two cars with a second engine: la Scheggia's 2.0 l and
  1.6 l, la Peperina's cup engine and its free intake.
- **reset** puts the car back on its wheels: where it is on the lot, at the nearest point
  of a road on a road scene, at the nearest safe spot on the Scrub Loop and in the Test
  Yard (see [Timed runs](#timed-runs)).
- **back to the start** stands the cones up again too.
- **start a timed run** works with the car stopped in a start box; **restart the timed
  run** puts the car back in the box and does not ask who is driving again.
- **clock**: the H, D and M of its row are the round buttons at the corners of the HUD's
  clock (see [The HUD](#the-hud)).

### Keyboard

The keyboard goes through input shaping: steering speed depends on road speed and the
wheel self-centres, pedals ramp. With aids on (T), the throttle key backs off when the
driven wheels spin up (il Camoscio's rear ones, also in front drive).

The default keys (by their place on the keyboard; the letters are those of a US layout):

| Action | Keys |
| --- | --- |
| throttle / brake | Up / Down arrow, or W / S |
| steer left / right | Left / Right arrow, or A / D |
| handbrake | Space |
| shift up / down | K / M, or E / Q |
| neutral | N |
| reset the car / back to the start | R / Cmd-R (Ctrl-R on Windows and Linux) |
| start a timed run (stopped in the start box) | Y |
| the course map ("The course map" below; in a browser the drawer's **Course map** entry, or a key of your choice) | Cmd-F (Ctrl-F on Windows and Linux) |
| restart the timed run (Scrub Loop, Test Yard, coast road) | Cmd-Y (Ctrl-Y on Windows and Linux; Enter too in the browser) |
| next place (from the parking lot: the world's start; not during a timed run) | G |
| open / close the globe (world scene, beta; in a browser a key of your choice) | Cmd-G (Ctrl-G on Windows and Linux) |
| camera / body view | C / B |
| pause and replay | P |
| lights: off / low / high | F |
| turn signal left / right | , / . |
| input aids on / off | T |
| engine: 2.0 l / 1.6 l (la Scheggia), cup / free intake (la Peperina) | L |
| car's own control: la Piera's roof, il Camoscio's and la Gipippa's lever | X / J |
| next car | O |
| engine sound on / off | V |
| minimap near / wide / off | U |
| screenshot with notes | I (F12 too) |

Shifting down goes on past first: neutral, then reverse. Reverse goes in only when the car stands, or nearly so (under about 1 km/h; la
Piera a little over). A press just before that is not lost: the lever is pushed for 0.4 s, and reverse goes in if the car is slow enough
by then. Else you are left in neutral, locked wheels or not, and the top of the HUD says
**REVERSE REFUSED: still rolling forward** (or that the wheels are still turning, when only they do). Stop, then press again.

Fixed, whatever the layout: H and F1 (help), Tab (setup drawer), F2 (Controller tab), F3
(telemetry), F11 (full screen), F12 (screenshot), Cmd-C or Ctrl-C (copy), Esc (see below). While replaying,
Space, the arrows, [ ], Home and End work the replay (see
[Telemetry and replay](#telemetry-and-replay)).

**Esc** closes what is open on top, one thing a press: the globe, the records pane, the touch
menu, the help card, the setup drawer, the course map, in that order. With nothing open it asks
"Quit 7m?": Enter quits, Esc stays. Where Esc already means something on the card
in front it keeps that meaning: a text field you are typing in (Esc leaves the field),
"Who's driving?" (keeps the last name), the notes screen,
the Keyboard tab waiting for a key (cancels), the "Try this" card (closes it). A
controller's B closes the globe, the records pane and the quit card the same way and never quits
(in driving B shifts up). In the browser and on iOS nothing quits: Esc only closes.

Back to the start is Cmd-R on macOS and Ctrl-R on Windows and Linux (R with the
command key held; R alone stays the reset where you are, and does not also fire while Cmd
or Ctrl is held). A Ctrl or Cmd key that you have bound on its own to an action (a Ctrl
handbrake, say) is that action's key and not the modifier: holding it, R is still R;
use the other Ctrl or Cmd key for Ctrl-R. In the browser it is Cmd-R on a Mac and Ctrl-R elsewhere, and
Backspace as well: the game keeps the browser from reloading the page on Cmd-R or Ctrl-R
while the game has the keyboard, but a browser that keeps those keys for itself would
reload, so Backspace is there for those. Back to the start was Backspace on its own until
now: a `controls.json` saved with that old default gets the new one; any other choice
saved for it is kept.

To change a key, open the setup drawer (Tab), **Keyboard** tab. The keyboard has two layouts,
a column each: **Arrows** and **Letters**. An action has up to one key in each, and either
column may be empty: a key stays in the column you put it in, and pressed for the action's other
column it moves there. Click a slot and press the key,
or hold Cmd (Ctrl on Windows and Linux) and press the key for a Cmd- (Ctrl-) key; Cmd or Ctrl
pressed and let go alone is bound as a key of its own (Esc cancels); x removes the row's last
key. A key that another action has is named and moves only after a click on **take it**.
Throttle, brake and steering always keep at least one key, in one column or the other; the
other actions may have none. H, F1, Tab, Esc and the F keys cannot be given to an action; the
screenshot, which works on the globe too, cannot have the globe's keys either (Home, Page Up,
Page Down, Enter, Space and the arrows). An action other than Pause whose key is also a replay key
does nothing while replaying; Pause always works, and its key then does not work the replay.
**Reset to defaults** brings the layout above back. The help screen, the engine hint on the
HUD and the telemetry panel's buttons show the keys as bound.

A change is saved at once, in `keyboard.json` in the folder `controls` beside `controls.json`
(see [Where your files live](#where-your-files-live)). The file is complete on its own: your
keys, the [keyboard's feel](#the-keyboards-feel), and the keys that are not offered for change.
There is none until you change something. You can edit it by hand while the game is closed:

```json
"layouts": {
  "arrows": { "throttle": ["ArrowUp"], "camera": ["KeyC"], "back_to_start": ["Mod+KeyR"], ... },
  "letters": { "throttle": ["KeyW"], "camera": [], ... }
}
```

Each layout has its actions, each with a list of one key, or an empty one for none. Write the empty
list for an action that is to have no key: one whose line is missing in both layouts is taken for
newer than the file and gets the game's key. A key goes
by its place on the keyboard, under names such as `"KeyW"`, `"ArrowUp"`, `"Space"`,
`"ShiftRight"` and `"Digit1"`; `"Mod+"` before a name is the key with Cmd on Apple systems and
with Ctrl elsewhere, so the file means the same everywhere. `fixed` and `reserved` list the
game's own keys and are the game's whatever the file says. `variants` has what differs in the
browser, under `web`: an entry there stands in place of the layout's.

The file is checked when the game starts. With a mistake in it (a name the game does not know,
one key for two actions, one of the game's own keys, a steering direction without a key) it is
not used at all: the terminal names the file, the line and the entry, and the game's keys and
figures are used for that run. (While keys of an earlier version still wait in `controls.json`,
see below, those are the keys used until the file is mended.) Mend it and start again; if you
change a key or a figure in the drawer first, a new file takes its place, the refused one is
kept beside it, and the game says under which name. A file saved by an earlier
version is brought up to date, and the terminal says what was done: a new action gets its key
if you have not given that key to something else, a key the game has since taken for
itself is left out, that one alone, and so is an action the game no longer has.

Keys saved by an earlier version, in `controls.json`, are moved to this file the first time
this version starts. `controls.json` as it was is kept as `controls-v1.json` (`controls-v1-2.json`
if there is one of that name with other contents). A screenshot
key that was one of the globe's is left out then, and the terminal says so: the screenshot
has the game's key, I, if it had no other and you have not given I to something else.

A `controls.json` that cannot be read (a slip while editing it by hand) is not lost either:
before the game writes a new one it keeps yours beside it as `controls-unread.json`
(`controls-unread-2.json` if that name has other contents), and the terminal says so.

#### The keyboard's feel

How the keys move the controls is a set of figures you can change while you drive: the
drawer's Keyboard tab begins with **Keyboard feel**: a part to open for the steering, the
throttle, the brake and the handbrake, and in it a slider for each figure, its unit and range
under it. A change acts at once, for every car. A changed figure is yellow with the game's value
beside it; **R** puts one back, **reset all to the game's** all of them. The [tuning
page](#tuning-from-a-phone-or-tablet) has them too.

Your figures are saved half a second after the last change, or when you leave the game
with Esc or by closing its window, all of them, in the file that has your keys,
`keyboard.json` in the folder `controls` beside `controls.json` (see [Where your files
live](#where-your-files-live)). The reset of all keeps a copy of that file,
`keyboard.json.before-reset-` and the date, and leaves your keys as they are. You can edit it too: it is read when the game
starts. A figure it lacks is taken from the game's and written into it. If a figure is out of
range, or the file is of the first form (`"format": 1`, with other names), the terminal says
so with the line and the game's figures and keys are used; the next save keeps a copy of it first.

| Figure | Game's | Unit | What it does |
| --- | --- | --- | --- |
| `steer.turn_in_speed` | 2.2 | full locks per second | how fast the wheel turns while a steering key is held, standing still |
| `steer.turn_in_halves_at` | 36 | km/h | the speed at which the wheel turns in half as fast |
| `steer.return_speed` | 3.5 | full locks per second | how fast the wheel comes back when the key is let go, standing still; it never comes back slower than it turns in |
| `steer.return_halves_at` | 90 | km/h | the speed at which the wheel comes back half as fast |
| `steer.reach_halves_at` | 50.4 | km/h | the speed at which the reach of a held steering key, how far it steers, is half of what it is when parking |
| `steer.least_reach` | 0.18 | share of full lock | a held steering key always reaches at least this far, however fast |
| `steer.reach_sharpness` | 2 | exponent | how sharply the reach of a held steering key shrinks around the speed at which it halves; meant as a whole number, a fraction works |
| `steer.parking_lock_halves_at` | 14.4 | km/h | a car with more lock than the reference: the speed at which half of its extra lock is left |
| `steer.parking_lock_sharpness` | 4 | exponent | how sharply the extra lock of a car with more than the reference goes away around the speed at which it halves; meant as a whole number, a fraction works |
| `throttle.press_speed` | 5 | pedal travels per second | how fast the throttle goes down while its key is held; 5 is a fifth of a second for all of it |
| `throttle.release_speed` | 8 | pedal travels per second | how fast the throttle comes up when its key is let go |
| `throttle.full_press` | 1 | share of pedal | how far a held throttle key presses |
| `brake.full_press` | 0.7 | share of pedal | how far a held brake key presses; 1 is all the way, which locks wheels |
| `brake.press_speed` | 5 | pedal travels per second | how fast the brake goes down while its key is held |
| `brake.release_speed` | 10 | pedal travels per second | how fast the brake comes up when its key is let go |
| `handbrake.pull_speed` | 10 | lever travels per second | how fast the handbrake comes on |
| `handbrake.release_speed` | 10 | lever travels per second | how fast the handbrake lets go |

The runs that only take pictures or measure use the game's figures and keys, and the self-test a fixed set of its own.

The gamepad, the wheel and the driving aids have figures of the same kind, each in a file and a
group of its own: [the gamepad's page](#the-gamepads-page), [the wheel's](#the-wheels-feel) and
[the driving aids'](#the-driving-aids-figures). They are changed, saved, reset and read as the
keyboard's are. Each file is read, and refused, on its own: a mistake in one leaves the others in
use. The handbrake moves at the speed of the device that gives the pedals at that moment: the
gamepad's own or the wheel's file's while it does, the keyboard's while a pedal key is held or nothing else
gives the pedals.

#### The driving aids' figures

With aids on (T) the throttle key backs off when the driven wheels spin: the key only, a
gamepad's trigger and a wheel's pedal give the throttle you ask for. How it does is yours, not a
device's: the group **Driving aids** is in the drawer's Controller tab, under
**Player**, below the devices; open it, then **Traction aid (throttle key)**. The figures are saved
in `aids.json` in the folder `controls` beside `controls.json`. The aid sets the most throttle you
get, brings that down while the wheels spin and gives it back when they grip.

| Figure | Game's | Unit | What it does |
| --- | --- | --- | --- |
| `traction.acts_above_slip` | 0.12 | slip ratio | how much faster than the road the driven wheels may turn before the throttle is eased; 0.12 is 12 % |
| `traction.throttle_cut_speed` | 2 | pedal travels per second | how fast the most throttle you get comes down just above that slip |
| `traction.cut_more_per_slip` | 20 | per second for each 1 of slip | how much faster the throttle is eased the more the wheels spin; 20 adds 2 pedal travels per second for each further 10 % |
| `traction.fastest_cut` | 8 | pedal travels per second | the fastest the throttle is eased, however much the wheels spin |
| `traction.give_back_speed` | 1.2 | pedal travels per second | how fast the throttle is given back once the wheels grip |
| `traction.least_throttle` | 0.1 | share of pedal | the throttle that is always left to you; 1 turns the easing off |

### Gamepad

The stick and the triggers go by what the car can do. **T** switches the driving aids. In both
ways a movement around the middle of the stick is finer than one near its end, and the hands take
0.23 s for half a turn of the steering wheel: that is the only delay between the stick and the
wheels. Let go, and the wheels come back straight.

**With aids on the stick goes by the grip.** The whole stick turns the wheels as far as the car
needs to corner as hard as it can at the speed driven, so it is full lock when parking and less and
less the faster you go. Half the stick gives 44 % of that. Each car has its own best cornering, worked out from its
weights, its tyres and its setup for dry asphalt. Hold the whole stick for long and the tail goes first in
two of them: la Berta slides, la Gipippa turns right round. Give them less of it. Three push wide with the front and stay under
their best, which the game puts too high for them: il Soffione, la Cassapanca and la Briciola corner with 0.7 to 0.8 g, about
a tenth to a fifth less than with the wheels turned further.

**With aids off the stick goes by the speed.** The whole stick is full lock at a standstill and 35 % of
it at the car's own top speed, in a straight line in between: a mark to steer by, not a limit on what the tyres can
do. Half the stick gives 15 % of the whole one's.

**In a slide you do the countersteering**, with aids on or off. Against the slide the whole stick
turns the wheels further by the angle the tail is out, up to full lock, so there is always enough.

**The throttle** gives 26 % of its pedal at half the trigger. No aid touches it.

**The brake, aids off**, is the whole pedal: half the trigger gives 18 % of it. The wheels lock well before the end of
the trigger, and sooner on a wet or a loose road.

**The brake, aids on**, stops short of locking the wheels: one may lock, two may not. While you steer, a wheel
that carries less than 7 % of the car's weight does not count: the inner rear one hangs almost free when you
brake in a bend, and may lock beside another. The brake goes by the
grip of the moment, on this ground and in this bend, easing off at once when it falls and coming back
most of the way in 0.06 s when it grows. The wheels a pulled handbrake holds do not count: the
foot then goes by the other axle. The whole trigger gives 93 % of the pedal at which a second wheel would
lock. That keeps the car steerable and does not make the shortest stop: from 100 km/h on dry asphalt
it takes from 9 m less than the brakes locked (la Peperina) to 9 m more (il Camoscio), on loose
soil 15 to 36 m more and on loose gravel 10 to 32 m more. A car that already
slides when you brake is not caught by it: at 80 km/h with 85 % of the stick held la Berta and la Gipippa
swing their tails out by more than 50 degrees. So does la Piera, by 41, at half the stick, braked with 85 % of
the trigger. La Tozza and la Visiera carry most of their weight behind and can swing their tails out by 45 to 65 degrees
when braked hard with half the stick or more, la Tozza on a wet road too. With 70 % of the stick or more even half the trigger does it in la Visiera,
la Piera, la Berta, la Gipippa, la Zeppa, la Briciola and la Lepre. In a fast bend brake before you turn in. On loose
gravel half the stick with the whole trigger is enough for la Gipippa and la Piera (about 50 degrees) and la Visiera (34).

Keyboard keys keep working while a gamepad is connected.

#### The gamepad's page

The drawer's Controller tab (F2) shows it while a gamepad is chosen under **Devices**, and also while nothing is
connected. With a wheel alone, or with both, click **gamepad** or the device there to change between the page and the wheel's settings. The switch **driving aids** is **T**. Below it are four plots with a slider for each value. The yellow
dot on a plot is where your thumb, your finger or the car's speed is now, so you can watch what a value does while
you drive. Under each curve stands what half and three quarters of the travel give. A change acts at once, for every car. A value you have changed has a yellow name; **reset to defaults**
puts all of them back.

- **starts at** is the travel at the start that counts as none.
- **curve** is what half the travel gives. 50 % is a straight line; less is gentler at the start and leaves more for the
  end. The steering keeps two of them, one with the aids on and one with them off, and shows the one in use.
- **max**, for the throttle and the brake, is what the whole trigger gives. At 100 % the brake is as described above; less
  takes its share off all of it, so with less than 100 % the wheels lock later or not at all.
- **Limit steering at higher speeds** is for the aids off: **most** of full lock **up to** one speed, **least** **from** another,
  a straight line in between. The speeds are in % of the car's top speed, which stands beside the plot in km/h. With the aids on the grip decides, and these four rest. **from** stays above **up to**: a
  change that would pass the other is not taken, and the line at the bottom of the drawer says so.

The values are saved half a second after the last change in `controller.json` in the folder `controls` beside
`controls.json`; a reset keeps a copy of that file beside it. A thumb on the touch screen goes through the same steering and
pedals, but for the starts and the throttle's curve, which a finger does not need. Its HANDBRAKE bar pressed with no pedal
held moves at the keyboard's handbrake speeds.

What an older version saved for the gamepad is not used.

| Figure | Game's | Unit | What it does |
| --- | --- | --- | --- |
| `steering.starts_at` | 5 | % | the stick's movement around the centre that counts as none; more if the car wanders with the thumb off the stick |
| `steering.curve` | 15 | % | aids off: what half the stick gives of the whole stick; 50 is a straight line, less is finer around the centre with more left for the end |
| `steering.curve_aids` | 44 | % | aids on: what half the stick gives of the whole stick, which corners as hard as the car can at its speed; 50 is a straight line |
| `steering.most` | 100 | % | aids off: how much of full lock the whole stick gives when slow |
| `steering.up_to` | 0 | % | aids off: up to how much of the car's top speed the whole stick gives the most |
| `steering.least` | 35 | % | aids off: how much of full lock the whole stick gives when fast; in between it goes in a straight line with the speed; less is calmer |
| `steering.from` | 100 | % | aids off: from how much of the car's top speed the whole stick gives the least |
| `throttle.starts_at` | 0 | % | the start of the throttle trigger's travel that counts as none |
| `throttle.curve` | 26 | % | what half the trigger gives of the whole trigger; 50 is a straight line, less is gentler |
| `throttle.max` | 100 | % | how much of the throttle the whole trigger gives |
| `brake.starts_at` | 0 | % | the start of the brake trigger's travel that counts as none |
| `brake.curve` | 18 | % | what half the trigger gives of the whole trigger; 50 is a straight line, less starts softer, more bites sooner |
| `brake.max` | 100 | % | how much of the brake the whole trigger gives; with the aids on 100 lets one wheel lock, and in a bend one that hangs beside it |

**Right stick.** Up shifts up, down shifts down, one gear per push: a push counts once the
stick passes 60 % of its travel, and the next one only after it has come back under 30 %,
so holding it does not keep shifting. Clicking the stick selects neutral at once, from any
gear or in the middle of a change; from neutral the next shift up is first, the next shift
down reverse. Like the other shifts, none of this acts while paused.

**On the iPad** a controller paired in the system's Bluetooth settings is read through
Apple's GameController framework (any controller with two sticks and two triggers). The
stick, the triggers and the buttons drive as on the computer, with the same feel;
the Controller tab is not on the iPad, so they keep the game's figures. The Menu button opens the touch menu instead of
the help (Help is one of its rows): the d-pad moves the outlined row, A picks it, B or Menu
closes the menu. While the help shows, A or B closes it.

### Steering wheel and pedals

Press F2 (or open the drawer's Controller tab). A gamepad needs no binding: under
**Bindings** the tab lists what each of its sticks, triggers and buttons does, marked
"built in", with ON beside the one you press. Those cannot be changed yet, and there is no
**bind** button for a gamepad. The game tells a wheel from a gamepad by the device's name
until it is bound; a wheel it takes for a gamepad gets its rows back with **this is a
wheel** under the list, and a wheel with nothing bound yet drives as a gamepad while no
gamepad is connected. Every device shows its live raw axes and buttons; a wheel has a
**bind** button per function: steering, throttle, brake, clutch,
shift up, shift down, handbrake, reset, camera, start run, restart run (the timed run) and
the car's own control (the roof, the 4x4 lever); the last three are unbound until you
bind them. A wheel's d-pad does what a gamepad's does, with nothing to bind: down starts a timed
run, up restarts it, left is the car's own control, right the minimap; it works the course map,
the globe and "Who's driving?" too. A direction you bind to something else does that instead,
where that something acts. (Not in the browser.) If you had bound button 16, 17, 18 or 19 of a
wheel on a Mac with an earlier version, a direction of the d-pad now does what that button did: bind it again, or unbind it. The buttons you have bound stay as they are beside it. The rows named **Globe** work [the globe](#the-globe). After **bind**, move the control: for an
axis the one that moves most is taken with its rest and full positions (release, press
fully, release; for steering: centre, turn fully right, back to centre), so pedals that
rest at either end and inverted axes just work. For a button, the next press is taken.
Each binding has an invert toggle and a deadzone. A G29 on a Mac starts with its rim, pedals and paddles bound, the
handbrake on square, the camera on triangle and reset on share; the other buttons are yours to bind. On Linux, a device whose name contains
"G29" or "Driving Force" starts with a built-in guess, handbrake, reset and camera with it. Either can be rebound. On Windows
nothing is bound at first: how a wheel's controls are named there is not known yet. A control you bind on another device,
pedals of another maker say, takes the place of the built-in one while it is plugged in. A wheel that is bound, also from the start, steers instead of a
gamepad while it is plugged in: to drive with the gamepad, unplug the wheel or unbind its steering and pedals.

A wheel has no input shaping and no aids: the wheel angle maps 1:1 to the car's steering
("wheel range" 900 deg and "rotation for full lock" 612 deg by default, about 1.7 turns
lock to lock), the pedals are linear (optional brake gamma; a G29 has [its own defaults](#what-a-g29-starts-on)), and the clutch pedal drives
the clutch directly (the automatic clutch still works with the pedal up). The
**Response** section, shown while the wheel is chosen under **Devices**, edits the bound wheel and pedals while they are
connected (it says which device it edits); it
starts linear with max 1.00, and stays so unless you change it (a G29 starts on curves of its own, below). It works like the
curves tool of a photo editor: **max** is the output at full travel (0.10 to 1.00) and **curve** the shape, from
0 (linear) to 1 (strongly progressive), for the steering as a share of full lock and for each pedal after the brake gamma.
A small plot shows the curve against the straight line, with a dot at the position now, and the read-out gives the
output at half and three quarters of the travel. The output is `max x ((1 + k)^x - 1) / k` with
`k = 100^curve - 1` (x the travel 0..1, steering mirrored about the centre):

| curve | k | half travel | three quarters |
| --- | --- | --- | --- |
| 0 | 0 | 50 % | 75 % |
| 0.25 | 2.2 | 36 % | 63 % |
| 0.50 | 9 | 24 % | 51 % |
| 0.75 | 31 | 15 % | 40 % |
| 1 | 99 | 9 % | 31 % |

#### What a G29 starts on

The game knows a G29 by its USB number (`046d:c24f`) and gives it settings
of its own, those it was raced with; every other wheel starts on the general ones named in this chapter:

| Setting | A G29 | Other wheels |
| --- | --- | --- |
| wheel range, rotation for full lock | 900 and 900 deg | 900 and 612 deg |
| brake gamma | 0.65 | 1 |
| response curve: steering, throttle, brake | 0, 0.33, 0.42 | 0, 0, 0 (linear) |
| force: strength, force limit | 0.46, 86 % | 0.082, 50 % |
| force: damping, min force | 0.0252, 0.07 | 0.015, 0 |
| standstill centring, slide rumble | 0.084, 0.12 | 0.06, 0.12 |

With 900 deg for full lock the wheel's whole travel gives the car's full lock, in every car. La
Scheggia's own steering wheel turns 612 deg, so your hands turn about 1.5 times as far as the
driver's; set the rotation for full lock to 612 to turn as far. The brake's gamma and its curve act
one after the other: half the pedal gives 0.41 of the brake. The force feedback is on as soon as the wheel steers, as on any wheel. With a rim and pedals of two makers, the range
and the rotation are those of the device that steers, the brake's gamma and curve those of the one that brakes.

What you have saved goes before these: the range, the rotation and the gamma as one group (a wheel saved
with them and without curves stays linear), the curves you have moved, and the force by itself. The
response's **reset to defaults** goes back to what the line beside it says. An earlier version saved the general
settings with the first control you bound, so if you have used a G29 with one, nothing changes for you: to
drive on these settings, set them from the table in the Controller tab.

A G29 that has not been switched to its native mode shows `046d:c294`. Several older
wheels show the same one, so the game cannot tell that it is a G29 and starts it on the general settings,
without force feedback. The maker's own program on Windows, or the wheel's driver on Linux, does the switch.

#### The wheel's feel

The handbrake is a button on a wheel, so the lever takes a moment to go up and down: a tenth of a
second each way. How fast is in the group **Wheel feel**, at the end of the drawer's Controller
tab. It works as [the keyboard's](#the-keyboards-feel) does, is saved in `wheel.json` in the folder
`wheels` beside `controls.json`, and is used while the wheel's pedals are.

| Figure | Game's | Unit | What it does |
| --- | --- | --- | --- |
| `handbrake.pull_speed` | 10 | lever travels per second | how fast the handbrake comes on |
| `handbrake.release_speed` | 10 | lever travels per second | how fast the handbrake lets go |

Bindings, wheel settings, force feedback and response curves are saved in `controls.json`
(see [Where your files live](#where-your-files-live)) half a second after a change. Response curves are under
`"response"`: `{"devices": {"<device name>": {"steer": {"max": 1.0, "curve": 0.5}, "throttle": {...},
"brake": {...}}}}`. A file without that key loads with
the defaults; any keys the game does not know are kept.

Force feedback works with Logitech wheels that speak the classic Logitech protocol: G29,
G27, G25, Driving Force GT and Driving Force Pro (G920 and G923 use a different protocol
and are not supported). The force is the car's simulated steering-column torque (the
tie-rod forces along the rack, as a rigid column without assistance would pass them on),
shaped to what the wheel can give, plus two aids. It is on from the first start for the wheel you
steer with. A G29 steers as soon as it is plugged into a Mac or a Linux computer; on Linux so does a wheel named "Driving Force". Any other
wheel, and every wheel on Windows, does once you have bound its steering in the Controller tab. The switch is **force feedback on**, first under **Force feedback** in the Controller
tab. The status line ends in **FFB on**, or in **FFB off** if you have switched it off.

**Plugging a wheel in or out while you play.** You can do either at any time. A wheel that is plugged in turns its rim by
itself to find its middle: keep your hands off it. The game says "Wheel found", sends it nothing and does not read it as
yours until it has stood still for half a second (ten seconds at most). Then it sets the wheel up, says "Wheel ready", and
whoever was driving drives on until you turn the wheel (some 18 degrees), press a pedal or a button of it. The
force comes in over a second. Bindings, curves and force settings are the ones the wheel had.
Unplug the controller that you are driving with and the game pauses, with a message and nothing left pressed or turned. If you were driving with
something else (the keys count for five seconds after the last one), the game only tells you. After a pause, plug it in again and, once
it is ready, go on with **P**, or go on at once with the keyboard or another controller. The same holds for a gamepad that you used in the last 30 seconds.

However the game ends, also by a crash or when it is killed, the wheel is left without force, with its whole range and its own
centring spring. After a crash a second, small process does it, which the game starts with the wheel ("7m" twice in the
list of processes). If the computer itself goes down, or both processes are ended, the wheel may keep its
last force: replug it, or start the game again.

If the wheel pulls the wrong way (it turns itself further into a bend instead of back), press **Test direction** there. After
a moment the wheel pulls left for a second, then right, at 20 % of its force: a free rim turns some
40 degrees each way, a held one tugs at the hands. When both pulls are over, answer **felt left
then right** or **reversed**; the second turns the force round at once. The direction the game starts with has been felt on a
G29 on a Mac. Nobody has tried the G27, the G25, the Driving Force GT or the Driving Force Pro: for them it is assumed,
as the Linux driver sends all five the same commands. Everything below is
saved per wheel. The defaults named here are the general ones; [a G29 has its own](#what-a-g29-starts-on).

**Strength.** The motor's force is the column torque x strength / the wheel's peak
torque. At 1.00 the wheel gives the car's torque 1:1, as far as it can; a car's column
torque is many times what a desktop wheel's motor gives, so useful values are much lower
(default 0.082; the slider is logarithmic, 0 to 2). The G29's peak torque is taken as
2.3 Nm, the maker's stated figure; the G27, G25, Driving Force GT and Driving Force Pro
are assumed to have the same, for lack of a figure.

**Force limit.** The most the wheel is ever asked for while driving, as a share of its
motor (default 50 %, 5 to 100 %). The soft limit (below) starts at 60 % of it. The line
under the two sliders says what they mean together, for example "1 Nm at the car = 3.6 %
of the motor; soft limit from 8 Nm, limit 50 %".

**Clipping.** When the car asks for more than 60 % of the force limit while driving, the
soft limit compresses the force and some detail is lost. The **clipping** meter under the strength
shows the share of the last 5 s spent there (its hover text also says what the car asks
for now); it turns yellow above 5 %. With force feedback on, the telemetry panel (F3)
shows the same share in its header as **FFB clip NN %**. A little clipping in hard
corners is normal; if it stays high, lower the strength or raise the force limit.

**Shaping**, what turns the torque into a force the wheel can give:

- *Soft limit* (fixed shape): linear up to 60 % of the force limit, then easing towards
  it, so a change near the limit can still be felt instead of being cut flat. Damping and
  the aids come on top; nothing sent ever exceeds 85 % of the motor.
- *Damping* (default 0.015 of the motor per rad/s of wheel speed): a force against the
  wheel's movement. It stands in for the friction of a real steering column, which the
  steering model lacks.
- *Min force* (default 0, off): lifts small forces past the motor's deadband.
- *Slew limit and filter* (fixed): the force changes by at most 12 full scales a second,
  and the steering torque is smoothed above 35 Hz.

**Aids (not physics)**, each with its own switch:

- *Standstill centring* (default on, 0.06 of the motor at full lock): the tyre model gives
  no usable torque below walking pace, so a gentle spring with some friction takes over
  there, fading out between 0.5 and 3 m/s.
- *Slide rumble* (default on, 0.12 of the motor): a 25-35 Hz vibration while the rear axle
  slides (mean rear slip angle over 7 deg, or wheelspin or lock-up over 25 %), growing
  with the slide up to this amplitude.

**Settings from earlier versions.** Versions before this one had "strength" and "torque
gain" sliders, with damping and the standstill centring scaled by the strength. Their
settings are read once into the new ones: strength = torque gain x old strength x 2.3 /
2.1, damping = old damping x old strength, standstill centring = 0.12 x old strength,
force limit = old strength, both aids on. Old settings give the same force as before, at
every torque: the old strength is now two settings, strength (the scale) and force limit
(the ceiling). One exception: an old strength under 0.05 gets the smallest force limit,
0.05, so its largest forces are a little stronger than before. The new settings are saved under new names, so an earlier version reading
the file takes its own defaults. Going back to an earlier version and forward again: the
earlier version saves only its own keys, so the new settings are mapped afresh from them
and both aid switches return to on.

The force is zeroed while paused, under the help card, during a reset, when the window loses focus and if the
frames stop. Each time, and at the start or when the wheel is plugged in, it comes back over a second.

Where it has been tried: the G29 is driven with force feedback on macOS. A G29 has been
driven on Linux (which build is not recorded), the force recalled as working and to be
confirmed. The
game runs on Windows (players have tried releases), and the Windows build runs on Linux
under Proton, where a wheel has steered and its pedals worked but its force possibly did
not arrive. The other wheels of the family have not been tried.

### Touch (iPad)

On the iPad the car is driven by touch, with nothing attached: the left thumb steers, the
right thumb works the pedals, gears and handbrake. A touch shows the controls; a key, a
controller button or a pushed stick hides them, and the next touch shows them again and
already drives. A hardware keyboard and a controller (see [Gamepad](#gamepad)) work at the
same time. `7m --touch` shows the same layout on a computer, for pictures.

- **Steering.** Put the left thumb down anywhere on the left half of the screen (below
  MENU and HELP) and slide it sideways. What counts is how far it has moved from where it
  landed, not where it is on the screen: 220 pt either way (about 42 mm on the 11-inch
  iPad) is the whole stick, half of that half the stick. From there it goes as
  [a gamepad's stick](#gamepad) does, with aids on and off. The
  220 pt was set from a drive on the iPad. A thumb put down closer than 220 pt to the left
  edge runs out of screen before full left lock: put it down a little way in from the
  edge. A soft horizontal track through the touch-down point shows the travel, from full
  left lock to full right lock, with a tick at straight ahead and a dot that follows the
  thumb sideways (and stops at the track's end past full lock). The track is drawn only
  within the steering half (near its edges, and on a very small window such as split
  view, part of it is cut off; steering still works). Lift the thumb and the steering
  goes back to the centre.
- **Pedals.** BRAKE and GAS at the bottom right, GAS on the outside. A pedal's travel is
  the thumb's height on it, from nothing at the bottom to full at the top, in a straight
  line. A thumb keeps its pedal when it slides off: above the top it stays full, below the
  bottom at nothing. A thumb on one pedal alone lets the other go. Steering and a pedal
  work together, one thumb each.
- **UP** and **DOWN** above the pedals shift one gear per tap; **HANDBRAKE** above them
  holds the handbrake while touched.
- **Corner buttons.** Top left MENU (the touch menu, below) and HELP; top right CAM (next
  camera), RESET (reset the car) and PAUSE (pause and replay, as P). On la Piera a
  ROOF button left of the brake opens and closes the sunroof, as X; on il Camoscio and la Gipippa the
  same button says 4x4 and moves the lever.
- A touch that lands between two controls takes nothing, and sliding into a control later
  does not take it: lift and touch again. A held steering or pedal key wins over
  touch; touch wins over a controller only while a thumb is on the steering half or a
  pedal.
- While paused only MENU, HELP, CAM, PAUSE and ROOF show and work (the roof opens and
  closes while paused; the 4x4 lever, on the same button, does not); RESET comes back when
  the game runs again (a paused car is not reset). If the system takes a finger (a
  swipe from the edge, a call, the app going to the background) its control lets go at
  once.

The HUD is scaled to the screen's height and kept clear of the controls and of the strip
the system keeps for itself (the home bar); the clock and the inclinometer and the minimap are
left out on the iPad. The body view has no button and is left out of the
status line's **changed:** item, and the line shows no key letters and no **H help**
there; the setup drawer is not there (no setup tuning, Controller or
Keyboard tab on the iPad).

**The touch menu** (MENU, or a controller's Menu button) pauses the game while it is open.
It opens on the current car. Its rows:

- **Car**: the seventeen cars; **Scene**: the parking lot and the real road (when its scene is
  installed). Picking one changes to it and drives on, as O and G; the scene not during a
  timed run (see [Timed runs](#timed-runs)).
- **Globe**: opens the globe of the world scene (see
  [Where you start](#where-you-start)), not during a timed run.
- **Start the run**: listed only while a start is possible (stopped in a start box on the
  Scrub Loop or in the Test Yard); closes the menu and opens "Who's driving?", with its
  touch keyboard.
- **Replay**: closes the menu with the game paused and the replay bar up (below).
- **4x4 lever** (il Camoscio and la Gipippa), **Traction aid**, **Engine** (the cars with more than
  one, as L), **Sound** on / off (as V): each changes at once and the menu stays open.
- **Neutral** (as N) and **Back to the start** (as Cmd-R / Ctrl-R) close the menu and drive on.
- **Help** shows the help picture; **Resume** closes the menu.

Closing the menu with MENU again (or B on a controller) lets the game run only if the menu
paused it: opened during a replay, it goes back to the replay.

**The replay bar.** While paused (PAUSE, or Replay in the menu) a bar along the bottom
works the last five minutes: Play / Pause, the time, a slider to drag through the
recording, the speeds 0.25x, 0.5x and 1x, and Exit, which drives on from where you
paused, as on the computer (see [Telemetry and replay](#telemetry-and-replay)).

**The help picture** labels every control on the screen and pauses the game; a tap
anywhere closes it. It shows by itself on the first start only (remembered in
`touch.json`, see [Where your files live](#where-your-files-live)); HELP or the menu's
Help shows it again. With a controller in use (the touch controls hidden) it is the
controller's card instead.

### Screenshots and notes

After I (the screenshot key) or F12 the game holds still on that frame in note mode: click the picture to drop a
numbered pin and type a note next to it (Enter keeps it; click a pin to edit it; an empty
note removes the pin), Esc when done (or I again). Nothing is lost: the drive (or the
replay) goes on exactly where it was. With at least one note, the picture, a copy with the
pins and their texts, and a `.txt` (the screenshot's, plus each note with its pixel and the
ground point under it: where the camera ray meets the terrain, buildings and walls not
counted) go to `7m-notes` on the Desktop (`$M7_HOME/7m-notes` when `M7_HOME` is set; the
data folder when there is no Desktop); a toast says where. Beside them a `.csv` keeps the last minute you drove
(about 1.5 MB): `7m --replay` drives it again (see [Telemetry and replay](#telemetry-and-replay)), with
the command in the `.txt`. The web build copies the notes
with the location line instead. Notes can be taken over the records pane too (I or F12,
not while typing in its driver field) and over "Who's driving?" (F12 only: there I is a
letter of the name); the card stays in the picture and takes no click until note mode ends.

Every picture the game saves has its place written at the bottom edge: latitude and longitude as a map's search field takes them,
then the compass heading (`38.00031, 14.27817  349°`). It is the car's place while the camera goes with the car, the camera's own
in the orbit view, and the middle of the picture on the course map and the globe. Where the map says "too far: fly closer" the
place of the middle is a rough one, and when it looks at the sky or nearly level the place is the camera's own. With several views
it is the first one's. The parking lot has a place too, where its platform stands in the sea. The words keep clear of the dials,
the cards and the touch buttons, and are in the saved picture alone, not on the screen. The `.txt` has the car's place, its
heading and the camera's place in lines of their own (`car lat lng`, `car heading`, `camera lat lng`), and the ground under each
note (`note 1 lat lng`; over the globe, the spot on it), to a tenth of a metre; the line copied to the clipboard has the car's.

### The course map

Cmd-F (Ctrl-F on Windows and Linux), or the **Course map** entry of the [setup drawer](#setup-drawer), opens the course map: the game holds still and the view becomes a camera that flies free
over the scene, with the timed run's course drawn over it. On a gamepad the left stick's
click opens it while the car stands in a challenge's start box and its start has not been
pressed, and while it stands past the finish of a try of [a race of your own](#races-of-your-own); elsewhere, during a run, and while the game is paused or replayed, the click does
nothing. The map is for looking at a course and leaving notes on it without driving there:
the coast run's 24 km are crossed in about ten seconds. The same key, Esc or a gamepad's B leaves;
the car, its run and its clock are as they were. What you held before opening it and never
let go acts at once, as if the map had not been there: a brake is still a brake. A key, a
button (a wheel's too), a stick or a trigger pressed while the map was open, to fly or to
leave, does nothing to the car until you let it go once: the stick back to its middle, the
trigger up. A wheel's rim and pedals always count where they are. It is the same after
notes on a screenshot and after the globe. A browser keeps Cmd-F for its own search: there the drawer's entry
opens the map, or a key of your own (the drawer's Keyboard tab). On a touch screen the drawer
stays shut, and nothing on the screen opens the map.

What is drawn, always on top so the course is found behind hills and houses:

- the main way, a thick yellow line, with a number each kilometre;
- the other ways in to the finish, cyan, each with its name along it;
- the route's cones, orange triangles; the cones themselves stand on the road under them, as
  they do once a run is started, so one that is missing is seen missing;
- the off-route limit, two thin pale lines beside the way outside the towns;
- the start's box and line in green, the finish's line in white, and every split's line
  with its name and its kilometres;
- the notes' pins.

The plate at the top left says, for the ground under the middle of the picture, how far
along the course it is, how far off it, which way it is nearest to, the street, and its
latitude and longitude; then the camera's height and speed. The keys are along the bottom.

Of a wheel the d-pad works here, as a gamepad's.

| Action | Keys and mouse | Gamepad |
| --- | --- | --- |
| fly forward / back / left / right | W / S / A / D | left stick |
| up / down | E / Q | RT / LT |
| turn and pitch | right mouse button and drag, or the arrow keys | right stick |
| roll left / right, level the horizon | Z / C, X | LB / RB, right stick's click |
| faster / slower | mouse wheel; Shift held is five times | how far the stick is pushed |
| previous / next line of the course | [ / ] | d-pad left / right |
| the start / the finish | Home / End | d-pad up / down |
| go to a kilometre or a name (Cmd-G or Ctrl-G too: the globe's keys open this box while the map is open) | G | |
| a note | left click | A, under the cross-hair |
| make or change a race ([Races of your own](#races-of-your-own)) | N | |
| leave | Cmd-F (Ctrl-F) or Esc | B |

Flying goes over the ground along the camera's heading, whichever way it looks; E and Q
change the height. The speed follows the height above the ground: two heights a second,
never under 5 m/s nor over 3 km/s, so the camera is quick up high and slow by a kerb. A
jump to a line puts the camera 120 m over the course and as far behind it.

G opens a line to type in. A number is a kilometre of the course (`12.3`); words are looked
for in the names of the start, the splits, the finish, the other ways in, the course's towns,
its streets and the scene's places, whatever their capitals and accents. Up to six that match
are listed, those that begin with the words first; the up and down arrows choose, Enter or a
click goes, Esc closes the line. A street is found once its ground has been read: near the
camera or the car when G is pressed, or where G was pressed before on this visit.

A left click drops a numbered pin on the ground under the pointer and opens its text:
Enter keeps it, a click on a pin edits it, an empty note removes the pin and the others
renumber. A on a gamepad keeps a pin under the cross-hair at once, without words: it shows
its number alone, and a click on it opens its text. Pressed twice on the same spot, one
bare pin after another, it keeps one ("already pinned"). A bare pin stays when its text is
left empty: to delete one, click it and give it any text, then click it again and empty
the text.

Each note kept is written at once to `7m-notes` (the folder of "Screenshots and notes"):
one `shot-DATE-TIME.txt` for the visit, written again at every change, and the pictures,
with the pins and the course on them. A note with words has a picture of its own,
`shot-DATE-TIME-note-N.png`, N the number the note had then (the name stays when a deleted
note renumbers the others). Bare pins, "(pin)" in the text, share pictures,
`shot-DATE-TIME-pins-N.png`: a pin that the last of them shows (well inside its edges and
within 300 m) is in that one, and one it does not show starts a new one from where the
camera is. The note's `view` line names its picture.

When a picture has gained pins, or its pins' words or numbers have changed, it is taken
again from its own view when you leave the map: the map stays open for it, saying how many
are left, and the same key, Esc or B once more leaves them unfinished. Each takes under a second
where the ground was seen on this visit, and waits for its ground, up to 20 s, where it
has to be read again. Closing the window does the same and then quits; closing it again
quits at once. The old picture stays until the new one is saved, and until then the note
says what is wrong with it in a line of its own, so the text is true at any moment, also
when the game is ended from the system's menu: `note 5 picture: not taken yet`, or `out of
date: taken before pins 4 to 9 came in`. A note without such a line has its picture as it
is.

What cannot be written is said on the screen, and as a `problem:` line in the text. For
each note the text holds the ground point, the course and the kilometres along it, the
metres off it, the way it is nearest to (`main`, a way in by its name, or `none` beyond
the off-route limit), the street, the latitude and longitude (in a line of their own too, `note 5 lat lng`), and a `--shots` line that
draws the same view again. The ground point is where the ray through the pointer meets the
terrain: a click on a roof gives the ground behind the house, and the note then carries a
line saying the ray passed through a building. Where the fine ground is still being read
(just after a long flight) a click says "ground still loading" and drops nothing: it comes
within a second or so when flying slowly, later after a jump to ground that was not read
before. Ground more than 2 km from the camera is not read at all: there a click says "too
far: fly closer".

The fine ground and the houses are drawn round the camera as far as when driving; beyond,
the picture is the coarse far ground. In the browser, which has no folder to write to,
each note kept sends the text of all of them to the clipboard, without pictures; the
browser does not say whether it took it, so paste it somewhere before closing the page.

## Setup drawer

Tab opens the setup drawer while you drive. Its header names the car. It has one tab per
group (Tyres F, Tyres R, Springs & dampers, Roll & alignment, Differential, Brakes, Aero &
steering, Driveline, Frame) plus **Engine & setups**, **Controller**, **Keyboard** (see [Keyboard](#keyboard)), **Records** (every challenge, and the coast road's timed run, see [The coast road](#the-coast-road-lampare-to-cefalù)) and **Course map**, which opens [the course map](#the-course-map). Each row has a slider, fine - / +
buttons and a reset (R); values that differ from the default are yellow. Rows tagged
`rebuild` rebuild the car model (a brief hitch), so a slider drag on them applies when you
let go. **Engine & setups** chooses the car (see [Choosing a car](#choosing-a-car)),
switches the engine (la Scheggia; the other cars have one), resets the whole setup, saves
and loads named setups, and shows where your files are, with a button that opens the
setups folder.

Each car has only the rows it has. Il Camoscio has no **Differential** tab (its
differentials are open), no caster shims (its struts have none) and no rear spring rate
(the rear springs are the leaves); its clutch row goes down to 60 Nm, under its own
120 Nm. La Piera has tyre pressures in place of the tyres' radial stiffness, four
gear ratios, no **Differential** tab, no front spring rate (a transverse leaf) and no
rear perch; its rows for gear changes, tyres and paint are in the **Car** row. Setups
are per car: la Scheggia's are the files in the setups folder, il Camoscio's those in
its `camoscio` folder inside it, la Piera's in `piera`; one car's setup does
not load on another. The built-in **road** and **drift** setups are la Scheggia's.
It also holds the **graphics quality** row (see [Graphics quality and frame rate](#graphics-quality-and-frame-rate)),
the **Time of day** row (see [Time of day](#time-of-day)) and the **Reverse view** row
(see [Reverse view](#reverse-view)).

The **Records** entry of the drawer, or the touch menu's **Records** row, opens the
records pane over the game, which waits paused behind it. On its left, one table of every
challenge: its name, its type, its length, its place and your best with the car you are
driving (a dash if you have none); hover over a name for its description. A challenge
whose only marks are its box and flag (an entry with no course file yet) says "box
only" as its type. Every row has **Go**: it closes the pane and takes you to the
challenge's start box, stopped, facing the way out, loading its scene first if you are on
another (not during a timed run, see [Timed runs](#timed-runs): then the pane stays open
and says why under the table), and starts nothing; the start key in the box starts the run, as everywhere.
Go is greyed where the challenge has no run on the ground you are on, its reason shown
when you point at it and under the table if you press it, for example "LAMPARE - CEFALÙ:
no run on this ground yet": a "box only" entry everywhere, and in the world scene every
challenge whose run its bricks do not hold (the Scrub Loop and the Test Yard are there
when they include the lot's deck, a race when they include its whole road). From the world scene Go never
opens another scene. The
row chosen at first is the challenge whose box is nearest you on the ground you are on,
else the first. On its right, the chosen challenge's hall of fame: one line per car (or,
with **By driver**, per driver) with its best time, driver, date and set-up (the options
fitted, the input aid on or off: each is a record of its own), the car you drive marked
with "<". Choose a line for its splits below, each with its time and its gap to the best
(by driver, to the best of that car too). The heading names the file that keeps the
times (`road_records.json` for the coast, `best_times.json` for the lot, in the game's
data folder); hover over it for its whole path. The header, beside the driver's name, has
the **Ghost** row: which run drives along on a timed run (see "The ghost").
Mouse and touch: click or tap. Keys and controller: up and down within a side, left and
right between the sides, Enter or A on a challenge is its Go, Space or Y switches by car
and by driver; up from the top of either side reaches the Ghost row, where left and right
(or Enter, A) choose and down goes back. The number pad's Enter is Enter here too. Esc or B closes the pane. A wheel's buttons do not work the pane yet: use
the keys, the mouse or a controller. The parking lot's challenges keep, for now, one
best per car with who drove it and its penalties, without splits or set-up: their "by
driver" list is each driver's best among those.

### Time of day

The sun stands where it really stands over the scene you are in at
the shown time: the computer's clock, in Italian time (UTC+1, UTC+2 in summer), moved by
what is set on the HUD's clock (see [The HUD](#the-hud)). The sky, the sunlight and the haze on the far hills follow
it: deep blue and white light at midday, warm and long-shadowed in the last hour, orange
and violet at sunset. The exposure adapts to the light as an eye does, so the picture
brightens over a few seconds after the sun has gone. The parking lot has the sun of the
place where the scene bricks have it stand, in the northern Adriatic. Without scene bricks, and until online ones are first read, nothing says where
it is: the sun then stands as over latitude 0, longitude 0, and the drawer gives no sunrise.
On `low` the painted sky is drawn instead: midday until sunset, then the night comes as on the
others. The web and iPad versions draw the painted midday sky (see
[Graphics quality and frame rate](#graphics-quality-and-frame-rate)).

The clock moves the time up to 12 hours either way in 5-minute steps, and the date up
to a year either way (the clock time kept); both are saved (`sky.json`), and its **NOW**
button (or a right-click on it) sets them back to the computer's clock. The drawer's **Time of day** row
shows the shown and the real time (the shown date too when it is not today) and the
shown day's sunrise and sunset there (to the nearest minute: on 17 December 2026, 07:13
and 16:45 at Castel di Tusa). `7m --time 16:46` or `--time 2026-06-21T20:30` fixes
the sky's time for one run (Italian time; not saved), and the row says so.

The sun is a small disc with a glow round it, as a camera sees it. From the coast road it
goes behind the hills inland well before sunset, and from then on the road and the car are
in the hills' shade. The ground casts shadows on `medium` and `high` quality: a slope
turned away from the low sun shades the car and the bushes standing on it, a bank beside
the road shades the road, and a ridge kilometres away shades the whole stretch. Shadows
are drawn within 650 m of the camera on `high`, as far as the trees are, so the road
ahead and the slopes beside it lie in the hills' shade from far off. On `medium` they are
drawn only within 100 m, so trees and slopes further off stay in the sun even where the
hills hide it; on `low` there are no shadows at all. At night the moon's shadows reach 140 m on
`high`. The towns' paving (streets, squares,
kerbed islands) casts none on any quality: it lies on the ground it would shade, so only
the thin lines along kerbs would show.

After sunset the dusk deepens for about an hour into a real night: the sunlight is gone when
the sun is 9 degrees below the horizon, and from 12 degrees down only a weak moonlight is
left, enough to read the hills by. The road then is what your [lights](#lights) show of it.
On `low` it is midday until sunset, and the same night after it. The moon always stands in
the same place; there are no stars, no clouds and no street lamps yet. In the web build and
on the iPad the sky stays the painted midday and the row is not there.

### Lights

Every car has its lamps: low and high beam, tail and stop lamps, turn signals.

- **Low and high beam.** F goes round off, low, high; on the dash LIGHTS turns them on and
  off and the switch under it picks the beam. The low beam has the European shape: a flat
  cut-off that rises to the right, over the verge, and leaves the oncoming side dark. It
  meets a level road some 60 m ahead. The high beam reaches several hundred metres.
- **Tail and stop lamps.** The tail lamps are lit with the lights; the stop lamps whenever
  the brake is pressed, day or night, in the replay too.
- **Turn signals.** The comma key signals left, the full stop right; the same key again
  stops it. A signal stops by itself once the steering wheel has been turned at least 45
  degrees into the bend and comes back to straight. The green arrows on the dash flash with
  the lamps. La Gipippa has red glass alone at the back: her tail lamps flash red, and with a signal on
  the brake lights the other one only.

La Piera's lamps follow her engine: at idle they are dimmer and yellower and flicker with its beat,
and they brighten and steady as the engine turns faster. The flicker is drawn larger than the
calculated one, by eye, so that it can be seen.

A replay shows the stop lamps as they were and the lights and signals as they are switched now.
By day the lamps glow and light next to nothing. In the web build and on the iPad only the
glow is drawn; the iPad has no dash, so there the lights need a keyboard.

The lights cost frame rate: on `high`, drawn at 3200x1800, nine pictures in ten of a measured night
drive with the high beam came in time for 60 a second on an M5 Pro, with little to spare. If it is not smooth on yours,
choose a smaller size for the scene or `medium` (see
[Graphics quality and frame rate](#graphics-quality-and-frame-rate)).

### Reverse view

When you reverse, the chase camera swings round the car in about 0.7 s to look the way
the car is going, and swings back when you go forwards again. The gear decides, with a
little allowance for a car that has not quite stopped:

- it turns round once R is engaged and the car is not going forwards faster than
  3 km/h (backing up, standing still, or still creeping forwards when you chose R), for
  0.3 s;
- it turns back, the mirror image, once a forward gear is engaged and the car is not
  going backwards faster than 3 km/h, for 0.3 s;
- anything else leaves the view as it is: neutral, R while the car still rolls forwards
  faster than 3 km/h, a forward gear while it still rolls back faster.

So a car rolling back in first on a hill start keeps the usual view (only R turns it
round), and a quick shift through R does not turn it. The camera swings round the side
with more room and is pulled in at once past a wall beside the car, so in a narrow
street it comes closer for a moment instead of going through a house.

The **Reverse view** row in the drawer's **Engine & setups** tab chooses: **turn round**
(the default), **overhead** (the camera rises to straight above the car, 12 m up, nose
at the top of the screen; handy for a parking gap), or **off** (the camera stays behind
the car). Backing up to a building, when the overhead spot would be inside it or hidden
behind it, the camera turns round instead until you go forwards again. The choice is
saved with the graphics quality; `--reverse-view turn|overhead|off` sets it for one run,
and changing it while reversing eases from one view to the other.

In the cockpit the driver looks back over the shoulder towards the middle of the car,
by the same rule, so you look out through the rear window (over the tail in la
Scheggia, down the aisle in the minibus), and turns forwards again with a forward gear.
The turn takes 1.6 s and is a seated body's: the eyes turn first, the neck turns the
head, then the trunk twists, bends towards the middle and comes off the backrest, the
hips staying in the seat. The view ends about 150 degrees round, the eyes about 9 cm
back and 19 cm nearer the middle, and the picture a little tilted (5 degrees), because
a body twisting in a raked seat tips that way. Each part starts and stops gently.
With **turn round** or **overhead** chosen the driver looks back; with **off** the
view stays ahead. The orbit and top-down views stay as they are. A replay turns the
camera where the drive did, from the recorded gear and speed. On the iPad the drawer is
shut and the touch menu has no row for it, so the camera turns round.

### Setups

The default setup is tuned for the parking lot. Two setups are built in, each a few
changes on top of the default:

- **road**, for the real roads, which are bumpier and faster;
- **drift**, for holding long drifts in the parking lot.

Load one from **Engine & setups** in the setup drawer (built-ins are tagged `built-in`),
over MCP (`load_setup`, name `road` or `drift`), or at start with `7m --setup road` or
`7m --setup drift`. A saved setup of yours with the same name takes its place. When you
start on a real road with the default setup, a short note says `road` is available; the
game never switches setup by itself.

Both are simulation results: they were checked headlessly against the default (the
tests and evaluators named below), not driven by a person.

**road** changes five values:

| Value | Default | road | Why |
| --- | --- | --- | --- |
| Front spring rate | 21000 N/m | 24000 N/m | the front no longer reaches its bump stops over the road's dips (2.1 % of the time on the test stretch with the default, 0.0 % now) |
| Front bump-stop gap | 40 mm | 45 mm | the same, with margin: the result no longer hangs on the exact spring rate |
| Front rebound damping | 3800 N s/m | 3000 N s/m | wheels drop back into dips faster, so the tyre load varies less (front damping ratio in rebound 1.01 to 0.75) |
| Rear rebound damping | 3300 N s/m | 3000 N s/m | the same at the rear, kept near 0.65 of critical (0.73 to 0.66) so the body still settles without a bounce |
| Brake bias (front) | 0.62 | 0.66 | under hard braking the fronts lock before the rears (lowest locking pedal front 0.55, rear 0.70; default 0.65 and 0.60), so the car stays straight; keyboard braking on the 6.5 % downhill peaks at 0.4 deg of body slip (default 0.8) |

How it was checked: `road_eval.rs` drives the default and `road` over fixed stretches of
the coast road through the game's own simulation loop (ride at 100-170 km/h, a
crest, a viaduct, a bumpy bendy stretch, braking 150 to 60 km/h downhill, cornering limits,
lift-off and keyboard provocations, a verge) and on level asphalt (heave and pitch kicks,
steering steps, pulses and lane changes at 80, 120 and 160 km/h). `road` keeps the
cornering speeds of the default (S-bend 93 km/h, sweeper 120 km/h), its body settles a
pitch kick with 5 % overshoot and a heave kick with none, and a 10 % change to any of its
values (brake bias 0.02) changes none of the results.

**drift** changes two values:

| Value | Default | drift | Why |
| --- | --- | --- | --- |
| Rack travel (lock) | 50 mm (24.7 deg) | 90 mm (48.2 deg) | a 30-35 deg drift needs about as much opposite lock; with the default the steering runs out and the drift cannot be held at all |
| Front caster adjust | 0 deg | +3 deg | more self-centring and camber gain at lock: with the extra lock alone the held drift swings 25-37 deg and runs wide (124 m mean radius on a 20 m target); with the caster too, 28-37 deg and 56 m |

On a wheel the steering is also quicker: the same wheel movement turns the front wheels
almost twice as far. The keyboard gives the same road-wheel angles as on
the default at speed, and so does the stick with aids on; with aids off the stick has more lock at every speed. The diff, springs, dampers, brakes and tyres are the
default's; the tyre grip coefficients are untouched.

How it was checked: `drift_eval.rs` drives the default and `drift` on level asphalt (2.0
engine) with a driver model that reacts 0.25 s after a slide it did not start, controls a
drift it is driving with a 0.15 s delay, turns the hand wheel at most 700 deg/s and acts
only through the controls. Results for `drift` (the default fails all of the holds):

| Test | drift | default |
| --- | --- | --- |
| power-over in 2nd (50 km/h, 20 m circle), hands fixed: 5 to 30 deg of body slip | 2.4 s | never reaches 30 deg |
| the same with the driver: a drift that lasts, no spin | yes, 17-34 deg | no (5 deg) |
| handbrake entry at 60 / 80 km/h (3rd): rotates past 30 deg, no spin | yes / yes | yes / spins |
| drift held 8 s on the 20 m circle in 2nd (25-50 deg, mean 30-45) | 28-37 deg at 55 km/h, 79 % of lock | spins |
| fixed throttle positions that hold it | 0.50 to 1.00 | none |
| gentle lift from the drift | straight in 0.85 s, no snap back | - |

What it does not do, measured: a power-over in 1st from a tight 10 m circle at 30 km/h
only spins the inside rear wheel (the near-open diff); holding a drift in 3rd (70 km/h, 35 m
circle) and the figure-of-eight switch both spin the car with this driver model; the held
drift in 2nd runs on the rev limiter and drifts out to a wider circle than the one aimed
for. A 10 % smaller rack travel or caster (both values sit at the top of their range)
changes none of the results above. All of this is with the driver on a wheel.

## Tuning from a phone or tablet

The game can show a tuning page in a browser: live telemetry (speed, gear, revs, pedals,
steering, a g-g diagram of the last 3 seconds, each tyre's load, slip and sliding, and a
plot of the last 20 seconds), the drive summary, every setting of the setup drawer on its
own tab, and the engine, tyres and saved setups. Changes made there act at once, as in
the drawer, whose sliders follow them; a change that rebuilds the car (marked
**rebuild**) causes a brief hitch, as it does in the drawer.

Start the game with one of these options:

| Option | Who can open the page |
| --- | --- |
| `--control` | this computer only (a browser beside the game, or a second screen) |
| `--control-lan` | also phones and tablets on the same network (Wi-Fi) |
| `--control-key KEY` | as `--control`, with your own key instead of a new one each run (add `--control-lan` for the network); 10 to 64 lowercase letters, digits or `-` |

The page's address carries a key, for example `http://192.168.1.20:47777/?key=k7m2xq9fha`.
The game prints it at start with a QR code of it on the console (on a terminal; to a file,
the addresses only), and shows the same QR code on a card at the top left when the window
opens, the addresses under it: point the phone's camera at either and open the link. With
`--control-lan` the code holds the network address, and the card and the console list this
computer's address (`127.0.0.1`) too, for a browser beside the game, each labelled. With
`--control` the code holds this computer's address, which only a browser on this computer
can open, and the card and the console say so: for a phone, start with `--control-lan`.
With `--control-lan` but no network found (no Wi-Fi or cable at start) it holds
`127.0.0.1` too, and the card says to check the network connection and restart the game.
Each address on the card has a **copy** button, and can be selected with the mouse and
copied with Cmd+C on macOS, Ctrl+C on Windows and Linux (the button's tip names the key);
a note says whether it was copied. On Linux the copy goes to the Wayland or X11 clipboard
of the session; with neither the note says it could not copy. Copying does not hide the
card: a click anywhere else on it does; driving goes on
underneath with the keyboard, a controller or a wheel. On the console each address stands
alone on its line: most terminals open it with Cmd-click or Ctrl-click, and a double or
triple click selects it whole. The addresses stay at the top of the setup drawer's
**Engine & setups** tab, with the same **copy** buttons and selection, and **show QR
code** there brings the card back. Or type the address in the phone's browser, or open the
page without the key and type only the key. Use the computer's address (numbers, as shown)
or `localhost`: a name for the computer, such as `my-mac.local`, is refused. The address
is found once, at start: after moving to another network, restart the game. A new key is
made each run unless `--control-key` gives one, so a bookmark keeps working only with
`--control-key`. While a page shows live data the HUD's badge reads **WEB** (**MCP + WEB**
with an MCP client too).

Who else can use it: anyone who can reach the computer on that port and knows the key.
With `--control-lan` that is anyone on the same network, so use it on a network you trust
(at home, not on public Wi-Fi): the page is plain HTTP, so the key crosses the Wi-Fi
unencrypted, and someone watching the network can read it. The key is also in the page's
address (the browser's history), and on screen while the QR card or the drawer shows it:
the card stays until clicked, so hide it before streaming or sharing a picture of the
game, or anyone who sees the stream can scan the code. The pictures taken with the note
key leave the card out, but the drawer open on its **Engine & setups** tab still shows the
address in them. It is printed on the console too, so a recording of the terminal carries
it as well. Pages of other web sites cannot use it, even in a browser on the same
computer; a wrong key is answered only after a second, so keys cannot be tried quickly,
but a key of your own should still not be a word or a name. The AI assistant's channel
(`m7-mcp`) answers this computer only, with or without `--control-lan`. The firewall may
ask whether 7m may accept connections: allow it for the phone to reach the page.

## Telemetry and replay

F3 opens the telemetry panel at the bottom of the window (drag its top edge to resize).
It plots the last 10, 30 or 60 s: speed; throttle, brake and steering; body slip angle and
yaw rate; front and rear slip angles; rear slip ratios; lateral and longitudinal g; the
four wheel loads; rpm and gear. Rear slides are shaded orange.

The last 5 minutes are kept in memory. P pauses the physics and turns the panel into a
timeline: click or drag on a plot to scrub, and the car, cameras and HUD show that instant.
The timeline runs through every reset (R, the restart key, back to the start, an agent's
reset), backwards and forwards: the car is at the old place before it and at the new one
after it, with the road and the ground of each round it. When the two are far apart the
ground is loaded as you cross: play waits for it (`loading the ground`, 10 s at most), and
so does the car when you resume (P again in that wait goes back to the replay). A jump
from the globe ends the replay, and the car drives on from there. Another car or another scene starts the recording again:
the panel says `recorded since the car changed` (or `the scene`), and so does the replay's
line on the HUD at the start of the timeline.

Every drive is also written to `telemetry.csv` (one row per frame, overwritten at each
start; see [Where your files live](#where-your-files-live)). The last columns say where the car was: `x`, `y`,
`z` (centre of gravity, m; X east, Y up, Z south), `scene` (`lot` or `world`), and on
the road `road` (the road's number in the bricks, the same until the map's own data of that road changes), `station` (distance along that road, m) and `offset` (from its
centre line, m, positive to the right looking along the station; empty on the lot), then
`contact_n` (largest guard-rail / barrier / wall contact force since the previous row,
N) and `car` (the name of its folder: `scheggia`, `camoscio`, ...). The next three are the frame's cost: `frame_ms` (wall time of the rendered frame),
`phys_ms` and `phys_ticks` (wall time and number of physics ticks of the advance in it), so
a slow spot can be found by position afterwards. After them come the car's attitude (`qw` to `qz`), its
speed upwards (`vy`), its turning (`wx`, `wy`, `wz`), how often it had been put somewhere (`puts`), the `area` of the world and the place of the 4x4 `lever` (`2wd`, `4wd`, `4wd_low`; `2wd` on a car without one): with them
`7m --replay` starts the recorded car where, and as fast as, the first row has it, and puts it
again wherever it was put in the drive. Older recordings without these columns
still replay, from the scene's start with la Scheggia.

A replay from a file drives the inputs again and draws nothing: the car is on its standard
setup, and it parts slowly from the recorded way, sooner where the tyres slide or where the
recording begins with the clutch slipping (the engine starts at its wheels' speed). The last line
says how far apart the two ended.

`7m --where [file.csv]` lists where a recorded drive (default: the last one) left the
asphalt and what it hit:

```
off-road excursions: 1 (a wheel or the car's centre off the asphalt)
      time  road                      station  side      offset      edge     speed  time off   furthest  worst
     6.5 s  SS113                      1601 m  left      -7.36 m     8.0 m   61 km/h    5.47 s   -60.70 m  car off
impacts: 1 (recorded contact force with rails, barriers, walls)
      time  road                      station  side      offset     speed   contact  peak force  peak g  speed lost
     6.5 s  SS113                      1601 m  left      -7.36 m   61 km/h    0.08 s    228.6 kN    35.7      6 km/h
```

An excursion is located where a wheel (a point half the recorded car's track width from
the centre of gravity, across the road) first reached verge or open ground; `edge` is the asphalt half
width on that side, `furthest` the largest offset reached, `worst` whether the whole car
went off. Impacts come from the recorded contact force (recordings without it: a jolt
above 2 g). On the parking lot only impacts are listed, by position.
A recording that jumps from one part of the world to another is listed in pieces, one for each stretch in one part.
The asphalt is looked at when the roads it was driven on are in the bricks at hand, known by the number in the `road` column; a line says so when they are not, or when an
older recording does not say which part it was driven in.

## Not spinning

- Listen to the tyres. On asphalt they only roll in normal driving (a steady roar that
  grows with speed); a broadband scrub over it means you are nearing the limit, a squeal
  means you are past it. The rear tyres sound lower than the fronts, so you can hear
  which end is going. Off the asphalt the ground makes the noise instead
  (see "What you hear and see off the asphalt").
- Watch the HUD: **SLIDE** appears when the rear axle slides (above 15 km/h). That is the
  moment to unwind the steering and ease the throttle, not to lift abruptly.
- With force feedback on, the wheel rumbles when the rear lets go, and the steering torque
  tells you what the front tyres are doing.
- Be gentle with the throttle in first gear. The 1.6 l engine (L) is more forgiving.
- The input aids (T, on by default) help on keyboard and gamepad. A wheel never has aids.

## Graphics quality and frame rate

Three presets, `low`, `medium` and `high`, set in the setup drawer (**Engine & setups**,
"Graphics quality") or for one run with `7m --quality low|medium|high|auto`:

| | low | medium | high |
| --- | --- | --- | --- |
| MSAA | off | 2x | 4x |
| sky and light | painted sky and haze, flat colours (web, iPhone and iPad: painted sky, lit) | the real day's sky (web, iPhone and iPad: painted) | the real day's sky (web, iPhone and iPad: painted) |
| sun shadows | off (a soft shade under the car) | 2 cascades, 1024 px, 100 m | 3 cascades, 4096 px, 650 m, the moon's 140 m (web, iPhone and iPad: 2048 px, 140 m) |
| the ground and the road cast shadows | - | real sky only | real sky; painted sky (web, iPad): the road only |
| 3D view drawn at most at, where you choose no size (scaled up under the HUD) | 1280x720 | 1920x1080 | 3200x1800 |
| road scene loaded around the car | 350 m | 700 m | 900 m |
| trees / buildings and walls / props drawn out to | 200 / 350 / 80 m (buildings and walls 200 m with the town work, below) | 455 / 770 / 245 m | 650 / 1100 / 350 m |
| masonry wall faces / verge grass, shrubs, posts | none / none | 155 / 110 m | 220 / 160 m |
| scene geometry | full near the car, lighter beyond (below) | full | full |
| the cliff over Linfano and Arco's castle rock | smooth | in beds, with ledges | in beds, with ledges |
| smoke puffs / skid-mark pieces | 40 / 800 | 100 / 2000 | 160 / 3000 |

Every other cliff is smooth on all three.

The 3D view is drawn into its own image at the preset's pixel count and scaled up to the
window; the HUD, the drawer and the telemetry panel stay at the window's full resolution.
When the window is within the cap the view is drawn straight into the window.

**The size the scene is drawn at** is the row under it, "Scene drawn at most at (lines)":
`auto` (the default) is the preset's own size in the table; 720, 1080, 1440, 1800 and 2160
are as many pixels as a 16:9 picture of so many lines has (1800: 3200x1800), whatever the
window's shape; `full` is every pixel of the window. A size you choose holds on every
preset, also when `auto` quality steps down. On a large screen it is the setting that weighs
most: a screen of 6016x3384 has three and a half times the pixels of 3200x1800. It is saved;
`--resolution 1440` sets it for one run.

**Full screen**: F11, or the drawer's "Window" row, or the window's own button. (A Mac usually
keeps F11 for showing its desktop: there use the row or the button.) The game
opens as you left it, the first time in a window; `--full-screen on` or `off` is for one run,
and `--size` asks for a window. The screen's own resolution is not changed. In a browser use the browser's full screen. Not
while notes are being taken (their pins are places on the picture), nor by key over the course map.

**The screen stays on** while the game is in front and you drive, with a wheel or a gamepad
too, fly the course map or the globe with a gamepad, and while a replay plays. Paused,
behind another window, or five minutes after the car was last driven or a control moved, the computer's own setting holds again. (macOS, Windows
and Linux; on Linux where the desktop offers it to programs.)

`low` is meant for old office computers with integrated graphics, whose frame is limited
by the work done for every pixel (on such a computer of about 2017 the game as released drew 18
frames a second on `low`, and about 95 in a test build with these savings, by day). It draws the painted sky of the web and
iPad versions and a distant haze in place of the real day's sky, with its atmosphere,
light that adapts to the brightness, glow and tone mapping, and it draws every solid
surface in its own colour, without light and shade: a wall facing the sun and one in its
shade look alike. Glass, smoke and tyre prints in loose ground keep their light; a see-through car body
too. On `low` it is a bright
midday until sunset; then the same night falls as on the other presets, and by night the solid
surfaces are lit there too, which costs some of these savings (not measured on such a computer; on
the HUD's clock you can choose an hour of the day). A soft shade lies on the ground under the car, so it
stands on the road. Picking `medium` or `high` brings the real sky and the light back at
once, and the governor's steps do the same. The web, iPhone and iPad versions keep their
lit painted sky on every preset.

On `low` everything within 50 m of the car is drawn as on `high`: the ground, the roads, walls,
buildings and trees. It changes over in squares of about 64 m as you drive, and changes back
only 16 m farther out. Beyond that the geometry is lighter (what you drive on is the same: only
the drawn meshes change): terrain at 2 m in the 32 m pieces a road or street runs through and
on rough ground, coarser
where the ground is smooth enough (off the road the drawn ground is never above what the
wheels roll on, and lies at most 0.5 m under them beside a road and 1.5 m elsewhere, a
few centimetres near the car and on the other presets, and never under the sea where the land is dry), and none under the asphalt and the paving; village streets and squares on a 1.5 m
grid instead of 0.5 m; the road surface in 2-sample sections where nothing changes; simpler tree
crowns and no extra hillside crowns; windows without shutters; flat wall tops instead of
copings; plain wall faces and bare verges; the distant landscape
in coarser cells beyond 3 km. On the real roads, where the scene bricks have a model of the cypress, cypresses
have slender, tapering crowns in full detail and are narrow cones in the lighter one, and where they have a model of the
round tree, even the lowest round trees stand on a trunk.
The beds of cliffs are the exception: on `low` rock is smooth near the car too, or its ledges would come and go as you drive
along a cliff.

The road scenes have towns to draw, and rules of their own for it. On `low`: buildings and walls
drawn to 200 m instead of 350 m, village streets and squares on a 3 m grid (1.5 m beside a
retaining wall), and a wall's foot reaching down to the lowest drawn ground under both its
faces and its ends; on every preset, a bare-stone building 10 m or more to its eaves (the
cathedral, the old town's tall historic buildings) is drawn as one block in its stone,
with a row of narrow openings high up instead of a house's windows and door.

`high` is the game's original look. `auto` (the default) picks a preset from the graphics
adapter on first start (discrete GPUs and the unified-memory GPUs of recent Macs: `high`;
other integrated and software renderers: `low`; anything else: `medium`) and then steps down by itself, with a toast,
when one frame in ten is slower than 55 fps in two 10 s stretches running (isolated
hitches, frames in which scenery was loaded or the preset changed, and time with the
window unfocused or resized do not count); on an adapter that picked `high` it stops at
`medium` unless the median frame itself is slower than 60 fps. A frame rate under
about 27 fps steps down after one stretch. It tries one step up again after two quiet
minutes (at most twice per preset). If it has to step back down within the first two
stretches (about 20 s), it does not try that preset again, and remembers it in
`graphics.json` for this graphics adapter: later starts begin below it. Its other steps last for the session only. Picking a preset by
hand, or `auto` again, in the drawer forgets what it learned and turns the governor off
(or starts it afresh, for `auto`). In the parking lot and its places a step to or from `low` rebuilds the
drawn ground, which can freeze the picture for up to about a second on the way up. A step
up from `low` anywhere also prepares the real sky's drawing for the first time in the
run: the picture stops once for about 0.8 s on a recent Mac (65 ms before `low` drew the
painted sky), longer on old graphics. The
choice is saved in `graphics.json` beside `controls.json`. The game keeps its full frame
rate when another window has the focus (a wheel still drives it).

`7m --bench [S]` measures the frame rate: vsync off, the car on autodrive, and once the
scene around it has loaded and 3 s have passed, S seconds (default 30) are timed. It
prints mean fps, the 1 % low (the slowest 1 % of frames, averaged), the worst frame, the
50/95/99th percentile frame times, the main thread's CPU time per frame (physics,
streaming, HUD, the rest), the triangles and mesh draws of the main pass and of the
shadow cascades, the shaded pixels, and the `low` budget table; with `--quality low` it
exits with code 2 when a budget is exceeded. Options: `--bench-speed KMH` (autodrive
speed on a road scene, default 50), `--bench-road NAME` (autodrive follows the road of
that name, or the one road whose name holds it, `Ruggero` for Corso Ruggero, instead of
the main road: start on it with `--at`; for a town's streets, which
are short, with a low `--bench-speed`), `--bench-off msaa,shadows,hud` (switch a
feature off to see what it costs), `--bench-stress` (burns twice the main thread's time
again every frame: a CPU three times slower), `--bench-load MS` with `--bench-load-for S`
and `--bench-gov-up S` (an artificial load to watch the governor step down and back up),
`--bench-switch S:PRESET,...` (pick a preset at S seconds, as the drawer row does),
`--bench-vsync` (with vsync: the report then counts frames over 16.7, 25 and 50 ms and
puts each down to a cause), `--bench-trace FILE` (every frame's time and the chunks
shown in it),
`--bench-label TEXT`, `--bench-out FILE` (appends one tab-separated line). For example:

```sh
7m --bench 30 --scene world --at Castel --bench-speed 40 --quality low --size 1280x720
```

The low end (a low-end Windows office PC: an Intel processor about ten years old with
integrated graphics and two cores, at 1280x720) is **checked against
budgets measured on a fast machine, not measured on old hardware**: per frame at `low`, at
most 150 mesh draws, 1280x720 shaded pixels without MSAA, no shadow pass and 6 ms of
main-thread CPU, and triangles with a target of 400 k and a hard limit of 450 k. A
benchmark run over the target is reported "over target" and still passes; one over the
limit fails. The limit is an
assumption, not a measurement: on a ten-year-old two-core Intel processor's integrated
graphics, release 0.3.0's `low` ran at about 17 fps and the same processor with a discrete
card at 124 fps, the same triangles in both, so on such chips the pixels, not the triangle
count, decide the frame rate; the limit is revisited when `low` holds 60 fps there. If you have such a machine,
`7m --bench` on it and an issue with the printed report would help.

The renderer needs what Bevy needs on Vulkan 1.1, Metal or DX12-class GPUs; the game
adds no textures or texture arrays (all colour is in the vertices). The sky (see [Time of
day](#time-of-day)) uses Bevy's atmosphere and its exposure meter, which are compute
passes: their cost on a real graphics card has not been measured yet.

## Where your files live

| | macOS | Linux |
| --- | --- | --- |
| controller bindings (`controls.json`) | `~/Library/Application Support/7m/` | `$XDG_CONFIG_HOME/7m/` (default `~/.config/7m/`) |
| `controls.json` as it was before its keys were moved out of it (`controls-v1.json`) | `~/Library/Application Support/7m/` | `$XDG_CONFIG_HOME/7m/` (default `~/.config/7m/`) |
| your keys and the keyboard's figures as you set them, read instead of the game's (`controls/keyboard.json`) | `~/Library/Application Support/7m/controls/` | `$XDG_CONFIG_HOME/7m/controls/` (default `~/.config/7m/controls/`) |
| which player has each layout of the keyboard, if you write one (`controls/players.json`) | `~/Library/Application Support/7m/controls/` | `$XDG_CONFIG_HOME/7m/controls/` (default `~/.config/7m/controls/`) |
| the gamepad's figures as you set them (`controls/controller.json`) | `~/Library/Application Support/7m/controls/` | `$XDG_CONFIG_HOME/7m/controls/` (default `~/.config/7m/controls/`) |
| the driving aids' figures as you set them (`controls/aids.json`) | `~/Library/Application Support/7m/controls/` | `$XDG_CONFIG_HOME/7m/controls/` (default `~/.config/7m/controls/`) |
| the wheel's figures as you set them (`wheels/wheel.json`) | `~/Library/Application Support/7m/wheels/` | `$XDG_CONFIG_HOME/7m/wheels/` (default `~/.config/7m/wheels/`) |
| graphics quality, the size the scene is drawn at, full screen, reverse view and the ghost's choice (`graphics.json`) | `~/Library/Application Support/7m/` | `$XDG_CONFIG_HOME/7m/` (default `~/.config/7m/`) |
| the globe light or dark (`globe.json`) | `~/Library/Application Support/7m/` | `$XDG_CONFIG_HOME/7m/` (default `~/.config/7m/`) |
| time of day shift (`sky.json`) | `~/Library/Application Support/7m/` | `$XDG_CONFIG_HOME/7m/` (default `~/.config/7m/`) |
| chosen car (`car.json`) | `~/Library/Application Support/7m/` | `$XDG_CONFIG_HOME/7m/` (default `~/.config/7m/`) |
| cars of your own, read at the next launch, each a folder `cars/<key>/` with its `car.ron` and its model `<key>.glb`. Copy one of the game's (`assets/cars/<key>/`) under a new name (small letters, digits and `-`), change its `label`, `order` and figures, rename the model to the new name, and it is one more car to choose; until you change the `saved` words in it, its paint, tyres and roof are remembered together with the first car's. Under a game car's own name your folder is driven instead of the game's, and what it lacks is taken from the game's; times you drive in it are kept with the others. A car with a mistake in its file is left out, and the terminal the game was started from says what and where | `~/Library/Application Support/7m/cars/` | `$XDG_DATA_HOME/7m/cars/` (default `~/.local/share/7m/cars/`) |
| touch help seen (`touch.json`, `{"help_seen": true}`; touch controls only) | `~/Library/Application Support/7m/` | `$XDG_CONFIG_HOME/7m/` (default `~/.config/7m/`) |
| saved setups (`setups/*.json`; each car's in the folder of its key, `setups/camoscio/`, `piera`, `peperina`, `paciosa`, `berta`, `gipippa`, `lepre`, `scatoletta`, `zeppa`, `codamozza`, `soffione`, `visiera`, `tozza`, `briciola`, `cassapanca`, `grintosa`; la Scheggia's in the folder itself) | `~/Library/Application Support/7m/setups/` | `$XDG_DATA_HOME/7m/setups/` (default `~/.local/share/7m/setups/`) |
| best times on the Scrub Loop and in the Test Yard (`best_times.json`) | `~/Library/Application Support/7m/` | `$XDG_DATA_HOME/7m/` (default `~/.local/share/7m/`) |
| the coast road's records (`road_records.json`) | `~/Library/Application Support/7m/` | `$XDG_DATA_HOME/7m/` (default `~/.local/share/7m/`) |
| the ghosts, one per place and car, on the coast road also per set-up (`ghosts/*.json`, about 60 KB a minute; the web build keeps the last one) | `~/Library/Application Support/7m/ghosts/` | `$XDG_DATA_HOME/7m/ghosts/` (default `~/.local/share/7m/ghosts/`) |
| races of your own, a file each, and your copy of one of the game's, read instead of it (`challenges/<id>.json`, for example `challenges/coast.json`) | `~/Library/Application Support/7m/challenges/` | `$XDG_DATA_HOME/7m/challenges/` (default `~/.local/share/7m/challenges/`) |
| the race you are making, one for each region of the world (`race-draft-<region>.json`); one that did not read is put aside beside it (`.damaged`) | `~/Library/Application Support/7m/` | `$XDG_DATA_HOME/7m/` (default `~/.local/share/7m/`) |
| your copies of the Scrub Loop's and the Test Yard's courses, read instead of the game's; one that moves a cone counts from the next launch (`challenges/circuit.json`, `challenges/yard.json`) | `~/Library/Application Support/7m/challenges/` | `$XDG_DATA_HOME/7m/challenges/` (default `~/.local/share/7m/challenges/`) |
| your copy of the list of challenges (where the start boxes and flags on the lot stand), read instead of the game's at the next launch (`challenges/list.json`) | `~/Library/Application Support/7m/challenges/` | `$XDG_DATA_HOME/7m/challenges/` (default `~/.local/share/7m/challenges/`) |
| driver's name for every timed run: the last one given to **Who's driving?** or the records pane (`driver.json`, `{"driver": "Anna"}`) | `~/Library/Application Support/7m/` | `$XDG_CONFIG_HOME/7m/` (default `~/.config/7m/`) |
| last drive (`telemetry.csv`) | `~/Library/Application Support/7m/` | `$XDG_DATA_HOME/7m/` (default `~/.local/share/7m/`) |
| screenshots (I or F12, `screenshots/shot-*.png` and `.txt`) | `~/Library/Application Support/7m/screenshots/` | `$XDG_DATA_HOME/7m/screenshots/` (default `~/.local/share/7m/screenshots/`) |

An iOS build (see [developing.md](developing.md), not released yet) keeps all of them in
`Documents/7m/` of the app, which the Files app shows. Deleting `touch.json` there shows
the touch help picture at the next start again.

Set `M7_HOME=/some/folder` to keep all of them in one folder instead. `7m --help` prints
the folders in use. Folders are created when needed. If you ran a pre-release build that
kept `controls.json` in the working directory, it is copied over once on first start (the
old file is left alone).

## Status and known limits

This is 0.2: the first release with a real road and a Windows build.

- Force feedback has been driven with one wheel, a G29: on macOS, and on Linux (which
  build is not recorded), the force recalled as working and to be confirmed (see
  [Steering wheel and pedals](#steering-wheel-and-pedals)).
- The Linux release builds are made on Ubuntu 22.04 (glibc 2.35 or newer needed) and
  pass the self-test there. A G29 has been driven on Linux (which build is not
  recorded), the force recalled as working and to be confirmed. Wayland and X11 are both
  enabled.
- The Windows release build runs the self-test on a GitHub Windows machine (the self-test
  drives the parking lot and does not load the road scene). Players have run releases on
  Windows, and the Windows build runs on Linux under Proton, where a wheel has steered and
  its pedals worked; its force possibly did not arrive. It opens a console window beside
  the game.
- On Linux under Wayland the dock shows the game's icon only when its launcher is
  installed (a distribution package, or an AppImage integrated into the desktop). An
  AppImage started on its own shows a generic icon there while it runs; under X11 the
  game sets the icon itself.
- The macOS release 0.2.1 and those before it are ad-hoc signed, not notarised: allow
  one once with `xattr -dr com.apple.quarantine /Applications/7m.app`. Releases from 0.3.0
  are signed with a developer ID and notarised.
- The sound has no setting but the V key.
- The iPad build is not released and has been driven on one iPad Air 11-inch only; it
  has not been tried on an iPhone. On the iPad there is no setup tuning (no setup
  drawer), no steering wheel or force feedback, and, as on the computer, no controller
  rumble.
