# La Gipippa: an open 4x4 with two live axles and a low range

Design note, 28 December 2026.

La Gipippa (trade word: 4x4) is an open utility car of the early 1980s: a separate frame, a rigid
axle on leaf springs at each end, a big slow six, rear drive with the front axle coupled by a lever, and a
low range. Il Camoscio is light and nimble off the road; la Gipippa climbs at walking pace, crosses
its axles and carries its weight high. It gives the game its first steered live axle and its first low range.

**The name.** Given by the owner: a playful made-up word. Key `gipippa`. Searched
on the web on 28 December 2026 as a car, a maker and a nickname, in Italian and in English: no vehicle of that name found.

## What it is

| | |
|---|---|
| Body | open tub with open sides, a screen fixed upright, a roll hoop with two stays, spare wheel on the tail |
| Seats | four; the driver on the left |
| Ride height | standard, on the widest of its three factory tyres |
| Lever | 2WD, 4WD, 4WD low |
| Paint | the game's palette; the model's own is orange |

## Figures

Kinds: **measured** = a published measurement of a whole car; **manual** = factory workshop manual (1984–85) or body manual (1982); **database** = published specification
databases; **derived** = computed from the figures here; **estimate** and **assumed** are flagged in the code too.

| Figure | Value | Basis |
|---|---|---|
| Wheelbase | 2372 mm | manual |
| Length, with the spare wheel | 3891 mm | manual |
| Overhangs front / rear | 597 / 922 mm | manual |
| Width | 1659 mm | manual |
| Height, open body | 1801 mm | manual |
| Track front / rear | 1417 / 1400 mm | manual |
| Ground clearance | 191 mm | manual |
| Turning circle, kerb to kerb | 10.9 m | manual |
| Frame rails, front, centre to centre | 699 mm | manual, frame chart |
| Fixed spring eyes, front axle's to rear axle's | 1246 mm apart along the car, both at one height | manual, frame chart |
| Tyres | off-road tread, 235/75 R15, 367 mm unloaded; with two aboard 1.9 bar, 2.1 bar for long drives above 105 km/h | manual (standard on the better trims, optional on the rest); radius derived |
| Loaded radius | 350 mm | estimate |
| Grip and rolling drag of the off-road tread | il Camoscio's off-road set, scaled to the size (in the car's file) | estimate |
| Mass, tank full, nobody aboard | 1391 kg, 48.7 % on the front axle | measured: the US road-safety agency's published data, a 1983 car; what it wore (top, doors) is not stated. Databases say 1180 to 1340 |
| Mass centre | 0.664 m up | measured, the same car |
| Moments of inertia, pitch, roll, yaw | 1872, 486, 1986 kg m² | measured, the same car |
| Period test | 0–60 mph 13.7 s, quarter mile 19.0 s at 71 mph | test of a 1982 car, as a database lists it |
| Largest laden mass | 1700 kg; 1882 kg on the heavy springs | manual |
| Engine | six in line, 95.25 × 98.93 mm, 4.2 l, 8.6:1 | manual; another of its tables gives 9.2:1 |
| Idle | 680 rpm | manual |
| Firing order | 1-5-3-6-2-4 | manual |
| Power | 83.5 kW net at 3200 rpm | database |
| Torque | 285 Nm at 2000 rpm | database (one gives 1800 rpm, one 266 Nm) |
| Gears | 4.03, 2.37, 1.50, 1.00, 0.76; reverse 3.76 | manual |
| Low range | 2.6 | manual |
| Final drive, both axles | 3.31 | manual (the optional ratio) |
| Steering | recirculating ball, assisted, 17.5:1 at the box | manual |
| Front alignment | caster 6°, camber 0°, steering axis inclination 10°, toe-in 0 to 2.4 mm a side, lock 30–31° | manual |
| Front brakes | discs 297 mm, one 66 mm piston | manual |
| Rear brakes | drums 254 × 44 mm, 22.2 mm cylinders | manual |
| Master cylinder, servo | 25.4 mm; one 203 mm diaphragm | manual |
| Springs | leaves along the frame rails; front: shackle ahead, fixed eye behind; rear: fixed eye ahead, shackle behind; both pairs pass under their axles | manual |
| Spring rate, front / rear | 25.2 / 37.5 kN/m for each whole spring | one owner's calculation (144 lb/in) / a retailer's answer (214 lb/in): both weak |
| Dampers | the same resistance both ways | manual; rates assumed |

First gear in low range is 34.7:1 overall (4.03 × 2.6 × 3.31, derived). Il Camoscio's first is 21.3:1.

**To be found or estimated**, each with its basis in the module's header:

- **For stage 2, the steering:** the pins' spacing and their offset at the ground, the knuckle arms' length and angle, the ends of track rod and
  drag link, the drop arm's length and swing, the box's place, the assistance's law.
- **For stage 3, the car:** found or estimated in the draft `assets/cars/gipippa/car.ron`, each with its basis there. The front
  anti-roll bar comes with the hard top alone (manual): left off.

## The steered live axle

Today a rigid axle is one body that carries both wheels, and each wheel's axis is fixed in it. La Gipippa's front axle
also has a knuckle at each end that turns about an inclined pin.

- **A new kind, `SteeredLeafAxle`**, beside `LeafAxle`: the same leaf location and springs, plus two steering pins (inclination
  and caster), a track rod between the knuckles and a drag link from the steering box to one of them.
- **The front leaf is the rear one turned round.** The leaf's formulas read the fixed eye's place with its sign, so they hold with the eye behind
  the axle. A test shows it, and the comments say it.
- **The drag link runs from the drop arm to the right-hand knuckle's arm**, as the manual's drawing shows it. (Its text ties the link to the track
  rod instead; the two differ by the track rod's own play.)
- **The steer angle follows from the linkage.** The box moves the drag link's end on the frame. The drag link's length, with
  the axle where it is, sets one knuckle's angle, and the track rod sets the other's. So the car steers a little as the
  axle rises, tilts or winds up, as such cars do.
- **The road's moments go back through it.** The moment about each pin becomes a force in the drag link, between axle and
  frame, and is what the driver feels through the box's ratio. The moment
  is that of the tyre's forces and its own torque, of the brake and of the half shaft.
- **The wheel's centre moves with its knuckle.** The pin is inclined and stands beside the wheel, so steering lifts the car, the wheel centres
  itself, and the contact patch's velocity has the steering's own part in it. The wheel's place, the contact point and what is drawn follow the knuckle.
- **It supplies the lock and the steering's torque.** Both are read today from the links marked as a rack's. The new kind gives its own: the
  app's input shaping, the drawer and the wheel's force feedback read them.
- **Room for twelve spring units.** A leaf axle has six (two springs, two dampers, two stops) and a car holds eight. The limit goes to twelve,
  and the step cost of every car is measured before and after.
- **It drives and brakes.** The front final drive hangs on the axle (`DiffMount::Axle`), and its torque winds the front leaves.

## The low range

`Transfer` has two places today, in and out. It gets three: `High2`, `High4`, `Low4`.

- In `Low4` the engine's torque is multiplied by 2.6 before both axles, and the engine turns 2.6 times as fast for the same road speed.
- `Transfer` describes only the coupled axle, so the low range is a ratio of the driveline: it also reaches the driven axle, the clutch's ratio,
  the gearbox's reaction on the frame, the throttle blip and the automatic clutch.
- The front axle is coupled rigidly to the rear one in `High4` and `Low4`.
- The control that moves il Camoscio's lever steps through the places: 2WD, 4WD, 4WD low, and round again. The low range goes in and out below
  5 km/h (assumed), with the clutch open. Above that the step from 4WD goes back to 2WD, and a message says why.
- The HUD lamp says **4X4** in high and **4X4 LOW** in low. The drawer and the touch menu show the place in
  words that fit the car. The control channel and the MCP server take three places, and still take the old true and false.
- A setup and a rewind hold the place: new storage, and a file from before reads as 2WD.
- A car without a low range keeps its two places and its behaviour bit for bit.

## The model

Built by script in `models/cars/gipippa/`, to the rules of `models/STYLE.md`, and fitted to the figures above by measurement.

- **An open cabin.** Rule 17 asks for a closed room; here the tub is the room, finished on every side that shows.
- **Its own face.** A flat upright panel with a round lamp at each shoulder and a wide mouth of level bars between them.
- **The signature feature is the pair of upturned tow hooks** on the front bumper.
- **Off-road tyres** of the factory size, spare included: six lugs on the outer shoulder, as on il Camoscio's wheels.
- **Flat panels, open arches**, trim-coloured lips over the arches, blank plates.
- **Moving parts are nodes**: four wheels, two axles (`axle_front`, `axle_rear`), steering wheel, speedometer needle, gear lever,
  transfer lever. `axle_front` and `transfer_lever` are new names for the game's contract, and `axle_front` joins the nodes a rod
  may be tied to.
- **The leaf springs and both propeller shafts are rods** tied to the axle they follow.
- **Budgets**: body 1,500 triangles, cabin 700 (the open tub is seen from every side), a wheel 100. The spare is counted as a wheel.

## In the game

- The contact outline is the tub, with a second box for the screen and the hoop, so that the car rolls onto its hoop.
- The engine's sound comes from six cylinders and the firing order above.
- Options at the start: paint. Setup: tyre pressures, dampers, brake balance, gears, final drive (2.73, 3.31: both axles' together).
- The driver wears the suit.

## Approaches

| | How | For | Against |
|---|---|---|---|
| **A. Steer angle from the linkage** (chosen) | the axle stays one body; each wheel's axis turns in it by an angle solved from the drag link and track rod | true axle, true bump steer, as many coordinates as il Camoscio's axle | the knuckles' own inertia about their pins is lumped, which leaves out steering shimmy |
| B. Knuckles as bodies | two more bodies on hinges, with the track rod as a constraint | shimmy and steering play | more coordinates than an assembly has today, stiffer to integrate, for an effect seldom met |
| C. Independent front suspension with a stiff bar | an existing kind | ready today | each wheel tilts alone, where this car's character is two that tilt together |

## Stages

Each stage merges and can ship alone.

| Stage | Delivers | Done when |
|---|---|---|
| 1 | the model, from its scripts | its checks pass, the size is within 1 cm of the figures, the pictures are accepted |
| 2 | the steered live axle and the low range, in the physics | their own tests pass; la Scheggia's trace and every car's self-test lines are unchanged |
| 3 | the car's physics | its tests pass against the table below, a second reader has checked every figure |
| 4 | the car in the game | it is driven, seen, heard, set up and documented like the others; 60 frames a second |

Stage 4 uses the roof states and the upper contact box that the cars' model files are getting, and follows them.

## What the tests hold

| Test | Against |
|---|---|
| Corner weights, ride height, clearance | the figures above |
| Turning circle | 10.9 m, within 5 %. With true rolling geometry it would be about 11.6 m, so the wheels must turn nearly alike (derived): the arms are taken as straight and flagged. Driven: 11.2 to 11.3 m to the tyre's outside |
| Steered axle: lock left and right, caster and camber with lock, steer with one wheel up 100 mm | geometry worked out by hand |
| Low range: wheel torque in first | the low range's ratio times high range's, less its loss |
| Crawl at idle in first, low | about 2.7 km/h (derived), clutch closed |
| Steepest climb on dry ground, low range | grip sets the limit |
| Acceleration | the period test above; its final drive is not stated |
| Top speed, braking | no period figure found: plausibility bands |
| Side slope and roll-over | centre of gravity and track, worked out by hand |
| Energy, step cost | as for the other cars |

## Non-goals

- A hard top, doors and a soft top.
- Larger tyres and raised springs: a later option.
- Locking differentials and a winch.
- Hubs locked by hand: the hubs are taken as locked.
